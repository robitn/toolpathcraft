//! Preview geometry for the viewport: the planner's event stream as line
//! segments. Rapids and cuts are separate. Arcs are chords. A drill cycle is a
//! vertical cut to depth and a retract. Units are mm.

use crate::ir::{ClPoint, Event, Motion};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seg {
    pub from: [f64; 3],
    pub to: [f64; 3],
    pub rapid: bool,
}

const ARC_STEP: f64 = std::f64::consts::PI / 16.0;

/// Line segments for the program, in order.
pub fn preview(events: &[Event]) -> Vec<Seg> {
    let mut cur = [f64::NAN; 3];
    let mut out = Vec::new();
    for ev in events {
        match ev {
            Event::ProgramStart { clearance_z } => cur[2] = *clearance_z,
            Event::Point(p) => point(p, &mut cur, &mut out),
            _ => {}
        }
    }
    out
}

fn resolve(cur: [f64; 3], target: [f64; 3]) -> [f64; 3] {
    let mut t = target;
    for k in 0..3 {
        if t[k].is_nan() {
            t[k] = cur[k];
        }
    }
    t
}

fn push(out: &mut Vec<Seg>, from: [f64; 3], to: [f64; 3], rapid: bool) {
    if from.iter().chain(to.iter()).all(|v| v.is_finite()) && from != to {
        out.push(Seg { from, to, rapid });
    }
}

fn point(p: &ClPoint, cur: &mut [f64; 3], out: &mut Vec<Seg>) {
    match &p.motion {
        Motion::Rapid => {
            let to = resolve(*cur, p.pos);
            push(out, *cur, to, true);
            *cur = to;
        }
        Motion::Linear => {
            let to = resolve(*cur, p.pos);
            push(out, *cur, to, false);
            *cur = to;
        }
        Motion::Arc { cw, center, .. } => {
            let to = resolve(*cur, p.pos);
            arc(*cur, to, *center, *cw, out);
            *cur = to;
        }
        Motion::Cycle(c) => {
            let r = c.r_plane;
            let top = [c.xy[0], c.xy[1], r];
            let bottom = [c.xy[0], c.xy[1], c.z_bottom];
            if cur[0].is_finite() {
                push(out, *cur, top, true);
            }
            push(out, top, bottom, false);
            push(out, bottom, top, true);
            // G98: the cycle returns to the initial point, which is the current Z.
            *cur = [c.xy[0], c.xy[1], cur[2]];
        }
    }
}

fn arc(from: [f64; 3], to: [f64; 3], center: [f64; 3], cw: bool, out: &mut Vec<Seg>) {
    if !from.iter().chain(to.iter()).all(|v| v.is_finite()) {
        return;
    }
    let a0 = (from[1] - center[1]).atan2(from[0] - center[0]);
    let a1 = (to[1] - center[1]).atan2(to[0] - center[0]);
    let tau = std::f64::consts::TAU;
    let sweep = if cw { (a0 - a1).rem_euclid(tau) } else { (a1 - a0).rem_euclid(tau) };
    let sign = if cw { -1.0 } else { 1.0 };
    let steps = ((sweep / ARC_STEP).ceil() as usize).max(2);
    let r = ((from[0] - center[0]).powi(2) + (from[1] - center[1]).powi(2)).sqrt();
    let mut prev = from;
    for k in 1..=steps {
        let t = k as f64 / steps as f64;
        let a = a0 + sign * sweep * t;
        let p = if k == steps {
            to
        } else {
            [
                center[0] + r * a.cos(),
                center[1] + r * a.sin(),
                from[2] + (to[2] - from[2]) * t,
            ]
        };
        push(out, prev, p, false);
        prev = p;
    }
}

/// Binary layout for IPC (little-endian): u32 cut count, u32 rapid count, then
/// f32[6] per cut segment, then f32[6] per rapid segment (from xyz, to xyz).
pub fn pack(segs: &[Seg]) -> Vec<u8> {
    let cuts: Vec<&Seg> = segs.iter().filter(|s| !s.rapid).collect();
    let rapids: Vec<&Seg> = segs.iter().filter(|s| s.rapid).collect();
    let mut out = Vec::with_capacity(8 + 24 * segs.len());
    out.extend_from_slice(&(cuts.len() as u32).to_le_bytes());
    out.extend_from_slice(&(rapids.len() as u32).to_le_bytes());
    for s in cuts.iter().chain(rapids.iter()) {
        for v in s.from.iter().chain(s.to.iter()) {
            out.extend_from_slice(&(*v as f32).to_le_bytes());
        }
    }
    out
}
