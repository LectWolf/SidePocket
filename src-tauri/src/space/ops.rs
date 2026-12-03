use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::storage::models::{
    CardInstance, DirectoryListing, FileEntry, IngestItemResult, IngestSummary, SearchableFile,
    WorkspaceData,
};

pub fn display_name_for_path(path: &Path, is_dir: bool) -> String {
    let raw = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    if is_dir {
        return raw;
    }
    let lower = raw.to_lowercase();
    if lower.ends_with(".lnk") && raw.len() > 4 {
        raw[..raw.len() - 4].to_string()
    } else if lower.ends_with(".url") && raw.len() > 4 {
        raw[..raw.len() - 4].to_string()
    } else {
        raw
    }
}

pub fn expand_user_vars(raw: &str) -> PathBuf {
    if raw.contains("%USERPROFILE%") {
        if let Some(home) = dirs::home_dir() {
            return PathBuf::from(raw.replace("%USERPROFILE%", &home.to_string_lossy()));
        }
    }
    PathBuf::from(raw)
}

pub fn resolve_card_base_dir(vault_path: &str, card: &CardInstance) -> Option<PathBuf> {
    match card.plugin_id.as_str() {
        "core.pocket-group" => {
            let dir = PathBuf::from(vault_path)
                .join(&card.space_id)
                .join(&card.id);
            let _ = fs::create_dir_all(&dir);
            Some(dir)
        }
        "core.folder-mirror" => {
            let target = card
                .config
                .get("targetPath")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if target.trim().is_empty() {
                None
            } else {
                Some(expand_user_vars(target.trim()))
            }
        }
        _ => None,
    }
}

pub fn resolve_card_target_dir(
    vault_path: &str,
    card: &CardInstance,
    sub_path: Option<&str>,
) -> Result<PathBuf, String> {
    let base = resolve_card_base_dir(vault_path, card)
        .ok_or_else(|| "当前卡片尚未绑定本地目录".to_string())?;
    let Some(sub) = sub_path.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(base);
    };

    let candidate = PathBuf::from(sub);
    // 防止路径越界：确保 sub_path 严格位于 base 之下，或是相对于 base 的子路径
    let resolved = if candidate.is_absolute() {
        candidate
    } else {
        let mut safe = base.clone();
        for comp in candidate.components() {
            if let Component::Normal(part) = comp {
                safe.push(part);
            }
        }
        safe
    };

    let base_norm = base.to_string_lossy().to_lowercase();
    let res_norm = resolved.to_string_lossy().to_lowercase();
    if res_norm == base_norm || res_norm.starts_with(&format!("{}\\", base_norm)) || res_norm.starts_with(&format!("{}/", base_norm)) {
        Ok(resolved)
    } else {
        Err("无效的子目录路径".to_string())
    }
}

pub fn list_directory(dir_path: &Path, sort_by: &str) -> DirectoryListing {
    if !dir_path.exists() || !dir_path.is_dir() {
        return DirectoryListing {
            dir_path: dir_path.to_string_lossy().into_owned(),
            exists: false,
            entries: Vec::new(),
        };
    }

    let mut entries = Vec::new();
    if let Ok(read_dir) = fs::read_dir(dir_path) {
        for item in read_dir.flatten() {
            let path = item.path();
            let file_name = item.file_name().to_string_lossy().into_owned();
            let lower = file_name.to_lowercase();
            if lower == "desktop.ini" || lower == "thumbs.db" || lower.starts_with("~$") {
                continue;
            }
            let Ok(meta) = item.metadata() else {
                continue;
            };
            let is_dir = meta.is_dir();
            let modified_ms = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let extension = if is_dir {
                String::new()
            } else {
                path.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_lowercase())
                    .unwrap_or_default()
            };

            entries.push(FileEntry {
                name: display_name_for_path(&path, is_dir),
                file_name,
                path: path.to_string_lossy().into_owned(),
                is_dir,
                extension,
                size_bytes: if is_dir { 0 } else { meta.len() },
                modified_ms,
            });
        }
    }

    entries.sort_by(|a, b| {
        b.is_dir.cmp(&a.is_dir).then_with(|| {
            if sort_by == "modified" {
                b.modified_ms.cmp(&a.modified_ms)
            } else {
                a.name.to_lowercase().cmp(&b.name.to_lowercase())
            }
        })
    });

    DirectoryListing {
        dir_path: dir_path.to_string_lossy().into_owned(),
        exists: true,
        entries,
    }
}

pub fn should_create_shortcut_for_exe(source: &Path) -> bool {
    let ext = source
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    if ext != "exe" {
        return false;
    }

    let full_lower = source.to_string_lossy().to_lowercase();
    if full_lower.contains("\\program files\\")
        || full_lower.contains("\\program files (x86)\\")
        || full_lower.contains("\\appdata\\local\\programs\\")
        || full_lower.contains("\\windows\\")
    {
        return true;
    }

    if let Some(parent) = source.parent() {
        if let Ok(siblings) = fs::read_dir(parent) {
            for entry in siblings.flatten() {
                if entry
                    .path()
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.eq_ignore_ascii_case("dll"))
                    .unwrap_or(false)
                {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(target_os = "windows")]
pub fn create_windows_shortcut(target_exe: &Path, dest_lnk: &Path) -> Result<(), String> {
    use windows::core::{Interface, HSTRING};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("初始化快捷方式组件失败: {}", e))?;

        link.SetPath(&HSTRING::from(target_exe))
            .map_err(|e| format!("设置快捷方式路径失败: {}", e))?;

        if let Some(parent) = target_exe.parent() {
            let _ = link.SetWorkingDirectory(&HSTRING::from(parent));
        }

        let persist: IPersistFile = link
            .cast()
            .map_err(|e| format!("获取 IPersistFile 失败: {}", e))?;
        persist
            .Save(&HSTRING::from(dest_lnk), true)
            .map_err(|e| format!("保存 .lnk 快捷方式失败: {}", e))?;
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn create_windows_shortcut(target_exe: &Path, dest_lnk: &Path) -> Result<(), String> {
    fs::write(dest_lnk, target_exe.to_string_lossy().as_bytes()).map_err(|e| e.to_string())
}

pub fn unique_dest_path(dir: &Path, file_name: &str, is_dir: bool) -> PathBuf {
    let candidate = dir.join(file_name);
    if !candidate.exists() {
        return candidate;
    }

    let (stem, ext) = if is_dir {
        (file_name.to_string(), String::new())
    } else {
        let p = Path::new(file_name);
        let s = p
            .file_stem()
            .map(|x| x.to_string_lossy().into_owned())
            .unwrap_or_else(|| file_name.to_string());
        let e = p
            .extension()
            .map(|x| format!(".{}", x.to_string_lossy()))
            .unwrap_or_default();
        (s, e)
    };

    for i in 2..1000 {
        let next = dir.join(format!("{} ({}){}", stem, i, ext));
        if !next.exists() {
            return next;
        }
    }
    dir.join(format!("{}-{}{}", stem, std::process::id(), ext))
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let src_child = entry.path();
        let dst_child = dst.join(entry.file_name());
        if src_child.is_dir() {
            copy_dir_recursive(&src_child, &dst_child)?;
        } else {
            fs::copy(&src_child, &dst_child).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn is_self_or_ancestor(src: &Path, target_dir: &Path) -> bool {
    let Ok(src_can) = fs::canonicalize(src) else {
        return false;
    };
    let Ok(dst_can) = fs::canonicalize(target_dir) else {
        return false;
    };
    dst_can == src_can || dst_can.starts_with(&src_can)
}

pub fn ingest_dropped_paths(
    target_dir: &Path,
    sources: Vec<String>,
    copy_mode: bool,
    conflict_policy: &str,
) -> IngestSummary {
    let _ = fs::create_dir_all(target_dir);
    let mut results = Vec::new();
    let mut conflicts = Vec::new();

    for raw in sources {
        let src = PathBuf::from(&raw);
        if !src.exists() {
            results.push(IngestItemResult {
                source_path: raw,
                dest_path: None,
                action: "error".to_string(),
                message: Some("源文件不存在".to_string()),
            });
            continue;
        }

        if src.is_dir() && is_self_or_ancestor(&src, target_dir) {
            results.push(IngestItemResult {
                source_path: raw,
                dest_path: None,
                action: "error".to_string(),
                message: Some("不能将文件夹拖入自身或子目录中".to_string()),
            });
            continue;
        }

        // 若拖入程序目录的 .exe，则自动创建 .lnk 快捷方式，保护原程序不崩溃
        if !copy_mode && should_create_shortcut_for_exe(&src) {
            let stem = src
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Shortcut".to_string());
            let lnk_name = format!("{}.lnk", stem);
            let initial_lnk = target_dir.join(&lnk_name);
            let final_lnk = if initial_lnk.exists() {
                match conflict_policy {
                    "ask" => {
                        conflicts.push(raw.clone());
                        results.push(IngestItemResult {
                            source_path: raw,
                            dest_path: None,
                            action: "conflict".to_string(),
                            message: Some(lnk_name),
                        });
                        continue;
                    }
                    "skip" => {
                        results.push(IngestItemResult {
                            source_path: raw,
                            dest_path: None,
                            action: "skipped".to_string(),
                            message: None,
                        });
                        continue;
                    }
                    "overwrite" => {
                        let _ = trash::delete(&initial_lnk);
                        initial_lnk
                    }
                    _ => unique_dest_path(target_dir, &lnk_name, false),
                }
            } else {
                initial_lnk
            };

            match create_windows_shortcut(&src, &final_lnk) {
                Ok(()) => results.push(IngestItemResult {
                    source_path: raw,
                    dest_path: Some(final_lnk.to_string_lossy().into_owned()),
                    action: "shortcut".to_string(),
                    message: Some("已为程序创建快捷方式以保护原安装目录".to_string()),
                }),
                Err(err) => results.push(IngestItemResult {
                    source_path: raw,
                    dest_path: None,
                    action: "error".to_string(),
                    message: Some(err),
                }),
            }
            continue;
        }

        let Some(file_name_os) = src.file_name() else {
            continue;
        };
        let file_name = file_name_os.to_string_lossy().into_owned();
        let initial_dest = target_dir.join(&file_name);

        // 拖回自己所在目录时跳过
        if let (Ok(sc), Ok(dc)) = (fs::canonicalize(&src), fs::canonicalize(target_dir)) {
            if sc.parent() == Some(dc.as_path()) && !copy_mode {
                results.push(IngestItemResult {
                    source_path: raw,
                    dest_path: Some(sc.to_string_lossy().into_owned()),
                    action: "skipped".to_string(),
                    message: None,
                });
                continue;
            }
        }

        let final_dest = if initial_dest.exists() {
            match conflict_policy {
                "ask" => {
                    conflicts.push(raw.clone());
                    results.push(IngestItemResult {
                        source_path: raw,
                        dest_path: None,
                        action: "conflict".to_string(),
                        message: Some(file_name),
                    });
                    continue;
                }
                "skip" => {
                    results.push(IngestItemResult {
                        source_path: raw,
                        dest_path: None,
                        action: "skipped".to_string(),
                        message: None,
                    });
                    continue;
                }
                "overwrite" => {
                    let _ = trash::delete(&initial_dest);
                    initial_dest
                }
                _ => unique_dest_path(target_dir, &file_name, src.is_dir()),
            }
        } else {
            initial_dest
        };

        let op_res = if copy_mode {
            if src.is_dir() {
                copy_dir_recursive(&src, &final_dest).map(|_| "copied")
            } else {
                fs::copy(&src, &final_dest)
                    .map(|_| "copied")
                    .map_err(|e| e.to_string())
            }
        } else {
            match fs::rename(&src, &final_dest) {
                Ok(()) => Ok("moved"),
                Err(_) => {
                    // 跨盘符移动回退：先复制再将原文件安全移除
                    if src.is_dir() {
                        copy_dir_recursive(&src, &final_dest)
                            .and_then(|_| fs::remove_dir_all(&src).map_err(|e| e.to_string()))
                            .map(|_| "moved")
                    } else {
                        fs::copy(&src, &final_dest)
                            .and_then(|_| fs::remove_file(&src))
                            .map(|_| "moved")
                            .map_err(|e| e.to_string())
                    }
                }
            }
        };

        match op_res {
            Ok(action) => results.push(IngestItemResult {
                source_path: raw,
                dest_path: Some(final_dest.to_string_lossy().into_owned()),
                action: action.to_string(),
                message: None,
            }),
            Err(err) => results.push(IngestItemResult {
                source_path: raw,
                dest_path: None,
                action: "error".to_string(),
                message: Some(err),
            }),
        }
    }

    IngestSummary { results, conflicts }
}

#[cfg(target_os = "windows")]
pub fn open_path(path: &Path, as_admin: bool) -> Result<(), String> {
    use windows::core::HSTRING;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    if !path.exists() {
        return Err("目标路径不存在或已被移动".to_string());
    }

    let verb = if as_admin {
        HSTRING::from("runas")
    } else {
        HSTRING::from("open")
    };
    let file = HSTRING::from(path);
    let res = unsafe { ShellExecuteW(None, &verb, &file, None, None, SW_SHOWNORMAL) };
    if (res.0 as isize) <= 32 {
        return Err("无法打开该文件或应用".to_string());
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn open_path(_path: &Path, _as_admin: bool) -> Result<(), String> {
    Ok(())
}

#[cfg(target_os = "windows")]
pub fn reveal_in_explorer(path: &Path) -> Result<(), String> {
    use std::process::Command;
    if path.is_dir() {
        Command::new("explorer.exe")
            .arg(path)
            .spawn()
            .map_err(|e| e.to_string())?;
    } else {
        let arg = format!("/select,{}", path.to_string_lossy());
        Command::new("explorer.exe")
            .arg(arg)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn reveal_in_explorer(_path: &Path) -> Result<(), String> {
    Ok(())
}

fn validate_filename(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("名称不能为空".to_string());
    }
    let bad = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
    if trimmed.chars().any(|c| bad.contains(&c)) {
        return Err("名称不能包含 \\ / : * ? \" < > | 等非法字符".to_string());
    }
    Ok(trimmed.to_string())
}

pub fn create_subfolder(parent_dir: &Path, name: &str) -> Result<String, String> {
    let clean = validate_filename(name)?;
    fs::create_dir_all(parent_dir).map_err(|e| e.to_string())?;
    let target = unique_dest_path(parent_dir, &clean, true);
    fs::create_dir_all(&target).map_err(|e| e.to_string())?;
    Ok(target.to_string_lossy().into_owned())
}

pub fn rename_entry(path: &Path, new_name: &str) -> Result<String, String> {
    if !path.exists() {
        return Err("文件不存在".to_string());
    }
    let clean = validate_filename(new_name)?;
    let parent = path.parent().ok_or_else(|| "无法获取父目录".to_string())?;
    let dest = parent.join(&clean);
    if dest.exists() {
        return Err("目标目录已存在同名文件或文件夹".to_string());
    }
    fs::rename(path, &dest).map_err(|e| format!("重命名失败: {}", e))?;
    Ok(dest.to_string_lossy().into_owned())
}

pub fn trash_entry(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err("目标已不存在".to_string());
    }
    trash::delete(path).map_err(|e| format!("移入回收站失败: {}", e))
}

#[cfg(target_os = "windows")]
pub fn restore_trashed_entry(original_path: &Path) -> Result<(), String> {
    let target_norm = original_path.to_string_lossy().to_lowercase();
    let items = trash::os_limited::list()
        .map_err(|e| format!("读取系统回收站失败: {}", e))?;

    let matched = items
        .into_iter()
        .filter(|item| item.original_path().to_string_lossy().to_lowercase() == target_norm)
        .max_by_key(|item| item.time_deleted);

    let Some(item) = matched else {
        return Err("回收站中未找到该文件，可能已被清空或手动还原".to_string());
    };

    trash::os_limited::restore_all([item])
        .map_err(|e| format!("从回收站还原失败: {}", e))
}

#[cfg(not(target_os = "windows"))]
pub fn restore_trashed_entry(_original_path: &Path) -> Result<(), String> {
    Err("当前平台暂不支持自动从回收站还原".to_string())
}

fn is_ignored_search_dir(name: &str) -> bool {
    matches!(
        name.to_lowercase().as_str(),
        ".git" | "node_modules" | "target" | ".venv" | "$recycle.bin" | "system volume information"
    )
}

pub fn collect_searchable_files(
    vault_path: &str,
    workspace: &WorkspaceData,
) -> Vec<SearchableFile> {
    let mut results = Vec::new();
    let mut seen_paths = HashSet::<String>::new();
    const LIMIT: usize = 600;

    for card in &workspace.cards {
        if card.plugin_id != "core.pocket-group" && card.plugin_id != "core.folder-mirror" {
            continue;
        }
        let Some(base_dir) = resolve_card_base_dir(vault_path, card) else {
            continue;
        };
        if !base_dir.exists() || !base_dir.is_dir() {
            continue;
        }

        // 将映射目录 / 托管空间本身也纳入搜索，搜到卡片名或目录名即可直接打开文件夹
        let base_str = base_dir.to_string_lossy().into_owned();
        if seen_paths.insert(base_str.to_lowercase()) {
            results.push(SearchableFile {
                name: card.title.clone(),
                path: base_str,
                is_dir: true,
                card_id: card.id.clone(),
                card_title: if card.plugin_id == "core.folder-mirror" {
                    "目录映射".to_string()
                } else {
                    "托管空间".to_string()
                },
                space_id: card.space_id.clone(),
            });
            if results.len() >= LIMIT {
                return results;
            }
        }

        let level1 = list_directory(&base_dir, "name");
        for entry in level1.entries {
            if seen_paths.insert(entry.path.to_lowercase()) {
                results.push(SearchableFile {
                    name: entry.name.clone(),
                    path: entry.path.clone(),
                    is_dir: entry.is_dir,
                    card_id: card.id.clone(),
                    card_title: card.title.clone(),
                    space_id: card.space_id.clone(),
                });
                if results.len() >= LIMIT {
                    return results;
                }
            }

            if entry.is_dir && !is_ignored_search_dir(&entry.file_name) {
                let sub = list_directory(Path::new(&entry.path), "name");
                for child in sub.entries {
                    if seen_paths.insert(child.path.to_lowercase()) {
                        results.push(SearchableFile {
                            name: child.name,
                            path: child.path,
                            is_dir: child.is_dir,
                            card_id: card.id.clone(),
                            card_title: format!("{} / {}", card.title, entry.name),
                            space_id: card.space_id.clone(),
                        });
                        if results.len() >= LIMIT {
                            return results;
                        }
                    }
                }
            }
        }
    }

    results
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("sp-space-test-{}-{}", tag, ts));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_unique_dest_path_numbering() {
        let dir = temp_dir("unique");
        fs::write(dir.join("note.txt"), b"hello").unwrap();
        let next = unique_dest_path(&dir, "note.txt", false);
        assert_eq!(next.file_name().unwrap().to_string_lossy(), "note (2).txt");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn test_exe_safeguard_detects_program_files_and_dll_siblings() {
        assert!(should_create_shortcut_for_exe(Path::new(
            r"C:\Program Files\MyApp\app.exe"
        )));

        let dir = temp_dir("exe-dll");
        let exe = dir.join("tool.exe");
        let dll = dir.join("helper.dll");
        fs::write(&exe, b"mz").unwrap();
        fs::write(&dll, b"dll").unwrap();
        assert!(should_create_shortcut_for_exe(&exe));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn test_ingest_move_copy_and_conflict() {
        let root = temp_dir("ingest");
        let src_dir = root.join("src");
        let dst_dir = root.join("dst");
        fs::create_dir_all(&src_dir).unwrap();
        fs::create_dir_all(&dst_dir).unwrap();

        let file_a = src_dir.join("a.txt");
        fs::write(&file_a, b"alpha").unwrap();
        let sum1 = ingest_dropped_paths(
            &dst_dir,
            vec![file_a.to_string_lossy().into_owned()],
            true,
            "ask",
        );
        assert!(sum1.conflicts.is_empty());
        assert_eq!(sum1.results[0].action, "copied");
        assert!(file_a.exists());
        assert!(dst_dir.join("a.txt").exists());

        // 同名文件再次拖入时，ask 模式返回冲突
        let sum2 = ingest_dropped_paths(
            &dst_dir,
            vec![file_a.to_string_lossy().into_owned()],
            false,
            "ask",
        );
        assert_eq!(sum2.conflicts.len(), 1);
        assert!(file_a.exists());

        // rename 模式自动编号并移动
        let sum3 = ingest_dropped_paths(
            &dst_dir,
            vec![file_a.to_string_lossy().into_owned()],
            false,
            "rename",
        );
        assert_eq!(sum3.results[0].action, "moved");
        assert!(!file_a.exists());
        assert!(dst_dir.join("a (2).txt").exists());

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn test_collect_searchable_files_includes_mirror_root_and_subfolders() {
        let root = temp_dir("search-deep");
        let mirror_dir = root.join("MirrorProjects");
        let sub_dir = mirror_dir.join("SubApp");
        fs::create_dir_all(&sub_dir).unwrap();
        fs::write(sub_dir.join("launch.bat"), b"echo hi").unwrap();

        let ws = WorkspaceData {
            schema_version: 1,
            active_space_id: "common".to_string(),
            spaces: vec![],
            cards: vec![CardInstance {
                id: "c1".to_string(),
                space_id: "common".to_string(),
                plugin_id: "core.folder-mirror".to_string(),
                title: "我的映射项目".to_string(),
                view_mode: "grid".to_string(),
                collapsed: false,
                config: serde_json::json!({ "targetPath": mirror_dir.to_string_lossy().into_owned() }),
            }],
        };

        let found = collect_searchable_files("", &ws);
        assert!(found.iter().any(|f| f.name == "我的映射项目" && f.is_dir));
        assert!(found.iter().any(|f| f.name == "SubApp" && f.is_dir));
        assert!(found.iter().any(|f| f.name.contains("launch") && !f.is_dir));

        let _ = fs::remove_dir_all(root);
    }
}
