use serde::Serialize;
use std::collections::HashMap;
use std::sync::Mutex;

use crate::plugins::{DispatchedNotification, PluginPreviewPayload, StoredPluginSearchItem};
use crate::storage::engine::StorageEngine;
use crate::storage::models::{
    DockSide, EffectiveTheme, FileOpenMode, MonitorDescriptor, NotificationMode,
    NotificationPosition, RecoveryReport, SettingsData, ThemeMode, UpdateChannel, VisibilityPolicy,
    WorkspaceData,
};
use crate::windows::win32;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStateSnapshot {
    pub dock_side: DockSide,
    pub dock_monitor: Option<String>,
    pub monitors: Vec<MonitorDescriptor>,
    pub handle_y_ratio: f64,
    pub drawer_width: u32,
    pub drawer_open: bool,
    pub drawer_pinned: bool,
    pub launcher_open: bool,
    pub hover_to_open: bool,
    pub theme_mode: ThemeMode,
    pub effective_theme: EffectiveTheme,
    pub visibility_policy: VisibilityPolicy,
    pub excluded_processes: Vec<String>,
    pub global_shortcut: String,
    pub shortcut_error: Option<String>,
    pub launch_on_startup: bool,
    pub default_copy_on_drop: bool,
    pub file_open_mode: FileOpenMode,
    pub vault_path: String,
    pub data_dir: String,
    pub update_channel: UpdateChannel,
    pub update_cdn_url: String,
    pub app_version: String,
    pub build_channel: String,
    pub git_sha: String,
    pub disabled_plugins: Vec<String>,
    pub handle_suppressed: bool,
    pub notification_mode: NotificationMode,
    pub notification_monitor: Option<String>,
    pub notification_position: NotificationPosition,
    pub workspace: WorkspaceData,
    pub recovery: RecoveryReport,
}

pub struct AppRuntimeState {
    pub settings: SettingsData,
    pub workspace: WorkspaceData,
    pub recovery: RecoveryReport,
    pub system_dark: bool,
    pub drawer_open: bool,
    pub drawer_pinned: bool,
    pub drawer_interaction_locked: bool,
    pub drawer_pointer_entered: bool,
    pub launcher_open: bool,
    pub last_launcher_open_ms: u128,
    pub shortcut_error: Option<String>,
    pub handle_suppressed: bool,
    pub last_drawer_open_ms: u128,
    pub storage: StorageEngine,
    pub plugin_search_items: HashMap<String, Vec<StoredPluginSearchItem>>,
    pub active_notifications: Vec<DispatchedNotification>,
    pub current_preview: Option<PluginPreviewPayload>,
}

impl AppRuntimeState {
    pub fn load_initial() -> Self {
        let mut storage = StorageEngine::default_root();
        let (settings, workspace, recovery) = storage.load_and_verify();
        Self {
            settings,
            workspace,
            recovery,
            system_dark: true,
            drawer_open: false,
            drawer_pinned: false,
            drawer_interaction_locked: false,
            drawer_pointer_entered: false,
            launcher_open: false,
            last_launcher_open_ms: 0,
            shortcut_error: None,
            handle_suppressed: false,
            last_drawer_open_ms: 0,
            storage,
            plugin_search_items: HashMap::new(),
            active_notifications: Vec::new(),
            current_preview: None,
        }
    }

    pub fn effective_theme(&self) -> EffectiveTheme {
        match self.settings.theme_mode {
            ThemeMode::Dark => EffectiveTheme::Dark,
            ThemeMode::Light => EffectiveTheme::Light,
            ThemeMode::System => {
                if self.system_dark {
                    EffectiveTheme::Dark
                } else {
                    EffectiveTheme::Light
                }
            }
        }
    }

    pub fn snapshot(&self) -> AppStateSnapshot {
        let monitors = win32::list_monitors()
            .into_iter()
            .enumerate()
            .map(|(i, m)| m.to_descriptor(i))
            .collect();

        AppStateSnapshot {
            dock_side: self.settings.dock_side,
            dock_monitor: self.settings.dock_monitor.clone(),
            monitors,
            handle_y_ratio: self.settings.handle_y_ratio,
            drawer_width: self.settings.drawer_width,
            drawer_open: self.drawer_open,
            drawer_pinned: self.drawer_pinned,
            launcher_open: self.launcher_open,
            hover_to_open: self.settings.hover_to_open,
            theme_mode: self.settings.theme_mode,
            effective_theme: self.effective_theme(),
            visibility_policy: self.settings.visibility_policy,
            excluded_processes: self.settings.excluded_processes.clone(),
            global_shortcut: self.settings.global_shortcut.clone(),
            shortcut_error: self.shortcut_error.clone(),
            launch_on_startup: self.settings.launch_on_startup,
            default_copy_on_drop: self.settings.default_copy_on_drop,
            file_open_mode: self.settings.file_open_mode,
            vault_path: self.settings.vault_path.clone(),
            data_dir: self.storage.base_dir().to_string_lossy().into_owned(),
            update_channel: self.settings.update_channel,
            update_cdn_url: self.settings.update_cdn_url.clone(),
            app_version: env!("SIDEPOCKET_APP_VERSION").to_string(),
            build_channel: env!("SIDEPOCKET_BUILD_CHANNEL").to_string(),
            git_sha: env!("SIDEPOCKET_GIT_SHA").to_string(),
            disabled_plugins: self.settings.disabled_plugins.clone(),
            handle_suppressed: self.handle_suppressed,
            notification_mode: self.settings.notification_mode,
            notification_monitor: self.settings.notification_monitor.clone(),
            notification_position: self.settings.notification_position,
            workspace: self.workspace.clone(),
            recovery: self.recovery.clone(),
        }
    }
}

pub struct ManagedAppState(pub Mutex<AppRuntimeState>);
