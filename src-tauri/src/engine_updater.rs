use crate::error::{sanitize_sensitive_text, AppError};
use crate::job::{spawn_in_job, JobHandle};
use crate::models::EngineUpdateState;
use crate::store::{now_ms, AppStore};
use crate::tools::ToolPaths;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;
use url::Url;

pub const DEFAULT_YTDLP_RELEASES_API: &str =
    "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest";
const MAX_MANIFEST_BYTES: usize = 512 * 1024;
const MAX_CHECKSUM_BYTES: usize = 256 * 1024;
const MAX_BINARY_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct ReleaseAssetInfo {
    pub version: String,
    pub binary_url: String,
    pub checksums_url: String,
}

/// Resolve the metadata URL, honoring `REELFINCH_ENGINE_UPDATE_URL` ONLY when targeting loopback.
pub fn resolve_update_metadata_url() -> Result<String, AppError> {
    if let Ok(raw) = std::env::var("REELFINCH_ENGINE_UPDATE_URL") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            let parsed = Url::parse(trimmed)
                .map_err(|_| AppError::invalid_input("Invalid REELFINCH_ENGINE_UPDATE_URL."))?;
            let host = parsed.host_str().unwrap_or("");
            if host != "127.0.0.1" && host != "localhost" {
                return Err(AppError::security(
                    "REELFINCH_ENGINE_UPDATE_URL must target 127.0.0.1 or localhost.",
                ));
            }
            return Ok(trimmed.to_string());
        }
    }
    Ok(DEFAULT_YTDLP_RELEASES_API.to_string())
}

pub fn parse_release_metadata(json: &Value) -> Result<ReleaseAssetInfo, AppError> {
    let version = json
        .get("tag_name")
        .or_else(|| json.get("version"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::verification("Engine release metadata is missing tag_name/version."))?
        .to_string();

    let mut binary_url: Option<String> = json
        .get("binary_url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let mut checksums_url: Option<String> = json
        .get("checksums_url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    if let Some(assets) = json.get("assets").and_then(Value::as_array) {
        for asset in assets {
            let name = asset
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let dl = asset
                .get("browser_download_url")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if dl.is_empty() {
                continue;
            }
            if name.eq_ignore_ascii_case("yt-dlp.exe") {
                binary_url = Some(dl.to_string());
            } else if name.eq_ignore_ascii_case("SHA2-256SUMS") {
                checksums_url = Some(dl.to_string());
            }
        }
    }

    let bin_u = binary_url
        .ok_or_else(|| AppError::verification("Release metadata does not include yt-dlp.exe asset."))?;
    let sum_u = checksums_url
        .ok_or_else(|| AppError::verification("Release metadata does not include SHA2-256SUMS asset."))?;

    validate_download_endpoint(&bin_u)?;
    validate_download_endpoint(&sum_u)?;

    Ok(ReleaseAssetInfo {
        version,
        binary_url: bin_u,
        checksums_url: sum_u,
    })
}

fn validate_download_endpoint(raw_url: &str) -> Result<(), AppError> {
    let parsed = Url::parse(raw_url)
        .map_err(|_| AppError::security("Engine update asset URL is malformed."))?;
    let host = parsed.host_str().unwrap_or("");
    match parsed.scheme() {
        "https" if !host.is_empty() => Ok(()),
        "http" if host == "127.0.0.1" || host == "localhost" => Ok(()),
        other => Err(AppError::security(format!(
            "Engine update URL scheme '{other}' on host '{host}' is not permitted."
        ))),
    }
}

/// Parse expected lowercase 64-hex SHA-256 digest for `yt-dlp.exe` from SHA2-256SUMS content.
pub fn parse_sha256_for_asset(sums_text: &str, asset_name: &str) -> Result<String, AppError> {
    let want = asset_name.to_ascii_lowercase();
    for line in sums_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(hash) = parts.next() else { continue };
        let Some(raw_file) = parts.next() else { continue };
        let clean_file = raw_file
            .trim_start_matches('*')
            .trim_start_matches("./")
            .to_ascii_lowercase();
        if clean_file == want {
            let low_hash = hash.to_ascii_lowercase();
            if low_hash.len() == 64 && low_hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Ok(low_hash);
            }
            return Err(AppError::verification("Malformed SHA-256 hash in SHA2-256SUMS."));
        }
    }
    Err(AppError::verification(format!(
        "No SHA-256 checksum entry found for {asset_name}."
    )))
}

fn decode_hex_32(hex: &str) -> Result<[u8; 32], AppError> {
    if hex.len() != 64 {
        return Err(AppError::verification("Invalid SHA-256 hex length."));
    }
    let mut out = [0u8; 32];
    let bytes = hex.as_bytes();
    for i in 0..32 {
        let hi = hex_val(bytes[i * 2])?;
        let lo = hex_val(bytes[i * 2 + 1])?;
        out[i] = (hi << 4) | lo;
    }
    Ok(out)
}

fn hex_val(b: u8) -> Result<u8, AppError> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(AppError::verification("Invalid hex character in SHA-256 digest.")),
    }
}

/// Constant-time SHA-256 verification of downloaded engine payload bytes.
pub fn verify_sha256_constant_time(data: &[u8], expected_hex: &str) -> Result<(), AppError> {
    let expected = decode_hex_32(expected_hex.trim())?;
    let actual_digest = Sha256::digest(data);
    if bool::from(actual_digest.as_slice().ct_eq(&expected)) {
        Ok(())
    } else {
        Err(AppError::verification(
            "Engine update SHA-256 verification failed; tampered candidate rejected.",
        ))
    }
}

/// Verify a candidate yt-dlp.exe inside a Job Object with `--version` and `--js-runtimes quickjs:<path>`.
pub fn smoke_verify_ytdlp(candidate_exe: &Path, quickjs: Option<&Path>) -> Result<String, AppError> {
    if !candidate_exe.is_file() {
        return Err(AppError::verification("Candidate yt-dlp.exe file is missing."));
    }
    let (code1, out1, err1) = run_in_job_bounded(
        candidate_exe,
        &["--ignore-config".to_string(), "--version".to_string()],
        Duration::from_secs(12),
    )?;
    let ver = out1
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
        .to_string();
    if code1 != 0 || ver.is_empty() {
        let detail = err1.lines().next().unwrap_or("non-zero exit or empty version");
        return Err(AppError::verification(format!(
            "Candidate yt-dlp.exe --version check failed (code {code1}): {detail}"
        )));
    }

    if let Some(qj) = quickjs.filter(|p| p.is_file()) {
        let runtime_arg = format!("quickjs:{}", qj.to_string_lossy());
        let (code2, out2, err2) = run_in_job_bounded(
            candidate_exe,
            &[
                "--ignore-config".to_string(),
                "--verbose".to_string(),
                "--no-warnings".to_string(),
                "--js-runtimes".to_string(),
                runtime_arg,
                "--version".to_string(),
            ],
            Duration::from_secs(12),
        )?;
        let low_err = err2.to_ascii_lowercase();
        if code2 != 0
            || out2.trim().is_empty()
            || low_err.contains("invalid js runtime")
            || low_err.contains("unavailable")
        {
            return Err(AppError::verification(
                "Candidate yt-dlp.exe failed QuickJS runtime compatibility smoke test.",
            ));
        }
    }

    Ok(ver)
}

fn run_in_job_bounded(
    exe: &Path,
    args: &[String],
    timeout: Duration,
) -> Result<(u32, String, String), AppError> {
    let job = Arc::new(JobHandle::new()?);
    let env_overrides = [("PYTHONUTF8", "1"), ("PYTHONIOENCODING", "utf-8")];
    let mut child = spawn_in_job(&job, exe, args, &env_overrides, None)?;

    let job_watch = Arc::clone(&job);
    let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let done_w = Arc::clone(&done);
    let _watchdog = thread::spawn(move || {
        let start = Instant::now();
        while !done_w.load(std::sync::atomic::Ordering::Acquire) {
            if start.elapsed() >= timeout {
                let _ = job_watch.terminate();
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
    });

    let mut stderr_pipe = child
        .stderr
        .try_clone()
        .map_err(|e| AppError::io(format!("clone engine smoke stderr failed: {e}")))?;
    let stderr_h = thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr_pipe.read_to_string(&mut s);
        s
    });

    let mut stdout_buf = String::new();
    let _ = child.stdout.read_to_string(&mut stdout_buf);
    let stderr_buf = stderr_h.join().unwrap_or_default();
    let code = child.wait()?;
    done.store(true, std::sync::atomic::Ordering::Release);
    let _ = job.terminate();
    Ok((code, stdout_buf, stderr_buf))
}

pub fn get_engine_update_state(
    store: &AppStore,
    tools: &ToolPaths,
) -> Result<EngineUpdateState, AppError> {
    let mut st = store.load_engine_state()?;
    if st.status.trim().is_empty() {
        st.status = "idle".to_string();
    }
    clear_urls_if_installed(&mut st);
    st.active_ytdlp_path = tools.yt_dlp.as_ref().map(|p| p.to_string_lossy().to_string());
    st.bundled_ytdlp_path = tools
        .bundled_yt_dlp
        .as_ref()
        .map(|p| p.to_string_lossy().to_string());
    Ok(st)
}

/// State files saved by earlier versions kept asset URLs after the engine was already current.
fn clear_urls_if_installed(st: &mut EngineUpdateState) {
    if st.status == "up_to_date" || st.status == "applied" {
        st.download_url = None;
        st.checksums_url = None;
    }
}

pub fn check_ytdlp_update(
    store: &AppStore,
    tools: &ToolPaths,
) -> Result<EngineUpdateState, AppError> {
    let meta_url = resolve_update_metadata_url()?;
    let bytes = http_fetch_bytes(&meta_url, MAX_MANIFEST_BYTES)?;
    let json: Value = serde_json::from_slice(&bytes)
        .map_err(|e| AppError::verification(format!("Invalid release metadata JSON: {e}")))?;
    let info = parse_release_metadata(&json)?;

    let current_ver = tools
        .yt_dlp
        .as_ref()
        .and_then(|p| smoke_verify_ytdlp(p, None).ok());
    let mut st = store.load_engine_state()?;
    st.current_version = current_ver.clone();
    st.latest_version = Some(info.version.clone());
    st.active_ytdlp_path = tools.yt_dlp.as_ref().map(|p| p.to_string_lossy().to_string());
    st.bundled_ytdlp_path = tools
        .bundled_yt_dlp
        .as_ref()
        .map(|p| p.to_string_lossy().to_string());
    st.download_url = Some(info.binary_url);
    st.checksums_url = Some(info.checksums_url);
    st.last_checked_at_ms = Some(now_ms());

    if st.status == "pending_apply" && st.pending_version.as_deref() == Some(info.version.as_str()) {
        // Keep deferred state intact if the same version is already staged.
    } else if current_ver.as_deref() == Some(info.version.as_str()) {
        st.status = "up_to_date".to_string();
        st.download_url = None;
        st.checksums_url = None;
        st.last_message = Some(format!("yt-dlp {} is up to date.", info.version));
    } else {
        st.status = "available".to_string();
        st.last_message = Some(format!("Update available: yt-dlp {}.", info.version));
    }

    store.save_engine_state(&st)?;
    Ok(st)
}

/// Download & SHA-256 verify candidate yt-dlp.exe. If any downloads are active, defer activation
/// until the queue drains; otherwise activate immediately with smoke-check & automatic rollback.
pub fn download_and_stage_or_apply(
    store: &AppStore,
    tools_lock: &Arc<RwLock<ToolPaths>>,
    active_download_count: usize,
) -> Result<EngineUpdateState, AppError> {
    let tools_snap = tools_lock
        .read()
        .map_err(|_| AppError::internal("tools lock poisoned"))?
        .clone();
    let mut st = store.load_engine_state()?;
    clear_urls_if_installed(&mut st);
    if st.download_url.is_none() || st.checksums_url.is_none() || st.latest_version.is_none() {
        st = check_ytdlp_update(store, &tools_snap)?;
        if st.status == "up_to_date" {
            return Ok(st);
        }
    }

    let version = st
        .latest_version
        .clone()
        .ok_or_else(|| AppError::verification("No update version available."))?;
    let bin_url = st
        .download_url
        .clone()
        .ok_or_else(|| AppError::verification("No yt-dlp.exe download URL available."))?;
    let sums_url = st
        .checksums_url
        .clone()
        .ok_or_else(|| AppError::verification("No SHA2-256SUMS URL available."))?;

    validate_download_endpoint(&bin_url)?;
    validate_download_endpoint(&sums_url)?;

    let sums_bytes = http_fetch_bytes(&sums_url, MAX_CHECKSUM_BYTES)?;
    let sums_text = String::from_utf8_lossy(&sums_bytes);
    let expected_sha = parse_sha256_for_asset(&sums_text, "yt-dlp.exe")?;

    let bin_bytes = http_fetch_bytes(&bin_url, MAX_BINARY_BYTES)?;
    if bin_bytes.is_empty() {
        return Err(AppError::verification("Downloaded yt-dlp.exe candidate is empty."));
    }

    if let Err(e) = verify_sha256_constant_time(&bin_bytes, &expected_sha) {
        st.status = "error".to_string();
        st.last_message = Some(sanitize_sensitive_text(&e.message));
        let _ = store.save_engine_state(&st);
        let _ = store.append_error_log("engine_updater", &e.message);
        return Err(e);
    }

    let engine_dir = store.data_dir().join("engine");
    let staging_dir = engine_dir.join("staging");
    fs::create_dir_all(&staging_dir)
        .map_err(|e| AppError::io(format!("Create engine staging dir failed: {e}")))?;
    let safe_ver: String = version
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '_' || *c == '-')
        .collect();
    let staged_path = staging_dir.join(format!("yt-dlp_{safe_ver}.exe"));
    crate::store::atomic_write(&staged_path, &bin_bytes)?;

    st.pending_version = Some(version.clone());
    st.pending_staged_path = Some(staged_path.to_string_lossy().to_string());
    st.pending_sha256 = Some(expected_sha);
    st.rolled_back_from = None;

    if active_download_count > 0 {
        st.status = "pending_apply".to_string();
        st.last_message = Some(format!(
            "yt-dlp {version} verified and staged; activation deferred until active downloads finish."
        ));
        store.save_engine_state(&st)?;
        return Ok(st);
    }

    store.save_engine_state(&st)?;
    activate_pending_update(store, tools_lock)
}

/// Activate a previously verified & staged yt-dlp.exe update once the queue is idle.
/// Runs pre- and post-activation smoke tests (`--version` + QuickJS); automatically rolls back on failure.
pub fn activate_pending_update(
    store: &AppStore,
    tools_lock: &Arc<RwLock<ToolPaths>>,
) -> Result<EngineUpdateState, AppError> {
    let mut st = store.load_engine_state()?;
    let Some(staged_str) = st.pending_staged_path.clone() else {
        return Ok(st);
    };
    let staged_path = PathBuf::from(&staged_str);
    let pending_ver = st
        .pending_version
        .clone()
        .unwrap_or_else(|| "candidate".to_string());

    let tools_snap = tools_lock
        .read()
        .map_err(|_| AppError::internal("tools lock poisoned"))?
        .clone();
    let quickjs_ref = tools_snap.quickjs.clone();
    let prev_working = tools_snap
        .yt_dlp
        .clone()
        .or_else(|| tools_snap.bundled_yt_dlp.clone());

    // Re-verify SHA-256 on staged bytes before executing.
    let staged_bytes = match fs::read(&staged_path) {
        Ok(b) => b,
        Err(e) => {
            return rollback_after_failure(
                store,
                tools_lock,
                &mut st,
                &pending_ver,
                prev_working.as_deref(),
                &format!("Staged candidate could not be read: {e}"),
            );
        }
    };
    if let Some(ref expected) = st.pending_sha256 {
        if let Err(e) = verify_sha256_constant_time(&staged_bytes, expected) {
            let _ = fs::remove_file(&staged_path);
            return rollback_after_failure(
                store,
                tools_lock,
                &mut st,
                &pending_ver,
                prev_working.as_deref(),
                &e.message,
            );
        }
    }

    // Smoke-verify candidate inside a Job Object BEFORE touching active binary.
    let verified_ver = match smoke_verify_ytdlp(&staged_path, quickjs_ref.as_deref()) {
        Ok(v) => v,
        Err(e) => {
            let _ = fs::remove_file(&staged_path);
            return rollback_after_failure(
                store,
                tools_lock,
                &mut st,
                &pending_ver,
                prev_working.as_deref(),
                &e.message,
            );
        }
    };

    let engine_dir = store.data_dir().join("engine");
    let active_dir = engine_dir.join("active");
    let backup_dir = engine_dir.join("previous");
    fs::create_dir_all(&active_dir)
        .map_err(|e| AppError::io(format!("Create active engine dir failed: {e}")))?;
    fs::create_dir_all(&backup_dir)
        .map_err(|e| AppError::io(format!("Create backup engine dir failed: {e}")))?;

    let active_exe = active_dir.join("yt-dlp.exe");
    let backup_exe = backup_dir.join("yt-dlp.exe");
    let had_prev_active = active_exe.is_file();
    if had_prev_active {
        let _ = fs::copy(&active_exe, &backup_exe);
    }

    if let Err(e) = crate::store::atomic_write(&active_exe, &staged_bytes) {
        let _ = fs::remove_file(&staged_path);
        return rollback_after_failure(
            store,
            tools_lock,
            &mut st,
            &pending_ver,
            prev_working.as_deref(),
            &format!("Failed activating candidate binary: {}", e.message),
        );
    }

    // Post-activation smoke check on final path; restore backup or bundled binary on any error.
    if let Err(e) = smoke_verify_ytdlp(&active_exe, quickjs_ref.as_deref()) {
        if had_prev_active && backup_exe.is_file() {
            let _ = fs::copy(&backup_exe, &active_exe);
        } else {
            let _ = fs::remove_file(&active_exe);
        }
        let _ = fs::remove_file(&staged_path);
        return rollback_after_failure(
            store,
            tools_lock,
            &mut st,
            &pending_ver,
            prev_working.as_deref(),
            &e.message,
        );
    }

    let _ = fs::remove_file(&staged_path);
    if let Ok(mut guard) = tools_lock.write() {
        guard.yt_dlp = Some(active_exe.clone());
    }

    st.status = "applied".to_string();
    st.current_version = Some(verified_ver.clone());
    st.active_ytdlp_path = Some(active_exe.to_string_lossy().to_string());
    st.pending_version = None;
    st.pending_staged_path = None;
    st.pending_sha256 = None;
    st.download_url = None;
    st.checksums_url = None;
    st.rolled_back_from = None;
    st.last_message = Some(format!(
        "yt-dlp updated cleanly to {verified_ver} and verified with QuickJS."
    ));
    store.save_engine_state(&st)?;
    Ok(st)
}

fn rollback_after_failure(
    store: &AppStore,
    tools_lock: &Arc<RwLock<ToolPaths>>,
    st: &mut EngineUpdateState,
    failed_version: &str,
    fallback_exe: Option<&Path>,
    reason: &str,
) -> Result<EngineUpdateState, AppError> {
    let clean_reason = sanitize_sensitive_text(reason);
    let _ = store.append_error_log(
        "engine_updater",
        &format!("rollback from {failed_version}: {clean_reason}"),
    );

    let active_exe = store.data_dir().join("engine").join("active").join("yt-dlp.exe");
    let backup_exe = store.data_dir().join("engine").join("previous").join("yt-dlp.exe");

    let restored_path: Option<PathBuf> = if backup_exe.is_file()
        && smoke_verify_ytdlp(&backup_exe, None).is_ok()
    {
        let _ = fs::copy(&backup_exe, &active_exe);
        Some(active_exe)
    } else {
        let _ = fs::remove_file(&active_exe);
        fallback_exe
            .filter(|p| p.is_file())
            .map(Path::to_path_buf)
            .or_else(|| {
                tools_lock
                    .read()
                    .ok()
                    .and_then(|t| t.bundled_yt_dlp.clone())
            })
    };

    if let Ok(mut guard) = tools_lock.write() {
        guard.yt_dlp = restored_path.clone();
    }
    let restored_ver = restored_path
        .as_deref()
        .and_then(|p| smoke_verify_ytdlp(p, None).ok());

    st.status = "rolled_back".to_string();
    st.current_version = restored_ver;
    st.active_ytdlp_path = restored_path.map(|p| p.to_string_lossy().to_string());
    st.pending_version = None;
    st.pending_staged_path = None;
    st.pending_sha256 = None;
    st.rolled_back_from = Some(failed_version.to_string());
    st.last_message = Some(format!(
        "Candidate yt-dlp ({failed_version}) failed verification and was automatically rolled back: {clean_reason}"
    ));
    store.save_engine_state(st)?;
    Ok(st.clone())
}

pub fn has_pending_engine_update(store: &AppStore) -> bool {
    store
        .load_engine_state()
        .map(|s| s.status == "pending_apply" && s.pending_staged_path.is_some())
        .unwrap_or(false)
}

// ---------- Bounded HTTP (loopback) + WinHTTP (HTTPS) Fetcher ----------

fn http_fetch_bytes(raw_url: &str, max_bytes: usize) -> Result<Vec<u8>, AppError> {
    let parsed = Url::parse(raw_url)
        .map_err(|_| AppError::invalid_input("Malformed engine update URL."))?;
    let host = parsed.host_str().unwrap_or("");
    if parsed.scheme() == "http" && (host == "127.0.0.1" || host == "localhost") {
        let port = parsed.port_or_known_default().unwrap_or(80);
        let path_q = match parsed.query() {
            Some(q) => format!("{}?{q}", parsed.path()),
            None => parsed.path().to_string(),
        };
        return fetch_local_http(host, port, &path_q, max_bytes);
    }
    if parsed.scheme() == "https" {
        return fetch_https_winhttp(&parsed, max_bytes);
    }
    Err(AppError::security(
        "Only HTTPS or local loopback HTTP test endpoints are permitted for engine updates.",
    ))
}

fn fetch_local_http(
    host: &str,
    port: u16,
    path_q: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, AppError> {
    let addr = format!("{host}:{port}");
    let mut stream = TcpStream::connect(&addr)
        .map_err(|e| AppError::io(format!("Engine update server unreachable: {e}")))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let req = format!(
        "GET {path_q} HTTP/1.1\r\nHost: {addr}\r\nUser-Agent: ReelFinch/0.1.0\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| AppError::io(format!("Engine update write failed: {e}")))?;

    let mut raw = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if raw.len().saturating_add(n) > max_bytes.saturating_add(16_384) {
                    return Err(AppError::verification(
                        "Engine update download exceeded maximum allowed size.",
                    ));
                }
                raw.extend_from_slice(&buf[..n]);
            }
            Err(e) => {
                return Err(AppError::io(format!("Engine update read failed: {e}")));
            }
        }
    }

    let Some(hdr_end) = raw.windows(4).position(|w| w == b"\r\n\r\n") else {
        return Err(AppError::verification("Malformed HTTP response from update server."));
    };
    let head_str = String::from_utf8_lossy(&raw[..hdr_end]);
    let status = head_str
        .lines()
        .next()
        .unwrap_or("")
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    if !(200..300).contains(&status) {
        return Err(AppError::io(format!(
            "Engine update server returned HTTP {status}."
        )));
    }
    let body = &raw[hdr_end + 4..];
    let is_chunked = head_str
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked");
    let decoded = if is_chunked {
        decode_chunked_body(body)?
    } else {
        body.to_vec()
    };
    if decoded.len() > max_bytes {
        return Err(AppError::verification(
            "Engine update payload exceeded size limit.",
        ));
    }
    Ok(decoded)
}

fn decode_chunked_body(input: &[u8]) -> Result<Vec<u8>, AppError> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < input.len() {
        let Some(rel) = input[pos..].windows(2).position(|w| w == b"\r\n") else {
            break;
        };
        let size_line = String::from_utf8_lossy(&input[pos..pos + rel]);
        let size_hex = size_line.split(';').next().unwrap_or("").trim();
        let chunk_len = usize::from_str_radix(size_hex, 16)
            .map_err(|_| AppError::verification("Invalid chunked HTTP encoding."))?;
        pos += rel + 2;
        if chunk_len == 0 {
            break;
        }
        if pos + chunk_len > input.len() {
            return Err(AppError::verification("Truncated chunked HTTP response."));
        }
        out.extend_from_slice(&input[pos..pos + chunk_len]);
        pos += chunk_len + 2;
    }
    Ok(out)
}

#[cfg(windows)]
fn fetch_https_winhttp(parsed: &Url, max_bytes: usize) -> Result<Vec<u8>, AppError> {
    use windows_sys::Win32::Networking::WinHttp::{
        WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
        WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
        WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER,
        WINHTTP_QUERY_STATUS_CODE,
    };

    let host = parsed
        .host_str()
        .ok_or_else(|| AppError::invalid_input("Missing host in HTTPS URL."))?;
    let port = parsed.port_or_known_default().unwrap_or(443);
    let path_q = match parsed.query() {
        Some(q) => format!("{}?{q}", parsed.path()),
        None => parsed.path().to_string(),
    };

    let ua: Vec<u16> = "ReelFinch/0.1.0\0".encode_utf16().collect();
    let host_w: Vec<u16> = host.encode_utf16().chain(std::iter::once(0)).collect();
    let verb_w: Vec<u16> = "GET\0".encode_utf16().collect();
    let path_w: Vec<u16> = path_q.encode_utf16().chain(std::iter::once(0)).collect();

    let session = unsafe {
        WinHttpOpen(
            ua.as_ptr(),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        )
    };
    if session.is_null() {
        return Err(AppError::io("WinHttpOpen failed."));
    }
    let conn = unsafe { WinHttpConnect(session, host_w.as_ptr(), port, 0) };
    if conn.is_null() {
        unsafe { WinHttpCloseHandle(session) };
        return Err(AppError::io("WinHttpConnect failed."));
    }
    let req = unsafe {
        WinHttpOpenRequest(
            conn,
            verb_w.as_ptr(),
            path_w.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    };
    if req.is_null() {
        unsafe {
            WinHttpCloseHandle(conn);
            WinHttpCloseHandle(session);
        }
        return Err(AppError::io("WinHttpOpenRequest failed."));
    }

    let sent = unsafe { WinHttpSendRequest(req, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) };
    let recvd = if sent != 0 {
        unsafe { WinHttpReceiveResponse(req, std::ptr::null_mut()) }
    } else {
        0
    };
    if recvd == 0 {
        unsafe {
            WinHttpCloseHandle(req);
            WinHttpCloseHandle(conn);
            WinHttpCloseHandle(session);
        }
        return Err(AppError::io("HTTPS request to update server failed."));
    }

    let mut status_code: u32 = 0;
    let mut status_len: u32 = std::mem::size_of::<u32>() as u32;
    let _ = unsafe {
        WinHttpQueryHeaders(
            req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            &mut status_code as *mut _ as *mut _,
            &mut status_len,
            std::ptr::null_mut(),
        )
    };
    if !(200..300).contains(&status_code) {
        unsafe {
            WinHttpCloseHandle(req);
            WinHttpCloseHandle(conn);
            WinHttpCloseHandle(session);
        }
        return Err(AppError::io(format!(
            "HTTPS update server returned HTTP {status_code}."
        )));
    }

    let mut out = Vec::new();
    loop {
        let mut avail: u32 = 0;
        if unsafe { WinHttpQueryDataAvailable(req, &mut avail) } == 0 || avail == 0 {
            break;
        }
        if out.len().saturating_add(avail as usize) > max_bytes {
            unsafe {
                WinHttpCloseHandle(req);
                WinHttpCloseHandle(conn);
                WinHttpCloseHandle(session);
            }
            return Err(AppError::verification(
                "HTTPS update payload exceeded size limit.",
            ));
        }
        let mut chunk = vec![0u8; avail as usize];
        let mut read_n: u32 = 0;
        if unsafe { WinHttpReadData(req, chunk.as_mut_ptr() as *mut _, avail, &mut read_n) } == 0 {
            break;
        }
        if read_n == 0 {
            break;
        }
        out.extend_from_slice(&chunk[..read_n as usize]);
    }

    unsafe {
        WinHttpCloseHandle(req);
        WinHttpCloseHandle(conn);
        WinHttpCloseHandle(session);
    }
    Ok(out)
}

#[cfg(not(windows))]
fn fetch_https_winhttp(_parsed: &Url, _max_bytes: usize) -> Result<Vec<u8>, AppError> {
    Err(AppError::io("HTTPS WinHTTP client is only available on Windows."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sha256sums_and_rejects_tampered_bytes() {
        let payload = b"valid yt-dlp binary bytes";
        let digest = Sha256::digest(payload);
        let mut hex = String::new();
        for b in digest {
            use std::fmt::Write as _;
            let _ = write!(&mut hex, "{b:02x}");
        }
        let sums = format!("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  other.bin\n{hex}  yt-dlp.exe\n");
        let parsed = parse_sha256_for_asset(&sums, "yt-dlp.exe").unwrap();
        assert_eq!(parsed, hex);
        assert!(verify_sha256_constant_time(payload, &parsed).is_ok());
        assert!(verify_sha256_constant_time(b"tampered bytes", &parsed).is_err());
        assert!(parse_sha256_for_asset("1234  missing.exe", "yt-dlp.exe").is_err());
    }
}
