//! Model update checks (spec 4.6, D-26). A new STEP is checked against each operation's stored
//! coordinates. Loop vertices must lie on an edge of the new model in X and Y (at any height, since
//! the planner cuts a loop's XY), and drill points must match a circle centre in X and Y, both
//! within `TOLERANCE_MM`. Depths and the retract height are
//! checked against the new model and the stock. The frame shift is reported and does not
//! invalidate an operation by itself.
//!
//! S1 reads loop and point coordinates in the model frame. A setup's origin only moves its
//! machine zero (D-66), so the checks read the model frame for any origin. A setup whose X, Y or Z
//! axis is turned is refused.

use crate::project::{DrillPoint, Loop, ModelCheck, Operation, PickKind, Project, Setup, Wcs};
use crate::strategy::{depths, get_path, strategy, Ctx, Machine, Params};
use tpc_geom::offset::Footprint;
use tpc_geom::{bounds, circle_edges, distance_to_edges_xy, CircleEdge, DVec3, Solid};

/// Spec 4.6: the tolerance for every check, in mm.
pub const TOLERANCE_MM: f64 = 0.01;

/// The result for one operation. It is valid when `failures` is empty.
#[derive(Debug, Clone, PartialEq)]
pub struct OpCheck {
    pub op_id: String,
    /// Failed checks, in spec order. Any failure makes the operation invalid.
    pub failures: Vec<String>,
    /// Reported changes that do not invalidate the operation (spec 4.6 check 4).
    pub flags: Vec<String>,
}

impl OpCheck {
    pub fn is_valid(&self) -> bool {
        self.failures.is_empty()
    }

    /// The form stored in the operation (D-54): `None` when every check passed.
    pub fn stored(&self) -> Option<ModelCheck> {
        if self.is_valid() {
            None
        } else {
            Some(ModelCheck { valid: false, failed_checks: self.failures.clone(), extra: Default::default() })
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct UpdateReport {
    /// The largest change in a bounding-box corner coordinate, in mm (spec 4.6 check 1).
    pub frame_shift: f64,
    /// One entry per operation, in file order.
    pub ops: Vec<OpCheck>,
}

/// The solids of a STEP file's bytes, in mm. A file that does not read is an error.
pub fn read_solids(step: &[u8]) -> Result<Vec<Solid>, String> {
    tpc_geom::read_step_bytes(step)
        .map(|f| f.solids)
        .map_err(|e| format!("STEP does not read: {e}"))
}

/// Runs the spec 4.6 checks for every operation. `old` is the current model and `new` the
/// model being imported. Returns an error when the project cannot be checked (an unknown setup,
/// or a setup whose WCS is not the model frame).
pub fn check_model_update(project: &Project, old: &[Solid], new: &[Solid]) -> Result<UpdateReport, String> {
    let [min, max] = bounds(new);
    // The checks read the stock the update would leave: a relative stock follows the new model (D-80).
    let mut project = project.clone();
    crate::stock::resolve_project(&mut project, Some(crate::stock::bounds_of(new)))?;
    let circles = circle_edges(new);
    let levels = model_levels(new);
    let mut ops = Vec::with_capacity(project.operations.len());
    for op in &project.operations {
        let setup = setup_for(&project, op)?;
        ops.push(check_op(op, setup, new, &circles, &levels, [min, max]));
    }
    Ok(UpdateReport { frame_shift: frame_shift(old, new), ops })
}

/// Runs the same checks for one operation against `model`. Used when an operation's geometry is
/// edited, so the stored result matches the geometry (spec 4.5, D-57). `op` may be a candidate
/// that is not yet in `project`.
pub fn check_operation_model(project: &Project, op: &Operation, model: &[Solid]) -> Result<OpCheck, String> {
    let setup = setup_for(project, op)?;
    Ok(check_op(op, setup, model, &circle_edges(model), &model_levels(model), bounds(model)))
}

/// The Z of every edge point of the model. A picked floor must be one of these (D-81).
fn model_levels(model: &[Solid]) -> Vec<f64> {
    tpc_geom::edges::model_edges(model).iter().flat_map(|e| e.points.iter().map(|p| p.z)).collect()
}

fn setup_for<'a>(project: &'a Project, op: &Operation) -> Result<&'a Setup, String> {
    let setup = project
        .setups
        .iter()
        .find(|s| s.id == op.setup_id)
        .ok_or_else(|| format!("operation {} names unknown setup {}", op.id, op.setup_id))?;
    if !is_model_frame(&setup.wcs) {
        return Err(format!(
            "setup {} turns its X, Y or Z axis; the model checks take model-frame coordinates",
            setup.id
        ));
    }
    Ok(setup)
}

fn check_op(
    op: &Operation,
    setup: &Setup,
    new: &[Solid],
    circles: &[CircleEdge],
    levels: &[f64],
    [min, max]: [DVec3; 2],
) -> OpCheck {
    let p = &op.strategy.parameters;
    // The depths the planner would use on the new model (D-81): the top from the stock or the new
    // model's top, the bottom from the picked floor. A missing or unknown strategy has none.
    let derived = strategy(&op.strategy.id).and_then(|s| {
        let ctx = Ctx {
            stock_top: setup.stock_box.max[2],
            stock_bottom: setup.stock_box.min[2],
            tool_diameter: 0.0,
            flutes: 0,
            drill: false,
            machine: Machine::NONE,
            model_top: Some(max.z),
            picked_bottom: op.geometry.bottom,
            floor_pick: false,
        };
        depths(s, ctx, p).ok()
    });
    let depth_top = derived.and_then(|d| d.top);
    let depth_bottom = derived.and_then(|d| d.bottom.or(d.z_bottom));
    let mut check = OpCheck { op_id: op.id.clone(), failures: Vec::new(), flags: Vec::new() };

    // Check 5: a picked floor (or hole bottom) must still be a level of the new model.
    if let Some(zb) = op.geometry.bottom {
        if !levels.iter().any(|z| (z - zb).abs() <= TOLERANCE_MM) {
            check.failures.push(format!("the picked floor at Z {zb} is not a level of the new model"));
        }
    }

    // Check 2: each outline and island vertex lies on a model edge in XY, at any height. The planner
    // cuts the loop's XY at the operation's depths, so the height of the picked edge does not matter.
    let is_bore = op.strategy.id == crate::strategy::BORE_ID;
    let loops = op
        .geometry
        .outline
        .iter()
        .map(|l| ("outline", l))
        .chain(op.geometry.islands.iter().map(|l| ("island", l)));
    for (kind, lp) in loops {
        check_loop(&mut check, kind, lp, new);
    }

    // Check 7 (D-88): an outside contour is cut from the stock top down to the bottom loop, so model
    // above the loop that lies outside it would be cut into. A floor pick clears inside, so it is not
    // checked this way.
    if op.strategy.id == "contour" && op.geometry.pick != Some(PickKind::Floor) {
        if let (Some(outline), Some(zb)) = (&op.geometry.outline, op.geometry.bottom) {
            check_overhang(&mut check, outline, zb, new);
        }
    }

    // Check 3: each drill point matches a circle centre in X and Y. A bore (D-97) is checked as a circle: its
    // centre and radius match a circular edge of the model.
    for (i, pt) in op.geometry.points.iter().enumerate() {
        // A non-finite coordinate has no distance, so it is reported as such, not as "inf mm".
        if !pt.x.is_finite() || !pt.y.is_finite() {
            check.failures.push(format!("drill point {i} is not a finite number"));
            continue;
        }
        if is_bore {
            check_bore(&mut check, i, pt, circles);
            continue;
        }
        let d = circles
            .iter()
            .map(|c| (c.centre.x - pt.x).hypot(c.centre.y - pt.y))
            .fold(f64::INFINITY, f64::min);
        if d > TOLERANCE_MM {
            check.failures.push(format!(
                "drill point {i} ({}, {}) is {d:.3} mm from the nearest circle centre",
                pt.x, pt.y
            ));
        }
    }

    // Check 4: depthBottom may not be below the new model's bottom. A model top below depthTop
    // is flagged, and the operation stays valid.
    if let Some(zb) = depth_bottom {
        if zb < min.z - TOLERANCE_MM {
            check.failures.push(format!("depth bottom {zb} is below the new model bottom {:.3}", min.z));
        }
    }
    if let Some(zt) = depth_top {
        if max.z < zt - TOLERANCE_MM {
            check.flags.push(format!("new model top {:.3} is below depthTop {zt}", max.z));
        }
    }

    // Check 6 (D-3): the retract height is at or above the stock top.
    let stock_top = setup.stock_box.max[2];
    match number(p, "heights.retract") {
        Some(r) if r < stock_top - TOLERANCE_MM => {
            check.failures.push(format!("heights.retract {r} is below the stock top {stock_top}"));
        }
        Some(_) => {}
        None => check.failures.push("heights.retract is missing".to_string()),
    }
    check
}

/// Check (D-97): a bore's circle matches a circular edge of the model, in centre and radius.
fn check_bore(check: &mut OpCheck, i: usize, pt: &DrillPoint, circles: &[CircleEdge]) {
    let Some(r) = pt.radius.filter(|r| r.is_finite() && *r > 0.0) else {
        check.failures.push(format!("bore {i} has no hole radius: pick the hole's wall"));
        return;
    };
    let near = circles
        .iter()
        .any(|c| (c.centre.x - pt.x).hypot(c.centre.y - pt.y) <= TOLERANCE_MM && (c.radius - r).abs() <= TOLERANCE_MM);
    if !near {
        check.failures.push(format!("bore at ({:.3}, {:.3}) radius {r:.3} is not a hole of the model", pt.x, pt.y));
    }
}

fn check_loop(check: &mut OpCheck, kind: &str, lp: &Loop, new: &[Solid]) {
    for (i, v) in lp.vertices.iter().enumerate() {
        if !v.iter().all(|c| c.is_finite()) {
            check.failures.push(format!("{kind} vertex {i} is not a finite number"));
            continue;
        }
        let d = distance_to_edges_xy(new, v[0], v[1]);
        if d > TOLERANCE_MM {
            check.failures.push(format!("{kind} vertex {i} is {d:.3} mm from the nearest edge"));
        }
    }
}

/// Check 7 (D-88): the first model point above `bottom` that lies outside the outline. A loop with
/// fewer than three vertices, or a vertex that is not finite, has no area here, so check 2 reports it.
fn check_overhang(check: &mut OpCheck, outline: &Loop, bottom: f64, new: &[Solid]) {
    if outline.vertices.len() < 3 || outline.vertices.iter().any(|v| !v.iter().all(|c| c.is_finite())) {
        return;
    }
    let Ok(footprint) = Footprint::new(&outline.vertices) else { return };
    let edges = tpc_geom::edges::model_edges(new);
    let hit = edges
        .iter()
        .flat_map(|e| e.points.iter())
        .find(|p| p.z > bottom + TOLERANCE_MM && !footprint.covers([p.x, p.y], TOLERANCE_MM));
    if let Some(p) = hit {
        check.failures.push(format!(
            "the model is wider above the bottom loop at ({:.3}, {:.3}) Z {:.3}: an outside contour would cut into it (overhang)",
            p.x, p.y, p.z
        ));
    }
}

fn number(p: &Params, key: &str) -> Option<f64> {
    get_path(p, key).and_then(|v| v.as_f64())
}

/// The checks take model-frame coordinates. A setup's origin moves only its machine zero (spec
/// 5.3, D-66), so a moved origin is checked the same way. Turned axes are not.
fn is_model_frame(wcs: &Wcs) -> bool {
    wcs.x == [1.0, 0.0, 0.0] && wcs.y == [0.0, 1.0, 0.0] && wcs.z == [0.0, 0.0, 1.0]
}

/// The largest change in any bounding-box corner coordinate, in mm.
fn frame_shift(old: &[Solid], new: &[Solid]) -> f64 {
    let [a_min, a_max] = bounds(old);
    let [b_min, b_max] = bounds(new);
    (b_min - a_min).abs().max_element().max((b_max - a_max).abs().max_element())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::load_project;
    use serde_json::json;
    use std::path::PathBuf;
    use tpc_geom::{f1_fixture_part, F1Fixture};

    fn f1_project() -> Project {
        let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../testdata/f1/f1.tpc"));
        let mut project = load_project(&path).unwrap().project;
        crate::project::carry_legacy_depths(&mut project);
        project
    }

    fn f1_model() -> Vec<Solid> {
        f1_fixture_part(F1Fixture::Base).unwrap()
    }

    /// A 40 × 20 block from `z_bottom` to `z_top`, with its top edges at Z `z_top`.
    fn block(z_bottom: f64, z_top: f64) -> Vec<Solid> {
        vec![Solid::cube(DVec3::new(-20.0, -10.0, z_bottom), DVec3::new(20.0, 10.0, z_top))]
    }

    fn op_mut<'a>(p: &'a mut Project, id: &str) -> &'a mut Operation {
        p.operations.iter_mut().find(|o| o.id == id).unwrap()
    }

    /// The project with only `id` left, so a result is about that operation alone.
    fn only(mut p: Project, id: &str) -> Project {
        p.operations.retain(|o| o.id == id);
        p
    }

    /// Removes the outline, islands and points, so only depths and retract are checked.
    fn without_loops_or_points(p: &mut Project, id: &str) {
        let op = op_mut(p, id);
        op.geometry.outline = None;
        op.geometry.islands.clear();
        op.geometry.points.clear();
    }

    fn check_of(p: &Project, id: &str, new: &[Solid]) -> OpCheck {
        let report = check_model_update(p, &f1_model(), new).unwrap();
        report.ops.into_iter().find(|c| c.op_id == id).unwrap()
    }

    /// Sets the picked floor of an operation to `z`. Each test's model has a level there.
    fn floor_at(p: &mut Project, id: &str, z: f64) {
        op_mut(p, id).geometry.bottom = Some(z);
    }

    fn contour_with_outline(vertices: &[[f64; 3]]) -> Project {
        let mut p = only(f1_project(), "OP02");
        op_mut(&mut p, "OP02").geometry.outline = Some(Loop { vertices: vertices.to_vec(), extra: Default::default() });
        // The block's bottom is at Z -20.
        floor_at(&mut p, "OP02", -20.0);
        p
    }

    /// A 40 × 20 block up to Z -10, with a 60 × 20 flange from -10 to 0 on top of it.
    fn flange() -> Vec<Solid> {
        vec![
            Solid::cube(DVec3::new(-20.0, -10.0, -20.0), DVec3::new(20.0, 10.0, -10.0)),
            Solid::cube(DVec3::new(-30.0, -10.0, -10.0), DVec3::new(30.0, 10.0, 0.0)),
        ]
    }

    #[test]
    fn an_outside_contour_under_a_flange_is_refused_as_an_overhang() {
        // The flange is wider than the bottom loop above it, so the outside cut would go into it (D-88).
        let p = contour_with_outline(&[[20.0, -10.0, 0.0], [20.0, 10.0, 0.0], [-20.0, 10.0, 0.0], [-20.0, -10.0, 0.0]]);
        let c = check_of(&p, "OP02", &flange());
        assert!(c.failures.iter().any(|f| f.contains("overhang")), "failures: {:?}", c.failures);
    }

    #[test]
    fn a_floor_pick_is_not_checked_for_an_overhang() {
        // A floor pick clears inside its outline, so model above the floor outside it is not an overhang.
        let mut p = contour_with_outline(&[[20.0, -10.0, 0.0], [20.0, 10.0, 0.0], [-20.0, 10.0, 0.0], [-20.0, -10.0, 0.0]]);
        op_mut(&mut p, "OP02").geometry.pick = Some(crate::project::PickKind::Floor);
        let c = check_of(&p, "OP02", &flange());
        assert!(!c.failures.iter().any(|f| f.contains("overhang")), "failures: {:?}", c.failures);
    }

    #[test]
    fn loop_vertex_9_microns_off_a_line_edge_passes() {
        let p = contour_with_outline(&[[20.009, 0.0, 0.0], [20.0, 5.0, 0.0]]);
        let c = check_of(&p, "OP02", &block(-20.0, 0.0));
        assert!(c.is_valid(), "failures: {:?}", c.failures);
    }

    #[test]
    fn a_loop_picked_on_the_bottom_edge_is_valid_at_a_depth_top_near_the_part_top() {
        // The block's bottom edges are at Z -20, and OP02's depthTop is 0. A loop vertex is (x, y,
        // bulge) and has no Z, so a loop on the bottom edge is the same XY outline as one on the top.
        // The old check placed it at depthTop in 3D and failed it; the XY check passes it. The outline
        // is the block's full rectangle, since check 7 (D-88) refuses a block wider than the loop.
        let p = contour_with_outline(&[[20.0, -10.0, 0.0], [20.0, 10.0, 0.0], [-20.0, 10.0, 0.0], [-20.0, -10.0, 0.0]]);
        let c = check_of(&p, "OP02", &block(-20.0, 0.0));
        assert!(c.is_valid(), "failures: {:?}", c.failures);
    }

    #[test]
    fn a_loop_vertex_off_every_edge_in_xy_fails_at_any_height() {
        let p = contour_with_outline(&[[20.0, -10.0, 0.0], [25.0, 0.0, 0.0]]);
        let c = check_of(&p, "OP02", &block(-20.0, 0.0));
        assert!(c.failures.iter().any(|f| f.starts_with("outline vertex 1 is ")), "failures: {:?}", c.failures);
    }

    #[test]
    fn a_loop_vertex_with_a_nan_coordinate_fails_and_does_not_pass() {
        let p = contour_with_outline(&[[f64::NAN, 0.0, 0.0], [20.0, 5.0, 0.0]]);
        let c = check_of(&p, "OP02", &block(-20.0, 0.0));
        assert!(c.failures.iter().any(|f| f == "outline vertex 0 is not a finite number"), "failures: {:?}", c.failures);
    }

    #[test]
    fn a_drill_point_with_a_nan_coordinate_fails_as_not_finite() {
        let mut p = only(f1_project(), "OP03");
        p.operations.iter_mut().find(|o| o.id == "OP03").unwrap().geometry.points[0].x = f64::NAN;
        let c = check_of(&p, "OP03", &f1_model());
        assert!(c.failures.iter().any(|f| f == "drill point 0 is not a finite number"), "failures: {:?}", c.failures);
    }

    #[test]
    fn loop_vertex_11_microns_off_a_line_edge_fails() {
        let p = contour_with_outline(&[[20.011, 0.0, 0.0], [20.0, 5.0, 0.0]]);
        let c = check_of(&p, "OP02", &block(-20.0, 0.0));
        assert_eq!(c.failures.len(), 1, "failures: {:?}", c.failures);
        assert!(c.failures[0].starts_with("outline vertex 0"), "{:?}", c.failures);
    }

    #[test]
    fn island_vertex_on_a_circle_edge_passes_and_11_microns_off_fails() {
        let mut p = only(f1_project(), "OP01");
        op_mut(&mut p, "OP01").geometry.islands =
            vec![Loop { vertices: vec![[3.009, 0.0, -1.0], [-3.0, 0.0, -1.0]], extra: Default::default() }];
        assert!(check_of(&p, "OP01", &f1_model()).is_valid());

        op_mut(&mut p, "OP01").geometry.islands[0].vertices[0] = [3.011, 0.0, -1.0];
        let c = check_of(&p, "OP01", &f1_model());
        assert!(c.failures.iter().any(|f| f.starts_with("island vertex 0")), "{:?}", c.failures);
    }

    #[test]
    fn drill_point_9_microns_off_a_circle_centre_passes_and_11_microns_fails() {
        let mut p = only(f1_project(), "OP03");
        op_mut(&mut p, "OP03").geometry.points[0].x = -26.009;
        assert!(check_of(&p, "OP03", &f1_model()).is_valid());

        op_mut(&mut p, "OP03").geometry.points[0].x = -26.011;
        assert!(!check_of(&p, "OP03", &f1_model()).is_valid());
    }

    #[test]
    fn drill_point_tolerance_is_radial_in_x_and_y_not_per_axis() {
        // Each axis is 0.009 mm off, which is inside 0.01 per axis, but the radial offset is 0.0127 mm.
        let mut p = only(f1_project(), "OP03");
        op_mut(&mut p, "OP03").geometry.points[0].x = -26.009;
        op_mut(&mut p, "OP03").geometry.points[0].y = 0.009;
        assert!(!check_of(&p, "OP03", &f1_model()).is_valid());
    }

    #[test]
    fn drill_point_with_no_circle_edge_fails() {
        let p = only(f1_project(), "OP03");
        let c = check_of(&p, "OP03", &block(-20.0, 0.0));
        assert!(c.failures.iter().any(|f| f.starts_with("drill point 0")), "{:?}", c.failures);
    }

    #[test]
    fn depth_bottom_9_microns_below_the_new_bottom_passes_and_11_microns_fails() {
        let mut p = only(f1_project(), "OP01");
        without_loops_or_points(&mut p, "OP01");
        // The picked floor is the block's bottom at Z -6; the offset carries the depth.
        floor_at(&mut p, "OP01", -6.0);
        op_mut(&mut p, "OP01").strategy.parameters.insert("depthBottomOffset".into(), json!(-0.009));
        assert!(check_of(&p, "OP01", &block(-6.0, 0.0)).is_valid());

        op_mut(&mut p, "OP01").strategy.parameters.insert("depthBottomOffset".into(), json!(-0.011));
        let c = check_of(&p, "OP01", &block(-6.0, 0.0));
        assert!(c.failures.iter().any(|f| f.starts_with("depth bottom")), "{:?}", c.failures);
    }

    #[test]
    fn model_top_below_depth_top_is_flagged_and_the_operation_stays_valid() {
        let mut p = only(f1_project(), "OP01");
        without_loops_or_points(&mut p, "OP01");
        floor_at(&mut p, "OP01", -20.0);
        let c = check_of(&p, "OP01", &block(-20.0, -2.0));
        assert!(c.is_valid(), "failures: {:?}", c.failures);
        assert_eq!(c.flags.len(), 1, "flags: {:?}", c.flags);
    }

    #[test]
    fn retract_9_microns_below_the_stock_top_passes_and_11_microns_fails() {
        let mut p = only(f1_project(), "OP01");
        without_loops_or_points(&mut p, "OP01");
        floor_at(&mut p, "OP01", -20.0);
        let heights = |v: f64| json!({ "clearance": 25, "retract": v, "feed": 5 });
        op_mut(&mut p, "OP01").strategy.parameters.insert("heights".into(), heights(-0.009));
        assert!(check_of(&p, "OP01", &block(-20.0, 0.0)).is_valid());

        op_mut(&mut p, "OP01").strategy.parameters.insert("heights".into(), heights(-0.011));
        let c = check_of(&p, "OP01", &block(-20.0, 0.0));
        assert!(c.failures.iter().any(|f| f.starts_with("heights.retract")), "{:?}", c.failures);
    }

    #[test]
    fn frame_shift_is_the_largest_bounding_box_corner_change() {
        let p = f1_project();
        let shifted = f1_fixture_part(F1Fixture::Shifted).unwrap();
        let report = check_model_update(&p, &f1_model(), &shifted).unwrap();
        assert!((report.frame_shift - 3.0).abs() < 1e-6, "shift {}", report.frame_shift);

        let shallow = f1_fixture_part(F1Fixture::ShallowBottom).unwrap();
        let report = check_model_update(&p, &f1_model(), &shallow).unwrap();
        assert!((report.frame_shift - 14.0).abs() < 1e-6, "shift {}", report.frame_shift);
    }

    #[test]
    fn a_setup_with_turned_axes_is_refused() {
        let mut p = f1_project();
        p.setups[0].wcs.x = [0.0, 1.0, 0.0];
        p.setups[0].wcs.y = [-1.0, 0.0, 0.0];
        let err = check_model_update(&p, &f1_model(), &f1_model()).unwrap_err();
        assert!(err.contains("turns"), "{err}");
    }

    #[test]
    fn a_setup_with_a_moved_origin_is_checked_in_the_model_frame() {
        let mut p = f1_project();
        p.setups[0].wcs.origin = [100.0, 50.0, 0.0];
        assert!(check_model_update(&p, &f1_model(), &f1_model()).is_ok());
    }
}
