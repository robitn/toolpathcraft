//! The toolpath of one operation for the viewport and playback (spec 8.2, M1b step 5).
//! The planner plans the operation alone, so the segments belong to it and their block
//! numbers count from its first point. Toolpaths are derived, never stored (spec 4.6).

use crate::plan::plan;
use crate::preview::{preview, Seg};
use crate::project::Project;
use crate::tool::ToolLibrary;

/// Rapid rate, in mm/min, used for the timing of rapids when the machine profile has no
/// `rapid_feed`. The planner does not emit one, so this is an estimate (spec 8.2).
pub const DEFAULT_RAPID_MM_MIN: f64 = 6000.0;

/// The segments of one operation, in program order. An invalid operation has no toolpath
/// (spec 4.6), and the reason is returned instead.
/// `model_top` is the model's top Z, or `None` without a model (D-81).
pub fn operation_segments(project: &Project, op_id: &str, model_top: Option<f64>) -> Result<Vec<Seg>, String> {
    let op = project
        .operations
        .iter()
        .find(|o| o.id == op_id)
        .ok_or_else(|| format!("no operation '{op_id}' in the project"))?;
    if op.model_check.as_ref().is_some_and(|c| c.is_invalid()) {
        return Err(format!("operation '{op_id}' is invalid against the model, so it has no toolpath (spec 4.6)"));
    }
    let mut alone = project.clone();
    alone.operations = vec![op.clone()];
    let tools = ToolLibrary {
        schema_version: 1,
        units: "mm".into(),
        tools: project.tools.clone(),
        extra: Default::default(),
    };
    let events = plan(&alone, &tools, model_top)?;
    let rapid_feed = project.machine.snapshot.rapid_feed.unwrap_or(DEFAULT_RAPID_MM_MIN);
    Ok(preview(&events, rapid_feed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{load_project, ModelCheck};
    use std::path::PathBuf;

    fn f1() -> Project {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata/f1/f1.tpc");
        let mut project = load_project(&path).unwrap().project;
        crate::project::carry_legacy_depths(&mut project);
        project
    }

    /// A project imported from a block at Z 10 to 26 (work zero at the stock top, Z 26), with the F1
    /// tools, and one new operation of each strategy on the block.
    #[test]
    fn new_operations_on_an_imported_raised_block_have_toolpaths() {
        use crate::import::new_project_from_step;
        use crate::project::{DrillPoint, Geometry, Loop};
        use crate::strategy::Params;
        use tpc_geom::{DVec3, Solid};

        let path = std::env::temp_dir().join(format!("tpc-tp-block-{}.step", std::process::id()));
        tpc_geom::write_step_file(&[Solid::cube(DVec3::new(-20.0, -10.0, 10.0), DVec3::new(20.0, 10.0, 26.0))], &path).unwrap();
        let step = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).ok();
        let f1 = f1();
        let profile = f1.machine.snapshot.clone();
        let session = new_project_from_step(&step, "block.step", "centroid-cnc12", &profile).unwrap();
        let mut project = session.document().project.clone();
        project.tools = f1.tools.clone();
        assert!((project.setups[0].wcs.origin[2] - 26.0).abs() < 1e-6);

        let rect = |_z: f64| Loop {
            vertices: vec![[-20.0, -10.0, 0.0], [20.0, -10.0, 0.0], [20.0, 10.0, 0.0], [-20.0, 10.0, 0.0]],
            extra: Default::default(),
        };
        // The block's floor is its bottom at Z 10 (D-81).
        let none = |outline: Option<Loop>, points: Vec<DrillPoint>| Geometry { outline, islands: vec![], points, bottom: Some(10.0), pick: None, island_tops: Vec::new(), outline_open: false, face_name: None, extra: Params::new() };
        let mill = f1.tools.iter().find(|t| t.kind != crate::tool::ToolKind::Drill).unwrap().id.clone();
        let drill = f1.tools.iter().find(|t| t.kind == crate::tool::ToolKind::Drill).unwrap().id.clone();
        let cases = [
            ("OP01", "contour", mill.clone(), none(Some(rect(10.0)), vec![])),
            ("OP02", "pocket.contour_parallel", mill, none(Some(rect(26.0)), vec![])),
            ("OP03", "drill.cycle", drill, none(None, vec![DrillPoint { x: 0.0, y: 0.0, radius: None, extra: Default::default() }])),
        ];
        for (id, strategy, tool, geometry) in cases {
            let op = project.new_operation(id, id, "S1", &tool, geometry, strategy, Params::new(), None).unwrap();
            project.operations.push(op);
            let segs = operation_segments(&project, id, None).unwrap_or_else(|e| panic!("{id} {strategy}: {e}"));
            assert!(!segs.is_empty(), "{id} has no segments");
            let (lo, hi) = segs.iter().fold((f64::MAX, f64::MIN), |(lo, hi), s| (lo.min(s.from[2]).min(s.to[2]), hi.max(s.from[2]).max(s.to[2])));
            assert!(lo >= 9.9 && hi <= 26.0 + 30.0, "{id} Z range {lo} to {hi} is not in the model frame");
        }
    }

    #[test]
    fn a_moved_work_zero_leaves_the_toolpath_in_the_model_frame() {
        let mut moved = f1();
        moved.setups[0].wcs.origin = [0.0, 0.0, 7.0];
        for op in &f1().operations {
            let (Ok(a), Ok(b)) = (operation_segments(&f1(), &op.id, None), operation_segments(&moved, &op.id, None)) else {
                continue;
            };
            assert_eq!(a.len(), b.len(), "{}", op.id);
            for (x, y) in a.iter().zip(&b) {
                assert_eq!(x.from, y.from, "{} from", op.id);
                assert_eq!(x.to, y.to, "{} to", op.id);
            }
        }
    }

    #[test]
    fn every_valid_f1_operation_has_a_toolpath_in_block_order() {
        let project = f1();
        let mut planned = 0;
        for op in &project.operations {
            let Ok(segs) = operation_segments(&project, &op.id, None) else {
                continue;
            };
            planned += 1;
            assert!(!segs.is_empty(), "{} has no segments", op.id);
            assert!(segs.windows(2).all(|w| w[0].block <= w[1].block), "{} blocks go backwards", op.id);
            assert!(segs.iter().all(|s| s.feed > 0.0), "{} has a segment with no feed", op.id);
        }
        assert!(planned > 0, "no F1 operation planned");
    }

    #[test]
    fn an_invalid_operation_has_no_toolpath() {
        let mut project = f1();
        let id = project.operations[0].id.clone();
        project.operations[0].model_check = Some(ModelCheck {
            valid: false,
            failed_checks: vec!["outline vertex 0 is 0.2 mm from the nearest edge".into()],
            extra: Default::default(),
        });
        let err = operation_segments(&project, &id, None).unwrap_err();
        assert!(err.contains("invalid against the model"), "{err}");
    }

    #[test]
    fn an_unknown_operation_is_refused() {
        let err = operation_segments(&f1(), "OP99", None).unwrap_err();
        assert!(err.contains("OP99"), "{err}");
    }
}
