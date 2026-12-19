//! F5 (spec 11.1): the owner's Fusion export of F1, as AP214 and as AP242. Each reads with the
//! F1 volume and bounds, and F1's operations pass the model-update checks against it.

use std::path::PathBuf;
use tpc_core::project::load_project;
use tpc_core::update::check_model_update;
use tpc_geom::{bounds, f1_standin_expected_volume, read_step_bytes, read_step_file, DVec3};

fn testdata(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata").join(rel)
}

fn check_export(rel: &str) {
    let file = read_step_file(&testdata(rel)).unwrap();
    assert_eq!(file.solids.len(), 1, "{rel}: one body");
    let volume: f64 = file.solids.iter().map(|s| s.volume()).sum();
    let expected = f1_standin_expected_volume();
    assert!((volume - expected).abs() < 0.01, "{rel}: volume {volume:.4}, expected {expected:.4}");
    let [min, max] = bounds(&file.solids);
    let size = max - min;
    assert!((size - DVec3::new(60.0, 40.0, 20.0)).abs().max_element() < 1e-5, "{rel}: size {size:?}");

    let mut loaded = load_project(&testdata("f1/f1.tpc")).unwrap();
    tpc_core::project::carry_legacy_depths(&mut loaded.project);
    let old = read_step_bytes(&loaded.step).unwrap().solids;
    let report = check_model_update(&loaded.project, &old, &file.solids).unwrap();
    assert!(report.frame_shift < 1e-5, "{rel}: shift {}", report.frame_shift);
    for op in &report.ops {
        assert!(op.is_valid(), "{rel}: {} fails {:?}", op.op_id, op.failures);
    }
}

#[test]
fn f5_owner_ap214_export_reads_as_f1_and_every_operation_passes() {
    check_export("F_testblock-AP214.step");
}

#[test]
fn f5_owner_ap242_export_reads_as_f1_and_every_operation_passes() {
    check_export("F_testblock-AP242.step");
}
