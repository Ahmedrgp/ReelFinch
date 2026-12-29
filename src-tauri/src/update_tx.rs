use crate::error::AppError;
use crate::store::{atomic_write, now_ms};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use subtle::ConstantTimeEq;
use zip::ZipArchive;

pub const CORE_MANIFEST_FILE: &str = "rf_manifest.json";
pub const TX_JOURNAL_FILE: &str = ".rf_update_tx.json";
pub const BACKUP_DIR_NAME: &str = ".rf_update_backup";
pub const HEALTH_OK_FILE: &str = ".rf_update_health_ok.json";
pub const ROLLBACK_NOTICE_FILE: &str = ".rf_update_rollback_notice.json";
pub const DEFAULT_HEALTH_TIMEOUT_SECS: u64 = 60;
pub const MAX_CORE_PACKAGE_BYTES: u64 = 8_000_000;
pub const CORE_WARN_PACKAGE_BYTES: u64 = 7_200_000;
pub const MAX_CORE_EXTRACTED_BYTES: u64 = 64 * 1024 * 1024;
pub const MIN_DISK_MULTIPLIER: u64 = 3;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CoreManifestFileEntry {
    pub path: String,
    pub sha256: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CorePackageManifest {
    pub schema: u32,
    pub version: String,
    pub files: Vec<CoreManifestFileEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TouchedFileRecord {
    pub rel_path: String,
    pub had_backup: bool,
    pub backup_rel: Option<String>,
    pub old_sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateTxJournal {
    pub state: String, // "staging" | "swapping" | "pending_health_check" | "verifying" | "rolling_back" | "committed"
    pub from_version: String,
    pub to_version: String,
    #[serde(default)]
    pub package_kind: String, // "installed" | "portable"
    pub backup_dir: String,
    #[serde(default)]
    pub staging_dir: Option<String>,
    pub touched_files: Vec<TouchedFileRecord>,
    #[serde(default)]
    pub restore_errors: Vec<String>,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthOkSignal {
    pub version: String,
    pub written_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RollbackNotice {
    pub restored_version: String,
    pub failed_version: String,
    pub detail: String,
    pub created_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoveryOutcome {
    None,
    Committed { to_version: String },
    PendingHealthCheck { to_version: String },
    RolledBack { from_version: String, to_version: String, prev_state: String },
}

pub fn sha256_hex_bytes(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

pub fn sha256_verify_bytes(data: &[u8], expected_hex: &str) -> Result<(), AppError> {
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

/// Strict allow-list enforced identically in both the main app and `rf_updater.exe`.
/// Accepts only app-owned files and rejects any user data, media tool, traversal, drive letter, or UNC path.
pub fn validate_core_rel_path(raw: &str) -> Result<String, AppError> {
    if raw.is_empty() || raw.contains('\0') {
        return Err(AppError::security("rejected: empty or NUL path in core package."));
    }
    if raw.chars().any(|c| c.is_control()) {
        return Err(AppError::security("rejected: control character in core package path."));
    }
    if raw.starts_with('/') || raw.starts_with('\\') {
        return Err(AppError::security(format!(
            "rejected: absolute path '{raw}' is not allowed in core package."
        )));
    }
    if raw.contains(':') {
        return Err(AppError::security(format!(
            "rejected: drive letter or alternate stream '{raw}' is not allowed in core package."
        )));
    }

    let normalized = raw.replace('\\', "/");
    if normalized.ends_with('/') || normalized.contains("//") {
        return Err(AppError::security(format!(
            "rejected: malformed path '{raw}' in core package."
        )));
    }

    let parts: Vec<&str> = normalized.split('/').collect();
    for part in &parts {
        if part.is_empty() || *part == "." || *part == ".." {
            return Err(AppError::security(format!(
                "rejected: unsafe traversal component in core package path '{raw}'."
            )));
        }
        if part.ends_with(' ') || part.ends_with('.') {
            return Err(AppError::security(format!(
                "rejected: trailing dot or space in core package path '{raw}'."
            )));
        }
    }

    let rel_path = Path::new(&normalized);
    if rel_path.is_absolute()
        || rel_path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::Prefix(_) | Component::RootDir))
    {
        return Err(AppError::security(format!(
            "rejected: unsafe path '{raw}' in core package."
        )));
    }

    if parts.len() == 1 {
        let name_low = parts[0].to_ascii_lowercase();
        let allowed_root = name_low == "reelfinch.exe"
            || (name_low.starts_with("rf_") && name_low.ends_with(".exe") && name_low.len() > 7)
            || (name_low.starts_with("rf_") && name_low.ends_with(".json") && name_low.len() > 8)
            || name_low == "license"
            || name_low == "notice"
            || name_low == "third_party_notices.md";
        if allowed_root {
            return Ok(normalized);
        }
    } else if parts[0].eq_ignore_ascii_case("browser_extension") && parts.len() >= 2 {
        return Ok(normalized);
    }

    Err(AppError::security(format!(
        "rejected: '{normalized}' is outside the core update allow-list."
    )))
}

pub fn check_free_space_against(available_bytes: u64, required_bytes: u64) -> Result<(), AppError> {
    if available_bytes < required_bytes {
        return Err(AppError::disk_space(format!(
            "Not enough free disk space to prepare update (available: {available_bytes} bytes, required: {required_bytes} bytes)."
        )));
    }
    Ok(())
}

#[cfg(windows)]
pub fn query_available_disk_bytes(dir: &Path) -> Result<u64, AppError> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let probe_dir = if dir.exists() {
        dir
    } else {
        dir.ancestors().find(|a| a.exists()).unwrap_or(dir)
    };
    let wide: Vec<u16> = probe_dir
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut free_avail: u64 = 0;
    let mut total: u64 = 0;
    let mut total_free: u64 = 0;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free_avail,
            &mut total,
            &mut total_free,
        )
    };
    if ok == 0 {
        return Err(AppError::io(format!(
            "Could not query free disk space for {}",
            probe_dir.display()
        )));
    }
    Ok(free_avail)
}

#[cfg(not(windows))]
pub fn query_available_disk_bytes(_dir: &Path) -> Result<u64, AppError> {
    Ok(u64::MAX)
}

pub fn ensure_free_space_for_extracted(dir: &Path, extracted_bytes: u64) -> Result<(), AppError> {
    let required = extracted_bytes.saturating_mul(MIN_DISK_MULTIPLIER);
    #[cfg(feature = "test-updater-overrides")]
    if let Ok(raw) = std::env::var("REELFINCH_TEST_FREE_BYTES") {
        if let Ok(fake_free) = raw.trim().parse::<u64>() {
            return check_free_space_against(fake_free, required);
        }
    }
    let avail = query_available_disk_bytes(dir)?;
    check_free_space_against(avail, required)
}

fn validate_manifest_entries(manifest: &CorePackageManifest) -> Result<(), AppError> {
    if manifest.schema != 1 {
        return Err(AppError::verification(format!(
            "rejected: unsupported core manifest schema {}.",
            manifest.schema
        )));
    }
    if manifest.version.trim().is_empty() {
        return Err(AppError::verification("rejected: core manifest version is empty."));
    }
    if manifest.files.is_empty() {
        return Err(AppError::verification("rejected: core manifest files list is empty."));
    }
    let mut seen = HashSet::new();
    let mut has_main_exe = false;
    for entry in &manifest.files {
        let norm = validate_core_rel_path(&entry.path)?;
        let key = norm.to_ascii_lowercase();
        if !seen.insert(key.clone()) {
            return Err(AppError::verification(format!(
                "rejected: duplicate entry '{norm}' in core manifest."
            )));
        }
        if entry.sha256.trim().len() != 64
            || !entry.sha256.trim().bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(AppError::verification(format!(
                "rejected: invalid sha256 for '{norm}' in core manifest."
            )));
        }
        if key == "reelfinch.exe" {
            has_main_exe = true;
        }
    }
    if !has_main_exe {
        return Err(AppError::verification(
            "rejected: core manifest is missing reelfinch.exe.",
        ));
    }
    Ok(())
}

/// Extract a core update ZIP into `staging_dir` only after validating EVERY entry
/// against the strict allow-list, checking free disk space (>= 3x extracted size),
/// and verifying every extracted file against `rf_manifest.json` SHA-256 digests.
pub fn stage_core_zip_verified(
    zip_path: &Path,
    staging_dir: &Path,
    space_check_dir: &Path,
) -> Result<(CorePackageManifest, usize, u64), AppError> {
    let fh = File::open(zip_path)
        .map_err(|e| AppError::io(format!("Cannot open core update ZIP: {e}")))?;
    let mut archive = ZipArchive::new(fh)
        .map_err(|e| AppError::verification(format!("Invalid core update ZIP: {e}")))?;

    // Pass 1: Validate every entry BEFORE writing any file to disk.
    let mut seen_norm: HashSet<String> = HashSet::new();
    let mut total_extracted: u64 = 0;
    let mut has_manifest_file = false;
    let mut validated_indices: Vec<(usize, String)> = Vec::new();

    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| AppError::verification(format!("ZIP entry error: {e}")))?;
        let raw_name = entry
            .name()
            .map_err(|e| AppError::verification(format!("Invalid ZIP entry name: {e}")))?
            .to_string();
        if raw_name.is_empty() {
            continue;
        }
        if let Some(mode) = entry.unix_mode() {
            if (mode & 0o170000) == 0o120000 {
                return Err(AppError::security(format!(
                    "rejected: symlink entry '{raw_name}' is not allowed in core package."
                )));
            }
        }
        if entry.is_dir() || raw_name.ends_with('/') || raw_name.ends_with('\\') {
            let trimmed_dir = raw_name.trim_end_matches(['/', '\\']);
            if trimmed_dir.is_empty() {
                continue;
            }
            if trimmed_dir.contains("..")
                || trimmed_dir.contains(':')
                || trimmed_dir.starts_with('/')
                || trimmed_dir.starts_with('\\')
                || !trimmed_dir.eq_ignore_ascii_case("browser_extension")
                    && !trimmed_dir
                        .replace('\\', "/")
                        .to_ascii_lowercase()
                        .starts_with("browser_extension/")
            {
                return Err(AppError::security(format!(
                    "rejected: directory '{raw_name}' is outside the core update allow-list."
                )));
            }
            continue;
        }

        let norm = validate_core_rel_path(&raw_name)?;
        let key = norm.to_ascii_lowercase();
        if !seen_norm.insert(key.clone()) {
            return Err(AppError::security(format!(
                "rejected: duplicate entry '{norm}' in core update ZIP."
            )));
        }
        if key == CORE_MANIFEST_FILE {
            has_manifest_file = true;
        }
        total_extracted = total_extracted.saturating_add(entry.size());
        if total_extracted > MAX_CORE_EXTRACTED_BYTES {
            return Err(AppError::verification(
                "rejected: core update extracted size exceeds safety limit.",
            ));
        }
        validated_indices.push((i, norm));
    }

    if !has_manifest_file {
        return Err(AppError::verification(
            "rejected: core update ZIP is missing rf_manifest.json.",
        ));
    }

    ensure_free_space_for_extracted(space_check_dir, total_extracted)?;

    if staging_dir.exists() {
        let _ = fs::remove_dir_all(staging_dir);
    }
    fs::create_dir_all(staging_dir)
        .map_err(|e| AppError::io(format!("Create staging dir failed: {e}")))?;

    // Pass 2: Extract validated files cleanly.
    let mut actual_extracted: u64 = 0;
    for (idx, norm) in &validated_indices {
        let mut entry = archive
            .by_index(*idx)
            .map_err(|e| AppError::verification(format!("ZIP extract error: {e}")))?;
        let mut buf = Vec::with_capacity(entry.size().min(MAX_CORE_EXTRACTED_BYTES) as usize);
        entry
            .read_to_end(&mut buf)
            .map_err(|e| AppError::verification(format!("Read ZIP entry '{norm}' failed: {e}")))?;
        actual_extracted = actual_extracted.saturating_add(buf.len() as u64);
        if actual_extracted > MAX_CORE_EXTRACTED_BYTES {
            let _ = fs::remove_dir_all(staging_dir);
            return Err(AppError::verification(
                "rejected: core update extracted bytes exceeded safety limit.",
            ));
        }
        let dest = staging_dir.join(norm.replace('/', std::path::MAIN_SEPARATOR_STR));
        if let Err(e) = atomic_write(&dest, &buf) {
            let _ = fs::remove_dir_all(staging_dir);
            return Err(e);
        }
    }

    // Pass 3: Verify staging directory against rf_manifest.json strictly.
    let manifest = verify_staging_dir(staging_dir)?;
    Ok((manifest, validated_indices.len(), actual_extracted))
}

fn collect_relative_files(root: &Path, current: &Path, out: &mut Vec<String>) -> Result<(), AppError> {
    let entries = fs::read_dir(current)
        .map_err(|e| AppError::io(format!("Read dir {} failed: {e}", current.display())))?;
    for ent in entries {
        let ent = ent.map_err(|e| AppError::io(format!("Read dir entry failed: {e}")))?;
        let path = ent.path();
        let meta = fs::symlink_metadata(&path)
            .map_err(|e| AppError::io(format!("Stat {} failed: {e}", path.display())))?;
        if meta.file_type().is_symlink() {
            return Err(AppError::security(format!(
                "rejected: symlink '{}' in staging directory.",
                path.display()
            )));
        }
        if meta.is_dir() {
            collect_relative_files(root, &path, out)?;
        } else if meta.is_file() {
            let rel = path
                .strip_prefix(root)
                .map_err(|_| AppError::security("Path escaped staging directory."))?;
            let norm = rel.to_string_lossy().replace('\\', "/");
            out.push(norm);
        }
    }
    Ok(())
}

/// Re-verify an already-extracted staging directory against the strict allow-list and `rf_manifest.json`.
pub fn verify_staging_dir(staging_dir: &Path) -> Result<CorePackageManifest, AppError> {
    let manifest_path = staging_dir.join(CORE_MANIFEST_FILE);
    if !manifest_path.is_file() {
        return Err(AppError::verification(
            "rejected: staging directory is missing rf_manifest.json.",
        ));
    }
    let raw = fs::read_to_string(&manifest_path)
        .map_err(|e| AppError::verification(format!("Cannot read staged rf_manifest.json: {e}")))?;
    let manifest: CorePackageManifest = serde_json::from_str(&raw)
        .map_err(|e| AppError::verification(format!("Invalid staged rf_manifest.json: {e}")))?;
    validate_manifest_entries(&manifest)?;

    let mut disk_files = Vec::new();
    collect_relative_files(staging_dir, staging_dir, &mut disk_files)?;
    let mut disk_set: HashSet<String> = HashSet::new();
    for f in &disk_files {
        let norm = validate_core_rel_path(f)?;
        disk_set.insert(norm.to_ascii_lowercase());
    }

    let mut manifest_set: HashSet<String> = HashSet::new();
    for entry in &manifest.files {
        let norm = validate_core_rel_path(&entry.path)?;
        manifest_set.insert(norm.to_ascii_lowercase());
        let file_path = staging_dir.join(norm.replace('/', std::path::MAIN_SEPARATOR_STR));
        if !file_path.is_file() {
            return Err(AppError::verification(format!(
                "rejected: staged file missing: {norm}"
            )));
        }
        let bytes = fs::read(&file_path)
            .map_err(|e| AppError::io(format!("Cannot read staged file '{norm}': {e}")))?;
        if bytes.len() as u64 != entry.size_bytes {
            return Err(AppError::verification(format!(
                "rejected: staged file size mismatch for '{norm}' (expected {}, got {}).",
                entry.size_bytes,
                bytes.len()
            )));
        }
        sha256_verify_bytes(&bytes, &entry.sha256).map_err(|_| {
            AppError::verification(format!("rejected: staged file SHA-256 mismatch for '{norm}'."))
        })?;
    }

    for extra in &disk_set {
        if extra != CORE_MANIFEST_FILE && !manifest_set.contains(extra) {
            return Err(AppError::security(format!(
                "rejected: unexpected unmanifested file '{extra}' in staging directory."
            )));
        }
    }

    Ok(manifest)
}

pub fn save_tx_journal(app_dir: &Path, journal: &mut UpdateTxJournal) -> Result<(), AppError> {
    journal.updated_at_ms = now_ms();
    let path = app_dir.join(TX_JOURNAL_FILE);
    let json = serde_json::to_string_pretty(journal)
        .map_err(|e| AppError::internal(format!("serialize tx journal failed: {e}")))?;
    atomic_write(&path, json.as_bytes())
}

pub fn write_replacing_locked_file(dest: &Path, bytes: &[u8]) -> Result<(), AppError> {
    if atomic_write(dest, bytes).is_ok() {
        return Ok(());
    }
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

pub fn rollback_tx(app_dir: &Path, journal: &mut UpdateTxJournal) -> Result<(), AppError> {
    journal.state = "rolling_back".to_string();
    journal.restore_errors.clear();
    let _ = save_tx_journal(app_dir, journal);

    let bdir = app_dir.join(&journal.backup_dir);
    for rec in journal.touched_files.iter().rev() {
        if validate_core_rel_path(&rec.rel_path).is_err() {
            // Legacy journals may hold README_PORTABLE.txt; still guard traversal and data/downloads.
            let norm = rec.rel_path.replace('\\', "/");
            let first = norm.split('/').next().unwrap_or("");
            if norm.starts_with('/')
                || norm.contains(':')
                || norm.contains("..")
                || first.eq_ignore_ascii_case("data")
                || first.eq_ignore_ascii_case("downloads")
            {
                journal
                    .restore_errors
                    .push(format!("{}: refused unsafe restore path", rec.rel_path));
                continue;
            }
        }
        let dest = app_dir.join(rec.rel_path.replace('/', std::path::MAIN_SEPARATOR_STR));
        if rec.had_backup {
            let Some(ref brel) = rec.backup_rel else {
                journal
                    .restore_errors
                    .push(format!("{}: missing backup_rel", rec.rel_path));
                continue;
            };
            let bak = bdir.join(brel.replace('/', std::path::MAIN_SEPARATOR_STR));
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
            if let Err(e) = write_replacing_locked_file(&dest, &bak_bytes) {
                journal
                    .restore_errors
                    .push(format!("{}: restore write failed: {}", rec.rel_path, e.message));
                continue;
            }
            if let Some(ref want_sha) = rec.old_sha256 {
                match fs::read(&dest) {
                    Ok(restored) => {
                        if let Err(e) = sha256_verify_bytes(&restored, want_sha) {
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
        let _ = fs::remove_dir_all(&bdir);
        let _ = fs::remove_file(app_dir.join(TX_JOURNAL_FILE));
        let _ = fs::remove_file(app_dir.join(HEALTH_OK_FILE));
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

pub fn write_health_ok_signal(app_dir: &Path, version: &str) -> Result<(), AppError> {
    let sig = HealthOkSignal {
        version: version.to_string(),
        written_at_ms: now_ms(),
    };
    let json = serde_json::to_string_pretty(&sig)
        .map_err(|e| AppError::internal(format!("serialize health signal failed: {e}")))?;
    atomic_write(&app_dir.join(HEALTH_OK_FILE), json.as_bytes())
}

pub fn read_health_ok_signal(app_dir: &Path) -> Option<HealthOkSignal> {
    let path = app_dir.join(HEALTH_OK_FILE);
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str::<HealthOkSignal>(&raw).ok()
}

pub fn write_rollback_notice(
    app_dir: &Path,
    restored_version: &str,
    failed_version: &str,
    detail: &str,
) -> Result<(), AppError> {
    let notice = RollbackNotice {
        restored_version: restored_version.to_string(),
        failed_version: failed_version.to_string(),
        detail: detail.to_string(),
        created_at_ms: now_ms(),
    };
    let json = serde_json::to_string_pretty(&notice)
        .map_err(|e| AppError::internal(format!("serialize rollback notice failed: {e}")))?;
    atomic_write(&app_dir.join(ROLLBACK_NOTICE_FILE), json.as_bytes())
}

pub fn take_rollback_notice(app_dir: &Path) -> Option<RollbackNotice> {
    let path = app_dir.join(ROLLBACK_NOTICE_FILE);
    if !path.is_file() {
        return None;
    }
    let raw = fs::read_to_string(&path).ok()?;
    let notice = serde_json::from_str::<RollbackNotice>(&raw).ok()?;
    let _ = fs::remove_file(&path);
    Some(notice)
}

pub fn uninstall_registry_subkey() -> String {
    let base = std::env::var("REELFINCH_TEST_REG_BASE")
        .or_else(|_| std::env::var("REELFINCH_REG_TEST_SUBKEY"))
        .ok()
        .map(|s| s.trim().trim_matches('\\').to_string())
        .filter(|s| !s.is_empty());
    match base {
        Some(b) => format!(r"{b}\Uninstall\ReelFinch"),
        None => r"Software\Microsoft\Windows\CurrentVersion\Uninstall\ReelFinch".to_string(),
    }
}

#[cfg(windows)]
pub fn update_installed_display_version(new_version: &str) -> Result<(), AppError> {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
    };
    let subkey = uninstall_registry_subkey();
    let sub_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let is_test = std::env::var("REELFINCH_TEST_REG_BASE")
        .or_else(|_| std::env::var("REELFINCH_REG_TEST_SUBKEY"))
        .ok()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);

    let mut hkey: HKEY = std::ptr::null_mut();
    let status = if is_test {
        let mut disp: u32 = 0;
        unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                sub_w.as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                std::ptr::null(),
                &mut hkey,
                &mut disp,
            )
        }
    } else {
        unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, sub_w.as_ptr(), 0, KEY_WRITE, &mut hkey) }
    };
    if status != 0 || hkey.is_null() {
        // If not registered under real HKCU Uninstall, leave cleanly without creating stray keys.
        if !is_test {
            return Ok(());
        }
        return Err(AppError::io(format!(
            "Failed opening uninstall registry key HKCU\\{subkey} (error {status})"
        )));
    }
    let val_w: Vec<u16> = "DisplayVersion"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let data_w: Vec<u16> = new_version
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let wstatus = unsafe {
        RegSetValueExW(
            hkey,
            val_w.as_ptr(),
            0,
            REG_SZ,
            data_w.as_ptr() as *const u8,
            (data_w.len() * 2) as u32,
        )
    };
    unsafe { RegCloseKey(hkey) };
    if wstatus != 0 {
        return Err(AppError::io(format!(
            "Failed updating DisplayVersion in HKCU\\{subkey} (error {wstatus})"
        )));
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn update_installed_display_version(_new_version: &str) -> Result<(), AppError> {
    Ok(())
}

/// Idempotent commit called ONLY after the new `reelfinch.exe` reports healthy.
pub fn commit_update_tx(
    app_dir: &Path,
    package_kind: &str,
    expected_version: &str,
) -> Result<bool, AppError> {
    let journal_path = app_dir.join(TX_JOURNAL_FILE);
    if !journal_path.is_file() {
        return Ok(false);
    }
    let raw = fs::read_to_string(&journal_path)
        .map_err(|e| AppError::io(format!("Cannot read update tx journal: {e}")))?;
    let mut journal: UpdateTxJournal = serde_json::from_str(&raw)
        .map_err(|e| AppError::io(format!("Corrupt update tx journal: {e}")))?;

    if !expected_version.is_empty() && journal.to_version != expected_version {
        return Ok(false);
    }

    if package_kind.eq_ignore_ascii_case("installed")
        || journal.package_kind.eq_ignore_ascii_case("installed")
    {
        update_installed_display_version(&journal.to_version)?;
    }

    journal.state = "committed".to_string();
    let _ = save_tx_journal(app_dir, &mut journal);

    let bdir = app_dir.join(&journal.backup_dir);
    let _ = fs::remove_dir_all(&bdir);
    if let Some(ref sdir) = journal.staging_dir {
        let p = PathBuf::from(sdir);
        if p.exists() {
            let _ = fs::remove_dir_all(&p);
        }
    }
    let _ = fs::remove_file(app_dir.join(HEALTH_OK_FILE));
    let _ = fs::remove_file(&journal_path);
    Ok(true)
}

/// Unified startup recovery executed for BOTH Installed and Portable modes before UI boots.
/// - `committed`: removes stale backup/journal.
/// - `pending_health_check`: commits if health signal matches `to_version`, else leaves backup intact (never falsely rolls back!).
/// - `staging` / `swapping` / `verifying` / `rolling_back`: rolls back every file and verifies SHA-256.
pub fn recover_interrupted_tx(app_dir: &Path) -> Result<RecoveryOutcome, AppError> {
    let journal_path = app_dir.join(TX_JOURNAL_FILE);
    if !journal_path.is_file() {
        return Ok(RecoveryOutcome::None);
    }
    let raw = fs::read_to_string(&journal_path)
        .map_err(|e| AppError::io(format!("Cannot read update transaction journal: {e}")))?;
    let mut journal: UpdateTxJournal = serde_json::from_str(&raw)
        .map_err(|e| AppError::io(format!("Corrupt update transaction journal: {e}")))?;

    if journal.state == "committed" {
        let _ = fs::remove_dir_all(app_dir.join(&journal.backup_dir));
        let _ = fs::remove_file(app_dir.join(HEALTH_OK_FILE));
        let _ = fs::remove_file(&journal_path);
        return Ok(RecoveryOutcome::Committed {
            to_version: journal.to_version,
        });
    }

    if journal.state == "pending_health_check" {
        if let Some(health) = read_health_ok_signal(app_dir) {
            if health.version == journal.to_version {
                let pkg = journal.package_kind.clone();
                let to_v = journal.to_version.clone();
                let _ = commit_update_tx(app_dir, &pkg, &to_v)?;
                return Ok(RecoveryOutcome::Committed { to_version: to_v });
            }
        }
        // Keep .rf_update_backup intact until a healthy launch commits it.
        return Ok(RecoveryOutcome::PendingHealthCheck {
            to_version: journal.to_version,
        });
    }

    let from_v = journal.from_version.clone();
    let to_v = journal.to_version.clone();
    let prev_state = journal.state.clone();
    rollback_tx(app_dir, &mut journal)?;
    let _ = write_rollback_notice(
        app_dir,
        &from_v,
        &to_v,
        &format!("Interrupted update recovered from state '{prev_state}'."),
    );
    Ok(RecoveryOutcome::RolledBack {
        from_version: from_v,
        to_version: to_v,
        prev_state,
    })
}

/// Apply a verified staged core directory into `target_app_dir` (Installed or Portable).
/// Replaces `reelfinch.exe` LAST, backs up retired files, and keeps `.rf_update_backup`
/// when `defer_commit == true` so commit waits for the post-launch health-ok signal.
pub fn apply_staged_core_update(
    staging_dir: &Path,
    target_app_dir: &Path,
    package_kind: &str,
    from_version: &str,
    fail_after_files: Option<usize>,
    defer_commit: bool,
) -> Result<(CorePackageManifest, usize), AppError> {
    // Refuse to start a new swap until any prior interrupted swap recovers cleanly.
    let prior = recover_interrupted_tx(target_app_dir)?;
    if matches!(prior, RecoveryOutcome::PendingHealthCheck { .. }) {
        // Still allow a new swap only after explicit recovery; avoid clobbering uncommitted backup silently.
        return Err(AppError::io(
            "A previous update is still awaiting health confirmation. Restart ReelFinch once before applying another update.",
        ));
    }

    let manifest = verify_staging_dir(staging_dir)?;
    let to_version = manifest.version.clone();

    let backup_dir = target_app_dir.join(BACKUP_DIR_NAME);
    if backup_dir.exists() {
        let _ = fs::remove_dir_all(&backup_dir);
    }
    fs::create_dir_all(&backup_dir)
        .map_err(|e| AppError::io(format!("Create update backup dir failed: {e}")))?;

    let mut journal = UpdateTxJournal {
        state: "staging".to_string(),
        from_version: from_version.to_string(),
        to_version: to_version.clone(),
        package_kind: package_kind.to_string(),
        backup_dir: BACKUP_DIR_NAME.to_string(),
        staging_dir: Some(staging_dir.to_string_lossy().to_string()),
        touched_files: Vec::new(),
        restore_errors: Vec::new(),
        updated_at_ms: now_ms(),
    };
    save_tx_journal(target_app_dir, &mut journal)?;

    // Discover retired files listed in the previously installed rf_manifest.json (strictly allow-listed).
    let mut new_set: HashSet<String> = manifest
        .files
        .iter()
        .map(|f| f.path.replace('\\', "/").to_ascii_lowercase())
        .collect();
    new_set.insert(CORE_MANIFEST_FILE.to_string());

    let mut retired_files: Vec<String> = Vec::new();
    let old_manifest_path = target_app_dir.join(CORE_MANIFEST_FILE);
    if old_manifest_path.is_file() {
        if let Ok(raw) = fs::read_to_string(&old_manifest_path) {
            if let Ok(old_m) = serde_json::from_str::<CorePackageManifest>(&raw) {
                for old_entry in old_m.files {
                    if let Ok(norm) = validate_core_rel_path(&old_entry.path) {
                        if !new_set.contains(&norm.to_ascii_lowercase()) {
                            retired_files.push(norm);
                        }
                    }
                }
            }
        }
    }

    // Order: (1) non-reelfinch.exe new/updated files, (2) rf_manifest.json, (3) retired files, (4) reelfinch.exe LAST.
    let mut apply_list: Vec<String> = manifest
        .files
        .iter()
        .map(|f| f.path.replace('\\', "/"))
        .filter(|p| !p.eq_ignore_ascii_case("reelfinch.exe"))
        .collect();
    apply_list.push(CORE_MANIFEST_FILE.to_string());

    let has_main_exe = manifest
        .files
        .iter()
        .any(|f| f.path.replace('\\', "/").eq_ignore_ascii_case("reelfinch.exe"));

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

    let backup_file_into_journal =
        |rel_norm: &str, journal_ref: &mut UpdateTxJournal| -> Result<PathBuf, AppError> {
            let dest = target_app_dir.join(rel_norm.replace('/', std::path::MAIN_SEPARATOR_STR));
            let (had_backup, backup_rel, old_sha256) = if dest.is_file() {
                let bak_path = backup_dir.join(rel_norm.replace('/', std::path::MAIN_SEPARATOR_STR));
                if let Some(bp) = bak_path.parent() {
                    fs::create_dir_all(bp)
                        .map_err(|e| AppError::io(format!("Create backup subdir failed: {e}")))?;
                }
                let existing_bytes = fs::read(&dest)
                    .map_err(|e| AppError::io(format!("Read existing file for backup failed: {e}")))?;
                let digest = sha256_hex_bytes(&existing_bytes);
                atomic_write(&bak_path, &existing_bytes)?;
                (true, Some(rel_norm.to_string()), Some(digest))
            } else {
                (false, None, None)
            };
            journal_ref.touched_files.push(TouchedFileRecord {
                rel_path: rel_norm.to_string(),
                had_backup,
                backup_rel,
                old_sha256,
            });
            save_tx_journal(target_app_dir, journal_ref)?;
            Ok(dest)
        };

    let mut count = 0usize;

    // Step 1: Apply non-main files.
    for rel_norm in &apply_list {
        let src = staging_dir.join(rel_norm.replace('/', std::path::MAIN_SEPARATOR_STR));
        let dest = match backup_file_into_journal(rel_norm, &mut journal) {
            Ok(d) => d,
            Err(e) => {
                let _ = rollback_tx(target_app_dir, &mut journal);
                return Err(e);
            }
        };
        let bytes = match fs::read(&src) {
            Ok(b) => b,
            Err(e) => {
                let _ = rollback_tx(target_app_dir, &mut journal);
                return Err(AppError::io(format!("Read staged '{rel_norm}' failed: {e}")));
            }
        };
        if let Err(e) = write_replacing_locked_file(&dest, &bytes) {
            let rb = rollback_tx(target_app_dir, &mut journal);
            let suffix = rb.err().map(|r| format!(" ({})", r.message)).unwrap_or_default();
            return Err(AppError::io(format!("{}{suffix}", e.message)));
        }
        count += 1;

        #[cfg(feature = "test-updater-overrides")]
        if let (Some(limit), Some(ref pf)) = (pause_after, &pause_file) {
            if count == limit {
                let _ = fs::write(pf, format!("PAUSED_MID_SWAP count={count}"));
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(1));
                }
            }
        }
        if let Some(limit) = fail_after_files {
            if count >= limit {
                rollback_tx(target_app_dir, &mut journal)?;
                return Err(AppError::io(format!(
                    "Simulated mid-swap failure after {count} file(s); rolled back cleanly."
                )));
            }
        }
    }

    // Step 2: Back up and remove retired files from prior rf_manifest.json.
    for retired in &retired_files {
        let dest = target_app_dir.join(retired.replace('/', std::path::MAIN_SEPARATOR_STR));
        if !dest.is_file() {
            continue;
        }
        if let Err(e) = backup_file_into_journal(retired, &mut journal) {
            let _ = rollback_tx(target_app_dir, &mut journal);
            return Err(e);
        }
        if let Err(e) = fs::remove_file(&dest) {
            let _ = rollback_tx(target_app_dir, &mut journal);
            return Err(AppError::io(format!("Remove retired file '{retired}' failed: {e}")));
        }
        count += 1;
    }

    // Step 3: Replace reelfinch.exe LAST so any earlier failure leaves old executable intact!
    if has_main_exe {
        let src = staging_dir.join("reelfinch.exe");
        let dest = match backup_file_into_journal("reelfinch.exe", &mut journal) {
            Ok(d) => d,
            Err(e) => {
                let _ = rollback_tx(target_app_dir, &mut journal);
                return Err(e);
            }
        };
        let bytes = match fs::read(&src) {
            Ok(b) => b,
            Err(e) => {
                let _ = rollback_tx(target_app_dir, &mut journal);
                return Err(AppError::io(format!("Read staged reelfinch.exe failed: {e}")));
            }
        };
        if let Err(e) = write_replacing_locked_file(&dest, &bytes) {
            let rb = rollback_tx(target_app_dir, &mut journal);
            let suffix = rb.err().map(|r| format!(" ({})", r.message)).unwrap_or_default();
            return Err(AppError::io(format!("{}{suffix}", e.message)));
        }
        count += 1;

        #[cfg(feature = "test-updater-overrides")]
        if let (Some(limit), Some(ref pf)) = (pause_after, &pause_file) {
            if count == limit {
                let _ = fs::write(pf, format!("PAUSED_MID_SWAP count={count}"));
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(1));
                }
            }
        }
        if let Some(limit) = fail_after_files {
            if count >= limit {
                rollback_tx(target_app_dir, &mut journal)?;
                return Err(AppError::io(format!(
                    "Simulated mid-swap failure after {count} file(s); rolled back cleanly."
                )));
            }
        }
    }

    let _ = fs::remove_file(target_app_dir.join(HEALTH_OK_FILE));
    if defer_commit {
        journal.state = "pending_health_check".to_string();
        save_tx_journal(target_app_dir, &mut journal)?;
    } else {
        journal.state = "verifying".to_string();
        save_tx_journal(target_app_dir, &mut journal)?;
        commit_update_tx(target_app_dir, package_kind, &to_version)?;
    }

    Ok((manifest, count))
}

/// Immediately restore the previous version after a launched new `reelfinch.exe` crashes (non-zero exit).
pub fn rollback_after_crash(
    app_dir: &Path,
    detail: &str,
) -> Result<RollbackNotice, AppError> {
    let journal_path = app_dir.join(TX_JOURNAL_FILE);
    let raw = fs::read_to_string(&journal_path)
        .map_err(|e| AppError::io(format!("Cannot read tx journal for crash rollback: {e}")))?;
    let mut journal: UpdateTxJournal = serde_json::from_str(&raw)
        .map_err(|e| AppError::io(format!("Corrupt tx journal for crash rollback: {e}")))?;
    let from_v = journal.from_version.clone();
    let to_v = journal.to_version.clone();
    rollback_tx(app_dir, &mut journal)?;
    write_rollback_notice(app_dir, &from_v, &to_v, detail)?;
    Ok(RollbackNotice {
        restored_version: from_v,
        failed_version: to_v,
        detail: detail.to_string(),
        created_at_ms: now_ms(),
    })
}
