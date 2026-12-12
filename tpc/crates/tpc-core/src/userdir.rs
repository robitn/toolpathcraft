//! User folder (spec D-22). Holds the tool library, machine profiles, presets,
//! user settings, and UI state. Projects never reference these by path. They
//! copy what they use (`project.rs`).
//!
//! Layout under the user folder:
//! * `tool-library.json`      tool library (spec 4.3)
//! * `profiles/<id>.json`     machine profiles (spec 7.2)
//! * `settings.json`          user settings
//! * `ui-state.json`          window geometry
//!
//! The folder is `dirs::data_dir()/ToolpathCraft`: `~/Library/Application Support/ToolpathCraft`
//! on macOS, `%APPDATA%\ToolpathCraft` on Windows. The name is set here, not taken from the
//! Tauri bundle identifier. `TPC_USER_DIR` overrides the folder (tests, portable runs).

use crate::profile::MachineProfile;
use crate::tool::ToolLibrary;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const APP_FOLDER: &str = "ToolpathCraft";
pub const TOOL_LIBRARY_FILE: &str = "tool-library.json";
pub const SETTINGS_FILE: &str = "settings.json";
pub const UI_STATE_FILE: &str = "ui-state.json";
pub const DEFAULT_PROFILE_ID: &str = "centroid-cnc12";
pub const PRESETS_FOLDER: &str = "presets";

/// Shipped defaults, copied into the user folder when missing. The user's copy wins.
const DEFAULT_PROFILE: &str = include_str!("../../../resources/profiles/centroid-cnc12.json");
const EMPTY_LIBRARY: &str = "{\n  \"schemaVersion\": 1,\n  \"units\": \"mm\",\n  \"tools\": []\n}\n";

/// The user folder for this OS account.
pub fn user_dir() -> Result<PathBuf, String> {
    if let Some(p) = std::env::var_os("TPC_USER_DIR") {
        return Ok(PathBuf::from(p));
    }
    dirs::data_dir()
        .map(|d| d.join(APP_FOLDER))
        .ok_or_else(|| "the OS data folder cannot be found".to_string())
}

/// Create the folder layout and seed missing defaults. Existing files are never overwritten.
pub fn ensure_user_dir(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir.join("profiles")).map_err(|e| format!("{}: {e}", dir.display()))?;
    std::fs::create_dir_all(dir.join(PRESETS_FOLDER)).map_err(|e| format!("{}: {e}", dir.display()))?;
    seed_if_missing(&profile_path(dir, DEFAULT_PROFILE_ID)?, DEFAULT_PROFILE)?;
    seed_if_missing(&dir.join(TOOL_LIBRARY_FILE), EMPTY_LIBRARY)?;
    Ok(())
}

fn seed_if_missing(path: &Path, text: &str) -> Result<(), String> {
    if path.exists() {
        return Ok(());
    }
    write_atomic(path, text)
}

/// Write `text` to a temp file beside `path`, then rename it over `path`.
pub fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

fn read_text(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

fn parse<T: serde::de::DeserializeOwned>(path: &Path, text: &str) -> Result<T, String> {
    serde_json::from_str(text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Profile ids are file stems. Anything that could leave `profiles/` is refused.
fn profile_path(dir: &Path, id: &str) -> Result<PathBuf, String> {
    let ok = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !ok {
        return Err(format!("machine profile id '{id}' must use letters, digits, '-' or '_'"));
    }
    Ok(dir.join("profiles").join(format!("{id}.json")))
}

/// Read `profiles/<id>.json` from the user folder.
pub fn load_profile(dir: &Path, id: &str) -> Result<MachineProfile, String> {
    let path = profile_path(dir, id)?;
    let text = read_text(&path)?.ok_or_else(|| format!("{}: not found", path.display()))?;
    parse(&path, &text)
}

/// Read `presets/<strategy-id>.json`: values for one strategy, the user layer of the defaults
/// (spec 4.4, layer 2). Returns `None` when there is no preset file. Values are checked when
/// an operation is resolved, not here.
pub fn load_preset(dir: &Path, strategy_id: &str) -> Result<Option<crate::strategy::Params>, String> {
    let ok = !strategy_id.is_empty()
        && !strategy_id.starts_with('.')
        && strategy_id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    if !ok {
        return Err(format!("strategy id '{strategy_id}' cannot name a preset file"));
    }
    let path = dir.join(PRESETS_FOLDER).join(format!("{strategy_id}.json"));
    let Some(text) = read_text(&path)? else {
        return Ok(None);
    };
    let v: serde_json::Value = parse(&path, &text)?;
    let version = v.get("schemaVersion").and_then(serde_json::Value::as_u64);
    if version != Some(1) {
        return Err(format!("{}: preset schemaVersion must be 1", path.display()));
    }
    let params = v
        .get("parameters")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| format!("{}: 'parameters' must be an object", path.display()))?;
    Ok(Some(params.clone()))
}

/// Read and validate the tool library in the user folder. Returns it in mm.
pub fn load_tool_library(dir: &Path) -> Result<ToolLibrary, String> {
    let path = dir.join(TOOL_LIBRARY_FILE);
    let text = read_text(&path)?.ok_or_else(|| format!("{}: not found", path.display()))?;
    let lib: ToolLibrary = parse(&path, &text)?;
    lib.validated_mm()
}

/// User settings. Unknown keys are kept and written back, so a newer build's settings survive.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserSettings {
    pub schema_version: u32,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Default for UserSettings {
    fn default() -> Self {
        Self { schema_version: 1, extra: serde_json::Map::new() }
    }
}

pub fn load_settings(dir: &Path) -> Result<UserSettings, String> {
    let path = dir.join(SETTINGS_FILE);
    let Some(text) = read_text(&path)? else {
        return Ok(UserSettings::default());
    };
    let s: UserSettings = parse(&path, &text)?;
    if s.schema_version > 1 {
        return Err(format!("{}: schemaVersion {} is newer than this build", path.display(), s.schema_version));
    }
    Ok(s)
}

pub fn save_settings(dir: &Path, s: &UserSettings) -> Result<(), String> {
    let text = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    write_atomic(&dir.join(SETTINGS_FILE), &(text + "\n"))
}

/// Main window rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// UI state. Unknown keys are kept, as for settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiState {
    pub schema_version: u32,
    #[serde(default)]
    pub window: Option<WindowRect>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Default for UiState {
    fn default() -> Self {
        Self { schema_version: 1, window: None, extra: serde_json::Map::new() }
    }
}

pub fn load_ui_state(dir: &Path) -> Result<UiState, String> {
    let path = dir.join(UI_STATE_FILE);
    let Some(text) = read_text(&path)? else {
        return Ok(UiState::default());
    };
    let s: UiState = parse(&path, &text)?;
    if s.schema_version > 1 {
        return Err(format!("{}: schemaVersion {} is newer than this build", path.display(), s.schema_version));
    }
    Ok(s)
}

pub fn save_ui_state(dir: &Path, s: &UiState) -> Result<(), String> {
    let text = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    write_atomic(&dir.join(UI_STATE_FILE), &(text + "\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh folder under the system temp dir. The name includes the process id and the test name.
    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tpc-userdir-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn ensure_seeds_defaults_and_keeps_user_edits() {
        let d = scratch("seed");
        ensure_user_dir(&d).unwrap();
        let p = load_profile(&d, DEFAULT_PROFILE_ID).unwrap();
        assert_eq!(p.dialect, "centroid.rhai");
        assert!(load_tool_library(&d).unwrap().tools.is_empty());

        // The user edits the profile. A second ensure must not overwrite it.
        let edited = d.join("profiles").join("centroid-cnc12.json");
        std::fs::write(&edited, "{\"dialect\":\"centroid.rhai\",\"g0_interpolation\":\"linear\"}").unwrap();
        ensure_user_dir(&d).unwrap();
        assert_eq!(load_profile(&d, DEFAULT_PROFILE_ID).unwrap().g0_interpolation,
                   crate::profile::G0Interpolation::Linear);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn profile_ids_cannot_leave_the_profiles_folder() {
        let d = scratch("traversal");
        ensure_user_dir(&d).unwrap();
        assert!(load_profile(&d, "../tool-library").is_err());
        assert!(load_profile(&d, "a/b").is_err());
        assert!(load_profile(&d, "").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn settings_keep_unknown_keys_on_save() {
        let d = scratch("settings");
        ensure_user_dir(&d).unwrap();
        std::fs::write(d.join(SETTINGS_FILE),
                       "{\"schemaVersion\":1,\"futureOption\":{\"on\":true}}").unwrap();
        let s = load_settings(&d).unwrap();
        save_settings(&d, &s).unwrap();
        let text = std::fs::read_to_string(d.join(SETTINGS_FILE)).unwrap();
        assert!(text.contains("futureOption"), "unknown key was dropped: {text}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn newer_settings_schema_is_refused() {
        let d = scratch("settings-newer");
        ensure_user_dir(&d).unwrap();
        std::fs::write(d.join(SETTINGS_FILE), "{\"schemaVersion\":2}").unwrap();
        assert!(load_settings(&d).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn ui_state_round_trips_window_geometry() {
        let d = scratch("ui");
        ensure_user_dir(&d).unwrap();
        assert!(load_ui_state(&d).unwrap().window.is_none());
        let s = UiState { window: Some(WindowRect { x: 40, y: 60, width: 1200, height: 800 }), ..UiState::default() };
        save_ui_state(&d, &s).unwrap();
        assert_eq!(load_ui_state(&d).unwrap(), s);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn preset_is_read_from_the_presets_folder() {
        let d = scratch("preset");
        ensure_user_dir(&d).unwrap();
        assert!(load_preset(&d, "pocket.contour_parallel").unwrap().is_none());
        std::fs::write(d.join(PRESETS_FOLDER).join("pocket.contour_parallel.json"),
                       "{\"schemaVersion\":1,\"parameters\":{\"stepover\":1.5}}").unwrap();
        let p = load_preset(&d, "pocket.contour_parallel").unwrap().unwrap();
        assert_eq!(p["stepover"], 1.5);
        assert!(load_preset(&d, "../profiles/centroid-cnc12").is_err());
        assert!(load_preset(&d, ".hidden").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn missing_profile_is_an_error_not_a_default() {
        let d = scratch("missing");
        ensure_user_dir(&d).unwrap();
        assert!(load_profile(&d, "no-such-machine").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
