use crate::error::{sanitize_sensitive_text, AppError};
use crate::portable::current_package_kind;
use crate::store::atomic_write;
use crate::updater::verify_update_payload;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;
use subtle::ConstantTimeEq;
use url::Url;
use zip::ZipArchive;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const MAX_MANIFEST_BYTES: usize = 256 * 1024;
const MAX_PACKAGE_BYTES: usize = 250 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppUpdateManifest {
    pub version: String,
    pub package_kind: String,
    pub url: String,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub signature: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppUpdateStatus {
    pub current_version: String,
    pub package_kind: String,
    pub status: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub staged_path: Option<String>,
    pub manifest_url: Option<String>,
    pub last_message: Option<String>,
    pub error_code: Option<String>,
}

/// Resolve the update manifest URL for the current package kind.
/// `REELFINCH_APP_UPDATE_URL` override is restricted strictly to `127.0.0.1` / `localhost`.
pub fn resolve_app_update_url(package_kind: &str) -> Result<Option<String>, AppError> {
    if let Ok(raw) = std::env::var("REELFINCH_APP_UPDATE_URL") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            let parsed = Url::parse(trimmed)
                .map_err(|_| AppError::invalid_input("Invalid REELFINCH_APP_UPDATE_URL."))?;
            let host = parsed.host_str().unwrap_or("");
            if host != "127.0.0.1" && host != "localhost" {
                return Err(AppError::security(
                    "REELFINCH_APP_UPDATE_URL must target 127.0.0.1 or localhost.",
                ));
            }
            return Ok(Some(trimmed.to_string()));
        }
    }
    let _ = package_kind;
    // Production endpoint intentionally unset until public hosting & signing key are configured (RF07).
    Ok(None)
}

/// Resolve trusted Minisign public key from `REELFINCH_APP_UPDATE_PUBKEY_FILE` (for local verification)
/// or embedded production key (empty until release signing key is provisioned).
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
    Err(AppError::verification(
        "No production app update public key is embedded in this unsigned release candidate.",
    ))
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

/// Parse simple dotted semver `MAJOR.MINOR.PATCH` to compare whether `candidate` is newer than `current`.
pub fn is_version_newer(current: &str, candidate: &str) -> bool {
    fn parse(v: &str) -> (u64, u64, u64) {
        let clean = v.trim().trim_start_matches(['v', 'V']);
        let core = clean.split('-').next().unwrap_or(clean);
        let mut parts = core.split('.');
        let maj = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        let min = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        let pat = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        (maj, min, pat)
    }
    parse(candidate) > parse(current)
}

fn sha256_verify_hex(data: &[u8], expected_hex: &str) -> Result<(), AppError> {
    let clean = expected_hex.trim().to_ascii_lowercase();
    if clean.len() != 64 || !clean.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(AppError::verification("Malformed SHA-256 digest in update manifest."));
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
    let pkg = current_package_kind().to_string();
    let manifest_url = resolve_app_update_url(&pkg).ok().flatten();
    AppUpdateStatus {
        current_version: APP_VERSION.to_string(),
        package_kind: pkg,
        status: if manifest_url.is_some() { "idle" } else { "unconfigured" }.to_string(),
        latest_version: None,
        update_available: false,
        staged_path: None,
        manifest_url,
        last_message: None,
        error_code: None,
    }
}

/// Fetch manifest and validate package kind (does not download payload yet).
pub fn check_app_update(package_kind: &str) -> Result<AppUpdateStatus, AppError> {
    let Some(manifest_url) = resolve_app_update_url(package_kind)? else {
        return Ok(AppUpdateStatus {
            current_version: APP_VERSION.to_string(),
            package_kind: package_kind.to_string(),
            status: "unconfigured".to_string(),
            latest_version: None,
            update_available: false,
            staged_path: None,
            manifest_url: None,
            last_message: Some(
                "Signed update endpoint is not configured in this local release candidate.".to_string(),
            ),
            error_code: None,
        });
    };
    let raw = fetch_http_bytes(&manifest_url, MAX_MANIFEST_BYTES)?;
    let manifest: AppUpdateManifest = serde_json::from_slice(&raw)
        .map_err(|e| AppError::verification(format!("Invalid app update manifest JSON: {e}")))?;
    validate_manifest_package_kind(&manifest, package_kind)?;
    let newer = is_version_newer(APP_VERSION, &manifest.version);
    Ok(AppUpdateStatus {
        current_version: APP_VERSION.to_string(),
        package_kind: package_kind.to_string(),
        status: if newer { "available" } else { "up_to_date" }.to_string(),
        latest_version: Some(manifest.version.clone()),
        update_available: newer,
        staged_path: None,
        manifest_url: Some(manifest_url),
        last_message: Some(if newer {
            format!("Signed {} update {} is available.", package_kind, manifest.version)
        } else {
            format!("ReelFinch {} is up to date.", APP_VERSION)
        }),
        error_code: None,
    })
}

/// Download, strictly validate package kind, verify Minisign signature (and optional SHA-256),
/// and stage the verified artifact into `<staging_dir>` without mutating running binaries.
pub fn download_and_verify_app_update(
    manifest_url_opt: Option<&str>,
    package_kind: &str,
    trusted_pubkey_override: Option<&str>,
    staging_dir: &Path,
) -> Result<AppUpdateStatus, AppError> {
    let manifest_url = match manifest_url_opt.map(str::trim).filter(|s| !s.is_empty()) {
        Some(u) => {
            let parsed = Url::parse(u)
                .map_err(|_| AppError::invalid_input("Malformed update manifest URL."))?;
            let host = parsed.host_str().unwrap_or("");
            if parsed.scheme() == "http" && host != "127.0.0.1" && host != "localhost" {
                return Err(AppError::security(
                    "HTTP app update manifests are only permitted on 127.0.0.1/localhost.",
                ));
            }
            u.to_string()
        }
        None => resolve_app_update_url(package_kind)?.ok_or_else(|| {
            AppError::verification("Signed update endpoint is not configured.")
        })?,
    };

    let manifest_bytes = fetch_http_bytes(&manifest_url, MAX_MANIFEST_BYTES)?;
    let manifest: AppUpdateManifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|e| AppError::verification(format!("Invalid update manifest JSON: {e}")))?;

    // 1. Cross-package kind check BEFORE downloading payload.
    validate_manifest_package_kind(&manifest, package_kind)?;

    // 2. Signature presence check BEFORE downloading payload.
    if manifest
        .signature
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_none()
    {
        return Err(AppError::verification(
            "rejected: update manifest signature is missing",
        ));
    }

    // 3. Resolve trusted public key.
    let pubkey = match trusted_pubkey_override.map(str::trim).filter(|s| !s.is_empty()) {
        Some(pk) => pk.to_string(),
        None => resolve_trusted_pubkey()?,
    };

    // 4. Validate download URL endpoint and fetch payload bytes.
    let dl_parsed = Url::parse(&manifest.url)
        .map_err(|_| AppError::security("Malformed update download URL."))?;
    let dl_host = dl_parsed.host_str().unwrap_or("");
    if dl_parsed.scheme() == "http" && dl_host != "127.0.0.1" && dl_host != "localhost" {
        return Err(AppError::security(
            "HTTP update payload downloads are restricted strictly to loopback test servers.",
        ));
    }
    let payload = fetch_http_bytes(&manifest.url, MAX_PACKAGE_BYTES)?;

    // 5. Optional SHA-256 check + mandatory Minisign cryptographic signature check.
    if let Some(ref sha) = manifest.sha256 {
        sha256_verify_hex(&payload, sha)?;
    }
    verify_update_payload(&pubkey, manifest.signature.as_deref(), &payload)?;

    // 6. Stage verified artifact safely.
    fs::create_dir_all(staging_dir)
        .map_err(|e| AppError::io(format!("Create app update staging dir failed: {e}")))?;
    let ext = if package_kind.eq_ignore_ascii_case("portable") {
        "zip"
    } else {
        "exe"
    };
    let safe_ver: String = manifest
        .version
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '_' || *c == '-')
        .collect();
    let staged_file = staging_dir.join(format!("ReelFinch_{safe_ver}_{package_kind}.{ext}"));
    atomic_write(&staged_file, &payload)?;

    Ok(AppUpdateStatus {
        current_version: APP_VERSION.to_string(),
        package_kind: package_kind.to_string(),
        status: "verified_staged".to_string(),
        latest_version: Some(manifest.version.clone()),
        update_available: is_version_newer(APP_VERSION, &manifest.version),
        staged_path: Some(staged_file.to_string_lossy().to_string()),
        manifest_url: Some(manifest_url),
        last_message: Some(format!(
            "Verified Minisign signature for {} {} and staged cleanly.",
            package_kind, manifest.version
        )),
        error_code: None,
    })
}

/// Apply a verified Portable Lite ZIP update into `target_app_dir` while strictly preserving `data/` and `downloads/`.
/// Supports `fail_after_files` injection so tests prove interrupted updates roll back completely!
pub fn apply_portable_zip_with_rollback(
    zip_path: &Path,
    target_app_dir: &Path,
    fail_after_files: Option<usize>,
) -> Result<usize, AppError> {
    let fh = File::open(zip_path)
        .map_err(|e| AppError::io(format!("Cannot open portable update ZIP: {e}")))?;
    let mut archive = ZipArchive::new(fh)
        .map_err(|e| AppError::verification(format!("Invalid portable update ZIP: {e}")))?;

    let backup_dir = target_app_dir.join(".rf_update_backup");
    let _ = fs::remove_dir_all(&backup_dir);
    fs::create_dir_all(&backup_dir)
        .map_err(|e| AppError::io(format!("Create portable backup dir failed: {e}")))?;

    let mut applied_entries: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
    let mut count = 0usize;

    let rollback = |entries: &[(PathBuf, Option<PathBuf>)], bdir: &Path| {
        for (dest, bak_opt) in entries.iter().rev() {
            match bak_opt {
                Some(bak) if bak.is_file() => {
                    let _ = fs::copy(bak, dest);
                }
                _ => {
                    let _ = fs::remove_file(dest);
                }
            }
        }
        let _ = fs::remove_dir_all(bdir);
    };

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| AppError::verification(format!("ZIP entry error: {e}")))?;
        let raw_name = match entry.name() {
            Ok(name) => name.replace('\\', "/"),
            Err(e) => {
                rollback(&applied_entries, &backup_dir);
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
            rollback(&applied_entries, &backup_dir);
            return Err(AppError::security(
                "Portable update ZIP contains unsafe path traversal entry.",
            ));
        }
        // NEVER touch user data or downloads inside Portable directory!
        let first_seg = raw_name.split('/').next().unwrap_or("");
        if first_seg.eq_ignore_ascii_case("data")
            || first_seg.eq_ignore_ascii_case("downloads")
            || first_seg.eq_ignore_ascii_case(".rf_update_backup")
        {
            continue;
        }

        let dest = target_app_dir.join(rel);
        if let Some(parent) = dest.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                rollback(&applied_entries, &backup_dir);
                return Err(AppError::io(format!("Create dir failed: {e}")));
            }
        }

        let bak_opt = if dest.is_file() {
            let bak_path = backup_dir.join(rel);
            if let Some(bp) = bak_path.parent() {
                let _ = fs::create_dir_all(bp);
            }
            if let Err(e) = fs::copy(&dest, &bak_path) {
                rollback(&applied_entries, &backup_dir);
                return Err(AppError::io(format!("Backup existing portable file failed: {e}")));
            }
            Some(bak_path)
        } else {
            None
        };

        let mut buf = Vec::new();
        if let Err(e) = entry.read_to_end(&mut buf) {
            rollback(&applied_entries, &backup_dir);
            return Err(AppError::verification(format!("Read ZIP entry failed: {e}")));
        }
        if let Err(e) = write_replacing_locked_exe(&dest, &buf) {
            applied_entries.push((dest, bak_opt));
            rollback(&applied_entries, &backup_dir);
            return Err(e);
        }

        applied_entries.push((dest, bak_opt));
        count += 1;

        if let Some(limit) = fail_after_files {
            if count >= limit {
                rollback(&applied_entries, &backup_dir);
                return Err(AppError::io(sanitize_sensitive_text(&format!(
                    "Simulated mid-swap failure after {count} file(s); rolled back cleanly."
                ))));
            }
        }
    }

    let _ = fs::remove_dir_all(&backup_dir);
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

fn fetch_http_bytes(raw_url: &str, max_bytes: usize) -> Result<Vec<u8>, AppError> {
    let parsed = Url::parse(raw_url)
        .map_err(|_| AppError::invalid_input("Invalid update URL."))?;
    let host = parsed.host_str().unwrap_or("");
    if parsed.scheme() != "http" || (host != "127.0.0.1" && host != "localhost") {
        return Err(AppError::security(
            "Direct HTTP update fetch is restricted strictly to 127.0.0.1/localhost.",
        ));
    }
    let port = parsed.port_or_known_default().unwrap_or(80);
    let path_q = match parsed.query() {
        Some(q) => format!("{}?{q}", parsed.path()),
        None => parsed.path().to_string(),
    };
    let addr = format!("{host}:{port}");
    let mut stream = TcpStream::connect(&addr)
        .map_err(|e| AppError::io(format!("Update server unreachable: {e}")))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let req = format!(
        "GET {path_q} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| AppError::io(format!("Update request write failed: {e}")))?;

    let mut raw = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if raw.len().saturating_add(n) > max_bytes.saturating_add(32_768) {
                    return Err(AppError::verification("Update download exceeded size cap."));
                }
                raw.extend_from_slice(&chunk[..n]);
            }
            Err(e) => return Err(AppError::io(format!("Update read failed: {e}"))),
        }
    }
    let Some(sep) = raw.windows(4).position(|w| w == b"\r\n\r\n") else {
        return Err(AppError::verification("Malformed HTTP response from update server."));
    };
    let head = String::from_utf8_lossy(&raw[..sep]);
    let code = head
        .lines()
        .next()
        .unwrap_or("")
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    if !(200..300).contains(&code) {
        return Err(AppError::io(format!("Update server returned HTTP {code}.")));
    }
    let body = raw[sep + 4..].to_vec();
    if body.len() > max_bytes {
        return Err(AppError::verification("Update payload exceeded size cap."));
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    #[test]
    fn rejects_cross_package_manifests_and_compares_versions() {
        assert!(is_version_newer("1.0.0", "1.0.1"));
        assert!(!is_version_newer("1.0.1", "1.0.0"));
        assert!(!is_version_newer("1.0.0", "1.0.0"));

        let inst_m = AppUpdateManifest {
            version: "1.0.1".into(),
            package_kind: "installer".into(),
            url: "http://127.0.0.1/ReelFinch_1.0.1_x64-setup.exe".into(),
            sha256: None,
            signature: Some("sig".into()),
            notes: None,
        };
        let port_m = AppUpdateManifest {
            version: "1.0.1".into(),
            package_kind: "portable".into(),
            url: "http://127.0.0.1/ReelFinch_1.0.1_x64-portable.zip".into(),
            sha256: None,
            signature: Some("sig".into()),
            notes: None,
        };
        assert!(validate_manifest_package_kind(&inst_m, "installer").is_ok());
        assert!(validate_manifest_package_kind(&inst_m, "portable").is_err());
        assert!(validate_manifest_package_kind(&port_m, "portable").is_ok());
        assert!(validate_manifest_package_kind(&port_m, "installer").is_err());
    }

    #[test]
    fn interrupted_portable_zip_update_rolls_back_and_preserves_data() {
        let root = std::env::temp_dir().join(format!("rf_pupd_{}", uuid::Uuid::new_v4().simple()));
        let app_dir = root.join("portable_app");
        let data_dir = app_dir.join("data");
        fs::create_dir_all(&data_dir).unwrap();
        fs::write(app_dir.join("reelfinch.exe"), b"v1.0.0_exe").unwrap();
        fs::write(app_dir.join("README_PORTABLE.txt"), b"v1.0.0_readme").unwrap();
        fs::write(data_dir.join("settings.json"), b"{\"keep\":true}").unwrap();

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

        // Simulate crash mid-swap after 1 file -> rollback MUST restore v1.0.0 AND keep data intact!
        let err = apply_portable_zip_with_rollback(&zip_path, &app_dir, Some(1));
        assert!(err.is_err());
        assert_eq!(fs::read(app_dir.join("reelfinch.exe")).unwrap(), b"v1.0.0_exe");
        assert_eq!(fs::read(app_dir.join("README_PORTABLE.txt")).unwrap(), b"v1.0.0_readme");
        assert_eq!(fs::read(data_dir.join("settings.json")).unwrap(), b"{\"keep\":true}");

        // Clean apply succeeds and STILL preserves data/settings.json!
        let count = apply_portable_zip_with_rollback(&zip_path, &app_dir, None).unwrap();
        assert_eq!(count, 2);
        assert_eq!(fs::read(app_dir.join("reelfinch.exe")).unwrap(), b"v1.0.1_exe");
        assert_eq!(fs::read(data_dir.join("settings.json")).unwrap(), b"{\"keep\":true}");

        let _ = fs::remove_dir_all(&root);
    }
}
