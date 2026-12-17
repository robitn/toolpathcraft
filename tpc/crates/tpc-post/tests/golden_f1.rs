//! F1 golden comparison (spec 11.2). Both programs are parsed into motion
//! segments with modal state. Header, footer, M-codes, tool changes, and G80
//! placement are not compared. Zero-length rapids are dropped on both sides.

use std::collections::HashMap;
use std::path::PathBuf;
use tpc_core::plan::plan;
use tpc_core::project::load_project;
use tpc_post::{emit, Dialect};

fn f1_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata/f1")
}

fn f1_output() -> Vec<String> {
    let lp = load_project(&f1_dir().join("f1.tpc")).expect("F1 project loads");
    let tools = lp.tools.clone();
    let events = plan(&lp.project, &tools).expect("F1 plans");
    emit(&events, &lp.profile, &Dialect::centroid_cnc12()).expect("F1 emits")
}

fn golden_lines() -> Vec<String> {
    let text = std::fs::read_to_string(f1_dir().join("F1-golden.nc")).expect("golden exists");
    text.lines().map(|s| s.to_string()).collect()
}

#[derive(Debug, Clone, PartialEq)]
struct Seg {
    kind: &'static str,
    end: [f64; 3],
    center: Option<[f64; 2]>,
    feed: Option<f64>,
    /// Canned cycle: (R, Q). Q is 0 for G81.
    cycle: Option<(f64, f64)>,
}

fn same(a: f64, b: f64) -> bool {
    (a.is_nan() && b.is_nan()) || (a - b).abs() < 1e-6
}

fn seg_eq(a: &Seg, b: &Seg) -> bool {
    a.kind == b.kind
        && (0..3).all(|k| same(a.end[k], b.end[k]))
        && match (a.center, b.center) {
            (None, None) => true,
            (Some(x), Some(y)) => same(x[0], y[0]) && same(x[1], y[1]),
            _ => false,
        }
        && match (a.feed, b.feed) {
            (None, None) => true,
            (Some(x), Some(y)) => same(x, y),
            _ => false,
        }
        && match (a.cycle, b.cycle) {
            (None, None) => true,
            (Some((r1, q1)), Some((r2, q2))) => same(r1, r2) && same(q1, q2),
            _ => false,
        }
}

fn parse(lines: &[String]) -> Vec<Seg> {
    let mut pos = [f64::NAN; 3];
    let mut motion: Option<i32> = None;
    let mut feed: Option<f64> = None;
    let mut segs: Vec<Seg> = Vec::new();
    for raw in lines {
        let line = raw.split(';').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut gs: Vec<i32> = Vec::new();
        let mut words: HashMap<char, f64> = HashMap::new();
        for tok in line.split_whitespace() {
            let mut chars = tok.chars();
            let letter = chars.next().unwrap().to_ascii_uppercase();
            let rest: String = chars.collect();
            if letter == 'G' {
                if let Ok(g) = rest.parse::<i32>() {
                    gs.push(g);
                }
            } else if let Ok(v) = rest.parse::<f64>() {
                words.insert(letter, v);
            }
        }
        if gs.contains(&80) {
            motion = None;
        }
        let code = gs
            .iter()
            .copied()
            .find(|g| [0, 1, 2, 3, 81, 83].contains(g))
            .or(motion);
        let Some(code) = code else { continue };
        if gs.contains(&80) && !gs.iter().any(|g| [0, 1, 2, 3, 81, 83].contains(g)) {
            continue;
        }
        if let Some(f) = words.get(&'F') {
            feed = Some(*f);
        }
        let start = pos;
        let is_cycle = code == 81 || code == 83;
        let mut z_bottom = None;
        for (letter, k) in [('X', 0usize), ('Y', 1), ('Z', 2)] {
            if let Some(v) = words.get(&letter) {
                if is_cycle {
                    if k == 2 {
                        z_bottom = Some(*v);
                    } else {
                        pos[k] = *v;
                    }
                } else {
                    pos[k] = *v;
                }
            }
        }
        match code {
            0 | 1 => {
                let kind = if code == 0 { "G0" } else { "G1" };
                if code == 0 && (0..3).all(|k| !start[k].is_nan() && same(start[k], pos[k])) {
                    // zero-length rapid: dropped on both sides
                } else {
                    segs.push(Seg {
                        kind,
                        end: pos,
                        center: None,
                        feed: if code == 1 { feed } else { None },
                        cycle: None,
                    });
                }
            }
            2 | 3 => {
                let i = words.get(&'I').copied().unwrap_or(0.0);
                let j = words.get(&'J').copied().unwrap_or(0.0);
                let kind = if code == 2 { "G2" } else { "G3" };
                segs.push(Seg {
                    kind,
                    end: pos,
                    center: Some([start[0] + i, start[1] + j]),
                    feed,
                    cycle: None,
                });
            }
            _ => {
                let r = words.get(&'R').copied().unwrap_or(f64::NAN);
                let q = if code == 83 { words.get(&'Q').copied().unwrap_or(f64::NAN) } else { 0.0 };
                let zb = z_bottom.unwrap_or(pos[2]);
                let kind = if code == 81 { "G81" } else { "G83" };
                segs.push(Seg {
                    kind,
                    end: [pos[0], pos[1], zb],
                    center: None,
                    feed,
                    cycle: Some((r, q)),
                });
            }
        }
        motion = Some(code);
    }
    segs
}

fn describe(s: &Seg) -> String {
    format!("{} end={:?} center={:?} feed={:?} cycle={:?}", s.kind, s.end, s.center, s.feed, s.cycle)
}

#[test]
fn f1_plan_has_expected_structure() {
    let out = f1_output();
    let text = out.join("\n");
    assert_eq!(text.matches("M6").count(), 2, "two tool changes (T1, T2)");
    assert!(text.contains("T1 M6") && text.contains("T2 M6"));
    assert!(text.contains("G98 G81 X-26.000 Y0.000 Z-8.000 R5.000 F150"));
    assert!(text.contains("G98 G83 X26.000 Y0.000 Z-8.000 R5.000 Q2.000 F150"));
    assert_eq!(text.matches("G80").count(), 2, "G80 after each cycle");
    // Each cycle is followed by a Z retract to clearance, then M9 (spec 7.1, D-27).
    assert_eq!(text.matches("G80\nG0 Z25.000").count(), 2, "retract after each cycle");
    assert!(text.ends_with("G80\nG0 Z25.000\nM9\nM5\nM30"), "program end");
    assert!(out.first().unwrap().starts_with("G21 G90 G17 G94"));
    assert_eq!(out.last().unwrap(), "M30");
}

#[test]
fn f1_matches_golden() {
    let ours = parse(&f1_output());
    let golden = parse(&golden_lines());
    let n = ours.len().min(golden.len());
    if let Some(i) = (0..n).find(|&i| !seg_eq(&ours[i], &golden[i])) {
        panic!(
            "first difference at motion segment {i}:\n  output: {}\n  golden: {}\n(output has {} segments, golden has {})",
            describe(&ours[i]),
            describe(&golden[i]),
            ours.len(),
            golden.len()
        );
    }
    assert_eq!(
        ours.len(),
        golden.len(),
        "segment counts differ: output {} vs golden {}; extra output segments: {:?}",
        ours.len(),
        golden.len(),
        ours.iter().skip(golden.len()).map(describe).collect::<Vec<_>>()
    );
}
