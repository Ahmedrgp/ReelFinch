pub mod app_updater;
pub mod backup;
pub mod bridge;
pub mod clipboard;
pub mod community;
pub mod dpapi;
pub mod engine_updater;
pub mod error;
pub mod hotkeys;
pub mod intake;
pub mod job;
pub mod jumplist;
pub mod media_ops;
pub mod migration;
pub mod models;
pub mod monitor;
pub mod native_host;
pub mod notifications;
pub mod portable;
pub mod probe;
pub mod queue;
pub mod scheduler;
pub mod search;
pub mod store;
pub mod taskbar;
pub mod theme;
pub mod tools;
pub mod tray;
pub mod update_tx;
pub mod updater;
pub mod verify;
pub mod webview_check;
pub mod win_integration;
pub mod ytdlp;

use crate::bridge::{
    build_extension_folders, normalize_folder_key, BridgeEnqueueOutcome, BridgeEnqueuePayload,
    BridgeFolderItem, BridgeHandler, BridgePingInfo, LocalBridgeServer, PublicActiveTask,
    PublicFolderItem,
};
use crate::error::AppError;
use crate::models::{
    AboutInfo, AppSettings, ArchiveInfo, BackupExportResult, BackupImportResult, BridgeStatus,
    ChannelCheckResult, ChannelSubscription, ChapterInfo, ClipboardPromptEvent, ConflictPolicy,
    ConflictPrompt, DownloadFormat, DownloadOptions, DuplicateCheckResult, EngineStatus,
    EngineUpdateState, HistoryEntry, InboundHandoffEvent, Language, LegacyDetection,
    LegacyMigrationPreview, LegacyMigrationResult, LibraryItem, MediaPreview,
    MigrationRollbackResult, MissedScheduleItem, NotificationBanner, PairedClientInfo,
    PairingChallengeInfo, PlaylistInfo, PostQueueAction, PowerActionStatus, PowerCountdownState,
    QueueSnapshot, ScheduleRecurrence, ScheduledDownload, SearchResponse, SettingsPatch, SubsMode,
    TaskRecord, TaskStatus, ThemeState, TrayLifecycleStatus, WindowsIntegrationStatus,
};
use crate::queue::{
    allocate_worker_rate_limit_bps, evaluate_power_action, PowerActionExecutor, QueueIndex,
};
use crate::store::{now_ms, AppStore};
use crate::tools::ToolPaths;
use crate::verify::{
    attempt_stage_dir, check_disk_space_and_fat32, cleanup_failed_stage_dir, cleanup_stage_dir,
    commit_srt_sidecars, commit_staged_file, ensure_path_inside_dir, resolve_conflict_plan,
    validate_dest_dir, validate_media_url, verify_expected_section_duration, verify_staged_media,
    ConflictPlan,
};
use crate::win_integration::{
    acquire_single_instance, HostPowerExecutor, PowerBroadcastListener, SingleInstanceGuard,
    SingleInstanceOutcome,
};
use crate::ytdlp::{
    build_ytdlp_args, run_ytdlp_attempt, title_from_progress_filename, StructuredSignal, TaskControl, YtdlpRunOptions,
};
use chrono::Local;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::thread;
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WindowEvent};

#[derive(Default)]
struct QueueSaveSignal {
    requested_gen: u64,
    completed_gen: u64,
    shutdown: bool,
}

pub struct QueueSaveWorker {
    sync: Arc<(Mutex<QueueSaveSignal>, Condvar)>,
    handle: Mutex<Option<thread::JoinHandle<()>>>,
}

impl QueueSaveWorker {
    pub fn new() -> Self {
        Self {
            sync: Arc::new((Mutex::new(QueueSaveSignal::default()), Condvar::new())),
            handle: Mutex::new(None),
        }
    }

    pub fn start(&self, app: AppHandle) {
        let Ok(mut slot) = self.handle.lock() else {
            return;
        };
        if slot.is_some() {
            return;
        }
        let sync = Arc::clone(&self.sync);
        if let Ok(jh) = thread::Builder::new()
            .name("rf-queue-saver".to_string())
            .spawn(move || {
                let (lock, cvar) = &*sync;
                loop {
                    let target_gen = {
                        let Ok(mut sig) = lock.lock() else {
                            break;
                        };
                        while sig.requested_gen <= sig.completed_gen && !sig.shutdown {
                            sig = match cvar.wait(sig) {
                                Ok(g) => g,
                                Err(_) => return,
                            };
                        }
                        if sig.requested_gen <= sig.completed_gen && sig.shutdown {
                            break;
                        }
                        sig.requested_gen
                    };

                    // Persist outside the signal lock so UI IPC never blocks on disk IO.
                    let st = app.state::<AppState>();
                    let _ = st.persist_queue_with_notify(&app);

                    if let Ok(mut sig) = lock.lock() {
                        if sig.completed_gen < target_gen {
                            sig.completed_gen = target_gen;
                        }
                        cvar.notify_all();
                    }
                }
            })
        {
            *slot = Some(jh);
        }
    }

    pub fn schedule(&self) {
        let (lock, cvar) = &*self.sync;
        if let Ok(mut sig) = lock.lock() {
            sig.requested_gen = sig.requested_gen.saturating_add(1);
            cvar.notify_all();
        }
    }

    pub fn flush_pending(&self, timeout: Duration) {
        let (lock, cvar) = &*self.sync;
        let Ok(mut sig) = lock.lock() else {
            return;
        };
        let target = sig.requested_gen;
        let deadline = std::time::Instant::now() + timeout;
        while sig.completed_gen < target {
            let now = std::time::Instant::now();
            if now >= deadline {
                break;
            }
            let wait = deadline.saturating_duration_since(now);
            match cvar.wait_timeout(sig, wait) {
                Ok((g, _)) => sig = g,
                Err(_) => break,
            }
        }
    }

    pub fn shutdown_and_join(&self) {
        let (lock, cvar) = &*self.sync;
        if let Ok(mut sig) = lock.lock() {
            sig.shutdown = true;
            cvar.notify_all();
        }
        let jh = self.handle.lock().ok().and_then(|mut g| g.take());
        if let Some(h) = jh {
            let _ = h.join();
        }
    }
}

pub struct AppState {
    pub store: Arc<AppStore>,
    pub tools: Arc<RwLock<ToolPaths>>,
    pub queue: Arc<Mutex<QueueIndex>>,
    pub controls: Arc<Mutex<HashMap<u64, Arc<TaskControl>>>>,
    pub reservation_lock: Arc<Mutex<()>>,
    pub power_executor: Arc<dyn PowerActionExecutor>,
    pub probe_controller: Arc<probe::ProbeController>,
    pub search_controller: Arc<search::SearchController>,
    pub scheduler: Arc<scheduler::ScheduleCoordinator>,
    pub bridge: Arc<Mutex<Option<LocalBridgeServer>>>,
    pub single_instance: Arc<Mutex<Option<SingleInstanceGuard>>>,
    pub power_broadcast: Arc<Mutex<Option<PowerBroadcastListener>>>,
    pub in_tray: Arc<AtomicBool>,
    pub full_exit_requested: Arc<AtomicBool>,
    pub shutdown_flag: Arc<AtomicBool>,
    pub shutdown_started: Arc<AtomicBool>,
    pub power_countdown: Arc<Mutex<Option<PowerCountdownState>>>,
    pub power_countdown_seq: Arc<AtomicU64>,
    pub pending_handoffs: Arc<Mutex<Vec<InboundHandoffEvent>>>,
    pub queue_save_error: Arc<Mutex<Option<String>>>,
    pub queue_saver: Arc<QueueSaveWorker>,
    pub app_update_state: Arc<Mutex<app_updater::AppUpdateStatus>>,
    pub app_update_cancel: Arc<AtomicBool>,
    pub clipboard_watcher: Arc<clipboard::ClipboardWatcher>,
    pub clipboard_suppression: Arc<Mutex<clipboard::ClipboardSuppression>>,
    pub pending_clipboard_offer: Arc<Mutex<Option<ClipboardPromptEvent>>>,
    pub hotkey_manager: Arc<hotkeys::GlobalHotkeyManager>,
    pub notification_grouper: Arc<Mutex<notifications::NotificationGrouper>>,
    pub last_tray_refresh_ms: Arc<AtomicU64>,
    pub last_taskbar_state: Arc<Mutex<Option<taskbar::TaskbarState>>>,
    pub last_extension_contact_ms: Arc<AtomicU64>,
    pub last_extension_browser: Arc<Mutex<Option<String>>>,
    pub legacy_extension_detected: Arc<AtomicBool>,
    pub tray_popover_anchor: Arc<Mutex<Option<(i32, i32)>>>,
    pub tray_popover_size_dip: Arc<Mutex<(f64, f64)>>,
    pub tray_popover_last_shown_ms: Arc<AtomicU64>,
    pub pending_main_action: Arc<Mutex<Option<String>>>,
    pub channels_check_in_flight: Arc<AtomicBool>,
    pub tray_action_lock: Arc<Mutex<()>>,
}

/// Deny-by-default command policy per Tauri window label.
/// Any unknown window label or unlisted command for a restricted window is rejected.
pub fn is_command_allowed_for_window(window_label: &str, command: &str) -> bool {
    match window_label {
        "main" => true,
        tray::TRAY_POPOVER_LABEL => matches!(
            command,
            "get_tray_popover_snapshot"
                | "tray_popover_resize"
                | "tray_popover_hide"
                | "tray_popover_action"
        ),
        "clipboard-prompt" => matches!(
            command,
            "get_settings"
                | "get_theme_state"
                | "get_pending_clipboard_offer"
                | "submit_intake"
                | "dismiss_clipboard_prompt"
        ),
        _ => false,
    }
}

fn snapshot_queue_tasks_and_conflicts(st: &AppState) -> (Vec<TaskRecord>, HashSet<u64>) {
    st.queue
        .lock()
        .ok()
        .map(|q| {
            let cs = q.pending_conflicts().iter().map(|c| c.task_id).collect();
            (q.tasks().to_vec(), cs)
        })
        .unwrap_or_default()
}

fn require_main_window(window: &tauri::WebviewWindow) -> Result<(), AppError> {
    if window.label() != "main" {
        return Err(AppError::new(
            "forbidden_window",
            "This action is only available from the main ReelFinch window.",
        ));
    }
    Ok(())
}

fn require_tray_popover_window(window: &tauri::WebviewWindow) -> Result<(), AppError> {
    if window.label() != tray::TRAY_POPOVER_LABEL {
        return Err(AppError::new(
            "forbidden_window",
            "This action is only available from the tray popover.",
        ));
    }
    Ok(())
}

fn require_non_tray_window(window: &tauri::WebviewWindow) -> Result<(), AppError> {
    if window.label() == tray::TRAY_POPOVER_LABEL {
        return Err(AppError::new(
            "forbidden_window",
            "This action is not permitted from the tray popover.",
        ));
    }
    Ok(())
}

fn build_current_tray_popover_snapshot_with_tasks(
    st: &AppState,
    tasks: &[TaskRecord],
    conflicts: &HashSet<u64>,
) -> tray::TrayPopoverSnapshot {
    let settings = st.store.load_settings().ok();
    let lang = settings.as_ref().map(|s| s.language).unwrap_or(Language::Ar);
    // Fail closed: mask titles if settings cannot be read.
    let privacy = settings
        .as_ref()
        .map(|s| s.notification_privacy_mode)
        .unwrap_or(true);
    let reduced_motion = settings
        .as_ref()
        .map(|s| s.reduced_motion)
        .unwrap_or(false);
    let (resolved_dark, pure_variant) = settings
        .as_ref()
        .map(resolve_titlebar_theme)
        .unwrap_or((true, false));
    let has_enabled_channels = monitor::has_enabled_subscriptions(&st.store);
    let channels_checking = st.channels_check_in_flight.load(Ordering::Acquire);
    tray::build_tray_popover_snapshot(
        env!("CARGO_PKG_VERSION"),
        lang,
        resolved_dark,
        pure_variant,
        reduced_motion,
        privacy,
        tasks,
        conflicts,
        has_enabled_channels,
        channels_checking,
    )
}

fn build_current_tray_popover_snapshot(st: &AppState) -> tray::TrayPopoverSnapshot {
    let (tasks, conflicts) = snapshot_queue_tasks_and_conflicts(st);
    build_current_tray_popover_snapshot_with_tasks(st, &tasks, &conflicts)
}

fn emit_tray_popover_snapshot_if_visible_with_tasks(
    app: &AppHandle,
    st: &AppState,
    tasks: &[TaskRecord],
    conflicts: &HashSet<u64>,
) {
    if let Some(pop) = app.get_webview_window(tray::TRAY_POPOVER_LABEL) {
        if pop.is_visible().unwrap_or(false) {
            let snap = build_current_tray_popover_snapshot_with_tasks(st, tasks, conflicts);
            let _ = app.emit_to(tray::TRAY_POPOVER_LABEL, "rf-tray-popover-snapshot", snap);
        }
    }
}

fn emit_tray_popover_snapshot_if_visible(app: &AppHandle, st: &AppState) {
    if let Some(pop) = app.get_webview_window(tray::TRAY_POPOVER_LABEL) {
        if pop.is_visible().unwrap_or(false) {
            let snap = build_current_tray_popover_snapshot(st);
            let _ = app.emit_to(tray::TRAY_POPOVER_LABEL, "rf-tray-popover-snapshot", snap);
        }
    }
}

fn place_tray_popover_window(
    app: &AppHandle,
    win: &tauri::WebviewWindow,
    click_phys: (i32, i32),
    size_dip: (f64, f64),
) {
    let monitors = tray::collect_tauri_monitor_metrics(app);
    if let Some((work_area, scale)) = tray::select_monitor_work_area(click_phys, &monitors) {
        let placement = tray::compute_tray_popover_placement(click_phys, work_area, scale, size_dip);
        let _ = win.set_size(tauri::Size::Physical(tauri::PhysicalSize::new(
            placement.width,
            placement.height,
        )));
        let _ = win.set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(
            placement.x,
            placement.y,
        )));
    }
}

fn ensure_and_toggle_tray_popover(app: &AppHandle, click_phys: (i32, i32)) {
    let st = app.state::<AppState>();
    if let Some(win) = app.get_webview_window(tray::TRAY_POPOVER_LABEL) {
        if win.is_visible().unwrap_or(false) {
            let _ = win.hide();
            return;
        }
        if let Ok(mut g) = st.tray_popover_anchor.lock() {
            *g = Some(click_phys);
        }
        let snap = build_current_tray_popover_snapshot(&st);
        let (bg, _) = window_bg_for_theme(snap.resolved_dark, snap.pure_variant);
        let _ = win.set_background_color(Some(bg));
        let size_dip = st
            .tray_popover_size_dip
            .lock()
            .ok()
            .map(|g| *g)
            .unwrap_or((tray::TRAY_POPOVER_WIDTH_DIP, tray::TRAY_POPOVER_DEFAULT_HEIGHT_DIP));
        let _ = app.emit_to(tray::TRAY_POPOVER_LABEL, "rf-tray-popover-snapshot", snap);
        place_tray_popover_window(app, &win, click_phys, size_dip);
        st.tray_popover_last_shown_ms
            .store(now_ms(), Ordering::Release);
        let _ = win.show();
        let _ = win.set_focus();
        return;
    }

    if let Ok(mut g) = st.tray_popover_anchor.lock() {
        *g = Some(click_phys);
    }
    let snap = build_current_tray_popover_snapshot(&st);
    let (bg, bg_hex) = window_bg_for_theme(snap.resolved_dark, snap.pure_variant);
    let theme_str = if snap.resolved_dark { "dark" } else { "light" };
    let var_str = if snap.pure_variant { "pure" } else { "default" };
    let lang_str = match snap.language {
        Language::En => "en",
        Language::Ar => "ar",
    };
    let dir_str = match snap.language {
        Language::En => "ltr",
        Language::Ar => "rtl",
    };
    let init_script = format!(
        "(function(){{var r=document.documentElement;if(!r)return;r.dataset.theme='{theme_str}';r.dataset.variant='{var_str}';r.lang='{lang_str}';r.dir='{dir_str}';r.style.backgroundColor='{bg_hex}';r.style.colorScheme='{theme_str}';var s=document.createElement('style');s.id='rf-boot-bg';s.textContent='html,body{{background-color:{bg_hex}!important;overflow:hidden;}}';(document.head||r).appendChild(s);}})();"
    );
    let url = tauri::WebviewUrl::App("index.html?view=tray-popover".into());
    let built = tauri::WebviewWindowBuilder::new(app, tray::TRAY_POPOVER_LABEL, url)
        .title("ReelFinch")
        .inner_size(
            tray::TRAY_POPOVER_WIDTH_DIP,
            tray::TRAY_POPOVER_DEFAULT_HEIGHT_DIP,
        )
        .resizable(false)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .background_color(bg)
        .initialization_script(&init_script)
        .build();

    if let Ok(win) = built {
        #[cfg(windows)]
        {
            if let Ok(hwnd) = win.hwnd() {
                unsafe {
                    use windows_sys::Win32::UI::WindowsAndMessaging::{
                        GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_TOOLWINDOW,
                    };
                    let raw = hwnd.0 as windows_sys::Win32::Foundation::HWND;
                    let ex = GetWindowLongPtrW(raw, GWL_EXSTYLE);
                    let _ = SetWindowLongPtrW(raw, GWL_EXSTYLE, ex | (WS_EX_TOOLWINDOW as isize));
                }
            }
        }
        let app_ev = app.clone();
        win.on_window_event(move |event| {
            if let tauri::WindowEvent::Focused(false) = event {
                let st_ev = app_ev.state::<AppState>();
                let shown_at = st_ev.tray_popover_last_shown_ms.load(Ordering::Acquire);
                if now_ms().saturating_sub(shown_at) >= 180 {
                    if let Some(w) = app_ev.get_webview_window(tray::TRAY_POPOVER_LABEL) {
                        let _ = w.hide();
                    }
                }
            }
        });
        let size_dip = st
            .tray_popover_size_dip
            .lock()
            .ok()
            .map(|g| *g)
            .unwrap_or((tray::TRAY_POPOVER_WIDTH_DIP, tray::TRAY_POPOVER_DEFAULT_HEIGHT_DIP));
        place_tray_popover_window(app, &win, click_phys, size_dip);
        st.tray_popover_last_shown_ms
            .store(now_ms(), Ordering::Release);
        let _ = win.show();
        let _ = win.set_focus();
    }
}

fn surface_tray_action_error(
    app: &AppHandle,
    st: &AppState,
    code: &str,
    ar_msg: &str,
    en_msg: &str,
) {
    let lang = st
        .store
        .load_settings()
        .map(|s| s.language)
        .unwrap_or(Language::Ar);
    let body = match lang {
        Language::Ar => ar_msg.to_string(),
        Language::En => en_msg.to_string(),
    };
    let toast_notice = notifications::CompletionNotice {
        title: "ReelFinch".to_string(),
        body: body.clone(),
        item_count: 1,
        privacy_masked: false,
        filepath: None,
        folder: None,
        is_grouped: false,
    };
    if !clipboard::is_fullscreen_or_busy() {
        notifications::show_windows_toast(&toast_notice);
    }
    let _ = app.emit_to(
        "main",
        "rf-notification",
        serde_json::json!({
            "id": format!("tray-err-{code}-{}", now_ms()),
            "kind": "error",
            "title": "ReelFinch",
            "body": body,
            "created_at_ms": now_ms(),
        }),
    );
}

fn main_hwnd_isize(app: &AppHandle) -> isize {
    #[cfg(windows)]
    {
        if let Some(win) = app.get_webview_window("main") {
            if let Ok(hwnd) = win.hwnd() {
                return hwnd.0 as isize;
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = app;
    }
    0
}

fn sync_taskbar_and_tray_with_conflicts(
    app: &AppHandle,
    store: &AppStore,
    tasks: &[TaskRecord],
    conflicts: Option<&HashSet<u64>>,
    last_tray_ms: &AtomicU64,
    last_tb_slot: &Mutex<Option<taskbar::TaskbarState>>,
    force_tray: bool,
) {
    let settings = store.load_settings().ok();
    let lang = settings.as_ref().map(|s| s.language).unwrap_or(Language::Ar);
    // Fail closed: mask titles if settings cannot be read.
    let privacy = settings
        .as_ref()
        .map(|s| s.notification_privacy_mode)
        .unwrap_or(true);
    let overlay_on = settings
        .as_ref()
        .map(|s| s.taskbar_numeric_overlay_enabled)
        .unwrap_or(true);
    let pinned_id = settings.as_ref().and_then(|s| s.pinned_taskbar_task_id);

    let tb_state = taskbar::compute_taskbar_state(tasks, pinned_id, privacy, lang, overlay_on);
    let changed = last_tb_slot
        .lock()
        .ok()
        .map(|mut g| {
            let diff = g.as_ref() != Some(&tb_state);
            if diff {
                *g = Some(tb_state.clone());
            }
            diff
        })
        .unwrap_or(true);

    if changed {
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.set_title(&tb_state.title);
        }
        let hwnd = main_hwnd_isize(app);
        if hwnd != 0 {
            let _ = taskbar::apply_taskbar_state_to_hwnd(hwnd, &tb_state);
        }
        let _ = app.emit_to("main", "rf-taskbar-updated", tb_state);
    }

    let now = now_ms();
    let prev = last_tray_ms.load(Ordering::Acquire);
    if force_tray || now.saturating_sub(prev) >= 1000 {
        last_tray_ms.store(now, Ordering::Release);
        tray::refresh_tray_progress(app, lang, tasks, privacy);
        let st_ref = app.state::<AppState>();
        if let Some(cs) = conflicts {
            emit_tray_popover_snapshot_if_visible_with_tasks(app, &st_ref, tasks, cs);
        } else {
            emit_tray_popover_snapshot_if_visible(app, &st_ref);
        }
    }
}

fn sync_taskbar_and_tray(
    app: &AppHandle,
    store: &AppStore,
    tasks: &[TaskRecord],
    last_tray_ms: &AtomicU64,
    last_tb_slot: &Mutex<Option<taskbar::TaskbarState>>,
    force_tray: bool,
) {
    sync_taskbar_and_tray_with_conflicts(
        app,
        store,
        tasks,
        None,
        last_tray_ms,
        last_tb_slot,
        force_tray,
    );
}

fn show_clipboard_prompt_window(app: &AppHandle, offer: &ClipboardPromptEvent) {
    let _ = app.emit_to("clipboard-prompt", "rf-clipboard-offer", offer.clone());
    if let Some(win) = app.get_webview_window("clipboard-prompt") {
        let _ = win.show();
        return;
    }
    let url = tauri::WebviewUrl::App("index.html?view=clipboard-prompt".into());
    let built = tauri::WebviewWindowBuilder::new(app, "clipboard-prompt", url)
        .title("ReelFinch")
        .inner_size(380.0, 156.0)
        .resizable(false)
        .decorations(false)
        .always_on_top(true)
        .focused(false)
        .skip_taskbar(true)
        .build();
    if let Ok(win) = built {
        #[cfg(windows)]
        {
            if let Ok(hwnd) = win.hwnd() {
                unsafe {
                    use windows_sys::Win32::UI::WindowsAndMessaging::{
                        GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE,
                        WS_EX_TOOLWINDOW,
                    };
                    let raw = hwnd.0 as windows_sys::Win32::Foundation::HWND;
                    let ex = GetWindowLongPtrW(raw, GWL_EXSTYLE);
                    let _ = SetWindowLongPtrW(
                        raw,
                        GWL_EXSTYLE,
                        ex | (WS_EX_NOACTIVATE as isize) | (WS_EX_TOOLWINDOW as isize),
                    );
                }
            }
        }
        let _ = win.show();
    }
}

fn start_clipboard_watcher_for_app(app: &AppHandle, st: &AppState) {
    let app_c = app.clone();
    st.clipboard_watcher.start(move |raw_text| {
        let st_i = app_c.state::<AppState>();
        let now = now_ms();
        let fs_busy = clipboard::is_fullscreen_or_busy();
        let offer_opt = st_i
            .clipboard_suppression
            .lock()
            .ok()
            .and_then(|mut sup| {
                sup.evaluate_text(&raw_text, now, fs_busy, |vid| {
                    let needle = format!("yt:{vid}");
                    st_i.queue
                        .lock()
                        .ok()
                        .map(|q| {
                            q.tasks().iter().any(|t| {
                                !t.is_parent
                                    && (t.status.is_queued_or_active() || t.status == TaskStatus::Paused)
                                    && t.duplicate_key
                                        .as_deref()
                                        .map(|k| k.contains(&needle) || k.contains(vid))
                                        .unwrap_or(false)
                            })
                        })
                        .unwrap_or(false)
                })
            });
        if let Some(offer) = offer_opt {
            let evt = ClipboardPromptEvent {
                video_id: offer.video_id,
                canonical_url: offer.canonical_url,
                detected_at_ms: offer.detected_at_ms,
            };
            if let Ok(mut g) = st_i.pending_clipboard_offer.lock() {
                *g = Some(evt.clone());
            }
            show_clipboard_prompt_window(&app_c, &evt);
        }
    });
}

fn trigger_global_hotkey_paste(app: &AppHandle) {
    let Some(raw) = clipboard::read_clipboard_unicode_text() else {
        return;
    };
    let clean = raw.trim().to_string();
    if let Ok(valid) = validate_media_url(&clean) {
        let st = app.state::<AppState>();
        tray::restore_main_window(app);
        st.in_tray.store(false, Ordering::Release);
        st.emit_tray_status(app);
        let evt = InboundHandoffEvent {
            kind: "url".to_string(),
            url: Some(valid),
            mode: Some("preview".to_string()),
            quality: None,
            urls: Vec::new(),
            source: "hotkey".to_string(),
        };
        if let Ok(mut pending) = st.pending_handoffs.lock() {
            pending.push(evt.clone());
        }
        let _ = app.emit_to("main", "rf-inbound-handoff", evt);
    }
}

fn emit_queue_save_error_state(app: &AppHandle, detail: Option<&str>) {
    let payload = serde_json::json!({
        "ok": detail.is_none(),
        "detail": detail,
    });
    let _ = app.emit_to("main", "rf-queue-save-error", payload);
}

fn handle_queue_save_outcome(
    app: Option<&AppHandle>,
    store: &AppStore,
    queue: &Mutex<QueueIndex>,
    err_slot: &Mutex<Option<String>>,
    next_id: u64,
    snapshot: &[TaskRecord],
    save_res: Result<(), AppError>,
) -> Result<(), AppError> {
    match save_res {
        Ok(()) => {
            let had_error = err_slot
                .lock()
                .ok()
                .and_then(|mut g| g.take())
                .is_some();
            if had_error {
                if let Some(a) = app {
                    emit_queue_save_error_state(a, None);
                }
            }
            Ok(())
        }
        Err(e) => {
            let clean = crate::error::sanitize_sensitive_text(&e.message);
            let _ = store.append_error_log("queue_save", &clean);
            let recovery_note = match store.save_queue_recovery(next_id, snapshot) {
                Ok(()) => " (emergency snapshot saved to queue.recovery.json)",
                Err(re) => {
                    let _ = store.append_error_log(
                        "queue_save",
                        &format!(
                            "queue.recovery.json fallback failed: {}",
                            crate::error::sanitize_sensitive_text(&re.message)
                        ),
                    );
                    " (emergency recovery snapshot also failed; keep app open to retry)"
                }
            };
            let full_msg = format!("{clean}{recovery_note}");
            if let Ok(mut g) = err_slot.lock() {
                *g = Some(full_msg.clone());
            }
            if let Some(a) = app {
                emit_queue_save_error_state(a, Some(&full_msg));
                if let Ok(q) = queue.lock() {
                    let mut snap = q.snapshot();
                    snap.notification_banner = Some(NotificationBanner {
                        kind: "warning".to_string(),
                        code: "queue_save_failed".to_string(),
                        detail: full_msg.clone(),
                        summary: Some(snap.summary.clone()),
                    });
                    let _ = a.emit_to("main", "rf-queue-updated", snap);
                }
            }
            Err(AppError::io(full_msg))
        }
    }
}

impl AppState {
    pub fn current_tools(&self) -> ToolPaths {
        self.tools
            .read()
            .map(|g| g.clone())
            .unwrap_or_else(|_| ToolPaths::discover())
    }

    pub fn emit_queue(&self, app: &AppHandle) {
        let snap_tasks = if let Ok(q) = self.queue.lock() {
            let snap = q.snapshot();
            let tasks = snap.tasks.clone();
            let _ = app.emit_to("main", "rf-queue-updated", snap);
            Some(tasks)
        } else {
            None
        };
        if let Some(tasks) = snap_tasks {
            sync_taskbar_and_tray(
                app,
                &self.store,
                &tasks,
                &self.last_tray_refresh_ms,
                &self.last_taskbar_state,
                false,
            );
        }
    }

    pub fn emit_history(&self, app: &AppHandle) {
        if let Ok(entries) = self.store.load_history() {
            let _ = app.emit_to("main", "rf-history-updated", entries);
        }
    }

    pub fn emit_subscriptions(&self, app: &AppHandle) {
        if let Ok(subs) = self.store.load_subscriptions() {
            let _ = app.emit_to("main", "rf-subscriptions-updated", subs);
        }
        emit_tray_popover_snapshot_if_visible(app, self);
    }

    pub fn emit_schedules(&self, app: &AppHandle) {
        if let Ok(list) = self.store.load_schedules() {
            let _ = app.emit_to("main", "rf-schedules-updated", list);
        }
        if let Ok(missed) = self.scheduler.list_missed_schedules(&self.store) {
            let _ = app.emit_to("main", "rf-missed-schedules-updated", missed);
        }
    }

    pub fn emit_tray_status(&self, app: &AppHandle) {
        let status = self.build_tray_status(app);
        let _ = app.emit_to("main", "rf-tray-state-changed", status);
    }

    pub fn build_tray_status(&self, app: &AppHandle) -> TrayLifecycleStatus {
        let has_active = self
            .queue
            .lock()
            .map(|q| {
                let sum = q.summary();
                sum.active > 0 || sum.queued > 0
            })
            .unwrap_or(false);
        let has_subs = monitor::has_enabled_subscriptions(&self.store);
        let has_schedules = self.scheduler.has_enabled_schedules(&self.store);
        let minimize = self
            .store
            .load_settings()
            .map(|s| s.minimize_to_tray)
            .unwrap_or(false);
        let clean_exit = self
            .store
            .load_lifecycle()
            .ok()
            .and_then(|l| l.clean_full_exit_at_ms);
        let window_visible = app
            .get_webview_window("main")
            .and_then(|w| w.is_visible().ok())
            .unwrap_or(!self.in_tray.load(Ordering::Acquire));
        TrayLifecycleStatus {
            in_tray: self.in_tray.load(Ordering::Acquire),
            window_visible,
            has_active_downloads: has_active,
            has_enabled_subscriptions: has_subs,
            has_enabled_schedules: has_schedules,
            minimize_to_tray: minimize,
            clean_full_exit_at_ms: clean_exit,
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
        let res = self.store.save_queue(next_id, &snapshot);
        handle_queue_save_outcome(
            None,
            &self.store,
            &self.queue,
            &self.queue_save_error,
            next_id,
            &snapshot,
            res,
        )
    }

    pub fn persist_queue_with_notify(&self, app: &AppHandle) -> Result<(), AppError> {
        let (next_id, snapshot) = {
            let q = self
                .queue
                .lock()
                .map_err(|_| AppError::internal("queue lock poisoned"))?;
            (q.next_task_id(), q.tasks().to_vec())
        };
        let res = self.store.save_queue(next_id, &snapshot);
        handle_queue_save_outcome(
            Some(app),
            &self.store,
            &self.queue,
            &self.queue_save_error,
            next_id,
            &snapshot,
            res,
        )
    }

    pub fn terminate_all_jobs(&self) {
        let list: Vec<Arc<TaskControl>> = self
            .controls
            .lock()
            .ok()
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default();
        for ctrl in &list {
            ctrl.pause_requested.store(true, Ordering::Release);
            let _ = ctrl.terminate_job();
        }
        for ctrl in &list {
            wait_for_zero_pids(ctrl, Duration::from_secs(3));
        }
    }

    pub fn active_duplicate_keys(&self) -> HashSet<String> {
        self.queue
            .lock()
            .map(|q| {
                q.tasks()
                    .iter()
                    .filter(|t| {
                        !t.is_parent
                            && (t.status.is_queued_or_active() || t.status == TaskStatus::Paused)
                    })
                    .filter_map(|t| t.duplicate_key.clone())
                    .collect()
            })
            .unwrap_or_default()
    }
}

#[derive(Clone)]
struct SchedulerCtx {
    app: AppHandle,
    store: Arc<AppStore>,
    tools: Arc<RwLock<ToolPaths>>,
    queue: Arc<Mutex<QueueIndex>>,
    controls: Arc<Mutex<HashMap<u64, Arc<TaskControl>>>>,
    reservation_lock: Arc<Mutex<()>>,
    power_executor: Arc<dyn PowerActionExecutor>,
    shutdown_flag: Arc<AtomicBool>,
    power_countdown: Arc<Mutex<Option<PowerCountdownState>>>,
    power_countdown_seq: Arc<AtomicU64>,
    queue_save_error: Arc<Mutex<Option<String>>>,
    queue_saver: Arc<QueueSaveWorker>,
    notification_grouper: Arc<Mutex<notifications::NotificationGrouper>>,
    last_tray_refresh_ms: Arc<AtomicU64>,
    last_taskbar_state: Arc<Mutex<Option<taskbar::TaskbarState>>>,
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
            shutdown_flag: Arc::clone(&state.shutdown_flag),
            power_countdown: Arc::clone(&state.power_countdown),
            power_countdown_seq: Arc::clone(&state.power_countdown_seq),
            queue_save_error: Arc::clone(&state.queue_save_error),
            queue_saver: Arc::clone(&state.queue_saver),
            notification_grouper: Arc::clone(&state.notification_grouper),
            last_tray_refresh_ms: Arc::clone(&state.last_tray_refresh_ms),
            last_taskbar_state: Arc::clone(&state.last_taskbar_state),
        }
    }

    fn current_tools(&self) -> ToolPaths {
        self.tools
            .read()
            .map(|g| g.clone())
            .unwrap_or_else(|_| ToolPaths::discover())
    }

    fn emit_queue(&self) {
        let snap_tasks = if let Ok(q) = self.queue.lock() {
            let snap = q.snapshot();
            let tasks = snap.tasks.clone();
            let _ = self.app.emit_to("main", "rf-queue-updated", snap);
            Some(tasks)
        } else {
            None
        };
        if let Some(tasks) = snap_tasks {
            sync_taskbar_and_tray(
                &self.app,
                &self.store,
                &tasks,
                &self.last_tray_refresh_ms,
                &self.last_taskbar_state,
                false,
            );
        }
    }

    fn persist_queue(&self) {
        let pair = self
            .queue
            .lock()
            .ok()
            .map(|q| (q.next_task_id(), q.tasks().to_vec()));
        let Some((next_id, snapshot)) = pair else {
            let _ = self
                .store
                .append_error_log("queue_save", "queue lock poisoned during persist_queue");
            return;
        };
        let res = self.store.save_queue(next_id, &snapshot);
        let _ = handle_queue_save_outcome(
            Some(&self.app),
            &self.store,
            &self.queue,
            &self.queue_save_error,
            next_id,
            &snapshot,
            res,
        );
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
            self.queue_saver.schedule();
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
        // Activate any deferred yt-dlp engine update once all active downloads drain to 0.
        if remaining_controls == 0
            && summary.active == 0
            && summary.queued == 0
            && engine_updater::has_pending_engine_update(&self.store)
        {
            let store_u = Arc::clone(&self.store);
            let tools_u = Arc::clone(&self.tools);
            let app_u = self.app.clone();
            thread::spawn(move || {
                if let Ok(updated) = engine_updater::activate_pending_update(&store_u, &tools_u) {
                    let _ = app_u.emit_to("main", "rf-engine-update-changed", updated);
                }
            });
        }

        if remaining_controls == 0
            && summary.total_leaf > 0
            && summary.active == 0
            && summary.queued == 0
            && summary.paused == 0
        {
            let has_failures = summary.failed > 0 || summary.cancelled > 0;
            let mut immediate_power_res = None;
            let mut trigger_countdown = false;
            if settings.post_queue_action != PostQueueAction::None {
                if has_failures && !settings.allow_power_action_on_failure {
                    // Honor RF02 failure-abort safety guard immediately (no countdown).
                    immediate_power_res = evaluate_power_action(
                        settings.post_queue_action,
                        &summary,
                        false,
                        self.power_executor.as_ref(),
                    );
                } else {
                    trigger_countdown = true;
                }
            }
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
                if immediate_power_res.is_some() {
                    q.set_power_status(immediate_power_res);
                }
            }
            self.emit_queue();
            if trigger_countdown {
                self.start_power_countdown(settings.post_queue_action, summary);
            }
        }
    }

    fn start_power_countdown(&self, action: PostQueueAction, summary: crate::models::QueueSummary) {
        let total_secs = std::env::var("REELFINCH_POWER_COUNTDOWN_SECS")
            .ok()
            .and_then(|v| v.trim().parse::<u32>().ok())
            .map(|v| v.clamp(3, 60))
            .unwrap_or(15);
        let seq = self.power_countdown_seq.fetch_add(1, Ordering::AcqRel) + 1;
        let initial = PowerCountdownState {
            active: true,
            action,
            seconds_remaining: total_secs,
            total_seconds: total_secs,
            summary: summary.clone(),
        };
        if let Ok(mut guard) = self.power_countdown.lock() {
            *guard = Some(initial.clone());
        }
        let _ = self.app.emit_to("main", "rf-power-countdown", initial);

        let ctx = self.clone();
        thread::spawn(move || {
            for rem in (1..=total_secs).rev() {
                if ctx.power_countdown_seq.load(Ordering::Acquire) != seq
                    || ctx.shutdown_flag.load(Ordering::Acquire)
                {
                    return;
                }
                let tick = PowerCountdownState {
                    active: true,
                    action,
                    seconds_remaining: rem,
                    total_seconds: total_secs,
                    summary: summary.clone(),
                };
                if let Ok(mut guard) = ctx.power_countdown.lock() {
                    *guard = Some(tick.clone());
                }
                let _ = ctx.app.emit_to("main", "rf-power-countdown", tick);
                thread::sleep(Duration::from_secs(1));
            }
            if ctx.power_countdown_seq.load(Ordering::Acquire) != seq
                || ctx.shutdown_flag.load(Ordering::Acquire)
            {
                return;
            }
            let _ = ctx.finalize_power_countdown_execution(action, &summary);
        });
    }

    fn finalize_power_countdown_execution(
        &self,
        action: PostQueueAction,
        summary: &crate::models::QueueSummary,
    ) -> Option<PowerActionStatus> {
        let cleared = PowerCountdownState {
            active: false,
            action,
            seconds_remaining: 0,
            total_seconds: 15,
            summary: summary.clone(),
        };
        if let Ok(mut guard) = self.power_countdown.lock() {
            *guard = None;
        }
        let _ = self.app.emit_to("main", "rf-power-countdown", cleared);

        let settings = self.store.load_persisted_settings().ok();
        let allow_fail = settings
            .as_ref()
            .map(|s| s.allow_power_action_on_failure)
            .unwrap_or(false);
        let power_res = evaluate_power_action(
            action,
            summary,
            allow_fail,
            self.power_executor.as_ref(),
        );
        let should_exit = power_res
            .as_ref()
            .map(|p| p.executed && p.detail == "exit")
            .unwrap_or(false);
        if let Ok(mut q) = self.queue.lock() {
            q.set_power_status(power_res.clone());
        }
        self.emit_queue();
        if should_exit {
            perform_clean_shutdown(&self.app, true);
        }
        power_res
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

            let tools_snap = self.current_tools();
            let Some(ytdlp_exe) = tools_snap.yt_dlp.clone() else {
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
                tools: &tools_snap,
                rate_limit_bps,
                archive_path: archive_opt,
                proxy_url: proxy_plain.as_deref(),
                socket_timeout: settings.socket_timeout,
                retries: settings.retries_count,
                download_options: &task.options,
                filename_template: Some(settings.filename_template.as_str()),
            };
            let args = build_ytdlp_args(&run_opts);

            // Video and audio streams each count 0 to 100, so keep the bar from jumping back.
            let mut peak_percent = 0.0_f64;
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
                            peak_percent = peak_percent.max(percent);
                            q.update_task(task_id, |t| {
                                t.status = TaskStatus::Downloading;
                                t.downloaded_bytes = downloaded_bytes;
                                t.total_bytes = total_bytes;
                                t.percent = peak_percent;
                                t.speed_bps = speed_bps;
                                t.eta_secs = eta_secs;
                                if let Some(title) =
                                    filename.as_deref().and_then(title_from_progress_filename)
                                {
                                    t.title = title;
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
                    let _ = cleanup_failed_stage_dir(
                        &dest_path,
                        &task.attempt_id,
                        settings.auto_clean_temp,
                    );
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
                tools_snap.ffprobe.as_deref(),
            ) {
                Ok(v) => v,
                Err(ver_err) => {
                    let _ = cleanup_failed_stage_dir(
                        &dest_path,
                        &task.attempt_id,
                        settings.auto_clean_temp,
                    );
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
                    let _ = cleanup_failed_stage_dir(
                        &dest_path,
                        &task.attempt_id,
                        settings.auto_clean_temp,
                    );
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
                        let _ = cleanup_failed_stage_dir(
                            &dest_path,
                            &task.attempt_id,
                            settings.auto_clean_temp,
                        );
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
                                let _ = cleanup_failed_stage_dir(
                                    &dest_path,
                                    &task.attempt_id,
                                    settings.auto_clean_temp,
                                );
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
                let _ = self.app.emit_to("main", "rf-history-updated", updated_hist);
                if let Ok(updated_settings) = self.store.increment_completed_downloads_count() {
                    let about = community::build_about_info(
                        &updated_settings,
                        community::active_repo_url(),
                        community::effective_prompt_threshold(),
                    );
                    let _ = self.app.emit_to("main", "rf-about-updated", about);
                }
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
                t.filepath = Some(final_path_str.clone());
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
                detail: display_title.clone(),
                summary: Some(sum),
            }));
            q.remove_pending_conflict(task.task_id);
        }
        if let Ok(mut g) = self.notification_grouper.lock() {
            g.push_completed(display_title, final_path_str, task.dest_dir.clone(), now_ms());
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
fn get_settings(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> Result<AppSettings, AppError> {
    require_non_tray_window(&window)?;
    state.store.load_settings()
}

#[tauri::command]
fn update_settings(
    window: tauri::WebviewWindow,
    patch: SettingsPatch,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppSettings, AppError> {
    require_main_window(&window)?;
    if let Some(ref d) = patch.default_dir {
        let _ = validate_dest_dir(d)?;
    }
    let updated = state.store.update_settings(patch)?;
    if let Ok(br) = state.bridge.lock() {
        if let Some(ref srv) = *br {
            srv.invalidate_probe_cache();
        }
    }
    let (dark, pure_variant) = resolve_titlebar_theme(&updated);
    apply_main_window_theme(&app, dark, pure_variant);
    emit_tray_popover_snapshot_if_visible(&app, &state);
    Ok(updated)
}

#[tauri::command]
fn get_theme_state(state: State<'_, AppState>) -> Result<ThemeState, AppError> {
    let settings = state.store.load_settings()?;
    Ok(theme::resolve_theme_state(&settings.theme_mode))
}

#[tauri::command]
fn sync_window_theme(dark: bool, variant: Option<String>, app: AppHandle) -> bool {
    apply_main_window_theme(&app, dark, variant.as_deref() == Some("pure"))
}

#[tauri::command]
fn reveal_main_window(app: AppHandle, state: State<'_, AppState>) {
    if state.in_tray.load(Ordering::Acquire) {
        return;
    }
    if let Some(win) = app.get_webview_window("main") {
        let already_visible = win.is_visible().unwrap_or(false);
        if !already_visible {
            let _ = win.show();
            let _ = win.set_focus();
        }
    }
}

/// Exact native WebView2 background color matching `src/index.css` `--canvas` for each theme variant.
fn window_bg_for_theme(dark: bool, pure_variant: bool) -> (tauri::window::Color, &'static str) {
    match (dark, pure_variant) {
        (true, false) => (tauri::window::Color(0x15, 0x15, 0x15, 0xFF), "#151515"),
        (true, true) => (tauri::window::Color(0x00, 0x00, 0x00, 0xFF), "#000000"),
        (false, false) => (tauri::window::Color(0xFF, 0xF6, 0xEB, 0xFF), "#FFF6EB"),
        (false, true) => (tauri::window::Color(0xFF, 0xFF, 0xFF, 0xFF), "#FFFFFF"),
    }
}

/// Resolve saved settings to the `(dark, pure_variant)` pair used by the native titlebar.
fn resolve_titlebar_theme(settings: &AppSettings) -> (bool, bool) {
    let dark = theme::resolve_theme_state(&settings.theme_mode).resolved_dark;
    let pure_variant = if dark {
        settings.dark_true_black
    } else {
        settings.light_pure_white
    };
    (dark, pure_variant)
}

#[cfg(windows)]
fn apply_main_window_theme(app: &AppHandle, dark: bool, pure_variant: bool) -> bool {
    if let Some(win) = app.get_webview_window("main") {
        let (bg, _) = window_bg_for_theme(dark, pure_variant);
        let _ = win.set_background_color(Some(bg));
        if let Ok(hwnd) = win.hwnd() {
            return theme::apply_window_titlebar_theme(hwnd.0 as isize, dark, pure_variant);
        }
    }
    false
}

#[cfg(not(windows))]
fn apply_main_window_theme(_app: &AppHandle, _dark: bool, _pure_variant: bool) -> bool {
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
    let tools = state.current_tools();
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
    let tools = state.current_tools();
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
    let tools = state.current_tools();
    tauri::async_runtime::spawn_blocking(move || probe::expand_playlist_entries(&url, &tools))
        .await
        .map_err(|e| AppError::internal(format!("playlist expand failed: {e}")))?
}

#[tauri::command]
async fn expand_playlist_urls(
    url: String,
    state: State<'_, AppState>,
) -> Result<Vec<String>, AppError> {
    let tools = state.current_tools();
    tauri::async_runtime::spawn_blocking(move || probe::expand_playlist_urls(&url, &tools))
        .await
        .map_err(|e| AppError::internal(format!("playlist expand failed: {e}")))?
}

#[tauri::command]
async fn pick_batch_file() -> Result<Option<String>, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let picked = rfd::FileDialog::new()
            .add_filter("Text Link Files", &["txt"])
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
fn set_language(
    language: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppSettings, AppError> {
    let lang = match language.trim().to_lowercase().as_str() {
        "ar" => Language::Ar,
        "en" => Language::En,
        other => {
            return Err(AppError::invalid_input(format!(
                "Unsupported language '{other}'. Use 'ar' or 'en'."
            )));
        }
    };
    let updated = state.store.update_settings(SettingsPatch {
        language: Some(lang),
        ..Default::default()
    })?;
    tray::refresh_tray_language(&app, lang);
    emit_tray_popover_snapshot_if_visible(&app, &state);
    Ok(updated)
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
    let tools = state.current_tools();
    let data_dir = state.store.data_dir().to_path_buf();
    tauri::async_runtime::spawn_blocking(move || tools.probe_status(&data_dir))
        .await
        .map_err(|e| AppError::internal(format!("engine status probe failed: {e}")))
}

// ---------- Queue Commands ----------

#[tauri::command]
fn get_queue_snapshot(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> Result<QueueSnapshot, AppError> {
    require_main_window(&window)?;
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
        ctx.queue_saver.schedule();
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

    state.queue_saver.schedule();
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
    window: tauri::WebviewWindow,
    search: Option<String>,
    filter: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<LibraryItem>, AppError> {
    require_main_window(&window)?;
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
fn get_history(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> Result<Vec<HistoryEntry>, AppError> {
    require_main_window(&window)?;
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
fn get_error_log_tail(
    window: tauri::WebviewWindow,
    max_lines: Option<usize>,
    state: State<'_, AppState>,
) -> Result<String, AppError> {
    require_main_window(&window)?;
    state.store.read_error_log_tail(max_lines.unwrap_or(100))
}

#[tauri::command]
fn export_backup_zip(
    window: tauri::WebviewWindow,
    out_path: String,
    state: State<'_, AppState>,
) -> Result<BackupExportResult, AppError> {
    require_main_window(&window)?;
    crate::backup::export_backup_zip(&state.store, Path::new(out_path.trim()))
}

#[tauri::command]
fn import_backup_zip(
    window: tauri::WebviewWindow,
    in_path: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<BackupImportResult, AppError> {
    require_main_window(&window)?;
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

// ---------- RF05 Shared Enqueue Helper & Automation/Tray/Bridge/Windows/Updater Commands ----------

#[allow(clippy::too_many_arguments)]
fn enqueue_task_internal(
    app: &AppHandle,
    state: &AppState,
    url: &str,
    format: DownloadFormat,
    dest_dir: &str,
    conflict_policy: Option<ConflictPolicy>,
    use_archive: Option<bool>,
    quality_override: Option<String>,
    options: DownloadOptions,
    title_override: Option<String>,
    allow_duplicate: bool,
) -> Result<TaskRecord, AppError> {
    let norm_req = intake::IntakeRequest {
        url: url.to_string(),
        scope: None,
        format: Some(match format {
            DownloadFormat::Mp4 => "mp4".to_string(),
            DownloadFormat::Mp3 => "mp3".to_string(),
        }),
        quality_override: quality_override.clone(),
        audio_format_id: options.audio_format_id.clone(),
        trim_start_secs: options.trim_start_secs,
        trim_end_secs: options.trim_end_secs,
        chapter_index: options.chapter_index,
        subs_mode: Some(options.subs_mode),
        subs_langs: Some(options.subs_langs.clone()),
        dest_dir: Some(dest_dir.to_string()),
        title: title_override.clone(),
        source: intake::IntakeSource::Desktop,
        force_duplicate: allow_duplicate,
        open_preview_only: false,
    };
    let normalized = intake::validate_and_normalize_intake(&norm_req)?;
    let valid_url = normalized.canonical_url;
    let valid_dest = validate_dest_dir(dest_dir)?;
    let settings = state.store.load_settings()?;
    let cp = conflict_policy.unwrap_or(settings.conflict_policy);
    let arc_flag = use_archive.unwrap_or(settings.use_download_archive);
    let qual_opt = quality_override
        .map(|q| q.trim().to_string())
        .filter(|q| !q.is_empty() && q != "mp3" && q != "best");
    if let (Some(st), Some(et)) = (options.trim_start_secs, options.trim_end_secs) {
        media_ops::validate_trim_range(st, et, None, false)?;
    }
    let dup_key = normalized.duplicate_key;
    if !allow_duplicate {
        let dup = find_duplicate_match(state, &dup_key);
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
    let display_title = title_override
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .or_else(|| options.output_prefix.clone().filter(|s| !s.trim().is_empty()))
        .unwrap_or_else(|| derive_display_title(&valid_url));

    let rec = {
        let mut q = state
            .queue
            .lock()
            .map_err(|_| AppError::internal("queue lock poisoned"))?;
        let task_id = q.allocate_task_id();
        let task = TaskRecord {
            task_id,
            attempt_id,
            title: display_title,
            url: valid_url,
            format,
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
            options,
            duplicate_key: Some(dup_key),
            updated_at_ms: now_ms(),
        };
        q.insert_existing(task.clone());
        q.set_banner(None);
        q.set_power_status(None);
        task
    };

    state.persist_queue()?;
    state.emit_queue(app);
    SchedulerCtx::from_state(app, state).pump();
    Ok(rec)
}

fn check_single_subscription_internal(
    app: &AppHandle,
    state: &AppState,
    id: &str,
) -> Result<ChannelCheckResult, AppError> {
    let fetcher = monitor::DefaultChannelFeedFetcher {
        tools: state.current_tools(),
    };
    let active_keys = state.active_duplicate_keys();
    let archive_set: HashSet<String> = state
        .store
        .load_archive_entries()
        .unwrap_or_default()
        .into_iter()
        .collect();
    let res = monitor::poll_subscription(
        &state.store,
        &fetcher,
        id,
        &active_keys,
        &archive_set,
        |sub, entry| {
            let rec = enqueue_task_internal(
                app,
                state,
                &entry.url,
                sub.format,
                &sub.dest_dir,
                None,
                None,
                Some(sub.quality.clone()),
                DownloadOptions::default(),
                Some(entry.title.clone()),
                false,
            )?;
            Ok(rec.task_id)
        },
    )?;
    state.emit_subscriptions(app);
    Ok(res)
}

fn evaluate_schedules_internal(
    app: &AppHandle,
    state: &AppState,
    is_wake: bool,
) -> Result<scheduler::ScheduleEvalReport, AppError> {
    let report = state
        .scheduler
        .evaluate_due(&state.store, is_wake, |sch| {
            let rec = enqueue_task_internal(
                app,
                state,
                &sch.url,
                sch.format,
                &sch.dest_dir,
                None,
                None,
                Some(sch.quality.clone()),
                DownloadOptions::default(),
                Some(sch.title.clone()),
                false,
            )?;
            Ok(rec.task_id)
        })?;
    if !report.enqueued_task_ids.is_empty()
        || !report.waiting_network_ids.is_empty()
        || report.skipped_already_executed > 0
    {
        state.emit_schedules(app);
    }
    Ok(report)
}

#[tauri::command]
fn list_subscriptions(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> Result<Vec<ChannelSubscription>, AppError> {
    require_main_window(&window)?;
    state.store.load_subscriptions()
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn add_subscription(
    url: String,
    title: Option<String>,
    interval_mins: Option<u32>,
    quality: Option<String>,
    format: Option<String>,
    dest_dir: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ChannelSubscription, AppError> {
    let store = Arc::clone(&state.store);
    let tools = state.current_tools();
    let settings = state.store.load_settings()?;
    let dl_fmt = parse_format(format.as_deref().unwrap_or("mp4"))?;
    let eff_dir = dest_dir
        .filter(|d| !d.trim().is_empty())
        .unwrap_or(settings.default_dir);
    let eff_quality = quality
        .filter(|q| !q.trim().is_empty())
        .unwrap_or(settings.default_quality);
    let eff_interval = interval_mins.unwrap_or(60);

    let sub = tauri::async_runtime::spawn_blocking(move || {
        let fetcher = monitor::DefaultChannelFeedFetcher { tools };
        monitor::subscribe_channel(
            &store,
            &fetcher,
            &url,
            title,
            eff_interval,
            &eff_quality,
            dl_fmt,
            &eff_dir,
        )
    })
    .await
    .map_err(|e| AppError::internal(format!("add_subscription task failed: {e}")))??;

    state.emit_subscriptions(&app);
    state.emit_tray_status(&app);
    Ok(sub)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn update_subscription(
    id: String,
    title: Option<String>,
    interval_mins: Option<u32>,
    quality: Option<String>,
    format: Option<String>,
    dest_dir: Option<String>,
    enabled: Option<bool>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ChannelSubscription, AppError> {
    let dl_fmt = match format {
        Some(ref f) => Some(parse_format(f)?),
        None => None,
    };
    let updated = monitor::update_subscription(
        &state.store,
        &id,
        title,
        interval_mins,
        quality,
        dl_fmt,
        dest_dir,
        enabled,
    )?;
    state.emit_subscriptions(&app);
    state.emit_tray_status(&app);
    Ok(updated)
}

#[tauri::command]
fn toggle_subscription(
    id: String,
    enabled: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ChannelSubscription, AppError> {
    let updated =
        monitor::update_subscription(&state.store, &id, None, None, None, None, None, Some(enabled))?;
    state.emit_subscriptions(&app);
    state.emit_tray_status(&app);
    Ok(updated)
}

#[tauri::command]
fn remove_subscription(
    id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, AppError> {
    let removed = monitor::remove_subscription(&state.store, &id)?;
    state.emit_subscriptions(&app);
    state.emit_tray_status(&app);
    Ok(removed)
}

#[tauri::command]
async fn check_subscription_now(
    id: String,
    app: AppHandle,
) -> Result<ChannelCheckResult, AppError> {
    let app_c = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = app_c.state::<AppState>();
        check_single_subscription_internal(&app_c, &st, &id)
    })
    .await
    .map_err(|e| AppError::internal(format!("check_subscription_now failed: {e}")))?
}

fn check_all_subscriptions_internal(
    app: &AppHandle,
    st: &AppState,
) -> Result<(Vec<ChannelCheckResult>, Vec<String>), AppError> {
    if st
        .channels_check_in_flight
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Err(AppError::new(
            "channels_check_busy",
            "Channel check is already running.",
        ));
    }
    emit_tray_popover_snapshot_if_visible(app, st);
    let outcome = (|| {
        let ids: Vec<String> = st
            .store
            .load_subscriptions()?
            .into_iter()
            .filter(|s| s.enabled)
            .map(|s| s.id)
            .collect();
        let mut results = Vec::with_capacity(ids.len());
        let mut failures = Vec::new();
        for id in ids {
            match check_single_subscription_internal(app, st, &id) {
                Ok(r) => results.push(r),
                Err(e) => failures.push(e.message),
            }
        }
        Ok::<(Vec<ChannelCheckResult>, Vec<String>), AppError>((results, failures))
    })();
    st.channels_check_in_flight.store(false, Ordering::Release);
    emit_tray_popover_snapshot_if_visible(app, st);
    outcome
}

#[tauri::command]
async fn check_all_subscriptions_now(app: AppHandle) -> Result<Vec<ChannelCheckResult>, AppError> {
    let app_c = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = app_c.state::<AppState>();
        let (results, failures) = check_all_subscriptions_internal(&app_c, &st)?;
        if !failures.is_empty() && results.is_empty() {
            return Err(AppError::new(
                "network",
                format!(
                    "Channel check failed for {} channel(s): {}",
                    failures.len(),
                    failures[0]
                ),
            ));
        }
        if !failures.is_empty() {
            surface_tray_action_error(
                &app_c,
                &st,
                "channels_partial",
                &format!("تعذر فحص {} قناة. حاول مرة أخرى لاحقا.", failures.len()),
                &format!("Could not check {} channel(s). Try again later.", failures.len()),
            );
        }
        Ok::<Vec<ChannelCheckResult>, AppError>(results)
    })
    .await
    .map_err(|e| AppError::internal(format!("check_all_subscriptions_now failed: {e}")))?
}

#[tauri::command]
fn list_schedules(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> Result<Vec<ScheduledDownload>, AppError> {
    require_main_window(&window)?;
    state.store.load_schedules()
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn add_schedule(
    url: String,
    title: Option<String>,
    run_at_iso: String,
    recurrence: Option<ScheduleRecurrence>,
    format: Option<String>,
    quality: Option<String>,
    dest_dir: Option<String>,
    enabled: Option<bool>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ScheduledDownload, AppError> {
    let settings = state.store.load_settings()?;
    let dl_fmt = parse_format(format.as_deref().unwrap_or("mp4"))?;
    let eff_dir = dest_dir
        .filter(|d| !d.trim().is_empty())
        .unwrap_or(settings.default_dir);
    let eff_quality = quality
        .filter(|q| !q.trim().is_empty())
        .unwrap_or(settings.default_quality);
    let rec = state.scheduler.add_schedule(
        &state.store,
        &url,
        title,
        &run_at_iso,
        recurrence.unwrap_or(ScheduleRecurrence::Once),
        dl_fmt,
        &eff_quality,
        &eff_dir,
        enabled.unwrap_or(true),
    )?;
    state.emit_schedules(&app);
    state.emit_tray_status(&app);
    Ok(rec)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn update_schedule(
    id: String,
    url: Option<String>,
    title: Option<String>,
    run_at_iso: Option<String>,
    recurrence: Option<ScheduleRecurrence>,
    format: Option<String>,
    quality: Option<String>,
    dest_dir: Option<String>,
    enabled: Option<bool>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ScheduledDownload, AppError> {
    let dl_fmt = match format {
        Some(ref f) => Some(parse_format(f)?),
        None => None,
    };
    let rec = state.scheduler.update_schedule(
        &state.store,
        &id,
        url,
        title,
        run_at_iso,
        recurrence,
        dl_fmt,
        quality,
        dest_dir,
        enabled,
    )?;
    state.emit_schedules(&app);
    state.emit_tray_status(&app);
    Ok(rec)
}

#[tauri::command]
fn toggle_schedule(
    id: String,
    enabled: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ScheduledDownload, AppError> {
    let rec = state.scheduler.update_schedule(
        &state.store,
        &id,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        Some(enabled),
    )?;
    state.emit_schedules(&app);
    state.emit_tray_status(&app);
    Ok(rec)
}

#[tauri::command]
fn delete_schedule(
    id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, AppError> {
    let removed = state.scheduler.cancel_or_delete_schedule(&state.store, &id)?;
    state.emit_schedules(&app);
    state.emit_tray_status(&app);
    Ok(removed)
}

#[tauri::command]
fn list_missed_schedules(state: State<'_, AppState>) -> Result<Vec<MissedScheduleItem>, AppError> {
    state.scheduler.list_missed_schedules(&state.store)
}

#[tauri::command]
fn resolve_missed_schedules(
    action: String,
    ids: Vec<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<MissedScheduleItem>, AppError> {
    let (_enqueued, remaining) = state.scheduler.resolve_missed_schedules(
        &state.store,
        &action,
        &ids,
        |item| {
            let rec = enqueue_task_internal(
                &app,
                &state,
                &item.url,
                item.format,
                &item.dest_dir,
                None,
                None,
                Some(item.quality.clone()),
                DownloadOptions::default(),
                Some(item.title.clone()),
                false,
            )?;
            Ok(rec.task_id)
        },
    )?;
    state.emit_schedules(&app);
    Ok(remaining)
}

/// Deterministic wake-catchup simulation hook strictly gated behind REELFINCH_ENABLE_TEST_HOOKS=1.
#[tauri::command]
fn simulate_wake_event(
    advance_secs: Option<i64>,
    set_wall_iso: Option<String>,
    network_online: Option<bool>,
    duplicate_signals: Option<usize>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<serde_json::Value, AppError> {
    let hooks_enabled = std::env::var("REELFINCH_ENABLE_TEST_HOOKS")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    if !hooks_enabled {
        return Err(AppError::security(
            "Test wake hook is disabled unless REELFINCH_ENABLE_TEST_HOOKS=1.",
        ));
    }
    if let Some(online) = network_online {
        state.scheduler.network.set_test_offline(!online);
    }
    if let Some(ref iso) = set_wall_iso {
        let (_, target_ms) = scheduler::parse_run_at_iso(iso)?;
        state.scheduler.clock.set_wall_ms(target_ms);
    } else if let Some(delta_s) = advance_secs {
        state.scheduler.clock.advance_ms(delta_s.saturating_mul(1000));
    }

    let rounds = duplicate_signals.unwrap_or(1).clamp(1, 5);
    let mut total_enqueued: Vec<u64> = Vec::new();
    let mut waiting_ids: Vec<String> = Vec::new();
    let mut skipped_dup = 0usize;

    for _ in 0..rounds {
        state.scheduler.notify_wake_signal();
        let rep = evaluate_schedules_internal(&app, &state, true)?;
        total_enqueued.extend(rep.enqueued_task_ids);
        waiting_ids = rep.waiting_network_ids;
        skipped_dup += rep.skipped_already_executed;
    }

    Ok(serde_json::json!({
        "wall_ms": state.scheduler.clock.current_wall_ms(),
        "wall_iso": scheduler::format_utc_iso(state.scheduler.clock.current_wall_ms()),
        "network_online": state.scheduler.network.is_online(),
        "enqueued_task_ids": total_enqueued,
        "waiting_network_ids": waiting_ids,
        "skipped_already_executed": skipped_dup,
    }))
}

#[tauri::command]
fn get_tray_status(app: AppHandle, state: State<'_, AppState>) -> TrayLifecycleStatus {
    state.build_tray_status(&app)
}

#[tauri::command]
fn hide_to_tray(app: AppHandle, state: State<'_, AppState>) -> Result<(), AppError> {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.hide();
    }
    state.in_tray.store(true, Ordering::Release);
    state.emit_tray_status(&app);
    Ok(())
}

#[tauri::command]
fn show_from_tray(app: AppHandle, state: State<'_, AppState>) -> Result<(), AppError> {
    tray::restore_main_window(&app);
    state.in_tray.store(false, Ordering::Release);
    state.emit_tray_status(&app);
    Ok(())
}

#[tauri::command]
fn full_exit_app(app: AppHandle) -> Result<(), AppError> {
    let app_c = app.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(40));
        perform_clean_shutdown(&app_c, true);
    });
    Ok(())
}

#[tauri::command]
fn get_bridge_status(state: State<'_, AppState>) -> BridgeStatus {
    if let Ok(guard) = state.bridge.lock() {
        if let Some(ref srv) = *guard {
            return srv.status();
        }
    }
    BridgeStatus {
        running: false,
        host: "127.0.0.1".to_string(),
        port: 0,
        token_preview: String::new(),
        requests_accepted: 0,
        requests_rejected: 0,
    }
}

#[tauri::command]
fn get_bridge_token(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> Result<String, AppError> {
    require_main_window(&window)?;
    let guard = state
        .bridge
        .lock()
        .map_err(|_| AppError::internal("bridge lock poisoned"))?;
    match *guard {
        Some(ref srv) => Ok(srv.token().to_string()),
        None => Err(AppError::not_found("Local HTTP bridge is not running.")),
    }
}

#[tauri::command]
fn get_windows_integration_status(
    state: State<'_, AppState>,
) -> Result<WindowsIntegrationStatus, AppError> {
    let st = state.store.load_settings()?;
    Ok(win_integration::get_windows_integration_status(
        st.start_with_windows,
    ))
}

#[tauri::command]
fn set_start_with_windows(
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<WindowsIntegrationStatus, AppError> {
    let exe_path = std::env::current_exe()
        .map_err(|e| AppError::io(format!("Cannot resolve executable path: {e}")))?;
    win_integration::apply_startup_setting(enabled, &exe_path)?;
    let _ = state.store.update_settings(SettingsPatch {
        start_with_windows: Some(enabled),
        ..Default::default()
    })?;
    Ok(win_integration::get_windows_integration_status(enabled))
}

#[tauri::command]
fn set_extension_enabled(
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<AppSettings, AppError> {
    let updated = state.store.update_settings(SettingsPatch {
        extension_enabled: Some(enabled),
        ..Default::default()
    })?;
    if let Ok(br) = state.bridge.lock() {
        if let Some(ref srv) = *br {
            srv.invalidate_probe_cache();
        }
    }
    Ok(updated)
}

#[derive(serde::Serialize)]
struct ExtensionConnectionStatus {
    enabled: bool,
    connected: bool,
    last_contact_ms: Option<u64>,
    browser: Option<String>,
    legacy_detected: bool,
    is_portable: bool,
    portable_connected_opt_in: bool,
    native_host: native_host::NativeHostStatus,
    bridge_running: bool,
    bridge_port: u16,
}

fn current_exe_dir() -> Result<PathBuf, AppError> {
    std::env::current_exe()
        .map_err(|e| AppError::io(format!("Cannot resolve executable path: {e}")))?
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| AppError::io("Executable has no parent folder."))
}

#[tauri::command]
fn get_extension_connection_status(
    state: State<'_, AppState>,
) -> Result<ExtensionConnectionStatus, AppError> {
    let settings = state.store.load_settings()?;
    let exe_dir = current_exe_dir()?;
    let last_ms = state.last_extension_contact_ms.load(Ordering::Acquire);
    let browser = state
        .last_extension_browser
        .lock()
        .ok()
        .and_then(|g| g.clone());
    let (bridge_running, bridge_port) = state
        .bridge
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| (true, s.port())))
        .unwrap_or((false, 0));
    Ok(ExtensionConnectionStatus {
        enabled: settings.extension_enabled,
        connected: last_ms > 0,
        last_contact_ms: if last_ms > 0 { Some(last_ms) } else { None },
        browser,
        legacy_detected: state.legacy_extension_detected.load(Ordering::Acquire),
        is_portable: portable::is_portable_mode(),
        portable_connected_opt_in: settings.portable_native_host_connected,
        native_host: native_host::get_native_host_status(&exe_dir),
        bridge_running,
        bridge_port,
    })
}

#[tauri::command]
fn connect_portable_browsers(
    state: State<'_, AppState>,
) -> Result<native_host::NativeHostStatus, AppError> {
    let exe_dir = current_exe_dir()?;
    let status = native_host::connect_portable_native_host(&exe_dir)?;
    let _ = state.store.update_settings(SettingsPatch {
        portable_native_host_connected: Some(true),
        ..Default::default()
    })?;
    Ok(status)
}

#[tauri::command]
fn disconnect_portable_browsers(
    state: State<'_, AppState>,
) -> Result<native_host::NativeHostStatus, AppError> {
    let exe_dir = current_exe_dir()?;
    let _ = native_host::unregister_native_host_if_under(&exe_dir)?;
    let _ = state.store.update_settings(SettingsPatch {
        portable_native_host_connected: Some(false),
        ..Default::default()
    })?;
    Ok(native_host::get_native_host_status(&exe_dir))
}

#[tauri::command]
fn detect_installed_browsers() -> Vec<native_host::DetectedBrowserInfo> {
    native_host::detect_installed_browsers()
}

#[derive(serde::Serialize)]
struct OpenBrowserExtResult {
    opened: bool,
    browser_opened: bool,
    explorer_opened: bool,
    explorer_launch_requested: bool,
    browser_launch_requested: bool,
    browser_focus_confirmed: bool,
    url: String,
    browser_name: String,
    folder_path: Option<String>,
    browser_error: Option<String>,
    explorer_error: Option<String>,
}

/// Build the exact `/select,"<abs_path>"` raw argument string for Windows Explorer.
/// Rejects embedded quotes or control characters so commas, spaces, and Arabic characters
/// are handled safely without shell interpolation.
pub fn build_explorer_select_raw_arg(dir: &Path) -> Result<String, AppError> {
    let clean = crate::verify::clean_display_path(dir);
    let normalized = clean.to_string_lossy().replace('/', "\\");
    let trimmed = normalized.trim_end_matches('\\');
    if trimmed.is_empty()
        || trimmed.contains('"')
        || trimmed.bytes().any(|b| b <= 0x1F || b == 0x7F)
    {
        return Err(AppError::invalid_input(
            "Extension folder path contains invalid characters.",
        ));
    }
    Ok(format!("/select,\"{trimmed}\""))
}

#[cfg(windows)]
fn launch_explorer_select(dir: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let raw = build_explorer_select_raw_arg(dir).map_err(|e| e.code)?;
    std::process::Command::new("explorer.exe")
        .raw_arg(&raw)
        .spawn()
        .map(|_| ())
        .map_err(|_| "explorer_launch_failed".to_string())
}

#[cfg(not(windows))]
fn launch_explorer_select(_dir: &Path) -> Result<(), String> {
    Err("explorer_unsupported".to_string())
}

#[cfg(windows)]
fn focus_existing_browser_window(exe_path: &str) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, EnumWindows, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
        SetForegroundWindow, ShowWindow, SW_RESTORE,
    };

    let target_norm = crate::verify::clean_display_path(Path::new(exe_path))
        .to_string_lossy()
        .replace('/', "\\")
        .to_ascii_lowercase();
    if target_norm.is_empty() {
        return false;
    }

    struct Ctx {
        target_norm: String,
        found: HWND,
    }

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam as *mut Ctx);
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return 1;
        }
        let proc_h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if proc_h.is_null() {
            return 1;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(proc_h, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(proc_h);
        if ok != 0 && len > 0 {
            let path = String::from_utf16_lossy(&buf[..len as usize])
                .replace('/', "\\")
                .to_ascii_lowercase();
            if path == ctx.target_norm {
                ctx.found = hwnd;
                return 0;
            }
        }
        1
    }

    let mut ctx = Ctx {
        target_norm,
        found: std::ptr::null_mut(),
    };
    unsafe {
        EnumWindows(Some(enum_cb), &mut ctx as *mut Ctx as LPARAM);
    }
    if ctx.found.is_null() {
        return false;
    }
    unsafe {
        if IsIconic(ctx.found) != 0 {
            ShowWindow(ctx.found, SW_RESTORE);
        }
        let _ = BringWindowToTop(ctx.found);
        SetForegroundWindow(ctx.found) != 0
    }
}

#[cfg(not(windows))]
fn focus_existing_browser_window(_exe_path: &str) -> bool {
    false
}

#[tauri::command]
fn open_browser_extensions_page(browser_id: String) -> Result<OpenBrowserExtResult, AppError> {
    let list = native_host::detect_installed_browsers();
    let target = list
        .into_iter()
        .find(|b| b.id.eq_ignore_ascii_case(browser_id.trim()))
        .ok_or_else(|| AppError::not_found("Selected browser was not found on this PC."))?;

    // 1. Resolve extension folder and request File Explorer launch first (no false selection claim).
    let (folder_path, explorer_launch_requested, explorer_error) = match locate_extension_folder() {
        Ok(dir) => {
            let path_str = dir.to_string_lossy().to_string();
            match launch_explorer_select(&dir) {
                Ok(()) => (Some(path_str), true, None),
                Err(code) => (Some(path_str), false, Some(code)),
            }
        }
        Err(_) => (None, false, Some("extension_folder_missing".to_string())),
    };

    // 2. Focus an existing matching browser window (confirmed only when SetForegroundWindow succeeds)
    // or request launching it WITHOUT any internal chrome:// URL argument.
    let (browser_focus_confirmed, browser_launch_requested, browser_error) =
        if focus_existing_browser_window(&target.exe_path) {
            (true, false, None)
        } else {
            match std::process::Command::new(&target.exe_path).spawn() {
                Ok(_) => (false, true, None),
                Err(_) => (false, false, Some("browser_launch_failed".to_string())),
            }
        };
    let browser_opened = browser_focus_confirmed || browser_launch_requested;

    Ok(OpenBrowserExtResult {
        opened: browser_opened && explorer_launch_requested,
        browser_opened,
        explorer_opened: explorer_launch_requested,
        explorer_launch_requested,
        browser_launch_requested,
        browser_focus_confirmed,
        url: target.extensions_url,
        browser_name: target.name,
        folder_path,
        browser_error,
        explorer_error,
    })
}

#[tauri::command]
fn take_pending_handoffs(state: State<'_, AppState>) -> Vec<InboundHandoffEvent> {
    state
        .pending_handoffs
        .lock()
        .map(|mut v| std::mem::take(&mut *v))
        .unwrap_or_default()
}

#[tauri::command]
fn get_power_countdown(state: State<'_, AppState>) -> Option<PowerCountdownState> {
    state.power_countdown.lock().ok().and_then(|g| g.clone())
}

#[tauri::command]
fn cancel_power_countdown(app: AppHandle, state: State<'_, AppState>) -> bool {
    state.power_countdown_seq.fetch_add(1, Ordering::AcqRel);
    let prev = state
        .power_countdown
        .lock()
        .ok()
        .and_then(|mut g| g.take());
    if let Some(p) = prev {
        let _ = app.emit_to(
            "main",
            "rf-power-countdown",
            PowerCountdownState {
                active: false,
                action: p.action,
                seconds_remaining: 0,
                total_seconds: p.total_seconds,
                summary: p.summary,
            },
        );
        if let Ok(mut q) = state.queue.lock() {
            q.set_power_status(Some(PowerActionStatus {
                action: p.action,
                executed: false,
                skipped_reason: Some("cancelled_by_user".to_string()),
                detail: "Power action countdown cancelled by user.".to_string(),
            }));
        }
        state.emit_queue(&app);
        return true;
    }
    false
}

#[tauri::command]
fn execute_power_countdown_now(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Option<PowerActionStatus> {
    state.power_countdown_seq.fetch_add(1, Ordering::AcqRel);
    let prev = state
        .power_countdown
        .lock()
        .ok()
        .and_then(|mut g| g.take())?;
    let ctx = SchedulerCtx::from_state(&app, &state);
    ctx.finalize_power_countdown_execution(prev.action, &prev.summary)
}

#[tauri::command]
async fn get_engine_update_state(state: State<'_, AppState>) -> Result<EngineUpdateState, AppError> {
    let store = Arc::clone(&state.store);
    let tools = state.current_tools();
    tauri::async_runtime::spawn_blocking(move || {
        engine_updater::get_engine_update_state(&store, &tools)
    })
    .await
    .map_err(|e| AppError::internal(format!("get_engine_update_state failed: {e}")))?
}

#[tauri::command]
async fn check_ytdlp_update(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<EngineUpdateState, AppError> {
    let store = Arc::clone(&state.store);
    let tools = state.current_tools();
    let res = tauri::async_runtime::spawn_blocking(move || {
        engine_updater::check_ytdlp_update(&store, &tools)
    })
    .await
    .map_err(|e| AppError::internal(format!("check_ytdlp_update failed: {e}")))??;
    let _ = app.emit_to("main", "rf-engine-update-changed", res.clone());
    Ok(res)
}

#[tauri::command]
async fn apply_ytdlp_update(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<EngineUpdateState, AppError> {
    let store = Arc::clone(&state.store);
    let tools_lock = Arc::clone(&state.tools);
    let active_dl = state
        .controls
        .lock()
        .map(|m| m.len())
        .unwrap_or(0)
        + state
            .queue
            .lock()
            .map(|q| q.summary().active)
            .unwrap_or(0);
    let res = tauri::async_runtime::spawn_blocking(move || {
        engine_updater::download_and_stage_or_apply(&store, &tools_lock, active_dl)
    })
    .await
    .map_err(|e| AppError::internal(format!("apply_ytdlp_update failed: {e}")))??;
    if let Ok(br) = state.bridge.lock() {
        if let Some(ref srv) = *br {
            srv.invalidate_probe_cache();
        }
    }
    let _ = app.emit_to("main", "rf-engine-update-changed", res.clone());
    Ok(res)
}

struct AppBridgeHandler {
    app: AppHandle,
}

impl BridgeHandler for AppBridgeHandler {
    fn on_ping(&self) -> BridgePingInfo {
        let st = self.app.state::<AppState>();
        let (theme_str, default_quality) = st
            .store
            .load_settings()
            .map(|s| {
                let dark = theme::resolve_theme_state(&s.theme_mode).resolved_dark;
                (
                    if dark { "dark" } else { "light" }.to_string(),
                    s.default_quality,
                )
            })
            .unwrap_or_else(|_| ("dark".to_string(), "1080".to_string()));
        let (active_count, active_tasks) = st
            .queue
            .lock()
            .map(|q| {
                let s = q.summary();
                let mut candidates: Vec<&TaskRecord> = q
                    .tasks()
                    .iter()
                    .filter(|t| !t.is_parent && t.status.is_queued_or_active())
                    .collect();
                candidates.sort_by_key(|t| {
                    let rank = match t.status {
                        TaskStatus::Downloading => 0,
                        TaskStatus::Processing | TaskStatus::Verifying => 1,
                        TaskStatus::Extracting => 2,
                        _ => 3,
                    };
                    (rank, t.task_id)
                });
                let tasks: Vec<PublicActiveTask> = candidates
                    .into_iter()
                    .take(3)
                    .map(|t| {
                        let status = match t.status {
                            TaskStatus::Downloading => "downloading",
                            TaskStatus::Processing | TaskStatus::Verifying => "merging",
                            TaskStatus::Extracting => "extracting",
                            _ => "queued",
                        };
                        PublicActiveTask {
                            id: t.task_id,
                            title: t.title.chars().take(120).collect(),
                            status: status.to_string(),
                            percent: (t.percent as f32).clamp(0.0, 100.0),
                            speed_bps: t
                                .speed_bps
                                .filter(|v| v.is_finite() && *v > 0.0)
                                .map(|v| v.round() as u64),
                            eta_secs: t
                                .eta_secs
                                .filter(|v| v.is_finite() && *v >= 0.0)
                                .map(|v| v.round() as u64),
                        }
                    })
                    .collect();
                (s.active + s.queued, tasks)
            })
            .unwrap_or((0, Vec::new()));
        BridgePingInfo {
            active_count,
            in_tray: st.in_tray.load(Ordering::Acquire),
            theme: theme_str,
            default_quality,
            active_tasks,
        }
    }

    fn on_focus(&self, tab: Option<&str>) {
        tray::restore_main_window(&self.app);
        let st = self.app.state::<AppState>();
        st.in_tray.store(false, Ordering::Release);
        st.emit_tray_status(&self.app);
        if let Some(t) = tab {
            if t == "queue" || t == "download" {
                let _ = self.app.emit_to("main", "rf://navigate-tab", t);
            }
        }
    }

    fn on_list_folders(&self) -> Vec<BridgeFolderItem> {
        let st = self.app.state::<AppState>();
        let Ok(settings) = st.store.load_settings() else {
            return Vec::new();
        };
        build_extension_folders(
            &settings.default_dir,
            settings.last_extension_dir.as_deref(),
            &settings.pinned_folders,
            &settings.recent_folders,
        )
        .into_iter()
        .map(|(pub_item, path)| BridgeFolderItem {
            id: pub_item.folder_id,
            label: pub_item.label,
            path,
            is_default: pub_item.kind == "default",
        })
        .collect()
    }

    fn on_list_public_folders(&self) -> Vec<PublicFolderItem> {
        let st = self.app.state::<AppState>();
        let Ok(settings) = st.store.load_settings() else {
            return Vec::new();
        };
        build_extension_folders(
            &settings.default_dir,
            settings.last_extension_dir.as_deref(),
            &settings.pinned_folders,
            &settings.recent_folders,
        )
        .into_iter()
        .map(|(pub_item, _)| pub_item)
        .collect()
    }

    fn on_register_folder(&self, raw_path: &str) -> Result<PublicFolderItem, AppError> {
        let st = self.app.state::<AppState>();
        let valid = validate_dest_dir(raw_path)?;
        let clean_path = valid.to_string_lossy().to_string();
        let settings = st.store.load_settings()?;
        let mut recent = settings.recent_folders;
        let norm_new = normalize_folder_key(&clean_path);
        recent.retain(|p| normalize_folder_key(p) != norm_new);
        recent.insert(0, clean_path.clone());
        recent.truncate(6);
        let updated = st.store.update_settings(SettingsPatch {
            recent_folders: Some(recent),
            last_extension_dir: Some(clean_path.clone()),
            ..Default::default()
        })?;
        let all = build_extension_folders(
            &updated.default_dir,
            updated.last_extension_dir.as_deref(),
            &updated.pinned_folders,
            &updated.recent_folders,
        );
        if let Some((item, _)) = all
            .into_iter()
            .find(|(_, p)| normalize_folder_key(p) == norm_new)
        {
            Ok(item)
        } else {
            Err(AppError::internal("Failed indexing registered folder."))
        }
    }

    fn on_extension_allowed(&self) -> bool {
        let st = self.app.state::<AppState>();
        // Fail closed: deny extension access if settings cannot be read.
        st.store
            .load_settings()
            .map(|s| s.extension_enabled)
            .unwrap_or(false)
    }

    fn on_app_lang(&self) -> &'static str {
        let st = self.app.state::<AppState>();
        match st.store.load_settings().map(|s| s.language) {
            Ok(Language::En) => "en",
            _ => "ar",
        }
    }

    fn on_extension_contact(&self, browser: Option<&str>) {
        let st = self.app.state::<AppState>();
        let prev = st.last_extension_contact_ms.swap(now_ms(), Ordering::AcqRel);
        let clean_browser = browser.map(str::trim).filter(|s| !s.is_empty());
        let mut browser_changed = false;
        if let Some(b) = clean_browser {
            if let Ok(mut g) = st.last_extension_browser.lock() {
                if g.as_deref() != Some(b) {
                    *g = Some(b.to_string());
                    browser_changed = true;
                }
            }
        }
        if prev == 0 || browser_changed {
            let current_browser = st
                .last_extension_browser
                .lock()
                .ok()
                .and_then(|g| g.clone());
            let _ = self.app.emit_to(
                "main",
                "rf-extension-connected",
                serde_json::json!({
                    "connected": true,
                    "browser": current_browser,
                    "contact_ms": now_ms(),
                }),
            );
        }
    }

    fn on_legacy_extension_detected(&self) {
        let st = self.app.state::<AppState>();
        st.legacy_extension_detected.store(true, Ordering::Release);
        let _ = self.app.emit_to(
            "main",
            "rf-legacy-extension-detected",
            serde_json::json!({ "update_extension_required": true }),
        );
    }

    fn on_pairing_requested(&self, challenge: PairingChallengeInfo) {
        tray::restore_main_window(&self.app);
        let st = self.app.state::<AppState>();
        st.in_tray.store(false, Ordering::Release);
        st.emit_tray_status(&self.app);
        let _ = self.app.emit_to("main", "rf-pairing-requested", challenge);
    }

    fn on_probe(
        &self,
        url: &str,
        scope: &str,
        controller: &probe::ProbeController,
    ) -> Result<bridge::BridgeProbeOutcome, AppError> {
        let st = self.app.state::<AppState>();
        let tools = st.current_tools();
        let settings = st.store.load_settings().ok();
        let pref_q = settings
            .as_ref()
            .map(|s| s.default_quality.clone())
            .unwrap_or_else(|| "1080".to_string());
        let pref_a = settings
            .as_ref()
            .map(|s| s.preferred_audio_lang.clone())
            .unwrap_or_default();
        let pref_s = settings
            .as_ref()
            .map(|s| s.preferred_sub_langs.clone())
            .unwrap_or_default();
        let effective_url = if scope == "playlist" {
            if let Ok(parsed) = url::Url::parse(url) {
                let is_yt = parsed
                    .host_str()
                    .map(|h| {
                        matches!(
                            h.to_ascii_lowercase().as_str(),
                            "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com"
                        )
                    })
                    .unwrap_or(false);
                if is_yt && parsed.path() == "/watch" {
                    if let Some((_, list_id)) = parsed
                        .query_pairs()
                        .find(|(k, v)| k.eq_ignore_ascii_case("list") && !v.trim().is_empty())
                    {
                        format!("https://www.youtube.com/playlist?list={list_id}")
                    } else {
                        url.to_string()
                    }
                } else {
                    url.to_string()
                }
            } else {
                url.to_string()
            }
        } else {
            url.to_string()
        };
        let preview = probe::probe_media_url_with_timeout(
            &effective_url,
            &pref_q,
            &pref_a,
            &pref_s,
            &tools,
            controller,
            Some(Duration::from_secs(10)),
        )
        .map_err(|e| match e.code.as_str() {
            "probe_cancelled" | "cancelled" => AppError::new("cancelled", "Probe cancelled."),
            "probe_timeout" => AppError::new("probe_timeout", "Probe timed out."),
            "no_media" => AppError::new("no_media", "No playable media found."),
            _ => AppError::new("probe_unavailable", "Media probe failed."),
        })?;
        let is_playlist = preview.is_playlist || scope == "playlist";
        let has_video = preview
            .available_qualities
            .iter()
            .any(|q| !q.is_audio_only && q.height.is_some());
        let has_real_audio = preview.is_audio_only || !preview.audio_tracks.is_empty();
        let has_playlist_entries = preview.is_playlist && preview.playlist_count.unwrap_or(0) > 0;
        if !has_video && !has_real_audio && !has_playlist_entries {
            return Err(AppError::new(
                "no_media",
                "No playable video or audio found at this link.",
            ));
        }
        let available_qualities = preview
            .available_qualities
            .into_iter()
            .map(|q| bridge::PublicQualityOption {
                id: q.id,
                height: q.height,
                filesize_approx: if is_playlist || preview.is_live {
                    None
                } else {
                    q.filesize_approx
                },
            })
            .collect();
        Ok(bridge::BridgeProbeOutcome {
            is_live: preview.is_live,
            is_playlist,
            is_audio_only: preview.is_audio_only && !has_video,
            available_qualities,
        })
    }

    fn on_enqueue(&self, payload: BridgeEnqueuePayload) -> Result<BridgeEnqueueOutcome, AppError> {
        let st = self.app.state::<AppState>();
        let settings = st.store.load_settings()?;
        if !settings.extension_enabled {
            return Err(AppError::new(
                "extension_disabled",
                "Browser extension access is turned off in ReelFinch Settings.",
            ));
        }

        if let Some(ref b) = payload.browser {
            self.on_extension_contact(Some(b));
        } else {
            self.on_extension_contact(None);
        }

        if let Ok(mut sup) = st.clipboard_suppression.lock() {
            sup.record_extension_url(&payload.url, now_ms());
        }

        let mode_low = payload
            .mode
            .as_deref()
            .unwrap_or("video")
            .trim()
            .to_ascii_lowercase();
        let preview_only = payload.open_preview_only.unwrap_or(false)
            || matches!(mode_low.as_str(), "preview" | "playlist" | "thumbnail");

        let norm_res = intake::validate_and_normalize_intake(&intake::IntakeRequest {
            url: payload.url.clone(),
            scope: payload.scope.clone().or_else(|| {
                if mode_low == "playlist" {
                    Some("playlist".to_string())
                } else {
                    None
                }
            }),
            format: Some(if matches!(mode_low.as_str(), "audio" | "mp3") {
                "mp3".to_string()
            } else {
                "mp4".to_string()
            }),
            quality_override: payload.quality.clone(),
            audio_format_id: None,
            trim_start_secs: None,
            trim_end_secs: None,
            chapter_index: None,
            subs_mode: None,
            subs_langs: None,
            dest_dir: None,
            title: payload.title.clone(),
            source: intake::IntakeSource::ExtensionBridge,
            force_duplicate: false,
            open_preview_only: preview_only,
        })?;

        if preview_only {
            tray::restore_main_window(&self.app);
            st.in_tray.store(false, Ordering::Release);
            st.emit_tray_status(&self.app);
            let evt = InboundHandoffEvent {
                kind: "url".to_string(),
                url: Some(norm_res.canonical_url),
                mode: Some(mode_low),
                quality: payload.quality,
                urls: Vec::new(),
                source: "bridge".to_string(),
            };
            if let Ok(mut pending) = st.pending_handoffs.lock() {
                pending.push(evt.clone());
            }
            let _ = self.app.emit_to("main", "rf-inbound-handoff", evt);
            return Ok(BridgeEnqueueOutcome {
                status: "opened_preview".to_string(),
                task_id: None,
                existing_task_id: None,
                message: None,
            });
        }

        // Strict folder_id / known-folder resolution: NEVER fall back silently to default on unknown IDs/paths!
        let known_folders = build_extension_folders(
            &settings.default_dir,
            settings.last_extension_dir.as_deref(),
            &settings.pinned_folders,
            &settings.recent_folders,
        );
        let dest_dir = if let Some(raw_fid) = payload
            .folder_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let Some((_item, path)) = known_folders
                .iter()
                .find(|(item, _)| item.folder_id.eq_ignore_ascii_case(raw_fid))
            else {
                return Err(AppError::new(
                    "unknown_folder_id",
                    "The selected download folder is not recognized.",
                ));
            };
            path.clone()
        } else if let Some(raw_path) = payload
            .dest_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let norm_in = normalize_folder_key(raw_path);
            let Some((_item, path)) = known_folders
                .iter()
                .find(|(_, p)| normalize_folder_key(p) == norm_in)
            else {
                return Err(AppError::new(
                    "unknown_folder_path",
                    "The requested folder path is not in ReelFinch's allowed folders.",
                ));
            };
            path.clone()
        } else {
            settings.default_dir.clone()
        };

        if !Path::new(&dest_dir).is_dir() {
            return Err(AppError::new(
                "folder_unavailable",
                "The selected download folder is missing or its drive is disconnected.",
            ));
        }

        if normalize_folder_key(&dest_dir) != normalize_folder_key(&settings.default_dir) {
            let _ = st.store.update_settings(SettingsPatch {
                last_extension_dir: Some(dest_dir.clone()),
                ..Default::default()
            });
        }

        let dl_fmt = norm_res.format;
        let mut quick_opts = DownloadOptions::default();
        intake::apply_smart_defaults(&mut quick_opts, &settings, false, false);

        match enqueue_task_internal(
            &self.app,
            &st,
            &norm_res.canonical_url,
            dl_fmt,
            &dest_dir,
            None,
            None,
            payload.quality,
            quick_opts,
            payload.title,
            false,
        ) {
            Ok(rec) => Ok(BridgeEnqueueOutcome {
                status: "enqueued".to_string(),
                task_id: Some(rec.task_id),
                existing_task_id: None,
                message: None,
            }),
            Err(e) if e.code == "duplicate_task" => {
                let existing_id = st.queue.lock().ok().and_then(|q| {
                    q.tasks()
                        .iter()
                        .find(|t| t.duplicate_key.as_deref() == Some(norm_res.duplicate_key.as_str()))
                        .map(|t| t.task_id)
                });
                Ok(BridgeEnqueueOutcome {
                    status: "duplicate".to_string(),
                    task_id: existing_id,
                    existing_task_id: existing_id,
                    message: Some("Already in queue.".to_string()),
                })
            }
            Err(e) => Err(e),
        }
    }
}

#[derive(serde::Serialize)]
struct RuntimeModeInfo {
    is_portable: bool,
    package_kind: String,
    app_version: String,
    data_dir: String,
    webview2_dir: Option<String>,
    downloads_dir: String,
}

#[tauri::command]
fn get_runtime_mode(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
) -> Result<RuntimeModeInfo, AppError> {
    require_main_window(&window)?;
    let settings = state.store.load_settings()?;
    if let Some(pctx) = portable::resolve_portable_context() {
        return Ok(RuntimeModeInfo {
            is_portable: true,
            package_kind: "portable".to_string(),
            app_version: app_updater::APP_VERSION.to_string(),
            data_dir: pctx.data_dir.to_string_lossy().to_string(),
            webview2_dir: Some(pctx.webview2_dir.to_string_lossy().to_string()),
            downloads_dir: settings.default_dir,
        });
    }
    Ok(RuntimeModeInfo {
        is_portable: false,
        package_kind: "installer".to_string(),
        app_version: app_updater::APP_VERSION.to_string(),
        data_dir: state.store.data_dir().to_string_lossy().to_string(),
        webview2_dir: None,
        downloads_dir: settings.default_dir,
    })
}

#[tauri::command]
fn retry_save_queue(app: AppHandle, state: State<'_, AppState>) -> Result<(), AppError> {
    state.queue_saver.flush_pending(Duration::from_secs(5));
    state.persist_queue_with_notify(&app)
}

#[tauri::command]
fn get_queue_save_error(state: State<'_, AppState>) -> Option<String> {
    state.queue_save_error.lock().ok().and_then(|g| g.clone())
}

fn apply_persisted_snooze_fields(
    st: &AppState,
    status: &mut app_updater::AppUpdateStatus,
    window_visible: bool,
    manual_check: bool,
) {
    let cfg = st.store.load_persisted_settings().ok();
    let now = now_ms();
    let snoozed_until = cfg
        .as_ref()
        .and_then(|c| app_updater::clamp_snooze_until(c.update_snoozed_until_ms, now));
    let auto_check = cfg.as_ref().map(|c| c.auto_check_app_updates).unwrap_or(true);
    let skip_metered = cfg
        .as_ref()
        .map(|c| c.skip_update_download_on_metered)
        .unwrap_or(true);
    let metered = app_updater::is_connection_metered();
    let snoozed = snoozed_until.is_some();

    status.metered_connection = metered;
    status.snoozed_until_ms = snoozed_until;
    status.is_snoozed = snoozed;
    if manual_check {
        status.should_auto_prompt = false;
    } else {
        status.should_auto_prompt = app_updater::should_auto_show_update_dialog(
            status.update_available && status.status != "verified_staged" && status.status != "applying",
            auto_check,
            skip_metered,
            metered,
            window_visible,
            false,
            clipboard::is_fullscreen_or_busy(),
            snoozed_until,
            now,
        );
    }
}

#[tauri::command]
fn get_app_update_status(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<app_updater::AppUpdateStatus, AppError> {
    require_main_window(&window)?;
    let win_visible = app
        .get_webview_window("main")
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(!state.in_tray.load(Ordering::Acquire));
    let mut snap = state
        .app_update_state
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| app_updater::get_app_update_status());
    if win_visible && snap.whats_new_deferred && snap.whats_new_version.is_some() {
        snap.whats_new_deferred = false;
        if let Ok(mut g) = state.app_update_state.lock() {
            g.whats_new_deferred = false;
        }
    }
    apply_persisted_snooze_fields(&state, &mut snap, win_visible, false);
    if let Ok(mut g) = state.app_update_state.lock() {
        g.metered_connection = snap.metered_connection;
        g.snoozed_until_ms = snap.snoozed_until_ms;
        g.is_snoozed = snap.is_snoozed;
        g.should_auto_prompt = snap.should_auto_prompt;
    }
    Ok(snap)
}

#[tauri::command]
fn get_whats_new_notes() -> app_updater::WhatsNewPayload {
    app_updater::get_compiled_whats_new()
}

#[tauri::command]
fn mark_whats_new_seen(app: AppHandle, state: State<'_, AppState>, version: String) {
    let clean = version.trim().to_string();
    if clean.is_empty() {
        return;
    }
    let _ = state.store.update_settings(SettingsPatch {
        last_seen_whats_new_version: Some(clean),
        ..SettingsPatch::default()
    });
    if let Ok(mut g) = state.app_update_state.lock() {
        g.whats_new_version = None;
        g.whats_new_deferred = false;
        let _ = app.emit_to("main", "rf-app-update-changed", g.clone());
    }
}

#[tauri::command]
fn dismiss_rollback_notice(app: AppHandle, state: State<'_, AppState>) {
    if let Ok(mut g) = state.app_update_state.lock() {
        g.rollback_restored_version = None;
        if g.update_stage.as_deref() == Some("rolled_back") {
            g.update_stage = None;
        }
        if g.status == "rolled_back" {
            g.status = "idle".to_string();
        }
        let _ = app.emit_to("main", "rf-app-update-changed", g.clone());
    }
}

#[tauri::command]
async fn check_app_update(app: AppHandle) -> Result<app_updater::AppUpdateStatus, AppError> {
    let app_bg = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let pkg = portable::current_package_kind();
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_default();
        let tools = st.current_tools();
        match app_updater::check_app_update_with_tools(pkg, &exe_dir, &tools) {
            Ok(mut updated) => {
                if let Ok(mut g) = st.app_update_state.lock() {
                    if let Some(ref j) = g.just_updated_to {
                        updated.just_updated_to = Some(j.clone());
                    }
                    if let Some(ref wv) = g.whats_new_version {
                        updated.whats_new_version = Some(wv.clone());
                        updated.whats_new_deferred = g.whats_new_deferred;
                    }
                    updated.consecutive_failures = 0;
                    updated.next_check_backoff_secs = Some(app_updater::compute_backoff_secs(0));
                    apply_persisted_snooze_fields(&st, &mut updated, true, true);
                    *g = updated.clone();
                }
                let _ = app_bg.emit_to("main", "rf-app-update-changed", updated.clone());
                Ok(updated)
            }
            Err(e) => {
                let mut snap = st
                    .app_update_state
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_else(|_| app_updater::get_app_update_status());
                snap.status = "error".to_string();
                snap.consecutive_failures = snap.consecutive_failures.saturating_add(1);
                snap.next_check_backoff_secs =
                    Some(app_updater::compute_backoff_secs(snap.consecutive_failures));
                snap.last_message = Some(crate::error::sanitize_sensitive_text(&e.message));
                snap.error_code = Some(e.code.clone());
                apply_persisted_snooze_fields(&st, &mut snap, true, true);
                if let Ok(mut g) = st.app_update_state.lock() {
                    *g = snap.clone();
                }
                let _ = st.store.append_error_log("app_updater", &e.message);
                let _ = app_bg.emit_to("main", "rf-app-update-changed", snap);
                Err(e)
            }
        }
    })
    .await
    .map_err(|e| AppError::internal(format!("check_app_update task failed: {e}")))?;
    res
}

#[tauri::command]
async fn download_and_verify_app_update(
    app: AppHandle,
    manifest_url: Option<String>,
    pubkey_override: Option<String>,
    allow_metered: Option<bool>,
) -> Result<app_updater::AppUpdateStatus, AppError> {
    let app_bg = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let skip_metered = st
            .store
            .load_persisted_settings()
            .map(|c| c.skip_update_download_on_metered)
            .unwrap_or(true);
        if skip_metered && app_updater::is_connection_metered() && !allow_metered.unwrap_or(false) {
            let size_hint = st
                .app_update_state
                .lock()
                .ok()
                .and_then(|g| g.artifact_size_bytes)
                .unwrap_or(0);
            return Err(AppError::new(
                "metered_confirmation_required",
                format!("Connection is metered. Confirm downloading {size_hint} bytes before continuing."),
            ));
        }

        st.app_update_cancel.store(false, Ordering::Release);
        let cancel_flag = Arc::clone(&st.app_update_cancel);
        let staging_dir = st.store.data_dir().join("app_updates");
        let pkg = portable::current_package_kind();
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_default();
        let tools = st.current_tools();

        {
            if let Ok(mut g) = st.app_update_state.lock() {
                g.status = "downloading".to_string();
                g.update_stage = Some("downloading".to_string());
                g.should_auto_prompt = false;
                g.error_code = None;
                g.last_message = None;
                g.progress = Some(app_updater::AppUpdateProgress {
                    bytes_downloaded: 0,
                    total_bytes: g.artifact_size_bytes,
                    percent: 0.0,
                });
                let _ = app_bg.emit_to("main", "rf-app-update-changed", g.clone());
            }
        }

        let last_emit = Mutex::new(std::time::Instant::now());
        let app_prog = app_bg.clone();
        let state_arc = Arc::clone(&st.app_update_state);
        let progress_cb = move |bytes: u64, total: Option<u64>| {
            let should_emit = if let Ok(mut t) = last_emit.lock() {
                if t.elapsed() >= Duration::from_millis(120)
                    || total.map(|tot| bytes >= tot).unwrap_or(false)
                {
                    *t = std::time::Instant::now();
                    true
                } else {
                    false
                }
            } else {
                false
            };
            if should_emit {
                let pct = match total {
                    Some(tot) if tot > 0 => ((bytes as f64 / tot as f64) * 100.0).clamp(0.0, 100.0),
                    _ => 0.0,
                };
                if let Ok(mut g) = state_arc.lock() {
                    g.progress = Some(app_updater::AppUpdateProgress {
                        bytes_downloaded: bytes,
                        total_bytes: total,
                        percent: pct,
                    });
                    let _ = app_prog.emit_to("main", "rf-app-update-changed", g.clone());
                }
            }
        };

        let app_stage = app_bg.clone();
        let state_stage = Arc::clone(&st.app_update_state);
        let stage_cb = move |stage_name: &str| {
            if let Ok(mut g) = state_stage.lock() {
                g.update_stage = Some(stage_name.to_string());
                let _ = app_stage.emit_to("main", "rf-app-update-changed", g.clone());
            }
        };

        let result = app_updater::download_and_verify_app_update_full(
            manifest_url.as_deref(),
            pkg,
            pubkey_override.as_deref(),
            &staging_dir,
            &exe_dir,
            &tools,
            Some(&cancel_flag),
            Some(&progress_cb),
            Some(&stage_cb),
        );
        match result {
            Ok(mut ok_st) => {
                let active = st.queue.lock().map(|q| q.summary().active).unwrap_or(0);
                ok_st.active_work_deferred = active > 0;
                if active > 0 {
                    ok_st.update_stage = Some("waiting_for_downloads".to_string());
                }
                apply_persisted_snooze_fields(&st, &mut ok_st, true, true);
                if let Ok(mut g) = st.app_update_state.lock() {
                    *g = ok_st.clone();
                }
                let _ = app_bg.emit_to("main", "rf-app-update-changed", ok_st.clone());
                Ok(ok_st)
            }
            Err(e) => {
                let _ = st.store.append_error_log("app_updater", &e.message);
                if e.code == "update_cancelled" {
                    let _ = fs::remove_dir_all(&staging_dir);
                }
                let mut snap = st
                    .app_update_state
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_else(|_| app_updater::get_app_update_status());
                snap.status = if e.code == "update_cancelled" {
                    "available".to_string()
                } else {
                    "error".to_string()
                };
                snap.update_stage = None;
                snap.progress = None;
                snap.last_message = Some(crate::error::sanitize_sensitive_text(&e.message));
                snap.error_code = Some(e.code.clone());
                apply_persisted_snooze_fields(&st, &mut snap, true, true);
                if let Ok(mut g) = st.app_update_state.lock() {
                    *g = snap.clone();
                }
                let _ = app_bg.emit_to("main", "rf-app-update-changed", snap);
                Err(e)
            }
        }
    })
    .await
    .map_err(|e| AppError::internal(format!("download_and_verify_app_update task failed: {e}")))?;
    res
}

#[tauri::command]
fn cancel_app_update_download(app: AppHandle, state: State<'_, AppState>) {
    let can_cancel = state
        .app_update_state
        .lock()
        .map(|g| g.status != "applying" && g.update_stage.as_deref() != Some("restarting"))
        .unwrap_or(false);
    if !can_cancel {
        return;
    }
    state.app_update_cancel.store(true, Ordering::Release);
    let staging_dir = state.store.data_dir().join("app_updates");
    let _ = fs::remove_dir_all(&staging_dir);
    if let Ok(mut g) = state.app_update_state.lock() {
        if g.status == "downloading" || g.status == "verified_staged" {
            g.status = "available".to_string();
            g.should_auto_prompt = false;
            g.update_stage = None;
            g.staged_path = None;
            g.progress = None;
            g.active_work_deferred = false;
            let _ = app.emit_to("main", "rf-app-update-changed", g.clone());
        }
    }
}

#[tauri::command]
fn defer_app_update(app: AppHandle, state: State<'_, AppState>) -> app_updater::AppUpdateStatus {
    let snooze_until = now_ms().saturating_add(app_updater::UPDATE_SNOOZE_MS);
    let _ = state.store.update_settings(SettingsPatch {
        update_snoozed_until_ms: Some(snooze_until),
        ..SettingsPatch::default()
    });
    let updated = if let Ok(mut g) = state.app_update_state.lock() {
        g.deferred_version = g.latest_version.clone();
        g.snoozed_until_ms = Some(snooze_until);
        g.is_snoozed = true;
        g.should_auto_prompt = false;
        g.status = "deferred".to_string();
        g.clone()
    } else {
        app_updater::get_app_update_status()
    };
    let _ = app.emit_to("main", "rf-app-update-changed", updated.clone());
    updated
}

#[tauri::command]
fn apply_staged_app_update(
    app: AppHandle,
    state: State<'_, AppState>,
    force_restart: Option<bool>,
) -> Result<app_updater::AppUpdateStatus, AppError> {
    let active_count = state.queue.lock().map(|q| q.summary().active).unwrap_or(0);
    if active_count > 0 && !force_restart.unwrap_or(false) {
        let updated = if let Ok(mut g) = state.app_update_state.lock() {
            g.active_work_deferred = true;
            g.update_stage = Some("waiting_for_downloads".to_string());
            g.last_message = Some(format!(
                "Update ready. Waiting for {active_count} active download(s) to finish before restarting."
            ));
            g.clone()
        } else {
            app_updater::get_app_update_status()
        };
        let _ = app.emit_to("main", "rf-app-update-changed", updated.clone());
        return Ok(updated);
    }

    if active_count > 0 && force_restart.unwrap_or(false) {
        state.terminate_all_jobs();
        if let Ok(mut q) = state.queue.lock() {
            let active_ids: Vec<u64> = q
                .tasks()
                .iter()
                .filter(|t| !t.is_parent && t.status.is_active())
                .map(|t| t.task_id)
                .collect();
            for tid in active_ids {
                let _ = q.update_task(tid, |t| {
                    t.status = TaskStatus::Paused;
                    t.speed_bps = None;
                    t.eta_secs = None;
                    t.updated_at_ms = now_ms();
                });
            }
        }
        let _ = state.persist_queue_with_notify(&app);
    }

    let snap = state
        .app_update_state
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| app_updater::get_app_update_status());
    let Some(staged_path_str) = snap.staged_path.clone() else {
        return Err(AppError::invalid_input("No verified update package is staged."));
    };
    let Some(target_version) = snap.latest_version.clone() else {
        return Err(AppError::invalid_input("Staged update is missing target version."));
    };
    let Some(expected_sha) = snap.staged_sha256.clone() else {
        return Err(AppError::verification("Staged update is missing SHA-256 digest."));
    };
    let Some(expected_sig) = snap.staged_signature.clone() else {
        return Err(AppError::verification("Staged update is missing Minisign signature."));
    };

    let pubkey = app_updater::resolve_trusted_pubkey()?;
    let staged_path = PathBuf::from(&staged_path_str);
    app_updater::reverify_staged_artifact(
        &staged_path,
        &expected_sha,
        &expected_sig,
        snap.artifact_size_bytes,
        &pubkey,
    )?;

    let pkg = portable::current_package_kind();
    let selected_kind = snap
        .selected_package_kind
        .as_deref()
        .unwrap_or(if pkg == "portable" { "portable" } else { "installer" });
    app_updater::write_pending_upgrade_marker(state.store.data_dir(), &target_version, pkg)?;

    let current_exe = std::env::current_exe()
        .map_err(|e| AppError::io(format!("Cannot locate running executable: {e}")))?;
    let exe_dir = current_exe
        .parent()
        .ok_or_else(|| AppError::io("Running executable has no parent directory."))?
        .to_path_buf();
    let my_pid = std::process::id();

    let cfg = state.store.load_settings().ok();
    let lang_arg = match cfg.as_ref().map(|c| c.language).unwrap_or(Language::Ar) {
        Language::Ar => "ar",
        Language::En => "en",
    };
    let dark_theme = match cfg.as_ref().map(|c| c.theme_mode.as_str()).unwrap_or("system") {
        "light" => false,
        "dark" => true,
        _ => theme::system_prefers_dark(),
    };
    let theme_arg = if dark_theme { "dark" } else { "light" };

    if selected_kind == "core" {
        let staging_dir = staged_path
            .parent()
            .ok_or_else(|| AppError::io("Staged package has no parent directory."))?
            .join("extracted");
        if !staging_dir.is_dir() {
            update_tx::stage_core_zip_verified(&staged_path, &staging_dir, &exe_dir)?;
        } else {
            let _ = update_tx::verify_staging_dir(&staging_dir)?;
        }

        // Launch a staged copy of rf_updater.exe from %TEMP% so the target folder's helper is never locked.
        let run_dir = std::env::temp_dir().join(format!("rf_updater_run_{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&run_dir)
            .map_err(|e| AppError::io(format!("Create helper run dir failed: {e}")))?;
        let src_helper = {
            let staged_h = staging_dir.join("rf_updater.exe");
            if staged_h.is_file() {
                staged_h
            } else {
                exe_dir.join("rf_updater.exe")
            }
        };
        if !src_helper.is_file() {
            return Err(AppError::io("rf_updater.exe is missing from staged update and app directory."));
        }
        let staged_helper_copy = run_dir.join("rf_updater.exe");
        fs::copy(&src_helper, &staged_helper_copy)
            .map_err(|e| AppError::io(format!("Copy staged rf_updater.exe failed: {e}")))?;
        let pub_file = run_dir.join("reelfinch.pub");
        fs::write(&pub_file, pubkey.trim().as_bytes())
            .map_err(|e| AppError::io(format!("Write temp pubkey file failed: {e}")))?;
        let sig_file = run_dir.join("package.sig");
        fs::write(&sig_file, expected_sig.trim().as_bytes())
            .map_err(|e| AppError::io(format!("Write temp sig file failed: {e}")))?;

        let mut cmd = std::process::Command::new(&staged_helper_copy);
        cmd.arg("--apply")
            .arg("--package")
            .arg(&staged_path)
            .arg("--expected-sig")
            .arg(&sig_file)
            .arg("--pubkey")
            .arg(&pub_file)
            .arg("--expected-sha256")
            .arg(&expected_sha);
        if let Some(sz) = snap.artifact_size_bytes {
            cmd.arg("--expected-size").arg(sz.to_string());
        }
        cmd.arg("--staging")
            .arg(&staging_dir)
            .arg("--target")
            .arg(&exe_dir)
            .arg("--mode")
            .arg(pkg)
            .arg("--from-version")
            .arg(app_updater::APP_VERSION)
            .arg("--to-version")
            .arg(&target_version)
            .arg("--wait-pid")
            .arg(my_pid.to_string())
            .arg("--relaunch")
            .arg(&current_exe)
            .arg("--lang")
            .arg(lang_arg)
            .arg("--theme")
            .arg(theme_arg)
            .current_dir(&run_dir);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd.spawn()
            .map_err(|e| AppError::process(format!("Failed to launch rf_updater.exe: {e}")))?;
    } else if selected_kind == "portable" {
        let helper = if exe_dir.join("rf_updater.exe").is_file() {
            exe_dir.join("rf_updater.exe")
        } else {
            exe_dir.join("rf_portable_updater.exe")
        };
        if !helper.is_file() {
            return Err(AppError::io("rf_updater.exe is missing beside reelfinch.exe."));
        }
        let run_dir = std::env::temp_dir().join(format!("rf_updater_run_{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&run_dir)
            .map_err(|e| AppError::io(format!("Create helper run dir failed: {e}")))?;
        let staged_helper_copy = run_dir.join("rf_updater.exe");
        fs::copy(&helper, &staged_helper_copy)
            .map_err(|e| AppError::io(format!("Copy staged updater helper failed: {e}")))?;
        let mut pcmd = std::process::Command::new(&staged_helper_copy);
        pcmd.arg("--zip")
            .arg(&staged_path)
            .arg("--target")
            .arg(&exe_dir)
            .arg("--wait-pid")
            .arg(my_pid.to_string())
            .arg("--relaunch")
            .arg(&current_exe)
            .current_dir(&run_dir);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            pcmd.creation_flags(CREATE_NO_WINDOW);
        }
        pcmd.spawn()
            .map_err(|e| AppError::process(format!("Failed to launch portable updater: {e}")))?;
    } else {
        // /D=<dir> MUST be the final argument per NSIS spec; /RF_RELAUNCH triggers post-install relaunch.
        std::process::Command::new(&staged_path)
            .arg("/S")
            .arg("/RF_RELAUNCH")
            .arg(format!("/D={}", exe_dir.to_string_lossy()))
            .spawn()
            .map_err(|e| AppError::process(format!("Failed to launch verified installer: {e}")))?;
    }

    let mut applied = snap;
    applied.status = "applying".to_string();
    applied.update_stage = Some("restarting".to_string());
    applied.active_work_deferred = false;
    applied.last_message = Some(format!("Applying update v{target_version} and restarting..."));
    if let Ok(mut g) = state.app_update_state.lock() {
        *g = applied.clone();
    }
    let _ = app.emit_to("main", "rf-app-update-changed", applied.clone());

    let app_exit = app.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(200));
        perform_clean_shutdown(&app_exit, false);
    });

    Ok(applied)
}

fn dispatch_inbound_cli_args(app: &AppHandle, args: &[String], restore_window: bool) {
    let st = app.state::<AppState>();
    if restore_window {
        tray::restore_main_window(app);
        st.in_tray.store(false, Ordering::Release);
        st.emit_tray_status(app);
    }
    let mut i = 0usize;
    while i < args.len() {
        let arg = args[i].trim().trim_matches('"');
        if arg.eq_ignore_ascii_case("--action") {
            if let Some(act_raw) = args.get(i + 1) {
                let act = act_raw.trim().to_ascii_lowercase();
                if act == "toggle_pause_all" {
                    handle_tray_menu_action(app, tray::MENU_PAUSE_RESUME);
                } else {
                    let view = match act.as_str() {
                        "open_queue" => "queue",
                        "open_library" => "library",
                        _ => "download",
                    };
                    tray::restore_main_window(app);
                    let _ = app.emit_to("main", "rf-navigate-view", view);
                }
                i += 2;
                continue;
            }
        }
        i += 1;
        if arg.is_empty() || arg.starts_with("--") {
            continue;
        }
        let low = arg.to_ascii_lowercase();
        if low.starts_with("reelfinch://") || low.starts_with("byload://") {
            match win_integration::parse_protocol_uri(arg) {
                Ok(parsed) => {
                    let evt = InboundHandoffEvent {
                        kind: "url".to_string(),
                        url: Some(parsed.url.clone()),
                        mode: parsed.mode.clone(),
                        quality: parsed.quality.clone(),
                        urls: Vec::new(),
                        source: parsed.scheme.clone(),
                    };
                    if parsed.action == "enqueue" {
                        let dl_fmt = match parsed.mode.as_deref() {
                            Some("audio") | Some("mp3") => DownloadFormat::Mp3,
                            _ => DownloadFormat::Mp4,
                        };
                        if let Ok(settings) = st.store.load_settings() {
                            let mut quick_opts = DownloadOptions::default();
                            intake::apply_smart_defaults(&mut quick_opts, &settings, false, false);
                            let _ = enqueue_task_internal(
                                app,
                                &st,
                                &parsed.url,
                                dl_fmt,
                                &settings.default_dir,
                                None,
                                None,
                                parsed.quality,
                                quick_opts,
                                None,
                                false,
                            );
                        }
                    }
                    if let Ok(mut pending) = st.pending_handoffs.lock() {
                        pending.push(evt.clone());
                    }
                    let _ = app.emit_to("main", "rf-inbound-handoff", evt);
                }
                Err(e) => {
                    let _ = st.store.append_error_log("protocol", &e.message);
                }
            }
        } else {
            let p = Path::new(arg);
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if matches!(ext.as_str(), "byload" | "ytdn" | "txt") && p.is_file() {
                match intake::parse_batch_file_urls(p) {
                    Ok(urls) => {
                        let evt = InboundHandoffEvent {
                            kind: "batch_file".to_string(),
                            url: None,
                            mode: None,
                            quality: None,
                            urls,
                            source: "file".to_string(),
                        };
                        if let Ok(mut pending) = st.pending_handoffs.lock() {
                            pending.push(evt.clone());
                        }
                        let _ = app.emit_to("main", "rf-inbound-handoff", evt);
                    }
                    Err(e) => {
                        let _ = st.store.append_error_log("batch_handoff", &e.message);
                    }
                }
            }
        }
    }
}

fn perform_clean_shutdown(app: &AppHandle, record_full_exit_timestamp: bool) {
    let st = app.state::<AppState>();
    if st.shutdown_started.swap(true, Ordering::AcqRel) {
        return;
    }
    st.full_exit_requested.store(true, Ordering::Release);
    st.shutdown_flag.store(true, Ordering::Release);
    st.in_tray.store(false, Ordering::Release);
    st.power_countdown_seq.fetch_add(1, Ordering::AcqRel);

    if record_full_exit_timestamp {
        let _ = st.scheduler.record_clean_full_exit(&st.store);
    }

    st.probe_controller.cancel_active();
    st.search_controller.cancel_active();
    st.terminate_all_jobs();

    // Normalize any active/queued leaf tasks to paused before persisting cleanly.
    if let Ok(mut q) = st.queue.lock() {
        let active_ids: Vec<u64> = q
            .tasks()
            .iter()
            .filter(|t| !t.is_parent && t.status.is_queued_or_active())
            .map(|t| t.task_id)
            .collect();
        for tid in active_ids {
            q.update_task(tid, |t| {
                t.status = TaskStatus::Paused;
                t.speed_bps = None;
                t.eta_secs = None;
                t.updated_at_ms = now_ms();
            });
        }
    }
    st.queue_saver.shutdown_and_join();
    if let Err(e) = st.persist_queue_with_notify(app) {
        let _ = st
            .store
            .append_error_log("shutdown", &format!("queue save failed on shutdown: {}", e.message));
    }

    st.clipboard_watcher.stop();
    st.hotkey_manager.unregister();
    if let Ok(mut br) = st.bridge.lock() {
        if let Some(srv) = br.take() {
            srv.stop();
        }
    }
    if let Ok(mut pb) = st.power_broadcast.lock() {
        if let Some(listener) = pb.take() {
            listener.stop();
        }
    }
    if let Ok(mut si) = st.single_instance.lock() {
        if let Some(guard) = si.take() {
            guard.stop();
        }
    }
    tray::destroy_system_tray(app);
    app.exit(0);
}

fn handle_tray_menu_action(app: &AppHandle, menu_id: &str) {
    match menu_id {
        tray::MENU_SHOW => {
            let st = app.state::<AppState>();
            tray::restore_main_window(app);
            st.in_tray.store(false, Ordering::Release);
            st.emit_tray_status(app);
        }
        tray::MENU_PAUSE_RESUME => {
            let app_c = app.clone();
            thread::spawn(move || {
                let st = app_c.state::<AppState>();
                let has_running = st
                    .queue
                    .lock()
                    .map(|q| {
                        let sum = q.summary();
                        sum.active + sum.queued > 0
                    })
                    .unwrap_or(false);
                let ctx = SchedulerCtx::from_state(&app_c, &st);
                if has_running {
                    st.terminate_all_jobs();
                    if let Ok(mut q) = st.queue.lock() {
                        let ids: Vec<u64> = q
                            .tasks()
                            .iter()
                            .filter(|t| !t.is_parent && t.status.is_queued_or_active())
                            .map(|t| t.task_id)
                            .collect();
                        for id in ids {
                            q.update_task(id, |t| {
                                t.status = TaskStatus::Paused;
                                t.speed_bps = None;
                                t.eta_secs = None;
                                t.updated_at_ms = now_ms();
                            });
                        }
                    }
                    ctx.persist_queue();
                    ctx.emit_queue();
                } else {
                    if let Ok(mut q) = st.queue.lock() {
                        let pending_c: HashSet<u64> =
                            q.pending_conflicts().iter().map(|c| c.task_id).collect();
                        let ids: Vec<u64> = q
                            .tasks()
                            .iter()
                            .filter(|t| {
                                !t.is_parent
                                    && t.status == TaskStatus::Paused
                                    && !pending_c.contains(&t.task_id)
                            })
                            .map(|t| t.task_id)
                            .collect();
                        for id in ids {
                            q.update_task(id, |t| {
                                t.status = TaskStatus::Queued;
                                t.error_detail = None;
                                t.updated_at_ms = now_ms();
                            });
                        }
                    }
                    ctx.persist_queue();
                    ctx.emit_queue();
                    ctx.pump();
                }
            });
        }
        tray::MENU_CHECK_CHANNELS => {
            let app_c = app.clone();
            thread::spawn(move || {
                let st = app_c.state::<AppState>();
                if let Ok(subs) = st.store.load_subscriptions() {
                    for s in subs.into_iter().filter(|x| x.enabled) {
                        let _ = check_single_subscription_internal(&app_c, &st, &s.id);
                    }
                }
            });
        }
        tray::MENU_OPEN_DOWNLOADS => {
            let st = app.state::<AppState>();
            if let Ok(settings) = st.store.load_settings() {
                let _ = open_file_os(Path::new(&settings.default_dir));
            }
        }
        tray::MENU_FULL_EXIT => {
            let app_c = app.clone();
            thread::spawn(move || {
                perform_clean_shutdown(&app_c, true);
            });
        }
        other if other.starts_with(tray::MENU_JOB_PREFIX) => {
            if let Ok(tid) = other[tray::MENU_JOB_PREFIX.len()..].parse::<u64>() {
                let app_c = app.clone();
                thread::spawn(move || {
                    let st = app_c.state::<AppState>();
                    let is_paused = st
                        .queue
                        .lock()
                        .ok()
                        .and_then(|q| q.get(tid).map(|t| t.status == TaskStatus::Paused))
                        .unwrap_or(false);
                    let ctx = SchedulerCtx::from_state(&app_c, &st);
                    if is_paused {
                        if let Ok(mut q) = st.queue.lock() {
                            q.update_task(tid, |t| {
                                t.status = TaskStatus::Queued;
                                t.error_detail = None;
                                t.updated_at_ms = now_ms();
                            });
                        }
                        ctx.persist_queue();
                        ctx.emit_queue();
                        ctx.pump();
                    } else {
                        let ctrl_opt = st.controls.lock().ok().and_then(|m| m.get(&tid).cloned());
                        if let Some(ctrl) = ctrl_opt {
                            ctrl.pause_requested.store(true, Ordering::Release);
                            let _ = ctrl.terminate_job();
                        }
                        if let Ok(mut q) = st.queue.lock() {
                            q.update_task(tid, |t| {
                                t.status = TaskStatus::Paused;
                                t.speed_bps = None;
                                t.eta_secs = None;
                                t.updated_at_ms = now_ms();
                            });
                        }
                        ctx.persist_queue();
                        ctx.emit_queue();
                    }
                });
            }
        }
        _ => {}
    }
}

// ---------- RF09 Tauri Commands ----------

#[tauri::command]
fn submit_intake(
    req: intake::IntakeRequest,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<intake::IntakeReceipt, AppError> {
    let norm = match intake::validate_and_normalize_intake(&req) {
        Ok(n) => n,
        Err(e) => {
            return Ok(intake::IntakeReceipt::rejected(
                req.source,
                &e.code,
                e.message,
            ));
        }
    };
    if req.open_preview_only {
        tray::restore_main_window(&app);
        let evt = InboundHandoffEvent {
            kind: "url".to_string(),
            url: Some(norm.canonical_url.clone()),
            mode: Some("preview".to_string()),
            quality: norm.quality_override.clone(),
            urls: Vec::new(),
            source: req.source.as_str().to_string(),
        };
        if let Ok(mut pending) = state.pending_handoffs.lock() {
            pending.push(evt.clone());
        }
        let _ = app.emit_to("main", "rf-inbound-handoff", evt);
        return Ok(intake::IntakeReceipt {
            status: "opened_preview".to_string(),
            task_id: None,
            existing_task_id: None,
            canonical_url: intake::redact_url_for_log(&norm.canonical_url),
            effective_scope: norm.effective_scope,
            duplicate_key: norm.duplicate_key,
            error_code: None,
            message: "Opened in preview.".to_string(),
            source: req.source.as_str().to_string(),
        });
    }
    let settings = state.store.load_settings()?;
    let mut quick_opts = norm.options.clone();
    let explicit_subs_mode = req.subs_mode.is_some();
    let explicit_subs_langs = req.subs_langs.as_ref().is_some_and(|v| !v.is_empty());
    intake::apply_smart_defaults(
        &mut quick_opts,
        &settings,
        explicit_subs_mode,
        explicit_subs_langs,
    );
    let dest_dir = req
        .dest_dir
        .filter(|d| !d.trim().is_empty())
        .unwrap_or(settings.default_dir);

    match enqueue_task_internal(
        &app,
        &state,
        &norm.canonical_url,
        norm.format,
        &dest_dir,
        None,
        None,
        norm.quality_override.clone(),
        quick_opts,
        req.title,
        req.force_duplicate,
    ) {
        Ok(rec) => Ok(intake::IntakeReceipt {
            status: "enqueued".to_string(),
            task_id: Some(rec.task_id),
            existing_task_id: None,
            canonical_url: intake::redact_url_for_log(&norm.canonical_url),
            effective_scope: norm.effective_scope,
            duplicate_key: rec.duplicate_key.unwrap_or(norm.duplicate_key),
            error_code: None,
            message: "Enqueued cleanly.".to_string(),
            source: req.source.as_str().to_string(),
        }),
        Err(e) if e.code == "duplicate_task" => {
            let existing_id = state.queue.lock().ok().and_then(|q| {
                q.tasks()
                    .iter()
                    .find(|t| t.duplicate_key.as_deref() == Some(norm.duplicate_key.as_str()))
                    .map(|t| t.task_id)
            });
            Ok(intake::IntakeReceipt {
                status: "duplicate".to_string(),
                task_id: None,
                existing_task_id: existing_id,
                canonical_url: intake::redact_url_for_log(&norm.canonical_url),
                effective_scope: norm.effective_scope,
                duplicate_key: norm.duplicate_key,
                error_code: Some("duplicate_task".to_string()),
                message: e.message,
                source: req.source.as_str().to_string(),
            })
        }
        Err(e) => Ok(intake::IntakeReceipt::rejected(req.source, &e.code, e.message)),
    }
}

#[tauri::command]
fn import_dropped_batch_file(path: String) -> Result<Vec<String>, AppError> {
    intake::parse_batch_file_urls(Path::new(&path))
}

#[derive(serde::Serialize)]
struct PairingStatePayload {
    clients: Vec<PairedClientInfo>,
    pending: Vec<PairingChallengeInfo>,
}

#[tauri::command]
fn get_pairing_state(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> Result<PairingStatePayload, AppError> {
    require_main_window(&window)?;
    let guard = state
        .bridge
        .lock()
        .map_err(|_| AppError::internal("bridge lock poisoned"))?;
    let Some(ref srv) = *guard else {
        return Ok(PairingStatePayload {
            clients: Vec::new(),
            pending: Vec::new(),
        });
    };
    Ok(PairingStatePayload {
        clients: srv.list_paired_clients(),
        pending: srv.list_pending_challenges(),
    })
}

#[tauri::command]
fn approve_pairing_challenge(
    challenge_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PairedClientInfo, AppError> {
    let info = {
        let guard = state
            .bridge
            .lock()
            .map_err(|_| AppError::internal("bridge lock poisoned"))?;
        let srv = guard
            .as_ref()
            .ok_or_else(|| AppError::internal("Local bridge is not running."))?;
        srv.approve_challenge(&challenge_id)?
    };
    let _ = app.emit_to("main", "rf-pairing-updated", info.clone());
    Ok(info)
}

#[tauri::command]
fn deny_pairing_challenge(challenge_id: String, app: AppHandle, state: State<'_, AppState>) -> bool {
    let ok = state
        .bridge
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.deny_challenge(&challenge_id)))
        .unwrap_or(false);
    let _ = app.emit_to("main", "rf-pairing-updated", serde_json::json!({ "denied": ok }));
    ok
}

#[tauri::command]
fn revoke_paired_client(client_id: String, app: AppHandle, state: State<'_, AppState>) -> bool {
    let ok = state
        .bridge
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.revoke_client(&client_id)))
        .unwrap_or(false);
    let _ = app.emit_to("main", "rf-pairing-updated", serde_json::json!({ "revoked": ok }));
    ok
}

#[tauri::command]
fn revoke_all_paired_clients(app: AppHandle, state: State<'_, AppState>) -> usize {
    let n = state
        .bridge
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.revoke_all_clients()))
        .unwrap_or(0);
    let _ = app.emit_to("main", "rf-pairing-updated", serde_json::json!({ "revoked_all": n }));
    n
}

#[tauri::command]
fn set_clipboard_watch_enabled(
    enabled: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppSettings, AppError> {
    let updated = state.store.update_settings(SettingsPatch {
        clipboard_watch_enabled: Some(enabled),
        ..SettingsPatch::default()
    })?;
    if enabled {
        start_clipboard_watcher_for_app(&app, &state);
    } else {
        state.clipboard_watcher.stop();
        if let Some(w) = app.get_webview_window("clipboard-prompt") {
            let _ = w.hide();
        }
    }
    Ok(updated)
}

#[tauri::command]
fn set_clipboard_quiet_mode(
    quiet: bool,
    state: State<'_, AppState>,
) -> Result<AppSettings, AppError> {
    let updated = state.store.update_settings(SettingsPatch {
        clipboard_quiet_mode: Some(quiet),
        ..SettingsPatch::default()
    })?;
    if let Ok(mut sup) = state.clipboard_suppression.lock() {
        sup.set_quiet_mode(quiet);
    }
    Ok(updated)
}

#[tauri::command]
fn record_self_copy(text: String, state: State<'_, AppState>) {
    if let Ok(mut sup) = state.clipboard_suppression.lock() {
        sup.record_self_copy(&text, now_ms());
    }
}

#[tauri::command]
fn get_pending_clipboard_offer(state: State<'_, AppState>) -> Option<ClipboardPromptEvent> {
    state.pending_clipboard_offer.lock().ok().and_then(|g| g.clone())
}

#[tauri::command]
fn dismiss_clipboard_prompt(
    video_id: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) {
    if let Some(vid) = video_id {
        if let Ok(mut sup) = state.clipboard_suppression.lock() {
            sup.record_dismissed(&vid, now_ms());
        }
    }
    if let Ok(mut g) = state.pending_clipboard_offer.lock() {
        *g = None;
    }
    if let Some(w) = app.get_webview_window("clipboard-prompt") {
        let _ = w.hide();
    }
}

#[tauri::command]
fn get_global_hotkey_status(state: State<'_, AppState>) -> hotkeys::HotkeyStatus {
    state.hotkey_manager.status()
}

#[tauri::command]
fn set_global_hotkey(
    enabled: bool,
    chord: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<hotkeys::HotkeyStatus, AppError> {
    if !enabled {
        state.hotkey_manager.unregister();
        let _ = state.store.update_settings(SettingsPatch {
            global_hotkey_enabled: Some(false),
            global_hotkey_chord: Some(chord),
            ..SettingsPatch::default()
        });
        return Ok(state.hotkey_manager.status());
    }
    let app_hk = app.clone();
    match state.hotkey_manager.register(&chord, move || {
        trigger_global_hotkey_paste(&app_hk);
    }) {
        Ok(st) => {
            let _ = state.store.update_settings(SettingsPatch {
                global_hotkey_enabled: Some(true),
                global_hotkey_chord: Some(st.chord.clone()),
                ..SettingsPatch::default()
            });
            Ok(st)
        }
        Err(e) => {
            // Never leave toggle silently enabled on conflict!
            let _ = state.store.update_settings(SettingsPatch {
                global_hotkey_enabled: Some(false),
                global_hotkey_chord: Some(chord),
                ..SettingsPatch::default()
            });
            Err(e)
        }
    }
}

#[tauri::command]
fn set_taskbar_pin(
    task_id: Option<u64>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppSettings, AppError> {
    let updated = state.store.update_settings(SettingsPatch {
        pinned_taskbar_task_id: Some(task_id.unwrap_or(0)),
        ..SettingsPatch::default()
    })?;
    let (tasks, conflicts) = snapshot_queue_tasks_and_conflicts(&state);
    sync_taskbar_and_tray_with_conflicts(
        &app,
        &state.store,
        &tasks,
        Some(&conflicts),
        &state.last_tray_refresh_ms,
        &state.last_taskbar_state,
        true,
    );
    Ok(updated)
}

#[tauri::command]
fn set_taskbar_overlay_enabled(
    enabled: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppSettings, AppError> {
    let updated = state.store.update_settings(SettingsPatch {
        taskbar_numeric_overlay_enabled: Some(enabled),
        ..SettingsPatch::default()
    })?;
    let (tasks, conflicts) = snapshot_queue_tasks_and_conflicts(&state);
    sync_taskbar_and_tray_with_conflicts(
        &app,
        &state.store,
        &tasks,
        Some(&conflicts),
        &state.last_tray_refresh_ms,
        &state.last_taskbar_state,
        true,
    );
    Ok(updated)
}

#[derive(serde::Serialize)]
struct TaskbarStatusPayload {
    state: Option<taskbar::TaskbarState>,
    rebind_count: u64,
}

#[tauri::command]
fn get_taskbar_status(state: State<'_, AppState>) -> TaskbarStatusPayload {
    TaskbarStatusPayload {
        state: state.last_taskbar_state.lock().ok().and_then(|g| g.clone()),
        rebind_count: taskbar::get_taskbar_rebind_count(),
    }
}

#[tauri::command]
fn trigger_taskbar_rebind_test(app: AppHandle) -> u64 {
    #[cfg(windows)]
    {
        let hwnd = main_hwnd_isize(&app);
        if hwnd != 0 {
            let msg_name: Vec<u16> = "TaskbarButtonCreated"
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let msg_id = unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW(msg_name.as_ptr())
            };
            if msg_id != 0 {
                unsafe {
                    let _ = windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(
                        hwnd as windows_sys::Win32::Foundation::HWND,
                        msg_id,
                        0,
                        0,
                    );
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = app;
    }
    taskbar::get_taskbar_rebind_count()
}

#[tauri::command]
fn set_jump_list_enabled(
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<AppSettings, AppError> {
    if enabled {
        let exe = std::env::current_exe()
            .map_err(|e| AppError::io(format!("Cannot locate executable: {e}")))?;
        let lang = state.store.load_settings()?.language;
        jumplist::apply_static_jump_list(&exe, lang)?;
    } else {
        jumplist::clear_jump_list()?;
    }
    state.store.update_settings(SettingsPatch {
        jump_list_enabled: Some(enabled),
        ..SettingsPatch::default()
    })
}

#[tauri::command]
fn set_notification_privacy_mode(
    privacy_mode: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppSettings, AppError> {
    let updated = state.store.update_settings(SettingsPatch {
        notification_privacy_mode: Some(privacy_mode),
        ..SettingsPatch::default()
    })?;
    let (tasks, conflicts) = snapshot_queue_tasks_and_conflicts(&state);
    sync_taskbar_and_tray_with_conflicts(
        &app,
        &state.store,
        &tasks,
        Some(&conflicts),
        &state.last_tray_refresh_ms,
        &state.last_taskbar_state,
        true,
    );
    Ok(updated)
}

#[tauri::command]
fn flush_notifications_now(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Option<notifications::CompletionNotice> {
    let cfg = state.store.load_settings().ok();
    // Fail closed: mask details if settings cannot be read.
    let privacy = cfg
        .as_ref()
        .map(|c| c.notification_privacy_mode)
        .unwrap_or(true);
    let lang = cfg.as_ref().map(|c| c.language).unwrap_or(Language::Ar);
    let notice = state
        .notification_grouper
        .lock()
        .ok()
        .and_then(|mut g| g.flush_if_ready(now_ms(), true, lang, privacy));
    if let Some(ref n) = notice {
        let _ = app.emit_to("main", "rf-notification", n.clone());
    }
    notice
}

#[tauri::command]
fn get_about_info(state: State<'_, AppState>) -> Result<AboutInfo, AppError> {
    let settings = state.store.load_settings()?;
    Ok(community::build_about_info(
        &settings,
        community::active_repo_url(),
        community::effective_prompt_threshold(),
    ))
}

#[tauri::command]
fn dismiss_community_prompt(app: AppHandle, state: State<'_, AppState>) -> Result<AboutInfo, AppError> {
    let updated = state.store.update_settings(SettingsPatch {
        community_prompt_dismissed: Some(true),
        ..SettingsPatch::default()
    })?;
    let about = community::build_about_info(
        &updated,
        community::active_repo_url(),
        community::effective_prompt_threshold(),
    );
    let _ = app.emit_to("main", "rf-about-updated", about.clone());
    Ok(about)
}

#[tauri::command]
fn open_external_url(url: String) -> Result<(), AppError> {
    community::open_allowlisted_external_url(&url)
}

fn open_downloads_folder_internal(store: &AppStore) -> Result<(), AppError> {
    let settings = store.load_settings()?;
    let dir = Path::new(&settings.default_dir);
    if !dir.is_dir() {
        return Err(AppError::not_found(
            "Downloads folder is missing or its drive is disconnected.",
        ));
    }
    open_file_os(dir)
}

#[tauri::command]
fn open_downloads_folder(state: State<'_, AppState>) -> Result<(), AppError> {
    open_downloads_folder_internal(&state.store)
}

#[tauri::command]
fn get_tray_popover_snapshot(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> Result<tray::TrayPopoverSnapshot, AppError> {
    require_tray_popover_window(&window)?;
    Ok(build_current_tray_popover_snapshot(&state))
}

#[tauri::command]
fn tray_popover_resize(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    width_dip: f64,
    height_dip: f64,
) -> Result<(), AppError> {
    require_tray_popover_window(&window)?;
    if !width_dip.is_finite() || !height_dip.is_finite() {
        return Err(AppError::invalid_input("Invalid popover dimensions."));
    }
    let w = width_dip.clamp(280.0, 420.0);
    let h = height_dip.clamp(160.0, 720.0);
    if let Ok(mut g) = state.tray_popover_size_dip.lock() {
        *g = (w, h);
    }
    if let Some(anchor) = state.tray_popover_anchor.lock().ok().and_then(|g| *g) {
        place_tray_popover_window(&app, &window, anchor, (w, h));
    }
    Ok(())
}

#[tauri::command]
fn tray_popover_hide(window: tauri::WebviewWindow) -> Result<(), AppError> {
    require_tray_popover_window(&window)?;
    let _ = window.hide();
    Ok(())
}

#[tauri::command]
fn take_pending_main_action(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> Result<Option<String>, AppError> {
    require_main_window(&window)?;
    Ok(state
        .pending_main_action
        .lock()
        .ok()
        .and_then(|mut g| g.take()))
}

#[tauri::command]
fn tray_popover_action(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    action: tray::TrayPopoverAction,
) -> Result<(), AppError> {
    require_tray_popover_window(&window)?;
    let _ = window.hide();
    match action {
        tray::TrayPopoverAction::OpenApp => {
            tray::restore_main_window(&app);
            state.in_tray.store(false, Ordering::Release);
            state.emit_tray_status(&app);
        }
        tray::TrayPopoverAction::PasteAndPreview => {
            if let Ok(mut g) = state.pending_main_action.lock() {
                *g = Some("paste_and_preview".to_string());
            }
            tray::restore_main_window(&app);
            state.in_tray.store(false, Ordering::Release);
            state.emit_tray_status(&app);
            let _ = app.emit_to("main", "rf-main-action", "paste_and_preview");
        }
        tray::TrayPopoverAction::CheckForUpdates => {
            if let Ok(mut g) = state.pending_main_action.lock() {
                *g = Some("check_for_updates".to_string());
            }
            tray::restore_main_window(&app);
            state.in_tray.store(false, Ordering::Release);
            state.emit_tray_status(&app);
            let _ = app.emit_to("main", "rf-main-action", "check_for_updates");
        }
        tray::TrayPopoverAction::PauseAll => {
            let app_c = app.clone();
            thread::spawn(move || {
                let st = app_c.state::<AppState>();
                let _serial = st.tray_action_lock.lock();
                let has_running = st
                    .queue
                    .lock()
                    .map(|q| {
                        let sum = q.summary();
                        sum.active + sum.queued > 0
                    })
                    .unwrap_or(false);
                if !has_running {
                    surface_tray_action_error(
                        &app_c,
                        &st,
                        "pause_all_stale",
                        "لا توجد تنزيلات نشطة لإيقافها.",
                        "No active downloads to pause.",
                    );
                    return;
                }
                let ctx = SchedulerCtx::from_state(&app_c, &st);
                st.terminate_all_jobs();
                if let Ok(mut q) = st.queue.lock() {
                    let ids: Vec<u64> = q
                        .tasks()
                        .iter()
                        .filter(|t| !t.is_parent && t.status.is_queued_or_active())
                        .map(|t| t.task_id)
                        .collect();
                    for id in ids {
                        q.update_task(id, |t| {
                            t.status = TaskStatus::Paused;
                            t.speed_bps = None;
                            t.eta_secs = None;
                            t.updated_at_ms = now_ms();
                        });
                    }
                }
                ctx.persist_queue();
                ctx.emit_queue();
            });
        }
        tray::TrayPopoverAction::ResumeAll => {
            let app_c = app.clone();
            thread::spawn(move || {
                let st = app_c.state::<AppState>();
                let _serial = st.tray_action_lock.lock();
                let ctx = SchedulerCtx::from_state(&app_c, &st);
                let mut resumed = 0usize;
                if let Ok(mut q) = st.queue.lock() {
                    let pending_c: HashSet<u64> =
                        q.pending_conflicts().iter().map(|c| c.task_id).collect();
                    let ids: Vec<u64> = q
                        .tasks()
                        .iter()
                        .filter(|t| {
                            !t.is_parent
                                && t.status == TaskStatus::Paused
                                && !pending_c.contains(&t.task_id)
                        })
                        .map(|t| t.task_id)
                        .collect();
                    for id in ids {
                        resumed += 1;
                        q.update_task(id, |t| {
                            t.status = TaskStatus::Queued;
                            t.error_detail = None;
                            t.updated_at_ms = now_ms();
                        });
                    }
                }
                if resumed > 0 {
                    ctx.persist_queue();
                    ctx.emit_queue();
                    ctx.pump();
                } else {
                    surface_tray_action_error(
                        &app_c,
                        &st,
                        "resume_all_stale",
                        "لا توجد تنزيلات متوقفة يمكن استئنافها الآن.",
                        "No paused downloads can be resumed right now.",
                    );
                }
            });
        }
        tray::TrayPopoverAction::PauseTask { task_id } => {
            let app_c = app.clone();
            thread::spawn(move || {
                let st = app_c.state::<AppState>();
                let _serial = st.tray_action_lock.lock();
                let can_pause = st.queue.lock().ok().and_then(|q| {
                    let task = q.get(task_id)?;
                    if !task.is_parent && task.status.is_queued_or_active() {
                        Some(())
                    } else {
                        None
                    }
                });
                if can_pause.is_none() {
                    surface_tray_action_error(
                        &app_c,
                        &st,
                        "pause_task_stale",
                        "تغيرت حالة هذا التنزيل بالفعل.",
                        "This download is no longer active to pause.",
                    );
                    emit_tray_popover_snapshot_if_visible(&app_c, &st);
                    return;
                }
                let ctrl_opt = st.controls.lock().ok().and_then(|m| m.get(&task_id).cloned());
                if let Some(ctrl) = ctrl_opt {
                    ctrl.pause_requested.store(true, Ordering::Release);
                    let _ = ctrl.terminate_job();
                }
                let updated = if let Ok(mut q) = st.queue.lock() {
                    let still_active = q
                        .get(task_id)
                        .map(|t| !t.is_parent && t.status.is_queued_or_active())
                        .unwrap_or(false);
                    if still_active {
                        q.update_task(task_id, |t| {
                            t.status = TaskStatus::Paused;
                            t.speed_bps = None;
                            t.eta_secs = None;
                            t.updated_at_ms = now_ms();
                        });
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };
                if !updated {
                    surface_tray_action_error(
                        &app_c,
                        &st,
                        "pause_task_stale",
                        "تغيرت حالة هذا التنزيل بالفعل.",
                        "This download is no longer active to pause.",
                    );
                    emit_tray_popover_snapshot_if_visible(&app_c, &st);
                    return;
                }
                let ctx = SchedulerCtx::from_state(&app_c, &st);
                ctx.persist_queue();
                ctx.emit_queue();
            });
        }
        tray::TrayPopoverAction::ResumeTask { task_id } => {
            let app_c = app.clone();
            thread::spawn(move || {
                let st = app_c.state::<AppState>();
                let _serial = st.tray_action_lock.lock();
                let ctx = SchedulerCtx::from_state(&app_c, &st);
                let resumed = if let Ok(mut q) = st.queue.lock() {
                    let has_conflict = q
                        .pending_conflicts()
                        .iter()
                        .any(|c| c.task_id == task_id);
                    let still_paused = q
                        .get(task_id)
                        .map(|t| !t.is_parent && t.status == TaskStatus::Paused && !has_conflict)
                        .unwrap_or(false);
                    if still_paused {
                        q.update_task(task_id, |t| {
                            t.status = TaskStatus::Queued;
                            t.error_detail = None;
                            t.updated_at_ms = now_ms();
                        });
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };
                if !resumed {
                    surface_tray_action_error(
                        &app_c,
                        &st,
                        "resume_task_stale",
                        "لا يمكن استئناف هذا التنزيل في حالته الحالية.",
                        "This download cannot be resumed in its current state.",
                    );
                    emit_tray_popover_snapshot_if_visible(&app_c, &st);
                    return;
                }
                ctx.persist_queue();
                ctx.emit_queue();
                ctx.pump();
            });
        }
        tray::TrayPopoverAction::OpenDownloadsFolder => {
            if let Err(e) = open_downloads_folder_internal(&state.store) {
                surface_tray_action_error(
                    &app,
                    &state,
                    "downloads_folder_missing",
                    "تعذر فتح مجلد التنزيلات. تأكد من وجود المجلد أو اتصال القرص.",
                    &format!("Could not open downloads folder: {}", e.message),
                );
            }
        }
        tray::TrayPopoverAction::CheckChannelsNow => {
            let app_c = app.clone();
            thread::spawn(move || {
                let st = app_c.state::<AppState>();
                match check_all_subscriptions_internal(&app_c, &st) {
                    Ok((results, failures)) => {
                        if !failures.is_empty() {
                            surface_tray_action_error(
                                &app_c,
                                &st,
                                "channels_partial",
                                &format!("تعذر فحص {} قناة. حاول مرة أخرى لاحقا.", failures.len()),
                                &format!(
                                    "Could not check {} channel(s) ({} succeeded).",
                                    failures.len(),
                                    results.len()
                                ),
                            );
                        }
                    }
                    Err(e) if e.code != "channels_check_busy" => {
                        surface_tray_action_error(
                            &app_c,
                            &st,
                            "channels_error",
                            "تعذر فحص القنوات الآن.",
                            &format!("Could not check channels: {}", e.message),
                        );
                    }
                    Err(_) => {}
                }
            });
        }
        tray::TrayPopoverAction::FullExit => {
            let app_c = app.clone();
            thread::spawn(move || {
                perform_clean_shutdown(&app_c, true);
            });
        }
    }
    Ok(())
}

/// Find the bundled browser extension folder (installed layout first, then a dev checkout).
/// Only a directory containing `manifest.json` counts, so callers never open an incomplete folder.
pub fn resolve_browser_extension_dir_from(exe_path: Option<&Path>) -> Option<PathBuf> {
    let exe_dir = exe_path?.parent()?;
    [
        Some(exe_dir.join("browser_extension")),
        Some(exe_dir.join("resources").join("browser_extension")),
        exe_dir.ancestors().nth(2).map(|d| d.join("browser_extension")),
        exe_dir.ancestors().nth(3).map(|d| d.join("browser_extension")),
    ]
    .into_iter()
    .flatten()
    .find(|dir| dir.join("manifest.json").is_file())
}

fn locate_extension_folder() -> Result<PathBuf, AppError> {
    let exe = std::env::current_exe()
        .map_err(|e| AppError::io(format!("Could not locate the ReelFinch program folder: {e}")))?;
    resolve_browser_extension_dir_from(Some(&exe))
        .map(|dir| crate::verify::clean_display_path(&dir))
        .ok_or_else(|| {
            AppError::not_found(
                "The browser_extension folder is missing. Reinstall ReelFinch to restore it.",
            )
        })
}

#[tauri::command]
fn get_extension_folder_path() -> Result<String, AppError> {
    Ok(locate_extension_folder()?.to_string_lossy().to_string())
}

#[tauri::command]
fn open_extension_folder() -> Result<String, AppError> {
    let dir = locate_extension_folder()?;
    // Explorer can exit non-zero even after opening the folder, so only a failed launch is an error.
    std::process::Command::new("explorer.exe")
        .arg(&dir)
        .spawn()
        .map_err(|e| AppError::io(format!("Could not open the browser extension folder: {e}")))?;
    Ok(dir.to_string_lossy().to_string())
}

pub fn run() {
    let store = match AppStore::open_default() {
        Ok(s) => Arc::new(s),
        Err(e) => {
            eprintln!("ReelFinch failed to initialize data store: {e}");
            return;
        }
    };

    let cli_args: Vec<String> = std::env::args().skip(1).collect();
    let start_minimized = cli_args.iter().any(|a| a.eq_ignore_ascii_case("--minimized"));

    // Single-instance check BEFORE WebView2 creation so secondary launches hand off fast & exit 0.
    let single_guard = match acquire_single_instance(store.data_dir(), &cli_args) {
        Ok(SingleInstanceOutcome::Primary(guard)) => Some(guard),
        Ok(SingleInstanceOutcome::SecondaryForwarded) => return,
        Err(e) => {
            let _ = store.append_error_log("single_instance", &e.message);
            None
        }
    };

    let is_fresh_install = !store.settings_path.is_file();
    let initial_settings = store.load_settings().ok();
    let initial_lang = initial_settings
        .as_ref()
        .map(|s| s.language)
        .unwrap_or(Language::Ar);
    let (initial_theme_dark, initial_theme_pure) = initial_settings
        .as_ref()
        .map(resolve_titlebar_theme)
        .unwrap_or((true, false));

    let (next_id, restored_tasks) = store.load_queue().unwrap_or((1, Vec::new()));
    let scheduler = Arc::new(scheduler::ScheduleCoordinator::new());
    let _ = scheduler.reconcile_on_startup(&store);
    let discovered_tools = ToolPaths::discover_with_data_dir(store.data_dir());

    let state = AppState {
        store: Arc::clone(&store),
        tools: Arc::new(RwLock::new(discovered_tools)),
        queue: Arc::new(Mutex::new(QueueIndex::from_tasks(next_id, restored_tasks))),
        controls: Arc::new(Mutex::new(HashMap::new())),
        reservation_lock: Arc::new(Mutex::new(())),
        power_executor: Arc::new(HostPowerExecutor),
        probe_controller: Arc::new(probe::ProbeController::new()),
        search_controller: Arc::new(search::SearchController::new()),
        scheduler: Arc::clone(&scheduler),
        bridge: Arc::new(Mutex::new(None)),
        single_instance: Arc::new(Mutex::new(single_guard)),
        power_broadcast: Arc::new(Mutex::new(None)),
        in_tray: Arc::new(AtomicBool::new(start_minimized)),
        full_exit_requested: Arc::new(AtomicBool::new(false)),
        shutdown_flag: Arc::new(AtomicBool::new(false)),
        shutdown_started: Arc::new(AtomicBool::new(false)),
        power_countdown: Arc::new(Mutex::new(None)),
        power_countdown_seq: Arc::new(AtomicU64::new(0)),
        pending_handoffs: Arc::new(Mutex::new(Vec::new())),
        queue_save_error: Arc::new(Mutex::new(None)),
        queue_saver: Arc::new(QueueSaveWorker::new()),
        app_update_state: Arc::new(Mutex::new(app_updater::get_app_update_status())),
        app_update_cancel: Arc::new(AtomicBool::new(false)),
        clipboard_watcher: Arc::new(clipboard::ClipboardWatcher::new()),
        clipboard_suppression: Arc::new(Mutex::new({
            let mut s = clipboard::ClipboardSuppression::default();
            if let Some(ref cfg) = initial_settings {
                s.set_quiet_mode(cfg.clipboard_quiet_mode);
            }
            s
        })),
        pending_clipboard_offer: Arc::new(Mutex::new(None)),
        hotkey_manager: Arc::new(hotkeys::GlobalHotkeyManager::new()),
        notification_grouper: Arc::new(Mutex::new(notifications::NotificationGrouper::default())),
        last_tray_refresh_ms: Arc::new(AtomicU64::new(0)),
        last_taskbar_state: Arc::new(Mutex::new(None)),
        last_extension_contact_ms: Arc::new(AtomicU64::new(0)),
        last_extension_browser: Arc::new(Mutex::new(None)),
        legacy_extension_detected: Arc::new(AtomicBool::new(false)),
        tray_popover_anchor: Arc::new(Mutex::new(None)),
        tray_popover_size_dip: Arc::new(Mutex::new((
            tray::TRAY_POPOVER_WIDTH_DIP,
            tray::TRAY_POPOVER_DEFAULT_HEIGHT_DIP,
        ))),
        tray_popover_last_shown_ms: Arc::new(AtomicU64::new(0)),
        pending_main_action: Arc::new(Mutex::new(None)),
        channels_check_in_flight: Arc::new(AtomicBool::new(false)),
        tray_action_lock: Arc::new(Mutex::new(())),
    };

    let startup_args = cli_args;
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(state)
        .setup(move |app| {
            let handle = app.handle().clone();
            // Build main window hidden with exact saved-theme background & pre-paint script so
            // WebView2 never flashes white on launch, and allow clipboard access for Paste.
            let (initial_bg, initial_bg_hex) =
                window_bg_for_theme(initial_theme_dark, initial_theme_pure);
            let init_theme_str = if initial_theme_dark { "dark" } else { "light" };
            let init_variant_str = if initial_theme_pure { "pure" } else { "default" };
            let init_lang_str = match initial_lang {
                Language::En => "en",
                Language::Ar => "ar",
            };
            let init_dir_str = match initial_lang {
                Language::En => "ltr",
                Language::Ar => "rtl",
            };
            let init_theme_script = format!(
                "(function(){{var r=document.documentElement;if(!r)return;r.dataset.theme='{init_theme_str}';r.dataset.variant='{init_variant_str}';r.lang='{init_lang_str}';r.dir='{init_dir_str}';r.style.backgroundColor='{initial_bg_hex}';r.style.colorScheme='{init_theme_str}';var s=document.createElement('style');s.id='rf-boot-bg';s.textContent='html,body{{background-color:{initial_bg_hex}!important;}}';(document.head||r).appendChild(s);}})();"
            );
            for window in &app.config().app.windows {
                tauri::WebviewWindowBuilder::from_config(app, window)?
                    .visible(false)
                    .background_color(initial_bg)
                    .initialization_script(&init_theme_script)
                    .enable_clipboard_access()
                    .build()?;
            }
            apply_main_window_theme(&handle, initial_theme_dark, initial_theme_pure);

            if start_minimized {
                if let Some(win) = handle.get_webview_window("main") {
                    let _ = win.hide();
                }
            } else {
                // Safety fallback: reveal window if frontend hasn't already called reveal_main_window.
                let reveal_handle = handle.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(650));
                    let st = reveal_handle.state::<AppState>();
                    if !st.in_tray.load(Ordering::Acquire) {
                        if let Some(win) = reveal_handle.get_webview_window("main") {
                            if !win.is_visible().unwrap_or(false) {
                                let _ = win.show();
                                let _ = win.set_focus();
                            }
                        }
                    }
                });
            }

            let _ = tray::setup_system_tray(
                &handle,
                initial_lang,
                |app_h| {
                    let st = app_h.state::<AppState>();
                    tray::restore_main_window(app_h);
                    st.in_tray.store(false, Ordering::Release);
                    st.emit_tray_status(app_h);
                },
                |app_h, pos| {
                    ensure_and_toggle_tray_popover(app_h, pos);
                },
            );
            let _ = taskbar::install_taskbar_rebind_listener(main_hwnd_isize(&handle));
            handle.state::<AppState>().queue_saver.start(handle.clone());

            if let Some(ref cfg) = initial_settings {
                let st_init = handle.state::<AppState>();
                if cfg.clipboard_watch_enabled {
                    start_clipboard_watcher_for_app(&handle, &st_init);
                }
                if cfg.global_hotkey_enabled {
                    let app_hk = handle.clone();
                    let _ = st_init.hotkey_manager.register(&cfg.global_hotkey_chord, move || {
                        trigger_global_hotkey_paste(&app_hk);
                    });
                }
                if cfg.jump_list_enabled {
                    if let Ok(exe) = std::env::current_exe() {
                        let _ = jumplist::apply_static_jump_list(&exe, cfg.language);
                    }
                }
            }

            // Parse any protocol/batch CLI args passed on initial launch without blocking window show.
            if !startup_args.is_empty() {
                dispatch_inbound_cli_args(&handle, &startup_args, false);
            }

            // Post-restart upgrade health & data-compatibility self-check + health-ok signal commit.
            {
                let st_hc = handle.state::<AppState>();
                let pkg = portable::current_package_kind();
                let exe_dir = std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(Path::to_path_buf));
                let mut rolled_back_notice = None;
                let mut settings_and_queue_ok = st_hc.store.load_settings().is_ok()
                    && st_hc.store.load_queue().is_ok();

                if let Some(ref edir) = exe_dir {
                    rolled_back_notice = update_tx::take_rollback_notice(edir);
                    if settings_and_queue_ok && rolled_back_notice.is_none() {
                        let _ = update_tx::write_health_ok_signal(edir, app_updater::APP_VERSION);
                        let _ = update_tx::commit_update_tx(edir, pkg, app_updater::APP_VERSION);
                    }
                }

                let check = app_updater::run_post_upgrade_health_check(st_hc.store.data_dir());
                match check {
                    app_updater::PostUpgradeCheck::None => {}
                    app_updater::PostUpgradeCheck::Passed { from_version, to_version } => {
                        if let Ok(mut g) = st_hc.app_update_state.lock() {
                            g.status = "up_to_date".to_string();
                            g.just_updated_to = Some(to_version.clone());
                            g.last_message = Some(format!(
                                "Updated successfully from v{from_version} to v{to_version}."
                            ));
                        }
                    }
                    app_updater::PostUpgradeCheck::Failed {
                        expected_version,
                        actual_version,
                        detail,
                    } => {
                        settings_and_queue_ok = false;
                        let msg = format!(
                            "Post-upgrade check failed (expected v{expected_version}, got v{actual_version}): {detail}"
                        );
                        let _ = st_hc.store.append_error_log("app_updater", &msg);
                        if let Ok(mut g) = st_hc.app_update_state.lock() {
                            g.status = "error".to_string();
                            g.error_code = Some("post_upgrade_health_failed".to_string());
                            g.last_message = Some(msg);
                        }
                    }
                }

                if let Some(rb) = rolled_back_notice {
                    if let Ok(mut g) = st_hc.app_update_state.lock() {
                        g.status = "rolled_back".to_string();
                        g.update_stage = Some("rolled_back".to_string());
                        g.rollback_restored_version = Some(rb.restored_version.clone());
                        g.last_message = Some(rb.detail);
                        let _ = handle.emit_to("main", "rf-app-update-changed", g.clone());
                    }
                } else {
                    let last_seen = initial_settings
                        .as_ref()
                        .and_then(|s| s.last_seen_whats_new_version.as_deref());
                    let decision = app_updater::evaluate_whats_new_on_launch(
                        last_seen,
                        app_updater::APP_VERSION,
                        is_fresh_install,
                        false,
                        start_minimized,
                    );
                    match decision {
                        app_updater::WhatsNewDecision::SeedOnly => {
                            let _ = st_hc.store.update_settings(SettingsPatch {
                                last_seen_whats_new_version: Some(app_updater::APP_VERSION.to_string()),
                                ..SettingsPatch::default()
                            });
                        }
                        app_updater::WhatsNewDecision::ShowNow => {
                            if let Ok(mut g) = st_hc.app_update_state.lock() {
                                g.whats_new_version = Some(app_updater::APP_VERSION.to_string());
                                g.whats_new_deferred = false;
                                let _ = handle.emit_to("main", "rf-app-update-changed", g.clone());
                            }
                        }
                        app_updater::WhatsNewDecision::DeferUntilShown => {
                            if let Ok(mut g) = st_hc.app_update_state.lock() {
                                g.whats_new_version = Some(app_updater::APP_VERSION.to_string());
                                g.whats_new_deferred = true;
                            }
                        }
                        app_updater::WhatsNewDecision::Suppress
                        | app_updater::WhatsNewDecision::AlreadySeen => {}
                    }
                }
                let _ = settings_and_queue_ok;
            }

            // Start Local Authenticated HTTP Bridge, Single-Instance IPC, WM_POWERBROADCAST,
            // and Automation Loop off the startup path so cold startup stays well below 1000ms.
            let handle_bg = handle.clone();
            thread::spawn(move || {
                let st = handle_bg.state::<AppState>();

                // 1. Register/auto-repair Native Messaging host for Installed mode,
                // or refresh path only if user opted in for Portable Lite.
                if let Some(exe_dir) = std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(Path::to_path_buf))
                {
                    if portable::is_portable_mode() {
                        let opted_in = st
                            .store
                            .load_settings()
                            .map(|s| s.portable_native_host_connected)
                            .unwrap_or(false);
                        if let Err(e) =
                            native_host::refresh_portable_native_host_if_connected(&exe_dir, opted_in)
                        {
                            let _ = st.store.append_error_log("native_host", &e.message);
                        }
                    } else if let Err(e) =
                        native_host::ensure_installed_native_host_registered(&exe_dir)
                    {
                        let _ = st.store.append_error_log("native_host", &e.message);
                    }
                }

                // 2. Start Local HTTP Bridge on 127.0.0.1
                let bridge_handler = Arc::new(AppBridgeHandler {
                    app: handle_bg.clone(),
                });
                match LocalBridgeServer::start(
                    st.store.bridge_state_path.clone(),
                    None,
                    bridge_handler,
                ) {
                    Ok(srv) => {
                        if let Ok(mut g) = st.bridge.lock() {
                            *g = Some(srv);
                        }
                    }
                    Err(e) => {
                        let _ = st.store.append_error_log("bridge", &e.message);
                    }
                }

                // 2. Start Single-Instance loopback IPC listener
                let handle_ipc = handle_bg.clone();
                if let Ok(guard) = st.single_instance.lock() {
                    if let Some(ref si) = *guard {
                        let _ = si.start_ipc_listener(move |fwd_args| {
                            dispatch_inbound_cli_args(&handle_ipc, &fwd_args, true);
                        });
                    }
                }

                // 3. Start Windows WM_POWERBROADCAST listener
                let handle_wake = handle_bg.clone();
                let pb = PowerBroadcastListener::start(move || {
                    let st_w = handle_wake.state::<AppState>();
                    st_w.scheduler.notify_wake_signal();
                    let _ = evaluate_schedules_internal(&handle_wake, &st_w, true);
                });
                if let Ok(mut g) = st.power_broadcast.lock() {
                    *g = Some(pb);
                }

                // 4. Unified non-blocking background scheduler, channel polling & app update check loop.
                // Delay first tick so cold startup settles cleanly before any background probes.
                let mut tick_count: u64 = 0;
                let mut next_update_check_tick: u64 = 3;
                while !st.shutdown_flag.load(Ordering::Acquire) {
                    for _ in 0..20 {
                        if st.shutdown_flag.load(Ordering::Acquire) {
                            return;
                        }
                        thread::sleep(Duration::from_millis(100));
                    }
                    tick_count = tick_count.saturating_add(1);
                    let notice_opt = st.notification_grouper.lock().ok().and_then(|mut g| {
                        let cfg = st.store.load_settings().ok();
                        let enabled = cfg.as_ref().map(|c| c.notifications_enabled).unwrap_or(true);
                        let privacy = cfg.as_ref().map(|c| c.notification_privacy_mode).unwrap_or(false);
                        let lang = cfg.as_ref().map(|c| c.language).unwrap_or(Language::Ar);
                        if !enabled {
                            return None;
                        }
                        g.flush_if_ready(now_ms(), false, lang, privacy)
                    });
                    if let Some(notice) = notice_opt {
                        if !clipboard::is_fullscreen_or_busy() {
                            notifications::show_windows_toast(&notice);
                        }
                        let _ = handle_bg.emit_to("main", "rf-notification", notice);
                    }
                    let woke = st.scheduler.check_wall_clock_drift();
                    if tick_count >= 2 || woke {
                        let _ = evaluate_schedules_internal(&handle_bg, &st, woke);
                    }
                    if tick_count >= next_update_check_tick {
                        let cfg = st.store.load_persisted_settings().ok();
                        let auto_ok = cfg.as_ref().map(|c| c.auto_check_app_updates).unwrap_or(true);
                        let skip_metered = cfg
                            .as_ref()
                            .map(|c| c.skip_update_download_on_metered)
                            .unwrap_or(true);
                        let metered_now = app_updater::is_connection_metered();
                        let pkg = portable::current_package_kind();
                        let has_endpoint = app_updater::resolve_app_update_url(pkg)
                            .ok()
                            .flatten()
                            .is_some();
                        if auto_ok
                            && !(skip_metered && metered_now)
                            && has_endpoint
                            && app_updater::resolve_trusted_pubkey().is_ok()
                        {
                            let exe_dir = std::env::current_exe()
                                .ok()
                                .and_then(|p| p.parent().map(Path::to_path_buf))
                                .unwrap_or_default();
                            let tools = st.current_tools();
                            match app_updater::check_app_update_with_tools(pkg, &exe_dir, &tools) {
                                Ok(mut upd) => {
                                    upd.consecutive_failures = 0;
                                    upd.next_check_backoff_secs =
                                        Some(app_updater::compute_backoff_secs(0));
                                    let win_vis = handle_bg
                                        .get_webview_window("main")
                                        .and_then(|w| w.is_visible().ok())
                                        .unwrap_or(!st.in_tray.load(Ordering::Acquire));
                                    apply_persisted_snooze_fields(&st, &mut upd, win_vis, false);
                                    if let Ok(mut g) = st.app_update_state.lock() {
                                        if let Some(ref wv) = g.whats_new_version {
                                            upd.whats_new_version = Some(wv.clone());
                                            upd.whats_new_deferred = g.whats_new_deferred;
                                        }
                                        if let Some(ref rb) = g.rollback_restored_version {
                                            upd.rollback_restored_version = Some(rb.clone());
                                        }
                                        if g.status != "verified_staged" && g.status != "downloading" {
                                            *g = upd.clone();
                                        }
                                    }
                                    let _ = handle_bg.emit_to("main", "rf-app-update-changed", upd);
                                    next_update_check_tick = tick_count.saturating_add(
                                        app_updater::compute_backoff_secs(0) / 2,
                                    );
                                }
                                Err(e) => {
                                    let _ = st.store.append_error_log("app_updater", &e.message);
                                    let mut failures = 1u32;
                                    if let Ok(mut g) = st.app_update_state.lock() {
                                        failures = g.consecutive_failures.saturating_add(1);
                                        g.consecutive_failures = failures;
                                        g.next_check_backoff_secs =
                                            Some(app_updater::compute_backoff_secs(failures));
                                    }
                                    next_update_check_tick = tick_count.saturating_add(
                                        app_updater::compute_backoff_secs(failures) / 2,
                                    );
                                }
                            }
                        } else {
                            next_update_check_tick = tick_count.saturating_add(1800);
                        }
                    }
                    // Channel periodic polling starts only after 15s (tick >= 8) and checks due intervals.
                    if tick_count >= 8 && tick_count % 15 == 0 {
                        let due_ids = monitor::due_subscription_ids(
                            &st.store,
                            st.scheduler.clock.current_wall_ms(),
                        );
                        for sub_id in due_ids {
                            if st.shutdown_flag.load(Ordering::Acquire) {
                                return;
                            }
                            let _ = check_single_subscription_internal(&handle_bg, &st, &sub_id);
                        }
                    }
                }
            });

            Ok(())
        })
        .invoke_handler({
            fn wrap_invoke_handler<F>(
                inner: F,
            ) -> impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static
            where
                F: Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static,
            {
                move |invoke| {
                    let webview = invoke.message.webview();
                    let win_label = webview.label();
                    let cmd = invoke.message.command();
                    if !is_command_allowed_for_window(win_label, cmd) {
                        invoke.resolver.reject(serde_json::json!({
                            "code": "forbidden_window",
                            "message": "This command is not permitted from this window."
                        }));
                        return true;
                    }
                    inner(invoke)
                }
            }
            wrap_invoke_handler(tauri::generate_handler![
            get_settings,
            update_settings,
            get_theme_state,
            sync_window_theme,
            reveal_main_window,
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
            // RF05 Commands
            list_subscriptions,
            add_subscription,
            update_subscription,
            toggle_subscription,
            remove_subscription,
            check_subscription_now,
            check_all_subscriptions_now,
            list_schedules,
            add_schedule,
            update_schedule,
            toggle_schedule,
            delete_schedule,
            list_missed_schedules,
            resolve_missed_schedules,
            simulate_wake_event,
            get_tray_status,
            hide_to_tray,
            show_from_tray,
            full_exit_app,
            get_bridge_status,
            get_bridge_token,
            get_windows_integration_status,
            set_start_with_windows,
            set_extension_enabled,
            get_extension_connection_status,
            connect_portable_browsers,
            disconnect_portable_browsers,
            detect_installed_browsers,
            open_browser_extensions_page,
            take_pending_handoffs,
            get_power_countdown,
            cancel_power_countdown,
            execute_power_countdown_now,
            get_engine_update_state,
            check_ytdlp_update,
            apply_ytdlp_update,
            // RF06 Commands
            get_runtime_mode,
            get_app_update_status,
            get_whats_new_notes,
            mark_whats_new_seen,
            dismiss_rollback_notice,
            check_app_update,
            download_and_verify_app_update,
            cancel_app_update_download,
            defer_app_update,
            apply_staged_app_update,
            retry_save_queue,
            get_queue_save_error,
            submit_intake,
            import_dropped_batch_file,
            get_pairing_state,
            approve_pairing_challenge,
            deny_pairing_challenge,
            revoke_paired_client,
            revoke_all_paired_clients,
            set_clipboard_watch_enabled,
            set_clipboard_quiet_mode,
            record_self_copy,
            dismiss_clipboard_prompt,
            get_pending_clipboard_offer,
            set_global_hotkey,
            get_global_hotkey_status,
            set_taskbar_pin,
            set_taskbar_overlay_enabled,
            get_taskbar_status,
            trigger_taskbar_rebind_test,
            set_jump_list_enabled,
            set_notification_privacy_mode,
            flush_notifications_now,
            get_about_info,
            dismiss_community_prompt,
            get_tray_popover_snapshot,
            tray_popover_resize,
            tray_popover_hide,
            tray_popover_action,
            take_pending_main_action,
            open_external_url,
            open_downloads_folder,
            get_extension_folder_path,
            open_extension_folder,
            ])
        });

    let app_result = builder.build(tauri::generate_context!());
    match app_result {
        Ok(app) => {
            app.run(|app_handle, event| match event {
                RunEvent::WindowEvent {
                    label,
                    event: WindowEvent::CloseRequested { api, .. },
                    ..
                } if label == "main" => {
                    let st = app_handle.state::<AppState>();
                    if st.full_exit_requested.load(Ordering::Acquire) {
                        return;
                    }
                    let status = st.build_tray_status(app_handle);
                    if tray::should_hide_to_tray_on_close(
                        status.has_active_downloads,
                        status.has_enabled_subscriptions,
                        status.has_enabled_schedules,
                        status.minimize_to_tray,
                    ) {
                        api.prevent_close();
                        if let Some(win) = app_handle.get_webview_window("main") {
                            let _ = win.hide();
                        }
                        st.in_tray.store(true, Ordering::Release);
                        st.emit_tray_status(app_handle);
                    } else {
                        api.prevent_close();
                        let app_c = app_handle.clone();
                        thread::spawn(move || {
                            perform_clean_shutdown(&app_c, false);
                        });
                    }
                }
                RunEvent::ExitRequested { api, .. } => {
                    let st = app_handle.state::<AppState>();
                    if st.in_tray.load(Ordering::Acquire)
                        && !st.full_exit_requested.load(Ordering::Acquire)
                    {
                        api.prevent_exit();
                    }
                }
                RunEvent::Exit => {
                    let st = app_handle.state::<AppState>();
                    if !st.shutdown_started.swap(true, Ordering::AcqRel) {
                        st.shutdown_flag.store(true, Ordering::Release);
                        st.probe_controller.cancel_active();
                        st.search_controller.cancel_active();
                        st.terminate_all_jobs();
                        st.queue_saver.shutdown_and_join();
                        if let Err(e) = st.persist_queue_with_notify(app_handle) {
                            let _ = st.store.append_error_log(
                                "exit",
                                &format!("queue save failed on exit: {}", e.message),
                            );
                        }
                        st.clipboard_watcher.stop();
                        st.hotkey_manager.unregister();
                        if let Ok(mut br) = st.bridge.lock() {
                            if let Some(srv) = br.take() {
                                srv.stop();
                            }
                        }
                        if let Ok(mut pb) = st.power_broadcast.lock() {
                            if let Some(l) = pb.take() {
                                l.stop();
                            }
                        }
                        if let Ok(mut si) = st.single_instance.lock() {
                            if let Some(g) = si.take() {
                                g.stop();
                            }
                        }
                        tray::destroy_system_tray(app_handle);
                    }
                }
                _ => {}
            });
        }
        Err(e) => {
            eprintln!("ReelFinch failed to start Tauri runtime: {e}");
        }
    }
}
