//! Tool library and machine profile manager commands (spec 8.6). Each one reads or writes the user
//! folder. Manager changes are written at once and are not undoable (spec 8.6.1).

use serde::Serialize;
use tpc_core::profile::MachineProfile;
use tpc_core::tool::{default_preset, Preset, ToolKind, ToolLibrary};
use tpc_core::userdir::{
    delete_profile, list_profiles, load_profile, load_tool_library, save_profile, save_tool_library, user_dir,
};

/// One machine profile in the manager's list. `error` is set when the file cannot be read, so a
/// broken profile still shows and can be deleted.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileEntry {
    pub id: String,
    pub name: Option<String>,
    pub error: Option<String>,
}

/// The "Default preset" a new tool starts with: the built-in cutting data for its kind (spec 8.6.1).
#[tauri::command]
pub fn get_default_preset(kind: ToolKind) -> Preset {
    default_preset(kind)
}

#[tauri::command]
pub fn get_tool_library() -> Result<ToolLibrary, String> {
    load_tool_library(&user_dir()?)
}

/// Check and write the tool library. A failed check writes nothing and returns every failed check.
#[tauri::command]
pub fn save_tool_library_file(library: ToolLibrary) -> Result<(), Vec<String>> {
    let dir = user_dir().map_err(|e| vec![e])?;
    save_tool_library(&dir, &library)
}

#[tauri::command]
pub fn list_machine_profiles() -> Result<Vec<ProfileEntry>, String> {
    let dir = user_dir()?;
    Ok(list_profiles(&dir)?
        .into_iter()
        .map(|id| match load_profile(&dir, &id) {
            Ok(p) => ProfileEntry { name: p.name.clone(), id, error: None },
            Err(e) => ProfileEntry { id, name: None, error: Some(e) },
        })
        .collect())
}

#[tauri::command]
pub fn get_machine_profile(id: String) -> Result<MachineProfile, String> {
    load_profile(&user_dir()?, &id)
}

/// Check and write a machine profile under `id`. A failed check writes nothing.
#[tauri::command]
pub fn save_machine_profile(id: String, profile: MachineProfile) -> Result<(), Vec<String>> {
    let dir = user_dir().map_err(|e| vec![e])?;
    save_profile(&dir, &id, &profile)
}

/// Delete a machine profile file. The default profile is refused by the core.
#[tauri::command]
pub fn delete_machine_profile(id: String) -> Result<(), String> {
    delete_profile(&user_dir()?, &id)
}
