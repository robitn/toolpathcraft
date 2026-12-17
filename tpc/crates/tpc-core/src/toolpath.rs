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
pub fn operation_segments(project: &Project, op_id: &str) -> Result<Vec<Seg>, String> {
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
    let events = plan(&alone, &tools)?;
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
        load_project(&path).unwrap().project
    }

    #[test]
    fn every_valid_f1_operation_has_a_toolpath_in_block_order() {
        let project = f1();
        let mut planned = 0;
        for op in &project.operations {
            let Ok(segs) = operation_segments(&project, &op.id) else {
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
        let err = operation_segments(&project, &id).unwrap_err();
        assert!(err.contains("invalid against the model"), "{err}");
    }

    #[test]
    fn an_unknown_operation_is_refused() {
        let err = operation_segments(&f1(), "OP99").unwrap_err();
        assert!(err.contains("OP99"), "{err}");
    }
}
