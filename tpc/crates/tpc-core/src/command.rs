//! Undo and Redo (spec 8.7, D-35): a session-only command stack over edits to a `Project`.
//!
//! Each command records the state it replaces, so `revert` restores the project exactly.
//! The stack is held in memory. It is never written to the `.tpc` file, and it is cleared
//! when the project is closed.

use crate::container::{sha256_hex, STEP_ENTRY};
use crate::project::{settings_for, Document, Geometry, Loop, ModelCheck, Operation, Project, Source};
use crate::strategy::{self, Params};
use crate::update::{check_model_update, check_operation_model, read_solids};
use serde_json::Value;

/// One undoable edit. `apply` makes the change and records the state it replaced. `revert`
/// restores that state. `apply` runs again on redo, so it must overwrite what it recorded.
/// When `apply` fails, the project is left unchanged.
/// `Send` because the open project is shared with the app's command handlers.
pub trait Command: std::fmt::Debug + Send {
    /// Menu label, for example "Set stepover".
    fn label(&self) -> String;
    fn apply(&mut self, doc: &mut Document) -> Result<(), String>;
    /// Called only after a successful `apply`, with the project in the state `apply` left.
    fn revert(&mut self, doc: &mut Document);
}

/// The undo and redo stacks. Held by the session, outside the project.
#[derive(Debug, Default)]
pub struct CommandStack {
    done: Vec<Box<dyn Command>>,
    undone: Vec<Box<dyn Command>>,
}

impl CommandStack {
    pub fn new() -> Self {
        Self::default()
    }

    /// Apply a new command and record it. A new command clears the redo stack. A failed
    /// command is not recorded.
    pub fn execute(&mut self, doc: &mut Document, mut cmd: Box<dyn Command>) -> Result<(), String> {
        cmd.apply(doc)?;
        self.done.push(cmd);
        self.undone.clear();
        Ok(())
    }

    /// Reverse the most recent command. Returns its label, or `None` if there is nothing to undo.
    pub fn undo(&mut self, doc: &mut Document) -> Option<String> {
        let mut cmd = self.done.pop()?;
        let label = cmd.label();
        cmd.revert(doc);
        self.undone.push(cmd);
        Some(label)
    }

    /// Re-apply the most recently undone command. Returns its label, or `None` if there is
    /// nothing to redo.
    pub fn redo(&mut self, doc: &mut Document) -> Result<Option<String>, String> {
        let Some(mut cmd) = self.undone.pop() else {
            return Ok(None);
        };
        let label = cmd.label();
        match cmd.apply(doc) {
            Ok(()) => {
                self.done.push(cmd);
                Ok(Some(label))
            }
            Err(e) => {
                self.undone.push(cmd);
                Err(e)
            }
        }
    }

    /// The label of the command that `undo` would reverse. The UI builds "Undo <label>" from it.
    pub fn undo_label(&self) -> Option<String> {
        self.done.last().map(|c| c.label())
    }

    pub fn redo_label(&self) -> Option<String> {
        self.undone.last().map(|c| c.label())
    }
}

fn op_index(p: &Project, op_id: &str) -> Result<usize, String> {
    p.operations
        .iter()
        .position(|o| o.id == op_id)
        .ok_or_else(|| format!("no operation '{op_id}'"))
}

/// Check one operation against its setup, its tool, and the machine profile (spec 4.4).
fn check_operation(p: &Project, op: &Operation) -> Result<(), String> {
    let setup = p
        .setups
        .iter()
        .find(|s| s.id == op.setup_id)
        .ok_or_else(|| format!("operation '{}' references unknown setupId '{}'", op.id, op.setup_id))?;
    let tool = p
        .tools
        .iter()
        .find(|t| t.id == op.tool_id)
        .ok_or_else(|| format!("operation '{}' references unknown toolId '{}'", op.id, op.tool_id))?;
    settings_for(op, setup, tool, &p.machine.snapshot).map(|_| ())
}

/// Set one declared strategy parameter (for example stepover). Records the whole parameter
/// block, so the revert is exact.
#[derive(Debug)]
pub struct SetParameter {
    op_id: String,
    key: String,
    value: Value,
    old: Option<(Params, Option<ModelCheck>)>,
}

impl SetParameter {
    pub fn new(op_id: &str, key: &str, value: Value) -> Self {
        Self { op_id: op_id.into(), key: key.into(), value, old: None }
    }
}

impl Command for SetParameter {
    fn label(&self) -> String {
        format!("Set {}", self.key)
    }

    fn apply(&mut self, doc: &mut Document) -> Result<(), String> {
        let p = &mut doc.project;
        let i = op_index(p, &self.op_id)?;
        let s = strategy::strategy(&p.operations[i].strategy.id)
            .ok_or_else(|| format!("operation '{}': unknown strategy", self.op_id))?;
        if s.decl(&self.key).is_none() {
            return Err(format!("operation '{}': '{}' is not a parameter of its strategy", self.op_id, self.key));
        }
        let before = p.operations[i].strategy.parameters.clone();
        let before_check = p.operations[i].model_check.clone();
        let outcome = strategy::set_path(&mut p.operations[i].strategy.parameters, &self.key, self.value.clone())
            .and_then(|()| check_operation(p, &p.operations[i]))
            .and_then(|()| stored_check_for(p, &p.operations[i], &doc.step));
        match outcome {
            Err(e) => {
                p.operations[i].strategy.parameters = before;
                Err(e)
            }
            // The edit is kept even when the model check fails, as with a geometry edit (D-57).
            Ok(check) => {
                self.old = Some((before, before_check));
                p.operations[i].model_check = check;
                Ok(())
            }
        }
    }

    fn revert(&mut self, doc: &mut Document) {
        let p = &mut doc.project;
        if let (Ok(i), Some((old, check))) = (op_index(p, &self.op_id), self.old.take()) {
            p.operations[i].strategy.parameters = old;
            p.operations[i].model_check = check;
        }
    }
}

/// Edit several parameters of one operation as one undo step (spec 8.4, D-39). A `None` value
/// resets that field to its resolved default (project defaults, then built-in). Every change
/// is checked before anything is written, so a refused change writes nothing. The edit is kept
/// when the model check fails, as with `SetParameter` (D-57, D-58).
#[derive(Debug)]
pub struct EditParameters {
    op_id: String,
    changes: Vec<(String, Option<Value>)>,
    old: Option<(Params, Option<ModelCheck>)>,
}

impl EditParameters {
    pub fn new(op_id: &str, changes: Vec<(String, Option<Value>)>) -> Self {
        Self { op_id: op_id.into(), changes, old: None }
    }
}

impl Command for EditParameters {
    fn label(&self) -> String {
        format!("Edit {}", self.op_id)
    }

    fn apply(&mut self, doc: &mut Document) -> Result<(), String> {
        let p = &mut doc.project;
        let i = op_index(p, &self.op_id)?;
        if self.changes.is_empty() {
            return Err(format!("operation '{}': no parameters to edit", self.op_id));
        }
        let op = p.operations[i].clone();
        let mut next = op.strategy.parameters.clone();
        for (key, value) in &self.changes {
            let (_, d, _) = p.field_context(&op, key)?;
            let v = match value {
                Some(v) => v.clone(),
                None => p
                    .resolved_default(&op, key)?
                    .ok_or_else(|| format!("'{key}' has no default to reset to"))?,
            };
            strategy::check_value(d, &v).map_err(|e| format!("'{key}': {e}"))?;
            strategy::set_path(&mut next, key, v)?;
        }
        let before_check = op.model_check.clone();
        p.operations[i].strategy.parameters = next;
        let outcome = check_operation(p, &p.operations[i])
            .and_then(|()| stored_check_for(p, &p.operations[i], &doc.step));
        match outcome {
            Err(e) => {
                p.operations[i].strategy.parameters = op.strategy.parameters;
                Err(e)
            }
            Ok(check) => {
                self.old = Some((op.strategy.parameters, before_check));
                p.operations[i].model_check = check;
                Ok(())
            }
        }
    }

    fn revert(&mut self, doc: &mut Document) {
        let p = &mut doc.project;
        if let (Ok(i), Some((old, check))) = (op_index(p, &self.op_id), self.old.take()) {
            p.operations[i].strategy.parameters = old;
            p.operations[i].model_check = check;
        }
    }
}

/// Change an operation's tool. The tool must be in the project's tool copies.
#[derive(Debug)]
pub struct ChangeTool {
    op_id: String,
    tool_id: String,
    old: Option<String>,
}

impl ChangeTool {
    pub fn new(op_id: &str, tool_id: &str) -> Self {
        Self { op_id: op_id.into(), tool_id: tool_id.into(), old: None }
    }
}

impl Command for ChangeTool {
    fn label(&self) -> String {
        "Change tool".into()
    }

    fn apply(&mut self, doc: &mut Document) -> Result<(), String> {
        let p = &mut doc.project;
        let i = op_index(p, &self.op_id)?;
        let before = p.operations[i].tool_id.clone();
        p.operations[i].tool_id = self.tool_id.clone();
        if let Err(e) = check_operation(p, &p.operations[i]) {
            p.operations[i].tool_id = before;
            return Err(e);
        }
        self.old = Some(before);
        Ok(())
    }

    fn revert(&mut self, doc: &mut Document) {
        let p = &mut doc.project;
        if let (Ok(i), Some(old)) = (op_index(p, &self.op_id), self.old.take()) {
            p.operations[i].tool_id = old;
        }
    }
}

/// Rename an operation. The name must not be blank.
#[derive(Debug)]
pub struct RenameOperation {
    op_id: String,
    name: String,
    old: Option<String>,
}

impl RenameOperation {
    pub fn new(op_id: &str, name: &str) -> Self {
        Self { op_id: op_id.into(), name: name.into(), old: None }
    }
}

impl Command for RenameOperation {
    fn label(&self) -> String {
        "Rename operation".into()
    }

    fn apply(&mut self, doc: &mut Document) -> Result<(), String> {
        let p = &mut doc.project;
        if self.name.trim().is_empty() {
            return Err("an operation name cannot be blank".into());
        }
        let i = op_index(p, &self.op_id)?;
        self.old = Some(std::mem::replace(&mut p.operations[i].name, self.name.clone()));
        Ok(())
    }

    fn revert(&mut self, doc: &mut Document) {
        let p = &mut doc.project;
        if let (Ok(i), Some(old)) = (op_index(p, &self.op_id), self.old.take()) {
            p.operations[i].name = old;
        }
    }
}

/// Insert a new operation at a position in program order. Its id must be free.
#[derive(Debug)]
pub struct InsertOperation {
    index: usize,
    op: Operation,
}

impl InsertOperation {
    pub fn new(index: usize, op: Operation) -> Self {
        Self { index, op }
    }
}

impl Command for InsertOperation {
    fn label(&self) -> String {
        "Insert operation".into()
    }

    fn apply(&mut self, doc: &mut Document) -> Result<(), String> {
        let p = &mut doc.project;
        if p.operations.iter().any(|o| o.id == self.op.id) {
            return Err(format!("operation id '{}' is already in use", self.op.id));
        }
        if self.index > p.operations.len() {
            return Err(format!("insert index {} is past the end", self.index));
        }
        check_operation(p, &self.op)?;
        let mut op = self.op.clone();
        op.model_check = stored_check_for(p, &op, &doc.step)?;
        p.operations.insert(self.index, op);
        Ok(())
    }

    fn revert(&mut self, doc: &mut Document) {
        let p = &mut doc.project;
        if let Ok(i) = op_index(p, &self.op.id) {
            p.operations.remove(i);
        }
    }
}

/// Delete an operation. Records the operation and its position for the revert.
#[derive(Debug)]
pub struct DeleteOperation {
    op_id: String,
    removed: Option<(usize, Operation)>,
}

impl DeleteOperation {
    pub fn new(op_id: &str) -> Self {
        Self { op_id: op_id.into(), removed: None }
    }
}

impl Command for DeleteOperation {
    fn label(&self) -> String {
        "Delete operation".into()
    }

    fn apply(&mut self, doc: &mut Document) -> Result<(), String> {
        let p = &mut doc.project;
        let i = op_index(p, &self.op_id)?;
        let op = p.operations.remove(i);
        self.removed = Some((i, op));
        Ok(())
    }

    fn revert(&mut self, doc: &mut Document) {
        let p = &mut doc.project;
        if let Some((i, op)) = self.removed.take() {
            p.operations.insert(i, op);
        }
    }
}

/// Move an operation to a new position in program order.
#[derive(Debug)]
pub struct MoveOperation {
    op_id: String,
    to: usize,
    from: Option<usize>,
}

impl MoveOperation {
    pub fn new(op_id: &str, to: usize) -> Self {
        Self { op_id: op_id.into(), to, from: None }
    }
}

impl Command for MoveOperation {
    fn label(&self) -> String {
        "Move operation".into()
    }

    fn apply(&mut self, doc: &mut Document) -> Result<(), String> {
        let p = &mut doc.project;
        let i = op_index(p, &self.op_id)?;
        if self.to >= p.operations.len() {
            return Err(format!("move index {} is past the last operation", self.to));
        }
        let op = p.operations.remove(i);
        p.operations.insert(self.to, op);
        self.from = Some(i);
        Ok(())
    }

    fn revert(&mut self, doc: &mut Document) {
        let p = &mut doc.project;
        if let (Ok(i), Some(from)) = (op_index(p, &self.op_id), self.from.take()) {
            let op = p.operations.remove(i);
            p.operations.insert(from, op);
        }
    }
}

/// Update model (spec 4.6, D-26). The new STEP is checked against the document's current model
/// and the operations' stored coordinates. On apply, the new STEP replaces the embedded one,
/// `source.sha256` is set, and each operation's `modelCheck` holds its failed checks, or is
/// cleared when it passed. This is one undo step. Saving the container is the caller's job.
#[derive(Debug)]
pub struct ApplyModelUpdate {
    new_step: Vec<u8>,
    saved: Option<Saved>,
}

/// What an apply replaces, so that undo restores it exactly.
#[derive(Debug, Clone)]
struct Saved {
    step: Vec<u8>,
    source: Option<Source>,
    model_checks: Vec<(String, Option<ModelCheck>)>,
}

impl ApplyModelUpdate {
    pub fn new(new_step: Vec<u8>) -> Self {
        Self { new_step, saved: None }
    }
}

impl Command for ApplyModelUpdate {
    fn label(&self) -> String {
        "Update model".into()
    }

    fn apply(&mut self, doc: &mut Document) -> Result<(), String> {
        // Every fallible step runs before the document changes.
        let report = check_model_update(&doc.project, &read_solids(&doc.step)?, &read_solids(&self.new_step)?)?;
        let sha = sha256_hex(&self.new_step);
        let saved = Saved {
            step: doc.step.clone(),
            source: doc.project.source.clone(),
            model_checks: doc.project.operations.iter().map(|o| (o.id.clone(), o.model_check.clone())).collect(),
        };

        doc.step = self.new_step.clone();
        let source = doc.project.source.get_or_insert_with(|| Source {
            kind: "step".into(),
            entry: Some(STEP_ENTRY.into()),
            original_name: None,
            sha256: None,
            extra: Default::default(),
        });
        source.sha256 = Some(sha);
        for op_check in report.ops {
            if let Some(op) = doc.project.operations.iter_mut().find(|o| o.id == op_check.op_id) {
                op.model_check = if op_check.is_valid() {
                    None
                } else {
                    Some(ModelCheck { valid: false, failed_checks: op_check.failures, extra: Default::default() })
                };
            }
        }
        self.saved = Some(saved);
        Ok(())
    }

    fn revert(&mut self, doc: &mut Document) {
        let Some(saved) = self.saved.clone() else {
            return;
        };
        doc.step = saved.step;
        doc.project.source = saved.source;
        for (id, check) in saved.model_checks {
            if let Some(op) = doc.project.operations.iter_mut().find(|o| o.id == id) {
                op.model_check = check;
            }
        }
    }
}

/// Replace an operation's picked geometry (spec 4.5): loops for a milling strategy, points for a
/// drill cycle. The new geometry is checked against the embedded model (spec 4.6 checks 2 to 5,
/// D-57), and the operation's `modelCheck` holds the failed checks, or is cleared when it passed.
/// Geometry and check change in the same command, so undo restores both.
#[derive(Debug)]
pub struct SetGeometry {
    op_id: String,
    geometry: Geometry,
    saved: Option<(Geometry, Option<ModelCheck>)>,
}

impl SetGeometry {
    pub fn new(op_id: &str, geometry: Geometry) -> Self {
        Self { op_id: op_id.into(), geometry, saved: None }
    }
}

/// The `modelCheck` an operation stores against the embedded model (spec 4.5, D-57): the failed
/// checks, or `None` when every check passes. Used by every command that changes an operation's
/// geometry or a checked parameter, so the stored result is never stale.
fn stored_check_for(project: &Project, op: &Operation, step: &[u8]) -> Result<Option<ModelCheck>, String> {
    Ok(check_operation_model(project, op, &read_solids(step)?)?.stored())
}

/// Re-run the 4.6 checks for every operation against the embedded model and store the results
/// (D-59). Post runs this when a stored result is out of date. It is one undo step, "Check model".
#[derive(Debug, Default)]
pub struct RefreshModelChecks {
    saved: Option<Vec<(String, Option<ModelCheck>)>>,
}

impl Command for RefreshModelChecks {
    fn label(&self) -> String {
        "Check model".into()
    }

    fn apply(&mut self, doc: &mut Document) -> Result<(), String> {
        // The model is checked against itself: no frame shift, and each operation's own
        // coordinates are checked for fit.
        let solids = read_solids(&doc.step)?;
        let report = check_model_update(&doc.project, &solids, &solids)?;
        let saved = doc.project.operations.iter().map(|o| (o.id.clone(), o.model_check.clone())).collect();
        for op_check in report.ops {
            if let Some(op) = doc.project.operations.iter_mut().find(|o| o.id == op_check.op_id) {
                op.model_check = op_check.stored();
            }
        }
        self.saved = Some(saved);
        Ok(())
    }

    fn revert(&mut self, doc: &mut Document) {
        let Some(saved) = self.saved.take() else {
            return;
        };
        for (id, check) in saved {
            if let Some(op) = doc.project.operations.iter_mut().find(|o| o.id == id) {
                op.model_check = check;
            }
        }
    }
}

/// A drill cycle takes points only. A milling strategy takes an outline loop and optional
/// island loops, and each loop needs at least three vertices. This only checks the kind of
/// geometry. The model check is done in `apply`.
fn check_geometry_kind(op: &Operation, g: &Geometry) -> Result<(), String> {
    let loop_ok = |l: &Loop| l.vertices.len() >= 3;
    if op.strategy.id == "drill.cycle" {
        if g.outline.is_some() || !g.islands.is_empty() {
            return Err(format!("operation '{}': a drill cycle takes points, not loops", op.id));
        }
        if g.points.is_empty() {
            return Err(format!("operation '{}': a drill cycle needs at least one point", op.id));
        }
        return Ok(());
    }
    if !g.points.is_empty() {
        return Err(format!("operation '{}': a milling strategy takes loops, not points", op.id));
    }
    match &g.outline {
        None => Err(format!("operation '{}': a milling strategy needs an outline", op.id)),
        Some(l) if !loop_ok(l) => Err(format!("operation '{}': an outline needs at least three vertices", op.id)),
        Some(_) if g.islands.iter().any(|i| !loop_ok(i)) => {
            Err(format!("operation '{}': an island needs at least three vertices", op.id))
        }
        Some(_) => Ok(()),
    }
}

impl Command for SetGeometry {
    fn label(&self) -> String {
        "Edit geometry".into()
    }

    fn apply(&mut self, doc: &mut Document) -> Result<(), String> {
        let p = &mut doc.project;
        let i = op_index(p, &self.op_id)?;
        check_geometry_kind(&p.operations[i], &self.geometry)?;
        // Every fallible step runs before the document changes.
        let mut candidate = p.operations[i].clone();
        candidate.geometry = self.geometry.clone();
        let check = stored_check_for(p, &candidate, &doc.step)?;
        let op = &mut p.operations[i];
        self.saved = Some((op.geometry.clone(), op.model_check.clone()));
        op.geometry = candidate.geometry;
        op.model_check = check;
        Ok(())
    }

    fn revert(&mut self, doc: &mut Document) {
        let p = &mut doc.project;
        if let (Some((geometry, check)), Ok(i)) = (self.saved.clone(), op_index(p, &self.op_id)) {
            p.operations[i].geometry = geometry;
            p.operations[i].model_check = check;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::DrillPoint;
    use serde_json::Map;
    use crate::project::{load_project, Document};
    use serde_json::json;
    use std::path::PathBuf;

    fn f1() -> Document {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata/f1/f1.tpc");
        let loaded = load_project(&path).unwrap();
        Document { project: loaded.project, step: loaded.step }
    }

    /// The whole project as text. Equal text means equal project bytes (spec 8.7).
    fn bytes(d: &Document) -> (String, Vec<u8>) {
        (serde_json::to_string(&d.project).unwrap(), d.step.clone())
    }

    fn ids(d: &Document) -> Vec<&str> {
        d.project.operations.iter().map(|o| o.id.as_str()).collect()
    }

    #[test]
    fn undo_restores_the_project_exactly() {
        let mut p = f1();
        let before = bytes(&p);
        let mut st = CommandStack::new();
        st.execute(&mut p, Box::new(SetParameter::new("OP01", "stepover", json!(2.0)))).unwrap();
        assert_eq!(p.project.operations[0].strategy.parameters["stepover"], 2.0);
        assert_eq!(st.undo(&mut p).as_deref(), Some("Set stepover"));
        assert_eq!(bytes(&p), before);
    }

    #[test]
    fn redo_gives_the_same_bytes_as_the_first_apply() {
        let mut p = f1();
        let mut st = CommandStack::new();
        st.execute(&mut p, Box::new(SetParameter::new("OP01", "stepover", json!(2.0)))).unwrap();
        let after = bytes(&p);
        st.undo(&mut p);
        assert_eq!(st.redo(&mut p).unwrap().as_deref(), Some("Set stepover"));
        assert_eq!(bytes(&p), after);
    }

    #[test]
    fn a_new_command_after_undo_clears_the_redo_stack() {
        let mut p = f1();
        let mut st = CommandStack::new();
        st.execute(&mut p, Box::new(SetParameter::new("OP01", "stepover", json!(2.0)))).unwrap();
        st.undo(&mut p);
        assert_eq!(st.redo_label(), Some("Set stepover".to_string()));
        st.execute(&mut p, Box::new(SetParameter::new("OP01", "stepover", json!(1.8)))).unwrap();
        assert_eq!(st.redo_label(), None);
        assert_eq!(st.redo(&mut p).unwrap(), None);
        assert_eq!(p.project.operations[0].strategy.parameters["stepover"], 1.8);
    }

    #[test]
    fn a_failed_command_is_not_recorded_and_leaves_the_project_unchanged() {
        let mut p = f1();
        let before = bytes(&p);
        let mut st = CommandStack::new();
        // feedXY is a number in the strategy declaration; a string must be refused.
        assert!(st.execute(&mut p, Box::new(SetParameter::new("OP01", "feedXY", json!("fast")))).is_err());
        // A key the strategy does not declare is refused too.
        assert!(st.execute(&mut p, Box::new(SetParameter::new("OP01", "noSuchKey", json!(1)))).is_err());
        assert_eq!(bytes(&p), before);
        assert_eq!(st.undo_label(), None);
    }

    #[test]
    fn edit_parameters_is_one_undo_step_and_undo_restores_exactly() {
        let mut p = f1();
        let before = bytes(&p);
        let mut st = CommandStack::new();
        let changes = vec![("feedXY".to_string(), Some(json!(900.0))), ("stepover".to_string(), Some(json!(2.0)))];
        st.execute(&mut p, Box::new(EditParameters::new("OP01", changes))).unwrap();
        assert_eq!(p.project.operations[0].strategy.parameters["feedXY"], 900.0);
        assert_eq!(p.project.operations[0].strategy.parameters["stepover"], 2.0);
        assert_eq!(st.undo_label(), Some("Edit OP01".to_string()));
        assert_eq!(st.undo(&mut p).as_deref(), Some("Edit OP01"));
        assert_eq!(bytes(&p), before);
    }

    #[test]
    fn edit_parameters_refuses_a_bad_value_and_writes_nothing() {
        let mut p = f1();
        let before = bytes(&p);
        let mut st = CommandStack::new();
        let changes = vec![("stepover".to_string(), Some(json!(2.0))), ("feedXY".to_string(), Some(json!("fast")))];
        let err = st.execute(&mut p, Box::new(EditParameters::new("OP01", changes))).unwrap_err();
        assert!(err.contains("feedXY"), "the failing field is named: {err}");
        assert_eq!(bytes(&p), before, "the valid change in the same batch is not written either");
        assert_eq!(st.undo_label(), None);
    }

    #[test]
    fn edit_parameters_refuses_an_empty_batch_and_an_undeclared_key() {
        let mut p = f1();
        let mut st = CommandStack::new();
        assert!(st.execute(&mut p, Box::new(EditParameters::new("OP01", vec![]))).is_err());
        let changes = vec![("noSuchKey".to_string(), Some(json!(1)))];
        assert!(st.execute(&mut p, Box::new(EditParameters::new("OP01", changes))).is_err());
        assert_eq!(st.undo_label(), None);
    }

    #[test]
    fn resetting_a_field_resolves_its_default_again() {
        let mut p = f1();
        let default = p.project.resolved_default(&p.project.operations[0], "stepover").unwrap().unwrap();
        let mut st = CommandStack::new();
        st.execute(&mut p, Box::new(EditParameters::new("OP01", vec![("stepover".into(), Some(json!(2.0)))]))).unwrap();
        st.execute(&mut p, Box::new(EditParameters::new("OP01", vec![("stepover".into(), None)]))).unwrap();
        assert_eq!(p.project.operations[0].strategy.parameters["stepover"], default);
        assert_eq!(st.undo_label(), Some("Edit OP01".to_string()));
    }

    #[test]
    fn resetting_an_undeclared_field_is_refused() {
        let mut p = f1();
        let before = bytes(&p);
        let mut st = CommandStack::new();
        let reset = vec![("noSuchKey".to_string(), None)];
        assert!(st.execute(&mut p, Box::new(EditParameters::new("OP01", reset))).is_err());
        assert_eq!(bytes(&p), before);
    }

    #[test]
    fn undo_reverses_the_most_recent_command_whatever_object_it_touched() {
        let mut p = f1();
        let original = bytes(&p);
        let mut st = CommandStack::new();
        st.execute(&mut p, Box::new(SetParameter::new("OP01", "stepover", json!(2.0)))).unwrap();
        let mut extra = p.project.operations[1].clone();
        extra.id = "OP05".into();
        extra.name = "Extra contour".into();
        st.execute(&mut p, Box::new(InsertOperation::new(2, extra))).unwrap();
        assert_eq!(st.undo_label(), Some("Insert operation".to_string()));

        assert_eq!(st.undo(&mut p).as_deref(), Some("Insert operation"));
        assert_eq!(ids(&p), ["OP01", "OP02", "OP03", "OP04"]);
        assert_eq!(p.project.operations[0].strategy.parameters["stepover"], 2.0, "earlier edit still in place");

        assert_eq!(st.undo(&mut p).as_deref(), Some("Set stepover"));
        assert_eq!(bytes(&p), original);
        assert_eq!(st.undo(&mut p), None);
    }

    #[test]
    fn insert_rejects_an_id_already_in_use() {
        let mut p = f1();
        let before = bytes(&p);
        let mut st = CommandStack::new();
        let dup = p.project.operations[0].clone();
        assert!(st.execute(&mut p, Box::new(InsertOperation::new(0, dup))).is_err());
        assert_eq!(bytes(&p), before);
    }

    #[test]
    fn delete_and_undo_put_the_operation_back_at_its_index() {
        let mut p = f1();
        let original = bytes(&p);
        let mut st = CommandStack::new();
        st.execute(&mut p, Box::new(DeleteOperation::new("OP02"))).unwrap();
        assert_eq!(ids(&p), ["OP01", "OP03", "OP04"]);
        st.undo(&mut p);
        assert_eq!(bytes(&p), original);
    }

    #[test]
    fn move_and_undo_restore_the_order() {
        let mut p = f1();
        let original = bytes(&p);
        let mut st = CommandStack::new();
        st.execute(&mut p, Box::new(MoveOperation::new("OP01", 3))).unwrap();
        assert_eq!(ids(&p), ["OP02", "OP03", "OP04", "OP01"]);
        st.undo(&mut p);
        assert_eq!(bytes(&p), original);
    }

    #[test]
    fn move_to_an_index_past_the_end_is_refused() {
        let mut p = f1();
        let before = bytes(&p);
        let mut st = CommandStack::new();
        assert!(st.execute(&mut p, Box::new(MoveOperation::new("OP01", 4))).is_err());
        assert_eq!(bytes(&p), before);
    }

    #[test]
    fn rename_and_undo_restore_the_name() {
        let mut p = f1();
        let original = bytes(&p);
        let mut st = CommandStack::new();
        st.execute(&mut p, Box::new(RenameOperation::new("OP01", "Renamed"))).unwrap();
        assert_eq!(p.project.operations[0].name, "Renamed");
        st.undo(&mut p);
        assert_eq!(bytes(&p), original);
        assert!(st.execute(&mut p, Box::new(RenameOperation::new("OP01", "  "))).is_err());
    }

    #[test]
    fn change_tool_refuses_a_tool_not_in_the_project() {
        let mut p = f1();
        let before = bytes(&p);
        let mut st = CommandStack::new();
        assert!(st.execute(&mut p, Box::new(ChangeTool::new("OP01", "no-such-tool"))).is_err());
        assert_eq!(bytes(&p), before);
    }

    #[test]
    fn empty_stacks_report_nothing_to_undo_or_redo() {
        let mut p = f1();
        let mut st = CommandStack::new();
        assert_eq!(st.undo(&mut p), None);
        assert_eq!(st.redo(&mut p).unwrap(), None);
        assert_eq!(st.undo_label(), None);
        assert_eq!(st.redo_label(), None);
    }

    fn step_bytes(rel: &str) -> Vec<u8> {
        std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata/f1").join(rel)).unwrap()
    }

    #[test]
    fn apply_replaces_the_step_and_marks_the_failed_operations() {
        let mut d = f1();
        let mut st = CommandStack::new();
        let shifted = step_bytes("f4/f4-c-shifted.step");
        st.execute(&mut d, Box::new(ApplyModelUpdate::new(shifted.clone()))).unwrap();
        assert_eq!(d.step, shifted);
        assert_eq!(st.undo_label(), Some("Update model".to_string()));
        for op in &d.project.operations {
            let check = op.model_check.as_ref().unwrap_or_else(|| panic!("{} has no modelCheck", op.id));
            assert!(!check.valid && !check.failed_checks.is_empty(), "{}: {:?}", op.id, check);
        }
        let sha = d.project.source.as_ref().unwrap().sha256.clone();
        assert_eq!(sha.as_deref(), Some(sha256_hex(&shifted).as_str()));
    }

    #[test]
    fn apply_of_the_same_step_leaves_every_operation_without_a_model_check() {
        let mut d = f1();
        let mut st = CommandStack::new();
        st.execute(&mut d, Box::new(ApplyModelUpdate::new(step_bytes("f1-fusion.step")))).unwrap();
        assert!(d.project.operations.iter().all(|o| o.model_check.is_none()));
    }

    #[test]
    fn undo_restores_the_step_the_source_and_every_model_check() {
        let mut d = f1();
        let before = bytes(&d);
        let mut st = CommandStack::new();
        st.execute(&mut d, Box::new(ApplyModelUpdate::new(step_bytes("f4/f4-d-shallow-bottom.step")))).unwrap();
        assert_ne!(bytes(&d), before);
        st.undo(&mut d);
        assert_eq!(bytes(&d), before);
    }

    #[test]
    fn redo_gives_the_same_state_as_the_first_apply() {
        let mut d = f1();
        let mut st = CommandStack::new();
        st.execute(&mut d, Box::new(ApplyModelUpdate::new(step_bytes("f4/f4-b-pocket-wall-moved.step")))).unwrap();
        let after = bytes(&d);
        st.undo(&mut d);
        st.redo(&mut d).unwrap();
        assert_eq!(bytes(&d), after);
    }

    #[test]
    fn a_step_that_does_not_read_is_refused_and_nothing_changes() {
        let mut d = f1();
        let before = bytes(&d);
        let mut st = CommandStack::new();
        assert!(st.execute(&mut d, Box::new(ApplyModelUpdate::new(b"not a step file".to_vec()))).is_err());
        assert_eq!(bytes(&d), before);
        assert_eq!(st.undo_label(), None);
    }

    #[test]
    fn failed_checks_survive_a_save_and_load() {
        let mut d = f1();
        let mut st = CommandStack::new();
        st.execute(&mut d, Box::new(ApplyModelUpdate::new(step_bytes("f4/f4-b-pocket-wall-moved.step")))).unwrap();
        let path = std::env::temp_dir().join(format!("tpc-modelcheck-{}.tpc", std::process::id()));
        crate::project::save_project(&path, &d.project, &d.step).unwrap();
        let loaded = crate::project::load_project(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(loaded.project, d.project);
        assert_eq!(loaded.step, d.step);
        let op1 = loaded.project.operations.iter().find(|o| o.id == "OP01").unwrap();
        assert_eq!(op1.model_check.as_ref().unwrap().failed_checks.len(), 2);
    }


    fn stored_check(d: &Document, id: &str) -> Option<ModelCheck> {
        d.project.operations.iter().find(|o| o.id == id).unwrap().model_check.clone()
    }

    fn outline(vertices: &[[f64; 3]]) -> Geometry {
        Geometry { outline: Some(Loop { vertices: vertices.to_vec(), extra: Map::new() }), islands: Vec::new(), points: Vec::new(), face_name: None, extra: Map::new() }
    }

    fn points(xy: &[(f64, f64)]) -> Geometry {
        let points = xy.iter().map(|&(x, y)| DrillPoint { x, y, extra: Map::new() }).collect();
        Geometry { outline: None, islands: Vec::new(), points, face_name: None, extra: Map::new() }
    }

    fn box_outline() -> Geometry {
        outline(&[[-20.0, -10.0, 0.0], [20.0, -10.0, 0.0], [20.0, 10.0, 0.0], [-20.0, 10.0, 0.0]])
    }

    /// The pocket rim of the F1 model, at the top face: every vertex is on a model edge.
    fn rim_outline() -> Geometry {
        outline(&[[15.0, -10.0, 0.0], [15.0, 10.0, 0.0], [-15.0, 10.0, 0.0], [-15.0, -10.0, 0.0]])
    }

    #[test]
    fn set_geometry_that_matches_the_embedded_model_clears_that_operations_check_only() {
        let mut d = f1();
        let mut st = CommandStack::new();
        st.execute(&mut d, Box::new(ApplyModelUpdate::new(step_bytes("f4/f4-c-shifted.step")))).unwrap();
        assert!(stored_check(&d, "OP03").is_some());
        // The shifted model has its holes at Y + 3.
        st.execute(&mut d, Box::new(SetGeometry::new("OP03", points(&[(-26.0, 3.0)])))).unwrap();
        assert_eq!(d.project.operations[2].geometry.points[0].y, 3.0);
        assert_eq!(stored_check(&d, "OP03"), None);
        assert!(stored_check(&d, "OP04").is_some(), "other operations keep their checks");
    }

    #[test]
    fn set_geometry_that_misses_the_embedded_model_stores_the_failed_check() {
        let mut d = f1();
        let mut st = CommandStack::new();
        assert_eq!(stored_check(&d, "OP03"), None);
        st.execute(&mut d, Box::new(SetGeometry::new("OP03", points(&[(-25.0, 1.0)])))).unwrap();
        let check = stored_check(&d, "OP03").expect("the edit is checked against the model");
        assert!(!check.valid);
        assert_eq!(check.failed_checks.len(), 1, "{:?}", check.failed_checks);
        assert!(check.failed_checks[0].starts_with("drill point 0"), "{:?}", check.failed_checks);
        assert_eq!(stored_check(&d, "OP04"), None, "other operations are not checked");
        st.undo(&mut d);
        assert_eq!(stored_check(&d, "OP03"), None, "undo restores the earlier check");
    }

    #[test]
    fn set_geometry_replaces_an_outline_and_undo_restores_geometry_and_check() {
        let mut d = f1();
        let mut st = CommandStack::new();
        st.execute(&mut d, Box::new(ApplyModelUpdate::new(step_bytes("f4/f4-d-shallow-bottom.step")))).unwrap();
        assert_eq!(stored_check(&d, "OP02"), None, "F4 (d) leaves the contour valid");
        let before = bytes(&d);
        st.execute(&mut d, Box::new(SetGeometry::new("OP02", rim_outline()))).unwrap();
        assert_eq!(stored_check(&d, "OP02"), None);
        assert_eq!(st.undo_label(), Some("Edit geometry".to_string()));
        st.undo(&mut d);
        assert_eq!(bytes(&d), before);
    }

    #[test]
    fn set_geometry_with_an_outline_off_the_model_stores_the_failed_check() {
        let mut d = f1();
        let mut st = CommandStack::new();
        // (7, 7) is inside the pocket and on no model edge at Z 0.
        let off_model = outline(&[[7.0, 7.0, 0.0], [8.0, 7.0, 0.0], [8.0, 8.0, 0.0]]);
        st.execute(&mut d, Box::new(SetGeometry::new("OP02", off_model))).unwrap();
        let check = stored_check(&d, "OP02").expect("the edit is checked against the model");
        assert!(check.failed_checks.iter().any(|f| f.starts_with("outline vertex")), "{:?}", check.failed_checks);
    }

    #[test]
    fn a_parameter_edit_is_checked_against_the_embedded_model() {
        // F4 (d) raises the model bottom to Z -6. OP01 is valid at depthBottom -4.
        let mut d = f1();
        let mut st = CommandStack::new();
        st.execute(&mut d, Box::new(ApplyModelUpdate::new(step_bytes("f4/f4-d-shallow-bottom.step")))).unwrap();
        assert_eq!(stored_check(&d, "OP01"), None);
        let before = bytes(&d);
        st.execute(&mut d, Box::new(SetParameter::new("OP01", "depthBottom", json!(-7.0)))).unwrap();
        let check = stored_check(&d, "OP01").expect("the edit is checked against the model");
        assert!(!check.valid);
        assert!(check.failed_checks.iter().any(|f| f.starts_with("depth bottom")), "{:?}", check.failed_checks);
        st.undo(&mut d);
        assert_eq!(bytes(&d), before, "undo restores the parameter and the stored check");
    }

    #[test]
    fn a_parameter_edit_that_fixes_the_model_clears_the_stored_check() {
        let mut d = f1();
        let mut st = CommandStack::new();
        st.execute(&mut d, Box::new(ApplyModelUpdate::new(step_bytes("f4/f4-d-shallow-bottom.step")))).unwrap();
        assert!(stored_check(&d, "OP03").is_some());
        st.execute(&mut d, Box::new(SetParameter::new("OP03", "zBottom", json!(-5.0)))).unwrap();
        assert_eq!(stored_check(&d, "OP03"), None);
    }

    #[test]
    fn an_inserted_operation_is_checked_against_the_embedded_model() {
        let mut d = f1();
        let mut st = CommandStack::new();
        st.execute(&mut d, Box::new(ApplyModelUpdate::new(step_bytes("f4/f4-d-shallow-bottom.step")))).unwrap();
        let mut op = d.project.operations[0].clone();
        op.id = "OP05".into();
        op.name = "Deeper pocket".into();
        op.model_check = None;
        crate::strategy::set_path(&mut op.strategy.parameters, "depthBottom", json!(-7.0)).unwrap();
        st.execute(&mut d, Box::new(InsertOperation::new(4, op))).unwrap();
        let check = stored_check(&d, "OP05").expect("the inserted operation is checked");
        assert!(check.failed_checks.iter().any(|f| f.starts_with("depth bottom")), "{:?}", check.failed_checks);
    }

    #[test]
    fn redo_gives_the_same_state_as_the_first_edit() {
        let mut d = f1();
        let mut st = CommandStack::new();
        st.execute(&mut d, Box::new(SetGeometry::new("OP03", points(&[(-25.0, 1.0)])))).unwrap();
        let after = bytes(&d);
        st.undo(&mut d);
        st.redo(&mut d).unwrap();
        assert_eq!(bytes(&d), after);
    }

    #[test]
    fn a_drill_cycle_takes_points_and_a_milling_operation_takes_loops() {
        let mut d = f1();
        let mut st = CommandStack::new();
        let before = bytes(&d);
        assert!(st.execute(&mut d, Box::new(SetGeometry::new("OP03", box_outline()))).is_err());
        assert!(st.execute(&mut d, Box::new(SetGeometry::new("OP02", points(&[(1.0, 1.0)])))).is_err());
        assert_eq!(bytes(&d), before);
        assert_eq!(st.undo_label(), None);
    }

    #[test]
    fn a_loop_needs_three_vertices_and_a_drill_needs_a_point() {
        let mut d = f1();
        let mut st = CommandStack::new();
        let before = bytes(&d);
        assert!(st.execute(&mut d, Box::new(SetGeometry::new("OP02", outline(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]])))).is_err());
        assert!(st.execute(&mut d, Box::new(SetGeometry::new("OP03", points(&[])))).is_err());
        assert_eq!(bytes(&d), before);
    }

    #[test]
    fn a_milling_operation_needs_an_outline() {
        let mut d = f1();
        let mut st = CommandStack::new();
        assert!(st.execute(&mut d, Box::new(SetGeometry::new("OP01", points(&[(1.0, 1.0)])))).is_err());
    }
}
