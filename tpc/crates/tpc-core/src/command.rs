//! Undo and Redo (spec 8.7, D-35): a session-only command stack over edits to a `Project`.
//!
//! Each command records the state it replaces, so `revert` restores the project exactly.
//! The stack is held in memory. It is never written to the `.tpc` file, and it is cleared
//! when the project is closed.

use crate::project::{settings_for, Operation, Project};
use crate::strategy::{self, Params};
use serde_json::Value;

/// One undoable edit. `apply` makes the change and records the state it replaced. `revert`
/// restores that state. `apply` runs again on redo, so it must overwrite what it recorded.
/// When `apply` fails, the project is left unchanged.
pub trait Command: std::fmt::Debug {
    /// Menu label, for example "Set stepover".
    fn label(&self) -> String;
    fn apply(&mut self, p: &mut Project) -> Result<(), String>;
    /// Called only after a successful `apply`, with the project in the state `apply` left.
    fn revert(&mut self, p: &mut Project);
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
    pub fn execute(&mut self, p: &mut Project, mut cmd: Box<dyn Command>) -> Result<(), String> {
        cmd.apply(p)?;
        self.done.push(cmd);
        self.undone.clear();
        Ok(())
    }

    /// Reverse the most recent command. Returns its label, or `None` if there is nothing to undo.
    pub fn undo(&mut self, p: &mut Project) -> Option<String> {
        let mut cmd = self.done.pop()?;
        let label = cmd.label();
        cmd.revert(p);
        self.undone.push(cmd);
        Some(label)
    }

    /// Re-apply the most recently undone command. Returns its label, or `None` if there is
    /// nothing to redo.
    pub fn redo(&mut self, p: &mut Project) -> Result<Option<String>, String> {
        let Some(mut cmd) = self.undone.pop() else {
            return Ok(None);
        };
        let label = cmd.label();
        match cmd.apply(p) {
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
    old: Option<Params>,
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

    fn apply(&mut self, p: &mut Project) -> Result<(), String> {
        let i = op_index(p, &self.op_id)?;
        let s = strategy::strategy(&p.operations[i].strategy.id)
            .ok_or_else(|| format!("operation '{}': unknown strategy", self.op_id))?;
        if s.decl(&self.key).is_none() {
            return Err(format!("operation '{}': '{}' is not a parameter of its strategy", self.op_id, self.key));
        }
        let before = p.operations[i].strategy.parameters.clone();
        let checked = strategy::set_path(&mut p.operations[i].strategy.parameters, &self.key, self.value.clone())
            .and_then(|()| check_operation(p, &p.operations[i]));
        if let Err(e) = checked {
            p.operations[i].strategy.parameters = before;
            return Err(e);
        }
        self.old = Some(before);
        Ok(())
    }

    fn revert(&mut self, p: &mut Project) {
        if let (Ok(i), Some(old)) = (op_index(p, &self.op_id), self.old.take()) {
            p.operations[i].strategy.parameters = old;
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

    fn apply(&mut self, p: &mut Project) -> Result<(), String> {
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

    fn revert(&mut self, p: &mut Project) {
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

    fn apply(&mut self, p: &mut Project) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("an operation name cannot be blank".into());
        }
        let i = op_index(p, &self.op_id)?;
        self.old = Some(std::mem::replace(&mut p.operations[i].name, self.name.clone()));
        Ok(())
    }

    fn revert(&mut self, p: &mut Project) {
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

    fn apply(&mut self, p: &mut Project) -> Result<(), String> {
        if p.operations.iter().any(|o| o.id == self.op.id) {
            return Err(format!("operation id '{}' is already in use", self.op.id));
        }
        if self.index > p.operations.len() {
            return Err(format!("insert index {} is past the end", self.index));
        }
        check_operation(p, &self.op)?;
        p.operations.insert(self.index, self.op.clone());
        Ok(())
    }

    fn revert(&mut self, p: &mut Project) {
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

    fn apply(&mut self, p: &mut Project) -> Result<(), String> {
        let i = op_index(p, &self.op_id)?;
        let op = p.operations.remove(i);
        self.removed = Some((i, op));
        Ok(())
    }

    fn revert(&mut self, p: &mut Project) {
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

    fn apply(&mut self, p: &mut Project) -> Result<(), String> {
        let i = op_index(p, &self.op_id)?;
        if self.to >= p.operations.len() {
            return Err(format!("move index {} is past the last operation", self.to));
        }
        let op = p.operations.remove(i);
        p.operations.insert(self.to, op);
        self.from = Some(i);
        Ok(())
    }

    fn revert(&mut self, p: &mut Project) {
        if let (Ok(i), Some(from)) = (op_index(p, &self.op_id), self.from.take()) {
            let op = p.operations.remove(i);
            p.operations.insert(from, op);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{load_project, Project};
    use serde_json::json;
    use std::path::PathBuf;

    fn f1() -> Project {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata/f1/project.tpc.json");
        load_project(&path).unwrap().project
    }

    /// The whole project as text. Equal text means equal project bytes (spec 8.7).
    fn bytes(p: &Project) -> String {
        serde_json::to_string(p).unwrap()
    }

    fn ids(p: &Project) -> Vec<&str> {
        p.operations.iter().map(|o| o.id.as_str()).collect()
    }

    #[test]
    fn undo_restores_the_project_exactly() {
        let mut p = f1();
        let before = bytes(&p);
        let mut st = CommandStack::new();
        st.execute(&mut p, Box::new(SetParameter::new("OP01", "stepover", json!(2.0)))).unwrap();
        assert_eq!(p.operations[0].strategy.parameters["stepover"], 2.0);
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
        assert_eq!(p.operations[0].strategy.parameters["stepover"], 1.8);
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
    fn undo_reverses_the_most_recent_command_whatever_object_it_touched() {
        let mut p = f1();
        let original = bytes(&p);
        let mut st = CommandStack::new();
        st.execute(&mut p, Box::new(SetParameter::new("OP01", "stepover", json!(2.0)))).unwrap();
        let mut extra = p.operations[1].clone();
        extra.id = "OP05".into();
        extra.name = "Extra contour".into();
        st.execute(&mut p, Box::new(InsertOperation::new(2, extra))).unwrap();
        assert_eq!(st.undo_label(), Some("Insert operation".to_string()));

        assert_eq!(st.undo(&mut p).as_deref(), Some("Insert operation"));
        assert_eq!(ids(&p), ["OP01", "OP02", "OP03", "OP04"]);
        assert_eq!(p.operations[0].strategy.parameters["stepover"], 2.0, "earlier edit still in place");

        assert_eq!(st.undo(&mut p).as_deref(), Some("Set stepover"));
        assert_eq!(bytes(&p), original);
        assert_eq!(st.undo(&mut p), None);
    }

    #[test]
    fn insert_rejects_an_id_already_in_use() {
        let mut p = f1();
        let before = bytes(&p);
        let mut st = CommandStack::new();
        let dup = p.operations[0].clone();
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
        assert_eq!(p.operations[0].name, "Renamed");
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
}
