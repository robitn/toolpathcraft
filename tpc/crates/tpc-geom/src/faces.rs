//! Model faces for picking (spec 8.4, 4.5, D-81).
//!
//! A contour or pocket is picked by its floor face: a horizontal planar face. Its outer boundary
//! is the outline, and its inner boundaries are islands. A drill is picked by its hole face: a
//! vertical cylinder, whose centre is the point and whose lowest Z is the hole's bottom.
//!
//! Faces are numbered in the order of [`model_faces`]. The viewport's mesh triangles carry that
//! number (see [`triangle_faces`]), and the picking commands take it back.

use crate::edges::{chain_of, loop_vertices, model_edge_of, ModelEdge};
use crate::offset::Footprint;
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

/// How close a point must be to an island's footprint to count as on it, in mm (D-88).
const ISLAND_TOL: f64 = 0.01;

/// The top Z of the island whose outline is `island` (`[x, y, bulge]`), above the floor at `bottom`
/// (D-88): the highest model face above the floor whose every edge point lies in the island's
/// footprint. The island's walls and top qualify, and so does anything else standing on the floor
/// inside it. `None` when no face qualifies.
pub fn island_top(faces: &[ModelFace], island: &[[f64; 3]], bottom: f64) -> Result<Option<f64>, String> {
    let footprint = Footprint::new(island)?;
    let mut top: Option<f64> = None;
    for f in faces {
        if f.z_max <= bottom + ISLAND_TOL || f.edges.is_empty() {
            continue;
        }
        let inside = f.edges.iter().flat_map(|e| e.points.iter()).all(|p| footprint.covers([p.x, p.y], ISLAND_TOL));
        if inside {
            top = Some(top.map_or(f.z_max, |t| t.max(f.z_max)));
        }
    }
    Ok(top)
}

/// A floor face picked for a contour or pocket (D-81, D-88), as the planner takes it.
#[derive(Debug, Clone, PartialEq)]
pub struct FloorParts {
    /// The floor's Z.
    pub bottom: f64,
    /// The face's outer boundary, `[x, y, bulge]`.
    pub outline: Vec<[f64; 3]>,
    /// The raised islands: inner loops with material standing above the floor inside them.
    pub islands: Vec<Vec<[f64; 3]>>,
    /// The top Z of each island, parallel to `islands`.
    pub island_tops: Vec<f64>,
    /// No raised wall stands on the outline, so the outside is open and the clear may run to the stock edge.
    pub outline_open: bool,
}

/// A floor face's parts (D-88). An inner loop with no material above the floor inside it is a hole,
/// a void below the floor, so it is not an island: the tool may pass over it.
pub fn floor_parts(faces: &[ModelFace], f: &ModelFace) -> Result<FloorParts, String> {
    let FaceKind::Floor(bottom) = f.kind else {
        return Err("that face is not a horizontal flat face; pick a floor".into());
    };
    let (outline, loops) = floor_loops(f)?;
    let mut islands = Vec::new();
    let mut island_tops = Vec::new();
    for lp in loops {
        if let Some(top) = island_top(faces, &lp, bottom)? {
            islands.push(lp);
            island_tops.push(top);
        }
    }
    let outline_open = !outline_is_walled(faces, &outline, bottom)?;
    Ok(FloorParts { bottom, outline, islands, island_tops, outline_open })
}

/// Whether a raised wall stands on the outline (D-88): a face above the floor all of whose edge
/// points lie on the outline, within `ISLAND_TOL`. A pocket's wall is one. The outer side of a
/// surround, which drops away from the floor, is not.
pub fn outline_is_walled(faces: &[ModelFace], outline: &[[f64; 3]], bottom: f64) -> Result<bool, String> {
    let footprint = Footprint::new(outline)?;
    Ok(faces.iter().any(|f| {
        f.z_max > bottom + ISLAND_TOL
            && !f.edges.is_empty()
            && f.edges.iter().flat_map(|e| e.points.iter()).all(|p| footprint.boundary_distance([p.x, p.y]) <= ISLAND_TOL)
    }))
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

#[cfg(test)]
mod floor_parts_tests {
    use super::*;
    use crate::read_step_file;
    use std::path::Path;

    /// The floor at Z -4 whose outline reaches `half_x` in X, in the F_testblock model (the F1 part).
    fn floor_at_minus_4(faces: &[ModelFace], half_x: f64) -> &ModelFace {
        faces
            .iter()
            .find(|f| {
                matches!(f.kind, FaceKind::Floor(z) if (z + 4.0).abs() < 1e-6)
                    && floor_loops(f).is_ok_and(|(outline, _)| {
                        let reach = outline.iter().map(|v| v[0].abs()).fold(0.0, f64::max);
                        (reach - half_x).abs() < 1e-6
                    })
            })
            .expect("the F_testblock model has the floor at Z -4 of that size")
    }

    fn model() -> Vec<ModelFace> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/F_testblock-AP214.step");
        model_faces(&read_step_file(&path).expect("read F_testblock").solids)
    }

    #[test]
    fn the_surround_outline_is_open_and_its_holes_are_not_islands() {
        // The surround at Z -4 reaches the stock edge (X ±30). Its two drill holes are voids, so
        // only the R5 boss stands above it, with its top at Z 0 (D-88).
        let faces = model();
        let f = floor_at_minus_4(&faces, 30.0);
        let parts = floor_parts(&faces, f).unwrap();
        assert_eq!(parts.islands.len(), 1, "the boss is the only island, the holes are not: {parts:?}");
        assert!(parts.island_tops[0].abs() < 0.01, "the boss top is Z 0: {:?}", parts.island_tops);
        assert!(parts.outline_open, "nothing above the floor stands on the surround's outline");
    }

    #[test]
    fn a_pocket_floor_has_a_walled_outline() {
        // The 30 × 20 pocket at Z -4 is walled by the boss above it (D-88).
        let faces = model();
        let f = floor_at_minus_4(&faces, 15.0);
        let parts = floor_parts(&faces, f).unwrap();
        assert!(!parts.outline_open, "the pocket's wall stands on its outline");
        assert_eq!(parts.islands.len(), 1, "the Ø6 island stands in the pocket");
    }
}
