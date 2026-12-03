use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::http::{header, Request, Response, StatusCode};

use crate::storage::engine::StorageEngine;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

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

const SAMPLE_STASH_MANIFEST: &str =
    include_str!("../../../plugins-samples/sample.stash/manifest.json");
const SAMPLE_STASH_JS: &str =
    include_str!("../../../plugins-samples/sample.stash/index.js");
const SAMPLE_STASH_CSS: &str =
    include_str!("../../../plugins-samples/sample.stash/style.css");

const LEGACY_SAMPLE_IDS: [&str; 2] = ["sample.countdown", "sample.voice-memo"];
const SAMPLE_IDS: [&str; 3] = ["sample.countdown", "sample.voice-memo", "sample.stash"];

const BUILTIN_PLUGINS: [(&str, &str, &str, &str, &str); 3] = [
    (
        "sample.countdown",
        "倒计时",
        SAMPLE_COUNTDOWN_MANIFEST,
        SAMPLE_COUNTDOWN_JS,
        SAMPLE_COUNTDOWN_CSS,
    ),
    (
        "sample.voice-memo",
        "语音备忘",
        SAMPLE_VOICE_MANIFEST,
        SAMPLE_VOICE_JS,
        SAMPLE_VOICE_CSS,
    ),
    (
        "sample.stash",
        "随手暂存篮",
        SAMPLE_STASH_MANIFEST,
        SAMPLE_STASH_JS,
        SAMPLE_STASH_CSS,
    ),
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltinPluginBrief {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginVaultFileInfo {
    pub file_name: String,
    pub path: String,
    pub size_bytes: u64,
    pub is_image: bool,
    pub media_kind: String,
    pub mime: String,
}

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

fn write_sample_plugin(
    plugins_dir: &Path,
    id: &str,
    manifest: &str,
    js: &str,
    css: &str,
    overwrite: bool,
) -> Result<(), String> {
    let dir = plugins_dir.join(id);
    fs::create_dir_all(&dir).map_err(|e| format!("创建内置插件目录失败: {e}"))?;
    let files = [("manifest.json", manifest), ("index.js", js), ("style.css", css)];
    for (file_name, content) in files {
        let dest = dir.join(file_name);
        if overwrite || !dest.exists() {
            fs::write(dest, content.as_bytes()).map_err(|e| format!("写入内置插件文件失败: {e}"))?;
        }
    }
    Ok(())
}

fn parse_semver_tuple(v: &str) -> (u64, u64, u64) {
    let mut parts = v.trim().trim_start_matches('v').split('.');
    let p = |s: Option<&str>| -> u64 {
        s.and_then(|x| x.split('-').next())
            .and_then(|x| x.parse::<u64>().ok())
            .unwrap_or(0)
    };
    (p(parts.next()), p(parts.next()), p(parts.next()))
}

fn should_upgrade_builtin(existing_manifest_path: &Path, embedded_manifest: &str) -> bool {
    let Ok(embedded) = serde_json::from_str::<PluginManifest>(embedded_manifest) else {
        return false;
    };
    let Ok(disk_bytes) = fs::read(existing_manifest_path) else {
        return true;
    };
    let Ok(disk) = serde_json::from_slice::<PluginManifest>(&disk_bytes) else {
        return true;
    };
    parse_semver_tuple(&embedded.version) > parse_semver_tuple(&disk.version)
}

/// 按内置插件 ID 一次性初始化目录；升级引入新内置插件或内置版本更新时会补齐/升级已存在内置插件，并尊重用户已卸载过的内置插件
pub fn seed_sample_plugins_if_needed(
    plugins_dir: &Path,
    sample_plugins_seeded: &mut bool,
    seeded_builtin_plugins: &mut Vec<String>,
) -> bool {
    let mut changed = false;
    if *sample_plugins_seeded && seeded_builtin_plugins.is_empty() {
        for legacy_id in LEGACY_SAMPLE_IDS {
            seeded_builtin_plugins.push(legacy_id.to_string());
        }
        changed = true;
    }

    let _ = fs::create_dir_all(plugins_dir);
    for (id, _, manifest, js, css) in BUILTIN_PLUGINS {
        let disk_manifest = plugins_dir.join(id).join("manifest.json");
        if !seeded_builtin_plugins.iter().any(|s| s == id) {
            let _ = write_sample_plugin(plugins_dir, id, manifest, js, css, false);
            seeded_builtin_plugins.push(id.to_string());
            changed = true;
        } else if disk_manifest.exists() && should_upgrade_builtin(&disk_manifest, manifest) {
            let _ = write_sample_plugin(plugins_dir, id, manifest, js, css, true);
        }
    }

    if !*sample_plugins_seeded {
        *sample_plugins_seeded = true;
        changed = true;
    }
    changed
}

pub fn list_missing_builtin_plugins(plugins_dir: &Path) -> Vec<BuiltinPluginBrief> {
    BUILTIN_PLUGINS
        .iter()
        .filter(|(id, ..)| !plugins_dir.join(id).join("manifest.json").exists())
        .map(|(id, name, ..)| BuiltinPluginBrief {
            id: (*id).to_string(),
            name: (*name).to_string(),
        })
        .collect()
}

pub fn restore_builtin_plugins(
    plugins_dir: &Path,
    only_id: Option<&str>,
) -> Result<Vec<String>, String> {
    let _ = fs::create_dir_all(plugins_dir);
    let mut restored = Vec::new();

    if let Some(target_id) = only_id {
        let Some((id, _, manifest, js, css)) =
            BUILTIN_PLUGINS.iter().find(|(id, ..)| *id == target_id)
        else {
            return Err(format!("「{target_id}」不是内置插件，无法直接恢复"));
        };
        write_sample_plugin(plugins_dir, id, manifest, js, css, true)?;
        restored.push((*id).to_string());
        return Ok(restored);
    }

    for (id, _, manifest, js, css) in BUILTIN_PLUGINS {
        if !plugins_dir.join(id).join("manifest.json").exists() {
            write_sample_plugin(plugins_dir, id, manifest, js, css, true)?;
            restored.push(id.to_string());
        }
    }
    Ok(restored)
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

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

pub fn detect_media_by_ext(ext: &str) -> (&'static str, &'static str) {
    match ext.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
        "png" => ("image", "image/png"),
        "apng" => ("image", "image/apng"),
        "jpg" | "jpeg" => ("image", "image/jpeg"),
        "webp" => ("image", "image/webp"),
        "gif" => ("image", "image/gif"),
        "bmp" => ("image", "image/bmp"),
        "svg" => ("image", "image/svg+xml"),
        "avif" => ("image", "image/avif"),
        "ico" => ("image", "image/x-icon"),
        "mp4" | "m4v" => ("video", "video/mp4"),
        "webm" => ("video", "video/webm"),
        "mov" => ("video", "video/quicktime"),
        "mkv" => ("video", "video/x-matroska"),
        "avi" => ("video", "video/x-msvideo"),
        "ogv" => ("video", "video/ogg"),
        "mp3" => ("audio", "audio/mpeg"),
        "wav" => ("audio", "audio/wav"),
        "ogg" | "opus" => ("audio", "audio/ogg"),
        "flac" => ("audio", "audio/flac"),
        "m4a" | "aac" => ("audio", "audio/mp4"),
        _ => ("file", "application/octet-stream"),
    }
}

pub fn plugin_vault_write_bytes(
    plugins_dir: &Path,
    vault_path: &str,
    plugin_id: &str,
    file_name: &str,
    bytes: &[u8],
) -> Result<PluginVaultFileInfo, String> {
    let dir = plugin_vault_dir(plugins_dir, vault_path, plugin_id)?;
    let safe_name = validate_safe_filename(file_name)?;
    let dest = dir.join(&safe_name);
    fs::write(&dest, bytes).map_err(|e| format!("写入托管文件失败: {e}"))?;
    let ext = Path::new(&safe_name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    let (media_kind, mime) = detect_media_by_ext(ext);
    Ok(PluginVaultFileInfo {
        file_name: safe_name,
        path: dest.to_string_lossy().into_owned(),
        size_bytes: bytes.len() as u64,
        is_image: media_kind == "image",
        media_kind: media_kind.to_string(),
        mime: mime.to_string(),
    })
}

fn percent_decode_utf8(input: &str) -> Result<String, ()> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err(());
            }
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).map_err(|_| ())?;
            let val = u8::from_str_radix(hex, 16).map_err(|_| ())?;
            out.push(val);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| ())
}

fn parse_byte_range(range_header: &str, total_len: u64) -> Option<Result<(u64, u64), ()>> {
    let spec = range_header.trim().strip_prefix("bytes=")?;
    let first = spec.split(',').next()?.trim();
    let (start_s, end_s) = first.split_once('-')?;
    if total_len == 0 {
        return Some(Err(()));
    }
    const MAX_STREAM_CHUNK: u64 = 2 * 1024 * 1024;
    if start_s.is_empty() {
        let suffix_len = end_s.parse::<u64>().ok()?;
        if suffix_len == 0 {
            return Some(Err(()));
        }
        let take = suffix_len.min(total_len).min(MAX_STREAM_CHUNK);
        let start = total_len - take;
        return Some(Ok((start, total_len - 1)));
    }
    let start = start_s.parse::<u64>().ok()?;
    if start >= total_len {
        return Some(Err(()));
    }
    let end = if end_s.is_empty() {
        (start.saturating_add(MAX_STREAM_CHUNK - 1)).min(total_len - 1)
    } else {
        let parsed = end_s.parse::<u64>().ok()?;
        if parsed < start {
            return Some(Err(()));
        }
        parsed.min(total_len - 1)
    };
    Some(Ok((start, end)))
}

fn spvault_error_response(status: StatusCode, msg: &str) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .body(msg.as_bytes().to_vec())
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

pub fn handle_spvault_request(
    plugins_dir: &Path,
    vault_path: &str,
    request: &Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    if request.method() == "OPTIONS" {
        return Response::builder()
            .status(StatusCode::NO_CONTENT)
            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
            .header(header::ACCESS_CONTROL_ALLOW_METHODS, "GET, HEAD, OPTIONS")
            .header(header::ACCESS_CONTROL_ALLOW_HEADERS, "Range, Content-Type")
            .body(Vec::new())
            .unwrap_or_else(|_| Response::new(Vec::new()));
    }

    let raw_path = request.uri().path().trim_start_matches('/');
    let Some((raw_plugin_id, raw_file_name)) = raw_path.split_once('/') else {
        return spvault_error_response(StatusCode::BAD_REQUEST, "无效的资源路径");
    };
    let Ok(plugin_id) = percent_decode_utf8(raw_plugin_id) else {
        return spvault_error_response(StatusCode::BAD_REQUEST, "插件 ID 编码无效");
    };
    let Ok(file_name) = percent_decode_utf8(raw_file_name) else {
        return spvault_error_response(StatusCode::BAD_REQUEST, "文件名编码无效");
    };
    if validate_plugin_id(&plugin_id).is_err() {
        return spvault_error_response(StatusCode::BAD_REQUEST, "非法插件 ID");
    }
    let Ok(safe_name) = validate_safe_filename(&file_name) else {
        return spvault_error_response(StatusCode::BAD_REQUEST, "非法文件名");
    };
    let Ok(dir) = plugin_vault_dir(plugins_dir, vault_path, &plugin_id) else {
        return spvault_error_response(StatusCode::FORBIDDEN, "插件无权访问托管目录");
    };

    let file_path = dir.join(&safe_name);
    if !file_path.is_file() {
        return spvault_error_response(StatusCode::NOT_FOUND, "文件不存在");
    }
    let Ok(mut file) = File::open(&file_path) else {
        return spvault_error_response(StatusCode::NOT_FOUND, "无法打开文件");
    };
    let Ok(meta) = file.metadata() else {
        return spvault_error_response(StatusCode::INTERNAL_SERVER_ERROR, "无法读取文件信息");
    };
    let total_len = meta.len();
    let ext = Path::new(&safe_name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    let (_, mime) = detect_media_by_ext(ext);

    let range_hdr = request
        .headers()
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok());

    if let Some(range_str) = range_hdr {
        if let Some(parsed) = parse_byte_range(range_str, total_len) {
            let Ok((start, end)) = parsed else {
                return Response::builder()
                    .status(StatusCode::RANGE_NOT_SATISFIABLE)
                    .header(header::CONTENT_RANGE, format!("bytes */{total_len}"))
                    .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                    .body(Vec::new())
                    .unwrap_or_else(|_| Response::new(Vec::new()));
            };
            let chunk_len = (end - start + 1) as usize;
            let mut buf = vec![0u8; chunk_len];
            if file.seek(SeekFrom::Start(start)).is_err() || file.read_exact(&mut buf).is_err() {
                return spvault_error_response(StatusCode::INTERNAL_SERVER_ERROR, "读取文件分片失败");
            }
            return Response::builder()
                .status(StatusCode::PARTIAL_CONTENT)
                .header(header::CONTENT_TYPE, mime)
                .header(header::ACCEPT_RANGES, "bytes")
                .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{total_len}"))
                .header(header::CONTENT_LENGTH, chunk_len.to_string())
                .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                .header(header::CACHE_CONTROL, "private, max-age=3600")
                .body(buf)
                .unwrap_or_else(|_| Response::new(Vec::new()));
        }
    }

    let mut full = Vec::with_capacity(total_len as usize);
    if file.read_to_end(&mut full).is_err() {
        return spvault_error_response(StatusCode::INTERNAL_SERVER_ERROR, "读取文件失败");
    }
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, full.len().to_string())
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::CACHE_CONTROL, "private, max-age=3600")
        .body(full)
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

fn detect_image_by_magic(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(("png", "image/png"))
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(("jpg", "image/jpeg"))
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(("webp", "image/webp"))
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some(("gif", "image/gif"))
    } else if bytes.starts_with(b"BM") {
        Some(("bmp", "image/bmp"))
    } else {
        let head = String::from_utf8_lossy(&bytes[..bytes.len().min(256)]).to_lowercase();
        if head.contains("<svg") {
            Some(("svg", "image/svg+xml"))
        } else {
            None
        }
    }
}

fn sanitize_imported_name(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | '<' | '>' | ':' | '"' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('.').trim();
    if trimmed.is_empty() {
        "item.bin".to_string()
    } else {
        trimmed.chars().take(96).collect()
    }
}

pub fn plugin_vault_resolve_path(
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
    Ok(dest.to_string_lossy().into_owned())
}

pub fn plugin_vault_import_file(
    plugins_dir: &Path,
    vault_path: &str,
    plugin_id: &str,
    source_path: &str,
) -> Result<PluginVaultFileInfo, String> {
    let dir = plugin_vault_dir(plugins_dir, vault_path, plugin_id)?;
    let src = Path::new(source_path.trim());
    if !src.is_file() {
        return Err(format!("源文件不存在或不可读取: {source_path}"));
    }
    let orig_name = src
        .file_name()
        .and_then(|n| n.to_str())
        .map(sanitize_imported_name)
        .unwrap_or_else(|| "file.bin".to_string());
    let file_name = format!("{}-{}", now_millis(), orig_name);
    let safe_name = validate_safe_filename(&file_name)?;
    let dest = dir.join(&safe_name);
    fs::copy(src, &dest).map_err(|e| format!("复制文件到暂存目录失败: {e}"))?;
    let size_bytes = fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    let ext = Path::new(&safe_name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    let (media_kind, mime) = detect_media_by_ext(ext);
    Ok(PluginVaultFileInfo {
        file_name: safe_name,
        path: dest.to_string_lossy().into_owned(),
        size_bytes,
        is_image: media_kind == "image",
        media_kind: media_kind.to_string(),
        mime: mime.to_string(),
    })
}

pub fn plugin_vault_fetch_image_url(
    plugins_dir: &Path,
    vault_path: &str,
    plugin_id: &str,
    url: &str,
    referer: Option<&str>,
) -> Result<PluginVaultFileInfo, String> {
    let dir = plugin_vault_dir(plugins_dir, vault_path, plugin_id)?;
    let trimmed = url.trim();

    let (bytes, hint_ext_mime): (Vec<u8>, Option<(&str, &str)>) =
        if let Some(rest) = trimmed.strip_prefix("data:image/") {
            let (meta, payload) = rest
                .split_once(',')
                .ok_or_else(|| "无效的 data:image URL".to_string())?;
            if !meta.to_ascii_lowercase().contains(";base64") {
                return Err("暂仅支持 Base64 编码的 data:image 数据".to_string());
            }
            let raw_mime_sub = meta.split(';').next().unwrap_or("png").trim();
            let decoded = BASE64
                .decode(payload.trim())
                .map_err(|e| format!("解析内嵌图片失败: {e}"))?;
            let hint = match raw_mime_sub.to_ascii_lowercase().as_str() {
                "png" => Some(("png", "image/png")),
                "jpeg" | "jpg" => Some(("jpg", "image/jpeg")),
                "webp" => Some(("webp", "image/webp")),
                "gif" => Some(("gif", "image/gif")),
                "svg+xml" => Some(("svg", "image/svg+xml")),
                _ => None,
            };
            (decoded, hint)
        } else if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            let mut cmd = Command::new("curl.exe");
            #[cfg(target_os = "windows")]
            cmd.creation_flags(CREATE_NO_WINDOW);
            cmd.args([
                "-sSL",
                "--fail",
                "--max-time",
                "12",
                "--max-filesize",
                "26214400",
                "-A",
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
            ]);
            if let Some(ref_url) = referer.map(str::trim).filter(|r| !r.is_empty()) {
                cmd.args(["-e", ref_url]);
            }
            cmd.arg(trimmed)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());

            let out = cmd
                .output()
                .map_err(|e| format!("调用下载器抓取图片失败: {e}"))?;
            if !out.status.success() || out.stdout.is_empty() {
                let err_msg = String::from_utf8_lossy(&out.stderr);
                return Err(format!("下载网页图片失败: {}", err_msg.trim()));
            }
            (out.stdout, None)
        } else {
            return Err("不支持的图片地址协议".to_string());
        };

    let (ext, mime) = detect_image_by_magic(&bytes)
        .or(hint_ext_mime)
        .ok_or_else(|| "目标链接返回的内容不是受支持的图片格式".to_string())?;
    let file_name = validate_safe_filename(&format!("img-{}.{ext}", now_millis()))?;
    let dest = dir.join(&file_name);
    fs::write(&dest, &bytes).map_err(|e| format!("保存图片文件失败: {e}"))?;
    Ok(PluginVaultFileInfo {
        file_name,
        path: dest.to_string_lossy().into_owned(),
        size_bytes: bytes.len() as u64,
        is_image: true,
        media_kind: "image".to_string(),
        mime: mime.to_string(),
    })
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
        let mut seeded_flag = false;
        let mut seeded_ids = Vec::new();
        assert!(seed_sample_plugins_if_needed(
            &plugins_dir,
            &mut seeded_flag,
            &mut seeded_ids
        ));
        assert!(!seed_sample_plugins_if_needed(
            &plugins_dir,
            &mut seeded_flag,
            &mut seeded_ids
        ));

        let listed = list_installed_plugins(&plugins_dir, &[]);
        assert_eq!(listed.len(), 3);
        assert!(listed.iter().any(|p| p.manifest.id == "sample.countdown" && p.enabled));
        assert!(listed.iter().any(|p| p.manifest.id == "sample.voice-memo" && p.enabled));
        assert!(listed.iter().any(|p| p.manifest.id == "sample.stash" && p.enabled));

        uninstall_plugin(&plugins_dir, "sample.stash").unwrap();
        let missing = list_missing_builtin_plugins(&plugins_dir);
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].id, "sample.stash");

        let restored = restore_builtin_plugins(&plugins_dir, Some("sample.stash")).unwrap();
        assert_eq!(restored, vec!["sample.stash".to_string()]);
        assert!(list_missing_builtin_plugins(&plugins_dir).is_empty());

        // 模拟旧版本 0.9.0 已存在于磁盘，应自动升级到内嵌新版而不影响已卸载项
        let old_stash_dir = plugins_dir.join("sample.stash");
        fs::write(
            old_stash_dir.join("manifest.json"),
            r#"{"id":"sample.stash","name":"随手暂存篮","version":"0.9.0","entry":"index.js"}"#,
        )
        .unwrap();
        fs::write(old_stash_dir.join("index.js"), "// old").unwrap();
        seed_sample_plugins_if_needed(&plugins_dir, &mut seeded_flag, &mut seeded_ids);
        let upgraded = load_plugin_bundle(&plugins_dir, &[], "sample.stash").unwrap();
        assert_ne!(upgraded.manifest.version, "0.9.0");
        assert_ne!(upgraded.js_code, "// old");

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
        let mut seeded_flag = false;
        let mut seeded_ids = Vec::new();
        seed_sample_plugins_if_needed(&plugins_dir, &mut seeded_flag, &mut seeded_ids);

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

        // test plugin_vault_import_file & media detection
        let sample_src = root.join("hello.webp");
        fs::write(&sample_src, b"RIFF1234WEBP").unwrap();
        let imported = plugin_vault_import_file(
            &plugins_dir,
            root.to_str().unwrap(),
            "sample.stash",
            sample_src.to_str().unwrap(),
        )
        .unwrap();
        assert!(imported.is_image);
        assert_eq!(imported.media_kind, "image");
        assert_eq!(imported.mime, "image/webp");
        assert!(Path::new(&imported.path).is_file());

        // test binary write + spvault 200 & 206 Range streaming
        assert_eq!(detect_media_by_ext("apng"), ("image", "image/apng"));
        assert_eq!(detect_media_by_ext("mp4"), ("video", "video/mp4"));
        let bin_info = plugin_vault_write_bytes(
            &plugins_dir,
            root.to_str().unwrap(),
            "sample.stash",
            "动图演示.gif",
            b"GIF89a_payload_0123456789",
        )
        .unwrap();
        assert_eq!(bin_info.media_kind, "image");

        let full_req = Request::builder()
            .uri("http://spvault.localhost/sample.stash/%E5%8A%A8%E5%9B%BE%E6%BC%94%E7%A4%BA.gif")
            .body(Vec::new())
            .unwrap();
        let full_resp = handle_spvault_request(&plugins_dir, root.to_str().unwrap(), &full_req);
        assert_eq!(full_resp.status(), StatusCode::OK);
        assert_eq!(full_resp.body(), b"GIF89a_payload_0123456789");

        let range_req = Request::builder()
            .uri("http://spvault.localhost/sample.stash/%E5%8A%A8%E5%9B%BE%E6%BC%94%E7%A4%BA.gif")
            .header(header::RANGE, "bytes=6-12")
            .body(Vec::new())
            .unwrap();
        let range_resp = handle_spvault_request(&plugins_dir, root.to_str().unwrap(), &range_req);
        assert_eq!(range_resp.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(range_resp.body(), b"_payloa");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_plugin_storage_roundtrip() {
        let root = temp_dir("kv");
        let storage = StorageEngine::with_base_dir(root.clone());
        let mut seeded_flag = false;
        let mut seeded_ids = Vec::new();
        seed_sample_plugins_if_needed(&storage.plugins_dir(), &mut seeded_flag, &mut seeded_ids);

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
