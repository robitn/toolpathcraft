//! Machine profile (spec 7.2, `profiles/*.json`). Only the fields S1 uses are read.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum G0Interpolation {
    /// G0 is one straight move.
    Linear,
    /// Z to clearance, then XY, then Z to target (spec 7.1).
    PerAxis,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct MachineProfile {
    /// Name of the Rhai dialect script (OD-2), for example `centroid.rhai`.
    pub dialect: String,
    #[serde(default = "default_g0")]
    pub g0_interpolation: G0Interpolation,
    /// Z used for `per_axis` rapids.
    #[serde(default)]
    pub clearance_z: Option<f64>,
    #[serde(default)]
    pub z_max_mm: Option<f64>,
    #[serde(default)]
    pub rapid_feed: Option<f64>,
    /// Spindle speed limit. The built-in spindle speed is capped at it (spec 7.2, 8.4).
    #[serde(default)]
    pub max_spindle_rpm: Option<f64>,
    /// Feed limit in mm/min. The built-in feeds are capped at it (spec 7.2, 8.4).
    #[serde(default)]
    pub max_feed_mm_min: Option<f64>,
    #[serde(default = "default_units")]
    pub units: String,
    /// Strategy ids this machine accepts (spec 7.2). Defaults to the S1 set.
    #[serde(default = "crate::strategy::s1_strategy_ids")]
    pub allowed_strategies: Vec<String>,
    /// Keys this build does not declare. Kept on save.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

fn default_g0() -> G0Interpolation {
    G0Interpolation::PerAxis
}

fn default_units() -> String {
    "mm".into()
}
