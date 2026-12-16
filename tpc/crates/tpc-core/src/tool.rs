//! Native tool library (spec 4.3, `tool-library.json`, schemaVersion 1).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolKind {
    FlatEndmill,
    BallEndmill,
    Drill,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HolderSegment {
    pub height: f64,
    pub lower_diameter: f64,
    pub upper_diameter: f64,    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Holder {
    pub gauge_length: f64,
    #[serde(default)]
    pub segments: Vec<HolderSegment>,    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

fn default_flutes() -> u32 {
    2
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
    pub holder: Holder,    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolLibrary {
    pub schema_version: u32,
    pub units: String,
    pub tools: Vec<Tool>,    #[serde(flatten)]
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
        let mut ids = std::collections::HashSet::new();
        let mut numbers = std::collections::HashSet::new();
        let mut out = self.clone();
        out.units = "mm".into();
        for t in &mut out.tools {
            if !ids.insert(t.id.clone()) {
                return Err(format!("duplicate tool id '{}'", t.id));
            }
            if t.number < 1 {
                return Err(format!("tool '{}' has number {} (must be at least 1)", t.id, t.number));
            }
            if !numbers.insert(t.number) {
                return Err(format!("two tools share number {}", t.number));
            }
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
}
