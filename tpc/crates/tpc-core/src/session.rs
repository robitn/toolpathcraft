//! The open project (spec 4.5, 8.7, D-25): the document, the file it lives in, the undo stack,
//! and whether it has edits not yet saved. Open refuses a newer `schemaVersion`. Save and Save As
//! refuse to write a newer project, or to write over a newer container (spec 4.5).

use crate::command::{ApplyModelUpdate, Command, CommandStack, RefreshModelChecks};
use crate::import::new_empty_project;
use crate::profile::MachineProfile;
use crate::ir::Event;
use crate::plan::plan;
use crate::tool::ToolLibrary;
use crate::project::{load_project, save_project, Document};
use crate::update::{check_model_update, read_solids, UpdateReport};
use crate::stock::{bounds_of_step, resolve_project, Bounds};
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct Session {
    path: Option<PathBuf>,
    doc: Document,
    warnings: Vec<String>,
    stack: CommandStack,
    dirty: bool,
    /// The model's bounding box, kept in step with the model bytes (see `sync_model`), so the
    /// Setup card can show a stock's place without reading the STEP again.
    model: Option<Bounds>,
}

impl Session {
    /// Open a `.tpc` container. Its edits are saved, so the session starts clean. Its stock boxes
    /// are worked out from the model, which sizes a file's fixed boxes (D-80).
    pub fn open(path: &Path) -> Result<Self, String> {
        let loaded = load_project(path)?;
        let mut doc = Document { project: loaded.project, step: loaded.step };
        let model = model_of(&doc.step);
        resolve_project(&mut doc.project, model)?;
        Ok(Self {
            path: Some(path.to_path_buf()),
            doc,
            warnings: loaded.warnings,
            stack: CommandStack::new(),
            dirty: false,
            model,
        })
    }

    /// The model's top Z, for a depth that starts from the model top (D-81). `None` without a model.
    pub fn model_top(&self) -> Option<f64> {
        self.model.map(|b| b.1[2])
    }

    /// The model's bounding box, or None with no model (D-68).
    pub fn model_bounds(&self) -> Option<Bounds> {
        self.model
    }

    /// Re-read the model bounds after the model bytes may have changed.
    fn sync_model(&mut self) {
        self.model = model_of(&self.doc.step);
    }

    /// The empty project the app starts with and returns to on close (D-68): no file, no model, no
    /// setups. It is not dirty. Its machine is a copy of `profile`.
    pub fn new_empty(profile_id: &str, profile: &MachineProfile) -> Self {
        let project = new_empty_project(profile_id, profile);
        Self {
            path: None,
            doc: Document { project, step: Vec::new() },
            warnings: Vec::new(),
            stack: CommandStack::new(),
            dirty: false,
            model: None,
        }
    }

    /// A project that has no file yet. The first save must be a Save As.
    pub fn new_unsaved(doc: Document) -> Self {
        let model = model_of(&doc.step);
        Self { path: None, doc, warnings: Vec::new(), stack: CommandStack::new(), dirty: true, model }
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn document(&self) -> &Document {
        &self.doc
    }

    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn undo_label(&self) -> Option<String> {
        self.stack.undo_label()
    }

    pub fn redo_label(&self) -> Option<String> {
        self.stack.redo_label()
    }

    /// Apply an edit as one undo step. The project is dirty until it is saved.
    pub fn execute(&mut self, cmd: Box<dyn Command>) -> Result<(), String> {
        self.stack.execute(&mut self.doc, cmd)?;
        self.sync_model();
        self.dirty = true;
        Ok(())
    }

    pub fn undo(&mut self) -> Option<String> {
        let label = self.stack.undo(&mut self.doc);
        if label.is_some() {
            self.sync_model();
            self.dirty = true;
        }
        label
    }

    pub fn redo(&mut self) -> Result<Option<String>, String> {
        let label = self.stack.redo(&mut self.doc)?;
        if label.is_some() {
            self.sync_model();
            self.dirty = true;
        }
        Ok(label)
    }

    /// Save to the file the project was opened from or last saved to.
    pub fn save(&mut self) -> Result<(), String> {
        let path = self.path.clone().ok_or_else(|| "the project has no file yet: use Save As".to_string())?;
        self.write(&path)
    }

    /// Save to `path` and make it the project's file. On failure the previous file and path
    /// are kept, and the project stays dirty.
    pub fn save_as(&mut self, path: &Path) -> Result<(), String> {
        self.write(path)?;
        self.path = Some(path.to_path_buf());
        Ok(())
    }

    /// Update model (spec 4.6): apply the checked STEP as one undo step, then save the container
    /// when the project has a file. If the save fails, the update stays applied and the
    /// project stays dirty.
    pub fn apply_model_update(&mut self, new_step: Vec<u8>) -> Result<(), String> {
        // The update saves the container, which would also write the user's other unsaved edits.
        // A project with no file yet is not saved here, so it is not refused.
        if self.path.is_some() && self.dirty {
            return Err("the project has unsaved edits: save them before updating the model".to_string());
        }
        self.execute(Box::new(ApplyModelUpdate::new(new_step)))?;
        if let Some(path) = self.path.clone() {
            self.write(&path).map_err(|e| format!("update applied but not saved: {e}"))?;
        }
        Ok(())
    }

    /// Update model, preview (spec 4.6): the checks for a new STEP, with nothing changed. Apply
    /// runs the same checks, so the preview and the recorded failures agree.
    pub fn preview_model_update(&self, new_step: &[u8]) -> Result<UpdateReport, String> {
        let old = read_solids(&self.doc.step)?;
        let new = read_solids(new_step)?;
        check_model_update(&self.doc.project, &old, &new)
    }

    /// The post gate (spec 4.6, D-59). Re-runs the checks for every operation against the embedded
    /// model. Stored results that are out of date are replaced in one undoable step. If any
    /// operation fails, nothing is planned and every failed check is listed. Otherwise the
    /// program is planned.
    /// Run the checks and plan the program. With `proceed`, the user has accepted the clearance
    /// warning (D-78): the program is planned at the program clearance, and the project is not changed.
    pub fn plan_for_post(&mut self, proceed: bool) -> Result<Vec<Event>, String> {
        let solids = read_solids(&self.doc.step)?;
        let report = check_model_update(&self.doc.project, &solids, &solids)?;
        let stale = report.ops.iter().any(|o| {
            self.doc.project.operations.iter().find(|p| p.id == o.op_id).is_some_and(|p| p.model_check != o.stored())
        });
        if stale {
            self.execute(Box::new(RefreshModelChecks::default()))?;
        }
        let failed: Vec<String> = report
            .ops
            .iter()
            .filter(|o| !o.is_valid())
            .map(|o| format!("{}: {}", o.op_id, o.failures.join("; ")))
            .collect();
        if !failed.is_empty() {
            return Err(format!("not posted, the model check failed: {}", failed.join(" | ")));
        }
        let tools = ToolLibrary {
            schema_version: 1,
            units: "mm".into(),
            tools: self.doc.project.tools.clone(),
            extra: Default::default(),
        };
        let model_top = self.model_top();
        if proceed {
            let clearance = crate::plan::clearance_check(&self.doc.project, model_top)?.program_clearance;
            let copy = crate::plan::with_program_clearance(&self.doc.project, clearance)?;
            return plan(&copy, &tools, model_top);
        }
        plan(&self.doc.project, &tools, model_top)
    }

    fn write(&mut self, path: &Path) -> Result<(), String> {
        // A container embeds its model, so a project with no model cannot be saved (D-68).
        if self.doc.step.is_empty() {
            return Err("the project has no model yet: import a STEP file before saving".into());
        }
        save_project(path, &self.doc.project, &self.doc.step)?;
        self.dirty = false;
        Ok(())
    }
}

/// The model's bounds, or None when there is no model. A model that cannot be read has no bounds.
fn model_of(step: &[u8]) -> Option<Bounds> {
    if step.is_empty() {
        return None;
    }
    bounds_of_step(step).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::SetParameter;
    use crate::container::{read_archive, write_archive};
    use serde_json::{json, Value};

    fn f1_path() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata/f1/f1.tpc")
    }

    fn step_bytes(rel: &str) -> Vec<u8> {
        std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata/f1").join(rel)).unwrap()
    }

    /// A path in the temp folder, unique to this run and this name.
    fn scratch(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("tpc-session-{}-{name}.tpc", std::process::id()))
    }

    /// A copy of F1's container at a scratch path, so a test can save over it. The copy carries
    /// the F1 depths to the picked-floor form (D-81), as the tests of planning need.
    fn scratch_copy(name: &str) -> PathBuf {
        let dst = scratch(name);
        let mut lp = load_project(&f1_path()).unwrap();
        crate::project::carry_legacy_depths(&mut lp.project);
        save_project(&dst, &lp.project, &lp.step).unwrap();
        dst
    }

    /// A container whose `project.json` says schemaVersion 2.
    fn newer_container(name: &str) -> PathBuf {
        let mut archive = read_archive(&f1_path()).unwrap();
        let mut v: Value = serde_json::from_slice(&archive.project_json).unwrap();
        v["schemaVersion"] = json!(2);
        archive.project_json = serde_json::to_vec(&v).unwrap();
        let dst = scratch(name);
        write_archive(&dst, &archive).unwrap();
        dst
    }

    fn f1_doc() -> Document {
        let mut loaded = load_project(&f1_path()).unwrap();
        crate::project::carry_legacy_depths(&mut loaded.project);
        Document { project: loaded.project, step: loaded.step }
    }

    fn stepover(s: &Session) -> Value {
        s.document().project.operations[0].strategy.parameters["stepover"].clone()
    }

    #[test]
    fn open_starts_clean_with_the_file_as_its_path() {
        let s = Session::open(&f1_path()).unwrap();
        assert!(!s.is_dirty());
        assert_eq!(s.path(), Some(f1_path().as_path()));
        assert_eq!(s.undo_label(), None);
    }

    #[test]
    fn open_refuses_a_newer_schema_version() {
        let path = newer_container("open-newer");
        let err = Session::open(&path).unwrap_err();
        assert!(err.contains("newer than this build"), "{err}");
    }

    #[test]
    fn an_edit_is_dirty_until_save_and_the_saved_file_shows_it() {
        let path = scratch_copy("edit-save");
        let mut s = Session::open(&path).unwrap();
        s.execute(Box::new(SetParameter::new("OP01", "stepover", json!(2.0)))).unwrap();
        assert!(s.is_dirty());
        s.save().unwrap();
        assert!(!s.is_dirty());
        assert_eq!(Session::open(&path).unwrap().document().project.operations[0].strategy.parameters["stepover"], 2.0);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn undo_after_a_save_makes_the_project_dirty_again() {
        let path = scratch_copy("undo-dirty");
        let mut s = Session::open(&path).unwrap();
        s.execute(Box::new(SetParameter::new("OP01", "stepover", json!(2.0)))).unwrap();
        s.save().unwrap();
        s.undo();
        assert!(s.is_dirty());
        assert_eq!(stepover(&s), json!(2.4));
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn save_without_a_file_is_refused() {
        let mut s = Session::new_unsaved(f1_doc());
        assert!(s.is_dirty());
        assert!(s.save().unwrap_err().contains("Save As"));
    }

    #[test]
    fn save_as_writes_a_new_file_and_moves_the_path_and_leaves_the_old_file_alone() {
        let old = scratch_copy("save-as-old");
        let before = std::fs::read(&old).unwrap();
        let mut s = Session::open(&old).unwrap();
        s.execute(Box::new(SetParameter::new("OP01", "stepover", json!(1.8)))).unwrap();

        let new = scratch("save-as-new");
        std::fs::remove_file(&new).ok();
        s.save_as(&new).unwrap();
        assert_eq!(s.path(), Some(new.as_path()));
        assert!(!s.is_dirty());
        assert_eq!(Session::open(&new).unwrap().document().project.operations[0].strategy.parameters["stepover"], 1.8);
        assert_eq!(std::fs::read(&old).unwrap(), before, "the old file was not touched");
        std::fs::remove_file(&old).ok();
        std::fs::remove_file(&new).ok();
    }

    #[test]
    fn a_failed_save_as_keeps_the_path_and_the_dirty_flag() {
        let path = scratch_copy("failed-save-as");
        let mut s = Session::open(&path).unwrap();
        s.execute(Box::new(SetParameter::new("OP01", "stepover", json!(2.0)))).unwrap();
        let missing = std::env::temp_dir().join("tpc-no-such-folder-xyz").join("p.tpc");
        assert!(s.save_as(&missing).is_err());
        assert_eq!(s.path(), Some(path.as_path()));
        assert!(s.is_dirty());
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn save_as_refuses_to_overwrite_a_newer_container() {
        let newer = newer_container("overwrite-newer");
        let before = std::fs::read(&newer).unwrap();
        let mut s = Session::new_unsaved(f1_doc());
        let err = s.save_as(&newer).unwrap_err();
        assert!(err.contains("newer than this build"), "{err}");
        assert_eq!(std::fs::read(&newer).unwrap(), before);
        std::fs::remove_file(&newer).ok();
    }

    #[test]
    fn save_refuses_a_project_newer_than_this_build() {
        let mut doc = f1_doc();
        doc.project.schema_version = 2;
        let path = scratch("project-newer");
        std::fs::remove_file(&path).ok();
        let mut s = Session::new_unsaved(doc);
        let err = s.save_as(&path).unwrap_err();
        assert!(err.contains("newer than this build"), "{err}");
        assert!(!path.exists());
    }

    #[test]
    fn open_keeps_each_stock_box_where_the_file_has_it_and_knows_the_model() {
        let stored = crate::project::load_project(&f1_path()).unwrap().project;
        let s = Session::open(&f1_path()).unwrap();
        assert!(!s.is_dirty(), "sizing a box on open is not an edit");
        assert!(s.model_bounds().is_some());
        for (before, after) in stored.setups.iter().zip(s.document().project.setups.iter()) {
            assert!((before.stock_box.min[0] - after.stock_box.min[0]).abs() < 1e-6);
            assert!((before.stock_box.max[2] - after.stock_box.max[2]).abs() < 1e-6);
        }
    }

    #[test]
    fn apply_model_update_saves_the_container_and_clears_the_dirty_flag() {
        let path = scratch_copy("apply-saves");
        let mut s = Session::open(&path).unwrap();
        s.apply_model_update(step_bytes("f4/f4-c-shifted.step")).unwrap();
        assert!(!s.is_dirty());
        let reopened = Session::open(&path).unwrap();
        assert!(reopened.document().project.operations.iter().all(|o| o.model_check.is_some()));
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn apply_model_update_is_refused_while_edits_are_unsaved_and_changes_nothing() {
        let path = scratch_copy("apply-dirty");
        let before = std::fs::read(&path).unwrap();
        let mut s = Session::open(&path).unwrap();
        s.execute(Box::new(SetParameter::new("OP01", "stepover", json!(2.0)))).unwrap();
        let err = s.apply_model_update(step_bytes("f4/f4-c-shifted.step")).unwrap_err();
        assert!(err.contains("unsaved"), "{err}");
        assert!(s.is_dirty());
        assert_eq!(s.undo_label().as_deref(), Some("Set stepover"));
        assert!(s.document().project.operations.iter().all(|o| o.model_check.is_none()));
        assert_eq!(std::fs::read(&path).unwrap(), before, "the file was not written");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn post_refuses_a_project_whose_stored_checks_are_stale_and_stores_the_fresh_ones() {
        // F1's stored checks say every operation is valid, but this model lowers the bottom to Z -6,
        // so the hole floor OP03 was picked on (Z -8) is no longer on the model. Only the stored
        // result is stale.
        let mut s = Session::new_unsaved(Document { project: f1_doc().project, step: step_bytes("f4/f4-d-shallow-bottom.step") });
        let err = s.plan_for_post(false).unwrap_err();
        assert!(err.contains("OP03") && err.contains("not a level"), "{err}");
        assert!(s.document().project.operations[2].model_check.is_some(), "the fresh result is stored");
        assert_eq!(s.undo_label().as_deref(), Some("Check model"));
        assert!(s.is_dirty());
    }

    #[test]
    fn post_of_a_valid_project_plans_and_adds_no_undo_step() {
        let mut s = Session::new_unsaved(f1_doc());
        let events = s.plan_for_post(false).unwrap();
        assert!(!events.is_empty());
        assert_eq!(s.undo_label(), None, "nothing was out of date, so nothing was stored");
    }

    #[test]
    fn undoing_the_check_restores_the_stale_result() {
        let mut s = Session::new_unsaved(Document { project: f1_doc().project, step: step_bytes("f4/f4-d-shallow-bottom.step") });
        let _ = s.plan_for_post(false);
        s.undo();
        assert_eq!(s.document().project.operations[2].model_check, None);
    }

    #[test]
    fn apply_model_update_on_an_unsaved_project_stays_dirty() {
        let mut s = Session::new_unsaved(f1_doc());
        s.apply_model_update(step_bytes("f4/f4-b-pocket-wall-moved.step")).unwrap();
        assert!(s.is_dirty());
        assert!(s.document().project.operations[0].model_check.is_some());
    }

    #[test]
    fn preview_reports_the_failures_and_changes_nothing() {
        let path = scratch_copy("preview-only");
        let s = Session::open(&path).unwrap();
        let report = s.preview_model_update(&step_bytes("f4/f4-c-shifted.step")).unwrap();
        std::fs::remove_file(&path).ok();
        assert!((report.frame_shift - 3.0).abs() < 1e-6, "shift {}", report.frame_shift);
        assert_eq!(report.ops.len(), 4);
        assert!(report.ops.iter().all(|o| !o.is_valid()));
        assert!(!s.is_dirty());
        assert_eq!(s.undo_label(), None);
        assert!(s.document().project.operations.iter().all(|o| o.model_check.is_none()));
        assert_eq!(s.document().step, step_bytes("f1-fusion.step"));
    }

    #[test]
    fn preview_of_the_same_step_is_all_valid_with_no_shift() {
        let s = Session::new_unsaved(f1_doc());
        let report = s.preview_model_update(&step_bytes("f1-fusion.step")).unwrap();
        assert!(report.frame_shift < 1e-6);
        assert!(report.ops.iter().all(|o| o.is_valid()));
    }

    #[test]
    fn preview_refuses_bytes_that_are_not_step() {
        let s = Session::new_unsaved(f1_doc());
        assert!(s.preview_model_update(b"not a step file").is_err());
    }

    #[test]
    fn the_preview_matches_what_apply_then_records() {
        let mut s = Session::new_unsaved(f1_doc());
        let new = step_bytes("f4/f4-b-pocket-wall-moved.step");
        let report = s.preview_model_update(&new).unwrap();
        s.apply_model_update(new).unwrap();
        for check in &report.ops {
            let op = s.document().project.operations.iter().find(|o| o.id == check.op_id).unwrap();
            let recorded = op.model_check.as_ref().map(|c| c.failed_checks.clone()).unwrap_or_default();
            assert_eq!(recorded, check.failures, "{}", check.op_id);
        }
    }
}
