pub mod backup;
pub mod dpapi;
pub mod error;
pub mod job;
pub mod media_ops;
pub mod migration;
pub mod models;
pub mod probe;
pub mod queue;
pub mod search;
pub mod store;
pub mod theme;
pub mod tools;
pub mod updater;
pub mod verify;
pub mod ytdlp;

use crate::error::AppError;
use crate::models::{
    AppSettings, ArchiveInfo, BackupExportResult, BackupImportResult, ChapterInfo, ConflictPolicy,
    ConflictPrompt, DownloadFormat, DownloadOptions, DuplicateCheckResult, EngineStatus,
    HistoryEntry, Language, LegacyDetection, LegacyMigrationPreview, LegacyMigrationResult,
    LibraryItem, MediaPreview, MigrationRollbackResult, NotificationBanner, PlaylistInfo,
    QueueSnapshot, SearchResponse, SettingsPatch, SubsMode, TaskRecord, TaskStatus, ThemeState,
};
use crate::queue::{
    allocate_worker_rate_limit_bps, evaluate_power_action, PowerActionExecutor, QueueIndex,
    SafeHostPowerExecutor,
};
use crate::store::{now_ms, AppStore};
use crate::tools::ToolPaths;
use crate::verify::{
    attempt_stage_dir, check_disk_space_and_fat32, cleanup_stage_dir, commit_srt_sidecars,
    commit_staged_file, ensure_path_inside_dir, resolve_conflict_plan, validate_dest_dir,
    validate_media_url, verify_expected_section_duration, verify_staged_media, ConflictPlan,
};
use crate::ytdlp::{
    build_ytdlp_args, run_ytdlp_attempt, StructuredSignal, TaskControl, YtdlpRunOptions,
};
use chrono::Local;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};

pub struct AppState {
    pub store: Arc<AppStore>,
    pub tools: Arc<ToolPaths>,
    pub queue: Arc<Mutex<QueueIndex>>,
    pub controls: Arc<Mutex<HashMap<u64, Arc<TaskControl>>>>,
    pub reservation_lock: Arc<Mutex<()>>,
    pub power_executor: Arc<dyn PowerActionExecutor>,
    pub probe_controller: Arc<probe::ProbeController>,
    pub search_controller: Arc<search::SearchController>,
}

impl AppState {
    pub fn emit_queue(&self, app: &AppHandle) {
        if let Ok(q) = self.queue.lock() {
            let _ = app.emit("rf-queue-updated", q.snapshot());
        }
    }

    pub fn emit_history(&self, app: &AppHandle) {
        if let Ok(entries) = self.store.load_history() {
            let _ = app.emit("rf-history-updated", entries);
        }
    }

    pub fn persist_queue(&self) -> Result<(), AppError> {
        let (next_id, snapshot) = {
            let q = self
                .queue
                .lock()
                .map_err(|_| AppError::internal("queue lock poisoned"))?;
            (q.next_task_id(), q.tasks().to_vec())
        };
        self.store.save_queue(next_id, &snapshot)
    }

    pub fn terminate_all_jobs(&self) {
        let list: Vec<Arc<TaskControl>> = self
            .controls
            .lock()
            .ok()
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default();
        for ctrl in list {
            ctrl.pause_requested.store(true, Ordering::Release);
            let _ = ctrl.terminate_job();
        }
    }
}

#[derive(Clone)]
struct SchedulerCtx {
    app: AppHandle,
    store: Arc<AppStore>,
    tools: Arc<ToolPaths>,
    queue: Arc<Mutex<QueueIndex>>,
    controls: Arc<Mutex<HashMap<u64, Arc<TaskControl>>>>,
    reservation_lock: Arc<Mutex<()>>,
    power_executor: Arc<dyn PowerActionExecutor>,
}

impl SchedulerCtx {
    fn from_state(app: &AppHandle, state: &AppState) -> Self {
        Self {
            app: app.clone(),
            store: Arc::clone(&state.store),
            tools: Arc::clone(&state.tools),
            queue: Arc::clone(&state.queue),
            controls: Arc::clone(&state.controls),
            reservation_lock: Arc::clone(&state.reservation_lock),
            power_executor: Arc::clone(&state.power_executor),
        }
    }

    fn emit_queue(&self) {
        if let Ok(q) = self.queue.lock() {
            let _ = self.app.emit("rf-queue-updated", q.snapshot());
        }
    }

    fn persist_queue(&self) {
        if let Ok(q) = self.queue.lock() {
            let _ = self.store.save_queue(q.next_task_id(), q.tasks());
        }
    }

    /// Synchronously claims available concurrency slots, registers TaskControl BEFORE spawning
    /// worker threads (eliminating start/cancel race windows), and evaluates post-queue completion.
    fn pump(&self) {
        let settings = match self.store.load_persisted_settings() {
            Ok(s) => s,
            Err(e) => {
                let _ = self.store.append_error_log("scheduler", &e.message);
                return;
            }
        };
        let max_workers = settings.concurrent_downloads.clamp(1, 4);

        let to_launch: Vec<(TaskRecord, Arc<TaskControl>)> = {
            let mut q = match self.queue.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            let mut ctrls = match self.controls.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            let active_now = ctrls.len();
            let slots = max_workers.saturating_sub(active_now);
            let next_ids = q.next_queued_leaf_ids(slots);
            let mut launched = Vec::with_capacity(next_ids.len());
            for tid in next_ids {
                if ctrls.contains_key(&tid) {
                    continue;
                }
                let ctrl = Arc::new(TaskControl::new());
                ctrls.insert(tid, Arc::clone(&ctrl));
                if let Some(rec) = q.update_task(tid, |t| {
                    t.status = TaskStatus::Extracting;
                    t.error_detail = None;
                    t.updated_at_ms = now_ms();
                }) {
                    launched.push((rec, ctrl));
                } else {
                    ctrls.remove(&tid);
                }
            }
            launched
        };

        if !to_launch.is_empty() {
            self.persist_queue();
            self.emit_queue();
            for (task, ctrl) in to_launch {
                let ctx = self.clone();
                thread::spawn(move || {
                    ctx.run_worker(task, ctrl, max_workers);
                });
            }
            return;
        }

        // Check if queue has drained into a terminal state.
        let (summary, remaining_controls) = {
            let q = match self.queue.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            let active_ctrls = self.controls.lock().map(|m| m.len()).unwrap_or(0);
            (q.summary(), active_ctrls)
        };
        if remaining_controls == 0
            && summary.total_leaf > 0
            && summary.active == 0
            && summary.queued == 0
            && summary.paused == 0
        {
            let power_res = evaluate_power_action(
                settings.post_queue_action,
                &summary,
                settings.allow_power_action_on_failure,
                self.power_executor.as_ref(),
            );
            let should_exit = power_res
                .as_ref()
                .map(|p| p.executed && p.detail == "exit")
                .unwrap_or(false);
            let banner = if (summary.failed > 0 || summary.cancelled > 0)
                && (summary.succeeded + summary.skipped) > 0
            {
                NotificationBanner {
                    kind: "warning".to_string(),
                    code: "queue_partial_failure".to_string(),
                    detail: String::new(),
                    summary: Some(summary.clone()),
                }
            } else if summary.failed > 0 && (summary.succeeded + summary.skipped) == 0 {
                NotificationBanner {
                    kind: "error".to_string(),
                    code: "queue_failed".to_string(),
                    detail: String::new(),
                    summary: Some(summary.clone()),
                }
            } else if summary.cancelled == summary.total_leaf {
                NotificationBanner {
                    kind: "info".to_string(),
                    code: "queue_cancelled".to_string(),
                    detail: String::new(),
                    summary: Some(summary.clone()),
                }
            } else {
                NotificationBanner {
                    kind: "success".to_string(),
                    code: "queue_completed".to_string(),
                    detail: String::new(),
                    summary: Some(summary.clone()),
                }
            };
            if let Ok(mut q) = self.queue.lock() {
                q.set_banner(Some(banner));
                q.set_power_status(power_res);
            }
            self.emit_queue();
            if should_exit {
                self.app.exit(0);
            }
        }
    }

    fn run_worker(&self, task: TaskRecord, control: Arc<TaskControl>, max_workers: usize) {
        let task_id = task.task_id;
        let started_at = SystemTime::now();
        let dest_path = PathBuf::from(&task.dest_dir);
        let stage_dir = attempt_stage_dir(&dest_path, &task.attempt_id);

        let result_final = (|| -> Result<(), ()> {
            // Check cancel/pause before creating staging dir.
            if control.cancel_requested.load(Ordering::Acquire)
                || control.pause_requested.load(Ordering::Acquire)
            {
                return Ok(());
            }

            // Pre-download disk space and FAT32 check.
            if let Err(e) = check_disk_space_and_fat32(&dest_path, 0, 0, 50) {
                self.mark_error(task_id, &e.message);
                return Err(());
            }

            let Some(ytdlp_exe) = self.tools.yt_dlp.clone() else {
                self.mark_error(task_id, "yt-dlp.exe is missing from tools directory.");
                return Err(());
            };

            if let Err(e) = fs::create_dir_all(&stage_dir) {
                self.mark_error(task_id, &format!("Cannot create staging directory: {e}"));
                return Err(());
            }

            let settings = match self.store.load_persisted_settings() {
                Ok(s) => s,
                Err(e) => {
                    self.mark_error(task_id, &e.message);
                    return Err(());
                }
            };
            let proxy_plain = if settings.proxy_url.trim().is_empty() {
                None
            } else {
                match crate::dpapi::unprotect_secret(&settings.proxy_url) {
                    Ok(p) if !p.is_empty() => Some(p),
                    Ok(_) => None,
                    Err(e) => {
                        let _ = self.store.append_error_log("dpapi", &e.message);
                        None
                    }
                }
            };
            let active_count = self.controls.lock().map(|m| m.len()).unwrap_or(1);
            let rate_limit_bps =
                allocate_worker_rate_limit_bps(settings.rate_limit_kbps, active_count.min(max_workers));
            let archive_opt = if task.use_archive || settings.use_download_archive {
                Some(self.store.archive_path.as_path())
            } else {
                None
            };

            let run_opts = YtdlpRunOptions {
                url: &task.url,
                format: task.format,
                quality_override: task.quality_override.as_deref(),
                stage_dir: &stage_dir,
                tools: &self.tools,
                rate_limit_bps,
                archive_path: archive_opt,
                proxy_url: proxy_plain.as_deref(),
                socket_timeout: settings.socket_timeout,
                retries: settings.retries_count,
                download_options: &task.options,
            };
            let args = build_ytdlp_args(&run_opts);

            let run_res = run_ytdlp_attempt(&ytdlp_exe, &args, &control, |sig| {
                if control.cancel_requested.load(Ordering::Acquire)
                    || control.pause_requested.load(Ordering::Acquire)
                {
                    return;
                }
                if let Ok(mut q) = self.queue.lock() {
                    match sig {
                        StructuredSignal::DownloadProgress {
                            downloaded_bytes,
                            total_bytes,
                            percent,
                            speed_bps,
                            eta_secs,
                            filename,
                        } => {
                            q.update_task(task_id, |t| {
                                t.status = TaskStatus::Downloading;
                                t.downloaded_bytes = downloaded_bytes;
                                t.total_bytes = total_bytes;
                                t.percent = percent;
                                t.speed_bps = speed_bps;
                                t.eta_secs = eta_secs;
                                if let Some(ref f) = filename {
                                    if let Some(name) = Path::new(f).file_name() {
                                        t.title = name.to_string_lossy().to_string();
                                    }
                                }
                                t.updated_at_ms = now_ms();
                            });
                        }
                        StructuredSignal::PostProcess { .. } => {
                            q.update_task(task_id, |t| {
                                t.status = TaskStatus::Processing;
                                t.speed_bps = None;
                                t.eta_secs = None;
                                t.updated_at_ms = now_ms();
                            });
                        }
                        StructuredSignal::FinalFilepath(fp) => {
                            q.update_task(task_id, |t| {
                                t.filepath = Some(fp);
                                t.updated_at_ms = now_ms();
                            });
                        }
                    }
                }
                self.emit_queue();
            });

            let cancelled = control.cancel_requested.load(Ordering::Acquire);
            let paused = control.pause_requested.load(Ordering::Acquire);
            if cancelled {
                let _ = cleanup_stage_dir(&dest_path, &task.attempt_id);
                self.mark_status(task_id, TaskStatus::Cancelled, "task_cancelled");
                return Ok(());
            }
            if paused {
                self.mark_status(task_id, TaskStatus::Paused, "task_paused");
                return Ok(());
            }

            let outcome = match run_res {
                Ok(o) => o,
                Err(e) => {
                    let _ = cleanup_stage_dir(&dest_path, &task.attempt_id);
                    self.mark_error(task_id, &e.message);
                    return Err(());
                }
            };

            // Archive skip handling: honest `skipped_archive` status without duplicating history.
            if outcome.exit_code == 0
                && outcome.archive_skipped
                && outcome.captured_filepath.is_none()
            {
                let _ = fs::remove_dir_all(&stage_dir);
                self.mark_status(task_id, TaskStatus::SkippedArchive, "task_skipped_archive");
                return Ok(());
            }

            if let Ok(mut q) = self.queue.lock() {
                q.update_task(task_id, |t| {
                    t.status = TaskStatus::Verifying;
                    t.speed_bps = None;
                    t.eta_secs = None;
                    t.updated_at_ms = now_ms();
                });
            }
            self.emit_queue();

            let verified = match verify_staged_media(
                outcome.exit_code,
                false,
                outcome.captured_filepath.as_deref(),
                &stage_dir,
                started_at,
                self.tools.ffprobe.as_deref(),
            ) {
                Ok(v) => v,
                Err(ver_err) => {
                    let _ = cleanup_stage_dir(&dest_path, &task.attempt_id);
                    let msg = if !outcome.stderr_tail.is_empty() && outcome.exit_code != 0 {
                        format!("{} ({})", ver_err.message, outcome.stderr_tail)
                    } else {
                        ver_err.message
                    };
                    self.mark_error(task_id, &msg);
                    return Err(());
                }
            };

            // Verify trimmed / chapter section duration and A/V sync when a range was requested.
            if let (Some(s_t), Some(e_t)) =
                (task.options.trim_start_secs, task.options.trim_end_secs)
            {
                let expected = e_t - s_t;
                if let Err(sec_err) =
                    verify_expected_section_duration(&verified.probe_details, expected)
                {
                    let _ = cleanup_stage_dir(&dest_path, &task.attempt_id);
                    self.mark_error(task_id, &sec_err.message);
                    return Err(());
                }
            }

            // Resolve conflict and atomically move into clean final filename under reservation_lock.
            let (final_path, sidecar_paths) = {
                let _res_guard = match self.reservation_lock.lock() {
                    Ok(g) => g,
                    Err(_) => {
                        self.mark_error(task_id, "reservation lock poisoned");
                        return Err(());
                    }
                };
                let plan = match resolve_conflict_plan(
                    &dest_path,
                    &verified.clean_filename,
                    task.conflict_policy,
                ) {
                    Ok(p) => p,
                    Err(e) => {
                        let _ = cleanup_stage_dir(&dest_path, &task.attempt_id);
                        self.mark_error(task_id, &e.message);
                        return Err(());
                    }
                };
                match plan {
                    ConflictPlan::MoveTo { target, overwrite } => {
                        let committed_sidecars = if task.options.subs_mode == SubsMode::Srt {
                            commit_srt_sidecars(&stage_dir, &dest_path, &target)
                        } else {
                            Vec::new()
                        };
                        match commit_staged_file(
                            &verified.staged_path,
                            &dest_path,
                            &target,
                            overwrite,
                            &stage_dir,
                        ) {
                            Ok(fp) => (fp, committed_sidecars),
                            Err(e) => {
                                let _ = cleanup_stage_dir(&dest_path, &task.attempt_id);
                                self.mark_error(task_id, &e.message);
                                return Err(());
                            }
                        }
                    }
                    ConflictPlan::Skip { existing } => {
                        let _ = fs::remove_dir_all(&stage_dir);
                        let existing_str = existing.to_string_lossy().to_string();
                        if let Ok(mut q) = self.queue.lock() {
                            q.update_task(task_id, |t| {
                                t.status = TaskStatus::Skipped;
                                t.percent = 100.0;
                                t.filepath = Some(existing_str.clone());
                                t.speed_bps = None;
                                t.eta_secs = None;
                                t.updated_at_ms = now_ms();
                            });
                            let sum = q.summary();
                            q.set_banner(Some(NotificationBanner {
                                kind: "info".to_string(),
                                code: "task_skipped".to_string(),
                                detail: verified.clean_filename,
                                summary: Some(sum),
                            }));
                        }
                        self.persist_queue();
                        self.emit_queue();
                        return Ok(());
                    }
                    ConflictPlan::Ask { existing, suggested } => {
                        // Hold verified file in staging dir and pause task awaiting user conflict choice.
                        let staged_str = verified.staged_path.to_string_lossy().to_string();
                        if let Ok(mut q) = self.queue.lock() {
                            q.update_task(task_id, |t| {
                                t.status = TaskStatus::Paused;
                                t.title = verified.clean_filename.clone();
                                t.percent = 99.0;
                                t.filepath = Some(staged_str);
                                t.file_size_bytes = Some(verified.size_bytes);
                                t.speed_bps = None;
                                t.eta_secs = None;
                                t.updated_at_ms = now_ms();
                            });
                            q.set_pending_conflict(ConflictPrompt {
                                task_id,
                                title: verified.clean_filename.clone(),
                                existing_path: existing.to_string_lossy().to_string(),
                                suggested_path: suggested.to_string_lossy().to_string(),
                            });
                            let sum = q.summary();
                            q.set_banner(Some(NotificationBanner {
                                kind: "warning".to_string(),
                                code: "conflict_required".to_string(),
                                detail: verified.clean_filename,
                                summary: Some(sum),
                            }));
                        }
                        self.persist_queue();
                        self.emit_queue();
                        return Ok(());
                    }
                }
            };

            let final_str = final_path.to_string_lossy().to_string();
            let display_title = final_path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| verified.clean_filename.clone());

            self.finalize_verified_history(
                &task,
                display_title,
                final_str,
                verified.size_bytes,
                sidecar_paths,
            );
            Ok(())
        })();

        let _ = result_final;
        if let Ok(mut map) = self.controls.lock() {
            map.remove(&task_id);
        }
        self.pump();
    }

    fn finalize_verified_history(
        &self,
        task: &TaskRecord,
        display_title: String,
        final_path_str: String,
        size_bytes: u64,
        sidecar_paths: Vec<String>,
    ) {
        let entry = HistoryEntry {
            entry_id: format!("{}_{}", now_ms(), task.task_id),
            task_id: task.task_id,
            attempt_id: task.attempt_id.clone(),
            title: display_title.clone(),
            url: task.url.clone(),
            format: task.format,
            dest_dir: task.dest_dir.clone(),
            filepath: final_path_str.clone(),
            file_size_bytes: size_bytes,
            completed_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            sidecar_paths,
        };
        match self.store.add_history_entry(entry) {
            Ok(updated_hist) => {
                let _ = self.app.emit("rf-history-updated", updated_hist);
            }
            Err(e) => {
                self.mark_error(
                    task.task_id,
                    &format!("verified file on disk but failed to persist history: {}", e.message),
                );
                return;
            }
        }
        if let Ok(mut q) = self.queue.lock() {
            q.update_task(task.task_id, |t| {
                t.status = TaskStatus::Finished;
                t.title = display_title.clone();
                t.percent = 100.0;
                t.filepath = Some(final_path_str);
                t.file_size_bytes = Some(size_bytes);
                t.speed_bps = None;
                t.eta_secs = Some(0.0);
                t.error_detail = None;
                t.updated_at_ms = now_ms();
            });
            let sum = q.summary();
            q.set_banner(Some(NotificationBanner {
                kind: "success".to_string(),
                code: "task_finished".to_string(),
                detail: display_title,
                summary: Some(sum),
            }));
            q.remove_pending_conflict(task.task_id);
        }
        self.persist_queue();
        self.emit_queue();
    }

    fn mark_status(&self, task_id: u64, status: TaskStatus, banner_code: &str) {
        if let Ok(mut q) = self.queue.lock() {
            q.update_task(task_id, |t| {
                t.status = status;
                if status.is_skipped() {
                    t.percent = 100.0;
                }
                t.speed_bps = None;
                t.eta_secs = None;
                t.updated_at_ms = now_ms();
            });
            let sum = q.summary();
            q.set_banner(Some(NotificationBanner {
                kind: "info".to_string(),
                code: banner_code.to_string(),
                detail: String::new(),
                summary: Some(sum),
            }));
        }
        self.persist_queue();
        self.emit_queue();
    }

    fn mark_error(&self, task_id: u64, message: &str) {
        let clean = crate::error::sanitize_sensitive_text(message);
        let _ = self
            .store
            .append_error_log(&format!("task:{task_id}"), &clean);
        if let Ok(mut q) = self.queue.lock() {
            q.update_task(task_id, |t| {
                t.status = TaskStatus::Error;
                t.speed_bps = None;
                t.eta_secs = None;
                t.error_detail = Some(clean.clone());
                t.updated_at_ms = now_ms();
            });
            let sum = q.summary();
            q.set_banner(Some(NotificationBanner {
                kind: "error".to_string(),
                code: "task_error".to_string(),
                detail: clean,
                summary: Some(sum),
            }));
        }
        self.persist_queue();
        self.emit_queue();
    }
}

fn derive_display_title(url: &str) -> String {
    if let Ok(parsed) = url::Url::parse(url) {
        if let Some(last) = parsed.path_segments().and_then(|s| s.last()) {
            if !last.is_empty() {
                return last.to_string();
            }
        }
        if let Some(host) = parsed.host_str() {
            return host.to_string();
        }
    }
    url.to_string()
}

fn wait_for_zero_pids(control: &TaskControl, timeout: Duration) {
    let start = std::time::Instant::now();
    while start.elapsed() < timeout {
        if control.active_pids().is_empty() {
            return;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn parse_format(raw: &str) -> Result<DownloadFormat, AppError> {
    match raw.trim().to_lowercase().as_str() {
        "mp4" | "video" => Ok(DownloadFormat::Mp4),
        "mp3" | "audio" => Ok(DownloadFormat::Mp3),
        other => Err(AppError::invalid_input(format!(
            "Unsupported format '{other}'. Use 'mp4' or 'mp3'."
        ))),
    }
}

// ---------- Settings & Engine Commands ----------

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, AppError> {
    state.store.load_settings()
}

#[tauri::command]
fn update_settings(
    patch: SettingsPatch,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppSettings, AppError> {
    if let Some(ref d) = patch.default_dir {
        let _ = validate_dest_dir(d)?;
    }
    let updated = state.store.update_settings(patch)?;
    let theme_state = theme::resolve_theme_state(&updated.theme_mode);
    apply_main_window_theme(&app, theme_state.resolved_dark);
    Ok(updated)
}

#[tauri::command]
fn get_theme_state(state: State<'_, AppState>) -> Result<ThemeState, AppError> {
    let settings = state.store.load_settings()?;
    Ok(theme::resolve_theme_state(&settings.theme_mode))
}

#[tauri::command]
fn sync_window_theme(dark: bool, app: AppHandle) -> bool {
    apply_main_window_theme(&app, dark)
}

#[cfg(windows)]
fn apply_main_window_theme(app: &AppHandle, dark: bool) -> bool {
    if let Some(win) = app.get_webview_window("main") {
        if let Ok(hwnd) = win.hwnd() {
            return theme::apply_window_titlebar_theme(hwnd.0 as isize, dark);
        }
    }
    false
}

#[cfg(not(windows))]
fn apply_main_window_theme(_app: &AppHandle, _dark: bool) -> bool {
    false
}

#[tauri::command]
async fn probe_media_url(
    url: String,
    preferred_quality: Option<String>,
    preferred_audio_lang: Option<String>,
    preferred_sub_langs: Option<String>,
    state: State<'_, AppState>,
) -> Result<MediaPreview, AppError> {
    let tools = Arc::clone(&state.tools);
    let controller = Arc::clone(&state.probe_controller);
    let settings = state.store.load_settings().ok();
    let pref_q = preferred_quality
        .filter(|q| !q.trim().is_empty())
        .or_else(|| settings.as_ref().map(|s| s.default_quality.clone()))
        .unwrap_or_else(|| "1080".to_string());
    let pref_a = preferred_audio_lang
        .or_else(|| settings.as_ref().map(|s| s.preferred_audio_lang.clone()))
        .unwrap_or_default();
    let pref_s = preferred_sub_langs
        .or_else(|| settings.as_ref().map(|s| s.preferred_sub_langs.clone()))
        .unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        probe::probe_media_url(&url, &pref_q, &pref_a, &pref_s, &tools, &controller)
    })
    .await
    .map_err(|e| AppError::internal(format!("probe task failed: {e}")))?
}

#[tauri::command]
fn cancel_media_probe(state: State<'_, AppState>) {
    state.probe_controller.cancel_active();
}

#[tauri::command]
async fn search_youtube(
    query: String,
    scope: Option<String>,
    limit: Option<usize>,
    state: State<'_, AppState>,
) -> Result<SearchResponse, AppError> {
    let tools = Arc::clone(&state.tools);
    let controller = Arc::clone(&state.search_controller);
    let sc = scope.unwrap_or_else(|| "videos".to_string());
    let lim = limit.unwrap_or(10);
    tauri::async_runtime::spawn_blocking(move || {
        search::search_youtube(&query, &sc, lim, &tools, &controller)
    })
    .await
    .map_err(|e| AppError::internal(format!("search task failed: {e}")))?
}

#[tauri::command]
fn cancel_youtube_search(state: State<'_, AppState>) {
    state.search_controller.cancel_active();
}

#[tauri::command]
async fn expand_playlist_entries(
    url: String,
    state: State<'_, AppState>,
) -> Result<PlaylistInfo, AppError> {
    let tools = Arc::clone(&state.tools);
    tauri::async_runtime::spawn_blocking(move || probe::expand_playlist_entries(&url, &tools))
        .await
        .map_err(|e| AppError::internal(format!("playlist expand failed: {e}")))?
}

#[tauri::command]
async fn expand_playlist_urls(
    url: String,
    state: State<'_, AppState>,
) -> Result<Vec<String>, AppError> {
    let tools = Arc::clone(&state.tools);
    tauri::async_runtime::spawn_blocking(move || probe::expand_playlist_urls(&url, &tools))
        .await
        .map_err(|e| AppError::internal(format!("playlist expand failed: {e}")))?
}

#[tauri::command]
async fn pick_batch_file() -> Result<Option<String>, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let picked = rfd::FileDialog::new()
            .add_filter("Batch Links", &["byload", "ytdn", "txt"])
            .pick_file();
        Ok(picked.map(|p| p.to_string_lossy().to_string()))
    })
    .await
    .map_err(|e| AppError::internal(format!("batch file dialog failed: {e}")))?
}

#[tauri::command]
fn import_batch_file(file_path: String) -> Result<Vec<String>, AppError> {
    media_ops::parse_batch_links_file(Path::new(file_path.trim()))
}

#[tauri::command]
fn check_duplicate_task(
    url: String,
    format: String,
    options: Option<DownloadOptions>,
    state: State<'_, AppState>,
) -> Result<DuplicateCheckResult, AppError> {
    let valid_url = validate_media_url(&url)?;
    let dl_format = parse_format(&format)?;
    let opts = options.unwrap_or_default();
    let key = media_ops::build_canonical_duplicate_key(&valid_url, dl_format, &opts);
    Ok(find_duplicate_match(&state, &key))
}

fn find_duplicate_match(state: &AppState, dup_key: &str) -> DuplicateCheckResult {
    if let Ok(q) = state.queue.lock() {
        if let Some(t) = q.tasks().iter().find(|t| {
            !t.is_parent
                && (t.status.is_queued_or_active() || t.status == TaskStatus::Paused)
                && t.duplicate_key.as_deref() == Some(dup_key)
        }) {
            return DuplicateCheckResult {
                duplicate_key: dup_key.to_string(),
                is_duplicate: true,
                match_source: Some("queue".to_string()),
                existing_title: Some(t.title.clone()),
            };
        }
    }
    DuplicateCheckResult {
        duplicate_key: dup_key.to_string(),
        is_duplicate: false,
        match_source: None,
        existing_title: None,
    }
}

#[tauri::command]
fn toggle_pin_folder(dir: String, state: State<'_, AppState>) -> Result<AppSettings, AppError> {
    let clean = validate_dest_dir(&dir)?.to_string_lossy().to_string();
    let mut settings = state.store.load_settings()?;
    let key = clean.to_lowercase();
    if let Some(pos) = settings
        .pinned_folders
        .iter()
        .position(|p| p.to_lowercase() == key)
    {
        settings.pinned_folders.remove(pos);
    } else {
        settings.pinned_folders.insert(0, clean);
        settings.pinned_folders.truncate(6);
    }
    state.store.update_settings(SettingsPatch {
        pinned_folders: Some(settings.pinned_folders),
        ..Default::default()
    })
}

#[tauri::command]
fn record_recent_folder(dir: String, state: State<'_, AppState>) -> Result<AppSettings, AppError> {
    let clean = validate_dest_dir(&dir)?.to_string_lossy().to_string();
    let mut settings = state.store.load_settings()?;
    let key = clean.to_lowercase();
    settings.recent_folders.retain(|p| p.to_lowercase() != key);
    settings.recent_folders.insert(0, clean);
    settings.recent_folders.truncate(6);
    state.store.update_settings(SettingsPatch {
        recent_folders: Some(settings.recent_folders),
        ..Default::default()
    })
}

#[tauri::command]
fn set_language(language: String, state: State<'_, AppState>) -> Result<AppSettings, AppError> {
    let lang = match language.trim().to_lowercase().as_str() {
        "ar" => Language::Ar,
        "en" => Language::En,
        other => {
            return Err(AppError::invalid_input(format!(
                "Unsupported language '{other}'. Use 'ar' or 'en'."
            )));
        }
    };
    state.store.update_settings(SettingsPatch {
        language: Some(lang),
        ..Default::default()
    })
}

#[tauri::command]
fn set_default_dir(dir: String, state: State<'_, AppState>) -> Result<AppSettings, AppError> {
    let valid = validate_dest_dir(&dir)?;
    state.store.update_settings(SettingsPatch {
        default_dir: Some(valid.to_string_lossy().to_string()),
        ..Default::default()
    })
}

#[tauri::command]
async fn pick_destination_folder(initial_dir: Option<String>) -> Result<Option<String>, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = rfd::FileDialog::new();
        if let Some(ref init) = initial_dir {
            let p = PathBuf::from(init);
            if p.is_dir() {
                dialog = dialog.set_directory(p);
            }
        }
        Ok(dialog.pick_folder().map(|p| p.to_string_lossy().to_string()))
    })
    .await
    .map_err(|e| AppError::internal(format!("folder picker task failed: {e}")))?
}

#[tauri::command]
async fn pick_backup_file(save_mode: bool) -> Result<Option<String>, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let dialog = rfd::FileDialog::new().add_filter("ReelFinch Backup", &["zip"]);
        let res = if save_mode {
            dialog.set_file_name("reelfinch_backup.zip").save_file()
        } else {
            dialog.pick_file()
        };
        Ok(res.map(|p| p.to_string_lossy().to_string()))
    })
    .await
    .map_err(|e| AppError::internal(format!("backup file dialog failed: {e}")))?
}

#[tauri::command]
async fn get_engine_status(state: State<'_, AppState>) -> Result<EngineStatus, AppError> {
    let tools = Arc::clone(&state.tools);
    let data_dir = state.store.data_dir().to_path_buf();
    tauri::async_runtime::spawn_blocking(move || tools.probe_status(&data_dir))
        .await
        .map_err(|e| AppError::internal(format!("engine status probe failed: {e}")))
}

// ---------- Queue Commands ----------

#[tauri::command]
fn get_queue_snapshot(state: State<'_, AppState>) -> Result<QueueSnapshot, AppError> {
    let q = state
        .queue
        .lock()
        .map_err(|_| AppError::internal("queue lock poisoned"))?;
    Ok(q.snapshot())
}

#[tauri::command]
fn enqueue_download(
    url: String,
    format: String,
    dest_dir: String,
    conflict_policy: Option<ConflictPolicy>,
    use_archive: Option<bool>,
    quality_override: Option<String>,
    options: Option<DownloadOptions>,
    allow_duplicate: Option<bool>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<TaskRecord, AppError> {
    let valid_url = validate_media_url(&url)?;
    let dl_format = parse_format(&format)?;
    let valid_dest = validate_dest_dir(&dest_dir)?;
    let settings = state.store.load_settings()?;
    let cp = conflict_policy.unwrap_or(settings.conflict_policy);
    let arc_flag = use_archive.unwrap_or(settings.use_download_archive);
    let qual_opt = quality_override
        .map(|q| q.trim().to_string())
        .filter(|q| !q.is_empty() && q != "mp3" && q != "best");
    let dl_opts = options.unwrap_or_default();
    if let (Some(st), Some(et)) = (dl_opts.trim_start_secs, dl_opts.trim_end_secs) {
        media_ops::validate_trim_range(st, et, None, false)?;
    }
    let dup_key = media_ops::build_canonical_duplicate_key(&valid_url, dl_format, &dl_opts);
    if !allow_duplicate.unwrap_or(false) {
        let dup = find_duplicate_match(&state, &dup_key);
        if dup.is_duplicate {
            return Err(AppError::new(
                "duplicate_task",
                format!(
                    "An identical task is already in the queue ({}).",
                    dup.existing_title.unwrap_or_default()
                ),
            ));
        }
    }
    let attempt_id = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();

    let rec = {
        let mut q = state
            .queue
            .lock()
            .map_err(|_| AppError::internal("queue lock poisoned"))?;
        let task_id = q.allocate_task_id();
        let display_title = dl_opts
            .output_prefix
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| derive_display_title(&valid_url));
        let task = TaskRecord {
            task_id,
            attempt_id,
            title: display_title,
            url: valid_url,
            format: dl_format,
            dest_dir: valid_dest.to_string_lossy().to_string(),
            status: TaskStatus::Queued,
            percent: 0.0,
            downloaded_bytes: 0,
            total_bytes: None,
            speed_bps: None,
            eta_secs: None,
            filepath: None,
            file_size_bytes: None,
            error_detail: None,
            parent_task_id: None,
            is_parent: false,
            child_summary: None,
            use_archive: arc_flag,
            conflict_policy: cp,
            quality_override: qual_opt,
            options: dl_opts,
            duplicate_key: Some(dup_key),
            updated_at_ms: now_ms(),
        };
        q.insert_existing(task.clone());
        q.set_banner(None);
        q.set_power_status(None);
        task
    };

    state.persist_queue()?;
    state.emit_queue(&app);
    SchedulerCtx::from_state(&app, &state).pump();
    Ok(rec)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn enqueue_batch_group(
    title: String,
    urls: Vec<String>,
    format: String,
    dest_dir: String,
    conflict_policy: Option<ConflictPolicy>,
    use_archive: Option<bool>,
    quality_override: Option<String>,
    options: Option<DownloadOptions>,
    subfolder: Option<String>,
    number_files: Option<bool>,
    item_titles: Option<Vec<String>>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<TaskRecord, AppError> {
    if urls.is_empty() {
        return Err(AppError::invalid_input("Provide at least one URL."));
    }
    let dl_format = parse_format(&format)?;
    let base_dest = validate_dest_dir(&dest_dir)?;
    let valid_dest = match subfolder.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(sub) => media_ops::safe_playlist_subfolder(&base_dest, sub)?,
        None => base_dest,
    };
    let valid_urls: Result<Vec<String>, AppError> = urls.iter().map(|u| validate_media_url(u)).collect();
    let valid_urls = valid_urls?;
    let settings = state.store.load_settings()?;
    let cp = conflict_policy.unwrap_or(settings.conflict_policy);
    let arc_flag = use_archive.unwrap_or(settings.use_download_archive);
    let qual_opt = quality_override
        .map(|q| q.trim().to_string())
        .filter(|q| !q.is_empty() && q != "mp3" && q != "best");
    let dest_str = valid_dest.to_string_lossy().to_string();
    let base_opts = options.unwrap_or_default();
    let do_number = number_files.unwrap_or(false);
    let total_items = valid_urls.len();

    let parent = {
        let mut q = state
            .queue
            .lock()
            .map_err(|_| AppError::internal("queue lock poisoned"))?;
        let pid = q.allocate_task_id();
        let group_title = if title.trim().is_empty() {
            format!("Batch ({total_items})")
        } else {
            title.trim().to_string()
        };
        let parent_rec = TaskRecord {
            task_id: pid,
            attempt_id: format!("grp_{pid}"),
            title: group_title,
            url: String::new(),
            format: dl_format,
            dest_dir: dest_str.clone(),
            status: TaskStatus::Queued,
            percent: 0.0,
            downloaded_bytes: 0,
            total_bytes: None,
            speed_bps: None,
            eta_secs: None,
            filepath: None,
            file_size_bytes: None,
            error_detail: None,
            parent_task_id: None,
            is_parent: true,
            child_summary: None,
            use_archive: arc_flag,
            conflict_policy: cp,
            quality_override: qual_opt.clone(),
            options: base_opts.clone(),
            duplicate_key: None,
            updated_at_ms: now_ms(),
        };
        q.insert_existing(parent_rec);
        for (idx, url) in valid_urls.into_iter().enumerate() {
            let cid = q.allocate_task_id();
            let attempt_id = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
            let raw_title = item_titles
                .as_ref()
                .and_then(|v| v.get(idx))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| derive_display_title(&url));
            let mut child_opts = base_opts.clone();
            let display_title = if do_number {
                let stem = media_ops::format_numbered_stem(idx + 1, total_items, &raw_title);
                child_opts.output_prefix = Some(stem.clone());
                stem
            } else {
                raw_title
            };
            let dup_key = media_ops::build_canonical_duplicate_key(&url, dl_format, &child_opts);
            q.insert_existing(TaskRecord {
                task_id: cid,
                attempt_id,
                title: display_title,
                url,
                format: dl_format,
                dest_dir: dest_str.clone(),
                status: TaskStatus::Queued,
                percent: 0.0,
                downloaded_bytes: 0,
                total_bytes: None,
                speed_bps: None,
                eta_secs: None,
                filepath: None,
                file_size_bytes: None,
                error_detail: None,
                parent_task_id: Some(pid),
                is_parent: false,
                child_summary: None,
                use_archive: arc_flag,
                conflict_policy: cp,
                quality_override: qual_opt.clone(),
                options: child_opts,
                duplicate_key: Some(dup_key),
                updated_at_ms: now_ms(),
            });
        }
        q.set_banner(None);
        q.set_power_status(None);
        q.get(pid).cloned()
    }
    .ok_or_else(|| AppError::internal("failed creating batch group"))?;

    state.persist_queue()?;
    state.emit_queue(&app);
    SchedulerCtx::from_state(&app, &state).pump();
    Ok(parent)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn enqueue_chapters(
    url: String,
    title: String,
    format: String,
    dest_dir: String,
    chapters: Vec<ChapterInfo>,
    total_chapters: usize,
    conflict_policy: Option<ConflictPolicy>,
    quality_override: Option<String>,
    options: Option<DownloadOptions>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<TaskRecord, AppError> {
    if chapters.is_empty() {
        return Err(AppError::invalid_input("Select at least one chapter."));
    }
    let valid_url = validate_media_url(&url)?;
    let dl_format = parse_format(&format)?;
    let valid_dest = validate_dest_dir(&dest_dir)?;
    let settings = state.store.load_settings()?;
    let cp = conflict_policy.unwrap_or(settings.conflict_policy);
    let qual_opt = quality_override
        .map(|q| q.trim().to_string())
        .filter(|q| !q.is_empty() && q != "mp3" && q != "best");
    let base_opts = options.unwrap_or_default();
    let dest_str = valid_dest.to_string_lossy().to_string();
    let pad_base = total_chapters.max(chapters.iter().map(|c| c.index as usize).max().unwrap_or(1));

    for ch in &chapters {
        media_ops::validate_trim_range(ch.start_time, ch.end_time, None, false)?;
    }

    let parent = {
        let mut q = state
            .queue
            .lock()
            .map_err(|_| AppError::internal("queue lock poisoned"))?;
        let pid = q.allocate_task_id();
        let grp_title = if title.trim().is_empty() {
            format!("Chapters ({})", chapters.len())
        } else {
            format!("{} ({})", title.trim(), chapters.len())
        };
        q.insert_existing(TaskRecord {
            task_id: pid,
            attempt_id: format!("chgrp_{pid}"),
            title: grp_title,
            url: valid_url.clone(),
            format: dl_format,
            dest_dir: dest_str.clone(),
            status: TaskStatus::Queued,
            percent: 0.0,
            downloaded_bytes: 0,
            total_bytes: None,
            speed_bps: None,
            eta_secs: None,
            filepath: None,
            file_size_bytes: None,
            error_detail: None,
            parent_task_id: None,
            is_parent: true,
            child_summary: None,
            use_archive: false,
            conflict_policy: cp,
            quality_override: qual_opt.clone(),
            options: base_opts.clone(),
            duplicate_key: None,
            updated_at_ms: now_ms(),
        });

        for ch in chapters {
            let cid = q.allocate_task_id();
            let attempt_id = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
            let stem = media_ops::format_numbered_stem(ch.index as usize, pad_base, &ch.title);
            let mut ch_opts = base_opts.clone();
            ch_opts.trim_start_secs = Some(ch.start_time);
            ch_opts.trim_end_secs = Some(ch.end_time);
            ch_opts.chapter_index = Some(ch.index);
            ch_opts.chapter_title = Some(ch.title.clone());
            ch_opts.output_prefix = Some(stem.clone());
            let dup_key = media_ops::build_canonical_duplicate_key(&valid_url, dl_format, &ch_opts);
            q.insert_existing(TaskRecord {
                task_id: cid,
                attempt_id,
                title: stem,
                url: valid_url.clone(),
                format: dl_format,
                dest_dir: dest_str.clone(),
                status: TaskStatus::Queued,
                percent: 0.0,
                downloaded_bytes: 0,
                total_bytes: None,
                speed_bps: None,
                eta_secs: None,
                filepath: None,
                file_size_bytes: None,
                error_detail: None,
                parent_task_id: Some(pid),
                is_parent: false,
                child_summary: None,
                use_archive: false,
                conflict_policy: cp,
                quality_override: qual_opt.clone(),
                options: ch_opts,
                duplicate_key: Some(dup_key),
                updated_at_ms: now_ms(),
            });
        }
        q.set_banner(None);
        q.set_power_status(None);
        q.get(pid).cloned()
    }
    .ok_or_else(|| AppError::internal("failed creating chapter group"))?;

    state.persist_queue()?;
    state.emit_queue(&app);
    SchedulerCtx::from_state(&app, &state).pump();
    Ok(parent)
}

#[tauri::command]
async fn pause_task(
    task_id: u64,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<TaskRecord, AppError> {
    let ctx = SchedulerCtx::from_state(&app, &state);
    let updated = tauri::async_runtime::spawn_blocking(move || {
        let ctrl = ctx
            .controls
            .lock()
            .map_err(|_| AppError::internal("controls lock poisoned"))?
            .get(&task_id)
            .cloned();
        if let Some(c) = ctrl {
            c.pause_requested.store(true, Ordering::Release);
            let _ = c.terminate_job();
            wait_for_zero_pids(&c, Duration::from_secs(5));
        }

        let rec = {
            let mut q = ctx
                .queue
                .lock()
                .map_err(|_| AppError::internal("queue lock poisoned"))?;
            let r = q
                .update_task(task_id, |t| {
                    if !t.status.is_terminal() {
                        t.status = TaskStatus::Paused;
                        t.speed_bps = None;
                        t.eta_secs = None;
                        t.updated_at_ms = now_ms();
                    }
                })
                .ok_or_else(|| AppError::not_found(format!("Task {task_id} not found")))?;
            if r.status == TaskStatus::Paused {
                let sum = q.summary();
                q.set_banner(Some(NotificationBanner {
                    kind: "info".to_string(),
                    code: "task_paused".to_string(),
                    detail: String::new(),
                    summary: Some(sum),
                }));
            }
            r
        };
        ctx.persist_queue();
        ctx.emit_queue();
        Ok::<TaskRecord, AppError>(rec)
    })
    .await
    .map_err(|e| AppError::internal(format!("pause task failed: {e}")))??;
    Ok(updated)
}

#[tauri::command]
async fn pause_all(app: AppHandle, state: State<'_, AppState>) -> Result<usize, AppError> {
    let ctx = SchedulerCtx::from_state(&app, &state);
    tauri::async_runtime::spawn_blocking(move || {
        let ctrls: Vec<(u64, Arc<TaskControl>)> = ctx
            .controls
            .lock()
            .map_err(|_| AppError::internal("controls lock poisoned"))?
            .iter()
            .map(|(k, v)| (*k, Arc::clone(v)))
            .collect();
        for (_, c) in &ctrls {
            c.pause_requested.store(true, Ordering::Release);
            let _ = c.terminate_job();
        }
        for (_, c) in &ctrls {
            wait_for_zero_pids(c, Duration::from_secs(5));
        }
        let count = {
            let mut q = ctx
                .queue
                .lock()
                .map_err(|_| AppError::internal("queue lock poisoned"))?;
            let ids: Vec<u64> = q
                .tasks()
                .iter()
                .filter(|t| !t.is_parent && t.status.is_queued_or_active())
                .map(|t| t.task_id)
                .collect();
            for id in &ids {
                q.update_task(*id, |t| {
                    t.status = TaskStatus::Paused;
                    t.speed_bps = None;
                    t.eta_secs = None;
                    t.updated_at_ms = now_ms();
                });
            }
            ids.len()
        };
        ctx.persist_queue();
        ctx.emit_queue();
        Ok::<usize, AppError>(count)
    })
    .await
    .map_err(|e| AppError::internal(format!("pause_all failed: {e}")))?
}

#[tauri::command]
fn resume_task(
    task_id: u64,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<TaskRecord, AppError> {
    let updated = {
        let mut q = state
            .queue
            .lock()
            .map_err(|_| AppError::internal("queue lock poisoned"))?;
        let current = q
            .get(task_id)
            .cloned()
            .ok_or_else(|| AppError::not_found(format!("Task {task_id} not found")))?;
        if current.status != TaskStatus::Paused {
            return Err(AppError::invalid_input("Only paused tasks can be resumed."));
        }
        if q.pending_conflicts().iter().any(|c| c.task_id == task_id) {
            return Err(AppError::invalid_input(
                "Resolve the filename conflict choice before resuming this task.",
            ));
        }
        let rec = q
            .update_task(task_id, |t| {
                t.status = TaskStatus::Queued;
                t.error_detail = None;
                t.updated_at_ms = now_ms();
            })
            .ok_or_else(|| AppError::not_found(format!("Task {task_id} not found")))?;
        q.set_banner(None);
        rec
    };

    state.persist_queue()?;
    state.emit_queue(&app);
    SchedulerCtx::from_state(&app, &state).pump();
    Ok(updated)
}

#[tauri::command]
fn resume_all(app: AppHandle, state: State<'_, AppState>) -> Result<usize, AppError> {
    let count = {
        let mut q = state
            .queue
            .lock()
            .map_err(|_| AppError::internal("queue lock poisoned"))?;
        let pending_ids: std::collections::HashSet<u64> =
            q.pending_conflicts().iter().map(|c| c.task_id).collect();
        let ids: Vec<u64> = q
            .tasks()
            .iter()
            .filter(|t| !t.is_parent && t.status == TaskStatus::Paused && !pending_ids.contains(&t.task_id))
            .map(|t| t.task_id)
            .collect();
        for id in &ids {
            q.update_task(*id, |t| {
                t.status = TaskStatus::Queued;
                t.error_detail = None;
                t.updated_at_ms = now_ms();
            });
        }
        if !ids.is_empty() {
            q.set_banner(None);
        }
        ids.len()
    };
    state.persist_queue()?;
    state.emit_queue(&app);
    SchedulerCtx::from_state(&app, &state).pump();
    Ok(count)
}

#[tauri::command]
async fn cancel_task(
    task_id: u64,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<TaskRecord, AppError> {
    let ctx = SchedulerCtx::from_state(&app, &state);
    tauri::async_runtime::spawn_blocking(move || {
        let ctrl = ctx
            .controls
            .lock()
            .map_err(|_| AppError::internal("controls lock poisoned"))?
            .get(&task_id)
            .cloned();
        if let Some(c) = ctrl {
            c.cancel_requested.store(true, Ordering::Release);
            let _ = c.terminate_job();
            wait_for_zero_pids(&c, Duration::from_secs(5));
        }

        let (updated, dest_dir, attempt_id) = {
            let mut q = ctx
                .queue
                .lock()
                .map_err(|_| AppError::internal("queue lock poisoned"))?;
            let rec = q
                .update_task(task_id, |t| {
                    t.status = TaskStatus::Cancelled;
                    t.speed_bps = None;
                    t.eta_secs = None;
                    t.updated_at_ms = now_ms();
                })
                .ok_or_else(|| AppError::not_found(format!("Task {task_id} not found")))?;
            q.remove_pending_conflict(task_id);
            let sum = q.summary();
            q.set_banner(Some(NotificationBanner {
                kind: "info".to_string(),
                code: "task_cancelled".to_string(),
                detail: String::new(),
                summary: Some(sum),
            }));
            (rec.clone(), PathBuf::from(rec.dest_dir), rec.attempt_id)
        };

        if dest_dir.is_dir() {
            let _ = cleanup_stage_dir(&dest_dir, &attempt_id);
        }
        ctx.persist_queue();
        ctx.emit_queue();
        ctx.pump();
        Ok::<TaskRecord, AppError>(updated)
    })
    .await
    .map_err(|e| AppError::internal(format!("cancel task failed: {e}")))?
}

#[tauri::command]
async fn cancel_all(app: AppHandle, state: State<'_, AppState>) -> Result<usize, AppError> {
    let ctx = SchedulerCtx::from_state(&app, &state);
    tauri::async_runtime::spawn_blocking(move || {
        let ctrls: Vec<(u64, Arc<TaskControl>)> = ctx
            .controls
            .lock()
            .map_err(|_| AppError::internal("controls lock poisoned"))?
            .iter()
            .map(|(k, v)| (*k, Arc::clone(v)))
            .collect();
        for (_, c) in &ctrls {
            c.cancel_requested.store(true, Ordering::Release);
            let _ = c.terminate_job();
        }
        for (_, c) in &ctrls {
            wait_for_zero_pids(c, Duration::from_secs(5));
        }
        let targets: Vec<(u64, PathBuf, String)> = {
            let mut q = ctx
                .queue
                .lock()
                .map_err(|_| AppError::internal("queue lock poisoned"))?;
            let list: Vec<(u64, PathBuf, String)> = q
                .tasks()
                .iter()
                .filter(|t| !t.is_parent && (t.status.is_queued_or_active() || t.status == TaskStatus::Paused))
                .map(|t| (t.task_id, PathBuf::from(&t.dest_dir), t.attempt_id.clone()))
                .collect();
            for (tid, _, _) in &list {
                q.update_task(*tid, |t| {
                    t.status = TaskStatus::Cancelled;
                    t.speed_bps = None;
                    t.eta_secs = None;
                    t.updated_at_ms = now_ms();
                });
                q.remove_pending_conflict(*tid);
            }
            if !list.is_empty() {
                let sum = q.summary();
                q.set_banner(Some(NotificationBanner {
                    kind: "info".to_string(),
                    code: "queue_cancelled".to_string(),
                    detail: String::new(),
                    summary: Some(sum),
                }));
            }
            list
        };
        for (_, dest, att) in &targets {
            if dest.is_dir() {
                let _ = cleanup_stage_dir(dest, att);
            }
        }
        ctx.persist_queue();
        ctx.emit_queue();
        ctx.pump();
        Ok::<usize, AppError>(targets.len())
    })
    .await
    .map_err(|e| AppError::internal(format!("cancel_all failed: {e}")))?
}

#[tauri::command]
fn retry_task(
    task_id: u64,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<TaskRecord, AppError> {
    let rec = {
        let mut q = state
            .queue
            .lock()
            .map_err(|_| AppError::internal("queue lock poisoned"))?;
        let current = q
            .get(task_id)
            .cloned()
            .ok_or_else(|| AppError::not_found(format!("Task {task_id} not found")))?;
        if !matches!(current.status, TaskStatus::Error | TaskStatus::Cancelled) {
            return Err(AppError::invalid_input(
                "Only failed or cancelled tasks can be retried.",
            ));
        }
        let new_attempt = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let r = q
            .update_task(task_id, |t| {
                t.attempt_id = new_attempt;
                t.status = TaskStatus::Queued;
                t.percent = 0.0;
                t.downloaded_bytes = 0;
                t.speed_bps = None;
                t.eta_secs = None;
                t.error_detail = None;
                t.filepath = None;
                t.file_size_bytes = None;
                t.updated_at_ms = now_ms();
            })
            .ok_or_else(|| AppError::not_found(format!("Task {task_id} not found")))?;
        q.set_banner(None);
        q.set_power_status(None);
        r
    };
    state.persist_queue()?;
    state.emit_queue(&app);
    SchedulerCtx::from_state(&app, &state).pump();
    Ok(rec)
}

#[tauri::command]
fn retry_failed_only(app: AppHandle, state: State<'_, AppState>) -> Result<usize, AppError> {
    let count = {
        let mut q = state
            .queue
            .lock()
            .map_err(|_| AppError::internal("queue lock poisoned"))?;
        let failed_ids = q.retry_failed_only_ids();
        for tid in &failed_ids {
            let new_attempt = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
            q.update_task(*tid, |t| {
                t.attempt_id = new_attempt;
                t.status = TaskStatus::Queued;
                t.percent = 0.0;
                t.downloaded_bytes = 0;
                t.speed_bps = None;
                t.eta_secs = None;
                t.error_detail = None;
                t.filepath = None;
                t.file_size_bytes = None;
                t.updated_at_ms = now_ms();
            });
        }
        if !failed_ids.is_empty() {
            q.set_banner(None);
            q.set_power_status(None);
        }
        failed_ids.len()
    };
    state.persist_queue()?;
    state.emit_queue(&app);
    SchedulerCtx::from_state(&app, &state).pump();
    Ok(count)
}

#[tauri::command]
fn move_task(
    task_id: u64,
    delta: isize,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, AppError> {
    let moved = state
        .queue
        .lock()
        .map_err(|_| AppError::internal("queue lock poisoned"))?
        .move_task(task_id, delta);
    if moved {
        state.persist_queue()?;
        state.emit_queue(&app);
    }
    Ok(moved)
}

#[tauri::command]
fn remove_task(
    task_id: u64,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, AppError> {
    let is_active = state
        .controls
        .lock()
        .map(|m| m.contains_key(&task_id))
        .unwrap_or(false);
    if is_active {
        return Err(AppError::invalid_input(
            "Cancel or pause the active task before removing it.",
        ));
    }
    let removed = state
        .queue
        .lock()
        .map_err(|_| AppError::internal("queue lock poisoned"))?
        .remove_task(task_id);
    if let Some(rec) = removed {
        let _ = cleanup_stage_dir(Path::new(&rec.dest_dir), &rec.attempt_id);
        state.persist_queue()?;
        state.emit_queue(&app);
        return Ok(true);
    }
    Ok(false)
}

#[tauri::command]
fn clear_finished(app: AppHandle, state: State<'_, AppState>) -> Result<usize, AppError> {
    let count = state
        .queue
        .lock()
        .map_err(|_| AppError::internal("queue lock poisoned"))?
        .clear_finished();
    if count > 0 {
        state.persist_queue()?;
        state.emit_queue(&app);
    }
    Ok(count)
}

#[tauri::command]
fn resolve_conflict(
    task_id: u64,
    decision: String,
    apply_to_remaining: Option<bool>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<TaskRecord, AppError> {
    let norm_decision = decision.trim().to_lowercase();
    let apply_all = apply_to_remaining.unwrap_or(false);
    let target_ids: Vec<u64> = if apply_all {
        let q = state
            .queue
            .lock()
            .map_err(|_| AppError::internal("queue lock poisoned"))?;
        let mut ids: Vec<u64> = q.pending_conflicts().iter().map(|c| c.task_id).collect();
        if !ids.contains(&task_id) {
            ids.insert(0, task_id);
        }
        ids
    } else {
        vec![task_id]
    };

    if apply_all {
        let policy = match norm_decision.as_str() {
            "overwrite" => Some(ConflictPolicy::Overwrite),
            "skip" => Some(ConflictPolicy::Skip),
            "rename" => Some(ConflictPolicy::Rename),
            _ => None,
        };
        if let Some(p) = policy {
            if let Ok(mut q) = state.queue.lock() {
                let queued_ids: Vec<u64> = q
                    .tasks()
                    .iter()
                    .filter(|t| !t.is_parent && t.status.is_queued_or_active())
                    .map(|t| t.task_id)
                    .collect();
                for qid in queued_ids {
                    q.update_task(qid, |t| t.conflict_policy = p);
                }
            }
        }
    }

    let ctx = SchedulerCtx::from_state(&app, &state);
    let _res_guard = state
        .reservation_lock
        .lock()
        .map_err(|_| AppError::internal("reservation lock poisoned"))?;

    let mut last_record: Option<TaskRecord> = None;
    for cur_id in target_ids {
        let (task, prompt) = {
            let q = state
                .queue
                .lock()
                .map_err(|_| AppError::internal("queue lock poisoned"))?;
            let t = q
                .get(cur_id)
                .cloned()
                .ok_or_else(|| AppError::not_found("Task not found."))?;
            let p = q
                .pending_conflicts()
                .iter()
                .find(|c| c.task_id == cur_id)
                .cloned()
                .ok_or_else(|| AppError::not_found("No pending conflict prompt for this task."))?;
            (t, p)
        };

        let dest_dir = PathBuf::from(&task.dest_dir);
        let stage_dir = attempt_stage_dir(&dest_dir, &task.attempt_id);
        let staged_path = PathBuf::from(task.filepath.clone().unwrap_or_default());

        match norm_decision.as_str() {
            "skip" => {
                let _ = fs::remove_dir_all(&stage_dir);
                let updated = {
                    let mut q = state
                        .queue
                        .lock()
                        .map_err(|_| AppError::internal("queue lock poisoned"))?;
                    q.remove_pending_conflict(cur_id);
                    q.update_task(cur_id, |t| {
                        t.status = TaskStatus::Skipped;
                        t.percent = 100.0;
                        t.filepath = Some(prompt.existing_path.clone());
                        t.updated_at_ms = now_ms();
                    })
                    .ok_or_else(|| AppError::not_found("Task not found."))?
                };
                last_record = Some(updated);
            }
            "rename" | "overwrite" => {
                let overwrite = norm_decision == "overwrite";
                let target = if overwrite {
                    PathBuf::from(&prompt.existing_path)
                } else {
                    crate::verify::next_renamed_path(&dest_dir, &prompt.title)
                };
                let committed_sidecars = if task.options.subs_mode == SubsMode::Srt {
                    commit_srt_sidecars(&stage_dir, &dest_dir, &target)
                } else {
                    Vec::new()
                };
                let committed =
                    commit_staged_file(&staged_path, &dest_dir, &target, overwrite, &stage_dir)?;
                let display_title = committed
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| prompt.title.clone());
                let size_bytes = fs::metadata(&committed).map(|m| m.len()).unwrap_or(0);
                ctx.finalize_verified_history(
                    &task,
                    display_title,
                    committed.to_string_lossy().to_string(),
                    size_bytes,
                    committed_sidecars,
                );
                last_record = state
                    .queue
                    .lock()
                    .map_err(|_| AppError::internal("queue lock poisoned"))?
                    .get(cur_id)
                    .cloned();
            }
            other => {
                return Err(AppError::invalid_input(format!(
                    "Unsupported conflict decision '{other}'. Use 'rename', 'overwrite', or 'skip'."
                )));
            }
        }
    }

    state.persist_queue()?;
    state.emit_queue(&app);
    ctx.pump();
    last_record.ok_or_else(|| AppError::not_found("No conflict task resolved."))
}

// ---------- Downloads Library Commands ----------

#[tauri::command]
fn query_library(
    search: Option<String>,
    filter: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<LibraryItem>, AppError> {
    let entries = state.store.load_history()?;
    let q_low = search.unwrap_or_default().trim().to_lowercase();
    let f_low = filter.unwrap_or_else(|| "all".to_string()).trim().to_lowercase();

    let mut out = Vec::with_capacity(entries.len());
    for entry in entries {
        let fp = PathBuf::from(&entry.filepath);
        let file_exists = !entry.filepath.is_empty() && fp.is_file();
        let filter_ok = match f_low.as_str() {
            "video" => entry.format == DownloadFormat::Mp4,
            "audio" => entry.format == DownloadFormat::Mp3,
            "missing" => !file_exists,
            _ => true,
        };
        if !filter_ok {
            continue;
        }
        if !q_low.is_empty() {
            let hay_hit = entry.title.to_lowercase().contains(&q_low)
                || entry.url.to_lowercase().contains(&q_low)
                || entry.filepath.to_lowercase().contains(&q_low);
            if !hay_hit {
                continue;
            }
        }
        out.push(LibraryItem { entry, file_exists });
    }
    Ok(out)
}

#[tauri::command]
fn get_history(state: State<'_, AppState>) -> Result<Vec<HistoryEntry>, AppError> {
    state.store.load_history()
}

#[tauri::command]
fn open_history_file(entry_id: String, state: State<'_, AppState>) -> Result<(), AppError> {
    let entries = state.store.load_history()?;
    let entry = entries
        .into_iter()
        .find(|e| e.entry_id == entry_id)
        .ok_or_else(|| AppError::not_found("Library entry not found."))?;
    let target = PathBuf::from(&entry.filepath);
    let dest = PathBuf::from(&entry.dest_dir);
    if !target.is_file() {
        return Err(AppError::not_found("File is missing on disk."));
    }
    let canonical = ensure_path_inside_dir(&dest, &target)?;
    open_file_os(&canonical)
}

#[tauri::command]
fn open_history_folder(entry_id: String, state: State<'_, AppState>) -> Result<String, AppError> {
    let entries = state.store.load_history()?;
    let entry = entries
        .into_iter()
        .find(|e| e.entry_id == entry_id)
        .ok_or_else(|| AppError::not_found("Library entry not found."))?;
    let target = PathBuf::from(&entry.filepath);
    let dest = PathBuf::from(&entry.dest_dir);
    if target.is_file() {
        let canonical = ensure_path_inside_dir(&dest, &target)?;
        open_folder_select_os(&canonical)?;
        return Ok("selected".to_string());
    }
    if dest.is_dir() {
        open_file_os(&dest)?;
        return Ok("folder_only_missing_file".to_string());
    }
    Err(AppError::not_found("Containing folder no longer exists."))
}

#[tauri::command]
fn redownload_history_entry(
    entry_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<TaskRecord, AppError> {
    let entries = state.store.load_history()?;
    let entry = entries
        .into_iter()
        .find(|e| e.entry_id == entry_id)
        .ok_or_else(|| AppError::not_found("Library entry not found."))?;
    let fmt = match entry.format {
        DownloadFormat::Mp4 => "mp4",
        DownloadFormat::Mp3 => "mp3",
    };
    enqueue_download(
        entry.url,
        fmt.to_string(),
        entry.dest_dir,
        None,
        Some(false),
        None,
        None,
        Some(true),
        app,
        state,
    )
}

#[tauri::command]
fn remove_history_entry(
    entry_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, AppError> {
    let removed = state.store.remove_history_entry(&entry_id)?;
    state.emit_history(&app);
    Ok(removed.is_some())
}

#[tauri::command]
fn delete_history_file_from_disk(
    entry_id: String,
    remove_record: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, AppError> {
    let entries = state.store.load_history()?;
    let entry = entries
        .into_iter()
        .find(|e| e.entry_id == entry_id)
        .ok_or_else(|| AppError::not_found("Library entry not found."))?;
    let target = PathBuf::from(&entry.filepath);
    let dest = PathBuf::from(&entry.dest_dir);
    if !target.is_file() {
        if remove_record {
            let _ = state.store.remove_history_entry(&entry_id)?;
            state.emit_history(&app);
        }
        return Err(AppError::not_found("File is already missing on disk."));
    }
    let canonical = ensure_path_inside_dir(&dest, &target)?;
    fs::remove_file(&canonical)
        .map_err(|e| AppError::io(format!("Failed deleting file from disk (may be in use): {e}")))?;
    for sc in &entry.sidecar_paths {
        let sp = PathBuf::from(sc);
        if sp.is_file() {
            if let Ok(sc_canon) = ensure_path_inside_dir(&dest, &sp) {
                let _ = fs::remove_file(sc_canon);
            }
        }
    }
    if remove_record {
        let _ = state.store.remove_history_entry(&entry_id)?;
    }
    state.emit_history(&app);
    Ok(true)
}

// ---------- Archive, Logs, Backup & Legacy Migration Commands ----------

#[tauri::command]
fn get_archive_info(state: State<'_, AppState>) -> Result<ArchiveInfo, AppError> {
    let entries = state.store.load_archive_entries()?;
    Ok(ArchiveInfo {
        count: entries.len(),
        entries,
    })
}

#[tauri::command]
fn remove_archive_entry(entry: String, state: State<'_, AppState>) -> Result<bool, AppError> {
    state.store.remove_archive_entry(&entry)
}

#[tauri::command]
fn clear_archive(state: State<'_, AppState>) -> Result<(), AppError> {
    state.store.clear_archive()
}

#[tauri::command]
fn get_error_log_tail(max_lines: Option<usize>, state: State<'_, AppState>) -> Result<String, AppError> {
    state.store.read_error_log_tail(max_lines.unwrap_or(100))
}

#[tauri::command]
fn export_backup_zip(out_path: String, state: State<'_, AppState>) -> Result<BackupExportResult, AppError> {
    crate::backup::export_backup_zip(&state.store, Path::new(out_path.trim()))
}

#[tauri::command]
fn import_backup_zip(
    in_path: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<BackupImportResult, AppError> {
    let res = crate::backup::import_backup_zip(&state.store, Path::new(in_path.trim()))?;
    state.emit_history(&app);
    Ok(res)
}

#[tauri::command]
fn detect_legacy_byload_data(source_dir: Option<String>) -> LegacyDetection {
    let path_opt = source_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(Path::new);
    crate::migration::detect_legacy_byload_data(path_opt)
}

#[tauri::command]
fn preview_legacy_migration(source_dir: String) -> Result<LegacyMigrationPreview, AppError> {
    crate::migration::preview_legacy_migration(Path::new(source_dir.trim()))
}

#[tauri::command]
fn migrate_from_legacy_byload(
    source_dir: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LegacyMigrationResult, AppError> {
    let res = crate::migration::migrate_from_legacy_byload(&state.store, Path::new(source_dir.trim()))?;
    let (next_id, loaded_tasks) = state.store.load_queue()?;
    if let Ok(mut q) = state.queue.lock() {
        *q = QueueIndex::from_tasks(next_id, loaded_tasks);
    }
    state.emit_queue(&app);
    state.emit_history(&app);
    Ok(res)
}

#[tauri::command]
fn rollback_legacy_migration(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<MigrationRollbackResult, AppError> {
    let res = crate::migration::rollback_legacy_migration(&state.store)?;
    let (next_id, loaded_tasks) = state.store.load_queue()?;
    if let Ok(mut q) = state.queue.lock() {
        *q = QueueIndex::from_tasks(next_id, loaded_tasks);
    }
    state.emit_queue(&app);
    state.emit_history(&app);
    Ok(res)
}

#[tauri::command]
fn has_migration_rollback(state: State<'_, AppState>) -> bool {
    state.store.has_migration_rollback()
}

// ---------- Windows Shell Helpers ----------

#[cfg(windows)]
fn open_file_os(path: &Path) -> Result<(), AppError> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let verb: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
    let file_w: Vec<u16> = path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let res = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file_w.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if (res as isize) <= 32 {
        return Err(AppError::io(format!(
            "OS failed to open path (ShellExecuteW code {})",
            res as isize
        )));
    }
    Ok(())
}

#[cfg(windows)]
fn open_folder_select_os(file_path: &Path) -> Result<(), AppError> {
    use windows_sys::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED,
    };
    use windows_sys::Win32::UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems};

    let wide: Vec<u16> = file_path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    unsafe {
        let hr_init = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let pidl = ILCreateFromPathW(wide.as_ptr());
        let res = if !pidl.is_null() {
            let hr = SHOpenFolderAndSelectItems(pidl, 0, std::ptr::null(), 0);
            ILFree(pidl);
            hr
        } else {
            -1
        };
        if hr_init >= 0 {
            CoUninitialize();
        }
        if res == 0 {
            return Ok(());
        }
    }

    if let Some(parent) = file_path.parent() {
        return open_file_os(parent);
    }
    Err(AppError::io("Failed opening containing folder."))
}

#[cfg(not(windows))]
fn open_file_os(_path: &Path) -> Result<(), AppError> {
    Err(AppError::io("OS open is only supported on Windows"))
}

#[cfg(not(windows))]
fn open_folder_select_os(_path: &Path) -> Result<(), AppError> {
    Err(AppError::io("Explorer reveal is only supported on Windows"))
}

pub fn run() {
    let store = match AppStore::open_default() {
        Ok(s) => Arc::new(s),
        Err(e) => {
            eprintln!("ReelFinch failed to initialize data store: {e}");
            return;
        }
    };
    let initial_theme_dark = store
        .load_settings()
        .map(|s| theme::resolve_theme_state(&s.theme_mode).resolved_dark)
        .unwrap_or(true);
    let (next_id, restored_tasks) = store.load_queue().unwrap_or((1, Vec::new()));
    let state = AppState {
        store,
        tools: Arc::new(ToolPaths::discover()),
        queue: Arc::new(Mutex::new(QueueIndex::from_tasks(next_id, restored_tasks))),
        controls: Arc::new(Mutex::new(HashMap::new())),
        reservation_lock: Arc::new(Mutex::new(())),
        power_executor: Arc::new(SafeHostPowerExecutor),
        probe_controller: Arc::new(probe::ProbeController::new()),
        search_controller: Arc::new(search::SearchController::new()),
    };

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(state)
        .setup(move |app| {
            apply_main_window_theme(app.handle(), initial_theme_dark);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            update_settings,
            get_theme_state,
            sync_window_theme,
            probe_media_url,
            cancel_media_probe,
            search_youtube,
            cancel_youtube_search,
            expand_playlist_entries,
            expand_playlist_urls,
            pick_batch_file,
            import_batch_file,
            check_duplicate_task,
            enqueue_chapters,
            toggle_pin_folder,
            record_recent_folder,
            set_language,
            set_default_dir,
            pick_destination_folder,
            pick_backup_file,
            get_engine_status,
            get_queue_snapshot,
            enqueue_download,
            enqueue_batch_group,
            pause_task,
            pause_all,
            resume_task,
            resume_all,
            cancel_task,
            cancel_all,
            retry_task,
            retry_failed_only,
            move_task,
            remove_task,
            clear_finished,
            resolve_conflict,
            query_library,
            get_history,
            open_history_file,
            open_history_folder,
            redownload_history_entry,
            remove_history_entry,
            delete_history_file_from_disk,
            get_archive_info,
            remove_archive_entry,
            clear_archive,
            get_error_log_tail,
            export_backup_zip,
            import_backup_zip,
            detect_legacy_byload_data,
            preview_legacy_migration,
            migrate_from_legacy_byload,
            rollback_legacy_migration,
            has_migration_rollback,
        ]);

    let app_result = builder.build(tauri::generate_context!());
    match app_result {
        Ok(app) => {
            app.run(|app_handle, event| {
                if let RunEvent::ExitRequested { .. } | RunEvent::Exit = event {
                    let st = app_handle.state::<AppState>();
                    st.probe_controller.cancel_active();
                    st.search_controller.cancel_active();
                    st.terminate_all_jobs();
                    let _ = st.persist_queue();
                }
            });
        }
        Err(e) => {
            eprintln!("ReelFinch failed to start Tauri runtime: {e}");
        }
    }
}
