use crate::error::AppError;
use crate::job::{spawn_in_job, JobHandle};
use serde_json::Value;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};
use url::Url;

/// Allow strictly http:// and https:// URLs with a non-empty host.
pub fn validate_media_url(raw: &str) -> Result<String, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::invalid_input("URL is required."));
    }
    let parsed = Url::parse(trimmed)
        .map_err(|_| AppError::invalid_input("Invalid URL format."))?;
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

/// Validate destination directory path and ensure it can be created safely.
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
    // Check *.temp.<ext>
    if let Some((stem, _ext)) = lower.rsplit_once('.') {
        if stem.ends_with(".temp") {
            return true;
        }
    }
    false
}

/// Check that candidate sits strictly inside base_dir without traversal or symlink escape.
pub fn ensure_path_inside_dir(base_dir: &Path, candidate: &Path) -> Result<PathBuf, AppError> {
    let base_canon = fs::canonicalize(base_dir)
        .map_err(|e| AppError::verification(format!("cannot canonicalize base dir: {e}")))?;
    let cand_canon = fs::canonicalize(candidate)
        .map_err(|e| AppError::verification(format!("final output file missing or inaccessible: {e}")))?;
    if !cand_canon.starts_with(&base_canon) {
        return Err(AppError::verification(
            "final output path escapes the authorized destination directory",
        ));
    }
    Ok(cand_canon)
}

pub fn path_looks_outside_dir(base_dir: &Path, candidate: &Path) -> bool {
    if !candidate.is_absolute() {
        return true;
    }
    for comp in candidate.components() {
        if matches!(comp, Component::ParentDir) {
            return true;
        }
    }
    let norm_base = strip_win_prefix(&base_dir.to_string_lossy().to_lowercase());
    let norm_cand = strip_win_prefix(&candidate.to_string_lossy().to_lowercase());
    !norm_cand.starts_with(&norm_base)
}

fn strip_win_prefix(p: &str) -> String {
    p.strip_prefix(r"\\?\").unwrap_or(p).replace('/', "\\")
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

#[derive(Debug, Clone)]
pub struct VerifiedMedia {
    pub filepath: PathBuf,
    pub size_bytes: u64,
    pub stream_codecs: Vec<String>,
}

/// Enforce all RF01 truthful-completion gates before allowing Finished state or History record.
pub fn verify_final_media(
    exit_code: u32,
    was_cancelled_or_paused: bool,
    captured_filepath: Option<&str>,
    dest_dir: &Path,
    attempt_id: &str,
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
    if path_looks_outside_dir(dest_dir, &candidate) {
        return Err(AppError::verification(
            "reported output path is outside destination directory",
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

    let expected_marker = format!("[rf_{attempt_id}]");
    if !raw_name.contains(&expected_marker) {
        return Err(AppError::verification(
            "reported output file does not match current attempt ownership marker",
        ));
    }

    if !candidate.is_file() {
        return Err(AppError::verification(
            "final output file is missing on disk after tool exit",
        ));
    }

    let canonical = ensure_path_inside_dir(dest_dir, &candidate)?;
    let meta = fs::metadata(&canonical)
        .map_err(|e| AppError::verification(format!("cannot stat final output file: {e}")))?;
    if !meta.is_file() {
        return Err(AppError::verification("final output path is not a regular file"));
    }
    let size_bytes = meta.len();
    if size_bytes == 0 {
        return Err(AppError::verification("final output file is empty (0 bytes)"));
    }

    // Reject stale pre-existing files whose modification time predates this attempt.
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

    let codecs = probe_media_streams(probe_path, &canonical)?;
    if codecs.is_empty() {
        return Err(AppError::verification(
            "ffprobe found no valid audio or video streams",
        ));
    }

    Ok(VerifiedMedia {
        filepath: clean_display_path(&canonical),
        size_bytes,
        stream_codecs: codecs,
    })
}

fn probe_media_streams(ffprobe_exe: &Path, media_path: &Path) -> Result<Vec<String>, AppError> {
    let job = JobHandle::new()?;
    let args = vec![
        "-v".to_string(),
        "error".to_string(),
        "-show_entries".to_string(),
        "stream=codec_type,codec_name".to_string(),
        "-of".to_string(),
        "json".to_string(),
        media_path.to_string_lossy().to_string(),
    ];
    let mut child = spawn_in_job(&job, ffprobe_exe, &args, &[], None)?;
    let mut stdout_buf = String::new();
    let mut stderr_buf = String::new();
    let _ = child.stdout.read_to_string(&mut stdout_buf);
    let _ = child.stderr.read_to_string(&mut stderr_buf);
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
    let mut codecs = Vec::new();
    if let Some(streams) = json.get("streams").and_then(Value::as_array) {
        for s in streams {
            let kind = s.get("codec_type").and_then(Value::as_str).unwrap_or("");
            if kind == "video" || kind == "audio" {
                let name = s
                    .get("codec_name")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown");
                codecs.push(format!("{kind}:{name}"));
            }
        }
    }
    Ok(codecs)
}

/// Remove incomplete temp artifacts belonging strictly to the given attempt_id.
pub fn cleanup_attempt_temp_files(dest_dir: &Path, attempt_id: &str) -> Result<usize, AppError> {
    let marker = format!("[rf_{attempt_id}]");
    let mut removed = 0usize;
    let entries = fs::read_dir(dest_dir)
        .map_err(|e| AppError::io(format!("cannot scan destination directory: {e}")))?;
    for entry in entries.flatten() {
        let file_name = entry.file_name().to_string_lossy().to_string();
        if file_name.contains(&marker) && is_temp_artifact_name(&file_name) {
            let path = entry.path();
            if path.is_file() && fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
    }
    Ok(removed)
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
    fn detects_temp_names() {
        assert!(is_temp_artifact_name("video [rf_1].mp4.part"));
        assert!(is_temp_artifact_name("video [rf_1].mp4.part-Frag3"));
        assert!(is_temp_artifact_name("video [rf_1].mp4.ytdl"));
        assert!(is_temp_artifact_name("video [rf_1].temp.mp4"));
        assert!(is_temp_artifact_name("video [rf_1].temp"));
        assert!(!is_temp_artifact_name("video [rf_1].mp4"));
        assert!(!is_temp_artifact_name("video [rf_1].mp3"));
    }

    #[test]
    fn rejects_missing_and_stale_outputs() {
        let tmp = std::env::temp_dir().join(format!("rf_verify_test_{}", uuid::Uuid::new_v4().simple()));
        let _ = fs::create_dir_all(&tmp);
        let missing = tmp.join("clip [rf_abc].mp4");
        let res = verify_final_media(
            0,
            false,
            Some(&missing.to_string_lossy()),
            &tmp,
            "abc",
            SystemTime::now(),
            None,
        );
        assert!(res.is_err());
        let _ = fs::remove_dir_all(&tmp);
    }
}
