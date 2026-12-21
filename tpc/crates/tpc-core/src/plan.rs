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
use crate::project::{settings_for, wcs_number, Geometry, Operation, PickKind, Project, Setup, StockBox};
use crate::profile::G0Interpolation;
use crate::strategy::{Coolant, CutDirection, Kind, OpSettings};
use crate::tool::{Tool, ToolLibrary};
use std::rc::Rc;
use tpc_geom::offset::{
    closed_pline, loop_segments, offset_inward, offset_outward, orient_for_cut, pocket_levels_sided, rotate_start,
    rough_levels, vertex_points, Footprint, Material, Pline, Seg2,
};

const MAX_POCKET_LEVELS: usize = 1000;
const TOL: f64 = 1e-9;
/// An island stands at a depth when its top is above that depth by more than this (spec 8.4, D-88).
const ISLAND_TOP_TOL: f64 = 0.01;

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
            Kind::Pocket if s.bore => {
                if s.lead_in.as_deref().unwrap_or("none") != "none" {
                    return Err(format!("operation '{}': lead-in is not in M1", op.id));
                }
                let b = bore_plan(op, s, tool)?;
                let climb = s.cut_direction != Some(CutDirection::Conventional);
                let ramp = s.ramp_angle.ok_or_else(|| format!("operation '{}' needs rampAngle", op.id))?;
                let n_levels = b.levels.len();
                for (bi, path) in b.paths.iter().enumerate() {
                    let start = [path.centre[0] + path.helix_r * path.angle.cos(), path.centre[1] + path.helix_r * path.angle.sin()];
                    let sign = if path.cw { -1.0 } else { 1.0 };
                    for (li, &(top, z)) in b.levels.iter().enumerate() {
                        p.lift_and_drop(&setup.id, &op.id, start, retract, s.feed_height, top)?;
                        // Below the first level the column over the helix start is already cleared air: rapid
                        // down to a millimetre above the level, then feed the rest.
                        if li > 0 && top + 1.0 < p.pos[2] - TOL {
                            p.rapid(&setup.id, &op.id, [UNDEFINED, UNDEFINED, top + 1.0])?;
                        }
                        if p.pos[2] > top + TOL {
                            p.cut(&setup.id, &op.id, Motion::Linear, [start[0], start[1], top], s.feed_z)?;
                        }
                        p.helix(&setup.id, &op.id, path.centre, path.helix_r, path.angle, top, z, ramp, climb, s.feed_xy)?;
                        for q in &path.spiral {
                            p.cut(&setup.id, &op.id, Motion::Linear, [q[0], q[1], z], s.feed_xy)?;
                        }
                        // The wall circle: two half turns from where the spiral ends.
                        for k in 1..=2 {
                            let a = path.end_angle + sign * std::f64::consts::PI * k as f64;
                            let end = [path.centre[0] + path.wall_r * a.cos(), path.centre[1] + path.wall_r * a.sin(), z];
                            let motion = Motion::Arc { plane: Plane::Xy, cw: path.cw, center: [path.centre[0], path.centre[1], z], radius: path.wall_r };
                            p.cut(&setup.id, &op.id, motion, end, s.feed_xy)?;
                        }
                        if bi + 1 == b.paths.len() && li + 1 == n_levels && !next_same_tool && p.pos[0].is_finite() {
                            let (x, y) = (p.pos[0], p.pos[1]);
                            p.rapid(&setup.id, &op.id, [x, y, op_clearance])?;
                        }
                    }
                }
            }
            Kind::Pocket if s.adaptive || s.trochoidal => {
                if s.lead_in.as_deref().unwrap_or("none") != "none" {
                    return Err(format!("operation '{}': lead-in is not in M1", op.id));
                }
                let levels = adaptive_levels(op, s, tool, &setup.stock_box)?;
                let climb = s.cut_direction != Some(CutDirection::Conventional);
                let ramp = s.ramp_angle.ok_or_else(|| format!("operation '{}' needs rampAngle", op.id))?;
                let n_levels = levels.len();
                for (li, lv) in levels.iter().enumerate() {
                    let sol = &lv.solved;
                    for ch in &sol.clear.chains {
                        match &ch.entry {
                            crate::adaptive::Entry::Helix { centre, radius, angle } => {
                                let start = [centre[0] + radius * angle.cos(), centre[1] + radius * angle.sin()];
                                p.lift_and_drop(&setup.id, &op.id, start, retract, s.feed_height, lv.top)?;
                                if p.pos[2] > lv.top + TOL {
                                    p.cut(&setup.id, &op.id, Motion::Linear, [start[0], start[1], lv.top], s.feed_z)?;
                                }
                                p.helix(&setup.id, &op.id, *centre, *radius, *angle, lv.top, lv.z, ramp, climb, s.feed_xy)?;
                            }
                            crate::adaptive::Entry::Plunge { at } => {
                                p.lift_and_drop(&setup.id, &op.id, *at, retract, s.feed_height, lv.z)?;
                                p.cut(&setup.id, &op.id, Motion::Linear, [at[0], at[1], lv.z], s.feed_z)?;
                            }
                        }
                        for pt in &ch.pts {
                            p.cut(&setup.id, &op.id, Motion::Linear, [pt[0], pt[1], lv.z], s.feed_xy)?;
                        }
                    }
                    // The wall and island loops, at the exact offset, finish the level.
                    for (lp, entry) in &sol.walls {
                        let (start, segs) = loop_segments(lp)?;
                        let first = entry.first().copied().unwrap_or(start);
                        p.lift_and_drop(&setup.id, &op.id, first, retract, s.feed_height, lv.z)?;
                        p.cut(&setup.id, &op.id, Motion::Linear, [first[0], first[1], lv.z], s.feed_z)?;
                        for pt in entry.iter().skip(1) {
                            p.cut(&setup.id, &op.id, Motion::Linear, [pt[0], pt[1], lv.z], s.feed_xy)?;
                        }
                        p.cut_segs(&setup.id, &op.id, &segs, lv.z, s.feed_xy)?;
                    }
                    if li + 1 == n_levels && !next_same_tool && p.pos[0].is_finite() {
                        let (x, y) = (p.pos[0], p.pos[1]);
                        p.rapid(&setup.id, &op.id, [x, y, op_clearance])?;
                    }
                }
            }
            Kind::Pocket | Kind::Contour => {
                if s.lead_in.as_deref().unwrap_or("none") != "none" {
                    return Err(format!("operation '{}': lead-in is not in M1", op.id));
                }
                let passes = loops_for_op(op, s, tool, &setup.stock_box)?;
                for (di, pass) in passes.iter().enumerate() {
                    let z = pass.z;
                    let n_loops = pass.loops.len();
                    for (li, lp) in pass.loops.iter().enumerate() {
                        let is_last = di + 1 == passes.len() && li + 1 == n_loops;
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
            Kind::Face => {
                if s.lead_in.as_deref().unwrap_or("none") != "none" {
                    return Err(format!("operation '{}': lead-in is not in M1", op.id));
                }
                let passes = face_passes(op, s, tool, &setup.stock_box)?;
                let zigzag = s.pattern.as_deref() == Some("zigzag");
                let tool_r = tool.diameter / 2.0;
                for (di, pass) in passes.iter().enumerate() {
                    let z = pass.z;
                    let n_lines = pass.lines.len();
                    let mut prev_end: Option<[f64; 2]> = None;
                    for (li, &(a, b)) in pass.lines.iter().enumerate() {
                        // A zig-zag turns in air at cut depth when the link stays clear of the stock;
                        // otherwise (a slanted pass near a corner) it lifts, like a one-way pass.
                        let linked = zigzag && prev_end.is_some_and(|e| link_is_clear(e, a, &setup.stock_box, tool_r));
                        if linked {
                            p.cut(&setup.id, &op.id, Motion::Linear, [a[0], a[1], z], s.feed_xy)?;
                        } else {
                            // Between passes the tool lifts to clearance height first, then crosses, then
                            // drops to the feed height: it never moves across at cut depth (D-94). The lift
                            // is its own move, so it shows as a lift whatever the machine's G0 mode.
                            if (p.pos[2] - op_clearance).abs() > TOL {
                                p.rapid(&setup.id, &op.id, [UNDEFINED, UNDEFINED, op_clearance])?;
                            }
                            p.rapid(&setup.id, &op.id, [a[0], a[1], op_clearance])?;
                            // The plunge is outside the stock, so it rapids down to the feed height
                            // before it starts the plunge feed.
                            if s.feed_height < op_clearance - TOL && s.feed_height > z + TOL {
                                p.rapid(&setup.id, &op.id, [UNDEFINED, UNDEFINED, s.feed_height])?;
                            }
                            p.cut(&setup.id, &op.id, Motion::Linear, [a[0], a[1], z], s.feed_z)?;
                        }
                        p.cut(&setup.id, &op.id, Motion::Linear, [b[0], b[1], z], s.feed_xy)?;
                        prev_end = Some(b);
                        if di + 1 == passes.len() && li + 1 == n_lines && !next_same_tool {
                            p.rapid(&setup.id, &op.id, [b[0], b[1], op_clearance])?;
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
    let ok = crate::strategy::tool_fits(s.kind, tool.kind);
    if ok {
        Ok(())
    } else {
        Err(format!("operation '{}' cannot use tool '{}' ({:?})", op.id, tool.id, tool.kind))
    }
}

/// A straight tool-centre move in XY: its start and its end.
type Line2 = ([f64; 2], [f64; 2]);

/// One depth pass of a face: the Z it cuts at and its tool-centre lines in cutting order (D-94).
struct FacePass {
    z: f64,
    lines: Vec<Line2>,
}

/// Tool-centre lines for a face, one pass per depth, from the top down (D-94). The region is the
/// setup's stock top. Every line runs from clear of the stock to clear of it, so every plunge and
/// turn is in air.
fn face_passes(op: &Operation, s: &OpSettings, tool: &Tool, stock: &StockBox) -> Result<Vec<FacePass>, String> {
    let need = |v: Option<f64>, what: &str| v.ok_or_else(|| format!("operation '{}' needs {what}", op.id));
    let depth_top = need(s.depth_top, "depthTop")?;
    let depth_bottom = need(s.depth_bottom, "a face depth")?;
    let stepdown = need(s.stepdown, "stepdown")?;
    let stepover = need(s.stepover, "stepover")?;
    let margin = need(s.edge_margin, "edgeMargin")?;
    let axial = need(s.axial_stock_to_leave, "axialStockToLeave")?;
    let levels = depth_levels(depth_top, depth_bottom + axial, stepdown)
        .map_err(|e| format!("operation '{}': nothing to face: {e}", op.id))?;
    let (w, h) = (stock.max[0] - stock.min[0], stock.max[1] - stock.min[1]);
    let angle = match s.direction.as_deref() {
        Some("longSide") | None => if w >= h { 0.0 } else { 90.0 },
        Some("shortSide") => if w >= h { 90.0 } else { 0.0 },
        Some("angle") => need(s.angle, "angle")?,
        Some(other) => return Err(format!("operation '{}': direction '{other}' is not longSide, shortSide or angle", op.id)),
    };
    let climb = s.cut_direction != Some(CutDirection::Conventional);
    let zigzag = s.pattern.as_deref() == Some("zigzag");
    let lines = face_lines(stock, tool.diameter / 2.0, stepover, margin, angle, zigzag, climb)?;
    Ok(levels.into_iter().map(|z| FacePass { z, lines: lines.clone() }).collect())
}

/// The face's tool-centre lines in cutting order (D-94). They run along `angle_deg` from +X and step
/// across it by `stepover`, adjusted so the passes are evenly spaced and the last is not a strip. The
/// first line sits so the tool engages one stepover of material, not its full width. Each line is cut
/// to the stock grown by one tool radius plus `margin`, so the tool is clear of the stock at both ends.
/// One way cuts every line the same way, and zig-zag alternates. The lines step toward the tool's left
/// side, so a line cut along +u has the uncut material on its left, which is climb (spec 5.2, D-71).
pub(crate) fn face_lines(
    stock: &StockBox,
    tool_r: f64,
    stepover: f64,
    margin: f64,
    angle_deg: f64,
    zigzag: bool,
    climb: bool,
) -> Result<Vec<Line2>, String> {
    if stepover.is_nan() || tool_r.is_nan() || stepover <= 0.0 || tool_r <= 0.0 || margin < 0.0 {
        return Err("a face needs a stepover and a tool radius above 0 and a margin of 0 or more".into());
    }
    let a = angle_deg.to_radians();
    let (u, n) = ([a.cos(), a.sin()], [-a.sin(), a.cos()]);
    let corners = [
        [stock.min[0], stock.min[1]],
        [stock.max[0], stock.min[1]],
        [stock.max[0], stock.max[1]],
        [stock.min[0], stock.max[1]],
    ];
    let across: Vec<f64> = corners.iter().map(|c| c[0] * n[0] + c[1] * n[1]).collect();
    let n_min = across.iter().copied().fold(f64::INFINITY, f64::min);
    let n_max = across.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let width = n_max - n_min;
    let count = ((width / stepover - 1e-9).ceil() as usize).max(1);
    if count > MAX_POCKET_LEVELS {
        return Err(format!("a face of {count} passes is more than the {MAX_POCKET_LEVELS} allowed; raise the stepover"));
    }
    let step = width / count as f64;
    let g = tool_r + margin;
    let (lo, hi) = ([stock.min[0] - g, stock.min[1] - g], [stock.max[0] + g, stock.max[1] + g]);
    let mut out = Vec::with_capacity(count);
    for k in 0..count {
        let c = n_min + step - tool_r + k as f64 * step;
        let p0 = [c * n[0], c * n[1]];
        // The line p0 + t u inside the grown box (Liang-Barsky).
        let (mut t0, mut t1) = (f64::NEG_INFINITY, f64::INFINITY);
        let mut hit = true;
        for ax in 0..2 {
            if u[ax].abs() < 1e-12 {
                hit &= p0[ax] >= lo[ax] && p0[ax] <= hi[ax];
            } else {
                let (ta, tb) = ((lo[ax] - p0[ax]) / u[ax], (hi[ax] - p0[ax]) / u[ax]);
                t0 = t0.max(ta.min(tb));
                t1 = t1.min(ta.max(tb));
            }
        }
        if !hit || t1 - t0 < 1e-9 {
            // The line is farther than the tool reaches: no stock is lost by dropping it.
            continue;
        }
        let (s0, s1) = ([p0[0] + t0 * u[0], p0[1] + t0 * u[1]], [p0[0] + t1 * u[0], p0[1] + t1 * u[1]]);
        // Along +u has the material on the left (climb). Conventional runs the other way. Zig-zag
        // alternates, starting with the requested direction.
        let forward = if zigzag { if k % 2 == 0 { climb } else { !climb } } else { climb };
        out.push(if forward { (s0, s1) } else { (s1, s0) });
    }
    if out.is_empty() {
        return Err("the face's passes miss the stock".into());
    }
    Ok(out)
}

/// Whether a straight move from `a` to `b` at cut depth keeps the tool clear of the stock (D-94).
fn link_is_clear(a: [f64; 2], b: [f64; 2], stock: &StockBox, tool_r: f64) -> bool {
    let dist = |q: [f64; 2]| {
        let dx = (stock.min[0] - q[0]).max(q[0] - stock.max[0]).max(0.0);
        let dy = (stock.min[1] - q[1]).max(q[1] - stock.max[1]).max(0.0);
        (dx * dx + dy * dy).sqrt()
    };
    (0..=64).all(|i| {
        let t = i as f64 / 64.0;
        dist([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]) >= tool_r - 1e-6
    })
}

/// One depth pass of a pocket or contour: the Z it cuts at, and the tool-centre loops it cuts there.
/// Islands can differ from one pass to the next (D-88), so the loops are per pass.
struct Pass {
    z: f64,
    loops: Vec<Pline>,
}

/// Tool-centre loops for a pocket or contour, one pass per depth, from the top down.
fn loops_for_op(
    op: &Operation,
    s: &OpSettings,
    tool: &Tool,
    stock: &StockBox,
) -> Result<Vec<Pass>, String> {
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

    let depth_top = s.depth_top.ok_or_else(|| format!("operation '{}' needs depthTop", op.id))?;
    let depth_bottom = s.depth_bottom.ok_or_else(|| format!("operation '{}' needs its floor face picked", op.id))?;
    let stepdown = s.stepdown.ok_or_else(|| format!("operation '{}' needs stepdown", op.id))?;
    // The axial allowance is left above the floor, so the last level stops that far above it.
    let depths = depth_levels(depth_top, depth_bottom + axial, stepdown)?;
    // Climb unless the operation says conventional (spec 5.2, D-71).
    let climb = s.cut_direction != Some(CutDirection::Conventional);

    // A floor clear: a pocket, or a contour picked on a floor face (D-88). Each depth gets the
    // pocket's levels, with each island kept only at the depths below its top.
    let clear_floor = match s.kind {
        Kind::Pocket => true,
        Kind::Contour => g.pick == Some(PickKind::Floor),
        Kind::Drill | Kind::Face => unreachable!("drill and face are planned separately"),
    };
    let mut cut_at: Vec<(f64, Vec<(Pline, Material)>)> = Vec::new();
    if clear_floor {
        let stepover = s.stepover.ok_or_else(|| format!("operation '{}' needs stepover", op.id))?;
        // An island with no stored top is full height: it stands at every depth (spec 8.4, D-88).
        let mut islands: Vec<(Pline, f64)> = Vec::new();
        for (i, isl) in g.islands.iter().enumerate() {
            let top = g.island_tops.get(i).copied().unwrap_or(f64::INFINITY);
            islands.push((closed_pline(&to_verts(&isl.vertices))?, top));
        }
        // An open outline is no wall: the clear runs out to the stock edge (D-88). With islands standing
        // it is the islands' offset loops alone, level after level out to the farthest stock point, with
        // nothing to clip them (D-93). With none standing, the stock edge ring steps in from the stock grown
        // by the tool radius, where the tool is in air (D-92). A walled outline is the wall, as before.
        let boundary = if g.outline_open { stock_boundary(stock, offset_r + tool_r)? } else { outline.clone() };
        // The farthest stock point from the standing islands, once for each set of islands that stands.
        let mut far_of: Vec<(Vec<usize>, f64)> = Vec::new();
        for &z in &depths {
            let standing_ix: Vec<usize> =
                (0..islands.len()).filter(|&i| islands[i].1 > z + ISLAND_TOP_TOL).collect();
            let standing: Vec<Pline> = standing_ix.iter().map(|&i| islands[i].0.clone()).collect();
            let mut uncut: Vec<(Pline, Material)> = if g.outline_open && !standing.is_empty() {
                let far = match far_of.iter().find(|(set, _)| *set == standing_ix) {
                    Some((_, far)) => *far,
                    None => {
                        let prints = standing_ix
                            .iter()
                            .map(|&i| Footprint::new(&g.islands[i].vertices))
                            .collect::<Result<Vec<_>, _>>()?;
                        let far = farthest_from_islands(stock, &prints);
                        far_of.push((standing_ix.clone(), far));
                        far
                    }
                };
                open_island_rings(stock, far, &standing, offset_r, tool_r, stepover)?
            } else {
                pocket_levels_sided(&boundary, &standing, offset_r, stepover, MAX_POCKET_LEVELS)?
                    .into_iter()
                    .flatten()
                    .collect()
            };
            if g.outline_open {
                uncut.retain(|(pl, _)| touches_stock(pl, stock, tool_r));
            }
            cut_at.push((z, uncut));
        }
    } else {
        // The edge-picked contour's tool sits outside the part, so the uncut material is inside the
        // loop. With roughing on (opt-in, D-87), the stock edge is roughed inward by stepover passes
        // first, then the finishing loop at the part wall. The same loops cut at every depth.
        let finish = offset_outward(&outline, offset_r)?;
        let mut uncut: Vec<(Pline, Material)> = Vec::new();
        if s.roughing {
            let stepover = s.stepover.ok_or_else(|| format!("operation '{}' needs stepover", op.id))?;
            let [lo, hi] = [stock.min, stock.max];
            let stock_edge = closed_pline(&[
                (lo[0], lo[1], 0.0),
                (hi[0], lo[1], 0.0),
                (hi[0], hi[1], 0.0),
                (lo[0], hi[1], 0.0),
            ])?;
            uncut = rough_levels(&stock_edge, &finish, tool_r, stepover, MAX_POCKET_LEVELS)?.into_iter().flatten().collect();
        }
        uncut.extend(finish.into_iter().map(|p| (p, Material::Inside)));
        for &z in &depths {
            cut_at.push((z, uncut.clone()));
        }
    }

    cut_at
        .into_iter()
        .filter(|(_, uncut)| !uncut.is_empty())
        .map(|(z, uncut)| {
            let loops = uncut
                .iter()
                .map(|(pl, material)| orient_for_cut(pl, *material, climb))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Pass { z, loops })
        })
        .collect()
}

/// A bore's plan (D-97): the XY path of each picked hole, and the depth levels as (top, z), from the top
/// down. The levels are shared: one operation cuts every hole to one bottom.
struct BorePlan {
    paths: Vec<crate::bore::Path>,
    levels: Vec<(f64, f64)>,
}

/// The bores' levels and paths. Each point is a picked hole's centre with its radius; the depth rules are the
/// pocket's (D-81).
fn bore_plan(op: &Operation, s: &OpSettings, tool: &Tool) -> Result<BorePlan, String> {
    let g: &Geometry = &op.geometry;
    let need = |v: Option<f64>, what: &str| v.ok_or_else(|| format!("operation '{}' needs {what}", op.id));
    if g.points.is_empty() {
        return Err(format!("operation '{}' needs its bore picked: click the hole's wall", op.id));
    }
    let depth_top = need(s.depth_top, "depthTop")?;
    let depth_bottom = s.depth_bottom.ok_or_else(|| format!("operation '{}' needs its bore picked: click the hole's wall", op.id))?;
    let depths = depth_levels(depth_top, depth_bottom + need(s.axial_stock_to_leave, "axialStockToLeave")?, need(s.stepdown, "stepdown")?)?;
    let mut paths = Vec::new();
    for (i, pt) in g.points.iter().enumerate() {
        let radius = pt.radius.filter(|r| *r > TOL).ok_or_else(|| format!("operation '{}': bore {} has no hole radius: pick the hole's wall", op.id, i + 1))?;
        let input = crate::bore::Input {
            centre: [pt.x, pt.y],
            radius,
            tool_r: tool.diameter / 2.0,
            radial_stock: need(s.radial_stock_to_leave, "radialStockToLeave")?,
            stepover: need(s.stepover, "stepover")?,
            helix_r: need(s.helix_diameter, "helixDiameter")? / 2.0,
            climb: s.cut_direction != Some(CutDirection::Conventional),
        };
        paths.push(crate::bore::path(&input).map_err(|e| format!("operation '{}', bore {}: {e}", op.id, i + 1))?);
    }
    let levels = depths.iter().enumerate().map(|(i, &z)| (if i == 0 { depth_top } else { depths[i - 1] }, z)).collect();
    Ok(BorePlan { paths, levels })
}

/// The ring chains and wall loops of one adaptive solution (D-95), for one set of standing islands.
struct AdaptiveSolved {
    clear: crate::adaptive::Clear,
    /// Each wall or island loop, oriented and started where the tool can enter it from cleared ground,
    /// with the path from the plunge point to its start (the plunge point first).
    walls: Vec<(Pline, Vec<[f64; 2]>)>,
}

/// One depth of an adaptive pocket: the Z it cuts at, the Z it starts from, and its solution.
struct AdaptiveLevel {
    z: f64,
    top: f64,
    solved: Rc<AdaptiveSolved>,
}

/// The adaptive pocket's levels, from the top down (D-95). The geometry rules are the pocket's: the
/// outline or the open stock edge, the islands with their tops (D-88), the radial stock to leave.
fn adaptive_levels(op: &Operation, s: &OpSettings, tool: &Tool, stock: &StockBox) -> Result<Vec<AdaptiveLevel>, String> {
    let g: &Geometry = &op.geometry;
    if let Some(face) = &g.face_name {
        return Err(format!("operation '{}' references face '{face}': SolidCraft face selection is not in M1", op.id));
    }
    let need = |v: Option<f64>, what: &str| v.ok_or_else(|| format!("operation '{}' needs {what}", op.id));
    let outline = g.outline.as_ref().ok_or_else(|| format!("operation '{}' needs an outline", op.id))?;
    let outline = closed_pline(&to_verts(&outline.vertices))?;
    let tool_r = tool.diameter / 2.0;
    let radial = need(s.radial_stock_to_leave, "radialStockToLeave")?;
    let axial = need(s.axial_stock_to_leave, "axialStockToLeave")?;
    let offset_r = tool_r + radial;
    let depth_top = need(s.depth_top, "depthTop")?;
    let depth_bottom = s.depth_bottom.ok_or_else(|| format!("operation '{}' needs its floor face picked", op.id))?;
    let stepdown = need(s.stepdown, "stepdown")?;
    if s.trochoidal && g.outline_open {
        return Err(format!("operation '{}': a trochoidal slot needs a walled outline, not an open one", op.id));
    }
    let engagement = need(s.stepover, if s.trochoidal { "advance" } else { "optimalLoad" })?;
    let helix_r = need(s.helix_diameter, "helixDiameter")? / 2.0;
    let depths = depth_levels(depth_top, depth_bottom + axial, stepdown)?;
    let climb = s.cut_direction != Some(CutDirection::Conventional);
    let open = g.outline_open;

    let mut islands: Vec<(Pline, f64)> = Vec::new();
    for (i, isl) in g.islands.iter().enumerate() {
        let top = g.island_tops.get(i).copied().unwrap_or(f64::INFINITY);
        islands.push((closed_pline(&to_verts(&isl.vertices))?, top));
    }
    // An open outline has no wall: the tool-centre region is the stock grown nearly one tool radius, so the
    // rings reach every stock edge, and the loops that finish a level are the islands' alone.
    let region = if open { vec![stock_boundary(stock, (tool_r - 1.5 * engagement).max(0.0))?] } else { offset_inward(&outline, offset_r)? };
    let outer = region.iter().map(Footprint::from_pline).collect::<Result<Vec<_>, _>>()?;
    let wall_boundary = if open { stock_boundary(stock, 2.0 * offset_r + 10.0)? } else { outline.clone() };

    let mut cache: Vec<(Vec<usize>, Rc<AdaptiveSolved>)> = Vec::new();
    let mut out = Vec::new();
    for (di, &z) in depths.iter().enumerate() {
        let standing_ix: Vec<usize> = (0..islands.len()).filter(|&i| islands[i].1 > z + ISLAND_TOP_TOL).collect();
        let solved = if let Some((_, hit)) = cache.iter().find(|(set, _)| *set == standing_ix) {
            hit.clone()
        } else {
            let standing: Vec<Pline> = standing_ix.iter().map(|&i| islands[i].0.clone()).collect();
            let mut holes = Vec::new();
            for isl in &standing {
                for pl in offset_outward(isl, offset_r)? {
                    holes.push(Footprint::from_pline(&pl)?);
                }
            }
            let input = crate::adaptive::Input { outer: &outer, holes: &holes, erode_outer: !open, tool_r, engagement, helix_r, climb };
            let clear = if s.trochoidal { crate::trochoid::slot(&input)? } else { crate::adaptive::clear(&input)? };
            // The exact loops: the wall at the offset, and the islands'. Where an island's loop meets the wall's, the
            // pocket machinery clips them to each other.
            let raw = pocket_levels_sided(&wall_boundary, &standing, offset_r, engagement, 1)?;
            let mut walls = Vec::new();
            for (pl, material) in raw.into_iter().flatten().filter(|(_, m)| !open || *m == Material::Inside) {
                let oriented = orient_for_cut(&pl, material, climb)?;
                match clear.wall_entry(&vertex_points(&oriented)) {
                    Some((best, path)) => walls.push((rotate_start(&oriented, best)?, path)),
                    None => walls.push((oriented, Vec::new())),
                }
            }
            let solved = Rc::new(AdaptiveSolved { clear, walls });
            cache.push((standing_ix.clone(), solved.clone()));
            solved
        };
        let top = if di == 0 { depth_top } else { depths[di - 1] };
        out.push(AdaptiveLevel { z, top, solved });
    }
    Ok(out)
}

/// The clear of an open outline round standing islands (D-93): the islands' offset loops, level `k` at
/// `offset_r + k * stepover`, from the first out to the level whose reach passes `far`, the farthest stock
/// point from the islands. Nothing clips a level, so none is split or dropped where its loop meets the
/// stock edge. D-92 clipped each level to a stock edge ring that stepped in as the loops grew. Where the
/// two met the level lost its loops, and with a wide stepover or a stock allowance that put a loop on the
/// edge ring the loop came out in pieces or not at all.
fn open_island_rings(
    stock: &StockBox,
    far: f64,
    standing: &[Pline],
    offset_r: f64,
    tool_r: f64,
    stepover: f64,
) -> Result<Vec<(Pline, Material)>, String> {
    // Level k's loop reaches `tool_r` past its offset, so the levels cover contiguous bands as long as
    // the stepover is no more than the tool diameter.
    let mut last = 0usize;
    while offset_r + last as f64 * stepover + tool_r < far && last + 1 < MAX_POCKET_LEVELS {
        last += 1;
    }
    let d_last = offset_r + last as f64 * stepover;
    // The pocket machinery wants an outer loop. This one is the stock grown so far that the region it
    // leaves at every level, once shrunk by that level's offset, still holds every island loop. Its own
    // loops lie beyond the stock and are dropped here.
    let boundary = stock_boundary(stock, 2.0 * d_last + 10.0)?;
    let levels = pocket_levels_sided(&boundary, standing, offset_r, stepover, last + 1)?;
    Ok(levels.into_iter().flatten().filter(|(_, m)| *m == Material::Inside).collect())
}

/// The largest distance from a stock point to the nearest island, in mm: the maximum on a grid over the
/// stock footprint, widened by the most the true maximum can lie above it (a distance changes by no more
/// than the step moved). Points inside an island are not stock to clear.
fn farthest_from_islands(stock: &StockBox, prints: &[Footprint]) -> f64 {
    let [lo, hi] = [stock.min, stock.max];
    let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
    let step = (w.max(h) / 240.0).max(0.25);
    let (nx, ny) = ((w / step).ceil() as usize, (h / step).ceil() as usize);
    let mut far: f64 = 0.0;
    for i in 0..=nx {
        for j in 0..=ny {
            let p = [lo[0] + (i as f64 * step).min(w), lo[1] + (j as f64 * step).min(h)];
            if prints.iter().any(|f| f.contains(p)) {
                continue;
            }
            let d = prints.iter().map(|f| f.boundary_distance(p)).fold(f64::INFINITY, f64::min);
            far = far.max(d);
        }
    }
    far + step * std::f64::consts::FRAC_1_SQRT_2
}

/// Whether a tool-centre loop reaches the stock: some part of it is nearer the stock than one tool radius.
/// A loop that stays a full radius outside it cuts only air (D-92). Arcs and long edges count: a loop can
/// pass through the stock with every vertex outside it, as a big arc round a stock corner does (D-93).
fn touches_stock(pl: &Pline, stock: &StockBox, tool_r: f64) -> bool {
    const EPS: f64 = 1e-6;
    let [lo, hi] = [stock.min, stock.max];
    let r = tool_r - EPS;
    let (bx0, bx1, by0, by1) = (lo[0] - r, hi[0] + r, lo[1] - r, hi[1] + r);
    // Whether the chord a-b meets the open box (Liang-Barsky clipping).
    let hits = |a: [f64; 2], b: [f64; 2]| {
        let (mut t0, mut t1) = (0.0f64, 1.0f64);
        let d = [b[0] - a[0], b[1] - a[1]];
        for (p, q) in [(-d[0], a[0] - bx0), (d[0], bx1 - a[0]), (-d[1], a[1] - by0), (d[1], by1 - a[1])] {
            if p.abs() < 1e-12 {
                if q <= 0.0 {
                    return false;
                }
            } else {
                let t = q / p;
                if p < 0.0 {
                    if t > t1 {
                        return false;
                    }
                    t0 = t0.max(t);
                } else {
                    if t < t0 {
                        return false;
                    }
                    t1 = t1.min(t);
                }
            }
        }
        t0 < t1
    };
    let Ok((start, segs)) = loop_segments(pl) else {
        return pl.vertex_data.iter().any(|v| v.x > bx0 && v.x < bx1 && v.y > by0 && v.y < by1);
    };
    let mut from = start;
    for seg in segs {
        match seg {
            Seg2::Line { end } => {
                if hits(from, end) {
                    return true;
                }
                from = end;
            }
            Seg2::Arc { end, center, cw } => {
                let tau = std::f64::consts::TAU;
                let rad = ((from[0] - center[0]).powi(2) + (from[1] - center[1]).powi(2)).sqrt();
                let a0 = (from[1] - center[1]).atan2(from[0] - center[0]);
                let a1 = (end[1] - center[1]).atan2(end[0] - center[0]);
                let ccw = (a1 - a0).rem_euclid(tau);
                let sweep = if cw { ccw - tau } else { ccw };
                let steps = ((sweep.abs() / (std::f64::consts::PI / 36.0)).ceil() as usize).max(2);
                let mut last = from;
                for k in 1..=steps {
                    let next = if k == steps {
                        end
                    } else {
                        let a = a0 + sweep * k as f64 / steps as f64;
                        [center[0] + rad * a.cos(), center[1] + rad * a.sin()]
                    };
                    if hits(last, next) {
                        return true;
                    }
                    last = next;
                }
                from = end;
            }
        }
    }
    false
}

/// The stock's footprint grown by `grow`. It is the clear's outer loop when the outline is open
/// (D-88, D-92).
fn stock_boundary(stock: &StockBox, grow: f64) -> Result<Pline, String> {
    let [lo, hi] = [stock.min, stock.max];
    let (x0, y0) = (lo[0] - grow, lo[1] - grow);
    let (x1, y1) = (hi[0] + grow, hi[1] + grow);
    closed_pline(&[(x0, y0, 0.0), (x1, y0, 0.0), (x1, y1, 0.0), (x0, y1, 0.0)])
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

    /// Lift to the retract height, cross to `xy`, and drop to the feed height (D-94, D-95, D-98): the tool
    /// never crosses at cut depth. The lift is its own move, so it shows as a lift whatever the machine's
    /// G0 mode. A tool that is already above the retract height (the first move after a tool change, at
    /// clearance) crosses where it is. `z` is the depth the tool is about to cut down to.
    fn lift_and_drop(&mut self, setup: &str, op: &str, xy: [f64; 2], retract: f64, feed_height: f64, z: f64) -> Result<(), String> {
        let travel = if self.pos[2].is_finite() && self.pos[2] > retract + TOL { self.pos[2] } else { retract };
        if self.pos[2].is_nan() || (self.pos[2] - travel).abs() > TOL {
            self.rapid(setup, op, [UNDEFINED, UNDEFINED, travel])?;
        }
        self.rapid(setup, op, [xy[0], xy[1], travel])?;
        if feed_height < travel - TOL && feed_height > z + TOL {
            self.rapid(setup, op, [UNDEFINED, UNDEFINED, feed_height])?;
        }
        Ok(())
    }

    /// A helical ramp round `centre` from `z0` down to `z1`, in half-turn arcs, then one flat turn at
    /// the bottom to clean the ramp's floor (D-95). `cw` is the cutting direction round the hole.
    #[allow(clippy::too_many_arguments)]
    fn helix(&mut self, setup: &str, op: &str, centre: [f64; 2], radius: f64, angle: f64, z0: f64, z1: f64, ramp_deg: f64, cw: bool, feed: f64) -> Result<(), String> {
        let drop = z0 - z1;
        let per_turn = (std::f64::consts::TAU * radius * ramp_deg.to_radians().tan()).max(1e-6);
        let turns = (drop / per_turn).ceil().max(1.0) as usize;
        let sign = if cw { -1.0 } else { 1.0 };
        let halves = 2 * turns;
        let total = halves + 2;
        for k in 1..=total {
            let a = angle + sign * std::f64::consts::PI * k as f64;
            let z = if k <= halves { z0 - drop * k as f64 / halves as f64 } else { z1 };
            let end = [centre[0] + radius * a.cos(), centre[1] + radius * a.sin(), z];
            let motion = Motion::Arc { plane: Plane::Xy, cw, center: [centre[0], centre[1], z], radius };
            self.cut(setup, op, motion, end, feed)?;
        }
        Ok(())
    }

    /// The segments of a loop whose start the tool is already at, cut at depth `z`.
    fn cut_segs(&mut self, setup: &str, op: &str, segs: &[Seg2], z: f64, feed: f64) -> Result<(), String> {
        for seg in segs {
            match seg {
                Seg2::Line { end } => self.cut(setup, op, Motion::Linear, [end[0], end[1], z], feed)?,
                Seg2::Arc { end, center, cw } => {
                    let radius = ((end[0] - center[0]).powi(2) + (end[1] - center[1]).powi(2)).sqrt();
                    let motion = Motion::Arc { plane: Plane::Xy, cw: *cw, center: [center[0], center[1], z], radius };
                    self.cut(setup, op, motion, [end[0], end[1], z], feed)?;
                }
            }
        }
        Ok(())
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
    use crate::project::{DrillPoint, Loop, Wcs};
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
    fn a_contour_in_a_larger_stock_is_roughed_only_when_asked() {
        // Roughing is opt-in (D-87): with it off, a larger stock changes nothing; with Stock edge on,
        // the stepover passes from the stock edge toward the part add moves before the finishing loop.
        let (mut p, t) = f1();
        let base = plan(&p, &t, None).unwrap().len();
        for setup in p.setups.iter_mut() {
            setup.stock_box.min = [-40.0, -30.0, setup.stock_box.min[2]];
            setup.stock_box.max = [40.0, 30.0, setup.stock_box.max[2]];
        }
        let off = plan(&p, &t, None).unwrap().len();
        assert_eq!(off, base, "roughing is off by default");
        let contour = p.operations.iter().position(|o| o.strategy.id == "contour").unwrap();
        set_param(&mut p.operations[contour], "roughing", Value::from("stockEdge"));
        set_param(&mut p.operations[contour], "stepover", Value::from(2.4));
        let on = plan(&p, &t, None).unwrap().len();
        assert!(on > base, "rough passes add moves: {on} events, {base} before");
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

    /// F1's contour (OP02) with a 30 × 20 outline, a Ø6 island at the origin when `island_top` is
    /// given (its stored top), and the given pick. The stepover is 2.4 (0.4 × tool), floor -4.
    fn contour_on(pick: Option<PickKind>, island_top: Option<f64>) -> (Project, ToolLibrary) {
        let (mut p, t) = f1();
        let i = p.operations.iter().position(|o| o.id == "OP02").unwrap();
        let rect = vec![[-15.0, -10.0, 0.0], [15.0, -10.0, 0.0], [15.0, 10.0, 0.0], [-15.0, 10.0, 0.0]];
        let g = &mut p.operations[i].geometry;
        g.outline = Some(Loop { vertices: rect, extra: Default::default() });
        g.islands = island_top.map(|_| Loop { vertices: vec![[3.0, 0.0, 1.0], [-3.0, 0.0, 1.0]], extra: Default::default() }).into_iter().collect();
        g.island_tops = island_top.into_iter().collect();
        g.pick = pick;
        set_param(&mut p.operations[i], "stepover", Value::from(2.4));
        (p, t)
    }

    /// The tool-centre points of one operation (the loop vertices and arc ends), in WCS.
    fn cut_points(ev: &[Event], op: &str) -> Vec<[f64; 3]> {
        ev.iter()
            .filter_map(|e| match e {
                Event::Point(cp) if cp.op == op && matches!(cp.motion, Motion::Linear | Motion::Arc { .. }) => Some(cp.pos),
                _ => None,
            })
            .collect()
    }

    fn at_z(pts: &[[f64; 3]], z: f64) -> Vec<[f64; 3]> {
        pts.iter().copied().filter(|q| (q[2] - z).abs() < 1e-6).collect()
    }

    #[test]
    fn a_floor_contour_keeps_a_full_height_island_clear_at_every_depth() {
        // The island stands to the stock top, so the tool centre keeps 3 + 3 mm from its centre at
        // Z -2 and Z -4 (D-88).
        let (p, t) = contour_on(Some(PickKind::Floor), Some(0.0));
        let pts = cut_points(&plan(&p, &t, None).unwrap(), "OP02");
        assert!(!at_z(&pts, -2.0).is_empty() && !at_z(&pts, -4.0).is_empty(), "both depths are cut");
        for q in &pts {
            let r = (q[0] * q[0] + q[1] * q[1]).sqrt();
            assert!(r >= 6.0 - 0.05, "tool centre {q:?} is {r:.3} from the island centre");
        }
    }

    #[test]
    fn a_floor_contour_cuts_round_an_island_only_below_its_top() {
        // The island's top is Z -2: at Z -2 it is not there, so the middle is cut across (the
        // level-2 corner at (7.2, 2.2), which only exists with no island); at Z -4 it stands.
        let (p, t) = contour_on(Some(PickKind::Floor), Some(-2.0));
        let pts = cut_points(&plan(&p, &t, None).unwrap(), "OP02");
        assert!(
            at_z(&pts, -2.0).iter().any(|q| (q[0].abs() - 7.2).abs() < 0.01 && (q[1].abs() - 2.2).abs() < 0.01),
            "at Z -2 the island is not avoided, so the middle is cut"
        );
        for q in at_z(&pts, -4.0) {
            let r = (q[0] * q[0] + q[1] * q[1]).sqrt();
            assert!(r >= 6.0 - 0.05, "at Z -4 the island stands, but {q:?} is {r:.3} from its centre");
        }
    }

    #[test]
    fn a_floor_contour_with_no_island_clears_to_the_middle() {
        let (p, t) = contour_on(Some(PickKind::Floor), None);
        let pts = cut_points(&plan(&p, &t, None).unwrap(), "OP02");
        assert!(
            at_z(&pts, -4.0).iter().any(|q| (q[0].abs() - 7.2).abs() < 0.01 && (q[1].abs() - 2.2).abs() < 0.01),
            "with no island the pocket reaches the middle at Z -4"
        );
    }

    /// Sets the stock to ±40 × ±30 in X and Y, larger than the 30 × 20 outline.
    fn larger_stock(p: &mut Project) {
        for setup in p.setups.iter_mut() {
            setup.stock_box.min = [-40.0, -30.0, setup.stock_box.min[2]];
            setup.stock_box.max = [40.0, 30.0, setup.stock_box.max[2]];
        }
    }

    #[test]
    fn an_open_outline_clears_out_to_the_stock_edge() {
        // The outline is the surround's perimeter, which no raised wall stands on: the tool reaches the
        // stock corner (40, 30), so the stock edge is cut (D-88).
        let (mut p, t) = contour_on(Some(PickKind::Floor), None);
        larger_stock(&mut p);
        let i = p.operations.iter().position(|o| o.id == "OP02").unwrap();
        p.operations[i].geometry.outline_open = true;
        let pts = cut_points(&plan(&p, &t, None).unwrap(), "OP02");
        assert!(
            at_z(&pts, -4.0).iter().any(|q| ((q[0].abs() - 40.0).powi(2) + (q[1].abs() - 30.0).powi(2)).sqrt() <= 3.0),
            "the stock corner is within a tool radius of the path at Z -4"
        );
    }

    #[test]
    fn a_walled_outline_stays_the_wall() {
        // The same stock, but the outline is a wall: the clear stays inside it (D-88).
        let (mut p, t) = contour_on(Some(PickKind::Floor), None);
        larger_stock(&mut p);
        let pts = cut_points(&plan(&p, &t, None).unwrap(), "OP02");
        for q in at_z(&pts, -4.0) {
            assert!(q[0].abs() <= 12.0 + 0.01 && q[1].abs() <= 7.0 + 0.01, "{q:?} is outside the walled clear");
        }
    }

    /// The tool-centre path of one operation at Z `z`, as segments. Arcs are sampled, so each chord
    /// is within a micron of its arc.
    fn path_segments(ev: &[Event], op: &str, z: f64) -> Vec<([f64; 2], [f64; 2])> {
        let mut segs = Vec::new();
        let mut prev: Option<[f64; 3]> = None;
        for e in ev {
            let Event::Point(cp) = e else { continue };
            if cp.op != op {
                continue;
            }
            match cp.motion {
                Motion::Rapid => prev = None,
                Motion::Linear => {
                    if let Some(a) = prev {
                        if (a[2] - z).abs() < 1e-6 && (cp.pos[2] - z).abs() < 1e-6 {
                            segs.push(([a[0], a[1]], [cp.pos[0], cp.pos[1]]));
                        }
                    }
                    prev = Some(cp.pos);
                }
                Motion::Arc { cw, center, .. } => {
                    if let Some(a) = prev {
                        if (a[2] - z).abs() < 1e-6 {
                            let tau = std::f64::consts::TAU;
                            let r = ((a[0] - center[0]).powi(2) + (a[1] - center[1]).powi(2)).sqrt();
                            let a0 = (a[1] - center[1]).atan2(a[0] - center[0]);
                            let a1 = (cp.pos[1] - center[1]).atan2(cp.pos[0] - center[0]);
                            let ccw = (a1 - a0).rem_euclid(tau);
                            let sweep = if cw { ccw - tau } else { ccw };
                            let steps = ((sweep.abs() / (std::f64::consts::PI / 90.0)).ceil() as usize).max(2);
                            let mut last = [a[0], a[1]];
                            for k in 1..=steps {
                                let t = a0 + sweep * k as f64 / steps as f64;
                                let next = if k == steps {
                                    [cp.pos[0], cp.pos[1]]
                                } else {
                                    [center[0] + r * t.cos(), center[1] + r * t.sin()]
                                };
                                segs.push((last, next));
                                last = next;
                            }
                        }
                    }
                    prev = Some(cp.pos);
                }
                _ => prev = Some(cp.pos),
            }
        }
        segs
    }

    fn distance_to_segment(p: [f64; 2], (a, b): ([f64; 2], [f64; 2])) -> f64 {
        let ab = [b[0] - a[0], b[1] - a[1]];
        let len2 = ab[0] * ab[0] + ab[1] * ab[1];
        let t = if len2 < 1e-18 { 0.0 } else { (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1]) / len2).clamp(0.0, 1.0) };
        ((a[0] + t * ab[0] - p[0]).powi(2) + (a[1] + t * ab[1] - p[1]).powi(2)).sqrt()
    }

    /// F_testblock's surround at Z -4 cleared with a flat endmill of `diameter` and `stepover` (the
    /// screenshots): an open outline, two drill holes, and the R5 boss standing to Z 0. Every stock
    /// point outside the boss and its `radial` allowance, the holes included, must be within one tool
    /// radius of the tool path at Z -4, and the path must never come nearer the boss than one tool
    /// radius plus the allowance (D-88, D-92, D-93). Returns the path's segments.
    fn check_the_surround_clear(diameter: f64, stepover: f64, radial: f64) -> Vec<([f64; 2], [f64; 2])> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/F_testblock-AP214.step");
        let faces = tpc_geom::faces::model_faces(&tpc_geom::read_step_file(&path).unwrap().solids);
        let surround = faces
            .iter()
            .find(|f| {
                matches!(f.kind, tpc_geom::faces::FaceKind::Floor(z) if (z + 4.0).abs() < 1e-6)
                    && tpc_geom::faces::floor_loops(f).is_ok_and(|(o, _)| o.iter().any(|v| (v[0].abs() - 30.0).abs() < 1e-6))
            })
            .expect("the surround floor");
        let parts = tpc_geom::faces::floor_parts(&faces, surround).unwrap();
        assert!(parts.outline_open && parts.islands.len() == 1, "{parts:?}");
        let (mut p, mut t) = f1();
        let i = p.operations.iter().position(|o| o.id == "OP02").unwrap();
        let tool_id = p.operations[i].tool_id.clone();
        t.tools.iter_mut().find(|x| x.id == tool_id).unwrap().diameter = diameter;
        let g = &mut p.operations[i].geometry;
        g.outline = Some(Loop { vertices: parts.outline.clone(), extra: Default::default() });
        g.islands = parts.islands.iter().map(|v| Loop { vertices: v.clone(), extra: Default::default() }).collect();
        g.island_tops = parts.island_tops.clone();
        g.outline_open = parts.outline_open;
        g.pick = Some(PickKind::Floor);
        g.bottom = Some(-4.0);
        for setup in p.setups.iter_mut() {
            setup.stock_box.min = [-30.0, -20.0, setup.stock_box.min[2]];
            setup.stock_box.max = [30.0, 20.0, setup.stock_box.max[2]];
        }
        set_param(&mut p.operations[i], "stepover", Value::from(stepover));
        set_param(&mut p.operations[i], "radialStockToLeave", Value::from(radial));
        let ev = plan(&p, &t, None).unwrap();
        let segs = path_segments(&ev, "OP02", -4.0);
        assert!(!segs.is_empty(), "the surround is cut at Z -4");
        let boss = tpc_geom::offset::Footprint::new(&parts.islands[0]).unwrap();
        let tool_r = diameter / 2.0;
        // The tool never cuts into the boss: every sampled path point stays one radius from it.
        for &(a, b) in &segs {
            for f in [0.0, 0.5, 1.0] {
                let q = [a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])];
                assert!(
                    !boss.covers(q, tool_r + radial - 0.02),
                    "{q:?} on the move {a:?} to {b:?} is closer to the boss than the tool radius and allowance (d {diameter}, stepover {stepover}, radial {radial})"
                );
            }
        }
        let mut worst: f64 = 0.0;
        let mut uncut = Vec::new();
        for ix in -60..=60 {
            for iy in -40..=40 {
                let q = [ix as f64 * 0.5, iy as f64 * 0.5];
                if boss.contains(q) || boss.covers(q, radial) {
                    continue;
                }
                let d = segs.iter().map(|&sg| distance_to_segment(q, sg)).fold(f64::INFINITY, f64::min);
                worst = worst.max(d);
                if d > tool_r + 0.01 {
                    uncut.push((q, d));
                }
            }
        }
        assert!(
            uncut.is_empty(),
            "{} stock points are not reached, worst {worst:.3}; first {:?} (d {diameter}, stepover {stepover}, radial {radial})",
            uncut.len(),
            uncut.first()
        );
        segs
    }

    #[test]
    fn the_surround_clear_reaches_the_stock_edge_and_the_holes_and_keeps_the_boss() {
        check_the_surround_clear(6.0, 2.4, 0.0);
    }

    #[test]
    fn a_wide_endmill_loops_the_boss_and_cuts_the_band_between_the_boss_and_the_stock_edge() {
        // 12.7 mm: the boss ring (6.35 mm off the 40 x 30 boss) reaches 1.35 mm past the stock edge, so
        // the stock edge ring cannot run there. The 5 mm band is still cut by the boss ring (D-92).
        check_the_surround_clear(12.7, 5.08, 0.0);
    }

    #[test]
    fn a_stock_allowance_that_puts_a_ring_on_the_stock_edge_keeps_the_ring_whole() {
        // 6 mm, stepover 2.4, radial 0.2: the boss's second ring runs at 20.6 mm, exactly where the old
        // stock edge ring stepped in to. The pinch split the level into two C-shaped pieces and lost the
        // ring's top and bottom stretches (D-93).
        let segs = check_the_surround_clear(6.0, 2.4, 0.2);
        for side in [20.6, -20.6] {
            assert!(
                segs.iter().any(|&(a, b)| a[0].min(b[0]) <= 0.0 && a[0].max(b[0]) >= 0.0 && (a[1] - side).abs() < 0.05 && (b[1] - side).abs() < 0.05),
                "no cut along y = {side} through the middle of the boss's side"
            );
        }
    }

    #[test]
    fn the_surround_is_cleared_whole_for_other_stepovers_allowances_and_tools() {
        // Each of these left stock uncut before D-93: a wide stepover let the stepping-in edge ring and the
        // boss ring meet and drop the level, and a big arc round a stock corner was thrown away as air
        // because its vertices all lay outside the stock.
        for (diameter, stepover, radial) in [
            (6.0, 2.4, 0.3),
            (6.35, 5.08, 0.0),
            (10.0, 6.0, 0.0),
            (12.7, 7.62, 0.0),
            (3.0, 0.6, 0.0),
            (3.0, 0.9, 0.1),
            (4.0, 3.2, 0.0),
            (8.0, 6.4, 0.3),
        ] {
            check_the_surround_clear(diameter, stepover, radial);
        }
    }

    #[test]
    fn a_contour_with_no_pick_cuts_outside_the_outline_as_before() {
        // No `pick` plans as an edge pick: the outside offset at tool radius, and the island is not
        // used by an edge contour.
        let (p, t) = contour_on(None, Some(0.0));
        let pts = cut_points(&plan(&p, &t, None).unwrap(), "OP02");
        assert!(!at_z(&pts, -4.0).is_empty());
        for q in at_z(&pts, -4.0) {
            assert!(q[0].abs() >= 15.0 - 0.05 || q[1].abs() >= 10.0 - 0.05, "{q:?} is inside the outline");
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

    // ---- Face milling (D-94) ----

    /// F1's project cut down to one facing operation on a stock of `half_w` x `half_h` (centred on the
    /// origin, Z -10 to 0), cut with the Ø`diameter` flat endmill. `params` are set on the operation.
    fn face_on(half_w: f64, half_h: f64, diameter: f64, params: &[(&str, Value)]) -> (Project, ToolLibrary) {
        let (mut p, mut t) = f1();
        t.tools[0].diameter = diameter;
        p.setups[0].stock_box.min = [-half_w, -half_h, -10.0];
        p.setups[0].stock_box.max = [half_w, half_h, 0.0];
        let g = Geometry { outline: None, islands: vec![], points: vec![], bottom: None, pick: None, island_tops: Vec::new(), outline_open: false, face_name: None, extra: Map::new() };
        let mut op = p.new_operation("OP09", "Facing 1", "S1", "t1-6mm-flat", g, "face.parallel", Default::default(), None).unwrap();
        for (k, v) in params {
            set_param(&mut op, k, v.clone());
        }
        p.operations = vec![op];
        (p, t)
    }

    /// The distance from a point to the stock rectangle (0 inside it).
    fn off_stock(q: [f64; 2], hw: f64, hh: f64) -> f64 {
        let dx = (q[0].abs() - hw).max(0.0);
        let dy = (q[1].abs() - hh).max(0.0);
        (dx * dx + dy * dy).sqrt()
    }

    /// The XY of each plunge of an operation: a move that only drops in Z.
    fn plunges(ev: &[Event], op: &str) -> Vec<[f64; 3]> {
        let mut out = Vec::new();
        let mut prev: Option<[f64; 3]> = None;
        for e in ev {
            let Event::Point(cp) = e else { continue };
            if cp.op != op {
                continue;
            }
            if let (Some(a), Motion::Linear) = (prev, &cp.motion) {
                if cp.pos[2] < a[2] - 1e-9 && (cp.pos[0] - a[0]).abs() < 1e-9 && (cp.pos[1] - a[1]).abs() < 1e-9 {
                    out.push(cp.pos);
                }
            }
            // A Z-only move leaves X and Y undefined (NaN): they stay where they were.
            let keep = |i: usize| if cp.pos[i].is_nan() { prev.map_or(f64::NAN, |a| a[i]) } else { cp.pos[i] };
            prev = Some([keep(0), keep(1), keep(2)]);
        }
        out
    }

    /// Checks one facing: every stock point is within a tool radius of a pass at `z`, every plunge is
    /// at least a tool radius clear of the stock, and no move cuts at any other Z than the levels.
    /// Returns the passes' segments at `z`.
    fn check_the_face(p: &Project, t: &ToolLibrary, hw: f64, hh: f64, z: f64) -> Vec<([f64; 2], [f64; 2])> {
        let ev = plan(p, t, None).unwrap();
        let r = t.tools[0].diameter / 2.0;
        let segs = path_segments(&ev, "OP09", z);
        assert!(!segs.is_empty(), "no passes at Z {z}");
        let (nx, ny) = ((2.0 * hw / 0.5) as usize, (2.0 * hh / 0.5) as usize);
        for i in 0..=nx {
            for j in 0..=ny {
                let q = [-hw + i as f64 * 0.5, -hh + j as f64 * 0.5];
                let d = segs.iter().map(|&sg| distance_to_segment(q, sg)).fold(f64::INFINITY, f64::min);
                assert!(d <= r + 0.01, "stock point {q:?} is {d:.3} from the passes (tool radius {r})");
            }
        }
        for pl in plunges(&ev, "OP09") {
            let d = off_stock([pl[0], pl[1]], hw, hh);
            assert!(d >= r - 1e-6, "a plunge at {pl:?} is {d:.3} from the stock, less than the tool radius {r}");
        }
        segs
    }

    #[test]
    fn a_face_covers_the_whole_stock_top_and_plunges_only_in_air() {
        // 60 x 40 stock, 6 mm tool, default stepover 3.6, default skim 0.5 mm below the stock top.
        let (p, t) = face_on(30.0, 20.0, 6.0, &[]);
        let segs = check_the_face(&p, &t, 30.0, 20.0, -0.5);
        // 40 / 3.6 rounds up to 12 passes, spaced evenly at 40 / 12.
        let mut ys: Vec<f64> = segs.iter().map(|s| s.0[1]).collect();
        ys.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        assert_eq!(ys.len(), 12, "twelve passes: {ys:?}");
        for w in ys.windows(2) {
            assert!((w[1] - w[0] - 40.0 / 12.0).abs() < 1e-6, "even spacing, got {}", w[1] - w[0]);
        }
        // The first pass engages one stepover of material, not the full width; the last ends at the far edge.
        assert!((ys[0] - (-20.0 + 40.0 / 12.0 - 3.0)).abs() < 1e-6, "first pass at {}", ys[0]);
        assert!((ys[11] + 3.0 - 20.0).abs() < 1e-6, "last pass reaches the far edge, at {}", ys[11]);
        // Along the long side (X): each pass starts and ends a tool radius plus the 1 mm margin past the stock.
        assert!(segs.iter().all(|s| (s.0[0].abs() - 34.0).abs() < 1e-6 && (s.1[0].abs() - 34.0).abs() < 1e-6));
    }

    #[test]
    fn a_face_plunges_from_the_feed_height_not_the_retract_height() {
        // Heights: retract 5 above the stock top, feed 2 above it. The plunge is in air, so the move from
        // retract to the feed height is a rapid and only the last 2 mm + depth are at the plunge feed.
        let (p, t) = face_on(30.0, 20.0, 6.0, &[]);
        let ev = plan(&p, &t, None).unwrap();
        let mut rapid_to_feed = 0;
        let mut plunge_from = Vec::new();
        let mut prev: Option<[f64; 3]> = None;
        for e in &ev {
            let Event::Point(cp) = e else { continue };
            if cp.op != "OP09" {
                continue;
            }
            if let Some(a) = prev {
                if matches!(cp.motion, Motion::Rapid) && (cp.pos[2] - 2.0).abs() < 1e-9 && a[2] > 2.0 {
                    rapid_to_feed += 1;
                }
                if matches!(cp.motion, Motion::Linear) && cp.pos[2] < a[2] - 1e-9 {
                    plunge_from.push(a[2]);
                }
            }
            prev = Some(cp.pos);
        }
        assert!(rapid_to_feed > 0, "a rapid down to the feed height");
        assert!(plunge_from.iter().all(|z| (z - 2.0).abs() < 1e-9), "every plunge starts at the feed height: {plunge_from:?}");
    }

    #[test]
    fn a_face_lifts_to_clearance_before_it_crosses_to_the_next_pass() {
        // Clearance is 25 and retract 5. Every move that changes X or Y between passes is at clearance,
        // so the tool is above everything when it moves across. Checked for both patterns and for a
        // slanted pass, whose zig-zag links lift near a corner.
        for (pattern, dir) in [("oneWay", "longSide"), ("zigzag", "longSide"), ("zigzag", "angle"), ("oneWay", "angle")] {
            let (p, t) = face_on(30.0, 20.0, 6.0, &[("pattern", Value::from(pattern)), ("direction", Value::from(dir)), ("angle", Value::from(35.0))]);
            let ev = plan(&p, &t, None).unwrap();
            let mut prev: Option<[f64; 3]> = None;
            let mut crossings = 0;
            for e in &ev {
                let Event::Point(cp) = e else { continue };
                if cp.op != "OP09" {
                    continue;
                }
                if let (Some(a), Motion::Rapid) = (prev, &cp.motion) {
                    let moved = (!cp.pos[0].is_nan() && (cp.pos[0] - a[0]).abs() > 1e-9) || (!cp.pos[1].is_nan() && (cp.pos[1] - a[1]).abs() > 1e-9);
                    if moved {
                        crossings += 1;
                        assert!((cp.pos[2] - 25.0).abs() < 1e-9, "{pattern}/{dir}: a rapid across at Z {} instead of clearance 25", cp.pos[2]);
                        assert!((a[2] - 25.0).abs() < 1e-9, "{pattern}/{dir}: the rapid across started at Z {}, not at clearance", a[2]);
                    }
                }
                let keep = |i: usize| if cp.pos[i].is_nan() { prev.map_or(f64::NAN, |a| a[i]) } else { cp.pos[i] };
                prev = Some([keep(0), keep(1), keep(2)]);
            }
            // A zig-zag turns with a feed move in air, so it lifts only where a link would near the stock.
            if pattern == "oneWay" {
                assert!(crossings > 0, "{pattern}/{dir}: no crossing found");
            }
        }
    }

    #[test]
    fn a_face_is_climb_one_way_by_default_and_conventional_on_request() {
        // Material on the left of travel is climb under M3; with the passes stepping up in Y, that is +X.
        let (p, t) = face_on(30.0, 20.0, 6.0, &[]);
        let segs = check_the_face(&p, &t, 30.0, 20.0, -0.5);
        assert!(segs.iter().all(|s| s.1[0] > s.0[0]), "every one-way climb pass runs +X");
        let (p, t) = face_on(30.0, 20.0, 6.0, &[("cutDirection", Value::from("conventional"))]);
        let segs = check_the_face(&p, &t, 30.0, 20.0, -0.5);
        assert!(segs.iter().all(|s| s.1[0] < s.0[0]), "every conventional pass runs -X");
    }

    #[test]
    fn a_zig_zag_face_turns_in_air_without_lifting() {
        let (p, t) = face_on(30.0, 20.0, 6.0, &[("pattern", Value::from("zigzag"))]);
        let ev = plan(&p, &t, None).unwrap();
        let segs = check_the_face(&p, &t, 30.0, 20.0, -0.5);
        let across: Vec<&([f64; 2], [f64; 2])> = segs.iter().filter(|s| (s.0[1] - s.1[1]).abs() < 1e-9).collect();
        assert!(across.windows(2).all(|w| (w[0].1[0] > w[0].0[0]) != (w[1].1[0] > w[1].0[0])), "passes alternate direction");
        assert_eq!(plunges(&ev, "OP09").len(), 1, "one plunge: the turns do not lift");
    }

    #[test]
    fn a_face_follows_its_direction_stepover_tool_and_pattern() {
        // Coverage, no plunge in material, for a spread of cutters, stepovers, directions and patterns.
        for diameter in [3.0, 6.0, 6.35, 12.7, 25.0, 50.0] {
            for frac in [0.3, 0.6, 1.0] {
                for (dir, angle) in [("longSide", 0.0), ("shortSide", 0.0), ("angle", 30.0), ("angle", -45.0), ("angle", 100.0)] {
                    for pattern in ["oneWay", "zigzag"] {
                        for cut in ["climb", "conventional"] {
                            let (p, t) = face_on(
                                30.0,
                                20.0,
                                diameter,
                                &[
                                    ("stepover", Value::from(diameter * frac)),
                                    ("direction", Value::from(dir)),
                                    ("angle", Value::from(angle)),
                                    ("pattern", Value::from(pattern)),
                                    ("cutDirection", Value::from(cut)),
                                ],
                            );
                            check_the_face(&p, &t, 30.0, 20.0, -0.5);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_face_goes_down_in_stepdowns_to_the_picked_top_face_or_the_skim() {
        // No pick: 2.5 mm skim in 1 mm levels -> Z -1, -2, -2.5.
        let (p, t) = face_on(30.0, 20.0, 6.0, &[("skimDepth", Value::from(2.5)), ("stepdown", Value::from(1.0))]);
        let ev = plan(&p, &t, None).unwrap();
        for z in [-1.0, -2.0, -2.5] {
            assert!(!path_segments(&ev, "OP09", z).is_empty(), "a pass at Z {z}");
        }
        // A picked top face at Z -1.5, plus an offset of +0.25: the finished face is at -1.25.
        let (mut p, t) = face_on(30.0, 20.0, 6.0, &[("depthBottomOffset", Value::from(0.25))]);
        p.operations[0].geometry.bottom = Some(-1.5);
        let ev = plan(&p, &t, None).unwrap();
        assert!(!path_segments(&ev, "OP09", -1.25).is_empty(), "the pick sets the bottom");
        // An axial allowance stops the last level above the finished face.
        let (p, t) = face_on(30.0, 20.0, 6.0, &[("axialStockToLeave", Value::from(0.2))]);
        let ev = plan(&p, &t, None).unwrap();
        assert!(!path_segments(&ev, "OP09", -0.3).is_empty());
    }

    #[test]
    fn a_face_needs_an_endmill_or_a_face_mill_and_a_pocket_does_not_take_a_face_mill() {
        use crate::strategy::{tool_fits, Kind};
        assert!(tool_fits(Kind::Face, ToolKind::FlatEndmill) && tool_fits(Kind::Face, ToolKind::FaceMill));
        assert!(!tool_fits(Kind::Face, ToolKind::BallEndmill) && !tool_fits(Kind::Face, ToolKind::Drill));
        assert!(tool_fits(Kind::Pocket, ToolKind::BallEndmill) && !tool_fits(Kind::Pocket, ToolKind::FaceMill));
        assert!(!tool_fits(Kind::Contour, ToolKind::FaceMill) && !tool_fits(Kind::Drill, ToolKind::FaceMill));
        let (p, mut t) = face_on(30.0, 20.0, 6.0, &[]);
        t.tools[0].kind = ToolKind::BallEndmill;
        assert!(plan(&p, &t, None).is_err(), "a ball endmill cannot face");
        t.tools[0].kind = ToolKind::FaceMill;
        assert!(plan(&p, &t, None).is_ok(), "a face mill can");
    }

    #[test]
    fn a_profile_saved_before_facing_allows_it() {
        let (p, _) = face_on(30.0, 20.0, 6.0, &[]);
        let mut m = p.machine.snapshot.clone();
        m.allowed_strategies = vec!["contour".into(), "pocket.contour_parallel".into(), "drill.cycle".into()];
        assert!(m.allows_strategy("face.parallel"), "an all-original list allows it");
        m.allowed_strategies = vec!["contour".into()];
        assert!(!m.allows_strategy("face.parallel"), "a restricted list does not");
        assert!(m.allows_strategy("contour"));
    }
    // ---- Adaptive pocket (D-95) ----

    /// F1's pocket (a 30 x 20 outline with a 6 mm island, a 6 mm tool) as an adaptive operation.
    fn adaptive_f1(params: &[(&str, Value)]) -> (Project, ToolLibrary) {
        let (mut p, t) = f1();
        let pocket = p.operations.iter().find(|o| o.strategy.id == "pocket.contour_parallel").unwrap().clone();
        let mut op = p
            .new_operation("OP09", "Adaptive 1", &pocket.setup_id, &pocket.tool_id, pocket.geometry.clone(), "pocket.adaptive", Default::default(), None)
            .unwrap();
        for (k, v) in params {
            set_param(&mut op, k, v.clone());
        }
        p.operations = vec![op];
        (p, t)
    }

    /// The cutting points of OP09 with the motion that reached them, and the point before.
    fn moves(ev: &[Event]) -> Vec<(Motion, [f64; 3], [f64; 3])> {
        let mut out = Vec::new();
        let mut prev = [f64::NAN; 3];
        for e in ev {
            let Event::Point(cp) = e else { continue };
            if cp.op != "OP09" {
                continue;
            }
            let mut pos = cp.pos;
            for k in 0..3 {
                if pos[k].is_nan() {
                    pos[k] = prev[k];
                }
            }
            out.push((cp.motion.clone(), prev, pos));
            prev = pos;
        }
        out
    }

    #[test]
    fn an_adaptive_pocket_enters_on_a_helix_and_stays_inside_the_walls() {
        let (p, t) = adaptive_f1(&[]);
        let ev = plan(&p, &t, None).unwrap();
        let m = moves(&ev);
        // A helix: arcs that descend.
        assert!(m.iter().any(|(mo, a, b)| matches!(mo, Motion::Arc { .. }) && b[2] < a[2] - 1e-6), "no helical arc");
        // The tool-centre region: the outline (30 x 20) inset by the tool radius, minus the island (r 3) grown by it.
        for (mo, _, b) in m.iter().filter(|(mo, _, _)| matches!(mo, Motion::Linear | Motion::Arc { .. })) {
            let _ = mo;
            assert!(b[0].abs() <= 12.0 + 1e-6 && b[1].abs() <= 7.0 + 1e-6, "{b:?} is outside the walls");
            assert!(b[0].hypot(b[1]) >= 6.0 - 1e-6, "{b:?} is inside the island's tool-centre region");
        }
    }

    #[test]
    fn an_adaptive_pocket_lifts_to_retract_before_every_move_across() {
        let (p, t) = adaptive_f1(&[]);
        let ev = plan(&p, &t, None).unwrap();
        let mut at_retract = 0;
        let mut at_clearance = 0;
        for (mo, a, b) in moves(&ev) {
            if matches!(mo, Motion::Rapid) && a[0].is_finite() && ((a[0] - b[0]).abs() > 1e-9 || (a[1] - b[1]).abs() > 1e-9) {
                assert!((a[2] - b[2]).abs() < 1e-9, "a rapid across that changes Z: {a:?} -> {b:?}");
                if (b[2] - 5.0).abs() < 1e-9 {
                    at_retract += 1;
                } else if (b[2] - 25.0).abs() < 1e-9 {
                    at_clearance += 1;
                } else {
                    panic!("a rapid across at {a:?} -> {b:?}, neither retract 5 nor clearance 25");
                }
            }
        }
        assert!(at_retract > 5, "expected lifts to retract between chains, got {at_retract}");
        assert_eq!(at_clearance, 0, "after the first approach nothing crosses at clearance");
        // The approach after the tool change stays at clearance until it is over the pocket.
        let first_xy = moves(&ev).into_iter().find(|(mo, _, b)| matches!(mo, Motion::Rapid) && b[0].is_finite()).unwrap();
        assert!((first_xy.2[2] - 25.0).abs() < 1e-9, "the first approach is at {:?}, not clearance", first_xy.2);
    }

    #[test]
    fn the_helix_descends_no_steeper_than_the_ramp_angle() {
        let (p, t) = adaptive_f1(&[("rampAngle", Value::from(2.0))]);
        let ev = plan(&p, &t, None).unwrap();
        let tan = 2.0f64.to_radians().tan();
        let mut ramps = 0;
        for (mo, a, b) in moves(&ev) {
            if let Motion::Arc { center, .. } = mo {
                if b[2] < a[2] - 1e-9 {
                    ramps += 1;
                    let r = (a[0] - center[0]).hypot(a[1] - center[1]);
                    // A half turn is pi r long.
                    let slope = (a[2] - b[2]) / (std::f64::consts::PI * r);
                    assert!(slope <= tan + 1e-6, "slope {slope:.4} is steeper than {tan:.4}");
                }
            }
        }
        assert!(ramps >= 2, "the helix is in half-turn arcs");
    }

    #[test]
    fn an_adaptive_pocket_reaches_the_floor_in_stepdown_levels() {
        let (p, t) = adaptive_f1(&[("stepdown", Value::from(2.0))]);
        let ev = plan(&p, &t, None).unwrap();
        let m = moves(&ev);
        let mut zs: Vec<f64> = m.iter().filter(|(mo, _, _)| matches!(mo, Motion::Linear)).map(|(_, _, b)| (b[2] * 1000.0).round() / 1000.0).collect();
        zs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        zs.dedup();
        let floor = zs[0];
        assert!(floor < -1.9, "the floor is {floor}");
        // Every cutting depth is one of the levels from the top down, 2 mm apart.
        for z in zs.iter().filter(|z| **z < 0.0 && **z > floor + 1e-3) {
            assert!(((z / 2.0) - (z / 2.0).round()).abs() < 1e-6 || *z > 0.0, "{z} is not a level");
        }
    }
    #[test]
    fn an_adaptive_pocket_on_an_open_outline_clears_out_to_the_stock_edge() {
        let (mut p, t) = adaptive_f1(&[]);
        larger_stock(&mut p);
        p.operations[0].geometry.outline_open = true;
        let ev = plan(&p, &t, None).unwrap();
        let m = moves(&ev);
        let cuts: Vec<[f64; 3]> = m.iter().filter(|(mo, _, _)| matches!(mo, Motion::Linear | Motion::Arc { .. })).map(|(_, _, b)| *b).collect();
        // The stock corner (40, 30) is within a tool radius of the path, and nothing runs far beyond the stock.
        assert!(cuts.iter().any(|q| ((q[0].abs() - 40.0).powi(2) + (q[1].abs() - 30.0).powi(2)).sqrt() <= 3.0), "the stock corner is not reached");
        for q in &cuts {
            assert!(q[0].abs() <= 40.0 + 3.0 && q[1].abs() <= 30.0 + 3.0, "{q:?} is beyond the stock by more than a tool radius");
            assert!(q[0].hypot(q[1]) >= 6.0 - 1e-6, "{q:?} is inside the island's tool-centre region");
        }
    }

    #[test]
    fn conventional_adaptive_turns_the_helix_the_other_way() {
        let first_arc_cw = |dir: &str| {
            let (p, t) = adaptive_f1(&[("cutDirection", Value::from(dir))]);
            let ev = plan(&p, &t, None).unwrap();
            moves(&ev).into_iter().find_map(|(mo, _, _)| if let Motion::Arc { cw, .. } = mo { Some(cw) } else { None }).unwrap()
        };
        assert!(first_arc_cw("climb"), "climb round a hole is clockwise");
        assert!(!first_arc_cw("conventional"));
    }
    // ---- Bore (D-97) ----

    /// F1's project cut down to one bore of `radius` centred at (3, -2): the floor at Z -4, the stock top Z 0,
    /// the pocket's 6 mm tool.
    fn bore_on(radius: f64, params: &[(&str, Value)]) -> (Project, ToolLibrary) {
        bores_on(&[(3.0, -2.0, radius)], params)
    }

    /// The same, with a bore at each (x, y, radius).
    fn bores_on(holes: &[(f64, f64, f64)], params: &[(&str, Value)]) -> (Project, ToolLibrary) {
        let (mut p, t) = f1();
        let pocket = p.operations.iter().find(|o| o.strategy.id == "pocket.contour_parallel").unwrap().clone();
        let mut g = pocket.geometry.clone();
        g.outline = None;
        g.islands = Vec::new();
        g.island_tops = Vec::new();
        g.outline_open = false;
        g.points = holes.iter().map(|&(x, y, r)| DrillPoint { x, y, radius: Some(r), extra: Default::default() }).collect();
        let mut op = p.new_operation("OP09", "Bore 1", &pocket.setup_id, &pocket.tool_id, g, "bore.spiral", Default::default(), None).unwrap();
        for (k, v) in params {
            set_param(&mut op, k, v.clone());
        }
        p.operations = vec![op];
        (p, t)
    }

    fn from_centre(b: [f64; 3]) -> f64 {
        (b[0] - 3.0).hypot(b[1] + 2.0)
    }

    #[test]
    fn a_bore_helixes_down_at_each_level_spirals_out_and_finishes_on_the_wall_circle() {
        let (p, t) = bore_on(15.0, &[]);
        let ev = plan(&p, &t, None).unwrap();
        let m = moves(&ev);
        let wall_r = 15.0 - 3.0;
        // Two levels: the default stepdown is 0.5 x 6 = 3, so Z -3 then the floor, Z -4.
        let helix_arcs: Vec<_> = m.iter().filter(|(mo, a, b)| matches!(mo, Motion::Arc { .. }) && b[2] < a[2] - 1e-6).collect();
        assert!(!helix_arcs.is_empty(), "no helical arc");
        let floors: Vec<f64> = {
            // The Z of the flat cutting moves: the spiral and the wall circle of each level.
            let mut z: Vec<f64> = m.iter().filter(|(mo, a, b)| matches!(mo, Motion::Linear | Motion::Arc { .. }) && (a[2] - b[2]).abs() < 1e-9 && b[2] < -1e-9).map(|(_, _, b)| (b[2] * 1000.0).round() / 1000.0).collect();
            z.dedup();
            z
        };
        assert_eq!(floors, vec![-3.0, -4.0], "levels");
        // Nothing cuts beyond the wall circle, and the floor level reaches it.
        let cuts: Vec<[f64; 3]> = m.iter().filter(|(mo, _, _)| matches!(mo, Motion::Linear | Motion::Arc { .. })).map(|(_, _, b)| *b).collect();
        assert!(cuts.iter().all(|b| from_centre(*b) <= wall_r + 1e-6), "a cut point is beyond the wall circle");
        assert!(cuts.iter().any(|b| (b[2] + 4.0).abs() < 1e-9 && (from_centre(*b) - wall_r).abs() < 1e-6), "no wall circle at the floor");
        // The wall circle is cut as arcs, not short lines: a half-turn arc about the centre at the wall radius.
        let wall_arcs = m.iter().filter(|(mo, a, b)| matches!(mo, Motion::Arc { center, .. } if (center[0] - 3.0).abs() < 1e-9 && (center[1] + 2.0).abs() < 1e-9) && (b[2] - a[2]).abs() < 1e-9 && (from_centre(*b) - wall_r).abs() < 1e-6).count();
        assert!(wall_arcs >= 4, "{wall_arcs} wall arcs for two levels");
    }

    #[test]
    fn a_bore_lifts_to_retract_between_levels_not_to_clearance() {
        let (p, t) = bore_on(15.0, &[]);
        let ev = plan(&p, &t, None).unwrap();
        let m = moves(&ev);
        let first = m.iter().position(|(mo, a, b)| matches!(mo, Motion::Arc { .. }) && b[2] < a[2] - 1e-6).expect("first helix");
        // The second level's helix starts at the first level's floor.
        let second = m.iter().position(|(mo, a, b)| matches!(mo, Motion::Arc { .. }) && (a[2] + 3.0).abs() < 1e-6 && b[2] < a[2] - 1e-6).expect("second helix");
        let between = &m[first..second];
        assert!(between.iter().any(|(mo, _, b)| matches!(mo, Motion::Rapid) && (b[2] - 5.0).abs() < 1e-9), "no lift to retract before the second level");
        assert!(between.iter().all(|(_, a, b)| a[2] < 5.0 + 1e-9 && b[2] < 5.0 + 1e-9), "the tool rose above retract between levels");
    }

    #[test]
    fn two_bores_are_each_cut_in_full_and_crossed_at_retract() {
        let (p, t) = bores_on(&[(3.0, -2.0, 6.0), (-20.0, 5.0, 8.0)], &[]);
        let ev = plan(&p, &t, None).unwrap();
        let m = moves(&ev);
        let near = |b: [f64; 3], x: f64, y: f64| (b[0] - x).hypot(b[1] - y);
        let cuts: Vec<[f64; 3]> = m.iter().filter(|(mo, _, _)| matches!(mo, Motion::Linear | Motion::Arc { .. })).map(|(_, _, b)| *b).collect();
        // The first bore is finished before the second starts.
        let last_first = cuts.iter().rposition(|b| near(*b, 3.0, -2.0) < 6.0).unwrap();
        let first_second = cuts.iter().position(|b| near(*b, -20.0, 5.0) < 8.0).unwrap();
        assert!(last_first < first_second, "the bores are interleaved");
        // Each bore's wall circle is cut at its own wall radius (hole radius less the 3 mm tool radius) at the floor.
        let wall = |x: f64, y: f64, r: f64| cuts.iter().any(|b| (b[2] + 4.0).abs() < 1e-9 && (near(*b, x, y) - (r - 3.0)).abs() < 1e-6);
        assert!(wall(3.0, -2.0, 6.0) && wall(-20.0, 5.0, 8.0), "a wall circle is missing");
        // Crossing from one hole to the next is a rapid at retract height.
        assert!(m.iter().any(|(mo, a, b)| matches!(mo, Motion::Rapid) && (a[2] - 5.0).abs() < 1e-9 && (b[2] - 5.0).abs() < 1e-9 && (a[0] - b[0]).abs() > 10.0), "no crossing at retract");
        for (mo, a, b) in &m {
            let across = a[0].is_finite() && ((a[0] - b[0]).abs() > 1e-9 || (a[1] - b[1]).abs() > 1e-9);
            assert!(!matches!(mo, Motion::Rapid) || !across || (a[2] >= 5.0 - 1e-9 && b[2] >= 5.0 - 1e-9), "a rapid crossed below retract: {a:?} -> {b:?}");
        }
    }

    #[test]
    fn climb_bores_turn_clockwise_and_conventional_bores_counter_clockwise() {
        let first_arc_cw = |dir: &str| {
            let (p, t) = bore_on(15.0, &[("cutDirection", Value::from(dir))]);
            let ev = plan(&p, &t, None).unwrap();
            moves(&ev).into_iter().find_map(|(mo, _, _)| if let Motion::Arc { cw, .. } = mo { Some(cw) } else { None }).unwrap()
        };
        assert!(first_arc_cw("climb"));
        assert!(!first_arc_cw("conventional"));
    }

    #[test]
    fn a_bore_refuses_a_tool_as_big_as_the_hole_and_a_hole_with_no_radius() {
        let (p, t) = bore_on(3.0, &[]);
        let err = plan(&p, &t, None).unwrap_err();
        assert!(err.contains("drill"), "{err}");
        let (mut p, t) = bore_on(15.0, &[]);
        p.operations[0].geometry.points[0].radius = None;
        let err = plan(&p, &t, None).unwrap_err();
        assert!(err.contains("radius"), "{err}");
    }

    #[test]
    fn a_bore_with_stock_to_leave_stays_off_the_wall() {
        let (p, t) = bore_on(15.0, &[("radialStockToLeave", Value::from(0.5))]);
        let ev = plan(&p, &t, None).unwrap();
        let wall_r = 15.0 - 3.0 - 0.5;
        let far = moves(&ev).iter().filter(|(mo, _, _)| matches!(mo, Motion::Linear | Motion::Arc { .. })).map(|(_, _, b)| from_centre(*b)).fold(0.0, f64::max);
        assert!((far - wall_r).abs() < 1e-6, "farthest cut {far}, wall circle {wall_r}");
    }

    // ---- Trochoidal slot (D-96) ----

    /// F1's project cut down to one trochoidal operation on a 40 x 8 slot (the floor at Z -4), a 6 mm tool.
    fn slot_on(half_w: f64, half_h: f64, params: &[(&str, Value)]) -> (Project, ToolLibrary) {
        let (mut p, t) = f1();
        let pocket = p.operations.iter().find(|o| o.strategy.id == "pocket.contour_parallel").unwrap().clone();
        let mut g = pocket.geometry.clone();
        g.outline = Some(Loop { vertices: vec![[-half_w, -half_h, 0.0], [half_w, -half_h, 0.0], [half_w, half_h, 0.0], [-half_w, half_h, 0.0]], extra: Default::default() });
        g.islands = Vec::new();
        g.island_tops = Vec::new();
        let mut op = p.new_operation("OP09", "Slot 1", &pocket.setup_id, &pocket.tool_id, g, "slot.trochoidal", Default::default(), None).unwrap();
        for (k, v) in params {
            set_param(&mut op, k, v.clone());
        }
        p.operations = vec![op];
        (p, t)
    }

    #[test]
    fn a_trochoidal_slot_enters_on_a_helix_and_loops_inside_the_walls() {
        let (p, t) = slot_on(20.0, 4.0, &[]);
        let ev = plan(&p, &t, None).unwrap();
        let m = moves(&ev);
        assert!(m.iter().any(|(mo, a, b)| matches!(mo, Motion::Arc { .. }) && b[2] < a[2] - 1e-6), "no helical arc");
        let cuts: Vec<[f64; 3]> = m.iter().filter(|(mo, _, _)| matches!(mo, Motion::Linear | Motion::Arc { .. })).map(|(_, _, b)| *b).collect();
        // The tool-centre region of a 40 x 8 slot with a 6 mm tool: 34 x 2.
        for b in &cuts {
            assert!(b[0].abs() <= 17.0 + 1e-6 && b[1].abs() <= 1.0 + 1e-6, "{b:?} is outside the walls");
        }
        assert!(cuts.iter().any(|b| (b[2] + 4.0).abs() < 1e-9), "the floor, Z -4, is reached");
        // About one loop per advance (0.1 x 6.35 mm) along the 34 mm.
        let at_floor = cuts.iter().filter(|b| (b[2] + 4.0).abs() < 1e-9).count();
        assert!(at_floor > 400, "only {at_floor} moves at the floor");
    }

    #[test]
    fn climb_loops_turn_clockwise_and_conventional_loops_counter_clockwise() {
        let turning = |dir: &str| {
            let (p, t) = slot_on(20.0, 4.0, &[("cutDirection", Value::from(dir))]);
            let ev = plan(&p, &t, None).unwrap();
            let pts: Vec<[f64; 3]> = moves(&ev).into_iter().filter(|(mo, _, b)| matches!(mo, Motion::Linear) && (b[2] + 4.0).abs() < 1e-9).map(|(_, _, b)| b).collect();
            pts.windows(3)
                .map(|w| {
                    let a = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
                    let b = [w[2][0] - w[1][0], w[2][1] - w[1][1]];
                    (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1])
                })
                .sum::<f64>()
        };
        assert!(turning("climb") < -20.0, "climb loops turn clockwise");
        assert!(turning("conventional") > 20.0, "conventional loops turn counter-clockwise");
    }

    #[test]
    fn a_trochoidal_slot_refuses_a_wide_region_and_an_open_outline() {
        let (p, t) = slot_on(20.0, 15.0, &[]);
        let err = plan(&p, &t, None).unwrap_err();
        assert!(err.contains("Adaptive"), "{err}");
        let (mut p, t) = slot_on(20.0, 4.0, &[]);
        p.operations[0].geometry.outline_open = true;
        let err = plan(&p, &t, None).unwrap_err();
        assert!(err.contains("walled"), "{err}");
    }
}
