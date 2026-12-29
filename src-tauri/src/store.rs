use crate::dpapi::{protect_secret, unprotect_secret};
use crate::error::{sanitize_sensitive_text, AppError};
use crate::models::{
    AppSettings, ChannelSubscription, ConflictPolicy, EngineUpdateState, HistoryEntry, Language,
    LifecycleState, PersistedSettings, PostQueueAction, ScheduledDownload, SettingsPatch,
    SponsorBlockMode, SubsMode, TaskRecord,
};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const MAX_HISTORY_ENTRIES: usize = 500;
pub const SETTINGS_VERSION: u32 = 1;
pub const QUEUE_VERSION: u32 = 1;
pub const HISTORY_VERSION: u32 = 1;
pub const SUBSCRIPTIONS_VERSION: u32 = 1;
pub const SCHEDULES_VERSION: u32 = 1;
pub const ERROR_LOG_MAX_BYTES: u64 = 524_288;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedSubscriptions {
    pub version: u32,
    pub subscriptions: Vec<ChannelSubscription>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedSchedules {
    pub version: u32,
    pub schedules: Vec<ScheduledDownload>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedQueue {
    pub version: u32,
    pub next_task_id: u64,
    pub tasks: Vec<TaskRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedHistory {
    pub version: u32,
    pub entries: Vec<HistoryEntry>,
}

#[derive(Debug, Clone)]
struct FileSnapshot {
    target: PathBuf,
    backup_path: Option<PathBuf>,
}

pub struct AppStore {
    data_dir: PathBuf,
    pub settings_path: PathBuf,
    pub queue_path: PathBuf,
    pub queue_recovery_path: PathBuf,
    pub history_path: PathBuf,
    pub archive_path: PathBuf,
    pub error_log_path: PathBuf,
    pub rollback_dir: PathBuf,
    pub subscriptions_path: PathBuf,
    pub schedules_path: PathBuf,
    pub lifecycle_path: PathBuf,
    pub bridge_state_path: PathBuf,
    pub paired_clients_path: PathBuf,
    pub engine_state_path: PathBuf,
    io_lock: Mutex<()>,
}

impl AppStore {
    pub fn open_default() -> Result<Self, AppError> {
        let dir = resolve_data_dir()?;
        Self::open_at(dir)
    }

    pub fn open_at(dir: PathBuf) -> Result<Self, AppError> {
        fs::create_dir_all(&dir)
            .map_err(|e| AppError::io(format!("create data dir failed: {e}")))?;
        Ok(Self {
            settings_path: dir.join("settings.json"),
            queue_path: dir.join("queue.json"),
            queue_recovery_path: dir.join("queue.recovery.json"),
            history_path: dir.join("history.json"),
            archive_path: dir.join("archive.txt"),
            error_log_path: dir.join("error.log"),
            rollback_dir: dir.join("migration_rollback"),
            subscriptions_path: dir.join("subscriptions.json"),
            schedules_path: dir.join("schedules.json"),
            lifecycle_path: dir.join("lifecycle.json"),
            bridge_state_path: dir.join("bridge_state.json"),
            paired_clients_path: dir.join("paired_clients.json"),
            engine_state_path: dir.join("engine_state.json"),
            data_dir: dir,
            io_lock: Mutex::new(()),
        })
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn load_persisted_settings(&self) -> Result<PersistedSettings, AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        self.load_persisted_settings_unlocked()
    }

    fn load_persisted_settings_unlocked(&self) -> Result<PersistedSettings, AppError> {
        let fallback = default_persisted_settings();
        if !self.settings_path.is_file() {
            return Ok(fallback);
        }
        let raw = fs::read_to_string(&self.settings_path)
            .map_err(|e| AppError::io(format!("read settings failed: {e}")))?;
        match serde_json::from_str::<PersistedSettings>(&raw) {
            Ok(mut parsed) => {
                normalize_persisted_settings(&mut parsed, &fallback.default_dir);
                if let Some(pctx) = crate::portable::resolve_portable_context() {
                    parsed.default_dir =
                        crate::portable::resolve_portable_download_dir(&parsed.default_dir, &pctx.exe_dir);
                }
                Ok(parsed)
            }
            Err(_) => {
                backup_corrupt(&self.settings_path);
                let _ = self.append_error_log_unlocked(
                    "store",
                    "settings.json was corrupt; backed up and restored defaults",
                );
                Ok(fallback)
            }
        }
    }

    pub fn load_settings(&self) -> Result<AppSettings, AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        let persisted = self.load_persisted_settings_unlocked()?;
        Ok(self.to_public_settings(&persisted))
    }

    pub fn load_decrypted_proxy(&self) -> Result<String, AppError> {
        let persisted = self.load_persisted_settings()?;
        unprotect_secret(&persisted.proxy_url)
    }

    fn to_public_settings(&self, p: &PersistedSettings) -> AppSettings {
        let proxy_configured = !p.proxy_url.trim().is_empty();
        let proxy_warning = if proxy_configured {
            match unprotect_secret(&p.proxy_url) {
                Ok(_) => None,
                Err(e) => {
                    let _ = self.append_error_log_unlocked(
                        "dpapi",
                        &format!("failed to decrypt stored proxy setting: {}", e.message),
                    );
                    Some("Stored proxy secret could not be decrypted on this user profile.".to_string())
                }
            }
        } else {
            None
        };

        AppSettings {
            version: SETTINGS_VERSION,
            language: p.language,
            default_dir: p.default_dir.clone(),
            default_quality: p.default_quality.clone(),
            conflict_policy: p.conflict_policy,
            concurrent_downloads: p.concurrent_downloads.clamp(1, 4),
            rate_limit_kbps: p.rate_limit_kbps,
            auto_clean_temp: p.auto_clean_temp,
            proxy_configured,
            proxy_warning,
            socket_timeout: p.socket_timeout.clamp(5, 300),
            retries_count: p.retries_count.clamp(0, 20),
            filename_template: p.filename_template.clone(),
            theme_mode: p.theme_mode.clone(),
            dark_true_black: p.dark_true_black,
            light_pure_white: p.light_pure_white,
            reduced_motion: p.reduced_motion,
            pinned_folders: p.pinned_folders.clone(),
            recent_folders: p.recent_folders.clone(),
            use_download_archive: p.use_download_archive,
            post_queue_action: p.post_queue_action,
            allow_power_action_on_failure: p.allow_power_action_on_failure,
            smart_download_enabled: p.smart_download_enabled,
            preferred_audio_lang: p.preferred_audio_lang.clone(),
            preferred_sub_langs: p.preferred_sub_langs.clone(),
            preferred_subs_mode: p.preferred_subs_mode,
            preferred_subs_auto: p.preferred_subs_auto,
            sponsorblock_mode: p.sponsorblock_mode,
            sponsorblock_categories: p.sponsorblock_categories.clone(),
            embed_metadata: p.embed_metadata,
            embed_chapters: p.embed_chapters,
            embed_thumbnail: p.embed_thumbnail,
            create_playlist_subfolder: p.create_playlist_subfolder,
            number_playlist_files: p.number_playlist_files,
            minimize_to_tray: p.minimize_to_tray,
            start_with_windows: p.start_with_windows,
            auto_check_app_updates: p.auto_check_app_updates,
            skip_update_download_on_metered: p.skip_update_download_on_metered,
            clipboard_watch_enabled: p.clipboard_watch_enabled,
            clipboard_quiet_mode: p.clipboard_quiet_mode,
            taskbar_numeric_overlay_enabled: p.taskbar_numeric_overlay_enabled,
            notifications_enabled: p.notifications_enabled,
            notification_privacy_mode: p.notification_privacy_mode,
            global_hotkey_enabled: p.global_hotkey_enabled,
            global_hotkey_chord: p.global_hotkey_chord.clone(),
            jump_list_enabled: p.jump_list_enabled,
            pinned_taskbar_task_id: p.pinned_taskbar_task_id,
            completed_downloads_count: p.completed_downloads_count,
            community_prompt_dismissed: p.community_prompt_dismissed,
            update_snoozed_until_ms: p.update_snoozed_until_ms,
            last_seen_whats_new_version: p.last_seen_whats_new_version.clone(),
            extension_enabled: p.extension_enabled,
            portable_native_host_connected: p.portable_native_host_connected,
            last_extension_dir: p.last_extension_dir.clone(),
        }
    }

    pub fn save_persisted_settings(&self, settings: &PersistedSettings) -> Result<(), AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        let mut normalized = settings.clone();
        let fallback_dir = default_download_dir();
        normalize_persisted_settings(&mut normalized, &fallback_dir);
        if let Some(pctx) = crate::portable::resolve_portable_context() {
            normalized.default_dir =
                crate::portable::normalize_portable_dir_for_save(&normalized.default_dir, &pctx.exe_dir);
        }
        if !normalized.proxy_url.trim().is_empty() {
            normalized.proxy_url = protect_secret(&normalized.proxy_url)?;
        }
        let json = serde_json::to_string_pretty(&normalized)
            .map_err(|e| AppError::internal(format!("serialize settings failed: {e}")))?;
        atomic_write(&self.settings_path, json.as_bytes())
    }

    pub fn update_settings(&self, patch: SettingsPatch) -> Result<AppSettings, AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        let mut current = self.load_persisted_settings_unlocked()?;
        if let Some(lang) = patch.language {
            current.language = lang;
        }
        if let Some(dir) = patch.default_dir {
            current.default_dir = dir;
        }
        if let Some(q) = patch.default_quality {
            current.default_quality = q;
        }
        if let Some(cp) = patch.conflict_policy {
            current.conflict_policy = cp;
        }
        if let Some(c) = patch.concurrent_downloads {
            current.concurrent_downloads = c.clamp(1, 4);
        }
        if let Some(rl) = patch.rate_limit_kbps {
            current.rate_limit_kbps = rl;
        }
        if let Some(ac) = patch.auto_clean_temp {
            current.auto_clean_temp = ac;
        }
        if let Some(proxy_plain) = patch.proxy_url {
            let trimmed = proxy_plain.trim();
            current.proxy_url = if trimmed.is_empty() {
                String::new()
            } else {
                protect_secret(trimmed)?
            };
        }
        if let Some(st) = patch.socket_timeout {
            current.socket_timeout = st.clamp(5, 300);
        }
        if let Some(rc) = patch.retries_count {
            current.retries_count = rc.clamp(0, 20);
        }
        if let Some(ft) = patch.filename_template {
            let trimmed = ft.trim();
            if !trimmed.is_empty() {
                current.filename_template = trimmed.to_string();
            }
        }
        if let Some(tm) = patch.theme_mode {
            let low = tm.trim().to_lowercase();
            if matches!(low.as_str(), "system" | "dark" | "light") {
                current.theme_mode = low;
            }
        }
        if let Some(v) = patch.dark_true_black {
            current.dark_true_black = v;
        }
        if let Some(v) = patch.light_pure_white {
            current.light_pure_white = v;
        }
        if let Some(v) = patch.reduced_motion {
            current.reduced_motion = v;
        }
        if let Some(pf) = patch.pinned_folders {
            current.pinned_folders = dedup_paths(pf, 6);
        }
        if let Some(rf) = patch.recent_folders {
            current.recent_folders = dedup_paths(rf, 6);
        }
        if let Some(ua) = patch.use_download_archive {
            current.use_download_archive = ua;
        }
        if let Some(pa) = patch.post_queue_action {
            current.post_queue_action = pa;
        }
        if let Some(allow_fail) = patch.allow_power_action_on_failure {
            current.allow_power_action_on_failure = allow_fail;
        }
        if let Some(v) = patch.smart_download_enabled {
            current.smart_download_enabled = v;
        }
        if let Some(v) = patch.preferred_audio_lang {
            current.preferred_audio_lang = v.trim().to_ascii_lowercase();
        }
        if let Some(v) = patch.preferred_sub_langs {
            current.preferred_sub_langs = v.trim().to_ascii_lowercase();
        }
        if let Some(v) = patch.preferred_subs_mode {
            current.preferred_subs_mode = v;
        }
        if let Some(v) = patch.preferred_subs_auto {
            current.preferred_subs_auto = v;
        }
        if let Some(v) = patch.sponsorblock_mode {
            current.sponsorblock_mode = v;
        }
        if let Some(cats) = patch.sponsorblock_categories {
            current.sponsorblock_categories = crate::media_ops::filter_sponsorblock_categories(&cats);
        }
        if let Some(v) = patch.embed_metadata {
            current.embed_metadata = v;
        }
        if let Some(v) = patch.embed_chapters {
            current.embed_chapters = v;
        }
        if let Some(v) = patch.embed_thumbnail {
            current.embed_thumbnail = v;
        }
        if let Some(v) = patch.create_playlist_subfolder {
            current.create_playlist_subfolder = v;
        }
        if let Some(v) = patch.number_playlist_files {
            current.number_playlist_files = v;
        }
        if let Some(v) = patch.minimize_to_tray {
            current.minimize_to_tray = v;
        }
        if let Some(v) = patch.start_with_windows {
            current.start_with_windows = v;
        }
        if let Some(v) = patch.auto_check_app_updates {
            current.auto_check_app_updates = v;
        }
        if let Some(v) = patch.skip_update_download_on_metered {
            current.skip_update_download_on_metered = v;
        }
        if let Some(v) = patch.clipboard_watch_enabled {
            current.clipboard_watch_enabled = v;
        }
        if let Some(v) = patch.clipboard_quiet_mode {
            current.clipboard_quiet_mode = v;
        }
        if let Some(v) = patch.taskbar_numeric_overlay_enabled {
            current.taskbar_numeric_overlay_enabled = v;
        }
        if let Some(v) = patch.notifications_enabled {
            current.notifications_enabled = v;
        }
        if let Some(v) = patch.notification_privacy_mode {
            current.notification_privacy_mode = v;
        }
        if let Some(v) = patch.global_hotkey_enabled {
            current.global_hotkey_enabled = v;
        }
        if let Some(v) = patch.global_hotkey_chord {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                current.global_hotkey_chord = trimmed.to_string();
            }
        }
        if let Some(v) = patch.jump_list_enabled {
            current.jump_list_enabled = v;
        }
        if let Some(v) = patch.pinned_taskbar_task_id {
            current.pinned_taskbar_task_id = if v == 0 { None } else { Some(v) };
        }
        if let Some(v) = patch.completed_downloads_count {
            current.completed_downloads_count = v;
        }
        if let Some(v) = patch.community_prompt_dismissed {
            current.community_prompt_dismissed = v;
        }
        if let Some(v) = patch.update_snoozed_until_ms {
            current.update_snoozed_until_ms = if v == 0 {
                None
            } else {
                crate::app_updater::clamp_snooze_until(Some(v), now_ms())
            };
        }
        if let Some(v) = patch.last_seen_whats_new_version {
            let trimmed = v.trim();
            current.last_seen_whats_new_version = if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            };
        }
        if let Some(v) = patch.extension_enabled {
            current.extension_enabled = v;
        }
        if let Some(v) = patch.portable_native_host_connected {
            current.portable_native_host_connected = v;
        }
        if let Some(v) = patch.last_extension_dir {
            let trimmed = v.trim();
            current.last_extension_dir = if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            };
        }
        let fallback_dir = default_download_dir();
        normalize_persisted_settings(&mut current, &fallback_dir);
        let mut to_write = current.clone();
        if let Some(pctx) = crate::portable::resolve_portable_context() {
            to_write.default_dir =
                crate::portable::normalize_portable_dir_for_save(&to_write.default_dir, &pctx.exe_dir);
            current.default_dir =
                crate::portable::resolve_portable_download_dir(&current.default_dir, &pctx.exe_dir);
        }
        let json = serde_json::to_string_pretty(&to_write)
            .map_err(|e| AppError::internal(format!("serialize settings failed: {e}")))?;
        atomic_write(&self.settings_path, json.as_bytes())?;
        Ok(self.to_public_settings(&current))
    }

    /// Atomically increments the local verified-download counter under io_lock (zero network calls).
    pub fn increment_completed_downloads_count(&self) -> Result<AppSettings, AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        let mut current = self.load_persisted_settings_unlocked()?;
        current.completed_downloads_count = current.completed_downloads_count.saturating_add(1);
        let fallback_dir = default_download_dir();
        normalize_persisted_settings(&mut current, &fallback_dir);
        let mut to_write = current.clone();
        if let Some(pctx) = crate::portable::resolve_portable_context() {
            to_write.default_dir =
                crate::portable::normalize_portable_dir_for_save(&to_write.default_dir, &pctx.exe_dir);
            current.default_dir =
                crate::portable::resolve_portable_download_dir(&current.default_dir, &pctx.exe_dir);
        }
        let json = serde_json::to_string_pretty(&to_write)
            .map_err(|e| AppError::internal(format!("serialize settings failed: {e}")))?;
        atomic_write(&self.settings_path, json.as_bytes())?;
        Ok(self.to_public_settings(&current))
    }

    pub fn load_queue(&self) -> Result<(u64, Vec<TaskRecord>), AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        let (mut max_id, mut tasks) = if !self.queue_path.is_file() {
            (1u64, Vec::new())
        } else {
            let raw = fs::read_to_string(&self.queue_path)
                .map_err(|e| AppError::io(format!("read queue failed: {e}")))?;
            match serde_json::from_str::<PersistedQueue>(&raw) {
                Ok(pq) => (pq.next_task_id.max(1), pq.tasks),
                Err(_) => {
                    backup_corrupt(&self.queue_path);
                    let _ = self.append_error_log_unlocked(
                        "store",
                        "queue.json was corrupt; backed up and started with empty queue",
                    );
                    (1u64, Vec::new())
                }
            }
        };

        // Merge any emergency recovery snapshot saved when a prior queue.json write failed,
        // without duplicating existing tasks (matched by task_id or attempt_id).
        if self.queue_recovery_path.is_file() {
            if let Ok(rec_raw) = fs::read_to_string(&self.queue_recovery_path) {
                if let Ok(rec_pq) = serde_json::from_str::<PersistedQueue>(&rec_raw) {
                    max_id = max_id.max(rec_pq.next_task_id);
                    let mut existing_ids: HashSet<u64> = tasks.iter().map(|t| t.task_id).collect();
                    let mut existing_attempts: HashSet<String> =
                        tasks.iter().map(|t| t.attempt_id.clone()).collect();
                    let mut merged = 0usize;
                    for t in rec_pq.tasks {
                        if !existing_ids.contains(&t.task_id)
                            && !existing_attempts.contains(&t.attempt_id)
                        {
                            existing_ids.insert(t.task_id);
                            existing_attempts.insert(t.attempt_id.clone());
                            tasks.push(t);
                            merged += 1;
                        }
                    }
                    if merged > 0 {
                        let _ = self.append_error_log_unlocked(
                            "store",
                            &format!(
                                "Recovered {merged} task(s) from queue.recovery.json without duplication"
                            ),
                        );
                    }
                    let _ = fs::remove_file(&self.queue_recovery_path);
                }
            }
        }

        let valid_ids: HashSet<u64> = tasks.iter().map(|t| t.task_id).collect();
        for task in &mut tasks {
            max_id = max_id.max(task.task_id.saturating_add(1));
            if let Some(pid) = task.parent_task_id {
                if !valid_ids.contains(&pid) || pid == task.task_id {
                    task.parent_task_id = None;
                }
            }
            if task.status.is_queued_or_active() && !task.is_parent {
                task.status = crate::models::TaskStatus::Paused;
                task.speed_bps = None;
                task.eta_secs = None;
            }
        }
        Ok((max_id, tasks))
    }

    pub fn save_queue(&self, next_task_id: u64, tasks: &[TaskRecord]) -> Result<(), AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        let payload = PersistedQueue {
            version: QUEUE_VERSION,
            next_task_id,
            tasks: tasks.to_vec(),
        };
        let json = serde_json::to_string_pretty(&payload)
            .map_err(|e| AppError::internal(format!("serialize queue failed: {e}")))?;
        atomic_write(&self.queue_path, json.as_bytes())?;
        // Clear any stale emergency recovery snapshot once primary queue.json commits cleanly.
        if self.queue_recovery_path.is_file() {
            let _ = fs::remove_file(&self.queue_recovery_path);
        }
        Ok(())
    }

    /// Write an emergency recovery snapshot when primary queue.json save fails (e.g., lock/ACL).
    pub fn save_queue_recovery(
        &self,
        next_task_id: u64,
        tasks: &[TaskRecord],
    ) -> Result<(), AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        let payload = PersistedQueue {
            version: QUEUE_VERSION,
            next_task_id,
            tasks: tasks.to_vec(),
        };
        let json = serde_json::to_string_pretty(&payload)
            .map_err(|e| AppError::internal(format!("serialize queue recovery failed: {e}")))?;
        atomic_write(&self.queue_recovery_path, json.as_bytes())
    }

    pub fn load_history(&self) -> Result<Vec<HistoryEntry>, AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        self.load_history_unlocked()
    }

    fn load_history_unlocked(&self) -> Result<Vec<HistoryEntry>, AppError> {
        if !self.history_path.is_file() {
            return Ok(Vec::new());
        }
        let raw = fs::read_to_string(&self.history_path)
            .map_err(|e| AppError::io(format!("read history failed: {e}")))?;
        match serde_json::from_str::<PersistedHistory>(&raw) {
            Ok(ph) => Ok(ph.entries),
            Err(_) => {
                backup_corrupt(&self.history_path);
                let _ = self.append_error_log_unlocked(
                    "store",
                    "history.json was corrupt; backed up and started empty",
                );
                Ok(Vec::new())
            }
        }
    }

    pub fn save_history(&self, entries: &[HistoryEntry]) -> Result<(), AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        let mut trimmed = entries.to_vec();
        trimmed.truncate(MAX_HISTORY_ENTRIES);
        let payload = PersistedHistory {
            version: HISTORY_VERSION,
            entries: trimmed,
        };
        let json = serde_json::to_string_pretty(&payload)
            .map_err(|e| AppError::internal(format!("serialize history failed: {e}")))?;
        atomic_write(&self.history_path, json.as_bytes())
    }

    pub fn add_history_entry(&self, entry: HistoryEntry) -> Result<Vec<HistoryEntry>, AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        let mut entries = self.load_history_unlocked()?;
        entries.insert(0, entry);
        entries.truncate(MAX_HISTORY_ENTRIES);
        let payload = PersistedHistory {
            version: HISTORY_VERSION,
            entries: entries.clone(),
        };
        let json = serde_json::to_string_pretty(&payload)
            .map_err(|e| AppError::internal(format!("serialize history failed: {e}")))?;
        atomic_write(&self.history_path, json.as_bytes())?;
        Ok(entries)
    }

    pub fn remove_history_entry(&self, entry_id: &str) -> Result<Option<HistoryEntry>, AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        let mut entries = self.load_history_unlocked()?;
        let Some(pos) = entries.iter().position(|e| e.entry_id == entry_id) else {
            return Ok(None);
        };
        let removed = entries.remove(pos);
        let payload = PersistedHistory {
            version: HISTORY_VERSION,
            entries,
        };
        let json = serde_json::to_string_pretty(&payload)
            .map_err(|e| AppError::internal(format!("serialize history failed: {e}")))?;
        atomic_write(&self.history_path, json.as_bytes())?;
        Ok(Some(removed))
    }

    pub fn load_archive_entries(&self) -> Result<Vec<String>, AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        self.load_archive_entries_unlocked()
    }

    fn load_archive_entries_unlocked(&self) -> Result<Vec<String>, AppError> {
        if !self.archive_path.is_file() {
            return Ok(Vec::new());
        }
        let raw = fs::read_to_string(&self.archive_path)
            .map_err(|e| AppError::io(format!("read archive.txt failed: {e}")))?;
        Ok(parse_archive_text(&raw))
    }

    pub fn save_archive_entries(&self, entries: &[String]) -> Result<(), AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        let text = format_archive_text(entries);
        atomic_write(&self.archive_path, text.as_bytes())
    }

    pub fn remove_archive_entry(&self, target: &str) -> Result<bool, AppError> {
        let key = target.trim();
        if key.is_empty() {
            return Ok(false);
        }
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        let entries = self.load_archive_entries_unlocked()?;
        let filtered: Vec<String> = entries
            .iter()
            .filter(|e| e.as_str() != key && !e.ends_with(&format!(" {key}")))
            .cloned()
            .collect();
        if filtered.len() == entries.len() {
            return Ok(false);
        }
        atomic_write(&self.archive_path, format_archive_text(&filtered).as_bytes())?;
        Ok(true)
    }

    pub fn clear_archive(&self) -> Result<(), AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        atomic_write(&self.archive_path, b"")
    }

    pub fn append_error_log(&self, source: &str, message: &str) -> Result<(), AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        self.append_error_log_unlocked(source, message)
    }

    fn append_error_log_unlocked(&self, source: &str, message: &str) -> Result<(), AppError> {
        if let Ok(meta) = fs::metadata(&self.error_log_path) {
            if meta.len() >= ERROR_LOG_MAX_BYTES {
                let rotated = self.data_dir.join("error.log.1");
                let _ = fs::remove_file(&rotated);
                let _ = fs::rename(&self.error_log_path, &rotated);
            }
        }
        let safe_src = sanitize_sensitive_text(source);
        let safe_msg = sanitize_sensitive_text(message);
        let ts = Local::now().format("%Y-%m-%d %H:%M:%S");
        let line = format!("[{ts}] [{safe_src}] {safe_msg}\n");
        let mut fh = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.error_log_path)
            .map_err(|e| AppError::io(format!("open error.log failed: {e}")))?;
        fh.write_all(line.as_bytes())
            .and_then(|_| fh.sync_all())
            .map_err(|e| AppError::io(format!("write error.log failed: {e}")))
    }

    pub fn read_error_log_tail(&self, max_lines: usize) -> Result<String, AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        if !self.error_log_path.is_file() {
            return Ok(String::new());
        }
        let raw = fs::read_to_string(&self.error_log_path)
            .map_err(|e| AppError::io(format!("read error.log failed: {e}")))?;
        let lines: Vec<&str> = raw.lines().collect();
        let take_n = max_lines.clamp(1, 500);
        let start = lines.len().saturating_sub(take_n);
        Ok(lines[start..].join("\n"))
    }

    /// Transactional all-or-nothing commit of arbitrary store files with automatic byte-for-byte rollback.
    pub fn commit_files_transactional<F>(
        &self,
        writes: &[(PathBuf, Vec<u8>)],
        mut after_step_hook: F,
    ) -> Result<(), AppError>
    where
        F: FnMut(usize) -> Result<(), AppError>,
    {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;

        let tx_id = uuid::Uuid::new_v4().simple().to_string();
        let stage_dir = self.data_dir.join(format!(".rf_tx_stage_{tx_id}"));
        let snap_dir = self.data_dir.join(format!(".rf_tx_snap_{tx_id}"));

        fs::create_dir_all(&stage_dir)
            .map_err(|e| AppError::io(format!("create tx stage dir failed: {e}")))?;
        fs::create_dir_all(&snap_dir)
            .map_err(|e| AppError::io(format!("create tx rollback dir failed: {e}")))?;

        let mut staged_paths: Vec<PathBuf> = Vec::with_capacity(writes.len());
        let mut snapshots: Vec<FileSnapshot> = Vec::with_capacity(writes.len());

        let cleanup_dirs = || {
            let _ = fs::remove_dir_all(&stage_dir);
            let _ = fs::remove_dir_all(&snap_dir);
        };

        // 1. Stage new contents and snapshot existing targets.
        for (idx, (target, bytes)) in writes.iter().enumerate() {
            let staged = stage_dir.join(format!("item_{idx}.bin"));
            if let Err(e) = write_synced_file(&staged, bytes) {
                cleanup_dirs();
                return Err(e);
            }
            staged_paths.push(staged);

            let backup_path = if target.is_file() {
                let bp = snap_dir.join(format!("orig_{idx}.bin"));
                if let Err(e) = fs::copy(target, &bp) {
                    cleanup_dirs();
                    return Err(AppError::io(format!(
                        "snapshot existing file failed: {e}"
                    )));
                }
                Some(bp)
            } else {
                None
            };
            snapshots.push(FileSnapshot {
                target: target.clone(),
                backup_path,
            });
        }

        // 2. Replace targets sequentially; on ANY failure, restore ALL previous files byte-for-byte.
        let mut committed_count = 0usize;
        let mut tx_err: Option<AppError> = None;

        for (idx, (target, _)) in writes.iter().enumerate() {
            let staged = &staged_paths[idx];
            if let Err(e) = rename_with_retry(staged, target) {
                tx_err = Some(e);
                break;
            }
            committed_count = idx + 1;
            if let Err(hook_err) = after_step_hook(committed_count) {
                tx_err = Some(hook_err);
                break;
            }
        }

        if let Some(err) = tx_err {
            let mut rollback_errs: Vec<String> = Vec::new();
            for snap in snapshots.iter().take(committed_count).rev() {
                match &snap.backup_path {
                    Some(orig_bp) => {
                        let tmp_restore = snap_dir.join(format!(
                            "restore_{}.tmp",
                            uuid::Uuid::new_v4().simple()
                        ));
                        let copy_ok = fs::copy(orig_bp, &tmp_restore).is_ok();
                        if !copy_ok || rename_with_retry(&tmp_restore, &snap.target).is_err() {
                            rollback_errs.push(snap.target.to_string_lossy().to_string());
                        }
                    }
                    None => {
                        if snap.target.is_file() && fs::remove_file(&snap.target).is_err() {
                            rollback_errs.push(snap.target.to_string_lossy().to_string());
                        }
                    }
                }
            }
            cleanup_dirs();
            let detail = if rollback_errs.is_empty() {
                format!("transaction aborted and rolled back cleanly: {}", err.message)
            } else {
                format!(
                    "transaction aborted ({}); rollback errors on {} file(s)",
                    err.message,
                    rollback_errs.len()
                )
            };
            let _ = self.append_error_log_unlocked("tx_store", &detail);
            return Err(AppError::io(detail));
        }

        cleanup_dirs();
        Ok(())
    }

    pub fn has_migration_rollback(&self) -> bool {
        self.rollback_dir.join("snapshot_manifest.json").is_file()
    }

    // ---------- RF05 Atomic Persistence: Subscriptions, Schedules, Lifecycle, Engine ----------

    pub fn load_subscriptions(&self) -> Result<Vec<ChannelSubscription>, AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        if !self.subscriptions_path.is_file() {
            return Ok(Vec::new());
        }
        let raw = fs::read_to_string(&self.subscriptions_path)
            .map_err(|e| AppError::io(format!("read subscriptions failed: {e}")))?;
        match serde_json::from_str::<PersistedSubscriptions>(&raw) {
            Ok(p) => Ok(p.subscriptions),
            Err(_) => {
                backup_corrupt(&self.subscriptions_path);
                let _ = self.append_error_log_unlocked(
                    "store",
                    "subscriptions.json was corrupt; backed up and started empty",
                );
                Ok(Vec::new())
            }
        }
    }

    pub fn save_subscriptions(&self, subscriptions: &[ChannelSubscription]) -> Result<(), AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        let payload = PersistedSubscriptions {
            version: SUBSCRIPTIONS_VERSION,
            subscriptions: subscriptions.to_vec(),
        };
        let json = serde_json::to_string_pretty(&payload)
            .map_err(|e| AppError::internal(format!("serialize subscriptions failed: {e}")))?;
        atomic_write(&self.subscriptions_path, json.as_bytes())
    }

    pub fn load_schedules(&self) -> Result<Vec<ScheduledDownload>, AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        if !self.schedules_path.is_file() {
            return Ok(Vec::new());
        }
        let raw = fs::read_to_string(&self.schedules_path)
            .map_err(|e| AppError::io(format!("read schedules failed: {e}")))?;
        match serde_json::from_str::<PersistedSchedules>(&raw) {
            Ok(p) => Ok(p.schedules),
            Err(_) => {
                backup_corrupt(&self.schedules_path);
                let _ = self.append_error_log_unlocked(
                    "store",
                    "schedules.json was corrupt; backed up and started empty",
                );
                Ok(Vec::new())
            }
        }
    }

    pub fn save_schedules(&self, schedules: &[ScheduledDownload]) -> Result<(), AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        let payload = PersistedSchedules {
            version: SCHEDULES_VERSION,
            schedules: schedules.to_vec(),
        };
        let json = serde_json::to_string_pretty(&payload)
            .map_err(|e| AppError::internal(format!("serialize schedules failed: {e}")))?;
        atomic_write(&self.schedules_path, json.as_bytes())
    }

    pub fn load_lifecycle(&self) -> Result<LifecycleState, AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        if !self.lifecycle_path.is_file() {
            return Ok(LifecycleState::default());
        }
        let raw = fs::read_to_string(&self.lifecycle_path)
            .map_err(|e| AppError::io(format!("read lifecycle failed: {e}")))?;
        match serde_json::from_str::<LifecycleState>(&raw) {
            Ok(s) => Ok(s),
            Err(_) => {
                backup_corrupt(&self.lifecycle_path);
                Ok(LifecycleState::default())
            }
        }
    }

    pub fn save_lifecycle(&self, state: &LifecycleState) -> Result<(), AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        let json = serde_json::to_string_pretty(state)
            .map_err(|e| AppError::internal(format!("serialize lifecycle failed: {e}")))?;
        atomic_write(&self.lifecycle_path, json.as_bytes())
    }

    pub fn load_engine_state(&self) -> Result<EngineUpdateState, AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        if !self.engine_state_path.is_file() {
            return Ok(EngineUpdateState {
                status: "idle".to_string(),
                ..Default::default()
            });
        }
        let raw = fs::read_to_string(&self.engine_state_path)
            .map_err(|e| AppError::io(format!("read engine_state failed: {e}")))?;
        match serde_json::from_str::<EngineUpdateState>(&raw) {
            Ok(s) => Ok(s),
            Err(_) => {
                backup_corrupt(&self.engine_state_path);
                Ok(EngineUpdateState {
                    status: "idle".to_string(),
                    ..Default::default()
                })
            }
        }
    }

    pub fn save_engine_state(&self, state: &EngineUpdateState) -> Result<(), AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        let json = serde_json::to_string_pretty(state)
            .map_err(|e| AppError::internal(format!("serialize engine_state failed: {e}")))?;
        atomic_write(&self.engine_state_path, json.as_bytes())
    }
}

pub fn parse_archive_text(raw: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut entries = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if seen.insert(trimmed.to_string()) {
            entries.push(trimmed.to_string());
        }
    }
    entries
}

pub fn format_archive_text(entries: &[String]) -> String {
    if entries.is_empty() {
        String::new()
    } else {
        format!("{}\n", entries.join("\n"))
    }
}

pub fn resolve_data_dir() -> Result<PathBuf, AppError> {
    if let Some(pctx) = crate::portable::resolve_portable_context() {
        return Ok(pctx.data_dir);
    }
    if let Ok(override_dir) = std::env::var("REELFINCH_DATA_DIR") {
        let trimmed = override_dir.trim();
        if !trimmed.is_empty() {
            return Ok(PathBuf::from(trimmed));
        }
    }
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        let trimmed = local_app_data.trim();
        if !trimmed.is_empty() {
            return Ok(PathBuf::from(trimmed).join("ReelFinch"));
        }
    }
    Err(AppError::io(
        "could not resolve LOCALAPPDATA or REELFINCH_DATA_DIR",
    ))
}

fn default_download_dir() -> String {
    if let Some(pctx) = crate::portable::resolve_portable_context() {
        return pctx.downloads_dir.to_string_lossy().to_string();
    }
    std::env::var("USERPROFILE")
        .ok()
        .map(|p| PathBuf::from(p).join("Downloads"))
        .filter(|p| p.is_dir())
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default()
}

pub fn default_persisted_settings() -> PersistedSettings {
    PersistedSettings {
        version: SETTINGS_VERSION,
        language: Language::Ar,
        default_dir: default_download_dir(),
        default_quality: "1080".to_string(),
        conflict_policy: ConflictPolicy::Rename,
        concurrent_downloads: 1,
        rate_limit_kbps: 0,
        auto_clean_temp: true,
        proxy_url: String::new(),
        socket_timeout: 30,
        retries_count: 5,
        filename_template: "{title}".to_string(),
        theme_mode: "system".to_string(),
        dark_true_black: false,
        light_pure_white: false,
        reduced_motion: false,
        pinned_folders: Vec::new(),
        recent_folders: Vec::new(),
        use_download_archive: false,
        post_queue_action: PostQueueAction::None,
        allow_power_action_on_failure: false,
        smart_download_enabled: false,
        preferred_audio_lang: String::new(),
        preferred_sub_langs: String::new(),
        preferred_subs_mode: SubsMode::Off,
        preferred_subs_auto: false,
        sponsorblock_mode: SponsorBlockMode::Off,
        sponsorblock_categories: vec!["sponsor".to_string()],
        embed_metadata: true,
        embed_chapters: true,
        embed_thumbnail: false,
        create_playlist_subfolder: true,
        number_playlist_files: true,
        minimize_to_tray: false,
        start_with_windows: false,
        auto_check_app_updates: true,
        skip_update_download_on_metered: true,
        clipboard_watch_enabled: false,
        clipboard_quiet_mode: false,
        taskbar_numeric_overlay_enabled: true,
        notifications_enabled: true,
        notification_privacy_mode: false,
        global_hotkey_enabled: false,
        global_hotkey_chord: "Ctrl+Shift+Y".to_string(),
        jump_list_enabled: false,
        pinned_taskbar_task_id: None,
        completed_downloads_count: 0,
        community_prompt_dismissed: false,
        update_snoozed_until_ms: None,
        last_seen_whats_new_version: None,
        extension_enabled: true,
        portable_native_host_connected: false,
        last_extension_dir: None,
    }
}

fn normalize_persisted_settings(s: &mut PersistedSettings, fallback_dir: &str) {
    s.version = SETTINGS_VERSION;
    s.update_snoozed_until_ms = crate::app_updater::clamp_snooze_until(s.update_snoozed_until_ms, now_ms());
    if s.default_dir.trim().is_empty() {
        s.default_dir = fallback_dir.to_string();
    }
    s.concurrent_downloads = s.concurrent_downloads.clamp(1, 4);
    s.socket_timeout = s.socket_timeout.clamp(5, 300);
    s.retries_count = s.retries_count.clamp(0, 20);
    if s.default_quality.trim().is_empty() {
        s.default_quality = "1080".to_string();
    }
    if s.filename_template.trim().is_empty() {
        s.filename_template = "{title}".to_string();
    }
    let tm = s.theme_mode.trim().to_lowercase();
    s.theme_mode = if matches!(tm.as_str(), "system" | "dark" | "light") {
        tm
    } else {
        "system".to_string()
    };
    s.pinned_folders = dedup_paths(std::mem::take(&mut s.pinned_folders), 6);
    s.recent_folders = dedup_paths(std::mem::take(&mut s.recent_folders), 6);
    s.sponsorblock_categories = crate::media_ops::filter_sponsorblock_categories(&s.sponsorblock_categories);
}

fn dedup_paths(input: Vec<String>, limit: usize) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for p in input {
        let trimmed = p.trim();
        if trimmed.is_empty() {
            continue;
        }
        let key = if cfg!(windows) {
            trimmed.to_lowercase()
        } else {
            trimmed.to_string()
        };
        if seen.insert(key) {
            out.push(trimmed.to_string());
            if out.len() >= limit {
                break;
            }
        }
    }
    out
}

fn backup_corrupt(path: &Path) {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let mut name = path.as_os_str().to_os_string();
    name.push(format!(".corrupt.{ts}.bak"));
    let _ = fs::copy(path, PathBuf::from(name));
}

fn write_synced_file(path: &Path, bytes: &[u8]) -> Result<(), AppError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| AppError::io(format!("create parent failed: {e}")))?;
    }
    let mut file = File::create(path)
        .map_err(|e| AppError::io(format!("create temp file failed: {e}")))?;
    if let Err(e) = file.write_all(bytes).and_then(|_| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(AppError::io(format!("write temp file failed: {e}")));
    }
    Ok(())
}

fn rename_with_retry(from: &Path, to: &Path) -> Result<(), AppError> {
    for attempt in 0..6 {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) if attempt < 5 && e.kind() == std::io::ErrorKind::PermissionDenied => {
                thread::sleep(Duration::from_millis(15 * (attempt + 1)));
            }
            Err(e) => {
                return Err(AppError::io(format!("atomic replace failed: {e}")));
            }
        }
    }
    Err(AppError::io("atomic replace exhausted retries"))
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), AppError> {
    let parent = path
        .parent()
        .ok_or_else(|| AppError::io("target path has no parent directory"))?;
    fs::create_dir_all(parent).map_err(|e| AppError::io(format!("create parent failed: {e}")))?;
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("data.json");
    let unique = uuid::Uuid::new_v4().simple();
    let tmp_path = parent.join(format!(".{file_name}.{unique}.tmp"));

    write_synced_file(&tmp_path, bytes)?;
    if let Err(e) = rename_with_retry(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(e);
    }
    Ok(())
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{DownloadFormat, DownloadOptions, TaskStatus};

    fn dummy_task(id: u64, attempt: &str) -> TaskRecord {
        TaskRecord {
            task_id: id,
            attempt_id: attempt.to_string(),
            title: format!("Task {id}"),
            url: format!("http://127.0.0.1/v{id}.mp4"),
            format: DownloadFormat::Mp4,
            dest_dir: ".".to_string(),
            status: TaskStatus::Downloading,
            percent: 10.0,
            downloaded_bytes: 100,
            total_bytes: Some(1000),
            speed_bps: None,
            eta_secs: None,
            filepath: None,
            file_size_bytes: None,
            error_detail: None,
            parent_task_id: None,
            is_parent: false,
            child_summary: None,
            use_archive: false,
            conflict_policy: ConflictPolicy::Rename,
            quality_override: None,
            options: DownloadOptions::default(),
            duplicate_key: None,
            updated_at_ms: now_ms(),
        }
    }

    #[test]
    fn queue_recovery_merges_without_duplicating_and_clears_after_save() {
        let root = std::env::temp_dir().join(format!("rf_qrec_{}", uuid::Uuid::new_v4().simple()));
        let store = AppStore::open_at(root.clone()).unwrap();
        let t1 = dummy_task(1, "att_1");
        let t2 = dummy_task(2, "att_2");
        store.save_queue(2, std::slice::from_ref(&t1)).unwrap();
        store.save_queue_recovery(3, &[t1.clone(), t2.clone()]).unwrap();
        assert!(store.queue_recovery_path.is_file());

        let (next_id, loaded) = store.load_queue().unwrap();
        assert_eq!(next_id, 3);
        assert_eq!(loaded.len(), 2, "must merge t2 without duplicating t1");
        assert!(loaded.iter().all(|t| t.status == TaskStatus::Paused));
        assert!(!store.queue_recovery_path.exists());

        store.save_queue(next_id, &loaded).unwrap();
        let (_n2, reloaded) = store.load_queue().unwrap();
        assert_eq!(reloaded.len(), 2);

        let _ = fs::remove_dir_all(&root);
    }
}
