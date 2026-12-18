//! Stock boxes (spec 8.5, D-80). Both modes are worked out from the model, in the model frame, in mm.
//! A relative box is the model's bounding box plus the offsets. A fixed box has a size (width,
//! depth, height) and a place: per axis, an anchor on the model (min, centre or max) and an offset
//! from it. Each box's min and max are kept in step with these, because the planner and the viewport
//! read them.

use crate::import;
use crate::project::{Anchor, Placement, Project, StockBox, StockMode};

/// A model's bounding box as (min, max) in the model frame.
pub type Bounds = ([f64; 3], [f64; 3]);

/// Rounding of computed stock values, to 1 µm, as the import rounds a model's box (spec 5.1).
fn round_um(v: f64) -> f64 {
    (v * 1e6).round() / 1e6 + 0.0
}

fn round_bounds((min, max): Bounds) -> Bounds {
    (min.map(round_um), max.map(round_um))
}

/// The bounds of a set of solids, as `Bounds`.
pub fn bounds_of(solids: &[tpc_geom::Solid]) -> Bounds {
    let [min, max] = tpc_geom::bounds(solids);
    ([min.x, min.y, min.z], [max.x, max.y, max.z])
}

/// The bounds of the model in a STEP file.
pub fn bounds_of_step(step: &[u8]) -> Result<Bounds, String> {
    let stock = import::model_stock(step)?;
    Ok((stock.min, stock.max))
}

/// The offsets of a relative box must be finite and not negative. A stock smaller than its model
/// is not a stock (D-80).
pub fn check_offsets(s: &StockBox) -> Result<(), String> {
    let values = [("side offset", s.side_offset), ("top offset", s.top_offset), ("bottom offset", s.bottom_offset), ("round up to nearest", s.round_up)];
    for (name, v) in values {
        if !v.is_finite() || v < 0.0 {
            return Err(format!("the stock {name} must be zero or more"));
        }
    }
    Ok(())
}

/// The sizes of a fixed box must be finite and not negative.
pub fn check_size(p: &Placement) -> Result<(), String> {
    if p.size.iter().any(|v| !v.is_finite() || *v < 0.0) {
        return Err("the stock width, depth and height must be zero or more".into());
    }
    Ok(())
}

/// The box a relative stock takes from the model's bounds. The side offset is added to each side
/// in X and Y, the top and bottom offsets to Z. A round-up step grows each axis to the next
/// multiple of the step, and the growth is split equally between the two sides, so the box stays
/// centred on the model. The caller checks the offsets first.
pub fn relative_box(model: Bounds, s: &StockBox) -> Bounds {
    let (lo, hi) = model;
    let mut min = [lo[0] - s.side_offset, lo[1] - s.side_offset, lo[2] - s.bottom_offset];
    let mut max = [hi[0] + s.side_offset, hi[1] + s.side_offset, hi[2] + s.top_offset];
    if s.round_up > 0.0 {
        for axis in 0..3 {
            let size = max[axis] - min[axis];
            // The tolerance stops a size that is a multiple of the step from growing by one step.
            let steps = (size / s.round_up - 1e-9).ceil().max(1.0);
            let growth = steps * s.round_up - size;
            min[axis] -= growth / 2.0;
            max[axis] += growth / 2.0;
        }
    }
    round_bounds((min, max))
}

/// The box a fixed placement gives on the model. Each axis is placed from its anchor (the model's
/// min, its centre, or its max) plus the offset, and is `size` long. The caller checks the sizes.
pub fn fixed_box(model: Bounds, p: &Placement) -> Bounds {
    let (lo, hi) = model;
    let mut min = [0.0; 3];
    let mut max = [0.0; 3];
    for axis in 0..3 {
        let size = p.size[axis];
        let (a, b) = match p.anchor[axis] {
            Anchor::Min => {
                let a = lo[axis] + p.offset[axis];
                (a, a + size)
            }
            Anchor::Max => {
                let b = hi[axis] + p.offset[axis];
                (b - size, b)
            }
            Anchor::Center => {
                let c = (lo[axis] + hi[axis]) / 2.0 + p.offset[axis];
                (c - size / 2.0, c + size / 2.0)
            }
        };
        min[axis] = a;
        max[axis] = b;
    }
    round_bounds((min, max))
}

/// The centred placement of a box with the given min and max: its size, and the offset of its
/// centre from the model's centre. Used for a box stored as min and max alone, and for the card's
/// view of a relative box, so the card shows the place the box already has.
pub fn placement_of_box(min: [f64; 3], max: [f64; 3], model: Bounds) -> Placement {
    let (lo, hi) = model;
    let mut size = [0.0; 3];
    let mut offset = [0.0; 3];
    for axis in 0..3 {
        size[axis] = max[axis] - min[axis];
        offset[axis] = (min[axis] + max[axis]) / 2.0 - (lo[axis] + hi[axis]) / 2.0;
    }
    Placement { size, anchor: [Anchor::Center; 3], offset }
}

/// The placement the Setup card shows for a box. A fixed box shows its own. A box without one (a
/// relative box, or a file's fixed box before it is sized) shows the place it has now, as a centred
/// placement on the model. With no model, the model is taken as the origin.
pub fn card_placement(s: &StockBox, model: Option<Bounds>) -> Placement {
    match &s.placement {
        Some(p) if s.mode == StockMode::Fixed => p.clone(),
        _ => placement_of_box(s.min, s.max, model.unwrap_or(([0.0; 3], [0.0; 3]))),
    }
}

/// Work out a stock box from the model (D-80). With no model (an empty project, D-68) a relative box
/// is left as it is, and so is a fixed box that has no size. A fixed box with a size needs a model.
pub fn resolve(s: &mut StockBox, model: Option<Bounds>) -> Result<(), String> {
    match (s.mode, model) {
        (StockMode::Relative, Some(m)) => {
            check_offsets(s)?;
            (s.min, s.max) = relative_box(m, s);
            s.placement = None;
        }
        (StockMode::Relative, None) => {}
        (StockMode::Fixed, Some(m)) => {
            // A file's fixed box is placed where it stands, so it does not move when it is sized.
            let p = match &s.placement {
                Some(p) => p.clone(),
                None => placement_of_box(s.min, s.max, m),
            };
            check_size(&p)?;
            (s.min, s.max) = fixed_box(m, &p);
            s.placement = Some(p);
        }
        (StockMode::Fixed, None) => match &s.placement {
            Some(p) if p.size != [0.0; 3] => {
                return Err("a fixed size box needs a model; import one first".into());
            }
            Some(_) => (s.min, s.max) = ([0.0; 3], [0.0; 3]),
            None => {}
        },
    }
    Ok(())
}

/// Every setup's stock box is worked out from the model (D-80), so a relative box follows the
/// model and a fixed box keeps its size and anchor.
pub fn resolve_project(project: &mut Project, model: Option<Bounds>) -> Result<(), String> {
    for setup in project.setups.iter_mut() {
        resolve(&mut setup.stock_box, model).map_err(|e| format!("setup '{}': {e}", setup.id))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: Bounds = ([-30.0, -20.0, -10.0], [30.0, 20.0, 5.0]);

    fn relative(side: f64, top: f64, bottom: f64, round: f64) -> StockBox {
        StockBox { side_offset: side, top_offset: top, bottom_offset: bottom, round_up: round, ..StockBox::relative([0.0; 3], [0.0; 3]) }
    }

    fn sized(size: [f64; 3], anchor: [Anchor; 3], offset: [f64; 3]) -> StockBox {
        StockBox { placement: Some(Placement { size, anchor, offset }), ..StockBox::fixed([0.0; 3], [0.0; 3]) }
    }

    #[test]
    fn a_relative_box_with_no_offsets_is_the_model() {
        assert_eq!(relative_box(MODEL, &relative(0.0, 0.0, 0.0, 0.0)), MODEL);
    }

    #[test]
    fn offsets_go_to_the_sides_the_top_and_the_bottom() {
        let (min, max) = relative_box(MODEL, &relative(1.0, 2.0, 3.0, 0.0));
        assert_eq!(min, [-31.0, -21.0, -13.0]);
        assert_eq!(max, [31.0, 21.0, 7.0]);
    }

    #[test]
    fn round_up_grows_each_axis_to_a_multiple_and_keeps_the_box_centred() {
        // X is 60 mm, Y 40 mm, Z 15 mm. Round up to 10 mm: X and Y are unchanged, Z grows 5 mm.
        let (min, max) = relative_box(MODEL, &relative(0.0, 0.0, 0.0, 10.0));
        assert_eq!(min, [-30.0, -20.0, -12.5]);
        assert_eq!(max, [30.0, 20.0, 7.5]);
        // A 61 mm X grows to 70 mm, 4.5 mm on each side.
        let (min, max) = relative_box(([-30.5, -20.0, -10.0], [30.5, 20.0, 5.0]), &relative(0.0, 0.0, 0.0, 10.0));
        assert_eq!(min[0], -35.0);
        assert_eq!(max[0], 35.0);
    }

    #[test]
    fn a_fixed_box_is_placed_by_its_anchor_and_offset() {
        // Min: from the model's min. Max: to the model's max. Center: about the model's centre.
        let p = Placement { size: [10.0, 10.0, 4.0], anchor: [Anchor::Min, Anchor::Center, Anchor::Max], offset: [1.0, 0.0, 2.0] };
        let (min, max) = fixed_box(MODEL, &p);
        assert_eq!(min, [-29.0, -5.0, 3.0]);
        assert_eq!(max, [-19.0, 5.0, 7.0]);
    }

    #[test]
    fn a_fixed_box_follows_its_anchor_and_keeps_its_size_when_the_model_moves() {
        let mut s = sized([10.0, 10.0, 4.0], [Anchor::Min, Anchor::Center, Anchor::Center], [0.0; 3]);
        resolve(&mut s, Some(MODEL)).unwrap();
        assert_eq!(s.min[0], -30.0);
        let moved = ([-40.0, -20.0, -10.0], [20.0, 20.0, 5.0]);
        resolve(&mut s, Some(moved)).unwrap();
        assert_eq!(s.min[0], -40.0, "the anchor moved with the model");
        assert_eq!(s.max[0] - s.min[0], 10.0, "the size did not change");
    }

    #[test]
    fn a_file_box_without_a_placement_keeps_its_place_and_is_sized_on_resolve() {
        let mut s = StockBox::fixed([-45.0, -45.0, -20.0], [45.0, 45.0, 10.0]);
        resolve(&mut s, Some(MODEL)).unwrap();
        assert_eq!(s.min, [-45.0, -45.0, -20.0]);
        assert_eq!(s.max, [45.0, 45.0, 10.0]);
        let p = s.placement.as_ref().expect("sized on resolve");
        assert_eq!(p.size, [90.0, 90.0, 30.0]);
        assert_eq!(p.offset, [0.0, 0.0, -2.5], "the centre is offset from the model's centre (z: -5 against -2.5)");
    }

    #[test]
    fn a_fixed_box_without_a_model_is_left_alone_unless_it_has_a_size() {
        let mut file_box = StockBox::fixed([-1.0; 3], [1.0; 3]);
        resolve(&mut file_box, None).unwrap();
        assert_eq!(file_box.min, [-1.0; 3]);
        let mut sized_box = sized([10.0, 10.0, 10.0], [Anchor::Center; 3], [0.0; 3]);
        assert!(resolve(&mut sized_box, None).unwrap_err().contains("needs a model"));
        let mut empty = sized([0.0; 3], [Anchor::Center; 3], [0.0; 3]);
        resolve(&mut empty, None).unwrap();
        assert_eq!(empty.min, [0.0; 3]);
    }

    #[test]
    fn the_card_shows_a_relative_box_as_a_centred_placement() {
        let mut resolved = relative(1.0, 0.0, 0.0, 0.0);
        resolve(&mut resolved, Some(MODEL)).unwrap();
        let p = card_placement(&resolved, Some(MODEL));
        assert_eq!(p.size, [62.0, 42.0, 15.0], "the side offset is on each side in X and Y");
        assert_eq!(p.offset, [0.0, 0.0, 0.0]);
    }

    #[test]
    fn a_relative_box_follows_the_model_and_refuses_negative_offsets() {
        let mut s = relative(1.0, 0.0, 0.0, 0.0);
        resolve(&mut s, Some(MODEL)).unwrap();
        assert_eq!(s.min[0], -31.0);
        let mut bad = relative(-1.0, 0.0, 0.0, 0.0);
        assert!(resolve(&mut bad, Some(MODEL)).unwrap_err().contains("side offset"));
        let mut nan = relative(f64::NAN, 0.0, 0.0, 0.0);
        assert!(resolve(&mut nan, Some(MODEL)).is_err());
    }

    #[test]
    fn a_file_without_a_mode_is_fixed_and_the_new_keys_are_written_only_when_used() {
        let old: StockBox = serde_json::from_str(r#"{"min":[-1,-1,-1],"max":[1,1,1]}"#).unwrap();
        assert_eq!(old.mode, StockMode::Fixed);
        assert!(old.placement.is_none());
        let rel = StockBox { side_offset: 2.0, ..StockBox::relative([0.0; 3], [1.0; 3]) };
        let text = serde_json::to_string(&rel).unwrap();
        assert!(text.contains("\"mode\":\"relative\"") && text.contains("\"sideOffset\":2.0"), "{text}");
        let back: StockBox = serde_json::from_str(&text).unwrap();
        assert_eq!(back, rel);
        let fixed = serde_json::to_string(&StockBox::fixed([0.0; 3], [1.0; 3])).unwrap();
        assert!(!fixed.contains("placement") && !fixed.contains("mode"), "{fixed}");
        let placed = sized([10.0, 20.0, 30.0], [Anchor::Min, Anchor::Center, Anchor::Max], [1.0, 0.0, -2.0]);
        let text = serde_json::to_string(&placed).unwrap();
        assert!(text.contains("\"size\":[10.0,20.0,30.0]") && text.contains("\"anchor\":[\"min\",\"center\",\"max\"]"), "{text}");
        assert_eq!(serde_json::from_str::<StockBox>(&text).unwrap(), placed);
    }
}
