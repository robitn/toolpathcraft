//! M0 feasibility spike: OCCT (via `cadrum`) STEP load, geometry checks, and
//! display tessellation. Units are mm throughout.
//!
//! Tessellation output is for display only. It is never used for collision or
//! gouge checks (spec Section 5.1).

pub mod offset;

use cadrum::{DVec3, Mesh, Solid, Step, Tessellation};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

pub type GeomResult<T> = Result<T, Box<dyn std::error::Error>>;

/// Read every solid from a STEP file. Values are converted to mm on read.
pub fn read_step_file(path: &Path) -> GeomResult<Vec<Solid>> {
    let mut reader = BufReader::new(File::open(path)?);
    Ok(Solid::read_step(&mut reader, Step::default())?)
}

/// Write solids to a STEP file in mm.
pub fn write_step_file(solids: &[Solid], path: &Path) -> GeomResult<()> {
    let mut file = File::create(path)?;
    Solid::write_step(solids, &mut file, Step::default())?;
    Ok(())
}

/// Triangle mesh for display only.
pub fn tessellate_display(solids: &[Solid]) -> GeomResult<Mesh> {
    Ok(Solid::mesh(solids, Tessellation::default())?)
}

/// Axis-aligned bounding box as `[min, max]`.
pub fn bounds(solids: &[Solid]) -> [DVec3; 2] {
    let mut min = DVec3::splat(f64::INFINITY);
    let mut max = DVec3::splat(f64::NEG_INFINITY);
    for s in solids {
        let [a, b] = s.bounding_box();
        min = min.min(a);
        max = max.max(b);
    }
    [min, max]
}

/// M0 test part, in mm:
/// * block 60 × 40 × 20, corners (−30, −20, 0) to (30, 20, 20)
/// * through hole Ø6.6 at the origin
/// * boss Ø10, 10 mm tall, on the top face at x = 15
pub fn m0_test_part() -> GeomResult<Vec<Solid>> {
    let block = Solid::cube(DVec3::new(-30.0, -20.0, 0.0), DVec3::new(30.0, 20.0, 20.0));
    let hole = Solid::cylinder(3.3, DVec3::Z * 30.0).translate(DVec3::new(0.0, 0.0, -5.0));
    let boss = Solid::cylinder(5.0, DVec3::Z * 10.0).translate(DVec3::new(15.0, 0.0, 20.0));

    let cut = (&block - &hole).build()?;
    let part = (&cut + &boss).build()?;
    Ok(vec![part])
}

/// Expected volume of [`m0_test_part`] in mm³, from closed-form formulas.
pub fn m0_expected_volume() -> f64 {
    let block = 60.0 * 40.0 * 20.0;
    let hole = std::f64::consts::PI * 3.3 * 3.3 * 20.0;
    let boss = std::f64::consts::PI * 5.0 * 5.0 * 10.0;
    block - hole + boss
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("tpc-m0-{}-{name}", std::process::id()))
    }

    #[test]
    fn test_part_volume_matches_closed_form() {
        let part = m0_test_part().expect("build test part");
        let volume: f64 = part.iter().map(|s| s.volume()).sum();
        let expected = m0_expected_volume();
        let rel = (volume - expected).abs() / expected;
        assert!(rel < 1e-6, "volume {volume:.4} mm3, expected {expected:.4} mm3, rel err {rel:e}");
    }

    #[test]
    fn step_round_trip_preserves_volume() {
        let part = m0_test_part().expect("build test part");
        let path = temp_path("roundtrip.step");
        write_step_file(&part, &path).expect("write STEP");
        let read = read_step_file(&path).expect("read STEP");
        let _ = std::fs::remove_file(&path);

        assert_eq!(read.len(), part.len(), "solid count changed on round trip");
        let volume: f64 = read.iter().map(|s| s.volume()).sum();
        let expected = m0_expected_volume();
        let rel = (volume - expected).abs() / expected;
        assert!(rel < 1e-6, "round-trip volume {volume:.4} mm3, expected {expected:.4} mm3");
    }

    #[test]
    fn step_round_trip_preserves_bounds() {
        let part = m0_test_part().expect("build test part");
        let path = temp_path("bounds.step");
        write_step_file(&part, &path).expect("write STEP");
        let read = read_step_file(&path).expect("read STEP");
        let _ = std::fs::remove_file(&path);

        let [min, max] = bounds(&read);
        let tol = 1e-6;
        assert!((min - DVec3::new(-30.0, -20.0, 0.0)).abs().max_element() < tol, "min {min:?}");
        assert!((max - DVec3::new(30.0, 20.0, 30.0)).abs().max_element() < tol, "max {max:?}");
    }

    #[test]
    fn tessellation_is_nonempty_and_triangulated() {
        let part = m0_test_part().expect("build test part");
        let mesh = tessellate_display(&part).expect("tessellate");
        assert!(!mesh.vertices.is_empty(), "no vertices");
        assert_eq!(mesh.indices.len() % 3, 0, "index count is not a multiple of 3");
        assert_eq!(mesh.normals.len(), mesh.vertices.len(), "normal count differs from vertex count");
        let max_index = mesh.indices.iter().copied().max().unwrap_or(0);
        assert!(max_index < mesh.vertices.len(), "index out of range");
    }
}

#[cfg(test)]
mod fixture_tests {
    use super::*;

    /// SolidCraft 0.60.2 export of the M0 block (see `tpc/testdata/`).
    /// It is AP242 with face names and a design-hash stamp.
    fn fixture_path() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/m0_block_v1.step")
    }

    fn ap214_fixture_path() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/z_axis_stepper_mount_ap214.step")
    }

    #[test]
    fn independent_fusion_ap214_export_reads_and_tessellates() {
        let solids = read_step_file(&ap214_fixture_path()).expect("read Z-Axis Stepper Mount AP214 export");
        assert_eq!(solids.len(), 1, "expected one body");

        let [min, max] = bounds(&solids);
        for value in [min.x, min.y, min.z, max.x, max.y, max.z] {
            assert!(value.is_finite(), "bounds contain a non-finite value");
        }
        assert!(max.x > min.x, "empty X extent");
        assert!(max.y > min.y, "empty Y extent");
        assert!(max.z > min.z, "empty Z extent");

        let volume: f64 = solids.iter().map(|s| s.volume()).sum();
        assert!(volume.is_finite() && volume > 0.0, "invalid volume {volume}");

        let mesh = tessellate_display(&solids).expect("tessellate Z-Axis Stepper Mount");
        assert!(!mesh.vertices.is_empty(), "no vertices");
        assert_eq!(mesh.indices.len() % 3, 0, "index count is not a multiple of 3");
        assert!(!mesh.indices.is_empty(), "no triangles");
        let max_index = mesh.indices.iter().copied().max().unwrap_or(0);
        assert!(max_index < mesh.vertices.len(), "index out of range");
        println!(
            "AP214 verification: solids={}, volume={:.6}, bounds=[{:?}, {:?}], vertices={}, triangles={}, indices={}",
            solids.len(),
            volume,
            min,
            max,
            mesh.vertices.len(),
            mesh.indices.len() / 3,
            mesh.indices.len()
        );
    }

    #[test]
    fn solidcraft_ap242_export_reads_with_expected_volume_and_bounds() {
        let solids = read_step_file(&fixture_path()).expect("read SolidCraft export");
        assert_eq!(solids.len(), 1, "expected one body");
        let volume: f64 = solids.iter().map(|s| s.volume()).sum();
        let expected = m0_expected_volume();
        let rel = (volume - expected).abs() / expected;
        assert!(rel < 1e-6, "volume {volume:.4} mm3, expected {expected:.4} mm3");

        let [min, max] = bounds(&solids);
        assert!((min - DVec3::new(-30.0, -20.0, 0.0)).abs().max_element() < 1e-6, "min {min:?}");
        assert!((max - DVec3::new(30.0, 20.0, 30.0)).abs().max_element() < 1e-6, "max {max:?}");
    }

    #[test]
    fn solidcraft_export_keeps_face_names_and_design_stamp() {
        let text = std::fs::read_to_string(fixture_path()).expect("read fixture text");
        assert!(text.contains("hole_wall"), "face name hole_wall not in export");
        assert!(text.contains("boss_wall"), "face name boss_wall not in export");
        assert!(text.contains("solidcraft:design-hash="), "design hash stamp missing");
    }
}

/// Pack a display mesh for binary IPC to the frontend. Little-endian layout:
///
/// | bytes | content |
/// |---|---|
/// | 0..4 | `u32` vertex count `V` |
/// | 4..8 | `u32` index count `I` |
/// | next 12·V | `f32` positions, x y z per vertex |
/// | next 12·V | `f32` normals, x y z per vertex |
/// | next 4·I | `u32` triangle indices |
///
/// Values are narrowed to `f32` for the GPU. Geometry stays `f64` in Rust.
pub fn pack_mesh_for_ipc(mesh: &Mesh) -> Vec<u8> {
    let v = mesh.vertices.len();
    let i = mesh.indices.len();
    let mut out = Vec::with_capacity(8 + 24 * v + 4 * i);
    out.extend_from_slice(&(v as u32).to_le_bytes());
    out.extend_from_slice(&(i as u32).to_le_bytes());
    for p in &mesh.vertices {
        for c in [p.x, p.y, p.z] {
            out.extend_from_slice(&(c as f32).to_le_bytes());
        }
    }
    for n in &mesh.normals {
        for c in [n.x, n.y, n.z] {
            out.extend_from_slice(&(c as f32).to_le_bytes());
        }
    }
    for &idx in &mesh.indices {
        out.extend_from_slice(&(idx as u32).to_le_bytes());
    }
    out
}

#[cfg(test)]
mod ipc_tests {
    use super::*;

    #[test]
    fn packed_mesh_has_expected_length_and_counts() {
        let part = m0_test_part().expect("build test part");
        let mesh = tessellate_display(&part).expect("tessellate");
        let bytes = pack_mesh_for_ipc(&mesh);
        let v = u32::from_le_bytes(bytes[0..4].try_into().unwrap()) as usize;
        let i = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
        assert_eq!(v, mesh.vertices.len());
        assert_eq!(i, mesh.indices.len());
        assert_eq!(bytes.len(), 8 + 24 * v + 4 * i);
    }

    #[test]
    fn packed_positions_match_mesh_vertices() {
        let part = m0_test_part().expect("build test part");
        let mesh = tessellate_display(&part).expect("tessellate");
        let bytes = pack_mesh_for_ipc(&mesh);
        let first = &mesh.vertices[0];
        let read = |off: usize| f32::from_le_bytes(bytes[off..off + 4].try_into().unwrap());
        assert_eq!(read(8), first.x as f32);
        assert_eq!(read(12), first.y as f32);
        assert_eq!(read(16), first.z as f32);
    }
}
