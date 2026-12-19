//! Model faces for picking (spec 8.4, 4.5, D-81).
//!
//! A contour or pocket is picked by its floor face: a horizontal planar face. Its outer boundary
//! is the outline, and its inner boundaries are islands. A drill is picked by its hole face: a
//! vertical cylinder, whose centre is the point and whose lowest Z is the hole's bottom.
//!
//! Faces are numbered in the order of [`model_faces`]. The viewport's mesh triangles carry that
//! number (see [`triangle_faces`]), and the picking commands take it back.

use crate::edges::{chain_of, loop_vertices, model_edge_of, ModelEdge};
use crate::{CircleEdge, Solid};
use cadrum::{SurfaceKind, Tessellation};
use std::collections::HashMap;

/// A normal this close to vertical counts as vertical.
const VERTICAL: f64 = 1.0 - 1e-9;

/// What a face is, for picking.
#[derive(Debug, Clone, PartialEq)]
pub enum FaceKind {
    /// A horizontal plane at this Z.
    Floor(f64),
    /// A vertical cylinder: its axis as a centre in XY, and its radius.
    Hole(CircleEdge),
    /// Anything else. It cannot be picked for a depth.
    Other,
}

/// One model face: its kind, its Z range, and its boundary edges for picking.
#[derive(Debug, Clone)]
pub struct ModelFace {
    /// The B-rep face id, which the mesh's triangles carry.
    pub id: u64,
    pub kind: FaceKind,
    pub z_min: f64,
    pub z_max: f64,
    pub edges: Vec<ModelEdge>,
}

/// The faces of the solids, in the order the picking commands number them.
pub fn model_faces(solids: &[Solid]) -> Vec<ModelFace> {
    solids.iter().flat_map(|s| s.iter_face()).map(face_of).collect()
}

fn face_of(f: &cadrum::Face) -> ModelFace {
    let edges: Vec<ModelEdge> = f
        .iter_edge()
        .filter_map(|e| model_edge_of(e.approximation_segments(Tessellation::default())))
        .collect();
    let (z_min, z_max) = edges
        .iter()
        .flat_map(|e| e.points.iter().map(|p| p.z))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), z| (lo.min(z), hi.max(z)));
    // A plane's axis is its normal, and a cylinder's is its axis: both vertical for a floor or a
    // vertical hole.
    let kind = match f.surface() {
        Some(sf) if sf.axis_z.z.abs() > VERTICAL => match sf.kind {
            SurfaceKind::Plane => FaceKind::Floor(sf.origin.z),
            SurfaceKind::Cylinder { radius } => FaceKind::Hole(CircleEdge { centre: sf.origin, radius }),
            _ => FaceKind::Other,
        },
        _ => FaceKind::Other,
    };
    ModelFace { id: f.id(), kind, z_min, z_max, edges }
}

/// A floor's loops (see `floor_loops`).
pub type FloorLoops = (Vec<[f64; 3]>, Vec<Vec<[f64; 3]>>);

/// A floor's loops: the outline (its outer boundary, the largest loop) and the islands, as
/// `[x, y, bulge]` vertices in the model frame (spec 4.5). Fails for a face that is not a floor,
/// and for a boundary that is not made of horizontal lines and circular arcs.
pub fn floor_loops(face: &ModelFace) -> Result<FloorLoops, String> {
    if !matches!(face.kind, FaceKind::Floor(_)) {
        return Err("that face is not a horizontal flat face".into());
    }
    let edges = &face.edges;
    if edges.iter().any(|e| !e.pickable()) {
        return Err("the face has an edge that is not a horizontal line or circular arc, so it cannot make a loop".into());
    }
    let mut used = vec![false; edges.len()];
    let mut loops: Vec<Vec<[f64; 3]>> = Vec::new();
    for start in 0..edges.len() {
        if used[start] {
            continue;
        }
        let steps = chain_of(edges, start)?;
        for &(i, _) in &steps {
            used[i] = true;
        }
        loops.push(loop_vertices(edges, &steps)?);
    }
    if loops.is_empty() {
        return Err("the face has no boundary".into());
    }
    let areas: Vec<f64> = loops.iter().map(|l| shoelace(l).abs()).collect();
    let outer = (0..loops.len()).max_by(|&a, &b| areas[a].total_cmp(&areas[b])).expect("at least one loop");
    let outline = loops.remove(outer);
    Ok((outline, loops))
}

/// A hole's target: its centre in XY, its bottom Z, and its radius.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HoleTarget {
    pub centre: [f64; 2],
    pub bottom: f64,
    pub radius: f64,
}

/// The hole a cylindrical face belongs to. Its bottom is the lowest Z of the face, which is the
/// model bottom for a through hole and the floor for a blind hole (D-81).
pub fn hole_target(face: &ModelFace) -> Result<HoleTarget, String> {
    match &face.kind {
        FaceKind::Hole(c) => Ok(HoleTarget { centre: [c.centre.x, c.centre.y], bottom: face.z_min, radius: c.radius }),
        _ => Err("that face is not a vertical hole".into()),
    }
}

/// The face number of every triangle in a display mesh (`u32::MAX` for an unknown face).
pub fn triangle_faces(mesh: &cadrum::Mesh, faces: &[ModelFace]) -> Vec<u32> {
    let index: HashMap<u64, u32> = faces.iter().enumerate().map(|(i, f)| (f.id, i as u32)).collect();
    mesh.face_ids.iter().map(|id| index.get(id).copied().unwrap_or(u32::MAX)).collect()
}

/// Twice the signed area of a loop's vertices in XY. Bulges are ignored, which is enough to rank loops.
fn shoelace(l: &[[f64; 3]]) -> f64 {
    (0..l.len())
        .map(|i| {
            let a = l[i];
            let b = l[(i + 1) % l.len()];
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DVec3;

    /// A 40 × 20 block from Z -20 to 0 with a 10 mm through hole at the origin.
    fn holed_block() -> Vec<Solid> {
        let block = Solid::cube(DVec3::new(-20.0, -10.0, -20.0), DVec3::new(20.0, 10.0, 0.0));
        let hole = Solid::cylinder(5.0, DVec3::Z * 30.0).translate(DVec3::new(0.0, 0.0, -25.0));
        vec![(&block - &hole).build().unwrap()]
    }

    fn floor_at(faces: &[ModelFace], z: f64) -> &ModelFace {
        faces
            .iter()
            .find(|f| matches!(f.kind, FaceKind::Floor(v) if (v - z).abs() < 1e-9))
            .expect("a floor at that Z")
    }

    #[test]
    fn the_top_face_is_a_floor_with_a_rectangle_outline_and_a_round_island() {
        let faces = model_faces(&holed_block());
        let top = floor_at(&faces, 0.0);
        let (outline, islands) = floor_loops(top).unwrap();
        assert_eq!(outline.len(), 4, "the rectangle");
        assert_eq!(islands.len(), 1, "the hole is an island");
        assert!((shoelace(&outline).abs() - 800.0).abs() < 1e-6, "40 x 20");
    }

    #[test]
    fn the_hole_is_a_hole_with_its_centre_and_its_bottom() {
        let faces = model_faces(&holed_block());
        let hole = faces.iter().find(|f| matches!(f.kind, FaceKind::Hole(_))).expect("a hole face");
        let t = hole_target(hole).unwrap();
        assert!(t.centre[0].abs() < 1e-9 && t.centre[1].abs() < 1e-9);
        assert!((t.radius - 5.0).abs() < 1e-9);
        assert!((t.bottom + 20.0).abs() < 1e-9, "a through hole goes to the model bottom");
    }

    #[test]
    fn a_hole_is_not_a_floor_and_a_floor_is_not_a_hole() {
        let faces = model_faces(&holed_block());
        let hole = faces.iter().find(|f| matches!(f.kind, FaceKind::Hole(_))).unwrap();
        assert!(floor_loops(hole).is_err());
        assert!(hole_target(floor_at(&faces, 0.0)).is_err());
    }
}
