//! Project (spec 4.4, 4.5, D-19, D-22, D-25): the `project.json` inside a `.tpc` container,
//! schemaVersion 1. The container holds the STEP copy too (see `container`).
//!
//! Every struct keeps the keys it does not know (`extra`) and writes them back on save
//! (spec 4.4). The tools and the machine profile are copies taken from the user folder
//! (D-22), so loading a project reads only the container.

use crate::container::{read_archive, write_archive, Archive};
use crate::profile::MachineProfile;
use crate::strategy::{self, Ctx, OpSettings, Params, Strategy, SCHEMA_VERSION};
use crate::tool::{Preset, Tool, ToolKind, ToolLibrary};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

/// Keys this build does not declare. Kept in place and written back on save.
pub type Extra = Map<String, Value>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub schema_version: u32,
    pub units: String,
    #[serde(default)]
    pub source: Option<Source>,
    /// Copies of the library tools the operations use (D-22). Full library entries.
    #[serde(default)]
    pub tools: Vec<Tool>,
    /// The machine profile this project was built for (D-22).
    pub machine: MachineSnapshot,
    pub setups: Vec<Setup>,
    /// Project layer of the defaults (spec 4.4): values by strategy id. Absent means none.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub defaults: Extra,
    pub operations: Vec<Operation>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub kind: String,
    /// The embedded STEP entry, `model/part.step` (spec 4.5).
    #[serde(default)]
    pub entry: Option<String>,
    #[serde(default)]
    pub original_name: Option<String>,
    /// SHA-256 of the STEP file last imported. Set by the import, which is not built yet.
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// A copy of a machine profile from the user folder, with the id it came from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineSnapshot {
    pub profile_id: String,
    pub snapshot: MachineProfile,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Setup {
    pub id: String,
    pub name: String,
    pub wcs_slot: String,
    pub wcs: Wcs,
    pub stock_box: StockBox,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wcs {
    pub origin: [f64; 3],
    pub x: [f64; 3],
    pub y: [f64; 3],
    pub z: [f64; 3],
    #[serde(flatten)]
    pub extra: Extra,
}

/// How a setup's stock box is set (spec 8.5, D-80). A fixed box has a size and a place on the model.
/// A relative box is the model's bounding box plus the offsets, and follows the model. A file
/// without a mode is fixed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StockMode {
    #[default]
    Fixed,
    Relative,
}

impl StockMode {
    pub fn is_fixed(&self) -> bool {
        matches!(self, StockMode::Fixed)
    }
}

/// Where a fixed box sits on the model, on one axis (D-80): from the model's min, its centre, or
/// its max. The box is placed by the offset from that point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Anchor {
    Min,
    #[default]
    Center,
    Max,
}

/// A fixed box's size and place (D-80): the width, depth and height in mm, and per axis the anchor
/// on the model and the offset from it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Placement {
    pub size: [f64; 3],
    pub anchor: [Anchor; 3],
    pub offset: [f64; 3],
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StockBox {
    /// The min and max in the model frame, in mm. Derived from the mode, the model and the
    /// offsets or placement; the planner and the viewport read these.
    pub min: [f64; 3],
    pub max: [f64; 3],
    #[serde(default, skip_serializing_if = "StockMode::is_fixed")]
    pub mode: StockMode,
    /// Fixed boxes only (D-80). None is a box stored as min and max alone, from a file written
    /// before sizes: it is sized from its min and max on the first resolve with a model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placement: Option<Placement>,
    /// Relative boxes only: added to each side in X and Y, in mm (D-80).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub side_offset: f64,
    /// Relative boxes only: added above the model's top, in mm (D-80).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub top_offset: f64,
    /// Relative boxes only: added below the model's bottom, in mm (D-80).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub bottom_offset: f64,
    /// Relative boxes only: each axis grows to a multiple of this step, in mm; 0 is off (D-80).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub round_up: f64,
    #[serde(flatten)]
    pub extra: Extra,
}

impl StockBox {
    /// A fixed box stored as min and max alone (see `placement`). Its placement is set on the first
    /// resolve with a model.
    pub fn fixed(min: [f64; 3], max: [f64; 3]) -> Self {
        Self {
            min,
            max,
            mode: StockMode::Fixed,
            placement: None,
            side_offset: 0.0,
            top_offset: 0.0,
            bottom_offset: 0.0,
            round_up: 0.0,
            extra: Extra::new(),
        }
    }

    /// A relative box with no offsets: it is the model's bounding box (D-55, D-80). The min and max
    /// are the model's, and they are recomputed when the model changes.
    pub fn relative(min: [f64; 3], max: [f64; 3]) -> Self {
        Self { mode: StockMode::Relative, ..Self::fixed(min, max) }
    }
}

/// The work coordinate system number of a setup's WCS slot: G54 is 1 and G59 is 6 (spec 5.3, D-66).
pub fn wcs_number(slot: &str) -> Result<u32, String> {
    match slot {
        "G54" => Ok(1),
        "G55" => Ok(2),
        "G56" => Ok(3),
        "G57" => Ok(4),
        "G58" => Ok(5),
        "G59" => Ok(6),
        other => Err(format!("WCS '{other}' is not G54 to G59")),
    }
}

/// Closed loop: `vertices` are `[x, y, bulge]` in WCS, and each bulge applies to
/// the segment that starts at that vertex.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Loop {
    pub vertices: Vec<[f64; 3]>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// A drill position. The cycle and peck come from the operation's parameters (spec 4.4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DrillPoint {
    pub x: f64,
    pub y: f64,
    /// A bore's hole radius (D-97). Absent for a drill point.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    #[serde(flatten)]
    pub extra: Extra,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// How a contour was picked (D-88). `Edge`: an edge loop on the bottom perimeter, cut as the
/// outside profile. `Floor`: a floor face, cleared inside its outline with the islands kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PickKind {
    Edge,
    Floor,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Geometry {
    #[serde(default)]
    pub outline: Option<Loop>,
    #[serde(default)]
    pub islands: Vec<Loop>,
    #[serde(default)]
    pub points: Vec<DrillPoint>,
    /// The model Z of the picked floor face, or of the picked hole's bottom (D-81). Absent until a
    /// face is picked. The depths are this value plus the operation's offsets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bottom: Option<f64>,
    /// How a contour was picked (D-88). Absent plans as `Edge`, the outside profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pick: Option<PickKind>,
    /// The top Z of each island, parallel to `islands` (D-88). Absent (or short) means full height:
    /// the island is avoided at every level.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub island_tops: Vec<f64>,
    /// No raised wall stands on the outline of a floor pick (D-88): the clear may run to the stock
    /// edge. Absent (false) keeps the outline as the wall.
    #[serde(default, skip_serializing_if = "is_false")]
    pub outline_open: bool,
    /// Reserved: SolidCraft persistent face name (not supported in M1).
    #[serde(default)]
    pub face_name: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// The strategy block of an operation (spec 4.4). `parameters` holds the values the
/// program uses, as stored in the file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StrategyBlock {
    pub id: String,
    pub schema_version: u32,
    pub parameters: Params,
    #[serde(flatten)]
    pub extra: Extra,
}

/// The failed checks of an operation after a model update (spec 4.5, D-54). The file holds
/// failed checks only, so `valid` is always false when this is present.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelCheck {
    pub valid: bool,
    pub failed_checks: Vec<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl ModelCheck {
    /// True when the stored result says the operation fails the model. A `valid: false` with no
    /// messages still counts as invalid.
    pub fn is_invalid(&self) -> bool {
        !self.valid || !self.failed_checks.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Operation {
    pub id: String,
    pub name: String,
    pub setup_id: String,
    pub tool_id: String,
    pub geometry: Geometry,
    pub strategy: StrategyBlock,
    /// The material preset chosen on the card (spec 4.3, D-62): the id of one of the tool's presets, or `""`
    /// for the Default preset (the built-in data, owner 2026-12-16). Absent when no preset was chosen.
    /// Absent when no preset was chosen, or after the Default preset (the built-in cutting data).
    /// Its linked values are stored in the strategy parameters as every value is (D-19); the id
    /// makes a reset return to the preset's values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset_id: Option<String>,
    /// Set by a model update when the operation fails a check. Absent when it passed, or was
    /// not checked against the current model (spec 4.5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_check: Option<ModelCheck>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// The state a command edits: the project and the STEP model embedded in its container.
/// Undo and redo restore both (spec 8.7, 4.6).
#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    pub project: Project,
    pub step: Vec<u8>,
}

/// A project with its referenced data checked and filled.
#[derive(Debug, Clone)]
pub struct LoadedProject {
    pub dir: PathBuf,
    pub project: Project,
    /// The embedded STEP bytes, `model/part.step`.
    pub step: Vec<u8>,
    pub tools: ToolLibrary,
    pub profile: MachineProfile,
    /// Warnings: filled defaults and keys the strategy does not declare (spec 6.2).
    pub warnings: Vec<String>,
}

pub(crate) fn machine_of(profile: &MachineProfile) -> strategy::Machine {
    strategy::Machine {
        clearance_z: profile.clearance_z,
        max_spindle_rpm: profile.max_spindle_rpm,
        max_feed: profile.max_feed_mm_min,
    }
}

fn ctx_of(setup: &Setup, tool: &Tool, profile: &MachineProfile) -> Ctx {
    Ctx {
        stock_top: setup.stock_box.max[2],
        stock_bottom: setup.stock_box.min[2],
        tool_diameter: tool.diameter,
        flutes: tool.flutes,
        drill: matches!(tool.kind, ToolKind::Drill),
        machine: machine_of(profile),
        model_top: None,
        picked_bottom: None,
        floor_pick: false,
    }
}

/// The strategy declaration for an operation. Refuses an id the machine profile does not
/// allow, and a schema version this build does not support.
fn check_strategy(op_id: &str, id: &str, version: u32, profile: &MachineProfile) -> Result<&'static Strategy, String> {
    let s = strategy::strategy(id).ok_or_else(|| format!("operation '{op_id}': unknown strategy '{id}'"))?;
    if !profile.allows_strategy(id) {
        return Err(format!("operation '{op_id}': strategy '{id}' is not allowed by the machine profile"));
    }
    if version > SCHEMA_VERSION {
        return Err(format!("operation '{op_id}': strategy '{id}' schemaVersion {version} is newer than this build"));
    }
    if version < SCHEMA_VERSION {
        return Err(format!("operation '{op_id}': strategy '{id}' schemaVersion {version} has no migration yet"));
    }
    Ok(s)
}

/// Fill and validate one operation's parameters. Returns the filled keys.
fn resolve_op(
    op_id: &str,
    s: &Strategy,
    ctx: Ctx,
    params: &mut Params,
    project_defaults: Option<&Params>,
    preset: Option<&Params>,
) -> Result<Vec<String>, String> {
    let filled = strategy::fill(s, ctx, params, project_defaults, preset)
        .map_err(|e| format!("operation '{op_id}': {e}"))?;
    strategy::validate(s, ctx, params).map_err(|e| format!("operation '{op_id}': {e}"))?;
    Ok(filled)
}

/// Carries an operation saved before D-81 to the picked-floor form, in memory only: the stored
/// `depthBottom` or `zBottom` becomes the picked floor, the stored `depthTop` becomes an offset
/// from the stock top, and `stockToLeave` becomes `radialStockToLeave`. The F1 fixture predates
/// D-81; the tests and the golden comparison call this on it. The app does not call it: an old
/// operation with no picked floor is refused (the owner's "old operations will be replaced").
pub fn carry_legacy_depths(project: &mut Project) {
    let tops: std::collections::HashMap<String, f64> =
        project.setups.iter().map(|s| (s.id.clone(), s.stock_box.max[2])).collect();
    for op in &mut project.operations {
        let stock_top = tops.get(&op.setup_id).copied().unwrap_or(0.0);
        let params = &mut op.strategy.parameters;
        let is_drill = op.strategy.id == "drill.cycle";
        let bottom_key = if is_drill { "zBottom" } else { "depthBottom" };
        if let Some(b) = params.remove(bottom_key).and_then(|v| v.as_f64()) {
            if op.geometry.bottom.is_none() {
                op.geometry.bottom = Some(b);
            }
            params.insert(if is_drill { "zBottomOffset" } else { "depthBottomOffset" }.into(), Value::from(0.0));
        }
        if let Some(t) = params.remove("depthTop").and_then(|v| v.as_f64()) {
            params.insert("depthTopFrom".into(), Value::from("stockTop"));
            params.insert("depthTopOffset".into(), Value::from(t - stock_top));
        }
        if let Some(r) = params.remove("stockToLeave") {
            params.insert("radialStockToLeave".into(), r);
            params.insert("axialStockToLeave".into(), Value::from(0.0));
        }
    }
}

/// Typed settings for one operation. Validates; does not fill. The planner uses this. `model_top`
/// is the model's top Z, or `None` when no model is loaded (D-81).
pub fn settings_for(
    op: &Operation,
    setup: &Setup,
    tool: &Tool,
    profile: &MachineProfile,
    model_top: Option<f64>,
) -> Result<OpSettings, String> {
    let s = check_strategy(&op.id, &op.strategy.id, op.strategy.schema_version, profile)?;
    let floor_pick = op.geometry.pick == Some(PickKind::Floor);
    let ctx = Ctx { model_top, picked_bottom: op.geometry.bottom, floor_pick, ..ctx_of(setup, tool, profile) };
    strategy::validate(s, ctx, &op.strategy.parameters).map_err(|e| format!("operation '{}': {e}", op.id))?;
    strategy::check_machine_limits(s, ctx, &op.strategy.parameters).map_err(|e| format!("operation '{}': {e}", op.id))?;
    strategy::settings(s, ctx, &op.strategy.parameters).map_err(|e| format!("operation '{}': {e}", op.id))
}

/// One declared field of an operation, resolved for its setup and tool (spec 8.4).
#[derive(Debug, Clone)]
pub struct FieldInfo {
    pub decl: &'static strategy::Decl,
    /// The stored value, if the operation has one.
    pub value: Option<Value>,
    /// The value the field resolves to without its stored value: project defaults, then built-in.
    pub default: Option<Value>,
    /// Bounds resolved for this setup and tool, as (limit, exclusive).
    pub min: Option<(f64, bool)>,
    pub max: Option<(f64, bool)>,
    /// Whether the field is shown for the stored values.
    pub visible: bool,
}

impl Project {
    /// The value a field of this operation resolves to without its stored value: the project
    /// defaults (layer 3), then the built-in default (layer 1). The user layer is left out; see
    /// [`Project::resolved_default_with`].
    pub fn resolved_default(&self, op: &Operation, key: &str) -> Result<Option<Value>, String> {
        self.resolved_default_with(op, key, None)
    }

    /// As [`Project::resolved_default`], with the user layer (layer 2, the user library `library.db`) for
    /// this operation's strategy. Order: project defaults, then the user layer, then built-in.
    pub fn resolved_default_with(&self, op: &Operation, key: &str, user: Option<&Params>) -> Result<Option<Value>, String> {
        let (_, d, c) = self.field_context(op, key)?;
        self.default_in(op, d, c, user)
    }

    /// Every declared field of an operation, in group order, with its stored value, resolved
    /// default, bounds and visibility. Nothing is written.
    pub fn operation_fields(&self, op: &Operation) -> Result<Vec<FieldInfo>, String> {
        self.operation_fields_with(op, None)
    }

    /// As [`Project::operation_fields`], with the user layer for this strategy (spec 4.4).
    pub fn operation_fields_with(&self, op: &Operation, user: Option<&Params>) -> Result<Vec<FieldInfo>, String> {
        let (s, c) = self.strategy_context(op)?;
        let bound = |b: Option<strategy::Bound>| b.map(|b| (b.rule.value_in(c), b.exclusive));
        s.decls()
            .map(|d| {
                Ok(FieldInfo {
                    decl: d,
                    value: strategy::get_path(&op.strategy.parameters, d.key).cloned(),
                    default: self.default_in(op, d, c, user)?,
                    min: bound(d.min),
                    // The machine profile's limit, when it sets one, is the maximum the card shows (spec 7.2, D-64).
                    // A declaration with its own maximum has none of these, so the two never compete.
                    max: bound(d.max).or(strategy::machine_max(d, c).map(|m| (m, false))),
                    visible: strategy::visible(d.visible, &op.strategy.parameters),
                })
            })
            .collect()
    }

    /// The linked values a material preset gives on a tool (spec 4.3, 8.4, D-62). `preset` of `None` is
    /// the built-in cutting data (the Default preset). The rounding and the machine caps are the
    /// built-in rule's.
    pub fn preset_values(&self, tool: &Tool, preset: Option<&Preset>) -> strategy::Linked {
        let machine = machine_of(&self.machine.snapshot);
        match preset {
            Some(p) => strategy::linked(tool.diameter, tool.flutes, machine, p.surface_speed, p.chip_load),
            None => {
                let (vc, fz) = strategy::built_in_cutting(matches!(tool.kind, ToolKind::Drill));
                strategy::linked(tool.diameter, tool.flutes, machine, vc, fz)
            }
        }
    }

    /// The stored preset's value for a linked field (spec 4.3): the preset overrides the project
    /// defaults, the user layer and the built-in value for spindle speed and the feeds. The Default
    /// preset is the built-in data. Absent when the operation has no preset, or the preset is not on its tool.
    fn preset_default(&self, op: &Operation, key: &str) -> Option<Value> {
        if !matches!(key, "spindleRpm" | "feedXY" | "feedZ") {
            return None;
        }
        let id = op.preset_id.as_deref()?;
        let tool = self.tools.iter().find(|t| t.id == op.tool_id)?;
        // The Default preset (an empty id) is the built-in cutting data (owner, 2026-12-16).
        let preset = if id.is_empty() { None } else { Some(tool.presets.iter().find(|p| p.id == id)?) };
        let l = self.preset_values(tool, preset);
        let v = match key {
            "spindleRpm" => l.spindle_rpm,
            "feedXY" => l.feed_xy,
            _ => l.feed_z,
        };
        Some(Value::from(v))
    }

    fn default_in(
        &self,
        op: &Operation,
        d: &strategy::Decl,
        c: strategy::Ctx,
        user: Option<&Params>,
    ) -> Result<Option<Value>, String> {
        if let Some(v) = self.preset_default(op, d.key) {
            return Ok(Some(v));
        }
        if let Some(v) = self.defaults_for(&op.strategy.id)?.and_then(|p| strategy::get_path(p, d.key)) {
            return Ok(Some(v.clone()));
        }
        if let Some(v) = user.and_then(|p| strategy::get_path(p, d.key)) {
            return Ok(Some(v.clone()));
        }
        Ok(strategy::built_in_value(d, c))
    }

    fn strategy_context(&self, op: &Operation) -> Result<(&'static strategy::Strategy, strategy::Ctx), String> {
        let s = strategy::strategy(&op.strategy.id)
            .ok_or_else(|| format!("operation '{}': unknown strategy '{}'", op.id, op.strategy.id))?;
        let setup = self
            .setups
            .iter()
            .find(|x| x.id == op.setup_id)
            .ok_or_else(|| format!("operation '{}' references unknown setupId '{}'", op.id, op.setup_id))?;
        let tool = self
            .tools
            .iter()
            .find(|t| t.id == op.tool_id)
            .ok_or_else(|| format!("operation '{}' references unknown toolId '{}'", op.id, op.tool_id))?;
        Ok((s, ctx_of(setup, tool, &self.machine.snapshot)))
    }

    pub(crate) fn field_context(
        &self,
        op: &Operation,
        key: &str,
    ) -> Result<(&'static strategy::Strategy, &'static strategy::Decl, strategy::Ctx), String> {
        let (s, c) = self.strategy_context(op)?;
        let d = s
            .decl(key)
            .ok_or_else(|| format!("operation '{}': '{key}' is not a parameter of its strategy", op.id))?;
        Ok((s, d, c))
    }

    /// Project-level defaults for one strategy (spec 4.4, layer 3).
    pub fn defaults_for(&self, strategy_id: &str) -> Result<Option<&Params>, String> {
        match self.defaults.get(strategy_id) {
            None => Ok(None),
            Some(v) => v
                .as_object()
                .map(Some)
                .ok_or_else(|| format!("defaults for '{strategy_id}' must be an object")),
        }
    }

    /// Replace `tools` with copies of the library entries that the operations use, in first-use
    /// order. This is the explicit refresh (D-22). The library must already be validated in mm.
    pub fn snapshot_tools(&mut self, library: &ToolLibrary) -> Result<(), String> {
        let mut used: Vec<Tool> = Vec::new();
        for op in &self.operations {
            if used.iter().any(|t| t.id == op.tool_id) {
                continue;
            }
            let t = library
                .tools
                .iter()
                .find(|t| t.id == op.tool_id)
                .ok_or_else(|| format!("operation {}: tool '{}' is not in the library", op.id, op.tool_id))?;
            used.push(t.clone());
        }
        self.tools = used;
        Ok(())
    }

    /// Replace `machine` with a copy of `profile` (D-22).
    pub fn snapshot_machine(&mut self, profile_id: &str, profile: &MachineProfile) {
        self.machine = MachineSnapshot { profile_id: profile_id.to_string(), snapshot: profile.clone(), extra: Map::new() };
    }

    /// Create an operation with every parameter resolved (spec 4.4). `explicit` holds the
    /// values the user set. Missing values come from the project defaults, then `preset`,
    /// then the built-in defaults. The result is validated.
    #[allow(clippy::too_many_arguments)]
    pub fn new_operation(
        &self,
        op_id: &str,
        name: &str,
        setup_id: &str,
        tool_id: &str,
        geometry: Geometry,
        strategy_id: &str,
        explicit: Params,
        preset: Option<&Params>,
    ) -> Result<Operation, String> {
        let s = check_strategy(op_id, strategy_id, SCHEMA_VERSION, &self.machine.snapshot)?;
        let setup = self
            .setups
            .iter()
            .find(|x| x.id == setup_id)
            .ok_or_else(|| format!("operation '{op_id}' references unknown setupId '{setup_id}'"))?;
        let tool = self
            .tools
            .iter()
            .find(|t| t.id == tool_id)
            .ok_or_else(|| format!("operation '{op_id}' references unknown toolId '{tool_id}'"))?;
        let mut params = explicit;
        let project_defaults = self.defaults_for(strategy_id)?;
        resolve_op(op_id, s, ctx_of(setup, tool, &self.machine.snapshot), &mut params, project_defaults, preset)?;
        Ok(Operation {
            id: op_id.to_string(),
            name: name.to_string(),
            setup_id: setup_id.to_string(),
            tool_id: tool_id.to_string(),
            geometry,
            strategy: StrategyBlock {
                id: strategy_id.to_string(),
                schema_version: SCHEMA_VERSION,
                parameters: params,
                extra: Map::new(),
            },
            preset_id: None,
            model_check: None,
            extra: Map::new(),
        })
    }
}

/// Open a `.tpc` container. Its `project.json` must parse, and its `model/part.step` must read as
/// at least one solid (spec 6.1). The tools and machine profile come from the project's own copies
/// (D-22), so nothing outside the container is read.
///
/// Missing parameters that have a built-in or project default are filled (and reported as
/// warnings). Every declared value is then validated. Unknown keys are kept.
pub fn load_project(path: &Path) -> Result<LoadedProject, String> {
    let dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
    let archive = read_archive(path)?;
    let mut project: Project = serde_json::from_slice(&archive.project_json)
        .map_err(|e| format!("{}: {PROJECT_JSON}: {e}", path.display()))?;
    tpc_geom::read_step_bytes(&archive.step)
        .map_err(|e| format!("{}: {STEP_PATH}: {e}", path.display()))?;
    if project.schema_version > SCHEMA_VERSION {
        return Err(format!("project schemaVersion {} is newer than this build", project.schema_version));
    }
    if project.schema_version < SCHEMA_VERSION {
        return Err(format!("project schemaVersion {} has no migration yet", project.schema_version));
    }
    let tools = ToolLibrary { schema_version: 1, units: "mm".into(), tools: project.tools.clone(), extra: Map::new() }
        .validated_mm()?;
    let profile = project.machine.snapshot.clone();
    let mut warnings = Vec::new();

    // Project defaults: known strategy, object values, and values of the declared type.
    for (sid, value) in &project.defaults {
        let s = strategy::strategy(sid).ok_or_else(|| format!("defaults: unknown strategy '{sid}'"))?;
        let obj = value.as_object().ok_or_else(|| format!("defaults for '{sid}' must be an object"))?;
        for (k, v) in obj {
            match s.decl(k) {
                Some(d) => strategy::check_value(d, v).map_err(|e| format!("defaults for '{sid}': {e}"))?,
                None => warnings.push(format!("defaults for '{sid}': key '{k}' is not declared; kept")),
            }
        }
    }

    let mut ops = std::mem::take(&mut project.operations);
    for op in ops.iter_mut() {
        let s = check_strategy(&op.id, &op.strategy.id, op.strategy.schema_version, &profile)?;
        let setup = project
            .setups
            .iter()
            .find(|x| x.id == op.setup_id)
            .ok_or_else(|| format!("operation '{}' references unknown setupId '{}'", op.id, op.setup_id))?;
        let tool = tools
            .by_id(&op.tool_id)
            .ok_or_else(|| format!("operation '{}' references unknown toolId '{}'", op.id, op.tool_id))?;
        let project_defaults = project.defaults_for(s.id)?;
        let filled = resolve_op(&op.id, s, ctx_of(setup, tool, &profile), &mut op.strategy.parameters, project_defaults, None)?;
        for f in filled {
            warnings.push(format!("operation '{}': {f} filled from defaults", op.id));
        }
        for k in strategy::unknown_keys(s, &op.strategy.parameters) {
            warnings.push(format!("operation '{}': parameter '{k}' is not declared; kept", op.id));
        }
    }
    project.operations = ops;

    Ok(LoadedProject { dir, project, step: archive.step, tools, profile, warnings })
}

/// Save a project and its STEP bytes to a `.tpc` container (spec 4.5, D-25). The save is atomic.
/// Entries of an existing container that this build does not write are kept. A file that exists
/// but cannot be read as a container is not overwritten.
pub fn save_project(path: &Path, project: &Project, step: &[u8]) -> Result<(), String> {
    // A newer project is not saved, and a newer container is not overwritten (spec 4.5).
    if project.schema_version > SCHEMA_VERSION {
        return Err(format!(
            "{}: project schemaVersion {} is newer than this build; not saved",
            path.display(),
            project.schema_version
        ));
    }
    let other = if path.exists() {
        let existing = read_archive(path)?;
        let existing_version = serde_json::from_slice::<Value>(&existing.project_json)
            .ok()
            .and_then(|v| v.get("schemaVersion")?.as_u64());
        if existing_version.is_some_and(|v| v > u64::from(SCHEMA_VERSION)) {
            return Err(format!(
                "{}: existing project schemaVersion {} is newer than this build; not overwritten",
                path.display(),
                existing_version.unwrap_or_default()
            ));
        }
        existing.other
    } else {
        Default::default()
    };
    let project_json = serde_json::to_vec_pretty(project).map_err(|e| format!("{}: {e}", path.display()))?;
    write_archive(path, &Archive { project_json, step: step.to_vec(), other })
}

const PROJECT_JSON: &str = crate::container::PROJECT_ENTRY;
const STEP_PATH: &str = crate::container::STEP_ENTRY;

#[cfg(test)]
mod tests {
    use super::*;

    fn f1_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata/f1")
    }

    fn library() -> ToolLibrary {
        let text = std::fs::read_to_string(f1_dir().join("tool-library.json")).unwrap();
        serde_json::from_str::<ToolLibrary>(&text).unwrap().validated_mm().unwrap()
    }

    fn f1_path() -> PathBuf {
        f1_dir().join("f1.tpc")
    }

    fn f1() -> LoadedProject {
        let mut lp = load_project(&f1_path()).unwrap();
        carry_legacy_depths(&mut lp.project);
        lp
    }

    /// The F1 project.json as a JSON value, to edit in a test.
    fn f1_json() -> Value {
        serde_json::from_slice(&read_archive(&f1_path()).unwrap().project_json).unwrap()
    }

    /// A fresh, empty folder under the system temp directory, named for the test.
    fn fresh_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tpc-project-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A container with the F1 STEP and `project` as its project.json.
    fn write_variant(name: &str, project: &Value) -> PathBuf {
        let path = fresh_dir(name).join("variant.tpc");
        let mut archive = read_archive(&f1_path()).unwrap();
        archive.project_json = serde_json::to_vec(project).unwrap();
        write_archive(&path, &archive).unwrap();
        path
    }

    #[test]
    fn f1_loads_from_its_own_snapshots_alone() {
        let lp = f1();
        assert_eq!(lp.tools.tools.len(), 2);
        assert_eq!(lp.profile.g0_interpolation, crate::profile::G0Interpolation::PerAxis);
        assert_eq!(lp.project.machine.profile_id, "centroid-cnc12");
        // The F1 file predates cutDirection (D-71), the D-81 depth keys, and the contour's stepover
        // (D-87). Each operation reports those as filled from the built-in default, and its old depth
        // keys as not declared. Nothing else may be reported.
        let expected = |w: &str| {
            w.contains("cutDirection (built-in) filled")
                || w.contains("stepover (built-in) filled")
                || w.contains("roughing (built-in) filled")
                || ["depthTopFrom", "depthTopOffset", "depthBottomOffset", "zBottomOffset", "radialStockToLeave", "axialStockToLeave"]
                    .iter()
                    .any(|k| w.contains(&format!("{k} (built-in) filled")))
                || ["depthTop", "depthBottom", "zBottom", "stockToLeave"]
                    .iter()
                    .any(|k| w.contains(&format!("parameter '{k}' is not declared; kept")))
        };
        assert!(lp.warnings.iter().all(|w| expected(w)), "{:?}", lp.warnings);
    }

    #[test]
    fn snapshot_copies_only_used_tools_in_first_use_order() {
        let mut p = f1().project;
        p.tools.clear();
        p.snapshot_tools(&library()).unwrap();
        let ids: Vec<&str> = p.tools.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["t1-6mm-flat", "t2-3p3-drill"]);
    }

    #[test]
    fn snapshot_fails_for_a_tool_missing_from_the_library() {
        let mut p = f1().project;
        let empty = ToolLibrary { schema_version: 1, units: "mm".into(), tools: vec![], extra: Map::new() };
        assert!(p.snapshot_tools(&empty).unwrap_err().contains("not in the library"));
    }

    #[test]
    fn snapshot_machine_records_the_profile_id() {
        let lp = f1();
        let mut p = lp.project.clone();
        p.snapshot_machine("other-machine", &lp.profile);
        assert_eq!(p.machine.profile_id, "other-machine");
        assert_eq!(p.machine.snapshot, lp.profile);
    }

    #[test]
    fn unknown_keys_survive_a_round_trip_at_every_level() {
        let mut v = f1_json();
        v["futureProjectKey"] = Value::from(1);
        v["operations"][0]["futureOpKey"] = Value::from("x");
        v["operations"][0]["strategy"]["futureStrategyKey"] = Value::from(true);
        v["operations"][0]["strategy"]["parameters"]["futureParam"] = Value::from(2.5);
        v["operations"][0]["strategy"]["parameters"]["heights"]["futureHeight"] = Value::from(3);
        v["setups"][0]["futureSetupKey"] = Value::from("s");
        let p: Project = serde_json::from_value(v).unwrap();
        let out = serde_json::to_value(&p).unwrap();
        assert_eq!(out["futureProjectKey"], 1);
        assert_eq!(out["operations"][0]["futureOpKey"], "x");
        assert_eq!(out["operations"][0]["strategy"]["futureStrategyKey"], true);
        assert_eq!(out["operations"][0]["strategy"]["parameters"]["futureParam"], 2.5);
        assert_eq!(out["operations"][0]["strategy"]["parameters"]["heights"]["futureHeight"], 3);
        assert_eq!(out["setups"][0]["futureSetupKey"], "s");
    }

    #[test]
    fn unknown_parameter_is_kept_and_warned() {
        let mut v = f1_json();
        v["operations"][0]["strategy"]["parameters"]["futureParam"] = Value::from(1);
        let lp = load_project(&write_variant("unknown-param", &v)).unwrap();
        assert!(lp.warnings.iter().any(|w| w.contains("futureParam")), "{:?}", lp.warnings);
    }

    #[test]
    fn newer_schema_versions_are_refused() {
        let mut v = f1_json();
        v["operations"][0]["strategy"]["schemaVersion"] = Value::from(2);
        let err = load_project(&write_variant("newer-strategy", &v)).unwrap_err();
        assert!(err.contains("newer than this build"), "{err}");

        let mut v = f1_json();
        v["schemaVersion"] = Value::from(2);
        let err = load_project(&write_variant("newer-project", &v)).unwrap_err();
        assert!(err.contains("newer than this build"), "{err}");
    }

    #[test]
    fn a_preset_id_is_written_only_when_one_is_chosen_and_the_built_in_values_come_from_the_rule() {
        let lp = f1();
        let mut op = lp.project.operations[0].clone();
        assert!(serde_json::to_value(&op).unwrap().get("presetId").is_none(), "no preset, no key");
        op.preset_id = Some("alu".into());
        assert_eq!(serde_json::to_value(&op).unwrap()["presetId"], "alu");
        let tool = lp.project.tools.iter().find(|t| t.id == op.tool_id).unwrap();
        let built_in = lp.project.preset_values(tool, None);
        assert_eq!((built_in.spindle_rpm, built_in.feed_xy, built_in.feed_z), (10610.0, 1061.0, 354.0));
    }

    #[test]
    fn save_then_load_gives_the_same_project_and_step_bytes() {
        let lp = f1();
        let path = fresh_dir("save-roundtrip").join("saved.tpc");
        save_project(&path, &lp.project, &lp.step).unwrap();
        let again = load_project(&path).unwrap();
        assert_eq!(again.project, lp.project);
        assert_eq!(again.step, lp.step);
    }

    #[test]
    fn save_keeps_entries_in_the_container_that_it_does_not_write() {
        let path = fresh_dir("keep-entries").join("saved.tpc");
        let mut a = read_archive(&f1_path()).unwrap();
        a.other.insert("notes/readme.txt".into(), b"written by a later build".to_vec());
        write_archive(&path, &a).unwrap();
        let lp = load_project(&path).unwrap();
        save_project(&path, &lp.project, &lp.step).unwrap();
        let kept = read_archive(&path).unwrap();
        assert_eq!(kept.other["notes/readme.txt"], b"written by a later build");
    }

    #[test]
    fn save_refuses_to_overwrite_a_file_it_cannot_read() {
        let path = fresh_dir("refuse-overwrite").join("saved.tpc");
        std::fs::write(&path, b"not a container").unwrap();
        let lp = f1();
        assert!(save_project(&path, &lp.project, &lp.step).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"not a container");
    }

    #[test]
    fn load_rejects_a_step_entry_that_is_not_a_solid() {
        let path = fresh_dir("bad-step").join("bad.tpc");
        let mut a = read_archive(&f1_path()).unwrap();
        a.step = b"not a STEP file".to_vec();
        write_archive(&path, &a).unwrap();
        let err = load_project(&path).unwrap_err();
        assert!(err.contains("model/part.step"), "{err}");
    }

    #[test]
    fn load_rejects_a_project_json_that_is_not_json() {
        let path = fresh_dir("bad-json").join("bad.tpc");
        let mut a = read_archive(&f1_path()).unwrap();
        a.project_json = b"{ not json".to_vec();
        write_archive(&path, &a).unwrap();
        let err = load_project(&path).unwrap_err();
        assert!(err.contains("project.json"), "{err}");
    }

    #[test]
    fn new_operation_resolves_every_value_from_the_layers() {
        let p = f1().project;
        let preset = crate::strategy::Params::from_iter([("stepover".to_string(), Value::from(1.5))]);
        let geometry = Geometry { outline: None, islands: vec![], points: vec![], bottom: None, pick: None, island_tops: Vec::new(), outline_open: false, face_name: None, extra: Map::new() };
        let explicit = crate::strategy::Params::from_iter([
            ("depthBottomOffset".to_string(), Value::from(0.0)),
            ("stepdown".to_string(), Value::from(2.0)),
            ("feedXY".to_string(), Value::from(1200.0)),
            ("feedZ".to_string(), Value::from(400.0)),
            ("spindleRpm".to_string(), Value::from(12000.0)),
            ("coolant".to_string(), Value::from("flood")),
            ("heights".to_string(), serde_json::json!({ "clearance": 25.0, "feed": 5.0 })),
        ]);
        let op = p
            .new_operation("OP09", "Pocket 9", "S1", "t1-6mm-flat", geometry, "pocket.contour_parallel", explicit, Some(&preset))
            .unwrap();
        let params = &op.strategy.parameters;
        assert_eq!(params["stepover"], 1.5, "preset fills stepover");
        assert_eq!(params["depthTopFrom"], "stockTop", "the stock top is the built-in start");
        assert_eq!(params["depthTopOffset"], 0.0, "the built-in top offset is zero");
        assert_eq!(params["radialStockToLeave"], 0.0, "built-in fills radialStockToLeave");
        assert_eq!(params["axialStockToLeave"], 0.0, "built-in fills axialStockToLeave");
        assert_eq!(params["heights"]["retract"], 5.0, "stock top + 5 fills retract");
        assert_eq!(op.strategy.schema_version, 1);
    }

    #[test]
    fn operation_fields_resolve_defaults_bounds_and_visibility() {
        let p = f1().project;
        let op = &p.operations[0];
        let fields = p.operation_fields(op).unwrap();
        assert_eq!(fields.len(), crate::strategy::strategy(&op.strategy.id).unwrap().decls().count());
        let stepover = fields.iter().find(|f| f.decl.key == "stepover").unwrap();
        assert_eq!(stepover.default, Some(Value::from(2.4)), "0.4 x the 6 mm tool, rounded");
        assert_eq!(stepover.min, Some((0.0, true)), "stepover must be above zero");
        let peck = p.operation_fields(&p.operations[3]).unwrap();
        let peck = peck.iter().find(|f| f.decl.key == "peck").unwrap();
        assert!(peck.visible, "peck shows for the G83 drill cycle (OP04)");
        let cycle_g81 = p.operations[2].clone();
        let peck = p.operation_fields(&cycle_g81).unwrap();
        assert!(!peck.iter().find(|f| f.decl.key == "peck").unwrap().visible, "peck is hidden for G81 (OP03)");
    }

    #[test]
    fn every_field_of_every_operation_has_a_built_in_value() {
        let p = f1().project;
        for op in &p.operations {
            for f in p.operation_fields(op).unwrap() {
                assert!(f.default.is_some(), "{} {} has no built-in value", op.id, f.decl.key);
            }
        }
    }

    #[test]
    fn spindle_and_feed_are_linked_built_in_values() {
        let p = f1().project;
        let mill = p.operation_fields(&p.operations[0]).unwrap();
        let value = |fields: &[FieldInfo], key: &str| fields.iter().find(|f| f.decl.key == key).unwrap().default.clone();
        // 6 mm, 2 flutes: 200 m/min gives 10610 rpm; 0.05 mm per tooth gives 1061 mm/min; Z is a third.
        assert_eq!(value(&mill, "spindleRpm"), Some(Value::from(10610.0)));
        assert_eq!(value(&mill, "feedXY"), Some(Value::from(1061.0)));
        assert_eq!(value(&mill, "feedZ"), Some(Value::from(354.0)));
        // A drill uses its own surface speed: 3.3 mm at 30 m/min.
        let drill = p.operation_fields(&p.operations[2]).unwrap();
        assert_eq!(value(&drill, "spindleRpm"), Some(Value::from(2894.0)));
        assert_eq!(value(&drill, "feedXY"), Some(Value::from(289.0)));
    }

    #[test]
    fn the_machine_profile_overrides_clearance_and_caps_speed_and_feed() {
        let mut p = f1().project;
        let stock_top = p.setups[0].stock_box.max[2];
        p.machine.snapshot.clearance_z = Some(30.0);
        p.machine.snapshot.max_spindle_rpm = Some(8000.0);
        p.machine.snapshot.max_feed_mm_min = Some(600.0);
        let fields = p.operation_fields(&p.operations[0]).unwrap();
        let value = |key: &str| fields.iter().find(|f| f.decl.key == key).unwrap().default.clone();
        assert_eq!(value("heights.clearance"), Some(Value::from(30.0)), "profile clearance overrides");
        assert_eq!(value("spindleRpm"), Some(Value::from(8000.0)), "profile caps the spindle");
        assert_eq!(value("feedXY"), Some(Value::from(600.0)), "profile caps the feed");
        assert_eq!(value("feedZ"), Some(Value::from(200.0)), "Z is a third of the capped feed");

        p.machine.snapshot.clearance_z = None;
        let fields = p.operation_fields(&p.operations[0]).unwrap();
        let clearance = fields.iter().find(|f| f.decl.key == "heights.clearance").unwrap();
        assert_eq!(clearance.default, Some(Value::from(stock_top + 25.0)), "without a profile: stock top + 25");
    }

    #[test]
    fn a_higher_explicit_spindle_speed_than_the_machine_allows_is_refused_and_shown_in_the_card() {
        let mut p = f1().project;
        p.machine.snapshot.max_spindle_rpm = Some(8000.0);
        let op = p.operations[0].clone();
        let tool = p.tools.iter().find(|t| t.id == op.tool_id).unwrap().clone();
        let setup = p.setups[0].clone();
        let profile = p.machine.snapshot.clone();
        let with_speed = |rpm: f64| {
            let mut o = op.clone();
            o.strategy.parameters.insert("spindleRpm".into(), Value::from(rpm));
            o
        };
        let err = settings_for(&with_speed(9000.0), &setup, &tool, &profile, None).unwrap_err();
        assert!(err.contains("above the machine's maximum 8000"), "{err}");
        settings_for(&with_speed(8000.0), &setup, &tool, &profile, None).expect("equal to the maximum is allowed");
        // The card's maximum for the speed is the profile's (the limit text and the red value use it).
        let fields = p.operation_fields(&op).unwrap();
        let spindle = fields.iter().find(|f| f.decl.key == "spindleRpm").unwrap();
        assert_eq!(spindle.max, Some((8000.0, false)));
        // A stored speed above a limit that was lowered later still loads: the check runs when planning
        // or editing, not on load.
        p.machine.snapshot.max_spindle_rpm = Some(5000.0);
        let stored = with_speed(9000.0);
        assert!(settings_for(&stored, &setup, &tool, &p.machine.snapshot, None).is_err());
        assert_eq!(p.operation_fields(&stored).unwrap().iter().find(|f| f.decl.key == "spindleRpm").unwrap().value, Some(Value::from(9000.0)));
    }

    #[test]
    fn new_operation_rejects_a_bad_explicit_value() {
        let p = f1().project;
        let geometry = Geometry { outline: None, islands: vec![], points: vec![], bottom: None, pick: None, island_tops: Vec::new(), outline_open: false, face_name: None, extra: Map::new() };
        let explicit = crate::strategy::Params::from_iter([
            ("depthBottomOffset".to_string(), Value::from(0.0)),
            ("stepdown".to_string(), Value::from(2.0)),
            ("feedXY".to_string(), Value::from("fast")),
            ("feedZ".to_string(), Value::from(400.0)),
            ("spindleRpm".to_string(), Value::from(12000.0)),
            ("coolant".to_string(), Value::from("flood")),
            ("heights".to_string(), serde_json::json!({ "clearance": 25.0, "feed": 5.0 })),
        ]);
        let err = p
            .new_operation("OP09", "x", "S1", "t1-6mm-flat", geometry, "pocket.contour_parallel", explicit, None)
            .unwrap_err();
        assert!(err.contains("feedXY"), "{err}");
    }

    #[test]
    fn strategy_not_allowed_by_profile_is_refused() {
        let p = f1().project;
        let mut profile = p.machine.snapshot.clone();
        profile.allowed_strategies = vec!["contour".into()];
        let err = settings_for(&p.operations[0], &p.setups[0], &library().tools[0], &profile, None).unwrap_err();
        assert!(err.contains("not allowed"), "{err}");
    }

    #[test]
    fn a_geometry_without_pick_keys_reads_as_before_and_round_trips_the_new_ones() {
        // Existing files have no `pick` and no `islandTops`: they read as None and empty.
        let old: Geometry = serde_json::from_str(r#"{"outline":null,"islands":[],"points":[]}"#).unwrap();
        assert_eq!(old.pick, None);
        assert!(old.island_tops.is_empty());
        let json = serde_json::to_value(&old).unwrap();
        assert!(json.get("pick").is_none() && json.get("islandTops").is_none(), "{json}");
        // A floor pick with a boss top round-trips under the camelCase keys (D-88).
        let new: Geometry = serde_json::from_str(r#"{"pick":"floor","islandTops":[2.0]}"#).unwrap();
        assert_eq!(new.pick, Some(PickKind::Floor));
        assert_eq!(new.island_tops, vec![2.0]);
        let back = serde_json::to_value(&new).unwrap();
        assert_eq!(back["pick"], "floor");
        assert_eq!(back["islandTops"][0], 2.0);
    }
}
