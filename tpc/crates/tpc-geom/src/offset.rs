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
    Ok(pocket_levels_sided(outer, islands, tool_radius, stepover, max_levels)?
        .into_iter()
        .map(|level| level.into_iter().map(|(pl, _)| pl).collect())
        .collect())
}

/// The side of a tool-centre loop that holds uncut material, which the tool cuts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Material {
    /// Inside the loop: a pocket island, or the part inside a contour.
    Inside,
    /// Outside the loop: the pocket wall, or a crescent between the wall and an island.
    Outside,
}

/// `pocket_levels`, with the uncut side of each loop. A crescent piece is cut
/// from the wall side, so it is `Outside` like the wall loop it came from.
pub fn pocket_levels_sided(
    outer: &Pline,
    islands: &[Pline],
    tool_radius: f64,
    stepover: f64,
    max_levels: usize,
) -> Result<Vec<Vec<(Pline, Material)>>, String> {
    levels_between(outer, tool_radius, stepover, max_levels, |d| {
        let mut out = Vec::new();
        for isl in islands {
            out.extend(offset_outward(isl, d)?);
        }
        Ok(out)
    })
}

/// Roughing levels from the outside of `outer` (a stock edge) toward `clearance` (the part, offset
/// by its finishing allowance). Level k is the stock edge inset by `tool_radius + k * stepover`,
/// cut where it does not enter the clearance, so the passes run from the outside edge inward. The
/// clearance is not offset again. Only the outer loops are returned: the clearance loops are cut by
/// the finishing contour (spec 4.5, D-87).
pub fn rough_levels(
    outer: &Pline,
    clearance: &[Pline],
    tool_radius: f64,
    stepover: f64,
    max_levels: usize,
) -> Result<Vec<Vec<(Pline, Material)>>, String> {
    let levels = levels_between(outer, tool_radius, stepover, max_levels, |_| Ok(clearance.to_vec()))?;
    Ok(levels
        .into_iter()
        .map(|l| l.into_iter().filter(|(_, m)| *m == Material::Outside).collect::<Vec<_>>())
        .filter(|l| !l.is_empty())
        .collect())
}

/// The level loop shared by pocketing and roughing: `islands_at(d)` gives the island loops of the
/// level whose offset is `d`.
fn levels_between(
    outer: &Pline,
    tool_radius: f64,
    stepover: f64,
    max_levels: usize,
    islands_at: impl Fn(f64) -> Result<Vec<Pline>, String>,
) -> Result<Vec<Vec<(Pline, Material)>>, String> {
    if stepover.is_nan() || stepover <= 0.0 {
        return Err("stepover must be positive".into());
    }
    let mut levels: Vec<Vec<(Pline, Material)>> = Vec::new();
    for k in 0..max_levels {
        let d = tool_radius + k as f64 * stepover;
        let mut regions: Vec<(Pline, Vec<Pline>)> = offset_inward(outer, d)?
            .into_iter()
            .map(|p| (p, Vec::new()))
            .collect();
        for ioff in islands_at(d)? {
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
        let mut loops = Vec::new();
        for (p, holes) in regions {
            loops.push((p, Material::Outside));
            loops.extend(holes.into_iter().map(|h| (h, Material::Inside)));
        }
        if loops.is_empty() {
            break;
        }
        levels.push(loops);
    }
    Ok(levels)
}

/// Orient a loop for cutting and choose its start vertex (spec 5.2, D-71).
///
/// Climb (the default) puts the material on the left of travel, which is climb
/// under M3 (clockwise spindle). That gives a counter-clockwise loop when the
/// material is inside, and a clockwise loop when it is outside. Conventional
/// reverses the direction. The start is the vertex with the largest x, and the
/// lowest y on a tie. This is a tie-breaker that makes the output deterministic.
pub fn orient_for_cut(pl: &Pline, material: Material, climb: bool) -> Result<Pline, String> {
    const TIE: f64 = 1e-9;
    let want_ccw = (material == Material::Inside) == climb;
    let is_ccw = match pl.orientation() {
        PlineOrientation::CounterClockwise => true,
        PlineOrientation::Clockwise => false,
        PlineOrientation::Open => return Err("cut orientation needs a closed loop".into()),
    };
    let mut work = pl.clone();
    if is_ccw != want_ccw {
        work.invert_direction_mut();
    }
    let mut verts: Vec<(f64, f64, f64)> = (0..work.vertex_count())
        .map(|i| {
            let v = work.at(i);
            (v.x, v.y, v.bulge)
        })
        .collect();
    let start = (1..verts.len()).fold(0, |best, i| {
        let (b, c) = (verts[best], verts[i]);
        if c.0 > b.0 + TIE || ((c.0 - b.0).abs() <= TIE && c.1 < b.1 - TIE) {
            i
        } else {
            best
        }
    });
    verts.rotate_left(start);
    closed_pline(&verts)
}

/// The vertex positions of a loop, in order.
pub fn vertex_points(pl: &Pline) -> Vec<[f64; 2]> {
    (0..pl.vertex_count())
        .map(|i| {
            let v = pl.at(i);
            [v.x, v.y]
        })
        .collect()
}

/// The same loop, starting at vertex `start`.
pub fn rotate_start(pl: &Pline, start: usize) -> Result<Pline, String> {
    let mut verts: Vec<(f64, f64, f64)> = (0..pl.vertex_count())
        .map(|i| {
            let v = pl.at(i);
            (v.x, v.y, v.bulge)
        })
        .collect();
    if start >= verts.len() {
        return Err("rotate_start: no such vertex".into());
    }
    verts.rotate_left(start);
    closed_pline(&verts)
}

/// A footprint's arcs are sampled so that each chord stays within this distance of its arc, in mm.
const ARC_CHORD_MM: f64 = 1e-3;

/// A closed loop's XY footprint as a dense polygon, so a point can be tested against a loop with
/// bulges (D-88). Arcs are sampled, so the test is exact to the sampling step.
pub struct Footprint {
    poly: Vec<[f64; 2]>,
}

impl Footprint {
    /// Build from `[x, y, bulge]` vertices (spec 4.5).
    pub fn new(verts: &[[f64; 3]]) -> Result<Self, String> {
        Self::from_pline(&closed_pline(&verts.iter().map(|v| (v[0], v[1], v[2])).collect::<Vec<_>>())?)
    }

    /// Build from a closed loop, such as an offset result.
    pub fn from_pline(pl: &Pline) -> Result<Self, String> {
        let (start, segs) = loop_segments(pl)?;
        let mut poly = vec![start];
        let mut from = start;
        for seg in segs {
            match seg {
                Seg2::Line { end } => {
                    poly.push(end);
                    from = end;
                }
                Seg2::Arc { end, center, cw } => {
                    let tau = std::f64::consts::TAU;
                    let r = ((from[0] - center[0]).powi(2) + (from[1] - center[1]).powi(2)).sqrt();
                    let a0 = (from[1] - center[1]).atan2(from[0] - center[0]);
                    let a1 = (end[1] - center[1]).atan2(end[0] - center[0]);
                    // Counter-clockwise sweeps are in [0, 2π), clockwise ones in (-2π, 0].
                    let ccw = (a1 - a0).rem_euclid(tau);
                    let sweep = if cw { ccw - tau } else { ccw };
                    // The chord of an angle step has a sagitta of r(1 - cos(step / 2)): keep it under ARC_CHORD_MM.
                    let max_step = 2.0 * (1.0 - ARC_CHORD_MM / r).clamp(-1.0, 1.0).acos();
                    let steps = ((sweep.abs() / max_step).ceil() as usize).max(8);
                    for k in 1..steps {
                        let a = a0 + sweep * k as f64 / steps as f64;
                        poly.push([center[0] + r * a.cos(), center[1] + r * a.sin()]);
                    }
                    poly.push(end);
                    from = end;
                }
            }
        }
        Ok(Self { poly })
    }

    /// The footprint's bounding box: (lowest x and y, highest x and y).
    pub fn bounds(&self) -> ([f64; 2], [f64; 2]) {
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for p in &self.poly {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        (lo, hi)
    }

    /// Whether `p` is inside the footprint, or within `tol` of its boundary.
    pub fn covers(&self, p: [f64; 2], tol: f64) -> bool {
        self.contains(p) || self.boundary_distance(p) <= tol
    }

    /// Whether `p` is strictly inside the footprint (crossing number on the sampled polygon).
    pub fn contains(&self, p: [f64; 2]) -> bool {
        let n = self.poly.len();
        let mut inside = false;
        let mut j = n - 1;
        for i in 0..n {
            let (a, b) = (self.poly[i], self.poly[j]);
            if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
                inside = !inside;
            }
            j = i;
        }
        inside
    }

    /// The distance from `p` to the footprint's boundary, in mm.
    pub fn boundary_distance(&self, p: [f64; 2]) -> f64 {
        let n = self.poly.len();
        (0..n)
            .map(|i| {
                let (a, b) = (self.poly[i], self.poly[(i + 1) % n]);
                let ab = [b[0] - a[0], b[1] - a[1]];
                let len2 = ab[0] * ab[0] + ab[1] * ab[1];
                let t = if len2 < 1e-18 { 0.0 } else { (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1]) / len2).clamp(0.0, 1.0) };
                let d = [a[0] + t * ab[0] - p[0], a[1] + t * ab[1] - p[1]];
                (d[0] * d[0] + d[1] * d[1]).sqrt()
            })
            .fold(f64::INFINITY, f64::min)
    }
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

    fn flat_loops() -> Vec<(Pline, Material)> {
        pocket_levels_sided(&f1_outer(), &[f1_island()], 3.0, 2.4, 10).unwrap().into_iter().flatten().collect()
    }

    #[test]
    fn climb_makes_pocket_walls_clockwise_and_islands_counter_clockwise() {
        // Under M3 climb puts the material on the left of travel (spec 5.2, D-71).
        for (pl, material) in flat_loops() {
            let climb = orient_for_cut(&pl, material, true).unwrap();
            let want = match material {
                Material::Outside => PlineOrientation::Clockwise,
                Material::Inside => PlineOrientation::CounterClockwise,
            };
            assert_eq!(climb.orientation(), want, "{material:?} loop");
        }
    }

    #[test]
    fn conventional_reverses_every_loop_and_keeps_its_area() {
        for (pl, material) in flat_loops() {
            let climb = orient_for_cut(&pl, material, true).unwrap();
            let conv = orient_for_cut(&pl, material, false).unwrap();
            assert_ne!(climb.orientation(), conv.orientation());
            // area() is signed, so compare magnitudes.
            let (a, b, c) = (climb.area().abs(), conv.area().abs(), pl.area().abs());
            assert!((a - b).abs() < 1e-9 * (1.0 + a) && (a - c).abs() < 1e-9 * (1.0 + a));
        }
    }

    #[test]
    fn the_start_does_not_depend_on_the_input_start_vertex() {
        // Largest x, then lowest y. The same loop given from two start vertices gives one result.
        let a = closed_pline(&[(-15.0, 10.0, 0.0), (15.0, 10.0, 0.0), (15.0, -10.0, 0.0), (-15.0, -10.0, 0.0)]).unwrap();
        let b = closed_pline(&[(15.0, 10.0, 0.0), (15.0, -10.0, 0.0), (-15.0, -10.0, 0.0), (-15.0, 10.0, 0.0)]).unwrap();
        let oa = orient_for_cut(&a, Material::Outside, true).unwrap();
        let ob = orient_for_cut(&b, Material::Outside, true).unwrap();
        let v0 = oa.at(0);
        assert!((v0.x - 15.0).abs() < 1e-9 && (v0.y + 10.0).abs() < 1e-9, "start {v0:?}");
        for i in 0..4 {
            let (x, y) = (oa.at(i).x, oa.at(i).y);
            assert!((x - ob.at(i).x).abs() < 1e-9 && (y - ob.at(i).y).abs() < 1e-9, "vertex {i}");
        }
    }
}

#[cfg(test)]
mod footprint_tests {
    use super::*;

    #[test]
    fn a_circle_footprint_covers_its_disc_and_its_edge_within_tolerance() {
        // Two half-circle arcs of radius 3 (D-88).
        let circle = Footprint::new(&[[3.0, 0.0, 1.0], [-3.0, 0.0, 1.0]]).unwrap();
        assert!(circle.covers([0.0, 0.0], 0.0), "the centre is inside");
        assert!(circle.covers([2.9, 0.0], 0.0), "a point inside the disc");
        assert!(circle.covers([0.0, -2.99], 0.0), "a point inside the disc, on the clockwise side");
        assert!(!circle.covers([3.5, 0.0], 0.0), "a point outside the disc");
        assert!(circle.covers([3.005, 0.0], 0.01), "a point 5 microns off the edge is on it within 0.01");
        assert!(!circle.covers([3.05, 0.0], 0.01), "a point 50 microns off the edge is not");
    }

    #[test]
    fn a_square_footprint_covers_its_inside_and_refuses_its_outside() {
        let sq = Footprint::new(&[[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]]).unwrap();
        assert!(sq.covers([0.5, -0.5], 0.0));
        assert!(!sq.covers([1.5, 0.0], 0.0));
        assert!(sq.covers([1.0, 0.0], 0.0), "an edge point is covered");
    }
}
