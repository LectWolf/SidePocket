use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::storage::engine::StorageEngine;

const SAMPLE_COUNTDOWN_MANIFEST: &str =
    include_str!("../../../plugins-samples/sample.countdown/manifest.json");
const SAMPLE_COUNTDOWN_JS: &str =
    include_str!("../../../plugins-samples/sample.countdown/index.js");
const SAMPLE_COUNTDOWN_CSS: &str =
    include_str!("../../../plugins-samples/sample.countdown/style.css");

const SAMPLE_VOICE_MANIFEST: &str =
    include_str!("../../../plugins-samples/sample.voice-memo/manifest.json");
const SAMPLE_VOICE_JS: &str =
    include_str!("../../../plugins-samples/sample.voice-memo/index.js");
const SAMPLE_VOICE_CSS: &str =
    include_str!("../../../plugins-samples/sample.voice-memo/style.css");

const SAMPLE_IDS: [&str; 2] = ["sample.countdown", "sample.voice-memo"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub icon: String,
    pub entry: String,
    #[serde(default)]
    pub style: Option<String>,
    #[serde(default)]
    pub permissions: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledPluginInfo {
    pub manifest: PluginManifest,
    pub enabled: bool,
    pub dir_path: String,
    pub is_sample: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginBundle {
    pub manifest: PluginManifest,
    pub js_code: String,
    pub css_code: String,
}

pub fn validate_plugin_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > 64 || id == "." || id == ".." || id.contains("..") {
        return Err(format!("非法插件 ID: {id}"));
    }
    if !id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
    {
        return Err(format!("插件 ID 仅允许字母、数字、点、短横线或下划线: {id}"));
    }
    Ok(())
}

pub fn resolve_plugin_subpath(plugin_dir: &Path, rel: &str) -> Result<PathBuf, String> {
    let trimmed = rel.trim();
    if trimmed.is_empty() {
        return Err("插件子路径不能为空".to_string());
    }
    let rel_path = Path::new(trimmed);
    if rel_path.is_absolute() {
        return Err("禁止在插件清单中使用绝对路径".to_string());
    }
    for comp in rel_path.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("检测到非法路径越界访问: {rel}"));
            }
        }
    }
    Ok(plugin_dir.join(rel_path))
}

pub fn validate_safe_filename(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return Err("文件名不能为空或为相对路径符号".to_string());
    }
    if trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains("..")
        || trimmed.chars().any(|c| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
    {
        return Err(format!("非法文件名: {name}"));
    }
    Ok(trimmed.to_string())
}

fn write_sample_plugin(plugins_dir: &Path, id: &str, manifest: &str, js: &str, css: &str) {
    let dir = plugins_dir.join(id);
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let files = [("manifest.json", manifest), ("index.js", js), ("style.css", css)];
    for (file_name, content) in files {
        let dest = dir.join(file_name);
        if !dest.exists() {
            let _ = fs::write(dest, content.as_bytes());
        }
    }
}

/// 首次启动时将两款样例外部插件写入插件目录（已初始化过则不覆盖，尊重用户卸载或修改）
pub fn seed_sample_plugins_if_needed(plugins_dir: &Path, already_seeded: bool) -> bool {
    if already_seeded {
        return false;
    }
    let _ = fs::create_dir_all(plugins_dir);
    write_sample_plugin(
        plugins_dir,
        "sample.countdown",
        SAMPLE_COUNTDOWN_MANIFEST,
        SAMPLE_COUNTDOWN_JS,
        SAMPLE_COUNTDOWN_CSS,
    );
    write_sample_plugin(
        plugins_dir,
        "sample.voice-memo",
        SAMPLE_VOICE_MANIFEST,
        SAMPLE_VOICE_JS,
        SAMPLE_VOICE_CSS,
    );
    true
}

fn read_manifest(plugin_dir: &Path) -> Result<PluginManifest, String> {
    let manifest_path = plugin_dir.join("manifest.json");
    if !manifest_path.exists() {
        return Err("缺少 manifest.json".to_string());
    }
    let bytes = fs::read(&manifest_path).map_err(|e| format!("读取 manifest.json 失败: {e}"))?;
    let manifest: PluginManifest =
        serde_json::from_slice(&bytes).map_err(|e| format!("解析 manifest.json 失败: {e}"))?;
    validate_plugin_id(&manifest.id)?;
    let _ = resolve_plugin_subpath(plugin_dir, &manifest.entry)?;
    if let Some(style) = &manifest.style {
        if !style.trim().is_empty() {
            let _ = resolve_plugin_subpath(plugin_dir, style)?;
        }
    }
    Ok(manifest)
}

pub fn list_installed_plugins(plugins_dir: &Path, disabled: &[String]) -> Vec<InstalledPluginInfo> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(plugins_dir) else {
        return out;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let dir_name = entry.file_name().to_string_lossy().into_owned();
        if dir_name.starts_with('.') {
            continue;
        }

        match read_manifest(&path) {
            Ok(manifest) => {
                let entry_path = resolve_plugin_subpath(&path, &manifest.entry);
                let mut err: Option<String> = None;
                if let Ok(ep) = entry_path {
                    if !ep.exists() {
                        err = Some(format!("入口脚本不存在: {}", manifest.entry));
                    }
                } else if let Err(e) = entry_path {
                    err = Some(e);
                }

                if manifest.id != dir_name {
                    err = Some(format!("目录名 ({dir_name}) 与清单 id ({}) 不一致", manifest.id));
                }

                let is_sample = SAMPLE_IDS.contains(&manifest.id.as_str());
                let enabled = !disabled.iter().any(|d| d == &manifest.id);
                out.push(InstalledPluginInfo {
                    manifest,
                    enabled,
                    dir_path: path.to_string_lossy().into_owned(),
                    is_sample,
                    error: err,
                });
            }
            Err(err_msg) => {
                out.push(InstalledPluginInfo {
                    manifest: PluginManifest {
                        id: dir_name.clone(),
                        name: dir_name,
                        version: "0.0.0".to_string(),
                        author: String::new(),
                        description: "插件清单无效，请检查 manifest.json".to_string(),
                        icon: "puzzle".to_string(),
                        entry: "index.js".to_string(),
                        style: None,
                        permissions: Vec::new(),
                    },
                    enabled: false,
                    dir_path: path.to_string_lossy().into_owned(),
                    is_sample: false,
                    error: Some(err_msg),
                });
            }
        }
    }

    out.sort_by(|a, b| {
        b.is_sample
            .cmp(&a.is_sample)
            .then_with(|| a.manifest.id.cmp(&b.manifest.id))
    });
    out
}

pub fn load_plugin_bundle(
    plugins_dir: &Path,
    disabled: &[String],
    plugin_id: &str,
) -> Result<PluginBundle, String> {
    validate_plugin_id(plugin_id)?;
    if disabled.iter().any(|d| d == plugin_id) {
        return Err(format!("插件「{plugin_id}」已被禁用"));
    }
    let plugin_dir = plugins_dir.join(plugin_id);
    if !plugin_dir.exists() {
        return Err(format!("插件「{plugin_id}」未安装或目录已移除"));
    }
    let manifest = read_manifest(&plugin_dir)?;
    if manifest.id != plugin_id {
        return Err(format!("插件 ID 不匹配：期望 {plugin_id}，实际 {}", manifest.id));
    }

    let entry_path = resolve_plugin_subpath(&plugin_dir, &manifest.entry)?;
    let js_code =
        fs::read_to_string(&entry_path).map_err(|e| format!("读取插件脚本失败: {e}"))?;

    let css_code = if let Some(style_rel) = &manifest.style {
        if !style_rel.trim().is_empty() {
            let style_path = resolve_plugin_subpath(&plugin_dir, style_rel)?;
            if style_path.exists() {
                fs::read_to_string(&style_path)
                    .map_err(|e| format!("读取插件样式失败: {e}"))?
            } else {
                String::new()
            }
        } else {
            String::new()
        }
    } else {
        String::new()
    };

    Ok(PluginBundle {
        manifest,
        js_code,
        css_code,
    })
}

fn copy_dir_recursive(src: &Path, dest: &Path) -> Result<(), String> {
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let file_type = entry.file_type().map_err(|e| e.to_string())?;
        let name = entry.file_name();
        let src_path = entry.path();
        let dest_path = dest.join(&name);
        if file_type.is_dir() {
            copy_dir_recursive(&src_path, &dest_path)?;
        } else if file_type.is_file() {
            fs::copy(&src_path, &dest_path).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn import_plugin_from_dir(
    plugins_dir: &Path,
    src_dir: &Path,
    disabled: &[String],
) -> Result<InstalledPluginInfo, String> {
    if !src_dir.is_dir() {
        return Err("请选择有效的插件文件夹".to_string());
    }
    let manifest = read_manifest(src_dir)?;
    let entry_path = resolve_plugin_subpath(src_dir, &manifest.entry)?;
    if !entry_path.is_file() {
        return Err(format!("找不到入口文件: {}", manifest.entry));
    }

    fs::create_dir_all(plugins_dir).map_err(|e| e.to_string())?;
    let dest_dir = plugins_dir.join(&manifest.id);
    if dest_dir.exists() {
        fs::remove_dir_all(&dest_dir).map_err(|e| format!("替换旧版本失败: {e}"))?;
    }
    copy_dir_recursive(src_dir, &dest_dir)?;

    let is_sample = SAMPLE_IDS.contains(&manifest.id.as_str());
    let enabled = !disabled.iter().any(|d| d == &manifest.id);
    Ok(InstalledPluginInfo {
        manifest,
        enabled,
        dir_path: dest_dir.to_string_lossy().into_owned(),
        is_sample,
        error: None,
    })
}

pub fn uninstall_plugin(plugins_dir: &Path, plugin_id: &str) -> Result<(), String> {
    validate_plugin_id(plugin_id)?;
    let dest_dir = plugins_dir.join(plugin_id);
    if dest_dir.exists() {
        fs::remove_dir_all(&dest_dir).map_err(|e| format!("卸载插件失败: {e}"))?;
    }
    Ok(())
}

pub fn ensure_permission(
    plugins_dir: &Path,
    plugin_id: &str,
    required_perm: &str,
) -> Result<(), String> {
    validate_plugin_id(plugin_id)?;
    let plugin_dir = plugins_dir.join(plugin_id);
    let manifest = read_manifest(&plugin_dir)?;
    if !manifest.permissions.iter().any(|p| p == required_perm) {
        return Err(format!(
            "权限不足：插件「{}」未在 manifest.json 中声明 {required_perm} 权限",
            manifest.name
        ));
    }
    Ok(())
}

fn load_plugin_kv(plugin_data_dir: &Path, plugin_id: &str) -> HashMap<String, serde_json::Value> {
    let path = plugin_data_dir.join(format!("{plugin_id}.json"));
    if !path.exists() {
        return HashMap::new();
    }
    fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice::<HashMap<String, serde_json::Value>>(&b).ok())
        .unwrap_or_default()
}

pub fn plugin_storage_get(
    storage: &StorageEngine,
    plugin_id: &str,
    key: &str,
) -> Result<Option<serde_json::Value>, String> {
    ensure_permission(&storage.plugins_dir(), plugin_id, "storage")?;
    let map = load_plugin_kv(&storage.plugin_data_dir(), plugin_id);
    Ok(map.get(key).cloned())
}

pub fn plugin_storage_set(
    storage: &StorageEngine,
    plugin_id: &str,
    key: &str,
    value: serde_json::Value,
) -> Result<(), String> {
    ensure_permission(&storage.plugins_dir(), plugin_id, "storage")?;
    let data_dir = storage.plugin_data_dir();
    fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;
    let mut map = load_plugin_kv(&data_dir, plugin_id);
    map.insert(key.to_string(), value);
    let path = data_dir.join(format!("{plugin_id}.json"));
    storage.atomic_write_json(&path, &map)?;
    Ok(())
}

pub fn plugin_storage_delete(
    storage: &StorageEngine,
    plugin_id: &str,
    key: &str,
) -> Result<(), String> {
    ensure_permission(&storage.plugins_dir(), plugin_id, "storage")?;
    let data_dir = storage.plugin_data_dir();
    let mut map = load_plugin_kv(&data_dir, plugin_id);
    map.remove(key);
    let path = data_dir.join(format!("{plugin_id}.json"));
    storage.atomic_write_json(&path, &map)?;
    Ok(())
}

fn plugin_vault_dir(plugins_dir: &Path, vault_path: &str, plugin_id: &str) -> Result<PathBuf, String> {
    ensure_permission(plugins_dir, plugin_id, "vault")?;
    if vault_path.trim().is_empty() {
        return Err("托管空间路径尚未配置".to_string());
    }
    let dir = Path::new(vault_path).join("_plugins").join(plugin_id);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

pub fn plugin_vault_write_base64(
    plugins_dir: &Path,
    vault_path: &str,
    plugin_id: &str,
    file_name: &str,
    base64_data: &str,
) -> Result<String, String> {
    let dir = plugin_vault_dir(plugins_dir, vault_path, plugin_id)?;
    let safe_name = validate_safe_filename(file_name)?;
    let bytes = BASE64
        .decode(base64_data.trim())
        .map_err(|e| format!("Base64 解码失败: {e}"))?;
    let dest = dir.join(&safe_name);
    fs::write(&dest, bytes).map_err(|e| format!("写入托管文件失败: {e}"))?;
    Ok(dest.to_string_lossy().into_owned())
}

pub fn plugin_vault_read_base64(
    plugins_dir: &Path,
    vault_path: &str,
    plugin_id: &str,
    file_name: &str,
) -> Result<String, String> {
    let dir = plugin_vault_dir(plugins_dir, vault_path, plugin_id)?;
    let safe_name = validate_safe_filename(file_name)?;
    let dest = dir.join(&safe_name);
    if !dest.is_file() {
        return Err(format!("文件不存在: {safe_name}"));
    }
    let bytes = fs::read(&dest).map_err(|e| format!("读取托管文件失败: {e}"))?;
    Ok(BASE64.encode(bytes))
}

pub fn plugin_vault_delete(
    plugins_dir: &Path,
    vault_path: &str,
    plugin_id: &str,
    file_name: &str,
) -> Result<(), String> {
    let dir = plugin_vault_dir(plugins_dir, vault_path, plugin_id)?;
    let safe_name = validate_safe_filename(file_name)?;
    let dest = dir.join(&safe_name);
    if dest.exists() {
        fs::remove_file(&dest).map_err(|e| format!("删除托管文件失败: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("sidepocket-plugin-test-{tag}-{nanos}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_seed_and_list_sample_plugins() {
        let root = temp_dir("seed");
        let plugins_dir = root.join("plugins");
        assert!(seed_sample_plugins_if_needed(&plugins_dir, false));
        assert!(!seed_sample_plugins_if_needed(&plugins_dir, true));

        let listed = list_installed_plugins(&plugins_dir, &[]);
        assert_eq!(listed.len(), 2);
        assert!(listed.iter().any(|p| p.manifest.id == "sample.countdown" && p.enabled));
        assert!(listed.iter().any(|p| p.manifest.id == "sample.voice-memo" && p.enabled));

        let bundle = load_plugin_bundle(&plugins_dir, &[], "sample.countdown").unwrap();
        assert!(!bundle.js_code.is_empty());
        assert!(!bundle.css_code.is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_path_traversal_rejected() {
        let dir = temp_dir("traversal");
        assert!(validate_plugin_id("../evil").is_err());
        assert!(validate_plugin_id("good.plugin").is_ok());
        assert!(resolve_plugin_subpath(&dir, "../../secret.js").is_err());
        assert!(resolve_plugin_subpath(&dir, "C:\\Windows\\System32").is_err());
        assert!(resolve_plugin_subpath(&dir, "index.js").is_ok());
        assert!(validate_safe_filename("../a.webm").is_err());
        assert!(validate_safe_filename("sub/a.webm").is_err());
        assert!(validate_safe_filename("memo-123.webm").is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_plugin_permission_enforcement() {
        let root = temp_dir("perm");
        let storage = StorageEngine::with_base_dir(root.clone());
        let plugins_dir = storage.plugins_dir();
        seed_sample_plugins_if_needed(&plugins_dir, false);

        // sample.countdown only declares storage + toast, NOT vault
        let vault_attempt = plugin_vault_write_base64(
            &plugins_dir,
            root.to_str().unwrap(),
            "sample.countdown",
            "test.txt",
            "SGVsbG8=",
        );
        assert!(vault_attempt.is_err());

        // sample.voice-memo declares vault
        let ok_vault = plugin_vault_write_base64(
            &plugins_dir,
            root.to_str().unwrap(),
            "sample.voice-memo",
            "memo.webm",
            "SGVsbG8=",
        );
        assert!(ok_vault.is_ok());
        let read_back = plugin_vault_read_base64(
            &plugins_dir,
            root.to_str().unwrap(),
            "sample.voice-memo",
            "memo.webm",
        )
        .unwrap();
        assert_eq!(read_back, "SGVsbG8=");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_plugin_storage_roundtrip() {
        let root = temp_dir("kv");
        let storage = StorageEngine::with_base_dir(root.clone());
        seed_sample_plugins_if_needed(&storage.plugins_dir(), false);

        plugin_storage_set(
            &storage,
            "sample.countdown",
            "card-1::items",
            serde_json::json!([{ "title": "Release" }]),
        )
        .unwrap();

        let got = plugin_storage_get(&storage, "sample.countdown", "card-1::items")
            .unwrap()
            .unwrap();
        assert_eq!(got[0]["title"], "Release");

        plugin_storage_delete(&storage, "sample.countdown", "card-1::items").unwrap();
        let after = plugin_storage_get(&storage, "sample.countdown", "card-1::items").unwrap();
        assert!(after.is_none());

        let _ = fs::remove_dir_all(&root);
    }
}
