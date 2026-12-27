use crate::models::Language;
use crate::portable::resolve_portable_context;
use crate::tools::detect_webview2_version;
use std::fs;
use std::path::PathBuf;

pub const WEBVIEW2_DOWNLOAD_URL: &str =
    "https://developer.microsoft.com/en-us/microsoft-edge/webview2/";
pub const EXIT_CODE_MISSING_WEBVIEW2: i32 = 78;

/// Pre-React language detection order:
/// 1. `REELFINCH_FORCE_LANG=ar|en` (deterministic test override)
/// 2. Existing `settings.json` in Portable `<exe_dir>\data\`, `REELFINCH_DATA_DIR`, or `%LOCALAPPDATA%\ReelFinch`
/// 3. Windows UI language via `GetUserDefaultUILanguage()` (Arabic primary lang `0x01` -> Ar, else En)
pub fn detect_pre_react_language() -> Language {
    if let Ok(forced) = std::env::var("REELFINCH_FORCE_LANG") {
        match forced.trim().to_ascii_lowercase().as_str() {
            "ar" => return Language::Ar,
            "en" => return Language::En,
            _ => {}
        }
    }

    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(pctx) = resolve_portable_context() {
        candidates.push(pctx.data_dir.join("settings.json"));
    }
    if let Ok(env_dir) = std::env::var("REELFINCH_DATA_DIR") {
        let trimmed = env_dir.trim();
        if !trimmed.is_empty() {
            candidates.push(PathBuf::from(trimmed).join("settings.json"));
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let trimmed = local.trim();
        if !trimmed.is_empty() {
            candidates.push(PathBuf::from(trimmed).join("ReelFinch").join("settings.json"));
        }
    }

    for path in candidates {
        if let Ok(raw) = fs::read_to_string(path) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(lang_str) = val.get("language").and_then(|v| v.as_str()) {
                    if lang_str.eq_ignore_ascii_case("en") {
                        return Language::En;
                    }
                    if lang_str.eq_ignore_ascii_case("ar") {
                        return Language::Ar;
                    }
                }
            }
        }
    }

    detect_os_ui_language()
}

#[cfg(windows)]
fn detect_os_ui_language() -> Language {
    use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
    let lang_id = unsafe { GetUserDefaultUILanguage() };
    let primary = lang_id & 0x03FF;
    if primary == 0x01 {
        Language::Ar
    } else {
        Language::En
    }
}

#[cfg(not(windows))]
fn detect_os_ui_language() -> Language {
    Language::En
}

/// Check if WebView2 Evergreen Runtime is present (honoring `REELFINCH_FORCE_MISSING_WEBVIEW2=1`).
pub fn is_webview2_available() -> bool {
    let forced_missing = std::env::var("REELFINCH_FORCE_MISSING_WEBVIEW2")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    if forced_missing {
        return false;
    }
    detect_webview2_version().is_some()
}

pub fn missing_webview2_dialog_text(lang: Language) -> (String, String) {
    match lang {
        Language::Ar => (
            "ReelFinch: مطلوب Microsoft Edge WebView2".to_string(),
            format!(
                "يتطلب ReelFinch وجود وقت تشغيل Microsoft Edge WebView2 Evergreen لتشغيل الواجهة.\n\nلن يقوم ReelFinch أو النسخة المحمولة (Portable Lite) بتثبيت أي مكونات نظام تلقائيا.\n\nصفحة التنزيل الرسمية من Microsoft:\n{WEBVIEW2_DOWNLOAD_URL}\n\nاضغط \"نعم\" (Yes) لفتح صفحة التنزيل الرسمية في المتصفح ثم الخروج،\nأو اضغط \"لا\" (No) للخروج الآن دون فتح المتصفح."
            ),
        ),
        Language::En => (
            "ReelFinch: Microsoft Edge WebView2 Required".to_string(),
            format!(
                "ReelFinch requires the Microsoft Edge WebView2 Evergreen Runtime to launch.\n\nNeither ReelFinch nor Portable Lite installs system components automatically.\n\nOfficial Microsoft download page:\n{WEBVIEW2_DOWNLOAD_URL}\n\nClick Yes to open the official Microsoft download page and exit,\nor click No to exit now without opening a browser."
            ),
        ),
    }
}

/// Pre-React startup gate. Returns `true` if WebView2 is ready, or shows the native Win32 dialog
/// and returns `false` (caller MUST exit cleanly with `EXIT_CODE_MISSING_WEBVIEW2` without starting Tauri).
#[cfg(windows)]
pub fn ensure_webview2_or_show_dialog() -> bool {
    if is_webview2_available() {
        return true;
    }

    let lang = detect_pre_react_language();
    let (title, body) = missing_webview2_dialog_text(lang);

    if let Ok(test_action) = std::env::var("REELFINCH_WEBVIEW_DIALOG_TEST_ACTION") {
        let act = test_action.trim().to_ascii_lowercase();
        if act == "exit" {
            eprintln!("[WEBVIEW2_TEST_EXIT] {title}");
            return false;
        }
        if act == "open" {
            eprintln!("[WEBVIEW2_TEST_OPEN] {WEBVIEW2_DOWNLOAD_URL}");
            return false;
        }
    }

    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_RIGHT, MB_RTLREADING,
        MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO, SW_SHOWNORMAL,
    };

    let title_w: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let body_w: Vec<u16> = body.encode_utf16().chain(std::iter::once(0)).collect();
    let mut flags = MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2 | MB_SETFOREGROUND | MB_TOPMOST;
    if matches!(lang, Language::Ar) {
        flags |= MB_RTLREADING | MB_RIGHT;
    }

    let response = unsafe {
        MessageBoxW(std::ptr::null_mut(), body_w.as_ptr(), title_w.as_ptr(), flags)
    };
    if response == IDYES {
        let verb: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
        let url_w: Vec<u16> = WEBVIEW2_DOWNLOAD_URL
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            let _ = ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                url_w.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            );
        }
    }
    false
}

#[cfg(not(windows))]
pub fn ensure_webview2_or_show_dialog() -> bool {
    is_webview2_available()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webview2_dialog_text_and_force_flags() {
        let (ar_t, ar_b) = missing_webview2_dialog_text(Language::Ar);
        assert!(ar_t.contains("WebView2"));
        assert!(ar_b.contains(WEBVIEW2_DOWNLOAD_URL));
        assert!(ar_b.contains("Portable Lite"));

        let (en_t, en_b) = missing_webview2_dialog_text(Language::En);
        assert!(en_t.contains("WebView2 Required"));
        assert!(en_b.contains(WEBVIEW2_DOWNLOAD_URL));
        assert!(en_b.contains("automatically"));

        std::env::set_var("REELFINCH_FORCE_MISSING_WEBVIEW2", "1");
        std::env::set_var("REELFINCH_FORCE_LANG", "ar");
        assert!(!is_webview2_available());
        assert_eq!(detect_pre_react_language(), Language::Ar);
        std::env::set_var("REELFINCH_FORCE_LANG", "en");
        assert_eq!(detect_pre_react_language(), Language::En);
        std::env::remove_var("REELFINCH_FORCE_MISSING_WEBVIEW2");
        std::env::remove_var("REELFINCH_FORCE_LANG");
    }
}
