//! 2D offsets and pocket levels (spec Section 5.2). Units are mm.
//!
//! Loops are closed `cavalier_contours` polylines. A vertex's bulge is
//! `tan(sweep / 4)`, so |bulge| <= 1 (sweep <= 180 degrees, spec D-5 / 14.4).
//! Positive bulge is counter-clockwise.
//!
//! Sign convention used here (cavalier_contours): a positive offset moves a
//! counter-clockwise loop inward and a clockwise loop outward.

use cavalier_contours::polyline::{
    seg_arc_radius_and_center, BooleanOp, BooleanResultInfo, PlineOrientation, PlineSource,
    PlineSourceMut, Polyline,
};

pub type Pline = Polyline<f64>;

/// One segment of a closed loop, in the order the loop is traversed.
#[derive(Debug, Clone, PartialEq)]
pub enum Seg2 {
    Line { end: [f64; 2] },
    Arc { end: [f64; 2], center: [f64; 2], cw: bool },
}

/// Build a closed polyline from `(x, y, bulge)` vertices. The bulge of each
/// vertex applies to the segment that starts at that vertex.
pub fn closed_pline(verts: &[(f64, f64, f64)]) -> Result<Pline, String> {
    if verts.len() < 2 {
        return Err("a loop needs at least two vertices".into());
    }
    for &(x, y, b) in verts {
        if !(x.is_finite() && y.is_finite() && b.is_finite()) {
            return Err("loop vertex is not finite".into());
        }
        if b.abs() > 1.0 + 1e-12 {
            return Err(format!(
                "bulge {b} is outside [-1, 1]: a single segment may sweep at most 180 degrees (D-5)"
            ));
        }
    }
    let mut pl = Polyline::new_closed();
    for &(x, y, b) in verts {
        pl.add(x, y, b);
    }
    Ok(pl)
}

/// Segments of a closed loop, starting at vertex 0. The last segment returns
/// to the start point.
pub fn loop_segments(pl: &Pline) -> Result<([f64; 2], Vec<Seg2>), String> {
    if !pl.is_closed() {
        return Err("expected a closed loop".into());
    }
    let n = pl.vertex_count();
    let start = pl.at(0);
    let mut segs = Vec::with_capacity(n);
    for i in 0..n {
        let v1 = pl.at(i);
        let v2 = pl.at((i + 1) % n);
        let end = [v2.x, v2.y];
        if v1.bulge.abs() < 1e-12 {
            segs.push(Seg2::Line { end });
        } else {
            if v1.bulge.abs() > 1.0 + 1e-9 {
                return Err("arc sweep over 180 degrees must be split before emission".into());
            }
            let (_radius, center) = seg_arc_radius_and_center(v1, v2);
            segs.push(Seg2::Arc {
                end,
                center: [center.x, center.y],
                cw: v1.bulge < 0.0,
            });
        }
    }
    Ok(([start.x, start.y], segs))
}

/// Offset a closed loop toward its interior by `d` (d >= 0).
pub fn offset_inward(pl: &Pline, d: f64) -> Result<Vec<Pline>, String> {
    match pl.orientation() {
        PlineOrientation::CounterClockwise => Ok(pl.parallel_offset(d)),
        PlineOrientation::Clockwise => Ok(pl.parallel_offset(-d)),
        PlineOrientation::Open => Err("offset needs a closed loop".into()),
    }
}

/// Offset a closed loop toward its exterior by `d` (d >= 0).
pub fn offset_outward(pl: &Pline, d: f64) -> Result<Vec<Pline>, String> {
    match pl.orientation() {
        PlineOrientation::CounterClockwise => Ok(pl.parallel_offset(-d)),
        PlineOrientation::Clockwise => Ok(pl.parallel_offset(d)),
        PlineOrientation::Open => Err("offset needs a closed loop".into()),
    }
}

/// Tool-centre loops for a pocket, grouped by offset level (spec 5.2).
///
/// `outer` is the pocket wall (counter-clockwise). `islands` are the material
/// islands (clockwise). Level `k` is the region `k * stepover` further inside,
/// with the tool radius included. Each level lists its loops in emission order:
/// an outer loop followed by the island loops it contains.
///
/// Levels stop when nothing is left. Loops are not dropped for being narrow.
/// The spec's narrow-loop reject (Section 6.1) is not applied here; see the
/// M1 notes. Where an island cuts an offset loop, the level is the boolean
/// result of that loop minus the island. That case does not support two
/// islands on one level, and returns an error.
pub fn pocket_levels(
    outer: &Pline,
    islands: &[Pline],
    tool_radius: f64,
    stepover: f64,
    max_levels: usize,
) -> Result<Vec<Vec<Pline>>, String> {
    if stepover.is_nan() || stepover <= 0.0 {
        return Err("stepover must be positive".into());
    }
    let mut levels: Vec<Vec<Pline>> = Vec::new();
    for k in 0..max_levels {
        let d = tool_radius + k as f64 * stepover;
        let mut regions: Vec<(Pline, Vec<Pline>)> = offset_inward(outer, d)?
            .into_iter()
            .map(|p| (p, Vec::new()))
            .collect();
        for isl in islands {
            for ioff in offset_outward(isl, d)? {
                let mut next: Vec<(Pline, Vec<Pline>)> = Vec::new();
                for (p, mut holes) in regions {
                    let r = p.boolean(&ioff, BooleanOp::Not);
                    match r.result_info {
                        BooleanResultInfo::Pline1InsidePline2 => {
                            // The region lies entirely inside the island: removed.
                        }
                        BooleanResultInfo::Pline2InsidePline1 => {
                            holes.push(ioff.clone());
                            next.push((p, holes));
                        }
                        BooleanResultInfo::Disjoint => next.push((p, holes)),
                        BooleanResultInfo::Intersected => {
                            if !holes.is_empty() {
                                return Err(
                                    "an island overlaps a pocket level that already has an island (not in M1)"
                                        .into(),
                                );
                            }
                            for piece in r.pos_plines {
                                next.push((piece.pline, Vec::new()));
                            }
                        }
                        other => {
                            return Err(format!("pocket boolean failed: {other:?}"));
                        }
                    }
                }
                regions = next;
            }
        }
        let mut loops = Vec::new();
        for (p, holes) in regions {
            loops.push(p);
            loops.extend(holes);
        }
        if loops.is_empty() {
            break;
        }
        levels.push(loops);
    }
    Ok(levels)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f1_outer() -> Pline {
        closed_pline(&[(15.0, -10.0, 0.0), (15.0, 10.0, 0.0), (-15.0, 10.0, 0.0), (-15.0, -10.0, 0.0)])
            .unwrap()
    }

    fn f1_island() -> Pline {
        closed_pline(&[(3.0, 0.0, -1.0), (-3.0, 0.0, -1.0)]).unwrap()
    }

    fn bbox_half(pl: &Pline) -> (f64, f64) {
        let (mut mx, mut my) = (0.0f64, 0.0f64);
        for i in 0..pl.vertex_count() {
            let v = pl.at(i);
            mx = mx.max(v.x.abs());
            my = my.max(v.y.abs());
        }
        (mx, my)
    }

    #[test]
    fn a_nan_zero_or_negative_stepover_is_refused() {
        for step in [f64::NAN, 0.0, -2.4] {
            let err = pocket_levels(&f1_outer(), &[f1_island()], 3.0, step, 10).unwrap_err();
            assert!(err.contains("stepover must be positive"), "{step}: {err}");
        }
    }

    #[test]
    fn f1_level0_is_outer_rect_and_island_circle() {
        let levels = pocket_levels(&f1_outer(), &[f1_island()], 3.0, 2.4, 10).unwrap();
        let l0 = &levels[0];
        assert_eq!(l0.len(), 2, "level 0: outer loop then island loop");
        // Outer tool-centre rectangle: half sizes (12, 7), start at (12, -7).
        let v0 = l0[0].at(0);
        assert!((v0.x - 12.0).abs() < 1e-9 && (v0.y + 7.0).abs() < 1e-9, "start {v0:?}");
        assert_eq!(bbox_half(&l0[0]), (12.0, 7.0));
        // Island loop: two vertices at (+-6, 0) joined by 180-degree arcs (radius 6).
        assert_eq!(bbox_half(&l0[1]), (6.0, 0.0));
    }

    #[test]
    fn f1_level1_is_two_crescents_and_nothing_after() {
        // Finding for the owner (Section 11.2 vs. Section 5.2): the offset outer
        // rectangle (9.6 x 4.6) and island circle (r 8.4) overlap, leaving two
        // crescent-shaped loops. The golden program has no such loops.
        let levels = pocket_levels(&f1_outer(), &[f1_island()], 3.0, 2.4, 10).unwrap();
        assert_eq!(levels.len(), 2, "levels 0 and 1 only");
        assert_eq!(levels[1].len(), 2, "two crescent loops at level 1");
        for c in &levels[1] {
            assert!(c.area() > 0.0);
        }
    }
}
