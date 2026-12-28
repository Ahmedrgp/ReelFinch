use crate::error::AppError;
use crate::models::{AboutInfo, AppSettings};
use serde::{Deserialize, Serialize};

pub const APP_NAME: &str = "ReelFinch";
pub const APP_LICENSE: &str = "GPL-3.0-only";
pub const COPYRIGHT_NOTICE: &str = "Copyright (c) 2026 ReelFinch Project (GPL-3.0-only)";
pub const TELEGRAM_CHANNEL_URL: &str = "https://t.me/ApkBlitz";
pub const WEBVIEW2_DOWNLOAD_URL: &str =
    "https://developer.microsoft.com/en-us/microsoft-edge/webview2/";
pub const COMPILE_TIME_REPO_URL: &str = match option_env!("REELFINCH_REPO_URL") {
    Some(v) => v,
    None => "",
};
pub const DEFAULT_COMMUNITY_PROMPT_THRESHOLD: u32 = 5;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AboutInfoPayload {
    pub app_name: String,
    pub version: String,
    pub license: String,
    pub copyright: String,
    pub telegram_url: String,
    pub repo_url: Option<String>,
    pub completed_downloads_count: u32,
    pub community_prompt_dismissed: bool,
    pub show_community_prompt: bool,
    pub prompt_threshold: u32,
}

impl From<AboutInfoPayload> for AboutInfo {
    fn from(v: AboutInfoPayload) -> Self {
        Self {
            app_name: v.app_name,
            version: v.version,
            license: v.license,
            copyright: v.copyright,
            telegram_url: v.telegram_url,
            repo_url: v.repo_url,
            completed_downloads_count: v.completed_downloads_count,
            community_prompt_dismissed: v.community_prompt_dismissed,
            show_community_prompt: v.show_community_prompt,
            prompt_threshold: v.prompt_threshold,
        }
    }
}

pub fn normalize_repo_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    if !trimmed.starts_with("https://github.com/") {
        return None;
    }
    let rest = trimmed.trim_start_matches("https://github.com/");
    let parts: Vec<&str> = rest.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() != 2 {
        return None;
    }
    let valid_seg = |s: &str| {
        !s.is_empty()
            && s.len() <= 100
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
    };
    if valid_seg(parts[0]) && valid_seg(parts[1]) {
        Some(format!("https://github.com/{}/{}", parts[0], parts[1]))
    } else {
        None
    }
}

pub fn active_repo_url() -> Option<String> {
    normalize_repo_url(COMPILE_TIME_REPO_URL)
}

pub fn effective_prompt_threshold() -> u32 {
    if let Ok(raw) = std::env::var("REELFINCH_COMMUNITY_PROMPT_THRESHOLD") {
        if let Ok(parsed) = raw.trim().parse::<u32>() {
            return parsed.max(1);
        }
    }
    DEFAULT_COMMUNITY_PROMPT_THRESHOLD
}

pub fn should_show_community_prompt(
    completed_downloads_count: u32,
    community_prompt_dismissed: bool,
    threshold: u32,
) -> bool {
    !community_prompt_dismissed && completed_downloads_count >= threshold.max(1)
}

pub fn build_about_info(
    settings: &AppSettings,
    repo_url: Option<String>,
    threshold: u32,
) -> AboutInfo {
    let show = should_show_community_prompt(
        settings.completed_downloads_count,
        settings.community_prompt_dismissed,
        threshold,
    );
    AboutInfo {
        app_name: APP_NAME.to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        license: APP_LICENSE.to_string(),
        copyright: COPYRIGHT_NOTICE.to_string(),
        telegram_url: TELEGRAM_CHANNEL_URL.to_string(),
        repo_url,
        completed_downloads_count: settings.completed_downloads_count,
        community_prompt_dismissed: settings.community_prompt_dismissed,
        show_community_prompt: show,
        prompt_threshold: threshold.max(1),
    }
}

/// Strictly validates external URLs against an exact allowlist before handing to OS ShellExecuteW.
pub fn validate_external_url(url: &str, configured_repo_url: Option<&str>) -> Result<String, AppError> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err(AppError::security("External URL is empty."));
    }
    let normalized = trimmed.trim_end_matches('/');
    if normalized == TELEGRAM_CHANNEL_URL || normalized == WEBVIEW2_DOWNLOAD_URL.trim_end_matches('/') {
        return Ok(if normalized == TELEGRAM_CHANNEL_URL {
            TELEGRAM_CHANNEL_URL.to_string()
        } else {
            WEBVIEW2_DOWNLOAD_URL.to_string()
        });
    }
    if let Some(repo) = configured_repo_url.and_then(normalize_repo_url) {
        if normalized == repo {
            return Ok(repo);
        }
    }
    Err(AppError::security(
        "Blocked external URL outside ReelFinch allowlist.",
    ))
}

#[cfg(windows)]
pub fn open_allowlisted_external_url(url: &str) -> Result<(), AppError> {
    let repo = active_repo_url();
    let approved = validate_external_url(url, repo.as_deref())?;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let verb: Vec<u16> = OsStr::new("open").encode_wide().chain(Some(0)).collect();
    let target: Vec<u16> = OsStr::new(&approved).encode_wide().chain(Some(0)).collect();
    let code = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if code <= 32 {
        return Err(AppError::io(format!(
            "Failed to open link in browser (ShellExecuteW code {code})."
        )));
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn open_allowlisted_external_url(url: &str) -> Result<(), AppError> {
    let repo = active_repo_url();
    let _approved = validate_external_url(url, repo.as_deref())?;
    Err(AppError::internal("Unsupported platform for ShellExecuteW"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlist_accepts_only_authorized_urls() {
        assert_eq!(
            validate_external_url(TELEGRAM_CHANNEL_URL, None).ok().as_deref(),
            Some(TELEGRAM_CHANNEL_URL)
        );
        assert_eq!(
            validate_external_url(WEBVIEW2_DOWNLOAD_URL, None).ok().as_deref(),
            Some(WEBVIEW2_DOWNLOAD_URL)
        );
        assert_eq!(
            validate_external_url(
                "https://github.com/example-org/reelfinch",
                Some("https://github.com/example-org/reelfinch")
            )
            .ok()
            .as_deref(),
            Some("https://github.com/example-org/reelfinch")
        );
        assert!(validate_external_url("javascript:alert(1)", None).is_err());
        assert!(validate_external_url("file:///C:/Windows/win.ini", None).is_err());
        assert!(validate_external_url("https://evil.example/", None).is_err());
        assert!(validate_external_url("https://github.com/evil/other", Some("https://github.com/example-org/reelfinch")).is_err());
        assert!(validate_external_url("http://t.me/ApkBlitz", None).is_err());
    }

    #[test]
    fn prompt_threshold_and_dismiss_rules() {
        assert!(!should_show_community_prompt(0, false, 5));
        assert!(!should_show_community_prompt(4, false, 5));
        assert!(should_show_community_prompt(5, false, 5));
        assert!(should_show_community_prompt(12, false, 5));
        assert!(!should_show_community_prompt(5, true, 5));
        assert!(!should_show_community_prompt(100, true, 5));
    }
}
