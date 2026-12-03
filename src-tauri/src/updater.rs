use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

use crate::storage::models::UpdateChannel;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CURRENT_VERSION: &str = env!("SIDEPOCKET_APP_VERSION");
const CURRENT_GIT_SHA: &str = env!("SIDEPOCKET_GIT_SHA");
const CURRENT_BUILD_CHANNEL: &str = env!("SIDEPOCKET_BUILD_CHANNEL");
const CURRENT_BUILD_TIME: &str = env!("SIDEPOCKET_BUILD_TIME");

const DEFAULT_CDN_SOURCES: [(&str, &str); 5] = [
    (
        "Gcore jsDelivr",
        "https://gcore.jsdelivr.net/gh/LectWolf/SidePocket@main/update.json",
    ),
    (
        "GitHub 镜像源",
        "https://gh-proxy.com/https://raw.githubusercontent.com/LectWolf/SidePocket/main/update.json",
    ),
    (
        "jsDelivr CDN",
        "https://cdn.jsdelivr.net/gh/LectWolf/SidePocket@main/update.json",
    ),
    (
        "Fastly jsDelivr",
        "https://fastly.jsdelivr.net/gh/LectWolf/SidePocket@main/update.json",
    ),
    (
        "GitHub Raw",
        "https://raw.githubusercontent.com/LectWolf/SidePocket/main/update.json",
    ),
];
const MULTI_SOURCE_GRACE_MS: u64 = 1_800;
const GITHUB_RELEASES_API: &str = "https://api.github.com/repos/LectWolf/SidePocket/releases?per_page=10";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManifestAsset {
    #[serde(default)]
    name: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    sha256: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    mirrors: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChannelManifest {
    #[serde(default)]
    version: String,
    #[serde(default)]
    tag: String,
    #[serde(default)]
    commit: String,
    #[serde(default)]
    published_at: String,
    #[serde(default)]
    published_ts: u64,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    release_url: String,
    installer: Option<ManifestAsset>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RootUpdateManifest {
    stable: Option<ChannelManifest>,
    preview: Option<ChannelManifest>,
    // 兼容单通道自定义清单格式
    #[serde(default)]
    version: String,
    #[serde(default)]
    tag: String,
    #[serde(default)]
    commit: String,
    #[serde(default)]
    published_at: String,
    #[serde(default)]
    published_ts: u64,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    release_url: String,
    installer: Option<ManifestAsset>,
}

#[derive(Debug, Clone, Deserialize)]
struct GhReleaseAsset {
    name: String,
    size: u64,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct GhReleaseItem {
    tag_name: String,
    #[serde(default)]
    name: String,
    prerelease: bool,
    draft: bool,
    html_url: String,
    #[serde(default)]
    published_at: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    assets: Vec<GhReleaseAsset>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub current_git_sha: String,
    pub current_channel: String,
    pub latest_version: String,
    pub latest_tag: String,
    pub latest_commit: String,
    pub has_update: bool,
    pub is_prerelease: bool,
    pub source_name: String,
    pub source_url: String,
    pub published_at: String,
    pub notes: String,
    pub release_url: String,
    pub installer_name: String,
    pub installer_size: u64,
    pub installer_sha256: String,
    pub installer_url: String,
    pub installer_mirrors: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgressEvent {
    pub stage: String,
    pub percent: u8,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub source_label: String,
}

fn parse_version_tuple(raw: &str) -> Vec<u64> {
    let clean = raw
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()
        .unwrap_or("0");
    clean
        .split('.')
        .map(|part| part.trim().parse::<u64>().unwrap_or(0))
        .collect()
}

pub fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let pa = parse_version_tuple(a);
    let pb = parse_version_tuple(b);
    let len = pa.len().max(pb.len());
    for i in 0..len {
        let va = *pa.get(i).unwrap_or(&0);
        let vb = *pb.get(i).unwrap_or(&0);
        match va.cmp(&vb) {
            std::cmp::Ordering::Equal => continue,
            ord => return ord,
        }
    }
    std::cmp::Ordering::Equal
}

fn is_four_part_version(raw: &str) -> bool {
    parse_version_tuple(raw).len() >= 4
}

fn compare_base_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let pa = parse_version_tuple(a);
    let pb = parse_version_tuple(b);
    for i in 0..3 {
        let va = *pa.get(i).unwrap_or(&0);
        let vb = *pb.get(i).unwrap_or(&0);
        match va.cmp(&vb) {
            std::cmp::Ordering::Equal => continue,
            ord => return ord,
        }
    }
    std::cmp::Ordering::Equal
}

fn extract_dotted_version(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            let mut j = i;
            while j < bytes.len() && (bytes[j].is_ascii_digit() || bytes[j] == b'.') {
                j += 1;
            }
            let cand = text[start..j].trim_matches('.');
            let parts: Vec<&str> = cand.split('.').collect();
            if parts.len() >= 3 && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) {
                return Some(parts.join("."));
            }
            i = j;
        } else {
            i += 1;
        }
    }
    None
}

pub fn extract_version_from_release(tag: &str, name: &str, asset_name: &str) -> String {
    let stripped_tag = tag.trim().trim_start_matches(['v', 'V']);
    if stripped_tag
        .chars()
        .next()
        .map(|c| c.is_ascii_digit())
        .unwrap_or(false)
    {
        return stripped_tag.to_string();
    }
    if let Some(v) = extract_dotted_version(name) {
        return v;
    }
    if let Some(v) = extract_dotted_version(asset_name) {
        return v;
    }
    stripped_tag.to_string()
}

#[cfg(test)]
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    compare_versions(latest, current) == std::cmp::Ordering::Greater
}

pub fn evaluate_has_update(
    channel: UpdateChannel,
    cur_ver: &str,
    cur_sha: &str,
    cur_build_channel: &str,
    cur_build_ts: u64,
    latest_ver: &str,
    latest_commit: &str,
    latest_ts: u64,
    latest_is_prerelease: bool,
) -> bool {
    let ver_cmp = compare_versions(latest_ver, cur_ver);
    match channel {
        UpdateChannel::Stable => {
            if ver_cmp == std::cmp::Ordering::Greater {
                return true;
            }
            // 用户从四段/预览版切回稳定版且稳定版主次修订号 >= 当前基础版本号时，允许切回正式版
            cur_build_channel.eq_ignore_ascii_case("preview")
                && !latest_is_prerelease
                && compare_base_versions(latest_ver, cur_ver) != std::cmp::Ordering::Less
        }
        UpdateChannel::Preview => {
            if ver_cmp == std::cmp::Ordering::Greater {
                return true;
            }
            if ver_cmp != std::cmp::Ordering::Equal {
                return false;
            }
            let commit_differs = !latest_commit.trim().is_empty()
                && !latest_commit.eq_ignore_ascii_case(cur_sha.trim());
            if cur_build_channel.eq_ignore_ascii_case("preview") {
                commit_differs && (latest_ts == 0 || cur_build_ts == 0 || latest_ts > cur_build_ts)
            } else {
                // 从稳定版切换至预览版时，若有不同 commit 或更新构建则提示可升至最新预览版
                commit_differs
            }
        }
    }
}

fn pick_channel_manifest(
    json_str: &str,
    channel: UpdateChannel,
) -> Option<(ChannelManifest, bool)> {
    let root: RootUpdateManifest = serde_json::from_str(json_str).ok()?;
    if root.stable.is_some() || root.preview.is_some() {
        return match channel {
            UpdateChannel::Stable => root.stable.map(|m| (m, false)),
            UpdateChannel::Preview => {
                if let Some(prev) = root.preview {
                    let is_pre = is_four_part_version(&prev.version)
                        || prev.tag.contains("preview")
                        || prev.version.contains("preview");
                    Some((prev, is_pre))
                } else {
                    root.stable.map(|m| (m, false))
                }
            }
        };
    }

    if !root.version.trim().is_empty() {
        let is_pre =
            channel == UpdateChannel::Preview || is_four_part_version(&root.version);
        let m = ChannelManifest {
            version: root.version,
            tag: root.tag,
            commit: root.commit,
            published_at: root.published_at,
            published_ts: root.published_ts,
            notes: root.notes,
            release_url: root.release_url,
            installer: root.installer,
        };
        return Some((m, is_pre));
    }
    None
}

#[derive(Debug, Clone)]
struct ManifestCandidate {
    priority_idx: usize,
    source_name: String,
    source_url: String,
    manifest: ChannelManifest,
    is_prerelease: bool,
}

fn select_freshest_candidate(candidates: Vec<ManifestCandidate>) -> Option<ManifestCandidate> {
    candidates.into_iter().max_by(|a, b| {
        compare_versions(&a.manifest.version, &b.manifest.version)
            .then_with(|| a.manifest.published_ts.cmp(&b.manifest.published_ts))
            .then_with(|| b.priority_idx.cmp(&a.priority_idx))
    })
}

fn curl_fetch_text(url: &str, timeout_secs: u64) -> Result<String, String> {
    let output = Command::new("curl.exe")
        .args([
            "-fsSL",
            "--connect-timeout",
            "5",
            "--max-time",
            &timeout_secs.to_string(),
            "-H",
            "Accept: application/json",
            "-H",
            "User-Agent: SidePocket-Updater/0.1",
            url,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("无法调用系统 curl.exe: {e}"))?;

    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(format!("请求 {url} 失败: {}", err.trim()));
    }
    String::from_utf8(output.stdout).map_err(|e| format!("响应编码无效: {e}"))
}

fn build_result_from_manifest(
    manifest: ChannelManifest,
    is_prerelease: bool,
    channel: UpdateChannel,
    source_name: &str,
    source_url: &str,
) -> UpdateCheckResult {
    let cur_ts = CURRENT_BUILD_TIME.parse::<u64>().unwrap_or(0);
    let has_update = evaluate_has_update(
        channel,
        CURRENT_VERSION,
        CURRENT_GIT_SHA,
        CURRENT_BUILD_CHANNEL,
        cur_ts,
        &manifest.version,
        &manifest.commit,
        manifest.published_ts,
        is_prerelease,
    );

    let inst = manifest.installer.unwrap_or(ManifestAsset {
        name: String::new(),
        size: 0,
        sha256: String::new(),
        url: String::new(),
        mirrors: Vec::new(),
    });

    UpdateCheckResult {
        current_version: CURRENT_VERSION.to_string(),
        current_git_sha: CURRENT_GIT_SHA.to_string(),
        current_channel: CURRENT_BUILD_CHANNEL.to_string(),
        latest_version: manifest.version,
        latest_tag: manifest.tag,
        latest_commit: manifest.commit,
        has_update,
        is_prerelease,
        source_name: source_name.to_string(),
        source_url: source_url.to_string(),
        published_at: manifest.published_at,
        notes: manifest.notes,
        release_url: manifest.release_url,
        installer_name: inst.name,
        installer_size: inst.size,
        installer_sha256: inst.sha256,
        installer_url: inst.url,
        installer_mirrors: inst.mirrors,
    }
}

pub fn check_for_updates(
    channel: UpdateChannel,
    custom_cdn_url: &str,
) -> Result<UpdateCheckResult, String> {
    let mut errors: Vec<String> = Vec::new();
    let trimmed_custom = custom_cdn_url.trim();
    if !trimmed_custom.is_empty() {
        match curl_fetch_text(trimmed_custom, 10) {
            Ok(body) => {
                if let Some((manifest, is_pre)) = pick_channel_manifest(&body, channel) {
                    return Ok(build_result_from_manifest(
                        manifest,
                        is_pre,
                        channel,
                        "自定义更新源",
                        trimmed_custom,
                    ));
                }
                errors.push("自定义更新源: 清单 JSON 格式不匹配".to_string());
            }
            Err(err) => errors.push(err),
        }
    }

    // 并发拉取全部内置镜像/CDN 源，取版本号最新且 publishedTs 最高的一份，避免被滞后缓存误判
    let (tx, rx) = std::sync::mpsc::channel::<Result<ManifestCandidate, String>>();
    let total_sources = DEFAULT_CDN_SOURCES.len();
    for (idx, (name, url)) in DEFAULT_CDN_SOURCES.iter().enumerate() {
        let tx = tx.clone();
        let name = (*name).to_string();
        let url = (*url).to_string();
        std::thread::spawn(move || {
            let outcome = match curl_fetch_text(&url, 7) {
                Ok(body) => {
                    if let Some((manifest, is_pre)) = pick_channel_manifest(&body, channel) {
                        Ok(ManifestCandidate {
                            priority_idx: idx,
                            source_name: name,
                            source_url: url,
                            manifest,
                            is_prerelease: is_pre,
                        })
                    } else {
                        Err(format!("{name}: 清单 JSON 格式不匹配"))
                    }
                }
                Err(err) => Err(err),
            };
            let _ = tx.send(outcome);
        });
    }
    drop(tx);

    let mut candidates: Vec<ManifestCandidate> = Vec::new();
    let mut received = 0usize;
    let mut grace_deadline: Option<Instant> = None;

    while received < total_sources {
        let msg = if let Some(deadline) = grace_deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            match rx.recv_timeout(remaining) {
                Ok(m) => m,
                Err(_) => break,
            }
        } else {
            match rx.recv() {
                Ok(m) => m,
                Err(_) => break,
            }
        };
        received += 1;
        match msg {
            Ok(cand) => {
                candidates.push(cand);
                if grace_deadline.is_none() {
                    grace_deadline = Some(Instant::now() + Duration::from_millis(MULTI_SOURCE_GRACE_MS));
                }
            }
            Err(err) => errors.push(err),
        }
    }

    if let Some(best) = select_freshest_candidate(candidates) {
        return Ok(build_result_from_manifest(
            best.manifest,
            best.is_prerelease,
            channel,
            &best.source_name,
            &best.source_url,
        ));
    }

    // 最终兜底：直连 GitHub Releases API
    let body = curl_fetch_text(GITHUB_RELEASES_API, 12).map_err(|e| {
        format!(
            "全部 CDN 更新源均不可达，且 GitHub API 回退失败：{e}（详情：{}）",
            errors.join(" | ")
        )
    })?;

    let releases: Vec<GhReleaseItem> =
        serde_json::from_str(&body).map_err(|e| format!("解析 GitHub Releases 失败: {e}"))?;

    let picked = releases
        .into_iter()
        .find(|r| !r.draft && (channel == UpdateChannel::Preview || !r.prerelease))
        .ok_or_else(|| "GitHub Releases 暂无可用版本".to_string())?;

    let setup_asset = picked
        .assets
        .iter()
        .find(|a| a.name.to_ascii_lowercase().ends_with("-x64.exe"))
        .or_else(|| {
            picked
                .assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
        });

    let asset_name_for_ver = setup_asset.map(|a| a.name.as_str()).unwrap_or("");
    let latest_version =
        extract_version_from_release(&picked.tag_name, &picked.name, asset_name_for_ver);
    let cur_ts = CURRENT_BUILD_TIME.parse::<u64>().unwrap_or(0);
    let has_update = evaluate_has_update(
        channel,
        CURRENT_VERSION,
        CURRENT_GIT_SHA,
        CURRENT_BUILD_CHANNEL,
        cur_ts,
        &latest_version,
        "",
        0,
        picked.prerelease,
    );

    let (installer_name, installer_size, installer_sha256, installer_url) = match setup_asset {
        Some(a) => (
            a.name.clone(),
            a.size,
            a.digest
                .as_deref()
                .unwrap_or("")
                .trim_start_matches("sha256:")
                .to_string(),
            a.browser_download_url.clone(),
        ),
        None => (String::new(), 0, String::new(), String::new()),
    };

    Ok(UpdateCheckResult {
        current_version: CURRENT_VERSION.to_string(),
        current_git_sha: CURRENT_GIT_SHA.to_string(),
        current_channel: CURRENT_BUILD_CHANNEL.to_string(),
        latest_version,
        latest_tag: picked.tag_name,
        latest_commit: String::new(),
        has_update,
        is_prerelease: picked.prerelease,
        source_name: "GitHub Releases".to_string(),
        source_url: GITHUB_RELEASES_API.to_string(),
        published_at: picked.published_at,
        notes: picked.body,
        release_url: picked.html_url,
        installer_name,
        installer_size,
        installer_sha256,
        installer_url,
        installer_mirrors: Vec::new(),
    })
}

fn emit_progress(
    app: &AppHandle,
    stage: &str,
    percent: u8,
    downloaded_bytes: u64,
    total_bytes: u64,
    source_label: &str,
) {
    let _ = app.emit(
        "updater:progress",
        UpdateProgressEvent {
            stage: stage.to_string(),
            percent,
            downloaded_bytes,
            total_bytes,
            source_label: source_label.to_string(),
        },
    );
}

fn download_with_progress(
    app: &AppHandle,
    url: &str,
    source_label: &str,
    dest_path: &PathBuf,
    expected_size: u64,
    expected_sha256: &str,
) -> Result<(), String> {
    let part_path = dest_path.with_extension("exe.part");
    let _ = fs::remove_file(&part_path);

    let mut child = Command::new("curl.exe")
        .args([
            "-fsSL",
            "--connect-timeout",
            "8",
            "--max-time",
            "240",
            "-H",
            "User-Agent: SidePocket-Updater/0.1",
            url,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("启动下载进程失败: {e}"))?;

    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| "无法读取下载流".to_string())?;
    let mut out_file =
        File::create(&part_path).map_err(|e| format!("创建临时安装包失败: {e}"))?;

    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now();

    emit_progress(app, "downloading", 1, 0, expected_size, source_label);

    loop {
        let n = stdout
            .read(&mut buf)
            .map_err(|e| format!("读取下载数据失败: {e}"))?;
        if n == 0 {
            break;
        }
        out_file
            .write_all(&buf[..n])
            .map_err(|e| format!("写入安装包失败: {e}"))?;
        hasher.update(&buf[..n]);
        downloaded += n as u64;

        if last_emit.elapsed().as_millis() >= 90 {
            let pct = if expected_size > 0 {
                ((downloaded as f64 / expected_size as f64) * 95.0)
                    .round()
                    .clamp(1.0, 95.0) as u8
            } else {
                50
            };
            emit_progress(app, "downloading", pct, downloaded, expected_size, source_label);
            last_emit = Instant::now();
        }
    }
    drop(out_file);

    let status = child.wait().map_err(|e| format!("等待下载完成失败: {e}"))?;
    if !status.success() || downloaded < 65_536 {
        let _ = fs::remove_file(&part_path);
        return Err(format!("{source_label} 下载中断或文件无效"));
    }

    emit_progress(app, "verifying", 97, downloaded, expected_size.max(downloaded), source_label);
    let actual_hex: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect();

    let clean_expected = expected_sha256.trim().trim_start_matches("sha256:");
    if !clean_expected.is_empty() && !actual_hex.eq_ignore_ascii_case(clean_expected) {
        let _ = fs::remove_file(&part_path);
        return Err(format!(
            "SHA-256 校验未通过（期望 {clean_expected}，实际 {actual_hex}）"
        ));
    }

    let _ = fs::remove_file(dest_path);
    fs::rename(&part_path, dest_path).map_err(|e| format!("保存安装包失败: {e}"))?;
    Ok(())
}

pub fn download_and_install_update(
    app: &AppHandle,
    installer_url: String,
    mirrors: Vec<String>,
    file_name: String,
    expected_sha256: String,
    expected_size: u64,
) -> Result<(), String> {
    let safe_name = if file_name.trim().is_empty() {
        "SidePocket-Update-Setup.exe"
    } else {
        file_name.trim()
    };
    let dest_path = std::env::temp_dir().join(safe_name);

    let mut candidates: Vec<(String, String)> = Vec::new();
    for m in mirrors {
        let t = m.trim();
        if !t.is_empty() {
            let label = if t.contains("jsdelivr") {
                "CDN 镜像"
            } else {
                "加速镜像"
            };
            candidates.push((label.to_string(), t.to_string()));
        }
    }
    if !installer_url.trim().is_empty() {
        candidates.push(("GitHub 直链".to_string(), installer_url.trim().to_string()));
    }

    if candidates.is_empty() {
        return Err("更新清单中未包含有效的安装包地址".to_string());
    }

    let mut last_err = String::new();
    let mut downloaded_ok = false;
    for (label, url) in candidates {
        match download_with_progress(app, &url, &label, &dest_path, expected_size, &expected_sha256)
        {
            Ok(()) => {
                downloaded_ok = true;
                break;
            }
            Err(err) => {
                last_err = err;
            }
        }
    }

    if !downloaded_ok {
        return Err(format!("更新下载失败：{last_err}"));
    }

    emit_progress(app, "installing", 100, expected_size, expected_size, "准备覆写升级并重启");

    let cur_exe = std::env::current_exe().map_err(|e| format!("定位当前程序路径失败: {e}"))?;
    let cur_dir = cur_exe
        .parent()
        .ok_or_else(|| "无法确定当前安装目录".to_string())?;
    let is_portable = !crate::uninstall::is_installed_at(cur_dir);

    let mut cmd = Command::new(&dest_path);
    cmd.arg("--silent")
        .arg(format!("--dir={}", cur_dir.to_string_lossy()))
        .arg("--launch");
    if is_portable {
        cmd.arg("--portable");
    }
    cmd.creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("启动静默升级程序失败: {e}"))?;

    app.exit(0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_version_compare_and_channel_rules() {
        assert!(is_newer_version("0.1.1", "0.1.2"));
        assert!(is_newer_version("0.1.1", "v0.2.0"));
        assert!(!is_newer_version("0.1.2", "0.1.1"));
        assert!(!is_newer_version("0.1.1", "0.1.1"));

        // Stable -> Stable: only when version increases
        assert!(!evaluate_has_update(
            UpdateChannel::Stable,
            "0.1.1",
            "aaa1111",
            "stable",
            100,
            "0.1.1",
            "bbb2222",
            200,
            false
        ));
        assert!(evaluate_has_update(
            UpdateChannel::Stable,
            "0.1.1",
            "aaa1111",
            "stable",
            100,
            "0.1.2",
            "bbb2222",
            200,
            false
        ));

        // Preview -> Preview: newer commit + newer timestamp triggers update
        assert!(evaluate_has_update(
            UpdateChannel::Preview,
            "0.1.1",
            "aaa1111",
            "preview",
            100,
            "0.1.1",
            "bbb2222",
            200,
            true
        ));
        assert!(!evaluate_has_update(
            UpdateChannel::Preview,
            "0.1.1",
            "aaa1111",
            "preview",
            200,
            "0.1.1",
            "aaa1111",
            200,
            true
        ));

        // Preview -> Stable switch back when version matches
        assert!(evaluate_has_update(
            UpdateChannel::Stable,
            "0.1.1",
            "bbb2222",
            "preview",
            200,
            "0.1.1",
            "aaa1111",
            100,
            false
        ));
    }

    #[test]
    fn test_parse_dual_channel_manifest() {
        let raw = r#"{
            "stable": {
                "version": "0.1.1",
                "tag": "v0.1.1",
                "commit": "509b945",
                "publishedAt": "2026-12-03T12:30:17Z",
                "publishedTs": 1796301017,
                "notes": "stable notes",
                "releaseUrl": "https://example.com/v0.1.1"
            },
            "preview": {
                "version": "0.1.2-preview",
                "tag": "preview",
                "commit": "abc1234",
                "publishedAt": "2026-12-04T00:00:00Z",
                "publishedTs": 1796342400,
                "notes": "preview notes",
                "releaseUrl": "https://example.com/preview"
            }
        }"#;
        let (st, pre1) = pick_channel_manifest(raw, UpdateChannel::Stable).unwrap();
        assert_eq!(st.version, "0.1.1");
        assert!(!pre1);

        let (pv, pre2) = pick_channel_manifest(raw, UpdateChannel::Preview).unwrap();
        assert_eq!(pv.tag, "preview");
        assert!(pre2);
    }

    #[test]
    fn test_four_part_preview_version_rules() {
        assert!(evaluate_has_update(
            UpdateChannel::Preview,
            "0.1.2",
            "ef3fd0b",
            "stable",
            100,
            "0.1.2.1",
            "042e4b7",
            200,
            true
        ));
        assert!(evaluate_has_update(
            UpdateChannel::Preview,
            "0.1.2.1",
            "042e4b7",
            "preview",
            200,
            "0.1.2.2",
            "abc1234",
            300,
            true
        ));
        assert!(evaluate_has_update(
            UpdateChannel::Preview,
            "0.1.2.2",
            "abc1234",
            "preview",
            300,
            "0.1.3",
            "def5678",
            400,
            false
        ));
        // 从 0.1.2.1 预览版切回 0.1.2 稳定版时应允许切换
        assert!(evaluate_has_update(
            UpdateChannel::Stable,
            "0.1.2.1",
            "042e4b7",
            "preview",
            200,
            "0.1.2",
            "b6bc569",
            100,
            false
        ));
    }

    #[test]
    fn test_select_freshest_candidate_prefers_newer_version_and_timestamp() {
        let stale = ManifestCandidate {
            priority_idx: 3,
            source_name: "Fastly jsDelivr".to_string(),
            source_url: "https://fastly.jsdelivr.net/...".to_string(),
            manifest: ChannelManifest {
                version: "0.1.1".to_string(),
                tag: "v0.1.1".to_string(),
                commit: "509b945".to_string(),
                published_at: String::new(),
                published_ts: 1796301017,
                notes: String::new(),
                release_url: String::new(),
                installer: None,
            },
            is_prerelease: false,
        };
        let fresh = ManifestCandidate {
            priority_idx: 0,
            source_name: "Gcore jsDelivr".to_string(),
            source_url: "https://gcore.jsdelivr.net/...".to_string(),
            manifest: ChannelManifest {
                version: "0.1.2.1".to_string(),
                tag: "preview".to_string(),
                commit: "042e4b7".to_string(),
                published_at: String::new(),
                published_ts: 1796308572,
                notes: String::new(),
                release_url: String::new(),
                installer: None,
            },
            is_prerelease: true,
        };
        let picked = select_freshest_candidate(vec![stale, fresh]).unwrap();
        assert_eq!(picked.manifest.version, "0.1.2.1");
        assert_eq!(picked.source_name, "Gcore jsDelivr");
    }

    #[test]
    fn test_extract_version_from_release() {
        assert_eq!(
            extract_version_from_release("v0.1.2", "SidePocket v0.1.2", ""),
            "0.1.2"
        );
        assert_eq!(
            extract_version_from_release(
                "preview",
                "SidePocket v0.1.2.1",
                "SidePocket-Setup-0.1.2.1-x64.exe"
            ),
            "0.1.2.1"
        );
        assert_eq!(
            extract_version_from_release("preview", "Preview Build", "SidePocket-Setup-0.1.2.3-x64.exe"),
            "0.1.2.3"
        );
    }
}
