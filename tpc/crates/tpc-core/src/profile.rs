//! Machine profile (spec 7.2, a row of `library.db`). Fields the S1 planner and emitter read are typed
//! here. The geometry and rotary fields the manager edits are typed too, and are checked on save
//! (spec 8.6.2). Optional fields are left out of the file when unset, so a saved project snapshot
//! does not grow.

use crate::tool::{above_zero, below};
use serde::{Deserialize, Serialize};

/// Dialect scripts this build ships (spec 7.3). A profile names one of them.
pub const KNOWN_DIALECTS: &[&str] = &["centroid.rhai"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum G0Interpolation {
    /// G0 is one straight move.
    Linear,
    /// Z to clearance, then XY, then Z to target (spec 7.1).
    PerAxis,
}

/// How a rapid returns to safe height (spec 7.2). The emitter does not read it yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RetractStyle {
    #[serde(rename = "G53_G0_Z0")]
    G53G0Z0,
    #[serde(rename = "clearance_plane")]
    ClearancePlane,
}

/// Linear travel per axis, `[min, max]` in machine coordinates (spec 7.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Travel {
    pub x: [f64; 2],
    pub y: [f64; 2],
    pub z: [f64; 2],
}

/// Spindle nose and gauge geometry (spec 7.2). Used from S2.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpindleNose {
    pub diameter: f64,
    pub gauge_length: f64,
}

/// The A axis (spec 7.2). Used from S3; S1 profiles leave it out or disabled.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AAxis {
    #[serde(default)]
    pub enabled: bool,
    /// `+1` or `-1`, the controller's A convention.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub travel_deg: Option<[f64; 2]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct MachineProfile {
    /// The name the manager shows. Optional: without it the profile id is the name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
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
    /// The control's native units, `mm` or `in` (spec 7.2, 7.3).
    #[serde(default = "default_units")]
    pub units: String,
    /// Strategy ids this machine accepts (spec 7.2). Defaults to the S1 set.
    #[serde(default = "crate::strategy::s1_strategy_ids")]
    pub allowed_strategies: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retract_style: Option<RetractStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub travel_mm: Option<Travel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home_mm: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spindle_nose: Option<SpindleNose>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub a_axis: Option<AAxis>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotary_center_mm: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retract_margin_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flute_margin_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle_tolerance_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid_mm: Option<f64>,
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

impl MachineProfile {
    /// Whether the machine accepts a strategy (spec 7.2). A profile saved before facing existed lists
    /// the three original strategies and none other; it accepts `face.parallel` and `pocket.adaptive` too, because it
    /// was allowing everything the build had (D-94, D-95).
    pub fn allows_strategy(&self, id: &str) -> bool {
        const ORIGINAL: [&str; 3] = ["contour", "pocket.contour_parallel", "drill.cycle"];
        let listed = |x: &str| self.allowed_strategies.iter().any(|a| a == x);
        listed(id) || (matches!(id, "face.parallel" | "pocket.adaptive" | "slot.trochoidal" | "bore.spiral") && ORIGINAL.iter().all(|o| listed(o)))
    }

    /// Retract margin above the stock, mm (spec 7.2 default 5.0).
    pub fn retract_margin(&self) -> f64 {
        self.retract_margin_mm.unwrap_or(5.0)
    }

    /// Flute-engagement warning margin, mm (spec 7.2 default 1.0).
    pub fn flute_margin(&self) -> f64 {
        self.flute_margin_mm.unwrap_or(1.0)
    }

    /// Tolerance for the top-down and A = 0 tests, degrees (spec 7.2 default 0.1).
    pub fn angle_tolerance(&self) -> f64 {
        self.angle_tolerance_deg.unwrap_or(0.1)
    }

    /// Stock heightfield resolution, mm (spec 7.2 default 0.1; used from S2).
    pub fn grid(&self) -> f64 {
        self.grid_mm.unwrap_or(0.1)
    }
}

/// The checks on a machine profile (spec 8.6.2). Each message names the field and its allowed
/// range. An empty list means the profile can be saved.
pub fn check_profile(p: &MachineProfile) -> Vec<String> {
    let mut errs = Vec::new();
    if !KNOWN_DIALECTS.contains(&p.dialect.as_str()) {
        errs.push(format!("dialect '{}' is not an installed dialect ({})", p.dialect, KNOWN_DIALECTS.join(", ")));
    }
    if let (Some(z_max), Some(clearance)) = (p.z_max_mm, p.clearance_z) {
        if z_max < clearance {
            errs.push(format!("z_max_mm {z_max} must be at least clearance_z {clearance}"));
        }
    }
    if let Some(t) = &p.travel_mm {
        for (axis, r) in [("x", t.x), ("y", t.y), ("z", t.z)] {
            if !below(r[0], r[1]) {
                errs.push(format!("travel_mm.{axis}: min {} must be below max {}", r[0], r[1]));
            }
        }
    }
    if let Some(a) = &p.a_axis {
        if let Some(s) = a.sign {
            if s != 1.0 && s != -1.0 {
                errs.push(format!("a_axis.sign must be +1 or -1, not {s}"));
            }
        }
        if let Some(r) = a.travel_deg {
            if !below(r[0], r[1]) {
                errs.push(format!("a_axis.travel_deg: min {} must be below max {}", r[0], r[1]));
            }
        }
    }
    if let Some(v) = p.retract_margin_mm {
        if v.is_nan() || v < 0.0 {
            errs.push(format!("retract_margin_mm {v} cannot be negative"));
        }
    }
    for (key, v) in [
        ("flute_margin_mm", p.flute_margin_mm),
        ("angle_tolerance_deg", p.angle_tolerance_deg),
        ("grid_mm", p.grid_mm),
        ("rapid_feed", p.rapid_feed),
        ("max_spindle_rpm", p.max_spindle_rpm),
        ("max_feed_mm_min", p.max_feed_mm_min),
    ] {
        if let Some(v) = v {
            if !above_zero(v) {
                errs.push(format!("{key} {v} must be above 0"));
            }
        }
    }
    if let Some(n) = &p.spindle_nose {
        if !above_zero(n.diameter) || !above_zero(n.gauge_length) {
            errs.push("spindle_nose diameter and gauge_length must be above 0 mm".into());
        }
    }
    for id in &p.allowed_strategies {
        if !crate::strategy::STRATEGIES.iter().any(|s| s.id == id) {
            errs.push(format!("allowed_strategies: '{id}' is not a strategy this build declares"));
        }
    }
    errs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> MachineProfile {
        serde_json::from_str(r#"{"dialect":"centroid.rhai","clearance_z":25.0}"#).unwrap()
    }

    #[test]
    fn a_plain_profile_passes_and_leaves_unset_fields_out() {
        let p = base();
        assert!(check_profile(&p).is_empty());
        let text = serde_json::to_string(&p).unwrap();
        assert!(!text.contains("travel_mm") && !text.contains("grid_mm"), "{text}");
        assert_eq!(p.grid(), 0.1);
        assert_eq!(p.retract_margin(), 5.0);
    }

    #[test]
    fn each_failed_check_names_its_field() {
        let mut p = base();
        p.dialect = "fanuc.rhai".into();
        p.z_max_mm = Some(10.0);
        p.travel_mm = Some(Travel { x: [0.0, 100.0], y: [50.0, 10.0], z: [-80.0, 0.0] });
        p.grid_mm = Some(0.0);
        p.allowed_strategies = vec!["contour".into(), "spiral".into()];
        let errs = check_profile(&p);
        for needle in ["dialect 'fanuc.rhai'", "z_max_mm 10", "travel_mm.y", "grid_mm 0", "'spiral'"] {
            assert!(errs.iter().any(|e| e.contains(needle)), "{needle}: {errs:?}");
        }
    }

    #[test]
    fn the_a_axis_sign_must_be_plus_or_minus_one() {
        let mut p = base();
        p.a_axis = Some(AAxis { enabled: true, sign: Some(2.0), travel_deg: None });
        assert!(check_profile(&p).iter().any(|e| e.contains("a_axis.sign")));
    }
}
