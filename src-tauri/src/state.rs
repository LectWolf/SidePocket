use serde::{Deserialize, Serialize};
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DockSide {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    System,
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EffectiveTheme {
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VisibilityPolicy {
    NonFullscreen,
    DesktopOnly,
    Hidden,
}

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
    pub launch_on_startup: bool,
}

pub struct AppRuntimeState {
    pub dock_side: DockSide,
    pub handle_y_ratio: f64,
    pub drawer_width: u32,
    pub drawer_open: bool,
    pub drawer_pinned: bool,
    pub hover_to_open: bool,
    pub theme_mode: ThemeMode,
    pub system_dark: bool,
    pub visibility_policy: VisibilityPolicy,
    pub launch_on_startup: bool,
    pub last_drawer_open_ms: u128,
}

impl Default for AppRuntimeState {
    fn default() -> Self {
        Self {
            dock_side: DockSide::Right,
            handle_y_ratio: 0.48,
            drawer_width: 352,
            drawer_open: false,
            drawer_pinned: false,
            hover_to_open: false,
            theme_mode: ThemeMode::System,
            system_dark: true,
            visibility_policy: VisibilityPolicy::NonFullscreen,
            launch_on_startup: false,
            last_drawer_open_ms: 0,
        }
    }
}

impl AppRuntimeState {
    pub fn effective_theme(&self) -> EffectiveTheme {
        match self.theme_mode {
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
            dock_side: self.dock_side,
            handle_y_ratio: self.handle_y_ratio,
            drawer_width: self.drawer_width,
            drawer_open: self.drawer_open,
            drawer_pinned: self.drawer_pinned,
            hover_to_open: self.hover_to_open,
            theme_mode: self.theme_mode,
            effective_theme: self.effective_theme(),
            visibility_policy: self.visibility_policy,
            launch_on_startup: self.launch_on_startup,
        }
    }
}

pub struct ManagedAppState(pub Mutex<AppRuntimeState>);
