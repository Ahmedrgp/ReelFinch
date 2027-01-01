use crate::error::AppError;
use crate::models::{Language, TaskRecord, TaskStatus};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use tauri::image::Image;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

const TRAY_ICON_16: &[u8] = include_bytes!("../icons/tray-16.png");
const TRAY_ICON_24: &[u8] = include_bytes!("../icons/tray-24.png");
const TRAY_ICON_32: &[u8] = include_bytes!("../icons/tray-32.png");
const TRAY_ICON_48: &[u8] = include_bytes!("../icons/tray-48.png");

pub const MAIN_TRAY_ID: &str = "main-tray";
pub const TRAY_POPOVER_LABEL: &str = "tray-popover";
pub const TRAY_POPOVER_WIDTH_DIP: f64 = 344.0;
pub const TRAY_POPOVER_GAP_DIP: f64 = 8.0;
pub const TRAY_POPOVER_DEFAULT_HEIGHT_DIP: f64 = 456.0;

pub const MENU_SHOW: &str = "tray_show";
pub const MENU_PAUSE_RESUME: &str = "tray_pause_resume";
pub const MENU_OPEN_DOWNLOADS: &str = "tray_open_downloads";
pub const MENU_CHECK_CHANNELS: &str = "tray_check_channels";
pub const MENU_FULL_EXIT: &str = "tray_full_exit";
pub const MENU_JOB_PREFIX: &str = "tray_toggle_job:";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkAreaRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MonitorMetrics {
    pub bounds: WorkAreaRect,
    pub work_area: WorkAreaRect,
    pub scale_factor: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopoverPlacement {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrayPopoverTask {
    pub task_id: u64,
    pub display_title: String,
    pub status: String,
    pub percent: Option<u8>,
    pub can_pause: bool,
    pub can_resume: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrayPopoverSnapshot {
    pub version: String,
    pub language: Language,
    pub resolved_dark: bool,
    pub pure_variant: bool,
    pub reduced_motion: bool,
    pub tasks: Vec<TrayPopoverTask>,
    pub extra_tasks_count: usize,
    pub can_pause_all: bool,
    pub can_resume_all: bool,
    pub has_enabled_channels: bool,
    pub channels_checking: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TrayPopoverAction {
    PasteAndPreview,
    CheckForUpdates,
    PauseAll,
    ResumeAll,
    OpenDownloadsFolder,
    CheckChannelsNow,
    OpenApp,
    FullExit,
    PauseTask { task_id: u64 },
    ResumeTask { task_id: u64 },
}

/// Select the crisp triangle-free tray PNG bytes matching the current Windows small-icon DPI size.
pub fn select_tray_icon_bytes(small_icon_px: i32) -> &'static [u8] {
    if small_icon_px <= 16 {
        TRAY_ICON_16
    } else if small_icon_px <= 24 {
        TRAY_ICON_24
    } else if small_icon_px <= 32 {
        TRAY_ICON_32
    } else {
        TRAY_ICON_48
    }
}

fn current_small_icon_px() -> i32 {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSMICON};
        let px = unsafe { GetSystemMetrics(SM_CXSMICON) };
        if px > 0 {
            return px;
        }
    }
    16
}

pub fn load_dpi_tray_icon() -> Option<Image<'static>> {
    let bytes = select_tray_icon_bytes(current_small_icon_px());
    Image::from_bytes(bytes).ok()
}

/// Pure close-policy decision: keep alive in System Tray when any background work is active
/// or when minimize-to-tray is explicitly opted in; otherwise exit cleanly.
pub fn should_hide_to_tray_on_close(
    has_active_downloads: bool,
    has_enabled_subscriptions: bool,
    has_enabled_schedules: bool,
    minimize_to_tray: bool,
) -> bool {
    has_active_downloads || has_enabled_subscriptions || has_enabled_schedules || minimize_to_tray
}

fn point_to_rect_dist_sq(px: i32, py: i32, r: WorkAreaRect) -> i128 {
    let dx = if px < r.left {
        (r.left as i128) - (px as i128)
    } else if px >= r.right {
        (px as i128) - (r.right as i128 - 1)
    } else {
        0
    };
    let dy = if py < r.top {
        (r.top as i128) - (py as i128)
    } else if py >= r.bottom {
        (py as i128) - (r.bottom as i128 - 1)
    } else {
        0
    };
    dx * dx + dy * dy
}

/// Pick the monitor containing `click_phys`, falling back to the nearest monitor if disconnected or outside bounds.
pub fn select_monitor_work_area(
    click_phys: (i32, i32),
    monitors: &[MonitorMetrics],
) -> Option<(WorkAreaRect, f64)> {
    if monitors.is_empty() {
        return None;
    }
    if let Some(hit) = monitors.iter().find(|m| {
        click_phys.0 >= m.bounds.left
            && click_phys.0 < m.bounds.right
            && click_phys.1 >= m.bounds.top
            && click_phys.1 < m.bounds.bottom
    }) {
        return Some((hit.work_area, hit.scale_factor));
    }
    monitors
        .iter()
        .min_by_key(|m| point_to_rect_dist_sq(click_phys.0, click_phys.1, m.bounds))
        .map(|m| (m.work_area, m.scale_factor))
}

/// Compute signed physical placement for the tray popover within the target monitor's work area.
/// Converts DIPs once, rounds size outward, prefers above the tray icon, flips below if needed,
/// and clamps both axes into `[work_start + gap, work_end - gap - size]` (preserving negative origins).
pub fn compute_tray_popover_placement(
    click_phys: (i32, i32),
    work_area: WorkAreaRect,
    scale_factor: f64,
    content_dip: (f64, f64),
) -> PopoverPlacement {
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor.clamp(0.5, 4.0)
    } else {
        1.0
    };
    let gap = (TRAY_POPOVER_GAP_DIP * scale).round() as i32;
    let work_w = work_area.right.saturating_sub(work_area.left).max(1);
    let work_h = work_area.bottom.saturating_sub(work_area.top).max(1);
    let max_w = (work_w - 2 * gap).max(1);
    let max_h = (work_h - 2 * gap).max(1);

    let req_w = (content_dip.0.max(1.0) * scale).ceil() as i32;
    let req_h = (content_dip.1.max(1.0) * scale).ceil() as i32;
    let width = req_w.clamp(1, max_w);
    let height = req_h.clamp(1, max_h);

    let min_x = work_area.left.saturating_add(gap);
    let max_x = work_area
        .right
        .saturating_sub(gap)
        .saturating_sub(width)
        .max(min_x);
    let min_y = work_area.top.saturating_add(gap);
    let max_y = work_area
        .bottom
        .saturating_sub(gap)
        .saturating_sub(height)
        .max(min_y);

    // Prefer above the click; flip below when there isn't room above.
    let above_y = click_phys.1.saturating_sub(gap).saturating_sub(height);
    let preferred_y = if above_y >= min_y {
        above_y
    } else {
        click_phys.1.saturating_add(gap)
    };

    // Center horizontally over the tray click, then clamp cleanly into the monitor work area.
    let preferred_x = click_phys.0.saturating_sub(width / 2);

    PopoverPlacement {
        x: preferred_x.clamp(min_x, max_x),
        y: preferred_y.clamp(min_y, max_y),
        width: width as u32,
        height: height as u32,
    }
}

/// The window operations placement needs, so a refusal by Windows can be reproduced in tests.
pub trait PopoverSurface {
    /// Current physical size, when Windows can tell.
    fn size(&self) -> Option<(u32, u32)>;
    fn set_size(&self, width: u32, height: u32) -> Result<(), String>;
    fn set_position(&self, x: i32, y: i32) -> Result<(), String>;
}

impl PopoverSurface for tauri::WebviewWindow {
    fn size(&self) -> Option<(u32, u32)> {
        self.inner_size().ok().map(|s| (s.width, s.height))
    }
    fn set_size(&self, width: u32, height: u32) -> Result<(), String> {
        tauri::WebviewWindow::set_size(self, tauri::PhysicalSize::new(width, height))
            .map_err(|e| e.to_string())
    }
    fn set_position(&self, x: i32, y: i32) -> Result<(), String> {
        tauri::WebviewWindow::set_position(self, tauri::PhysicalPosition::new(x, y))
            .map_err(|e| e.to_string())
    }
}

/// Size the popover and place it next to the tray icon. On any failure the window keeps a size
/// that was really applied, stays inside the work area when it can be moved, and the error is
/// returned.
pub fn place_popover(
    surface: &impl PopoverSurface,
    monitors: &[MonitorMetrics],
    click_phys: (i32, i32),
    content_dip: (f64, f64),
) -> Result<(), AppError> {
    let failed = |step: &str, detail: &str| {
        AppError::new("tray_size_failed", format!("Tray menu {step} failed: {detail}"))
    };
    let (work_area, scale) = select_monitor_work_area(click_phys, monitors)
        .ok_or_else(|| failed("placement", "no monitor available"))?;
    let before = surface.size();
    let target = compute_tray_popover_placement(click_phys, work_area, scale, content_dip);

    if let Err(e) = surface.set_size(target.width, target.height) {
        if let Some((w, h)) = before {
            let keep = (f64::from(w) / scale, f64::from(h) / scale);
            let safe = compute_tray_popover_placement(click_phys, work_area, scale, keep);
            if let Err(pos) = surface.set_position(safe.x, safe.y) {
                return Err(failed("size and position", &format!("{e}; {pos}")));
            }
        }
        return Err(failed("size", &e));
    }
    if let Err(e) = surface.set_position(target.x, target.y) {
        // The new size belongs to the new position, so go back to the pair that worked.
        if let Some((w, h)) = before {
            if let Err(size) = surface.set_size(w, h) {
                return Err(failed("position and size restore", &format!("{e}; {size}")));
            }
        }
        return Err(failed("position", &e));
    }
    Ok(())
}

/// Query all current monitors from Tauri in signed physical coordinates.
pub fn collect_tauri_monitor_metrics(app: &AppHandle) -> Vec<MonitorMetrics> {
    let mut out = Vec::new();
    let list = app.available_monitors().unwrap_or_default();
    for m in list {
        let pos = m.position();
        let sz = m.size();
        let wa = m.work_area();
        out.push(MonitorMetrics {
            bounds: WorkAreaRect {
                left: pos.x,
                top: pos.y,
                right: pos.x.saturating_add(sz.width as i32),
                bottom: pos.y.saturating_add(sz.height as i32),
            },
            work_area: WorkAreaRect {
                left: wa.position.x,
                top: wa.position.y,
                right: wa.position.x.saturating_add(wa.size.width as i32),
                bottom: wa.position.y.saturating_add(wa.size.height as i32),
            },
            scale_factor: m.scale_factor(),
        });
    }
    if out.is_empty() {
        if let Ok(Some(pm)) = app.primary_monitor() {
            let pos = pm.position();
            let sz = pm.size();
            let wa = pm.work_area();
            out.push(MonitorMetrics {
                bounds: WorkAreaRect {
                    left: pos.x,
                    top: pos.y,
                    right: pos.x.saturating_add(sz.width as i32),
                    bottom: pos.y.saturating_add(sz.height as i32),
                },
                work_area: WorkAreaRect {
                    left: wa.position.x,
                    top: wa.position.y,
                    right: wa.position.x.saturating_add(wa.size.width as i32),
                    bottom: wa.position.y.saturating_add(wa.size.height as i32),
                },
                scale_factor: pm.scale_factor(),
            });
        }
    }
    out
}

/// Build the sanitized tray popover snapshot strictly in Rust before crossing IPC.
/// Orders leaf tasks: running (extracting/downloading/processing/verifying), then queued, then paused,
/// with stable ordering by `task_id`. Enforces privacy mode and pending conflict eligibility.
#[allow(clippy::too_many_arguments)]
pub fn build_tray_popover_snapshot(
    version: &str,
    lang: Language,
    resolved_dark: bool,
    pure_variant: bool,
    reduced_motion: bool,
    privacy_mode: bool,
    tasks: &[TaskRecord],
    pending_conflict_ids: &HashSet<u64>,
    has_enabled_channels: bool,
    channels_checking: bool,
) -> TrayPopoverSnapshot {
    let mut live: Vec<&TaskRecord> = tasks
        .iter()
        .filter(|t| !t.is_parent && (t.status.is_queued_or_active() || t.status == TaskStatus::Paused))
        .collect();

    let status_rank = |s: TaskStatus| -> u8 {
        match s {
            TaskStatus::Downloading
            | TaskStatus::Processing
            | TaskStatus::Verifying
            | TaskStatus::Extracting => 0,
            TaskStatus::Queued => 1,
            TaskStatus::Paused => 2,
            _ => 3,
        }
    };
    live.sort_by_key(|t| (status_rank(t.status), t.task_id));

    let can_pause_all = live.iter().any(|t| t.status.is_queued_or_active());
    let can_resume_all = !can_pause_all
        && live
            .iter()
            .any(|t| t.status == TaskStatus::Paused && !pending_conflict_ids.contains(&t.task_id));

    let total_live = live.len();
    let shown: Vec<TrayPopoverTask> = live
        .into_iter()
        .take(3)
        .enumerate()
        .map(|(idx, t)| {
            let display_title = if privacy_mode {
                match lang {
                    Language::Ar => format!("مهمة {}", idx + 1),
                    Language::En => format!("Task {}", idx + 1),
                }
            } else {
                let clean = t.title.trim();
                if clean.is_empty() {
                    match lang {
                        Language::Ar => format!("مهمة {}", idx + 1),
                        Language::En => format!("Task {}", idx + 1),
                    }
                } else {
                    clean.chars().take(72).collect()
                }
            };
            let status_str = match t.status {
                TaskStatus::Downloading => "downloading",
                TaskStatus::Processing | TaskStatus::Verifying => "merging",
                TaskStatus::Extracting => "extracting",
                TaskStatus::Queued => "queued",
                TaskStatus::Paused => "paused",
                _ => "queued",
            };
            let pct_known = matches!(
                t.status,
                TaskStatus::Downloading | TaskStatus::Processing | TaskStatus::Verifying | TaskStatus::Paused
            ) && t.percent.is_finite()
                && (t.percent > 0.0 || t.status == TaskStatus::Downloading);
            let percent = if pct_known {
                Some((t.percent.round() as i32).clamp(0, 100) as u8)
            } else {
                None
            };
            let can_pause = t.status.is_queued_or_active();
            let can_resume = t.status == TaskStatus::Paused && !pending_conflict_ids.contains(&t.task_id);
            TrayPopoverTask {
                task_id: t.task_id,
                display_title,
                status: status_str.to_string(),
                percent,
                can_pause,
                can_resume,
            }
        })
        .collect();

    TrayPopoverSnapshot {
        version: version.to_string(),
        language: lang,
        resolved_dark,
        pure_variant,
        reduced_motion,
        extra_tasks_count: total_live.saturating_sub(shown.len()),
        tasks: shown,
        can_pause_all,
        can_resume_all,
        has_enabled_channels,
        channels_checking,
    }
}

pub fn build_tray_tooltip(tasks: &[TaskRecord], lang: Language, privacy_mode: bool) -> String {
    let active: Vec<&TaskRecord> = tasks
        .iter()
        .filter(|t| !t.is_parent && t.status.is_queued_or_active())
        .collect();
    if active.is_empty() {
        return match lang {
            Language::Ar => "ReelFinch (يعمل في الخلفية)".to_string(),
            Language::En => "ReelFinch".to_string(),
        };
    }
    let first = active[0];
    let pct = (first.percent.round() as u32).min(99);
    let speed = first
        .speed_bps
        .filter(|v| *v > 0.0)
        .map(|bps| format!("{:.1} MB/s", bps / (1024.0 * 1024.0)))
        .unwrap_or_default();
    let eta = first
        .eta_secs
        .filter(|v| *v >= 0.0 && v.is_finite())
        .map(|secs| {
            let s = secs.round() as u64;
            format!("{}:{:02}", s / 60, s % 60)
        })
        .unwrap_or_default();
    let name = if privacy_mode {
        match lang {
            Language::Ar => format!("{} تنزيل نشط", active.len()),
            Language::En => format!("{} active", active.len()),
        }
    } else {
        first.title.chars().take(28).collect::<String>()
    };
    let mut parts = vec![format!("{name} ({pct}%)")];
    if !speed.is_empty() {
        parts.push(speed);
    }
    if !eta.is_empty() {
        parts.push(format!("ETA {eta}"));
    }
    let joined = parts.join(" · ");
    joined.chars().take(120).collect()
}

pub fn refresh_tray_progress(
    app: &AppHandle,
    lang: Language,
    tasks: &[TaskRecord],
    privacy_mode: bool,
) {
    if let Some(tray) = app.tray_by_id(MAIN_TRAY_ID) {
        let tip = build_tray_tooltip(tasks, lang, privacy_mode);
        let _ = tray.set_tooltip(Some(&tip));
    }
}

pub fn setup_system_tray<FL, FR>(
    app: &AppHandle,
    lang: Language,
    on_left_click: FL,
    on_right_click: FR,
) -> Result<(), AppError>
where
    FL: Fn(&AppHandle) + Send + Sync + 'static,
    FR: Fn(&AppHandle, (i32, i32)) + Send + Sync + 'static,
{
    let tooltip = match lang {
        Language::Ar => "ReelFinch (يعمل في الخلفية)",
        Language::En => "ReelFinch",
    };

    let mut builder = TrayIconBuilder::with_id(MAIN_TRAY_ID)
        .tooltip(tooltip)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(move |tray, event| {
            if let TrayIconEvent::Click {
                button,
                button_state: MouseButtonState::Up,
                position,
                ..
            } = event
            {
                let app_handle = tray.app_handle();
                match button {
                    MouseButton::Left => on_left_click(app_handle),
                    MouseButton::Right => {
                        on_right_click(
                            app_handle,
                            (position.x.round() as i32, position.y.round() as i32),
                        );
                    }
                    _ => {}
                }
            }
        });

    if let Some(icon) = load_dpi_tray_icon().or_else(|| app.default_window_icon().cloned()) {
        builder = builder.icon(icon);
    }

    builder
        .build(app)
        .map_err(|e| AppError::internal(format!("TrayIconBuilder failed: {e}")))?;
    Ok(())
}

pub fn refresh_tray_language(app: &AppHandle, lang: Language) {
    if let Some(tray) = app.tray_by_id(MAIN_TRAY_ID) {
        let tooltip = match lang {
            Language::Ar => "ReelFinch (يعمل في الخلفية)",
            Language::En => "ReelFinch",
        };
        let _ = tray.set_tooltip(Some(tooltip));
    }
}

pub fn restore_main_window(app: &AppHandle) {
    if let Some(pop) = app.get_webview_window(TRAY_POPOVER_LABEL) {
        let _ = pop.hide();
    }
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

pub fn destroy_system_tray(app: &AppHandle) {
    if let Some(pop) = app.get_webview_window(TRAY_POPOVER_LABEL) {
        let _ = pop.destroy();
    }
    let _ = app.remove_tray_by_id(MAIN_TRAY_ID);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ConflictPolicy, DownloadFormat};

    fn make_task(id: u64, title: &str, status: TaskStatus, percent: f64) -> TaskRecord {
        TaskRecord {
            task_id: id,
            attempt_id: format!("att-{id}"),
            title: title.to_string(),
            url: format!("https://example.com/watch?v={id}"),
            format: DownloadFormat::Mp4,
            dest_dir: "C:\\Downloads".to_string(),
            status,
            percent,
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
            use_archive: false,
            conflict_policy: ConflictPolicy::Ask,
            quality_override: None,
            options: crate::models::DownloadOptions::default(),
            duplicate_key: None,
            updated_at_ms: 1,
        }
    }

    #[test]
    fn tray_close_policy_distinguishes_active_vs_idle() {
        assert!(!should_hide_to_tray_on_close(false, false, false, false));
        assert!(should_hide_to_tray_on_close(true, false, false, false));
        assert!(should_hide_to_tray_on_close(false, true, false, false));
        assert!(should_hide_to_tray_on_close(false, false, true, false));
        assert!(should_hide_to_tray_on_close(false, false, false, true));
    }

    #[test]
    fn tray_icon_selection_matches_dpi_buckets() {
        assert_eq!(select_tray_icon_bytes(16), TRAY_ICON_16);
        assert_eq!(select_tray_icon_bytes(20), TRAY_ICON_24);
        assert_eq!(select_tray_icon_bytes(24), TRAY_ICON_24);
        assert_eq!(select_tray_icon_bytes(32), TRAY_ICON_32);
        assert_eq!(select_tray_icon_bytes(48), TRAY_ICON_48);
        assert!(Image::from_bytes(TRAY_ICON_16).is_ok());
        assert!(Image::from_bytes(TRAY_ICON_48).is_ok());
    }

    #[test]
    fn placement_clamps_bottom_right_and_negative_multi_monitor_origins() {
        // Primary 1920x1080 @ 125% DPI, bottom taskbar (work bottom = 1032)
        let wa = WorkAreaRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1032,
        };
        let p = compute_tray_popover_placement((1860, 1055), wa, 1.25, (344.0, 420.0));
        assert_eq!(p.width, 430); // ceil(344 * 1.25)
        assert_eq!(p.height, 525); // ceil(420 * 1.25)
        assert!(p.x >= 10 && p.x + p.width as i32 <= 1920 - 10);
        assert!(p.y >= 10 && p.y + p.height as i32 <= 1032 - 10);

        // Secondary monitor to the LEFT with negative X and negative Y origins @ 150% DPI
        let neg_wa = WorkAreaRect {
            left: -2560,
            top: -1440,
            right: 0,
            bottom: -48,
        };
        let p_neg = compute_tray_popover_placement((-2540, -1430), neg_wa, 1.5, (344.0, 400.0));
        assert!(p_neg.x >= neg_wa.left + 12);
        assert!(p_neg.x + p_neg.width as i32 <= neg_wa.right - 12);
        // Click near top edge flips below cleanly instead of going negative off-screen
        assert!(p_neg.y >= neg_wa.top + 12);
        assert!(p_neg.y + p_neg.height as i32 <= neg_wa.bottom - 12);
    }

    #[test]
    fn placement_flips_below_for_top_taskbar_and_clamps_oversized_content() {
        let top_bar_wa = WorkAreaRect {
            left: 0,
            top: 48,
            right: 1280,
            bottom: 720,
        };
        let p = compute_tray_popover_placement((1200, 24), top_bar_wa, 1.0, (344.0, 400.0));
        assert_eq!(p.y, 48 + 8);
        assert_eq!(p.x, 1280 - 8 - 344);

        // Oversized content on short 200% DPI screen is bounded inside work area
        let tiny_wa = WorkAreaRect {
            left: 0,
            top: 0,
            right: 640,
            bottom: 480,
        };
        let p_over = compute_tray_popover_placement((600, 470), tiny_wa, 2.0, (344.0, 600.0));
        assert!(p_over.width as i32 <= 640 - 32);
        assert!(p_over.height as i32 <= 480 - 32);
        assert!(p_over.x >= 16);
        assert!(p_over.y >= 16);
    }

    #[test]
    fn select_monitor_falls_back_to_nearest_after_hotplug() {
        let m1 = MonitorMetrics {
            bounds: WorkAreaRect { left: 0, top: 0, right: 1920, bottom: 1080 },
            work_area: WorkAreaRect { left: 0, top: 0, right: 1920, bottom: 1032 },
            scale_factor: 1.0,
        };
        let m2 = MonitorMetrics {
            bounds: WorkAreaRect { left: -1920, top: 0, right: 0, bottom: 1080 },
            work_area: WorkAreaRect { left: -1920, top: 0, right: 0, bottom: 1032 },
            scale_factor: 1.5,
        };
        // Point outside both (removed third monitor far left) picks m2
        let (wa, scale) = select_monitor_work_area((-2400, 500), &[m1, m2]).unwrap();
        assert_eq!(wa, m2.work_area);
        assert!((scale - 1.5).abs() < 0.001);
    }

    #[test]
    fn tray_snapshot_orders_jobs_sanitizes_privacy_and_respects_conflicts() {
        let tasks = vec![
            make_task(10, "Secret Paused", TaskStatus::Paused, 50.0),
            make_task(5, "Secret Downloading", TaskStatus::Downloading, 64.4),
            make_task(7, "Secret Queued", TaskStatus::Queued, 0.0),
            make_task(12, "Extra Paused", TaskStatus::Paused, 10.0),
            make_task(1, "Done Item", TaskStatus::Finished, 100.0),
        ];
        let mut conflicts = HashSet::new();
        conflicts.insert(10u64);

        let snap = build_tray_popover_snapshot(
            "1.1.3",
            Language::Ar,
            true,
            false,
            false,
            true,
            &tasks,
            &conflicts,
            true,
            false,
        );
        assert_eq!(snap.tasks.len(), 3);
        assert_eq!(snap.extra_tasks_count, 1);
        assert_eq!(snap.tasks[0].task_id, 5);
        assert_eq!(snap.tasks[0].display_title, "مهمة 1");
        assert_eq!(snap.tasks[0].percent, Some(64));
        assert!(snap.tasks[0].can_pause);
        assert_eq!(snap.tasks[1].task_id, 7);
        assert_eq!(snap.tasks[1].percent, None);
        assert_eq!(snap.tasks[2].task_id, 10);
        // Conflict prevents resuming paused task 10
        assert!(!snap.tasks[2].can_resume);
        // Mixed queue: pause_all wins
        assert!(snap.can_pause_all);
        assert!(!snap.can_resume_all);

        // Paused-only queue where the only paused task has a pending conflict -> cannot resume_all
        let conflict_only = vec![make_task(10, "Conflict", TaskStatus::Paused, 30.0)];
        let snap2 = build_tray_popover_snapshot(
            "1.1.3",
            Language::En,
            false,
            true,
            true,
            false,
            &conflict_only,
            &conflicts,
            false,
            false,
        );
        assert!(!snap2.can_pause_all);
        assert!(!snap2.can_resume_all);
        assert_eq!(snap2.tasks[0].display_title, "Conflict");
    }

    /// A window that applies what it is told, except for the calls Windows refuses.
    struct FakeWindow {
        size: std::cell::Cell<(u32, u32)>,
        pos: std::cell::Cell<(i32, i32)>,
        refuse_size: bool,
        refuse_position: bool,
    }
    impl FakeWindow {
        fn new(refuse_size: bool, refuse_position: bool) -> Self {
            Self {
                size: (344, 456).into(),
                pos: (1400, 500).into(),
                refuse_size,
                refuse_position,
            }
        }
    }
    impl PopoverSurface for FakeWindow {
        fn size(&self) -> Option<(u32, u32)> {
            Some(self.size.get())
        }
        fn set_size(&self, w: u32, h: u32) -> Result<(), String> {
            if self.refuse_size {
                return Err("size refused".into());
            }
            self.size.set((w, h));
            Ok(())
        }
        fn set_position(&self, x: i32, y: i32) -> Result<(), String> {
            if self.refuse_position {
                return Err("position refused".into());
            }
            self.pos.set((x, y));
            Ok(())
        }
    }

    #[test]
    fn rf30_popover_placement_reports_failures_and_keeps_a_usable_window() {
        let screen = |l, t, r, b, scale_factor| {
            let bounds = WorkAreaRect { left: l, top: t, right: r, bottom: b };
            MonitorMetrics {
                bounds,
                work_area: WorkAreaRect { bottom: b - 40, ..bounds },
                scale_factor,
            }
        };
        // Mixed scales, with the second monitor left of and above the origin.
        let monitors = [screen(0, 0, 1920, 1080, 1.0), screen(-2560, -200, 0, 1240, 1.5)];
        let inside = |w: &FakeWindow, m: &MonitorMetrics| {
            let ((x, y), (width, height)) = (w.pos.get(), w.size.get());
            x >= m.work_area.left
                && y >= m.work_area.top
                && x + width as i32 <= m.work_area.right
                && y + height as i32 <= m.work_area.bottom
        };

        for (click, m) in [((1880, 1060), &monitors[0]), ((-60, 1220), &monitors[1])] {
            let ok = FakeWindow::new(false, false);
            place_popover(&ok, &monitors, click, (344.0, 666.0)).unwrap();
            let height = (666.0 * m.scale_factor).ceil() as u32;
            assert_eq!(ok.size.get().1, height);
            assert!(inside(&ok, m));

            // Size refused: the old size stays, and the window still moves fully into view.
            let no_size = FakeWindow::new(true, false);
            let e = place_popover(&no_size, &monitors, click, (344.0, 666.0)).unwrap_err();
            assert_eq!(e.code, "tray_size_failed");
            assert_eq!(no_size.size.get(), (344, 456));
            assert!(inside(&no_size, m));

            // Position refused after the size changed: back to the pair that worked.
            let no_pos = FakeWindow::new(false, true);
            assert!(place_popover(&no_pos, &monitors, click, (344.0, 666.0)).is_err());
            assert_eq!((no_pos.size.get(), no_pos.pos.get()), ((344, 456), (1400, 500)));

            assert!(place_popover(&FakeWindow::new(true, true), &monitors, click, (344.0, 666.0)).is_err());
        }

        let lost = FakeWindow::new(false, false);
        assert!(place_popover(&lost, &[], (10, 10), (344.0, 666.0)).is_err());
        assert_eq!(lost.size.get(), (344, 456));

        // A monitor shorter than the content: the window is cut to fit and the page scrolls.
        let short = [screen(0, 0, 800, 340, 1.0)];
        let w = FakeWindow::new(false, false);
        place_popover(&w, &short, (700, 330), (344.0, 666.0)).unwrap();
        assert!(w.size.get().1 <= 300 && inside(&w, &short[0]));
    }
}
