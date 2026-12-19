//! Planner: validated project -> program event stream (spec 5.2, 6, 7.1).
//!
//! Rules that shape the output, checked against the F1 golden program:
//! * Program starts at clearance Z. Each tool group starts with a Z move to
//!   clearance if needed, then the tool change, the spindle, and coolant. M6
//!   stops the spindle and coolant, so no M9 is emitted before it (D-17).
//! * Each pocket or contour loop: rapid to its start at retract height, plunge
//!   at feed Z, cut at feed XY. The loop end stays at cut depth. The next rapid
//!   lifts it. The last loop goes to clearance when the next operation changes
//!   tool or the program ends.
//! * Lifting before an XY rapid depends on `g0_interpolation`. With `per_axis`
//!   the emitter raises to clearance first (spec 7.1). With `linear` the planner
//!   emits the Z lift to retract first, so a diagonal G0 never runs low.
//! * Drill: rapid XY at clearance, cycle, G80, rapid to clearance.
//!
//! The planner reads typed settings (`strategy::OpSettings`) built from each
//! operation's validated parameters (spec 4.4). It never reads raw JSON.

use crate::ir::*;
use crate::project::{settings_for, wcs_number, Geometry, Operation, Project, Setup};
use crate::profile::G0Interpolation;
use crate::strategy::{Coolant, CutDirection, Kind, OpSettings};
use crate::tool::{Tool, ToolKind, ToolLibrary};
use tpc_geom::offset::{
    closed_pline, loop_segments, offset_outward, orient_for_cut, pocket_levels_sided, Material, Pline, Seg2,
};

const MAX_POCKET_LEVELS: usize = 1000;
const TOL: f64 = 1e-9;

/// Plan a whole project. `tools` is validated (duplicates, numbers, units) inside.
/// Plan the program. `model_top` is the model's top Z, or `None` when no model is loaded (D-81).
pub fn plan(project: &Project, tools: &ToolLibrary, model_top: Option<f64>) -> Result<Vec<Event>, String> {
    if project.schema_version != 1 {
        return Err(format!("project schemaVersion {} is not supported", project.schema_version));
    }
    if project.units != "mm" {
        return Err(format!("project units '{}' must be mm", project.units));
    }
    let tools = tools.validated_mm()?;
    if project.operations.is_empty() {
        return Err("project has no operations".into());
    }
    // Spec 4.6: an invalid operation produces no toolpath and no G-code. The whole program is
    // refused rather than planned without it, so a missing operation cannot go unnoticed.
    let invalid: Vec<&str> = project
        .operations
        .iter()
        .filter(|o| o.model_check.as_ref().is_some_and(|c| c.is_invalid()))
        .map(|o| o.id.as_str())
        .collect();
    if !invalid.is_empty() {
        return Err(format!(
            "operations {} are invalid against the model: fix or re-pick them before planning (spec 4.6)",
            invalid.join(", ")
        ));
    }

    for (i, s) in project.setups.iter().enumerate() {
        if project.setups[..i].iter().any(|o| o.id == s.id) {
            return Err(format!("duplicate setup id '{}'", s.id));
        }
        check_wcs(s.id.as_str(), &s.wcs)?;
        let z = s.wcs.z;
        if (z[0].abs() > 1e-6) || (z[1].abs() > 1e-6) || ((z[2] - 1.0).abs() > 1e-6) {
            return Err(format!(
                "setup '{}' is rotated; 3+1 (S3) is not in M1",
                s.id
            ));
        }
        // M1 supports a WCS that is only moved: X and Y keep the machine axes (spec 5.3, D-66).
        let same = |a: [f64; 3], b: [f64; 3]| (0..3).all(|k| (a[k] - b[k]).abs() <= 1e-6);
        if !same(s.wcs.x, [1.0, 0.0, 0.0]) || !same(s.wcs.y, [0.0, 1.0, 0.0]) {
            return Err(format!("setup '{}' turns its X or Y axis; M1 supports a moved WCS only", s.id));
        }
        // Setups may share a WCS slot (D-84): the program selects the slot, and the operator sets its offset.
        wcs_number(&s.wcs_slot).map_err(|e| format!("setup '{}': {e}", s.id))?;
        let (mn, mx) = (s.stock_box.min, s.stock_box.max);
        if !(mx[0] > mn[0] && mx[1] > mn[1] && mx[2] > mn[2]) {
            return Err(format!("setup '{}' stock box has zero or negative extent", s.id));
        }
    }

    // Resolve every operation first: its setup, its tool, and its validated settings.
    let profile = &project.machine.snapshot;
    let mut planned: Vec<(&Operation, &Setup, &Tool, OpSettings)> = Vec::with_capacity(project.operations.len());
    for op in &project.operations {
        let setup = project
            .setups
            .iter()
            .find(|s| s.id == op.setup_id)
            .ok_or_else(|| format!("operation '{}' references unknown setupId '{}'", op.id, op.setup_id))?;
        let tool = tools
            .by_id(&op.tool_id)
            .ok_or_else(|| format!("operation '{}' references unknown toolId '{}'", op.id, op.tool_id))?;
        let s = settings_for(op, setup, tool, profile, model_top)?;
        check_op_tool(op, &s, tool)?;
        planned.push((op, setup, tool, s));
    }

    let clearance = planned[0].3.clearance;
    if planned.iter().any(|(_, _, _, s)| (s.clearance - clearance).abs() > TOL) {
        return Err("all operations must share one clearance Z in M1".into());
    }

    let mut p = Planner::new(clearance, profile.g0_interpolation == G0Interpolation::PerAxis);
    // The first setup's WCS is selected in the program start, before its first Z move, so that
    // move is in a known frame. Clearance is a machine height, so the model height is shifted by
    // the origin.
    let first = planned[0].1;
    let work_offset = p.set_setup(first)?;
    p.ev.push(Event::ProgramStart {
        clearance_z: clearance - first.wcs.origin[2],
        work_offset,
        origin: first.wcs.origin,
    });

    for (i, (op, setup, tool, s)) in planned.iter().enumerate() {
        let top = setup.stock_box.max[2];
        let retract = s.retract;
        let op_clearance = s.clearance;
        if retract < top - TOL {
            return Err(format!(
                "operation '{}': retract Z {retract} is below stock top {top} (D-3)",
                op.id
            ));
        }
        if op_clearance < retract - TOL {
            return Err(format!("operation '{}': clearance Z is below retract Z", op.id));
        }
        let next_same_tool = planned.get(i + 1).is_some_and(|n| n.0.tool_id == op.tool_id);
        let coolant_on = s.coolant == Coolant::Flood;

        // Setup change (spec 5.3): retract in the old frame, then select the new WCS. The
        // operation's first move follows in the new frame.
        if p.setup.as_deref() != Some(setup.id.as_str()) {
            let old = p.setup.clone().unwrap_or_default();
            if p.pos[2] != clearance {
                p.rapid(&old, &op.id, [UNDEFINED, UNDEFINED, clearance])?;
            }
            p.select_setup(setup)?;
        }

        // Tool group start: clearance, tool change, spindle, coolant on.
        // M6 stops the spindle and coolant (GandMcodes 6), so no M9 is emitted
        // before it (D-17). Coolant is re-issued below.
        if p.tool.as_deref() != Some(tool.id.as_str()) {
            if p.pos[2] != clearance {
                p.rapid(&setup.id, &op.id, [UNDEFINED, UNDEFINED, clearance])?;
            }
            p.coolant_on = false;
            p.ev.push(Event::ToolChange { number: tool.number });
            p.tool = Some(tool.id.clone());
            p.ev.push(Event::SpindleOn { rpm: s.spindle_rpm });
            p.rpm = Some(s.spindle_rpm);
        } else if p.rpm != Some(s.spindle_rpm) {
            p.ev.push(Event::SpindleOn { rpm: s.spindle_rpm });
            p.rpm = Some(s.spindle_rpm);
        }
        if coolant_on && !p.coolant_on {
            p.ev.push(Event::CoolantOn);
            p.coolant_on = true;
        } else if !coolant_on && p.coolant_on {
            p.ev.push(Event::CoolantOff);
            p.coolant_on = false;
        }

        match s.kind {
            Kind::Pocket | Kind::Contour => {
                if s.lead_in.as_deref().unwrap_or("none") != "none" {
                    return Err(format!("operation '{}': lead-in is not in M1", op.id));
                }
                let (loops, depths) = loops_for_op(op, s, tool)?;
                let n_loops = loops.len();
                for (di, &z) in depths.iter().enumerate() {
                    for (li, lp) in loops.iter().enumerate() {
                        let is_last = di + 1 == depths.len() && li + 1 == n_loops;
                        let (start, segs) = loop_segments(lp)?;
                        let s_xy = [start[0], start[1]];
                        p.rapid_to_retract(&setup.id, &op.id, s_xy, retract)?;
                        p.cut(&setup.id, &op.id, Motion::Linear, [s_xy[0], s_xy[1], z], s.feed_z)?;
                        for seg in segs {
                            match seg {
                                Seg2::Line { end } => {
                                    p.cut(&setup.id, &op.id, Motion::Linear, [end[0], end[1], z], s.feed_xy)?;
                                }
                                Seg2::Arc { end, center, cw } => {
                                    let radius = ((end[0] - center[0]).powi(2) + (end[1] - center[1]).powi(2)).sqrt();
                                    let motion = Motion::Arc {
                                        plane: Plane::Xy,
                                        cw,
                                        center: [center[0], center[1], z],
                                        radius,
                                    };
                                    p.cut(&setup.id, &op.id, motion, [end[0], end[1], z], s.feed_xy)?;
                                }
                            }
                        }
                        if is_last && !next_same_tool {
                            p.rapid(&setup.id, &op.id, [s_xy[0], s_xy[1], op_clearance])?;
                        }
                    }
                }
            }
            Kind::Drill => {
                if p.pos[2] != op_clearance {
                    p.rapid(&setup.id, &op.id, [UNDEFINED, UNDEFINED, op_clearance])?;
                }
                let z_bottom = s.z_bottom.ok_or_else(|| format!("drill operation '{}' needs its hole face picked", op.id))?;
                let name = s.cycle.as_deref().ok_or_else(|| format!("drill operation '{}' has no cycle", op.id))?;
                let kind = match name {
                    "G81" => CycleKind::G81,
                    "G83" => CycleKind::G83,
                    other => return Err(format!("cycle {other} is not supported in S1 (G81, G83)")),
                };
                let peck = if kind == CycleKind::G83 {
                    Some(s.peck.ok_or_else(|| format!("G83 in '{}' needs a peck depth", op.id))?)
                } else {
                    None
                };
                for pt in &op.geometry.points {
                    p.rapid(&setup.id, &op.id, [pt.x, pt.y, op_clearance])?;
                    let cycle = CannedCycle {
                        kind,
                        xy: [pt.x, pt.y],
                        r_plane: retract,
                        z_bottom,
                        peck,
                        feed: s.feed_z,
                    };
                    p.cut(&setup.id, &op.id, Motion::Cycle(cycle), [pt.x, pt.y, z_bottom], s.feed_z)?;
                    p.ev.push(Event::CycleOff);
                    p.rapid(&setup.id, &op.id, [pt.x, pt.y, op_clearance])?;
                }
            }
        }
    }

    // Program end: coolant off, spindle off, end.
    if p.coolant_on {
        p.ev.push(Event::CoolantOff);
    }
    p.ev.push(Event::SpindleOff);
    p.ev.push(Event::ProgramEnd);
    Ok(p.ev)
}

fn check_op_tool(op: &Operation, s: &OpSettings, tool: &Tool) -> Result<(), String> {
    let ok = match s.kind {
        Kind::Drill => tool.kind == ToolKind::Drill,
        Kind::Pocket | Kind::Contour => {
            matches!(tool.kind, ToolKind::FlatEndmill | ToolKind::BallEndmill)
        }
    };
    if ok {
        Ok(())
    } else {
        Err(format!("operation '{}' cannot use tool '{}' ({:?})", op.id, tool.id, tool.kind))
    }
}

/// Tool-centre loops for a pocket or contour, and the Z levels it cuts at.
fn loops_for_op(op: &Operation, s: &OpSettings, tool: &Tool) -> Result<(Vec<Pline>, Vec<f64>), String> {
    let g: &Geometry = &op.geometry;
    if let Some(face) = &g.face_name {
        return Err(format!(
            "operation '{}' references face '{face}': SolidCraft face selection is not in M1",
            op.id
        ));
    }
    let outline = g
        .outline
        .as_ref()
        .ok_or_else(|| format!("operation '{}' needs an outline", op.id))?;
    let outline = closed_pline(&to_verts(&outline.vertices))?;
    let tool_r = tool.diameter / 2.0;
    let radial = s.radial_stock_to_leave.ok_or_else(|| format!("operation '{}' needs radialStockToLeave", op.id))?;
    let axial = s.axial_stock_to_leave.ok_or_else(|| format!("operation '{}' needs axialStockToLeave", op.id))?;
    let offset_r = tool_r + radial;

    let uncut: Vec<(Pline, Material)> = match s.kind {
        Kind::Pocket => {
            let stepover = s.stepover.ok_or_else(|| format!("operation '{}' needs stepover", op.id))?;
            let mut islands = Vec::new();
            for isl in &g.islands {
                islands.push(closed_pline(&to_verts(&isl.vertices))?);
            }
            pocket_levels_sided(&outline, &islands, offset_r, stepover, MAX_POCKET_LEVELS)?
                .into_iter()
                .flatten()
                .collect()
        }
        // The contour's tool sits outside the part, so the uncut material is inside the loop.
        Kind::Contour => offset_outward(&outline, offset_r)?.into_iter().map(|p| (p, Material::Inside)).collect(),
        Kind::Drill => unreachable!("drill is planned separately"),
    };
    // Climb unless the operation says conventional (spec 5.2, D-71).
    let climb = s.cut_direction != Some(CutDirection::Conventional);
    let loops: Vec<Pline> = uncut
        .iter()
        .map(|(pl, material)| orient_for_cut(pl, *material, climb))
        .collect::<Result<_, _>>()?;

    let depth_top = s.depth_top.ok_or_else(|| format!("operation '{}' needs depthTop", op.id))?;
    let depth_bottom = s.depth_bottom.ok_or_else(|| format!("operation '{}' needs its floor face picked", op.id))?;
    let stepdown = s.stepdown.ok_or_else(|| format!("operation '{}' needs stepdown", op.id))?;
    // The axial allowance is left above the floor, so the last level stops that far above it.
    let depths = depth_levels(depth_top, depth_bottom + axial, stepdown)?;
    Ok((loops, depths))
}

fn to_verts(v: &[[f64; 3]]) -> Vec<(f64, f64, f64)> {
    v.iter().map(|p| (p[0], p[1], p[2])).collect()
}

/// Z levels from the top down to the bottom, each at most `stepdown` apart.
/// The bottom level is always included.
pub fn depth_levels(top: f64, bottom: f64, stepdown: f64) -> Result<Vec<f64>, String> {
    if stepdown.is_nan() || stepdown <= 0.0 {
        return Err("stepdown must be positive".into());
    }
    if bottom.is_nan() || top.is_nan() || bottom >= top {
        return Err("depthBottom must be below depthTop".into());
    }
    let mut out = Vec::new();
    let mut n = 1usize;
    loop {
        let z = top - n as f64 * stepdown;
        if z <= bottom + TOL {
            out.push(bottom);
            break;
        }
        out.push(z);
        n += 1;
    }
    Ok(out)
}

fn check_wcs(id: &str, w: &crate::project::Wcs) -> Result<(), String> {
    let (x, y, z) = (w.x, w.y, w.z);
    let norm = |v: [f64; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
    };
    let ok_norms = [x, y, z].iter().all(|v| (norm(*v) - 1.0).abs() < 1e-6);
    let ok_orth = (dot(x, y).abs() < 1e-6) && (dot(y, z).abs() < 1e-6) && (dot(x, z).abs() < 1e-6);
    let det = dot(x, cross(y, z));
    if !(ok_norms && ok_orth) {
        return Err(format!("setup '{id}': WCS is not a rotation (axes not orthonormal)"));
    }
    if (det - 1.0).abs() > 1e-6 {
        return Err(format!("setup '{id}': WCS is not a rotation (left-handed or reflected)"));
    }
    Ok(())
}

/// Planner state: tracked position (NaN where undefined), modal feed, tool and
/// spindle state, and the event list.
/// Model frame to a setup's WCS: a move by the origin (spec 5.3). An undefined
/// (NaN) axis stays undefined.
fn to_wcs(p: [f64; 3], origin: [f64; 3]) -> [f64; 3] {
    [p[0] - origin[0], p[1] - origin[1], p[2] - origin[2]]
}

/// The same shift for every position a motion carries: arc centre and canned-cycle heights.
fn motion_to_wcs(m: &Motion, origin: [f64; 3]) -> Motion {
    shift_motion(m, [-origin[0], -origin[1], -origin[2]])
}

/// Planner state: tracked position (NaN where undefined), modal feed, tool and
/// spindle state, the selected setup, and the event list. `pos` is in the model
/// frame; points leave the planner in their setup's WCS.
struct Planner {
    ev: Vec<Event>,
    pos: [f64; 3],
    tool: Option<String>,
    rpm: Option<f64>,
    coolant_on: bool,
    feed: f64,
    /// True when the profile uses `per_axis` G0. The emitter then lifts to
    /// clearance before any XY rapid.
    per_axis: bool,
    /// The setup whose WCS is selected, and its origin in the model frame.
    setup: Option<String>,
    origin: [f64; 3],
}

impl Planner {
    fn new(clearance: f64, per_axis: bool) -> Self {
        Planner {
            ev: Vec::new(),
            pos: [UNDEFINED, UNDEFINED, clearance],
            tool: None,
            rpm: None,
            coolant_on: false,
            feed: 0.0,
            per_axis,
            setup: None,
            origin: [0.0; 3],
        }
    }

    /// Make `setup` the current one. Returns its work offset number. Points after it are in its frame.
    fn set_setup(&mut self, setup: &Setup) -> Result<u32, String> {
        let number = wcs_number(&setup.wcs_slot).map_err(|e| format!("setup '{}': {e}", setup.id))?;
        self.setup = Some(setup.id.clone());
        self.origin = setup.wcs.origin;
        Ok(number)
    }

    /// Select the WCS of `setup` in the middle of the program (a setup change).
    fn select_setup(&mut self, setup: &Setup) -> Result<(), String> {
        let number = self.set_setup(setup)?;
        self.ev.push(Event::WorkOffset { number, origin: self.origin });
        Ok(())
    }

    fn rapid(&mut self, setup: &str, op: &str, pos: [f64; 3]) -> Result<(), String> {
        let feed = self.feed;
        self.point(setup, op, Motion::Rapid, pos, feed)
    }

    /// Rapid to a loop start at retract height. With `linear` G0 the Z lift
    /// comes first, at the current XY, so a diagonal move never runs low over
    /// the part. With `per_axis` the emitter does the lift, so no separate
    /// retract move is needed (it would only add an up-and-down pair).
    fn rapid_to_retract(&mut self, setup: &str, op: &str, xy: [f64; 2], retract: f64) -> Result<(), String> {
        if !self.per_axis && (self.pos[2] - retract).abs() > TOL {
            self.rapid(setup, op, [UNDEFINED, UNDEFINED, retract])?;
        }
        self.rapid(setup, op, [xy[0], xy[1], retract])
    }

    fn cut(&mut self, setup: &str, op: &str, motion: Motion, pos: [f64; 3], feed: f64) -> Result<(), String> {
        self.feed = feed;
        self.point(setup, op, motion, pos, feed)
    }

    fn point(&mut self, setup: &str, op: &str, motion: Motion, pos: [f64; 3], feed: f64) -> Result<(), String> {
        if pos.iter().any(|c| !c.is_nan() && !c.is_finite()) {
            return Err("non-finite coordinate in toolpath".into());
        }
        self.ev.push(Event::Point(ClPoint {
            setup: setup.to_string(),
            pos: to_wcs(pos, self.origin),
            a_deg: None,
            motion: motion_to_wcs(&motion, self.origin),
            feed: FeedMode::UnitsPerMin(feed),
            op: op.to_string(),
        }));
        match motion {
            Motion::Cycle(ref c) => {
                self.pos[0] = c.xy[0];
                self.pos[1] = c.xy[1];
            }
            _ => {
                for (dst, &v) in self.pos.iter_mut().zip(pos.iter()) {
                    if !v.is_nan() {
                        *dst = v;
                    }
                }
            }
        }
        Ok(())
    }
}

/// One operation whose clearance Z is not the program's (spec 4.4, D-78).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearanceWarning {
    pub op_id: String,
    pub name: String,
    pub clearance: f64,
    /// The clearance the operation's setup gives by default.
    pub setup_standard: f64,
}

/// The clearance Z check before Post (D-78). `program_clearance` is the highest standard clearance
/// of the setups that hold operations, the one height the program can use for every operation (M1).
/// `warnings` names each operation whose own clearance differs from it.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearanceCheck {
    pub program_clearance: f64,
    pub warnings: Vec<ClearanceWarning>,
}

pub fn clearance_check(project: &Project, model_top: Option<f64>) -> Result<ClearanceCheck, String> {
    let profile = &project.machine.snapshot;
    let mut rows = Vec::with_capacity(project.operations.len());
    for op in &project.operations {
        let setup = project
            .setups
            .iter()
            .find(|s| s.id == op.setup_id)
            .ok_or_else(|| format!("operation '{}' references unknown setupId '{}'", op.id, op.setup_id))?;
        let tool = project
            .tools
            .iter()
            .find(|t| t.id == op.tool_id)
            .ok_or_else(|| format!("operation '{}' references unknown toolId '{}'", op.id, op.tool_id))?;
        let settings = crate::project::settings_for(op, setup, tool, profile, model_top)?;
        rows.push((op, crate::strategy::standard_clearance(setup.stock_box.max[2], &crate::project::machine_of(profile)), settings.clearance));
    }
    if rows.is_empty() {
        return Err("project has no operations".into());
    }
    let program_clearance = rows.iter().map(|(_, std, _)| *std).fold(f64::NEG_INFINITY, f64::max);
    let warnings = rows
        .iter()
        .filter(|(_, _, clearance)| (clearance - program_clearance).abs() > TOL)
        .map(|(op, std, clearance)| ClearanceWarning {
            op_id: op.id.clone(),
            name: op.name.clone(),
            clearance: *clearance,
            setup_standard: *std,
        })
        .collect();
    Ok(ClearanceCheck { program_clearance, warnings })
}

/// A copy of the project in which every operation's clearance is `clearance`. Post plans this copy
/// when the user proceeds past the clearance warning. The project itself is not changed (D-78).
pub fn with_program_clearance(project: &Project, clearance: f64) -> Result<Project, String> {
    let mut copy = project.clone();
    for op in &mut copy.operations {
        crate::strategy::set_path(&mut op.strategy.parameters, "heights.clearance", serde_json::Value::from(clearance))?;
    }
    Ok(copy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{Loop, Wcs};
    use crate::tool::{Holder, Tool, ToolKind, ToolLibrary};
    use serde_json::{Map, Value};
    use std::path::Path;

    fn set_param(op: &mut Operation, key: &str, v: Value) {
        crate::strategy::set_path(&mut op.strategy.parameters, key, v).unwrap();
    }

    fn f1() -> (Project, ToolLibrary) {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/f1");
        let mut lp = crate::project::load_project(&dir.join("f1.tpc")).unwrap();
        crate::project::carry_legacy_depths(&mut lp.project);
        (lp.project, lp.tools)
    }

    #[test]
    fn depth_levels_clamp_to_bottom() {
        assert_eq!(depth_levels(0.0, -4.0, 2.0).unwrap(), vec![-2.0, -4.0]);
        assert_eq!(depth_levels(0.0, -5.0, 2.0).unwrap(), vec![-2.0, -4.0, -5.0]);
        assert!(depth_levels(0.0, 0.0, 2.0).is_err());
        assert!(depth_levels(0.0, -4.0, 0.0).is_err());
    }

    #[test]
    fn a_project_with_an_invalid_operation_is_not_planned() {
        let (mut p, t) = f1();
        p.operations[2].model_check = Some(crate::project::ModelCheck {
            valid: false,
            failed_checks: vec!["drill point 0 (-26, 0) is 5.000 mm from the nearest circle centre".into()],
            extra: Default::default(),
        });
        let err = plan(&p, &t, None).unwrap_err();
        assert!(err.contains("OP03"), "{err}");
        assert!(err.contains("invalid"), "{err}");
    }

    #[test]
    fn a_stored_check_with_valid_false_stops_planning_even_with_no_messages() {
        let (mut p, t) = f1();
        p.operations[0].model_check =
            Some(crate::project::ModelCheck { valid: false, failed_checks: Vec::new(), extra: Default::default() });
        assert!(plan(&p, &t, None).unwrap_err().contains("OP01"));
    }

    #[test]
    fn f1_plans_two_tool_changes() {
        let (p, t) = f1();
        let ev = plan(&p, &t, None).unwrap();
        let changes = ev.iter().filter(|e| matches!(e, Event::ToolChange { .. })).count();
        assert_eq!(changes, 2);
        assert_eq!(ev.last(), Some(&Event::ProgramEnd));
    }

    #[test]
    fn clearance_check_is_quiet_when_every_operation_is_at_the_program_clearance() {
        let (p, _) = f1();
        let c = clearance_check(&p, None).unwrap();
        assert_eq!(c.program_clearance, 25.0, "F1's stock top is 0, so the standard is 25 above it");
        assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    }

    #[test]
    fn an_operation_off_the_program_clearance_is_named_and_proceeding_plans_at_the_program_clearance() {
        let (mut p, t) = f1();
        set_param(&mut p.operations[1], "heights.clearance", Value::from(40.0));
        let c = clearance_check(&p, None).unwrap();
        assert_eq!(c.program_clearance, 25.0);
        assert_eq!(c.warnings.len(), 1, "{:?}", c.warnings);
        assert_eq!(c.warnings[0].op_id, p.operations[1].id);
        assert_eq!(c.warnings[0].clearance, 40.0);
        assert!(plan(&p, &t, None).unwrap_err().contains("must share one clearance"));
        let copy = with_program_clearance(&p, c.program_clearance).unwrap();
        assert!(plan(&copy, &t, None).is_ok(), "the copy plans");
        assert_eq!(p.operations[1].strategy.parameters["heights"]["clearance"], 40.0, "the project is unchanged");
    }

    #[test]
    fn duplicate_tool_number_is_rejected() {
        let (p, mut t) = f1();
        t.tools[1].number = 1;
        let err = plan(&p, &t, None).unwrap_err();
        assert!(err.contains("T number 1 is used by"), "{err}");
    }

    #[test]
    fn unknown_tool_is_rejected() {
        let (mut p, t) = f1();
        p.operations[0].tool_id = "nope".into();
        assert!(plan(&p, &t, None).unwrap_err().contains("unknown toolId"));
    }

    #[test]
    fn retract_below_stock_top_is_rejected() {
        let (mut p, t) = f1();
        set_param(&mut p.operations[0], "heights.retract", Value::from(-1.0));
        assert!(plan(&p, &t, None).unwrap_err().contains("heights.retract"));
    }

    /// F1 plus a second setup, moved to `origin` and selecting G55, with a copy of OP01 on it.
    fn two_setups(origin: [f64; 3]) -> (Project, ToolLibrary) {
        let (mut p, t) = f1();
        let mut s2 = p.setups[0].clone();
        s2.id = "S2".into();
        s2.name = "Two".into();
        s2.wcs_slot = "G55".into();
        s2.wcs.origin = origin;
        p.setups.push(s2);
        let mut op = p.operations[0].clone();
        op.id = "OP09".into();
        op.setup_id = "S2".into();
        p.operations.push(op);
        (p, t)
    }

    #[test]
    fn the_program_selects_the_first_setup_before_its_first_move() {
        let (p, t) = f1();
        let events = plan(&p, &t, None).expect("F1 plans");
        assert_eq!(events[0], Event::ProgramStart { clearance_z: 25.0, work_offset: 1, origin: [0.0; 3] });
        assert!(!events.iter().any(|e| matches!(e, Event::WorkOffset { .. })), "one setup, one selection");
    }

    #[test]
    fn a_second_setup_retracts_selects_its_work_offset_and_its_points_are_in_its_frame() {
        let (p, t) = two_setups([100.0, 50.0, 0.0]);
        let events = plan(&p, &t, None).expect("plans");
        let offsets: Vec<u32> = events
            .iter()
            .filter_map(|e| match e {
                Event::WorkOffset { number, .. } => Some(*number),
                _ => None,
            })
            .collect();
        assert_eq!(offsets, vec![2], "the first setup is selected in the program start");
        let at = events.iter().position(|e| *e == Event::WorkOffset { number: 2, origin: [100.0, 50.0, 0.0] }).expect("G55 selected");
        // The retract before the change is at clearance, in the old frame.
        let Event::Point(before) = &events[at - 1] else { panic!("expected the retract before the change") };
        assert_eq!(before.pos[2], 25.0);
        // OP09 is OP01 moved by the origin: its points are shifted by (100, 50) in its own frame.
        let first_xy = |op: &str, from: usize| -> [f64; 2] {
            events[from..]
                .iter()
                .find_map(|e| match e {
                    Event::Point(pt) if pt.op == op && !pt.pos[0].is_nan() => Some([pt.pos[0], pt.pos[1]]),
                    _ => None,
                })
                .expect("an XY point")
        };
        let op1 = first_xy("OP01", 0);
        let op9 = first_xy("OP09", at);
        assert!((op9[0] - (op1[0] - 100.0)).abs() < 1e-9, "{op1:?} {op9:?}");
        assert!((op9[1] - (op1[1] - 50.0)).abs() < 1e-9, "{op1:?} {op9:?}");
    }

    #[test]
    fn two_setups_may_share_a_work_offset_and_each_selects_it() {
        // D-84: the program selects the slot; the operator sets its offset to each setup's origin.
        let (mut p, t) = two_setups([100.0, 50.0, 0.0]);
        p.setups[1].wcs_slot = "G54".into();
        let events = plan(&p, &t, None).expect("a shared slot plans");
        let at = events.iter().position(|e| *e == Event::WorkOffset { number: 1, origin: [100.0, 50.0, 0.0] });
        assert!(at.is_some(), "the second setup selects G54 with its own origin");
    }

    #[test]
    fn a_work_offset_outside_g54_to_g59_is_refused() {
        let (mut p, t) = two_setups([100.0, 50.0, 0.0]);
        p.setups[1].wcs_slot = "G60".into();
        let err = plan(&p, &t, None).unwrap_err();
        assert!(err.contains("G60"), "{err}");
    }

    #[test]
    fn a_setup_whose_x_or_y_axis_is_turned_is_refused() {
        let (mut p, t) = two_setups([0.0; 3]);
        p.setups[1].wcs.x = [0.0, 1.0, 0.0];
        p.setups[1].wcs.y = [-1.0, 0.0, 0.0];
        let err = plan(&p, &t, None).unwrap_err();
        assert!(err.contains("turns its X or Y axis"), "{err}");
    }

    #[test]
    fn rotated_setup_is_rejected() {
        let (mut p, t) = f1();
        p.setups[0].wcs = Wcs { origin: [0.0; 3], x: [1.0, 0.0, 0.0], y: [0.0, 0.0, 1.0], z: [0.0, -1.0, 0.0], extra: Map::new() };
        assert!(plan(&p, &t, None).unwrap_err().contains("rotated"));
    }

    #[test]
    fn reflected_wcs_is_rejected() {
        let (mut p, t) = f1();
        p.setups[0].wcs.y = [0.0, -1.0, 0.0];
        assert!(plan(&p, &t, None).unwrap_err().contains("not a rotation"));
    }

    #[test]
    fn unsupported_cycle_is_rejected() {
        let (mut p, t) = f1();
        set_param(&mut p.operations[2], "cycle", Value::from("G84"));
        assert!(plan(&p, &t, None).unwrap_err().contains("G84"));
    }

    #[test]
    fn over_180_degree_bulge_is_rejected() {
        let (mut p, t) = f1();
        p.operations[0].geometry.outline = Some(Loop { vertices: vec![[15.0, -10.0, 2.0], [15.0, 10.0, 0.0]], extra: Map::new() });
        assert!(plan(&p, &t, None).unwrap_err().contains("bulge"));
    }

    #[test]
    fn tool_kind_must_fit_operation() {
        let (p, mut t) = f1();
        t.tools[0].kind = ToolKind::Drill;
        assert!(plan(&p, &t, None).unwrap_err().contains("cannot use tool"));
    }

    #[test]
    fn inch_library_converts_to_mm() {
        let lib = ToolLibrary {
            schema_version: 1,
            units: "in".into(),
            tools: vec![Tool {
                id: "a".into(),
                number: 1,
                name: "a".into(),
                kind: ToolKind::FlatEndmill,
                diameter: 0.25,
                flutes: 2,
                corner_radius: 0.0,
                flute_length: 0.0,
                shoulder_length: 0.0,
                overall_length: 0.0,
                shank_diameter: 0.0,
                holder: Holder { gauge_length: 0.0, segments: vec![], extra: Map::new() },
                presets: Vec::new(),
                extra: Map::new(),
            }],
            extra: Map::new(),
        };
        let mm = lib.validated_mm().unwrap();
        assert!((mm.tools[0].diameter - 6.35).abs() < 1e-9);
        assert_eq!(mm.units, "mm");
    }
    #[test]
    fn no_coolant_off_before_tool_change() {
        // M6 stops spindle and coolant, so no M9 is emitted before it (D-17).
        let (p, t) = f1();
        let ev = plan(&p, &t, None).unwrap();
        let coolant_offs = ev.iter().filter(|e| matches!(e, Event::CoolantOff)).count();
        assert_eq!(coolant_offs, 1, "only the program-end M9");
        for (i, e) in ev.iter().enumerate() {
            if matches!(e, Event::ToolChange { .. }) && i > 0 {
                assert!(!matches!(ev[i - 1], Event::CoolantOff), "M9 directly before the tool change");
            }
        }
    }

    #[test]
    fn linear_mode_lifts_before_any_xy_rapid() {
        // With linear G0 the planner lifts to retract first, so no rapid that
        // moves XY starts straight from a cut. A Z-only lift at the same XY is fine.
        let (mut p, t) = f1();
        p.machine.snapshot.g0_interpolation = crate::profile::G0Interpolation::Linear;
        let ev = plan(&p, &t, None).unwrap();
        let mut prev: Option<&ClPoint> = None;
        for e in &ev {
            if let Event::Point(pt) = e {
                if let Some(a) = prev {
                    let xy_moves = !pt.pos[0].is_nan()
                        && ((pt.pos[0] - a.pos[0]).abs() > TOL || (pt.pos[1] - a.pos[1]).abs() > TOL);
                    let xy_rapid = matches!(pt.motion, Motion::Rapid) && xy_moves;
                    let from_cut = matches!(a.motion, Motion::Linear | Motion::Arc { .. });
                    assert!(!(xy_rapid && from_cut), "XY rapid to {:?} starts from a cut at {:?}", pt.pos, a.pos);
                }
                prev = Some(pt);
            }
        }
    }

    #[test]
    fn depth_levels_refuses_nan_and_non_increasing_depths() {
        assert!(depth_levels(0.0, -4.0, f64::NAN).is_err(), "NaN stepdown");
        assert!(depth_levels(f64::NAN, -4.0, 2.0).is_err(), "NaN top");
        assert!(depth_levels(0.0, f64::NAN, 2.0).is_err(), "NaN bottom");
        assert!(depth_levels(0.0, -4.0, 0.0).is_err(), "zero stepdown");
        assert!(depth_levels(-4.0, 0.0, 2.0).is_err(), "bottom not below top");
    }
}
