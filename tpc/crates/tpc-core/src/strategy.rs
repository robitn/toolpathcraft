//! Strategy declarations and parameter resolution (spec 4.4, D-19).
//!
//! Each strategy is a list of parameter groups. Each group declares its keys, types,
//! defaults, ranges, and visibility. The operation dialog (spec 8.4) will be built from
//! these declarations. This module also resolves values through the four layers
//! (built-in, user preset, project defaults, operation), validates them, and gives the
//! planner a typed view (`OpSettings`).
//!
//! Parameter keys may be dotted (`heights.retract`), and they map to nested JSON objects.

use serde_json::{Map, Value};

/// Schema version of every S1 strategy declaration (spec 4.4).
pub const SCHEMA_VERSION: u32 = 1;

/// Parameter values as stored in an operation (layer 4) or a defaults layer.
pub type Params = Map<String, Value>;

/// A named rule that gives a default or a bound. Rules depend on the operation's setup and tool.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Rule {
    Lit(f64),
    /// Top of the setup's stock box (Z).
    StockTop,
    /// Stock top plus a fixed offset, for example `stockTop + 5`.
    StockTopPlus(f64),
    ToolDiameter,
    /// A fraction of the tool diameter, for example `0.4 * toolDiameter`.
    ToolDiameterTimes(f64),
    /// Bottom of the setup's stock box (Z).
    StockBottom,
    /// The machine's clearance height when the profile sets one, else stock top + 25 mm.
    Clearance,
    /// Spindle speed from the built-in surface speed, capped by the machine (linked, spec 8.4).
    SpindleRpm,
    /// Cutting feed from the built-in chip load, the flutes and the spindle speed (linked).
    FeedXY,
    /// One third of the cutting feed, the plunge feed.
    FeedZ,
}

/// Machine profile values that the built-in values depend on (spec 7.2). `None` means the
/// profile does not set the value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Machine {
    pub clearance_z: Option<f64>,
    pub max_spindle_rpm: Option<f64>,
    pub max_feed: Option<f64>,
}

impl Machine {
    pub const NONE: Machine = Machine { clearance_z: None, max_spindle_rpm: None, max_feed: None };
}

/// Context for evaluating rules: the setup's stock, the tool and the machine.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ctx {
    pub stock_top: f64,
    pub stock_bottom: f64,
    pub tool_diameter: f64,
    pub flutes: u32,
    /// A drill, which uses its own cutting data.
    pub drill: bool,
    pub machine: Machine,
    /// The model's top Z, when the model is loaded. Needed for a depth that starts from the model top.
    pub model_top: Option<f64>,
    /// The Z of the picked floor face, or of the picked hole's bottom (D-81). `None` means no pick.
    pub picked_bottom: Option<f64>,
    /// A contour picked on a floor face: it clears inside its outline, so it needs a stepover (D-88).
    pub floor_pick: bool,
}

// Built-in cutting data (placeholders until the tool library holds cutting-data presets).
// Surface speed in m/min, chip load in mm per tooth. Z feed is one third of the XY feed.
pub(crate) const MILL_SURFACE_SPEED: f64 = 200.0;
pub(crate) const MILL_CHIP_LOAD: f64 = 0.05;
pub(crate) const DRILL_SURFACE_SPEED: f64 = 30.0;
pub(crate) const DRILL_CHIP_LOAD: f64 = 0.05;
const Z_FEED_FRACTION: f64 = 1.0 / 3.0;
const CLEARANCE_ABOVE_STOCK: f64 = 25.0;

/// The clearance an operation gets by default on a setup (spec 4.4): the stock top plus the
/// profile's `clearance_z`, or 25 mm above the stock top when the profile has none.
pub fn standard_clearance(stock_top: f64, machine: &Machine) -> f64 {
    stock_top + machine.clearance_z.unwrap_or(CLEARANCE_ABOVE_STOCK)
}

/// The built-in cutting data for a mill or a drill: (surface speed in m/min, chip load in mm per tooth).
pub fn built_in_cutting(drill: bool) -> (f64, f64) {
    if drill {
        (DRILL_SURFACE_SPEED, DRILL_CHIP_LOAD)
    } else {
        (MILL_SURFACE_SPEED, MILL_CHIP_LOAD)
    }
}

/// The linked speed and feed values (spec 4.4, 8.4, D-61) for a cutting data pair, on a cutter of
/// this diameter and flutes: spindle speed from the surface speed, Feed XY from the chip load,
/// the flutes and the spindle speed, and Feed Z one third of Feed XY. Each is rounded to a whole
/// number, then capped by the machine profile. The built-in data and a material preset (D-62)
/// both go through this rule.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Linked {
    pub spindle_rpm: f64,
    pub feed_xy: f64,
    pub feed_z: f64,
}

pub fn linked(diameter: f64, flutes: u32, machine: Machine, surface_speed: f64, chip_load: f64) -> Linked {
    let rpm = (surface_speed * 1000.0 / (std::f64::consts::PI * diameter)).round();
    let rpm = machine.max_spindle_rpm.map_or(rpm, |m| rpm.min(m));
    let feed = (chip_load * f64::from(flutes) * rpm).round();
    let feed = machine.max_feed.map_or(feed, |m| feed.min(m));
    Linked { spindle_rpm: rpm, feed_xy: feed, feed_z: (feed * Z_FEED_FRACTION).round() }
}

/// The built-in linked values for a context (the cutting data follows the tool kind).
fn built_in_linked(c: Ctx) -> Linked {
    let (vc, fz) = built_in_cutting(c.drill);
    linked(c.tool_diameter, c.flutes, c.machine, vc, fz)
}

impl Rule {
    /// The rule's value for this context. A plain match over the enum; no code is evaluated.
    pub fn value_in(self, c: Ctx) -> f64 {
        match self {
            Rule::Lit(v) => v,
            Rule::StockTop => c.stock_top,
            Rule::StockTopPlus(d) => c.stock_top + d,
            Rule::ToolDiameter => c.tool_diameter,
            Rule::ToolDiameterTimes(f) => f * c.tool_diameter,
            Rule::StockBottom => c.stock_bottom,
            // The profile's clearance is a height above the stock top, so a model that sits high in the
            // STEP's frame still has clearance above retract (v4.63).
            Rule::Clearance => standard_clearance(c.stock_top, &c.machine),
            Rule::SpindleRpm => built_in_linked(c).spindle_rpm,
            Rule::FeedXY => built_in_linked(c).feed_xy,
            Rule::FeedZ => built_in_linked(c).feed_z,
        }
    }
}

/// Declared type of a parameter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ty {
    /// mm
    Length,
    /// mm/min
    Feed,
    /// rpm
    Speed,
    Integer,
    Number,
    Enum(&'static [&'static str]),
    Boolean,
    Text,
}

/// A built-in default: a numeric rule or a fixed string.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Dflt {
    Num(Rule),
    Str(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bound {
    pub rule: Rule,
    /// If true, the bound itself is not allowed (`> min` rather than `>= min`).
    pub exclusive: bool,
}

/// Visibility rule: a field is shown (and required) only when the condition holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Vis {
    Equals(&'static str, &'static str),
    NotEquals(&'static str, &'static str),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Decl {
    pub key: &'static str,
    pub group: &'static str,
    pub ty: Ty,
    pub unit: &'static str,
    pub default: Option<Dflt>,
    pub min: Option<Bound>,
    pub max: Option<Bound>,
    pub visible: Option<Vis>,
    pub help: &'static str,
}

/// Which mill or drill family a strategy belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Contour,
    Pocket,
    Drill,
    /// Face milling: parallel passes over the whole stock top (spec 5.5, D-94).
    Face,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Strategy {
    pub id: &'static str,
    pub kind: Kind,
    pub groups: &'static [&'static [Decl]],
}

impl Strategy {
    /// Every declaration of this strategy, in group order.
    pub fn decls(&self) -> impl Iterator<Item = &'static Decl> {
        self.groups.iter().flat_map(|g| g.iter())
    }

    pub fn decl(&self, key: &str) -> Option<&'static Decl> {
        self.decls().find(|d| d.key == key)
    }
}

const ABOVE_ZERO: Bound = Bound { rule: Rule::Lit(0.0), exclusive: true };
const NOT_BELOW_ZERO: Bound = Bound { rule: Rule::Lit(0.0), exclusive: false };
const NOT_BELOW_STOCK_TOP: Bound = Bound { rule: Rule::StockTop, exclusive: false };

const COOLANT_VALUES: &[&str] = &["flood", "off"];
const CYCLE_VALUES: &[&str] = &["G81", "G83"];
const LEAD_IN_VALUES: &[&str] = &["none", "arc", "line"];
const CUT_DIRECTION_VALUES: &[&str] = &["climb", "conventional"];
const ROUGHING_VALUES: &[&str] = &["none", "stockEdge"];
const DEPTH_FROM_VALUES: &[&str] = &["stockTop", "modelTop"];
const FACE_PATTERN_VALUES: &[&str] = &["oneWay", "zigzag"];
const FACE_DIRECTION_VALUES: &[&str] = &["longSide", "shortSide", "angle"];

// Common groups (spec 4.4, "Common groups").

const TOOL_SPEEDS: &[Decl] = &[
    Decl { key: "feedXY", group: "Tool & Speeds", ty: Ty::Feed, unit: "mm/min", default: Some(Dflt::Num(Rule::FeedXY)),
        min: Some(ABOVE_ZERO), max: None, visible: None, help: "Cutting feed in XY." },
    Decl { key: "feedZ", group: "Tool & Speeds", ty: Ty::Feed, unit: "mm/min", default: Some(Dflt::Num(Rule::FeedZ)),
        min: Some(ABOVE_ZERO), max: None, visible: None, help: "Plunge feed in Z. Drill feed for cycles." },
    Decl { key: "spindleRpm", group: "Tool & Speeds", ty: Ty::Speed, unit: "rpm", default: Some(Dflt::Num(Rule::SpindleRpm)),
        min: Some(ABOVE_ZERO), max: None, visible: None, help: "Spindle speed." },
    Decl { key: "coolant", group: "Tool & Speeds", ty: Ty::Enum(COOLANT_VALUES), unit: "", default: Some(Dflt::Str("flood")),
        min: None, max: None, visible: None, help: "Coolant for the operation. Values as the dialect defines them (Section 7.3)." },
];

const HEIGHTS: &[Decl] = &[
    Decl { key: "heights.clearance", group: "Heights", ty: Ty::Length, unit: "mm", default: Some(Dflt::Num(Rule::Clearance)),
        min: None, max: None, visible: None, help: "Height used for rapids between operations and tool changes." },
    Decl { key: "heights.retract", group: "Heights", ty: Ty::Length, unit: "mm",
        default: Some(Dflt::Num(Rule::StockTopPlus(5.0))),
        min: Some(NOT_BELOW_STOCK_TOP), max: None, visible: None,
        help: "Height between passes. Must be at or above the stock top (D-3)." },
    Decl { key: "heights.feed", group: "Heights", ty: Ty::Length, unit: "mm", default: Some(Dflt::Num(Rule::StockTopPlus(2.0))),
        min: None, max: None, visible: None, help: "Height where the feed rate starts for plunges." },
];

// Depths (D-81). The top is a start point plus an offset. The bottom is the picked floor face
// (or the picked hole's bottom) plus an offset. The depths are derived when the program is
// planned, so they follow the stock and the model.
const GEOMETRY_DEPTHS: &[Decl] = &[
    Decl { key: "depthTopFrom", group: "Geometry", ty: Ty::Enum(DEPTH_FROM_VALUES), unit: "", default: Some(Dflt::Str("stockTop")),
        min: None, max: None, visible: None, help: "Where the top is measured from: the stock top (default) or the model top." },
    Decl { key: "depthTopOffset", group: "Geometry", ty: Ty::Length, unit: "mm", default: Some(Dflt::Num(Rule::Lit(0.0))),
        min: None, max: None, visible: None, help: "Offset of the top from its start point. Positive is up." },
    Decl { key: "depthBottomOffset", group: "Geometry", ty: Ty::Length, unit: "mm", default: Some(Dflt::Num(Rule::Lit(0.0))),
        min: None, max: None, visible: None, help: "Offset of the bottom from the picked floor face. Positive is up." },
];

const CONTOUR_PASSES: &[Decl] = &[
    Decl { key: "stepdown", group: "Passes", ty: Ty::Length, unit: "mm", default: Some(Dflt::Num(Rule::ToolDiameterTimes(1.0 / 3.0))),
        min: Some(ABOVE_ZERO), max: None, visible: None, help: "Depth per level." },
    Decl { key: "roughing", group: "Passes", ty: Ty::Enum(ROUGHING_VALUES), unit: "", default: Some(Dflt::Str("none")),
        min: None, max: None, visible: None,
        help: "None: the contour is cut in its finishing loop only (default). Stock edge: first rough inward from the stock edge by stepover passes, where the stock is larger than the part (D-87)." },
    Decl { key: "stepover", group: "Passes", ty: Ty::Length, unit: "mm",
        default: Some(Dflt::Num(Rule::ToolDiameterTimes(0.4))),
        min: Some(ABOVE_ZERO), max: Some(Bound { rule: Rule::ToolDiameter, exclusive: false }),
        visible: None,
        help: "Radial stepover: of the roughing passes from the stock edge (roughing Stock edge), and of the floor clear when the contour is picked on a floor face (D-88). Not used by an outside contour." },
    Decl { key: "radialStockToLeave", group: "Passes", ty: Ty::Length, unit: "mm",
        default: Some(Dflt::Num(Rule::Lit(0.0))), min: Some(NOT_BELOW_ZERO), max: None, visible: None,
        help: "Radial stock to leave: the sideways allowance left for a later pass." },
    Decl { key: "axialStockToLeave", group: "Passes", ty: Ty::Length, unit: "mm",
        default: Some(Dflt::Num(Rule::Lit(0.0))), min: Some(NOT_BELOW_ZERO), max: None, visible: None,
        help: "Axial stock to leave: the allowance left above the picked floor for a finishing pass." },
    Decl { key: "cutDirection", group: "Passes", ty: Ty::Enum(CUT_DIRECTION_VALUES), unit: "", default: Some(Dflt::Str("climb")),
        min: None, max: None, visible: None,
        help: "Climb: the material is on the left of travel, which is climb under M3. Pocket outer loops are clockwise, islands counter-clockwise, and contours counter-clockwise. Conventional reverses every loop (spec 5.2, D-71)." },
];

const POCKET_PASSES: &[Decl] = &[
    Decl { key: "stepdown", group: "Passes", ty: Ty::Length, unit: "mm", default: Some(Dflt::Num(Rule::ToolDiameterTimes(1.0 / 3.0))),
        min: Some(ABOVE_ZERO), max: None, visible: None, help: "Depth per level." },
    Decl { key: "stepover", group: "Passes", ty: Ty::Length, unit: "mm",
        default: Some(Dflt::Num(Rule::ToolDiameterTimes(0.4))),
        min: Some(ABOVE_ZERO), max: Some(Bound { rule: Rule::ToolDiameter, exclusive: false }), visible: None,
        help: "Distance between successive offsets. Defaults to 0.4 × tool diameter." },
    Decl { key: "radialStockToLeave", group: "Passes", ty: Ty::Length, unit: "mm",
        default: Some(Dflt::Num(Rule::Lit(0.0))), min: Some(NOT_BELOW_ZERO), max: None, visible: None,
        help: "Radial stock to leave: the sideways allowance left for a later pass." },
    Decl { key: "axialStockToLeave", group: "Passes", ty: Ty::Length, unit: "mm",
        default: Some(Dflt::Num(Rule::Lit(0.0))), min: Some(NOT_BELOW_ZERO), max: None, visible: None,
        help: "Axial stock to leave: the allowance left above the picked floor for a finishing pass." },
    Decl { key: "cutDirection", group: "Passes", ty: Ty::Enum(CUT_DIRECTION_VALUES), unit: "", default: Some(Dflt::Str("climb")),
        min: None, max: None, visible: None,
        help: "Climb: the material is on the left of travel, which is climb under M3. Pocket outer loops are clockwise, islands counter-clockwise, and contours counter-clockwise. Conventional reverses every loop (spec 5.2, D-71)." },
];

// Adaptive clearing (spec 5.7, D-95). It takes a pocket's geometry and depth rules; the passes are
// rings of a constant radial engagement from a helix entry, not offsets at a stepover.
const ADAPTIVE_PASSES: &[Decl] = &[
    Decl { key: "stepdown", group: "Passes", ty: Ty::Length, unit: "mm", default: Some(Dflt::Num(Rule::ToolDiameterTimes(1.0))),
        min: Some(ABOVE_ZERO), max: None, visible: None,
        help: "Depth per level. Defaults to 1 x tool diameter: the engagement is small, so the cut can be deep. Keep it within the cutter's flute length." },
    Decl { key: "optimalLoad", group: "Passes", ty: Ty::Length, unit: "mm",
        default: Some(Dflt::Num(Rule::ToolDiameterTimes(0.12))),
        min: Some(ABOVE_ZERO), max: Some(Bound { rule: Rule::ToolDiameter, exclusive: false }), visible: None,
        help: "Optimal load: the radial engagement the rings hold, the width of material each ring cuts. Defaults to 0.12 x tool diameter. Rings near the entry hole and where a ring meets a wall run above it." },
    Decl { key: "radialStockToLeave", group: "Passes", ty: Ty::Length, unit: "mm",
        default: Some(Dflt::Num(Rule::Lit(0.0))), min: Some(NOT_BELOW_ZERO), max: None, visible: None,
        help: "Radial stock to leave: the sideways allowance left on the walls and islands for a later pass. The wall loop that finishes each level is cut at this offset." },
    Decl { key: "axialStockToLeave", group: "Passes", ty: Ty::Length, unit: "mm",
        default: Some(Dflt::Num(Rule::Lit(0.0))), min: Some(NOT_BELOW_ZERO), max: None, visible: None,
        help: "Axial stock to leave: the allowance left above the picked floor for a finishing pass." },
    Decl { key: "cutDirection", group: "Passes", ty: Ty::Enum(CUT_DIRECTION_VALUES), unit: "", default: Some(Dflt::Str("climb")),
        min: None, max: None, visible: None,
        help: "Climb: the material is on the left of travel, which is climb under M3. Conventional reverses every ring and wall loop." },
];

const ADAPTIVE_ENTRY: &[Decl] = &[
    Decl { key: "helixDiameter", group: "Entry", ty: Ty::Length, unit: "mm", default: Some(Dflt::Num(Rule::ToolDiameterTimes(0.5))),
        min: Some(ABOVE_ZERO), max: None, visible: None,
        help: "Diameter of the helix path. It cuts a hole of this plus the tool diameter. It goes at the roomiest spot of the pocket; where none is roomy enough the tool plunges there instead, so pre-drill a narrow pocket." },
    Decl { key: "rampAngle", group: "Entry", ty: Ty::Number, unit: "deg", default: Some(Dflt::Num(Rule::Lit(3.0))),
        min: Some(ABOVE_ZERO), max: Some(Bound { rule: Rule::Lit(45.0), exclusive: false }), visible: None,
        help: "How steeply the helix descends, in degrees from horizontal. Shallow ramps cut gently; 2 to 3 degrees is usual for a flat endmill." },
];

// Trochoidal slotting (spec 5.8, D-96). The pocket's geometry and depth rules; the passes are loops
// that advance along the slot.
const TROCHOID_PASSES: &[Decl] = &[
    Decl { key: "stepdown", group: "Passes", ty: Ty::Length, unit: "mm", default: Some(Dflt::Num(Rule::ToolDiameterTimes(1.0))),
        min: Some(ABOVE_ZERO), max: None, visible: None,
        help: "Depth per level. Defaults to 1 x tool diameter: the load is low, so the cut can be deep. Keep it within the cutter's flute length." },
    Decl { key: "advance", group: "Passes", ty: Ty::Length, unit: "mm",
        default: Some(Dflt::Num(Rule::ToolDiameterTimes(0.1))),
        min: Some(ABOVE_ZERO), max: Some(Bound { rule: Rule::ToolDiameter, exclusive: false }), visible: None,
        help: "Advance per loop: how far the loops move along the slot in one turn. It sets the chip load. Defaults to 0.1 x tool diameter. The loops span the slot's free width; the cutter's load peaks where a loop meets a wall." },
    Decl { key: "radialStockToLeave", group: "Passes", ty: Ty::Length, unit: "mm",
        default: Some(Dflt::Num(Rule::Lit(0.0))), min: Some(NOT_BELOW_ZERO), max: None, visible: None,
        help: "Radial stock to leave: the sideways allowance left on the slot walls for a later pass. The wall loop that finishes each level is cut at this offset." },
    Decl { key: "axialStockToLeave", group: "Passes", ty: Ty::Length, unit: "mm",
        default: Some(Dflt::Num(Rule::Lit(0.0))), min: Some(NOT_BELOW_ZERO), max: None, visible: None,
        help: "Axial stock to leave: the allowance left above the picked floor for a finishing pass." },
    Decl { key: "cutDirection", group: "Passes", ty: Ty::Enum(CUT_DIRECTION_VALUES), unit: "", default: Some(Dflt::Str("climb")),
        min: None, max: None, visible: None,
        help: "Climb turns the loops clockwise; conventional turns them counter-clockwise. Either way they advance along the slot." },
];

// Bore (spec 5.9, D-97). The geometry and depth rules are the pocket's; the outline is the hole's circle.
const BORE_PASSES: &[Decl] = &[
    Decl { key: "stepdown", group: "Passes", ty: Ty::Length, unit: "mm", default: Some(Dflt::Num(Rule::ToolDiameterTimes(0.5))),
        min: Some(ABOVE_ZERO), max: None, visible: None,
        help: "Depth per level. Each level helixes down at the centre, so the cutter is slotting on the ramp: defaults to 0.5 x tool diameter. Keep it within the flute length." },
    Decl { key: "stepover", group: "Passes", ty: Ty::Length, unit: "mm",
        default: Some(Dflt::Num(Rule::ToolDiameterTimes(0.4))),
        min: Some(ABOVE_ZERO), max: Some(Bound { rule: Rule::ToolDiameter, exclusive: false }), visible: None,
        help: "Radial pitch of the spiral: how much each turn steps out, and the width of material it cuts. Defaults to 0.4 x tool diameter." },
    Decl { key: "radialStockToLeave", group: "Passes", ty: Ty::Length, unit: "mm",
        default: Some(Dflt::Num(Rule::Lit(0.0))), min: Some(NOT_BELOW_ZERO), max: None, visible: None,
        help: "Radial stock to leave: the allowance left on the bore wall for a later pass. The circle that finishes each level is cut at this offset." },
    Decl { key: "axialStockToLeave", group: "Passes", ty: Ty::Length, unit: "mm",
        default: Some(Dflt::Num(Rule::Lit(0.0))), min: Some(NOT_BELOW_ZERO), max: None, visible: None,
        help: "Axial stock to leave: the allowance left above the bore floor for a finishing pass." },
    Decl { key: "cutDirection", group: "Passes", ty: Ty::Enum(CUT_DIRECTION_VALUES), unit: "", default: Some(Dflt::Str("climb")),
        min: None, max: None, visible: None,
        help: "Climb turns the spiral and the wall circle clockwise; conventional turns them counter-clockwise." },
];

// Face milling (spec 5.5, D-94). The region is the setup's stock top, so there is no outline or
// island. The depth is a picked top face, or a skim below the top when none is picked.
const FACE_DEPTHS: &[Decl] = &[
    Decl { key: "depthTopFrom", group: "Geometry", ty: Ty::Enum(DEPTH_FROM_VALUES), unit: "", default: Some(Dflt::Str("stockTop")),
        min: None, max: None, visible: None, help: "Where the top is measured from: the stock top (default) or the model top." },
    Decl { key: "depthTopOffset", group: "Geometry", ty: Ty::Length, unit: "mm", default: Some(Dflt::Num(Rule::Lit(0.0))),
        min: None, max: None, visible: None, help: "Offset of the top from its start point. Positive is up." },
    Decl { key: "depthBottomOffset", group: "Geometry", ty: Ty::Length, unit: "mm", default: Some(Dflt::Num(Rule::Lit(0.0))),
        min: None, max: None, visible: None, help: "Offset of the finished face from the picked top face. Positive is up." },
    Decl { key: "skimDepth", group: "Geometry", ty: Ty::Length, unit: "mm", default: Some(Dflt::Num(Rule::Lit(0.5))),
        min: Some(ABOVE_ZERO), max: None, visible: None,
        help: "Depth cut below the top when no top face is picked." },
];

const FACE_PASSES: &[Decl] = &[
    Decl { key: "stepdown", group: "Passes", ty: Ty::Length, unit: "mm", default: Some(Dflt::Num(Rule::ToolDiameterTimes(1.0 / 3.0))),
        min: Some(ABOVE_ZERO), max: None, visible: None, help: "Depth per level." },
    Decl { key: "stepover", group: "Passes", ty: Ty::Length, unit: "mm",
        default: Some(Dflt::Num(Rule::ToolDiameterTimes(0.6))),
        min: Some(ABOVE_ZERO), max: Some(Bound { rule: Rule::ToolDiameter, exclusive: false }), visible: None,
        help: "Distance between passes. Defaults to 0.6 x tool diameter. The passes are spaced evenly, so the last one is not a thin strip." },
    Decl { key: "pattern", group: "Passes", ty: Ty::Enum(FACE_PATTERN_VALUES), unit: "", default: Some(Dflt::Str("oneWay")),
        min: None, max: None, visible: None,
        help: "One way: every pass cuts in the same direction, so every pass is climb (or every one conventional), and the tool lifts to retract height between passes. Zig-zag: passes alternate direction with no lift, so every second pass is the other cut direction." },
    Decl { key: "direction", group: "Passes", ty: Ty::Enum(FACE_DIRECTION_VALUES), unit: "", default: Some(Dflt::Str("longSide")),
        min: None, max: None, visible: None,
        help: "Pass direction: along the stock's long side (fewer passes), along its short side, or at an angle." },
    Decl { key: "angle", group: "Passes", ty: Ty::Number, unit: "deg", default: Some(Dflt::Num(Rule::Lit(0.0))),
        min: None, max: None, visible: Some(Vis::Equals("direction", "angle")),
        help: "Pass direction in degrees from +X, counter-clockwise." },
    Decl { key: "edgeMargin", group: "Passes", ty: Ty::Length, unit: "mm", default: Some(Dflt::Num(Rule::Lit(1.0))),
        min: Some(NOT_BELOW_ZERO), max: None, visible: None,
        help: "How far the tool clears the stock edge before it plunges, turns or lifts, beyond one tool radius. Every plunge and turn is in air." },
    Decl { key: "axialStockToLeave", group: "Passes", ty: Ty::Length, unit: "mm",
        default: Some(Dflt::Num(Rule::Lit(0.0))), min: Some(NOT_BELOW_ZERO), max: None, visible: None,
        help: "Axial stock to leave: the allowance left above the finished face for a finishing pass." },
    Decl { key: "cutDirection", group: "Passes", ty: Ty::Enum(CUT_DIRECTION_VALUES), unit: "", default: Some(Dflt::Str("climb")),
        min: None, max: None, visible: None,
        help: "Climb: the material is on the left of travel, which is climb under M3. A zig-zag pattern starts with this direction and alternates." },
];

const LINKING: &[Decl] = &[
    Decl { key: "leadIn", group: "Linking", ty: Ty::Enum(LEAD_IN_VALUES), unit: "",
        default: Some(Dflt::Str("none")), min: None, max: None, visible: None,
        help: "Lead-in type. Not in M1: only none is accepted." },
    Decl { key: "leadInLength", group: "Linking", ty: Ty::Length, unit: "mm", default: Some(Dflt::Num(Rule::ToolDiameterTimes(0.5))),
        min: Some(ABOVE_ZERO), max: None, visible: Some(Vis::NotEquals("leadIn", "none")),
        help: "Length of the lead-in. Shown when a lead-in is used." },
];

const CYCLE: &[Decl] = &[
    Decl { key: "cycle", group: "Cycle", ty: Ty::Enum(CYCLE_VALUES), unit: "", default: Some(Dflt::Str("G81")),
        min: None, max: None, visible: None, help: "Canned cycle: G81 (drill) or G83 (peck drill)." },
    Decl { key: "peck", group: "Cycle", ty: Ty::Length, unit: "mm", default: Some(Dflt::Num(Rule::ToolDiameterTimes(0.5))),
        min: Some(ABOVE_ZERO), max: None, visible: Some(Vis::Equals("cycle", "G83")),
        help: "Peck depth for G83." },
    Decl { key: "dwell", group: "Cycle", ty: Ty::Number, unit: "s", default: Some(Dflt::Num(Rule::Lit(0.0))),
        min: Some(NOT_BELOW_ZERO), max: None, visible: None, help: "Dwell at the bottom of the hole." },
    Decl { key: "zBottomOffset", group: "Cycle", ty: Ty::Length, unit: "mm", default: Some(Dflt::Num(Rule::Lit(0.0))),
        min: None, max: None, visible: None, help: "Offset of the hole bottom from the picked hole's bottom. Positive is up." },
];

/// The adaptive pocket strategy's id (D-95).
pub const ADAPTIVE_ID: &str = "pocket.adaptive";
/// The trochoidal slot strategy's id (D-96).
pub const TROCHOIDAL_ID: &str = "slot.trochoidal";
/// The bore strategy's id (D-97).
pub const BORE_ID: &str = "bore.spiral";

/// S1 strategies (spec 4.4). Group order is dialog tab order.
pub static STRATEGIES: &[Strategy] = &[
    Strategy {
        id: "contour",
        kind: Kind::Contour,
        groups: &[GEOMETRY_DEPTHS, CONTOUR_PASSES, LINKING, TOOL_SPEEDS, HEIGHTS],
    },
    Strategy {
        id: "pocket.contour_parallel",
        kind: Kind::Pocket,
        groups: &[GEOMETRY_DEPTHS, POCKET_PASSES, TOOL_SPEEDS, HEIGHTS],
    },
    Strategy {
        id: "pocket.adaptive",
        kind: Kind::Pocket,
        groups: &[GEOMETRY_DEPTHS, ADAPTIVE_PASSES, ADAPTIVE_ENTRY, TOOL_SPEEDS, HEIGHTS],
    },
    Strategy {
        id: TROCHOIDAL_ID,
        kind: Kind::Pocket,
        groups: &[GEOMETRY_DEPTHS, TROCHOID_PASSES, ADAPTIVE_ENTRY, TOOL_SPEEDS, HEIGHTS],
    },
    Strategy {
        id: BORE_ID,
        kind: Kind::Pocket,
        groups: &[GEOMETRY_DEPTHS, BORE_PASSES, ADAPTIVE_ENTRY, TOOL_SPEEDS, HEIGHTS],
    },
    Strategy {
        id: "drill.cycle",
        kind: Kind::Drill,
        groups: &[CYCLE, TOOL_SPEEDS, HEIGHTS],
    },
    Strategy {
        id: "face.parallel",
        kind: Kind::Face,
        groups: &[FACE_DEPTHS, FACE_PASSES, TOOL_SPEEDS, HEIGHTS],
    },
];

/// Whether a tool of this kind can cut an operation of this kind (D-94): a drill takes a drill; a
/// pocket or contour takes an endmill, flat or ball; a face takes a flat endmill or a face mill.
pub fn tool_fits(op: Kind, tool: crate::tool::ToolKind) -> bool {
    use crate::tool::ToolKind as T;
    match op {
        Kind::Drill => tool == T::Drill,
        Kind::Contour | Kind::Pocket => matches!(tool, T::FlatEndmill | T::BallEndmill),
        Kind::Face => matches!(tool, T::FlatEndmill | T::FaceMill),
    }
}

/// Look up a strategy declaration by id.
pub fn strategy(id: &str) -> Option<&'static Strategy> {
    STRATEGIES.iter().find(|s| s.id == id)
}

/// Strategy ids accepted in S1. The default for `allowed_strategies` in the machine profile.
pub fn s1_strategy_ids() -> Vec<String> {
    STRATEGIES.iter().map(|s| s.id.to_string()).collect()
}

// --- Path helpers -----------------------------------------------------------

/// Value at a dotted key path, such as `heights.retract`.
pub fn get_path<'a>(p: &'a Params, path: &str) -> Option<&'a Value> {
    match path.split_once('.') {
        None => p.get(path),
        Some((head, rest)) => get_path(p.get(head)?.as_object()?, rest),
    }
}

/// Set a value at a dotted key path, creating nested objects. Fails if a parent is not an object.
pub fn set_path(p: &mut Params, path: &str, v: Value) -> Result<(), String> {
    match path.split_once('.') {
        None => {
            p.insert(path.to_string(), v);
            Ok(())
        }
        Some((head, rest)) => {
            let entry = p.entry(head.to_string()).or_insert_with(|| Value::Object(Map::new()));
            match entry.as_object_mut() {
                Some(m) => set_path(m, rest, v),
                None => Err(format!("'{head}' must be an object")),
            }
        }
    }
}

// --- Visibility, types, ranges ------------------------------------------------

pub fn visible(vis: Option<Vis>, p: &Params) -> bool {
    let text = |k: &str| get_path(p, k).and_then(Value::as_str);
    match vis {
        None => true,
        Some(Vis::Equals(k, v)) => text(k) == Some(v),
        Some(Vis::NotEquals(k, v)) => text(k) != Some(v),
    }
}

/// Check a single value against its declared type (no range check).
pub fn check_value(d: &Decl, v: &Value) -> Result<(), String> {
    let want = |what: &str| Err(format!("parameter '{}' must be {what}", d.key));
    match d.ty {
        Ty::Length | Ty::Feed | Ty::Speed | Ty::Number => {
            if v.is_number() { Ok(()) } else { want("a number") }
        }
        Ty::Integer => {
            if v.as_f64().is_some_and(|f| f.fract() == 0.0) { Ok(()) } else { want("an integer") }
        }
        Ty::Enum(allowed) => match v.as_str() {
            Some(s) if allowed.contains(&s) => Ok(()),
            Some(s) => Err(format!("parameter '{}' = '{s}' is not one of {}", d.key, allowed.join(", "))),
            None => want("a string"),
        },
        Ty::Boolean => {
            if v.is_boolean() { Ok(()) } else { want("true or false") }
        }
        Ty::Text => {
            if v.is_string() { Ok(()) } else { want("a string") }
        }
    }
}

/// The machine profile's limit for a declared value, when the profile sets one (spec 7.2, D-64). The
/// spindle speed is limited by `max_spindle_rpm`. Other declarations have no profile limit.
pub fn machine_max(d: &Decl, c: Ctx) -> Option<f64> {
    if d.key == "spindleRpm" {
        c.machine.max_spindle_rpm
    } else {
        None
    }
}

/// Refuses an explicit value above the machine profile's limit (spec 7.2, D-64). Kept apart from
/// `validate`, so a project saved above a limit that was lowered later still opens and shows the
/// value in red. Planning and the card's OK run it (through `settings_for`).
pub fn check_machine_limits(s: &Strategy, c: Ctx, params: &Params) -> Result<(), String> {
    for d in s.decls() {
        let (Some(cap), Some(x)) = (machine_max(d, c), get_path(params, d.key).and_then(Value::as_f64)) else {
            continue;
        };
        if x > cap {
            return Err(format!("parameter '{}' = {x} {} is above the machine's maximum {cap} {} (machine profile)", d.key, d.unit, d.unit));
        }
    }
    Ok(())
}

fn check_range(d: &Decl, x: f64, c: Ctx) -> Result<(), String> {
    if let Some(b) = d.min {
        let lo = b.rule.value_in(c);
        let bad = if b.exclusive { x <= lo } else { x < lo };
        if bad {
            let rel = if b.exclusive { "greater than" } else { "at least" };
            return Err(format!("parameter '{}' = {x} {} must be {rel} {lo}", d.key, d.unit));
        }
    }
    if let Some(b) = d.max {
        let hi = b.rule.value_in(c);
        let bad = if b.exclusive { x >= hi } else { x > hi };
        if bad {
            let rel = if b.exclusive { "less than" } else { "at most" };
            return Err(format!("parameter '{}' = {x} {} must be {rel} {hi}", d.key, d.unit));
        }
    }
    Ok(())
}

// --- Layers -------------------------------------------------------------------

/// The built-in default of a declaration for this context, if it has one (the last layer).
/// A computed number is rounded to a micrometre-scale grid, so `0.4 x 6` is `2.4` and not
/// `2.4000000000000004`, which would show as an edit of its own.
pub fn built_in_value(d: &Decl, c: Ctx) -> Option<Value> {
    d.default.map(|dv| match dv {
        Dflt::Num(r) => Value::from((r.value_in(c) * 1e6).round() / 1e6),
        Dflt::Str(t) => Value::from(t),
    })
}

/// Fill missing values from the project defaults (layer 3), then the user preset (layer 2),
/// then the built-in default (layer 1). Explicit values (layer 4) are never changed.
/// Returns one entry per filled key, naming the layer it came from.
/// A missing key with no default stays missing; `validate` reports it if it is visible.
pub fn fill(
    s: &Strategy,
    c: Ctx,
    params: &mut Params,
    project: Option<&Params>,
    preset: Option<&Params>,
) -> Result<Vec<String>, String> {
    let mut filled = Vec::new();
    for d in s.decls() {
        if get_path(params, d.key).is_some() || !visible(d.visible, params) {
            continue;
        }
        let from = |layer: Option<&Params>| layer.and_then(|p| get_path(p, d.key)).cloned();
        let (layer, value) = if let Some(v) = from(project) {
            ("project defaults", v)
        } else if let Some(v) = from(preset) {
            ("user preset", v)
        } else if let Some(v) = built_in_value(d, c) {
            ("built-in", v)
        } else {
            continue;
        };
        set_path(params, d.key, value)?;
        filled.push(format!("{} ({layer})", d.key));
    }
    Ok(filled)
}

/// Check every declared value: type, enum, range, and required keys. Hidden keys are not
/// required, but any value present is still checked.
pub fn validate(s: &Strategy, c: Ctx, params: &Params) -> Result<(), String> {
    for d in s.decls() {
        match get_path(params, d.key) {
            None => {
                if visible(d.visible, params) {
                    return Err(format!("parameter '{}' is required", d.key));
                }
            }
            Some(v) => {
                check_value(d, v)?;
                if let Some(x) = v.as_f64() {
                    check_range(d, x, c)?;
                }
            }
        }
    }
    Ok(())
}

/// Keys in `params` that the strategy does not declare, as dotted paths. These are kept
/// on save and listed as warnings (spec 6.2).
pub fn unknown_keys(s: &Strategy, params: &Params) -> Vec<String> {
    let declared: Vec<&str> = s.decls().map(|d| d.key).collect();
    let mut out = Vec::new();
    walk_unknown(params, "", &declared, &mut out);
    out
}

fn walk_unknown(obj: &Params, prefix: &str, declared: &[&str], out: &mut Vec<String>) {
    for (k, v) in obj {
        let path = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
        if declared.contains(&path.as_str()) {
            continue;
        }
        let group_prefix = format!("{path}.");
        if declared.iter().any(|d| d.starts_with(&group_prefix)) {
            if let Some(m) = v.as_object() {
                walk_unknown(m, &path, declared, out);
            }
        } else {
            out.push(path);
        }
    }
}

// --- Typed view ---------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coolant {
    Flood,
    Off,
}

/// Direction the mill cuts around each loop (spec 5.2, D-71). Climb is the default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutDirection {
    Climb,
    Conventional,
}

/// Typed values the planner uses. Built from validated parameters only.
#[derive(Debug, Clone, PartialEq)]
pub struct OpSettings {
    pub kind: Kind,
    pub feed_xy: f64,
    pub feed_z: f64,
    pub spindle_rpm: f64,
    pub coolant: Coolant,
    pub clearance: f64,
    pub retract: f64,
    pub feed_height: f64,
    // Contour and pocket.
    pub depth_top: Option<f64>,
    pub depth_bottom: Option<f64>,
    pub stepdown: Option<f64>,
    pub stepover: Option<f64>,
    pub radial_stock_to_leave: Option<f64>,
    pub axial_stock_to_leave: Option<f64>,
    pub lead_in: Option<String>,
    /// Mill operations only (spec 5.2, D-71).
    pub cut_direction: Option<CutDirection>,
    /// Contour only: rough from the stock edge before the finishing loop (D-87). Off by default.
    pub roughing: bool,
    // Face (D-94).
    pub pattern: Option<String>,
    pub direction: Option<String>,
    pub angle: Option<f64>,
    pub edge_margin: Option<f64>,
    // Adaptive pocket (D-95).
    pub adaptive: bool,
    /// Trochoidal slot (D-96): the advance per loop travels in `stepover`.
    pub trochoidal: bool,
    /// Bore (D-97): a round hole cleared by a helix, a spiral and a wall circle at each level.
    pub bore: bool,
    pub helix_diameter: Option<f64>,
    pub ramp_angle: Option<f64>,
    // Drill.
    pub cycle: Option<String>,
    pub peck: Option<f64>,
    pub dwell: Option<f64>,
    pub z_bottom: Option<f64>,
}

/// The depths of an operation, derived from its parameters, its picked floor and its stock or
/// model (D-81). `None` for a value the strategy does not have.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Depths {
    pub top: Option<f64>,
    pub bottom: Option<f64>,
    pub z_bottom: Option<f64>,
}

/// Derive the depths. The top starts at the stock top or the model top (`depthTopFrom`), plus
/// `depthTopOffset`. The bottom starts at the picked floor (or the picked hole's bottom), plus
/// `depthBottomOffset`. A drill's bottom is `zBottomOffset` from the same start. Without a pick
/// the bottom is `None`, and the planner refuses the operation.
pub fn depths(s: &Strategy, c: Ctx, p: &Params) -> Result<Depths, String> {
    let num = |k: &str| get_path(p, k).and_then(Value::as_f64);
    let text = |k: &str| get_path(p, k).and_then(Value::as_str).map(str::to_string);
    let need = |k: &str| num(k).ok_or_else(|| format!("parameter '{k}' is missing or not a number"));
    let mill = matches!(s.kind, Kind::Contour | Kind::Pocket | Kind::Face);
    let drill = s.kind == Kind::Drill;
    // Without a pick there is no bottom yet. An operation may exist without one (a new operation,
    // before its geometry is picked); the planner refuses it, so it is never cut at a guessed depth.
    let offset_key = if drill { "zBottomOffset" } else { "depthBottomOffset" };
    let bottom = match c.picked_bottom {
        Some(z) if mill || drill => Some(z + need(offset_key)?),
        _ => None,
    };
    let top = if mill {
        let start = match text("depthTopFrom").as_deref() {
            Some("stockTop") => c.stock_top,
            Some("modelTop") => c
                .model_top
                .ok_or("parameter 'depthTopFrom' is modelTop, which needs the model; import a model first")?,
            _ => return Err("parameter 'depthTopFrom' is missing or not stockTop or modelTop".into()),
        };
        Some(start + need("depthTopOffset")?)
    } else {
        None
    };
    // A face needs no pick: without a top face it skims `skimDepth` below its top (D-94).
    let bottom = match (s.kind, bottom, top) {
        (Kind::Face, None, Some(t)) => Some(t - need("skimDepth")?),
        _ => bottom,
    };
    Ok(Depths {
        top,
        bottom: if mill { bottom } else { None },
        z_bottom: if drill { bottom } else { None },
    })
}

/// Build the typed view. Call `validate` first.
pub fn settings(s: &Strategy, c: Ctx, p: &Params) -> Result<OpSettings, String> {
    let num = |k: &str| get_path(p, k).and_then(Value::as_f64);
    let text = |k: &str| get_path(p, k).and_then(Value::as_str).map(str::to_string);
    let need = |k: &str| num(k).ok_or_else(|| format!("parameter '{k}' is missing or not a number"));
    let mill = matches!(s.kind, Kind::Contour | Kind::Pocket | Kind::Face);
    let face = s.kind == Kind::Face;
    let drill = s.kind == Kind::Drill;
    let coolant = match text("coolant").as_deref() {
        Some("flood") => Coolant::Flood,
        Some("off") => Coolant::Off,
        _ => return Err("parameter 'coolant' is missing or not flood or off".into()),
    };
    // An operation saved before cutDirection existed has no key. It plans as the built-in default.
    let cut_direction = match (mill, text("cutDirection").as_deref()) {
        (false, _) => None,
        (true, Some("conventional")) => Some(CutDirection::Conventional),
        (true, Some("climb") | None) => Some(CutDirection::Climb),
        (true, Some(_)) => return Err("parameter 'cutDirection' is not climb or conventional".into()),
    };
    let d = depths(s, c, p)?;
    // Roughing is a contour option (D-87), and a floor-picked contour clears like a pocket (D-88).
    // The stepover is needed only when one of them is on.
    let roughing = s.kind == Kind::Contour && text("roughing").as_deref() == Some("stockEdge");
    let floor_clear = s.kind == Kind::Pocket || (s.kind == Kind::Contour && c.floor_pick);
    let adaptive = s.id == ADAPTIVE_ID;
    let trochoidal = s.id == TROCHOIDAL_ID;
    let bore = s.id == BORE_ID;
    Ok(OpSettings {
        kind: s.kind,
        feed_xy: need("feedXY")?,
        feed_z: need("feedZ")?,
        spindle_rpm: need("spindleRpm")?,
        coolant,
        clearance: need("heights.clearance")?,
        retract: need("heights.retract")?,
        feed_height: need("heights.feed")?,
        depth_top: d.top,
        depth_bottom: d.bottom,
        stepdown: if mill { Some(need("stepdown")?) } else { None },
        stepover: if adaptive {
            Some(need("optimalLoad")?)
        } else if trochoidal {
            Some(need("advance")?)
        } else if floor_clear || roughing || face {
            Some(need("stepover")?)
        } else {
            None
        },
        radial_stock_to_leave: if face {
            Some(0.0)
        } else if mill {
            Some(need("radialStockToLeave")?)
        } else {
            None
        },
        axial_stock_to_leave: if mill { Some(need("axialStockToLeave")?) } else { None },
        lead_in: if s.kind == Kind::Contour { text("leadIn") } else { None },
        cut_direction,
        roughing,
        pattern: if face { text("pattern") } else { None },
        direction: if face { text("direction") } else { None },
        angle: if face { num("angle") } else { None },
        edge_margin: if face { Some(need("edgeMargin")?) } else { None },
        adaptive,
        trochoidal,
        bore,
        helix_diameter: if adaptive || trochoidal || bore { Some(need("helixDiameter")?) } else { None },
        ramp_angle: if adaptive || trochoidal || bore { Some(need("rampAngle")?) } else { None },
        cycle: if drill { text("cycle") } else { None },
        peck: if drill { num("peck") } else { None },
        dwell: if drill { num("dwell") } else { None },
        z_bottom: d.z_bottom,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const CTX: Ctx = Ctx {
        stock_top: 0.0,
        stock_bottom: -10.0,
        tool_diameter: 6.0,
        flutes: 2,
        drill: false,
        machine: Machine::NONE,
        model_top: None,
        picked_bottom: Some(-4.0),
        floor_pick: false,
    };

    fn params(v: Value) -> Params {
        v.as_object().unwrap().clone()
    }

    fn pocket() -> &'static Strategy {
        strategy("pocket.contour_parallel").unwrap()
    }

    fn full_pocket() -> Params {
        params(json!({
            "depthTopFrom": "stockTop", "depthTopOffset": 0, "depthBottomOffset": 0, "stepdown": 2, "stepover": 2.4,
            "radialStockToLeave": 0, "axialStockToLeave": 0,
            "cutDirection": "climb", "feedXY": 1200, "feedZ": 400, "spindleRpm": 12000, "coolant": "flood",
            "heights": { "clearance": 25, "retract": 5, "feed": 5 }
        }))
    }

    #[test]
    fn the_linked_rule_gives_the_built_in_values_and_respects_the_caps() {
        // The built-in mill data on a 6 mm, two-flute cutter (spec 4.4, D-61).
        let (vc, fz) = built_in_cutting(false);
        let l = linked(6.0, 2, Machine::NONE, vc, fz);
        assert_eq!((l.spindle_rpm, l.feed_xy, l.feed_z), (10610.0, 1061.0, 354.0));
        // A preset with its own data goes through the same rounding.
        let l = linked(6.0, 2, Machine::NONE, 100.0, 0.08);
        assert_eq!((l.spindle_rpm, l.feed_xy, l.feed_z), (5305.0, 849.0, 283.0));
        // The machine caps apply last (spec 7.2).
        let capped = Machine { clearance_z: None, max_spindle_rpm: Some(8000.0), max_feed: Some(500.0) };
        let l = linked(6.0, 2, capped, vc, fz);
        assert_eq!((l.spindle_rpm, l.feed_xy, l.feed_z), (8000.0, 500.0, 167.0));
    }

    #[test]
    fn layers_resolve_project_then_preset_then_built_in() {
        let project = params(json!({ "stepover": 2.0 }));
        let preset = params(json!({ "stepover": 1.0 }));
        let mut p = Params::new();
        fill(pocket(), CTX, &mut p, Some(&project), Some(&preset)).unwrap();
        assert_eq!(p["stepover"], 2.0, "project defaults win over the preset");

        let mut p = Params::new();
        fill(pocket(), CTX, &mut p, None, Some(&preset)).unwrap();
        assert_eq!(p["stepover"], 1.0, "preset wins over the built-in");

        let mut p = Params::new();
        fill(pocket(), CTX, &mut p, None, None).unwrap();
        assert!((p["stepover"].as_f64().unwrap() - 2.4).abs() < 1e-9, "built-in is 0.4 × tool diameter");
    }

    #[test]
    fn explicit_value_beats_every_layer() {
        let project = params(json!({ "stepover": 2.0 }));
        let mut p = params(json!({ "stepover": 3.0 }));
        fill(pocket(), CTX, &mut p, Some(&project), None).unwrap();
        assert_eq!(p["stepover"], 3.0);
    }

    #[test]
    fn retract_defaults_to_stock_top_plus_five() {
        let mut p = Params::new();
        fill(pocket(), CTX, &mut p, None, None).unwrap();
        assert_eq!(get_path(&p, "heights.retract").unwrap().as_f64().unwrap(), 5.0);
    }

    #[test]
    fn missing_required_value_is_rejected() {
        let mut p = full_pocket();
        p.remove("feedXY");
        let err = validate(pocket(), CTX, &p).unwrap_err();
        assert!(err.contains("'feedXY' is required"), "{err}");
    }

    #[test]
    fn stepover_above_tool_diameter_is_rejected() {
        let mut p = full_pocket();
        p.insert("stepover".into(), json!(7.0));
        let err = validate(pocket(), CTX, &p).unwrap_err();
        assert!(err.contains("stepover") && err.contains("at most"), "{err}");
    }

    #[test]
    fn wrong_type_is_rejected() {
        let mut p = full_pocket();
        p.insert("feedXY".into(), json!("fast"));
        assert!(validate(pocket(), CTX, &p).unwrap_err().contains("must be a number"));
    }

    #[test]
    fn enum_outside_allowed_values_is_rejected() {
        let mut p = full_pocket();
        p.insert("coolant".into(), json!("mist"));
        assert!(validate(pocket(), CTX, &p).unwrap_err().contains("not one of"));
    }

    #[test]
    fn retract_below_stock_top_is_rejected() {
        let mut p = full_pocket();
        set_path(&mut p, "heights.retract", json!(-1.0)).unwrap();
        assert!(validate(pocket(), CTX, &p).unwrap_err().contains("heights.retract"));
    }

    #[test]
    fn peck_is_hidden_for_g81_and_required_for_g83() {
        let drill = strategy("drill.cycle").unwrap();
        let base = params(json!({
            "cycle": "G81", "zBottomOffset": 0, "dwell": 0, "feedXY": 150, "feedZ": 150, "spindleRpm": 2000,
            "coolant": "flood", "heights": { "clearance": 25, "retract": 5, "feed": 5 }
        }));
        validate(drill, CTX, &base).expect("G81 needs no peck");

        let mut g83 = base.clone();
        g83.insert("cycle".into(), json!("G83"));
        assert!(validate(drill, CTX, &g83).unwrap_err().contains("'peck' is required"));
        g83.insert("peck".into(), json!(2.0));
        validate(drill, CTX, &g83).expect("G83 with a peck depth");
    }

    #[test]
    fn unknown_keys_are_listed_at_every_level_of_parameters() {
        let mut p = full_pocket();
        p.insert("futureParam".into(), json!(1));
        set_path(&mut p, "heights.futureHeight", json!(2)).unwrap();
        let keys = unknown_keys(pocket(), &p);
        assert!(keys.contains(&"futureParam".to_string()), "{keys:?}");
        assert!(keys.contains(&"heights.futureHeight".to_string()), "{keys:?}");
        assert_eq!(keys.len(), 2, "declared keys are not listed: {keys:?}");
    }

    #[test]
    fn dotted_path_through_a_number_is_refused() {
        let mut p = full_pocket();
        p.insert("heights".into(), json!(5));
        assert!(set_path(&mut p, "heights.retract", json!(5)).is_err());
    }

    #[test]
    fn settings_read_typed_values() {
        // The bottom is the picked floor at -4, with a zero offset.
        let c = Ctx { picked_bottom: Some(-4.0), ..CTX };
        let s = settings(pocket(), c, &full_pocket()).unwrap();
        assert_eq!(s.kind, Kind::Pocket);
        assert_eq!(s.coolant, Coolant::Flood);
        assert_eq!(s.depth_bottom, Some(-4.0));
        assert_eq!(s.stepover, Some(2.4));
        assert_eq!(s.clearance, 25.0);
        assert_eq!(s.cycle, None);
        assert_eq!(s.cut_direction, Some(CutDirection::Climb));
    }

    #[test]
    fn depths_start_from_the_stock_top_or_the_model_top_and_the_bottom_from_the_pick() {
        let c = Ctx { stock_top: 5.0, model_top: Some(12.0), picked_bottom: Some(-4.0), ..CTX };
        let mut p = full_pocket();
        let d = depths(pocket(), c, &p).unwrap();
        assert_eq!((d.top, d.bottom), (Some(5.0), Some(-4.0)));
        p.insert("depthTopFrom".into(), json!("modelTop"));
        p.insert("depthTopOffset".into(), json!(-1.0));
        p.insert("depthBottomOffset".into(), json!(-2.0));
        let d = depths(pocket(), c, &p).unwrap();
        assert_eq!((d.top, d.bottom), (Some(11.0), Some(-6.0)));
        // Without a picked floor there is no bottom yet; the planner refuses the operation.
        assert_eq!(depths(pocket(), Ctx { picked_bottom: None, ..c }, &p).unwrap().bottom, None);
    }

    #[test]
    fn a_top_from_the_model_top_needs_a_model() {
        let mut p = full_pocket();
        p.insert("depthTopFrom".into(), json!("modelTop"));
        assert!(depths(pocket(), CTX, &p).unwrap_err().contains("needs the model"));
    }

    #[test]
    fn a_drill_bottom_is_the_picked_hole_bottom_plus_its_offset() {
        let drill = strategy("drill.cycle").unwrap();
        let p = params(json!({
            "cycle": "G81", "zBottomOffset": -1.5, "dwell": 0, "feedXY": 150, "feedZ": 150, "spindleRpm": 2000,
            "coolant": "flood", "heights": { "clearance": 25, "retract": 5, "feed": 5 }
        }));
        let d = depths(drill, Ctx { picked_bottom: Some(-8.0), ..CTX }, &p).unwrap();
        assert_eq!(d.z_bottom, Some(-9.5));
        assert_eq!(settings(drill, Ctx { picked_bottom: Some(-8.0), ..CTX }, &p).unwrap().z_bottom, Some(-9.5));
    }

    #[test]
    fn cut_direction_is_climb_by_default_and_conventional_on_request() {
        // Built-in default (D-71): a pocket with no key in its layers resolves to climb.
        let mut p = Params::new();
        fill(pocket(), CTX, &mut p, None, None).unwrap();
        assert_eq!(p["cutDirection"], "climb");

        let mut conv = full_pocket();
        conv.insert("cutDirection".into(), json!("conventional"));
        assert_eq!(settings(pocket(), CTX, &conv).unwrap().cut_direction, Some(CutDirection::Conventional));

        // An operation saved before the key existed plans as climb.
        let mut old = full_pocket();
        old.remove("cutDirection");
        assert_eq!(settings(pocket(), CTX, &old).unwrap().cut_direction, Some(CutDirection::Climb));

        // Drills have no cut direction.
        let drill = strategy("drill.cycle").unwrap();
        let mut d = params(json!({
            "cycle": "G81", "zBottomOffset": 0, "feedXY": 150, "feedZ": 150, "spindleRpm": 2000, "coolant": "flood",
            "heights": { "clearance": 25, "retract": 5, "feed": 5 }
        }));
        d.insert("cutDirection".into(), json!("climb"));
        assert_eq!(settings(drill, CTX, &d).unwrap().cut_direction, None);
    }

    #[test]
    fn cut_direction_outside_climb_and_conventional_is_rejected() {
        let mut p = full_pocket();
        p.insert("cutDirection".into(), json!("up"));
        assert!(validate(pocket(), CTX, &p).unwrap_err().contains("cutDirection"));
    }
}
