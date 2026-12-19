//! F1 golden comparison (spec 11.2). Both programs are parsed into motion
//! segments with modal state, then reduced to the cut shape:
//!
//! * every feed move that changes XY is a directed piece at its Z level, with
//!   its feed. Arcs are broken at fixed 15° angles, so a circle written as two
//!   half-circles and the same circle written as three 120° arcs give the same
//!   pieces;
//! * drill cycles (G81/G83) are compared by their parameters.
//!
//! Not compared: rapids, plunges, the start point of a loop, the order of
//! pieces, the header, footer, M-codes, tool numbers, and G80 placement. The
//! order is a golden choice (D-71), and the cut is the same in any order.

use std::collections::HashMap;
use std::f64::consts::TAU;
use std::path::PathBuf;
use tpc_core::plan::plan;
use tpc_core::project::load_project;
use tpc_post::{emit, Dialect};

/// Arcs are broken at multiples of this angle, measured from the X axis.
const ARC_STEP_DEG: f64 = 15.0;
/// Position and Z tolerance in mm.
const TOL: f64 = 1e-3;

fn f1_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata/f1")
}

fn f1_output() -> Vec<String> {
    let mut lp = load_project(&f1_dir().join("f1.tpc")).expect("F1 project loads");
    // The F1 file predates D-81; its stored depths become picked floors (test-side, in memory).
    tpc_core::project::carry_legacy_depths(&mut lp.project);
    let tools = lp.tools.clone();
    let events = plan(&lp.project, &tools, None).expect("F1 plans");
    emit(&events, &lp.profile, &Dialect::centroid_cnc12()).expect("F1 emits")
}

fn golden_lines() -> Vec<String> {
    let text = std::fs::read_to_string(f1_dir().join("F1-golden.nc")).expect("golden exists");
    text.lines().map(|s| s.to_string()).collect()
}

#[derive(Debug, Clone, PartialEq)]
struct Seg {
    kind: &'static str,
    /// Position before the move.
    start: [f64; 3],
    end: [f64; 3],
    center: Option<[f64; 2]>,
    feed: Option<f64>,
    /// Canned cycle: (R, Q). Q is 0 for G81.
    cycle: Option<(f64, f64)>,
}

/// One directed piece of cut at a Z level.
#[derive(Debug, Clone, PartialEq)]
struct Piece {
    z: f64,
    p: [f64; 2],
    q: [f64; 2],
    /// Arc centre, or None for a line.
    c: Option<[f64; 2]>,
    /// Counter-clockwise (G3). Always false for lines.
    ccw: bool,
    feed: Option<f64>,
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
                if is_cycle && k == 2 {
                    z_bottom = Some(*v);
                } else {
                    pos[k] = *v;
                }
            }
        }
        match code {
            0 | 1 => {
                let kind = if code == 0 { "G0" } else { "G1" };
                segs.push(Seg {
                    kind,
                    start,
                    end: pos,
                    center: None,
                    feed: if code == 1 { feed } else { None },
                    cycle: None,
                });
            }
            2 | 3 => {
                let i = words.get(&'I').copied().unwrap_or(0.0);
                let j = words.get(&'J').copied().unwrap_or(0.0);
                let kind = if code == 2 { "G2" } else { "G3" };
                segs.push(Seg {
                    kind,
                    start,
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
                    start,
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

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < TOL && (a[1] - b[1]).abs() < TOL
}

/// Breaks an arc from `p` to `q` about `c` at the fixed angle grid. The pieces
/// run in the direction of travel.
fn arc_pieces(z: f64, p: [f64; 2], q: [f64; 2], c: [f64; 2], ccw: bool, feed: Option<f64>) -> Vec<Piece> {
    let r = dist(p, c);
    let dir = if ccw { 1.0 } else { -1.0 };
    let a0 = (p[1] - c[1]).atan2(p[0] - c[0]);
    // A circle has equal ends and sweeps a full turn.
    let sweep = if dist(p, q) < TOL {
        TAU
    } else {
        let a1 = (q[1] - c[1]).atan2(q[0] - c[0]);
        (dir * (a1 - a0)).rem_euclid(TAU)
    };
    let step = ARC_STEP_DEG.to_radians();
    let mut breaks: Vec<(f64, f64)> = Vec::new(); // (travel angle, absolute angle)
    for k in -40i32..=40 {
        let theta = k as f64 * step;
        let t = (dir * (theta - a0)).rem_euclid(TAU);
        if t > 1e-6 && t < sweep - 1e-6 {
            breaks.push((t, theta));
        }
    }
    breaks.sort_by(|a, b| a.0.partial_cmp(&b.0).expect("finite angles"));
    // The grid holds both 0 and 2π, which are one break point.
    breaks.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-6);
    let mut pts = vec![p];
    for (_, theta) in breaks {
        let pt = [c[0] + r * theta.cos(), c[1] + r * theta.sin()];
        // A grid point on an end is that end, not a new break (the written end is rounded).
        if !near(pt, p) && !near(pt, q) {
            pts.push(pt);
        }
    }
    pts.push(q);
    pts.windows(2)
        .map(|w| Piece { z, p: w[0], q: w[1], c: Some(c), ccw, feed })
        .collect()
}

/// The cut shape: XY cutting moves only. Rapids and plunges (moves with no XY
/// change) are not cuts in this sense and are left out.
fn cut_pieces(segs: &[Seg]) -> Vec<Piece> {
    let mut out = Vec::new();
    for s in segs {
        let (sx, sy, ex, ey) = (s.start[0], s.start[1], s.end[0], s.end[1]);
        if [sx, sy, ex, ey].iter().any(|v| v.is_nan()) {
            continue;
        }
        let z = s.end[2];
        let (p, q) = ([sx, sy], [ex, ey]);
        match (s.kind, s.center) {
            ("G1", _) => {
                if dist(p, q) < TOL {
                    continue;
                }
                out.push(Piece { z, p, q, c: None, ccw: false, feed: s.feed });
            }
            ("G2", Some(c)) => out.extend(arc_pieces(z, p, q, c, false, s.feed)),
            ("G3", Some(c)) => out.extend(arc_pieces(z, p, q, c, true, s.feed)),
            _ => {}
        }
    }
    join_lines(out)
}

/// Joins consecutive line pieces that lie on one line, run the same way, and
/// share Z and feed. A straight edge that is written in two parts, such as the
/// contour's right side split at Y 0, then compares as one piece.
fn join_lines(pieces: Vec<Piece>) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    for p in pieces {
        if let Some(last) = out.last_mut() {
            let (d1, d2) = ([last.q[0] - last.p[0], last.q[1] - last.p[1]], [p.q[0] - p.p[0], p.q[1] - p.p[1]]);
            let len1 = dist(last.p, last.q);
            let cross = d1[0] * d2[1] - d1[1] * d2[0];
            let same_way = d1[0] * d2[0] + d1[1] * d2[1] > 0.0;
            if last.c.is_none()
                && p.c.is_none()
                && near(last.q, p.p)
                && (last.z - p.z).abs() < TOL
                && feed_eq(last.feed, p.feed)
                && same_way
                && cross.abs() / len1 < TOL
            {
                last.q = p.q;
                continue;
            }
        }
        out.push(p);
    }
    out
}

fn feed_eq(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => (x - y).abs() < 1e-6,
        _ => false,
    }
}

fn piece_eq(a: &Piece, b: &Piece) -> bool {
    (a.z - b.z).abs() < TOL
        && near(a.p, b.p)
        && near(a.q, b.q)
        && a.ccw == b.ccw
        && match (a.c, b.c) {
            (None, None) => true,
            (Some(x), Some(y)) => near(x, y),
            _ => false,
        }
        && feed_eq(a.feed, b.feed)
}

/// Greedy matching. Returns the indices of `a` and of `b` that have no partner.
fn unmatched<T>(a: &[T], b: &[T], eq: impl Fn(&T, &T) -> bool) -> (Vec<usize>, Vec<usize>) {
    let mut used = vec![false; b.len()];
    let mut only_a = Vec::new();
    for (i, x) in a.iter().enumerate() {
        match (0..b.len()).find(|&j| !used[j] && eq(x, &b[j])) {
            Some(j) => used[j] = true,
            None => only_a.push(i),
        }
    }
    let only_b = (0..b.len()).filter(|&j| !used[j]).collect();
    (only_a, only_b)
}

fn compare<T: std::fmt::Debug>(label: &str, a: &[T], b: &[T], eq: impl Fn(&T, &T) -> bool, out: &mut Vec<String>) {
    let (only_a, only_b) = unmatched(a, b, eq);
    if only_a.is_empty() && only_b.is_empty() {
        return;
    }
    out.push(format!("{label}: {} only in output, {} only in golden", only_a.len(), only_b.len()));
    for &i in only_a.iter().take(5) {
        out.push(format!("  output only: {:?}", a[i]));
    }
    for &j in only_b.iter().take(5) {
        out.push(format!("  golden only: {:?}", b[j]));
    }
}

/// Empty when the cut shape and the drill cycles of `ours` match `golden`.
fn shape_problems(ours: &[Seg], golden: &[Seg]) -> Vec<String> {
    let mut out = Vec::new();
    compare("cut pieces", &cut_pieces(ours), &cut_pieces(golden), piece_eq, &mut out);
    let oc: Vec<Seg> = ours.iter().filter(|s| s.cycle.is_some()).cloned().collect();
    let gc: Vec<Seg> = golden.iter().filter(|s| s.cycle.is_some()).cloned().collect();
    compare("drill cycles", &oc, &gc, seg_eq, &mut out);
    out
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
    let problems = shape_problems(&ours, &golden);
    assert!(problems.is_empty(), "cut shape differs from golden:\n{}", problems.join("\n"));
}

/// Compares the cut shape of any posted file with the golden. Run with
/// `F1_COMPARE_FILE=/path/to/file.nc cargo test -p tpc-post --test golden_f1 -- --ignored --nocapture`.
#[test]
#[ignore]
fn f1_compare_posted_file() {
    let path = std::env::var("F1_COMPARE_FILE").expect("set F1_COMPARE_FILE to the posted file");
    let text = std::fs::read_to_string(&path).expect("posted file reads");
    let lines: Vec<String> = text.lines().map(|s| s.to_string()).collect();
    let problems = shape_problems(&parse(&lines), &parse(&golden_lines()));
    assert!(problems.is_empty(), "{path}: cut shape differs from golden:\n{}", problems.join("\n"));
    println!("{path}: cut shape matches the golden");
}
