use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine as _;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::DialogExt;

use crate::autostart;
use crate::hotkey;
use crate::icons::IconCache;
use crate::plugins::{
    self, BuiltinPluginBrief, DispatchedNotification, DnsRecordResult, HttpRequestOptions,
    HttpResponseResult, InstalledPluginInfo, NotificationAction, NotificationBadge,
    NotificationField, PluginBundle, PluginFsEntry, PluginImportPreview,
    PluginNotificationPayload, PluginPreviewPayload, PluginSearchItem, PluginVaultFileInfo,
    ShellExecResult,
    StoredPluginSearchItem, TcpConnectResult, TcpReadResult, UdpExchangeResult,
};
use crate::space::{ops, watcher::DirWatcherManager};
use crate::state::{AppStateSnapshot, ManagedAppState};
use crate::storage::engine::{
    copy_dir_contents_recursive, is_subpath_of, paths_equal_norm, StorageEngine,
};
use crate::storage::models::{
    BackupSummary, CardInstance, DirectoryListing, DockSide, FileOpenMode, IngestSummary,
    NotificationMode, NotificationPosition, RecentEntry, RecoveryReport, RunningWindowInfo,
    SearchableFile, SpaceTab, ThemeMode, UpdateChannel, VisibilityPolicy,
};
use crate::uninstall::{self, UninstallInfo, UninstallRequest, UninstallResult};
use crate::updater::{self, UpdateCheckResult};
use crate::windows::{manager, win32};

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[tauri::command]
pub fn get_app_state(app: AppHandle, window: tauri::WebviewWindow) -> AppStateSnapshot {
    if window.label() == "handle" {
        manager::ensure_handle_drop_wake_target(&app);
    }
    manager::get_snapshot(&app)
}

#[tauri::command]
pub async fn open_drawer(app: AppHandle, from_pointer: Option<bool>) {
    manager::open_drawer(&app, from_pointer.unwrap_or(false));
}

#[tauri::command]
pub fn close_drawer(app: AppHandle) {
    manager::close_drawer(&app);
}

#[tauri::command]
pub async fn toggle_drawer(app: AppHandle) {
    manager::toggle_drawer(&app);
}

#[tauri::command]
pub async fn open_launcher(app: AppHandle) {
    manager::open_launcher(&app);
}

#[tauri::command]
pub fn close_launcher(app: AppHandle) {
    manager::close_launcher(&app);
}

#[tauri::command]
pub async fn toggle_launcher(app: AppHandle) {
    manager::toggle_launcher(&app);
}

#[tauri::command]
pub fn set_handle_menu_open(
    app: AppHandle,
    open: bool,
    item_count: Option<usize>,
) -> Option<manager::HandleMenuLayout> {
    manager::set_handle_menu_open(&app, open, item_count.unwrap_or(0))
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
pub fn set_file_open_mode(app: AppHandle, mode: FileOpenMode) -> Result<(), String> {
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.settings.file_open_mode = mode;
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
pub fn drag_handle_to(app: AppHandle, persist: Option<bool>, grab_offset_y: Option<f64>) {
    manager::drag_handle_to(&app, persist.unwrap_or(false), grab_offset_y);
}

#[tauri::command]
pub async fn open_settings(app: AppHandle) {
    manager::open_settings(&app);
}

#[tauri::command]
pub fn exit_app(app: AppHandle) {
    app.exit(0);
}

#[tauri::command]
pub fn show_desktop(app: AppHandle, monitor_name: Option<String>) {
    manager::close_launcher(&app);
    let should_close_drawer = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        if !guard.drawer_open || guard.drawer_pinned {
            false
        } else if let Some(ref target) = monitor_name {
            win32::resolve_monitor(guard.settings.dock_monitor.as_deref()).name == *target
        } else {
            true
        }
    };
    if should_close_drawer {
        manager::close_drawer(&app);
    }
    win32::toggle_show_desktop_for_monitor(monitor_name.as_deref());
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
        guard.workspace.cards.insert(0, card.clone());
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
    space_id: Option<String>,
    title: Option<String>,
    view_mode: Option<String>,
    collapsed: Option<bool>,
    config: Option<serde_json::Value>,
) -> Result<(), String> {
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        let valid_space_id = space_id.filter(|sid| {
            guard.workspace.spaces.iter().any(|sp| &sp.id == sid)
        });
        if let Some(card) = guard.workspace.cards.iter_mut().find(|c| c.id == card_id) {
            if let Some(sid) = valid_space_id {
                card.space_id = sid;
            }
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
            guard.plugin_search_items.remove(&card_id);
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
        guard.storage.create_manual_backup(&s, &w, "手动备份")?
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
        let active_ids: HashSet<String> = guard.workspace.cards.iter().map(|c| c.id.clone()).collect();
        guard.plugin_search_items.retain(|cid, _| active_ids.contains(cid));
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
        guard.storage.save_all(&s, &w, true, "异常重置备份")?;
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
        let active_ids: HashSet<String> = guard.workspace.cards.iter().map(|c| c.id.clone()).collect();
        guard.plugin_search_items.retain(|cid, _| active_ids.contains(cid));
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

// ---------- Phase 3: 真实空间、图标、目录监听、最近使用与搜索 ----------

#[tauri::command]
pub fn set_default_copy_on_drop(app: AppHandle, enabled: bool) {
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.settings.default_copy_on_drop = enabled;
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        let _ = guard.storage.save_settings(&s, &w);
    }
    manager::emit_state(&app);
}

#[tauri::command]
pub async fn set_vault_path_dialog(app: AppHandle) -> Result<Option<String>, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    app.dialog().file().pick_folder(move |folder| {
        let _ = tx.send(folder);
    });
    let picked = rx.recv().map_err(|e| e.to_string())?;
    let Some(folder) = picked else {
        return Ok(None);
    };
    let picked_path = folder
        .into_path()
        .map_err(|e| format!("无效目录路径: {}", e))?;

    let old_vault = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        PathBuf::from(&guard.settings.vault_path)
    };

    let target_vault = if !paths_equal_norm(&picked_path, &old_vault)
        && picked_path
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| !s.eq_ignore_ascii_case("Vault") && !s.eq_ignore_ascii_case("SidePocketVault"))
            .unwrap_or(true)
        && fs_dir_has_entries(&picked_path)
    {
        picked_path.join("SidePocketVault")
    } else {
        picked_path
    };

    if paths_equal_norm(&old_vault, &target_vault)
        || is_subpath_of(&target_vault, &old_vault)
        || is_subpath_of(&old_vault, &target_vault)
    {
        return Err("新目录与当前收纳目录相同或存在包含关系，请选择其他目录".to_string());
    }

    let old_for_copy = old_vault.clone();
    let new_for_copy = target_vault.clone();
    tauri::async_runtime::spawn_blocking(move || {
        copy_dir_contents_recursive(&old_for_copy, &new_for_copy)?;
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| format!("迁移收纳目录失败: {e}"))??;

    let new_path_str = target_vault.to_string_lossy().into_owned();
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.settings.vault_path = new_path_str.clone();
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        guard.storage.save_settings(&s, &w)?;
        guard.storage.rewrite_recent_prefix(&old_vault, &target_vault);
    }

    if old_vault.exists() {
        let _ = std::fs::remove_dir_all(&old_vault);
        if let Some(parent) = old_vault.parent() {
            if parent
                .file_name()
                .and_then(|s| s.to_str())
                .map(|s| s.eq_ignore_ascii_case("SidePocket"))
                .unwrap_or(false)
                && !fs_dir_has_entries(parent)
            {
                let _ = std::fs::remove_dir(parent);
            }
        }
    }

    manager::emit_state(&app);
    let _ = app.emit("app:recent-changed", ());
    Ok(Some(new_path_str))
}

fn fs_dir_has_entries(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .ok()
        .and_then(|mut it| it.next())
        .is_some()
}

#[tauri::command]
pub async fn migrate_data_dir_dialog(app: AppHandle) -> Result<Option<String>, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    app.dialog().file().pick_folder(move |folder| {
        let _ = tx.send(folder);
    });
    let picked = rx.recv().map_err(|e| e.to_string())?;
    let Some(folder) = picked else {
        return Ok(None);
    };
    let picked_path = folder
        .into_path()
        .map_err(|e| format!("无效目录路径: {}", e))?;

    let old_base = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        guard.storage.base_dir().to_path_buf()
    };

    let target_base = if !paths_equal_norm(&picked_path, &old_base)
        && picked_path
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| {
                !s.eq_ignore_ascii_case("SidePocketData")
                    && !s.eq_ignore_ascii_case("SidePocket")
            })
            .unwrap_or(true)
        && fs_dir_has_entries(&picked_path)
    {
        picked_path.join("SidePocketData")
    } else {
        picked_path
    };

    if paths_equal_norm(&old_base, &target_base)
        || is_subpath_of(&target_base, &old_base)
        || is_subpath_of(&old_base, &target_base)
    {
        return Err("目标路径与当前数据目录相同或存在包含关系，请选择其他位置".to_string());
    }

    let subdirs = ["meta", "backups", "corrupted", "plugins", "plugin_data", "cache"];
    let old_clone = old_base.clone();
    let new_clone = target_base.clone();
    tauri::async_runtime::spawn_blocking(move || {
        std::fs::create_dir_all(&new_clone).map_err(|e| format!("创建目标数据目录失败: {e}"))?;
        for sub in subdirs {
            let src = old_clone.join(sub);
            if src.exists() {
                copy_dir_contents_recursive(&src, &new_clone.join(sub))?;
            }
        }
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| format!("数据目录迁移异常: {e}"))??;

    StorageEngine::write_base_dir_pointer(&target_base)?;

    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.storage = StorageEngine::with_base_dir(target_base.clone());
    }

    // 清理旧目录中的已迁出子目录（默认路径下会保留 storage-location.json 引导指针）
    for sub in subdirs {
        let src = old_base.join(sub);
        if src.exists() {
            let _ = std::fs::remove_dir_all(&src);
        }
    }
    if !paths_equal_norm(&old_base, &StorageEngine::default_bootstrap_dir())
        && !fs_dir_has_entries(&old_base)
    {
        let _ = std::fs::remove_dir(&old_base);
    }

    manager::emit_state(&app);
    let _ = app.emit("plugins:changed", ());
    let _ = app.emit("app:recent-changed", ());
    Ok(Some(target_base.to_string_lossy().into_owned()))
}

#[tauri::command]
pub async fn pick_folder_dialog(app: AppHandle) -> Result<Option<String>, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    app.dialog().file().pick_folder(move |folder| {
        let _ = tx.send(folder);
    });
    let picked = rx.recv().map_err(|e| e.to_string())?;
    let Some(folder) = picked else {
        return Ok(None);
    };
    let path = folder
        .into_path()
        .map_err(|e| format!("无效目录路径: {}", e))?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

#[tauri::command]
pub fn list_card_entries(
    app: AppHandle,
    card_id: String,
    sub_path: Option<String>,
    sort_by: Option<String>,
) -> Result<DirectoryListing, String> {
    let (vault_path, card) = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        let card = guard
            .workspace
            .cards
            .iter()
            .find(|c| c.id == card_id)
            .cloned()
            .ok_or_else(|| "未找到指定卡片".to_string())?;
        (guard.settings.vault_path.clone(), card)
    };

    let target_dir = ops::resolve_card_target_dir(&vault_path, &card, sub_path.as_deref())?;
    let default_sort = if card.plugin_id == "core.folder-mirror" {
        "modified"
    } else {
        "name"
    };
    Ok(ops::list_directory(
        &target_dir,
        sort_by.as_deref().unwrap_or(default_sort),
    ))
}

#[tauri::command]
pub fn sync_watched_dirs(app: AppHandle, dirs: Vec<String>) {
    let watcher = app.state::<DirWatcherManager>();
    let paths: Vec<PathBuf> = dirs.into_iter().map(|s| ops::expand_user_vars(&s)).collect();
    watcher.sync_dirs(paths);
}

#[tauri::command]
pub async fn get_file_icons(
    app: AppHandle,
    paths: Vec<String>,
) -> Result<HashMap<String, String>, String> {
    let cache = app.state::<Arc<IconCache>>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || cache.get_icons_batch(&paths))
        .await
        .map_err(|e| format!("图标提取任务失败: {}", e))
}

#[tauri::command]
pub fn ingest_dropped_paths(
    app: AppHandle,
    card_id: String,
    sub_path: Option<String>,
    paths: Vec<String>,
    copy_mode: Option<bool>,
    conflict_policy: Option<String>,
) -> Result<IngestSummary, String> {
    let (vault_path, default_copy, card) = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        let card = guard
            .workspace
            .cards
            .iter()
            .find(|c| c.id == card_id)
            .cloned()
            .ok_or_else(|| "未找到目标卡片".to_string())?;
        (
            guard.settings.vault_path.clone(),
            guard.settings.default_copy_on_drop,
            card,
        )
    };

    let target_dir = ops::resolve_card_target_dir(&vault_path, &card, sub_path.as_deref())?;
    let use_copy = copy_mode.unwrap_or(default_copy);
    let policy = conflict_policy.unwrap_or_else(|| "ask".to_string());
    let summary = ops::ingest_dropped_paths(&target_dir, paths, use_copy, &policy);
    let _ = app.emit("space:dir-changed", ());
    Ok(summary)
}

#[tauri::command]
pub fn open_file_entry(
    app: AppHandle,
    path: String,
    as_admin: Option<bool>,
    record_recent: Option<bool>,
) -> Result<(), String> {
    let p = Path::new(&path);
    ops::open_path(p, as_admin.unwrap_or(false))?;

    if record_recent.unwrap_or(true) {
        let is_dir = p.is_dir();
        let display = ops::display_name_for_path(p, is_dir);
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        let _ = guard.storage.record_recent(&path, &display, is_dir);
        let _ = app.emit("app:recent-changed", ());
    }
    Ok(())
}

#[tauri::command]
pub fn reveal_in_explorer(path: String) -> Result<(), String> {
    ops::reveal_in_explorer(Path::new(&path))
}

#[tauri::command]
pub fn create_folder_in_card(
    app: AppHandle,
    card_id: String,
    sub_path: Option<String>,
    name: String,
) -> Result<String, String> {
    let (vault_path, card) = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        let card = guard
            .workspace
            .cards
            .iter()
            .find(|c| c.id == card_id)
            .cloned()
            .ok_or_else(|| "未找到卡片".to_string())?;
        (guard.settings.vault_path.clone(), card)
    };

    let target_dir = ops::resolve_card_target_dir(&vault_path, &card, sub_path.as_deref())?;
    let created = ops::create_subfolder(&target_dir, &name)?;
    let _ = app.emit("space:dir-changed", ());
    Ok(created)
}

#[tauri::command]
pub fn rename_file_entry(app: AppHandle, path: String, new_name: String) -> Result<String, String> {
    let renamed = ops::rename_entry(Path::new(&path), &new_name)?;
    let _ = app.emit("space:dir-changed", ());
    Ok(renamed)
}

#[tauri::command]
pub fn trash_file_entry(app: AppHandle, path: String) -> Result<(), String> {
    ops::trash_entry(Path::new(&path))?;
    {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        let _ = guard.storage.remove_recent(&path);
    }
    let _ = app.emit("space:dir-changed", ());
    let _ = app.emit("app:recent-changed", ());
    Ok(())
}

#[tauri::command]
pub fn restore_trashed_entry(app: AppHandle, path: String) -> Result<(), String> {
    ops::restore_trashed_entry(Path::new(&path))?;
    let _ = app.emit("space:dir-changed", ());
    Ok(())
}

#[tauri::command]
pub fn get_recent_items(app: AppHandle) -> Vec<RecentEntry> {
    let state = app.state::<ManagedAppState>();
    let guard = state.0.lock().expect("app state lock poisoned");
    guard.storage.load_recent().items
}

#[tauri::command]
pub fn remove_recent_item(app: AppHandle, path: String) -> Result<(), String> {
    {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        guard.storage.remove_recent(&path)?;
    }
    let _ = app.emit("app:recent-changed", ());
    Ok(())
}

#[tauri::command]
pub fn clear_recent_items(app: AppHandle) -> Result<(), String> {
    {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        guard.storage.clear_recent()?;
    }
    let _ = app.emit("app:recent-changed", ());
    Ok(())
}

#[tauri::command]
pub fn restore_recent_items(app: AppHandle, items: Vec<RecentEntry>) -> Result<(), String> {
    {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        guard.storage.replace_recent(items)?;
    }
    let _ = app.emit("app:recent-changed", ());
    Ok(())
}

#[tauri::command]
pub fn list_searchable_files(app: AppHandle) -> Vec<SearchableFile> {
    let (vault_path, workspace) = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        (guard.settings.vault_path.clone(), guard.workspace.clone())
    };
    ops::collect_searchable_files(&vault_path, &workspace)
}

// ============================================================================
// 空间标签页管理（新建 / 重命名 / 删除与撤回）
// ============================================================================

#[tauri::command]
pub fn add_space(app: AppHandle, name: String) -> Result<SpaceTab, String> {
    let trimmed = name.trim().to_string();
    if trimmed.is_empty() {
        return Err("空间名称不能为空".to_string());
    }
    let space = SpaceTab {
        id: format!("space-{}", now_ms()),
        name: trimmed,
    };
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.workspace.spaces.push(space.clone());
        guard.workspace.active_space_id = space.id.clone();
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        guard.storage.save_workspace(&s, &w)?;
    }
    manager::emit_state(&app);
    Ok(space)
}

#[tauri::command]
pub fn rename_space(app: AppHandle, space_id: String, name: String) -> Result<(), String> {
    let trimmed = name.trim().to_string();
    if trimmed.is_empty() {
        return Err("空间名称不能为空".to_string());
    }
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        if let Some(space) = guard.workspace.spaces.iter_mut().find(|s| s.id == space_id) {
            space.name = trimmed;
            let s = guard.settings.clone();
            let w = guard.workspace.clone();
            guard.storage.save_workspace(&s, &w)?;
        }
    }
    manager::emit_state(&app);
    Ok(())
}

#[tauri::command]
pub fn reorder_spaces(app: AppHandle, ordered_space_ids: Vec<String>) -> Result<(), String> {
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        let mut remaining = std::mem::take(&mut guard.workspace.spaces);
        let mut reordered = Vec::with_capacity(remaining.len());
        for id in ordered_space_ids {
            if let Some(pos) = remaining.iter().position(|s| s.id == id) {
                reordered.push(remaining.remove(pos));
            }
        }
        reordered.extend(remaining);
        guard.workspace.spaces = reordered;
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        guard.storage.save_workspace(&s, &w)?;
    }
    manager::emit_state(&app);
    Ok(())
}

#[tauri::command]
pub fn delete_space(
    app: AppHandle,
    space_id: String,
) -> Result<Option<(SpaceTab, usize, Vec<CardInstance>)>, String> {
    let removed = {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        if guard.workspace.spaces.len() <= 1 {
            return Err("至少保留一个空间标签页".to_string());
        }
        if let Some(idx) = guard.workspace.spaces.iter().position(|s| s.id == space_id) {
            let space = guard.workspace.spaces.remove(idx);
            let mut removed_cards = Vec::new();
            let mut remaining_cards = Vec::new();
            for card in guard.workspace.cards.drain(..) {
                if card.space_id == space_id {
                    removed_cards.push(card);
                } else {
                    remaining_cards.push(card);
                }
            }
            guard.workspace.cards = remaining_cards;
            for rc in &removed_cards {
                guard.plugin_search_items.remove(&rc.id);
            }
            if guard.workspace.active_space_id == space_id {
                guard.workspace.active_space_id = guard
                    .workspace
                    .spaces
                    .first()
                    .map(|s| s.id.clone())
                    .unwrap_or_default();
            }
            let s = guard.settings.clone();
            let w = guard.workspace.clone();
            guard.storage.save_workspace(&s, &w)?;
            Some((space, idx, removed_cards))
        } else {
            None
        }
    };
    if removed.is_some() {
        manager::emit_state(&app);
    }
    Ok(removed)
}

#[tauri::command]
pub fn restore_space(
    app: AppHandle,
    space: SpaceTab,
    index: Option<usize>,
    cards: Vec<CardInstance>,
) -> Result<(), String> {
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        if !guard.workspace.spaces.iter().any(|s| s.id == space.id) {
            let insert_idx = index
                .unwrap_or(guard.workspace.spaces.len())
                .min(guard.workspace.spaces.len());
            guard.workspace.spaces.insert(insert_idx, space.clone());
        }
        for c in cards {
            if !guard.workspace.cards.iter().any(|existing| existing.id == c.id) {
                guard.workspace.cards.push(c);
            }
        }
        guard.workspace.active_space_id = space.id;
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        guard.storage.save_workspace(&s, &w)?;
    }
    manager::emit_state(&app);
    Ok(())
}

// ============================================================================
// Phase 4: 统一外部插件引擎与权限校验 SDK 接口
// ============================================================================

#[tauri::command]
pub fn list_installed_plugins(app: AppHandle) -> Vec<InstalledPluginInfo> {
    let state = app.state::<ManagedAppState>();
    let guard = state.0.lock().expect("app state lock poisoned");
    plugins::list_installed_plugins(&guard.storage.plugins_dir(), &guard.settings.disabled_plugins)
}

#[tauri::command]
pub fn load_plugin_bundle(app: AppHandle, plugin_id: String) -> Result<PluginBundle, String> {
    let (plugins_dir, disabled) = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        (
            guard.storage.plugins_dir(),
            guard.settings.disabled_plugins.clone(),
        )
    };
    plugins::load_plugin_bundle(&plugins_dir, &disabled, &plugin_id)
}

#[tauri::command]
pub fn set_plugin_enabled(
    app: AppHandle,
    plugin_id: String,
    enabled: bool,
) -> Result<(), String> {
    plugins::validate_plugin_id(&plugin_id)?;
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        if enabled {
            guard
                .settings
                .disabled_plugins
                .retain(|id| id != &plugin_id);
        } else {
            if !guard
                .settings
                .disabled_plugins
                .iter()
                .any(|id| id == &plugin_id)
            {
                guard.settings.disabled_plugins.push(plugin_id.clone());
            }
            let disabled_cards: HashSet<String> = guard
                .workspace
                .cards
                .iter()
                .filter(|c| c.plugin_id == plugin_id)
                .map(|c| c.id.clone())
                .collect();
            guard
                .plugin_search_items
                .retain(|cid, _| !disabled_cards.contains(cid));
        }
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        guard.storage.save_settings(&s, &w)?;
    }
    manager::emit_state(&app);
    let _ = app.emit("plugins:changed", ());
    Ok(())
}

#[tauri::command]
pub fn import_plugin_dialog(app: AppHandle) -> Result<Option<InstalledPluginInfo>, String> {
    let picked = app.dialog().file().blocking_pick_folder();
    let Some(folder) = picked else {
        return Ok(None);
    };
    let src_path = folder
        .into_path()
        .map_err(|e| format!("无法解析目录路径: {e}"))?;

    let (plugins_dir, disabled) = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        (
            guard.storage.plugins_dir(),
            guard.settings.disabled_plugins.clone(),
        )
    };
    let info = plugins::import_plugin_from_dir(&plugins_dir, &src_path, &disabled)?;
    let _ = app.emit("plugins:changed", ());
    Ok(Some(info))
}

#[tauri::command]
pub fn inspect_plugin_dialog(app: AppHandle) -> Result<Option<PluginImportPreview>, String> {
    let picked = app.dialog().file().blocking_pick_folder();
    let Some(folder) = picked else {
        return Ok(None);
    };
    let src_path = folder
        .into_path()
        .map_err(|e| format!("无法解析目录路径: {e}"))?;
    let plugins_dir = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        guard.storage.plugins_dir()
    };
    let preview = plugins::inspect_plugin_dir(&plugins_dir, &src_path)?;
    Ok(Some(preview))
}

#[tauri::command]
pub fn confirm_import_plugin(
    app: AppHandle,
    source_dir: String,
    cleanup_dir: Option<String>,
) -> Result<InstalledPluginInfo, String> {
    let (plugins_dir, disabled) = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        (
            guard.storage.plugins_dir(),
            guard.settings.disabled_plugins.clone(),
        )
    };
    let res = plugins::import_plugin_from_dir(&plugins_dir, Path::new(&source_dir), &disabled);
    plugins::cleanup_plugin_staging_dir(cleanup_dir.as_deref());
    let info = res?;
    let _ = app.emit("plugins:changed", ());
    Ok(info)
}

#[tauri::command]
pub async fn inspect_plugin_zip_dialog(app: AppHandle) -> Result<Option<PluginImportPreview>, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    app.dialog()
        .file()
        .add_filter("SidePocket 扩展压缩包", &["zip"])
        .pick_file(move |file_path| {
            let _ = tx.send(file_path);
        });
    let picked = rx.recv().map_err(|e| e.to_string())?;
    let Some(file) = picked else {
        return Ok(None);
    };
    let zip_path = file
        .into_path()
        .map_err(|e| format!("无法解析压缩包路径: {e}"))?;
    let plugins_dir = current_plugins_dir(&app);
    let preview = tauri::async_runtime::spawn_blocking(move || {
        plugins::inspect_plugin_zip(&plugins_dir, &zip_path)
    })
    .await
    .map_err(|e| format!("解析压缩包任务失败: {e}"))??;
    Ok(Some(preview))
}

#[tauri::command]
pub fn cancel_import_plugin_staging(cleanup_dir: Option<String>) {
    plugins::cleanup_plugin_staging_dir(cleanup_dir.as_deref());
}

#[tauri::command]
pub async fn export_plugin_zip_dialog(
    app: AppHandle,
    plugin_id: String,
) -> Result<Option<String>, String> {
    let plugins_dir = current_plugins_dir(&app);
    let manifest = plugins::read_installed_manifest(&plugins_dir, &plugin_id)?;
    let default_name = format!("{}-v{}.zip", manifest.id, manifest.version);
    let (tx, rx) = std::sync::mpsc::channel();
    app.dialog()
        .file()
        .set_file_name(&default_name)
        .add_filter("SidePocket 扩展压缩包", &["zip"])
        .save_file(move |file_path| {
            let _ = tx.send(file_path);
        });
    let picked = rx.recv().map_err(|e| e.to_string())?;
    let Some(file) = picked else {
        return Ok(None);
    };
    let dest_path = file
        .into_path()
        .map_err(|e| format!("无效导出路径: {e}"))?;
    let dest_str = dest_path.to_string_lossy().into_owned();
    tauri::async_runtime::spawn_blocking(move || {
        plugins::export_plugin_to_zip(&plugins_dir, &plugin_id, &dest_path)
    })
    .await
    .map_err(|e| format!("导出压缩包任务失败: {e}"))??;
    Ok(Some(dest_str))
}

fn current_plugins_dir(app: &AppHandle) -> PathBuf {
    let state = app.state::<ManagedAppState>();
    let guard = state.0.lock().expect("app state lock poisoned");
    guard.storage.plugins_dir()
}

#[tauri::command]
pub async fn plugin_net_dns_query(
    app: AppHandle,
    plugin_id: String,
    name: String,
    record_type: String,
) -> Result<Vec<DnsRecordResult>, String> {
    let plugins_dir = current_plugins_dir(&app);
    tauri::async_runtime::spawn_blocking(move || {
        plugins::plugin_net_dns_query(&plugins_dir, &plugin_id, &name, &record_type)
    })
    .await
    .map_err(|e| format!("DNS 任务失败: {e}"))?
}

#[tauri::command]
pub async fn plugin_net_tcp_connect(
    app: AppHandle,
    plugin_id: String,
    host: String,
    port: u16,
    timeout_ms: Option<u64>,
) -> Result<TcpConnectResult, String> {
    let plugins_dir = current_plugins_dir(&app);
    tauri::async_runtime::spawn_blocking(move || {
        plugins::plugin_net_tcp_connect(&plugins_dir, &plugin_id, &host, port, timeout_ms)
    })
    .await
    .map_err(|e| format!("TCP 连接任务失败: {e}"))?
}

#[tauri::command]
pub async fn plugin_net_tcp_write(
    app: AppHandle,
    plugin_id: String,
    conn_id: u64,
    data_base64: String,
) -> Result<(), String> {
    let plugins_dir = current_plugins_dir(&app);
    tauri::async_runtime::spawn_blocking(move || {
        plugins::plugin_net_tcp_write(&plugins_dir, &plugin_id, conn_id, &data_base64)
    })
    .await
    .map_err(|e| format!("TCP 写入任务失败: {e}"))?
}

#[tauri::command]
pub async fn plugin_net_tcp_read(
    app: AppHandle,
    plugin_id: String,
    conn_id: u64,
    max_bytes: Option<usize>,
    timeout_ms: Option<u64>,
) -> Result<TcpReadResult, String> {
    let plugins_dir = current_plugins_dir(&app);
    tauri::async_runtime::spawn_blocking(move || {
        plugins::plugin_net_tcp_read(&plugins_dir, &plugin_id, conn_id, max_bytes, timeout_ms)
    })
    .await
    .map_err(|e| format!("TCP 读取任务失败: {e}"))?
}

#[tauri::command]
pub async fn plugin_net_tcp_close(
    app: AppHandle,
    plugin_id: String,
    conn_id: u64,
) -> Result<(), String> {
    let plugins_dir = current_plugins_dir(&app);
    tauri::async_runtime::spawn_blocking(move || {
        plugins::plugin_net_tcp_close(&plugins_dir, &plugin_id, conn_id)
    })
    .await
    .map_err(|e| format!("TCP 关闭任务失败: {e}"))?
}

#[tauri::command]
pub async fn plugin_net_udp_exchange(
    app: AppHandle,
    plugin_id: String,
    host: String,
    port: u16,
    data_base64: String,
    timeout_ms: Option<u64>,
    max_bytes: Option<usize>,
) -> Result<UdpExchangeResult, String> {
    let plugins_dir = current_plugins_dir(&app);
    tauri::async_runtime::spawn_blocking(move || {
        plugins::plugin_net_udp_exchange(
            &plugins_dir,
            &plugin_id,
            &host,
            port,
            &data_base64,
            timeout_ms,
            max_bytes,
        )
    })
    .await
    .map_err(|e| format!("UDP 任务失败: {e}"))?
}

#[tauri::command]
pub async fn plugin_net_http_request(
    app: AppHandle,
    plugin_id: String,
    options: HttpRequestOptions,
) -> Result<HttpResponseResult, String> {
    let plugins_dir = current_plugins_dir(&app);
    tauri::async_runtime::spawn_blocking(move || {
        plugins::plugin_net_http_request(&plugins_dir, &plugin_id, options)
    })
    .await
    .map_err(|e| format!("HTTP 请求任务失败: {e}"))?
}

#[tauri::command]
pub async fn plugin_shell_exec(
    app: AppHandle,
    plugin_id: String,
    program: String,
    args: Vec<String>,
    cwd: Option<String>,
    env: Option<HashMap<String, String>>,
    timeout_ms: Option<u64>,
) -> Result<ShellExecResult, String> {
    let plugins_dir = current_plugins_dir(&app);
    tauri::async_runtime::spawn_blocking(move || {
        plugins::plugin_shell_exec(&plugins_dir, &plugin_id, &program, args, cwd, env, timeout_ms)
    })
    .await
    .map_err(|e| format!("命令执行任务失败: {e}"))?
}

#[tauri::command]
pub async fn plugin_shell_open(
    app: AppHandle,
    plugin_id: String,
    target: String,
) -> Result<(), String> {
    let plugins_dir = current_plugins_dir(&app);
    tauri::async_runtime::spawn_blocking(move || {
        plugins::plugin_shell_open(&plugins_dir, &plugin_id, &target)
    })
    .await
    .map_err(|e| format!("打开目标任务失败: {e}"))?
}

#[tauri::command]
pub async fn plugin_fs_read_text(
    app: AppHandle,
    plugin_id: String,
    path: String,
) -> Result<String, String> {
    let plugins_dir = current_plugins_dir(&app);
    tauri::async_runtime::spawn_blocking(move || {
        plugins::plugin_fs_read_text(&plugins_dir, &plugin_id, &path)
    })
    .await
    .map_err(|e| format!("读取文件任务失败: {e}"))?
}

#[tauri::command]
pub async fn plugin_fs_write_text(
    app: AppHandle,
    plugin_id: String,
    path: String,
    content: String,
) -> Result<(), String> {
    let plugins_dir = current_plugins_dir(&app);
    tauri::async_runtime::spawn_blocking(move || {
        plugins::plugin_fs_write_text(&plugins_dir, &plugin_id, &path, &content)
    })
    .await
    .map_err(|e| format!("写入文件任务失败: {e}"))?
}

#[tauri::command]
pub async fn plugin_fs_read_dir(
    app: AppHandle,
    plugin_id: String,
    path: String,
) -> Result<Vec<PluginFsEntry>, String> {
    let plugins_dir = current_plugins_dir(&app);
    tauri::async_runtime::spawn_blocking(move || {
        plugins::plugin_fs_read_dir(&plugins_dir, &plugin_id, &path)
    })
    .await
    .map_err(|e| format!("读取目录任务失败: {e}"))?
}

#[tauri::command]
pub async fn plugin_fs_exists(
    app: AppHandle,
    plugin_id: String,
    path: String,
) -> Result<bool, String> {
    let plugins_dir = current_plugins_dir(&app);
    tauri::async_runtime::spawn_blocking(move || {
        plugins::plugin_fs_exists(&plugins_dir, &plugin_id, &path)
    })
    .await
    .map_err(|e| format!("检查路径任务失败: {e}"))?
}

#[tauri::command]
pub fn uninstall_plugin(app: AppHandle, plugin_id: String) -> Result<(), String> {
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        plugins::uninstall_plugin(&guard.storage.plugins_dir(), &plugin_id)?;
        guard
            .settings
            .disabled_plugins
            .retain(|id| id != &plugin_id);
        let removed_cards: HashSet<String> = guard
            .workspace
            .cards
            .iter()
            .filter(|c| c.plugin_id == plugin_id)
            .map(|c| c.id.clone())
            .collect();
        guard
            .plugin_search_items
            .retain(|cid, _| !removed_cards.contains(cid));
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        guard.storage.save_settings(&s, &w)?;
    }
    manager::emit_state(&app);
    let _ = app.emit("plugins:changed", ());
    Ok(())
}

#[tauri::command]
pub fn open_plugins_dir(app: AppHandle) -> Result<(), String> {
    let dir = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        guard.storage.plugins_dir()
    };
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    ops::open_path(&dir, false)
}

#[tauri::command]
pub fn plugin_storage_get(
    app: AppHandle,
    plugin_id: String,
    key: String,
) -> Result<Option<serde_json::Value>, String> {
    let state = app.state::<ManagedAppState>();
    let guard = state.0.lock().expect("app state lock poisoned");
    plugins::plugin_storage_get(&guard.storage, &plugin_id, &key)
}

#[tauri::command]
pub fn plugin_storage_set(
    app: AppHandle,
    plugin_id: String,
    key: String,
    value: serde_json::Value,
) -> Result<(), String> {
    let state = app.state::<ManagedAppState>();
    let guard = state.0.lock().expect("app state lock poisoned");
    plugins::plugin_storage_set(&guard.storage, &plugin_id, &key, value)
}

#[tauri::command]
pub fn plugin_storage_delete(
    app: AppHandle,
    plugin_id: String,
    key: String,
) -> Result<(), String> {
    let state = app.state::<ManagedAppState>();
    let guard = state.0.lock().expect("app state lock poisoned");
    plugins::plugin_storage_delete(&guard.storage, &plugin_id, &key)
}

#[tauri::command]
pub fn plugin_vault_write_base64(
    app: AppHandle,
    plugin_id: String,
    file_name: String,
    base64_data: String,
) -> Result<String, String> {
    let (plugins_dir, vault_path) = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        (
            guard.storage.plugins_dir(),
            guard.settings.vault_path.clone(),
        )
    };
    plugins::plugin_vault_write_base64(&plugins_dir, &vault_path, &plugin_id, &file_name, &base64_data)
}

#[tauri::command]
pub fn plugin_vault_read_base64(
    app: AppHandle,
    plugin_id: String,
    file_name: String,
) -> Result<String, String> {
    let (plugins_dir, vault_path) = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        (
            guard.storage.plugins_dir(),
            guard.settings.vault_path.clone(),
        )
    };
    plugins::plugin_vault_read_base64(&plugins_dir, &vault_path, &plugin_id, &file_name)
}

#[tauri::command]
pub fn plugin_vault_delete(
    app: AppHandle,
    plugin_id: String,
    file_name: String,
) -> Result<(), String> {
    let (plugins_dir, vault_path) = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        (
            guard.storage.plugins_dir(),
            guard.settings.vault_path.clone(),
        )
    };
    plugins::plugin_vault_delete(&plugins_dir, &vault_path, &plugin_id, &file_name)
}

// ---------- 检查更新、通道切换与外部链接 ----------

#[tauri::command]
pub fn set_update_channel(app: AppHandle, channel: UpdateChannel) -> Result<(), String> {
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.settings.update_channel = channel;
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        guard.storage.save_settings(&s, &w)?;
    }
    manager::emit_state(&app);
    Ok(())
}

#[tauri::command]
pub fn set_update_cdn_url(app: AppHandle, url: String) -> Result<(), String> {
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.settings.update_cdn_url = url.trim().to_string();
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        guard.storage.save_settings(&s, &w)?;
    }
    manager::emit_state(&app);
    Ok(())
}

#[tauri::command]
pub async fn check_for_updates(
    app: AppHandle,
    custom_cdn_url: Option<String>,
) -> Result<UpdateCheckResult, String> {
    let (channel, saved_cdn) = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        (guard.settings.update_channel, guard.settings.update_cdn_url.clone())
    };
    let cdn = custom_cdn_url.unwrap_or(saved_cdn);
    tauri::async_runtime::spawn_blocking(move || updater::check_for_updates(channel, &cdn))
        .await
        .map_err(|e| format!("检查更新任务异常: {e}"))?
}

#[tauri::command]
pub async fn download_and_install_update(
    app: AppHandle,
    installer_url: String,
    mirrors: Vec<String>,
    file_name: String,
    expected_sha256: String,
    expected_size: u64,
) -> Result<(), String> {
    let app_clone = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        updater::download_and_install_update(
            &app_clone,
            installer_url,
            mirrors,
            file_name,
            expected_sha256,
            expected_size,
        )
    })
    .await
    .map_err(|e| format!("更新安装任务异常: {e}"))?
}

#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") && !trimmed.starts_with("http://") {
        return Err("仅支持打开 http/https 链接".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", trimmed])
            .creation_flags(0x0800_0000)
            .spawn()
            .map_err(|e| format!("无法打开浏览器: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
pub fn get_uninstall_info(app: AppHandle) -> UninstallInfo {
    uninstall::get_uninstall_info(&app)
}

#[tauri::command]
pub async fn run_uninstall(app: AppHandle, req: UninstallRequest) -> Result<UninstallResult, String> {
    let app_clone = app.clone();
    tauri::async_runtime::spawn_blocking(move || uninstall::run_uninstall(&app_clone, req))
        .await
        .map_err(|e| format!("卸载任务异常: {e}"))?
}

#[tauri::command]
pub fn finish_uninstall_and_exit(app: AppHandle, pending_cache_dirs: Option<Vec<String>>) {
    uninstall::finish_uninstall_and_exit(&app, pending_cache_dirs);
}

#[tauri::command]
pub fn open_path_in_explorer(path: String) -> Result<(), String> {
    uninstall::open_path_in_explorer(&path)
}

#[tauri::command]
pub async fn start_external_file_drag(
    app: AppHandle,
    paths: Vec<String>,
) -> Result<String, String> {
    let Some(drawer_win) = app.get_webview_window("drawer") else {
        return Err("抽屉窗口未初始化".to_string());
    };

    manager::set_drawer_interaction_locked(&app, true);
    let (tx, rx) = std::sync::mpsc::channel::<Result<String, String>>();
    let win_for_ui = drawer_win.clone();
    if let Err(err) = app.run_on_main_thread(move || {
        let res = win32::start_external_file_drag(&win_for_ui, &paths);
        let _ = tx.send(res);
    }) {
        manager::set_drawer_interaction_locked(&app, false);
        return Err(format!("调度原生拖放线程失败: {err}"));
    }

    let result = tauri::async_runtime::spawn_blocking(move || {
        rx.recv().map_err(|e| format!("等待原生拖放完成失败: {e}"))?
    })
    .await
    .map_err(|e| format!("原生拖放任务异常: {e}"))?;

    manager::set_drawer_interaction_locked(&app, false);
    let _ = app.emit("space:dir-changed", ());
    result
}

#[tauri::command]
pub async fn start_external_text_drag(
    app: AppHandle,
    text: String,
    html: Option<String>,
) -> Result<String, String> {
    let Some(drawer_win) = app.get_webview_window("drawer") else {
        return Err("抽屉窗口未初始化".to_string());
    };

    manager::set_drawer_interaction_locked(&app, true);
    let (tx, rx) = std::sync::mpsc::channel::<Result<String, String>>();
    let win_for_ui = drawer_win.clone();
    if let Err(err) = app.run_on_main_thread(move || {
        let res = win32::start_external_text_drag(&win_for_ui, &text, html.as_deref());
        let _ = tx.send(res);
    }) {
        manager::set_drawer_interaction_locked(&app, false);
        return Err(format!("调度原生文本拖放线程失败: {err}"));
    }

    let result = tauri::async_runtime::spawn_blocking(move || {
        rx.recv().map_err(|e| format!("等待原生文本拖放完成失败: {e}"))?
    })
    .await
    .map_err(|e| format!("原生文本拖放任务异常: {e}"))?;

    manager::set_drawer_interaction_locked(&app, false);
    result
}

#[tauri::command]
pub fn list_missing_builtin_plugins(app: AppHandle) -> Vec<BuiltinPluginBrief> {
    let state = app.state::<ManagedAppState>();
    let guard = state.0.lock().expect("app state lock poisoned");
    plugins::list_missing_builtin_plugins(&guard.storage.plugins_dir())
}

#[tauri::command]
pub fn restore_builtin_plugins(
    app: AppHandle,
    plugin_id: Option<String>,
) -> Result<Vec<String>, String> {
    let restored = {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        let plugins_dir = guard.storage.plugins_dir();
        let list = plugins::restore_builtin_plugins(&plugins_dir, plugin_id.as_deref())?;
        for id in &list {
            guard.settings.disabled_plugins.retain(|d| d != id);
            if !guard.settings.seeded_builtin_plugins.iter().any(|s| s == id) {
                guard.settings.seeded_builtin_plugins.push(id.clone());
            }
        }
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        guard.storage.save_settings(&s, &w)?;
        list
    };
    manager::emit_state(&app);
    let _ = app.emit("plugins:changed", ());
    Ok(restored)
}

#[tauri::command]
pub fn copy_text_to_clipboard(text: String, html: Option<String>) -> Result<(), String> {
    win32::copy_text_to_clipboard(&text, html.as_deref())
}

#[tauri::command]
pub fn copy_files_to_clipboard(paths: Vec<String>) -> Result<(), String> {
    win32::copy_files_to_clipboard(&paths)
}

#[tauri::command]
pub fn copy_image_to_clipboard(png_base64: String, file_path: Option<String>) -> Result<(), String> {
    let bytes = BASE64
        .decode(png_base64.trim())
        .map_err(|e| format!("解析 PNG Base64 失败: {e}"))?;
    win32::copy_image_to_clipboard(&bytes, file_path.as_deref())
}

#[tauri::command]
pub fn read_clipboard_payload() -> Result<win32::ClipboardPayload, String> {
    win32::read_clipboard_payload()
}

#[tauri::command]
pub fn plugin_vault_import_file(
    app: AppHandle,
    plugin_id: String,
    source_path: String,
) -> Result<PluginVaultFileInfo, String> {
    let (plugins_dir, vault_path) = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        (
            guard.storage.plugins_dir(),
            guard.settings.vault_path.clone(),
        )
    };
    plugins::plugin_vault_import_file(&plugins_dir, &vault_path, &plugin_id, &source_path)
}

#[tauri::command]
pub async fn plugin_vault_fetch_image_url(
    app: AppHandle,
    plugin_id: String,
    url: String,
    referer: Option<String>,
) -> Result<PluginVaultFileInfo, String> {
    let (plugins_dir, vault_path) = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        (
            guard.storage.plugins_dir(),
            guard.settings.vault_path.clone(),
        )
    };
    tauri::async_runtime::spawn_blocking(move || {
        plugins::plugin_vault_fetch_image_url(
            &plugins_dir,
            &vault_path,
            &plugin_id,
            &url,
            referer.as_deref(),
        )
    })
    .await
    .map_err(|e| format!("后台抓取网页图片任务异常: {e}"))?
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardImportResult {
    pub kind: String,
    pub files: Vec<PluginVaultFileInfo>,
    pub text: Option<String>,
    pub html: Option<String>,
}

fn decode_header_path(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
            let val = u8::from_str_radix(hex, 16).ok()?;
            out.push(val);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let s = String::from_utf8(out).ok()?;
    let trimmed = s.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[tauri::command]
pub async fn plugin_vault_import_clipboard(
    app: AppHandle,
    plugin_id: String,
) -> Result<ClipboardImportResult, String> {
    let (plugins_dir, vault_path) = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        (
            guard.storage.plugins_dir(),
            guard.settings.vault_path.clone(),
        )
    };
    tauri::async_runtime::spawn_blocking(move || {
        let raw = win32::read_clipboard_binary()?;
        match raw.kind.as_str() {
            "files" => {
                let mut files = Vec::with_capacity(raw.paths.len());
                for p in raw.paths {
                    files.push(plugins::plugin_vault_import_file(
                        &plugins_dir,
                        &vault_path,
                        &plugin_id,
                        &p,
                    )?);
                }
                Ok(ClipboardImportResult {
                    kind: "files".to_string(),
                    files,
                    text: None,
                    html: None,
                })
            }
            "image" => {
                let bytes = raw
                    .image_png_bytes
                    .ok_or_else(|| "剪贴板中未读取到图片数据".to_string())?;
                let ts = now_ms();
                let info = plugins::plugin_vault_write_bytes(
                    &plugins_dir,
                    &vault_path,
                    &plugin_id,
                    &format!("img-{ts}.png"),
                    &bytes,
                )?;
                Ok(ClipboardImportResult {
                    kind: "image".to_string(),
                    files: vec![info],
                    text: None,
                    html: None,
                })
            }
            "text" => Ok(ClipboardImportResult {
                kind: "text".to_string(),
                files: Vec::new(),
                text: raw.text,
                html: raw.html,
            }),
            _ => Ok(ClipboardImportResult {
                kind: "empty".to_string(),
                files: Vec::new(),
                text: None,
                html: None,
            }),
        }
    })
    .await
    .map_err(|e| format!("读取剪贴板任务异常: {e}"))?
}

#[tauri::command]
pub fn copy_image_file_to_clipboard(path: String) -> Result<(), String> {
    let trimmed = path.trim();
    let p = Path::new(trimmed);
    if !p.is_file() {
        return Err(format!("图片文件不存在: {path}"));
    }
    let bytes = std::fs::read(p).map_err(|e| format!("读取图片文件失败: {e}"))?;
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        win32::copy_image_to_clipboard(&bytes, Some(trimmed))
    } else {
        win32::copy_files_to_clipboard(&[trimmed.to_string()])
    }
}

#[tauri::command]
pub fn copy_image_bytes_to_clipboard(request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let bytes = match request.body() {
        tauri::ipc::InvokeBody::Raw(data) => data.as_slice(),
        _ => return Err("仅支持原始二进制 PNG 图片数据".to_string()),
    };
    let file_path = request
        .headers()
        .get("x-file-path")
        .and_then(|v| v.to_str().ok())
        .and_then(decode_header_path);
    win32::copy_image_to_clipboard(bytes, file_path.as_deref())
}

#[tauri::command]
pub fn plugin_vault_resolve_path(
    app: AppHandle,
    plugin_id: String,
    file_name: String,
) -> Result<String, String> {
    let (plugins_dir, vault_path) = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        (
            guard.storage.plugins_dir(),
            guard.settings.vault_path.clone(),
        )
    };
    plugins::plugin_vault_resolve_path(&plugins_dir, &vault_path, &plugin_id, &file_name)
}

// =============================================================================
// 通用扩展搜索（Shift+Space）与系统级通知接口
// =============================================================================

static NOTIFY_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginSearchExecuteEvent {
    pub card_id: String,
    pub item_id: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginNotifyActionEvent {
    pub id: String,
    pub plugin_id: String,
    pub card_id: Option<String>,
    pub action_id: String,
}

#[tauri::command]
pub fn plugin_search_set_items(
    app: AppHandle,
    card_id: String,
    plugin_id: String,
    items: Vec<PluginSearchItem>,
) -> Result<(), String> {
    let state = app.state::<ManagedAppState>();
    let mut guard = state.0.lock().expect("app state lock poisoned");
    let card_title = guard
        .workspace
        .cards
        .iter()
        .find(|c| c.id == card_id)
        .map(|c| c.title.clone())
        .unwrap_or_default();

    if items.is_empty() {
        guard.plugin_search_items.remove(&card_id);
    } else {
        let stored: Vec<StoredPluginSearchItem> = items
            .into_iter()
            .take(200)
            .filter(|i| !i.id.trim().is_empty() && !i.title.trim().is_empty())
            .map(|i| StoredPluginSearchItem {
                card_id: card_id.clone(),
                plugin_id: plugin_id.clone(),
                card_title: card_title.clone(),
                id: i.id,
                title: i.title,
                subtitle: i.subtitle,
                tag: i.tag,
                keywords: i.keywords,
                icon: i.icon,
                icon_url: i.icon_url,
            })
            .collect();
        if stored.is_empty() {
            guard.plugin_search_items.remove(&card_id);
        } else {
            guard.plugin_search_items.insert(card_id, stored);
        }
    }
    Ok(())
}

#[tauri::command]
pub fn list_plugin_search_items(app: AppHandle) -> Vec<StoredPluginSearchItem> {
    let state = app.state::<ManagedAppState>();
    let guard = state.0.lock().expect("app state lock poisoned");
    let active_cards: HashMap<&str, (&str, &str)> = guard
        .workspace
        .cards
        .iter()
        .filter(|c| !guard.settings.disabled_plugins.iter().any(|d| d == &c.plugin_id))
        .map(|c| (c.id.as_str(), (c.plugin_id.as_str(), c.title.as_str())))
        .collect();

    let mut out = Vec::new();
    for c in &guard.workspace.cards {
        if !active_cards.contains_key(c.id.as_str()) {
            continue;
        }
        if let Some(items) = guard.plugin_search_items.get(&c.id) {
            for item in items {
                let mut entry = item.clone();
                entry.card_title = c.title.clone();
                out.push(entry);
            }
        }
    }
    out
}

#[tauri::command]
pub fn execute_plugin_search_item(
    app: AppHandle,
    card_id: String,
    item_id: String,
) -> Result<(), String> {
    let _ = app.emit(
        "plugin:search-execute",
        PluginSearchExecuteEvent { card_id, item_id },
    );
    Ok(())
}

#[tauri::command]
pub fn set_notification_mode(app: AppHandle, mode: NotificationMode) -> Result<(), String> {
    manager::set_notification_mode(&app, mode)
}

#[tauri::command]
pub fn set_notification_monitor(app: AppHandle, monitor: Option<String>) -> Result<(), String> {
    manager::set_notification_monitor(&app, monitor)
}

#[tauri::command]
pub fn set_notification_position(
    app: AppHandle,
    position: NotificationPosition,
) -> Result<(), String> {
    manager::set_notification_position(&app, position)
}

#[tauri::command]
pub async fn send_test_notification(app: AppHandle) -> Result<(), String> {
    let seq = NOTIFY_SEQ.fetch_add(1, Ordering::SeqCst);
    let notif = DispatchedNotification {
        id: format!("sp-test-{seq}"),
        plugin_id: "core.system".to_string(),
        card_id: None,
        title: "SidePocket 系统级提示测试".to_string(),
        subtitle: "系统通知引擎".to_string(),
        body: "这是一条支持任意富内容、进度条与交互按钮的桌面级悬浮提示，不会打断当前全屏应用或游戏焦点。".to_string(),
        tone: "info".to_string(),
        icon_url: None,
        image_url: None,
        badges: vec![
            NotificationBadge {
                label: "自绘浮窗".to_string(),
                color: Some("#4f46e5".to_string()),
            },
            NotificationBadge {
                label: "不抢焦点".to_string(),
                color: Some("#059669".to_string()),
            },
        ],
        fields: vec![
            NotificationField {
                label: "渲染模式".to_string(),
                value: "亚克力毛玻璃".to_string(),
            },
            NotificationField {
                label: "扩展接入".to_string(),
                value: "sdk.notify".to_string(),
            },
        ],
        progress: Some(72.0),
        rich_html: None,
        actions: vec![NotificationAction {
            id: "ack".to_string(),
            label: "知道了".to_string(),
            primary: true,
            danger: false,
        }],
        duration_ms: 6000,
        sound: "chime".to_string(),
        created_at_ms: now_ms(),
    };
    manager::dispatch_notification(&app, notif);
    Ok(())
}

#[tauri::command]
pub fn list_active_notifications(app: AppHandle) -> Vec<DispatchedNotification> {
    let state = app.state::<ManagedAppState>();
    let guard = state.0.lock().expect("app state lock poisoned");
    guard.active_notifications.clone()
}

#[tauri::command]
pub async fn set_notify_window_height(app: AppHandle, logical_height: f64) {
    manager::set_notify_window_height(&app, logical_height);
}

#[tauri::command]
pub fn notify_item_closed(app: AppHandle, id: String) {
    let state = app.state::<ManagedAppState>();
    let mut guard = state.0.lock().expect("app state lock poisoned");
    guard.active_notifications.retain(|n| n.id != id);
}

#[tauri::command]
pub fn notify_action_clicked(
    app: AppHandle,
    id: String,
    plugin_id: String,
    card_id: Option<String>,
    action_id: String,
) {
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.active_notifications.retain(|n| n.id != id);
    }
    let _ = app.emit(
        "plugin:notify-action",
        PluginNotifyActionEvent {
            id,
            plugin_id,
            card_id,
            action_id,
        },
    );
}

#[tauri::command]
pub async fn plugin_notify_send(
    app: AppHandle,
    plugin_id: String,
    card_id: Option<String>,
    payload: PluginNotificationPayload,
) -> Result<String, String> {
    let plugins_dir = current_plugins_dir(&app);
    let manifest = plugins::ensure_plugin_permission(&plugins_dir, &plugin_id, "notify")?;
    let seq = NOTIFY_SEQ.fetch_add(1, Ordering::SeqCst);
    let id = payload
        .id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("{plugin_id}::{s}"))
        .unwrap_or_else(|| format!("{plugin_id}::n-{seq}"));

    let tone = match payload.tone.as_deref().unwrap_or("info") {
        "success" | "warning" | "danger" | "info" => payload.tone.unwrap_or_else(|| "info".into()),
        _ => "info".to_string(),
    };
    let sound = match payload.sound.as_deref().unwrap_or("none") {
        "default" | "chime" | "alert" | "none" => payload.sound.unwrap_or_else(|| "none".into()),
        _ => "none".to_string(),
    };

    let notif = DispatchedNotification {
        id: id.clone(),
        plugin_id,
        card_id,
        title: payload.title,
        subtitle: payload.subtitle.unwrap_or(manifest.name),
        body: payload.body.unwrap_or_default(),
        tone,
        icon_url: payload.icon_url,
        image_url: payload.image_url,
        badges: payload.badges,
        fields: payload.fields,
        progress: payload.progress.map(|v| v.clamp(0.0, 100.0)),
        rich_html: payload.rich_html,
        actions: payload.actions,
        duration_ms: payload.duration_ms.unwrap_or(5000),
        sound,
        created_at_ms: now_ms(),
    };
    manager::dispatch_notification(&app, notif);
    Ok(id)
}

#[tauri::command]
pub fn plugin_notify_dismiss(
    app: AppHandle,
    plugin_id: String,
    id: String,
) -> Result<(), String> {
    let plugins_dir = current_plugins_dir(&app);
    plugins::ensure_plugin_permission(&plugins_dir, &plugin_id, "notify")?;
    let full_id = if id.starts_with(&format!("{plugin_id}::")) {
        id
    } else {
        format!("{plugin_id}::{id}")
    };
    manager::dismiss_notification(&app, &full_id);
    Ok(())
}

#[tauri::command]
pub async fn open_preview_window(app: AppHandle, payload: PluginPreviewPayload) -> Result<(), String> {
    manager::open_preview_window(&app, payload)
}

#[tauri::command]
pub fn get_preview_payload(app: AppHandle) -> Option<PluginPreviewPayload> {
    let state = app.state::<ManagedAppState>();
    let guard = state.0.lock().expect("app state lock poisoned");
    guard.current_preview.clone()
}

#[tauri::command]
pub async fn close_preview_window(app: AppHandle) {
    manager::close_preview_window(&app);
}

#[tauri::command]
pub async fn set_preview_fullscreen(app: AppHandle, fullscreen: bool) -> Result<bool, String> {
    manager::set_preview_fullscreen(&app, fullscreen)
}
