//! Start a project from a STEP file (spec 4.5, 5.1). The project has no file yet, so its first
//! save is a Save As. It has one setup around the model, and no tools or operations.

use crate::container::{sha256_hex, STEP_ENTRY};
use crate::profile::MachineProfile;
use crate::project::{Document, MachineSnapshot, Project, Setup, Source, StockBox, Wcs};
use crate::session::Session;
use crate::strategy::SCHEMA_VERSION;
use serde_json::Map;

/// Start a project from STEP bytes. The project is unsaved and dirty. `source.sha256` is the hash
/// of the bytes. The one setup, `S1` "Top", has the identity WCS and a stock box equal to the
/// model's bounding box, with no allowance. The machine profile is a copy of `profile` (D-22).
pub fn new_project_from_step(
    step: &[u8],
    original_name: &str,
    profile_id: &str,
    profile: &MachineProfile,
) -> Result<Session, String> {
    let file = tpc_geom::read_step_bytes(step).map_err(|e| format!("{original_name}: {e}"))?;
    let [min, max] = tpc_geom::bounds(&file.solids);
    let stock_box = stock_from_bounds([min.x, min.y, min.z], [max.x, max.y, max.z])?;
    let identity = Wcs {
        origin: [0.0, 0.0, 0.0],
        x: [1.0, 0.0, 0.0],
        y: [0.0, 1.0, 0.0],
        z: [0.0, 0.0, 1.0],
        extra: Map::new(),
    };
    let project = Project {
        schema_version: SCHEMA_VERSION,
        units: "mm".into(),
        source: Some(Source {
            kind: "step".into(),
            entry: Some(STEP_ENTRY.into()),
            original_name: Some(original_name.into()),
            sha256: Some(sha256_hex(step)),
            extra: Map::new(),
        }),
        tools: Vec::new(),
        machine: MachineSnapshot { profile_id: profile_id.into(), snapshot: profile.clone(), extra: Map::new() },
        setups: vec![Setup {
            id: "S1".into(),
            name: "Top".into(),
            wcs_slot: "G54".into(),
            wcs: identity,
            stock_box,
            extra: Map::new(),
        }],
        defaults: Map::new(),
        operations: Vec::new(),
        extra: Map::new(),
    };
    Ok(Session::new_unsaved(Document { project, step: step.to_vec() }))
}

/// A stock box around a bounding box. Every axis needs a positive extent.
pub fn stock_from_bounds(min: [f64; 3], max: [f64; 3]) -> Result<StockBox, String> {
    for (axis, name) in ["X", "Y", "Z"].iter().enumerate() {
        if max[axis] <= min[axis] {
            return Err(format!("the model has no extent in {name}, so it cannot be a stock box"));
        }
    }
    Ok(StockBox { min, max, extra: Map::new() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::container::sha256_hex;
    use crate::project::load_project;
    use crate::session::Session;
    use std::path::PathBuf;

    const PROFILE_ID: &str = "centroid-cnc12";

    fn testdata(rel: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata/f1").join(rel)
    }

    fn f1_step() -> Vec<u8> {
        std::fs::read(testdata("f1-fusion.step")).unwrap()
    }

    /// The machine profile F1 was built with, as a copy from its own container.
    fn profile() -> crate::profile::MachineProfile {
        load_project(&testdata("f1.tpc")).unwrap().project.machine.snapshot
    }

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6)
    }

    fn scratch(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("tpc-import-{}-{name}.tpc", std::process::id()))
    }

    #[test]
    fn import_makes_an_unsaved_project_with_one_setup_around_the_model() {
        let s = new_project_from_step(&f1_step(), "f1-fusion.step", PROFILE_ID, &profile()).unwrap();
        assert!(s.path().is_none());
        assert!(s.is_dirty());
        let p = &s.document().project;
        assert!(p.operations.is_empty() && p.tools.is_empty());
        assert_eq!(p.setups.len(), 1);
        let setup = &p.setups[0];
        assert_eq!(setup.id, "S1");
        assert!(close(setup.stock_box.min, [-30.0, -20.0, -20.0]), "min {:?}", setup.stock_box.min);
        assert!(close(setup.stock_box.max, [30.0, 20.0, 0.0]), "max {:?}", setup.stock_box.max);
        assert!(close(setup.wcs.origin, [0.0, 0.0, 0.0]));
    }

    #[test]
    fn import_records_the_source_and_the_hash_of_the_step() {
        let step = f1_step();
        let s = new_project_from_step(&step, "f1-fusion.step", PROFILE_ID, &profile()).unwrap();
        let source = s.document().project.source.clone().unwrap();
        assert_eq!(source.kind, "step");
        assert_eq!(source.entry.as_deref(), Some("model/part.step"));
        assert_eq!(source.original_name.as_deref(), Some("f1-fusion.step"));
        assert_eq!(source.sha256, Some(sha256_hex(&step)));
    }

    #[test]
    fn import_copies_the_machine_profile_and_its_id() {
        let s = new_project_from_step(&f1_step(), "f1-fusion.step", PROFILE_ID, &profile()).unwrap();
        let machine = &s.document().project.machine;
        assert_eq!(machine.profile_id, PROFILE_ID);
        assert_eq!(machine.snapshot, profile());
    }

    #[test]
    fn a_saved_import_opens_again_unchanged() {
        let mut s = new_project_from_step(&f1_step(), "f1-fusion.step", PROFILE_ID, &profile()).unwrap();
        let path = scratch("round-trip");
        s.save_as(&path).unwrap();
        let reopened = Session::open(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(reopened.document(), s.document());
    }

    #[test]
    fn import_refuses_bytes_that_are_not_step() {
        assert!(new_project_from_step(b"not a step file", "x.step", PROFILE_ID, &profile()).is_err());
    }

    #[test]
    fn a_stock_box_needs_a_positive_extent_in_every_axis() {
        let ok = stock_from_bounds([-1.0, -2.0, -3.0], [1.0, 2.0, 3.0]).unwrap();
        assert!(close(ok.min, [-1.0, -2.0, -3.0]) && close(ok.max, [1.0, 2.0, 3.0]));
        assert!(stock_from_bounds([0.0, 0.0, 0.0], [1.0, 1.0, 0.0]).is_err(), "zero Z extent");
        assert!(stock_from_bounds([2.0, 0.0, 0.0], [1.0, 1.0, 1.0]).is_err(), "negative X extent");
    }
}
