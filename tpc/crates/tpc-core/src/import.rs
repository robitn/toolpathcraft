//! Start a project from a STEP file (spec 4.5, 5.1). The project has no file yet, so its first
//! save is a Save As. It has one setup around the model, and no tools or operations.

use crate::container::{sha256_hex, STEP_ENTRY};
use crate::profile::MachineProfile;
use crate::project::{Document, MachineSnapshot, Project, Setup, Source, StockBox, Wcs};
use crate::session::Session;
use crate::strategy::SCHEMA_VERSION;
use serde_json::Map;

/// Start a project from STEP bytes. The project is unsaved and dirty. `source.sha256` is the hash
/// of the bytes. The one setup, `S1` "Top", has the work zero at the top centre of the stock (D-83)
/// and a stock box equal to the model's bounding box, with no allowance. The machine profile is a copy of `profile` (D-22).
pub fn new_project_from_step(
    step: &[u8],
    original_name: &str,
    profile_id: &str,
    profile: &MachineProfile,
) -> Result<Session, String> {
    let file = tpc_geom::read_step_bytes(step).map_err(|e| format!("{original_name}: {e}"))?;
    let [min, max] = tpc_geom::bounds(&file.solids);
    // A new setup's stock is relative to the model, with no offsets (D-55, D-80).
    let fitted = stock_from_bounds([min.x, min.y, min.z], [max.x, max.y, max.z])?;
    let stock_box = StockBox::relative(fitted.min, fitted.max);
    // The work zero sits at the top centre of the stock (D-83): Z0 is the top of the part, and X and Y
    // are the middle of the stock, not the STEP's own zero.
    let work_zero = Wcs {
        origin: top_centre(&stock_box.min, &stock_box.max),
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
            wcs: work_zero,
            stock_box,
            extra: Map::new(),
        }],
        defaults: Map::new(),
        operations: Vec::new(),
        extra: Map::new(),
    };
    Ok(Session::new_unsaved(Document { project, step: step.to_vec() }))
}

/// An empty project (D-68): no model, no setups, no tools, no operations, no file. Its machine is a
/// copy of `profile`, and its units are mm. The app starts with one and returns to one on close.
pub fn new_empty_project(profile_id: &str, profile: &MachineProfile) -> Project {
    Project {
        schema_version: SCHEMA_VERSION,
        units: "mm".into(),
        source: None,
        tools: Vec::new(),
        machine: MachineSnapshot { profile_id: profile_id.into(), snapshot: profile.clone(), extra: Map::new() },
        setups: Vec::new(),
        defaults: Map::new(),
        operations: Vec::new(),
        extra: Map::new(),
    }
}

/// Fill a project that has no model from STEP bytes (D-68). The model and its source are stored.
/// The project keeps its setups, its tools, and its machine. A setup whose stock box is empty takes
/// the model's bounding box. With no setups, one setup `S1` "Top" is added around the model. Nothing
/// changes when the STEP cannot be read or has no extent.
pub fn fill_from_step(doc: &mut Document, step: &[u8], original_name: &str) -> Result<(), String> {
    let file = tpc_geom::read_step_bytes(step).map_err(|e| format!("{original_name}: {e}"))?;
    let [min, max] = tpc_geom::bounds(&file.solids);
    let bounds = stock_from_bounds([min.x, min.y, min.z], [max.x, max.y, max.z])?;
    let mut project = doc.project.clone();
    project.source = Some(Source {
        kind: "step".into(),
        entry: Some(STEP_ENTRY.into()),
        original_name: Some(original_name.into()),
        sha256: Some(sha256_hex(step)),
        extra: Map::new(),
    });
    for setup in project.setups.iter_mut() {
        let empty = setup.stock_box.min == setup.stock_box.max;
        if empty {
            setup.stock_box = StockBox { extra: setup.stock_box.extra.clone(), ..StockBox::relative(bounds.min, bounds.max) };
            // An origin still at the STEP's zero moves to the stock's top centre. An origin the user set stays.
            if setup.wcs.origin == [0.0, 0.0, 0.0] {
                setup.wcs.origin = top_centre(&bounds.min, &bounds.max);
            }
        }
    }
    // Every relative stock takes the model's box, as Update model does (D-80).
    crate::stock::resolve_project(&mut project, Some(crate::stock::bounds_of(&file.solids)))?;
    if project.setups.is_empty() {
        project.setups.push(Setup {
            id: "S1".into(),
            name: "Top".into(),
            wcs_slot: "G54".into(),
            wcs: Wcs {
                origin: top_centre(&bounds.min, &bounds.max),
                x: [1.0, 0.0, 0.0],
                y: [0.0, 1.0, 0.0],
                z: [0.0, 0.0, 1.0],
                extra: Map::new(),
            },
            stock_box: StockBox::relative(bounds.min, bounds.max),
            extra: Map::new(),
        });
    }
    doc.project = project;
    doc.step = step.to_vec();
    Ok(())
}

/// The work zero of Top Centre (D-83, the M1b default): the middle of the stock in X and Y, and its top in Z.
/// The Setup card's other origin choices (top corners, bottom centre and corner) are not built yet.
pub fn top_centre(min: &[f64; 3], max: &[f64; 3]) -> [f64; 3] {
    [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0, max[2]]
}

/// The stock box of a model's bounding box. A setup added to a project that already has a model
/// takes it, so its depths and retract checks are not all zero (the depths default to the stock).
pub fn model_stock(step: &[u8]) -> Result<StockBox, String> {
    let file = tpc_geom::read_step_bytes(step).map_err(|e| e.to_string())?;
    let [min, max] = tpc_geom::bounds(&file.solids);
    stock_from_bounds([min.x, min.y, min.z], [max.x, max.y, max.z])
}

/// A stock box around a bounding box. Every axis needs a positive extent.
pub fn stock_from_bounds(min: [f64; 3], max: [f64; 3]) -> Result<StockBox, String> {
    // The kernel's bounding box carries tolerance noise (for example -30.0000001 and 1e-7). Round it
    // to 1 µm so the Setup card shows the model's real extent. Architect's call, not in the spec.
    let round = |v: f64| (v * 1e6).round() / 1e6 + 0.0;
    let min = min.map(round);
    let max = max.map(round);
    for (axis, name) in ["X", "Y", "Z"].iter().enumerate() {
        if max[axis] <= min[axis] {
            return Err(format!("the model has no extent in {name}, so it cannot be a stock box"));
        }
    }
    Ok(StockBox::fixed(min, max))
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

    /// A STEP block from X 0 to 40, Y 0 to 20, Z 10 to 26: its top and its centre are not the STEP's zero.
    fn raised_block_step() -> Vec<u8> {
        use tpc_geom::{DVec3, Solid};
        let path = std::env::temp_dir().join(format!("tpc-raised-block-{}.step", std::process::id()));
        let block = vec![Solid::cube(DVec3::new(0.0, 0.0, 10.0), DVec3::new(40.0, 20.0, 26.0))];
        tpc_geom::write_step_file(&block, &path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).ok();
        bytes
    }

    #[test]
    fn a_new_project_puts_the_work_zero_at_the_stock_top() {
        let s = new_project_from_step(&raised_block_step(), "block.step", "centroid-cnc12", &profile()).unwrap();
        let setup = &s.document().project.setups[0];
        assert!((setup.stock_box.max[2] - 26.0).abs() < 1e-6);
        assert!(close(setup.wcs.origin, [20.0, 10.0, 26.0]), "Top Centre of the stock: origin {:?}", setup.wcs.origin);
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
    fn an_empty_project_takes_a_model_and_adds_its_one_setup() {
        let mut doc = Document { project: new_empty_project(PROFILE_ID, &profile()), step: Vec::new() };
        fill_from_step(&mut doc, &f1_step(), "f1-fusion.step").unwrap();
        assert_eq!(doc.step, f1_step());
        let p = &doc.project;
        assert_eq!(p.setups.len(), 1);
        assert_eq!(p.setups[0].id, "S1");
        assert!(close(p.setups[0].stock_box.min, [-30.0, -20.0, -20.0]));
        assert_eq!(p.source.as_ref().unwrap().sha256, Some(sha256_hex(&f1_step())));
        assert_eq!(p.machine.profile_id, PROFILE_ID, "the project keeps its machine");
    }

    #[test]
    fn filling_keeps_the_setups_and_fills_only_the_empty_stock_boxes() {
        let wcs = || Wcs {
            origin: [0.0; 3],
            x: [1.0, 0.0, 0.0],
            y: [0.0, 1.0, 0.0],
            z: [0.0, 0.0, 1.0],
            extra: Map::new(),
        };
        let setup = |id: &str, stock: [f64; 3]| Setup {
            id: id.into(),
            name: id.into(),
            wcs_slot: if id == "S1" { "G54".into() } else { "G55".into() },
            wcs: wcs(),
            stock_box: StockBox::fixed(stock, if id == "S1" { stock } else { [stock[0] + 1.0; 3] }),
            extra: Map::new(),
        };
        let mut project = new_empty_project(PROFILE_ID, &profile());
        project.setups = vec![setup("S1", [0.0; 3]), setup("S2", [5.0; 3])];
        let mut doc = Document { project, step: Vec::new() };
        fill_from_step(&mut doc, &f1_step(), "f1-fusion.step").unwrap();
        let p = &doc.project;
        assert_eq!(p.setups.len(), 2, "no S1 is added when setups exist");
        assert!(close(p.setups[0].stock_box.max, [30.0, 20.0, 0.0]), "the empty stock box takes the model");
        assert!(close(p.setups[1].stock_box.min, [5.0; 3]), "a stock box that is set stays");
    }

    #[test]
    fn a_failed_fill_changes_nothing() {
        let mut doc = Document { project: new_empty_project(PROFILE_ID, &profile()), step: Vec::new() };
        let before = doc.clone();
        assert!(fill_from_step(&mut doc, b"not a step", "bad.step").is_err());
        assert_eq!(doc, before);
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

    #[test]
    fn kernel_noise_is_rounded_away_and_no_negative_zero_is_left() {
        let s = stock_from_bounds([-30.0000001, -20.0, -1e-7], [30.0, 20.0000004, 1.0]).unwrap();
        assert_eq!(s.min, [-30.0, -20.0, 0.0]);
        assert_eq!(s.max, [30.0, 20.0, 1.0]);
        assert!(s.min[2].is_sign_positive(), "no -0.0 in the stock box");
    }
}
