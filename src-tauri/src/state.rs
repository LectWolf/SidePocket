use serde::Serialize;
use std::sync::Mutex;

use crate::storage::engine::StorageEngine;
use crate::storage::models::{
    DockSide, EffectiveTheme, RecoveryReport, SettingsData, ThemeMode, VisibilityPolicy,
    WorkspaceData,
};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStateSnapshot {
    pub dock_side: DockSide,
    pub handle_y_ratio: f64,
    pub drawer_width: u32,
    pub drawer_open: bool,
    pub drawer_pinned: bool,
    pub hover_to_open: bool,
    pub theme_mode: ThemeMode,
    pub effective_theme: EffectiveTheme,
    pub visibility_policy: VisibilityPolicy,
    pub excluded_processes: Vec<String>,
    pub global_shortcut: String,
    pub launch_on_startup: bool,
    pub vault_path: String,
    pub handle_suppressed: bool,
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
    pub handle_suppressed: bool,
    pub last_drawer_open_ms: u128,
    pub storage: StorageEngine,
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
            handle_suppressed: false,
            last_drawer_open_ms: 0,
            storage,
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
        AppStateSnapshot {
            dock_side: self.settings.dock_side,
            handle_y_ratio: self.settings.handle_y_ratio,
            drawer_width: self.settings.drawer_width,
            drawer_open: self.drawer_open,
            drawer_pinned: self.drawer_pinned,
            hover_to_open: self.settings.hover_to_open,
            theme_mode: self.settings.theme_mode,
            effective_theme: self.effective_theme(),
            visibility_policy: self.settings.visibility_policy,
            excluded_processes: self.settings.excluded_processes.clone(),
            global_shortcut: self.settings.global_shortcut.clone(),
            launch_on_startup: self.settings.launch_on_startup,
            vault_path: self.settings.vault_path.clone(),
            handle_suppressed: self.handle_suppressed,
            workspace: self.workspace.clone(),
            recovery: self.recovery.clone(),
        }
    }
}

pub struct ManagedAppState(pub Mutex<AppRuntimeState>);
