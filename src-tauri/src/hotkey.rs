use std::str::FromStr;
use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::windows::manager;

pub fn register_global_shortcut(app: &AppHandle, shortcut_str: &str) -> Result<(), String> {
    let trimmed = shortcut_str.trim();
    if trimmed.is_empty() {
        return Err("快捷键不能为空".to_string());
    }

    let parsed = Shortcut::from_str(trimmed)
        .map_err(|e| format!("快捷键格式无效 ({}): {}", trimmed, e))?;

    let gs = app.global_shortcut();
    let _ = gs.unregister_all();

    let app_handle = app.clone();
    gs.on_shortcut(parsed, move |_app, _shortcut, event| {
        if event.state() == ShortcutState::Pressed {
            manager::toggle_drawer(&app_handle);
        }
    })
    .map_err(|e| format!("注册全局快捷键 {} 失败（可能已被其他软件占用）: {}", trimmed, e))?;

    Ok(())
}
