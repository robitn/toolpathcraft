//! Model edges for picking (spec 8.4, 4.5, 4.6; D-63).
//!
//! A milling loop is a closed chain of horizontal model edges. Its vertices are `[x, y, bulge]`
//! in the model frame, and each bulge applies to the segment that starts at its vertex (spec 4.5,
//! `offset.rs`). A line has bulge 0. A circular arc has bulge `tan(sweep / 4)`, with a sweep
//! counted counter-clockwise about +Z. An arc sweeping more than 180 degrees is split, because
//! one bulge covers at most 180 degrees (spec 14.4).
//!
//! A drill point is the centre of a horizontal circular edge (spec 4.6, check 3).

use crate::{circle_of, CircleEdge, DVec3, Solid};
use cadrum::Tessellation;
use std::f64::consts::PI;

/// Two edge ends are the same vertex when they lie this close, in mm.
const JOIN_MM: f64 = 1e-3;
/// Points within this Z spread count as one level. Only level edges can be picked.
const LEVEL_MM: f64 = 1e-4;
/// Points within this distance of a line count as straight, in mm.
const STRAIGHT_MM: f64 = 1e-6;

/// One model edge as sampled for display and picking. `points` run from the edge's start to its
/// end, and the end points are the edge's own vertices.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelEdge {
    pub points: Vec<DVec3>,
    pub circle: Option<CircleEdge>,
    /// All points share one Z.
    pub horizontal: bool,
}

impl ModelEdge {
    fn start(&self) -> DVec3 {
        self.points[0]
    }

    fn end(&self) -> DVec3 {
        self.points[self.points.len() - 1]
    }

    /// The edge starts and ends at one vertex (a full circle).
    fn closed(&self) -> bool {
        (self.start() - self.end()).length() < JOIN_MM
    }

    /// A line: every point lies on the chord from start to end.
    fn straight(&self) -> bool {
        let (a, b) = (self.start(), self.end());
        let ab = b - a;
        let len = ab.length();
        self.points.iter().all(|p| {
            if len < JOIN_MM {
                (*p - a).length() < STRAIGHT_MM
            } else {
                (*p - a).cross(ab).length() / len < STRAIGHT_MM
            }
        })
    }

    /// The edge can be a loop edge: horizontal, and a line or a circular arc.
    pub fn pickable(&self) -> bool {
        self.horizontal && (self.straight() || self.circle.is_some())
    }
}

/// Every edge of the solids, in the order the B-rep lists them. The index is the edge id that
/// the viewport and the picking commands use, so the order must stay the same for one model.
pub fn model_edges(solids: &[Solid]) -> Vec<ModelEdge> {
    solids
        .iter()
        .flat_map(|s| s.iter_edge())
        .filter_map(|e| model_edge_of(e.approximation_segments(Tessellation::default())))
        .collect()
}

/// One model edge from its sampled points, or `None` for an edge with fewer than two points.
pub(crate) fn model_edge_of(points: Vec<DVec3>) -> Option<ModelEdge> {
    if points.len() < 2 {
        return None;
    }
    let z0 = points[0].z;
    let horizontal = points.iter().all(|p| (p.z - z0).abs() < LEVEL_MM);
    let circle = circle_of(&points);
    Some(ModelEdge { points, circle, horizontal })
}

/// One step of a loop: an edge id, and whether the loop walks it from its end to its start.
pub type Step = (usize, bool);

/// The closed loop through edge `start`: the edges in walk order, starting with `start`. Only
/// horizontal edges take part. Fails when the loop is open, branches, or crosses itself, and when
/// an edge is not a line or a circular arc.
pub fn chain_of(edges: &[ModelEdge], start: usize) -> Result<Vec<Step>, String> {
    let first = edges.get(start).ok_or_else(|| format!("no model edge {start}"))?;
    if !first.pickable() {
        return Err("that edge is not a horizontal line or circular arc, so it cannot make a loop".into());
    }
    if first.closed() {
        return Ok(vec![(start, false)]);
    }
    let mut steps = vec![(start, false)];
    let mut at = first.end();
    let mut prev = start;
    loop {
        let mut next: Vec<Step> = Vec::new();
        for (i, e) in edges.iter().enumerate() {
            if i == prev || !e.horizontal {
                continue;
            }
            if (e.start() - at).length() < JOIN_MM {
                next.push((i, false));
            }
            if !e.closed() && (e.end() - at).length() < JOIN_MM {
                next.push((i, true));
            }
        }
        let (i, rev) = match next.as_slice() {
            [] => return Err("the loop is open: an edge end has no neighbour".into()),
            [one] => *one,
            _ => return Err("more than two edges meet at a vertex, so the loop branches".into()),
        };
        if i == start {
            if rev {
                return Err("the loop reverses at its first edge".into());
            }
            return Ok(steps);
        }
        if steps.iter().any(|(j, _)| *j == i) {
            return Err("the chain crosses itself".into());
        }
        steps.push((i, rev));
        at = if rev { edges[i].start() } else { edges[i].end() };
        prev = i;
    }
}

/// The loop's vertices as `[x, y, bulge]` (spec 4.5). Each arc is split so that no segment sweeps
/// more than 180 degrees.
pub fn loop_vertices(edges: &[ModelEdge], steps: &[Step]) -> Result<Vec<[f64; 3]>, String> {
    let mut out = Vec::new();
    for &(i, rev) in steps {
        let e = &edges[i];
        let pts: Vec<DVec3> = if rev {
            e.points.iter().rev().copied().collect()
        } else {
            e.points.clone()
        };
        let start = pts[0];
        match e.circle {
            None if e.straight() => out.push([start.x, start.y, 0.0]),
            None => return Err(format!("edge {i} is a curve that is not a line or circular arc")),
            Some(c) => {
                let sweep = signed_sweep(&pts, c.centre);
                // A loop takes at least three vertices (spec D-55), so a lone full circle is three
                // 120-degree arcs rather than two 180-degree ones.
                let by_limit = ((sweep.abs() / PI) - 1e-9).ceil().max(1.0) as usize;
                let pieces = if e.closed() { by_limit.max(3) } else { by_limit };
                let step = sweep / pieces as f64;
                let v0 = start - c.centre;
                for k in 0..pieces {
                    let p = if k == 0 { start } else { c.centre + rotate_z(v0, step * k as f64) };
                    out.push([p.x, p.y, (step / 4.0).tan()]);
                }
            }
        }
    }
    if out.len() < 3 {
        return Err("a loop needs at least three vertices".into());
    }
    Ok(out)
}

/// The centre of a horizontal circular edge, in the model frame, as `(x, y)`. Fails for any other
/// edge.
pub fn drill_point(edges: &[ModelEdge], id: usize) -> Result<(f64, f64), String> {
    let e = edges.get(id).ok_or_else(|| format!("no model edge {id}"))?;
    match (e.horizontal, e.circle) {
        (true, Some(c)) => Ok((c.centre.x, c.centre.y)),
        _ => Err("a drill point is picked on a horizontal circle".into()),
    }
}

/// Total sweep of the points about +Z around `centre`, counter-clockwise positive.
fn signed_sweep(pts: &[DVec3], centre: DVec3) -> f64 {
    pts.windows(2)
        .map(|w| {
            let a = w[0] - centre;
            let b = w[1] - centre;
            a.x.mul_add(b.y, -a.y * b.x).atan2(a.dot(b))
        })
        .sum()
}

fn rotate_z(v: DVec3, t: f64) -> DVec3 {
    let (s, c) = t.sin_cos();
    DVec3::new(v.x * c - v.y * s, v.x * s + v.y * c, v.z)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::f1_standin_part;

    fn edges() -> Vec<ModelEdge> {
        model_edges(&f1_standin_part().expect("F1 stand-in"))
    }

    /// The top outline of the F1 stand-in boss: its top face at the highest Z.
    fn top_edge(edges: &[ModelEdge]) -> usize {
        let top = edges.iter().flat_map(|e| e.points.iter()).map(|p| p.z).fold(f64::MIN, f64::max);
        edges
            .iter()
            .position(|e| e.horizontal && (e.start().z - top).abs() < 1e-3 && e.pickable())
            .expect("a pickable edge on the top face")
    }

    #[test]
    fn top_loop_closes_and_each_vertex_lies_on_an_edge() {
        let es = edges();
        let start = top_edge(&es);
        let steps = chain_of(&es, start).expect("closed top loop");
        let vs = loop_vertices(&es, &steps).expect("vertices");
        assert!(vs.len() >= 3);
        let top = es[start].start().z;
        for v in &vs {
            let p = DVec3::new(v[0], v[1], top);
            let d = es
                .iter()
                .map(|e| {
                    // Distance from the vertex to the edge's sampled polyline.
                    e.points.windows(2).map(|w| seg_dist(p, w[0], w[1])).fold(f64::INFINITY, f64::min)
                })
                .fold(f64::INFINITY, f64::min);
            assert!(d < 0.01, "vertex {v:?} is {d} mm from the nearest edge");
        }
    }

    #[test]
    fn corner_arcs_have_the_quarter_circle_bulge() {
        let es = edges();
        let steps = chain_of(&es, top_edge(&es)).unwrap();
        let vs = loop_vertices(&es, &steps).unwrap();
        let quarter = (PI / 8.0).tan();
        let arcs = vs.iter().filter(|v| v[2].abs() > 1e-9).count();
        assert!(arcs >= 1, "the R5 corners are arcs");
        for v in vs.iter().filter(|v| v[2].abs() > 1e-9) {
            assert!((v[2].abs() - quarter).abs() < 1e-6, "bulge {} is not a 90 degree arc", v[2]);
        }
    }

    #[test]
    fn reversed_walk_flips_the_bulge_sign() {
        let es = edges();
        let steps = chain_of(&es, top_edge(&es)).unwrap();
        let forward = loop_vertices(&es, &steps).unwrap();
        let back: Vec<Step> = steps.iter().rev().map(|&(i, r)| (i, !r)).collect();
        let reverse = loop_vertices(&es, &back).unwrap();
        let sum_f: f64 = forward.iter().map(|v| v[2]).sum();
        let sum_r: f64 = reverse.iter().map(|v| v[2]).sum();
        assert!(sum_f.signum() != sum_r.signum() || sum_f.abs() < 1e-9, "walk direction flips the sweep");
    }

    #[test]
    fn a_full_circle_is_three_arcs_so_the_loop_has_three_vertices() {
        let circle = ModelEdge {
            points: (0..=8).map(|k| {
                let t = 2.0 * PI * k as f64 / 8.0;
                DVec3::new(5.0 * t.cos(), 5.0 * t.sin(), 3.0)
            }).collect(),
            circle: Some(CircleEdge { centre: DVec3::new(0.0, 0.0, 3.0), radius: 5.0 }),
            horizontal: true,
        };
        assert!(circle.closed());
        let vs = loop_vertices(std::slice::from_ref(&circle), &[(0, false)]).unwrap();
        assert_eq!(vs.len(), 3, "a full circle is three 120 degree arcs");
        let expected = (PI / 6.0).tan();
        for v in &vs {
            assert!((v[2] - expected).abs() < 1e-9, "bulge {} is not tan(30 degrees)", v[2]);
        }
    }

    #[test]
    fn an_open_chain_is_refused() {
        let line = |a: [f64; 3], b: [f64; 3]| ModelEdge {
            points: vec![DVec3::from(a), DVec3::from(b)],
            circle: None,
            horizontal: true,
        };
        let es = vec![line([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]), line([1.0, 0.0, 0.0], [1.0, 1.0, 0.0])];
        assert!(chain_of(&es, 0).unwrap_err().contains("open"));
    }

    fn seg_dist(p: DVec3, a: DVec3, b: DVec3) -> f64 {
        let ab = b - a;
        let t = ((p - a).dot(ab) / ab.length_squared().max(1e-18)).clamp(0.0, 1.0);
        (a + ab * t - p).length()
    }
}
