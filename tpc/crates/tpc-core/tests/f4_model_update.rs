//! F4 model-update cases (spec 11.1) run through `check_model_update` on F1's `.tpc` container.
//! The case files are in `tpc/testdata/f1/`, and case (a) is the F1 model itself.

use std::path::PathBuf;
use tpc_core::project::load_project;
use tpc_core::update::{check_model_update, UpdateReport};
use tpc_geom::{f1_fixture_part, read_step_bytes, read_step_file, F1Fixture, Solid};

fn testdata(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata/f1").join(rel)
}

fn run(new: &[Solid]) -> UpdateReport {
    let mut loaded = load_project(&testdata("f1.tpc")).unwrap();
    // The F1 file predates D-81; its depths become picked floors in memory (the same as the unit tests).
    tpc_core::project::carry_legacy_depths(&mut loaded.project);
    let old = read_step_bytes(&loaded.step).unwrap().solids;
    check_model_update(&loaded.project, &old, new).unwrap()
}

fn run_file(rel: &str) -> UpdateReport {
    run(&read_step_file(&testdata(rel)).unwrap().solids)
}

fn invalid_ids(r: &UpdateReport) -> Vec<&str> {
    r.ops.iter().filter(|o| !o.is_valid()).map(|o| o.op_id.as_str()).collect()
}

fn op<'a>(r: &'a UpdateReport, id: &str) -> &'a tpc_core::update::OpCheck {
    r.ops.iter().find(|o| o.op_id == id).unwrap()
}

#[test]
fn f4_a_the_same_step_keeps_every_operation() {
    let r = run_file("f1-fusion.step");
    assert!(invalid_ids(&r).is_empty(), "{:?}", r.ops);
    assert!(r.frame_shift < 1e-6, "shift {}", r.frame_shift);
    assert!(r.ops.iter().all(|o| o.flags.is_empty()), "{:?}", r.ops);
}

#[test]
fn f4_b_pocket_wall_moved_2mm_invalidates_operation_1_only() {
    let r = run_file("f4/f4-b-pocket-wall-moved.step");
    assert_eq!(invalid_ids(&r), vec!["OP01"], "{:?}", r.ops);
    assert!(r.frame_shift < 1e-6, "shift {}", r.frame_shift);
    // The two outline corners at X +15 lie 2 mm off the moved wall. The corners at X -15 still lie on an edge.
    let failures = &op(&r, "OP01").failures;
    assert_eq!(failures.len(), 2, "{failures:?}");
    assert!(failures[0].starts_with("outline vertex 0"), "{failures:?}");
    assert!(failures[1].starts_with("outline vertex 1"), "{failures:?}");
}

#[test]
fn f4_c_moved_body_invalidates_every_operation_and_reports_3mm() {
    let r = run_file("f4/f4-c-shifted.step");
    assert_eq!(invalid_ids(&r), vec!["OP01", "OP02", "OP03", "OP04"], "{:?}", r.ops);
    assert!((r.frame_shift - 3.0).abs() < 1e-6, "shift {}", r.frame_shift);
}

#[test]
fn f4_d_shallower_model_invalidates_the_two_drills_on_depth() {
    let r = run_file("f4/f4-d-shallow-bottom.step");
    assert_eq!(invalid_ids(&r), vec!["OP03", "OP04"], "{:?}", r.ops);
    assert!((r.frame_shift - 14.0).abs() < 1e-6, "shift {}", r.frame_shift);
    for id in ["OP03", "OP04"] {
        // The hole floor at Z -8 is cut away (a level check, D-81), and the depth falls below the model.
        assert!(
            op(&r, id).failures.iter().all(|f| f.starts_with("depth bottom") || f.starts_with("the picked floor")),
            "{:?}",
            op(&r, id).failures
        );
    }
}

#[test]
fn outward_pocket_wall_move_passes_check_2_as_the_documented_limit() {
    // Spec 4.6 "Not checked": the outline corners at X +15 still lie on the longer pocket edges,
    // so an outward move of the wall passes the loop check.
    let r = run(&f1_fixture_part(F1Fixture::PocketWallMovedOut).unwrap());
    assert!(op(&r, "OP01").is_valid(), "{:?}", op(&r, "OP01").failures);
}
