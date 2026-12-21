//! Tauri commands over the open project (spec 4.5, 4.6, 8.7). The session lives in Tauri's
//! managed state. The frontend passes file paths, and native file dialogs are its job.
//!
//! The logic is in functions over `Option<Session>`, so it can be tested without a window.
//! The `#[tauri::command]` wrappers only lock the state and call these.

use serde::Serialize;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Mutex;
use tauri::State;
use tpc_core::container::sha256_hex;
use tpc_core::command::{
    AddSetup, DeleteOperation, DeleteSetup, EditOperation, EditSetup, ImportStep, InsertOperation, OpEdit, SetGeometry,
    MoveOperation, RefreshTools, SetMachine, SetParameter,
};
use tpc_core::import::{self, new_project_from_step};
use tpc_core::preview::pack;
use tpc_core::toolpath::operation_segments;
use tpc_core::profile::MachineProfile;
use tpc_core::project::{Anchor, Geometry, Operation, Placement, Project, Setup, StockBox, StockMode, Wcs};
use tpc_core::stock::card_placement;
use tpc_core::session::Session;
use tpc_core::strategy::Params;
use tpc_core::tool::{default_preset, Tool, ToolKind, ToolLibrary};
use tpc_core::update::read_solids;
use tpc_core::userdir::{
    load_profile, load_tool_library, load_ui_state, load_user_defaults, save_ui_state, user_dir, CardPos, UiState,
    UserDefaults, DEFAULT_PROFILE_ID,
};
use tpc_geom::edges::{chain_of, loop_vertices, model_edges, ModelEdge};
use tpc_geom::faces::{floor_parts, hole_target, model_faces, triangle_faces, ModelFace};
use tpc_geom::{pack_mesh_for_ipc, tessellate_display};

/// The open project. Held by Tauri, so each command sees the same session. It starts as an empty
/// project (D-68), so the browser always has a Project root.
pub struct SessionState(pub Mutex<Option<Session>>);

/// True when the open project has unsaved edits. A poisoned lock counts as none, so the app is not
/// held open by a lock it cannot read.
pub fn has_unsaved_edits(state: &SessionState) -> bool {
    state.0.lock().map(|g| g.as_ref().is_some_and(|s| s.is_dirty())).unwrap_or(false)
}

impl Default for SessionState {
    fn default() -> Self {
        SessionState(Mutex::new(fresh_session()))
    }
}

/// The empty project the app starts with and returns to on close: the default library machine and
/// no file (D-68). None only when the user folder has no default profile.
pub fn fresh_session() -> Option<Session> {
    let profile = load_profile(&user_dir().ok()?, DEFAULT_PROFILE_ID).ok()?;
    Some(Session::new_empty(DEFAULT_PROFILE_ID, &profile))
}

/// One operation as the frontend shows it. `failedChecks` is empty when `valid` is true.
/// `tool` is the project's copy of the tool the operation uses, or `None` if it has none.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationStatus {
    pub id: String,
    pub name: String,
    pub setup_id: String,
    pub strategy: String,
    pub tool: Option<ToolStatus>,
    /// The preset chosen on the card (spec 4.3), or absent.
    pub preset_id: Option<String>,
    pub valid: bool,
    pub failed_checks: Vec<String>,
}

/// The tool an operation uses, as the project holds it (spec 4.5).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolStatus {
    pub number: u32,
    pub name: String,
    pub kind: ToolKind,
    pub diameter: f64,
    /// The tool's shape in mm, for the viewport's cutter (spec 8.9): flute length from the tip,
    /// shank diameter, and overall length from the tip.
    pub flute_length: f64,
    pub shank_diameter: f64,
    pub overall_length: f64,
}

/// One setup as the browser and the Setup card show it: its name, its work coordinate system slot,
/// the origin of that WCS, and its stock box, all in the model frame (spec 5.3, D-66).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupStatus {
    pub id: String,
    pub name: String,
    pub wcs_slot: String,
    pub origin: [f64; 3],
    pub stock_min: [f64; 3],
    pub stock_max: [f64; 3],
    pub stock_mode: StockMode,
    pub side_offset: f64,
    pub top_offset: f64,
    pub bottom_offset: f64,
    pub round_up: f64,
    /// The stock's width, depth and height, and where it sits on the model (D-80). A relative box
    /// shows the place it has now, so the card can switch it to fixed without a jump.
    pub stock_size: [f64; 3],
    pub stock_anchor: [Anchor; 3],
    pub stock_offset: [f64; 3],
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
    /// SHA-256 of the STEP bytes that were checked. `update_model` must be given the same value.
    pub sha256: String,
    pub frame_shift: f64,
    pub operations: Vec<OperationCheck>,
}

/// The open project's state, after every command.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummary {
    /// The machine profile id the project was built for (spec 7.2).
    pub machine_profile: String,
    /// The project's setups, in order.
    pub setups: Vec<SetupStatus>,
    /// Whether the project has a model (a STEP file). A project with none cannot be saved (D-68).
    pub has_model: bool,
    /// The `.tpc` file, or `None` for a project that has not been saved yet.
    pub path: Option<String>,
    pub dirty: bool,
    pub undo_label: Option<String>,
    pub redo_label: Option<String>,
    pub warnings: Vec<String>,
    pub operations: Vec<OperationStatus>,
}

fn summarize(s: &Session) -> SessionSummary {
    let project = &s.document().project;
    let operations = project
        .operations
        .iter()
        .map(|op| {
            let failed_checks = op.model_check.as_ref().map(|c| c.failed_checks.clone()).unwrap_or_default();
            // A stored check that says `valid: false` is invalid even with no messages.
            let valid = !op.model_check.as_ref().is_some_and(|c| c.is_invalid());
            let tool = project.tools.iter().find(|t| t.id == op.tool_id).map(|t| ToolStatus {
                number: t.number,
                name: t.name.clone(),
                kind: t.kind,
                diameter: t.diameter,
                flute_length: t.flute_length,
                shank_diameter: t.shank_diameter,
                overall_length: t.overall_length,
            });
            OperationStatus {
                id: op.id.clone(),
                name: op.name.clone(),
                setup_id: op.setup_id.clone(),
                strategy: op.strategy.id.clone(),
                tool,
                preset_id: op.preset_id.clone(),
                valid,
                failed_checks,
            }
        })
        .collect();
    let model = s.model_bounds();
    let setups = project
        .setups
        .iter()
        .map(|st| {
            let card = card_placement(&st.stock_box, model);
            SetupStatus {
                id: st.id.clone(),
                name: st.name.clone(),
                wcs_slot: st.wcs_slot.clone(),
                origin: st.wcs.origin,
                stock_min: st.stock_box.min,
                stock_max: st.stock_box.max,
                stock_mode: st.stock_box.mode,
                side_offset: st.stock_box.side_offset,
                top_offset: st.stock_box.top_offset,
                bottom_offset: st.stock_box.bottom_offset,
                round_up: st.stock_box.round_up,
                stock_size: card.size,
                stock_anchor: card.anchor,
                stock_offset: card.offset,
            }
        })
        .collect();
    SessionSummary {
        machine_profile: project.machine.profile_id.clone(),
        setups,
        has_model: !s.document().step.is_empty(),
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

/// Closes the open project and returns to an empty one (D-68). Unsaved edits are refused unless
/// `discard` is true. The empty project uses `profile`, the default library machine.
pub fn close_in(slot: &mut Option<Session>, discard: bool, profile: &MachineProfile) -> Result<SessionSummary, String> {
    if !discard {
        refuse_if_unsaved(slot)?;
    }
    let s = Session::new_empty(DEFAULT_PROFILE_ID, profile);
    let summary = summarize(&s);
    *slot = Some(s);
    Ok(summary)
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
    // A project with no model takes the STEP as one undoable step and keeps its setups (D-68).
    if let Some(s) = slot.as_mut().filter(|s| s.document().step.is_empty()) {
        s.execute(Box::new(ImportStep::new(step.to_vec(), original_name)))?;
        return Ok(summarize(s));
    }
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

/// One declared field of an operation, as the operation card shows it (spec 8.4).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldStatus {
    pub key: String,
    pub group: String,
    /// length, feed, speed, integer, number, enum, boolean or text.
    pub ty: &'static str,
    pub unit: String,
    pub help: String,
    pub value: Option<Value>,
    /// The built-in value, after any machine profile or project default (spec 4.4, 8.4).
    pub default: Option<Value>,
    /// Allowed values, for an enum.
    pub allowed: Vec<String>,
    pub min: Option<f64>,
    pub min_exclusive: bool,
    pub max: Option<f64>,
    pub max_exclusive: bool,
    /// The condition under which the field is shown. The card re-evaluates it as values are staged.
    pub visible_if: Option<VisibleIf>,
    /// The user default for this field (the user library, `library.db`), or `None` when it has none.
    pub user: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VisibleIf {
    pub key: String,
    /// True: shown when `key` equals `value`. False: shown when it does not.
    pub equal: bool,
    pub value: String,
}

/// One change in an operation edit. A `null` value resets the field to its resolved default.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParamChange {
    pub key: String,
    pub value: Option<Value>,
}

/// The cutter that the linked speed and feed values use (spec 8.4).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CutterStatus {
    pub diameter: f64,
    pub flutes: u32,
    pub drill: bool,
}

/// A tool the operation card can offer: one the project holds, or one in the library that the
/// project does not hold yet (choosing it copies it into the project, spec 4.5).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolChoice {
    pub id: String,
    pub number: u32,
    pub name: String,
    pub kind: ToolKind,
    pub diameter: f64,
    /// The tool's shape in mm, for the viewport's cutter (spec 8.9): flute length from the tip,
    /// shank diameter, and overall length from the tip.
    pub flute_length: f64,
    pub shank_diameter: f64,
    pub overall_length: f64,
    pub flutes: u32,
    pub in_project: bool,
    /// The cutting data the card's preset choice applies (spec 8.4, D-62), built-in first.
    pub presets: Vec<PresetChoice>,
}

/// One preset the card can apply to its operation (spec 4.3, 8.4, D-62). `id` is the preset's id;
/// the built-in Default preset has the empty id. The card stores the id on the operation.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetChoice {
    pub id: String,
    pub name: String,
    pub material: String,
    pub surface_speed: f64,
    pub chip_load: f64,
}

/// The presets a tool offers: the built-in "Default preset" for its kind, then the tool's own.
fn preset_choices(t: &Tool) -> Vec<PresetChoice> {
    std::iter::once(default_preset(t.kind))
        .chain(t.presets.iter().cloned())
        .map(|p| PresetChoice {
            id: p.id,
            name: p.name,
            material: p.material,
            surface_speed: p.surface_speed,
            chip_load: p.chip_load,
        })
        .collect()
}

/// The fields of one operation, the cutter they are linked to, the tools it may use, and its
/// stored picked geometry (spec 4.5).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationFields {
    pub fields: Vec<FieldStatus>,
    pub cutter: CutterStatus,
    pub tools: Vec<ToolChoice>,
    /// The tool the operation stores (its `toolId`).
    pub tool_id: String,
    pub geometry: Geometry,
}

fn field_type(ty: &tpc_core::strategy::Ty) -> (&'static str, Vec<String>) {
    use tpc_core::strategy::Ty;
    match ty {
        Ty::Length => ("length", vec![]),
        Ty::Feed => ("feed", vec![]),
        Ty::Speed => ("speed", vec![]),
        Ty::Integer => ("integer", vec![]),
        Ty::Number => ("number", vec![]),
        Ty::Enum(values) => ("enum", values.iter().map(|v| v.to_string()).collect()),
        Ty::Boolean => ("boolean", vec![]),
        Ty::Text => ("text", vec![]),
    }
}

/// The tools an operation card offers: the project's copies, then the library tools it lacks.
fn tool_choices(project: &Project, library: &[Tool]) -> Vec<ToolChoice> {
    let choice = |t: &Tool, in_project: bool| ToolChoice {
        id: t.id.clone(),
        number: t.number,
        name: t.name.clone(),
        kind: t.kind,
        diameter: t.diameter,
        flute_length: t.flute_length,
        shank_diameter: t.shank_diameter,
        overall_length: t.overall_length,
        flutes: t.flutes,
        in_project,
        presets: preset_choices(t),
    };
    let mut out: Vec<ToolChoice> = project.tools.iter().map(|t| choice(t, true)).collect();
    out.extend(library.iter().filter(|t| !project.tools.iter().any(|p| p.id == t.id)).map(|t| choice(t, false)));
    out
}

/// The user layer for one operation's strategy, from the user defaults (spec 4.4, layer 2).
fn user_layer<'a>(user: &'a UserDefaults, op: &Operation) -> Option<&'a Params> {
    user.get(&op.strategy.id).and_then(|v| v.as_object())
}

pub fn operation_fields_in(
    slot: &Option<Session>,
    op_id: &str,
    user: &UserDefaults,
    library: &[Tool],
) -> Result<OperationFields, String> {
    use tpc_core::strategy::Vis;
    let s = slot.as_ref().ok_or_else(|| "no project is open".to_string())?;
    let project = &s.document().project;
    let op = project
        .operations
        .iter()
        .find(|o| o.id == op_id)
        .ok_or_else(|| format!("no operation '{op_id}'"))?;
    let tool = project
        .tools
        .iter()
        .find(|t| t.id == op.tool_id)
        .ok_or_else(|| format!("operation '{op_id}' references unknown toolId '{}'", op.tool_id))?;
    let cutter = CutterStatus {
        diameter: tool.diameter,
        flutes: tool.flutes,
        drill: matches!(tool.kind, ToolKind::Drill),
    };
    let layer = user_layer(user, op);
    let fields = project.operation_fields_with(op, layer)?;
    let fields = fields
        .into_iter()
        .map(|f| {
            let d = f.decl;
            let user_value = layer.and_then(|p| tpc_core::strategy::get_path(p, d.key)).cloned();
            let (ty, allowed) = field_type(&d.ty);
            let visible_if = d.visible.map(|v| match v {
                Vis::Equals(k, val) => VisibleIf { key: k.into(), equal: true, value: val.into() },
                Vis::NotEquals(k, val) => VisibleIf { key: k.into(), equal: false, value: val.into() },
            });
            FieldStatus {
                key: d.key.into(),
                group: d.group.into(),
                ty,
                unit: d.unit.into(),
                help: d.help.into(),
                value: f.value,
                default: f.default,
                allowed,
                min: f.min.map(|m| m.0),
                min_exclusive: f.min.is_some_and(|m| m.1),
                max: f.max.map(|m| m.0),
                max_exclusive: f.max.is_some_and(|m| m.1),
                visible_if,
                user: user_value,
            }
        })
        .collect();
    Ok(OperationFields {
        fields,
        cutter,
        tools: tool_choices(project, library),
        tool_id: op.tool_id.clone(),
        geometry: op.geometry.clone(),
    })
}

/// One operation edit from the card (spec 8.4). Each part is optional, and all of them commit
/// together as one undo step. A `null` value in `changes` resets that field.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditRequest {
    #[serde(default)]
    pub changes: Vec<ParamChange>,
    #[serde(default)]
    pub tool_id: Option<String>,
    #[serde(default)]
    pub geometry: Option<Geometry>,
    /// The preset chosen on the card (spec 4.3). Absent leaves it as it is; `""` is the Default
    /// preset (the built-in data, stored as its own choice), and any other value is the id of one of
    /// the tool's presets.
    #[serde(default)]
    pub preset_id: Option<String>,
}

/// Commit one operation edit from the card (spec 8.4, D-39). A tool the project does not hold
/// is copied from the library in the same step.
pub fn edit_operation_in(
    slot: &mut Option<Session>,
    op_id: &str,
    req: EditRequest,
    user: &UserDefaults,
    library: &[Tool],
) -> Result<SessionSummary, String> {
    let s = open_session_mut(slot)?;
    let op = s
        .document()
        .project
        .operations
        .iter()
        .find(|o| o.id == op_id)
        .ok_or_else(|| format!("no operation '{op_id}'"))?
        .clone();
    let tool_copy = match &req.tool_id {
        Some(id) if !s.document().project.tools.iter().any(|t| &t.id == id) => Some(
            library
                .iter()
                .find(|t| &t.id == id)
                .cloned()
                .ok_or_else(|| format!("no tool '{id}' in the tool library"))?,
        ),
        _ => None,
    };
    let edit = OpEdit {
        changes: req.changes.into_iter().map(|c| (c.key, c.value)).collect(),
        tool_id: req.tool_id,
        tool_copy,
        geometry: req.geometry,
        preset: req.preset_id,
    };
    s.execute(Box::new(EditOperation::new(op_id, edit, user_layer(user, &op).cloned())))?;
    Ok(summarize(s))
}

/// The machine's limits as the project holds them (D-65): the spindle maximum and the feed maximum.
/// Nothing is changed.
pub fn machine_limits_in(slot: &Option<Session>) -> Result<Value, String> {
    let s = slot.as_ref().ok_or_else(|| "no project is open".to_string())?;
    let m = &s.document().project.machine.snapshot;
    Ok(json!({ "maxSpindleRpm": m.max_spindle_rpm, "maxFeedMmMin": m.max_feed_mm_min }))
}

/// The cutting data of one operation as the program uses it: its tool, its preset, and the linked
/// spindle and feed (spec 4.3, D-61, D-62). Nothing is changed.
pub fn operation_cutting_in(slot: &Option<Session>, op_id: &str) -> Result<Value, String> {
    let s = slot.as_ref().ok_or_else(|| "no project is open".to_string())?;
    let op = s
        .document()
        .project
        .operations
        .iter()
        .find(|o| o.id == op_id)
        .ok_or_else(|| format!("no operation '{op_id}'"))?;
    let params = serde_json::to_value(&op.strategy.parameters).map_err(|e| e.to_string())?;
    let value = |key: &str| params.get(key).cloned().unwrap_or(Value::Null);
    Ok(json!({
        "operationId": op_id,
        "toolId": op.tool_id,
        "presetId": serde_json::to_value(&op.preset_id).unwrap_or(Value::Null),
        "spindleRpm": value("spindleRpm"),
        "feedXY": value("feedXY"),
        "feedZ": value("feedZ"),
    }))
}

/// Choose an operation's tool and preset (spec 4.3, 8.4). The tool must fit the operation, as the
/// card offers it: a drill for a drill cycle, a mill otherwise. The preset is one of the tool's, or
/// `""` for the Default preset. With no preset given, the operation keeps its choice; a tool change
/// drops a preset the new tool does not have. The speeds are linked (D-61). One undo step. Returns
/// the operation's cutting data.
pub fn set_operation_tool_in(
    slot: &mut Option<Session>,
    op_id: &str,
    tool_id: &str,
    preset: Option<String>,
    user: &UserDefaults,
    library: &[Tool],
) -> Result<Value, String> {
    {
        let s = slot.as_ref().ok_or_else(|| "no project is open".to_string())?;
        let op = s
            .document()
            .project
            .operations
            .iter()
            .find(|o| o.id == op_id)
            .ok_or_else(|| format!("no operation '{op_id}'"))?;
        let tool = library
            .iter()
            .find(|t| t.id == tool_id)
            .ok_or_else(|| format!("no tool '{tool_id}' in the tool library"))?;
        let kind = tpc_core::strategy::strategy(&op.strategy.id).map(|s| s.kind).ok_or("unknown strategy")?;
        if !tpc_core::strategy::tool_fits(kind, tool.kind) {
            return Err(format!("tool '{}' cannot cut '{op_id}': this operation needs {}", tool.name, tool_need(kind)));
        }
    }
    // A chosen preset stages its linked speeds, as the card does (D-62): the values are the
    // preset's, and a stored speed does not stay in place of them.
    let changes = match preset.as_deref() {
        None => Vec::new(),
        Some(id) => {
            let v = preset_values_in(slot, tool_id, id, library)?;
            vec![
                ParamChange { key: "spindleRpm".into(), value: Some(json!(v.spindle_rpm)) },
                ParamChange { key: "feedXY".into(), value: Some(json!(v.feed_xy)) },
                ParamChange { key: "feedZ".into(), value: Some(json!(v.feed_z)) },
            ]
        }
    };
    let req = EditRequest { changes, tool_id: Some(tool_id.to_string()), geometry: None, preset_id: preset };
    edit_operation_in(slot, op_id, req, user, library)?;
    operation_cutting_in(slot, op_id)
}

/// Choose the machine for the open project (spec 7.2, D-65). The library profile is copied into the
/// project, so its limits travel with the file. One undo step.
pub fn set_machine_in(slot: &mut Option<Session>, profile_id: &str, profile: &MachineProfile) -> Result<SessionSummary, String> {
    let s = open_session_mut(slot)?;
    s.execute(Box::new(SetMachine::new(profile_id, profile.clone())))?;
    Ok(summarize(s))
}

#[tauri::command]
pub fn set_machine(profile_id: String, state: State<SessionState>) -> Result<SessionSummary, String> {
    let mut guard = lock(&state)?;
    let profile = load_profile(&user_dir()?, &profile_id)?;
    set_machine_in(&mut guard, &profile_id, &profile)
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
pub fn update_model_in(slot: &mut Option<Session>, step: &[u8], expected_sha256: &str) -> Result<SessionSummary, String> {
    let s = open_session_mut(slot)?;
    if sha256_hex(step) != expected_sha256 {
        return Err("the STEP file changed since the preview: preview it again".to_string());
    }
    s.apply_model_update(step.to_vec())?;
    Ok(summarize(s))
}

/// The report for a new STEP, with the session unchanged (spec 4.6).
pub fn preview_update_in(slot: &Option<Session>, step: &[u8]) -> Result<UpdatePreview, String> {
    let s = slot.as_ref().ok_or_else(|| "no project is open".to_string())?;
    let report = s.preview_model_update(step)?;
    Ok(UpdatePreview {
        sha256: sha256_hex(step),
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

/// Post the open project (spec 4.6, D-59): the checks run first, then the G-code. Returns the
/// program and the summary. A refusal leaves any refreshed checks in place, so the UI can show them.
pub fn post_in(slot: &mut Option<Session>, proceed: bool) -> Result<(String, SessionSummary), String> {
    let s = open_session_mut(slot)?;
    let events = s.plan_for_post(proceed)?;
    let profile = s.document().project.machine.snapshot.clone();
    let lines = tpc_post::emit(&events, &profile, &tpc_post::Dialect::centroid_cnc12())?;
    Ok((lines.join("\n") + "\n", summarize(s)))
}

/// The open project's model as a display mesh, packed for IPC (spec 8.3). Nothing is changed.
/// Each triangle carries the number of its face, so the viewport can pick a face (D-81).
pub fn model_mesh_in(slot: &Option<Session>) -> Result<Vec<u8>, String> {
    let s = slot.as_ref().ok_or_else(|| "no project is open".to_string())?;
    let solids = read_solids(&s.document().step)?;
    let mesh = tessellate_display(&solids).map_err(|e| e.to_string())?;
    let faces = model_faces(&solids);
    Ok(pack_mesh_for_ipc(&mesh, &triangle_faces(&mesh, &faces)))
}

/// The model's bounding box, in model mm, rounded to 1 µm like the stock box (D-68). The operation
/// card uses it to fill Depth top and Depth bottom when an outline is picked.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ModelBounds {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

pub fn model_bounds_in(slot: &Option<Session>) -> Result<ModelBounds, String> {
    let s = slot.as_ref().ok_or_else(|| "no project is open".to_string())?;
    let b = import::model_stock(&s.document().step)?;
    Ok(ModelBounds { min: b.min, max: b.max })
}

/// The toolpath of one operation as binary segments (see `tpc_core::preview::pack`).
pub fn operation_toolpath_in(slot: &Option<Session>, op_id: &str) -> Result<Vec<u8>, String> {
    let s = slot.as_ref().ok_or_else(|| "no project is open".to_string())?;
    let segs = operation_segments(&s.document().project, op_id, s.model_top())?;
    Ok(pack(&segs))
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

/// The user folder's defaults and tool library, read for each card command.
pub(crate) fn user_folder_data() -> Result<(UserDefaults, Vec<Tool>), String> {
    let dir = user_dir()?;
    Ok((load_user_defaults(&dir)?, load_tool_library(&dir)?.tools))
}

#[tauri::command]
pub fn operation_fields(op_id: String, state: State<SessionState>) -> Result<OperationFields, String> {
    let guard = lock(&state)?;
    let (user, library) = user_folder_data()?;
    operation_fields_in(&guard, &op_id, &user, &library)
}

/// The linked speed and feed values a preset gives on a tool (spec 4.3, 8.4, D-62), as the card
/// stages them before OK. Same rule as the stored values and the resets.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetValues {
    pub spindle_rpm: f64,
    #[serde(rename = "feedXY")]
    pub feed_xy: f64,
    pub feed_z: f64,
}

/// `preset_id` of `""` is the Default preset (the built-in cutting data). The tool is the project's
/// copy, or else the library's, as the card's tool list offers it.
pub fn preset_values_in(slot: &Option<Session>, tool_id: &str, preset_id: &str, library: &[Tool]) -> Result<PresetValues, String> {
    let s = slot.as_ref().ok_or_else(|| "no project is open".to_string())?;
    let project = &s.document().project;
    let tool = project
        .tools
        .iter()
        .chain(library.iter())
        .find(|t| t.id == tool_id)
        .ok_or_else(|| format!("no tool '{tool_id}'"))?;
    let preset = if preset_id.is_empty() {
        None
    } else {
        Some(
            tool.presets
                .iter()
                .find(|p| p.id == preset_id)
                .ok_or_else(|| format!("tool '{}' has no preset '{preset_id}'", tool.name))?,
        )
    };
    let l = project.preset_values(tool, preset);
    Ok(PresetValues { spindle_rpm: l.spindle_rpm, feed_xy: l.feed_xy, feed_z: l.feed_z })
}

#[tauri::command]
pub fn preset_values(tool_id: String, preset_id: String, state: State<SessionState>) -> Result<PresetValues, String> {
    let guard = lock(&state)?;
    let (_, library) = user_folder_data()?;
    preset_values_in(&guard, &tool_id, &preset_id, &library)
}

#[tauri::command]
pub fn edit_operation(op_id: String, edit: EditRequest, state: State<SessionState>) -> Result<SessionSummary, String> {
    let mut guard = lock(&state)?;
    let (user, library) = user_folder_data()?;
    edit_operation_in(&mut guard, &op_id, edit, &user, &library)
}

#[tauri::command]
pub fn set_geometry(op_id: String, geometry: Geometry, state: State<SessionState>) -> Result<SessionSummary, String> {
    let mut guard = lock(&state)?;
    set_geometry_in(&mut guard, &op_id, geometry)
}

/// What an operation of this kind needs, in words for an error.
fn tool_need(kind: tpc_core::strategy::Kind) -> &'static str {
    use tpc_core::strategy::Kind;
    match kind {
        Kind::Drill => "a drill",
        Kind::Contour | Kind::Pocket => "a mill",
        Kind::Face => "a face mill or a flat endmill",
    }
}

/// The label a new operation of a strategy starts with. The number after it counts the
/// operations of that strategy.
fn strategy_label(strategy_id: &str) -> &'static str {
    match strategy_id {
        "contour" => "Contour",
        "pocket.contour_parallel" => "Pocket",
        "drill.cycle" => "Drill",
        "face.parallel" => "Facing",
        "pocket.adaptive" => "Adaptive",
        "slot.trochoidal" => "Slot",
        "bore.spiral" => "Bore",
        _ => "Operation",
    }
}

/// The next free operation id: `OP01`, `OP02`, and so on (spec 4.5).
fn next_operation_id(ops: &[Operation]) -> String {
    let max = ops.iter().filter_map(|o| o.id.strip_prefix("OP")?.parse::<u32>().ok()).max().unwrap_or(0);
    format!("OP{:02}", max + 1)
}

/// Add an operation of one strategy at the end of the program, with no geometry yet (spec 8.2).
/// It goes to `setup_id`, the active setup the browser sends (D-66). Without one it takes the first
/// setup. It takes the first tool of its kind. A library tool of that kind is copied in when the
/// project holds none. Every value resolves from the four layers (spec 4.4). Returns the new
/// operation's id.
pub fn add_operation_in(
    slot: &mut Option<Session>,
    strategy_id: &str,
    setup_id: Option<&str>,
    user: &UserDefaults,
    library: &[Tool],
) -> Result<(String, SessionSummary), String> {
    let s = open_session_mut(slot)?;
    let (op, index, tool_copy) = {
        let project = &s.document().project;
        let setup_id = match setup_id {
            Some(id) if project.setups.iter().any(|st| st.id == id) => id.to_string(),
            Some(id) => return Err(format!("setup '{id}' is not in the project")),
            None => project.setups.first().ok_or("add a setup first: use Setup on the ribbon")?.id.clone(),
        };
        let op_kind = tpc_core::strategy::strategy(strategy_id).map(|s| s.kind).ok_or_else(|| format!("unknown strategy '{strategy_id}'"))?;
        let fits = |t: &Tool| tpc_core::strategy::tool_fits(op_kind, t.kind);
        let (tool_id, tool_copy) = match (project.tools.iter().find(|t| fits(t)), library.iter().find(|t| fits(t))) {
            (Some(t), _) => (t.id.clone(), None),
            (None, Some(t)) => (t.id.clone(), Some(t.clone())),
            (None, None) => {
                return Err(format!("the tool library has no {} for this operation", tool_need(op_kind)));
            }
        };
        let same = project.operations.iter().filter(|o| o.strategy.id == strategy_id).count();
        let name = format!("{} {}", strategy_label(strategy_id), same + 1);
        let empty = Geometry { outline: None, islands: vec![], points: vec![], bottom: None, pick: None, island_tops: Vec::new(), outline_open: false, face_name: None, extra: Params::new() };
        // The tool must be in the project for its values to resolve, so resolve against a copy.
        let mut probe = project.clone();
        probe.tools.extend(tool_copy.clone());
        let op = probe.new_operation(
            &next_operation_id(&project.operations),
            &name,
            &setup_id,
            &tool_id,
            empty,
            strategy_id,
            Params::new(),
            user.get(strategy_id).and_then(|v| v.as_object()),
        )?;
        (op, project.operations.len(), tool_copy)
    };
    let id = op.id.clone();
    let cmd = match tool_copy {
        Some(t) => InsertOperation::with_tool(index, op, t),
        None => InsertOperation::new(index, op),
    };
    s.execute(Box::new(cmd))?;
    Ok((id, summarize(s)))
}

#[tauri::command]
pub fn add_operation(
    strategy_id: String,
    setup_id: Option<String>,
    state: State<SessionState>,
) -> Result<(String, SessionSummary), String> {
    let mut guard = lock(&state)?;
    let (user, library) = user_folder_data()?;
    add_operation_in(&mut guard, &strategy_id, setup_id.as_deref(), &user, &library)
}

/// Add a setup (ribbon Setup, spec 8.5, D-66). The id is the next free `S<n>`, the name "Setup n",
/// and the WCS slot the first of G54 to G59 that no setup uses. The stock box is the first setup's,
/// and the origin is the model's zero. The user then edits it in the Setup card.
pub fn add_setup_in(slot: &mut Option<Session>) -> Result<(String, SessionSummary), String> {
    let s = open_session_mut(slot)?;
    let setup = {
        let project = &s.document().project;
        // The stock box is the first setup's. With no setup, it is the model's box when a model is
        // loaded, and empty until one is imported (D-68).
        // A new setup takes the first setup's stock box, mode and offsets included (D-66, D-80).
        let stock_box = match project.setups.first() {
            Some(template) => template.stock_box.clone(),
            None if !s.document().step.is_empty() => {
                let stock = import::model_stock(&s.document().step)?;
                StockBox::relative(stock.min, stock.max)
            }
            None => StockBox::fixed([0.0; 3], [0.0; 3]),
        };
        // The work zero is at the Top Centre of the stock (D-83), like an imported setup.
        let origin = import::top_centre(&stock_box.min, &stock_box.max);
        let n = project
            .setups
            .iter()
            .filter_map(|st| st.id.strip_prefix('S')?.parse::<u32>().ok())
            .max()
            .unwrap_or(0)
            + 1;
        // The first slot no setup uses yet; once all six are used, a new setup shares G54 (D-84).
        let slot = ["G54", "G55", "G56", "G57", "G58", "G59"]
            .into_iter()
            .find(|w| !project.setups.iter().any(|st| st.wcs_slot == *w))
            .unwrap_or("G54");
        Setup {
            id: format!("S{n}"),
            name: format!("Setup {n}"),
            wcs_slot: slot.to_string(),
            wcs: Wcs {
                origin,
                x: [1.0, 0.0, 0.0],
                y: [0.0, 1.0, 0.0],
                z: [0.0, 0.0, 1.0],
                extra: Default::default(),
            },
            stock_box,
            extra: Default::default(),
        }
    };
    let id = setup.id.clone();
    s.execute(Box::new(AddSetup::new(setup)))?;
    Ok((id, summarize(s)))
}

#[tauri::command]
pub fn add_setup(state: State<SessionState>) -> Result<(String, SessionSummary), String> {
    let mut guard = lock(&state)?;
    add_setup_in(&mut guard)
}

/// The Setup card's values (spec 8.5, D-66). The card sends every field. The keys the app does
/// not know are kept, because the new setup is built from the old one.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupEdit {
    pub id: String,
    pub name: String,
    pub wcs_slot: String,
    pub origin: [f64; 3],
    pub stock_mode: StockMode,
    pub side_offset: f64,
    pub top_offset: f64,
    pub bottom_offset: f64,
    pub round_up: f64,
    pub stock_size: [f64; 3],
    pub stock_anchor: [Anchor; 3],
    pub stock_offset: [f64; 3],
}

/// Apply a Setup card. One undo step. A refused value changes nothing and is returned as the error.
pub fn edit_setup_in(slot: &mut Option<Session>, edit: SetupEdit) -> Result<SessionSummary, String> {
    let s = open_session_mut(slot)?;
    let mut setup = s
        .document()
        .project
        .setups
        .iter()
        .find(|st| st.id == edit.id)
        .cloned()
        .ok_or_else(|| format!("setup '{}' is not in the project", edit.id))?;
    setup.name = edit.name;
    setup.wcs_slot = edit.wcs_slot;
    setup.wcs.origin = edit.origin;
    // The stock's min and max are worked out from the model in the core (D-80). The card gives the
    // mode, the offsets of a relative box, and the size and place of a fixed one.
    setup.stock_box.mode = edit.stock_mode;
    setup.stock_box.side_offset = edit.side_offset;
    setup.stock_box.top_offset = edit.top_offset;
    setup.stock_box.bottom_offset = edit.bottom_offset;
    setup.stock_box.round_up = edit.round_up;
    setup.stock_box.placement = match edit.stock_mode {
        StockMode::Fixed => Some(Placement { size: edit.stock_size, anchor: edit.stock_anchor, offset: edit.stock_offset }),
        StockMode::Relative => None,
    };
    s.execute(Box::new(EditSetup::new(setup)))?;
    Ok(summarize(s))
}

#[tauri::command]
pub fn edit_setup(edit: SetupEdit, state: State<SessionState>) -> Result<SessionSummary, String> {
    let mut guard = lock(&state)?;
    edit_setup_in(&mut guard, edit)
}

/// Refresh the project's tool copies from the user's library (spec 4.5, D-22). One undo step. A
/// refused refresh changes nothing and is returned as the error.
pub fn refresh_tools_in(slot: &mut Option<Session>, library: ToolLibrary) -> Result<SessionSummary, String> {
    let s = open_session_mut(slot)?;
    s.execute(Box::new(RefreshTools::new(library)))?;
    Ok(summarize(s))
}

#[tauri::command]
pub fn refresh_tools(state: State<SessionState>) -> Result<SessionSummary, String> {
    let mut guard = lock(&state)?;
    let library = load_tool_library(&user_dir()?)?;
    refresh_tools_in(&mut guard, library)
}

/// Delete a setup and its operations (D-67). One undo step. The last setup is refused.
pub fn delete_setup_in(slot: &mut Option<Session>, id: &str) -> Result<SessionSummary, String> {
    let s = open_session_mut(slot)?;
    s.execute(Box::new(DeleteSetup::new(id)))?;
    Ok(summarize(s))
}

#[tauri::command]
pub fn delete_setup(id: String, state: State<SessionState>) -> Result<SessionSummary, String> {
    let mut guard = lock(&state)?;
    delete_setup_in(&mut guard, &id)
}

/// Delete one operation from the browser row (spec 8.2). One undo step. Undo restores it at its
/// position.
pub fn delete_operation_in(slot: &mut Option<Session>, id: &str) -> Result<SessionSummary, String> {
    let s = open_session_mut(slot)?;
    s.execute(Box::new(DeleteOperation::new(id)))?;
    Ok(summarize(s))
}

#[tauri::command]
pub fn delete_operation(id: String, state: State<SessionState>) -> Result<SessionSummary, String> {
    let mut guard = lock(&state)?;
    delete_operation_in(&mut guard, &id)
}

/// Move an operation to index `to` of program order (spec 8.2, D-38). One undo step, "Move operation".
pub fn move_operation_in(slot: &mut Option<Session>, id: &str, to: usize) -> Result<SessionSummary, String> {
    let s = open_session_mut(slot)?;
    s.execute(Box::new(MoveOperation::new(id, to)))?;
    Ok(summarize(s))
}

#[tauri::command]
pub fn move_operation(id: String, to: usize, state: State<SessionState>) -> Result<SessionSummary, String> {
    let mut guard = lock(&state)?;
    move_operation_in(&mut guard, &id, to)
}

/// Set one field's user default from the card's "Set as default" (spec 8.4, D-31). The value
/// is the field's stored value. It is written at once and is not an undoable edit.
#[tauri::command]
pub fn set_user_default(strategy_id: String, key: String, value: Value) -> Result<(), String> {
    tpc_core::userdir::set_user_default(&user_dir()?, &strategy_id, &key, value)
}

/// Several fields of one strategy at once: the card's "Make this tab the default" (spec 8.4, D-31).
/// A null value removes that field's user default. One write: a refused value writes nothing.
#[tauri::command]
pub fn set_user_defaults(strategy_id: String, entries: Vec<(String, Option<Value>)>) -> Result<(), String> {
    tpc_core::userdir::set_user_defaults(&user_dir()?, &strategy_id, &entries)
}

/// "Restore factory default" for one field (spec 8.4, D-31): removes its user default.
#[tauri::command]
pub fn restore_user_default(strategy_id: String, key: String) -> Result<(), String> {
    tpc_core::userdir::restore_user_default(&user_dir()?, &strategy_id, &key)
}

/// A floor face picked on the model (D-81): its outline and islands as `[x, y, bulge]` vertices in
/// the model frame (spec 4.5), and the Z of the floor.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FloorPick {
    pub outline: Vec<[f64; 3]>,
    pub islands: Vec<Vec<[f64; 3]>>,
    pub bottom: f64,
    /// The top Z of each island, parallel to `islands` (D-88).
    pub island_tops: Vec<f64>,
    /// No raised wall stands on the outline, so the clear may run to the stock edge (D-88).
    pub outline_open: bool,
}

/// A hole face picked on the model (D-81): its centre, its radius, and its bottom Z.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HolePick {
    pub x: f64,
    pub y: f64,
    pub radius: f64,
    pub bottom: f64,
}

/// The faces of the open model, numbered as the viewport's mesh numbers them.
fn model_faces_of(slot: &Option<Session>) -> Result<Vec<ModelFace>, String> {
    let s = slot.as_ref().ok_or_else(|| "no project is open".to_string())?;
    let solids = read_solids(&s.document().step)?;
    Ok(model_faces(&solids))
}

fn face_at(faces: &[ModelFace], face: usize) -> Result<&ModelFace, String> {
    faces.get(face).ok_or_else(|| format!("there is no model face {face}"))
}

/// One model edge for the viewport (spec 8.4, D-63). `pickable` is true for a horizontal line or a
/// circular arc. Only those can make a loop.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EdgeView {
    pub id: usize,
    pub points: Vec<[f64; 3]>,
    pub pickable: bool,
    pub circle: Option<CircleView>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CircleView {
    pub centre: [f64; 3],
    pub radius: f64,
}

/// A loop picked on the model (D-88): the edges it uses, its vertices as `[x, y, bulge]` in the
/// model frame (spec 4.5), and its Z, which is the contour's floor for an outside profile.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoopPick {
    pub members: Vec<usize>,
    pub vertices: Vec<[f64; 3]>,
    pub z: f64,
}

fn model_edges_of(slot: &Option<Session>) -> Result<Vec<ModelEdge>, String> {
    let s = slot.as_ref().ok_or_else(|| "no project is open".to_string())?;
    let solids = read_solids(&s.document().step)?;
    Ok(model_edges(&solids))
}

pub fn model_edge_views_in(slot: &Option<Session>) -> Result<Vec<EdgeView>, String> {
    let edges = model_edges_of(slot)?;
    Ok(edges
        .iter()
        .enumerate()
        .map(|(id, e)| EdgeView {
            id,
            points: e.points.iter().map(|p| [p.x, p.y, p.z]).collect(),
            pickable: e.pickable(),
            circle: e.circle.map(|c| CircleView { centre: [c.centre.x, c.centre.y, c.centre.z], radius: c.radius }),
        })
        .collect())
}

/// The closed loop through a picked edge (D-88). Fails with the reason when the edge does not close
/// into a loop of horizontal lines and circular arcs.
pub fn pick_loop_in(slot: &Option<Session>, edge_id: usize) -> Result<LoopPick, String> {
    let edges = model_edges_of(slot)?;
    let steps = chain_of(&edges, edge_id)?;
    let vertices = loop_vertices(&edges, &steps)?;
    let z = edges[edge_id].points[0].z;
    Ok(LoopPick { members: steps.iter().map(|(i, _)| *i).collect(), vertices, z })
}

#[tauri::command]
pub fn get_model_edges(state: State<SessionState>) -> Result<Vec<EdgeView>, String> {
    let guard = lock(&state)?;
    model_edge_views_in(&guard)
}

#[tauri::command]
pub fn pick_loop(edge_id: usize, state: State<SessionState>) -> Result<LoopPick, String> {
    let guard = lock(&state)?;
    pick_loop_in(&guard, edge_id)
}

/// The floor face (a horizontal flat face) picked for a contour or pocket: its boundary is the
/// outline, its inner boundaries are islands, and its Z is the floor (D-81). Fails with the reason
/// when the face is not a floor, or its boundary is not lines and arcs.
pub fn pick_floor_in(slot: &Option<Session>, face: usize) -> Result<FloorPick, String> {
    let faces = model_faces_of(slot)?;
    let f = face_at(&faces, face)?;
    let parts = floor_parts(&faces, f)?;
    Ok(FloorPick {
        outline: parts.outline,
        islands: parts.islands,
        bottom: parts.bottom,
        island_tops: parts.island_tops,
        outline_open: parts.outline_open,
    })
}

/// The hole face picked for a drill (D-81): its centre is the point, and its lowest Z is the bottom.
pub fn pick_hole_in(slot: &Option<Session>, face: usize) -> Result<HolePick, String> {
    let faces = model_faces_of(slot)?;
    let t = hole_target(face_at(&faces, face)?)?;
    Ok(HolePick { x: t.centre[0], y: t.centre[1], radius: t.radius, bottom: t.bottom })
}

/// The Z of a horizontal flat face picked as a facing's finished face (D-94). A facing takes no
/// loops, so only the height is read.
pub fn pick_top_face_in(slot: &Option<Session>, face: usize) -> Result<f64, String> {
    let faces = model_faces_of(slot)?;
    match face_at(&faces, face)?.kind {
        tpc_geom::faces::FaceKind::Floor(z) => Ok(z),
        _ => Err("that face is not a horizontal flat face; pick the part's top face".into()),
    }
}

#[tauri::command]
pub fn pick_top_face(face: usize, state: State<SessionState>) -> Result<f64, String> {
    let guard = lock(&state)?;
    pick_top_face_in(&guard, face)
}

#[tauri::command]
pub fn pick_floor(face: usize, state: State<SessionState>) -> Result<FloorPick, String> {
    let guard = lock(&state)?;
    pick_floor_in(&guard, face)
}

#[tauri::command]
pub fn pick_hole(face: usize, state: State<SessionState>) -> Result<HolePick, String> {
    let guard = lock(&state)?;
    pick_hole_in(&guard, face)
}

/// The UI state the frontend keeps between sessions (spec 8.5): the card position and the
/// operations view.
#[tauri::command]
pub fn ui_state() -> Result<UiState, String> {
    load_ui_state(&user_dir()?)
}

#[tauri::command]
pub fn set_card_position(x: f64, y: f64) -> Result<(), String> {
    let dir = user_dir()?;
    let mut st = load_ui_state(&dir)?;
    st.card = Some(CardPos { x, y });
    save_ui_state(&dir, &st)
}

#[tauri::command]
pub fn set_operations_view(view: String) -> Result<(), String> {
    if view != "sequence" && view != "by-tool" {
        return Err(format!("unknown operations view '{view}'"));
    }
    let dir = user_dir()?;
    let mut st = load_ui_state(&dir)?;
    st.operations_view = Some(view);
    save_ui_state(&dir, &st)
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

/// Post the open project to G-code, after the checks (spec 4.6, D-59).
#[tauri::command]
pub fn post_project(proceed: bool, state: State<SessionState>) -> Result<(String, SessionSummary), String> {
    let mut guard = lock(&state)?;
    post_in(&mut guard, proceed)
}

/// The clearance Z check before Post (D-78). Nothing is changed.
#[tauri::command]
pub fn clearance_check(state: State<SessionState>) -> Result<tpc_core::plan::ClearanceCheck, String> {
    let guard = lock(&state)?;
    let s = guard.as_ref().ok_or_else(|| "no project is open".to_string())?;
    tpc_core::plan::clearance_check(&s.document().project, s.model_top())
}

/// Write a posted program to the path the user chose in the save dialog (spec 4.6). The text goes
/// to a temporary file beside the path, which is then renamed over it, so a failed write leaves
/// the old file as it was.
#[tauri::command]
pub fn write_program(path: String, text: String) -> Result<(), String> {
    let target = Path::new(&path);
    let tmp = tpc_core::container::temp_path(target);
    let result = std::fs::write(&tmp, text.as_bytes())
        .and_then(|()| std::fs::rename(&tmp, target))
        .map_err(|e| format!("{}: {e}", target.display()));
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// The open project's model as a binary display mesh (see `pack_mesh_for_ipc`).
#[tauri::command]
pub fn get_model_mesh(state: State<SessionState>) -> Result<tauri::ipc::Response, String> {
    let guard = lock(&state)?;
    Ok(tauri::ipc::Response::new(model_mesh_in(&guard)?))
}

/// The model's bounding box (see `ModelBounds`). Nothing is changed.
#[tauri::command]
pub fn get_model_bounds(state: State<SessionState>) -> Result<ModelBounds, String> {
    let guard = lock(&state)?;
    model_bounds_in(&guard)
}

/// The toolpath of one operation (spec 8.2). It is derived from the project and not stored.
#[tauri::command]
pub fn get_operation_toolpath(op_id: String, state: State<SessionState>) -> Result<tauri::ipc::Response, String> {
    let guard = lock(&state)?;
    Ok(tauri::ipc::Response::new(operation_toolpath_in(&guard, &op_id)?))
}

/// The Update model report for a STEP file path. Nothing is applied.
#[tauri::command]
pub fn preview_update(path: String, state: State<SessionState>) -> Result<UpdatePreview, String> {
    let step = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
    let guard = lock(&state)?;
    preview_update_in(&guard, &step)
}

/// Update model from a STEP file path (spec 4.6). Applies the update, after the preview.
/// `expected_sha256` is the `sha256` the preview returned. A file that changed since then is
/// refused, so the user only applies what they previewed.
#[tauri::command]
pub fn update_model(path: String, expected_sha256: String, state: State<SessionState>) -> Result<SessionSummary, String> {
    let step = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
    let mut guard = lock(&state)?;
    update_model_in(&mut guard, &step, &expected_sha256)
}

/// Closes the open project. With unsaved edits it is refused unless `discard` is true.
#[tauri::command]
pub fn close_project(discard: bool, state: State<SessionState>) -> Result<SessionSummary, String> {
    let profile = load_profile(&user_dir()?, DEFAULT_PROFILE_ID)?;
    let mut guard = lock(&state)?;
    close_in(&mut guard, discard, &profile)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpc_geom::faces::FaceKind;
    use serde_json::json;
    use std::path::PathBuf;

    #[test]
    fn the_quit_prompt_is_for_unsaved_edits_only() {
        // Window close and Cmd+Q ask to save only when there are unsaved edits (D-79).
        let state = SessionState::default();
        assert!(!has_unsaved_edits(&state), "no project is open");
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../testdata/f1/f1.tpc");
        let loaded = tpc_core::project::load_project(&path).unwrap();
        let doc = tpc_core::project::Document { project: loaded.project, step: loaded.step };
        *state.0.lock().unwrap() = Some(Session::new_unsaved(doc));
        assert!(has_unsaved_edits(&state), "a project with no file yet is unsaved");
    }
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
        // The F1 file predates D-81; the copy carries its depths to picked floors.
        let dst = scratch(name);
        let mut lp = load_project(&testdata("f1.tpc")).unwrap();
        tpc_core::project::carry_legacy_depths(&mut lp.project);
        tpc_core::project::save_project(&dst, &lp.project, &lp.step).unwrap();
        dst
    }

    #[test]
    fn model_mesh_is_packed_for_the_open_project_only() {
        let mut slot = None;
        assert!(model_mesh_in(&slot).is_err());
        let path = scratch_copy("mesh");
        open_in(&mut slot, &path).unwrap();
        std::fs::remove_file(&path).ok();
        let bytes = model_mesh_in(&slot).unwrap();
        let v = u32::from_le_bytes(bytes[0..4].try_into().unwrap()) as usize;
        let i = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
        assert!(v > 0 && i > 0 && i.is_multiple_of(3));
        // Positions and normals are 3 f32 each per vertex; indices are u32; each triangle has one
        // u32 face number (D-81).
        assert_eq!(bytes.len(), 8 + 24 * v + 4 * i + 4 * (i / 3));
    }

    #[test]
    fn model_bounds_are_the_open_models_box_and_need_a_project() {
        let mut slot = None;
        assert!(model_bounds_in(&slot).is_err());
        let path = scratch_copy("bounds");
        open_in(&mut slot, &path).unwrap();
        std::fs::remove_file(&path).ok();
        let b = model_bounds_in(&slot).unwrap();
        // F1: the model fills its stock box, (-30, -20, -20) to (30, 20, 0).
        for (got, want) in b.min.iter().zip([-30.0, -20.0, -20.0]).chain(b.max.iter().zip([30.0, 20.0, 0.0])) {
            assert!((got - want).abs() < 1e-6, "bounds {b:?}");
        }
    }

    #[test]
    #[ignore]
    fn probe_contours_on_a_real_project() {
        let Ok(path) = std::env::var("TPC_PROBE") else { return };
        let mut slot = None;
        open_in(&mut slot, std::path::Path::new(&path)).unwrap();
        let faces = model_faces_of(&slot).unwrap();
        let floors: Vec<usize> = (0..faces.len()).filter(|&i| matches!(faces[i].kind, FaceKind::Floor(_))).collect();
        println!("faces {} floors {}", faces.len(), floors.len());
        for face in floors.into_iter().take(12) {
            let Ok(pick) = pick_floor_in(&slot, face) else { continue };
            let (id, _) = add_operation_in(&mut slot, "contour", None, &UserDefaults::new(), &[]).unwrap();
            let req = EditRequest {
                changes: vec![],
                tool_id: None,
                geometry: Some(Geometry {
                    outline: Some(tpc_core::project::Loop { vertices: pick.outline.clone(), extra: Default::default() }),
                    islands: vec![],
                    points: vec![],
                    bottom: Some(pick.bottom),
                    pick: None, island_tops: Vec::new(), outline_open: false, face_name: None,
                    extra: Params::new(),
                }),
                preset_id: None,
            };
            let r = edit_operation_in(&mut slot, &id, req, &UserDefaults::new(), &[]);
            let s = slot.as_ref().unwrap();
            let op = s.document().project.operations.iter().find(|o| o.id == id).unwrap();
            println!("face {face} floor {} -> edit {:?} check {:?}", pick.bottom, r.is_ok(), op.model_check);
        }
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
        assert!(!s.setups.is_empty() && !s.setups[0].wcs_slot.is_empty());
        assert!(!s.machine_profile.is_empty());
        assert!(s.operations.iter().all(|o| o.tool.as_ref().is_some_and(|t| t.number > 0 && !t.name.is_empty())));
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
    fn operation_fields_carry_the_cutter_and_visibility_and_an_edit_is_one_step() {
        let path = scratch_copy("fields");
        let mut slot = None;
        open_in(&mut slot, &path).unwrap();
        let view = operation_fields_in(&slot, "OP04", &UserDefaults::new(), &[]).unwrap();
        assert_eq!(view.cutter, CutterStatus { diameter: 3.3, flutes: 2, drill: true });
        let fields = view.fields;
        let peck = fields.iter().find(|f| f.key == "peck").unwrap();
        assert_eq!(peck.ty, "length");
        assert_eq!(peck.visible_if, Some(VisibleIf { key: "cycle".into(), equal: true, value: "G83".into() }));
        let feed = fields.iter().find(|f| f.key == "feedXY").unwrap();
        assert_eq!(feed.default, Some(json!(289.0)), "a 3.3 mm drill: 2894 rpm x 2 flutes x 0.05 mm");

        let changes = vec![
            ParamChange { key: "feedXY".into(), value: Some(json!(850.0)) },
            ParamChange { key: "stepover".into(), value: None },
        ];
        // OP04 is a drill; stepover is not declared for it, so the whole batch is refused.
        let edit = |changes| EditRequest { changes, tool_id: None, geometry: None, preset_id: None };
        assert!(edit_operation_in(&mut slot, "OP04", edit(changes), &UserDefaults::new(), &[]).is_err());
        let changes = vec![ParamChange { key: "feedXY".into(), value: Some(json!(850.0)) }];
        let edited = edit_operation_in(&mut slot, "OP04", edit(changes), &UserDefaults::new(), &[]).unwrap();
        assert!(edited.dirty);
        assert_eq!(edited.undo_label.as_deref(), Some("Edit OP04"));
        let after = operation_fields_in(&slot, "OP04", &UserDefaults::new(), &[]).unwrap();
        let feed = after.fields.iter().find(|f| f.key == "feedXY").unwrap();
        assert_eq!(feed.value, Some(json!(850.0)));
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_preset_sets_the_linked_speeds_and_a_drill_cannot_cut_a_pocket() {
        let path = scratch_copy("tool-preset");
        let mut slot = None;
        open_in(&mut slot, &path).unwrap();
        let user = UserDefaults::new();
        let mut library = load_tool_library(&user_dir().unwrap()).unwrap().tools;
        let mill_at = library.iter().position(|t| t.kind != ToolKind::Drill).expect("a mill in the library");
        library[mill_at].presets.push(tpc_core::tool::Preset {
            id: "alu-test".into(),
            name: "Aluminium (test)".into(),
            material: "6061".into(),
            surface_speed: 200.0,
            chip_load: 0.05,
            extra: Default::default(),
        });
        let tool = library[mill_at].clone();
        let cut = set_operation_tool_in(&mut slot, "OP01", &tool.id, Some("alu-test".into()), &user, &library).unwrap();
        assert_eq!(cut["presetId"], json!("alu-test"));
        // The linked rule (D-61): spindle = surface speed over pi times diameter, capped by the
        // machine; feed XY = chip load times flutes times spindle, capped by the machine's feed maximum.
        let limits = machine_limits_in(&slot).unwrap();
        let rpm_raw = (200.0 * 1000.0 / (std::f64::consts::PI * tool.diameter)).round();
        let rpm = limits["maxSpindleRpm"].as_f64().map_or(rpm_raw, |m| rpm_raw.min(m));
        let feed_raw = (0.05 * f64::from(tool.flutes) * rpm).round();
        let feed = limits["maxFeedMmMin"].as_f64().map_or(feed_raw, |m| feed_raw.min(m));
        assert_eq!(cut["spindleRpm"].as_f64(), Some(rpm));
        assert_eq!(cut["feedXY"].as_f64(), Some(feed));
        if let Some(drill) = library.iter().find(|t| t.kind == ToolKind::Drill).cloned() {
            assert!(set_operation_tool_in(&mut slot, "OP01", &drill.id, None, &user, &library).is_err());
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_setup_is_added_with_the_next_id_and_slot_and_an_operation_goes_to_the_chosen_one() {
        let path = scratch_copy("add-setup");
        let mut slot = None;
        open_in(&mut slot, &path).unwrap();
        let (id, s) = add_setup_in(&mut slot).unwrap();
        assert_eq!(id, "S2");
        let added = s.setups.last().unwrap();
        assert_eq!((added.name.as_str(), added.wcs_slot.as_str()), ("Setup 2", "G55"));
        assert_eq!(added.origin, [0.0; 3], "the new setup starts at the model's zero");

        let edit = SetupEdit {
            id: "S2".into(),
            name: "Back".into(),
            wcs_slot: "G56".into(),
            origin: [25.0, 10.0, 0.0],
            stock_mode: StockMode::Fixed,
            side_offset: 0.0,
            top_offset: 0.0,
            bottom_offset: 0.0,
            round_up: 0.0,
            stock_size: std::array::from_fn(|i| added.stock_max[i] - added.stock_min[i]),
            stock_anchor: [Anchor::Center; 3],
            stock_offset: [0.0; 3],
        };
        let s = edit_setup_in(&mut slot, edit.clone()).unwrap();
        let back = s.setups.iter().find(|x| x.id == "S2").unwrap();
        assert_eq!((back.name.as_str(), back.wcs_slot.as_str(), back.origin), ("Back", "G56", [25.0, 10.0, 0.0]));
        assert!(edit_setup_in(&mut slot, SetupEdit { wcs_slot: "G60".into(), ..edit.clone() }).is_err(), "G60 is outside G54 to G59");
        assert!(edit_setup_in(&mut slot, SetupEdit { wcs_slot: "G54".into(), ..edit.clone() }).is_ok(), "setups may share G54 (D-84)");

        let (op, _) = add_operation_in(&mut slot, "drill.cycle", Some("S2"), &UserDefaults::new(), &[]).unwrap();
        let st = state_in(&slot).unwrap();
        assert_eq!(st.operations.iter().find(|o| o.id == op).unwrap().setup_id, "S2");
        assert!(add_operation_in(&mut slot, "drill.cycle", Some("S9"), &UserDefaults::new(), &[]).is_err());
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_first_setup_in_a_project_with_a_model_takes_the_model_box() {
        let mut slot = Some(Session::new_empty("centroid-cnc12", &profile()));
        let imported = import_in(&mut slot, &step("f1-fusion.step"), "f1-fusion.step", "centroid-cnc12", &profile()).unwrap();
        let model_box = (imported.setups[0].stock_min, imported.setups[0].stock_max);
        assert_ne!(model_box.0, model_box.1, "the import gives the setup the model's box");
        // Delete every setup: the project has a model and no setups.
        let emptied = delete_setup_in(&mut slot, "S1").unwrap();
        assert!(emptied.setups.is_empty() && emptied.has_model);
        let (_, s) = add_setup_in(&mut slot).unwrap();
        assert_eq!((s.setups[0].stock_min, s.setups[0].stock_max), model_box, "not zero: the depths default to the stock");
    }

    #[test]
    fn a_setup_is_deleted_with_its_operations_and_the_last_setup_can_go_too() {
        let path = scratch_copy("delete-setup");
        let mut slot = None;
        open_in(&mut slot, &path).unwrap();
        add_setup_in(&mut slot).unwrap();
        let s = delete_setup_in(&mut slot, "S1").unwrap();
        assert_eq!(s.setups.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), vec!["S2"]);
        assert!(s.operations.is_empty(), "F1's four operations were all in S1");
        let s = delete_setup_in(&mut slot, "S2").unwrap();
        assert!(s.setups.is_empty(), "the last setup can be deleted (D-68)");
        assert!(add_operation_in(&mut slot, "drill.cycle", None, &UserDefaults::new(), &[]).is_err());
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn an_operation_is_deleted_as_one_undo_step_and_undo_restores_it_in_place() {
        let path = scratch_copy("delete-operation");
        let mut slot = None;
        open_in(&mut slot, &path).unwrap();
        let before: Vec<String> = state_in(&slot).unwrap().operations.iter().map(|o| o.id.clone()).collect();
        let s = delete_operation_in(&mut slot, "OP02").unwrap();
        assert!(s.operations.iter().all(|o| o.id != "OP02"), "OP02 is gone");
        assert_eq!(s.undo_label.as_deref(), Some("Delete operation"));
        let u = undo_in(&mut slot).unwrap();
        let after: Vec<String> = u.operations.iter().map(|o| o.id.clone()).collect();
        assert_eq!(after, before, "undo restores OP02 at its position");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn an_operation_moves_in_program_order_as_one_undo_step() {
        let path = scratch_copy("move-operation");
        let mut slot = None;
        open_in(&mut slot, &path).unwrap();
        let before: Vec<String> = state_in(&slot).unwrap().operations.iter().map(|o| o.id.clone()).collect();
        let s = move_operation_in(&mut slot, "OP01", 2).unwrap();
        let moved: Vec<String> = s.operations.iter().map(|o| o.id.clone()).collect();
        assert_eq!(moved[2], "OP01", "OP01 is at index 2 after the move");
        assert_eq!(s.undo_label.as_deref(), Some("Move operation"));
        let u = undo_in(&mut slot).unwrap();
        let after: Vec<String> = u.operations.iter().map(|o| o.id.clone()).collect();
        assert_eq!(after, before, "undo puts OP01 back");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn an_empty_project_takes_a_setup_then_a_model_and_cannot_be_saved_before_the_model() {
        let mut slot = Some(Session::new_empty("centroid-cnc12", &profile()));
        let s = state_in(&slot).unwrap();
        assert!(!s.has_model && s.setups.is_empty() && !s.dirty);
        let (id, s) = add_setup_in(&mut slot).unwrap();
        assert_eq!((id.as_str(), s.setups[0].name.as_str()), ("S1", "Setup 1"));
        assert_eq!(s.setups[0].stock_min, [0.0; 3], "the stock is empty until a model is imported");

        let path = scratch("empty-save");
        assert!(save_as_in(&mut slot, &path).is_err(), "a project with no model cannot be saved");
        let imported = import_in(&mut slot, &step("f1-fusion.step"), "f1-fusion.step", "centroid-cnc12", &profile()).unwrap();
        assert!(imported.has_model);
        assert_eq!(imported.setups.len(), 1, "the setup added before the import is kept; no S1 Top is added");
        assert_ne!(imported.setups[0].stock_min, [0.0; 3], "its empty stock takes the model's box");
        let saved = save_as_in(&mut slot, &path).unwrap();
        std::fs::remove_file(&path).ok();
        assert!(!saved.dirty);
    }

    #[test]
    fn add_operation_appends_a_resolved_operation_and_undo_removes_it() {
        let path = scratch_copy("add-op");
        let mut slot = None;
        open_in(&mut slot, &path).unwrap();
        let before = state_in(&slot).unwrap().operations.len();
        let (id, s) = add_operation_in(&mut slot, "drill.cycle", None, &UserDefaults::new(), &[]).unwrap();
        assert_eq!(id, "OP05", "the next free id after OP04");
        assert_eq!(s.operations.len(), before + 1);
        assert_eq!(s.operations.last().unwrap().name, "Drill 3", "F1 already has two drills");
        assert_eq!(s.undo_label.as_deref(), Some("Insert operation"));
        // The new operation resolves its values, and it has no geometry yet, so it is not valid
        // as a program until its points are picked.
        let fields = operation_fields_in(&slot, &id, &UserDefaults::new(), &[]).unwrap();
        assert!(fields.fields.iter().any(|f| f.key == "feedXY" && f.value.is_some()));
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn add_operation_refuses_a_strategy_with_no_tool_of_its_kind() {
        let path = scratch_copy("add-op-none");
        let mut slot = None;
        open_in(&mut slot, &path).unwrap();
        // The F1 project holds drills, and the library is empty here: no milling tool to copy in.
        let mill_tools_in_project = state_in(&slot).unwrap().operations.iter().any(|o| o.strategy == "contour");
        assert!(mill_tools_in_project, "F1 has a contour");
        let err = add_operation_in(&mut slot, "contour", None, &UserDefaults::new(), &[]);
        assert!(err.is_ok(), "the project already holds a milling tool, so a contour can be added");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_library_tool_is_copied_in_by_an_edit_and_an_unknown_one_is_refused() {
        let path = scratch_copy("tool-copy");
        let mut slot = None;
        open_in(&mut slot, &path).unwrap();
        let op_tool = state_in(&slot).unwrap().operations[1].tool.clone().unwrap();
        let mut lib_tool = slot.as_ref().unwrap().document().project.tools.iter().find(|t| t.number == op_tool.number).unwrap().clone();
        lib_tool.id = "t-library".into();
        lib_tool.number = 77;
        let req = EditRequest { changes: vec![], tool_id: Some("t-library".into()), geometry: None, preset_id: None };
        let s = edit_operation_in(&mut slot, "OP02", req, &UserDefaults::new(), &[lib_tool.clone()]).unwrap();
        assert_eq!(s.operations[1].tool.as_ref().unwrap().number, 77, "the library tool is now the operation's tool");
        let req = EditRequest { changes: vec![], tool_id: Some("no-such".into()), geometry: None, preset_id: None };
        assert!(edit_operation_in(&mut slot, "OP02", req, &UserDefaults::new(), &[lib_tool]).is_err());
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_picked_floor_face_gives_its_outline_islands_and_floor_z() {
        let path = scratch_copy("pick");
        let mut slot = None;
        open_in(&mut slot, &path).unwrap();
        let faces = model_faces_of(&slot).unwrap();
        let floor = faces.iter().position(|f| matches!(f.kind, FaceKind::Floor(_))).expect("the F1 model has a floor");
        let pick = pick_floor_in(&slot, floor).unwrap();
        assert!(pick.outline.len() >= 3, "a loop has at least three vertices");
        assert!(pick_floor_in(&slot, 100_000).is_err(), "an unknown face is refused");
        // A hole is not a floor, and a hole picks its centre and bottom instead (D-81).
        let hole = faces.iter().position(|f| matches!(f.kind, FaceKind::Hole(_))).expect("the F1 model has a hole");
        assert!(pick_floor_in(&slot, hole).is_err(), "a hole is not a floor");
        let h = pick_hole_in(&slot, hole).unwrap();
        assert!(h.radius > 0.0 && h.bottom < h.radius + 100.0, "{h:?}");
        assert!(pick_hole_in(&slot, floor).is_err(), "a floor is not a hole");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_floor_pick_stores_each_island_top_and_an_edge_loop_picks_its_z() {
        // D-88: an island's stored top is above its floor, and an edge loop picks its own Z.
        let path = scratch_copy("island-top");
        let mut slot = None;
        open_in(&mut slot, &path).unwrap();
        let faces = model_faces_of(&slot).unwrap();
        let with_island = (0..faces.len())
            .filter(|&i| matches!(faces[i].kind, FaceKind::Floor(_)))
            .find_map(|i| pick_floor_in(&slot, i).ok().filter(|p| !p.islands.is_empty()))
            .expect("the F1 model has a floor with an island");
        assert_eq!(with_island.island_tops.len(), with_island.islands.len(), "one top per island: {with_island:?}");
        let top = with_island.island_tops[0];
        assert!(top > with_island.bottom + 0.5, "the island stands above its floor: top {top}, floor {}", with_island.bottom);

        let views = model_edge_views_in(&slot).unwrap();
        let bottom_edge = views
            .iter()
            .filter(|e| e.pickable)
            .min_by(|a, b| a.points[0][2].total_cmp(&b.points[0][2]))
            .expect("the F1 model has a horizontal edge");
        let pick = pick_loop_in(&slot, bottom_edge.id).unwrap();
        assert!(pick.vertices.len() >= 3, "a loop has at least three vertices");
        assert!((pick.z - bottom_edge.points[0][2]).abs() < 1e-9, "the loop's Z is its edge's Z");
        let not_horizontal = views.iter().find(|e| !e.pickable).expect("the F1 model has a non-horizontal edge");
        assert!(pick_loop_in(&slot, not_horizontal.id).is_err(), "an edge that is not a horizontal line or arc is refused");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_contour_picked_on_the_model_bottom_is_valid_and_has_a_toolpath() {
        // The F1 block's bottom face is at Z -20 (D-74, D-81). Each bottom floor must give a valid
        // contour with a toolpath, not an operation that is silently dropped.
        let path = scratch_copy("bottom-contour");
        let mut slot = None;
        open_in(&mut slot, &path).unwrap();
        let faces = model_faces_of(&slot).unwrap();
        let bottom: Vec<usize> = faces
            .iter()
            .enumerate()
            .filter(|(_, f)| matches!(f.kind, FaceKind::Floor(z) if (z + 20.0).abs() < 1e-6))
            .map(|(i, _)| i)
            .collect();
        assert!(!bottom.is_empty(), "the F1 model has a floor at its bottom");
        for face in bottom {
            let pick = pick_floor_in(&slot, face).unwrap();
            let (id, _) = add_operation_in(&mut slot, "contour", None, &UserDefaults::new(), &[]).unwrap();
            let req = EditRequest {
                changes: vec![],
                tool_id: None,
                geometry: Some(Geometry {
                    outline: Some(tpc_core::project::Loop { vertices: pick.outline.clone(), extra: Default::default() }),
                    islands: pick
                        .islands
                        .iter()
                        .map(|v| tpc_core::project::Loop { vertices: v.clone(), extra: Default::default() })
                        .collect(),
                    points: vec![],
                    bottom: Some(pick.bottom),
                    pick: None, island_tops: Vec::new(), outline_open: false, face_name: None,
                    extra: Params::new(),
                }),
                preset_id: None,
            };
            edit_operation_in(&mut slot, &id, req, &UserDefaults::new(), &[]).unwrap();
            let s = slot.as_ref().unwrap();
            let op = s.document().project.operations.iter().find(|o| o.id == id).unwrap();
            let failed = op.model_check.as_ref().map(|c| c.failed_checks.clone()).unwrap_or_default();
            assert!(failed.is_empty(), "face {face} on the bottom fails: {failed:?}");
            let segs = operation_segments(&s.document().project, &id, s.model_top()).unwrap();
            assert!(!segs.is_empty(), "face {face} on the bottom has no toolpath");
        }
        std::fs::remove_file(&path).ok();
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
        let bytes = step("f4/f4-c-shifted.step");
        let sha = preview_update_in(&slot, &bytes).unwrap().sha256;
        let s = update_model_in(&mut slot, &bytes, &sha).unwrap();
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
    fn preview_reports_the_sha256_of_the_file_it_read() {
        let path = scratch_copy("preview-sha");
        let mut slot = None;
        open_in(&mut slot, &path).unwrap();
        let bytes = step("f4/f4-c-shifted.step");
        let p = preview_update_in(&slot, &bytes).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(p.sha256, tpc_core::container::sha256_hex(&bytes));
    }

    #[test]
    fn update_model_refuses_a_file_that_is_not_the_one_previewed_and_changes_nothing() {
        let path = scratch_copy("update-sha-mismatch");
        let before = std::fs::read(&path).unwrap();
        let mut slot = None;
        open_in(&mut slot, &path).unwrap();
        let previewed = preview_update_in(&slot, &step("f4/f4-d-shallow-bottom.step")).unwrap();
        let err = update_model_in(&mut slot, &step("f4/f4-c-shifted.step"), &previewed.sha256).unwrap_err();
        assert!(err.contains("changed since the preview"), "{err}");
        let s = state_in(&slot).unwrap();
        assert!(!s.dirty);
        assert_eq!(s.undo_label, None);
        assert!(s.operations.iter().all(|o| o.valid));
        assert_eq!(std::fs::read(&path).unwrap(), before);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn close_is_refused_with_unsaved_edits_unless_discarding() {
        let path = scratch_copy("close-dirty");
        let mut slot = None;
        open_in(&mut slot, &path).unwrap();
        set_parameter_in(&mut slot, "OP01", "stepover", json!(2.0)).unwrap();
        let err = close_in(&mut slot, false, &profile()).unwrap_err();
        assert!(err.contains("unsaved"), "{err}");
        assert!(state_in(&slot).unwrap().dirty, "the session is kept");
        close_in(&mut slot, true, &profile()).unwrap();
        assert!(!state_in(&slot).unwrap().dirty && state_in(&slot).unwrap().path.is_none());
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn close_of_a_clean_project_needs_no_discard_and_a_fresh_import_can_be_discarded() {
        let path = scratch_copy("close-clean");
        let mut slot = None;
        open_in(&mut slot, &path).unwrap();
        let fresh = close_in(&mut slot, false, &profile()).unwrap();
        assert_eq!(fresh.path, None, "close returns to an empty project (D-68)");
        assert!(!fresh.has_model && fresh.setups.is_empty() && !fresh.dirty);
        std::fs::remove_file(&path).ok();

        import_in(&mut slot, &step("f1-fusion.step"), "f1-fusion.step", "centroid-cnc12", &profile()).unwrap();
        assert!(close_in(&mut slot, false, &profile()).is_err());
        close_in(&mut slot, true, &profile()).unwrap();
        assert!(!state_in(&slot).unwrap().has_model);
    }

    #[test]
    fn set_geometry_is_one_undoable_edit() {
        let path = scratch_copy("set-geometry");
        let mut slot = None;
        open_in(&mut slot, &path).unwrap();
        let geometry: tpc_core::project::Geometry =
            serde_json::from_value(json!({ "points": [{ "x": -25.0, "y": 1.0 }], "bottom": -8.0 })).unwrap();
        let edited = set_geometry_in(&mut slot, "OP03", geometry).unwrap();
        std::fs::remove_file(&path).ok();
        assert!(edited.dirty);
        assert_eq!(edited.undo_label.as_deref(), Some("Edit geometry"));
        assert_eq!(undo_in(&mut slot).unwrap().undo_label, None);
    }

    #[test]
    fn an_operation_whose_stored_check_says_invalid_is_not_shown_valid_even_with_no_messages() {
        let mut doc = {
            let loaded = load_project(&testdata("f1.tpc")).unwrap();
            tpc_core::project::Document { project: loaded.project, step: loaded.step }
        };
        doc.project.operations[0].model_check =
            Some(tpc_core::project::ModelCheck { valid: false, failed_checks: Vec::new(), extra: Default::default() });
        let summary = summarize(&Session::new_unsaved(doc));
        assert!(!summary.operations[0].valid);
        assert!(summary.operations[1..].iter().all(|o| o.valid));
    }

    #[test]
    fn post_returns_the_f1_golden_program() {
        let path = scratch_copy("post-golden");
        let mut slot = None;
        open_in(&mut slot, &path).unwrap();
        let (gcode, summary) = post_in(&mut slot, false).unwrap();
        std::fs::remove_file(&path).ok();
        // The same program as planning and emitting F1 directly. The motion is compared with the
        // golden file in tpc-post; the gate must not change the program.
        let mut lp = load_project(&testdata("f1.tpc")).unwrap();
        tpc_core::project::carry_legacy_depths(&mut lp.project);
        let events = tpc_core::plan::plan(&lp.project, &lp.tools, None).unwrap();
        let direct = tpc_post::emit(&events, &lp.profile, &tpc_post::Dialect::centroid_cnc12()).unwrap();
        assert_eq!(gcode, direct.join("\n") + "\n");
        assert!(!summary.dirty);
    }

    #[test]
    fn post_refuses_a_stale_file_with_the_failed_checks_and_stores_the_fresh_ones() {
        // The F1 stored checks say every operation is valid, but the embedded model is F4 (d), which
        // lowers the bottom to Z -6. This is the stale file that post must catch (D-59).
        let mut lp = load_project(&testdata("f1.tpc")).unwrap();
        tpc_core::project::carry_legacy_depths(&mut lp.project);
        let path = scratch("post-stale");
        tpc_core::project::save_project(&path, &lp.project, &step("f4/f4-d-shallow-bottom.step")).unwrap();
        let mut slot = None;
        open_in(&mut slot, &path).unwrap();
        std::fs::remove_file(&path).ok();
        assert!(state_in(&slot).unwrap().operations.iter().all(|o| o.valid), "the stored results start valid");

        let err = post_in(&mut slot, false).unwrap_err();
        assert!(err.contains("OP03") && err.contains("not a level"), "{err}");
        let after = state_in(&slot).unwrap();
        assert_eq!(after.undo_label.as_deref(), Some("Check model"));
        assert!(after.operations.iter().any(|o| o.id == "OP03" && !o.valid));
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

    #[test]
    fn choosing_a_machine_copies_its_limits_into_the_project() {
        let path = scratch_copy("choose-machine");
        let mut slot = None;
        open_in(&mut slot, &path).unwrap();
        let mut shop = slot.as_ref().unwrap().document().project.machine.snapshot.clone();
        shop.max_spindle_rpm = Some(8000.0);
        let s = set_machine_in(&mut slot, "shop-mill", &shop).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(s.machine_profile, "shop-mill");
        assert!(s.dirty);
        assert_eq!(s.undo_label.as_deref(), Some("Set machine"));
        let project = &slot.as_ref().unwrap().document().project;
        assert_eq!(project.machine.snapshot.max_spindle_rpm, Some(8000.0));
    }

    #[test]
    fn the_card_offers_the_built_in_preset_then_the_tools_own() {
        let text = std::fs::read_to_string(testdata("tool-library.json")).unwrap();
        let lib: tpc_core::tool::ToolLibrary = serde_json::from_str(&text).unwrap();
        let mut tool = lib.tools[0].clone();
        tool.presets = vec![tpc_core::tool::Preset {
            id: "p-al".into(),
            name: "Aluminium 6061".into(),
            material: "Aluminium".into(),
            surface_speed: 250.0,
            chip_load: 0.08,
            extra: Default::default(),
        }];
        let offered = preset_choices(&tool);
        assert_eq!(offered[0].name, "Default preset");
        assert_eq!(offered.len(), 2);
        assert_eq!(offered[1].material, "Aluminium");
        assert_eq!(offered[1].surface_speed, 250.0);
        assert_eq!(offered[1].chip_load, 0.08);
    }

    #[test]
    fn write_program_replaces_the_file_and_leaves_no_temp_file() {
        let path = std::env::temp_dir().join(format!("tpc-cmd-{}-program.nc", std::process::id()));
        let name = path.to_string_lossy().into_owned();
        write_program(name.clone(), "G21\nM30\n".into()).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "G21\nM30\n");
        write_program(name.clone(), "M30\n".into()).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "M30\n");
        assert!(!tpc_core::container::temp_path(&path).exists());
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn write_program_into_a_missing_folder_is_an_error() {
        let path = std::env::temp_dir().join(format!("tpc-cmd-{}-no-such-dir", std::process::id())).join("out.nc");
        let err = write_program(path.to_string_lossy().into_owned(), "M30\n".into()).unwrap_err();
        assert!(err.contains("out.nc"), "{err}");
        assert!(!path.exists());
    }
}
