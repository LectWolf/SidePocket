use serde::{de::DeserializeOwned, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::models::{
    BackupBundle, BackupSummary, ManifestLock, RecentData, RecentEntry, RecoveryIssue,
    RecoveryReport, SettingsData, WorkspaceData, SCHEMA_VERSION,
};

const MAX_ROLLING_BACKUPS: usize = 10;
const AUTO_SNAPSHOT_THROTTLE_MS: u64 = 15_000;
const MAX_RECENT_ITEMS: usize = 30;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let result = hasher.finalize();
    result.iter().map(|b| format!("{:02x}", b)).collect()
}

pub fn compute_bundle_digest(settings: &SettingsData, workspace: &WorkspaceData) -> String {
    #[derive(Serialize)]
    struct Canonical<'a> {
        settings: &'a SettingsData,
        workspace: &'a WorkspaceData,
    }
    let bytes = serde_json::to_vec(&Canonical {
        settings,
        workspace,
    })
    .unwrap_or_default();
    sha256_hex(&bytes)
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct StorageLocationPointer {
    data_dir: String,
}

#[derive(Debug, Clone)]
pub struct StorageEngine {
    base_dir: PathBuf,
    last_auto_snapshot_ms: u64,
}

impl StorageEngine {
    pub fn default_bootstrap_dir() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("SidePocket")
    }

    pub fn resolve_base_dir_from(bootstrap_dir: &Path) -> PathBuf {
        let ptr_path = bootstrap_dir.join("storage-location.json");
        if let Ok(bytes) = fs::read(&ptr_path) {
            if let Ok(ptr) = serde_json::from_slice::<StorageLocationPointer>(&bytes) {
                let trimmed = ptr.data_dir.trim();
                if !trimmed.is_empty() {
                    return PathBuf::from(trimmed);
                }
            }
        }
        bootstrap_dir.to_path_buf()
    }

    pub fn resolve_base_dir() -> PathBuf {
        Self::resolve_base_dir_from(&Self::default_bootstrap_dir())
    }

    pub fn write_base_dir_pointer_at(bootstrap_dir: &Path, new_dir: &Path) -> Result<(), String> {
        fs::create_dir_all(bootstrap_dir).map_err(|e| e.to_string())?;
        let ptr_path = bootstrap_dir.join("storage-location.json");
        if paths_equal_norm(bootstrap_dir, new_dir) {
            if ptr_path.exists() {
                let _ = fs::remove_file(&ptr_path);
            }
            return Ok(());
        }
        let ptr = StorageLocationPointer {
            data_dir: new_dir.to_string_lossy().into_owned(),
        };
        let bytes = serde_json::to_vec_pretty(&ptr).map_err(|e| e.to_string())?;
        let tmp = ptr_path.with_extension("json.tmp");
        fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
        if ptr_path.exists() {
            let _ = fs::remove_file(&ptr_path);
        }
        fs::rename(&tmp, &ptr_path).map_err(|e| e.to_string())
    }

    pub fn write_base_dir_pointer(new_dir: &Path) -> Result<(), String> {
        Self::write_base_dir_pointer_at(&Self::default_bootstrap_dir(), new_dir)
    }

    pub fn default_root() -> Self {
        Self::with_base_dir(Self::resolve_base_dir())
    }

    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }

    pub fn with_base_dir(base_dir: PathBuf) -> Self {
        let engine = Self {
            base_dir,
            last_auto_snapshot_ms: 0,
        };
        let _ = engine.ensure_dirs();
        engine
    }

    pub fn meta_dir(&self) -> PathBuf {
        self.base_dir.join("meta")
    }

    pub fn backups_dir(&self) -> PathBuf {
        self.base_dir.join("backups")
    }

    pub fn corrupted_dir(&self) -> PathBuf {
        self.base_dir.join("corrupted")
    }

    pub fn plugins_dir(&self) -> PathBuf {
        self.base_dir.join("plugins")
    }

    pub fn plugin_data_dir(&self) -> PathBuf {
        self.base_dir.join("plugin_data")
    }

    fn settings_path(&self) -> PathBuf {
        self.meta_dir().join("settings.json")
    }

    fn workspace_path(&self) -> PathBuf {
        self.meta_dir().join("workspace.json")
    }

    fn lock_path(&self) -> PathBuf {
        self.meta_dir().join("manifest.lock.json")
    }

    fn recent_path(&self) -> PathBuf {
        self.meta_dir().join("recent.json")
    }

    pub fn load_recent(&self) -> RecentData {
        let path = self.recent_path();
        if !path.exists() {
            return RecentData::default();
        }
        fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice::<RecentData>(&b).ok())
            .unwrap_or_default()
    }

    pub fn record_recent(
        &self,
        path_str: &str,
        display_name: &str,
        is_dir: bool,
    ) -> Result<RecentData, String> {
        let mut data = self.load_recent();
        let now = now_ms();
        let prev_count = data
            .items
            .iter()
            .find(|item| item.path.eq_ignore_ascii_case(path_str))
            .map(|item| item.open_count)
            .unwrap_or(0);

        data.items
            .retain(|item| !item.path.eq_ignore_ascii_case(path_str));
        data.items.insert(
            0,
            RecentEntry {
                path: path_str.to_string(),
                name: display_name.to_string(),
                is_dir,
                opened_at_ms: now,
                open_count: prev_count + 1,
            },
        );
        if data.items.len() > MAX_RECENT_ITEMS {
            data.items.truncate(MAX_RECENT_ITEMS);
        }
        self.atomic_write_json(&self.recent_path(), &data)?;
        Ok(data)
    }

    pub fn remove_recent(&self, path_str: &str) -> Result<RecentData, String> {
        let mut data = self.load_recent();
        data.items
            .retain(|item| !item.path.eq_ignore_ascii_case(path_str));
        self.atomic_write_json(&self.recent_path(), &data)?;
        Ok(data)
    }

    pub fn clear_recent(&self) -> Result<RecentData, String> {
        let data = RecentData::default();
        self.atomic_write_json(&self.recent_path(), &data)?;
        Ok(data)
    }

    pub fn replace_recent(&self, items: Vec<RecentEntry>) -> Result<RecentData, String> {
        let data = RecentData {
            schema_version: SCHEMA_VERSION,
            items,
        };
        self.atomic_write_json(&self.recent_path(), &data)?;
        Ok(data)
    }

    pub fn rewrite_recent_prefix(&self, old_prefix: &Path, new_prefix: &Path) {
        let mut data = self.load_recent();
        let old_norm = normalize_path_str(old_prefix);
        let new_base = new_prefix.to_string_lossy();
        let new_trimmed = new_base.trim_end_matches(['\\', '/']);
        let mut changed = false;

        for item in &mut data.items {
            let item_norm = item.path.replace('/', "\\").to_ascii_lowercase();
            if item_norm == old_norm {
                item.path = new_trimmed.to_string();
                changed = true;
            } else if item_norm.starts_with(&(old_norm.clone() + "\\")) {
                let rel = &item.path[old_norm.len()..];
                item.path = format!("{new_trimmed}{rel}");
                changed = true;
            }
        }
        if changed {
            let _ = self.atomic_write_json(&self.recent_path(), &data);
        }
    }

    fn ensure_dirs(&self) -> Result<(), String> {
        fs::create_dir_all(self.meta_dir()).map_err(|e| e.to_string())?;
        fs::create_dir_all(self.backups_dir()).map_err(|e| e.to_string())?;
        fs::create_dir_all(self.corrupted_dir()).map_err(|e| e.to_string())?;
        fs::create_dir_all(self.plugins_dir()).map_err(|e| e.to_string())?;
        fs::create_dir_all(self.plugin_data_dir()).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn atomic_write_json<T: Serialize>(&self, path: &Path, value: &T) -> Result<String, String> {
        self.ensure_dirs()?;
        let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
        // 写入前校验一次可解析性
        serde_json::from_slice::<serde_json::Value>(&bytes).map_err(|e| e.to_string())?;

        let tmp_path = path.with_extension("json.tmp");
        let bak_path = path.with_extension("json.prev");

        {
            let mut file = fs::File::create(&tmp_path).map_err(|e| e.to_string())?;
            file.write_all(&bytes).map_err(|e| e.to_string())?;
            file.sync_all().map_err(|e| e.to_string())?;
        }

        if path.exists() {
            let _ = fs::remove_file(&bak_path);
            fs::rename(path, &bak_path).map_err(|e| e.to_string())?;
        }
        if let Err(err) = fs::rename(&tmp_path, path) {
            if bak_path.exists() {
                let _ = fs::rename(&bak_path, path);
            }
            return Err(err.to_string());
        }
        let _ = fs::remove_file(&bak_path);

        Ok(sha256_hex(&bytes))
    }

    fn quarantine_file(&self, path: &Path, file_name: &str) -> Option<String> {
        if !path.exists() {
            return None;
        }
        let _ = self.ensure_dirs();
        let ts = now_ms();
        let dest = self
            .corrupted_dir()
            .join(format!("{}-{}.corrupted", file_name, ts));
        if fs::copy(path, &dest).is_ok() {
            Some(dest.to_string_lossy().into_owned())
        } else {
            None
        }
    }

    fn verify_and_load_file<T: DeserializeOwned + Default>(
        &self,
        path: &Path,
        file_name: &str,
        expected_hash: Option<&String>,
        issues: &mut Vec<RecoveryIssue>,
    ) -> (T, Option<String>) {
        if !path.exists() {
            if expected_hash.is_some() {
                issues.push(RecoveryIssue {
                    file_name: file_name.to_string(),
                    reason: "配置文件缺失，但校验清单记录其应当存在".to_string(),
                    quarantined_path: None,
                });
            }
            return (T::default(), None);
        }

        let bytes = match fs::read(path) {
            Ok(b) => b,
            Err(err) => {
                let q = self.quarantine_file(path, file_name);
                issues.push(RecoveryIssue {
                    file_name: file_name.to_string(),
                    reason: format!("读取文件失败: {}", err),
                    quarantined_path: q,
                });
                return (T::default(), None);
            }
        };

        let actual_hash = sha256_hex(&bytes);
        if let Some(expected) = expected_hash {
            if &actual_hash != expected {
                let q = self.quarantine_file(path, file_name);
                issues.push(RecoveryIssue {
                    file_name: file_name.to_string(),
                    reason: "SHA-256 校验和不匹配，文件可能被截断或外部修改".to_string(),
                    quarantined_path: q,
                });
                return (T::default(), None);
            }
        }

        match serde_json::from_slice::<T>(&bytes) {
            Ok(parsed) => (parsed, Some(actual_hash)),
            Err(err) => {
                let q = self.quarantine_file(path, file_name);
                issues.push(RecoveryIssue {
                    file_name: file_name.to_string(),
                    reason: format!("JSON 结构损坏: {}", err),
                    quarantined_path: q,
                });
                (T::default(), None)
            }
        }
    }

    pub fn load_and_verify(&mut self) -> (SettingsData, WorkspaceData, RecoveryReport) {
        let _ = self.ensure_dirs();

        let first_run = !self.settings_path().exists()
            && !self.workspace_path().exists()
            && !self.lock_path().exists();

        if first_run {
            let settings = SettingsData::default();
            let workspace = WorkspaceData::default();
            let _ = self.save_all(&settings, &workspace, true, "init");
            return (settings, workspace, RecoveryReport::default());
        }

        let mut issues = Vec::new();
        let lock_opt: Option<ManifestLock> = if self.lock_path().exists() {
            match fs::read(self.lock_path())
                .ok()
                .and_then(|b| serde_json::from_slice::<ManifestLock>(&b).ok())
            {
                Some(lock) => Some(lock),
                None => {
                    let q = self.quarantine_file(&self.lock_path(), "manifest.lock.json");
                    issues.push(RecoveryIssue {
                        file_name: "manifest.lock.json".to_string(),
                        reason: "完整性校验清单损坏".to_string(),
                        quarantined_path: q,
                    });
                    None
                }
            }
        } else {
            issues.push(RecoveryIssue {
                file_name: "manifest.lock.json".to_string(),
                reason: "完整性校验清单缺失".to_string(),
                quarantined_path: None,
            });
            None
        };

        let expected_settings = lock_opt
            .as_ref()
            .and_then(|l| l.checksums.get("settings.json"));
        let expected_workspace = lock_opt
            .as_ref()
            .and_then(|l| l.checksums.get("workspace.json"));

        let (settings, _): (SettingsData, _) = self.verify_and_load_file(
            &self.settings_path(),
            "settings.json",
            expected_settings,
            &mut issues,
        );
        let (workspace, _): (WorkspaceData, _) = self.verify_and_load_file(
            &self.workspace_path(),
            "workspace.json",
            expected_workspace,
            &mut issues,
        );

        let report = if issues.is_empty() {
            RecoveryReport::default()
        } else {
            RecoveryReport {
                has_issues: true,
                issues,
                available_backups: self.list_backups(),
            }
        };

        (settings, workspace, report)
    }

    pub fn save_all(
        &mut self,
        settings: &SettingsData,
        workspace: &WorkspaceData,
        force_snapshot: bool,
        reason: &str,
    ) -> Result<(), String> {
        let s_hash = self.atomic_write_json(&self.settings_path(), settings)?;
        let w_hash = self.atomic_write_json(&self.workspace_path(), workspace)?;

        let mut checksums = HashMap::new();
        checksums.insert("settings.json".to_string(), s_hash);
        checksums.insert("workspace.json".to_string(), w_hash);

        let lock = ManifestLock {
            schema_version: SCHEMA_VERSION,
            updated_at_ms: now_ms(),
            checksums,
        };
        self.atomic_write_json(&self.lock_path(), &lock)?;

        let now = now_ms();
        if force_snapshot || now.saturating_sub(self.last_auto_snapshot_ms) >= AUTO_SNAPSHOT_THROTTLE_MS {
            self.write_snapshot(settings, workspace, reason)?;
            self.last_auto_snapshot_ms = now;
        }

        Ok(())
    }

    pub fn save_settings(
        &mut self,
        settings: &SettingsData,
        workspace: &WorkspaceData,
    ) -> Result<(), String> {
        self.save_all(settings, workspace, false, "auto")
    }

    pub fn save_workspace(
        &mut self,
        settings: &SettingsData,
        workspace: &WorkspaceData,
    ) -> Result<(), String> {
        self.save_all(settings, workspace, true, "workspace-change")
    }

    fn write_snapshot(
        &self,
        settings: &SettingsData,
        workspace: &WorkspaceData,
        reason: &str,
    ) -> Result<BackupSummary, String> {
        self.ensure_dirs()?;
        let ts = now_ms();
        let mut id = format!("backup-{}", ts);
        let mut path = self.backups_dir().join(format!("{}.json", id));
        let mut counter = 1u32;
        while path.exists() {
            id = format!("backup-{}-{}", ts, counter);
            path = self.backups_dir().join(format!("{}.json", id));
            counter += 1;
        }

        let digest = compute_bundle_digest(settings, workspace);
        let bundle = BackupBundle {
            id: id.clone(),
            created_at_ms: ts,
            reason: reason.to_string(),
            settings: settings.clone(),
            workspace: workspace.clone(),
            digest,
        };

        self.atomic_write_json(&path, &bundle)?;
        self.prune_old_backups();

        Ok(BackupSummary {
            id,
            created_at_ms: ts,
            reason: reason.to_string(),
            card_count: workspace.cards.len(),
            valid: true,
        })
    }

    pub fn create_manual_backup(
        &mut self,
        settings: &SettingsData,
        workspace: &WorkspaceData,
        reason: &str,
    ) -> Result<BackupSummary, String> {
        let summary = self.write_snapshot(settings, workspace, reason)?;
        self.last_auto_snapshot_ms = now_ms();
        Ok(summary)
    }

    fn prune_old_backups(&self) {
        let Ok(entries) = fs::read_dir(self.backups_dir()) else {
            return;
        };
        let mut files: Vec<(String, PathBuf)> = entries
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("json") {
                    let name = path.file_name()?.to_string_lossy().into_owned();
                    Some((name, path))
                } else {
                    None
                }
            })
            .collect();

        if files.len() <= MAX_ROLLING_BACKUPS {
            return;
        }
        // 按文件名时间顺序排序（backup-<ms>.json），删除最旧的
        files.sort_by(|a, b| a.0.cmp(&b.0));
        let to_remove = files.len().saturating_sub(MAX_ROLLING_BACKUPS);
        for (_, path) in files.into_iter().take(to_remove) {
            let _ = fs::remove_file(path);
        }
    }

    pub fn list_backups(&self) -> Vec<BackupSummary> {
        let Ok(entries) = fs::read_dir(self.backups_dir()) else {
            return Vec::new();
        };
        let mut list = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            if let Ok(bytes) = fs::read(&path) {
                if let Ok(bundle) = serde_json::from_slice::<BackupBundle>(&bytes) {
                    let expected = compute_bundle_digest(&bundle.settings, &bundle.workspace);
                    list.push(BackupSummary {
                        id: bundle.id,
                        created_at_ms: bundle.created_at_ms,
                        reason: bundle.reason,
                        card_count: bundle.workspace.cards.len(),
                        valid: bundle.digest == expected,
                    });
                }
            }
        }
        list.sort_by(|a, b| b.created_at_ms.cmp(&a.created_at_ms));
        list
    }

    pub fn restore_backup(
        &mut self,
        backup_id: &str,
    ) -> Result<(SettingsData, WorkspaceData), String> {
        let path = self.backups_dir().join(format!("{}.json", backup_id));
        if !path.exists() {
            return Err("找不到指定的历史存档文件".to_string());
        }
        let bytes = fs::read(&path).map_err(|e| e.to_string())?;
        let bundle = serde_json::from_slice::<BackupBundle>(&bytes)
            .map_err(|e| format!("存档文件解析失败: {}", e))?;
        let expected = compute_bundle_digest(&bundle.settings, &bundle.workspace);
        if bundle.digest != expected {
            return Err("存档文件 SHA-256 校验未通过，拒绝恢复".to_string());
        }

        self.save_all(&bundle.settings, &bundle.workspace, true, "post-restore")?;
        Ok((bundle.settings, bundle.workspace))
    }

    pub fn export_backup_to_path(
        &self,
        path: &Path,
        settings: &SettingsData,
        workspace: &WorkspaceData,
    ) -> Result<(), String> {
        let ts = now_ms();
        let digest = compute_bundle_digest(settings, workspace);
        let bundle = BackupBundle {
            id: format!("export-{}", ts),
            created_at_ms: ts,
            reason: "manual-export".to_string(),
            settings: settings.clone(),
            workspace: workspace.clone(),
            digest,
        };
        let bytes = serde_json::to_vec_pretty(&bundle).map_err(|e| e.to_string())?;
        fs::write(path, bytes).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn import_backup_from_path(
        &mut self,
        path: &Path,
    ) -> Result<(SettingsData, WorkspaceData), String> {
        let bytes = fs::read(path).map_err(|e| e.to_string())?;
        let bundle = serde_json::from_slice::<BackupBundle>(&bytes)
            .map_err(|e| format!("备份包格式无效: {}", e))?;
        let expected = compute_bundle_digest(&bundle.settings, &bundle.workspace);
        if bundle.digest != expected {
            return Err("备份包 SHA-256 校验失败，文件可能已损坏".to_string());
        }
        self.save_all(&bundle.settings, &bundle.workspace, true, "manual-import")?;
        Ok((bundle.settings, bundle.workspace))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;
    use std::time::Duration;

    fn temp_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sidepocket-test-{}-{}", name, now_ms()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn test_atomic_save_and_verify() {
        let root = temp_root("atomic");
        let mut engine = StorageEngine::with_base_dir(root.clone());
        let (mut settings, workspace, report) = engine.load_and_verify();
        assert!(!report.has_issues);

        settings.drawer_width = 392;
        engine.save_settings(&settings, &workspace).unwrap();

        let mut engine2 = StorageEngine::with_base_dir(root.clone());
        let (loaded_settings, _, report2) = engine2.load_and_verify();
        assert!(!report2.has_issues);
        assert_eq!(loaded_settings.drawer_width, 392);

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn test_rolling_backup_pruning_keeps_max_10() {
        let root = temp_root("prune");
        let mut engine = StorageEngine::with_base_dir(root.clone());
        let (settings, workspace, _) = engine.load_and_verify();

        for i in 0..14 {
            let mut s = settings.clone();
            s.drawer_width = 300 + i;
            engine.create_manual_backup(&s, &workspace, "test").unwrap();
            thread::sleep(Duration::from_millis(2));
        }

        let list = engine.list_backups();
        assert_eq!(list.len(), 10);
        assert!(list.iter().all(|b| b.valid));

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn test_corruption_detection_and_restore() {
        let root = temp_root("corrupt");
        let mut engine = StorageEngine::with_base_dir(root.clone());
        let (mut settings, workspace, _) = engine.load_and_verify();

        settings.drawer_width = 388;
        engine
            .save_all(&settings, &workspace, true, "clean-point")
            .unwrap();

        // 人为破坏 settings.json
        fs::write(engine.settings_path(), "{ invalid json !!!").unwrap();

        let mut engine2 = StorageEngine::with_base_dir(root.clone());
        let (_, _, report) = engine2.load_and_verify();
        assert!(report.has_issues);
        assert!(!report.issues.is_empty());
        assert!(!report.available_backups.is_empty());

        let latest_id = report.available_backups[0].id.clone();
        let (restored_settings, _) = engine2.restore_backup(&latest_id).unwrap();
        assert_eq!(restored_settings.drawer_width, 388);

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn test_storage_pointer_resolve_and_clear() {
        let bootstrap = temp_root("bootstrap_ptr");
        let custom = temp_root("custom_data");
        assert_eq!(StorageEngine::resolve_base_dir_from(&bootstrap), bootstrap);

        StorageEngine::write_base_dir_pointer_at(&bootstrap, &custom).unwrap();
        assert_eq!(StorageEngine::resolve_base_dir_from(&bootstrap), custom);

        StorageEngine::write_base_dir_pointer_at(&bootstrap, &bootstrap).unwrap();
        assert_eq!(StorageEngine::resolve_base_dir_from(&bootstrap), bootstrap);

        let _ = fs::remove_dir_all(bootstrap);
        let _ = fs::remove_dir_all(custom);
    }

    #[test]
    fn test_copy_dir_contents_recursive_and_recent_prefix() {
        let src = temp_root("migrate_src");
        let dst = temp_root("migrate_dst");
        fs::create_dir_all(src.join("nested")).unwrap();
        fs::write(src.join("a.txt"), "hello").unwrap();
        fs::write(src.join("nested").join("b.txt"), "world").unwrap();

        let copied = copy_dir_contents_recursive(&src, &dst).unwrap();
        assert_eq!(copied, 2);
        assert_eq!(fs::read_to_string(dst.join("a.txt")).unwrap(), "hello");
        assert_eq!(
            fs::read_to_string(dst.join("nested").join("b.txt")).unwrap(),
            "world"
        );

        let data_root = temp_root("migrate_data_root");
        let engine = StorageEngine::with_base_dir(data_root.clone());
        let old_file = src.join("nested").join("b.txt");
        engine
            .record_recent(&old_file.to_string_lossy(), "b.txt", false)
            .unwrap();
        engine.rewrite_recent_prefix(&src, &dst);
        let updated = engine.load_recent();
        assert_eq!(
            updated.items[0].path.to_ascii_lowercase(),
            dst.join("nested").join("b.txt").to_string_lossy().to_ascii_lowercase()
        );

        let _ = fs::remove_dir_all(src);
        let _ = fs::remove_dir_all(dst);
        let _ = fs::remove_dir_all(data_root);
    }
}

pub fn normalize_path_str(p: &Path) -> String {
    p.to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase()
}

pub fn paths_equal_norm(a: &Path, b: &Path) -> bool {
    normalize_path_str(a) == normalize_path_str(b)
}

pub fn is_subpath_of(candidate: &Path, ancestor: &Path) -> bool {
    let cand = normalize_path_str(candidate);
    let anc = normalize_path_str(ancestor);
    cand == anc || cand.starts_with(&(anc + "\\"))
}

pub fn copy_dir_contents_recursive(src: &Path, dst: &Path) -> Result<usize, String> {
    if !src.exists() {
        return Ok(0);
    }
    fs::create_dir_all(dst).map_err(|e| format!("无法创建目标目录 {}: {e}", dst.display()))?;
    let mut count = 0usize;
    let entries = fs::read_dir(src).map_err(|e| format!("读取目录失败 {}: {e}", src.display()))?;
    for entry in entries.flatten() {
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            count += copy_dir_contents_recursive(&from, &to)?;
        } else if from.is_file() {
            if !to.exists() {
                fs::copy(&from, &to)
                    .map_err(|e| format!("复制文件 {} 失败: {e}", from.display()))?;
            }
            count += 1;
        }
    }
    Ok(count)
}
