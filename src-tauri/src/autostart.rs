use std::fs;
use std::path::Path;
use std::process::Command;
use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const AUTOSTART_TASK_NAME: &str = "SidePocketAutoStart";
#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(target_os = "windows")]
fn xml_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(target_os = "windows")]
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

#[cfg(target_os = "windows")]
fn register_fast_logon_task(exe_path: &Path) -> Result<(), String> {
    let user_id = current_windows_user_id()
        .ok_or_else(|| "无法获取当前 Windows 用户名".to_string())?;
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

    let xml_path = std::env::temp_dir().join("sidepocket_autostart_task.xml");
    let mut utf16_bytes = Vec::with_capacity(2 + xml.len() * 2);
    utf16_bytes.extend_from_slice(&[0xFF, 0xFE]);
    for unit in xml.encode_utf16() {
        utf16_bytes.extend_from_slice(&unit.to_le_bytes());
    }
    fs::write(&xml_path, &utf16_bytes).map_err(|e| format!("写入自启任务配置失败: {e}"))?;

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
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!("创建登录计划任务失败: {} {}", stdout.trim(), stderr.trim()));
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn remove_fast_logon_task() {
    let _ = Command::new("schtasks")
        .args(["/Delete", "/TN", AUTOSTART_TASK_NAME, "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
}

#[cfg(target_os = "windows")]
fn has_fast_logon_task() -> bool {
    Command::new("schtasks")
        .args(["/Query", "/TN", AUTOSTART_TASK_NAME])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn sync_autostart(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let mgr = app.autolaunch();
    if enabled {
        #[cfg(target_os = "windows")]
        {
            if let Ok(exe) = std::env::current_exe() {
                if register_fast_logon_task(&exe).is_ok() {
                    // 清理常规 Run 启动项，避免进桌面后 10 秒左右被 Run 键二次拉起
                    if mgr.is_enabled().unwrap_or(false) {
                        let _ = mgr.disable();
                    }
                    return Ok(());
                }
            }
        }
        mgr.enable()
            .map_err(|e| format!("启用开机自启失败: {}", e))?;
    } else {
        #[cfg(target_os = "windows")]
        remove_fast_logon_task();
        if mgr.is_enabled().unwrap_or(false) {
            mgr.disable()
                .map_err(|e| format!("关闭开机自启失败: {}", e))?;
        }
    }
    Ok(())
}

pub fn is_autostart_enabled(app: &AppHandle) -> bool {
    #[cfg(target_os = "windows")]
    if has_fast_logon_task() {
        return true;
    }
    app.autolaunch().is_enabled().unwrap_or(false)
}
