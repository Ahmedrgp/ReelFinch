use crate::error::{sanitize_sensitive_text, AppError};
use crate::portable::current_package_kind;
use crate::store::{atomic_write, now_ms, SETTINGS_VERSION};
use crate::tools::ToolPaths;
use crate::update_tx::{self, MAX_CORE_PACKAGE_BYTES};
use crate::updater::verify_update_payload;
use serde::{Deserialize, Deserializer, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(feature = "test-updater-overrides")]
use std::time::Duration;
use subtle::ConstantTimeEq;
use url::Url;
use zip::ZipArchive;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const EXPECTED_ARCH: &str = "x86_64";
pub const CURRENT_DATA_VERSION: u32 = SETTINGS_VERSION;
pub const UPDATE_SNOOZE_MS: u64 = 7 * 24 * 60 * 60 * 1000;
const MAX_MANIFEST_BYTES: usize = 256 * 1024;
const MAX_SIG_BYTES: usize = 16 * 1024;
const MAX_PACKAGE_BYTES: usize = 450 * 1024 * 1024;
const MAX_REDIRECTS: usize = 5;

const COMPILED_RELEASE_NOTES_JSON: &str =
    include_str!(concat!("../../release_notes/", env!("CARGO_PKG_VERSION"), ".json"));

/// Accept either a JSON string or a JSON array of strings (joining arrays with `\n`).
fn deserialize_notes_opt<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum RawNotes {
        Text(String),
        List(Vec<String>),
    }
    let opt = Option::<RawNotes>::deserialize(deserializer)?;
    Ok(match opt {
        None => None,
        Some(RawNotes::Text(s)) => {
            if s.trim().is_empty() { None } else { Some(s) }
        }
        Some(RawNotes::List(items)) => {
            let joined = items
                .into_iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            if joined.is_empty() { None } else { Some(joined) }
        }
    })
}

/// Compile-time embedded production update base URL (overridable at build time via env).
/// Must point to HTTPS hosting with `installer-latest.json` and `portable-latest.json`.
pub const PROD_UPDATE_BASE_URL: &str = match option_env!("REELFINCH_PROD_UPDATE_BASE_URL") {
    Some(v) => v,
    None => "",
};

/// Compile-time embedded production Minisign public key (empty until owner provisions real key).
pub const PROD_UPDATE_PUBKEY: &str = match option_env!("REELFINCH_PROD_UPDATE_PUBKEY") {
    Some(v) => v,
    None => "",
};

pub const TX_JOURNAL_FILE: &str = ".rf_update_tx.json";
pub const BACKUP_DIR_NAME: &str = ".rf_update_backup";
pub const PENDING_UPGRADE_VERIFY_FILE: &str = "pending_upgrade_verify.json";

/// Whether test/staging updater env overrides were compiled into this binary.
pub const fn test_overrides_enabled() -> bool {
    cfg!(feature = "test-updater-overrides")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppUpdateManifest {
    pub version: String,
    #[serde(alias = "channel")]
    pub package_kind: String,
    #[serde(default)]
    pub arch: String,
    #[serde(default)]
    pub size_bytes: u64,
    pub url: String,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub signature: Option<String>,
    #[serde(default)]
    pub min_compatible_data_version: Option<u32>,
    #[serde(default, deserialize_with = "deserialize_notes_opt")]
    pub notes: Option<String>,
    #[serde(default, deserialize_with = "deserialize_notes_opt")]
    pub notes_ar: Option<String>,
    #[serde(default, deserialize_with = "deserialize_notes_opt")]
    pub notes_en: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FullPackageRef {
    pub url: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub signature: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreToolsRequirements {
    #[serde(rename = "ffmpeg.exe", default)]
    pub ffmpeg_exe: String,
    #[serde(rename = "ffprobe.exe", default)]
    pub ffprobe_exe: String,
    #[serde(rename = "qjs.exe", default)]
    pub qjs_exe: String,
    #[serde(default)]
    pub yt_dlp_min_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreFullFallbacks {
    pub installer: FullPackageRef,
    pub portable: FullPackageRef,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreUpdateManifest {
    #[serde(default)]
    pub schema: u32,
    pub version: String,
    pub package_kind: String,
    #[serde(default)]
    pub arch: String,
    pub url: String,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub signature: String,
    #[serde(default)]
    pub min_compatible_data_version: Option<u32>,
    #[serde(default)]
    pub min_updater_version: Option<String>,
    pub tools: CoreToolsRequirements,
    pub full: CoreFullFallbacks,
    #[serde(default, deserialize_with = "deserialize_notes_opt")]
    pub notes: Option<String>,
    #[serde(default, deserialize_with = "deserialize_notes_opt")]
    pub notes_ar: Option<String>,
    #[serde(default, deserialize_with = "deserialize_notes_opt")]
    pub notes_en: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedUpdatePackage {
    pub selected_kind: String, // "core" | "installer" | "portable"
    pub url: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub signature: String,
    pub fallback_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WhatsNewPayload {
    pub version: String,
    pub notes_en: Vec<String>,
    pub notes_ar: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WhatsNewDecision {
    SeedOnly,
    Suppress,
    AlreadySeen,
    DeferUntilShown,
    ShowNow,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppUpdateProgress {
    pub bytes_downloaded: u64,
    pub total_bytes: Option<u64>,
    pub percent: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppUpdateStatus {
    pub current_version: String,
    pub package_kind: String,
    #[serde(default)]
    pub selected_package_kind: Option<String>,
    #[serde(default)]
    pub fallback_reason: Option<String>,
    #[serde(default)]
    pub update_stage: Option<String>,
    pub arch: String,
    pub status: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub artifact_size_bytes: Option<u64>,
    pub notes: Option<String>,
    pub notes_ar: Option<String>,
    pub notes_en: Option<String>,
    pub staged_path: Option<String>,
    pub staged_sha256: Option<String>,
    pub staged_signature: Option<String>,
    pub manifest_url: Option<String>,
    pub download_url: Option<String>,
    pub progress: Option<AppUpdateProgress>,
    pub last_checked_at_ms: Option<u64>,
    pub next_check_backoff_secs: Option<u64>,
    pub consecutive_failures: u32,
    pub metered_connection: bool,
    pub active_work_deferred: bool,
    pub deferred_version: Option<String>,
    #[serde(default)]
    pub snoozed_until_ms: Option<u64>,
    #[serde(default)]
    pub is_snoozed: bool,
    #[serde(default)]
    pub should_auto_prompt: bool,
    #[serde(default)]
    pub rollback_restored_version: Option<String>,
    #[serde(default)]
    pub whats_new_version: Option<String>,
    #[serde(default)]
    pub whats_new_deferred: bool,
    pub just_updated_to: Option<String>,
    pub test_overrides_active: bool,
    pub last_message: Option<String>,
    pub error_code: Option<String>,
}

impl AppUpdateStatus {
    pub fn initial(package_kind: &str) -> Self {
        let manifest_url = resolve_app_update_url(package_kind).ok().flatten();
        let configured = manifest_url.is_some() && resolve_trusted_pubkey().is_ok();
        Self {
            current_version: APP_VERSION.to_string(),
            package_kind: package_kind.to_string(),
            selected_package_kind: None,
            fallback_reason: None,
            update_stage: None,
            arch: EXPECTED_ARCH.to_string(),
            status: if configured || manifest_url.is_some() {
                "idle"
            } else {
                "unconfigured"
            }
            .to_string(),
            latest_version: None,
            update_available: false,
            artifact_size_bytes: None,
            notes: None,
            notes_ar: None,
            notes_en: None,
            staged_path: None,
            staged_sha256: None,
            staged_signature: None,
            manifest_url,
            download_url: None,
            progress: None,
            last_checked_at_ms: None,
            next_check_backoff_secs: None,
            consecutive_failures: 0,
            metered_connection: is_connection_metered(),
            active_work_deferred: false,
            deferred_version: None,
            snoozed_until_ms: None,
            is_snoozed: false,
            should_auto_prompt: false,
            rollback_restored_version: None,
            whats_new_version: None,
            whats_new_deferred: false,
            just_updated_to: None,
            test_overrides_active: test_overrides_enabled(),
            last_message: None,
            error_code: None,
        }
    }
}

/// Clamp any persisted snooze timestamp into `[now, now + 7 days]`, returning `None` if expired.
pub fn clamp_snooze_until(saved_until: Option<u64>, current_ms: u64) -> Option<u64> {
    let raw = saved_until?;
    if raw <= current_ms {
        return None;
    }
    let max_until = current_ms.saturating_add(UPDATE_SNOOZE_MS);
    Some(raw.min(max_until))
}

pub fn is_update_snoozed(saved_until: Option<u64>, current_ms: u64) -> bool {
    clamp_snooze_until(saved_until, current_ms).is_some()
}

/// Pure display gate checking all 6 conditions before auto-opening `UpdateDialog`.
#[allow(clippy::too_many_arguments)]
pub fn should_auto_show_update_dialog(
    update_available: bool,
    auto_check_enabled: bool,
    skip_metered: bool,
    is_metered: bool,
    window_visible: bool,
    other_modal_open: bool,
    fullscreen_busy: bool,
    snoozed_until_ms: Option<u64>,
    current_ms: u64,
) -> bool {
    update_available
        && auto_check_enabled
        && !(skip_metered && is_metered)
        && window_visible
        && !other_modal_open
        && !fullscreen_busy
        && !is_update_snoozed(snoozed_until_ms, current_ms)
}

/// Pure state machine deciding whether to display offline-compiled What's New notes.
pub fn evaluate_whats_new_on_launch(
    last_seen: Option<&str>,
    current_version: &str,
    is_fresh_install: bool,
    rolled_back: bool,
    started_minimized: bool,
) -> WhatsNewDecision {
    if is_fresh_install {
        return WhatsNewDecision::SeedOnly;
    }
    if rolled_back {
        return WhatsNewDecision::Suppress;
    }
    if last_seen.map(str::trim) == Some(current_version.trim()) {
        return WhatsNewDecision::AlreadySeen;
    }
    if started_minimized {
        return WhatsNewDecision::DeferUntilShown;
    }
    WhatsNewDecision::ShowNow
}

/// Offline-compiled release notes matching `CARGO_PKG_VERSION`.
pub fn get_compiled_whats_new() -> WhatsNewPayload {
    serde_json::from_str::<WhatsNewPayload>(COMPILED_RELEASE_NOTES_JSON).unwrap_or_else(|_| {
        WhatsNewPayload {
            version: APP_VERSION.to_string(),
            notes_en: Vec::new(),
            notes_ar: Vec::new(),
        }
    })
}

/// Parse dotted version tokens (handles both SemVer `1.0.1` and yt-dlp dates `2026.12.12`).
pub fn is_dotted_version_at_least(current: &str, min_required: &str) -> bool {
    fn parse_parts(v: &str) -> Option<Vec<u64>> {
        let clean = v.trim().trim_start_matches(['v', 'V']);
        let core = clean.split(['-', ' ']).next().unwrap_or(clean);
        let parts: Vec<u64> = core
            .split('.')
            .map(|p| p.parse::<u64>().ok())
            .collect::<Option<Vec<_>>>()?;
        if parts.is_empty() { None } else { Some(parts) }
    }
    let Some(cur) = parse_parts(current) else {
        return false;
    };
    let Some(req) = parse_parts(min_required) else {
        return true;
    };
    let max_len = cur.len().max(req.len());
    for i in 0..max_len {
        let a = cur.get(i).copied().unwrap_or(0);
        let b = req.get(i).copied().unwrap_or(0);
        if a != b {
            return a > b;
        }
    }
    true
}

fn sha256_file_hex(path: &Path) -> Result<String, AppError> {
    let bytes = fs::read(path)
        .map_err(|e| AppError::io(format!("Failed reading {}: {e}", path.display())))?;
    Ok(sha256_hex(&bytes))
}

fn resolve_tool_file(exe_dir: &Path, filename: &str, fallback: &Option<PathBuf>) -> Option<PathBuf> {
    let direct = exe_dir.join("binaries").join(filename);
    if direct.is_file() {
        return Some(direct);
    }
    fallback.clone().filter(|p| p.is_file())
}

/// Choose the ~6.3 MB core ZIP when every required tool & minimum version matches;
/// otherwise automatically fall back to the mode-appropriate full package with its real size.
pub fn select_core_or_full_package(
    manifest: &CoreUpdateManifest,
    install_mode: &str,
    exe_dir: &Path,
    tools: &ToolPaths,
    yt_dlp_version_override: Option<&str>,
) -> Result<SelectedUpdatePackage, AppError> {
    if manifest.schema != 1 {
        return Err(AppError::verification(format!(
            "rejected: unsupported core manifest schema {}.",
            manifest.schema
        )));
    }
    if manifest.arch.trim().to_ascii_lowercase() != EXPECTED_ARCH {
        return Err(AppError::security(format!(
            "rejected: architecture mismatch (expected '{EXPECTED_ARCH}', got '{}').",
            manifest.arch
        )));
    }
    if let Some(min_dv) = manifest.min_compatible_data_version {
        if min_dv > CURRENT_DATA_VERSION {
            return Err(AppError::verification(format!(
                "rejected: update requires data schema v{min_dv}, current app schema is v{CURRENT_DATA_VERSION}."
            )));
        }
    }

    let make_full = |reason: String| -> Result<SelectedUpdatePackage, AppError> {
        let (kind, ref_pkg) = if install_mode.eq_ignore_ascii_case("portable") {
            ("portable", &manifest.full.portable)
        } else {
            ("installer", &manifest.full.installer)
        };
        if ref_pkg.size_bytes == 0 || ref_pkg.size_bytes > MAX_PACKAGE_BYTES as u64 {
            return Err(AppError::verification(format!(
                "rejected: invalid full fallback size_bytes ({}) for {kind}.",
                ref_pkg.size_bytes
            )));
        }
        let parsed = Url::parse(&ref_pkg.url)
            .map_err(|_| AppError::security("Malformed full fallback URL."))?;
        validate_url_scheme_policy(&parsed)?;
        if ref_pkg.sha256.trim().len() != 64
            || !ref_pkg.sha256.trim().bytes().all(|b| b.is_ascii_hexdigit())
            || ref_pkg.signature.trim().is_empty()
        {
            return Err(AppError::verification(
                "rejected: full fallback manifest entry is missing sha256 or signature.",
            ));
        }
        Ok(SelectedUpdatePackage {
            selected_kind: kind.to_string(),
            url: ref_pkg.url.clone(),
            size_bytes: ref_pkg.size_bytes,
            sha256: ref_pkg.sha256.trim().to_ascii_lowercase(),
            signature: ref_pkg.signature.trim().to_string(),
            fallback_reason: Some(reason),
        })
    };

    if let Some(ref min_upd) = manifest.min_updater_version {
        if !min_upd.trim().is_empty() && !is_dotted_version_at_least(APP_VERSION, min_upd) {
            return make_full(format!("updater_older_than:{min_upd}"));
        }
    }

    let tool_checks = [
        ("ffmpeg.exe", &manifest.tools.ffmpeg_exe, &tools.ffmpeg),
        ("ffprobe.exe", &manifest.tools.ffprobe_exe, &tools.ffprobe),
        ("qjs.exe", &manifest.tools.qjs_exe, &tools.quickjs),
    ];
    for (name, expected_sha, fallback_path) in tool_checks {
        let want = expected_sha.trim().to_ascii_lowercase();
        if want.is_empty() {
            continue;
        }
        let Some(tool_path) = resolve_tool_file(exe_dir, name, fallback_path) else {
            return make_full(format!("tool_missing:{name}"));
        };
        let actual_sha = match sha256_file_hex(&tool_path) {
            Ok(h) => h,
            Err(_) => return make_full(format!("tool_unreadable:{name}")),
        };
        if actual_sha != want {
            return make_full(format!("tool_hash_mismatch:{name}"));
        }
    }

    if !manifest.tools.yt_dlp_min_version.trim().is_empty() {
        let discovered_ver = yt_dlp_version_override
            .map(str::to_string)
            .or_else(|| {
                let yt_path = resolve_tool_file(exe_dir, "yt-dlp.exe", &tools.yt_dlp)?;
                let mut cmd = std::process::Command::new(yt_path);
                cmd.arg("--version");
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    cmd.creation_flags(0x0800_0000);
                }
                let out = cmd.output().ok()?;
                if !out.status.success() {
                    return None;
                }
                Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
            });
        match discovered_ver {
            Some(ref v) if is_dotted_version_at_least(v, &manifest.tools.yt_dlp_min_version) => {}
            Some(v) => return make_full(format!("yt_dlp_outdated:{v}")),
            None => return make_full("tool_missing:yt-dlp.exe".to_string()),
        }
    }

    // Core package itself must obey the 8 MB hard limit.
    if manifest.size_bytes == 0 || manifest.size_bytes > MAX_CORE_PACKAGE_BYTES {
        return Err(AppError::verification(format!(
            "rejected: core package size_bytes ({}) exceeds 8 MB limit ({MAX_CORE_PACKAGE_BYTES}).",
            manifest.size_bytes
        )));
    }
    let parsed_core = Url::parse(&manifest.url)
        .map_err(|_| AppError::security("Malformed core update URL."))?;
    validate_url_scheme_policy(&parsed_core)?;
    if manifest.sha256.trim().len() != 64
        || !manifest.sha256.trim().bytes().all(|b| b.is_ascii_hexdigit())
        || manifest.signature.trim().is_empty()
    {
        return Err(AppError::verification(
            "rejected: core manifest is missing sha256 or signature.",
        ));
    }

    Ok(SelectedUpdatePackage {
        selected_kind: "core".to_string(),
        url: manifest.url.clone(),
        size_bytes: manifest.size_bytes,
        sha256: manifest.sha256.trim().to_ascii_lowercase(),
        signature: manifest.signature.trim().to_string(),
        fallback_reason: None,
    })
}

/// Compute exponential backoff delay (seconds) after network check failures:
/// 15m -> 1h -> 4h -> 24h (capped).
pub fn compute_backoff_secs(consecutive_failures: u32) -> u64 {
    match consecutive_failures {
        0 => 4 * 60 * 60,
        1 => 15 * 60,
        2 => 60 * 60,
        3 => 4 * 60 * 60,
        _ => 24 * 60 * 60,
    }
}

/// Resolve the update manifest URL for the current package kind.
/// Production builds use ONLY compile-time embedded HTTPS endpoints and ignore env vars.
#[cfg(feature = "test-updater-overrides")]
pub fn resolve_app_update_url(package_kind: &str) -> Result<Option<String>, AppError> {
    if let Ok(raw) = std::env::var("REELFINCH_APP_UPDATE_URL") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            let parsed = Url::parse(trimmed)
                .map_err(|_| AppError::invalid_input("Invalid REELFINCH_APP_UPDATE_URL."))?;
            validate_url_scheme_policy(&parsed)?;
            return Ok(Some(trimmed.to_string()));
        }
    }
    resolve_prod_update_url(package_kind)
}

#[cfg(not(feature = "test-updater-overrides"))]
pub fn resolve_app_update_url(package_kind: &str) -> Result<Option<String>, AppError> {
    resolve_prod_update_url(package_kind)
}

fn resolve_prod_update_url(_package_kind: &str) -> Result<Option<String>, AppError> {
    let base = PROD_UPDATE_BASE_URL.trim().trim_end_matches('/');
    if base.is_empty() {
        return Ok(None);
    }
    let full = format!("{base}/core-latest.json");
    let parsed =
        Url::parse(&full).map_err(|_| AppError::security("Invalid embedded update endpoint."))?;
    if parsed.scheme() != "https" {
        return Err(AppError::security(
            "Production app update endpoint must use HTTPS.",
        ));
    }
    Ok(Some(full))
}

/// Resolve trusted Minisign public key.
/// Production builds use ONLY the compile-time embedded key and ignore env vars.
#[cfg(feature = "test-updater-overrides")]
pub fn resolve_trusted_pubkey() -> Result<String, AppError> {
    if let Ok(path_raw) = std::env::var("REELFINCH_APP_UPDATE_PUBKEY_FILE") {
        let trimmed = path_raw.trim();
        if !trimmed.is_empty() {
            let content = fs::read_to_string(trimmed).map_err(|e| {
                AppError::verification(format!("Cannot read trusted public key file: {e}"))
            })?;
            let pk = content.trim().to_string();
            if pk.is_empty() {
                return Err(AppError::verification("Trusted public key file is empty."));
            }
            return Ok(pk);
        }
    }
    resolve_prod_trusted_pubkey()
}

#[cfg(not(feature = "test-updater-overrides"))]
pub fn resolve_trusted_pubkey() -> Result<String, AppError> {
    resolve_prod_trusted_pubkey()
}

fn resolve_prod_trusted_pubkey() -> Result<String, AppError> {
    let pk = PROD_UPDATE_PUBKEY.trim();
    if pk.is_empty() {
        return Err(AppError::verification(
            "No production app update public key is embedded in this build.",
        ));
    }
    Ok(pk.to_string())
}

/// Validate URL scheme according to build profile.
/// Production builds strictly require HTTPS. Test/staging builds also allow loopback HTTP.
pub fn validate_url_scheme_policy(parsed: &Url) -> Result<(), AppError> {
    let scheme = parsed.scheme();
    if scheme == "https" {
        return Ok(());
    }
    #[cfg(feature = "test-updater-overrides")]
    {
        let host = parsed.host_str().unwrap_or("");
        if scheme == "http" && (host == "127.0.0.1" || host == "localhost") {
            return Ok(());
        }
    }
    Err(AppError::security(
        "rejected: app update URLs must use HTTPS in production builds.",
    ))
}

/// Reject HTTPS -> HTTP redirect downgrades unconditionally.
pub fn validate_redirect_target(from: &Url, to: &Url) -> Result<(), AppError> {
    if from.scheme() == "https" && to.scheme() != "https" {
        return Err(AppError::security(
            "rejected: insecure redirect downgrade from HTTPS to non-HTTPS.",
        ));
    }
    validate_url_scheme_policy(to)
}

/// Strict metered-connection check (real Windows API, with staging test override gated).
pub fn is_connection_metered() -> bool {
    #[cfg(feature = "test-updater-overrides")]
    {
        if let Ok(raw) = std::env::var("REELFINCH_METERED_OVERRIDE") {
            let low = raw.trim().to_ascii_lowercase();
            if low == "1" || low == "true" || low == "metered" {
                return true;
            }
            if low == "0" || low == "false" || low == "unmetered" {
                return false;
            }
        }
    }
    detect_windows_metered_connection()
}

#[cfg(windows)]
fn detect_windows_metered_connection() -> bool {
    #[repr(C)]
    struct NlNetworkConnectivityHint {
        connectivity_level: i32,
        connectivity_cost: i32,
        approaching_data_limit: u8,
        over_data_limit: u8,
        roaming: u8,
    }
    #[link(name = "iphlpapi")]
    extern "system" {
        fn GetNetworkConnectivityHint(hint: *mut NlNetworkConnectivityHint) -> u32;
    }
    const COST_FIXED: i32 = 2;
    const COST_VARIABLE: i32 = 3;
    let mut hint = NlNetworkConnectivityHint {
        connectivity_level: 0,
        connectivity_cost: 0,
        approaching_data_limit: 0,
        over_data_limit: 0,
        roaming: 0,
    };
    let rc = unsafe { GetNetworkConnectivityHint(&mut hint) };
    if rc != 0 {
        return false;
    }
    hint.connectivity_cost == COST_FIXED
        || hint.connectivity_cost == COST_VARIABLE
        || hint.approaching_data_limit != 0
        || hint.over_data_limit != 0
        || hint.roaming != 0
}

#[cfg(not(windows))]
fn detect_windows_metered_connection() -> bool {
    false
}

/// Enforce strict cross-package isolation: Portable rejects Installer updates and vice versa.
pub fn validate_manifest_package_kind(
    manifest: &AppUpdateManifest,
    expected_kind: &str,
) -> Result<(), AppError> {
    let want = expected_kind.trim().to_ascii_lowercase();
    let got = manifest.package_kind.trim().to_ascii_lowercase();
    if got != want {
        return Err(AppError::security(format!(
            "rejected: cross-package mismatch (expected '{want}' update, manifest is '{got}')."
        )));
    }
    let url_low = manifest.url.to_ascii_lowercase();
    let path_only = url_low.split('?').next().unwrap_or(&url_low);
    if want == "portable" && path_only.ends_with(".exe") {
        return Err(AppError::security(
            "rejected: Portable Lite cannot accept an installer .exe update.",
        ));
    }
    if want == "installer" && path_only.ends_with(".zip") {
        return Err(AppError::security(
            "rejected: Installed ReelFinch cannot accept a portable .zip update.",
        ));
    }
    Ok(())
}

/// Strictly validate manifest architecture, size, version (replay rejection),
/// SHA-256 presence, signature presence, and data schema compatibility.
pub fn validate_manifest_bindings(
    manifest: &AppUpdateManifest,
    expected_kind: &str,
    current_version: &str,
    require_newer: bool,
) -> Result<(), AppError> {
    validate_manifest_package_kind(manifest, expected_kind)?;

    let arch = manifest.arch.trim().to_ascii_lowercase();
    if arch != EXPECTED_ARCH {
        return Err(AppError::security(format!(
            "rejected: architecture mismatch (expected '{EXPECTED_ARCH}', got '{arch}')."
        )));
    }

    if require_newer && !is_version_newer(current_version, &manifest.version) {
        return Err(AppError::security(format!(
            "rejected: version replay/downgrade blocked (current={current_version}, candidate={}).",
            manifest.version
        )));
    }

    if manifest.size_bytes == 0 || manifest.size_bytes > MAX_PACKAGE_BYTES as u64 {
        return Err(AppError::verification(format!(
            "rejected: invalid artifact size_bytes ({}).",
            manifest.size_bytes
        )));
    }

    if let Some(min_dv) = manifest.min_compatible_data_version {
        if min_dv > CURRENT_DATA_VERSION {
            return Err(AppError::verification(format!(
                "rejected: update requires data schema v{min_dv}, current app schema is v{CURRENT_DATA_VERSION}."
            )));
        }
    }

    let sha = manifest
        .sha256
        .as_deref()
        .map(str::trim)
        .unwrap_or("");
    if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(AppError::verification(
            "rejected: manifest sha256 is missing or malformed.",
        ));
    }

    let sig = manifest
        .signature
        .as_deref()
        .map(str::trim)
        .unwrap_or("");
    if sig.is_empty() {
        return Err(AppError::verification(
            "rejected: update manifest signature is missing.",
        ));
    }

    let dl_parsed = Url::parse(&manifest.url)
        .map_err(|_| AppError::security("Malformed update download URL."))?;
    validate_url_scheme_policy(&dl_parsed)?;
    Ok(())
}

/// Parse dotted semver `MAJOR.MINOR.PATCH` and verify candidate > current.
pub fn is_version_newer(current: &str, candidate: &str) -> bool {
    fn parse(v: &str) -> Option<(u64, u64, u64)> {
        let clean = v.trim().trim_start_matches(['v', 'V']);
        let core = clean.split('-').next().unwrap_or(clean);
        let mut parts = core.split('.');
        let maj = parts.next()?.parse::<u64>().ok()?;
        let min = parts.next()?.parse::<u64>().ok()?;
        let pat = parts.next()?.parse::<u64>().ok()?;
        Some((maj, min, pat))
    }
    match (parse(current), parse(candidate)) {
        (Some(c), Some(cand)) => cand > c,
        _ => false,
    }
}

pub fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

pub fn sha256_verify_hex(data: &[u8], expected_hex: &str) -> Result<(), AppError> {
    let clean = expected_hex.trim().to_ascii_lowercase();
    if clean.len() != 64 || !clean.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(AppError::verification(
            "Malformed SHA-256 digest in update manifest.",
        ));
    }
    let mut expected = [0u8; 32];
    for i in 0..32 {
        expected[i] = u8::from_str_radix(&clean[i * 2..i * 2 + 2], 16)
            .map_err(|_| AppError::verification("Invalid SHA-256 hex."))?;
    }
    let actual = Sha256::digest(data);
    if !bool::from(actual.as_slice().ct_eq(&expected)) {
        return Err(AppError::verification("rejected: package SHA-256 mismatch."));
    }
    Ok(())
}

pub fn get_app_update_status() -> AppUpdateStatus {
    AppUpdateStatus::initial(current_package_kind())
}

/// Derive detached signature URL for a manifest JSON URL (`<base>.json.sig`).
pub fn manifest_signature_url(manifest_url: &str) -> String {
    if let Some((base, query)) = manifest_url.split_once('?') {
        format!("{base}.sig?{query}")
    } else {
        format!("{manifest_url}.sig")
    }
}

/// Any verified manifest fetched from the server (either unified `core` or legacy single-channel).
#[derive(Debug, Clone)]
pub enum FetchedUpdateManifest {
    Core(CoreUpdateManifest),
    Legacy(AppUpdateManifest),
}

fn fetch_and_verify_manifest_bytes(
    manifest_url: &str,
    trusted_pubkey: &str,
    cancel: Option<&AtomicBool>,
) -> Result<FetchedUpdateManifest, AppError> {
    let manifest_bytes = fetch_url_bytes(manifest_url, MAX_MANIFEST_BYTES, cancel, None)?;
    let sig_url = manifest_signature_url(manifest_url);
    let sig_bytes = fetch_url_bytes(&sig_url, MAX_SIG_BYTES, cancel, None).map_err(|e| {
        AppError::verification(format!(
            "rejected: manifest signature file unavailable ({}): {}",
            sig_url, e.message
        ))
    })?;
    let sig_text = String::from_utf8(sig_bytes)
        .map_err(|_| AppError::verification("rejected: manifest signature is not valid UTF-8."))?;
    verify_update_payload(trusted_pubkey, Some(sig_text.trim()), &manifest_bytes).map_err(|e| {
        AppError::verification(format!("rejected: manifest signature invalid: {}", e.message))
    })?;

    let trimmed = manifest_bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&manifest_bytes);
    let val: serde_json::Value = serde_json::from_slice(trimmed)
        .map_err(|e| AppError::verification(format!("Invalid app update manifest JSON: {e}")))?;
    let kind = val
        .get("package_kind")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if kind == "core" {
        let m: CoreUpdateManifest = serde_json::from_value(val)
            .map_err(|e| AppError::verification(format!("Invalid core update manifest JSON: {e}")))?;
        Ok(FetchedUpdateManifest::Core(m))
    } else {
        let m: AppUpdateManifest = serde_json::from_value(val)
            .map_err(|e| AppError::verification(format!("Invalid app update manifest JSON: {e}")))?;
        Ok(FetchedUpdateManifest::Legacy(m))
    }
}

/// Check signed update manifest for the current package channel.
pub fn check_app_update(package_kind: &str) -> Result<AppUpdateStatus, AppError> {
    let tools = ToolPaths::discover();
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    check_app_update_with_tools(package_kind, &exe_dir, &tools)
}

pub fn check_app_update_with_tools(
    package_kind: &str,
    exe_dir: &Path,
    tools: &ToolPaths,
) -> Result<AppUpdateStatus, AppError> {
    let Some(manifest_url) = resolve_app_update_url(package_kind)? else {
        let mut st = AppUpdateStatus::initial(package_kind);
        st.status = "unconfigured".to_string();
        st.last_message = Some(
            "Production HTTPS update endpoint is not configured in this build.".to_string(),
        );
        return Ok(st);
    };
    let pubkey = resolve_trusted_pubkey()?;
    check_app_update_with_override_and_tools(&manifest_url, package_kind, &pubkey, exe_dir, tools)
}

pub fn check_app_update_with_override(
    manifest_url: &str,
    package_kind: &str,
    trusted_pubkey: &str,
) -> Result<AppUpdateStatus, AppError> {
    let tools = ToolPaths::discover();
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    check_app_update_with_override_and_tools(manifest_url, package_kind, trusted_pubkey, &exe_dir, &tools)
}

pub fn check_app_update_with_override_and_tools(
    manifest_url: &str,
    package_kind: &str,
    trusted_pubkey: &str,
    exe_dir: &Path,
    tools: &ToolPaths,
) -> Result<AppUpdateStatus, AppError> {
    let parsed = Url::parse(manifest_url)
        .map_err(|_| AppError::invalid_input("Malformed update manifest URL."))?;
    validate_url_scheme_policy(&parsed)?;

    let fetched = fetch_and_verify_manifest_bytes(manifest_url, trusted_pubkey, None)?;
    let mut st = AppUpdateStatus::initial(package_kind);
    st.manifest_url = Some(manifest_url.to_string());
    st.last_checked_at_ms = Some(now_ms());
    st.next_check_backoff_secs = Some(compute_backoff_secs(0));

    match fetched {
        FetchedUpdateManifest::Core(core_m) => {
            let selected = select_core_or_full_package(&core_m, package_kind, exe_dir, tools, None)?;
            let newer = is_version_newer(APP_VERSION, &core_m.version);
            st.download_url = Some(selected.url.clone());
            st.latest_version = Some(core_m.version.clone());
            st.update_available = newer;
            st.selected_package_kind = Some(selected.selected_kind.clone());
            st.fallback_reason = selected.fallback_reason.clone();
            st.artifact_size_bytes = Some(selected.size_bytes);
            st.notes = core_m.notes.clone();
            st.notes_ar = core_m.notes_ar.clone();
            st.notes_en = core_m.notes_en.clone();
            st.status = if newer { "available" } else { "up_to_date" }.to_string();
            st.last_message = Some(if newer {
                format!(
                    "Signed {} update {} ({} bytes) is available.",
                    selected.selected_kind, core_m.version, selected.size_bytes
                )
            } else {
                format!("ReelFinch {} is up to date.", APP_VERSION)
            });
        }
        FetchedUpdateManifest::Legacy(manifest) => {
            validate_manifest_bindings(&manifest, package_kind, APP_VERSION, false)?;
            let newer = is_version_newer(APP_VERSION, &manifest.version);
            st.download_url = Some(manifest.url.clone());
            st.latest_version = Some(manifest.version.clone());
            st.update_available = newer;
            st.selected_package_kind = Some(manifest.package_kind.clone());
            st.fallback_reason = None;
            st.artifact_size_bytes = Some(manifest.size_bytes);
            st.notes = manifest.notes.clone();
            st.notes_ar = manifest.notes_ar.clone();
            st.notes_en = manifest.notes_en.clone();
            st.status = if newer { "available" } else { "up_to_date" }.to_string();
            st.last_message = Some(if newer {
                format!(
                    "Signed {} update {} ({} bytes) is available.",
                    package_kind, manifest.version, manifest.size_bytes
                )
            } else {
                format!("ReelFinch {} is up to date.", APP_VERSION)
            });
        }
    }
    Ok(st)
}

/// Download, strictly validate manifest + bindings + exact byte length + SHA-256 + Minisign signature,
/// and stage the verified artifact into `<staging_dir>` without mutating running binaries.
pub fn download_and_verify_app_update(
    manifest_url_opt: Option<&str>,
    package_kind: &str,
    trusted_pubkey_override: Option<&str>,
    staging_dir: &Path,
) -> Result<AppUpdateStatus, AppError> {
    download_and_verify_app_update_with_progress(
        manifest_url_opt,
        package_kind,
        trusted_pubkey_override,
        staging_dir,
        None,
        None,
    )
}

#[allow(clippy::type_complexity)]
pub fn download_and_verify_app_update_with_progress(
    manifest_url_opt: Option<&str>,
    package_kind: &str,
    trusted_pubkey_override: Option<&str>,
    staging_dir: &Path,
    cancel: Option<&AtomicBool>,
    progress_cb: Option<&(dyn Fn(u64, Option<u64>) + Send + Sync)>,
) -> Result<AppUpdateStatus, AppError> {
    let tools = ToolPaths::discover();
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    download_and_verify_app_update_full(
        manifest_url_opt,
        package_kind,
        trusted_pubkey_override,
        staging_dir,
        &exe_dir,
        &tools,
        cancel,
        progress_cb,
        None,
    )
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn download_and_verify_app_update_full(
    manifest_url_opt: Option<&str>,
    package_kind: &str,
    trusted_pubkey_override: Option<&str>,
    staging_dir: &Path,
    exe_dir: &Path,
    tools: &ToolPaths,
    cancel: Option<&AtomicBool>,
    progress_cb: Option<&(dyn Fn(u64, Option<u64>) + Send + Sync)>,
    stage_cb: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<AppUpdateStatus, AppError> {
    let notify_stage = |stage: &str| {
        if let Some(cb) = stage_cb {
            cb(stage);
        }
    };

    let manifest_url = match manifest_url_opt.map(str::trim).filter(|s| !s.is_empty()) {
        Some(u) => {
            let parsed = Url::parse(u)
                .map_err(|_| AppError::invalid_input("Malformed update manifest URL."))?;
            validate_url_scheme_policy(&parsed)?;
            #[cfg(not(feature = "test-updater-overrides"))]
            {
                let expected = resolve_prod_update_url(package_kind)?.ok_or_else(|| {
                    AppError::security("Production update endpoint is not configured.")
                })?;
                if u != expected {
                    return Err(AppError::security(
                        "rejected: custom manifest URL overrides are disabled in production builds.",
                    ));
                }
            }
            u.to_string()
        }
        None => resolve_app_update_url(package_kind)?
            .ok_or_else(|| AppError::verification("Signed update endpoint is not configured."))?,
    };

    let pubkey = match trusted_pubkey_override.map(str::trim).filter(|s| !s.is_empty()) {
        Some(pk) => {
            #[cfg(not(feature = "test-updater-overrides"))]
            {
                let _ = pk;
                return Err(AppError::security(
                    "rejected: public key overrides are disabled in production builds.",
                ));
            }
            #[cfg(feature = "test-updater-overrides")]
            {
                pk.to_string()
            }
        }
        None => resolve_trusted_pubkey()?,
    };

    // 1. Fetch & cryptographically verify detached manifest signature BEFORE trusting any field.
    let fetched = fetch_and_verify_manifest_bytes(&manifest_url, &pubkey, cancel)?;

    let (
        version,
        selected_kind,
        fallback_reason,
        download_url,
        expected_size,
        expected_sha,
        expected_sig,
        notes,
        notes_ar,
        notes_en,
    ) = match fetched {
        FetchedUpdateManifest::Core(core_m) => {
            if !is_version_newer(APP_VERSION, &core_m.version) {
                return Err(AppError::security(format!(
                    "rejected: version replay/downgrade blocked (current={APP_VERSION}, candidate={}).",
                    core_m.version
                )));
            }
            let sel = select_core_or_full_package(&core_m, package_kind, exe_dir, tools, None)?;
            (
                core_m.version,
                sel.selected_kind,
                sel.fallback_reason,
                sel.url,
                sel.size_bytes,
                sel.sha256,
                sel.signature,
                core_m.notes,
                core_m.notes_ar,
                core_m.notes_en,
            )
        }
        FetchedUpdateManifest::Legacy(m) => {
            validate_manifest_bindings(&m, package_kind, APP_VERSION, true)?;
            (
                m.version,
                m.package_kind,
                None,
                m.url,
                m.size_bytes,
                m.sha256.unwrap_or_default(),
                m.signature.unwrap_or_default(),
                m.notes,
                m.notes_ar,
                m.notes_en,
            )
        }
    };

    // 2. Download payload with streaming progress & cancellation.
    notify_stage("downloading");
    let max_cap = if selected_kind == "core" {
        MAX_CORE_PACKAGE_BYTES as usize
    } else {
        MAX_PACKAGE_BYTES
    };
    let payload = fetch_url_bytes(&download_url, max_cap, cancel, progress_cb)?;

    if cancel.map(|c| c.load(Ordering::Acquire)).unwrap_or(false) {
        return Err(AppError::new("update_cancelled", "Update download cancelled."));
    }

    // 3. Exact byte length check, constant-time SHA-256 & Minisign signature check.
    notify_stage("checking_signature");
    if payload.len() as u64 != expected_size {
        return Err(AppError::verification(format!(
            "rejected: download size mismatch (expected {expected_size} bytes, got {} bytes).",
            payload.len()
        )));
    }
    sha256_verify_hex(&payload, &expected_sha)?;
    verify_update_payload(&pubkey, Some(expected_sig.as_str()), &payload)?;

    if cancel.map(|c| c.load(Ordering::Acquire)).unwrap_or(false) {
        return Err(AppError::new("update_cancelled", "Update download cancelled."));
    }

    // 4. Stage verified artifact (and extract + verify core ZIP against strict allow-list + rf_manifest.json).
    notify_stage("preparing");
    fs::create_dir_all(staging_dir)
        .map_err(|e| AppError::io(format!("Create app update staging dir failed: {e}")))?;
    let ext = if selected_kind == "installer" { "exe" } else { "zip" };
    let safe_ver: String = version
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '_' || *c == '-')
        .collect();
    let staged_file = staging_dir.join(format!("ReelFinch_{safe_ver}_{selected_kind}.{ext}"));
    atomic_write(&staged_file, &payload)?;

    if selected_kind == "core" {
        let extracted_dir = staging_dir.join("extracted");
        let space_target = if exe_dir.exists() { exe_dir } else { staging_dir };
        if let Err(e) = update_tx::stage_core_zip_verified(&staged_file, &extracted_dir, space_target) {
            let _ = fs::remove_file(&staged_file);
            let _ = fs::remove_dir_all(&extracted_dir);
            return Err(e);
        }
    }

    let mut st = AppUpdateStatus::initial(package_kind);
    st.status = "verified_staged".to_string();
    st.update_stage = None;
    st.selected_package_kind = Some(selected_kind.clone());
    st.fallback_reason = fallback_reason;
    st.latest_version = Some(version.clone());
    st.update_available = true;
    st.artifact_size_bytes = Some(expected_size);
    st.notes = notes;
    st.notes_ar = notes_ar;
    st.notes_en = notes_en;
    st.staged_path = Some(staged_file.to_string_lossy().to_string());
    st.staged_sha256 = Some(expected_sha.to_ascii_lowercase());
    st.staged_signature = Some(expected_sig);
    st.manifest_url = Some(manifest_url);
    st.download_url = Some(download_url);
    st.progress = Some(AppUpdateProgress {
        bytes_downloaded: expected_size,
        total_bytes: Some(expected_size),
        percent: 100.0,
    });
    st.last_checked_at_ms = Some(now_ms());
    st.last_message = Some(format!(
        "Verified Minisign signature and SHA-256 for {selected_kind} {version} and staged cleanly."
    ));
    Ok(st)
}

/// Immediately re-verify a staged update artifact before apply/launch.
pub fn reverify_staged_artifact(
    staged_path: &Path,
    expected_sha256: &str,
    expected_sig: &str,
    expected_size: Option<u64>,
    trusted_pubkey: &str,
) -> Result<(), AppError> {
    let bytes = fs::read(staged_path)
        .map_err(|e| AppError::io(format!("Cannot read staged update package: {e}")))?;
    if let Some(sz) = expected_size {
        if bytes.len() as u64 != sz {
            return Err(AppError::verification(format!(
                "rejected: staged package size mismatch (expected {sz}, got {}).",
                bytes.len()
            )));
        }
    }
    sha256_verify_hex(&bytes, expected_sha256)?;
    verify_update_payload(trusted_pubkey, Some(expected_sig), &bytes)
}

// ---------- Post-Restart Upgrade Health Marker ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingUpgradeMarker {
    pub from_version: String,
    pub to_version: String,
    pub package_kind: String,
    pub min_compatible_data_version: u32,
    pub created_at_ms: u64,
}

pub fn write_pending_upgrade_marker(
    data_dir: &Path,
    to_version: &str,
    package_kind: &str,
) -> Result<PathBuf, AppError> {
    let marker = PendingUpgradeMarker {
        from_version: APP_VERSION.to_string(),
        to_version: to_version.to_string(),
        package_kind: package_kind.to_string(),
        min_compatible_data_version: CURRENT_DATA_VERSION,
        created_at_ms: now_ms(),
    };
    let path = data_dir.join(PENDING_UPGRADE_VERIFY_FILE);
    let json = serde_json::to_string_pretty(&marker)
        .map_err(|e| AppError::internal(format!("serialize upgrade marker failed: {e}")))?;
    atomic_write(&path, json.as_bytes())?;
    Ok(path)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PostUpgradeCheck {
    None,
    Passed { from_version: String, to_version: String },
    Failed { expected_version: String, actual_version: String, detail: String },
}

/// Self-check run at startup after Apply & Restart.
/// Validates compiled APP_VERSION matches expected version and core store files are readable.
pub fn run_post_upgrade_health_check(data_dir: &Path) -> PostUpgradeCheck {
    let marker_path = data_dir.join(PENDING_UPGRADE_VERIFY_FILE);
    if !marker_path.is_file() {
        return PostUpgradeCheck::None;
    }
    let raw = match fs::read_to_string(&marker_path) {
        Ok(s) => s,
        Err(e) => {
            return PostUpgradeCheck::Failed {
                expected_version: "unknown".to_string(),
                actual_version: APP_VERSION.to_string(),
                detail: format!("Cannot read pending upgrade marker: {e}"),
            };
        }
    };
    let marker: PendingUpgradeMarker = match serde_json::from_str(&raw) {
        Ok(m) => m,
        Err(e) => {
            return PostUpgradeCheck::Failed {
                expected_version: "unknown".to_string(),
                actual_version: APP_VERSION.to_string(),
                detail: format!("Corrupt pending upgrade marker: {e}"),
            };
        }
    };

    if marker.to_version != APP_VERSION {
        return PostUpgradeCheck::Failed {
            expected_version: marker.to_version,
            actual_version: APP_VERSION.to_string(),
            detail: "Post-restart version does not match target update version.".to_string(),
        };
    }

    for fname in ["settings.json", "queue.json", "history.json"] {
        let p = data_dir.join(fname);
        if p.is_file() {
            match fs::read_to_string(&p) {
                Ok(text) => {
                    if let Err(e) = serde_json::from_str::<serde_json::Value>(&text) {
                        return PostUpgradeCheck::Failed {
                            expected_version: marker.to_version,
                            actual_version: APP_VERSION.to_string(),
                            detail: format!("Data file {fname} unreadable after upgrade: {e}"),
                        };
                    }
                }
                Err(e) => {
                    return PostUpgradeCheck::Failed {
                        expected_version: marker.to_version,
                        actual_version: APP_VERSION.to_string(),
                        detail: format!("Cannot open {fname} after upgrade: {e}"),
                    };
                }
            }
        }
    }

    let archive = data_dir.join("archive.txt");
    if archive.is_file() && fs::read_to_string(&archive).is_err() {
        return PostUpgradeCheck::Failed {
            expected_version: marker.to_version,
            actual_version: APP_VERSION.to_string(),
            detail: "archive.txt is unreadable after upgrade.".to_string(),
        };
    }

    let _ = fs::remove_file(&marker_path);
    PostUpgradeCheck::Passed {
        from_version: marker.from_version,
        to_version: marker.to_version,
    }
}

// ---------- Crash-Safe Journaled Portable Updater Transactions ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TouchedFileRecord {
    pub rel_path: String,
    pub had_backup: bool,
    pub backup_rel: Option<String>,
    pub old_sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortableUpdateTxJournal {
    pub state: String, // "staging" | "swapping" | "verifying" | "rolling_back" | "committed"
    pub from_version: String,
    pub to_version: String,
    pub backup_dir: String,
    pub touched_files: Vec<TouchedFileRecord>,
    pub restore_errors: Vec<String>,
    pub updated_at_ms: u64,
}

fn save_tx_journal(app_dir: &Path, journal: &mut PortableUpdateTxJournal) -> Result<(), AppError> {
    journal.updated_at_ms = now_ms();
    let path = app_dir.join(TX_JOURNAL_FILE);
    let json = serde_json::to_string_pretty(journal)
        .map_err(|e| AppError::internal(format!("serialize tx journal failed: {e}")))?;
    atomic_write(&path, json.as_bytes())
}

fn rollback_portable_tx(
    app_dir: &Path,
    journal: &mut PortableUpdateTxJournal,
) -> Result<(), AppError> {
    journal.state = "rolling_back".to_string();
    journal.restore_errors.clear();
    let _ = save_tx_journal(app_dir, journal);

    let bdir = app_dir.join(&journal.backup_dir);
    for rec in journal.touched_files.iter().rev() {
        let dest = app_dir.join(&rec.rel_path);
        if rec.had_backup {
            let Some(ref brel) = rec.backup_rel else {
                journal
                    .restore_errors
                    .push(format!("{}: missing backup_rel", rec.rel_path));
                continue;
            };
            let bak = bdir.join(brel);
            if !bak.is_file() {
                journal
                    .restore_errors
                    .push(format!("{}: backup file missing at {}", rec.rel_path, bak.display()));
                continue;
            }
            if let Some(parent) = dest.parent() {
                if let Err(e) = fs::create_dir_all(parent) {
                    journal
                        .restore_errors
                        .push(format!("{}: create parent dir failed: {e}", rec.rel_path));
                    continue;
                }
            }
            let bak_bytes = match fs::read(&bak) {
                Ok(b) => b,
                Err(e) => {
                    journal
                        .restore_errors
                        .push(format!("{}: read backup failed: {e}", rec.rel_path));
                    continue;
                }
            };
            if let Err(e) = write_replacing_locked_exe(&dest, &bak_bytes) {
                journal
                    .restore_errors
                    .push(format!("{}: restore write failed: {}", rec.rel_path, e.message));
                continue;
            }
            if let Some(ref want_sha) = rec.old_sha256 {
                match fs::read(&dest) {
                    Ok(restored) => {
                        if let Err(e) = sha256_verify_hex(&restored, want_sha) {
                            journal.restore_errors.push(format!(
                                "{}: restored hash check failed: {}",
                                rec.rel_path, e.message
                            ));
                        }
                    }
                    Err(e) => {
                        journal
                            .restore_errors
                            .push(format!("{}: verify read failed: {e}", rec.rel_path));
                    }
                }
            }
        } else if dest.exists() {
            if let Err(e) = fs::remove_file(&dest) {
                journal
                    .restore_errors
                    .push(format!("{}: remove newly added file failed: {e}", rec.rel_path));
            }
        }
    }

    if journal.restore_errors.is_empty() {
        // ONLY remove backup and journal when EVERY SINGLE file restored and verified cleanly!
        let _ = fs::remove_dir_all(&bdir);
        let _ = fs::remove_file(app_dir.join(TX_JOURNAL_FILE));
        Ok(())
    } else {
        let _ = save_tx_journal(app_dir, journal);
        Err(AppError::io(format!(
            "Rollback incomplete; backup retained at {}: {}",
            bdir.display(),
            journal.restore_errors.join("; ")
        )))
    }
}

/// Inspect `<app_dir>\.rf_update_tx.json` and recover any interrupted transaction.
/// Safe to invoke at startup or before beginning a new swap.
/// NEVER touches `data/` or `downloads/`.
pub fn recover_interrupted_portable_tx(app_dir: &Path) -> Result<Option<String>, AppError> {
    let journal_path = app_dir.join(TX_JOURNAL_FILE);
    if !journal_path.is_file() {
        return Ok(None);
    }
    let raw = fs::read_to_string(&journal_path)
        .map_err(|e| AppError::io(format!("Cannot read update transaction journal: {e}")))?;
    let mut journal: PortableUpdateTxJournal = serde_json::from_str(&raw)
        .map_err(|e| AppError::io(format!("Corrupt update transaction journal: {e}")))?;

    if journal.state == "committed" {
        let _ = fs::remove_dir_all(app_dir.join(&journal.backup_dir));
        let _ = fs::remove_file(&journal_path);
        return Ok(None);
    }

    let from_v = journal.from_version.clone();
    let to_v = journal.to_version.clone();
    let prev_state = journal.state.clone();
    rollback_portable_tx(app_dir, &mut journal)?;
    Ok(Some(format!(
        "Recovered interrupted portable update ({prev_state}, {from_v} -> {to_v}) and restored {from_v}."
    )))
}

/// Apply a verified Portable Lite ZIP update into `target_app_dir` while strictly preserving
/// `data/` and `downloads/`. Uses a crash-safe transaction journal written BEFORE any mutation.
pub fn apply_portable_zip_with_rollback(
    zip_path: &Path,
    target_app_dir: &Path,
    fail_after_files: Option<usize>,
) -> Result<usize, AppError> {
    // Refuse to start a new swap until any prior interrupted transaction recovers cleanly!
    let _ = recover_interrupted_portable_tx(target_app_dir)?;

    let fh = File::open(zip_path)
        .map_err(|e| AppError::io(format!("Cannot open portable update ZIP: {e}")))?;
    let mut archive = ZipArchive::new(fh)
        .map_err(|e| AppError::verification(format!("Invalid portable update ZIP: {e}")))?;

    let backup_dir = target_app_dir.join(BACKUP_DIR_NAME);
    if backup_dir.exists() {
        let _ = fs::remove_dir_all(&backup_dir);
    }
    fs::create_dir_all(&backup_dir)
        .map_err(|e| AppError::io(format!("Create portable backup dir failed: {e}")))?;

    let mut journal = PortableUpdateTxJournal {
        state: "staging".to_string(),
        from_version: APP_VERSION.to_string(),
        to_version: "staged".to_string(),
        backup_dir: BACKUP_DIR_NAME.to_string(),
        touched_files: Vec::new(),
        restore_errors: Vec::new(),
        updated_at_ms: now_ms(),
    };
    save_tx_journal(target_app_dir, &mut journal)?;

    journal.state = "swapping".to_string();
    save_tx_journal(target_app_dir, &mut journal)?;

    #[cfg(feature = "test-updater-overrides")]
    let pause_after = std::env::var("REELFINCH_UPDATER_PAUSE_AFTER_FILES")
        .ok()
        .and_then(|s| s.trim().parse::<usize>().ok());
    #[cfg(feature = "test-updater-overrides")]
    let pause_file = std::env::var("REELFINCH_UPDATER_PAUSE_FILE")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut count = 0usize;
    for i in 0..archive.len() {
        let mut entry = match archive.by_index(i) {
            Ok(e) => e,
            Err(e) => {
                let rb = rollback_portable_tx(target_app_dir, &mut journal);
                let suffix = rb.err().map(|r| format!(" ({})", r.message)).unwrap_or_default();
                return Err(AppError::verification(format!("ZIP entry error: {e}{suffix}")));
            }
        };
        let raw_name = match entry.name() {
            Ok(name) => name.replace('\\', "/"),
            Err(e) => {
                let _ = rollback_portable_tx(target_app_dir, &mut journal);
                return Err(AppError::verification(format!("Invalid ZIP entry name: {e}")));
            }
        };
        if raw_name.is_empty() || raw_name.ends_with('/') {
            continue;
        }
        let rel = Path::new(&raw_name);
        if rel.is_absolute()
            || rel.components().any(|c| matches!(c, Component::ParentDir))
        {
            let _ = rollback_portable_tx(target_app_dir, &mut journal);
            return Err(AppError::security(
                "Portable update ZIP contains unsafe path traversal entry.",
            ));
        }
        // NEVER touch user data, downloads, or updater metadata inside Portable directory!
        let first_seg = raw_name.split('/').next().unwrap_or("");
        if first_seg.eq_ignore_ascii_case("data")
            || first_seg.eq_ignore_ascii_case("downloads")
            || first_seg.eq_ignore_ascii_case(BACKUP_DIR_NAME)
            || first_seg.eq_ignore_ascii_case(TX_JOURNAL_FILE)
        {
            continue;
        }

        let dest = target_app_dir.join(rel);
        if let Some(parent) = dest.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                let _ = rollback_portable_tx(target_app_dir, &mut journal);
                return Err(AppError::io(format!("Create dir failed: {e}")));
            }
        }

        let (had_backup, backup_rel, old_sha256) = if dest.is_file() {
            let bak_path = backup_dir.join(rel);
            if let Some(bp) = bak_path.parent() {
                if let Err(e) = fs::create_dir_all(bp) {
                    let _ = rollback_portable_tx(target_app_dir, &mut journal);
                    return Err(AppError::io(format!("Create backup subdir failed: {e}")));
                }
            }
            let existing_bytes = match fs::read(&dest) {
                Ok(b) => b,
                Err(e) => {
                    let _ = rollback_portable_tx(target_app_dir, &mut journal);
                    return Err(AppError::io(format!("Read existing file for backup failed: {e}")));
                }
            };
            let digest = sha256_hex(&existing_bytes);
            if let Err(e) = atomic_write(&bak_path, &existing_bytes) {
                let _ = rollback_portable_tx(target_app_dir, &mut journal);
                return Err(AppError::io(format!("Backup existing portable file failed: {}", e.message)));
            }
            (true, Some(raw_name.clone()), Some(digest))
        } else {
            (false, None, None)
        };

        // Record in journal and fsync BEFORE overwriting target!
        journal.touched_files.push(TouchedFileRecord {
            rel_path: raw_name.clone(),
            had_backup,
            backup_rel,
            old_sha256,
        });
        if let Err(e) = save_tx_journal(target_app_dir, &mut journal) {
            let _ = rollback_portable_tx(target_app_dir, &mut journal);
            return Err(e);
        }

        let mut buf = Vec::new();
        if let Err(e) = entry.read_to_end(&mut buf) {
            let _ = rollback_portable_tx(target_app_dir, &mut journal);
            return Err(AppError::verification(format!("Read ZIP entry failed: {e}")));
        }
        if let Err(e) = write_replacing_locked_exe(&dest, &buf) {
            let rb = rollback_portable_tx(target_app_dir, &mut journal);
            let suffix = rb.err().map(|r| format!(" ({})", r.message)).unwrap_or_default();
            return Err(AppError::io(format!("{}{suffix}", e.message)));
        }

        count += 1;

        // Deterministic mid-swap pause barrier for REAL OS TerminateProcess testing (staging builds only).
        #[cfg(feature = "test-updater-overrides")]
        if let (Some(limit), Some(ref pf)) = (pause_after, &pause_file) {
            if count == limit {
                let _ = fs::write(pf, format!("PAUSED_MID_SWAP count={count}"));
                // Sleep until genuinely terminated by OS TerminateProcess / Stop-Process -Force.
                loop {
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
        }

        if let Some(limit) = fail_after_files {
            if count >= limit {
                rollback_portable_tx(target_app_dir, &mut journal)?;
                return Err(AppError::io(sanitize_sensitive_text(&format!(
                    "Simulated mid-swap failure after {count} file(s); rolled back cleanly."
                ))));
            }
        }
    }

    journal.state = "verifying".to_string();
    save_tx_journal(target_app_dir, &mut journal)?;

    journal.state = "committed".to_string();
    save_tx_journal(target_app_dir, &mut journal)?;

    let _ = fs::remove_dir_all(&backup_dir);
    let _ = fs::remove_file(target_app_dir.join(TX_JOURNAL_FILE));
    Ok(count)
}

fn write_replacing_locked_exe(dest: &Path, bytes: &[u8]) -> Result<(), AppError> {
    if atomic_write(dest, bytes).is_ok() {
        return Ok(());
    }
    // Windows NTFS allows renaming a running executable aside before placing the updated binary.
    let old_path = dest.with_extension("old");
    let _ = fs::remove_file(&old_path);
    fs::rename(dest, &old_path)
        .map_err(|e| AppError::io(format!("Cannot stage aside {}: {e}", dest.display())))?;
    if let Err(e) = atomic_write(dest, bytes) {
        let _ = fs::rename(&old_path, dest);
        return Err(e);
    }
    let _ = fs::remove_file(&old_path);
    Ok(())
}

// ---------- Windows WinHTTP HTTPS Transport (with TLS, proxy, redirects & streaming progress) ----------

#[cfg(windows)]
fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
#[allow(clippy::type_complexity)]
pub fn fetch_url_bytes(
    raw_url: &str,
    max_bytes: usize,
    cancel: Option<&AtomicBool>,
    progress_cb: Option<&(dyn Fn(u64, Option<u64>) + Send + Sync)>,
) -> Result<Vec<u8>, AppError> {
    use windows_sys::Win32::Networking::WinHttp::{
        WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
        WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
        WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_DISABLE_REDIRECTS, WINHTTP_FLAG_SECURE,
        WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_FLAG_NUMBER,
        WINHTTP_QUERY_LOCATION, WINHTTP_QUERY_STATUS_CODE,
    };

    let mut current_url = Url::parse(raw_url)
        .map_err(|_| AppError::invalid_input("Invalid update URL."))?;
    validate_url_scheme_policy(&current_url)?;

    for _hop in 0..=MAX_REDIRECTS {
        if cancel.map(|c| c.load(Ordering::Acquire)).unwrap_or(false) {
            return Err(AppError::new("update_cancelled", "Update download cancelled."));
        }
        let host = current_url
            .host_str()
            .ok_or_else(|| AppError::invalid_input("Update URL missing host."))?
            .to_string();
        let is_https = current_url.scheme() == "https";
        let port = current_url
            .port_or_known_default()
            .unwrap_or(if is_https { 443 } else { 80 });
        let path_q = match current_url.query() {
            Some(q) => format!("{}?{q}", current_url.path()),
            None => current_url.path().to_string(),
        };

        let ua_w = to_wide_null(&format!("ReelFinch/{APP_VERSION}"));
        let session = unsafe {
            WinHttpOpen(
                ua_w.as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                std::ptr::null(),
                std::ptr::null(),
                0,
            )
        };
        if session.is_null() {
            return Err(AppError::io("WinHttpOpen failed."));
        }
        unsafe {
            let _ = WinHttpSetTimeouts(session, 10_000, 15_000, 15_000, 30_000);
        }

        let host_w = to_wide_null(&host);
        let conn = unsafe { WinHttpConnect(session, host_w.as_ptr(), port, 0) };
        if conn.is_null() {
            unsafe { WinHttpCloseHandle(session) };
            return Err(AppError::io(format!("Update host unreachable: {host}")));
        }

        let verb_w = to_wide_null("GET");
        let path_w = to_wide_null(&path_q);
        let req_flags = if is_https { WINHTTP_FLAG_SECURE } else { 0 };
        let req = unsafe {
            WinHttpOpenRequest(
                conn,
                verb_w.as_ptr(),
                path_w.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                req_flags,
            )
        };
        if req.is_null() {
            unsafe {
                WinHttpCloseHandle(conn);
                WinHttpCloseHandle(session);
            }
            return Err(AppError::io("WinHttpOpenRequest failed."));
        }

        // Disable automatic redirects so we explicitly forbid HTTPS -> HTTP downgrades.
        let disable_redir: u32 = WINHTTP_DISABLE_REDIRECTS;
        unsafe {
            let _ = WinHttpSetOption(
                req,
                WINHTTP_OPTION_DISABLE_FEATURE,
                &disable_redir as *const _ as *const _,
                std::mem::size_of::<u32>() as u32,
            );
        }

        let send_ok = unsafe {
            WinHttpSendRequest(
                req,
                std::ptr::null(),
                0,
                std::ptr::null(),
                0,
                0,
                0,
            )
        };
        if send_ok == 0 || unsafe { WinHttpReceiveResponse(req, std::ptr::null_mut()) } == 0 {
            let err_code = unsafe { windows_sys::Win32::Foundation::GetLastError() };
            unsafe {
                WinHttpCloseHandle(req);
                WinHttpCloseHandle(conn);
                WinHttpCloseHandle(session);
            }
            return Err(AppError::io(format!(
                "Update server request failed (win32 error {err_code})."
            )));
        }

        let mut status_code: u32 = 0;
        let mut status_len: u32 = std::mem::size_of::<u32>() as u32;
        unsafe {
            let _ = WinHttpQueryHeaders(
                req,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                std::ptr::null(),
                &mut status_code as *mut _ as *mut _,
                &mut status_len,
                std::ptr::null_mut(),
            );
        }

        // Handle HTTP 301/302/303/307/308 redirects explicitly.
        if matches!(status_code, 301 | 302 | 303 | 307 | 308) {
            let mut loc_buf = vec![0u16; 2048];
            let mut loc_bytes: u32 = (loc_buf.len() * 2) as u32;
            let got = unsafe {
                WinHttpQueryHeaders(
                    req,
                    WINHTTP_QUERY_LOCATION,
                    std::ptr::null(),
                    loc_buf.as_mut_ptr() as *mut _,
                    &mut loc_bytes,
                    std::ptr::null_mut(),
                )
            };
            unsafe {
                WinHttpCloseHandle(req);
                WinHttpCloseHandle(conn);
                WinHttpCloseHandle(session);
            }
            if got == 0 {
                return Err(AppError::io(format!(
                    "Redirect HTTP {status_code} missing Location header."
                )));
            }
            let u16_len = (loc_bytes as usize / 2).min(loc_buf.len());
            let loc = String::from_utf16_lossy(&loc_buf[..u16_len])
                .trim_end_matches('\0')
                .trim()
                .to_string();
            let next_url = current_url
                .join(&loc)
                .map_err(|_| AppError::security("Invalid redirect Location URL."))?;
            validate_redirect_target(&current_url, &next_url)?;
            current_url = next_url;
            continue;
        }

        if !(200..300).contains(&status_code) {
            unsafe {
                WinHttpCloseHandle(req);
                WinHttpCloseHandle(conn);
                WinHttpCloseHandle(session);
            }
            return Err(AppError::io(format!(
                "Update server returned HTTP {status_code}."
            )));
        }

        let mut content_len: u32 = 0;
        let mut cl_size: u32 = std::mem::size_of::<u32>() as u32;
        let has_cl = unsafe {
            WinHttpQueryHeaders(
                req,
                WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER,
                std::ptr::null(),
                &mut content_len as *mut _ as *mut _,
                &mut cl_size,
                std::ptr::null_mut(),
            )
        } != 0;
        let total_opt = if has_cl && content_len > 0 {
            Some(content_len as u64)
        } else {
            None
        };

        let mut body = Vec::new();
        let mut avail: u32 = 0;
        loop {
            if cancel.map(|c| c.load(Ordering::Acquire)).unwrap_or(false) {
                unsafe {
                    WinHttpCloseHandle(req);
                    WinHttpCloseHandle(conn);
                    WinHttpCloseHandle(session);
                }
                return Err(AppError::new("update_cancelled", "Update download cancelled."));
            }
            let q_ok = unsafe { WinHttpQueryDataAvailable(req, &mut avail) };
            if q_ok == 0 {
                let err_code = unsafe { windows_sys::Win32::Foundation::GetLastError() };
                unsafe {
                    WinHttpCloseHandle(req);
                    WinHttpCloseHandle(conn);
                    WinHttpCloseHandle(session);
                }
                return Err(AppError::io(format!(
                    "Update stream interrupted (win32 error {err_code})."
                )));
            }
            if avail == 0 {
                break;
            }
            let to_read = (avail as usize).min(64 * 1024);
            let mut chunk = vec![0u8; to_read];
            let mut read_n: u32 = 0;
            let r_ok = unsafe {
                WinHttpReadData(req, chunk.as_mut_ptr() as *mut _, to_read as u32, &mut read_n)
            };
            if r_ok == 0 {
                let err_code = unsafe { windows_sys::Win32::Foundation::GetLastError() };
                unsafe {
                    WinHttpCloseHandle(req);
                    WinHttpCloseHandle(conn);
                    WinHttpCloseHandle(session);
                }
                return Err(AppError::io(format!(
                    "Update download read failed (win32 error {err_code})."
                )));
            }
            if read_n == 0 {
                break;
            }
            if body.len().saturating_add(read_n as usize) > max_bytes {
                unsafe {
                    WinHttpCloseHandle(req);
                    WinHttpCloseHandle(conn);
                    WinHttpCloseHandle(session);
                }
                return Err(AppError::verification("Update download exceeded size cap."));
            }
            body.extend_from_slice(&chunk[..read_n as usize]);
            if let Some(cb) = progress_cb {
                cb(body.len() as u64, total_opt);
            }
        }

        unsafe {
            WinHttpCloseHandle(req);
            WinHttpCloseHandle(conn);
            WinHttpCloseHandle(session);
        }

        // If Content-Length was advertised and fewer bytes arrived, reject truncated stream immediately.
        if let Some(expected) = total_opt {
            if body.len() as u64 != expected {
                return Err(AppError::io(format!(
                    "Update stream truncated (received {} of {expected} bytes).",
                    body.len()
                )));
            }
        }

        return Ok(body);
    }

    Err(AppError::io("Too many redirects while fetching update."))
}

#[cfg(not(windows))]
#[allow(clippy::type_complexity)]
pub fn fetch_url_bytes(
    _raw_url: &str,
    _max_bytes: usize,
    _cancel: Option<&AtomicBool>,
    _progress_cb: Option<&(dyn Fn(u64, Option<u64>) + Send + Sync)>,
) -> Result<Vec<u8>, AppError> {
    Err(AppError::io("WinHTTP updater transport requires Windows."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    #[test]
    fn rejects_cross_package_arch_replay_size_and_downgrade() {
        assert!(is_version_newer("1.0.0", "1.0.1"));
        assert!(!is_version_newer("1.0.1", "1.0.0"));
        assert!(!is_version_newer("1.0.0", "1.0.0"));

        let good_sha = "a".repeat(64);
        let inst_m = AppUpdateManifest {
            version: "1.0.1".into(),
            package_kind: "installer".into(),
            arch: "x86_64".into(),
            size_bytes: 1024,
            url: "https://example.com/ReelFinch_1.0.1_x64-setup.exe".into(),
            sha256: Some(good_sha.clone()),
            signature: Some("sig".into()),
            min_compatible_data_version: Some(1),
            notes: None,
            notes_ar: None,
            notes_en: None,
        };
        assert!(validate_manifest_bindings(&inst_m, "installer", "1.0.0", true).is_ok());
        // Cross-package
        assert!(validate_manifest_bindings(&inst_m, "portable", "1.0.0", true).is_err());
        // Replayed older version & same version
        assert!(validate_manifest_bindings(&inst_m, "installer", "1.0.1", true).is_err());
        assert!(validate_manifest_bindings(&inst_m, "installer", "1.0.2", true).is_err());

        // Wrong arch
        let mut bad_arch = inst_m.clone();
        bad_arch.arch = "arm64".into();
        assert!(validate_manifest_bindings(&bad_arch, "installer", "1.0.0", true).is_err());

        // Zero size
        let mut bad_size = inst_m.clone();
        bad_size.size_bytes = 0;
        assert!(validate_manifest_bindings(&bad_size, "installer", "1.0.0", true).is_err());

        // Incompatible data schema
        let mut bad_schema = inst_m.clone();
        bad_schema.min_compatible_data_version = Some(CURRENT_DATA_VERSION + 5);
        assert!(validate_manifest_bindings(&bad_schema, "installer", "1.0.0", true).is_err());

        // HTTPS -> HTTP downgrade forbidden unconditionally
        let u_https = Url::parse("https://example.com/a").unwrap();
        let u_http = Url::parse("http://example.com/a").unwrap();
        assert!(validate_redirect_target(&u_https, &u_http).is_err());

        // Production builds reject non-HTTPS even on loopback
        #[cfg(not(feature = "test-updater-overrides"))]
        {
            let u_loop = Url::parse("http://127.0.0.1:8080/a.json").unwrap();
            assert!(validate_url_scheme_policy(&u_loop).is_err());
            std::env::set_var("REELFINCH_APP_UPDATE_URL", "http://127.0.0.1:8080/a.json");
            assert!(resolve_app_update_url("installer").unwrap().is_none());
            std::env::remove_var("REELFINCH_APP_UPDATE_URL");
        }
    }

    #[test]
    fn journaled_portable_update_recovers_interrupted_tx_and_preserves_data() {
        let root = std::env::temp_dir().join(format!("rf_pupd_{}", uuid::Uuid::new_v4().simple()));
        let app_dir = root.join("portable_app");
        let data_dir = app_dir.join("data");
        let dl_dir = app_dir.join("downloads");
        fs::create_dir_all(&data_dir).unwrap();
        fs::create_dir_all(&dl_dir).unwrap();
        fs::write(app_dir.join("reelfinch.exe"), b"v1.0.0_exe").unwrap();
        fs::write(app_dir.join("README_PORTABLE.txt"), b"v1.0.0_readme").unwrap();
        fs::write(data_dir.join("settings.json"), b"{\"keep\":true}").unwrap();
        fs::write(dl_dir.join("video.mp4"), b"user_video").unwrap();

        let zip_path = root.join("update_101.zip");
        {
            let f = File::create(&zip_path).unwrap();
            let mut zw = ZipWriter::new(f);
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            zw.start_file("reelfinch.exe", opts).unwrap();
            zw.write_all(b"v1.0.1_exe").unwrap();
            zw.start_file("README_PORTABLE.txt", opts).unwrap();
            zw.write_all(b"v1.0.1_readme").unwrap();
            zw.start_file("data/settings.json", opts).unwrap();
            zw.write_all(b"{\"corrupted\":true}").unwrap();
            zw.finish().unwrap();
        }

        // 1. Mid-swap failure rolls back and preserves data + downloads.
        let err = apply_portable_zip_with_rollback(&zip_path, &app_dir, Some(1));
        assert!(err.is_err());
        assert_eq!(fs::read(app_dir.join("reelfinch.exe")).unwrap(), b"v1.0.0_exe");
        assert_eq!(fs::read(app_dir.join("README_PORTABLE.txt")).unwrap(), b"v1.0.0_readme");
        assert_eq!(fs::read(data_dir.join("settings.json")).unwrap(), b"{\"keep\":true}");
        assert_eq!(fs::read(dl_dir.join("video.mp4")).unwrap(), b"user_video");
        assert!(!app_dir.join(TX_JOURNAL_FILE).exists());
        assert!(!app_dir.join(BACKUP_DIR_NAME).exists());

        // 2. Simulated crashed journal left on disk -> startup recovery restores exact backup!
        let bdir = app_dir.join(BACKUP_DIR_NAME);
        fs::create_dir_all(&bdir).unwrap();
        let orig_bytes = b"v1.0.0_exe".to_vec();
        fs::write(bdir.join("reelfinch.exe"), &orig_bytes).unwrap();
        fs::write(app_dir.join("reelfinch.exe"), b"HALF_WRITTEN_101").unwrap();
        let mut j = PortableUpdateTxJournal {
            state: "swapping".to_string(),
            from_version: "1.0.0".to_string(),
            to_version: "1.0.1".to_string(),
            backup_dir: BACKUP_DIR_NAME.to_string(),
            touched_files: vec![TouchedFileRecord {
                rel_path: "reelfinch.exe".to_string(),
                had_backup: true,
                backup_rel: Some("reelfinch.exe".to_string()),
                old_sha256: Some(sha256_hex(&orig_bytes)),
            }],
            restore_errors: Vec::new(),
            updated_at_ms: now_ms(),
        };
        save_tx_journal(&app_dir, &mut j).unwrap();

        let rec = recover_interrupted_portable_tx(&app_dir).unwrap();
        assert!(rec.is_some());
        assert_eq!(fs::read(app_dir.join("reelfinch.exe")).unwrap(), b"v1.0.0_exe");
        assert!(!app_dir.join(TX_JOURNAL_FILE).exists());
        assert!(!bdir.exists());

        // 3. Clean apply succeeds and STILL preserves data/settings.json and downloads/video.mp4!
        let count = apply_portable_zip_with_rollback(&zip_path, &app_dir, None).unwrap();
        assert_eq!(count, 2);
        assert_eq!(fs::read(app_dir.join("reelfinch.exe")).unwrap(), b"v1.0.1_exe");
        assert_eq!(fs::read(data_dir.join("settings.json")).unwrap(), b"{\"keep\":true}");
        assert_eq!(fs::read(dl_dir.join("video.mp4")).unwrap(), b"user_video");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rollback_retains_backup_when_restore_fails() {
        let root = std::env::temp_dir().join(format!("rf_rbkeep_{}", uuid::Uuid::new_v4().simple()));
        let app_dir = root.join("portable_app");
        let bdir = app_dir.join(BACKUP_DIR_NAME);
        fs::create_dir_all(&bdir).unwrap();
        // Backup intentionally missing to force restore error.
        fs::write(app_dir.join("reelfinch.exe"), b"corrupt_target").unwrap();
        let mut j = PortableUpdateTxJournal {
            state: "swapping".to_string(),
            from_version: "1.0.0".to_string(),
            to_version: "1.0.1".to_string(),
            backup_dir: BACKUP_DIR_NAME.to_string(),
            touched_files: vec![TouchedFileRecord {
                rel_path: "reelfinch.exe".to_string(),
                had_backup: true,
                backup_rel: Some("missing.exe".to_string()),
                old_sha256: None,
            }],
            restore_errors: Vec::new(),
            updated_at_ms: now_ms(),
        };
        save_tx_journal(&app_dir, &mut j).unwrap();

        let err = recover_interrupted_portable_tx(&app_dir);
        assert!(err.is_err());
        // Backup dir & journal MUST remain intact!
        assert!(bdir.exists());
        assert!(app_dir.join(TX_JOURNAL_FILE).exists());

        let _ = fs::remove_dir_all(&root);
    }
}
