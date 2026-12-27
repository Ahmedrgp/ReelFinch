use crate::dpapi::{protect_secret, unprotect_secret, DPAPI_PREFIX};
use crate::error::AppError;
use crate::models::{
    ConflictPolicy, DownloadFormat, HistoryEntry, Language, LegacyDetection,
    LegacyMigrationPreview, LegacyMigrationResult, MigrationRollbackResult, PersistedSettings,
    PostQueueAction, TaskRecord, TaskStatus,
};
use crate::store::{
    default_persisted_settings, format_archive_text, now_ms, parse_archive_text, AppStore,
    PersistedHistory, PersistedQueue, HISTORY_VERSION, QUEUE_VERSION,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RollbackManifest {
    files: Vec<RollbackEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RollbackEntry {
    file_name: String,
    existed: bool,
}

/// Resolve legacy BYload data directory path strictly for user-initiated detection.
pub fn default_legacy_data_dir() -> Option<PathBuf> {
    for var in ["BYLOAD_DATA_DIR", "YTDN_DATA_DIR"] {
        if let Ok(v) = std::env::var(var) {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                return Some(PathBuf::from(trimmed));
            }
        }
    }
    let local = std::env::var("LOCALAPPDATA").ok()?;
    let primary = PathBuf::from(&local).join("YouTubeDownloader");
    if primary.is_dir() {
        return Some(primary);
    }
    let fallback = PathBuf::from(&local).join("YouTubeDownloaderPro");
    if fallback.is_dir() {
        return Some(fallback);
    }
    Some(primary)
}

pub fn detect_legacy_byload_data(source_dir: Option<&Path>) -> LegacyDetection {
    let dir = source_dir
        .map(Path::to_path_buf)
        .or_else(default_legacy_data_dir)
        .unwrap_or_default();
    if dir.as_os_str().is_empty() || !dir.is_dir() {
        return LegacyDetection {
            source_dir: dir.to_string_lossy().to_string(),
            exists: false,
            has_settings: false,
            has_queue: false,
            has_history: false,
            has_archive: false,
            queue_count: 0,
            history_count: 0,
            archive_count: 0,
        };
    }

    let settings_p = dir.join("settings.json");
    let queue_p = dir.join("queue.json");
    let history_p = dir.join("history.json");
    let archive_p = dir.join("archive.txt");

    let queue_count = read_json_value(&queue_p)
        .and_then(|v| v.get("tasks").and_then(Value::as_array).map(Vec::len))
        .unwrap_or(0);
    let history_count = read_json_value(&history_p)
        .and_then(|v| v.get("entries").and_then(Value::as_array).map(Vec::len))
        .unwrap_or(0);
    let archive_count = fs::read_to_string(&archive_p)
        .map(|s| parse_archive_text(&s).len())
        .unwrap_or(0);

    LegacyDetection {
        source_dir: dir.to_string_lossy().to_string(),
        exists: true,
        has_settings: settings_p.is_file(),
        has_queue: queue_p.is_file(),
        has_history: history_p.is_file(),
        has_archive: archive_p.is_file(),
        queue_count,
        history_count,
        archive_count,
    }
}

pub fn preview_legacy_migration(source_dir: &Path) -> Result<LegacyMigrationPreview, AppError> {
    if !source_dir.is_dir() {
        return Err(AppError::not_found("Legacy BYload directory does not exist."));
    }
    let mut warnings = Vec::new();
    let settings_p = source_dir.join("settings.json");
    let mut settings_present = false;
    let mut dpapi_proxy_present = false;
    let mut dpapi_proxy_decryptable = false;

    if settings_p.is_file() {
        settings_present = true;
        match read_json_value(&settings_p) {
            Some(v) => {
                let raw_proxy = v
                    .get("proxy_url")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if !raw_proxy.is_empty() {
                    dpapi_proxy_present = raw_proxy.starts_with(DPAPI_PREFIX);
                    match unprotect_secret(raw_proxy) {
                        Ok(_) => dpapi_proxy_decryptable = true,
                        Err(e) => warnings.push(format!(
                            "Legacy proxy secret could not be decrypted: {}",
                            e.message
                        )),
                    }
                }
            }
            None => warnings.push("Legacy settings.json could not be parsed.".to_string()),
        }
    }

    let queue_p = source_dir.join("queue.json");
    let mut queue_total = 0usize;
    let mut queue_active_to_paused = 0usize;
    let mut queue_orphaned_parents_cleared = 0usize;
    if queue_p.is_file() {
        if let Some(qv) = read_json_value(&queue_p) {
            let (_max_id, tasks, norm_paused, orphan_cleared) = convert_legacy_queue_value(&qv);
            queue_total = tasks.len();
            queue_active_to_paused = norm_paused;
            queue_orphaned_parents_cleared = orphan_cleared;
        } else {
            warnings.push("Legacy queue.json could not be parsed.".to_string());
        }
    }

    let history_p = source_dir.join("history.json");
    let history_count = read_json_value(&history_p)
        .and_then(|v| v.get("entries").and_then(Value::as_array).map(|a| convert_history_values(a).len()))
        .unwrap_or(0);

    let archive_p = source_dir.join("archive.txt");
    let archive_count = fs::read_to_string(&archive_p)
        .map(|s| parse_archive_text(&s).len())
        .unwrap_or(0);

    Ok(LegacyMigrationPreview {
        source_dir: source_dir.to_string_lossy().to_string(),
        settings_present,
        dpapi_proxy_present,
        dpapi_proxy_decryptable,
        queue_total,
        queue_active_to_paused,
        queue_orphaned_parents_cleared,
        history_count,
        archive_count,
        warnings,
    })
}

/// Non-destructive migration: reads `source_dir` strictly read-only, snapshots ReelFinch's
/// current store into `migration_rollback/`, and commits the migrated store transactionally.
pub fn migrate_from_legacy_byload(
    store: &AppStore,
    source_dir: &Path,
) -> Result<LegacyMigrationResult, AppError> {
    if !source_dir.is_dir() {
        return Err(AppError::not_found("Legacy BYload directory does not exist."));
    }
    let src_canon = fs::canonicalize(source_dir)
        .map_err(|e| AppError::io(format!("Cannot access legacy directory: {e}")))?;
    let dst_canon = fs::canonicalize(store.data_dir())
        .map_err(|e| AppError::io(format!("Cannot access ReelFinch data directory: {e}")))?;
    if src_canon == dst_canon {
        return Err(AppError::invalid_input(
            "Legacy source directory must differ from ReelFinch data directory.",
        ));
    }

    let mut warnings = Vec::new();
    let mut writes: Vec<(PathBuf, Vec<u8>)> = Vec::new();

    // 1. settings.json
    let settings_p = source_dir.join("settings.json");
    let mut migrated_settings = false;
    let mut dpapi_proxy_migrated = false;
    if settings_p.is_file() {
        if let Some(sv) = read_json_value(&settings_p) {
            let (mut settings, proxy_ok, warn_opt) = convert_legacy_settings_value(&sv, true);
            if let Some(w) = warn_opt {
                warnings.push(w);
            }
            if !settings.proxy_url.is_empty() {
                settings.proxy_url = protect_secret(&settings.proxy_url)?;
                dpapi_proxy_migrated = proxy_ok;
            }
            let bytes = serde_json::to_vec_pretty(&settings)
                .map_err(|e| AppError::internal(format!("serialize migrated settings failed: {e}")))?;
            writes.push((store.settings_path.clone(), bytes));
            migrated_settings = true;
        } else {
            warnings.push("Skipped unreadable legacy settings.json.".to_string());
        }
    }

    // 2. queue.json
    let queue_p = source_dir.join("queue.json");
    let mut queue_imported = 0usize;
    let mut queue_normalized_paused = 0usize;
    let mut orphaned_parents_cleared = 0usize;
    if queue_p.is_file() {
        if let Some(qv) = read_json_value(&queue_p) {
            let (next_id, tasks, paused_cnt, orphan_cnt) = convert_legacy_queue_value(&qv);
            queue_imported = tasks.len();
            queue_normalized_paused = paused_cnt;
            orphaned_parents_cleared = orphan_cnt;
            let bytes = serde_json::to_vec_pretty(&PersistedQueue {
                version: QUEUE_VERSION,
                next_task_id: next_id,
                tasks,
            })
            .map_err(|e| AppError::internal(format!("serialize migrated queue failed: {e}")))?;
            writes.push((store.queue_path.clone(), bytes));
        } else {
            warnings.push("Skipped unreadable legacy queue.json.".to_string());
        }
    }

    // 3. history.json
    let history_p = source_dir.join("history.json");
    let mut history_imported = 0usize;
    if history_p.is_file() {
        if let Some(hv) = read_json_value(&history_p) {
            let entries = hv
                .get("entries")
                .and_then(Value::as_array)
                .map(|a| convert_history_values(a))
                .unwrap_or_default();
            history_imported = entries.len();
            let bytes = serde_json::to_vec_pretty(&PersistedHistory {
                version: HISTORY_VERSION,
                entries,
            })
            .map_err(|e| AppError::internal(format!("serialize migrated history failed: {e}")))?;
            writes.push((store.history_path.clone(), bytes));
        } else {
            warnings.push("Skipped unreadable legacy history.json.".to_string());
        }
    }

    // 4. archive.txt
    let archive_p = source_dir.join("archive.txt");
    let mut archive_imported = 0usize;
    if archive_p.is_file() {
        let raw = fs::read_to_string(&archive_p)
            .map_err(|e| AppError::io(format!("Cannot read legacy archive.txt: {e}")))?;
        let entries = parse_archive_text(&raw);
        archive_imported = entries.len();
        writes.push((
            store.archive_path.clone(),
            format_archive_text(&entries).into_bytes(),
        ));
    }

    if writes.is_empty() {
        return Err(AppError::not_found(
            "No recognized legacy BYload data files were found in the selected folder.",
        ));
    }

    // Save pre-migration rollback snapshot before applying any write.
    save_rollback_snapshot(store)?;

    if let Err(e) = store.commit_files_transactional(&writes, |_| Ok(())) {
        let _ = fs::remove_dir_all(&store.rollback_dir);
        return Err(e);
    }

    Ok(LegacyMigrationResult {
        source_dir: source_dir.to_string_lossy().to_string(),
        migrated_settings,
        dpapi_proxy_migrated,
        queue_imported,
        queue_normalized_paused,
        orphaned_parents_cleared,
        history_imported,
        archive_imported,
        rollback_available: store.has_migration_rollback(),
        warnings,
    })
}

pub fn rollback_legacy_migration(store: &AppStore) -> Result<MigrationRollbackResult, AppError> {
    let manifest_p = store.rollback_dir.join("snapshot_manifest.json");
    if !manifest_p.is_file() {
        return Err(AppError::not_found(
            "No migration rollback snapshot is available.",
        ));
    }
    let raw = fs::read_to_string(&manifest_p)
        .map_err(|e| AppError::io(format!("read rollback manifest failed: {e}")))?;
    let manifest: RollbackManifest = serde_json::from_str(&raw)
        .map_err(|e| AppError::verification(format!("invalid rollback manifest: {e}")))?;

    let mut restored_files = 0usize;
    for entry in &manifest.files {
        let target = store.data_dir().join(&entry.file_name);
        if entry.existed {
            let saved = store.rollback_dir.join(&entry.file_name);
            if !saved.is_file() {
                return Err(AppError::io(format!(
                    "rollback snapshot file missing: {}",
                    entry.file_name
                )));
            }
            let bytes = fs::read(&saved)
                .map_err(|e| AppError::io(format!("read rollback file failed: {e}")))?;
            crate::store::atomic_write(&target, &bytes)?;
            restored_files += 1;
        } else if target.is_file() {
            fs::remove_file(&target)
                .map_err(|e| AppError::io(format!("remove migrated file during rollback failed: {e}")))?;
            restored_files += 1;
        }
    }

    let _ = fs::remove_dir_all(&store.rollback_dir);
    Ok(MigrationRollbackResult {
        restored: true,
        restored_files,
    })
}

fn save_rollback_snapshot(store: &AppStore) -> Result<(), AppError> {
    let _ = fs::remove_dir_all(&store.rollback_dir);
    fs::create_dir_all(&store.rollback_dir)
        .map_err(|e| AppError::io(format!("create migration rollback dir failed: {e}")))?;

    let tracked = ["settings.json", "queue.json", "history.json", "archive.txt"];
    let mut entries = Vec::with_capacity(tracked.len());
    for file_name in tracked {
        let src = store.data_dir().join(file_name);
        let existed = src.is_file();
        if existed {
            fs::copy(&src, store.rollback_dir.join(file_name))
                .map_err(|e| AppError::io(format!("snapshot {file_name} failed: {e}")))?;
        }
        entries.push(RollbackEntry {
            file_name: file_name.to_string(),
            existed,
        });
    }
    let manifest_bytes = serde_json::to_vec_pretty(&RollbackManifest { files: entries })
        .map_err(|e| AppError::internal(format!("serialize rollback manifest failed: {e}")))?;
    crate::store::atomic_write(&store.rollback_dir.join("snapshot_manifest.json"), &manifest_bytes)
}

fn read_json_value(path: &Path) -> Option<Value> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str::<Value>(&text).ok()
}

pub fn convert_legacy_settings_value(
    v: &Value,
    decrypt_proxy: bool,
) -> (PersistedSettings, bool, Option<String>) {
    let mut out = default_persisted_settings();
    if let Some(lang) = v.get("language").and_then(Value::as_str) {
        out.language = if lang.eq_ignore_ascii_case("en") {
            Language::En
        } else {
            Language::Ar
        };
    }
    if let Some(dir) = v.get("default_dir").and_then(Value::as_str) {
        if !dir.trim().is_empty() {
            out.default_dir = dir.trim().to_string();
        }
    }
    if let Some(q) = v.get("default_quality").and_then(Value::as_str) {
        if !q.trim().is_empty() {
            out.default_quality = q.trim().to_string();
        }
    }
    if let Some(cp) = v.get("conflict_policy").and_then(Value::as_str) {
        out.conflict_policy = match cp.trim().to_lowercase().as_str() {
            "skip" => ConflictPolicy::Skip,
            "overwrite" => ConflictPolicy::Overwrite,
            "ask" => ConflictPolicy::Ask,
            _ => ConflictPolicy::Rename,
        };
    }
    if let Some(c) = v.get("concurrent_downloads").and_then(Value::as_u64) {
        out.concurrent_downloads = (c as usize).clamp(1, 4);
    }
    if let Some(rl) = v.get("rate_limit_kbps").and_then(Value::as_u64) {
        out.rate_limit_kbps = rl.min(u32::MAX as u64) as u32;
    }
    if let Some(ac) = v.get("auto_clean_temp").and_then(Value::as_bool) {
        out.auto_clean_temp = ac;
    }
    if let Some(st) = v.get("socket_timeout").and_then(Value::as_u64) {
        out.socket_timeout = (st as u32).clamp(5, 300);
    }
    if let Some(rc) = v.get("retries_count").and_then(Value::as_u64) {
        out.retries_count = (rc as u32).clamp(0, 20);
    }
    if let Some(ft) = v.get("filename_template").and_then(Value::as_str) {
        if !ft.trim().is_empty() {
            out.filename_template = ft.trim().to_string();
        }
    }
    if let Some(tm) = v.get("theme_mode").and_then(Value::as_str) {
        let low = tm.trim().to_lowercase();
        if matches!(low.as_str(), "system" | "dark" | "light") {
            out.theme_mode = low;
        }
    }
    if let Some(b) = v.get("dark_true_black").and_then(Value::as_bool) {
        out.dark_true_black = b;
    }
    if let Some(b) = v.get("light_pure_white").and_then(Value::as_bool) {
        out.light_pure_white = b;
    }
    if let Some(b) = v.get("reduced_motion").and_then(Value::as_bool) {
        out.reduced_motion = b;
    }
    if let Some(arr) = v.get("pinned_folders").and_then(Value::as_array) {
        out.pinned_folders = arr
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .take(6)
            .collect();
    }
    if let Some(arr) = v.get("recent_folders").and_then(Value::as_array) {
        out.recent_folders = arr
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .take(6)
            .collect();
    }
    if let Some(ua) = v.get("use_download_archive").and_then(Value::as_bool) {
        out.use_download_archive = ua;
    }
    if let Some(pa) = v.get("post_queue_action").and_then(Value::as_str) {
        out.post_queue_action = match pa.trim().to_lowercase().as_str() {
            "exit" => PostQueueAction::Exit,
            "sleep" => PostQueueAction::Sleep,
            "shutdown" => PostQueueAction::Shutdown,
            _ => PostQueueAction::None,
        };
    }
    if let Some(af) = v.get("allow_power_action_on_failure").and_then(Value::as_bool) {
        out.allow_power_action_on_failure = af;
    }

    let mut proxy_ok = false;
    let mut warn = None;
    if decrypt_proxy {
        if let Some(raw_proxy) = v.get("proxy_url").and_then(Value::as_str) {
            let trimmed = raw_proxy.trim();
            if !trimmed.is_empty() {
                match unprotect_secret(trimmed) {
                    Ok(plain) => {
                        out.proxy_url = plain;
                        proxy_ok = true;
                    }
                    Err(e) => {
                        out.proxy_url = String::new();
                        warn = Some(format!(
                            "Could not decrypt legacy proxy credential: {}",
                            e.message
                        ));
                    }
                }
            }
        }
    }
    (out, proxy_ok, warn)
}

pub fn convert_legacy_queue_value(v: &Value) -> (u64, Vec<TaskRecord>, usize, usize) {
    let raw_tasks = match v.get("tasks").and_then(Value::as_array) {
        Some(a) => a,
        None => return (1, Vec::new(), 0, 0),
    };
    let mut max_id = v.get("next_task_id").and_then(Value::as_u64).unwrap_or(1).max(1);
    let mut seen = HashSet::new();
    let mut tasks = Vec::with_capacity(raw_tasks.len());
    let mut normalized_paused = 0usize;

    for raw in raw_tasks {
        let Some(tid) = raw.get("task_id").and_then(Value::as_u64) else {
            continue;
        };
        if !seen.insert(tid) {
            continue;
        }
        max_id = max_id.max(tid.saturating_add(1));
        let status_str = raw
            .get("status_key")
            .or_else(|| raw.get("status"))
            .and_then(Value::as_str)
            .unwrap_or("paused")
            .to_lowercase();
        let status = match status_str.as_str() {
            "finished" => TaskStatus::Finished,
            "partial_failure" => TaskStatus::PartialFailure,
            "skipped" => TaskStatus::Skipped,
            "skipped_archive" => TaskStatus::SkippedArchive,
            "cancelled" => TaskStatus::Cancelled,
            "error" => TaskStatus::Error,
            "paused" => TaskStatus::Paused,
            "queued" | "pending" | "extracting" | "downloading" | "processing" | "verifying" | "retrying" => {
                normalized_paused += 1;
                TaskStatus::Paused
            }
            _ => TaskStatus::Paused,
        };
        let dl_type = raw
            .get("download_type")
            .and_then(Value::as_str)
            .unwrap_or("");
        let qual = raw.get("quality_id").and_then(Value::as_str).unwrap_or("");
        let fmt_raw = raw.get("format").and_then(Value::as_str).unwrap_or("");
        let format = if dl_type.eq_ignore_ascii_case("audio")
            || qual.eq_ignore_ascii_case("mp3")
            || fmt_raw.eq_ignore_ascii_case("mp3")
        {
            DownloadFormat::Mp3
        } else {
            DownloadFormat::Mp4
        };
        let percent = raw
            .get("percent")
            .and_then(Value::as_f64)
            .filter(|x| x.is_finite())
            .unwrap_or(0.0)
            .clamp(0.0, 100.0);
        let parent_task_id = raw.get("parent_task_id").and_then(Value::as_u64);
        let dest_dir = raw
            .get("download_dir")
            .or_else(|| raw.get("dest_dir"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let filepath = raw
            .get("filepath")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let error_detail = raw
            .get("error_detail")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        tasks.push(TaskRecord {
            task_id: tid,
            attempt_id: raw
                .get("attempt_id")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| format!("mig_{tid}")),
            title: raw
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("Video")
                .to_string(),
            url: raw
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            format,
            dest_dir,
            status,
            percent,
            downloaded_bytes: raw.get("downloaded_bytes").and_then(Value::as_u64).unwrap_or(0),
            total_bytes: raw.get("total_bytes").and_then(Value::as_u64),
            speed_bps: None,
            eta_secs: None,
            filepath,
            file_size_bytes: raw.get("file_size_bytes").and_then(Value::as_u64),
            error_detail,
            parent_task_id,
            is_parent: raw.get("is_parent").and_then(Value::as_bool).unwrap_or(false),
            child_summary: None,
            use_archive: raw.get("use_archive").and_then(Value::as_bool).unwrap_or(false),
            conflict_policy: ConflictPolicy::Rename,
            quality_override: None,
            options: crate::models::DownloadOptions::default(),
            duplicate_key: None,
            updated_at_ms: now_ms(),
        });
    }

    let valid_ids: HashSet<u64> = tasks.iter().map(|t| t.task_id).collect();
    let mut parent_ids: HashSet<u64> = HashSet::new();
    let mut orphans_cleared = 0usize;
    for t in &mut tasks {
        if let Some(pid) = t.parent_task_id {
            if !valid_ids.contains(&pid) || pid == t.task_id {
                t.parent_task_id = None;
                orphans_cleared += 1;
            } else {
                parent_ids.insert(pid);
            }
        }
    }
    for t in &mut tasks {
        if parent_ids.contains(&t.task_id) {
            t.is_parent = true;
        }
    }

    (max_id, tasks, normalized_paused, orphans_cleared)
}

pub fn convert_history_values(arr: &[Value]) -> Vec<HistoryEntry> {
    let mut out = Vec::with_capacity(arr.len().min(crate::store::MAX_HISTORY_ENTRIES));
    for (idx, raw) in arr.iter().take(crate::store::MAX_HISTORY_ENTRIES).enumerate() {
        let Some(obj) = raw.as_object() else {
            continue;
        };
        let dl_type = obj.get("download_type").and_then(Value::as_str).unwrap_or("");
        let qual = obj.get("quality_id").and_then(Value::as_str).unwrap_or("");
        let fmt_raw = obj.get("format").and_then(Value::as_str).unwrap_or("");
        let format = if dl_type.eq_ignore_ascii_case("audio")
            || qual.eq_ignore_ascii_case("mp3")
            || fmt_raw.eq_ignore_ascii_case("mp3")
        {
            DownloadFormat::Mp3
        } else {
            DownloadFormat::Mp4
        };
        let filepath = obj
            .get("filepath")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let file_size_bytes = obj
            .get("file_size_bytes")
            .and_then(Value::as_u64)
            .unwrap_or_else(|| {
                if !filepath.is_empty() {
                    fs::metadata(&filepath).map(|m| m.len()).unwrap_or(0)
                } else {
                    0
                }
            });
        out.push(HistoryEntry {
            entry_id: obj
                .get("entry_id")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("mig_h_{}_{idx}", now_ms())),
            task_id: obj.get("task_id").and_then(Value::as_u64).unwrap_or(0),
            attempt_id: obj
                .get("attempt_id")
                .and_then(Value::as_str)
                .unwrap_or("migrated")
                .to_string(),
            title: obj
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("Video")
                .to_string(),
            url: obj
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            format,
            dest_dir: obj
                .get("download_dir")
                .or_else(|| obj.get("dest_dir"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            filepath,
            file_size_bytes,
            completed_at: obj
                .get("completed_at")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            sidecar_paths: Vec::new(),
        });
    }
    out
}
