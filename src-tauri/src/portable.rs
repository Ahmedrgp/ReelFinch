use crate::error::AppError;
use crate::models::Language;
use std::fs;
use std::path::{Path, PathBuf};

pub const PORTABLE_MARKER_FILE: &str = "portable.marker";

#[derive(Debug, Clone)]
pub struct PortableContext {
    pub is_portable: bool,
    pub exe_dir: PathBuf,
    pub data_dir: PathBuf,
    pub webview2_dir: PathBuf,
    pub downloads_dir: PathBuf,
}

/// Detect whether the running executable operates in Portable Lite mode.
/// Triggered strictly by `REELFINCH_PORTABLE=1` or presence of `portable.marker` beside `reelfinch.exe`.
pub fn detect_portable_for_exe(exe_dir: &Path, force_portable: bool) -> bool {
    force_portable || exe_dir.join(PORTABLE_MARKER_FILE).is_file()
}

pub fn resolve_portable_context() -> Option<PortableContext> {
    let exe = std::env::current_exe().ok()?;
    let exe_dir = exe.parent()?.to_path_buf();
    let force = std::env::var("REELFINCH_PORTABLE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    if !detect_portable_for_exe(&exe_dir, force) {
        return None;
    }
    let data_dir = exe_dir.join("data");
    let webview2_dir = data_dir.join("webview2");
    let downloads_dir = exe_dir.join("downloads");
    Some(PortableContext {
        is_portable: true,
        exe_dir,
        data_dir,
        webview2_dir,
        downloads_dir,
    })
}

pub fn is_portable_mode() -> bool {
    resolve_portable_context().is_some()
}

/// Package kind identifier used to enforce strict cross-package update rejection.
pub fn current_package_kind() -> &'static str {
    if is_portable_mode() {
        "portable"
    } else {
        "installer"
    }
}

/// Verify portable data directory is genuinely writable by performing a real atomic create/write/remove probe.
/// Never falls back to %LOCALAPPDATA% on failure.
pub fn check_portable_dir_writable(exe_dir: &Path) -> Result<PortableContext, AppError> {
    let data_dir = exe_dir.join("data");
    let webview2_dir = data_dir.join("webview2");
    let downloads_dir = exe_dir.join("downloads");

    if let Err(e) = fs::create_dir_all(&data_dir) {
        return Err(AppError::io(format!(
            "Portable data directory cannot be created ({}): {e}",
            data_dir.display()
        )));
    }
    let probe_name = format!(".rf_write_probe_{}.tmp", uuid::Uuid::new_v4().simple());
    let probe_path = data_dir.join(probe_name);
    if let Err(e) = fs::write(&probe_path, b"rf_ok") {
        return Err(AppError::io(format!(
            "Portable data directory is read-only or inaccessible ({}): {e}",
            data_dir.display()
        )));
    }
    let _ = fs::remove_file(&probe_path);

    // Ensure WebView2 profile folder is creatable inside <exe_dir>\data\webview2\.
    if let Err(e) = fs::create_dir_all(&webview2_dir) {
        return Err(AppError::io(format!(
            "Portable WebView2 profile directory cannot be created ({}): {e}",
            webview2_dir.display()
        )));
    }

    Ok(PortableContext {
        is_portable: true,
        exe_dir: exe_dir.to_path_buf(),
        data_dir,
        webview2_dir,
        downloads_dir,
    })
}

/// Re-anchor a portable default downloads path when a USB drive letter changes (e.g. X:\downloads -> Y:\downloads).
/// If the stored path points to `<old_drive>:\<same_suffix>` and `<old_dir>` no longer matches `<exe_dir>`,
/// resolves cleanly to `<exe_dir>\downloads` so Portable mode stays functional after USB remounts.
pub fn resolve_portable_download_dir(stored_dir: &str, exe_dir: &Path) -> String {
    let portable_default = exe_dir.join("downloads");
    let trimmed = stored_dir.trim();
    if trimmed.is_empty() {
        return portable_default.to_string_lossy().to_string();
    }
    // Support explicit relative token stored by portable settings.
    if trimmed.eq_ignore_ascii_case("downloads")
        || trimmed.eq_ignore_ascii_case(".\\downloads")
        || trimmed.eq_ignore_ascii_case("./downloads")
    {
        return portable_default.to_string_lossy().to_string();
    }
    let stored_path = Path::new(trimmed);
    // If drive letter changed and the old absolute path is no longer reachable while pointing to a `downloads` folder
    // at root or matching our exe folder's sibling suffix, automatically re-anchor beside the executable.
    if !stored_path.exists() {
        let same_leaf = stored_path
            .file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.eq_ignore_ascii_case("downloads"))
            .unwrap_or(false);
        if same_leaf {
            return portable_default.to_string_lossy().to_string();
        }
    }
    trimmed.to_string()
}

/// Convert `<exe_dir>\downloads` into a portable-friendly relative path string when persisting settings,
/// so moving across USB drive letters works cleanly even if the old drive letter is reused by another volume.
pub fn normalize_portable_dir_for_save(dir: &str, exe_dir: &Path) -> String {
    let trimmed = dir.trim();
    let cand = Path::new(trimmed);
    let portable_default = exe_dir.join("downloads");
    if paths_eq_windows(cand, &portable_default) {
        return ".\\downloads".to_string();
    }
    trimmed.to_string()
}

fn paths_eq_windows(a: &Path, b: &Path) -> bool {
    let sa = a.to_string_lossy().trim_end_matches(['\\', '/']).to_lowercase();
    let sb = b.to_string_lossy().trim_end_matches(['\\', '/']).to_lowercase();
    sa == sb
}

/// Configure `WEBVIEW2_USER_DATA_FOLDER` strictly inside `<exe_dir>\data\webview2\` before Tauri starts.
pub fn apply_portable_webview2_env(ctx: &PortableContext) {
    std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", &ctx.webview2_dir);
    std::env::set_var("REELFINCH_DATA_DIR", &ctx.data_dir);
}

/// Build localized bilingual text for the Portable read-only folder error dialog.
pub fn readonly_dialog_text(lang: Language, exe_dir: &Path) -> (String, String) {
    let path_str = exe_dir.to_string_lossy();
    match lang {
        Language::Ar => (
            "ReelFinch Portable: المجلد للقراءة فقط".to_string(),
            format!(
                "تعذّرت الكتابة داخل مجلد بيانات النسخة المحمولة:\n{path_str}\\data\n\nالسبب: القرص أو المجلد محمي ضد الكتابة أو للقراءة فقط.\nلن يكتب ReelFinch Portable أي ملفات في AppData تلقائيا للحفاظ على عزل النسخة المحمولة.\n\nالحل:\n1. انقل مجلد ReelFinch Portable إلى مجلد أو قرص قابل للكتابة.\n2. أو ألغِ حماية الكتابة (Read-Only) عن القرص/الفلاشة ثم أعد التشغيل."
            ),
        ),
        Language::En => (
            "ReelFinch Portable: Folder Is Read-Only".to_string(),
            format!(
                "Cannot write to the Portable Lite data folder:\n{path_str}\\data\n\nReason: This drive or folder is read-only or write-protected.\nReelFinch Portable will NOT fall back to AppData automatically to preserve strict isolation.\n\nHow to fix:\n1. Move the ReelFinch Portable folder to a writable drive or folder.\n2. Or disable write protection / read-only permissions and relaunch."
            ),
        ),
    }
}

/// Display the native Win32 read-only error dialog (unless suppressed by test action override).
#[cfg(windows)]
pub fn show_readonly_portable_dialog(lang: Language, exe_dir: &Path) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, MB_ICONERROR, MB_OK, MB_RIGHT, MB_RTLREADING, MB_SETFOREGROUND, MB_TOPMOST,
    };

    if let Ok(action) = std::env::var("REELFINCH_PORTABLE_READONLY_TEST_ACTION") {
        if action.trim().eq_ignore_ascii_case("exit") {
            let (title, body) = readonly_dialog_text(lang, exe_dir);
            eprintln!("[PORTABLE_READONLY_TEST] {title}: {body}");
            return;
        }
    }

    let (title, body) = readonly_dialog_text(lang, exe_dir);
    let title_w: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let body_w: Vec<u16> = body.encode_utf16().chain(std::iter::once(0)).collect();
    let mut flags = MB_OK | MB_ICONERROR | MB_SETFOREGROUND | MB_TOPMOST;
    if matches!(lang, Language::Ar) {
        flags |= MB_RTLREADING | MB_RIGHT;
    }
    unsafe {
        let _ = MessageBoxW(std::ptr::null_mut(), body_w.as_ptr(), title_w.as_ptr(), flags);
    }
}

#[cfg(not(windows))]
pub fn show_readonly_portable_dialog(lang: Language, exe_dir: &Path) {
    let (title, body) = readonly_dialog_text(lang, exe_dir);
    eprintln!("{title}\n{body}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_marker_detection_and_drive_letter_reanchor() {
        let tmp = std::env::temp_dir().join(format!("rf_port_{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&tmp).unwrap();
        assert!(!detect_portable_for_exe(&tmp, false));
        assert!(detect_portable_for_exe(&tmp, true));

        fs::write(tmp.join(PORTABLE_MARKER_FILE), b"portable").unwrap();
        assert!(detect_portable_for_exe(&tmp, false));

        // Relative token resolves to current exe_dir\downloads (e.g. after X: -> Y: USB remount).
        let y_dir = PathBuf::from(r"Y:\ReelFinchPortable");
        assert_eq!(
            resolve_portable_download_dir(".\\downloads", &y_dir),
            r"Y:\ReelFinchPortable\downloads"
        );
        // Non-existent old drive letter pointing at `downloads` re-anchors cleanly.
        assert_eq!(
            resolve_portable_download_dir(r"Z:\NonExistentUsb\downloads", &y_dir),
            r"Y:\ReelFinchPortable\downloads"
        );
        // Saving the default portable path stores a relative token.
        assert_eq!(
            normalize_portable_dir_for_save(r"Y:\ReelFinchPortable\downloads", &y_dir),
            ".\\downloads"
        );

        let ctx = check_portable_dir_writable(&tmp).unwrap();
        assert!(ctx.data_dir.is_dir());
        assert!(ctx.webview2_dir.is_dir());

        let (ar_t, ar_b) = readonly_dialog_text(Language::Ar, &tmp);
        assert!(ar_t.contains("للقراءة فقط") && ar_b.contains("AppData"));
        let (en_t, en_b) = readonly_dialog_text(Language::En, &tmp);
        assert!(en_t.contains("Read-Only") && en_b.contains("AppData"));

        let _ = fs::remove_dir_all(&tmp);
    }
}
