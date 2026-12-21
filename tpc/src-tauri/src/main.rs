//! ToolpathCraft Tauri host.
//!
//! M0 kept `get_test_mesh`. M1 adds the F1 program: G-code text and binary
//! preview segments. The F1 project is read from the repo's testdata, which is
//! a development path. A project picker comes later.

mod library_commands;
mod mcp;
mod project_commands;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow, WindowEvent};
use tpc_core::ir::Event;
use tpc_core::plan::plan;
use tpc_core::profile::MachineProfile;
use tpc_core::project::load_project;
use tpc_core::userdir::{
    ensure_user_dir, load_profile, load_settings, load_tool_library, load_ui_state, save_ui_state,
    user_dir, UiState, WindowRect, DEFAULT_PROFILE_ID,
};
use tpc_geom::{m0_test_part, pack_mesh_for_ipc, tessellate_display};
use tpc_post::{emit, Dialect};

fn f1_project_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../testdata/f1/f1.tpc")
}

/// Plan the F1 project. Returns events and the profile used to emit them.
fn f1_events() -> Result<(Vec<Event>, MachineProfile), String> {
    let mut lp = load_project(&f1_project_path())?;
    // The F1 file predates D-81; its depths become picked floors here, as in the tests.
    tpc_core::project::carry_legacy_depths(&mut lp.project);
    let events = plan(&lp.project, &lp.tools, None)?;
    Ok((events, lp.profile))
}

/// G-code for F1, one line per block.
#[tauri::command]
fn get_f1_gcode() -> Result<String, String> {
    let (events, profile) = f1_events()?;
    let lines = emit(&events, &profile, &Dialect::centroid_cnc12())?;
    Ok(lines.join("\n") + "\n")
}

/// Returns the M0 test part as a raw binary buffer (see `pack_mesh_for_ipc`).
#[tauri::command]
fn get_test_mesh() -> Result<tauri::ipc::Response, String> {
    let part = m0_test_part().map_err(|e| e.to_string())?;
    let mesh = tessellate_display(&part).map_err(|e| e.to_string())?;
    let faces = tpc_geom::faces::model_faces(&part);
    Ok(tauri::ipc::Response::new(pack_mesh_for_ipc(&mesh, &tpc_geom::faces::triangle_faces(&mesh, &faces))))
}

/// Load the user folder at startup (D-22). Settings, profile, and tool library errors stop
/// the app with a message: a bad user file must not be silently replaced. UI state is
/// optional, so a bad file only logs and the window opens at its default size.
fn load_user_folder(dir: &Path) -> Result<(), String> {
    ensure_user_dir(dir)?;
    load_settings(dir)?;
    load_profile(dir, DEFAULT_PROFILE_ID)?;
    load_tool_library(dir)?;
    Ok(())
}

/// The smallest window, in logical pixels (width, height). It matches `minWidth` and `minHeight`
/// in tauri.conf.json. The window is not made smaller than this, and a saved size is raised to it.
const MIN_WINDOW: (f64, f64) = (1270.0, 900.0);

/// The window's rectangle is kept only if its top-left corner is on a connected monitor,
/// so a window saved on a disconnected display is not restored off screen.
fn on_screen(win: &WebviewWindow, r: &WindowRect) -> bool {
    let Ok(monitors) = win.available_monitors() else {
        return false;
    };
    monitors.iter().any(|m| {
        let (mx, my) = (m.position().x, m.position().y);
        let (mw, mh) = (m.size().width as i32, m.size().height as i32);
        r.x >= mx && r.x < mx + mw && r.y >= my && r.y < my + mh
    })
}

fn restore_window(win: &WebviewWindow, dir: &Path) {
    let state = load_ui_state(dir).unwrap_or_else(|e| {
        eprintln!("ui-state.json ignored: {e}");
        UiState::default()
    });
    let Some(r) = state.window else {
        return;
    };
    // A saved size below the minimum is raised to it (tauri.conf.json, MIN_WINDOW).
    let scale = win.scale_factor().unwrap_or(1.0);
    let width = (f64::from(r.width)).max(MIN_WINDOW.0 * scale).round() as u32;
    let height = (f64::from(r.height)).max(MIN_WINDOW.1 * scale).round() as u32;
    let _ = win.set_size(PhysicalSize::new(width, height));
    if on_screen(win, &r) {
        let _ = win.set_position(PhysicalPosition::new(r.x, r.y));
    }
}

/// Save the window rectangle when the user closes the window.
fn save_window_on_close(win: &WebviewWindow, dir: PathBuf) {
    let w = win.clone();
    win.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { .. } = event {
            let (Ok(pos), Ok(size)) = (w.outer_position(), w.outer_size()) else {
                return;
            };
            let state = UiState {
                window: Some(WindowRect { x: pos.x, y: pos.y, width: size.width, height: size.height }),
                ..load_ui_state(&dir).unwrap_or_default()
            };
            if let Err(e) = save_ui_state(&dir, &state) {
                eprintln!("ui-state.json not saved: {e}");
            }
        }
    });
}

/// The event that asks the frontend to show the save prompt before the app quits (D-79).
const QUIT_REQUEST_EVENT: &str = "quit-requested";

/// Set by `quit_app` once the user has saved or chosen Don't Save. The exit is then let through.
static QUIT_CONFIRMED: AtomicBool = AtomicBool::new(false);

fn has_unsaved_edits(app: &tauri::AppHandle) -> bool {
    app.try_state::<project_commands::SessionState>()
        .is_some_and(|s| project_commands::has_unsaved_edits(s.inner()))
}

/// Closing the window with unsaved edits asks first (D-79). The close is held until the prompt
/// answers, and `quit_app` then exits.
fn guard_window_close(win: &WebviewWindow, app: tauri::AppHandle) {
    win.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            if !QUIT_CONFIRMED.load(Ordering::SeqCst) && has_unsaved_edits(&app) {
                api.prevent_close();
                let _ = app.emit(QUIT_REQUEST_EVENT, ());
            }
        }
    });
}

/// The app's Quit item. It is ours, not the predefined one: on macOS the predefined Quit ends the
/// process without ExitRequested, so the save prompt (D-79) would never run.
const QUIT_MENU_ID: &str = "quit-app";

/// The menu bar: the predefined items, with Quit replaced by `QUIT_MENU_ID`.
fn build_menu(app: &tauri::AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let quit = MenuItem::with_id(app, QUIT_MENU_ID, "Quit ToolpathCraft", true, Some("CmdOrCtrl+Q"))?;
    let app_menu = Submenu::with_items(
        app,
        "ToolpathCraft",
        true,
        &[
            &PredefinedMenuItem::about(app, None, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::services(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;
    let file = Submenu::with_items(app, "File", true, &[&PredefinedMenuItem::close_window(app, None)?])?;
    let edit = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;
    let view = Submenu::with_items(app, "View", true, &[&PredefinedMenuItem::fullscreen(app, None)?])?;
    let window = Submenu::with_items(
        app,
        "Window",
        true,
        &[&PredefinedMenuItem::minimize(app, None)?, &PredefinedMenuItem::close_window(app, None)?],
    )?;
    Menu::with_items(app, &[&app_menu, &file, &edit, &view, &window])
}

/// Quit from the menu: asks to save when there are unsaved edits (D-79), and exits otherwise.
fn request_quit(app: &tauri::AppHandle) {
    if has_unsaved_edits(app) {
        let _ = app.emit(QUIT_REQUEST_EVENT, ());
    } else {
        QUIT_CONFIRMED.store(true, Ordering::SeqCst);
        app.exit(0);
    }
}

/// Called by the save prompt once the edits are saved or dropped. Lets the exit through.
#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    QUIT_CONFIRMED.store(true, Ordering::SeqCst);
    app.exit(0);
}

fn main() {
    // `--mcp` runs the MCP server on stdio with no window (spec 9.4, D-86).
    if std::env::args().any(|a| a == "--mcp") {
        if let Err(e) = mcp::run_stdio() {
            eprintln!("tpc-app --mcp: {e}");
            std::process::exit(1);
        }
        return;
    }
    tauri::Builder::default()
        .menu(build_menu)
        .on_menu_event(|app, event| {
            if event.id() == QUIT_MENU_ID {
                request_quit(app);
            }
        })
        .setup(|app| {
            let dir = user_dir()?;
            load_user_folder(&dir)?;
            if let Some(win) = app.get_webview_window("main") {
                restore_window(&win, &dir);
                save_window_on_close(&win, dir);
                guard_window_close(&win, app.handle().clone());
            }
            Ok(())
        })
        .plugin(tauri_plugin_dialog::init())
        .manage(project_commands::SessionState::default())
        .invoke_handler(tauri::generate_handler![
            get_test_mesh,
            get_f1_gcode,
            project_commands::session_state,
            project_commands::get_model_mesh,
            project_commands::get_model_bounds,
            project_commands::get_operation_toolpath,
            project_commands::open_project,
            project_commands::import_step,
            project_commands::save_project,
            project_commands::save_project_as,
            project_commands::set_parameter,
            project_commands::operation_fields,
            project_commands::edit_operation,
            project_commands::preset_values,
            project_commands::set_machine,
            project_commands::set_geometry,
            project_commands::add_operation,
            project_commands::add_setup,
            project_commands::edit_setup,
            project_commands::refresh_tools,
            project_commands::delete_setup,
            project_commands::delete_operation,
            project_commands::move_operation,
            project_commands::pick_floor,
            project_commands::pick_top_face,
            project_commands::pick_hole,
            project_commands::get_model_edges,
            project_commands::pick_loop,
            project_commands::set_user_default,
            project_commands::restore_user_default,
            project_commands::set_user_defaults,
            project_commands::ui_state,
            project_commands::set_card_position,
            project_commands::set_operations_view,
            project_commands::undo,
            project_commands::redo,
            project_commands::preview_update,
            project_commands::update_model,
            project_commands::close_project,
            project_commands::post_project,
            project_commands::clearance_check,
            quit_app,
            project_commands::write_program,
            library_commands::get_tool_library,
            library_commands::get_default_preset,
            library_commands::save_tool_library_file,
            library_commands::list_machine_profiles,
            library_commands::get_machine_profile,
            library_commands::save_machine_profile,
            library_commands::delete_machine_profile,
        ])
        .build(tauri::generate_context!())
        .expect("error while building ToolpathCraft")
        .run(|app, event| {
            // Cmd+Q (ExitRequested) asks the same question as closing the window (D-79).
            if let tauri::RunEvent::ExitRequested { api, .. } = event {
                if !QUIT_CONFIRMED.load(Ordering::SeqCst) && has_unsaved_edits(app) {
                    api.prevent_exit();
                    let _ = app.emit(QUIT_REQUEST_EVENT, ());
                }
            }
        });
}
