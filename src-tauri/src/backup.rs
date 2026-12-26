use crate::error::AppError;
use crate::models::{BackupExportResult, BackupImportResult, PersistedSettings};
use crate::store::{
    format_archive_text, parse_archive_text, AppStore, PersistedHistory, HISTORY_VERSION,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use subtle::ConstantTimeEq;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub const BACKUP_FORMAT_RF: &str = "reelfinch_backup_v1";
const ACCEPTED_FORMATS: &[&str] = &[BACKUP_FORMAT_RF, "byload_backup_v1", "ytdn_backup_v1"];
const MAX_BACKUP_ENTRY_BYTES: u64 = 32 * 1024 * 1024;
const REQUIRED_PAYLOADS: &[&str] = &["settings.json", "history.json", "archive.txt"];

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BackupManifest {
    format: String,
    created_at: String,
    hashes: BTreeMap<String, String>,
}

pub fn sha256_hex_lower(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn validate_zip_entry_name(name: &str) -> Result<(), AppError> {
    let norm = name.replace('\\', "/");
    if norm.is_empty() || norm.starts_with('/') || norm.contains(':') {
        return Err(AppError::security(format!(
            "Unsafe backup archive entry path blocked: {name}"
        )));
    }
    for seg in norm.split('/') {
        if seg == ".." {
            return Err(AppError::security(format!(
                "Backup archive traversal entry blocked: {name}"
            )));
        }
    }
    Ok(())
}

fn read_bounded_entry<R: Read>(mut reader: R, name: &str) -> Result<Vec<u8>, AppError> {
    let mut buf = Vec::new();
    let mut limited = (&mut reader).take(MAX_BACKUP_ENTRY_BYTES + 1);
    limited
        .read_to_end(&mut buf)
        .map_err(|e| AppError::io(format!("Failed reading backup entry '{name}': {e}")))?;
    if (buf.len() as u64) > MAX_BACKUP_ENTRY_BYTES {
        return Err(AppError::security(format!(
            "Backup entry '{name}' exceeds maximum allowed size (32 MiB)"
        )));
    }
    Ok(buf)
}

pub fn export_backup_zip(store: &AppStore, out_zip_path: &Path) -> Result<BackupExportResult, AppError> {
    let parent = out_zip_path
        .parent()
        .ok_or_else(|| AppError::invalid_input("Backup output path must include a parent directory."))?;
    fs::create_dir_all(parent)
        .map_err(|e| AppError::io(format!("Cannot create backup output directory: {e}")))?;

    let mut settings = store.load_persisted_settings()?;
    // Portable backup must NEVER include DPAPI-bound or plaintext proxy credentials.
    settings.proxy_url = String::new();
    let history = store.load_history()?;
    let archive_entries = store.load_archive_entries()?;

    let settings_bytes = serde_json::to_vec_pretty(&settings)
        .map_err(|e| AppError::internal(format!("serialize settings failed: {e}")))?;
    let history_bytes = serde_json::to_vec_pretty(&PersistedHistory {
        version: HISTORY_VERSION,
        entries: history.clone(),
    })
    .map_err(|e| AppError::internal(format!("serialize history failed: {e}")))?;
    let archive_bytes = format_archive_text(&archive_entries).into_bytes();

    let mut hashes = BTreeMap::new();
    hashes.insert("settings.json".to_string(), sha256_hex_lower(&settings_bytes));
    hashes.insert("history.json".to_string(), sha256_hex_lower(&history_bytes));
    hashes.insert("archive.txt".to_string(), sha256_hex_lower(&archive_bytes));

    let manifest = BackupManifest {
        format: BACKUP_FORMAT_RF.to_string(),
        created_at: Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        hashes,
    };
    let manifest_bytes = serde_json::to_vec_pretty(&manifest)
        .map_err(|e| AppError::internal(format!("serialize manifest failed: {e}")))?;

    let tmp_path = parent.join(format!(
        ".rf_backup_{}.tmp",
        uuid::Uuid::new_v4().simple()
    ));

    let write_res: Result<(), AppError> = (|| {
        let file = File::create(&tmp_path)
            .map_err(|e| AppError::io(format!("create backup temp file failed: {e}")))?;
        let mut writer = ZipWriter::new(file);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        for (name, bytes) in [
            ("manifest.json", manifest_bytes.as_slice()),
            ("settings.json", settings_bytes.as_slice()),
            ("history.json", history_bytes.as_slice()),
            ("archive.txt", archive_bytes.as_slice()),
        ] {
            writer
                .start_file(name, opts)
                .map_err(|e| AppError::io(format!("zip start_file '{name}' failed: {e}")))?;
            writer
                .write_all(bytes)
                .map_err(|e| AppError::io(format!("zip write '{name}' failed: {e}")))?;
        }
        let finished = writer
            .finish()
            .map_err(|e| AppError::io(format!("zip finalize failed: {e}")))?;
        finished
            .sync_all()
            .map_err(|e| AppError::io(format!("backup fsync failed: {e}")))?;
        Ok(())
    })();

    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(e);
    }

    if let Err(e) = fs::rename(&tmp_path, out_zip_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(AppError::io(format!("commit backup zip failed: {e}")));
    }

    Ok(BackupExportResult {
        path: out_zip_path.to_string_lossy().to_string(),
        format: BACKUP_FORMAT_RF.to_string(),
        history_count: history.len(),
        archive_count: archive_entries.len(),
        proxy_stripped: true,
    })
}

pub fn import_backup_zip(store: &AppStore, in_zip_path: &Path) -> Result<BackupImportResult, AppError> {
    import_backup_zip_with_hook(store, in_zip_path, |_step| Ok(()))
}

/// Validates ZIP safety, manifest, and constant-time SHA-256 hashes before committing all 3 files
/// transactionally with automatic rollback. `after_step_hook` is used by adversarial tests to inject
/// mid-restore failures.
pub fn import_backup_zip_with_hook<F>(
    store: &AppStore,
    in_zip_path: &Path,
    after_step_hook: F,
) -> Result<BackupImportResult, AppError>
where
    F: FnMut(usize) -> Result<(), AppError>,
{
    if !in_zip_path.is_file() {
        return Err(AppError::not_found("Backup file does not exist."));
    }
    let file = File::open(in_zip_path)
        .map_err(|e| AppError::io(format!("Cannot open backup file: {e}")))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| AppError::verification(format!("Invalid ZIP backup archive: {e}")))?;

    // Check every entry name and uncompressed size metadata before extracting anything.
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| AppError::verification(format!("Corrupt ZIP entry header: {e}")))?;
        let name = entry
            .name()
            .map_err(|e| AppError::verification(format!("Invalid ZIP entry name: {e}")))?
            .to_string();
        validate_zip_entry_name(&name)?;
        if entry.size() > MAX_BACKUP_ENTRY_BYTES {
            return Err(AppError::security(format!(
                "Backup entry '{name}' exceeds 32 MiB limit"
            )));
        }
    }

    let manifest_bytes = {
        let entry = archive
            .by_name("manifest.json")
            .map_err(|_| AppError::verification("Backup archive is missing manifest.json"))?;
        read_bounded_entry(entry, "manifest.json")?
    };

    let manifest: BackupManifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|e| AppError::verification(format!("Invalid manifest.json: {e}")))?;
    if !ACCEPTED_FORMATS.contains(&manifest.format.as_str()) {
        return Err(AppError::verification(format!(
            "Unsupported backup format '{}'",
            manifest.format
        )));
    }

    let mut raw_blobs: BTreeMap<&str, Vec<u8>> = BTreeMap::new();
    for &req in REQUIRED_PAYLOADS {
        let expected = manifest
            .hashes
            .get(req)
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| s.len() == 64)
            .ok_or_else(|| {
                AppError::verification(format!("Missing or invalid SHA-256 hash for '{req}'"))
            })?;
        let entry = archive
            .by_name(req)
            .map_err(|_| AppError::verification(format!("Missing required backup file '{req}'")))?;
        let blob = read_bounded_entry(entry, req)?;
        let actual = sha256_hex_lower(&blob);
        if !bool::from(actual.as_bytes().ct_eq(expected.as_bytes())) {
            return Err(AppError::verification(format!(
                "Checksum mismatch for '{req}' in backup archive"
            )));
        }
        raw_blobs.insert(req, blob);
    }

    let settings_raw = raw_blobs
        .get("settings.json")
        .ok_or_else(|| AppError::verification("Missing settings.json"))?;
    let history_raw = raw_blobs
        .get("history.json")
        .ok_or_else(|| AppError::verification("Missing history.json"))?;
    let archive_raw = raw_blobs
        .get("archive.txt")
        .ok_or_else(|| AppError::verification("Missing archive.txt"))?;

    // Validate JSON structures and UTF-8 BEFORE touching any live file.
    let settings_val: Value = serde_json::from_slice(settings_raw)
        .map_err(|e| AppError::verification(format!("Invalid settings.json: {e}")))?;
    if !settings_val.is_object() {
        return Err(AppError::verification("settings.json root must be a JSON object"));
    }
    let normalized_settings = parse_settings_compat(&settings_val);
    let settings_out = serde_json::to_vec_pretty(&normalized_settings)
        .map_err(|e| AppError::internal(format!("serialize restored settings failed: {e}")))?;

    let history_val: Value = serde_json::from_slice(history_raw)
        .map_err(|e| AppError::verification(format!("Invalid history.json: {e}")))?;
    let entries_arr = history_val
        .get("entries")
        .and_then(Value::as_array)
        .ok_or_else(|| AppError::verification("history.json must contain an 'entries' array"))?;
    let converted_history = crate::migration::convert_history_values(entries_arr);
    let history_out = serde_json::to_vec_pretty(&PersistedHistory {
        version: HISTORY_VERSION,
        entries: converted_history.clone(),
    })
    .map_err(|e| AppError::internal(format!("serialize restored history failed: {e}")))?;

    let archive_text = std::str::from_utf8(archive_raw)
        .map_err(|_| AppError::verification("archive.txt is not valid UTF-8"))?;
    let archive_entries = parse_archive_text(archive_text);
    let archive_out = format_archive_text(&archive_entries).into_bytes();

    // Commit all 3 files as one transactional unit with rollback on any error.
    let writes = vec![
        (store.settings_path.clone(), settings_out),
        (store.history_path.clone(), history_out),
        (store.archive_path.clone(), archive_out),
    ];
    store.commit_files_transactional(&writes, after_step_hook)?;

    Ok(BackupImportResult {
        format: manifest.format,
        settings_restored: true,
        history_count: converted_history.len(),
        archive_count: archive_entries.len(),
    })
}

fn parse_settings_compat(val: &Value) -> PersistedSettings {
    crate::migration::convert_legacy_settings_value(val, false).0
}
