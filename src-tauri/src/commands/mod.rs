use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

use crate::autostart;
use crate::hotkey;
use crate::state::{AppStateSnapshot, ManagedAppState};
use crate::storage::models::{
    BackupSummary, CardInstance, DockSide, RecoveryReport, RunningWindowInfo, ThemeMode,
    VisibilityPolicy,
};
use crate::windows::{manager, win32};

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[tauri::command]
pub fn get_app_state(app: AppHandle) -> AppStateSnapshot {
    manager::get_snapshot(&app)
}

#[tauri::command]
pub fn open_drawer(app: AppHandle, from_pointer: Option<bool>) {
    manager::open_drawer(&app, from_pointer.unwrap_or(false));
}

#[tauri::command]
pub fn close_drawer(app: AppHandle) {
    manager::close_drawer(&app);
}

#[tauri::command]
pub fn toggle_drawer(app: AppHandle) {
    manager::toggle_drawer(&app);
}

#[tauri::command]
pub fn open_launcher(app: AppHandle) {
    manager::open_launcher(&app);
}

#[tauri::command]
pub fn close_launcher(app: AppHandle) {
    manager::close_launcher(&app);
}

#[tauri::command]
pub fn toggle_launcher(app: AppHandle) {
    manager::toggle_launcher(&app);
}

#[tauri::command]
pub fn set_drawer_pinned(app: AppHandle, pinned: bool) {
    manager::set_drawer_pinned(&app, pinned);
}

#[tauri::command]
pub fn set_drawer_interaction_locked(app: AppHandle, locked: bool) {
    manager::set_drawer_interaction_locked(&app, locked);
}

#[tauri::command]
pub fn set_dock_side(app: AppHandle, side: DockSide) {
    manager::set_dock_side(&app, side);
}

#[tauri::command]
pub fn set_dock_monitor(app: AppHandle, monitor_name: Option<String>) {
    manager::set_dock_monitor(&app, monitor_name);
}

#[tauri::command]
pub fn set_drawer_width(app: AppHandle, width: u32) {
    manager::set_drawer_width(&app, width);
}

#[tauri::command]
pub fn set_hover_to_open(app: AppHandle, enabled: bool) {
    manager::set_hover_to_open(&app, enabled);
}

#[tauri::command]
pub fn set_visibility_policy(app: AppHandle, policy: VisibilityPolicy) {
    manager::set_visibility_policy(&app, policy);
}

#[tauri::command]
pub fn set_excluded_processes(app: AppHandle, processes: Vec<String>) {
    manager::set_excluded_processes(&app, processes);
}

#[tauri::command]
pub fn list_running_windows() -> Vec<RunningWindowInfo> {
    win32::list_running_windows()
}

#[tauri::command]
pub async fn capture_window_process(app: AppHandle) -> Result<Option<RunningWindowInfo>, String> {
    if let Some(settings_win) = app.get_webview_window("settings") {
        let _ = settings_win.hide();
    }

    let result = tauri::async_runtime::spawn_blocking(|| win32::capture_window_by_click(15_000))
        .await
        .map_err(|e| format!("窗口捕获任务异常: {}", e))?;

    if let Some(settings_win) = app.get_webview_window("settings") {
        let _ = settings_win.unminimize();
        let _ = settings_win.show();
        let _ = settings_win.set_focus();
    }

    Ok(result)
}

#[tauri::command]
pub fn set_global_shortcut(app: AppHandle, shortcut: String) -> Result<(), String> {
    if let Err(err) = hotkey::register_global_shortcut(&app, &shortcut) {
        {
            let state = app.state::<ManagedAppState>();
            let mut guard = state.0.lock().expect("app state lock poisoned");
            guard.shortcut_error = Some(err.clone());
        }
        manager::emit_state(&app);
        return Err(err);
    }

    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.settings.global_shortcut = shortcut;
        guard.shortcut_error = None;
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        guard.storage.save_settings(&s, &w)?;
    }
    manager::emit_state(&app);
    Ok(())
}

#[tauri::command]
pub fn set_launch_on_startup(app: AppHandle, enabled: bool) -> Result<(), String> {
    autostart::sync_autostart(&app, enabled)?;
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.settings.launch_on_startup = enabled;
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        guard.storage.save_settings(&s, &w)?;
    }
    manager::emit_state(&app);
    Ok(())
}

#[tauri::command]
pub fn set_theme_mode(app: AppHandle, mode: ThemeMode) {
    manager::set_theme_mode(&app, mode);
}

#[tauri::command]
pub fn report_system_theme(app: AppHandle, is_dark: bool) {
    manager::report_system_theme(&app, is_dark);
}

#[tauri::command]
pub fn drag_handle_to(app: AppHandle) {
    manager::drag_handle_to(&app);
}

#[tauri::command]
pub fn open_settings(app: AppHandle) {
    manager::open_settings(&app);
}

#[tauri::command]
pub fn exit_app(app: AppHandle) {
    app.exit(0);
}

#[tauri::command]
pub fn set_active_space(app: AppHandle, space_id: String) -> Result<(), String> {
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        if guard.workspace.spaces.iter().any(|s| s.id == space_id) {
            guard.workspace.active_space_id = space_id;
            let s = guard.settings.clone();
            let w = guard.workspace.clone();
            guard.storage.save_settings(&s, &w)?;
        }
    }
    manager::emit_state(&app);
    Ok(())
}

#[tauri::command]
pub fn add_card(
    app: AppHandle,
    space_id: String,
    plugin_id: String,
    title: String,
    config: Option<serde_json::Value>,
) -> Result<CardInstance, String> {
    let default_view = if plugin_id == "core.pocket-group" {
        "grid"
    } else {
        "list"
    };
    let card = CardInstance {
        id: format!("card-{}", now_ms()),
        space_id,
        plugin_id,
        title: title.trim().to_string(),
        view_mode: default_view.to_string(),
        collapsed: false,
        config: config.unwrap_or_else(|| serde_json::json!({})),
    };
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.workspace.cards.push(card.clone());
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        guard.storage.save_workspace(&s, &w)?;
    }
    manager::emit_state(&app);
    Ok(card)
}

#[tauri::command]
pub fn update_card(
    app: AppHandle,
    card_id: String,
    title: Option<String>,
    view_mode: Option<String>,
    collapsed: Option<bool>,
    config: Option<serde_json::Value>,
) -> Result<(), String> {
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        if let Some(card) = guard.workspace.cards.iter_mut().find(|c| c.id == card_id) {
            if let Some(t) = title {
                let trimmed = t.trim().to_string();
                if !trimmed.is_empty() {
                    card.title = trimmed;
                }
            }
            if let Some(v) = view_mode {
                if v == "grid" || v == "list" {
                    card.view_mode = v;
                }
            }
            if let Some(c) = collapsed {
                card.collapsed = c;
            }
            if let Some(cfg) = config {
                card.config = cfg;
            }
            let s = guard.settings.clone();
            let w = guard.workspace.clone();
            guard.storage.save_workspace(&s, &w)?;
        }
    }
    manager::emit_state(&app);
    Ok(())
}

#[tauri::command]
pub fn reorder_cards(
    app: AppHandle,
    space_id: String,
    ordered_card_ids: Vec<String>,
) -> Result<(), String> {
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");

        let mut space_cards: Vec<CardInstance> = Vec::new();
        let mut other_cards: Vec<CardInstance> = Vec::new();
        for card in guard.workspace.cards.drain(..) {
            if card.space_id == space_id {
                space_cards.push(card);
            } else {
                other_cards.push(card);
            }
        }

        let mut reordered: Vec<CardInstance> = Vec::with_capacity(space_cards.len());
        for id in ordered_card_ids {
            if let Some(pos) = space_cards.iter().position(|c| c.id == id) {
                reordered.push(space_cards.remove(pos));
            }
        }
        reordered.extend(space_cards);

        other_cards.extend(reordered);
        guard.workspace.cards = other_cards;

        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        guard.storage.save_workspace(&s, &w)?;
    }
    manager::emit_state(&app);
    Ok(())
}

#[tauri::command]
pub fn delete_card(
    app: AppHandle,
    card_id: String,
) -> Result<Option<(CardInstance, usize)>, String> {
    let removed = {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        if let Some(global_idx) = guard.workspace.cards.iter().position(|c| c.id == card_id) {
            let target_space = guard.workspace.cards[global_idx].space_id.clone();
            let space_idx = guard
                .workspace
                .cards
                .iter()
                .filter(|c| c.space_id == target_space)
                .position(|c| c.id == card_id)
                .unwrap_or(0);
            let card = guard.workspace.cards.remove(global_idx);
            let s = guard.settings.clone();
            let w = guard.workspace.clone();
            guard.storage.save_workspace(&s, &w)?;
            Some((card, space_idx))
        } else {
            None
        }
    };
    manager::emit_state(&app);
    Ok(removed)
}

#[tauri::command]
pub fn restore_card(
    app: AppHandle,
    card: CardInstance,
    index: Option<usize>,
) -> Result<(), String> {
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        if guard.workspace.cards.iter().any(|c| c.id == card.id) {
            return Ok(());
        }
        let target_space = card.space_id.clone();
        let desired_space_idx = index.unwrap_or(usize::MAX);

        let mut seen_in_space = 0usize;
        let mut insert_at = guard.workspace.cards.len();
        for (i, c) in guard.workspace.cards.iter().enumerate() {
            if c.space_id == target_space {
                if seen_in_space == desired_space_idx {
                    insert_at = i;
                    break;
                }
                seen_in_space += 1;
            }
        }
        guard.workspace.cards.insert(insert_at, card);
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        guard.storage.save_workspace(&s, &w)?;
    }
    manager::emit_state(&app);
    Ok(())
}

#[tauri::command]
pub fn list_backups(app: AppHandle) -> Vec<BackupSummary> {
    let state = app.state::<ManagedAppState>();
    let guard = state.0.lock().expect("app state lock poisoned");
    guard.storage.list_backups()
}

#[tauri::command]
pub fn create_backup(app: AppHandle) -> Result<BackupSummary, String> {
    let summary = {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        guard.storage.create_manual_backup(&s, &w, "manual")?
    };
    Ok(summary)
}

#[tauri::command]
pub fn restore_backup(app: AppHandle, backup_id: String) -> Result<AppStateSnapshot, String> {
    let shortcut = {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        let (settings, workspace) = guard.storage.restore_backup(&backup_id)?;
        guard.settings = settings;
        guard.workspace = workspace;
        guard.recovery = RecoveryReport::default();
        let startup = guard.settings.launch_on_startup;
        let shortcut = guard.settings.global_shortcut.clone();
        drop(guard);
        let _ = autostart::sync_autostart(&app, startup);
        shortcut
    };

    let err = hotkey::register_global_shortcut(&app, &shortcut).err();
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.shortcut_error = err;
    }

    manager::apply_restored_state(&app);
    Ok(manager::get_snapshot(&app))
}

#[tauri::command]
pub fn dismiss_recovery(app: AppHandle) -> Result<(), String> {
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.recovery = RecoveryReport::default();
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        guard.storage.save_all(&s, &w, true, "recovery-reset")?;
    }
    manager::emit_state(&app);
    Ok(())
}

#[tauri::command]
pub async fn export_backup_dialog(app: AppHandle) -> Result<Option<String>, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    app.dialog()
        .file()
        .add_filter("SidePocket 备份文件", &["spbackup.json", "json"])
        .set_file_name("sidepocket-backup.spbackup.json")
        .save_file(move |file_path| {
            let _ = tx.send(file_path);
        });

    let picked = rx.recv().map_err(|e| e.to_string())?;
    let Some(file_path) = picked else {
        return Ok(None);
    };
    let path = file_path
        .into_path()
        .map_err(|e| format!("无效保存路径: {}", e))?;

    let state = app.state::<ManagedAppState>();
    let guard = state.0.lock().expect("app state lock poisoned");
    guard
        .storage
        .export_backup_to_path(&path, &guard.settings, &guard.workspace)?;

    Ok(Some(path.to_string_lossy().into_owned()))
}

#[tauri::command]
pub async fn import_backup_dialog(app: AppHandle) -> Result<Option<AppStateSnapshot>, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    app.dialog()
        .file()
        .add_filter("SidePocket 备份文件", &["json", "spbackup.json"])
        .pick_file(move |file_path| {
            let _ = tx.send(file_path);
        });

    let picked = rx.recv().map_err(|e| e.to_string())?;
    let Some(file_path) = picked else {
        return Ok(None);
    };
    let path = file_path
        .into_path()
        .map_err(|e| format!("无效文件路径: {}", e))?;

    let (shortcut, startup) = {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        let (settings, workspace) = guard.storage.import_backup_from_path(&path)?;
        guard.settings = settings;
        guard.workspace = workspace;
        guard.recovery = RecoveryReport::default();
        (
            guard.settings.global_shortcut.clone(),
            guard.settings.launch_on_startup,
        )
    };

    let err = hotkey::register_global_shortcut(&app, &shortcut).err();
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.shortcut_error = err;
    }

    let _ = autostart::sync_autostart(&app, startup);
    manager::apply_restored_state(&app);
    Ok(Some(manager::get_snapshot(&app)))
}
