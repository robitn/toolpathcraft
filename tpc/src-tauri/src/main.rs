//! ToolpathCraft Tauri host. M0 spike: one test mesh over binary IPC.

use tpc_geom::{m0_test_part, pack_mesh_for_ipc, tessellate_display};

/// Returns the M0 test part as a raw binary buffer (see `pack_mesh_for_ipc`).
/// The frontend receives it as an `ArrayBuffer`, not JSON.
#[tauri::command]
fn get_test_mesh() -> Result<tauri::ipc::Response, String> {
    let part = m0_test_part().map_err(|e| e.to_string())?;
    let mesh = tessellate_display(&part).map_err(|e| e.to_string())?;
    Ok(tauri::ipc::Response::new(pack_mesh_for_ipc(&mesh)))
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_test_mesh])
        .run(tauri::generate_context!())
        .expect("error while running ToolpathCraft");
}
