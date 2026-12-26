use crate::error::AppError;
use crate::job::{spawn_in_job, JobHandle};
use crate::models::{MediaPreview, MediaQualityOption};
use crate::tools::ToolPaths;
use crate::verify::validate_media_url;
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use url::Url;

/// Owns the active URL probe Job Object so a newer URL immediately cancels stale probes.
pub struct ProbeController {
    seq: AtomicU64,
    active_job: Mutex<Option<Arc<JobHandle>>>,
}

impl Default for ProbeController {
    fn default() -> Self {
        Self::new()
    }
}

impl ProbeController {
    pub fn new() -> Self {
        Self {
            seq: AtomicU64::new(0),
            active_job: Mutex::new(None),
        }
    }

    pub fn cancel_active(&self) {
        self.seq.fetch_add(1, Ordering::AcqRel);
        if let Ok(mut guard) = self.active_job.lock() {
            if let Some(job) = guard.take() {
                let _ = job.terminate();
            }
        }
    }

    pub fn begin_probe(&self, job: Arc<JobHandle>) -> u64 {
        let req_id = self.seq.fetch_add(1, Ordering::AcqRel) + 1;
        if let Ok(mut guard) = self.active_job.lock() {
            if let Some(prev) = guard.replace(job) {
                let _ = prev.terminate();
            }
        }
        req_id
    }

    pub fn is_latest(&self, req_id: u64) -> bool {
        self.seq.load(Ordering::Acquire) == req_id
    }

    pub fn finish_probe(&self, req_id: u64) {
        if self.is_latest(req_id) {
            if let Ok(mut guard) = self.active_job.lock() {
                *guard = None;
            }
        }
    }
}

/// Detect whether URL refers to a specific video inside a playlist (e.g. `?v=...&list=...`).
pub fn is_video_in_playlist_url(raw_url: &str) -> bool {
    let Ok(parsed) = Url::parse(raw_url) else {
        return false;
    };
    let mut has_v = false;
    let mut has_list = false;
    for (k, v) in parsed.query_pairs() {
        let key = k.to_ascii_lowercase();
        if key == "v" && !v.trim().is_empty() {
            has_v = true;
        }
        if key == "list" && !v.trim().is_empty() {
            has_list = true;
        }
    }
    has_v && has_list
}

/// Run yt-dlp metadata extraction inside a Windows Job Object and return structured MediaPreview.
pub fn probe_media_url(
    raw_url: &str,
    preferred_quality: &str,
    tools: &ToolPaths,
    controller: &ProbeController,
) -> Result<MediaPreview, AppError> {
    let valid_url = validate_media_url(raw_url)?;
    let Some(ytdlp_exe) = tools.yt_dlp.as_ref().filter(|p| p.is_file()) else {
        return Err(AppError::process("yt-dlp.exe is missing from tools directory."));
    };

    let job = Arc::new(JobHandle::new()?);
    let req_id = controller.begin_probe(Arc::clone(&job));
    let video_in_playlist = is_video_in_playlist_url(&valid_url);

    let mut args = vec![
        "--ignore-config".to_string(),
        "--encoding".to_string(),
        "utf-8".to_string(),
        "--no-colors".to_string(),
        "--no-warnings".to_string(),
        "--no-download".to_string(),
        "--dump-single-json".to_string(),
        "--flat-playlist".to_string(),
        "--socket-timeout".to_string(),
        "15".to_string(),
    ];
    if video_in_playlist {
        // Probe single video metadata cleanly without stalling on giant playlist expansion.
        args.push("--no-playlist".to_string());
    }
    if let Some(qjs) = &tools.quickjs {
        args.push("--js-runtimes".to_string());
        args.push(format!("quickjs:{}", qjs.to_string_lossy()));
    }
    args.push("--".to_string());
    args.push(valid_url.clone());

    let env_overrides = [("PYTHONUTF8", "1"), ("PYTHONIOENCODING", "utf-8")];
    let mut child = match spawn_in_job(&job, ytdlp_exe, &args, &env_overrides, None) {
        Ok(c) => c,
        Err(e) => {
            controller.finish_probe(req_id);
            return Err(e);
        }
    };

    let mut stderr_pipe = child
        .stderr
        .try_clone()
        .map_err(|e| AppError::io(format!("clone probe stderr failed: {e}")))?;
    let stderr_handle = thread::spawn(move || {
        let mut buf = String::new();
        let _ = stderr_pipe.read_to_string(&mut buf);
        buf
    });

    let mut stdout_buf = String::new();
    let _ = child.stdout.read_to_string(&mut stdout_buf);
    let stderr_buf = stderr_handle.join().unwrap_or_default();
    let exit_code = child.wait()?;
    let _ = job.terminate();
    controller.finish_probe(req_id);

    if !controller.is_latest(req_id) {
        return Err(AppError::new("probe_cancelled", "Superseded by newer URL probe."));
    }

    if exit_code != 0 {
        let first_err = stderr_buf
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("Unable to inspect media URL.");
        return Err(AppError::process(first_err));
    }

    let json: Value = serde_json::from_str(stdout_buf.trim())
        .map_err(|e| AppError::process(format!("Invalid metadata JSON from yt-dlp: {e}")))?;

    Ok(build_preview_from_json(
        req_id,
        &valid_url,
        &json,
        preferred_quality,
        video_in_playlist,
    ))
}

/// Expand a playlist URL into individual item URLs using yt-dlp flat-playlist mode inside a Job Object.
pub fn expand_playlist_urls(raw_url: &str, tools: &ToolPaths) -> Result<Vec<String>, AppError> {
    let valid_url = validate_media_url(raw_url)?;
    let Some(ytdlp_exe) = tools.yt_dlp.as_ref().filter(|p| p.is_file()) else {
        return Err(AppError::process("yt-dlp.exe is missing from tools directory."));
    };

    let job = Arc::new(JobHandle::new()?);
    let mut args = vec![
        "--ignore-config".to_string(),
        "--encoding".to_string(),
        "utf-8".to_string(),
        "--no-colors".to_string(),
        "--no-warnings".to_string(),
        "--flat-playlist".to_string(),
        "--yes-playlist".to_string(),
        "--print".to_string(),
        "%(url)j".to_string(),
        "--socket-timeout".to_string(),
        "15".to_string(),
    ];
    if let Some(qjs) = &tools.quickjs {
        args.push("--js-runtimes".to_string());
        args.push(format!("quickjs:{}", qjs.to_string_lossy()));
    }
    args.push("--".to_string());
    args.push(valid_url.clone());

    let env_overrides = [("PYTHONUTF8", "1"), ("PYTHONIOENCODING", "utf-8")];
    let mut child = spawn_in_job(&job, ytdlp_exe, &args, &env_overrides, None)?;

    let mut stderr_pipe = child
        .stderr
        .try_clone()
        .map_err(|e| AppError::io(format!("clone playlist stderr failed: {e}")))?;
    let stderr_handle = thread::spawn(move || {
        let mut buf = String::new();
        let _ = stderr_pipe.read_to_string(&mut buf);
        buf
    });

    let mut stdout_buf = String::new();
    let _ = child.stdout.read_to_string(&mut stdout_buf);
    let stderr_buf = stderr_handle.join().unwrap_or_default();
    let exit_code = child.wait()?;
    let _ = job.terminate();

    if exit_code != 0 {
        let first_err = stderr_buf
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("Unable to expand playlist URL.");
        return Err(AppError::process(first_err));
    }

    let mut urls = Vec::new();
    for line in stdout_buf.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(u) = serde_json::from_str::<String>(trimmed) {
            if u.starts_with("http://") || u.starts_with("https://") {
                urls.push(u);
            }
        }
    }
    if urls.is_empty() {
        urls.push(valid_url);
    }
    Ok(urls)
}

pub fn build_preview_from_json(
    request_id: u64,
    url: &str,
    json: &Value,
    preferred_quality: &str,
    video_in_playlist: bool,
) -> MediaPreview {
    let entries = json.get("entries").and_then(Value::as_array);
    let is_playlist = json
        .get("_type")
        .and_then(Value::as_str)
        .map(|t| t == "playlist")
        .unwrap_or(false)
        || entries.is_some();

    let title = json
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Untitled Media")
        .to_string();

    let uploader = json
        .get("uploader")
        .or_else(|| json.get("channel"))
        .or_else(|| json.get("extractor_key"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let duration_secs = json
        .get("duration")
        .and_then(Value::as_f64)
        .filter(|d| d.is_finite() && *d > 0.0);

    let thumbnail_url = json
        .get("thumbnail")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
        .map(str::to_string);

    let playlist_count = entries.map(Vec::len);
    let playlist_title = if is_playlist {
        Some(title.clone())
    } else {
        json.get("playlist_title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };

    let mut heights: BTreeMap<u32, MediaQualityOption> = BTreeMap::new();
    let mut audio_size: Option<u64> = None;

    if let Some(formats) = json.get("formats").and_then(Value::as_array) {
        for f in formats {
            let vcodec = f.get("vcodec").and_then(Value::as_str).unwrap_or("none");
            let acodec = f.get("acodec").and_then(Value::as_str).unwrap_or("none");
            let size = f
                .get("filesize")
                .and_then(Value::as_u64)
                .or_else(|| f.get("filesize_approx").and_then(Value::as_u64));
            let ext = f
                .get("ext")
                .and_then(Value::as_str)
                .unwrap_or("mp4")
                .to_string();

            if vcodec != "none" {
                if let Some(h) = f.get("height").and_then(Value::as_u64).filter(|&x| x >= 144) {
                    let h32 = h as u32;
                    heights
                        .entry(h32)
                        .and_modify(|existing| {
                            if size.unwrap_or(0) > existing.filesize_approx.unwrap_or(0) {
                                existing.filesize_approx = size;
                            }
                        })
                        .or_insert(MediaQualityOption {
                            id: h32.to_string(),
                            label: format!("{h32}p"),
                            height: Some(h32),
                            ext,
                            filesize_approx: size,
                            is_audio_only: false,
                        });
                }
            } else if acodec != "none" && size.unwrap_or(0) > audio_size.unwrap_or(0) {
                audio_size = size;
            }
        }
    }

    // Fallback when direct media URL has top-level height/ext only.
    if heights.is_empty() && !is_playlist {
        if let Some(h) = json.get("height").and_then(Value::as_u64).filter(|&x| x >= 144) {
            let h32 = h as u32;
            let ext = json
                .get("ext")
                .and_then(Value::as_str)
                .unwrap_or("mp4")
                .to_string();
            let size = json
                .get("filesize")
                .and_then(Value::as_u64)
                .or_else(|| json.get("filesize_approx").and_then(Value::as_u64));
            heights.insert(
                h32,
                MediaQualityOption {
                    id: h32.to_string(),
                    label: format!("{h32}p"),
                    height: Some(h32),
                    ext,
                    filesize_approx: size,
                    is_audio_only: false,
                },
            );
        }
    }

    let mut available_qualities: Vec<MediaQualityOption> = heights.into_values().rev().collect();
    // Always offer Audio MP3 conversion via bundled ffmpeg.
    available_qualities.push(MediaQualityOption {
        id: "mp3".to_string(),
        label: "MP3".to_string(),
        height: None,
        ext: "mp3".to_string(),
        filesize_approx: audio_size,
        is_audio_only: true,
    });

    let pref = preferred_quality.trim().to_ascii_lowercase();
    let (preferred_quality_available, effective_quality, fallback_notice) = if pref == "mp3" {
        (true, "mp3".to_string(), None)
    } else if pref == "best" || pref.is_empty() {
        let best_id = available_qualities
            .iter()
            .find(|q| !q.is_audio_only)
            .map(|q| q.id.clone())
            .unwrap_or_else(|| "best".to_string());
        (true, best_id, None)
    } else if available_qualities.iter().any(|q| q.id == pref) {
        (true, pref, None)
    } else if let Some(first_vid) = available_qualities.iter().find(|q| !q.is_audio_only) {
        (
            false,
            first_vid.id.clone(),
            Some(format!(
                "Requested {pref}p is unavailable; best available is {}.",
                first_vid.label
            )),
        )
    } else {
        (true, "best".to_string(), None)
    };

    MediaPreview {
        request_id,
        url: url.to_string(),
        title,
        uploader,
        duration_secs,
        thumbnail_url,
        is_playlist,
        is_video_in_playlist: video_in_playlist || (!is_playlist && playlist_title.is_some()),
        playlist_count,
        playlist_title,
        available_qualities,
        preferred_quality_available,
        effective_quality,
        fallback_notice,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn detects_video_in_playlist_and_quality_fallback() {
        assert!(is_video_in_playlist_url(
            "https://www.youtube.com/watch?v=abc123&list=PLxyz"
        ));
        assert!(!is_video_in_playlist_url(
            "https://www.youtube.com/watch?v=abc123"
        ));
        assert!(!is_video_in_playlist_url(
            "https://www.youtube.com/playlist?list=PLxyz"
        ));

        let sample = json!({
            "title": "Sample Clip",
            "duration": 95.5,
            "uploader": "Local Studio",
            "formats": [
                { "vcodec": "avc1", "acodec": "none", "height": 720, "ext": "mp4", "filesize": 5000000 },
                { "vcodec": "avc1", "acodec": "none", "height": 360, "ext": "mp4", "filesize": 2000000 },
                { "vcodec": "none", "acodec": "mp4a", "ext": "m4a", "filesize": 900000 }
            ]
        });
        let p = build_preview_from_json(1, "http://127.0.0.1/v.mp4", &sample, "1080", true);
        assert!(p.is_video_in_playlist);
        assert!(!p.preferred_quality_available);
        assert_eq!(p.effective_quality, "720");
        assert!(p.fallback_notice.is_some());
        assert_eq!(p.available_qualities.len(), 3);
        assert_eq!(p.available_qualities[0].id, "720");
        assert_eq!(p.available_qualities[2].id, "mp3");
    }
}
