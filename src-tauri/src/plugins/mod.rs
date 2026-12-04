use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::http::{header, Request, Response, StatusCode};

use crate::storage::engine::StorageEngine;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const SAMPLE_STASH_MANIFEST: &str =
    include_str!("../../../plugins-samples/sample.stash/manifest.json");
const SAMPLE_STASH_JS: &str =
    include_str!("../../../plugins-samples/sample.stash/index.js");
const SAMPLE_STASH_CSS: &str =
    include_str!("../../../plugins-samples/sample.stash/style.css");

const SAMPLE_IDS: [&str; 1] = ["sample.stash"];

const BUILTIN_PLUGINS: [(&str, &str, &str, &str, &str); 1] = [(
    "sample.stash",
    "随手暂存篮",
    SAMPLE_STASH_MANIFEST,
    SAMPLE_STASH_JS,
    SAMPLE_STASH_CSS,
)];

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
    pub is_animated: bool,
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginImportPreview {
    pub source_dir: String,
    pub manifest: PluginManifest,
    pub already_installed: bool,
    pub existing_version: Option<String>,
    pub cleanup_dir: Option<String>,
}

pub fn inspect_plugin_dir(plugins_dir: &Path, src_dir: &Path) -> Result<PluginImportPreview, String> {
    if !src_dir.is_dir() {
        return Err("请选择有效的插件文件夹".to_string());
    }
    let manifest = read_manifest(src_dir)?;
    let entry_path = resolve_plugin_subpath(src_dir, &manifest.entry)?;
    if !entry_path.is_file() {
        return Err(format!("找不到入口文件: {}", manifest.entry));
    }
    let existing_manifest = read_manifest(&plugins_dir.join(&manifest.id)).ok();
    Ok(PluginImportPreview {
        source_dir: src_dir.to_string_lossy().into_owned(),
        manifest,
        already_installed: existing_manifest.is_some(),
        existing_version: existing_manifest.map(|m| m.version),
        cleanup_dir: None,
    })
}

static PLUGIN_STAGE_SEQ: AtomicU64 = AtomicU64::new(1);

fn resolve_staged_plugin_root(stage_dir: &Path) -> Result<PathBuf, String> {
    if stage_dir.join("manifest.json").is_file() {
        return Ok(stage_dir.to_path_buf());
    }
    let mut top_dirs = Vec::new();
    let entries = fs::read_dir(stage_dir).map_err(|e| format!("读取解压目录失败: {e}"))?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == "__MACOSX" || name == ".DS_Store" || name.eq_ignore_ascii_case("Thumbs.db") {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            top_dirs.push(path);
        }
    }
    if top_dirs.len() == 1 && top_dirs[0].join("manifest.json").is_file() {
        return Ok(top_dirs.remove(0));
    }
    Err("ZIP 压缩包中未找到有效的 manifest.json".to_string())
}

pub fn inspect_plugin_zip(plugins_dir: &Path, zip_path: &Path) -> Result<PluginImportPreview, String> {
    if !zip_path.is_file() {
        return Err("请选择有效的 ZIP 扩展压缩包".to_string());
    }
    let file = File::open(zip_path).map_err(|e| format!("打开 ZIP 文件失败: {e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("解析 ZIP 压缩包失败: {e}"))?;

    if archive.len() > 512 {
        return Err("ZIP 文件条目过多（最多 512 个）".to_string());
    }

    let seq = PLUGIN_STAGE_SEQ.fetch_add(1, Ordering::SeqCst);
    let stage_dir = std::env::temp_dir().join(format!(
        "sidepocket-plugin-stage-{}-{seq}",
        now_millis()
    ));
    fs::create_dir_all(&stage_dir).map_err(|e| format!("创建临时解压目录失败: {e}"))?;

    let extract_res: Result<PluginImportPreview, String> = (|| {
        let mut total_uncompressed: u64 = 0;
        const MAX_TOTAL_BYTES: u64 = 64 * 1024 * 1024;

        for idx in 0..archive.len() {
            let mut entry = archive
                .by_index(idx)
                .map_err(|e| format!("读取压缩包条目失败: {e}"))?;
            let Some(rel_path) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
                return Err(format!("检测到非法压缩包路径越界: {}", entry.name()));
            };
            if rel_path.as_os_str().is_empty() {
                continue;
            }
            if rel_path.components().any(|c| match c {
                Component::Normal(seg) => seg == "__MACOSX",
                Component::CurDir => false,
                _ => true,
            }) {
                continue;
            }

            let dest_path = stage_dir.join(&rel_path);
            if entry.is_dir() {
                fs::create_dir_all(&dest_path).map_err(|e| format!("创建解压目录失败: {e}"))?;
                continue;
            }

            total_uncompressed = total_uncompressed.saturating_add(entry.size());
            if total_uncompressed > MAX_TOTAL_BYTES {
                return Err("ZIP 解压后体积超过 64 MB 上限".to_string());
            }

            if let Some(parent) = dest_path.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("创建父目录失败: {e}"))?;
            }
            let mut out = File::create(&dest_path).map_err(|e| format!("写入解压文件失败: {e}"))?;
            let mut limited = (&mut entry).take(MAX_TOTAL_BYTES + 1);
            let written =
                std::io::copy(&mut limited, &mut out).map_err(|e| format!("解压文件内容失败: {e}"))?;
            if written > MAX_TOTAL_BYTES {
                return Err("ZIP 解压后体积超过 64 MB 上限".to_string());
            }
        }

        let plugin_root = resolve_staged_plugin_root(&stage_dir)?;
        let mut preview = inspect_plugin_dir(plugins_dir, &plugin_root)?;
        preview.cleanup_dir = Some(stage_dir.to_string_lossy().into_owned());
        Ok(preview)
    })();

    if extract_res.is_err() {
        let _ = fs::remove_dir_all(&stage_dir);
    }
    extract_res
}

pub fn cleanup_plugin_staging_dir(cleanup_dir: Option<&str>) {
    let Some(raw) = cleanup_dir.map(str::trim).filter(|s| !s.is_empty()) else {
        return;
    };
    let path = Path::new(raw);
    let temp_root = std::env::temp_dir();
    if path.parent() == Some(temp_root.as_path())
        && path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("sidepocket-plugin-stage-"))
    {
        let _ = fs::remove_dir_all(path);
    }
}

fn append_dir_to_zip<W: Write + Seek>(
    writer: &mut zip::ZipWriter<W>,
    base_dir: &Path,
    cur_dir: &Path,
    prefix: &str,
    options: zip::write::SimpleFileOptions,
) -> Result<(), String> {
    for entry in fs::read_dir(cur_dir).map_err(|e| format!("读取插件目录失败: {e}"))? {
        let entry = entry.map_err(|e| format!("读取目录项失败: {e}"))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == ".git" || name == "node_modules" || name == ".DS_Store" || name.eq_ignore_ascii_case("Thumbs.db") {
            continue;
        }
        let path = entry.path();
        let rel = path
            .strip_prefix(base_dir)
            .map_err(|e| format!("计算相对路径失败: {e}"))?;
        let rel_norm = rel
            .components()
            .filter_map(|c| match c {
                Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("/");
        let zip_name = if prefix.is_empty() {
            rel_norm
        } else {
            format!("{prefix}/{rel_norm}")
        };

        if path.is_dir() {
            writer
                .add_directory(format!("{zip_name}/"), options)
                .map_err(|e| format!("写入压缩包目录失败: {e}"))?;
            append_dir_to_zip(writer, base_dir, &path, prefix, options)?;
        } else if path.is_file() {
            writer
                .start_file(&zip_name, options)
                .map_err(|e| format!("创建压缩包文件项失败: {e}"))?;
            let mut f = File::open(&path).map_err(|e| format!("读取插件文件失败: {e}"))?;
            std::io::copy(&mut f, writer).map_err(|e| format!("写入压缩包数据失败: {e}"))?;
        }
    }
    Ok(())
}

pub fn export_plugin_to_zip(
    plugins_dir: &Path,
    plugin_id: &str,
    dest_zip: &Path,
) -> Result<PluginManifest, String> {
    validate_plugin_id(plugin_id)?;
    let plugin_dir = plugins_dir.join(plugin_id);
    if !plugin_dir.is_dir() {
        return Err(format!("插件「{plugin_id}」不存在或已卸载"));
    }
    let manifest = read_manifest(&plugin_dir)?;
    if let Some(parent) = dest_zip.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("创建导出目录失败: {e}"))?;
        }
    }
    let out_file = File::create(dest_zip).map_err(|e| format!("创建导出 ZIP 失败: {e}"))?;
    let mut writer = zip::ZipWriter::new(out_file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    append_dir_to_zip(&mut writer, &plugin_dir, &plugin_dir, &manifest.id, options)?;
    writer
        .finish()
        .map_err(|e| format!("完成 ZIP 打包失败: {e}"))?;
    Ok(manifest)
}

pub fn read_installed_manifest(plugins_dir: &Path, plugin_id: &str) -> Result<PluginManifest, String> {
    validate_plugin_id(plugin_id)?;
    let plugin_dir = plugins_dir.join(plugin_id);
    read_manifest(&plugin_dir)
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
    ensure_plugin_permission(plugins_dir, plugin_id, required_perm).map(|_| ())
}

pub fn ensure_plugin_permission(
    plugins_dir: &Path,
    plugin_id: &str,
    required_perm: &str,
) -> Result<PluginManifest, String> {
    validate_plugin_id(plugin_id)?;
    let plugin_dir = plugins_dir.join(plugin_id);
    let manifest = read_manifest(&plugin_dir)?;
    if !manifest.permissions.iter().any(|p| p == required_perm) {
        return Err(format!(
            "权限不足：插件「{}」未在 manifest.json 中声明 {required_perm} 权限",
            manifest.name
        ));
    }
    Ok(manifest)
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

pub fn is_animated_image_bytes(bytes: &[u8]) -> bool {
    // WebP (RIFF....WEBP): VP8X animation flag (bit 1 of flags byte) or ANIM chunk
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        let mut off = 12usize;
        while off + 8 <= bytes.len() {
            let chunk_id = &bytes[off..off + 4];
            let chunk_size = u32::from_le_bytes([
                bytes[off + 4],
                bytes[off + 5],
                bytes[off + 6],
                bytes[off + 7],
            ]) as usize;
            let data_start = off + 8;
            if chunk_id == b"ANIM" {
                return true;
            }
            if chunk_id == b"VP8X" && data_start < bytes.len() && (bytes[data_start] & 0x02) != 0 {
                return true;
            }
            let padded = chunk_size.saturating_add(chunk_size & 1);
            let Some(next) = data_start.checked_add(padded) else {
                break;
            };
            off = next;
        }
        return false;
    }

    // PNG / APNG: presence of acTL chunk before first IDAT
    if bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        let mut off = 8usize;
        while off + 12 <= bytes.len() {
            let chunk_len = u32::from_be_bytes([
                bytes[off],
                bytes[off + 1],
                bytes[off + 2],
                bytes[off + 3],
            ]) as usize;
            let chunk_type = &bytes[off + 4..off + 8];
            if chunk_type == b"acTL" {
                return true;
            }
            if chunk_type == b"IDAT" || chunk_type == b"IEND" {
                return false;
            }
            let Some(next) = (off + 8).checked_add(chunk_len).and_then(|v| v.checked_add(4)) else {
                break;
            };
            off = next;
        }
        return false;
    }

    // GIF (GIF87a / GIF89a): count >= 2 image descriptors (0x2C)
    if bytes.len() >= 14 && (&bytes[0..6] == b"GIF87a" || &bytes[0..6] == b"GIF89a") {
        let packed = bytes[10];
        let mut pos = 13usize;
        if (packed & 0x80) != 0 {
            let gct_size = 3usize * (1usize << ((packed & 0x07) + 1));
            pos = pos.saturating_add(gct_size);
        }
        let mut frames = 0usize;
        while pos < bytes.len() {
            match bytes[pos] {
                0x3B => break,
                0x21 => {
                    pos += 2;
                    while pos < bytes.len() {
                        let sub_len = bytes[pos] as usize;
                        pos += 1;
                        if sub_len == 0 {
                            break;
                        }
                        pos = pos.saturating_add(sub_len);
                    }
                }
                0x2C => {
                    frames += 1;
                    if frames >= 2 {
                        return true;
                    }
                    if pos + 10 > bytes.len() {
                        break;
                    }
                    let lpacked = bytes[pos + 9];
                    pos += 10;
                    if (lpacked & 0x80) != 0 {
                        let lct_size = 3usize * (1usize << ((lpacked & 0x07) + 1));
                        pos = pos.saturating_add(lct_size);
                    }
                    if pos >= bytes.len() {
                        break;
                    }
                    pos += 1; // LZW min code size
                    while pos < bytes.len() {
                        let sub_len = bytes[pos] as usize;
                        pos += 1;
                        if sub_len == 0 {
                            break;
                        }
                        pos = pos.saturating_add(sub_len);
                    }
                }
                _ => break,
            }
        }
        return false;
    }

    false
}

fn is_animated_image_file(path: &Path) -> bool {
    let Ok(mut f) = File::open(path) else {
        return false;
    };
    let mut buf = vec![0u8; 65_536];
    let Ok(n) = f.read(&mut buf) else {
        return false;
    };
    is_animated_image_bytes(&buf[..n])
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
    let is_image = media_kind == "image";
    let is_animated = is_image && is_animated_image_bytes(bytes);
    Ok(PluginVaultFileInfo {
        file_name: safe_name,
        path: dest.to_string_lossy().into_owned(),
        size_bytes: bytes.len() as u64,
        is_image,
        is_animated,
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
    let is_image = media_kind == "image";
    let is_animated = is_image && is_animated_image_file(&dest);
    Ok(PluginVaultFileInfo {
        file_name: safe_name,
        path: dest.to_string_lossy().into_owned(),
        size_bytes,
        is_image,
        is_animated,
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
    let is_animated = is_animated_image_bytes(&bytes);
    Ok(PluginVaultFileInfo {
        file_name,
        path: dest.to_string_lossy().into_owned(),
        size_bytes: bytes.len() as u64,
        is_image: true,
        is_animated,
        media_kind: "image".to_string(),
        mime: mime.to_string(),
    })
}

// =============================================================================
// 通用扩展能力：网络（DNS / TCP / UDP / HTTP）、命令与文件系统（需在 manifest 声明权限）
// =============================================================================

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsRecordResult {
    pub record_type: String,
    pub name: String,
    pub target: Option<String>,
    pub port: Option<u16>,
    pub priority: Option<u16>,
    pub weight: Option<u16>,
    pub address: Option<String>,
    pub text: Option<String>,
    pub ttl: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TcpConnectResult {
    pub conn_id: u64,
    pub peer_addr: String,
    pub connect_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TcpReadResult {
    pub data_base64: String,
    pub eof: bool,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UdpExchangeResult {
    pub data_base64: String,
    pub peer_addr: String,
    pub rtt_ms: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HttpRequestOptions {
    pub url: String,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub headers: Option<HashMap<String, String>>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HttpResponseResult {
    pub status: u16,
    pub body_text: String,
    pub body_base64: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellExecResult {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginFsEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub modified_ms: u64,
}

struct TcpSession {
    plugin_id: String,
    stream: TcpStream,
}

static TCP_NEXT_ID: AtomicU64 = AtomicU64::new(1);
static TCP_SESSIONS: OnceLock<Mutex<HashMap<u64, TcpSession>>> = OnceLock::new();

fn tcp_pool() -> &'static Mutex<HashMap<u64, TcpSession>> {
    TCP_SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn ipv4_from_win32_dword(ip_dword: u32) -> String {
    Ipv4Addr::from(ip_dword.to_le_bytes()).to_string()
}

fn sort_dns_records(records: &mut [DnsRecordResult]) {
    records.sort_by(|a, b| {
        let pa = a.priority.unwrap_or(u16::MAX);
        let pb = b.priority.unwrap_or(u16::MAX);
        pa.cmp(&pb)
            .then_with(|| b.weight.unwrap_or(0).cmp(&a.weight.unwrap_or(0)))
    });
}

fn format_connect_err(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => {
            format!("TIMEOUT: 连接超时 ({e})")
        }
        std::io::ErrorKind::ConnectionRefused => {
            format!("CONNECTION_REFUSED: 连接被目标主机拒绝 ({e})")
        }
        std::io::ErrorKind::AddrNotAvailable | std::io::ErrorKind::NetworkUnreachable => {
            format!("UNREACHABLE: 目标网络不可达 ({e})")
        }
        _ => format!("CONNECT_ERROR: {e}"),
    }
}

#[cfg(target_os = "windows")]
unsafe fn pwstr_to_string(ptr: windows::core::PWSTR) -> String {
    if ptr.0.is_null() {
        return String::new();
    }
    ptr.to_string().unwrap_or_default()
}

pub fn plugin_net_dns_query(
    plugins_dir: &Path,
    plugin_id: &str,
    name: &str,
    record_type: &str,
) -> Result<Vec<DnsRecordResult>, String> {
    ensure_permission(plugins_dir, plugin_id, "net")?;
    let trimmed_name = name.trim().trim_end_matches('.');
    if trimmed_name.is_empty() {
        return Err("DNS 查询域名不能为空".to_string());
    }
    let kind = record_type.trim().to_ascii_uppercase();

    #[cfg(target_os = "windows")]
    {
        use windows::core::HSTRING;
        use windows::Win32::Foundation::WIN32_ERROR;
        use windows::Win32::NetworkManagement::Dns::{
            DnsFree, DnsFreeRecordList, DnsQuery_W, DNS_QUERY_STANDARD, DNS_RECORDA, DNS_RECORDW,
            DNS_TYPE_A, DNS_TYPE_AAAA, DNS_TYPE_SRV, DNS_TYPE_TEXT,
        };

        let qtype = match kind.as_str() {
            "SRV" => DNS_TYPE_SRV,
            "A" => DNS_TYPE_A,
            "AAAA" => DNS_TYPE_AAAA,
            "TXT" => DNS_TYPE_TEXT,
            _ => return Err(format!("不支持的 DNS 记录类型: {record_type}")),
        };

        let wname = HSTRING::from(trimmed_name);
        let mut head: *mut DNS_RECORDA = std::ptr::null_mut();
        let status = unsafe {
            DnsQuery_W(
                &wname,
                qtype,
                DNS_QUERY_STANDARD,
                None,
                &mut head,
                None,
            )
        };

        // 9501 = DNS_INFO_NO_RECORDS, 9003 = DNS_ERROR_RCODE_NAME_ERROR (NXDOMAIN)
        if status == WIN32_ERROR(9501) || status == WIN32_ERROR(9003) {
            return Ok(Vec::new());
        }
        if status != WIN32_ERROR(0) {
            return Err(format!("DNS_ERROR: DnsQuery_W failed with status {}", status.0));
        }

        let mut results = Vec::new();
        let mut cur: *mut DNS_RECORDW = head.cast();
        unsafe {
            while !cur.is_null() {
                let rec = &*cur;
                let rec_name = pwstr_to_string(rec.pName);
                let ttl = rec.dwTtl;
                if rec.wType == DNS_TYPE_SRV.0 {
                    let srv = &rec.Data.SRV;
                    let target = pwstr_to_string(srv.pNameTarget)
                        .trim_end_matches('.')
                        .to_string();
                    results.push(DnsRecordResult {
                        record_type: "SRV".to_string(),
                        name: rec_name,
                        target: Some(target),
                        port: Some(srv.wPort),
                        priority: Some(srv.wPriority),
                        weight: Some(srv.wWeight),
                        address: None,
                        text: None,
                        ttl,
                    });
                } else if rec.wType == DNS_TYPE_A.0 {
                    let ip_dword = rec.Data.A.IpAddress;
                    results.push(DnsRecordResult {
                        record_type: "A".to_string(),
                        name: rec_name,
                        target: None,
                        port: None,
                        priority: None,
                        weight: None,
                        address: Some(ipv4_from_win32_dword(ip_dword)),
                        text: None,
                        ttl,
                    });
                } else if rec.wType == DNS_TYPE_AAAA.0 {
                    let bytes = rec.Data.AAAA.Ip6Address.IP6Byte;
                    results.push(DnsRecordResult {
                        record_type: "AAAA".to_string(),
                        name: rec_name,
                        target: None,
                        port: None,
                        priority: None,
                        weight: None,
                        address: Some(Ipv6Addr::from(bytes).to_string()),
                        text: None,
                        ttl,
                    });
                } else if rec.wType == DNS_TYPE_TEXT.0 {
                    let txt = &rec.Data.TXT;
                    let count = txt.dwStringCount as usize;
                    let slice = std::slice::from_raw_parts(txt.pStringArray.as_ptr(), count);
                    let joined = slice
                        .iter()
                        .map(|p| pwstr_to_string(*p))
                        .collect::<Vec<_>>()
                        .join("");
                    results.push(DnsRecordResult {
                        record_type: "TXT".to_string(),
                        name: rec_name,
                        target: None,
                        port: None,
                        priority: None,
                        weight: None,
                        address: None,
                        text: Some(joined),
                        ttl,
                    });
                }
                cur = rec.pNext;
            }
            if !head.is_null() {
                DnsFree(Some(head.cast()), DnsFreeRecordList);
            }
        }
        sort_dns_records(&mut results);
        return Ok(results);
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = kind;
        Ok(Vec::new())
    }
}

pub fn plugin_net_tcp_connect(
    plugins_dir: &Path,
    plugin_id: &str,
    host: &str,
    port: u16,
    timeout_ms: Option<u64>,
) -> Result<TcpConnectResult, String> {
    ensure_permission(plugins_dir, plugin_id, "net")?;
    let host_clean = host.trim();
    if host_clean.is_empty() {
        return Err("UNKNOWN_HOST: 服务器地址不能为空".to_string());
    }
    let timeout = Duration::from_millis(timeout_ms.unwrap_or(5000).clamp(200, 30_000));
    let addr_input = if host_clean.contains(':') && !host_clean.starts_with('[') {
        format!("[{host_clean}]:{port}")
    } else {
        format!("{host_clean}:{port}")
    };
    let addrs: Vec<SocketAddr> = addr_input
        .to_socket_addrs()
        .map_err(|e| format!("UNKNOWN_HOST: 无法解析主机名 ({e})"))?
        .collect();
    if addrs.is_empty() {
        return Err("UNKNOWN_HOST: 无法解析主机名".to_string());
    }

    let start = Instant::now();
    let mut last_err: Option<std::io::Error> = None;
    let mut connected: Option<(TcpStream, SocketAddr)> = None;
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, timeout) {
            Ok(stream) => {
                connected = Some((stream, addr));
                break;
            }
            Err(e) => last_err = Some(e),
        }
    }

    let (stream, peer) = connected.ok_or_else(|| {
        last_err
            .map(|e| format_connect_err(&e))
            .unwrap_or_else(|| "CONNECT_ERROR: 无法连接到服务器".to_string())
    })?;
    let connect_ms = start.elapsed().as_millis() as u64;
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let conn_id = TCP_NEXT_ID.fetch_add(1, Ordering::SeqCst);
    {
        let mut pool = tcp_pool().lock().unwrap_or_else(|e| e.into_inner());
        if pool.len() >= 64 {
            if let Some(&oldest_id) = pool.keys().min() {
                pool.remove(&oldest_id);
            }
        }
        pool.insert(
            conn_id,
            TcpSession {
                plugin_id: plugin_id.to_string(),
                stream,
            },
        );
    }

    Ok(TcpConnectResult {
        conn_id,
        peer_addr: peer.to_string(),
        connect_ms,
    })
}

pub fn plugin_net_tcp_write(
    plugins_dir: &Path,
    plugin_id: &str,
    conn_id: u64,
    data_base64: &str,
) -> Result<(), String> {
    ensure_permission(plugins_dir, plugin_id, "net")?;
    let bytes = BASE64
        .decode(data_base64.trim())
        .map_err(|e| format!("无效的 Base64 数据: {e}"))?;
    let mut stream = {
        let pool = tcp_pool().lock().unwrap_or_else(|e| e.into_inner());
        let sess = pool
            .get(&conn_id)
            .ok_or_else(|| format!("TCP 连接已关闭或不存在: {conn_id}"))?;
        if sess.plugin_id != plugin_id {
            return Err("无权操作其他插件的网络连接".to_string());
        }
        sess.stream
            .try_clone()
            .map_err(|e| format!("克隆套接字句柄失败: {e}"))?
    };
    stream
        .write_all(&bytes)
        .and_then(|_| stream.flush())
        .map_err(|e| format!("WRITE_ERROR: {e}"))
}

pub fn plugin_net_tcp_read(
    plugins_dir: &Path,
    plugin_id: &str,
    conn_id: u64,
    max_bytes: Option<usize>,
    timeout_ms: Option<u64>,
) -> Result<TcpReadResult, String> {
    ensure_permission(plugins_dir, plugin_id, "net")?;
    let cap = max_bytes.unwrap_or(65_536).clamp(1, 262_144);
    let mut stream = {
        let pool = tcp_pool().lock().unwrap_or_else(|e| e.into_inner());
        let sess = pool
            .get(&conn_id)
            .ok_or_else(|| format!("TCP 连接已关闭或不存在: {conn_id}"))?;
        if sess.plugin_id != plugin_id {
            return Err("无权操作其他插件的网络连接".to_string());
        }
        sess.stream
            .try_clone()
            .map_err(|e| format!("克隆套接字句柄失败: {e}"))?
    };

    if let Some(ms) = timeout_ms {
        let _ = stream.set_read_timeout(Some(Duration::from_millis(ms.clamp(100, 30_000))));
    }

    let start = Instant::now();
    let mut buf = vec![0u8; cap];
    match stream.read(&mut buf) {
        Ok(0) => Ok(TcpReadResult {
            data_base64: String::new(),
            eof: true,
            elapsed_ms: start.elapsed().as_millis() as u64,
        }),
        Ok(n) => Ok(TcpReadResult {
            data_base64: BASE64.encode(&buf[..n]),
            eof: false,
            elapsed_ms: start.elapsed().as_millis() as u64,
        }),
        Err(e) if matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock) => {
            Err(format!("TIMEOUT: 读取超时 ({e})"))
        }
        Err(e) => Err(format!("READ_ERROR: {e}")),
    }
}

pub fn plugin_net_tcp_close(
    plugins_dir: &Path,
    plugin_id: &str,
    conn_id: u64,
) -> Result<(), String> {
    ensure_permission(plugins_dir, plugin_id, "net")?;
    let mut pool = tcp_pool().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(sess) = pool.get(&conn_id) {
        if sess.plugin_id != plugin_id {
            return Err("无权关闭其他插件的网络连接".to_string());
        }
        let _ = sess.stream.shutdown(Shutdown::Both);
        pool.remove(&conn_id);
    }
    Ok(())
}

pub fn plugin_net_udp_exchange(
    plugins_dir: &Path,
    plugin_id: &str,
    host: &str,
    port: u16,
    data_base64: &str,
    timeout_ms: Option<u64>,
    max_bytes: Option<usize>,
) -> Result<UdpExchangeResult, String> {
    ensure_permission(plugins_dir, plugin_id, "net")?;
    let host_clean = host.trim();
    if host_clean.is_empty() {
        return Err("UNKNOWN_HOST: 服务器地址不能为空".to_string());
    }
    let payload = BASE64
        .decode(data_base64.trim())
        .map_err(|e| format!("无效的 Base64 数据: {e}"))?;
    let timeout = Duration::from_millis(timeout_ms.unwrap_or(4000).clamp(200, 30_000));
    let cap = max_bytes.unwrap_or(4096).clamp(1, 65_535);

    let addr_input = if host_clean.contains(':') && !host_clean.starts_with('[') {
        format!("[{host_clean}]:{port}")
    } else {
        format!("{host_clean}:{port}")
    };
    let target = addr_input
        .to_socket_addrs()
        .map_err(|e| format!("UNKNOWN_HOST: 无法解析主机名 ({e})"))?
        .next()
        .ok_or_else(|| "UNKNOWN_HOST: 无法解析主机名".to_string())?;

    let bind_addr = if target.is_ipv6() {
        "[::]:0"
    } else {
        "0.0.0.0:0"
    };
    let sock = UdpSocket::bind(bind_addr).map_err(|e| format!("SOCKET_ERROR: {e}"))?;
    let _ = sock.set_read_timeout(Some(timeout));
    let _ = sock.set_write_timeout(Some(timeout));

    let start = Instant::now();
    sock.send_to(&payload, target)
        .map_err(|e| format!("SEND_ERROR: {e}"))?;
    let mut buf = vec![0u8; cap];
    let (n, peer) = sock.recv_from(&mut buf).map_err(|e| {
        if matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock) {
            format!("TIMEOUT: UDP 等待响应超时 ({e})")
        } else {
            format!("RECV_ERROR: {e}")
        }
    })?;
    let rtt_ms = start.elapsed().as_millis() as u64;

    Ok(UdpExchangeResult {
        data_base64: BASE64.encode(&buf[..n]),
        peer_addr: peer.to_string(),
        rtt_ms,
    })
}

pub fn plugin_net_http_request(
    plugins_dir: &Path,
    plugin_id: &str,
    opts: HttpRequestOptions,
) -> Result<HttpResponseResult, String> {
    ensure_permission(plugins_dir, plugin_id, "net")?;
    let url = opts.url.trim();
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err("仅支持 http:// 或 https:// 请求地址".to_string());
    }
    let method = opts
        .method
        .as_deref()
        .unwrap_or("GET")
        .trim()
        .to_ascii_uppercase();
    let max_secs = (opts.timeout_ms.unwrap_or(10_000).clamp(500, 60_000) / 1000).max(1);

    let mut cmd = Command::new("curl.exe");
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.args([
        "-sS",
        "-L",
        "--max-time",
        &max_secs.to_string(),
        "--max-filesize",
        "2097152",
        "-X",
        &method,
        "-w",
        "\n__SIDEPOCKET_STATUS__%{http_code}",
    ]);
    if let Some(headers) = &opts.headers {
        for (k, v) in headers {
            if !k.contains('\r') && !k.contains('\n') && !v.contains('\r') && !v.contains('\n') {
                cmd.args(["-H", &format!("{k}: {v}")]);
            }
        }
    }
    if let Some(body) = &opts.body {
        cmd.args(["--data-raw", body]);
    }
    cmd.arg(url).stdout(Stdio::piped()).stderr(Stdio::piped());

    let out = cmd
        .output()
        .map_err(|e| format!("HTTP_ERROR: 调用请求器失败 ({e})"))?;
    let marker = b"\n__SIDEPOCKET_STATUS__";
    if let Some(pos) = out
        .stdout
        .windows(marker.len())
        .rposition(|w| w == marker)
    {
        let body_bytes = &out.stdout[..pos];
        let code_str = String::from_utf8_lossy(&out.stdout[pos + marker.len()..]);
        let status = code_str.trim().parse::<u16>().unwrap_or(0);
        if status == 0 && !out.status.success() {
            return Err(format!(
                "HTTP_ERROR: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        return Ok(HttpResponseResult {
            status,
            body_text: String::from_utf8_lossy(body_bytes).into_owned(),
            body_base64: BASE64.encode(body_bytes),
        });
    }
    Err(format!(
        "HTTP_ERROR: {}",
        String::from_utf8_lossy(&out.stderr).trim()
    ))
}

pub fn plugin_shell_exec(
    plugins_dir: &Path,
    plugin_id: &str,
    program: &str,
    args: Vec<String>,
    cwd: Option<String>,
    env: Option<HashMap<String, String>>,
    timeout_ms: Option<u64>,
) -> Result<ShellExecResult, String> {
    ensure_permission(plugins_dir, plugin_id, "shell")?;
    let prog = program.trim();
    if prog.is_empty() {
        return Err("要执行的程序名不能为空".to_string());
    }
    let timeout = Duration::from_millis(timeout_ms.unwrap_or(15_000).clamp(200, 60_000));

    let mut cmd = Command::new(prog);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.args(&args).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(dir) = cwd.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        cmd.current_dir(dir);
    }
    if let Some(vars) = env {
        cmd.envs(vars);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("启动命令「{prog}」失败: {e}"))?;

    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let out_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut p) = stdout_pipe {
            let _ = p.take(1_048_576).read_to_end(&mut buf);
        }
        String::from_utf8_lossy(&buf).into_owned()
    });
    let err_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut p) = stderr_pipe {
            let _ = p.take(1_048_576).read_to_end(&mut buf);
        }
        String::from_utf8_lossy(&buf).into_owned()
    });

    let start = Instant::now();
    let mut timed_out = false;
    let exit_code = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.code().unwrap_or(-1),
            Ok(None) => {
                if start.elapsed() >= timeout {
                    timed_out = true;
                    let _ = child.kill();
                    let _ = child.wait();
                    break -1;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => return Err(format!("等待命令执行失败: {e}")),
        }
    };

    let stdout = out_handle.join().unwrap_or_default();
    let stderr = err_handle.join().unwrap_or_default();
    Ok(ShellExecResult {
        exit_code,
        stdout,
        stderr,
        timed_out,
    })
}

pub fn plugin_shell_open(
    plugins_dir: &Path,
    plugin_id: &str,
    target: &str,
) -> Result<(), String> {
    ensure_permission(plugins_dir, plugin_id, "shell")?;
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return Err("打开目标不能为空".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("cmd")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["/C", "start", "", trimmed])
            .spawn()
            .map_err(|e| format!("打开目标失败: {e}"))?;
        return Ok(());
    }
    #[cfg(not(target_os = "windows"))]
    {
        Command::new("xdg-open")
            .arg(trimmed)
            .spawn()
            .map_err(|e| format!("打开目标失败: {e}"))?;
        Ok(())
    }
}

pub fn plugin_fs_read_text(
    plugins_dir: &Path,
    plugin_id: &str,
    path: &str,
) -> Result<String, String> {
    ensure_permission(plugins_dir, plugin_id, "fs")?;
    let p = Path::new(path.trim());
    let meta = fs::metadata(p).map_err(|e| format!("读取文件信息失败: {e}"))?;
    if meta.len() > 4 * 1024 * 1024 {
        return Err("文件超过 4 MB 文本读取上限".to_string());
    }
    fs::read_to_string(p).map_err(|e| format!("读取文本文件失败: {e}"))
}

pub fn plugin_fs_write_text(
    plugins_dir: &Path,
    plugin_id: &str,
    path: &str,
    content: &str,
) -> Result<(), String> {
    ensure_permission(plugins_dir, plugin_id, "fs")?;
    let p = Path::new(path.trim());
    if let Some(parent) = p.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {e}"))?;
        }
    }
    fs::write(p, content.as_bytes()).map_err(|e| format!("写入文件失败: {e}"))
}

pub fn plugin_fs_read_dir(
    plugins_dir: &Path,
    plugin_id: &str,
    path: &str,
) -> Result<Vec<PluginFsEntry>, String> {
    ensure_permission(plugins_dir, plugin_id, "fs")?;
    let entries = fs::read_dir(Path::new(path.trim())).map_err(|e| format!("读取目录失败: {e}"))?;
    let mut out = Vec::new();
    for entry in entries.flatten().take(500) {
        let p = entry.path();
        let meta = entry.metadata().ok();
        let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
        let size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let modified_ms = meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        out.push(PluginFsEntry {
            name: entry.file_name().to_string_lossy().into_owned(),
            path: p.to_string_lossy().into_owned(),
            is_dir,
            size_bytes,
            modified_ms,
        });
    }
    Ok(out)
}

pub fn plugin_fs_exists(
    plugins_dir: &Path,
    plugin_id: &str,
    path: &str,
) -> Result<bool, String> {
    ensure_permission(plugins_dir, plugin_id, "fs")?;
    Ok(Path::new(path.trim()).exists())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginSearchItem {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub tag: String,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub icon_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredPluginSearchItem {
    pub card_id: String,
    pub plugin_id: String,
    pub card_title: String,
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub tag: String,
    pub keywords: Vec<String>,
    pub icon: Option<String>,
    pub icon_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationBadge {
    pub label: String,
    #[serde(default)]
    pub color: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationField {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationAction {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub primary: bool,
    #[serde(default)]
    pub danger: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginNotificationPayload {
    #[serde(default)]
    pub id: Option<String>,
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub tone: Option<String>,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub image_url: Option<String>,
    #[serde(default)]
    pub badges: Vec<NotificationBadge>,
    #[serde(default)]
    pub fields: Vec<NotificationField>,
    #[serde(default)]
    pub progress: Option<f64>,
    #[serde(default)]
    pub rich_html: Option<String>,
    #[serde(default)]
    pub actions: Vec<NotificationAction>,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    #[serde(default)]
    pub sound: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DispatchedNotification {
    pub id: String,
    pub plugin_id: String,
    pub card_id: Option<String>,
    pub title: String,
    pub subtitle: String,
    pub body: String,
    pub tone: String,
    pub icon_url: Option<String>,
    pub image_url: Option<String>,
    pub badges: Vec<NotificationBadge>,
    pub fields: Vec<NotificationField>,
    pub progress: Option<f64>,
    pub rich_html: Option<String>,
    pub actions: Vec<NotificationAction>,
    pub duration_ms: u64,
    pub sound: String,
    pub created_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginPreviewPayload {
    pub kind: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub media_url: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub html: Option<String>,
    #[serde(default)]
    pub file_path: Option<String>,
    #[serde(default)]
    pub mime: Option<String>,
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
        assert_eq!(listed.len(), 1);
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

        let bundle = load_plugin_bundle(&plugins_dir, &[], "sample.stash").unwrap();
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

        // 临时插件仅声明 storage 权限，未声明 vault，应拒绝 vault 写入
        let no_vault_dir = plugins_dir.join("temp.no-vault");
        fs::create_dir_all(&no_vault_dir).unwrap();
        fs::write(
            no_vault_dir.join("manifest.json"),
            r#"{"id":"temp.no-vault","name":"No Vault","version":"1.0.0","entry":"index.js","permissions":["storage"]}"#,
        )
        .unwrap();
        fs::write(no_vault_dir.join("index.js"), "export function mount() {}").unwrap();

        let vault_attempt = plugin_vault_write_base64(
            &plugins_dir,
            root.to_str().unwrap(),
            "temp.no-vault",
            "test.txt",
            "SGVsbG8=",
        );
        assert!(vault_attempt.is_err());

        // sample.stash declares vault
        let ok_vault = plugin_vault_write_base64(
            &plugins_dir,
            root.to_str().unwrap(),
            "sample.stash",
            "memo.webm",
            "SGVsbG8=",
        );
        assert!(ok_vault.is_ok());
        let read_back = plugin_vault_read_base64(
            &plugins_dir,
            root.to_str().unwrap(),
            "sample.stash",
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
            "sample.stash",
            "card-1::items",
            serde_json::json!([{ "title": "Release" }]),
        )
        .unwrap();

        let got = plugin_storage_get(&storage, "sample.stash", "card-1::items")
            .unwrap()
            .unwrap();
        assert_eq!(got[0]["title"], "Release");

        plugin_storage_delete(&storage, "sample.stash", "card-1::items").unwrap();
        let after = plugin_storage_get(&storage, "sample.stash", "card-1::items").unwrap();
        assert!(after.is_none());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_dns_ipv4_and_srv_sorting_and_net_perm() {
        assert_eq!(ipv4_from_win32_dword(u32::from_le_bytes([127, 0, 0, 1])), "127.0.0.1");
        assert_eq!(ipv4_from_win32_dword(u32::from_le_bytes([192, 168, 1, 20])), "192.168.1.20");

        let mut recs = vec![
            DnsRecordResult {
                record_type: "SRV".into(),
                name: "_minecraft._tcp.example.com".into(),
                target: Some("b.example.com".into()),
                port: Some(25566),
                priority: Some(20),
                weight: Some(100),
                address: None,
                text: None,
                ttl: 60,
            },
            DnsRecordResult {
                record_type: "SRV".into(),
                name: "_minecraft._tcp.example.com".into(),
                target: Some("a-low-w.example.com".into()),
                port: Some(25565),
                priority: Some(10),
                weight: Some(10),
                address: None,
                text: None,
                ttl: 60,
            },
            DnsRecordResult {
                record_type: "SRV".into(),
                name: "_minecraft._tcp.example.com".into(),
                target: Some("a-high-w.example.com".into()),
                port: Some(25577),
                priority: Some(10),
                weight: Some(50),
                address: None,
                text: None,
                ttl: 60,
            },
        ];
        sort_dns_records(&mut recs);
        assert_eq!(recs[0].target.as_deref(), Some("a-high-w.example.com"));
        assert_eq!(recs[1].target.as_deref(), Some("a-low-w.example.com"));
        assert_eq!(recs[2].target.as_deref(), Some("b.example.com"));

        // 未声明 net/shell/fs 权限的插件必须被拒绝
        let root = temp_dir("ext-perms");
        let plugins_dir = root.join("plugins");
        let mut seeded_flag = false;
        let mut seeded_ids = Vec::new();
        seed_sample_plugins_if_needed(&plugins_dir, &mut seeded_flag, &mut seeded_ids);
        assert!(plugin_net_dns_query(&plugins_dir, "sample.stash", "example.com", "A").is_err());
        assert!(plugin_shell_exec(&plugins_dir, "sample.stash", "cmd", vec![], None, None, None).is_err());
        assert!(plugin_fs_exists(&plugins_dir, "sample.stash", "C:\\").is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_zip_export_import_and_notify_permission() {
        let root = temp_dir("zip-notify");
        let plugins_dir = root.join("plugins");
        let mut seeded_flag = false;
        let mut seeded_ids = Vec::new();
        seed_sample_plugins_if_needed(&plugins_dir, &mut seeded_flag, &mut seeded_ids);

        // notify permission enforcement
        assert!(ensure_plugin_permission(&plugins_dir, "sample.stash", "notify").is_ok());

        let no_notify_dir = plugins_dir.join("temp.no-notify");
        fs::create_dir_all(&no_notify_dir).unwrap();
        fs::write(
            no_notify_dir.join("manifest.json"),
            r#"{"id":"temp.no-notify","name":"No Notify","version":"1.0.0","entry":"index.js","permissions":["storage"]}"#,
        )
        .unwrap();
        fs::write(no_notify_dir.join("index.js"), "export function mount() {}").unwrap();
        assert!(ensure_plugin_permission(&plugins_dir, "temp.no-notify", "notify").is_err());

        // Export sample.stash as ZIP and inspect it (single top-level folder layout)
        let exported_zip = root.join("sample.stash.zip");
        let exported_manifest =
            export_plugin_to_zip(&plugins_dir, "sample.stash", &exported_zip).unwrap();
        assert_eq!(exported_manifest.id, "sample.stash");
        assert!(exported_zip.is_file());

        let preview = inspect_plugin_zip(&plugins_dir, &exported_zip).unwrap();
        assert_eq!(preview.manifest.id, "sample.stash");
        assert!(preview.already_installed);
        assert!(preview.cleanup_dir.is_some());
        cleanup_plugin_staging_dir(preview.cleanup_dir.as_deref());
        if let Some(cd) = &preview.cleanup_dir {
            assert!(!Path::new(cd).exists());
        }

        // Root-level manifest.json ZIP layout
        let root_zip = root.join("root-layout.zip");
        {
            let f = File::create(&root_zip).unwrap();
            let mut w = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            w.start_file("manifest.json", opts).unwrap();
            w.write_all(
                br#"{"id":"zip.root","name":"Root Zip","version":"1.2.0","entry":"index.js","permissions":[]}"#,
            )
            .unwrap();
            w.start_file("index.js", opts).unwrap();
            w.write_all(b"export default { mount() {} }").unwrap();
            w.finish().unwrap();
        }
        let root_preview = inspect_plugin_zip(&plugins_dir, &root_zip).unwrap();
        assert_eq!(root_preview.manifest.id, "zip.root");
        assert!(!root_preview.already_installed);
        cleanup_plugin_staging_dir(root_preview.cleanup_dir.as_deref());

        // Reject Zip Slip path traversal
        let slip_zip = root.join("slip.zip");
        {
            let f = File::create(&slip_zip).unwrap();
            let mut w = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            w.start_file("../evil.txt", opts).unwrap();
            w.write_all(b"evil").unwrap();
            w.finish().unwrap();
        }
        assert!(inspect_plugin_zip(&plugins_dir, &slip_zip).is_err());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_is_animated_image_bytes() {
        // Static WebP (RIFF....WEBP + VP8X without animation bit 0x02)
        let mut static_webp = Vec::new();
        static_webp.extend_from_slice(b"RIFF\x24\x00\x00\x00WEBP");
        static_webp.extend_from_slice(b"VP8X\x0a\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00");
        assert!(!is_animated_image_bytes(&static_webp));

        // Animated WebP (VP8X animation bit + ANIM chunk)
        let mut anim_webp = Vec::new();
        anim_webp.extend_from_slice(b"RIFF\x24\x00\x00\x00WEBP");
        anim_webp.extend_from_slice(b"VP8X\x0a\x00\x00\x00\x02\x00\x00\x00\x00\x00\x00\x00\x00\x00");
        assert!(is_animated_image_bytes(&anim_webp));

        // Static PNG (IHDR + IDAT)
        let mut static_png = Vec::new();
        static_png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        static_png.extend_from_slice(&0u32.to_be_bytes());
        static_png.extend_from_slice(b"IHDR\x00\x00\x00\x00");
        static_png.extend_from_slice(&0u32.to_be_bytes());
        static_png.extend_from_slice(b"IDAT\x00\x00\x00\x00");
        assert!(!is_animated_image_bytes(&static_png));

        // APNG (IHDR + acTL + IDAT)
        let mut anim_png = Vec::new();
        anim_png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        anim_png.extend_from_slice(&0u32.to_be_bytes());
        anim_png.extend_from_slice(b"IHDR\x00\x00\x00\x00");
        anim_png.extend_from_slice(&8u32.to_be_bytes());
        anim_png.extend_from_slice(b"acTL\x00\x00\x00\x02\x00\x00\x00\x00\x00\x00\x00\x00");
        anim_png.extend_from_slice(&0u32.to_be_bytes());
        anim_png.extend_from_slice(b"IDAT\x00\x00\x00\x00");
        assert!(is_animated_image_bytes(&anim_png));

        // Single-frame GIF vs multi-frame GIF
        let single_gif: Vec<u8> = vec![
            b'G', b'I', b'F', b'8', b'9', b'a', 1, 0, 1, 0, 0, 0, 0,
            0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 1, 0x44, 0, 0x3B,
        ];
        assert!(!is_animated_image_bytes(&single_gif));

        let multi_gif: Vec<u8> = vec![
            b'G', b'I', b'F', b'8', b'9', b'a', 1, 0, 1, 0, 0, 0, 0,
            0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 1, 0x44, 0,
            0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 1, 0x44, 0, 0x3B,
        ];
        assert!(is_animated_image_bytes(&multi_gif));
    }
}
