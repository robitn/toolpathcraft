//! Native tool library (spec 4.3, schemaVersion 1). Stored in `library.db` (spec 9.1).

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolKind {
    FlatEndmill,
    BallEndmill,
    Drill,
    /// A face mill: for facing only (spec 5.5, D-94). It cannot plunge or cut a wall.
    FaceMill,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HolderSegment {
    pub height: f64,
    pub lower_diameter: f64,
    pub upper_diameter: f64,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Holder {
    pub gauge_length: f64,
    #[serde(default)]
    pub segments: Vec<HolderSegment>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tool {
    /// Unique key used by operations (`toolId`).
    pub id: String,
    /// The control's tool number: the T word and H/D offset number. Not a pocket (D-15).
    pub number: u32,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: ToolKind,
    pub diameter: f64,
    /// Number of teeth. The linked speed and feed values use it (spec 8.4). Defaults to 2.
    #[serde(default = "default_flutes")]
    pub flutes: u32,
    #[serde(default)]
    pub corner_radius: f64,
    #[serde(default)]
    pub flute_length: f64,
    #[serde(default)]
    pub shoulder_length: f64,
    #[serde(default)]
    pub overall_length: f64,
    #[serde(default)]
    pub shank_diameter: f64,
    pub holder: Holder,
    /// Material presets of this tool (spec 4.3, D-62). Absent in older files, which read as none.
    #[serde(default)]
    pub presets: Vec<Preset>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

fn default_flutes() -> u32 {
    2
}

/// A material preset (spec 4.3, D-62): the surface speed and the chip load per tooth for one material,
/// on the tool it belongs to. The operation card's preset choice uses it (spec 8.4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    /// Unique key within the library.
    pub id: String,
    pub name: String,
    pub material: String,
    /// Surface speed, m/min.
    pub surface_speed: f64,
    /// Chip load, mm per tooth.
    pub chip_load: f64,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolLibrary {
    pub schema_version: u32,
    pub units: String,
    pub tools: Vec<Tool>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl ToolLibrary {
    /// Check the library and convert it to mm. Rejects duplicate ids and numbers
    /// (spec 6.1), numbers below 1, non-positive diameters, and unsupported tool types.
    pub fn validated_mm(&self) -> Result<ToolLibrary, String> {
        if self.schema_version != 1 {
            return Err(format!("tool library schemaVersion {} is not supported", self.schema_version));
        }
        let scale = match self.units.as_str() {
            "mm" => 1.0,
            "in" => 25.4,
            other => return Err(format!("tool library units '{other}' is not mm or in")),
        };
        let mut ids = HashSet::new();
        let mut numbers: HashMap<u32, String> = HashMap::new();
        let mut out = self.clone();
        out.units = "mm".into();
        for t in &mut out.tools {
            if !ids.insert(t.id.clone()) {
                return Err(format!("duplicate tool id '{}'", t.id));
            }
            if t.number < 1 {
                return Err(format!("tool '{}' has number {} (must be at least 1)", t.id, t.number));
            }
            if let Some(first) = numbers.get(&t.number) {
                return Err(format!("T number {} is used by '{}' and '{}'", t.number, first, t.name));
            }
            numbers.insert(t.number, t.name.clone());
            if t.diameter.is_nan() || t.diameter <= 0.0 {
                return Err(format!("tool '{}' has a non-positive diameter", t.id));
            }
            t.diameter *= scale;
            t.corner_radius *= scale;
            t.flute_length *= scale;
            t.shoulder_length *= scale;
            t.overall_length *= scale;
            t.shank_diameter *= scale;
            t.holder.gauge_length *= scale;
            for s in &mut t.holder.segments {
                s.height *= scale;
                s.lower_diameter *= scale;
                s.upper_diameter *= scale;
            }
        }
        Ok(out)
    }

    pub fn by_id(&self, id: &str) -> Option<&Tool> {
        self.tools.iter().find(|t| t.id == id)
    }

    /// Every check the library manager runs before it saves (spec 8.6.1). Each message names the
    /// tool or preset and the field. An empty list means the library can be saved.
    pub fn check(&self) -> Vec<String> {
        let mut errs = Vec::new();
        if self.schema_version != 1 {
            errs.push(format!("tool library schemaVersion {} is not supported", self.schema_version));
        }
        if self.units != "mm" {
            errs.push(format!("tool library units '{}' must be mm when saved", self.units));
        }
        let mut ids = HashSet::new();
        for t in &self.tools {
            if !ids.insert(t.id.as_str()) {
                errs.push(format!("duplicate tool id '{}'", t.id));
            }
            errs.extend(check_tool(t));
        }
        let mut numbers: HashMap<u32, &str> = HashMap::new();
        for t in &self.tools {
            if let Some(first) = numbers.get(&t.number) {
                errs.push(format!("T number {} is used by '{}' and '{}'", t.number, first, t.name));
            } else {
                numbers.insert(t.number, &t.name);
            }
        }
        // Preset ids are unique across the library, so an operation can name one by id alone.
        let mut preset_ids = HashSet::new();
        for t in &self.tools {
            for p in &t.presets {
                if !preset_ids.insert(p.id.as_str()) {
                    errs.push(format!("duplicate preset id '{}'", p.id));
                }
                errs.extend(check_preset(p).into_iter().map(|e| format!("{}: {e}", label(t))));
            }
        }
        errs
    }
}

fn label(t: &Tool) -> String {
    if t.name.trim().is_empty() {
        format!("T{} (tool '{}')", t.number, t.id)
    } else {
        format!("T{} {}", t.number, t.name)
    }
}

/// The checks on one tool (spec 8.6.1). Lengths are in mm, as the manager stores them.
/// True when `v` is above zero. NaN is not, so it fails the check.
pub(crate) fn above_zero(v: f64) -> bool {
    v > 0.0
}

/// True when `a` is above `b`. NaN on either side fails.
pub(crate) fn above(a: f64, b: f64) -> bool {
    a > b
}

/// True when `a` is below `b`. NaN on either side fails.
pub(crate) fn below(a: f64, b: f64) -> bool {
    a < b
}

pub fn check_tool(t: &Tool) -> Vec<String> {
    let l = label(t);
    let mut errs = Vec::new();
    if t.name.trim().is_empty() {
        errs.push(format!("{l}: name is empty"));
    }
    if t.number < 1 {
        errs.push(format!("{l}: T number must be at least 1"));
    }
    if !above_zero(t.diameter) {
        errs.push(format!("{l}: diameter must be above 0 mm"));
    }
    if t.corner_radius.is_nan() || t.corner_radius < 0.0 {
        errs.push(format!("{l}: corner radius cannot be negative"));
    }
    if t.flutes < 1 {
        errs.push(format!("{l}: flutes must be at least 1"));
    }
    if !above_zero(t.flute_length) {
        errs.push(format!("{l}: flute length must be above 0 mm"));
    }
    if !above_zero(t.overall_length) {
        errs.push(format!("{l}: overall length must be above 0 mm"));
    }
    if t.flute_length > t.overall_length {
        errs.push(format!("{l}: flute length cannot be longer than the overall length"));
    }
    let mut prev: Option<f64> = None;
    for (i, s) in t.holder.segments.iter().enumerate() {
        let n = i + 1;
        if !above_zero(s.height) {
            errs.push(format!("{l}: holder segment {n} height must be above 0 mm"));
        }
        if let Some(p) = prev {
            if !above(s.height, p) {
                errs.push(format!("{l}: holder segment {n} height must be above segment {}", n - 1));
            }
        }
        if !above_zero(s.lower_diameter) || !above_zero(s.upper_diameter) {
            errs.push(format!("{l}: holder segment {n} diameters must be above 0 mm"));
        }
        prev = Some(s.height);
    }
    errs
}

/// The checks on one preset (D-62).
pub fn check_preset(p: &Preset) -> Vec<String> {
    let l = if p.name.trim().is_empty() { format!("preset '{}'", p.id) } else { format!("preset '{}'", p.name) };
    let mut errs = Vec::new();
    if p.name.trim().is_empty() {
        errs.push(format!("{l}: name is empty"));
    }
    if p.material.trim().is_empty() {
        errs.push(format!("{l}: material is empty"));
    }
    if !above_zero(p.surface_speed) {
        errs.push(format!("{l}: surface speed must be above 0 m/min"));
    }
    if !above_zero(p.chip_load) {
        errs.push(format!("{l}: chip load must be above 0 mm per tooth"));
    }
    errs
}

/// The built-in cutting data as a preset (spec 4.4, D-61, D-62): the "Default preset" a new tool gets.
/// The surface speed and chip load follow the tool kind. It has no id: the caller gives one that the
/// library does not use.
pub fn default_preset(kind: ToolKind) -> Preset {
    let drill = kind == ToolKind::Drill;
    Preset {
        id: String::new(),
        name: "Default preset".into(),
        material: "General".into(),
        surface_speed: if drill { crate::strategy::DRILL_SURFACE_SPEED } else { crate::strategy::MILL_SURFACE_SPEED },
        chip_load: if drill { crate::strategy::DRILL_CHIP_LOAD } else { crate::strategy::MILL_CHIP_LOAD },
        extra: Default::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library(diameter: f64) -> ToolLibrary {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../testdata/f1/tool-library.json")).unwrap();
        let mut lib: ToolLibrary = serde_json::from_str(&text).unwrap();
        lib.tools[0].diameter = diameter;
        lib
    }

    #[test]
    fn a_nan_zero_or_negative_diameter_is_refused() {
        for d in [f64::NAN, 0.0, -3.0] {
            let err = library(d).validated_mm().unwrap_err();
            assert!(err.contains("non-positive diameter"), "{d}: {err}");
        }
        assert!(library(6.0).validated_mm().is_ok());
    }

    #[test]
    fn a_duplicate_number_names_both_tools() {
        let mut lib = library(6.0);
        let mut copy = lib.tools[0].clone();
        copy.id = "copy".into();
        copy.name = "Second".into();
        lib.tools.push(copy);
        let first = lib.tools[0].name.clone();
        let err = lib.validated_mm().unwrap_err();
        assert!(err.contains(&first) && err.contains("Second"), "{err}");
        assert!(lib.check().iter().any(|e| e.contains(&first) && e.contains("Second")));
    }

    #[test]
    fn a_tool_with_bad_lengths_and_holder_names_each_field() {
        let mut t = library(6.0).tools[0].clone();
        t.flute_length = 60.0;
        t.overall_length = 50.0;
        t.holder.segments = vec![
            HolderSegment { height: 10.0, lower_diameter: 20.0, upper_diameter: 20.0, extra: Default::default() },
            HolderSegment { height: 5.0, lower_diameter: 20.0, upper_diameter: 20.0, extra: Default::default() },
        ];
        let errs = check_tool(&t);
        assert!(errs.iter().any(|e| e.contains("flute length cannot be longer")), "{errs:?}");
        assert!(errs.iter().any(|e| e.contains("must be above segment 1")), "{errs:?}");
    }

    #[test]
    fn a_preset_needs_a_material_and_positive_cutting_data() {
        let p = Preset {
            id: "p1".into(),
            name: "Aluminium".into(),
            material: " ".into(),
            surface_speed: 0.0,
            chip_load: 0.05,
            extra: Default::default(),
        };
        let errs = check_preset(&p);
        assert!(errs.iter().any(|e| e.contains("material is empty")), "{errs:?}");
        assert!(errs.iter().any(|e| e.contains("surface speed")), "{errs:?}");
        assert!(check_preset(&Preset { material: "6061".into(), surface_speed: 200.0, ..p }).is_empty());
    }

    #[test]
    fn presets_belong_to_their_tool_and_their_ids_are_unique_across_the_library() {
        let mut lib = library(6.0);
        let preset = |id: &str, material: &str| Preset {
            id: id.into(),
            name: format!("{material} preset"),
            material: material.into(),
            surface_speed: 200.0,
            chip_load: 0.05,
            extra: Default::default(),
        };
        lib.tools[0].presets = vec![preset("p-al", "Aluminium")];
        assert!(lib.check().is_empty(), "{:?}", lib.check());

        let mut copy = lib.tools[0].clone();
        copy.id = "copy".into();
        copy.number = 9;
        copy.name = "Second".into();
        copy.presets = vec![Preset { material: " ".into(), ..preset("p-al", "Steel") }];
        lib.tools.push(copy);
        let errs = lib.check();
        assert!(errs.iter().any(|e| e.contains("duplicate preset id 'p-al'")), "{errs:?}");
        assert!(errs.iter().any(|e| e.starts_with("T9 Second: ") && e.contains("material is empty")), "{errs:?}");
    }

    #[test]
    fn the_default_preset_follows_the_tool_kind_and_passes_the_checks() {
        let mill = default_preset(ToolKind::FlatEndmill);
        assert_eq!((mill.surface_speed, mill.chip_load), (200.0, 0.05));
        let drill = default_preset(ToolKind::Drill);
        assert_eq!((drill.surface_speed, drill.chip_load), (30.0, 0.05));
        assert_eq!(default_preset(ToolKind::BallEndmill).surface_speed, 200.0);
        assert!(check_preset(&Preset { id: "preset-1".into(), ..mill }).is_empty());
    }
}
