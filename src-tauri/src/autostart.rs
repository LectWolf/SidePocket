use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

pub fn sync_autostart(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let mgr = app.autolaunch();
    if enabled {
        mgr.enable()
            .map_err(|e| format!("启用开机自启失败: {}", e))?;
    } else if mgr.is_enabled().unwrap_or(false) {
        mgr.disable()
            .map_err(|e| format!("关闭开机自启失败: {}", e))?;
    }
    Ok(())
}

pub fn is_autostart_enabled(app: &AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}
