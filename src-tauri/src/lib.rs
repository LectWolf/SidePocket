mod autostart;
mod commands;
mod hotkey;
mod icons;
mod plugins;
mod space;
mod state;
mod storage;
mod uninstall;
mod updater;
mod windows;

use std::sync::{Arc, Mutex};
use icons::IconCache;
use space::watcher::DirWatcherManager;
use state::{AppRuntimeState, ManagedAppState};
use tauri::Manager;
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_global_shortcut::ShortcutState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let launch_args: Vec<String> = std::env::args().collect();
    let is_uninstall_mode = uninstall::has_uninstall_flag(&launch_args);

    let mut initial_state = AppRuntimeState::load_initial();
    if !is_uninstall_mode
        && plugins::seed_sample_plugins_if_needed(
            &initial_state.storage.plugins_dir(),
            &mut initial_state.settings.sample_plugins_seeded,
            &mut initial_state.settings.seeded_builtin_plugins,
        )
    {
        let s = initial_state.settings.clone();
        let w = initial_state.workspace.clone();
        let _ = initial_state.storage.save_settings(&s, &w);
    }
    let initial_shortcut = initial_state.settings.global_shortcut.clone();
    let initial_launch_on_startup = initial_state.settings.launch_on_startup;

    tauri::Builder::default()
        .manage(ManagedAppState(Mutex::new(initial_state)))
        .manage(Arc::new(IconCache::default_root()))
        .manage(DirWatcherManager::new())
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if uninstall::has_uninstall_flag(&args) {
                let app_clone = app.clone();
                let _ = app.run_on_main_thread(move || {
                    windows::manager::open_uninstall(&app_clone, false);
                });
            } else if !args.iter().any(|a| a == "--autostart") {
                windows::manager::open_drawer(app, false);
            }
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        windows::manager::toggle_launcher(app);
                    }
                })
                .build(),
        )
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol("spvault", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            let (plugins_dir, vault_path) = {
                let state = app.state::<ManagedAppState>();
                let guard = state.0.lock().expect("app state lock poisoned");
                (
                    guard.storage.plugins_dir(),
                    guard.settings.vault_path.clone(),
                )
            };
            tauri::async_runtime::spawn_blocking(move || {
                let resp = plugins::handle_spvault_request(&plugins_dir, &vault_path, &request);
                responder.respond(resp);
            });
        })
        .setup(move |app| {
            app.state::<DirWatcherManager>()
                .attach_app(app.handle().clone());

            if is_uninstall_mode {
                if let Some(handle_win) = app.get_webview_window("handle") {
                    windows::win32::hide_window_immediate(&handle_win);
                    let _ = handle_win.hide();
                }
                windows::manager::open_uninstall(app.handle(), true);
                windows::manager::emit_state(app.handle());
                return Ok(());
            }

            let shortcut_err = hotkey::register_global_shortcut(app.handle(), &initial_shortcut).err();
            if let Some(err) = shortcut_err {
                let state = app.state::<ManagedAppState>();
                let mut guard = state.0.lock().expect("app state lock poisoned");
                guard.shortcut_error = Some(err);
            }

            windows::manager::init_windows(app.handle());
            windows::manager::emit_state(app.handle());
            windows::visibility::start_visibility_watcher(app.handle().clone());

            // 后台异步检测/注册零延迟开机自启，绝不阻塞主线程冷启动
            let app_autostart = app.handle().clone();
            std::thread::spawn(move || {
                if initial_launch_on_startup {
                    let _ = autostart::sync_autostart(&app_autostart, true);
                } else {
                    let enabled = autostart::is_autostart_enabled(&app_autostart);
                    if enabled {
                        {
                            let state = app_autostart.state::<ManagedAppState>();
                            let mut guard = state.0.lock().expect("app state lock poisoned");
                            guard.settings.launch_on_startup = true;
                        }
                        windows::manager::emit_state(&app_autostart);
                    }
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_state,
            commands::open_drawer,
            commands::close_drawer,
            commands::toggle_drawer,
            commands::open_launcher,
            commands::close_launcher,
            commands::toggle_launcher,
            commands::set_drawer_pinned,
            commands::set_drawer_interaction_locked,
            commands::set_dock_side,
            commands::set_dock_monitor,
            commands::set_drawer_width,
            commands::set_hover_to_open,
            commands::set_visibility_policy,
            commands::set_excluded_processes,
            commands::list_running_windows,
            commands::capture_window_process,
            commands::set_global_shortcut,
            commands::set_launch_on_startup,
            commands::set_file_open_mode,
            commands::set_theme_mode,
            commands::report_system_theme,
            commands::drag_handle_to,
            commands::open_settings,
            commands::set_handle_menu_open,
            commands::exit_app,
            commands::show_desktop,
            commands::set_active_space,
            commands::add_card,
            commands::update_card,
            commands::reorder_cards,
            commands::delete_card,
            commands::restore_card,
            commands::list_backups,
            commands::create_backup,
            commands::restore_backup,
            commands::dismiss_recovery,
            commands::export_backup_dialog,
            commands::import_backup_dialog,
            commands::set_default_copy_on_drop,
            commands::set_vault_path_dialog,
            commands::migrate_data_dir_dialog,
            commands::pick_folder_dialog,
            commands::list_card_entries,
            commands::sync_watched_dirs,
            commands::get_file_icons,
            commands::ingest_dropped_paths,
            commands::open_file_entry,
            commands::reveal_in_explorer,
            commands::create_folder_in_card,
            commands::rename_file_entry,
            commands::trash_file_entry,
            commands::restore_trashed_entry,
            commands::get_recent_items,
            commands::remove_recent_item,
            commands::clear_recent_items,
            commands::restore_recent_items,
            commands::list_searchable_files,
            commands::add_space,
            commands::rename_space,
            commands::reorder_spaces,
            commands::delete_space,
            commands::restore_space,
            commands::list_installed_plugins,
            commands::load_plugin_bundle,
            commands::set_plugin_enabled,
            commands::import_plugin_dialog,
            commands::inspect_plugin_dialog,
            commands::inspect_plugin_zip_dialog,
            commands::confirm_import_plugin,
            commands::cancel_import_plugin_staging,
            commands::export_plugin_zip_dialog,
            commands::uninstall_plugin,
            commands::list_missing_builtin_plugins,
            commands::restore_builtin_plugins,
            commands::open_plugins_dir,
            commands::plugin_storage_get,
            commands::plugin_storage_set,
            commands::plugin_storage_delete,
            commands::plugin_vault_write_base64,
            commands::plugin_vault_read_base64,
            commands::plugin_vault_delete,
            commands::plugin_vault_import_file,
            commands::plugin_vault_fetch_image_url,
            commands::plugin_vault_import_clipboard,
            commands::plugin_vault_resolve_path,
            commands::plugin_net_dns_query,
            commands::plugin_net_tcp_connect,
            commands::plugin_net_tcp_write,
            commands::plugin_net_tcp_read,
            commands::plugin_net_tcp_close,
            commands::plugin_net_udp_exchange,
            commands::plugin_net_http_request,
            commands::plugin_shell_exec,
            commands::plugin_shell_open,
            commands::plugin_fs_read_text,
            commands::plugin_fs_write_text,
            commands::plugin_fs_read_dir,
            commands::plugin_fs_exists,
            commands::plugin_search_set_items,
            commands::list_plugin_search_items,
            commands::execute_plugin_search_item,
            commands::set_notification_mode,
            commands::set_notification_monitor,
            commands::set_notification_position,
            commands::send_test_notification,
            commands::list_active_notifications,
            commands::set_notify_window_height,
            commands::notify_item_closed,
            commands::notify_action_clicked,
            commands::plugin_notify_send,
            commands::plugin_notify_dismiss,
            commands::open_preview_window,
            commands::get_preview_payload,
            commands::close_preview_window,
            commands::set_preview_fullscreen,
            commands::copy_text_to_clipboard,
            commands::copy_files_to_clipboard,
            commands::copy_image_to_clipboard,
            commands::copy_image_file_to_clipboard,
            commands::copy_image_bytes_to_clipboard,
            commands::read_clipboard_payload,
            commands::set_update_channel,
            commands::set_update_cdn_url,
            commands::check_for_updates,
            commands::download_and_install_update,
            commands::open_external_url,
            commands::get_uninstall_info,
            commands::run_uninstall,
            commands::finish_uninstall_and_exit,
            commands::open_path_in_explorer,
            commands::start_external_file_drag,
            commands::start_external_text_drag,
        ])
        .run(tauri::generate_context!())
        .expect("error while running SidePocket");
}
