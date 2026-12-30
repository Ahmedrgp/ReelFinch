use crate::error::AppError;
use crate::job::{spawn_in_job, JobHandle};
use crate::models::ConflictPolicy;
use serde_json::Value;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime};
use url::Url;

const WINDOWS_RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

const FAT32_MAX_FILE_BYTES: u64 = 4 * 1024 * 1024 * 1024 - 1024;

/// Allow strictly http:// and https:// URLs with a non-empty host.
pub fn validate_media_url(raw: &str) -> Result<String, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::invalid_input("URL is required."));
    }
    let parsed = Url::parse(trimmed).map_err(|_| AppError::invalid_input("Invalid URL format."))?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => {
            return Err(AppError::invalid_input(format!(
                "Unsupported URL scheme '{other}'. Only http:// and https:// are allowed."
            )));
        }
    }
    if parsed.host_str().map(str::is_empty).unwrap_or(true) {
        return Err(AppError::invalid_input("URL must include a valid host."));
    }
    Ok(parsed.to_string())
}

/// Returns true if an IP address is loopback, private, link-local, CGNAT, multicast,
/// unspecified, documentation, or an IPv4-mapped IPv6 wrapping any non-public IPv4 address.
pub fn is_non_public_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            let [a, b, c, _d] = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_multicast()
                || v4.is_unspecified()
                || a == 0
                || (a == 100 && (64..=127).contains(&b)) // RFC 6598 CGNAT
                || (a == 192 && b == 0 && c == 0) // IETF protocol assignments
                || (a == 192 && b == 0 && c == 2) // TEST-NET-1
                || (a == 198 && (b == 18 || b == 19)) // Benchmarking
                || (a == 198 && b == 51 && c == 100) // TEST-NET-2
                || (a == 203 && b == 0 && c == 113) // TEST-NET-3
                || a >= 240 // Reserved
        }
        std::net::IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_non_public_ip(std::net::IpAddr::V4(mapped));
            }
            let seg = v6.segments();
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (seg[0] & 0xfe00) == 0xfc00 // ULA fc00::/7
                || (seg[0] & 0xffc0) == 0xfe80 // Link-local fe80::/10
                || (seg[0] & 0xffc0) == 0xfec0 // Deprecated site-local fec0::/10
                || (seg[0] == 0x2001 && seg[1] == 0x0db8) // Documentation 2001:db8::/32
                || (seg[0] == 0x0064 && seg[1] == 0xff9b) // NAT64 well-known prefix
        }
    }
}

/// Exact normalized host allowlist for background extension probing.
pub fn is_approved_extension_probe_host(host: &str) -> bool {
    let low = host.trim().trim_end_matches('.').to_ascii_lowercase();
    matches!(
        low.as_str(),
        "youtube.com"
            | "www.youtube.com"
            | "m.youtube.com"
            | "music.youtube.com"
            | "youtu.be"
            | "vimeo.com"
            | "www.vimeo.com"
            | "player.vimeo.com"
            | "tiktok.com"
            | "www.tiktok.com"
            | "vm.tiktok.com"
            | "vt.tiktok.com"
            | "x.com"
            | "www.x.com"
            | "mobile.x.com"
            | "twitter.com"
            | "www.twitter.com"
            | "mobile.twitter.com"
            | "instagram.com"
            | "www.instagram.com"
            | "facebook.com"
            | "www.facebook.com"
            | "m.facebook.com"
            | "fb.watch"
            | "twitch.tv"
            | "www.twitch.tv"
            | "m.twitch.tv"
            | "clips.twitch.tv"
            | "reddit.com"
            | "www.reddit.com"
            | "old.reddit.com"
            | "v.redd.it"
            | "dailymotion.com"
            | "www.dailymotion.com"
            | "dai.ly"
            | "soundcloud.com"
            | "www.soundcloud.com"
            | "m.soundcloud.com"
    )
}

/// Strictly validate an extension probe target URL against SSRF, credentials, local names,
/// non-public IP literals, and DNS resolution to non-public addresses.
/// Non-approved arbitrary hosts are rejected with `probe_unavailable` because delegated
/// extractors can follow arbitrary redirects beyond an initial DNS check; users can still
/// open explicit desktop preview.
pub fn validate_extension_probe_url(raw: &str, check_dns: bool) -> Result<String, AppError> {
    validate_extension_probe_url_with_resolver(raw, check_dns, |host, port| {
        use std::net::ToSocketAddrs;
        (host, port)
            .to_socket_addrs()
            .map(|iter| iter.collect())
            .map_err(|_| {
                AppError::new(
                    "probe_unavailable",
                    "Could not resolve destination host safely.",
                )
            })
    })
}

/// Strictly validate an extension probe target URL using an injectable DNS resolver
/// so unit tests can simulate slow or hostile DNS without blocking the bridge accept loop.
pub fn validate_extension_probe_url_with_resolver<F>(
    raw: &str,
    check_dns: bool,
    resolver: F,
) -> Result<String, AppError>
where
    F: FnOnce(&str, u16) -> Result<Vec<std::net::SocketAddr>, AppError>,
{
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 4096 {
        return Err(AppError::new("invalid_url", "URL is missing or too long."));
    }
    if trimmed.bytes().any(|b| b <= 0x1F || b == 0x7F) {
        return Err(AppError::new("invalid_url", "URL contains control characters."));
    }
    let parsed = Url::parse(trimmed)
        .map_err(|_| AppError::new("invalid_url", "Invalid URL format."))?;
    match parsed.scheme() {
        "http" | "https" => {}
        _ => {
            return Err(AppError::new(
                "invalid_url",
                "Only http:// and https:// URLs are supported.",
            ));
        }
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(AppError::new(
            "invalid_url",
            "URLs with embedded credentials are not allowed.",
        ));
    }
    let Some(host_str) = parsed.host_str() else {
        return Err(AppError::new("invalid_url", "URL must include a valid host."));
    };
    let clean_host = host_str.trim().trim_end_matches('.').to_ascii_lowercase();
    if clean_host.is_empty() {
        return Err(AppError::new("invalid_url", "URL must include a valid host."));
    }
    if clean_host == "localhost"
        || clean_host.ends_with(".localhost")
        || clean_host.ends_with(".local")
        || clean_host.ends_with(".internal")
        || clean_host.ends_with(".lan")
        || clean_host.ends_with(".home")
        || clean_host.ends_with(".arpa")
    {
        return Err(AppError::new(
            "invalid_url",
            "Local network addresses are not allowed for background probing.",
        ));
    }
    let ip_candidate = clean_host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = ip_candidate.parse::<std::net::IpAddr>() {
        if is_non_public_ip(ip) {
            return Err(AppError::new(
                "invalid_url",
                "Non-public IP addresses are not allowed.",
            ));
        }
        return Err(AppError::new(
            "probe_unavailable",
            "Background probing is unavailable for raw IP URLs. Use Preview in app instead.",
        ));
    }
    if !clean_host.contains('.') {
        return Err(AppError::new(
            "invalid_url",
            "Single-label local hostnames are not allowed.",
        ));
    }
    if !is_approved_extension_probe_host(&clean_host) {
        return Err(AppError::new(
            "probe_unavailable",
            "Background probing is restricted to supported providers. Use Preview in app.",
        ));
    }
    if check_dns {
        let port = parsed.port_or_known_default().unwrap_or(443);
        let addrs = resolver(clean_host.as_str(), port)?;
        if addrs.is_empty() || addrs.iter().any(|sa| is_non_public_ip(sa.ip())) {
            return Err(AppError::new(
                "invalid_url",
                "Destination resolved to a non-public IP address.",
            ));
        }
    }
    Ok(parsed.to_string())
}

/// Validate destination directory path and return cleaned absolute canonical path.
pub fn validate_dest_dir(raw: &str) -> Result<PathBuf, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::invalid_input("Destination folder is required."));
    }
    let path = PathBuf::from(trimmed);
    if !path.is_absolute() {
        return Err(AppError::invalid_input(
            "Destination folder must be an absolute path.",
        ));
    }
    for comp in path.components() {
        if matches!(comp, Component::ParentDir) {
            return Err(AppError::invalid_input(
                "Destination folder must not contain parent traversal segments.",
            ));
        }
    }
    fs::create_dir_all(&path)
        .map_err(|e| AppError::io(format!("Cannot access destination folder: {e}")))?;
    let canonical = fs::canonicalize(&path)
        .map_err(|e| AppError::io(format!("Cannot canonicalize destination folder: {e}")))?;
    if !canonical.is_dir() {
        return Err(AppError::invalid_input(
            "Destination path is not a directory.",
        ));
    }
    Ok(clean_display_path(&canonical))
}

/// Sanitize a single filename segment while preserving Arabic/Unicode letters and blocking reserved names.
pub fn sanitize_filename_segment(raw_name: &str, fallback: &str, max_len: usize) -> String {
    let mut cleaned = String::with_capacity(raw_name.len());
    for ch in raw_name.trim().chars() {
        let code = ch as u32;
        if code <= 0x1F || matches!(ch, '\\' | '/' | '*' | '?' | ':' | '"' | '<' | '>' | '|') {
            continue;
        }
        cleaned.push(ch);
    }
    while cleaned.contains("..") {
        cleaned = cleaned.replace("..", "_");
    }
    let mut collapsed = cleaned
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches(|c| c == ' ' || c == '.')
        .to_string();
    if collapsed.is_empty() {
        collapsed = fallback.to_string();
    }
    let stem = collapsed
        .split('.')
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();
    let upper = collapsed.to_ascii_uppercase();
    if WINDOWS_RESERVED.contains(&upper.as_str()) || WINDOWS_RESERVED.contains(&stem.as_str()) {
        collapsed = format!("_{collapsed}");
    }
    if max_len > 0 && collapsed.chars().count() > max_len {
        let mut cut: String = collapsed.chars().take(max_len).collect();
        cut = cut.trim_end_matches(|c| c == ' ' || c == '.').to_string();
        if !cut.is_empty() {
            collapsed = cut;
        }
    }
    if collapsed.is_empty() {
        fallback.to_string()
    } else {
        collapsed
    }
}

pub fn sanitize_final_filename(raw_filename: &str) -> String {
    let p = Path::new(raw_filename);
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| sanitize_filename_segment(s, "bin", 12).to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let stem_raw = p
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("download");
    let stem = sanitize_filename_segment(stem_raw, "download", 140);
    match ext {
        Some(e) => format!("{stem}.{e}"),
        None => stem,
    }
}

pub fn is_temp_artifact_name(file_name: &str) -> bool {
    let lower = file_name.to_lowercase();
    if lower.ends_with(".part")
        || lower.ends_with(".ytdl")
        || lower.ends_with(".aria2")
        || lower.ends_with(".temp")
    {
        return true;
    }
    if lower.contains(".part-frag") {
        return true;
    }
    if let Some((stem, _ext)) = lower.rsplit_once('.') {
        if stem.ends_with(".temp") {
            return true;
        }
    }
    false
}

/// Remove Windows verbatim `\\?\` prefix for clean display/persistence while keeping absolute paths.
pub fn clean_display_path(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(stripped) = raw.strip_prefix(r"\\?\") {
        if stripped.len() >= 3 && stripped.as_bytes().get(1) == Some(&b':') {
            return PathBuf::from(stripped);
        }
    }
    path.to_path_buf()
}

fn normalized_components(path: &Path) -> Vec<String> {
    let clean = clean_display_path(path);
    clean
        .components()
        .map(|c| {
            let s = c.as_os_str().to_string_lossy().to_string();
            if cfg!(windows) {
                s.to_lowercase()
            } else {
                s
            }
        })
        .collect()
}

/// Component-aware containment check (prevents sibling prefix confusion such as `C:\dl2` matching `C:\dl`).
pub fn path_looks_outside_dir(base_dir: &Path, candidate: &Path) -> bool {
    if !candidate.is_absolute() {
        return true;
    }
    for comp in candidate.components() {
        if matches!(comp, Component::ParentDir) {
            return true;
        }
    }
    let base_parts = normalized_components(base_dir);
    let cand_parts = normalized_components(candidate);
    if base_parts.is_empty() || cand_parts.len() < base_parts.len() {
        return true;
    }
    cand_parts[..base_parts.len()] != base_parts[..]
}

/// Verify canonicalized path sits strictly inside canonicalized base_dir (blocks symlink escapes too).
pub fn ensure_path_inside_dir(base_dir: &Path, candidate: &Path) -> Result<PathBuf, AppError> {
    let base_canon = fs::canonicalize(base_dir)
        .map_err(|e| AppError::verification(format!("cannot canonicalize base dir: {e}")))?;
    let cand_canon = fs::canonicalize(candidate).map_err(|e| {
        AppError::verification(format!("final output file missing or inaccessible: {e}"))
    })?;
    if path_looks_outside_dir(&base_canon, &cand_canon) {
        return Err(AppError::security(
            "output path escapes the authorized destination directory",
        ));
    }
    Ok(clean_display_path(&cand_canon))
}

#[cfg(windows)]
pub fn check_disk_space_and_fat32(
    dest_dir: &Path,
    required_bytes: u64,
    pending_volume_bytes: u64,
    min_free_mb: u64,
) -> Result<(), AppError> {
    use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetVolumeInformationW};

    let clean = clean_display_path(dest_dir);
    let probe_w: Vec<u16> = clean
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut free_avail: u64 = 0;
    let mut total_bytes: u64 = 0;
    let mut total_free: u64 = 0;

    let ok = unsafe {
        GetDiskFreeSpaceExW(
            probe_w.as_ptr(),
            &mut free_avail,
            &mut total_bytes,
            &mut total_free,
        )
    };
    if ok == 0 {
        return Err(AppError::disk_space(
            "Unable to query available disk space for destination volume.",
        ));
    }

    let min_bytes = min_free_mb.saturating_mul(1024 * 1024);
    let est_bytes = if required_bytes > 0 || pending_volume_bytes > 0 {
        let with_headroom = (required_bytes as f64 * 1.15).ceil() as u64;
        with_headroom.saturating_add(pending_volume_bytes)
    } else {
        0
    };
    let threshold = min_bytes.max(est_bytes);

    if free_avail < threshold {
        return Err(AppError::disk_space(format!(
            "Insufficient disk space: {:.1} MB available, {:.1} MB required.",
            free_avail as f64 / (1024.0 * 1024.0),
            threshold as f64 / (1024.0 * 1024.0)
        )));
    }

    if required_bytes >= FAT32_MAX_FILE_BYTES {
        let root_str = extract_windows_root(&clean);
        let root_w: Vec<u16> = root_str.encode_utf16().chain(std::iter::once(0)).collect();
        let mut fs_buf = vec![0u16; 64];
        let fs_ok = unsafe {
            GetVolumeInformationW(
                root_w.as_ptr(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                fs_buf.as_mut_ptr(),
                fs_buf.len() as u32,
            )
        };
        if fs_ok != 0 {
            let fs_name: String = String::from_utf16_lossy(
                &fs_buf.iter().copied().take_while(|&c| c != 0).collect::<Vec<_>>(),
            );
            if fs_name.eq_ignore_ascii_case("FAT32") {
                return Err(AppError::disk_space(
                    "FAT32 filesystem cannot store files larger than 4 GiB.",
                ));
            }
        }
    }

    Ok(())
}

#[cfg(not(windows))]
pub fn check_disk_space_and_fat32(
    _dest_dir: &Path,
    _required_bytes: u64,
    _pending_volume_bytes: u64,
    _min_free_mb: u64,
) -> Result<(), AppError> {
    Ok(())
}

fn extract_windows_root(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let bytes = raw.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' {
        format!("{}:\\", raw.chars().next().unwrap_or('C'))
    } else {
        raw.to_string()
    }
}

pub fn attempt_stage_dir(dest_dir: &Path, attempt_id: &str) -> PathBuf {
    let safe_id = sanitize_filename_segment(attempt_id, "att", 32);
    dest_dir.join(format!(".rf_stage_{safe_id}"))
}

#[derive(Debug, Clone)]
pub struct VerifiedMedia {
    pub staged_path: PathBuf,
    pub clean_filename: String,
    pub size_bytes: u64,
    pub stream_codecs: Vec<String>,
    pub probe_details: MediaProbeDetails,
}

/// Enforce all truthful-completion gates against the per-attempt staging directory.
pub fn verify_staged_media(
    exit_code: u32,
    was_cancelled_or_paused: bool,
    captured_filepath: Option<&str>,
    stage_dir: &Path,
    attempt_started_at: SystemTime,
    ffprobe_exe: Option<&Path>,
) -> Result<VerifiedMedia, AppError> {
    if was_cancelled_or_paused {
        return Err(AppError::verification("attempt was cancelled or paused"));
    }
    if exit_code != 0 {
        return Err(AppError::verification(format!(
            "yt-dlp exited with non-zero code {exit_code}"
        )));
    }
    let Some(raw_path) = captured_filepath.map(str::trim).filter(|s| !s.is_empty()) else {
        return Err(AppError::verification(
            "yt-dlp did not emit a structured after_move final filepath",
        ));
    };

    let candidate = PathBuf::from(raw_path);
    if path_looks_outside_dir(stage_dir, &candidate) {
        return Err(AppError::security(
            "reported output path is outside attempt staging directory",
        ));
    }

    let raw_name = candidate
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| AppError::verification("reported output path has no valid filename"))?;

    if is_temp_artifact_name(raw_name) {
        return Err(AppError::verification(
            "reported output path is still a temporary/partial artifact",
        ));
    }

    if !candidate.is_file() {
        return Err(AppError::verification(
            "final output file is missing on disk after tool exit",
        ));
    }

    let canonical = ensure_path_inside_dir(stage_dir, &candidate)?;
    let meta = fs::metadata(&canonical)
        .map_err(|e| AppError::verification(format!("cannot stat final output file: {e}")))?;
    if !meta.is_file() {
        return Err(AppError::verification("final output path is not a regular file"));
    }
    let size_bytes = meta.len();
    if size_bytes == 0 {
        return Err(AppError::verification("final output file is empty (0 bytes)"));
    }

    if let Ok(mtime) = meta.modified() {
        let tolerance = attempt_started_at
            .checked_sub(Duration::from_secs(2))
            .unwrap_or(SystemTime::UNIX_EPOCH);
        if mtime < tolerance {
            return Err(AppError::verification(
                "final output file timestamp predates this download attempt",
            ));
        }
    }

    let Some(probe_path) = ffprobe_exe.filter(|p| p.is_file()) else {
        return Err(AppError::verification(
            "ffprobe.exe is missing; cannot verify media container integrity",
        ));
    };

    let probe_details = probe_media_details(probe_path, &canonical)?;
    if probe_details.codecs.is_empty() {
        return Err(AppError::verification(
            "ffprobe found no valid audio or video streams",
        ));
    }

    let clean_filename = sanitize_final_filename(raw_name);
    Ok(VerifiedMedia {
        staged_path: canonical,
        clean_filename,
        size_bytes,
        stream_codecs: probe_details.codecs.clone(),
        probe_details,
    })
}

#[derive(Debug, Clone)]
pub struct MediaProbeDetails {
    pub codecs: Vec<String>,
    pub format_duration_secs: Option<f64>,
    pub video_duration_secs: Option<f64>,
    pub audio_duration_secs: Option<f64>,
    pub audio_langs: Vec<String>,
    pub subtitle_langs: Vec<String>,
}

/// Probe media container streams and durations with concurrent stdout/stderr draining.
pub fn probe_media_details(ffprobe_exe: &Path, media_path: &Path) -> Result<MediaProbeDetails, AppError> {
    let job = JobHandle::new()?;
    let args = vec![
        "-v".to_string(),
        "error".to_string(),
        "-show_entries".to_string(),
        "format=duration:stream=codec_type,codec_name,duration:stream_tags=language".to_string(),
        "-of".to_string(),
        "json".to_string(),
        media_path.to_string_lossy().to_string(),
    ];
    let mut child = spawn_in_job(&job, ffprobe_exe, &args, &[], None)?;

    let mut stderr_pipe = child
        .stderr
        .try_clone()
        .map_err(|e| AppError::io(format!("clone ffprobe stderr failed: {e}")))?;
    let stderr_handle = thread::spawn(move || {
        let mut buf = String::new();
        let _ = stderr_pipe.read_to_string(&mut buf);
        buf
    });

    let mut stdout_buf = String::new();
    let _ = child.stdout.read_to_string(&mut stdout_buf);
    let stderr_buf = stderr_handle.join().unwrap_or_default();
    let code = child.wait()?;
    let _ = job.terminate();

    if code != 0 {
        let detail = stderr_buf.lines().next().unwrap_or("invalid media container");
        return Err(AppError::verification(format!(
            "ffprobe verification failed (code {code}): {detail}"
        )));
    }

    let json: Value = serde_json::from_str(&stdout_buf)
        .map_err(|e| AppError::verification(format!("invalid ffprobe JSON output: {e}")))?;
    let format_duration_secs = json
        .get("format")
        .and_then(|f| f.get("duration"))
        .and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
        .filter(|d| d.is_finite() && *d > 0.0);

    let mut codecs = Vec::new();
    let mut video_duration_secs: Option<f64> = None;
    let mut audio_duration_secs: Option<f64> = None;
    let mut audio_langs = Vec::new();
    let mut subtitle_langs = Vec::new();

    if let Some(streams) = json.get("streams").and_then(Value::as_array) {
        for s in streams {
            let kind = s.get("codec_type").and_then(Value::as_str).unwrap_or("");
            let name = s
                .get("codec_name")
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            let dur = s
                .get("duration")
                .and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|x| x.parse().ok())))
                .filter(|d| d.is_finite() && *d > 0.0);
            let lang = s
                .get("tags")
                .and_then(|t| t.get("language"))
                .and_then(Value::as_str)
                .map(|l| l.trim().to_ascii_lowercase())
                .unwrap_or_default();

            if kind == "video" {
                codecs.push(format!("{kind}:{name}"));
                if video_duration_secs.is_none() {
                    video_duration_secs = dur;
                }
            } else if kind == "audio" {
                codecs.push(format!("{kind}:{name}"));
                if audio_duration_secs.is_none() {
                    audio_duration_secs = dur;
                }
                if !lang.is_empty() && !audio_langs.contains(&lang) {
                    audio_langs.push(lang);
                }
            } else if kind == "subtitle" && !lang.is_empty() && !subtitle_langs.contains(&lang) {
                subtitle_langs.push(lang);
            }
        }
    }
    Ok(MediaProbeDetails {
        codecs,
        format_duration_secs,
        video_duration_secs,
        audio_duration_secs,
        audio_langs,
        subtitle_langs,
    })
}

/// Probe media container streams with concurrent stdout/stderr draining so pipes can never deadlock.
pub fn probe_media_streams(ffprobe_exe: &Path, media_path: &Path) -> Result<Vec<String>, AppError> {
    Ok(probe_media_details(ffprobe_exe, media_path)?.codecs)
}

/// Validate trimmed duration and A/V sync (ignoring non-AV data/chapter tracks).
pub fn verify_expected_section_duration(
    details: &MediaProbeDetails,
    expected_secs: f64,
) -> Result<(), AppError> {
    if !expected_secs.is_finite() || expected_secs <= 0.0 {
        return Ok(());
    }
    let tol = (expected_secs * 0.25).max(2.5);
    if let Some(actual) = details.video_duration_secs.or(details.audio_duration_secs).or(details.format_duration_secs) {
        if (actual - expected_secs).abs() > tol {
            return Err(AppError::verification(format!(
                "Trimmed duration mismatch: expected ~{expected_secs:.1}s, got {actual:.1}s."
            )));
        }
    }
    if let (Some(vd), Some(ad)) = (details.video_duration_secs, details.audio_duration_secs) {
        if (vd - ad).abs() > 1.5 {
            return Err(AppError::verification(format!(
                "Audio/video duration drift exceeded tolerance (video {vd:.2}s vs audio {ad:.2}s)."
            )));
        }
    }
    Ok(())
}

/// Commit any staged .srt sidecar files alongside the verified final media path.
pub fn commit_srt_sidecars(
    stage_dir: &Path,
    dest_dir: &Path,
    final_media_path: &Path,
) -> Vec<String> {
    let mut committed = Vec::new();
    let Ok(rd) = fs::read_dir(stage_dir) else {
        return committed;
    };
    let final_stem = final_media_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("download");
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        if ext != "srt" {
            continue;
        }
        let raw_name = p.file_name().and_then(|n| n.to_str()).unwrap_or("sub.srt");
        // Keep language suffix if present (e.g. .ar.srt) attached to final_stem
        let lang_suffix = raw_name
            .strip_suffix(".srt")
            .and_then(|stem| stem.rsplit_once('.').map(|(_, l)| l))
            .filter(|l| l.len() <= 10 && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
        let target_name = match lang_suffix {
            Some(l) => sanitize_final_filename(&format!("{final_stem}.{l}.srt")),
            None => sanitize_final_filename(&format!("{final_stem}.srt")),
        };
        let target = clean_display_path(&dest_dir.join(&target_name));
        if path_looks_outside_dir(dest_dir, &target) {
            continue;
        }
        let final_target = if target.exists() {
            next_renamed_path(dest_dir, &target_name)
        } else {
            target
        };
        if fs::rename(&p, &final_target).is_ok() {
            committed.push(final_target.to_string_lossy().to_string());
        }
    }
    committed
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConflictPlan {
    MoveTo { target: PathBuf, overwrite: bool },
    Skip { existing: PathBuf },
    Ask { existing: PathBuf, suggested: PathBuf },
}

pub fn next_renamed_path(dest_dir: &Path, clean_filename: &str) -> PathBuf {
    let p = Path::new(clean_filename);
    let stem = p
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("download");
    let ext = p.extension().and_then(|e| e.to_str());
    for n in 1..10_000u32 {
        let candidate_name = match ext {
            Some(e) if !e.is_empty() => format!("{stem}_{n}.{e}"),
            _ => format!("{stem}_{n}"),
        };
        let cand = dest_dir.join(candidate_name);
        if !cand.exists() {
            return clean_display_path(&cand);
        }
    }
    clean_display_path(&dest_dir.join(format!("{stem}_{}", uuid::Uuid::new_v4().simple())))
}

/// Resolve destination path under the caller's reservation lock so concurrent workers never collide.
pub fn resolve_conflict_plan(
    dest_dir: &Path,
    clean_filename: &str,
    policy: ConflictPolicy,
) -> Result<ConflictPlan, AppError> {
    let safe_name = sanitize_final_filename(clean_filename);
    let base_target = clean_display_path(&dest_dir.join(&safe_name));
    if path_looks_outside_dir(dest_dir, &base_target) {
        return Err(AppError::security(
            "computed destination path escapes destination directory",
        ));
    }
    if !base_target.exists() {
        return Ok(ConflictPlan::MoveTo {
            target: base_target,
            overwrite: false,
        });
    }
    match policy {
        ConflictPolicy::Rename => Ok(ConflictPlan::MoveTo {
            target: next_renamed_path(dest_dir, &safe_name),
            overwrite: false,
        }),
        ConflictPolicy::Skip => Ok(ConflictPlan::Skip {
            existing: base_target,
        }),
        ConflictPolicy::Overwrite => Ok(ConflictPlan::MoveTo {
            target: base_target,
            overwrite: true,
        }),
        ConflictPolicy::Ask => Ok(ConflictPlan::Ask {
            existing: base_target,
            suggested: next_renamed_path(dest_dir, &safe_name),
        }),
    }
}

/// Move verified staged file into final clean destination path and remove the empty staging directory.
pub fn commit_staged_file(
    staged_path: &Path,
    dest_dir: &Path,
    target_path: &Path,
    overwrite: bool,
    stage_dir: &Path,
) -> Result<PathBuf, AppError> {
    if path_looks_outside_dir(dest_dir, target_path) {
        return Err(AppError::security(
            "commit target escapes authorized destination directory",
        ));
    }
    if overwrite && target_path.is_file() {
        fs::rename(staged_path, target_path)
            .map_err(|e| AppError::io(format!("overwrite final file failed: {e}")))?;
    } else if target_path.exists() {
        return Err(AppError::io("destination file already exists"));
    } else {
        fs::rename(staged_path, target_path)
            .map_err(|e| AppError::io(format!("move verified file into destination failed: {e}")))?;
    }
    let _ = fs::remove_dir_all(stage_dir);
    Ok(clean_display_path(target_path))
}

/// Delete an attempt staging directory completely (used strictly on cancel/remove or when auto_clean_temp is on).
pub fn cleanup_stage_dir(dest_dir: &Path, attempt_id: &str) -> Result<usize, AppError> {
    let stage = attempt_stage_dir(dest_dir, attempt_id);
    if !stage.exists() {
        return Ok(0);
    }
    if path_looks_outside_dir(dest_dir, &stage) {
        return Err(AppError::security("staging directory escapes destination directory"));
    }
    let mut removed = 0usize;
    if let Ok(entries) = fs::read_dir(&stage) {
        removed = entries.count();
    }
    fs::remove_dir_all(&stage)
        .map_err(|e| AppError::io(format!("cleanup staging dir failed: {e}")))?;
    Ok(removed)
}

/// Clean up a failed attempt staging directory only when `auto_clean_temp` is enabled.
/// Successful commits and explicit user cancels always remove staging files regardless.
pub fn cleanup_failed_stage_dir(
    dest_dir: &Path,
    attempt_id: &str,
    auto_clean_temp: bool,
) -> Result<usize, AppError> {
    if auto_clean_temp {
        cleanup_stage_dir(dest_dir, attempt_id)
    } else {
        Ok(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_validation_blocks_dangerous_schemes() {
        assert!(validate_media_url("http://127.0.0.1:8080/a.mp4").is_ok());
        assert!(validate_media_url("https://example.com/v").is_ok());
        assert!(validate_media_url("javascript:alert(1)").is_err());
        assert!(validate_media_url("file:///C:/Windows/win.ini").is_err());
        assert!(validate_media_url("data:text/html,hi").is_err());
        assert!(validate_media_url("").is_err());
    }

    #[test]
    fn blocks_sibling_prefix_confusion_and_reserved_names() {
        let base = PathBuf::from(r"D:\downloads\dl");
        let sibling = PathBuf::from(r"D:\downloads\dl2\evil.mp4");
        let inside = PathBuf::from(r"D:\downloads\dl\good.mp4");
        let traversal = PathBuf::from(r"D:\downloads\dl\..\dl2\evil.mp4");
        assert!(path_looks_outside_dir(&base, &sibling));
        assert!(path_looks_outside_dir(&base, &traversal));
        assert!(!path_looks_outside_dir(&base, &inside));

        assert_eq!(sanitize_filename_segment("CON", "item", 60), "_CON");
        assert_eq!(sanitize_filename_segment("nul.mp4", "item", 60), "_nul.mp4");
        assert_eq!(sanitize_filename_segment("COM1", "item", 60), "_COM1");
        assert_eq!(sanitize_filename_segment("LPT9", "item", 60), "_LPT9");
        assert_eq!(sanitize_filename_segment("تجربة:فيديو*", "item", 60), "تجربةفيديو");
    }

    #[test]
    fn detects_temp_names_and_clean_conflict_policies() {
        assert!(is_temp_artifact_name("video.mp4.part"));
        assert!(is_temp_artifact_name("video.mp4.part-Frag3"));
        assert!(is_temp_artifact_name("video.mp4.ytdl"));
        assert!(is_temp_artifact_name("video.temp.mp4"));
        assert!(!is_temp_artifact_name("video.mp4"));

        let tmp = std::env::temp_dir().join(format!("rf_conflict_{}", uuid::Uuid::new_v4().simple()));
        let _ = fs::create_dir_all(&tmp);
        let existing = tmp.join("clip.mp4");
        let _ = fs::write(&existing, b"data");

        match resolve_conflict_plan(&tmp, "clip.mp4", ConflictPolicy::Rename) {
            Ok(ConflictPlan::MoveTo { target, overwrite }) => {
                assert!(!overwrite);
                assert_eq!(target.file_name().and_then(|n| n.to_str()), Some("clip_1.mp4"));
            }
            other => panic!("expected rename plan, got {other:?}"),
        }
        assert!(matches!(
            resolve_conflict_plan(&tmp, "clip.mp4", ConflictPolicy::Skip),
            Ok(ConflictPlan::Skip { .. })
        ));
        assert!(matches!(
            resolve_conflict_plan(&tmp, "clip.mp4", ConflictPolicy::Overwrite),
            Ok(ConflictPlan::MoveTo { overwrite: true, .. })
        ));
        assert!(matches!(
            resolve_conflict_plan(&tmp, "clip.mp4", ConflictPolicy::Ask),
            Ok(ConflictPlan::Ask { .. })
        ));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn rejects_missing_and_empty_staged_outputs() {
        let tmp = std::env::temp_dir().join(format!("rf_verify_stage_{}", uuid::Uuid::new_v4().simple()));
        let _ = fs::create_dir_all(&tmp);
        let missing = tmp.join("clip.mp4");
        assert!(verify_staged_media(0, false, Some(&missing.to_string_lossy()), &tmp, SystemTime::now(), None).is_err());

        let zero = tmp.join("empty.mp4");
        let _ = fs::write(&zero, b"");
        assert!(verify_staged_media(0, false, Some(&zero.to_string_lossy()), &tmp, SystemTime::now(), None).is_err());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn rf29_extension_probe_url_blocks_ssrf_credentials_and_unapproved_hosts() {
        use std::net::IpAddr;
        // Non-public IPv4 & IPv6 & IPv4-mapped IPv6
        for ip_s in [
            "127.0.0.1",
            "10.0.0.5",
            "172.16.1.2",
            "192.168.1.10",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fe80::1",
            "fc00::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "2001:db8::1",
        ] {
            let ip: IpAddr = ip_s.parse().unwrap();
            assert!(is_non_public_ip(ip), "expected non-public: {ip_s}");
        }
        assert!(!is_non_public_ip("8.8.8.8".parse().unwrap()));
        assert!(!is_non_public_ip("2606:4700:4700::1111".parse().unwrap()));

        // Blocked URLs: credentials, non-web schemes, localhost/local, private IP literals, control chars
        for bad in [
            "javascript:alert(1)",
            "file:///C:/Windows/win.ini",
            "https://noreply@www.youtube.com/watch?v=abcdefghijk",
            "https://user:pass@127.0.0.1/watch?v=abcdefghijk",
            "http://localhost/watch?v=1",
            "http://box.local/video.mp4",
            "http://intranet/video.mp4",
            "http://127.0.0.1:48921/v1/ping",
            "http://[::1]/v1/ping",
            "http://[::ffff:127.0.0.1]/v1/ping",
            "https://www.youtube.com/watch?v=abc\r\nHost: evil",
        ] {
            let err = validate_extension_probe_url(bad, false).unwrap_err();
            assert_eq!(err.code, "invalid_url", "expected invalid_url for {bad}, got {}", err.code);
        }

        // Unapproved public hosts fail closed with probe_unavailable
        let err_gh = validate_extension_probe_url("https://github.com/Ahmedrgp/ReelFinch", false).unwrap_err();
        assert_eq!(err_gh.code, "probe_unavailable");
        let err_lookalike = validate_extension_probe_url("https://youtube.com.evil.example/watch?v=12345678901", false).unwrap_err();
        assert_eq!(err_lookalike.code, "probe_unavailable");

        // Approved provider host passes syntactic validation
        assert!(validate_extension_probe_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ", false).is_ok());
        assert!(validate_extension_probe_url("https://vimeo.com/123456789", false).is_ok());
        assert!(validate_extension_probe_url("https://clips.twitch.tv/FunClipSlug", false).is_ok());
    }
}
