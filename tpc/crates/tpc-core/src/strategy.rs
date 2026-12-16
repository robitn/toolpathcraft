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
}

// Built-in cutting data (placeholders until the tool library holds cutting-data presets).
// Surface speed in m/min, chip load in mm per tooth. Z feed is one third of the XY feed.
const MILL_SURFACE_SPEED: f64 = 200.0;
const MILL_CHIP_LOAD: f64 = 0.05;
const DRILL_SURFACE_SPEED: f64 = 30.0;
const DRILL_CHIP_LOAD: f64 = 0.05;
const Z_FEED_FRACTION: f64 = 1.0 / 3.0;
const CLEARANCE_ABOVE_STOCK: f64 = 25.0;

/// Spindle speed in rpm: the built-in surface speed over the tool diameter, rounded to a whole
/// rpm, then capped by the machine.
fn spindle_rpm(c: Ctx) -> f64 {
    let vc = if c.drill { DRILL_SURFACE_SPEED } else { MILL_SURFACE_SPEED };
    let rpm = (vc * 1000.0 / (std::f64::consts::PI * c.tool_diameter)).round();
    c.machine.max_spindle_rpm.map_or(rpm, |m| rpm.min(m))
}

/// Cutting feed in mm/min: chip load x flutes x spindle speed, rounded to a whole mm/min,
/// then capped by the machine.
fn feed_xy(c: Ctx) -> f64 {
    let fz = if c.drill { DRILL_CHIP_LOAD } else { MILL_CHIP_LOAD };
    let feed = (fz * f64::from(c.flutes) * spindle_rpm(c)).round();
    c.machine.max_feed.map_or(feed, |m| feed.min(m))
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
            Rule::Clearance => c.machine.clearance_z.unwrap_or(c.stock_top + CLEARANCE_ABOVE_STOCK),
            Rule::SpindleRpm => spindle_rpm(c),
            Rule::FeedXY => feed_xy(c),
            Rule::FeedZ => (feed_xy(c) * Z_FEED_FRACTION).round(),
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

const GEOMETRY_DEPTHS: &[Decl] = &[
    Decl { key: "depthTop", group: "Geometry", ty: Ty::Length, unit: "mm",
        default: Some(Dflt::Num(Rule::StockTop)), min: None, max: None, visible: None,
        help: "Top of the cut. Defaults to the stock top." },
    Decl { key: "depthBottom", group: "Geometry", ty: Ty::Length, unit: "mm", default: Some(Dflt::Num(Rule::StockBottom)),
        min: None, max: None, visible: None, help: "Bottom of the cut." },
];

const CONTOUR_PASSES: &[Decl] = &[
    Decl { key: "stepdown", group: "Passes", ty: Ty::Length, unit: "mm", default: Some(Dflt::Num(Rule::ToolDiameterTimes(1.0 / 3.0))),
        min: Some(ABOVE_ZERO), max: None, visible: None, help: "Depth per level." },
    Decl { key: "stockToLeave", group: "Passes", ty: Ty::Length, unit: "mm",
        default: Some(Dflt::Num(Rule::Lit(0.0))), min: Some(NOT_BELOW_ZERO), max: None, visible: None,
        help: "Material left for a later pass." },
];

const POCKET_PASSES: &[Decl] = &[
    Decl { key: "stepdown", group: "Passes", ty: Ty::Length, unit: "mm", default: Some(Dflt::Num(Rule::ToolDiameterTimes(1.0 / 3.0))),
        min: Some(ABOVE_ZERO), max: None, visible: None, help: "Depth per level." },
    Decl { key: "stepover", group: "Passes", ty: Ty::Length, unit: "mm",
        default: Some(Dflt::Num(Rule::ToolDiameterTimes(0.4))),
        min: Some(ABOVE_ZERO), max: Some(Bound { rule: Rule::ToolDiameter, exclusive: false }), visible: None,
        help: "Distance between successive offsets. Defaults to 0.4 × tool diameter." },
    Decl { key: "stockToLeave", group: "Passes", ty: Ty::Length, unit: "mm",
        default: Some(Dflt::Num(Rule::Lit(0.0))), min: Some(NOT_BELOW_ZERO), max: None, visible: None,
        help: "Material left for a later pass." },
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
    Decl { key: "zBottom", group: "Cycle", ty: Ty::Length, unit: "mm", default: Some(Dflt::Num(Rule::StockBottom)),
        min: None, max: None, visible: None, help: "Bottom of the hole." },
];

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
        id: "drill.cycle",
        kind: Kind::Drill,
        groups: &[CYCLE, TOOL_SPEEDS, HEIGHTS],
    },
];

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
    pub stock_to_leave: Option<f64>,
    pub lead_in: Option<String>,
    // Drill.
    pub cycle: Option<String>,
    pub peck: Option<f64>,
    pub dwell: Option<f64>,
    pub z_bottom: Option<f64>,
}

/// Build the typed view. Call `validate` first.
pub fn settings(s: &Strategy, p: &Params) -> Result<OpSettings, String> {
    let num = |k: &str| get_path(p, k).and_then(Value::as_f64);
    let text = |k: &str| get_path(p, k).and_then(Value::as_str).map(str::to_string);
    let need = |k: &str| num(k).ok_or_else(|| format!("parameter '{k}' is missing or not a number"));
    let mill = matches!(s.kind, Kind::Contour | Kind::Pocket);
    let drill = s.kind == Kind::Drill;
    let coolant = match text("coolant").as_deref() {
        Some("flood") => Coolant::Flood,
        Some("off") => Coolant::Off,
        _ => return Err("parameter 'coolant' is missing or not flood or off".into()),
    };
    Ok(OpSettings {
        kind: s.kind,
        feed_xy: need("feedXY")?,
        feed_z: need("feedZ")?,
        spindle_rpm: need("spindleRpm")?,
        coolant,
        clearance: need("heights.clearance")?,
        retract: need("heights.retract")?,
        feed_height: need("heights.feed")?,
        depth_top: if mill { Some(need("depthTop")?) } else { None },
        depth_bottom: if mill { Some(need("depthBottom")?) } else { None },
        stepdown: if mill { Some(need("stepdown")?) } else { None },
        stepover: if s.kind == Kind::Pocket { Some(need("stepover")?) } else { None },
        stock_to_leave: if mill { Some(need("stockToLeave")?) } else { None },
        lead_in: if s.kind == Kind::Contour { text("leadIn") } else { None },
        cycle: if drill { text("cycle") } else { None },
        peck: if drill { num("peck") } else { None },
        dwell: if drill { num("dwell") } else { None },
        z_bottom: if drill { Some(need("zBottom")?) } else { None },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const CTX: Ctx = Ctx { stock_top: 0.0, stock_bottom: -10.0, tool_diameter: 6.0, flutes: 2, drill: false, machine: Machine::NONE };

    fn params(v: Value) -> Params {
        v.as_object().unwrap().clone()
    }

    fn pocket() -> &'static Strategy {
        strategy("pocket.contour_parallel").unwrap()
    }

    fn full_pocket() -> Params {
        params(json!({
            "depthTop": 0, "depthBottom": -4, "stepdown": 2, "stepover": 2.4, "stockToLeave": 0,
            "feedXY": 1200, "feedZ": 400, "spindleRpm": 12000, "coolant": "flood",
            "heights": { "clearance": 25, "retract": 5, "feed": 5 }
        }))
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
            "cycle": "G81", "zBottom": -8, "dwell": 0, "feedXY": 150, "feedZ": 150, "spindleRpm": 2000,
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
        let s = settings(pocket(), &full_pocket()).unwrap();
        assert_eq!(s.kind, Kind::Pocket);
        assert_eq!(s.coolant, Coolant::Flood);
        assert_eq!(s.depth_bottom, Some(-4.0));
        assert_eq!(s.stepover, Some(2.4));
        assert_eq!(s.clearance, 25.0);
        assert_eq!(s.cycle, None);
    }
}
