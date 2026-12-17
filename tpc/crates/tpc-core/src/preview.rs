//! Preview geometry for the viewport: the planner's event stream as line
//! segments, in program order. Each segment carries its feed and the index of
//! the planner point (block) it came from, so playback can time it and step
//! block by block. Arcs are chords. A drill cycle is a vertical cut to depth
//! and a retract. Units are mm.

use crate::ir::{shift_motion, ClPoint, Event, FeedMode, Motion};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seg {
    pub from: [f64; 3],
    pub to: [f64; 3],
    pub rapid: bool,
    /// Feed in mm/min. A rapid carries the rapid rate used for timing, not a programmed feed.
    pub feed: f64,
    /// Index of the planner point (block) this segment belongs to, counted from 0.
    pub block: u32,
}

const ARC_STEP: f64 = std::f64::consts::PI / 16.0;

/// Floats per segment in the packed buffer: from, to, feed, rapid flag, block.
pub const SEG_FLOATS: usize = 9;

/// Line segments for the program, in order. `rapid_feed` is the rate, in mm/min, used
/// for the timing of rapid moves.
pub fn preview(events: &[Event], rapid_feed: f64) -> Vec<Seg> {
    // Segments are drawn in the model frame, where the stock is. The planner's points are in their
    // setup's WCS, so each one is moved back by the origin of the setup that is selected (D-66).
    let mut cur = [f64::NAN; 3];
    let mut origin = [0.0; 3];
    let mut out = Vec::new();
    let mut block: u32 = 0;
    for ev in events {
        match ev {
            Event::ProgramStart { clearance_z, origin: o, .. } => {
                origin = *o;
                cur[2] = clearance_z + o[2];
            }
            Event::WorkOffset { origin: o, .. } => origin = *o,
            Event::Point(p) => {
                let model = ClPoint {
                    pos: [p.pos[0] + origin[0], p.pos[1] + origin[1], p.pos[2] + origin[2]],
                    motion: shift_motion(&p.motion, origin),
                    ..p.clone()
                };
                point(&model, &mut cur, block, rapid_feed, &mut out);
                block += 1;
            }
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

fn push(out: &mut Vec<Seg>, from: [f64; 3], to: [f64; 3], rapid: bool, feed: f64, block: u32) {
    if from.iter().chain(to.iter()).all(|v| v.is_finite()) && from != to {
        out.push(Seg { from, to, rapid, feed, block });
    }
}

fn point(p: &ClPoint, cur: &mut [f64; 3], block: u32, rapid_feed: f64, out: &mut Vec<Seg>) {
    let FeedMode::UnitsPerMin(feed) = p.feed;
    match &p.motion {
        Motion::Rapid => {
            let to = resolve(*cur, p.pos);
            push(out, *cur, to, true, rapid_feed, block);
            *cur = to;
        }
        Motion::Linear => {
            let to = resolve(*cur, p.pos);
            push(out, *cur, to, false, feed, block);
            *cur = to;
        }
        Motion::Arc { cw, center, .. } => {
            let to = resolve(*cur, p.pos);
            arc(*cur, to, *center, *cw, feed, block, out);
            *cur = to;
        }
        Motion::Cycle(c) => {
            let r = c.r_plane;
            let top = [c.xy[0], c.xy[1], r];
            let bottom = [c.xy[0], c.xy[1], c.z_bottom];
            if cur[0].is_finite() {
                push(out, *cur, top, true, rapid_feed, block);
            }
            push(out, top, bottom, false, c.feed, block);
            push(out, bottom, top, true, rapid_feed, block);
            // G98: the cycle returns to the initial point, which is the Z it had before the cycle.
            let initial = [c.xy[0], c.xy[1], cur[2]];
            push(out, top, initial, true, rapid_feed, block);
            *cur = initial;
        }
    }
}

fn arc(from: [f64; 3], to: [f64; 3], center: [f64; 3], cw: bool, feed: f64, block: u32, out: &mut Vec<Seg>) {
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
        push(out, prev, p, false, feed, block);
        prev = p;
    }
}

/// Binary layout for IPC (little-endian): u32 segment count, then `SEG_FLOATS` f32 per
/// segment in program order: from xyz, to xyz, feed (mm/min), rapid (1 or 0), block index.
pub fn pack(segs: &[Seg]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + 4 * SEG_FLOATS * segs.len());
    out.extend_from_slice(&(segs.len() as u32).to_le_bytes());
    for s in segs {
        for v in s.from.iter().chain(s.to.iter()) {
            out.extend_from_slice(&(*v as f32).to_le_bytes());
        }
        out.extend_from_slice(&(s.feed as f32).to_le_bytes());
        out.extend_from_slice(&(if s.rapid { 1.0f32 } else { 0.0 }).to_le_bytes());
        out.extend_from_slice(&(s.block as f32).to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{CannedCycle, CycleKind};

    fn point(motion: Motion, pos: [f64; 3], feed: f64) -> Event {
        Event::Point(ClPoint {
            setup: "S1".into(),
            pos,
            a_deg: None,
            motion,
            feed: FeedMode::UnitsPerMin(feed),
            op: "OP01".into(),
        })
    }

    fn f32_at(bytes: &[u8], slot: usize) -> f32 {
        f32::from_le_bytes(bytes[slot * 4..slot * 4 + 4].try_into().unwrap())
    }

    #[test]
    fn a_point_in_a_moved_setup_is_drawn_where_the_model_is() {
        let events = vec![
            Event::ProgramStart { clearance_z: 10.0, work_offset: 1, origin: [0.0; 3] },
            point(Motion::Rapid, [0.0, 0.0, 10.0], 0.0),
            Event::WorkOffset { number: 2, origin: [100.0, 50.0, 0.0] },
            // Machine coordinates in the second setup's WCS: model (10, 0, -2).
            point(Motion::Linear, [-90.0, -50.0, -2.0], 600.0),
        ];
        let segs = preview(&events, 3000.0);
        let last = segs.last().expect("a segment");
        assert_eq!(last.to, [10.0, 0.0, -2.0]);
        assert_eq!(last.from, [0.0, 0.0, 10.0], "the start is the model position the program had");
    }

    // The first move has no known start (X and Y are undefined before the program
    // moves), so it is not drawn. Every later move is.
    #[test]
    fn segments_keep_program_order_feed_and_block() {
        let events = vec![
            Event::ProgramStart { clearance_z: 10.0, work_offset: 1, origin: [0.0; 3] },
            point(Motion::Rapid, [0.0, 0.0, f64::NAN], 0.0),
            point(Motion::Linear, [10.0, 0.0, -2.0], 600.0),
            point(Motion::Linear, [10.0, 10.0, -2.0], 900.0),
            point(Motion::Rapid, [0.0, 0.0, 10.0], 0.0),
        ];
        let segs = preview(&events, 6000.0);
        let got: Vec<(bool, f64, u32)> = segs.iter().map(|s| (s.rapid, s.feed, s.block)).collect();
        assert_eq!(got, vec![(false, 600.0, 1), (false, 900.0, 2), (true, 6000.0, 3)]);
        assert_eq!(segs[1].from, segs[0].to);
    }

    #[test]
    fn a_cycle_cuts_at_its_feed_with_rapid_moves_either_side() {
        let cycle = Motion::Cycle(CannedCycle {
            kind: CycleKind::G81,
            xy: [5.0, 5.0],
            r_plane: 2.0,
            z_bottom: -4.0,
            peck: None,
            feed: 150.0,
        });
        let events = vec![
            Event::ProgramStart { clearance_z: 10.0, work_offset: 1, origin: [0.0; 3] },
            point(cycle, [5.0, 5.0, f64::NAN], 150.0),
        ];
        let segs = preview(&events, 3000.0);
        // No known start, so the rise to the R plane is not drawn. The plunge, the retract to
        // the R plane, and the G98 return to the initial Z (10) are.
        let got: Vec<(bool, f64)> = segs.iter().map(|s| (s.rapid, s.feed)).collect();
        assert_eq!(got, vec![(false, 150.0), (true, 3000.0), (true, 3000.0)]);
        assert_eq!(segs[2].to, [5.0, 5.0, 10.0]);
        assert!(segs.iter().all(|s| s.block == 0));
    }

    #[test]
    fn pack_writes_a_count_then_nine_floats_per_segment() {
        let segs = vec![
            Seg { from: [1.0, 2.0, 3.0], to: [4.0, 5.0, 6.0], rapid: false, feed: 400.0, block: 0 },
            Seg { from: [4.0, 5.0, 6.0], to: [7.0, 8.0, 9.0], rapid: true, feed: 6000.0, block: 1 },
        ];
        let bytes = pack(&segs);
        assert_eq!(bytes.len(), 4 + 4 * SEG_FLOATS * segs.len());
        assert_eq!(u32::from_le_bytes(bytes[0..4].try_into().unwrap()), 2);
        // Slot 0 is the count, so segment 1 starts at slot 1 + SEG_FLOATS.
        let base = 1 + SEG_FLOATS;
        assert_eq!(f32_at(&bytes, base), 4.0);
        assert_eq!(f32_at(&bytes, base + 5), 9.0);
        assert_eq!(f32_at(&bytes, base + 6), 6000.0);
        assert_eq!(f32_at(&bytes, base + 7), 1.0);
        assert_eq!(f32_at(&bytes, base + 8), 1.0);
        assert_eq!(f32_at(&bytes, 1 + 6), 400.0);
    }
}
