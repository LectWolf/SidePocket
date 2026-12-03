mod autostart;
mod commands;
mod hotkey;
mod state;
mod storage;
mod windows;

use std::sync::Mutex;
use state::{AppRuntimeState, ManagedAppState};
use tauri::Manager;
use tauri_plugin_autostart::MacosLauncher;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut initial_state = AppRuntimeState::load_initial();
    let initial_shortcut = initial_state.settings.global_shortcut.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            windows::manager::open_drawer(app);
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            // 同步当前系统真实自启状态（如果与配置不一致则以系统为准或保持）
            if initial_state.settings.launch_on_startup {
                let _ = autostart::sync_autostart(app.handle(), true);
            } else {
                initial_state.settings.launch_on_startup =
                    autostart::is_autostart_enabled(app.handle());
            }

            app.manage(ManagedAppState(Mutex::new(initial_state)));
            windows::manager::init_windows(app.handle());
            let _ = hotkey::register_global_shortcut(app.handle(), &initial_shortcut);
            windows::visibility::start_visibility_watcher(app.handle().clone());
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
            commands::set_excluded_processes,
            commands::set_global_shortcut,
            commands::set_launch_on_startup,
            commands::set_theme_mode,
            commands::report_system_theme,
            commands::drag_handle_to,
            commands::open_settings,
            commands::exit_app,
            commands::set_active_space,
            commands::add_card,
            commands::update_card,
            commands::move_card,
            commands::delete_card,
            commands::list_backups,
            commands::create_backup,
            commands::restore_backup,
            commands::dismiss_recovery,
            commands::export_backup_dialog,
            commands::import_backup_dialog,
        ])
        .run(tauri::generate_context!())
        .expect("error while running SidePocket");
}
