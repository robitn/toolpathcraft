//! Undo and Redo (spec 8.7, D-35): a session-only command stack over edits to a `Project`.
//!
//! Each command records the state it replaces, so `revert` restores the project exactly.
//! The stack is held in memory. It is never written to the `.tpc` file, and it is cleared
//! when the project is closed.

use crate::container::{sha256_hex, STEP_ENTRY};
use crate::import::fill_from_step;
use crate::profile::MachineProfile;
use crate::project::{
    settings_for, wcs_number, Document, Geometry, Loop, MachineSnapshot, ModelCheck, Operation, Project, Setup, Source,
    StockBox, StockMode,
};
use crate::strategy::{self, Params};
use crate::tool::{Tool, ToolLibrary};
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

/// The model's top Z from the embedded STEP, for a depth that starts from the model top (D-81).
/// `None` when the file has no model.
fn model_top_of(step: &[u8]) -> Option<f64> {
    read_solids(step).ok().filter(|s| !s.is_empty()).map(|s| tpc_geom::bounds(&s)[1].z)
}

/// Check one operation against its setup, its tool, and the machine profile (spec 4.4).
fn check_operation(p: &Project, op: &Operation, step: &[u8]) -> Result<(), String> {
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
    settings_for(op, setup, tool, &p.machine.snapshot, model_top_of(step)).map(|_| ())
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
            .and_then(|()| check_operation(p, &p.operations[i], &doc.step))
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

/// What one operation edit changes. Each part is optional; at least one must be given.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct OpEdit {
    /// Parameter changes. A `None` value resets that field to its resolved default.
    pub changes: Vec<(String, Option<Value>)>,
    /// The tool the operation uses: an id in the project's tool copies (spec 8.4).
    pub tool_id: Option<String>,
    /// A library tool to copy into the project first, when `tool_id` names it (spec 4.5). It is
    /// copied only when the project has no tool with that id.
    pub tool_copy: Option<Tool>,
    /// Replacement picked geometry (spec 4.5). It must suit the strategy.
    pub geometry: Option<Geometry>,
    /// The preset chosen on the card (spec 4.3, D-62): the id of one of the tool's presets. `""` is the
    /// Default preset (the built-in data), stored as its own choice. `None` leaves the choice as it is.
    pub preset: Option<String>,
}

/// Edit an operation as one undo step (spec 8.4, D-39): parameters, tool and picked geometry
/// together. `user` is the user layer for the operation's strategy (the user library, `library.db`, spec
/// 4.4), used when a field is reset. Every change is checked before anything is written, so a
/// refused edit writes nothing. The edit is kept when the model check fails, as with
/// `SetParameter` (D-57, D-58).
#[derive(Debug)]
pub struct EditOperation {
    op_id: String,
    edit: OpEdit,
    user: Option<Params>,
    old: Option<(Operation, Vec<Tool>)>,
}

impl EditOperation {
    pub fn new(op_id: &str, edit: OpEdit, user: Option<Params>) -> Self {
        Self { op_id: op_id.into(), edit, user, old: None }
    }

    /// The operation as the edit leaves it. Tool copies go into the project first, so the tool and
    /// its presets resolve. Parameter resets then use the tool and the preset the edit leaves, so a
    /// reset returns to the preset's value (spec 4.3). The caller restores the tools on error.
    fn next_operation(&self, p: &mut Project, before: &Operation, step: &[u8]) -> Result<Operation, String> {
        let e = &self.edit;
        let mut next = before.clone();
        if let Some(copy) = &e.tool_copy {
            if !p.tools.iter().any(|t| t.id == copy.id) {
                p.tools.push(copy.clone());
            }
        }
        if let Some(tool_id) = &e.tool_id {
            next.tool_id = tool_id.clone();
        }
        let tool_changed = next.tool_id != before.tool_id;
        match &e.preset {
            Some(id) => {
                if !id.is_empty() && !tool_has_preset(p, &next.tool_id, id) {
                    return Err(format!("operation '{}': preset '{id}' is not a preset of tool '{}'", self.op_id, next.tool_id));
                }
                next.preset_id = Some(id.clone());
            }
            // A preset belongs to its tool, so a tool change drops a preset the new tool does not have.
            // The Default preset belongs to no tool, so it stays.
            None if tool_changed
                && next.preset_id.as_deref().is_some_and(|id| !id.is_empty() && !tool_has_preset(p, &next.tool_id, id)) =>
            {
                next.preset_id = None;
            }
            None => {}
        }
        if tool_changed {
            follow_the_tool(p, before, &mut next, self.user.as_ref())?;
        }
        for (key, value) in &e.changes {
            let (_, d, _) = p.field_context(&next, key)?;
            let v = match value {
                Some(v) => v.clone(),
                None => p
                    .resolved_default_with(&next, key, self.user.as_ref())?
                    .ok_or_else(|| format!("'{key}' has no default to reset to"))?,
            };
            strategy::check_value(d, &v).map_err(|err| format!("'{key}': {err}"))?;
            strategy::set_path(&mut next.strategy.parameters, key, v)?;
        }
        if let Some(g) = &e.geometry {
            check_geometry_kind(&next, g)?;
            next.geometry = g.clone();
        }
        let check = check_operation(p, &next, step).and_then(|()| stored_check_for(p, &next, step))?;
        next.model_check = check;
        Ok(next)
    }
}

/// A tool change carries the diameter-based fields with it (spec 8.4, the three-tier defaults). A
/// field whose default comes from the tool diameter (stepover, stepdown, lead-in length, peck) and
/// whose stored value is still the old tool's default takes the new tool's default. A value the
/// user set to anything else is an override, and stays.
fn follow_the_tool(p: &Project, before: &Operation, next: &mut Operation, user: Option<&Params>) -> Result<(), String> {
    let Some(s) = strategy::strategy(&next.strategy.id) else { return Ok(()) };
    for d in s.decls() {
        if !matches!(d.default, Some(strategy::Dflt::Num(strategy::Rule::ToolDiameter | strategy::Rule::ToolDiameterTimes(_)))) {
            continue;
        }
        let Some(stored) = strategy::get_path(&next.strategy.parameters, d.key).and_then(Value::as_f64) else { continue };
        let old = p.resolved_default_with(before, d.key, user)?.and_then(|v| v.as_f64());
        let new = p.resolved_default_with(next, d.key, user)?;
        if let (Some(old), Some(new)) = (old, new) {
            if (stored - old).abs() < 1e-5 {
                strategy::set_path(&mut next.strategy.parameters, d.key, new)?;
            }
        }
    }
    Ok(())
}

/// Whether a tool in the project holds a preset with this id.
fn tool_has_preset(p: &Project, tool_id: &str, preset_id: &str) -> bool {
    p.tools.iter().any(|t| t.id == tool_id && t.presets.iter().any(|x| x.id == preset_id))
}

impl Command for EditOperation {
    fn label(&self) -> String {
        format!("Edit {}", self.op_id)
    }

    fn apply(&mut self, doc: &mut Document) -> Result<(), String> {
        let p = &mut doc.project;
        let i = op_index(p, &self.op_id)?;
        let e = &self.edit;
        if e.changes.is_empty() && e.tool_id.is_none() && e.geometry.is_none() && e.tool_copy.is_none() && e.preset.is_none() {
            return Err(format!("operation '{}': nothing to edit", self.op_id));
        }
        let before = p.operations[i].clone();
        let tools_before = p.tools.clone();
        let next = match self.next_operation(p, &before, &doc.step) {
            Ok(next) => next,
            Err(err) => {
                doc.project.tools = tools_before;
                return Err(err);
            }
        };
        let p = &mut doc.project;
        self.old = Some((before, tools_before));
        p.operations[i] = next;
        Ok(())
    }

    fn revert(&mut self, doc: &mut Document) {
        let p = &mut doc.project;
        if let (Ok(i), Some((old, tools))) = (op_index(p, &self.op_id), self.old.take()) {
            p.operations[i] = old;
            p.tools = tools;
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
        if let Err(e) = check_operation(p, &p.operations[i], &doc.step) {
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

/// Refresh the project's tool copies from the library (spec 4.5, D-22): each tool an operation uses
/// is copied again from its library entry, in first-use order, as `Project::snapshot_tools` does. A
/// copy keeps its T number until this runs, so a renumbered library can leave two copies with one
/// number, and the planner refuses the program. A refused refresh changes nothing. One undo step.
#[derive(Debug)]
pub struct RefreshTools {
    library: ToolLibrary,
    saved: Option<Vec<Tool>>,
}

impl RefreshTools {
    pub fn new(library: ToolLibrary) -> Self {
        Self { library, saved: None }
    }
}

impl Command for RefreshTools {
    fn label(&self) -> String {
        "Refresh tools".into()
    }

    fn apply(&mut self, doc: &mut Document) -> Result<(), String> {
        let library = self.library.validated_mm()?;
        let before = doc.project.tools.clone();
        doc.project.snapshot_tools(&library)?;
        self.saved = Some(before);
        Ok(())
    }

    fn revert(&mut self, doc: &mut Document) {
        if let Some(tools) = self.saved.take() {
            doc.project.tools = tools;
        }
    }
}

/// Choose the machine: the library profile is copied into the project as its snapshot (spec 7.2, D-22,
/// D-65). The limits the project then holds are the ones the card and Post check. Undo restores the
/// snapshot the project had.
#[derive(Debug)]
pub struct SetMachine {
    profile_id: String,
    profile: MachineProfile,
    old: Option<MachineSnapshot>,
}

impl SetMachine {
    pub fn new(profile_id: &str, profile: MachineProfile) -> Self {
        Self { profile_id: profile_id.into(), profile, old: None }
    }
}

impl Command for SetMachine {
    fn label(&self) -> String {
        "Set machine".into()
    }

    fn apply(&mut self, doc: &mut Document) -> Result<(), String> {
        self.old = Some(doc.project.machine.clone());
        doc.project.snapshot_machine(&self.profile_id, &self.profile);
        Ok(())
    }

    fn revert(&mut self, doc: &mut Document) {
        if let Some(old) = self.old.take() {
            doc.project.machine = old;
        }
    }
}

/// Work out a setup's stock box from the document's model (D-80). A relative stock needs a model,
/// and so does a fixed box that has a size.
fn resolve_setup_stock(doc: &Document, setup: &mut Setup) -> Result<(), String> {
    if setup.stock_box.mode == StockMode::Relative && doc.step.is_empty() {
        return Err(format!("setup '{}': a relative stock needs a model; import one, or use a fixed box", setup.id));
    }
    let model = if doc.step.is_empty() { None } else { Some(crate::stock::bounds_of_step(&doc.step)?) };
    crate::stock::resolve(&mut setup.stock_box, model).map_err(|e| format!("setup '{}': {e}", setup.id))
}

/// Check a setup before it is added or replaced (spec 5.3, D-66, D-84): a name, a free id, a WCS slot
/// G54 to G59 (setups may share one, D-84), a finite origin, and a stock box with extent on every axis.
/// `replacing` is the index of the setup being replaced, which is not a clash with itself.
fn check_setup(p: &Project, s: &Setup, replacing: Option<usize>) -> Result<(), String> {
    if s.id.trim().is_empty() {
        return Err("a setup needs an id".into());
    }
    if s.name.trim().is_empty() {
        return Err(format!("setup '{}' needs a name", s.id));
    }
    let others = || p.setups.iter().enumerate().filter(|(i, _)| Some(*i) != replacing).map(|(_, o)| o);
    if let Some(o) = others().find(|o| o.id == s.id) {
        return Err(format!("setup id '{}' is already in use by '{}'", s.id, o.name));
    }
    wcs_number(&s.wcs_slot).map_err(|e| format!("setup '{}': {e}", s.id))?;
    if s.wcs.origin.iter().any(|v| !v.is_finite()) {
        return Err(format!("setup '{}': the origin must be a finite number", s.id));
    }
    // A zero box is allowed: an empty project has no model yet (D-68). Post refuses it (planner).
    let (mn, mx) = (s.stock_box.min, s.stock_box.max);
    if mx.iter().zip(mn.iter()).any(|(hi, lo)| hi < lo) {
        return Err(format!("setup '{}': the stock box max is below its min", s.id));
    }
    Ok(())
}

/// Add a setup to the end of the project (spec 5.3, D-66). Undo removes it.
#[derive(Debug)]
pub struct AddSetup {
    setup: Setup,
}

impl AddSetup {
    pub fn new(setup: Setup) -> Self {
        Self { setup }
    }
}

impl Command for AddSetup {
    fn label(&self) -> String {
        "Add setup".into()
    }

    fn apply(&mut self, doc: &mut Document) -> Result<(), String> {
        let mut setup = self.setup.clone();
        resolve_setup_stock(doc, &mut setup)?;
        check_setup(&doc.project, &setup, None)?;
        doc.project.setups.push(setup);
        Ok(())
    }

    fn revert(&mut self, doc: &mut Document) {
        doc.project.setups.retain(|s| s.id != self.setup.id);
    }
}

/// Replace a setup's name, WCS slot, origin, and stock box (spec 5.3, D-66). The caller builds the
/// new setup from the old one, so the keys the app does not know are kept. Undo restores the old one.
#[derive(Debug)]
pub struct EditSetup {
    setup: Setup,
    before: Option<Setup>,
}

impl EditSetup {
    pub fn new(setup: Setup) -> Self {
        Self { setup, before: None }
    }
}

impl Command for EditSetup {
    fn label(&self) -> String {
        "Edit setup".into()
    }

    fn apply(&mut self, doc: &mut Document) -> Result<(), String> {
        let i = doc
            .project
            .setups
            .iter()
            .position(|s| s.id == self.setup.id)
            .ok_or_else(|| format!("setup '{}' is not in the project", self.setup.id))?;
        let mut setup = self.setup.clone();
        resolve_setup_stock(doc, &mut setup)?;
        check_setup(&doc.project, &setup, Some(i))?;
        self.before = Some(doc.project.setups[i].clone());
        doc.project.setups[i] = setup;
        Ok(())
    }

    fn revert(&mut self, doc: &mut Document) {
        if let Some(old) = self.before.take() {
            if let Some(s) = doc.project.setups.iter_mut().find(|s| s.id == old.id) {
                *s = old;
            }
        }
    }
}

/// What a setup deletion took out, so undo can put it back where it was.
#[derive(Debug)]
struct RemovedSetup {
    setup_index: usize,
    setup: Setup,
    /// The operations of the setup, with their positions in program order, in ascending order.
    ops: Vec<(usize, Operation)>,
}

/// Delete a setup and every operation in it (spec 5.3, D-67). One undo step: undo puts the setup and
/// its operations back at their old positions. The last setup can be deleted too (D-68): a project
/// may have no setups.
#[derive(Debug)]
pub struct DeleteSetup {
    id: String,
    removed: Option<RemovedSetup>,
}

impl DeleteSetup {
    pub fn new(id: &str) -> Self {
        Self { id: id.into(), removed: None }
    }
}

impl Command for DeleteSetup {
    fn label(&self) -> String {
        "Delete setup".into()
    }

    fn apply(&mut self, doc: &mut Document) -> Result<(), String> {
        let p = &mut doc.project;
        let setup_index = p
            .setups
            .iter()
            .position(|s| s.id == self.id)
            .ok_or_else(|| format!("setup '{}' is not in the project", self.id))?;
        let ops: Vec<(usize, Operation)> = p
            .operations
            .iter()
            .enumerate()
            .filter(|(_, o)| o.setup_id == self.id)
            .map(|(i, o)| (i, o.clone()))
            .collect();
        // Remove from the back, so the positions still to remove stay valid.
        for (i, _) in ops.iter().rev() {
            p.operations.remove(*i);
        }
        let setup = p.setups.remove(setup_index);
        self.removed = Some(RemovedSetup { setup_index, setup, ops });
        Ok(())
    }

    fn revert(&mut self, doc: &mut Document) {
        let Some(r) = self.removed.take() else {
            return;
        };
        let p = &mut doc.project;
        p.setups.insert(r.setup_index.min(p.setups.len()), r.setup);
        // Ascending original positions: each insert lands where the operation was.
        for (i, op) in r.ops {
            p.operations.insert(i.min(p.operations.len()), op);
        }
    }
}

/// Import a STEP file into a project that has no model yet (D-68). The model, its source, and the
/// empty stock boxes are filled in one undo step. Undo restores the project as it was. A project
/// that has a model is replaced by the import instead (the import command, not this one).
#[derive(Debug)]
pub struct ImportStep {
    step: Vec<u8>,
    original_name: String,
    old: Option<Document>,
}

impl ImportStep {
    pub fn new(step: Vec<u8>, original_name: &str) -> Self {
        Self { step, original_name: original_name.into(), old: None }
    }
}

impl Command for ImportStep {
    fn label(&self) -> String {
        "Import STEP".into()
    }

    fn apply(&mut self, doc: &mut Document) -> Result<(), String> {
        // `fill_from_step` changes nothing when it fails, so the saved copy is only kept on success.
        let before = doc.clone();
        fill_from_step(doc, &self.step, &self.original_name)?;
        self.old = Some(before);
        Ok(())
    }

    fn revert(&mut self, doc: &mut Document) {
        if let Some(old) = self.old.take() {
            *doc = old;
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

/// Insert a new operation at a position in program order. Its id must be free. A library tool
/// the project does not hold yet is copied in by the same step (`with_tool`), and undo removes it.
#[derive(Debug)]
pub struct InsertOperation {
    index: usize,
    op: Operation,
    tool: Option<Tool>,
    saved_tools: Option<Vec<Tool>>,
}

impl InsertOperation {
    pub fn new(index: usize, op: Operation) -> Self {
        Self { index, op, tool: None, saved_tools: None }
    }

    pub fn with_tool(index: usize, op: Operation, tool: Tool) -> Self {
        Self { index, op, tool: Some(tool), saved_tools: None }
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
        let tools_before = p.tools.clone();
        if let Some(t) = &self.tool {
            if !p.tools.iter().any(|x| x.id == t.id) {
                p.tools.push(t.clone());
            }
        }
        let checked = check_operation(p, &self.op, &doc.step).and_then(|()| stored_check_for(p, &self.op, &doc.step));
        let check = match checked {
            Ok(check) => check,
            Err(err) => {
                doc.project.tools = tools_before;
                return Err(err);
            }
        };
        let p = &mut doc.project;
        let mut op = self.op.clone();
        op.model_check = check;
        p.operations.insert(self.index, op);
        self.saved_tools = Some(tools_before);
        Ok(())
    }

    fn revert(&mut self, doc: &mut Document) {
        let p = &mut doc.project;
        if let Ok(i) = op_index(p, &self.op.id) {
            p.operations.remove(i);
        }
        if let Some(tools) = self.saved_tools.take() {
            p.tools = tools;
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
    stock_boxes: Vec<(String, StockBox)>,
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
        let new_solids = read_solids(&self.new_step)?;
        let report = check_model_update(&doc.project, &read_solids(&doc.step)?, &new_solids)?;
        let sha = sha256_hex(&self.new_step);
        let saved = Saved {
            step: doc.step.clone(),
            source: doc.project.source.clone(),
            model_checks: doc.project.operations.iter().map(|o| (o.id.clone(), o.model_check.clone())).collect(),
            stock_boxes: doc.project.setups.iter().map(|s| (s.id.clone(), s.stock_box.clone())).collect(),
        };

        doc.step = self.new_step.clone();
        // A relative stock takes the new model's box (D-80). The check above read the same box.
        crate::stock::resolve_project(&mut doc.project, Some(crate::stock::bounds_of(&new_solids)))?;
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
        for (id, stock) in saved.stock_boxes {
            if let Some(s) = doc.project.setups.iter_mut().find(|s| s.id == id) {
                s.stock_box = stock;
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
    // The bottom is the picked floor face, or the picked hole's bottom (D-81). A pick always sets it.
    if op.strategy.id == "drill.cycle" {
        if g.outline.is_some() || !g.islands.is_empty() {
            return Err(format!("operation '{}': a drill cycle takes points, not loops", op.id));
        }
        if g.points.is_empty() {
            return Err(format!("operation '{}': a drill cycle needs at least one point", op.id));
        }
        if g.bottom.is_none() {
            return Err(format!("operation '{}': a drill cycle needs its hole face picked", op.id));
        }
        return Ok(());
    }
    // A bore takes points with a radius, one per hole, and no loops (D-97).
    if op.strategy.id == crate::strategy::BORE_ID {
        if g.outline.is_some() || !g.islands.is_empty() {
            return Err(format!("operation '{}': a bore takes holes, not loops: pick the holes' walls", op.id));
        }
        if g.points.is_empty() {
            return Err(format!("operation '{}': a bore needs at least one hole: pick the hole's wall", op.id));
        }
        if g.points.iter().any(|p| !p.radius.is_some_and(|r| r.is_finite() && r > 0.0)) {
            return Err(format!("operation '{}': each bore needs its hole radius: pick the hole's wall", op.id));
        }
        if g.bottom.is_none() {
            return Err(format!("operation '{}': a bore needs its hole picked", op.id));
        }
        return Ok(());
    }
    // A face cuts the whole stock top: it takes no loops and no points. Its picked top face, if any,
    // only sets the bottom (D-94).
    if op.strategy.id == "face.parallel" {
        if g.outline.is_some() || !g.islands.is_empty() || !g.points.is_empty() {
            return Err(format!("operation '{}': a face takes no outline, islands or points; it cuts the stock top", op.id));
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
        Some(_) if g.bottom.is_none() => {
            Err(format!("operation '{}': a milling strategy needs its floor face picked", op.id))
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
        let mut loaded = load_project(&path).unwrap();
        crate::project::carry_legacy_depths(&mut loaded.project);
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

    /// A parameter-only edit of OP01, as the card sends it.
    fn edit_changes(changes: Vec<(String, Option<Value>)>) -> EditOperation {
        EditOperation::new("OP01", OpEdit { changes, ..Default::default() }, None)
    }

    #[test]
    fn edit_is_one_undo_step_and_undo_restores_exactly() {
        let mut p = f1();
        let before = bytes(&p);
        let mut st = CommandStack::new();
        let changes = vec![("feedXY".to_string(), Some(json!(900.0))), ("stepover".to_string(), Some(json!(2.0)))];
        st.execute(&mut p, Box::new(edit_changes(changes))).unwrap();
        assert_eq!(p.project.operations[0].strategy.parameters["feedXY"], 900.0);
        assert_eq!(p.project.operations[0].strategy.parameters["stepover"], 2.0);
        assert_eq!(st.undo_label(), Some("Edit OP01".to_string()));
        assert_eq!(st.undo(&mut p).as_deref(), Some("Edit OP01"));
        assert_eq!(bytes(&p), before);
    }

    #[test]
    fn edit_refuses_a_bad_value_and_writes_nothing() {
        let mut p = f1();
        let before = bytes(&p);
        let mut st = CommandStack::new();
        let changes = vec![("stepover".to_string(), Some(json!(2.0))), ("feedXY".to_string(), Some(json!("fast")))];
        let err = st.execute(&mut p, Box::new(edit_changes(changes))).unwrap_err();
        assert!(err.contains("feedXY"), "the failing field is named: {err}");
        assert_eq!(bytes(&p), before, "the valid change in the same batch is not written either");
        assert_eq!(st.undo_label(), None);
    }

    #[test]
    fn edit_refuses_an_empty_batch_and_an_undeclared_key() {
        let mut p = f1();
        let mut st = CommandStack::new();
        assert!(st.execute(&mut p, Box::new(edit_changes(vec![]))).is_err());
        let changes = vec![("noSuchKey".to_string(), Some(json!(1)))];
        assert!(st.execute(&mut p, Box::new(edit_changes(changes))).is_err());
        assert_eq!(st.undo_label(), None);
    }

    #[test]
    fn resetting_a_field_resolves_its_default_again() {
        let mut p = f1();
        let default = p.project.resolved_default(&p.project.operations[0], "stepover").unwrap().unwrap();
        let mut st = CommandStack::new();
        st.execute(&mut p, Box::new(edit_changes(vec![("stepover".into(), Some(json!(2.0)))]))).unwrap();
        st.execute(&mut p, Box::new(edit_changes(vec![("stepover".into(), None)]))).unwrap();
        assert_eq!(p.project.operations[0].strategy.parameters["stepover"], default);
        assert_eq!(st.undo_label(), Some("Edit OP01".to_string()));
    }

    #[test]
    fn tool_and_geometry_change_in_one_edit_is_one_undo_step() {
        let mut p = f1();
        let before = bytes(&p);
        // OP02 is the F1 contour. A library tool the project does not hold yet is copied in by the
        // same edit, and the new outline is picked on the model.
        let op = p.project.operations[1].clone();
        let mut copy = p.project.tools.iter().find(|t| t.id == op.tool_id).unwrap().clone();
        copy.id = "t-spare".into();
        copy.number = 99;
        let other = copy.id.clone();
        let mut st = CommandStack::new();
        let edit = OpEdit {
            tool_id: Some(other.clone()),
            tool_copy: Some(copy),
            geometry: Some(rim_outline()),
            ..Default::default()
        };
        st.execute(&mut p, Box::new(EditOperation::new("OP02", edit, None))).unwrap();
        assert_eq!(p.project.operations[1].tool_id, other);
        assert!(p.project.tools.iter().any(|t| t.id == other), "the copied tool is in the project");
        assert_eq!(st.undo_label(), Some("Edit OP02".to_string()));
        assert_eq!(st.undo(&mut p).as_deref(), Some("Edit OP02"));
        assert_eq!(bytes(&p), before, "one undo restores the tool, the copied tool and the geometry together");
    }

    /// The F1 pocket on a copy of its tool with another diameter, as the tool change edit sends it.
    fn wider_tool_edit(p: &Document, diameter: f64) -> OpEdit {
        let op = &p.project.operations[0];
        let mut copy = p.project.tools.iter().find(|t| t.id == op.tool_id).unwrap().clone();
        copy.id = "t-wide".into();
        copy.number = 98;
        copy.diameter = diameter;
        OpEdit { tool_id: Some(copy.id.clone()), tool_copy: Some(copy), ..Default::default() }
    }

    #[test]
    fn a_tool_change_gives_the_fields_still_at_their_default_the_new_tools_default() {
        let mut p = f1();
        let mut st = CommandStack::new();
        // Stepover and stepdown at the old tool's default, as a new operation stores them.
        let reset = OpEdit { changes: vec![("stepover".into(), None), ("stepdown".into(), None)], ..Default::default() };
        st.execute(&mut p, Box::new(EditOperation::new("OP01", reset, None))).unwrap();
        let before = p.project.operations[0].strategy.parameters.clone();
        let old_d = p.project.tools.iter().find(|t| t.id == p.project.operations[0].tool_id).unwrap().diameter;
        assert!((before["stepover"].as_f64().unwrap() - 0.4 * old_d).abs() < 1e-9, "the precondition: {before:?}");

        let edit = wider_tool_edit(&p, 10.0);
        st.execute(&mut p, Box::new(EditOperation::new("OP01", edit, None))).unwrap();
        let now = &p.project.operations[0].strategy.parameters;
        assert!((now["stepover"].as_f64().unwrap() - 4.0).abs() < 1e-9, "stepover follows the 10 mm tool: {now:?}");
        assert!((now["stepdown"].as_f64().unwrap() - 10.0 / 3.0).abs() < 1e-5, "stepdown follows the 10 mm tool: {now:?}");
        // Undo puts back the old tool and the old values together.
        st.undo(&mut p);
        assert_eq!(p.project.operations[0].strategy.parameters, before);
    }

    #[test]
    fn a_tool_change_keeps_a_value_the_user_set() {
        let mut p = f1();
        let mut st = CommandStack::new();
        let set = OpEdit { changes: vec![("stepover".into(), Some(json!(1.25)))], ..Default::default() };
        st.execute(&mut p, Box::new(EditOperation::new("OP01", set, None))).unwrap();
        let edit = wider_tool_edit(&p, 10.0);
        st.execute(&mut p, Box::new(EditOperation::new("OP01", edit, None))).unwrap();
        let now = &p.project.operations[0].strategy.parameters;
        assert_eq!(now["stepover"].as_f64(), Some(1.25), "an override stays: {now:?}");
    }

    #[test]
    fn an_edit_with_nothing_in_it_is_refused() {
        let mut p = f1();
        let mut st = CommandStack::new();
        let nothing = OpEdit::default();
        assert!(st.execute(&mut p, Box::new(EditOperation::new("OP01", nothing, None))).is_err());
        assert_eq!(st.undo_label(), None);
    }

    #[test]
    fn a_reset_takes_the_user_layer_before_the_built_in_value() {
        let p = f1();
        let op = &p.project.operations[0];
        let user = json!({ "stepover": 1.25 }).as_object().unwrap().clone();
        let with_user = p.project.resolved_default_with(op, "stepover", Some(&user)).unwrap();
        // The project defaults are checked first. The F1 project sets none for stepover, so the
        // user layer is the value a reset takes.
        if p.project.defaults_for(&op.strategy.id).unwrap().and_then(|d| d.get("stepover")).is_none() {
            assert_eq!(with_user, Some(json!(1.25)));
        }
        assert_ne!(p.project.resolved_default(op, "stepover").unwrap(), Some(json!(1.25)));
    }

    #[test]
    fn resetting_an_undeclared_field_is_refused() {
        let mut p = f1();
        let before = bytes(&p);
        let mut st = CommandStack::new();
        let reset = vec![("noSuchKey".to_string(), None)];
        assert!(st.execute(&mut p, Box::new(edit_changes(reset))).is_err());
        assert_eq!(bytes(&p), before);
    }

    #[test]
    fn refresh_tools_clears_a_copy_that_a_renumbered_library_left_in_conflict() {
        // The project's copy of the first tool is T<n>. The library then renumbers that tool to 9
        // and gives T<n> to a second tool, which the project copies in: two copies share one T
        // number, and the planner refuses. Refreshing the copies from the library clears it, and undo
        // puts the copies back.
        let mut d = f1();
        let (first, second_src) = (d.project.tools[0].clone(), d.project.tools[1].clone());
        let mut renumbered = first.clone();
        renumbered.number = 9;
        let mut second = second_src.clone();
        second.id = "t-second".into();
        second.number = first.number;
        let library = ToolLibrary {
            schema_version: 1,
            units: "mm".into(),
            tools: vec![renumbered.clone(), second_src.clone(), second.clone()],
            extra: Map::new(),
        };
        d.project.tools.push(second.clone());
        let as_library = |tools: &[Tool]| ToolLibrary { schema_version: 1, units: "mm".into(), tools: tools.to_vec(), extra: Map::new() };
        let err = crate::plan::plan(&d.project, &as_library(&d.project.tools), None).unwrap_err();
        assert!(err.contains(&format!("T number {} is used by", first.number)), "{err}");

        let mut st = CommandStack::new();
        let before = bytes(&d);
        st.execute(&mut d, Box::new(RefreshTools::new(library.clone()))).unwrap();
        assert_eq!(st.undo_label().as_deref(), Some("Refresh tools"));
        let numbers: Vec<u32> = d.project.tools.iter().map(|t| t.number).collect();
        assert!(d.project.tools.iter().any(|t| t.id == first.id && t.number == 9), "{numbers:?}");
        assert!(!d.project.tools.iter().any(|t| t.id == "t-second"), "an unused copy is dropped");
        let unique: std::collections::HashSet<u32> = numbers.iter().copied().collect();
        assert_eq!(unique.len(), numbers.len(), "{numbers:?}");
        assert!(crate::plan::plan(&d.project, &as_library(&d.project.tools), None).is_ok(), "the program plans after the refresh");

        assert!(st.undo(&mut d).is_some());
        assert_eq!(bytes(&d), before, "undo restores the project exactly");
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

    /// F1 with one preset on OP01's tool: 100 m/min and 0.08 mm per tooth, which on the 6 mm, two-flute
    /// cutter gives 5305 rpm, 849 mm/min and 283 mm/min Feed Z.
    fn f1_with_a_preset() -> Document {
        use crate::tool::Preset;
        let mut d = f1();
        let tool_id = d.project.operations[0].tool_id.clone();
        let tool = d.project.tools.iter_mut().find(|t| t.id == tool_id).unwrap();
        tool.presets.push(Preset {
            id: "alu".into(),
            name: "Aluminium".into(),
            material: "6061".into(),
            surface_speed: 100.0,
            chip_load: 0.08,
            extra: Default::default(),
        });
        d
    }

    fn preset_edit(id: &str) -> OpEdit {
        OpEdit { preset: Some(id.into()), ..Default::default() }
    }

    fn set_speed(rpm: Option<f64>) -> OpEdit {
        OpEdit { changes: vec![("spindleRpm".into(), rpm.map(|v| json!(v)))], ..Default::default() }
    }

    #[test]
    fn a_chosen_preset_is_stored_and_a_reset_of_the_speed_returns_to_it() {
        let mut p = f1_with_a_preset();
        // A project default for the speed: a preset overrides it, and the Default preset does not use it.
        p.project.defaults.insert("pocket.contour_parallel".into(), json!({ "spindleRpm": 8000 }));
        let mut st = CommandStack::new();
        let chosen = OpEdit {
            preset: Some("alu".into()),
            changes: vec![
                ("spindleRpm".into(), Some(json!(5305.0))),
                ("feedXY".into(), Some(json!(849.0))),
                ("feedZ".into(), Some(json!(283.0))),
            ],
            ..Default::default()
        };
        st.execute(&mut p, Box::new(EditOperation::new("OP01", chosen, None))).unwrap();
        assert_eq!(p.project.operations[0].preset_id.as_deref(), Some("alu"));
        // The stored speed is typed over, then reset: the reset goes to the preset's speed, not the built-in one.
        st.execute(&mut p, Box::new(EditOperation::new("OP01", set_speed(Some(9000.0)), None))).unwrap();
        st.execute(&mut p, Box::new(EditOperation::new("OP01", set_speed(None), None))).unwrap();
        assert_eq!(p.project.operations[0].strategy.parameters["spindleRpm"], 5305.0);
        // The Default preset is its own choice (an empty id). A reset of the speed goes to the built-in
        // value, 10610 rpm on the 6 mm cutter, not to the project default of 8000 (owner, 2026-12-16).
        st.execute(&mut p, Box::new(EditOperation::new("OP01", preset_edit(""), None))).unwrap();
        assert_eq!(p.project.operations[0].preset_id.as_deref(), Some(""));
        st.execute(&mut p, Box::new(EditOperation::new("OP01", set_speed(Some(9000.0)), None))).unwrap();
        st.execute(&mut p, Box::new(EditOperation::new("OP01", set_speed(None), None))).unwrap();
        assert_eq!(p.project.operations[0].strategy.parameters["spindleRpm"], 10610.0);
    }

    #[test]
    fn a_preset_that_is_not_on_the_tool_is_refused_and_nothing_changes() {
        let mut p = f1_with_a_preset();
        let before = bytes(&p);
        let mut st = CommandStack::new();
        assert!(st.execute(&mut p, Box::new(EditOperation::new("OP01", preset_edit("no-such"), None))).is_err());
        assert_eq!(bytes(&p), before);
    }

    #[test]
    fn a_tool_change_drops_a_preset_the_new_tool_does_not_have_and_undo_restores_it() {
        let mut p = f1_with_a_preset();
        let mut st = CommandStack::new();
        st.execute(&mut p, Box::new(EditOperation::new("OP01", preset_edit("alu"), None))).unwrap();
        let with_preset = bytes(&p);
        let mut spare = p.project.tools.iter().find(|t| t.id == "t1-6mm-flat").unwrap().clone();
        spare.id = "t-spare".into();
        spare.number = 99;
        spare.presets.clear();
        let edit = OpEdit { tool_id: Some("t-spare".into()), tool_copy: Some(spare), ..Default::default() };
        st.execute(&mut p, Box::new(EditOperation::new("OP01", edit, None))).unwrap();
        assert_eq!(p.project.operations[0].tool_id, "t-spare");
        assert_eq!(p.project.operations[0].preset_id, None);
        assert_eq!(st.undo(&mut p).as_deref(), Some("Edit OP01"));
        assert_eq!(bytes(&p), with_preset, "one undo restores the preset, the tool and the copied tool");
    }

    #[test]
    fn an_edit_above_the_machine_spindle_limit_is_refused_and_nothing_changes() {
        let mut d = f1();
        d.project.machine.snapshot.max_spindle_rpm = Some(8000.0);
        let before = bytes(&d);
        let mut st = CommandStack::new();
        let too_fast = OpEdit { changes: vec![("spindleRpm".into(), Some(json!(9000.0)))], ..Default::default() };
        let err = st.execute(&mut d, Box::new(EditOperation::new("OP01", too_fast, None))).unwrap_err();
        assert!(err.contains("above the machine's maximum"), "{err}");
        assert_eq!(bytes(&d), before);
        let at_limit = OpEdit { changes: vec![("spindleRpm".into(), Some(json!(8000.0)))], ..Default::default() };
        st.execute(&mut d, Box::new(EditOperation::new("OP01", at_limit, None))).unwrap();
        assert_eq!(d.project.operations[0].strategy.parameters["spindleRpm"], 8000.0);
    }

    #[test]
    fn set_machine_copies_the_profile_into_the_project_and_undo_restores_the_old_one() {
        let mut d = f1();
        let before = bytes(&d);
        let mut chosen = d.project.machine.snapshot.clone();
        chosen.max_spindle_rpm = Some(8000.0);
        chosen.max_feed_mm_min = Some(900.0);
        let mut st = CommandStack::new();
        st.execute(&mut d, Box::new(SetMachine::new("shop-mill", chosen.clone()))).unwrap();
        assert_eq!(d.project.machine.profile_id, "shop-mill");
        assert_eq!(d.project.machine.snapshot, chosen, "the whole profile is copied, limits included");
        assert_eq!(st.undo_label(), Some("Set machine".to_string()));
        assert_eq!(st.undo(&mut d).as_deref(), Some("Set machine"));
        assert_eq!(bytes(&d), before, "undo puts the project's own machine back");
    }

    #[test]
    fn a_setup_is_added_and_edited_with_its_slot_checked_and_undo_restores_each_step() {
        let mut d = f1();
        let before = bytes(&d);
        let mut st = CommandStack::new();
        let mut s2 = d.project.setups[0].clone();
        s2.id = "S2".into();
        s2.name = "Back".into();
        s2.wcs_slot = "G55".into();
        st.execute(&mut d, Box::new(AddSetup::new(s2.clone()))).unwrap();
        let stored_s2 = d.project.setups[1].clone();
        assert_eq!(d.project.setups.len(), 2);
        assert_eq!(st.undo_label(), Some("Add setup".to_string()));

        // A slot outside G54 to G59 is refused, and a refused edit changes nothing.
        let mut far = s2.clone();
        far.wcs_slot = "G60".into();
        assert!(st.execute(&mut d, Box::new(EditSetup::new(far))).is_err());
        assert_eq!(d.project.setups[1].wcs_slot, "G55", "a refused edit changes nothing");
        // Setups may share a slot with S1 (D-84); the edit is one undo step.
        let mut shared = s2.clone();
        shared.wcs_slot = "G54".into();
        st.execute(&mut d, Box::new(EditSetup::new(shared))).unwrap();
        assert_eq!(d.project.setups[1].wcs_slot, "G54");
        assert_eq!(st.undo(&mut d).as_deref(), Some("Edit setup"));
        assert_eq!(d.project.setups[1].wcs_slot, "G55");

        let mut moved = s2.clone();
        moved.wcs.origin = [25.0, 10.0, 0.0];
        moved.stock_box.max[0] = 120.0;
        st.execute(&mut d, Box::new(EditSetup::new(moved.clone()))).unwrap();
        let stored = &d.project.setups[1];
        assert_eq!((stored.wcs.origin, stored.stock_box.max[0]), (moved.wcs.origin, 120.0), "the edit is stored; the box is sized from the model");
        assert_eq!(st.undo(&mut d).as_deref(), Some("Edit setup"));
        assert_eq!(d.project.setups[1], stored_s2, "undo restores the setup before the edit");
        assert_eq!(st.undo(&mut d).as_deref(), Some("Add setup"));
        assert_eq!(bytes(&d), before, "undo of the add leaves the project as it was");
    }

    #[test]
    fn delete_setup_takes_its_operations_and_undo_puts_them_back_in_place() {
        let mut d = f1();
        let mut st = CommandStack::new();
        let mut s2 = d.project.setups[0].clone();
        s2.id = "S2".into();
        s2.name = "Back".into();
        s2.wcs_slot = "G55".into();
        st.execute(&mut d, Box::new(AddSetup::new(s2))).unwrap();
        // OP02 is in the second setup, so the operations of S1 are on both sides of it.
        d.project.operations[1].setup_id = "S2".into();
        let before_delete = bytes(&d);

        st.execute(&mut d, Box::new(DeleteSetup::new("S1"))).unwrap();
        assert_eq!(d.project.setups.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), vec!["S2"]);
        assert_eq!(d.project.operations.iter().map(|o| o.id.as_str()).collect::<Vec<_>>(), vec!["OP02"]);
        assert_eq!(st.undo_label(), Some("Delete setup".to_string()));

        assert_eq!(st.undo(&mut d).as_deref(), Some("Delete setup"));
        assert_eq!(bytes(&d), before_delete, "undo restores the setup and its operations as they were");
        assert_eq!(st.redo(&mut d).unwrap().as_deref(), Some("Delete setup"));
        assert_eq!(d.project.operations.len(), 1, "redo deletes them again");
    }

    #[test]
    fn the_last_setup_can_be_deleted_and_undo_brings_it_back() {
        let mut d = f1();
        let before = bytes(&d);
        let mut st = CommandStack::new();
        st.execute(&mut d, Box::new(DeleteSetup::new("S1"))).unwrap();
        assert!(d.project.setups.is_empty() && d.project.operations.is_empty(), "a project may have no setups (D-68)");
        st.undo(&mut d);
        assert_eq!(bytes(&d), before);
    }

    #[test]
    fn a_setup_with_an_empty_stock_box_is_accepted_and_an_inverted_one_is_refused() {
        let mut d = f1();
        let mut st = CommandStack::new();
        let mut s2 = d.project.setups[0].clone();
        s2.id = "S2".into();
        s2.name = "Two".into();
        s2.wcs_slot = "G55".into();
        s2.stock_box.min = [0.0; 3];
        s2.stock_box.max = [0.0; 3];
        st.execute(&mut d, Box::new(AddSetup::new(s2.clone()))).unwrap();
        s2.stock_box.max = [-1.0, 0.0, 0.0];
        assert!(st.execute(&mut d, Box::new(EditSetup::new(s2))).is_err());
    }

    #[test]
    fn import_step_fills_an_empty_project_and_undo_empties_it_again() {
        let profile = f1().project.machine.snapshot.clone();
        let mut d = Document { project: crate::import::new_empty_project("centroid-cnc12", &profile), step: Vec::new() };
        let before = bytes(&d);
        let step = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../testdata/f1/f1-fusion.step")).unwrap();
        let mut st = CommandStack::new();
        st.execute(&mut d, Box::new(ImportStep::new(step.clone(), "f1-fusion.step"))).unwrap();
        assert_eq!(d.step, step);
        assert_eq!(d.project.setups.len(), 1);
        assert_eq!(st.undo_label(), Some("Import STEP".to_string()));
        st.undo(&mut d);
        assert_eq!(bytes(&d), before);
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

    fn relative_setup(d: &Document, side: f64, top: f64) -> Setup {
        let mut s = d.project.setups[0].clone();
        s.stock_box.mode = StockMode::Relative;
        s.stock_box.side_offset = side;
        s.stock_box.top_offset = top;
        s
    }

    #[test]
    fn a_relative_stock_is_the_model_box_plus_its_offsets() {
        let mut d = f1();
        let mut st = CommandStack::new();
        let model = crate::import::model_stock(&d.step).unwrap();
        let rs = relative_setup(&d, 2.0, 1.0);
        st.execute(&mut d, Box::new(EditSetup::new(rs))).unwrap();
        let stock = &d.project.setups[0].stock_box;
        assert_eq!(stock.mode, StockMode::Relative);
        assert!((stock.min[0] - (model.min[0] - 2.0)).abs() < 1e-6);
        assert!((stock.max[1] - (model.max[1] + 2.0)).abs() < 1e-6);
        assert!((stock.max[2] - (model.max[2] + 1.0)).abs() < 1e-6);
    }

    #[test]
    fn a_relative_stock_needs_a_model_and_non_negative_offsets() {
        let mut d = f1();
        let mut st = CommandStack::new();
        let no_model = Document { project: d.project.clone(), step: Vec::new() };
        let mut d2 = no_model;
        let rs = relative_setup(&d2, 0.0, 0.0);
        let err = st.execute(&mut d2, Box::new(EditSetup::new(rs))).unwrap_err();
        assert!(err.contains("needs a model"), "{err}");
        let rs = relative_setup(&d, -1.0, 0.0);
        let err = st.execute(&mut d, Box::new(EditSetup::new(rs))).unwrap_err();
        assert!(err.contains("side offset"), "{err}");
    }

    #[test]
    fn update_model_moves_a_relative_stock_and_undo_puts_it_back() {
        let mut d = f1();
        let mut st = CommandStack::new();
        let rs = relative_setup(&d, 2.0, 1.0);
        st.execute(&mut d, Box::new(EditSetup::new(rs))).unwrap();
        let before = d.project.setups[0].stock_box.clone();
        let new = step_bytes("f4/f4-c-shifted.step");
        st.execute(&mut d, Box::new(ApplyModelUpdate::new(new.clone()))).unwrap();
        let model = crate::import::model_stock(&new).unwrap();
        let after = &d.project.setups[0].stock_box;
        assert!((after.min[0] - (model.min[0] - 2.0)).abs() < 1e-6, "stock follows the new model");
        assert!((after.max[2] - (model.max[2] + 1.0)).abs() < 1e-6);
        st.undo(&mut d).unwrap();
        assert_eq!(d.project.setups[0].stock_box, before);
    }

    #[test]
    fn update_model_moves_a_fixed_box_with_its_centre_and_keeps_its_size() {
        let mut d = f1();
        let mut st = CommandStack::new();
        let mut fixed = d.project.setups[0].clone();
        fixed.stock_box = StockBox::fixed([-45.0, -45.0, -20.0], [45.0, 45.0, 10.0]);
        st.execute(&mut d, Box::new(EditSetup::new(fixed))).unwrap();
        let old = crate::import::model_stock(&d.step).unwrap();
        let new = step_bytes("f4/f4-c-shifted.step");
        let new_model = crate::import::model_stock(&new).unwrap();
        st.execute(&mut d, Box::new(ApplyModelUpdate::new(new))).unwrap();
        let stock = &d.project.setups[0].stock_box;
        for a in 0..3 {
            let shift = ((new_model.min[a] + new_model.max[a]) - (old.min[a] + old.max[a])) / 2.0;
            let (min, max) = ([-45.0, -45.0, -20.0][a], [45.0, 45.0, 10.0][a]);
            assert!((stock.min[a] - (min + shift)).abs() < 1e-6, "axis {a}: the centre moves with the model");
            assert!((stock.max[a] - stock.min[a] - (max - min)).abs() < 1e-6, "axis {a}: the size is kept");
        }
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

    // The F1 floors: the pockets and contour cut to Z -4, and the drill holes to Z -8 (D-81).
    fn outline(vertices: &[[f64; 3]]) -> Geometry {
        Geometry { outline: Some(Loop { vertices: vertices.to_vec(), extra: Map::new() }), islands: Vec::new(), points: Vec::new(), bottom: Some(-4.0), pick: None, island_tops: Vec::new(), outline_open: false, face_name: None, extra: Map::new() }
    }

    fn points(xy: &[(f64, f64)]) -> Geometry {
        let points = xy.iter().map(|&(x, y)| DrillPoint { x, y, radius: None, extra: Map::new() }).collect();
        Geometry { outline: None, islands: Vec::new(), points, bottom: Some(-8.0), pick: None, island_tops: Vec::new(), outline_open: false, face_name: None, extra: Map::new() }
    }

    fn box_outline() -> Geometry {
        outline(&[[-20.0, -10.0, 0.0], [20.0, -10.0, 0.0], [20.0, 10.0, 0.0], [-20.0, 10.0, 0.0]])
    }

    /// The pocket rim of the F1 model, at the top face: every vertex is on a model edge. It is a
    /// floor pick (D-88), so the overhang check does not apply to it.
    fn rim_outline() -> Geometry {
        let mut g = outline(&[[15.0, -10.0, 0.0], [15.0, 10.0, 0.0], [-15.0, 10.0, 0.0], [-15.0, -10.0, 0.0]]);
        g.pick = Some(crate::project::PickKind::Floor);
        g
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

    /// A bore is a point with the hole's radius. Its model check is that a circle edge of the model has the same
    /// centre and radius (D-97).
    #[test]
    fn a_bore_is_checked_against_the_model_hole_it_was_picked_on() {
        let d = f1();
        let solids = crate::update::read_solids(&d.step).unwrap();
        let hole = tpc_geom::circle_edges(&solids).into_iter().next().expect("F1 has a round edge");
        let pocket = d.project.operations.iter().find(|o| o.strategy.id == "pocket.contour_parallel").unwrap().clone();
        let bore_at = |dx: f64, dr: f64| {
            let (c, r) = (hole.centre, hole.radius + dr);
            let mut g = pocket.geometry.clone();
            g.outline = None;
            g.points = vec![DrillPoint { x: c.x + dx, y: c.y, radius: Some(r), extra: Map::new() }];
            g.islands = Vec::new();
            g.island_tops = Vec::new();
            d.project.new_operation("OP09", "Bore 1", &pocket.setup_id, &pocket.tool_id, g, "bore.spiral", Default::default(), None).unwrap()
        };
        let failures = |op: &Operation| crate::update::check_operation_model(&d.project, op, &solids).unwrap().failures;
        let own: Vec<String> = failures(&bore_at(0.0, 0.0)).into_iter().filter(|f| f.contains("outline") || f.contains("bore")).collect();
        assert!(own.is_empty(), "the model's own hole fails the bore check: {own:?}");
        assert!(failures(&bore_at(3.0, 0.0)).iter().any(|f| f.starts_with("bore")), "a bore 3 mm off the hole passes");
        assert!(failures(&bore_at(0.0, 1.0)).iter().any(|f| f.starts_with("bore")), "a bore 1 mm too big passes");
        // And the geometry kind check takes points with a radius, and refuses a point without one.
        assert!(check_geometry_kind(&bore_at(0.0, 0.0), &bore_at(0.0, 0.0).geometry).is_ok());
        let mut bare = bore_at(0.0, 0.0);
        bare.geometry.points[0].radius = None;
        assert!(check_geometry_kind(&bare, &bare.geometry).unwrap_err().contains("radius"));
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
        // The floor is -4; an offset of -3 cuts to -7, below the raised model bottom of -6.
        st.execute(&mut d, Box::new(SetParameter::new("OP01", "depthBottomOffset", json!(-3.0)))).unwrap();
        let check = stored_check(&d, "OP01").expect("the edit is checked against the model");
        assert!(!check.valid);
        assert!(check.failed_checks.iter().any(|f| f.starts_with("depth bottom")), "{:?}", check.failed_checks);
        st.undo(&mut d);
        assert_eq!(bytes(&d), before, "undo restores the parameter and the stored check");
    }

    #[test]
    fn an_offset_does_not_fix_a_picked_floor_that_the_model_no_longer_has() {
        // The hole floor OP03 was picked on (Z -8) is gone from the raised model. An offset moves the
        // depth from the floor, but the floor itself must be picked again, so the check still fails.
        let mut d = f1();
        let mut st = CommandStack::new();
        st.execute(&mut d, Box::new(ApplyModelUpdate::new(step_bytes("f4/f4-d-shallow-bottom.step")))).unwrap();
        assert!(stored_check(&d, "OP03").is_some());
        st.execute(&mut d, Box::new(SetParameter::new("OP03", "zBottomOffset", json!(3.0)))).unwrap();
        let check = stored_check(&d, "OP03").expect("still checked");
        assert!(check.failed_checks.iter().any(|f| f.contains("not a level")), "{:?}", check.failed_checks);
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
        crate::strategy::set_path(&mut op.strategy.parameters, "depthBottomOffset", json!(-3.0)).unwrap();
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
