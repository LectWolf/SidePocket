mod commands;
mod state;
mod windows;

use std::sync::Mutex;
use state::{AppRuntimeState, ManagedAppState};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            windows::manager::open_drawer(app);
        }))
        .manage(ManagedAppState(Mutex::new(AppRuntimeState::default())))
        .setup(|app| {
            windows::manager::init_windows(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_state,
            commands::open_drawer,
            commands::close_drawer,
            commands::toggle_drawer,
            commands::set_drawer_pinned,
            commands::set_dock_side,
            commands::set_drawer_width,
            commands::set_hover_to_open,
            commands::set_visibility_policy,
            commands::set_launch_on_startup,
            commands::set_theme_mode,
            commands::report_system_theme,
            commands::drag_handle_to,
            commands::open_settings,
            commands::exit_app,
        ])
        .run(tauri::generate_context!())
        .expect("error while running SidePocket");
}
