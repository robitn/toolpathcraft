//! Tauri commands over the open project (spec 4.5, 4.6, 8.7). The session lives in Tauri's
//! managed state. The frontend passes file paths, and native file dialogs are its job.
//!
//! The logic is in functions over `Option<Session>`, so it can be tested without a window.
//! The `#[tauri::command]` wrappers only lock the state and call these.

use serde::Serialize;
use serde_json::Value;
use std::path::Path;
use std::sync::Mutex;
use tauri::State;
use tpc_core::command::{SetGeometry, SetParameter};
use tpc_core::import::new_project_from_step;
use tpc_core::profile::MachineProfile;
use tpc_core::project::Geometry;
use tpc_core::session::Session;
use tpc_core::userdir::{load_profile, user_dir, DEFAULT_PROFILE_ID};

/// The open project, if any. Held by Tauri, so each command sees the same session.
#[derive(Default)]
pub struct SessionState(pub Mutex<Option<Session>>);

/// One operation as the frontend shows it. `failedChecks` is empty when `valid` is true.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationStatus {
    pub id: String,
    pub name: String,
    pub valid: bool,
    pub failed_checks: Vec<String>,
}

/// One operation's checks in a preview. `failedChecks` is empty when `valid` is true.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationCheck {
    pub op_id: String,
    pub valid: bool,
    pub failed_checks: Vec<String>,
    pub flags: Vec<String>,
}

/// The report shown before an Update model apply (spec 4.6). Nothing is changed by it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatePreview {
    pub frame_shift: f64,
    pub operations: Vec<OperationCheck>,
}

/// The open project's state, after every command.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummary {
    /// The `.tpc` file, or `None` for a project that has not been saved yet.
    pub path: Option<String>,
    pub dirty: bool,
    pub undo_label: Option<String>,
    pub redo_label: Option<String>,
    pub warnings: Vec<String>,
    pub operations: Vec<OperationStatus>,
}

fn summarize(s: &Session) -> SessionSummary {
    let operations = s
        .document()
        .project
        .operations
        .iter()
        .map(|op| {
            let failed_checks = op.model_check.as_ref().map(|c| c.failed_checks.clone()).unwrap_or_default();
            OperationStatus { id: op.id.clone(), name: op.name.clone(), valid: failed_checks.is_empty(), failed_checks }
        })
        .collect();
    SessionSummary {
        path: s.path().map(|p| p.to_string_lossy().into_owned()),
        dirty: s.is_dirty(),
        undo_label: s.undo_label(),
        redo_label: s.redo_label(),
        warnings: s.warnings().to_vec(),
        operations,
    }
}

fn open_session_mut(slot: &mut Option<Session>) -> Result<&mut Session, String> {
    slot.as_mut().ok_or_else(|| "no project is open".to_string())
}

/// Opening or importing replaces the session. It is refused while the open project has edits
/// that are not saved, so the user's work is not dropped silently.
fn refuse_if_unsaved(slot: &Option<Session>) -> Result<(), String> {
    match slot {
        Some(s) if s.is_dirty() => Err("the open project has unsaved edits: save it first".to_string()),
        _ => Ok(()),
    }
}

pub fn state_in(slot: &Option<Session>) -> Option<SessionSummary> {
    slot.as_ref().map(summarize)
}

pub fn open_in(slot: &mut Option<Session>, path: &Path) -> Result<SessionSummary, String> {
    refuse_if_unsaved(slot)?;
    let s = Session::open(path)?;
    let summary = summarize(&s);
    *slot = Some(s);
    Ok(summary)
}

pub fn import_in(
    slot: &mut Option<Session>,
    step: &[u8],
    original_name: &str,
    profile_id: &str,
    profile: &MachineProfile,
) -> Result<SessionSummary, String> {
    refuse_if_unsaved(slot)?;
    let s = new_project_from_step(step, original_name, profile_id, profile)?;
    let summary = summarize(&s);
    *slot = Some(s);
    Ok(summary)
}

pub fn save_in(slot: &mut Option<Session>) -> Result<SessionSummary, String> {
    let s = open_session_mut(slot)?;
    s.save()?;
    Ok(summarize(s))
}

pub fn save_as_in(slot: &mut Option<Session>, path: &Path) -> Result<SessionSummary, String> {
    let s = open_session_mut(slot)?;
    s.save_as(path)?;
    Ok(summarize(s))
}

pub fn set_parameter_in(
    slot: &mut Option<Session>,
    op_id: &str,
    key: &str,
    value: Value,
) -> Result<SessionSummary, String> {
    let s = open_session_mut(slot)?;
    s.execute(Box::new(SetParameter::new(op_id, key, value)))?;
    Ok(summarize(s))
}

/// Replace an operation's picked geometry. One undo step, which also clears the operation's
/// `modelCheck` (spec 4.5).
pub fn set_geometry_in(slot: &mut Option<Session>, op_id: &str, geometry: Geometry) -> Result<SessionSummary, String> {
    let s = open_session_mut(slot)?;
    s.execute(Box::new(SetGeometry::new(op_id, geometry)))?;
    Ok(summarize(s))
}

pub fn undo_in(slot: &mut Option<Session>) -> Result<SessionSummary, String> {
    let s = open_session_mut(slot)?;
    s.undo();
    Ok(summarize(s))
}

pub fn redo_in(slot: &mut Option<Session>) -> Result<SessionSummary, String> {
    let s = open_session_mut(slot)?;
    s.redo()?;
    Ok(summarize(s))
}

/// Update model (spec 4.6). Applies the checked STEP and saves the file when there is one.
pub fn update_model_in(slot: &mut Option<Session>, step: &[u8]) -> Result<SessionSummary, String> {
    let s = open_session_mut(slot)?;
    s.apply_model_update(step.to_vec())?;
    Ok(summarize(s))
}

/// The report for a new STEP, with the session unchanged (spec 4.6).
pub fn preview_update_in(slot: &Option<Session>, step: &[u8]) -> Result<UpdatePreview, String> {
    let s = slot.as_ref().ok_or_else(|| "no project is open".to_string())?;
    let report = s.preview_model_update(step)?;
    Ok(UpdatePreview {
        frame_shift: report.frame_shift,
        operations: report
            .ops
            .into_iter()
            .map(|o| OperationCheck {
                valid: o.is_valid(),
                op_id: o.op_id,
                failed_checks: o.failures,
                flags: o.flags,
            })
            .collect(),
    })
}

fn lock<'a>(state: &'a State<'_, SessionState>) -> Result<std::sync::MutexGuard<'a, Option<Session>>, String> {
    state.0.lock().map_err(|_| "the project lock is poisoned".to_string())
}

#[tauri::command]
pub fn session_state(state: State<SessionState>) -> Result<Option<SessionSummary>, String> {
    let guard = lock(&state)?;
    Ok(state_in(&guard))
}

#[tauri::command]
pub fn open_project(path: String, state: State<SessionState>) -> Result<SessionSummary, String> {
    let mut guard = lock(&state)?;
    open_in(&mut guard, Path::new(&path))
}

/// Import a STEP file as a new unsaved project. The machine profile is the user folder's default.
#[tauri::command]
pub fn import_step(path: String, state: State<SessionState>) -> Result<SessionSummary, String> {
    let step = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
    let name = Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let profile = load_profile(&user_dir()?, DEFAULT_PROFILE_ID)?;
    let mut guard = lock(&state)?;
    import_in(&mut guard, &step, &name, DEFAULT_PROFILE_ID, &profile)
}

#[tauri::command]
pub fn save_project(state: State<SessionState>) -> Result<SessionSummary, String> {
    let mut guard = lock(&state)?;
    save_in(&mut guard)
}

#[tauri::command]
pub fn save_project_as(path: String, state: State<SessionState>) -> Result<SessionSummary, String> {
    let mut guard = lock(&state)?;
    save_as_in(&mut guard, Path::new(&path))
}

#[tauri::command]
pub fn set_parameter(
    op_id: String,
    key: String,
    value: Value,
    state: State<SessionState>,
) -> Result<SessionSummary, String> {
    let mut guard = lock(&state)?;
    set_parameter_in(&mut guard, &op_id, &key, value)
}

#[tauri::command]
pub fn set_geometry(op_id: String, geometry: Geometry, state: State<SessionState>) -> Result<SessionSummary, String> {
    let mut guard = lock(&state)?;
    set_geometry_in(&mut guard, &op_id, geometry)
}

#[tauri::command]
pub fn undo(state: State<SessionState>) -> Result<SessionSummary, String> {
    let mut guard = lock(&state)?;
    undo_in(&mut guard)
}

#[tauri::command]
pub fn redo(state: State<SessionState>) -> Result<SessionSummary, String> {
    let mut guard = lock(&state)?;
    redo_in(&mut guard)
}

/// The Update model report for a STEP file path. Nothing is applied.
#[tauri::command]
pub fn preview_update(path: String, state: State<SessionState>) -> Result<UpdatePreview, String> {
    let step = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
    let guard = lock(&state)?;
    preview_update_in(&guard, &step)
}

/// Update model from a STEP file path (spec 4.6). Applies the update, after the preview.
#[tauri::command]
pub fn update_model(path: String, state: State<SessionState>) -> Result<SessionSummary, String> {
    let step = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
    let mut guard = lock(&state)?;
    update_model_in(&mut guard, &step)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::PathBuf;
    use tpc_core::container::{read_archive, write_archive};
    use tpc_core::project::load_project;

    fn testdata(rel: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../testdata/f1").join(rel)
    }

    fn step(rel: &str) -> Vec<u8> {
        std::fs::read(testdata(rel)).unwrap()
    }

    fn profile() -> tpc_core::profile::MachineProfile {
        load_project(&testdata("f1.tpc")).unwrap().project.machine.snapshot
    }

    fn scratch(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("tpc-cmd-{}-{name}.tpc", std::process::id()))
    }

    fn scratch_copy(name: &str) -> PathBuf {
        let dst = scratch(name);
        std::fs::copy(testdata("f1.tpc"), &dst).unwrap();
        dst
    }

    #[test]
    fn open_shows_the_clean_project_and_its_operations() {
        let path = scratch_copy("open-clean");
        let mut slot = None;
        let s = open_in(&mut slot, &path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(s.path.as_deref(), path.to_str());
        assert!(!s.dirty);
        assert_eq!(s.operations.len(), 4);
        assert!(s.operations.iter().all(|o| o.valid && o.failed_checks.is_empty()));
        assert_eq!(s.undo_label, None);
    }

    #[test]
    fn there_is_no_state_until_a_project_is_open() {
        assert_eq!(state_in(&None), None);
        assert!(save_in(&mut None).unwrap_err().contains("no project is open"));
    }

    #[test]
    fn open_is_refused_while_edits_are_unsaved_and_keeps_the_session() {
        let first = scratch_copy("refuse-first");
        let second = scratch_copy("refuse-second");
        let mut slot = None;
        open_in(&mut slot, &first).unwrap();
        set_parameter_in(&mut slot, "OP01", "stepover", json!(2.0)).unwrap();
        let err = open_in(&mut slot, &second).unwrap_err();
        assert!(err.contains("unsaved"), "{err}");
        assert_eq!(state_in(&slot).unwrap().path.as_deref(), first.to_str());
        assert!(state_in(&slot).unwrap().dirty);
        std::fs::remove_file(&first).ok();
        std::fs::remove_file(&second).ok();
    }

    #[test]
    fn set_parameter_then_undo_reverts_and_reports_the_labels() {
        let path = scratch_copy("undo");
        let mut slot = None;
        open_in(&mut slot, &path).unwrap();
        let edited = set_parameter_in(&mut slot, "OP01", "stepover", json!(2.0)).unwrap();
        assert!(edited.dirty);
        assert_eq!(edited.undo_label.as_deref(), Some("Set stepover"));
        let undone = undo_in(&mut slot).unwrap();
        assert_eq!(undone.undo_label, None);
        assert_eq!(undone.redo_label.as_deref(), Some("Set stepover"));
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn import_then_save_as_gives_the_project_a_path() {
        let mut slot = None;
        let imported = import_in(&mut slot, &step("f1-fusion.step"), "f1-fusion.step", "centroid-cnc12", &profile()).unwrap();
        assert_eq!(imported.path, None);
        assert!(imported.dirty);
        assert!(imported.operations.is_empty());

        let path = scratch("import-save-as");
        let saved = save_as_in(&mut slot, &path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(saved.path.as_deref(), path.to_str());
        assert!(!saved.dirty);
    }

    #[test]
    fn update_model_marks_the_operations_and_saves_the_file() {
        let path = scratch_copy("update-saves");
        let mut slot = None;
        open_in(&mut slot, &path).unwrap();
        let s = update_model_in(&mut slot, &step("f4/f4-c-shifted.step")).unwrap();
        assert!(!s.dirty);
        assert_eq!(s.operations.len(), 4);
        assert!(s.operations.iter().all(|o| !o.valid && !o.failed_checks.is_empty()));
        let reopened = tpc_core::session::Session::open(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert!(reopened.document().project.operations.iter().all(|o| o.model_check.is_some()));
    }

    #[test]
    fn preview_reports_the_checks_and_leaves_the_session_alone() {
        let path = scratch_copy("preview-cmd");
        let mut slot = None;
        open_in(&mut slot, &path).unwrap();
        let p = preview_update_in(&slot, &step("f4/f4-c-shifted.step")).unwrap();
        std::fs::remove_file(&path).ok();
        assert!((p.frame_shift - 3.0).abs() < 1e-6, "shift {}", p.frame_shift);
        assert_eq!(p.operations.len(), 4);
        assert!(p.operations.iter().all(|o| !o.valid && !o.failed_checks.is_empty()));
        let s = state_in(&slot).unwrap();
        assert!(!s.dirty);
        assert_eq!(s.undo_label, None);
    }

    #[test]
    fn set_geometry_is_one_undoable_edit() {
        let path = scratch_copy("set-geometry");
        let mut slot = None;
        open_in(&mut slot, &path).unwrap();
        let geometry: tpc_core::project::Geometry =
            serde_json::from_value(json!({ "points": [{ "x": -25.0, "y": 1.0 }] })).unwrap();
        let edited = set_geometry_in(&mut slot, "OP03", geometry).unwrap();
        std::fs::remove_file(&path).ok();
        assert!(edited.dirty);
        assert_eq!(edited.undo_label.as_deref(), Some("Edit geometry"));
        assert_eq!(undo_in(&mut slot).unwrap().undo_label, None);
    }

    #[test]
    fn preview_needs_an_open_project() {
        assert!(preview_update_in(&None, &step("f1-fusion.step")).unwrap_err().contains("no project is open"));
    }

    #[test]
    fn opening_a_newer_container_is_reported_and_no_session_is_made() {
        let mut archive = read_archive(&testdata("f1.tpc")).unwrap();
        let mut v: serde_json::Value = serde_json::from_slice(&archive.project_json).unwrap();
        v["schemaVersion"] = json!(2);
        archive.project_json = serde_json::to_vec(&v).unwrap();
        let path = scratch("newer");
        write_archive(&path, &archive).unwrap();
        let mut slot = None;
        let err = open_in(&mut slot, &path).unwrap_err();
        std::fs::remove_file(&path).ok();
        assert!(err.contains("newer than this build"), "{err}");
        assert!(slot.is_none());
    }
}
