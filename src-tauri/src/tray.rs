use crate::error::AppError;
use crate::models::Language;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

pub const MAIN_TRAY_ID: &str = "main-tray";
pub const MENU_SHOW: &str = "tray_show";
pub const MENU_PAUSE_RESUME: &str = "tray_pause_resume";
pub const MENU_CHECK_CHANNELS: &str = "tray_check_channels";
pub const MENU_FULL_EXIT: &str = "tray_full_exit";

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

pub fn build_tray_menu(app: &AppHandle, lang: Language) -> Result<Menu<tauri::Wry>, AppError> {
    let (lbl_show, lbl_pr, lbl_check, lbl_exit) = match lang {
        Language::Ar => (
            "إظهار ReelFinch",
            "إيقاف / استئناف الكل",
            "فحص القنوات الآن",
            "خروج كامل",
        ),
        Language::En => (
            "Show ReelFinch",
            "Pause / Resume All",
            "Check Channels Now",
            "Full Exit",
        ),
    };

    let show_item = MenuItem::with_id(app, MENU_SHOW, lbl_show, true, None::<&str>)
        .map_err(|e| AppError::internal(format!("tray menu show failed: {e}")))?;
    let pr_item = MenuItem::with_id(app, MENU_PAUSE_RESUME, lbl_pr, true, None::<&str>)
        .map_err(|e| AppError::internal(format!("tray menu pause/resume failed: {e}")))?;
    let check_item = MenuItem::with_id(app, MENU_CHECK_CHANNELS, lbl_check, true, None::<&str>)
        .map_err(|e| AppError::internal(format!("tray menu check channels failed: {e}")))?;
    let sep = PredefinedMenuItem::separator(app)
        .map_err(|e| AppError::internal(format!("tray menu separator failed: {e}")))?;
    let exit_item = MenuItem::with_id(app, MENU_FULL_EXIT, lbl_exit, true, None::<&str>)
        .map_err(|e| AppError::internal(format!("tray menu exit failed: {e}")))?;

    Menu::with_items(app, &[&show_item, &pr_item, &check_item, &sep, &exit_item])
        .map_err(|e| AppError::internal(format!("build tray menu failed: {e}")))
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

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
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
}
