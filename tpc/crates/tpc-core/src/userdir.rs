//! User folder (spec D-22, 9.1). Holds the library database (tool library, machine profiles, user
//! defaults), user settings, and UI state. Projects never reference these by path. They copy what
//! they use (`project.rs`).
//!
//! No JSON is imported or exported (owner decision, 2026-12-16). Old JSON files in the folder are
//! not read, moved or deleted.
//!
//! Layout under the user folder:
//! * `library.db`            SQLite library: tools, presets, machine profiles, user defaults (spec 4.3, 7.2, 4.4)
//! * `settings.json`         user settings
//! * `ui-state.json`         window and card position, operations view
//!
//! The folder is `dirs::data_dir()/ToolpathCraft`: `~/Library/Application Support/ToolpathCraft`
//! on macOS, `%APPDATA%\ToolpathCraft` on Windows. The name is set here, not taken from the
//! Tauri bundle identifier. `TPC_USER_DIR` overrides the folder (tests, portable runs).

use crate::profile::MachineProfile;
use crate::strategy::set_path;
use crate::tool::{Holder, HolderSegment, Preset, Tool, ToolKind, ToolLibrary};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, Row, Transaction};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const APP_FOLDER: &str = "ToolpathCraft";
pub const LIBRARY_FILE: &str = "library.db";
pub const SETTINGS_FILE: &str = "settings.json";
pub const UI_STATE_FILE: &str = "ui-state.json";
pub const DEFAULT_PROFILE_ID: &str = "centroid-cnc12";

/// Schema version of `library.db`, kept in `PRAGMA user_version` (spec 9.1).
const LIBRARY_SCHEMA_VERSION: i64 = 1;
/// The file that is built before it is renamed to `library.db`.
const NEW_LIBRARY_FILE: &str = "library.db.new";

/// The user layer of the operation defaults (spec 4.4, D-31): strategy id, then a parameter
/// object for that strategy, as a nested JSON object.
pub type UserDefaults = serde_json::Map<String, serde_json::Value>;

/// Shipped default profile, seeded into the library when missing. The user's copy wins.
const DEFAULT_PROFILE: &str = include_str!("../../../resources/profiles/centroid-cnc12.json");

/// The schema (spec 9.1). Typed columns for the fields of 4.3, and an `extra` JSON column for keys
/// this build does not declare. Foreign keys are on for every connection, so deleting a tool removes
/// its presets and holder segments.
const SCHEMA: &str = "
CREATE TABLE tools (
    id TEXT PRIMARY KEY,
    position INTEGER NOT NULL,
    number INTEGER NOT NULL UNIQUE,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    flutes INTEGER NOT NULL,
    diameter REAL NOT NULL,
    corner_radius REAL NOT NULL,
    flute_length REAL NOT NULL,
    shoulder_length REAL NOT NULL,
    overall_length REAL NOT NULL,
    shank_diameter REAL NOT NULL,
    gauge_length REAL NOT NULL,
    holder_extra TEXT NOT NULL,
    extra TEXT NOT NULL
);
CREATE TABLE holder_segments (
    tool_id TEXT NOT NULL REFERENCES tools(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    height REAL NOT NULL,
    lower_diameter REAL NOT NULL,
    upper_diameter REAL NOT NULL,
    extra TEXT NOT NULL,
    PRIMARY KEY (tool_id, position)
);
CREATE TABLE presets (
    id TEXT PRIMARY KEY,
    tool_id TEXT NOT NULL REFERENCES tools(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    name TEXT NOT NULL,
    material TEXT NOT NULL,
    surface_speed REAL NOT NULL,
    chip_load REAL NOT NULL,
    extra TEXT NOT NULL
);
CREATE TABLE profiles (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    body TEXT NOT NULL
);
CREATE TABLE user_defaults (
    strategy_id TEXT NOT NULL,
    key TEXT NOT NULL,
    value TEXT NOT NULL,
    PRIMARY KEY (strategy_id, key)
);
";

/// The user folder for this OS account.
pub fn user_dir() -> Result<PathBuf, String> {
    if let Some(p) = std::env::var_os("TPC_USER_DIR") {
        return Ok(PathBuf::from(p));
    }
    dirs::data_dir()
        .map(|d| d.join(APP_FOLDER))
        .ok_or_else(|| "the OS data folder cannot be found".to_string())
}

/// Create the folder, and the library if it is missing. An existing library is never changed
/// by a start: the only change is seeding a missing default profile. The JSON files of earlier
/// builds are not read (no JSON import).
pub fn ensure_user_dir(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    if dir.join(LIBRARY_FILE).exists() {
        let conn = open(dir)?;
        seed_default_profile(&conn)?;
        return Ok(());
    }
    create_library(dir)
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

fn db_err(e: rusqlite::Error) -> String {
    format!("{LIBRARY_FILE}: {e}")
}

fn col<T: rusqlite::types::FromSql>(r: &Row<'_>, i: usize) -> Result<T, String> {
    r.get(i).map_err(db_err)
}

fn json_text<T: Serialize>(v: &T) -> Result<String, String> {
    serde_json::to_string(v).map_err(|e| e.to_string())
}

fn from_json<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, String> {
    serde_json::from_str(text).map_err(|e| format!("{LIBRARY_FILE}: stored JSON is not valid: {e}"))
}

/// Profile ids are plain keys: letters, digits, `-` and `_`. Anything else is refused.
fn check_profile_id(id: &str) -> Result<(), String> {
    let ok = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !ok {
        return Err(format!("machine profile id '{id}' must use letters, digits, '-' or '_'"));
    }
    Ok(())
}

/// Open the library in the user folder. It must exist (`ensure_user_dir` creates it). A library with a
/// newer schema than this build is refused, not changed.
fn open(dir: &Path) -> Result<Connection, String> {
    let path = dir.join(LIBRARY_FILE);
    if !path.exists() {
        return Err(format!("{}: not found", path.display()));
    }
    let conn = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(db_err)?;
    conn.busy_timeout(Duration::from_secs(5)).map_err(db_err)?;
    conn.pragma_update(None, "foreign_keys", "ON").map_err(db_err)?;
    let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0)).map_err(db_err)?;
    if version > LIBRARY_SCHEMA_VERSION {
        return Err(format!("{}: schema version {version} is newer than this build", path.display()));
    }
    if version < LIBRARY_SCHEMA_VERSION {
        return Err(format!("{}: not a ToolpathCraft library (schema version {version})", path.display()));
    }
    Ok(conn)
}

// ---------- Tool library (spec 4.3) ----------

fn kind_text(k: ToolKind) -> &'static str {
    match k {
        ToolKind::FlatEndmill => "flat_endmill",
        ToolKind::BallEndmill => "ball_endmill",
        ToolKind::Drill => "drill",
        ToolKind::FaceMill => "face_mill",
    }
}

fn kind_from(s: &str) -> Result<ToolKind, String> {
    match s {
        "flat_endmill" => Ok(ToolKind::FlatEndmill),
        "ball_endmill" => Ok(ToolKind::BallEndmill),
        "drill" => Ok(ToolKind::Drill),
        "face_mill" => Ok(ToolKind::FaceMill),
        other => Err(format!("{LIBRARY_FILE}: unknown tool type '{other}'")),
    }
}

/// Replace the tool rows with `lib`, which must already be checked and in mm. The holder and preset
/// rows go with the old tools (foreign keys cascade). Runs inside the caller's transaction.
fn write_tools(tx: &Transaction<'_>, lib: &ToolLibrary) -> Result<(), String> {
    tx.execute("DELETE FROM tools", []).map_err(db_err)?;
    for (pos, t) in lib.tools.iter().enumerate() {
        tx.execute(
            "INSERT INTO tools (id, position, number, name, kind, flutes, diameter, corner_radius, flute_length,
                shoulder_length, overall_length, shank_diameter, gauge_length, holder_extra, extra)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                t.id,
                pos as i64,
                t.number,
                t.name,
                kind_text(t.kind),
                t.flutes,
                t.diameter,
                t.corner_radius,
                t.flute_length,
                t.shoulder_length,
                t.overall_length,
                t.shank_diameter,
                t.holder.gauge_length,
                json_text(&t.holder.extra)?,
                json_text(&t.extra)?,
            ],
        )
        .map_err(db_err)?;
        for (i, s) in t.holder.segments.iter().enumerate() {
            tx.execute(
                "INSERT INTO holder_segments (tool_id, position, height, lower_diameter, upper_diameter, extra)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![t.id, i as i64, s.height, s.lower_diameter, s.upper_diameter, json_text(&s.extra)?],
            )
            .map_err(db_err)?;
        }
        for (i, p) in t.presets.iter().enumerate() {
            tx.execute(
                "INSERT INTO presets (id, tool_id, position, name, material, surface_speed, chip_load, extra)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![p.id, t.id, i as i64, p.name, p.material, p.surface_speed, p.chip_load, json_text(&p.extra)?],
            )
            .map_err(db_err)?;
        }
    }
    Ok(())
}

/// Read the tool rows in list order, with their holder segments and presets.
fn read_tools(conn: &Connection) -> Result<Vec<Tool>, String> {
    let mut tools = Vec::new();
    let mut stmt = conn
        .prepare(
            "SELECT id, number, name, kind, flutes, diameter, corner_radius, flute_length, shoulder_length,
                overall_length, shank_diameter, gauge_length, holder_extra, extra
             FROM tools ORDER BY position",
        )
        .map_err(db_err)?;
    let mut rows = stmt.query([]).map_err(db_err)?;
    while let Some(r) = rows.next().map_err(db_err)? {
        tools.push(Tool {
            id: col(r, 0)?,
            number: col(r, 1)?,
            name: col(r, 2)?,
            kind: kind_from(&col::<String>(r, 3)?)?,
            flutes: col(r, 4)?,
            diameter: col(r, 5)?,
            corner_radius: col(r, 6)?,
            flute_length: col(r, 7)?,
            shoulder_length: col(r, 8)?,
            overall_length: col(r, 9)?,
            shank_diameter: col(r, 10)?,
            holder: Holder {
                gauge_length: col(r, 11)?,
                segments: Vec::new(),
                extra: from_json(&col::<String>(r, 12)?)?,
            },
            presets: Vec::new(),
            extra: from_json(&col::<String>(r, 13)?)?,
        });
    }
    drop(rows);
    for t in &mut tools {
        let mut seg = conn
            .prepare("SELECT height, lower_diameter, upper_diameter, extra FROM holder_segments WHERE tool_id = ?1 ORDER BY position")
            .map_err(db_err)?;
        let mut rows = seg.query([&t.id]).map_err(db_err)?;
        while let Some(r) = rows.next().map_err(db_err)? {
            t.holder.segments.push(HolderSegment {
                height: col(r, 0)?,
                lower_diameter: col(r, 1)?,
                upper_diameter: col(r, 2)?,
                extra: from_json(&col::<String>(r, 3)?)?,
            });
        }
        let mut pre = conn
            .prepare("SELECT id, name, material, surface_speed, chip_load, extra FROM presets WHERE tool_id = ?1 ORDER BY position")
            .map_err(db_err)?;
        let mut rows = pre.query([&t.id]).map_err(db_err)?;
        while let Some(r) = rows.next().map_err(db_err)? {
            t.presets.push(Preset {
                id: col(r, 0)?,
                name: col(r, 1)?,
                material: col(r, 2)?,
                surface_speed: col(r, 3)?,
                chip_load: col(r, 4)?,
                extra: from_json(&col::<String>(r, 5)?)?,
            });
        }
    }
    Ok(tools)
}

/// Read and validate the tool library in the user folder. Returns it in mm.
pub fn load_tool_library(dir: &Path) -> Result<ToolLibrary, String> {
    let conn = open(dir)?;
    let lib = ToolLibrary {
        schema_version: 1,
        units: "mm".into(),
        tools: read_tools(&conn)?,
        extra: Default::default(),
    };
    lib.validated_mm()
}

/// Check and save the tool library (spec 8.6.1, 9.1). The library is given in mm. A failed check
/// writes nothing and returns every failed check. The save is one transaction.
pub fn save_tool_library(dir: &Path, lib: &ToolLibrary) -> Result<(), Vec<String>> {
    let errs = lib.check();
    if !errs.is_empty() {
        return Err(errs);
    }
    let mut conn = open(dir).map_err(|e| vec![e])?;
    let tx = conn.transaction().map_err(|e| vec![db_err(e)])?;
    write_tools(&tx, lib).map_err(|e| vec![e])?;
    tx.commit().map_err(|e| vec![db_err(e)])
}

// ---------- Machine profiles (spec 7.2, 8.6.2) ----------

/// Write one profile row. Runs on a connection or inside a transaction.
fn write_profile(conn: &Connection, id: &str, profile: &MachineProfile) -> Result<(), String> {
    conn.execute(
        "INSERT OR REPLACE INTO profiles (id, name, body) VALUES (?1, ?2, ?3)",
        params![id, profile.name.clone().unwrap_or_default(), json_text(profile)?],
    )
    .map_err(db_err)?;
    Ok(())
}

/// Add the shipped default profile when the library has no row for it. An existing row is kept.
fn seed_default_profile(conn: &Connection) -> Result<(), String> {
    let profile: MachineProfile = serde_json::from_str(DEFAULT_PROFILE).map_err(|e| format!("shipped profile: {e}"))?;
    conn.execute(
        "INSERT OR IGNORE INTO profiles (id, name, body) VALUES (?1, ?2, ?3)",
        params![DEFAULT_PROFILE_ID, profile.name.clone().unwrap_or_default(), json_text(&profile)?],
    )
    .map_err(db_err)?;
    Ok(())
}

/// Read one profile by id.
pub fn load_profile(dir: &Path, id: &str) -> Result<MachineProfile, String> {
    check_profile_id(id)?;
    let conn = open(dir)?;
    let body: Option<String> = conn
        .query_row("SELECT body FROM profiles WHERE id = ?1", [id], |r| r.get(0))
        .optional()
        .map_err(db_err)?;
    let body = body.ok_or_else(|| format!("machine profile '{id}' not found"))?;
    from_json(&body)
}

/// The ids of the profiles in the library, sorted.
pub fn list_profiles(dir: &Path) -> Result<Vec<String>, String> {
    let conn = open(dir)?;
    let mut stmt = conn.prepare("SELECT id FROM profiles ORDER BY id").map_err(db_err)?;
    let ids = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(db_err)?
        .collect::<rusqlite::Result<Vec<String>>>()
        .map_err(db_err)?;
    Ok(ids)
}

/// Check and save a profile under `id` (spec 8.6.2). A failed check writes nothing and returns every
/// failed check.
pub fn save_profile(dir: &Path, id: &str, profile: &MachineProfile) -> Result<(), Vec<String>> {
    check_profile_id(id).map_err(|e| vec![e])?;
    let errs = crate::profile::check_profile(profile);
    if !errs.is_empty() {
        return Err(errs);
    }
    let conn = open(dir).map_err(|e| vec![e])?;
    write_profile(&conn, id, profile).map_err(|e| vec![e])
}

/// Delete a profile. The default profile is kept: new projects take their profile from it.
pub fn delete_profile(dir: &Path, id: &str) -> Result<(), String> {
    if id == DEFAULT_PROFILE_ID {
        return Err(format!("'{id}' is the default profile for new projects and cannot be deleted"));
    }
    check_profile_id(id)?;
    let conn = open(dir)?;
    let n = conn.execute("DELETE FROM profiles WHERE id = ?1", [id]).map_err(db_err)?;
    if n == 0 {
        return Err(format!("machine profile '{id}' not found"));
    }
    Ok(())
}

// ---------- User defaults (spec 4.4, layer 2; D-31) ----------

/// Read the user defaults (spec 4.4, layer 2). Each row is one dotted key of one strategy, so the
/// result is nested again by strategy. Values are checked when an operation is resolved, not here.
pub fn load_user_defaults(dir: &Path) -> Result<UserDefaults, String> {
    let conn = open(dir)?;
    let mut stmt = conn
        .prepare("SELECT strategy_id, key, value FROM user_defaults ORDER BY strategy_id, key")
        .map_err(db_err)?;
    let mut rows = stmt.query([]).map_err(db_err)?;
    let mut all = UserDefaults::new();
    while let Some(r) = rows.next().map_err(db_err)? {
        let strategy: String = col(r, 0)?;
        let key: String = col(r, 1)?;
        let value: serde_json::Value = from_json(&col::<String>(r, 2)?)?;
        let entry = all.entry(strategy).or_insert_with(|| serde_json::json!({}));
        if let Some(params) = entry.as_object_mut() {
            set_path(params, &key, value)?;
        }
    }
    Ok(all)
}

/// Set one field's user default (D-31, "Set as default"). The strategy and the field must
/// exist, and the value must suit the declaration.
pub fn set_user_default(dir: &Path, strategy_id: &str, key: &str, value: serde_json::Value) -> Result<(), String> {
    set_user_defaults(dir, strategy_id, &[(key.to_string(), Some(value))])
}

/// Set or remove several fields' user defaults of one strategy, in one transaction (spec 9.1, D-31).
/// Every value is checked first: a value the declaration refuses, or a field the strategy does not
/// have, writes nothing. A `None` removes that field's user default, as `restore_user_default` does.
pub fn set_user_defaults(dir: &Path, strategy_id: &str, entries: &[(String, Option<serde_json::Value>)]) -> Result<(), String> {
    let s = crate::strategy::strategy(strategy_id).ok_or_else(|| format!("unknown strategy '{strategy_id}'"))?;
    for (key, value) in entries {
        if let Some(value) = value {
            let d = s.decl(key).ok_or_else(|| format!("'{key}' is not a parameter of '{strategy_id}'"))?;
            crate::strategy::check_value(d, value).map_err(|e| format!("'{key}': {e}"))?;
        }
    }
    let mut conn = open(dir)?;
    let tx = conn.transaction().map_err(db_err)?;
    for (key, value) in entries {
        match value {
            Some(v) => {
                tx.execute(
                    "INSERT OR REPLACE INTO user_defaults (strategy_id, key, value) VALUES (?1, ?2, ?3)",
                    params![strategy_id, key, json_text(v)?],
                )
                .map_err(db_err)?;
            }
            None => {
                tx.execute("DELETE FROM user_defaults WHERE strategy_id = ?1 AND key = ?2", params![strategy_id, key])
                    .map_err(db_err)?;
            }
        }
    }
    tx.commit().map_err(db_err)
}

/// Remove one field's user default, so it resolves to the built-in value again (D-31, "Restore
/// factory default"). A field with no user default is not an error.
pub fn restore_user_default(dir: &Path, strategy_id: &str, key: &str) -> Result<(), String> {
    let conn = open(dir)?;
    conn.execute("DELETE FROM user_defaults WHERE strategy_id = ?1 AND key = ?2", params![strategy_id, key])
        .map_err(db_err)?;
    Ok(())
}

// ---------- Creating a new library (spec 9.1) ----------

/// Build an empty `library.db` with the default profile, then rename it into place. The JSON files of
/// earlier builds are not read, moved or deleted: no JSON is imported (owner decision, 2026-12-16).
fn create_library(dir: &Path) -> Result<(), String> {
    let db = dir.join(LIBRARY_FILE);
    let tmp = dir.join(NEW_LIBRARY_FILE);
    // A build left by an interrupted earlier start is not a library. It is replaced.
    if tmp.exists() {
        std::fs::remove_file(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    }
    if let Err(e) = build_library(&tmp) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, &db).map_err(|e| format!("{}: {e}", db.display()))
}

fn build_library(tmp: &Path) -> Result<(), String> {
    let mut conn = Connection::open_with_flags(tmp, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE)
        .map_err(db_err)?;
    conn.pragma_update(None, "foreign_keys", "ON").map_err(db_err)?;
    let tx = conn.transaction().map_err(db_err)?;
    tx.execute_batch(SCHEMA).map_err(db_err)?;
    tx.pragma_update(None, "user_version", LIBRARY_SCHEMA_VERSION).map_err(db_err)?;
    seed_default_profile(&tx)?;
    tx.commit().map_err(db_err)
}

// ---------- Settings and UI state (JSON, stay in the user folder) ----------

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
    /// Where the floating operation card sits, in window pixels (spec 8.4, 8.5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<CardPos>,
    /// The operations branch view, `sequence` or `by-tool` (spec 8.2, D-38).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operations_view: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CardPos {
    pub x: f64,
    pub y: f64,
}

impl Default for UiState {
    fn default() -> Self {
        Self { schema_version: 1, window: None, card: None, operations_view: None, extra: serde_json::Map::new() }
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

    fn fixture_library() -> ToolLibrary {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../testdata/f1/tool-library.json")).unwrap();
        serde_json::from_str(&text).unwrap()
    }

    /// One flat endmill in the old JSON layout, with a top-level preset list as earlier builds wrote it.
    const OLD_LIBRARY_WITH_LEGACY_PRESET: &str = r#"{
        "schemaVersion": 1, "units": "mm",
        "tools": [{"id": "t1", "number": 1, "name": "6 mm", "type": "flat_endmill", "diameter": 6.0,
                   "fluteLength": 18.0, "overallLength": 50.0, "shankDiameter": 6.0,
                   "holder": {"gaugeLength": 38.0, "segments": [{"height": 17.0, "lowerDiameter": 47.0, "upperDiameter": 47.0}]}}],
        "presets": [{"id": "legacy-alu", "type": "flat_endmill", "name": "Aluminium", "material": "Aluminium",
                     "surfaceSpeed": 200.0, "chipLoad": 0.05}]
    }"#;

    #[test]
    fn ensure_seeds_defaults_and_keeps_user_edits() {
        let d = scratch("seed");
        ensure_user_dir(&d).unwrap();
        assert!(d.join(LIBRARY_FILE).exists());
        let p = load_profile(&d, DEFAULT_PROFILE_ID).unwrap();
        assert_eq!(p.dialect, "centroid.rhai");
        assert!(load_tool_library(&d).unwrap().tools.is_empty());

        // The user edits the profile. A second ensure must not overwrite it.
        let mut edited = p.clone();
        edited.g0_interpolation = crate::profile::G0Interpolation::Linear;
        save_profile(&d, DEFAULT_PROFILE_ID, &edited).unwrap();
        ensure_user_dir(&d).unwrap();
        assert_eq!(load_profile(&d, DEFAULT_PROFILE_ID).unwrap().g0_interpolation,
                   crate::profile::G0Interpolation::Linear);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn profile_ids_are_limited_to_safe_characters() {
        let d = scratch("traversal");
        ensure_user_dir(&d).unwrap();
        assert!(load_profile(&d, "../tool-library").is_err());
        assert!(load_profile(&d, "a/b").is_err());
        assert!(load_profile(&d, "").is_err());
        let copy = load_profile(&d, DEFAULT_PROFILE_ID).unwrap();
        assert!(save_profile(&d, "a/b", &copy).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn profiles_list_save_and_delete_with_the_default_kept() {
        let d = scratch("profiles");
        ensure_user_dir(&d).unwrap();
        assert_eq!(list_profiles(&d).unwrap(), vec![DEFAULT_PROFILE_ID.to_string()]);

        // A saved copy appears in the list. A broken profile writes nothing and names its checks.
        let mut copy = load_profile(&d, DEFAULT_PROFILE_ID).unwrap();
        copy.name = Some("Shop mill".into());
        save_profile(&d, "shop-mill", &copy).unwrap();
        assert_eq!(list_profiles(&d).unwrap(), vec!["centroid-cnc12".to_string(), "shop-mill".to_string()]);
        assert_eq!(load_profile(&d, "shop-mill").unwrap().name.as_deref(), Some("Shop mill"));

        let mut bad = copy.clone();
        bad.rapid_feed = Some(-1.0);
        let errs = save_profile(&d, "bad", &bad).unwrap_err();
        assert!(errs.iter().any(|e| e.contains("rapid")), "{errs:?}");
        assert!(load_profile(&d, "bad").is_err());

        // A bad id is refused before anything is written.
        assert!(save_profile(&d, "../escape", &copy).is_err());

        // The default profile cannot be deleted; a copy can.
        assert!(delete_profile(&d, DEFAULT_PROFILE_ID).unwrap_err().contains("cannot be deleted"));
        delete_profile(&d, "shop-mill").unwrap();
        assert_eq!(list_profiles(&d).unwrap(), vec![DEFAULT_PROFILE_ID.to_string()]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_tool_library_with_a_duplicate_number_is_not_written() {
        let d = scratch("library-save");
        ensure_user_dir(&d).unwrap();
        let mut lib = fixture_library();
        save_tool_library(&d, &lib).unwrap();
        assert_eq!(load_tool_library(&d).unwrap().tools.len(), lib.tools.len());

        let mut copy = lib.tools[0].clone();
        copy.id = "dup".into();
        copy.name = "Duplicate".into();
        lib.tools.push(copy);
        let errs = save_tool_library(&d, &lib).unwrap_err();
        assert!(errs.iter().any(|e| e.contains("Duplicate")), "{errs:?}");
        assert_eq!(load_tool_library(&d).unwrap().tools.len(), lib.tools.len() - 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_tools_presets_and_holder_segments_go_with_the_tool() {
        let d = scratch("cascade");
        ensure_user_dir(&d).unwrap();
        let mut lib = fixture_library();
        lib.tools[0].presets.push(Preset {
            id: "cascade-preset".into(),
            name: "Test".into(),
            material: "Test".into(),
            surface_speed: 100.0,
            chip_load: 0.05,
            extra: Default::default(),
        });
        let top = lib.tools[0].holder.segments.last().map_or(0.0, |s| s.height) + 1.0;
        lib.tools[0].holder.segments.push(HolderSegment {
            height: top,
            lower_diameter: 10.0,
            upper_diameter: 10.0,
            extra: Default::default(),
        });
        save_tool_library(&d, &lib).unwrap();
        let count = |sql: &str| -> i64 {
            let conn = open(&d).unwrap();
            conn.query_row(sql, [], |r| r.get(0)).unwrap()
        };
        assert!(count("SELECT COUNT(*) FROM presets") >= 1);
        assert!(count("SELECT COUNT(*) FROM holder_segments") >= 1);

        lib.tools.clear();
        save_tool_library(&d, &lib).unwrap();
        assert_eq!(count("SELECT COUNT(*) FROM presets"), 0);
        assert_eq!(count("SELECT COUNT(*) FROM holder_segments"), 0);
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
    fn user_defaults_are_set_restored_and_checked() {
        let d = scratch("user-defaults");
        ensure_user_dir(&d).unwrap();
        assert!(load_user_defaults(&d).unwrap().is_empty());
        set_user_default(&d, "pocket.contour_parallel", "stepover", serde_json::json!(1.5)).unwrap();
        set_user_default(&d, "drill.cycle", "heights.retract", serde_json::json!(4.0)).unwrap();
        let all = load_user_defaults(&d).unwrap();
        assert_eq!(all["pocket.contour_parallel"]["stepover"], 1.5);
        assert_eq!(all["drill.cycle"]["heights"]["retract"], 4.0, "a dotted key is stored nested");
        // A value the declaration refuses, and a field the strategy does not have, write nothing.
        assert!(set_user_default(&d, "pocket.contour_parallel", "stepover", serde_json::json!("wide")).is_err());
        assert!(set_user_default(&d, "pocket.contour_parallel", "noSuchKey", serde_json::json!(1)).is_err());
        assert!(set_user_default(&d, "no.such.strategy", "stepover", serde_json::json!(1)).is_err());
        restore_user_default(&d, "pocket.contour_parallel", "stepover").unwrap();
        let all = load_user_defaults(&d).unwrap();
        assert!(!all.contains_key("pocket.contour_parallel"), "an empty strategy entry is dropped");
        assert!(all.contains_key("drill.cycle"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_batch_of_user_defaults_is_checked_first_and_written_together() {
        let d = scratch("defaults-batch");
        ensure_user_dir(&d).unwrap();
        // A refused value writes nothing, not even the good entry before it.
        let bad = vec![
            ("stepover".to_string(), Some(serde_json::json!(1.5))),
            ("noSuchKey".to_string(), Some(serde_json::json!(1))),
        ];
        assert!(set_user_defaults(&d, "pocket.contour_parallel", &bad).is_err());
        assert!(load_user_defaults(&d).unwrap().is_empty());
        // A good batch writes its values, and a null entry removes that field's default.
        set_user_defaults(&d, "pocket.contour_parallel", &[("stepover".to_string(), Some(serde_json::json!(1.5)))]).unwrap();
        assert_eq!(load_user_defaults(&d).unwrap()["pocket.contour_parallel"]["stepover"], 1.5);
        set_user_defaults(&d, "pocket.contour_parallel", &[("stepover".to_string(), None)]).unwrap();
        assert!(load_user_defaults(&d).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn missing_profile_is_an_error_not_a_default() {
        let d = scratch("missing");
        ensure_user_dir(&d).unwrap();
        assert!(load_profile(&d, "no-such-machine").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn old_json_files_are_not_imported_or_moved() {
        let d = scratch("no-json-import");
        std::fs::create_dir_all(d.join("profiles")).unwrap();
        std::fs::write(d.join("tool-library.json"), OLD_LIBRARY_WITH_LEGACY_PRESET).unwrap();
        std::fs::write(d.join("profiles").join("shop.json"), r#"{"dialect": "centroid.rhai"}"#).unwrap();
        std::fs::write(d.join("userDefaults.json"),
                       r#"{"schemaVersion": 1, "strategies": {"drill.cycle": {"heights": {"retract": 4.0}}}}"#).unwrap();

        ensure_user_dir(&d).unwrap();

        assert!(load_tool_library(&d).unwrap().tools.is_empty());
        assert_eq!(list_profiles(&d).unwrap(), vec![DEFAULT_PROFILE_ID.to_string()]);
        assert!(load_user_defaults(&d).unwrap().is_empty());
        assert!(d.join("tool-library.json").exists());
        assert!(d.join("profiles").join("shop.json").exists());
        assert!(d.join("userDefaults.json").exists());
        assert!(!d.join("migrated-json").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_broken_old_json_file_does_not_stop_the_start() {
        let d = scratch("broken-json");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("tool-library.json"), "{ not json").unwrap();
        ensure_user_dir(&d).unwrap();
        assert!(load_tool_library(&d).unwrap().tools.is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_library_from_a_newer_build_is_refused_and_not_changed() {
        let d = scratch("newer-library");
        ensure_user_dir(&d).unwrap();
        {
            let conn = Connection::open(d.join(LIBRARY_FILE)).unwrap();
            conn.pragma_update(None, "user_version", 2).unwrap();
        }
        let err = load_tool_library(&d).unwrap_err();
        assert!(err.contains("newer"), "{err}");
        let conn = Connection::open(d.join(LIBRARY_FILE)).unwrap();
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
        assert_eq!(version, 2);
        let _ = std::fs::remove_dir_all(&d);
    }
}
