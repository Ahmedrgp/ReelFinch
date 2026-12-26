pub mod error;
pub mod job;
pub mod models;
pub mod queue;
pub mod store;
pub mod tools;
pub mod updater;
pub mod verify;
pub mod ytdlp;

use crate::error::AppError;
use crate::models::{
    AppSettings, DownloadFormat, EngineStatus, HistoryEntry, Language, NotificationBanner,
    QueueSnapshot, TaskRecord, TaskStatus,
};
use crate::queue::QueueIndex;
use crate::store::{now_ms, AppStore};
use crate::tools::ToolPaths;
use crate::verify::{
    cleanup_attempt_temp_files, validate_dest_dir, validate_media_url, verify_final_media,
};
use crate::ytdlp::{build_ytdlp_args, run_ytdlp_attempt, StructuredSignal, TaskControl};
use chrono::Local;
use std::collections::HashMap;
use std::path::PathBuf;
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
}

impl AppState {
    pub fn emit_queue(&self, app: &AppHandle) {
        if let Ok(q) = self.queue.lock() {
            let snap = q.snapshot();
            let _ = app.emit("rf-queue-updated", snap);
        }
    }

    pub fn persist_queue(&self) {
        if let Ok(q) = self.queue.lock() {
            let _ = self.store.save_queue(q.next_task_id(), q.tasks());
        }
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

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, AppError> {
    state.store.load_settings()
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
    let mut settings = state.store.load_settings()?;
    settings.language = lang;
    state.store.save_settings(&settings)?;
    Ok(settings)
}

#[tauri::command]
fn set_default_dir(dir: String, state: State<'_, AppState>) -> Result<AppSettings, AppError> {
    let valid_dir = validate_dest_dir(&dir)?;
    let mut settings = state.store.load_settings()?;
    settings.default_dir = valid_dir.to_string_lossy().to_string();
    state.store.save_settings(&settings)?;
    Ok(settings)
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
async fn get_engine_status(state: State<'_, AppState>) -> Result<EngineStatus, AppError> {
    let tools = Arc::clone(&state.tools);
    let data_dir = state.store.data_dir().to_path_buf();
    tauri::async_runtime::spawn_blocking(move || tools.probe_status(&data_dir))
        .await
        .map_err(|e| AppError::internal(format!("engine status probe failed: {e}")))
}

#[tauri::command]
fn get_queue_snapshot(state: State<'_, AppState>) -> Result<QueueSnapshot, AppError> {
    let q = state
        .queue
        .lock()
        .map_err(|_| AppError::internal("queue lock poisoned"))?;
    Ok(q.snapshot())
}

#[tauri::command]
fn get_history(state: State<'_, AppState>) -> Result<Vec<HistoryEntry>, AppError> {
    state.store.load_history()
}

#[tauri::command]
fn enqueue_download(
    url: String,
    format: String,
    dest_dir: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<TaskRecord, AppError> {
    let valid_url = validate_media_url(&url)?;
    let dl_format = match format.trim().to_lowercase().as_str() {
        "mp4" | "video" => DownloadFormat::Mp4,
        "mp3" | "audio" => DownloadFormat::Mp3,
        other => {
            return Err(AppError::invalid_input(format!(
                "Unsupported format '{other}'. Use 'mp4' or 'mp3'."
            )));
        }
    };
    let valid_dest = validate_dest_dir(&dest_dir)?;
    let attempt_id = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();

    let title = derive_display_title(&valid_url);
    let task = {
        let mut q = state
            .queue
            .lock()
            .map_err(|_| AppError::internal("queue lock poisoned"))?;
        let task_id = q.allocate_task_id();
        let rec = TaskRecord {
            task_id,
            attempt_id: attempt_id.clone(),
            title,
            url: valid_url.clone(),
            format: dl_format,
            dest_dir: valid_dest.to_string_lossy().to_string(),
            status: TaskStatus::Extracting,
            percent: 0.0,
            downloaded_bytes: 0,
            total_bytes: None,
            speed_bps: None,
            eta_secs: None,
            filepath: None,
            file_size_bytes: None,
            error_detail: None,
            parent_task_id: None,
            updated_at_ms: now_ms(),
        };
        q.insert_existing(rec.clone());
        q.set_banner(None);
        rec
    };

    state.persist_queue();
    state.emit_queue(&app);

    spawn_worker_thread(
        app,
        Arc::clone(&state.store),
        Arc::clone(&state.tools),
        Arc::clone(&state.queue),
        Arc::clone(&state.controls),
        task.clone(),
    );

    Ok(task)
}

#[tauri::command]
async fn pause_task(
    task_id: u64,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<TaskRecord, AppError> {
    let controls = Arc::clone(&state.controls);
    let queue = Arc::clone(&state.queue);
    let store = Arc::clone(&state.store);
    tauri::async_runtime::spawn_blocking(move || {
        let ctrl = controls
            .lock()
            .map_err(|_| AppError::internal("controls lock poisoned"))?
            .get(&task_id)
            .cloned();
        if let Some(c) = ctrl {
            c.pause_requested.store(true, Ordering::Release);
            c.terminate_job()?;
            wait_for_zero_pids(&c, Duration::from_secs(5));
        }

        let updated = {
            let mut q = queue
                .lock()
                .map_err(|_| AppError::internal("queue lock poisoned"))?;
            let rec = q
                .update_task(task_id, |t| {
                    if !t.status.is_terminal() {
                        t.status = TaskStatus::Paused;
                        t.speed_bps = None;
                        t.eta_secs = None;
                        t.updated_at_ms = now_ms();
                    }
                })
                .ok_or_else(|| AppError::not_found(format!("Task {task_id} not found")))?;
            if rec.status == TaskStatus::Paused {
                q.set_banner(Some(NotificationBanner {
                    kind: "info".to_string(),
                    code: "task_paused".to_string(),
                    detail: String::new(),
                }));
            }
            let _ = store.save_queue(q.next_task_id(), q.tasks());
            let _ = app.emit("rf-queue-updated", q.snapshot());
            rec
        };
        Ok(updated)
    })
    .await
    .map_err(|e| AppError::internal(format!("pause task failed: {e}")))?
}

#[tauri::command]
fn resume_task(
    task_id: u64,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<TaskRecord, AppError> {
    let task = {
        let mut q = state
            .queue
            .lock()
            .map_err(|_| AppError::internal("queue lock poisoned"))?;
        let current = q
            .get(task_id)
            .cloned()
            .ok_or_else(|| AppError::not_found(format!("Task {task_id} not found")))?;
        if current.status != TaskStatus::Paused {
            return Err(AppError::invalid_input(
                "Only paused tasks can be resumed.",
            ));
        }
        let rec = q
            .update_task(task_id, |t| {
                t.status = TaskStatus::Extracting;
                t.error_detail = None;
                t.updated_at_ms = now_ms();
            })
            .ok_or_else(|| AppError::not_found(format!("Task {task_id} not found")))?;
        q.set_banner(None);
        rec
    };

    state.persist_queue();
    state.emit_queue(&app);

    spawn_worker_thread(
        app,
        Arc::clone(&state.store),
        Arc::clone(&state.tools),
        Arc::clone(&state.queue),
        Arc::clone(&state.controls),
        task.clone(),
    );

    Ok(task)
}

#[tauri::command]
async fn cancel_task(
    task_id: u64,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<TaskRecord, AppError> {
    let controls = Arc::clone(&state.controls);
    let queue = Arc::clone(&state.queue);
    let store = Arc::clone(&state.store);
    tauri::async_runtime::spawn_blocking(move || {
        let ctrl = controls
            .lock()
            .map_err(|_| AppError::internal("controls lock poisoned"))?
            .get(&task_id)
            .cloned();
        if let Some(c) = ctrl {
            c.cancel_requested.store(true, Ordering::Release);
            c.terminate_job()?;
            wait_for_zero_pids(&c, Duration::from_secs(5));
        }

        let (updated, dest_dir, attempt_id) = {
            let mut q = queue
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
            q.set_banner(Some(NotificationBanner {
                kind: "info".to_string(),
                code: "task_cancelled".to_string(),
                detail: String::new(),
            }));
            (rec.clone(), PathBuf::from(rec.dest_dir), rec.attempt_id)
        };

        if dest_dir.is_dir() {
            let _ = cleanup_attempt_temp_files(&dest_dir, &attempt_id);
        }

        if let Ok(q) = queue.lock() {
            let _ = store.save_queue(q.next_task_id(), q.tasks());
            let _ = app.emit("rf-queue-updated", q.snapshot());
        }
        Ok(updated)
    })
    .await
    .map_err(|e| AppError::internal(format!("cancel task failed: {e}")))?
}

#[tauri::command]
fn open_history_file(entry_id: String, state: State<'_, AppState>) -> Result<(), AppError> {
    let entries = state.store.load_history()?;
    let entry = entries
        .into_iter()
        .find(|e| e.entry_id == entry_id)
        .ok_or_else(|| AppError::not_found("History entry not found."))?;
    let target = PathBuf::from(&entry.filepath);
    let dest = PathBuf::from(&entry.dest_dir);
    let canonical = crate::verify::ensure_path_inside_dir(&dest, &target)?;
    if !canonical.is_file() {
        return Err(AppError::not_found("File no longer exists on disk."));
    }
    open_file_os(&canonical)
}

#[cfg(windows)]
fn open_file_os(path: &std::path::Path) -> Result<(), AppError> {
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
            "OS failed to open file (ShellExecuteW code {})",
            res as isize
        )));
    }
    Ok(())
}

#[cfg(not(windows))]
fn open_file_os(_path: &std::path::Path) -> Result<(), AppError> {
    Err(AppError::io("OS open is only supported on Windows"))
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

fn spawn_worker_thread(
    app: AppHandle,
    store: Arc<AppStore>,
    tools: Arc<ToolPaths>,
    queue: Arc<Mutex<QueueIndex>>,
    controls: Arc<Mutex<HashMap<u64, Arc<TaskControl>>>>,
    task: TaskRecord,
) {
    let task_id = task.task_id;
    let control = Arc::new(TaskControl::new());
    if let Ok(mut map) = controls.lock() {
        map.insert(task_id, Arc::clone(&control));
    }

    thread::spawn(move || {
        let started_at = SystemTime::now();
        let dest_path = PathBuf::from(&task.dest_dir);

        let Some(ytdlp_exe) = tools.yt_dlp.clone() else {
            finish_with_error(
                &app,
                &store,
                &queue,
                task_id,
                "yt-dlp.exe is missing from tools directory.",
            );
            remove_control(&controls, task_id);
            return;
        };

        let args = build_ytdlp_args(&task.url, task.format, &dest_path, &task.attempt_id, &tools);

        let emit_state = |q: &Arc<Mutex<QueueIndex>>| {
            if let Ok(guard) = q.lock() {
                let _ = app.emit("rf-queue-updated", guard.snapshot());
            }
        };

        let run_res = run_ytdlp_attempt(&ytdlp_exe, &args, &control, |sig| {
            if control.cancel_requested.load(Ordering::Acquire)
                || control.pause_requested.load(Ordering::Acquire)
            {
                return;
            }
            if let Ok(mut q) = queue.lock() {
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
                                if let Some(name) = std::path::Path::new(f).file_name() {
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
            emit_state(&queue);
        });

        let cancelled = control.cancel_requested.load(Ordering::Acquire);
        let paused = control.pause_requested.load(Ordering::Acquire);

        if cancelled {
            let _ = cleanup_attempt_temp_files(&dest_path, &task.attempt_id);
            if let Ok(mut q) = queue.lock() {
                q.update_task(task_id, |t| {
                    t.status = TaskStatus::Cancelled;
                    t.speed_bps = None;
                    t.eta_secs = None;
                    t.updated_at_ms = now_ms();
                });
                q.set_banner(Some(NotificationBanner {
                    kind: "info".to_string(),
                    code: "task_cancelled".to_string(),
                    detail: String::new(),
                }));
                let _ = store.save_queue(q.next_task_id(), q.tasks());
            }
            emit_state(&queue);
            remove_control(&controls, task_id);
            return;
        }

        if paused {
            if let Ok(mut q) = queue.lock() {
                q.update_task(task_id, |t| {
                    t.status = TaskStatus::Paused;
                    t.speed_bps = None;
                    t.eta_secs = None;
                    t.updated_at_ms = now_ms();
                });
                q.set_banner(Some(NotificationBanner {
                    kind: "info".to_string(),
                    code: "task_paused".to_string(),
                    detail: String::new(),
                }));
                let _ = store.save_queue(q.next_task_id(), q.tasks());
            }
            emit_state(&queue);
            remove_control(&controls, task_id);
            return;
        }

        let outcome = match run_res {
            Ok(o) => o,
            Err(e) => {
                finish_with_error(&app, &store, &queue, task_id, &e.message);
                remove_control(&controls, task_id);
                return;
            }
        };

        // Transition explicitly to verifying before trusting any output.
        if let Ok(mut q) = queue.lock() {
            q.update_task(task_id, |t| {
                t.status = TaskStatus::Verifying;
                t.speed_bps = None;
                t.eta_secs = None;
                t.updated_at_ms = now_ms();
            });
        }
        emit_state(&queue);

        match verify_final_media(
            outcome.exit_code,
            false,
            outcome.captured_filepath.as_deref(),
            &dest_path,
            &task.attempt_id,
            started_at,
            tools.ffprobe.as_deref(),
        ) {
            Ok(verified) => {
                let final_path_str = verified.filepath.to_string_lossy().to_string();
                let display_title = verified
                    .filepath
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| task.title.clone());

                let history_entry = HistoryEntry {
                    entry_id: format!("{}_{}", now_ms(), task_id),
                    task_id,
                    attempt_id: task.attempt_id.clone(),
                    title: display_title.clone(),
                    url: task.url.clone(),
                    format: task.format,
                    dest_dir: task.dest_dir.clone(),
                    filepath: final_path_str.clone(),
                    file_size_bytes: verified.size_bytes,
                    completed_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
                };

                if let Ok(updated_hist) = store.add_history_entry(history_entry) {
                    let _ = app.emit("rf-history-updated", updated_hist);
                } else {
                    finish_with_error(
                        &app,
                        &store,
                        &queue,
                        task_id,
                        "verified file on disk but failed to persist history entry",
                    );
                    remove_control(&controls, task_id);
                    return;
                }

                if let Ok(mut q) = queue.lock() {
                    q.update_task(task_id, |t| {
                        t.status = TaskStatus::Finished;
                        t.title = display_title.clone();
                        t.percent = 100.0;
                        t.filepath = Some(final_path_str);
                        t.file_size_bytes = Some(verified.size_bytes);
                        t.speed_bps = None;
                        t.eta_secs = Some(0.0);
                        t.error_detail = None;
                        t.updated_at_ms = now_ms();
                    });
                    q.set_banner(Some(NotificationBanner {
                        kind: "success".to_string(),
                        code: "task_finished".to_string(),
                        detail: display_title,
                    }));
                    let _ = store.save_queue(q.next_task_id(), q.tasks());
                }
                emit_state(&queue);
            }
            Err(ver_err) => {
                let msg = if !outcome.stderr_tail.is_empty() && outcome.exit_code != 0 {
                    format!("{} ({})", ver_err.message, outcome.stderr_tail)
                } else {
                    ver_err.message
                };
                finish_with_error(&app, &store, &queue, task_id, &msg);
            }
        }

        remove_control(&controls, task_id);
    });
}

fn finish_with_error(
    app: &AppHandle,
    store: &Arc<AppStore>,
    queue: &Arc<Mutex<QueueIndex>>,
    task_id: u64,
    message: &str,
) {
    let clean = crate::error::sanitize_sensitive_text(message);
    if let Ok(mut q) = queue.lock() {
        q.update_task(task_id, |t| {
            t.status = TaskStatus::Error;
            t.speed_bps = None;
            t.eta_secs = None;
            t.error_detail = Some(clean.clone());
            t.updated_at_ms = now_ms();
        });
        q.set_banner(Some(NotificationBanner {
            kind: "error".to_string(),
            code: "task_error".to_string(),
            detail: clean,
        }));
        let _ = store.save_queue(q.next_task_id(), q.tasks());
        let _ = app.emit("rf-queue-updated", q.snapshot());
    }
}

fn remove_control(controls: &Arc<Mutex<HashMap<u64, Arc<TaskControl>>>>, task_id: u64) {
    if let Ok(mut map) = controls.lock() {
        map.remove(&task_id);
    }
}

pub fn run() {
    let store = match AppStore::open_default() {
        Ok(s) => Arc::new(s),
        Err(e) => {
            eprintln!("ReelFinch failed to initialize data store: {e}");
            return;
        }
    };
    let (next_id, restored_tasks) = store.load_queue().unwrap_or((1, Vec::new()));
    let state = AppState {
        store,
        tools: Arc::new(ToolPaths::discover()),
        queue: Arc::new(Mutex::new(QueueIndex::from_tasks(next_id, restored_tasks))),
        controls: Arc::new(Mutex::new(HashMap::new())),
    };

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            get_settings,
            set_language,
            set_default_dir,
            pick_destination_folder,
            get_engine_status,
            get_queue_snapshot,
            get_history,
            enqueue_download,
            pause_task,
            resume_task,
            cancel_task,
            open_history_file,
        ]);

    let app_result = builder.build(tauri::generate_context!());
    match app_result {
        Ok(app) => {
            app.run(|app_handle, event| {
                if let RunEvent::ExitRequested { .. } | RunEvent::Exit = event {
                    let st = app_handle.state::<AppState>();
                    st.terminate_all_jobs();
                    st.persist_queue();
                }
            });
        }
        Err(e) => {
            eprintln!("ReelFinch failed to start Tauri runtime: {e}");
        }
    }
}
