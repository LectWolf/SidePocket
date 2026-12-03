#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
use winreg::RegKey;

const APP_VERSION: &str = "0.1.2";
const APP_NAME: &str = "SidePocket";
const PUBLISHER: &str = "LectWolf";
const UNINSTALL_REG_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\SidePocket";
const RUN_REG_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

static PAYLOAD_GZ: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sidepocket.exe.gz"));
static PAYLOAD_RAW_SIZE: &str = include_str!(concat!(env!("OUT_DIR"), "/sidepocket.size"));

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallerInfo {
    version: String,
    mode: String,
    default_dir: String,
    installed_dir: Option<String>,
    installed_version: Option<String>,
    payload_size_bytes: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstallOptions {
    install_dir: String,
    create_desktop_shortcut: bool,
    create_start_menu_shortcut: bool,
    auto_start: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallResult {
    install_dir: String,
    exe_path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProgressEvent {
    percent: u8,
    label: String,
}

fn emit_progress(app: &AppHandle, percent: u8, label: &str) {
    let _ = app.emit(
        "installer:progress",
        ProgressEvent {
            percent,
            label: label.to_string(),
        },
    );
}

fn default_install_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"))
        .join(APP_NAME)
}

fn read_existing_install() -> (Option<String>, Option<String>) {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(key) = hkcu.open_subkey_with_flags(UNINSTALL_REG_PATH, KEY_READ) {
        let loc: Option<String> = key.get_value("InstallLocation").ok();
        let ver: Option<String> = key.get_value("DisplayVersion").ok();
        if let Some(ref dir) = loc {
            if Path::new(dir).join("SidePocket.exe").exists() {
                return (Some(dir.clone()), ver);
            }
        }
    }
    let fallback = default_install_dir();
    if fallback.join("SidePocket.exe").exists() {
        return (Some(fallback.to_string_lossy().to_string()), None);
    }
    (None, None)
}

fn has_uninstall_flag() -> bool {
    std::env::args().any(|a| a.eq_ignore_ascii_case("--uninstall") || a.eq_ignore_ascii_case("/uninstall"))
}

fn apply_glass_style(win: &WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        let _ = window_vibrancy::apply_acrylic(win, Some((24, 28, 38, 175)));
        if let Ok(hwnd) = win.hwnd() {
            use windows::Win32::Foundation::HWND;
            use windows::Win32::Graphics::Dwm::{
                DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
            };
            let pref = DWMWCP_ROUND;
            unsafe {
                let _ = DwmSetWindowAttribute(
                    HWND(hwnd.0 as *mut _),
                    DWMWA_WINDOW_CORNER_PREFERENCE,
                    &pref as *const _ as *const _,
                    std::mem::size_of_val(&pref) as u32,
                );
            }
        }
    }
}

fn kill_running_sidepocket() {
    for image in ["SidePocket.exe", "sidepocket.exe"] {
        let _ = Command::new("taskkill")
            .args(["/F", "/IM", image])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }
    thread::sleep(Duration::from_millis(320));
}

#[cfg(target_os = "windows")]
fn create_shortcut(lnk_path: &Path, target_exe: &Path, work_dir: &Path, description: &str) -> Result<(), String> {
    use windows::core::{Interface, HSTRING, PCWSTR};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

    if let Some(parent) = lnk_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建快捷方式目录失败: {e}"))?;
    }

    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let result: Result<(), String> = (|| {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("初始化 ShellLink 失败: {e}"))?;
            let exe_h = HSTRING::from(target_exe.as_os_str());
            let dir_h = HSTRING::from(work_dir.as_os_str());
            let desc_h = HSTRING::from(description);
            let lnk_h = HSTRING::from(lnk_path.as_os_str());

            link.SetPath(PCWSTR(exe_h.as_ptr()))
                .map_err(|e| format!("设置快捷方式路径失败: {e}"))?;
            link.SetWorkingDirectory(PCWSTR(dir_h.as_ptr()))
                .map_err(|e| format!("设置快捷方式工作目录失败: {e}"))?;
            link.SetDescription(PCWSTR(desc_h.as_ptr()))
                .map_err(|e| format!("设置快捷方式描述失败: {e}"))?;
            link.SetIconLocation(PCWSTR(exe_h.as_ptr()), 0)
                .map_err(|e| format!("设置快捷方式图标失败: {e}"))?;

            let persist: IPersistFile = link
                .cast()
                .map_err(|e| format!("获取 IPersistFile 失败: {e}"))?;
            persist
                .Save(PCWSTR(lnk_h.as_ptr()), true)
                .map_err(|e| format!("保存快捷方式失败: {e}"))?;
            Ok(())
        })();
        CoUninitialize();
        result
    }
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

fn write_uninstall_registry(install_dir: &Path, exe_path: &Path, uninstall_exe: &Path, size_kb: u32) -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(UNINSTALL_REG_PATH)
        .map_err(|e| format!("写入卸载注册表失败: {e}"))?;

    key.set_value("DisplayName", &APP_NAME).map_err(|e| e.to_string())?;
    key.set_value("DisplayVersion", &APP_VERSION).map_err(|e| e.to_string())?;
    key.set_value("Publisher", &PUBLISHER).map_err(|e| e.to_string())?;
    key.set_value("InstallLocation", &install_dir.to_string_lossy().to_string())
        .map_err(|e| e.to_string())?;
    key.set_value("DisplayIcon", &format!("{},0", exe_path.to_string_lossy()))
        .map_err(|e| e.to_string())?;
    key.set_value(
        "UninstallString",
        &format!("\"{}\" --uninstall", uninstall_exe.to_string_lossy()),
    )
    .map_err(|e| e.to_string())?;
    key.set_value(
        "QuietUninstallString",
        &format!("\"{}\" --uninstall", uninstall_exe.to_string_lossy()),
    )
    .map_err(|e| e.to_string())?;
    key.set_value("EstimatedSize", &size_kb).map_err(|e| e.to_string())?;
    key.set_value("NoModify", &1u32).map_err(|e| e.to_string())?;
    key.set_value("NoRepair", &1u32).map_err(|e| e.to_string())?;
    Ok(())
}

const AUTOSTART_TASK_NAME: &str = "SidePocketAutoStart";

fn xml_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn current_windows_user_id() -> Option<String> {
    let user = std::env::var("USERNAME").ok()?;
    let user = user.trim();
    if user.is_empty() {
        return None;
    }
    match std::env::var("USERDOMAIN") {
        Ok(dom) if !dom.trim().is_empty() => Some(format!("{}\\{}", dom.trim(), user)),
        _ => Some(user.to_string()),
    }
}

fn register_fast_logon_task(exe_path: &Path) -> Result<(), String> {
    let user_id = current_windows_user_id()
        .ok_or_else(|| "无法获取当前用户名".to_string())?;
    let work_dir = exe_path
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| ".".to_string());

    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>SidePocket 零延迟登录自启动任务</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
      <UserId>{user_id}</UserId>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{user_id}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>false</AllowHardTerminate>
    <StartWhenAvailable>true</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{exe}</Command>
      <Arguments>--autostart</Arguments>
      <WorkingDirectory>{dir}</WorkingDirectory>
    </Exec>
  </Actions>
</Task>"#,
        user_id = xml_escape(&user_id),
        exe = xml_escape(&exe_path.to_string_lossy()),
        dir = xml_escape(&work_dir),
    );

    let xml_path = std::env::temp_dir().join("sidepocket_setup_autostart.xml");
    let mut utf16_bytes = Vec::with_capacity(2 + xml.len() * 2);
    utf16_bytes.extend_from_slice(&[0xFF, 0xFE]);
    for unit in xml.encode_utf16() {
        utf16_bytes.extend_from_slice(&unit.to_le_bytes());
    }
    fs::write(&xml_path, &utf16_bytes).map_err(|e| format!("写入自启任务 XML 失败: {e}"))?;

    let output = Command::new("schtasks")
        .args([
            "/Create",
            "/TN",
            AUTOSTART_TASK_NAME,
            "/XML",
            &xml_path.to_string_lossy(),
            "/F",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    let _ = fs::remove_file(&xml_path);

    let output = output.map_err(|e| format!("调用 schtasks 失败: {e}"))?;
    if !output.status.success() {
        return Err("schtasks create failed".to_string());
    }
    Ok(())
}

fn remove_fast_logon_task() {
    let _ = Command::new("schtasks")
        .args(["/Delete", "/TN", AUTOSTART_TASK_NAME, "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
}

fn sync_autostart_registry(exe_path: &Path, enable: bool) {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if enable {
        if register_fast_logon_task(exe_path).is_ok() {
            if let Ok((key, _)) = hkcu.create_subkey(RUN_REG_PATH) {
                let _ = key.delete_value(APP_NAME);
                let _ = key.delete_value("sidepocket");
            }
            return;
        }
        if let Ok((key, _)) = hkcu.create_subkey(RUN_REG_PATH) {
            let cmd = format!("\"{}\"", exe_path.to_string_lossy());
            let _ = key.set_value(APP_NAME, &cmd);
        }
    } else {
        remove_fast_logon_task();
        if let Ok((key, _)) = hkcu.create_subkey(RUN_REG_PATH) {
            let _ = key.delete_value(APP_NAME);
            let _ = key.delete_value("sidepocket");
        }
    }
}

#[tauri::command]
fn get_installer_info() -> InstallerInfo {
    let (installed_dir, installed_version) = read_existing_install();
    let mode = if has_uninstall_flag() {
        "uninstall".to_string()
    } else if installed_dir.is_some() {
        "update".to_string()
    } else {
        "install".to_string()
    };

    let fallback_dir = default_install_dir().to_string_lossy().to_string();
    let default_dir = installed_dir.clone().unwrap_or(fallback_dir);
    let payload_size_bytes = PAYLOAD_RAW_SIZE.trim().parse::<u64>().unwrap_or(0);

    InstallerInfo {
        version: APP_VERSION.to_string(),
        mode,
        default_dir,
        installed_dir,
        installed_version,
        payload_size_bytes,
    }
}

#[tauri::command]
fn pick_install_dir(app: AppHandle, current_dir: String) -> Option<String> {
    let mut builder = app.dialog().file().set_title("选择 SidePocket 安装目录");
    let current = PathBuf::from(current_dir.trim());
    if current.exists() {
        builder = builder.set_directory(&current);
    } else if let Some(parent) = current.parent() {
        if parent.exists() {
            builder = builder.set_directory(parent);
        }
    }

    builder.blocking_pick_folder().map(|picked| {
        let raw = PathBuf::from(picked.to_string());
        let name_lower = raw
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if name_lower == "sidepocket" {
            raw.to_string_lossy().to_string()
        } else {
            raw.join(APP_NAME).to_string_lossy().to_string()
        }
    })
}

#[tauri::command]
async fn run_install(app: AppHandle, options: InstallOptions) -> Result<InstallResult, String> {
    let app_clone = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let dir_trimmed = options.install_dir.trim();
        if dir_trimmed.is_empty() {
            return Err("安装目录不能为空".to_string());
        }
        let install_dir = PathBuf::from(dir_trimmed);

        emit_progress(&app_clone, 12, "正在检查并关闭运行中的 SidePocket...");
        kill_running_sidepocket();

        emit_progress(&app_clone, 28, "正在准备安装目录...");
        fs::create_dir_all(&install_dir).map_err(|e| format!("无法创建安装目录: {e}"))?;

        emit_progress(&app_clone, 56, "正在解压并安装主程序...");
        let exe_path = install_dir.join("SidePocket.exe");
        let mut decoder = GzDecoder::new(PAYLOAD_GZ);
        let mut raw_bytes = Vec::new();
        decoder
            .read_to_end(&mut raw_bytes)
            .map_err(|e| format!("解压主程序失败: {e}"))?;

        {
            let mut file =
                File::create(&exe_path).map_err(|e| format!("写入 SidePocket.exe 失败: {e}"))?;
            file.write_all(&raw_bytes)
                .map_err(|e| format!("写入数据失败: {e}"))?;
        }

        emit_progress(&app_clone, 76, "正在清理旧版冗余组件...");
        let legacy_uninstall_exe = install_dir.join("Uninstall.exe");
        if legacy_uninstall_exe.exists() {
            let _ = fs::remove_file(&legacy_uninstall_exe);
        }

        emit_progress(&app_clone, 86, "正在创建快捷方式与启动项...");
        if options.create_start_menu_shortcut {
            if let Some(lnk) = start_menu_shortcut_path() {
                create_shortcut(&lnk, &exe_path, &install_dir, "SidePocket 桌面侧边口袋")?;
            }
        }
        if options.create_desktop_shortcut {
            if let Some(lnk) = desktop_shortcut_path() {
                create_shortcut(&lnk, &exe_path, &install_dir, "SidePocket 桌面侧边口袋")?;
            }
        }
        sync_autostart_registry(&exe_path, options.auto_start);

        emit_progress(&app_clone, 96, "正在注册 Windows 应用信息...");
        let size_kb = ((raw_bytes.len() as u64) / 1024).max(1) as u32;
        write_uninstall_registry(&install_dir, &exe_path, &exe_path, size_kb)?;

        emit_progress(&app_clone, 100, "安装完成");
        Ok(InstallResult {
            install_dir: install_dir.to_string_lossy().to_string(),
            exe_path: exe_path.to_string_lossy().to_string(),
        })
    })
    .await
    .map_err(|e| format!("安装线程异常: {e}"))?
}

#[tauri::command]
async fn run_uninstall(app: AppHandle, remove_user_data: bool) -> Result<String, String> {
    let app_clone = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (installed_dir, _) = read_existing_install();
        let fallback_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(default_install_dir);
        let target_dir = installed_dir
            .map(PathBuf::from)
            .unwrap_or(fallback_dir);

        emit_progress(&app_clone, 16, "正在停止 SidePocket 服务...");
        kill_running_sidepocket();

        emit_progress(&app_clone, 38, "正在清理快捷方式与自启动...");
        if let Some(lnk) = desktop_shortcut_path() {
            let _ = fs::remove_file(lnk);
        }
        if let Some(lnk) = start_menu_shortcut_path() {
            let _ = fs::remove_file(lnk);
        }
        sync_autostart_registry(&target_dir.join("SidePocket.exe"), false);

        emit_progress(&app_clone, 64, "正在移除主程序文件...");
        let main_exe = target_dir.join("SidePocket.exe");
        if main_exe.exists() {
            fs::remove_file(&main_exe).map_err(|e| format!("无法删除 SidePocket.exe: {e}"))?;
        }
        let legacy_uninstall_exe = target_dir.join("Uninstall.exe");
        if legacy_uninstall_exe.exists() {
            let _ = fs::remove_file(&legacy_uninstall_exe);
        }

        if remove_user_data {
            emit_progress(&app_clone, 78, "正在清理个人配置与空间数据...");
            if let Some(cfg) = dirs::config_dir() {
                let sp_cfg = cfg.join("SidePocket");
                let ptr_path = sp_cfg.join("storage-location.json");
                if let Ok(bytes) = fs::read(&ptr_path) {
                    if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                        if let Some(custom_dir) = val.get("dataDir").and_then(|v| v.as_str()) {
                            let custom_path = PathBuf::from(custom_dir.trim());
                            if custom_path.exists() && custom_path != target_dir {
                                let _ = fs::remove_dir_all(custom_path);
                            }
                        }
                    }
                }
                if sp_cfg.exists() {
                    let _ = fs::remove_dir_all(sp_cfg);
                }
            }
            if let Some(local) = dirs::data_local_dir() {
                for name in ["SidePocket", "com.sidepocket.app", "com.lectwolf.sidepocket"] {
                    let p = local.join(name);
                    if p.exists() && p != target_dir {
                        let _ = fs::remove_dir_all(p);
                    }
                }
            }
        }

        emit_progress(&app_clone, 92, "正在移除系统卸载记录...");
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let _ = hkcu.delete_subkey_all(UNINSTALL_REG_PATH);

        emit_progress(&app_clone, 100, "卸载已完成");
        Ok(target_dir.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| format!("卸载线程异常: {e}"))?
}

fn launch_deelevated(exe_path: &Path) {
    // 通过 explorer.exe 启动，确保即使安装器被手动以管理员运行，主程序也以普通 Medium 权限拉起，防止 UIPI 拦截桌面拖放
    if Command::new("explorer.exe").arg(exe_path).spawn().is_ok() {
        return;
    }
    let mut cmd = Command::new(exe_path);
    if let Some(parent) = exe_path.parent() {
        cmd.current_dir(parent);
    }
    let _ = cmd.spawn();
}

#[tauri::command]
fn launch_installed_and_exit(app: AppHandle, exe_path: String) {
    launch_deelevated(Path::new(&exe_path));
    app.exit(0);
}

#[tauri::command]
fn finish_uninstall_and_exit(app: AppHandle, install_dir: String) {
    if let Ok(self_exe) = std::env::current_exe() {
        let dir = PathBuf::from(&install_dir);
        if self_exe.starts_with(&dir) {
            let script = format!(
                "ping 127.0.0.1 -n 2 > nul & del /F /Q \"{}\" & rmdir \"{}\"",
                self_exe.to_string_lossy(),
                dir.to_string_lossy()
            );
            let _ = Command::new("cmd")
                .args(["/C", &script])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
        }
    }
    app.exit(0);
}

#[tauri::command]
fn minimize_window(app: AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.minimize();
    }
}

#[tauri::command]
fn close_window(app: AppHandle) {
    app.exit(0);
}

fn write_payload_with_retry(exe_path: &Path) -> Result<Vec<u8>, String> {
    let mut decoder = GzDecoder::new(PAYLOAD_GZ);
    let mut raw_bytes = Vec::new();
    decoder
        .read_to_end(&mut raw_bytes)
        .map_err(|e| format!("解压主程序失败: {e}"))?;

    for attempt in 0..6 {
        match File::create(exe_path).and_then(|mut f| f.write_all(&raw_bytes)) {
            Ok(()) => return Ok(raw_bytes),
            Err(e) => {
                if attempt == 5 {
                    return Err(format!("写入 {} 失败: {e}", exe_path.display()));
                }
                thread::sleep(Duration::from_millis(220));
            }
        }
    }
    Ok(raw_bytes)
}

fn run_silent_install() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let launch_after = args.iter().any(|a| a.eq_ignore_ascii_case("--launch"));
    let portable_mode = args.iter().any(|a| a.eq_ignore_ascii_case("--portable"));
    let dir_arg = args.iter().find_map(|a| {
        if let Some(rest) = a.strip_prefix("--dir=") {
            Some(rest.trim().trim_matches('"').to_string())
        } else {
            None
        }
    });

    let install_dir = match dir_arg {
        Some(d) if !d.is_empty() => PathBuf::from(d),
        _ => read_existing_install()
            .0
            .map(PathBuf::from)
            .unwrap_or_else(default_install_dir),
    };

    kill_running_sidepocket();
    fs::create_dir_all(&install_dir).map_err(|e| format!("无法创建安装目录: {e}"))?;

    let exe_path = install_dir.join("SidePocket.exe");
    let raw_bytes = write_payload_with_retry(&exe_path)?;

    if !portable_mode {
        let legacy_uninstall_exe = install_dir.join("Uninstall.exe");
        if legacy_uninstall_exe.exists() {
            let _ = fs::remove_file(&legacy_uninstall_exe);
        }
        let size_kb = ((raw_bytes.len() as u64) / 1024).max(1) as u32;
        let _ = write_uninstall_registry(&install_dir, &exe_path, &exe_path, size_kb);
    }

    if launch_after {
        launch_deelevated(&exe_path);
    }

    Ok(())
}

fn main() {
    if std::env::args().any(|a| a.eq_ignore_ascii_case("--silent")) {
        if let Err(err) = run_silent_install() {
            eprintln!("{err}");
            std::process::exit(1);
        }
        return;
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            if let Some(win) = app.get_webview_window("main") {
                apply_glass_style(&win);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_installer_info,
            pick_install_dir,
            run_install,
            run_uninstall,
            launch_installed_and_exit,
            finish_uninstall_and_exit,
            minimize_window,
            close_window,
        ])
        .run(tauri::generate_context!())
        .expect("error while running SidePocket installer");
}
