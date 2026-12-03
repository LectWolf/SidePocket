use std::str::FromStr;
use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

pub fn normalize_shortcut_str(raw: &str) -> String {
    raw.split('+')
        .map(|part| match part.trim() {
            "Ctrl" | "ctrl" => "Control",
            other => other,
        })
        .collect::<Vec<_>>()
        .join("+")
}

pub fn parse_shortcut(raw: &str) -> Result<Shortcut, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("快捷键不能为空".to_string());
    }
    let normalized = normalize_shortcut_str(trimmed);
    Shortcut::from_str(&normalized)
        .map_err(|e| format!("快捷键格式无效 ({}): {}", trimmed, e))
}

pub fn register_global_shortcut(app: &AppHandle, shortcut_str: &str) -> Result<(), String> {
    let parsed = parse_shortcut(shortcut_str)?;
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();

    gs.register(parsed).map_err(|e| {
        format!(
            "注册快捷键 {} 失败（可能被系统或其他软件占用）: {}",
            shortcut_str.trim(),
            e
        )
    })?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::parse_shortcut;

    #[test]
    fn test_parse_common_shortcuts() {
        assert!(parse_shortcut("Shift+Space").is_ok());
        assert!(parse_shortcut("Ctrl+Space").is_ok());
        assert!(parse_shortcut("Alt+Space").is_ok());
        assert!(parse_shortcut("Alt+Q").is_ok());
        assert!(parse_shortcut("Ctrl+Shift+Space").is_ok());
        assert!(parse_shortcut("Ctrl+K").is_ok());
        assert!(parse_shortcut("").is_err());
    }
}
