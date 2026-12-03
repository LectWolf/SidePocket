use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Emitter, Manager};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

use crate::space::watcher::DirWatcherManager;
use crate::state::ManagedAppState;
use crate::storage::engine::{is_subpath_of, paths_equal_norm, StorageEngine};
use crate::windows::win32;

const APP_NAME: &str = "SidePocket";
const UNINSTALL_REG_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\SidePocket";
const RUN_REG_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const AUTOSTART_TASK_NAME: &str = "SidePocketAutoStart";
#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MAX_SIZE_SCAN_FILES: usize = 50_000;

static UNINSTALL_COMPLETED: AtomicBool = AtomicBool::new(false);
static PENDING_CLEANUP_DIRS: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallDirInfo {
    pub path: String,
    pub exists: bool,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallInfo {
    pub version: String,
    pub install_dir: String,
    pub exe_path: String,
    pub install_size_bytes: u64,
    pub config_dir: UninstallDirInfo,
    pub bootstrap_dir: Option<UninstallDirInfo>,
    pub vault_dir: UninstallDirInfo,
    pub cache_dirs: Vec<UninstallDirInfo>,
    pub total_cache_bytes: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallRequest {
    pub remove_config: bool,
    pub remove_vault: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallResult {
    pub install_dir: String,
    pub exe_path: String,
    pub pending_cache_dirs: Vec<String>,
    pub removed_items: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallProgressEvent {
    pub percent: u8,
    pub label: String,
}

pub fn has_uninstall_flag<S: AsRef<str>>(args: &[S]) -> bool {
    args.iter().any(|arg| {
        let a = arg.as_ref().trim();
        a.eq_ignore_ascii_case("--uninstall") || a.eq_ignore_ascii_case("/uninstall")
    })
}

pub fn has_completed_uninstall() -> bool {
    UNINSTALL_COMPLETED.load(Ordering::SeqCst)
}

pub fn take_pending_cleanup_dirs(explicit: Option<Vec<String>>) -> Vec<String> {
    if let Some(list) = explicit {
        if !list.is_empty() {
            return list;
        }
    }
    PENDING_CLEANUP_DIRS
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

pub fn is_installed_at(dir: &Path) -> bool {
    #[cfg(target_os = "windows")]
    {
        use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(key) = hkcu.open_subkey_with_flags(UNINSTALL_REG_PATH, KEY_READ) {
            if let Ok(loc) = key.get_value::<String, _>("InstallLocation") {
                if !loc.trim().is_empty() && paths_equal_norm(Path::new(loc.trim()), dir) {
                    return true;
                }
            }
        }
        return dir.join("Uninstall.exe").exists();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = dir;
        false
    }
}

pub fn is_safe_to_remove_dir(path: &Path) -> bool {
    if path.as_os_str().is_empty() {
        return false;
    }
    let normal_count = path
        .components()
        .filter(|c| matches!(c, Component::Normal(_)))
        .count();
    if normal_count < 2 {
        return false;
    }

    let protected_opts = [
        dirs::home_dir(),
        dirs::desktop_dir(),
        dirs::document_dir(),
        dirs::download_dir(),
        dirs::config_dir(),
        dirs::data_local_dir(),
        dirs::data_dir(),
    ];
    for p in protected_opts.into_iter().flatten() {
        if paths_equal_norm(path, &p) {
            return false;
        }
    }

    for env_key in ["SystemRoot", "WINDIR", "ProgramFiles", "ProgramFiles(x86)", "USERPROFILE"] {
        if let Ok(val) = std::env::var(env_key) {
            if !val.trim().is_empty() && paths_equal_norm(path, Path::new(val.trim())) {
                return false;
            }
        }
    }

    let raw_lower = path
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase();
    if matches!(
        raw_lower.as_str(),
        "" | "c:" | "d:" | "c:\\windows" | "c:\\program files" | "c:\\program files (x86)"
    ) {
        return false;
    }

    true
}

fn compute_dir_size(path: &Path) -> u64 {
    if !path.exists() {
        return 0;
    }
    if path.is_file() {
        return path.metadata().map(|m| m.len()).unwrap_or(0);
    }

    let mut total = 0u64;
    let mut stack = vec![path.to_path_buf()];
    let mut files_seen = 0usize;

    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.is_file() {
                total = total.saturating_add(entry.metadata().map(|m| m.len()).unwrap_or(0));
                files_seen += 1;
                if files_seen >= MAX_SIZE_SCAN_FILES {
                    return total;
                }
            }
        }
    }
    total
}

fn dir_info(path: &Path) -> UninstallDirInfo {
    let exists = path.exists();
    UninstallDirInfo {
        path: path.to_string_lossy().into_owned(),
        exists,
        size_bytes: if exists { compute_dir_size(path) } else { 0 },
    }
}

fn collect_cache_dirs(install_dir: &Path, config_dir: &Path, vault_dir: &Path) -> Vec<PathBuf> {
    let Some(local_data) = dirs::data_local_dir() else {
        return Vec::new();
    };
    let mut dirs_out = Vec::new();
    for name in ["com.sidepocket.app", "com.lectwolf.sidepocket", "SidePocket"] {
        let candidate = local_data.join(name);
        if candidate.exists()
            && !paths_equal_norm(&candidate, install_dir)
            && !paths_equal_norm(&candidate, config_dir)
            && !paths_equal_norm(&candidate, vault_dir)
            && !is_subpath_of(install_dir, &candidate)
            && !is_subpath_of(vault_dir, &candidate)
        {
            dirs_out.push(candidate);
        }
    }
    dirs_out
}

pub fn get_uninstall_info(app: &AppHandle) -> UninstallInfo {
    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("SidePocket.exe"));
    let install_dir = exe_path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));

    let mut install_size_bytes = exe_path.metadata().map(|m| m.len()).unwrap_or(0);
    let legacy_uninstaller = install_dir.join("Uninstall.exe");
    if legacy_uninstaller.exists() {
        install_size_bytes = install_size_bytes
            .saturating_add(legacy_uninstaller.metadata().map(|m| m.len()).unwrap_or(0));
    }

    let bootstrap_path = StorageEngine::default_bootstrap_dir();
    let config_path = StorageEngine::resolve_base_dir();
    let vault_path_str = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        guard.settings.vault_path.clone()
    };
    let vault_path = PathBuf::from(vault_path_str);

    let bootstrap_dir = if !paths_equal_norm(&bootstrap_path, &config_path) && bootstrap_path.exists() {
        Some(dir_info(&bootstrap_path))
    } else {
        None
    };

    let cache_paths = collect_cache_dirs(&install_dir, &config_path, &vault_path);
    let cache_dirs: Vec<UninstallDirInfo> = cache_paths.iter().map(|p| dir_info(p)).collect();
    let total_cache_bytes = cache_dirs.iter().map(|c| c.size_bytes).sum();

    UninstallInfo {
        version: env!("SIDEPOCKET_APP_VERSION").to_string(),
        install_dir: install_dir.to_string_lossy().into_owned(),
        exe_path: exe_path.to_string_lossy().into_owned(),
        install_size_bytes,
        config_dir: dir_info(&config_path),
        bootstrap_dir,
        vault_dir: dir_info(&vault_path),
        cache_dirs,
        total_cache_bytes,
    }
}

pub fn open_path_in_explorer(raw_path: &str) -> Result<(), String> {
    let target = PathBuf::from(raw_path.trim());
    let resolved = if target.exists() {
        if target.is_dir() {
            target
        } else {
            target.parent().unwrap_or(&target).to_path_buf()
        }
    } else {
        target
            .parent()
            .filter(|p| p.exists())
            .ok_or_else(|| "目标目录尚未创建或不存在".to_string())?
            .to_path_buf()
    };

    #[cfg(target_os = "windows")]
    {
        Command::new("explorer.exe")
            .arg(&resolved)
            .spawn()
            .map_err(|e| format!("打开资源管理器失败: {e}"))?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = resolved;
        Ok(())
    }
}

fn emit_progress(app: &AppHandle, percent: u8, label: &str) {
    let _ = app.emit(
        "uninstall:progress",
        UninstallProgressEvent {
            percent,
            label: label.to_string(),
        },
    );
}

fn desktop_shortcut_path() -> Option<PathBuf> {
    dirs::desktop_dir().map(|d| d.join("SidePocket.lnk"))
}

fn start_menu_shortcut_path() -> Option<PathBuf> {
    dirs::data_dir().map(|d| {
        d.join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("SidePocket.lnk")
    })
}

fn cleanup_autostart_entries() {
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("schtasks")
            .args(["/Delete", "/TN", AUTOSTART_TASK_NAME, "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();

        use winreg::enums::{HKEY_CURRENT_USER, KEY_WRITE};
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(key) = hkcu.open_subkey_with_flags(RUN_REG_PATH, KEY_WRITE) {
            let _ = key.delete_value(APP_NAME);
            let _ = key.delete_value("sidepocket");
        }
    }
}

fn remove_config_internals_preserving_vault(config_dir: &Path) {
    for sub in ["meta", "backups", "corrupted", "plugins", "plugin_data"] {
        let p = config_dir.join(sub);
        if p.exists() {
            let _ = fs::remove_dir_all(p);
        }
    }
    let ptr = config_dir.join("storage-location.json");
    if ptr.exists() {
        let _ = fs::remove_file(ptr);
    }
}

pub fn run_uninstall(app: &AppHandle, req: UninstallRequest) -> Result<UninstallResult, String> {
    let exe_path = std::env::current_exe().map_err(|e| format!("无法定位当前程序: {e}"))?;
    let install_dir = exe_path
        .parent()
        .map(|p| p.to_path_buf())
        .ok_or_else(|| "无法定位安装目录".to_string())?;

    let mut removed_items = Vec::new();
    let mut warnings = Vec::new();
    let mut pending_cache_dirs = Vec::new();

    emit_progress(app, 10, "正在停止后台监听与悬浮窗口...");
    app.state::<DirWatcherManager>().sync_dirs(Vec::new());
    for label in ["handle", "drawer", "launcher", "settings"] {
        if let Some(win) = app.get_webview_window(label) {
            win32::hide_window_immediate(&win);
            let _ = win.hide();
        }
    }

    emit_progress(app, 30, "正在清理桌面快捷方式与开机自启...");
    if let Some(lnk) = desktop_shortcut_path() {
        if lnk.exists() && fs::remove_file(&lnk).is_ok() {
            removed_items.push("已移除桌面快捷方式".to_string());
        }
    }
    if let Some(lnk) = start_menu_shortcut_path() {
        if lnk.exists() && fs::remove_file(&lnk).is_ok() {
            removed_items.push("已移除开始菜单快捷方式".to_string());
        }
    }
    cleanup_autostart_entries();
    removed_items.push("已清理开机自启任务".to_string());

    let legacy_uninstaller = install_dir.join("Uninstall.exe");
    if legacy_uninstaller.exists() {
        if let Err(err) = fs::remove_file(&legacy_uninstaller) {
            warnings.push(format!("旧版卸载组件清理失败: {err}"));
        } else {
            removed_items.push("已移除旧版 Uninstall.exe".to_string());
        }
    }

    let bootstrap_dir = StorageEngine::default_bootstrap_dir();
    let config_dir = StorageEngine::resolve_base_dir();
    let vault_dir = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        PathBuf::from(guard.settings.vault_path.clone())
    };

    emit_progress(app, 50, "正在处理个人配置、插件与缓存...");
    if req.remove_config {
        if is_subpath_of(&vault_dir, &config_dir) && !req.remove_vault {
            remove_config_internals_preserving_vault(&config_dir);
            removed_items.push("已清理配置、备份与插件数据（已保留收纳盒文件夹）".to_string());
        } else if config_dir.exists() {
            if paths_equal_norm(&config_dir, &install_dir) {
                remove_config_internals_preserving_vault(&config_dir);
                removed_items.push("已清理安装目录内的配置与插件数据".to_string());
            } else if is_safe_to_remove_dir(&config_dir) {
                if let Err(err) = fs::remove_dir_all(&config_dir) {
                    warnings.push(format!("删除配置目录失败（{}）: {err}", config_dir.display()));
                } else {
                    removed_items.push(format!("已删除配置与插件目录（{}）", config_dir.display()));
                }
            } else {
                warnings.push(format!("配置目录处于受保护路径，已跳过删除：{}", config_dir.display()));
            }
        }

        if !paths_equal_norm(&bootstrap_dir, &config_dir) {
            let ptr = bootstrap_dir.join("storage-location.json");
            if ptr.exists() {
                let _ = fs::remove_file(ptr);
            }
            if bootstrap_dir.exists() && is_safe_to_remove_dir(&bootstrap_dir) {
                let _ = fs::remove_dir(&bootstrap_dir);
            }
        }

        for cache_dir in collect_cache_dirs(&install_dir, &config_dir, &vault_dir) {
            if !is_safe_to_remove_dir(&cache_dir) {
                continue;
            }
            if fs::remove_dir_all(&cache_dir).is_err() {
                pending_cache_dirs.push(cache_dir.to_string_lossy().into_owned());
            } else {
                removed_items.push(format!("已清理运行时缓存（{}）", cache_dir.display()));
            }
        }
        if !pending_cache_dirs.is_empty() {
            removed_items.push("已排期退出后清理 WebView2 缓存目录".to_string());
        }
    }

    emit_progress(app, 70, "正在检查收纳盒数据设置...");
    if req.remove_vault && vault_dir.exists() {
        if paths_equal_norm(&vault_dir, &install_dir) {
            warnings.push("收纳盒目录与程序安装目录相同，为防误删已跳过整体删除".to_string());
        } else if is_safe_to_remove_dir(&vault_dir) {
            if let Err(err) = fs::remove_dir_all(&vault_dir) {
                warnings.push(format!("删除收纳盒目录失败（{}）: {err}", vault_dir.display()));
            } else {
                removed_items.push(format!("已删除收纳盒文件目录（{}）", vault_dir.display()));
            }
        } else {
            warnings.push(format!("收纳盒路径为系统受保护目录，已跳过删除：{}", vault_dir.display()));
        }
    }

    emit_progress(app, 88, "正在移除系统应用卸载注册记录...");
    #[cfg(target_os = "windows")]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let _ = hkcu.delete_subkey_all(UNINSTALL_REG_PATH);
        removed_items.push("已移除系统卸载注册表项".to_string());
    }

    if let Ok(mut guard) = PENDING_CLEANUP_DIRS
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
    {
        *guard = pending_cache_dirs.clone();
    }
    UNINSTALL_COMPLETED.store(true, Ordering::SeqCst);

    emit_progress(app, 100, "卸载清理已就绪，点击完成即可自动移除主程序");

    Ok(UninstallResult {
        install_dir: install_dir.to_string_lossy().into_owned(),
        exe_path: exe_path.to_string_lossy().into_owned(),
        pending_cache_dirs,
        removed_items,
        warnings,
    })
}

fn sanitize_cmd_path(raw: &str) -> String {
    raw.chars()
        .filter(|c| !matches!(c, '"' | '&' | '|' | '>' | '<' | '\r' | '\n'))
        .collect()
}

pub fn finish_uninstall_and_exit(app: &AppHandle, pending_cache_dirs: Option<Vec<String>>) {
    let cleanup_dirs = take_pending_cleanup_dirs(pending_cache_dirs);
    if let Ok(exe_path) = std::env::current_exe() {
        let exe_str = sanitize_cmd_path(&exe_path.to_string_lossy());
        let dir_str = exe_path
            .parent()
            .map(|p| sanitize_cmd_path(&p.to_string_lossy()))
            .unwrap_or_default();

        #[cfg(target_os = "windows")]
        {
            let mut steps = Vec::new();
            steps.push("ping 127.0.0.1 -n 2 > nul".to_string());
            steps.push(format!(
                "for /L %i in (1,1,6) do (if exist \"{exe}\" (del /F /Q \"{exe}\" > nul 2>&1 & if exist \"{exe}\" ping 127.0.0.1 -n 2 > nul))",
                exe = exe_str
            ));
            for cache in cleanup_dirs {
                let p = Path::new(&cache);
                if is_safe_to_remove_dir(p) {
                    let safe = sanitize_cmd_path(&cache);
                    if !safe.is_empty() {
                        steps.push(format!("if exist \"{safe}\" rmdir /S /Q \"{safe}\" > nul 2>&1"));
                    }
                }
            }
            if !dir_str.is_empty() && is_safe_to_remove_dir(Path::new(&dir_str)) {
                steps.push(format!("if exist \"{dir}\" rmdir \"{dir}\" > nul 2>&1", dir = dir_str));
            }
            let script = format!("({})", steps.join(" & "));
            let _ = Command::new("cmd")
                .args(["/C", &script])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (exe_str, dir_str, cleanup_dirs);
        }
    }
    app.exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_has_uninstall_flag() {
        assert!(has_uninstall_flag(&["SidePocket.exe", "--uninstall"]));
        assert!(has_uninstall_flag(&["app", "/UNINSTALL"]));
        assert!(!has_uninstall_flag(&["app", "--autostart"]));
    }

    #[test]
    fn test_is_safe_to_remove_dir_guards_system_and_user_roots() {
        assert!(!is_safe_to_remove_dir(Path::new("")));
        assert!(!is_safe_to_remove_dir(Path::new(r"C:\")));
        assert!(!is_safe_to_remove_dir(Path::new(r"C:\Windows")));
        assert!(!is_safe_to_remove_dir(Path::new(r"C:\Program Files")));
        assert!(!is_safe_to_remove_dir(Path::new(r"C:\Program Files (x86)")));
        if let Some(home) = dirs::home_dir() {
            assert!(!is_safe_to_remove_dir(&home));
        }
        if let Some(cfg) = dirs::config_dir() {
            assert!(!is_safe_to_remove_dir(&cfg));
        }
        if let Some(desktop) = dirs::desktop_dir() {
            assert!(!is_safe_to_remove_dir(&desktop));
        }
        assert!(is_safe_to_remove_dir(Path::new(r"D:\Program Files\SidePocket")));
        assert!(is_safe_to_remove_dir(Path::new(
            r"C:\Users\Tester\AppData\Roaming\SidePocket"
        )));
        assert!(is_safe_to_remove_dir(Path::new(r"D:\SidePocket\Vault")));
    }
}
