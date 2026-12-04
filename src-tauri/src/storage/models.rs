use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const SCHEMA_VERSION: u32 = 1;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileOpenMode {
    Single,
    Double,
}

impl Default for FileOpenMode {
    fn default() -> Self {
        Self::Double
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateChannel {
    Stable,
    Preview,
}

impl Default for UpdateChannel {
    fn default() -> Self {
        Self::Stable
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NotificationMode {
    Custom,
    Windows,
}

impl Default for NotificationMode {
    fn default() -> Self {
        Self::Custom
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NotificationPosition {
    BottomRight,
    TopRight,
    BottomLeft,
    TopLeft,
}

impl Default for NotificationPosition {
    fn default() -> Self {
        Self::BottomRight
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorDescriptor {
    pub name: String,
    pub label: String,
    pub width: i32,
    pub height: i32,
    pub scale: f64,
    pub is_primary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningWindowInfo {
    pub process_name: String,
    pub window_title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsData {
    pub schema_version: u32,
    pub dock_side: DockSide,
    #[serde(default)]
    pub dock_monitor: Option<String>,
    pub handle_y_ratio: f64,
    pub drawer_width: u32,
    pub hover_to_open: bool,
    pub theme_mode: ThemeMode,
    pub visibility_policy: VisibilityPolicy,
    pub excluded_processes: Vec<String>,
    pub global_shortcut: String,
    #[serde(default)]
    pub launch_on_startup: bool,
    #[serde(default)]
    pub default_copy_on_drop: bool,
    #[serde(default)]
    pub file_open_mode: FileOpenMode,
    pub vault_path: String,
    #[serde(default)]
    pub update_channel: UpdateChannel,
    #[serde(default)]
    pub update_cdn_url: String,
    #[serde(default)]
    pub disabled_plugins: Vec<String>,
    #[serde(default)]
    pub sample_plugins_seeded: bool,
    #[serde(default)]
    pub seeded_builtin_plugins: Vec<String>,
    #[serde(default)]
    pub notification_mode: NotificationMode,
    #[serde(default)]
    pub notification_monitor: Option<String>,
    #[serde(default)]
    pub notification_position: NotificationPosition,
}

impl Default for SettingsData {
    fn default() -> Self {
        let vault_path = dirs::home_dir()
            .unwrap_or_else(|| std::path::PathBuf::from("."))
            .join("SidePocket")
            .join("Vault")
            .to_string_lossy()
            .into_owned();

        Self {
            schema_version: SCHEMA_VERSION,
            dock_side: DockSide::Right,
            dock_monitor: None,
            handle_y_ratio: 0.48,
            drawer_width: 352,
            hover_to_open: true,
            theme_mode: ThemeMode::System,
            visibility_policy: VisibilityPolicy::NonFullscreen,
            excluded_processes: Vec::new(),
            global_shortcut: "Shift+Space".to_string(),
            launch_on_startup: false,
            default_copy_on_drop: false,
            file_open_mode: FileOpenMode::Double,
            vault_path,
            update_channel: UpdateChannel::Stable,
            update_cdn_url: String::new(),
            disabled_plugins: Vec::new(),
            sample_plugins_seeded: false,
            seeded_builtin_plugins: Vec::new(),
            notification_mode: NotificationMode::Custom,
            notification_monitor: None,
            notification_position: NotificationPosition::BottomRight,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpaceTab {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardInstance {
    pub id: String,
    pub space_id: String,
    pub plugin_id: String,
    pub title: String,
    pub view_mode: String,
    pub collapsed: bool,
    #[serde(default)]
    pub config: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceData {
    pub schema_version: u32,
    pub active_space_id: String,
    pub spaces: Vec<SpaceTab>,
    pub cards: Vec<CardInstance>,
}

impl Default for WorkspaceData {
    fn default() -> Self {
        let downloads_dir = dirs::download_dir()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "%USERPROFILE%\\Downloads".to_string());

        Self {
            schema_version: SCHEMA_VERSION,
            active_space_id: "common".to_string(),
            spaces: vec![
                SpaceTab {
                    id: "common".to_string(),
                    name: "常用空间".to_string(),
                },
                SpaceTab {
                    id: "work".to_string(),
                    name: "工作台".to_string(),
                },
            ],
            cards: vec![
                CardInstance {
                    id: "card-quick-apps".to_string(),
                    space_id: "common".to_string(),
                    plugin_id: "core.pocket-group".to_string(),
                    title: "常用软件与工具".to_string(),
                    view_mode: "grid".to_string(),
                    collapsed: false,
                    config: serde_json::json!({ "folderSlug": "quick-apps" }),
                },
                CardInstance {
                    id: "card-downloads".to_string(),
                    space_id: "common".to_string(),
                    plugin_id: "core.folder-mirror".to_string(),
                    title: "下载文件夹".to_string(),
                    view_mode: "list".to_string(),
                    collapsed: false,
                    config: serde_json::json!({ "targetPath": downloads_dir }),
                },
                CardInstance {
                    id: "card-recent".to_string(),
                    space_id: "common".to_string(),
                    plugin_id: "core.recent".to_string(),
                    title: "最近使用".to_string(),
                    view_mode: "list".to_string(),
                    collapsed: false,
                    config: serde_json::json!({ "maxItems": 12 }),
                },
                CardInstance {
                    id: "card-work-projects".to_string(),
                    space_id: "work".to_string(),
                    plugin_id: "core.pocket-group".to_string(),
                    title: "工作项目空间".to_string(),
                    view_mode: "list".to_string(),
                    collapsed: false,
                    config: serde_json::json!({ "folderSlug": "work-projects" }),
                },
            ],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestLock {
    pub schema_version: u32,
    pub updated_at_ms: u64,
    pub checksums: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupBundle {
    pub id: String,
    pub created_at_ms: u64,
    pub reason: String,
    pub settings: SettingsData,
    pub workspace: WorkspaceData,
    pub digest: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupSummary {
    pub id: String,
    pub created_at_ms: u64,
    pub reason: String,
    pub card_count: usize,
    pub valid: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryIssue {
    pub file_name: String,
    pub reason: String,
    pub quarantined_path: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryReport {
    pub has_issues: bool,
    pub issues: Vec<RecoveryIssue>,
    pub available_backups: Vec<BackupSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentEntry {
    pub path: String,
    pub name: String,
    pub is_dir: bool,
    pub opened_at_ms: u64,
    pub open_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentData {
    pub schema_version: u32,
    pub items: Vec<RecentEntry>,
}

impl Default for RecentData {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            items: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub name: String,
    pub file_name: String,
    pub path: String,
    pub is_dir: bool,
    pub extension: String,
    pub size_bytes: u64,
    pub modified_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryListing {
    pub dir_path: String,
    pub exists: bool,
    pub entries: Vec<FileEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestItemResult {
    pub source_path: String,
    pub dest_path: Option<String>,
    pub action: String,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestSummary {
    pub results: Vec<IngestItemResult>,
    pub conflicts: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchableFile {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub card_id: String,
    pub card_title: String,
    pub space_id: String,
}
