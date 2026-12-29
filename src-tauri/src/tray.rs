use crate::error::AppError;
use crate::models::{Language, TaskRecord, TaskStatus};
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

const TRAY_ICON_16: &[u8] = include_bytes!("../icons/tray-16.png");
const TRAY_ICON_24: &[u8] = include_bytes!("../icons/tray-24.png");
const TRAY_ICON_32: &[u8] = include_bytes!("../icons/tray-32.png");
const TRAY_ICON_48: &[u8] = include_bytes!("../icons/tray-48.png");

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

pub const MAIN_TRAY_ID: &str = "main-tray";
pub const MENU_SHOW: &str = "tray_show";
pub const MENU_PAUSE_RESUME: &str = "tray_pause_resume";
pub const MENU_OPEN_DOWNLOADS: &str = "tray_open_downloads";
pub const MENU_CHECK_CHANNELS: &str = "tray_check_channels";
pub const MENU_FULL_EXIT: &str = "tray_full_exit";
pub const MENU_JOB_PREFIX: &str = "tray_toggle_job:";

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

pub fn build_tray_menu(app: &AppHandle, lang: Language) -> Result<Menu<tauri::Wry>, AppError> {
    build_tray_menu_with_jobs(app, lang, &[], false)
}

pub fn build_tray_menu_with_jobs(
    app: &AppHandle,
    lang: Language,
    tasks: &[TaskRecord],
    privacy_mode: bool,
) -> Result<Menu<tauri::Wry>, AppError> {
    let (lbl_show, lbl_pr, lbl_open_dl, lbl_check, lbl_exit) = match lang {
        Language::Ar => (
            "إظهار ReelFinch",
            "إيقاف / استئناف الكل",
            "فتح مجلد التنزيلات",
            "فحص القنوات الآن",
            "خروج كامل",
        ),
        Language::En => (
            "Show ReelFinch",
            "Pause / Resume All",
            "Open Downloads Folder",
            "Check Channels Now",
            "Full Exit",
        ),
    };

    let show_item = MenuItem::with_id(app, MENU_SHOW, lbl_show, true, None::<&str>)
        .map_err(|e| AppError::internal(format!("tray menu show failed: {e}")))?;
    let pr_item = MenuItem::with_id(app, MENU_PAUSE_RESUME, lbl_pr, true, None::<&str>)
        .map_err(|e| AppError::internal(format!("tray menu pause/resume failed: {e}")))?;
    let open_dl_item = MenuItem::with_id(app, MENU_OPEN_DOWNLOADS, lbl_open_dl, true, None::<&str>)
        .map_err(|e| AppError::internal(format!("tray menu open downloads failed: {e}")))?;
    let check_item = MenuItem::with_id(app, MENU_CHECK_CHANNELS, lbl_check, true, None::<&str>)
        .map_err(|e| AppError::internal(format!("tray menu check channels failed: {e}")))?;
    let exit_item = MenuItem::with_id(app, MENU_FULL_EXIT, lbl_exit, true, None::<&str>)
        .map_err(|e| AppError::internal(format!("tray menu exit failed: {e}")))?;

    let menu = Menu::new(app).map_err(|e| AppError::internal(format!("menu new failed: {e}")))?;
    let _ = menu.append(&show_item);

    // Up to 3 active/paused per-job Pause / Resume items
    let job_items: Vec<&TaskRecord> = tasks
        .iter()
        .filter(|t| !t.is_parent && (t.status.is_queued_or_active() || t.status == TaskStatus::Paused))
        .take(3)
        .collect();
    if !job_items.is_empty() {
        let sep0 = PredefinedMenuItem::separator(app)
            .map_err(|e| AppError::internal(format!("tray sep failed: {e}")))?;
        let _ = menu.append(&sep0);
        for (idx, job) in job_items.iter().enumerate() {
            let short_title = if privacy_mode {
                match lang {
                    Language::Ar => format!("مهمة #{}", idx + 1),
                    Language::En => format!("Task #{}", idx + 1),
                }
            } else {
                job.title.chars().take(24).collect()
            };
            let action_lbl = match (lang, job.status == TaskStatus::Paused) {
                (Language::Ar, true) => "استئناف",
                (Language::Ar, false) => "إيقاف",
                (Language::En, true) => "Resume",
                (Language::En, false) => "Pause",
            };
            let pct = (job.percent.round() as u32).min(99);
            let label = format!("{action_lbl}: {short_title} ({pct}%)");
            let id = format!("{MENU_JOB_PREFIX}{}", job.task_id);
            if let Ok(item) = MenuItem::with_id(app, id, label, true, None::<&str>) {
                let _ = menu.append(&item);
            }
        }
    }

    let sep1 = PredefinedMenuItem::separator(app)
        .map_err(|e| AppError::internal(format!("tray sep failed: {e}")))?;
    let sep2 = PredefinedMenuItem::separator(app)
        .map_err(|e| AppError::internal(format!("tray sep failed: {e}")))?;
    let _ = menu.append(&sep1);
    let _ = menu.append(&pr_item);
    let _ = menu.append(&open_dl_item);
    let _ = menu.append(&check_item);
    let _ = menu.append(&sep2);
    let _ = menu.append(&exit_item);
    Ok(menu)
}

pub fn refresh_tray_progress(app: &AppHandle, lang: Language, tasks: &[TaskRecord], privacy_mode: bool) {
    if let Some(tray) = app.tray_by_id(MAIN_TRAY_ID) {
        if let Ok(menu) = build_tray_menu_with_jobs(app, lang, tasks, privacy_mode) {
            let _ = tray.set_menu(Some(menu));
        }
        let tip = build_tray_tooltip(tasks, lang, privacy_mode);
        let _ = tray.set_tooltip(Some(&tip));
    }
}

pub fn setup_system_tray<F>(
    app: &AppHandle,
    lang: Language,
    on_menu_action: F,
) -> Result<(), AppError>
where
    F: Fn(&AppHandle, &str) + Send + Sync + 'static,
{
    let menu = build_tray_menu(app, lang)?;
    let tooltip = match lang {
        Language::Ar => "ReelFinch (يعمل في الخلفية)",
        Language::En => "ReelFinch",
    };

    let mut builder = TrayIconBuilder::with_id(MAIN_TRAY_ID)
        .menu(&menu)
        .tooltip(tooltip)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app_handle, event| {
            on_menu_action(app_handle, event.id.as_ref());
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app_handle = tray.app_handle();
                restore_main_window(app_handle);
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
        if let Ok(menu) = build_tray_menu(app, lang) {
            let _ = tray.set_menu(Some(menu));
        }
        let tooltip = match lang {
            Language::Ar => "ReelFinch (يعمل في الخلفية)",
            Language::En => "ReelFinch",
        };
        let _ = tray.set_tooltip(Some(tooltip));
    }
}

pub fn restore_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

pub fn destroy_system_tray(app: &AppHandle) {
    let _ = app.remove_tray_by_id(MAIN_TRAY_ID);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_close_policy_distinguishes_active_vs_idle() {
        // Idle with minimize_to_tray=false -> exit cleanly (false)
        assert!(!should_hide_to_tray_on_close(false, false, false, false));
        // Any background reason -> hide to tray (true)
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
}
