use crate::error::AppError;
use crate::job::{spawn_in_job, JobHandle};
use crate::models::{
    AudioTrackOption, ChapterInfo, MediaPreview, MediaQualityOption, PlaylistEntryItem,
    PlaylistInfo, SubtitleTrackOption,
};
use crate::tools::ToolPaths;
use crate::verify::validate_media_url;
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use url::Url;

pub const DEFAULT_PROBE_TIMEOUT_SECS: u64 = 35;
/// The QuickJS fallback is skipped when less time than this is left.
const MIN_FALLBACK_BUDGET: Duration = Duration::from_secs(3);

pub fn resolve_probe_timeout() -> Duration {
    let secs = std::env::var("REELFINCH_PROBE_TIMEOUT_SECS")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(|s| s.clamp(1, 180))
        .unwrap_or(DEFAULT_PROBE_TIMEOUT_SECS);
    Duration::from_secs(secs)
}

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

fn is_direct_media_url(raw_url: &str) -> bool {
    let Ok(parsed) = Url::parse(raw_url) else {
        return false;
    };
    let path = parsed.path().to_ascii_lowercase();
    [".mp4", ".mkv", ".webm", ".mov", ".m4a", ".mp3", ".ogg", ".flac", ".avi"]
        .iter()
        .any(|ext| path.ends_with(ext))
}

#[derive(Debug, Clone, Default)]
pub struct ProbePrefs<'a> {
    pub preferred_quality: &'a str,
    pub preferred_audio_lang: &'a str,
    pub preferred_sub_langs: &'a str,
}

/// True only for YouTube hosts, where the player JavaScript can be skipped for a metadata preview.
pub fn is_youtube_url(raw_url: &str) -> bool {
    let Ok(parsed) = Url::parse(raw_url) else {
        return false;
    };
    matches!(
        parsed.host_str(),
        Some("youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com" | "youtu.be")
    )
}

/// Build yt-dlp arguments for a metadata-only preview.
/// `fast_youtube_skip_js` skips solving download signatures, which a preview never uses.
pub fn build_probe_args(
    valid_url: &str,
    video_in_playlist: bool,
    fast_youtube_skip_js: bool,
    quickjs: Option<&Path>,
) -> Vec<String> {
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
        args.push("--no-playlist".to_string());
    }
    if fast_youtube_skip_js {
        args.push("--extractor-args".to_string());
        args.push("youtube:player_skip=js;skip=translated_subs".to_string());
    } else if let Some(qjs) = quickjs {
        args.push("--js-runtimes".to_string());
        args.push(format!("quickjs:{}", qjs.to_string_lossy()));
    }
    args.push("--".to_string());
    args.push(valid_url.to_string());
    args
}

fn has_usable_formats(preview: &MediaPreview) -> bool {
    !preview.audio_tracks.is_empty()
        || preview.available_qualities.iter().any(|q| !q.is_audio_only)
}

struct StageOutput {
    exit_code: u32,
    stdout: String,
    stderr: String,
}

/// One preview request: both probe stages share its Job Object, sequence id, and deadline.
struct ProbeRequest<'a> {
    controller: &'a ProbeController,
    job: &'a JobHandle,
    req_id: u64,
    deadline: Instant,
    timeout: Duration,
}

impl ProbeRequest<'_> {
    fn ensure_latest(&self) -> Result<(), AppError> {
        if self.controller.is_latest(self.req_id) {
            Ok(())
        } else {
            Err(AppError::new("probe_cancelled", "Superseded by newer URL probe."))
        }
    }

    fn remaining(&self) -> Duration {
        self.deadline.saturating_duration_since(Instant::now())
    }

    /// Run yt-dlp once and collect its output. Kills the process tree on cancel or timeout.
    fn run_ytdlp(&self, ytdlp_exe: &Path, args: &[String]) -> Result<StageOutput, AppError> {
        let env_overrides = [("PYTHONUTF8", "1"), ("PYTHONIOENCODING", "utf-8")];
        let child = spawn_in_job(self.job, ytdlp_exe, args, &env_overrides, None)?;

        let mut stderr_pipe = child
            .stderr
            .try_clone()
            .map_err(|e| AppError::io(format!("clone probe stderr failed: {e}")))?;
        let stderr_handle = thread::spawn(move || {
            let mut buf = String::new();
            let _ = stderr_pipe.read_to_string(&mut buf);
            buf
        });
        let mut stdout_pipe = child
            .stdout
            .try_clone()
            .map_err(|e| AppError::io(format!("clone probe stdout failed: {e}")))?;
        let stdout_handle = thread::spawn(move || {
            let mut buf = String::new();
            let _ = stdout_pipe.read_to_string(&mut buf);
            buf
        });

        let outcome = loop {
            if let Err(e) = self.ensure_latest() {
                break Err(e);
            }
            let remaining = self.remaining();
            if remaining.is_zero() {
                break Err(AppError::new(
                    "probe_timeout",
                    format!(
                        "Preview timed out after {}s. You can retry or download directly.",
                        self.timeout.as_secs()
                    ),
                ));
            }
            match child.wait_timeout(remaining.min(Duration::from_millis(120))) {
                Ok(Some(code)) => break Ok(code),
                Ok(None) => continue,
                Err(e) => break Err(e),
            }
        };
        let _ = self.job.terminate();
        if outcome.is_err() {
            let _ = child.wait_timeout(Duration::from_secs(2));
        }
        let stdout_buf = stdout_handle.join().unwrap_or_default();
        let stderr_buf = stderr_handle.join().unwrap_or_default();
        let exit_code = outcome?;
        self.ensure_latest()?;

        Ok(StageOutput {
            exit_code,
            stdout: stdout_buf,
            stderr: stderr_buf,
        })
    }

    fn preview_from(
        &self,
        output: &StageOutput,
        valid_url: &str,
        prefs: &ProbePrefs<'_>,
        video_in_playlist: bool,
    ) -> Result<MediaPreview, AppError> {
        if output.exit_code != 0 {
            let first_err = output
                .stderr
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or("Unable to inspect media URL.");
            return Err(AppError::process(first_err));
        }
        let json: Value = serde_json::from_str(output.stdout.trim())
            .map_err(|e| AppError::process(format!("Invalid metadata JSON from yt-dlp: {e}")))?;
        Ok(build_preview_from_json(
            self.req_id,
            valid_url,
            &json,
            prefs,
            video_in_playlist,
        ))
    }

    /// YouTube URLs try the fast stage first and repeat with QuickJS only when that stage exits
    /// non-zero or finds a video without usable formats. Other URLs always run the QuickJS stage.
    fn run(
        &self,
        ytdlp_exe: &Path,
        quickjs: Option<&Path>,
        valid_url: &str,
        prefs: &ProbePrefs<'_>,
    ) -> Result<MediaPreview, AppError> {
        let video_in_playlist = is_video_in_playlist_url(valid_url);
        let run_stage = |fast: bool| -> Result<(u32, Result<MediaPreview, AppError>), AppError> {
            let args = build_probe_args(valid_url, video_in_playlist, fast, quickjs);
            let output = self.run_ytdlp(ytdlp_exe, &args)?;
            let preview = self.preview_from(&output, valid_url, prefs, video_in_playlist);
            Ok((output.exit_code, preview))
        };

        if is_youtube_url(valid_url) {
            let (exit_code, preview) = run_stage(true)?;
            let needs_quickjs = exit_code != 0
                || matches!(&preview, Ok(p) if !p.is_playlist && !has_usable_formats(p));
            if !needs_quickjs || self.remaining() <= MIN_FALLBACK_BUDGET {
                return preview;
            }
            self.ensure_latest()?;
        }
        run_stage(false)?.1
    }
}

/// Run yt-dlp metadata extraction inside a Windows Job Object and return structured MediaPreview.
/// When a direct HTTP media file yields no duration/chapters from yt-dlp generic extractor,
/// supplements metadata with a bounded ffprobe HTTP inspection.
pub fn probe_media_url(
    raw_url: &str,
    preferred_quality: &str,
    preferred_audio_lang: &str,
    preferred_sub_langs: &str,
    tools: &ToolPaths,
    controller: &ProbeController,
) -> Result<MediaPreview, AppError> {
    probe_media_url_with_timeout(
        raw_url,
        preferred_quality,
        preferred_audio_lang,
        preferred_sub_langs,
        tools,
        controller,
        None,
    )
}

/// Variant of `probe_media_url` accepting an explicit total timeout budget covering both
/// yt-dlp metadata stages and direct-URL ffprobe inspection (used by bounded extension probes).
pub fn probe_media_url_with_timeout(
    raw_url: &str,
    preferred_quality: &str,
    preferred_audio_lang: &str,
    preferred_sub_langs: &str,
    tools: &ToolPaths,
    controller: &ProbeController,
    timeout_override: Option<Duration>,
) -> Result<MediaPreview, AppError> {
    let valid_url = validate_media_url(raw_url)?;
    let Some(ytdlp_exe) = tools.yt_dlp.as_ref().filter(|p| p.is_file()) else {
        return Err(AppError::process("yt-dlp.exe is missing from tools directory."));
    };

    let job = Arc::new(JobHandle::new()?);
    let req_id = controller.begin_probe(Arc::clone(&job));
    let timeout = timeout_override.unwrap_or_else(resolve_probe_timeout);
    let deadline = Instant::now() + timeout;
    let request = ProbeRequest {
        controller,
        job: &job,
        req_id,
        deadline,
        timeout,
    };
    let outcome = request.run(
        ytdlp_exe,
        tools.quickjs.as_deref(),
        &valid_url,
        &ProbePrefs {
            preferred_quality,
            preferred_audio_lang,
            preferred_sub_langs,
        },
    );
    controller.finish_probe(req_id);
    let mut preview = outcome?;
    request.ensure_latest()?;

    if controller.is_latest(req_id)
        && !preview.is_playlist
        && (preview.duration_secs.is_none() || preview.chapters.is_empty())
        && is_direct_media_url(&valid_url)
    {
        if let Some(ffprobe) = tools.ffprobe.as_ref().filter(|p| p.is_file()) {
            let rem = deadline.saturating_duration_since(Instant::now());
            if !rem.is_zero() {
                if let Some((dur, chs)) = ffprobe_direct_url_metadata(ffprobe, &valid_url, rem) {
                    if preview.duration_secs.is_none() {
                        preview.duration_secs = dur;
                    }
                    if preview.chapters.is_empty() && !chs.is_empty() {
                        preview.chapters = chs;
                    }
                }
            }
        }
    }

    if !controller.is_latest(req_id) {
        return Err(AppError::new("probe_cancelled", "Superseded by newer URL probe."));
    }

    Ok(preview)
}

fn ffprobe_direct_url_metadata(
    ffprobe_exe: &Path,
    url: &str,
    timeout: Duration,
) -> Option<(Option<f64>, Vec<ChapterInfo>)> {
    let job = JobHandle::new().ok()?;
    let args = vec![
        "-v".to_string(),
        "error".to_string(),
        "-show_chapters".to_string(),
        "-show_entries".to_string(),
        "format=duration".to_string(),
        "-of".to_string(),
        "json".to_string(),
        url.to_string(),
    ];
    let child = spawn_in_job(&job, ffprobe_exe, &args, &[], None).ok()?;
    let mut stderr_pipe = child.stderr.try_clone().ok()?;
    let stderr_handle = thread::spawn(move || {
        let mut buf = String::new();
        let _ = stderr_pipe.read_to_string(&mut buf);
    });
    let mut stdout_pipe = child.stdout.try_clone().ok()?;
    let stdout_handle = thread::spawn(move || {
        let mut buf = String::new();
        let _ = stdout_pipe.read_to_string(&mut buf);
        buf
    });
    let exit_opt = child.wait_timeout(timeout).ok()?;
    let exit_code = match exit_opt {
        Some(c) => c,
        None => {
            let _ = job.terminate();
            let _ = child.wait_timeout(Duration::from_secs(2));
            let _ = stdout_handle.join();
            let _ = stderr_handle.join();
            return None;
        }
    };
    let _ = job.terminate();
    let stdout_buf = stdout_handle.join().unwrap_or_default();
    let _ = stderr_handle.join();
    if exit_code != 0 {
        return None;
    }
    let val: Value = serde_json::from_str(&stdout_buf).ok()?;
    let dur = val
        .get("format")
        .and_then(|f| f.get("duration"))
        .and_then(|v| {
            v.as_f64()
                .or_else(|| v.as_str().and_then(|s| s.parse::<f64>().ok()))
        })
        .filter(|d| d.is_finite() && *d > 0.0);

    let mut chapters = Vec::new();
    if let Some(arr) = val.get("chapters").and_then(Value::as_array) {
        for (idx, c) in arr.iter().enumerate() {
            let start = c
                .get("start_time")
                .and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
                .unwrap_or(0.0);
            let end = c
                .get("end_time")
                .and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
                .unwrap_or(0.0);
            let title = c
                .get("tags")
                .and_then(|t| t.get("title"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("Chapter {}", idx + 1));
            if end > start {
                chapters.push(ChapterInfo {
                    index: (idx + 1) as u32,
                    title,
                    start_time: start,
                    end_time: end,
                });
            }
        }
    }
    Some((dur, chapters))
}

/// Expand a playlist or channel URL into structured selectable entries inside a Job Object.
pub fn expand_playlist_entries(raw_url: &str, tools: &ToolPaths) -> Result<PlaylistInfo, AppError> {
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
        "--dump-single-json".to_string(),
        "--playlist-end".to_string(),
        "200".to_string(),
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

    let json: Value = serde_json::from_str(stdout_buf.trim())
        .map_err(|e| AppError::process(format!("Invalid playlist JSON: {e}")))?;
    Ok(parse_playlist_info(&valid_url, &json))
}

pub fn parse_playlist_info(fallback_url: &str, json: &Value) -> PlaylistInfo {
    let title = json
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Playlist")
        .to_string();
    let low_url = fallback_url.to_ascii_lowercase();
    let is_channel = json
        .get("_type")
        .and_then(Value::as_str)
        .map(|t| t == "channel")
        .unwrap_or(false)
        || low_url.contains("/@")
        || low_url.contains("/channel/");

    let mut entries = Vec::new();
    if let Some(arr) = json.get("entries").and_then(Value::as_array) {
        for (i, item) in arr.iter().enumerate() {
            let item_title = item
                .get("title")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Untitled")
                .to_string();
            let raw_u = item
                .get("url")
                .or_else(|| item.get("webpage_url"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let id = item.get("id").and_then(Value::as_str).unwrap_or("");
            let item_url = if raw_u.starts_with("http://") || raw_u.starts_with("https://") {
                raw_u.to_string()
            } else if !id.is_empty() {
                format!("https://www.youtube.com/watch?v={id}")
            } else {
                continue;
            };
            let dur = item
                .get("duration")
                .and_then(Value::as_f64)
                .filter(|d| d.is_finite() && *d > 0.0);
            entries.push(PlaylistEntryItem {
                index: i + 1,
                title: item_title,
                url: item_url,
                duration_secs: dur,
            });
        }
    }
    if entries.is_empty() {
        entries.push(PlaylistEntryItem {
            index: 1,
            title: title.clone(),
            url: fallback_url.to_string(),
            duration_secs: json.get("duration").and_then(Value::as_f64),
        });
    }
    PlaylistInfo {
        title,
        is_channel,
        entries,
    }
}

/// Backward-compatible wrapper returning URLs only.
pub fn expand_playlist_urls(raw_url: &str, tools: &ToolPaths) -> Result<Vec<String>, AppError> {
    let info = expand_playlist_entries(raw_url, tools)?;
    Ok(info.entries.into_iter().map(|e| e.url).collect())
}

fn friendly_lang_label(code: &str, fallback_note: Option<&str>) -> String {
    let low = code.trim().to_ascii_lowercase();
    let base = match low.split('-').next().unwrap_or(low.as_str()) {
        "ar" | "ara" => "Arabic",
        "en" | "eng" => "English",
        "fr" | "fra" | "fre" => "French",
        "es" | "spa" => "Spanish",
        "de" | "deu" | "ger" => "German",
        "tr" | "tur" => "Turkish",
        "ja" | "jpn" => "Japanese",
        "ko" | "kor" => "Korean",
        "zh" | "zho" | "chi" => "Chinese",
        "und" | "" => "Default",
        other => other,
    };
    match fallback_note {
        Some(n) if !n.trim().is_empty() => format!("{base} ({n})"),
        _ => base.to_string(),
    }
}

fn estimate_format_size(
    f: &Value,
    is_video: bool,
    duration_secs: Option<f64>,
    is_live: bool,
) -> Option<u64> {
    if let Some(exact) = f.get("filesize").and_then(Value::as_u64).filter(|&s| s > 0) {
        return Some(exact);
    }
    if let Some(approx) = f
        .get("filesize_approx")
        .and_then(Value::as_u64)
        .filter(|&s| s > 0)
    {
        return Some(approx);
    }
    if is_live {
        return None;
    }
    let dur = duration_secs.filter(|&d| d.is_finite() && d > 0.0)?;
    let primary_key = if is_video { "vbr" } else { "abr" };
    let kbps = f
        .get(primary_key)
        .and_then(Value::as_f64)
        .filter(|&b| b.is_finite() && b > 0.0)
        .or_else(|| {
            f.get("tbr")
                .and_then(Value::as_f64)
                .filter(|&b| b.is_finite() && b > 0.0)
        })?;
    let estimated = (kbps * 1000.0 / 8.0 * dur) as u64;
    if estimated > 0 { Some(estimated) } else { None }
}

pub fn build_preview_from_json(
    request_id: u64,
    url: &str,
    json: &Value,
    prefs: &ProbePrefs<'_>,
    video_in_playlist: bool,
) -> MediaPreview {
    let entries = json.get("entries").and_then(Value::as_array);
    let is_playlist = json
        .get("_type")
        .and_then(Value::as_str)
        .map(|t| t == "playlist")
        .unwrap_or(false)
        || entries.is_some();

    let is_live = json
        .get("is_live")
        .and_then(Value::as_bool)
        .unwrap_or(false);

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

    let mut heights: BTreeMap<u32, (MediaQualityOption, bool)> = BTreeMap::new();
    let mut audio_tracks: Vec<AudioTrackOption> = Vec::new();
    let mut seen_audio_keys: HashSet<String> = HashSet::new();
    let mut audio_size: Option<u64> = None;

    if let Some(formats) = json.get("formats").and_then(Value::as_array) {
        for f in formats {
            let vcodec = f.get("vcodec").and_then(Value::as_str).unwrap_or("none");
            let acodec_raw = f.get("acodec").and_then(Value::as_str);
            let acodec = acodec_raw.unwrap_or("none");
            let has_audio = acodec != "none";
            let is_video = vcodec != "none";
            let size = estimate_format_size(f, is_video, duration_secs, is_live);
            let ext = f
                .get("ext")
                .and_then(Value::as_str)
                .unwrap_or("mp4")
                .to_string();

            if is_video {
                if let Some(h) = f.get("height").and_then(Value::as_u64).filter(|&x| x >= 144) {
                    let h32 = h as u32;
                    heights
                        .entry(h32)
                        .and_modify(|(existing, existing_has_audio)| {
                            if size.unwrap_or(0) > existing.filesize_approx.unwrap_or(0) {
                                existing.filesize_approx = size;
                                *existing_has_audio = has_audio;
                            }
                        })
                        .or_insert((
                            MediaQualityOption {
                                id: h32.to_string(),
                                label: format!("{h32}p"),
                                height: Some(h32),
                                ext,
                                filesize_approx: size,
                                is_audio_only: false,
                            },
                            has_audio,
                        ));
                }
            } else {
                // Recognize audio tracks even when HLS omits explicit acodec (e.g. aud-Arabic)
                let is_audio_candidate = acodec != "none" || acodec_raw.is_none();
                if is_audio_candidate {
                    if size.unwrap_or(0) > audio_size.unwrap_or(0) {
                        audio_size = size;
                    }
                    let fid = f
                        .get("format_id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    if !fid.is_empty() {
                        let lang = f
                            .get("language")
                            .and_then(Value::as_str)
                            .map(|s| s.trim().to_ascii_lowercase())
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| "und".to_string());
                        let note = f.get("format_note").and_then(Value::as_str);
                        let abr = f.get("abr").and_then(Value::as_f64).filter(|v| *v > 0.0);
                        let key = format!("{lang}:{fid}");
                        if seen_audio_keys.insert(key) {
                            let label = if let Some(b) = abr {
                                format!("{} ({:.0} kbps)", friendly_lang_label(&lang, note), b)
                            } else {
                                friendly_lang_label(&lang, note)
                            };
                            let is_default = f
                                .get("language_preference")
                                .and_then(Value::as_i64)
                                .map(|p| p > 0)
                                .unwrap_or(false)
                                || fid.to_ascii_lowercase().contains("default");
                            audio_tracks.push(AudioTrackOption {
                                format_id: fid,
                                language: lang,
                                label,
                                abr,
                                acodec: acodec_raw.map(str::to_string),
                                is_default,
                            });
                        }
                    }
                }
            }
        }
    }

    if heights.is_empty() && !is_playlist {
        if let Some(h) = json.get("height").and_then(Value::as_u64).filter(|&x| x >= 144) {
            let h32 = h as u32;
            let ext = json
                .get("ext")
                .and_then(Value::as_str)
                .unwrap_or("mp4")
                .to_string();
            let size = estimate_format_size(json, true, duration_secs, is_live);
            let has_audio = json.get("acodec").and_then(Value::as_str).unwrap_or("none") != "none";
            heights.insert(
                h32,
                (
                    MediaQualityOption {
                        id: h32.to_string(),
                        label: format!("{h32}p"),
                        height: Some(h32),
                        ext,
                        filesize_approx: size,
                        is_audio_only: false,
                    },
                    has_audio,
                ),
            );
        }
    }

    let is_audio_entry = |v: &Value| {
        let v_none = v.get("vcodec").and_then(Value::as_str) == Some("none");
        let a_ok = v
            .get("acodec")
            .and_then(Value::as_str)
            .map(|a| a != "none" && !a.trim().is_empty())
            .unwrap_or(false);
        let audio_ext = matches!(
            v.get("ext").and_then(Value::as_str).unwrap_or("").to_ascii_lowercase().as_str(),
            "mp3" | "m4a" | "ogg" | "opus" | "wav" | "flac" | "aac" | "weba"
        );
        v_none && (a_ok || audio_ext)
    };
    let is_audio_only = !is_playlist
        && heights.is_empty()
        && match json.get("formats").and_then(Value::as_array) {
            Some(formats) if !formats.is_empty() => {
                let any_audio = formats.iter().any(is_audio_entry);
                let all_no_video = formats
                    .iter()
                    .all(|f| f.get("vcodec").and_then(Value::as_str) == Some("none"));
                any_audio && all_no_video
            }
            _ => is_audio_entry(json),
        };

    let mut available_qualities: Vec<MediaQualityOption> = heights
        .into_values()
        .rev()
        .map(|(mut opt, has_audio)| {
            if !has_audio {
                opt.filesize_approx = opt
                    .filesize_approx
                    .map(|vs| vs.saturating_add(audio_size.unwrap_or(0)));
            }
            opt
        })
        .collect();
    let mp3_size = audio_size.or_else(|| {
        if is_live {
            None
        } else {
            duration_secs
                .filter(|&d| d.is_finite() && d > 0.0)
                .map(|d| (192_000.0 / 8.0 * d) as u64)
                .filter(|&s| s > 0)
        }
    });
    available_qualities.push(MediaQualityOption {
        id: "mp3".to_string(),
        label: "MP3".to_string(),
        height: None,
        ext: "mp3".to_string(),
        filesize_approx: mp3_size,
        is_audio_only: true,
    });

    // Subtitles (manual + auto-generated captions)
    let mut subtitle_tracks: Vec<SubtitleTrackOption> = Vec::new();
    let mut seen_subs: HashSet<(String, bool)> = HashSet::new();
    if let Some(subs_obj) = json.get("subtitles").and_then(Value::as_object) {
        for (lang, _val) in subs_obj {
            let low = lang.trim().to_ascii_lowercase();
            if low == "live_chat" || low.is_empty() {
                continue;
            }
            if seen_subs.insert((low.clone(), false)) {
                subtitle_tracks.push(SubtitleTrackOption {
                    label: friendly_lang_label(&low, None),
                    language: low,
                    is_auto: false,
                });
            }
        }
    }
    if let Some(auto_obj) = json.get("automatic_captions").and_then(Value::as_object) {
        for (lang, _val) in auto_obj {
            let low = lang.trim().to_ascii_lowercase();
            if low.is_empty() || seen_subs.contains(&(low.clone(), false)) {
                continue;
            }
            if seen_subs.insert((low.clone(), true)) {
                subtitle_tracks.push(SubtitleTrackOption {
                    label: friendly_lang_label(&low, Some("auto")),
                    language: low,
                    is_auto: true,
                });
            }
        }
    }
    subtitle_tracks.sort_by(|a, b| a.is_auto.cmp(&b.is_auto).then_with(|| a.language.cmp(&b.language)));

    // Chapters (1-based index preserved for collision-free numbering)
    let mut chapters: Vec<ChapterInfo> = Vec::new();
    if let Some(ch_arr) = json.get("chapters").and_then(Value::as_array) {
        for (i, c) in ch_arr.iter().enumerate() {
            let start = c.get("start_time").and_then(Value::as_f64).unwrap_or(0.0);
            let end = c.get("end_time").and_then(Value::as_f64).unwrap_or(0.0);
            let ch_title = c
                .get("title")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("Chapter {}", i + 1));
            if end > start {
                chapters.push(ChapterInfo {
                    index: (i + 1) as u32,
                    title: ch_title,
                    start_time: start,
                    end_time: end,
                });
            }
        }
    }

    // Quality fallback evaluation
    let pref = prefs.preferred_quality.trim().to_ascii_lowercase();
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

    // Preferred audio language fallback evaluation
    let want_aud = prefs.preferred_audio_lang.trim().to_ascii_lowercase();
    let (preferred_audio_available, preferred_audio_fallback_notice) = if want_aud.is_empty() {
        (true, None)
    } else if audio_tracks.is_empty() {
        (
            false,
            Some(format!(
                "Audio track '{want_aud}' is unavailable; using default audio stream."
            )),
        )
    } else if audio_tracks
        .iter()
        .any(|t| t.language == want_aud || t.language.starts_with(&format!("{want_aud}-")))
    {
        (true, None)
    } else {
        (
            false,
            Some(format!(
                "Audio track '{want_aud}' is unavailable; falling back to default audio."
            )),
        )
    };

    // Preferred subtitle language missing report
    let mut preferred_subs_missing = Vec::new();
    for raw_sub in prefs.preferred_sub_langs.split(',') {
        let code = raw_sub.trim().to_ascii_lowercase();
        if code.is_empty() {
            continue;
        }
        let found = subtitle_tracks
            .iter()
            .any(|t| t.language == code || t.language.starts_with(&format!("{code}-")));
        if !found {
            preferred_subs_missing.push(code);
        }
    }

    MediaPreview {
        request_id,
        url: url.to_string(),
        title,
        uploader,
        duration_secs,
        thumbnail_url,
        is_live,
        is_playlist,
        is_video_in_playlist: video_in_playlist || (!is_playlist && playlist_title.is_some()),
        playlist_count,
        playlist_title,
        is_audio_only,
        available_qualities,
        audio_tracks,
        subtitle_tracks,
        chapters,
        preferred_quality_available,
        effective_quality,
        fallback_notice,
        preferred_audio_available,
        preferred_audio_fallback_notice,
        preferred_subs_missing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn audio_only_needs_an_explicit_no_video_answer() {
        let prefs = ProbePrefs {
            preferred_quality: "720",
            preferred_audio_lang: "",
            preferred_sub_langs: "",
        };
        let audio_only = |json: Value| {
            build_preview_from_json(1, "http://127.0.0.1/a", &json, &prefs, false).is_audio_only
        };
        assert!(audio_only(json!({ "formats": [{ "format_id": "a", "vcodec": "none", "acodec": "mp3" }] })));
        assert!(audio_only(json!({ "vcodec": "none", "ext": "mp3" })));
        // A direct .mp4 link: yt-dlp does not know the codecs, so it must stay downloadable as video.
        assert!(!audio_only(json!({ "formats": [{ "format_id": "0", "vcodec": null, "ext": "mp4" }] })));
        assert!(!audio_only(json!({ "formats": [{ "format_id": "v", "vcodec": "avc1", "height": 360 }] })));
        assert!(!audio_only(json!({ "_type": "playlist", "entries": [] })));
    }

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
                { "format_id": "v720", "vcodec": "avc1", "acodec": "none", "height": 720, "ext": "mp4", "filesize": 5000000 },
                { "format_id": "v360", "vcodec": "avc1", "acodec": "none", "height": 360, "ext": "mp4", "filesize": 2000000 },
                { "format_id": "aud-English", "vcodec": "none", "language": "en", "ext": "m4a", "filesize": 900000 }
            ],
            "subtitles": {
                "en": [{ "ext": "vtt" }]
            },
            "chapters": [
                { "title": "Intro", "start_time": 0.0, "end_time": 10.0 },
                { "title": "Highlight", "start_time": 10.0, "end_time": 30.0 }
            ]
        });
        let p = build_preview_from_json(
            1,
            "http://127.0.0.1/v.mp4",
            &sample,
            &ProbePrefs {
                preferred_quality: "1080",
                preferred_audio_lang: "fr",
                preferred_sub_langs: "ar,en",
            },
            true,
        );
        assert!(p.is_video_in_playlist);
        assert!(!p.preferred_quality_available);
        assert_eq!(p.effective_quality, "720");
        assert!(p.fallback_notice.is_some());
        assert_eq!(p.available_qualities.len(), 3);
        assert_eq!(p.audio_tracks.len(), 1);
        assert!(!p.preferred_audio_available);
        assert_eq!(p.subtitle_tracks.len(), 1);
        assert_eq!(p.preferred_subs_missing, vec!["ar".to_string()]);
        assert_eq!(p.chapters.len(), 2);
        assert_eq!(p.chapters[1].index, 2);
    }

    #[test]
    fn parses_playlist_entries_safely() {
        let j = json!({
            "title": "Demo Playlist",
            "entries": [
                { "id": "a1", "title": "One", "duration": 10.0 },
                { "url": "http://127.0.0.1/two.mp4", "title": "Two" }
            ]
        });
        let info = parse_playlist_info("http://127.0.0.1/list", &j);
        assert_eq!(info.entries.len(), 2);
        assert_eq!(info.entries[0].index, 1);
        assert_eq!(info.entries[1].url, "http://127.0.0.1/two.mp4");
    }

    #[test]
    fn rf24_combines_split_stream_sizes_and_keeps_muxed_size() {
        let sample = json!({
            "title": "Split Streams",
            "duration": 100.0,
            "formats": [
                { "format_id": "v1080", "vcodec": "vp9", "acodec": "none", "height": 1080, "ext": "webm", "filesize": 50_000_000 },
                { "format_id": "v720_mux", "vcodec": "avc1", "acodec": "mp4a", "height": 720, "ext": "mp4", "filesize": 30_000_000 },
                { "format_id": "a_m4a", "vcodec": "none", "acodec": "mp4a", "ext": "m4a", "filesize": 4_000_000 }
            ]
        });
        let p = build_preview_from_json(1, "http://127.0.0.1/v", &sample, &ProbePrefs::default(), false);
        let q1080 = p.available_qualities.iter().find(|q| q.id == "1080").unwrap();
        let q720 = p.available_qualities.iter().find(|q| q.id == "720").unwrap();
        let qmp3 = p.available_qualities.iter().find(|q| q.id == "mp3").unwrap();
        assert_eq!(q1080.filesize_approx, Some(54_000_000));
        assert_eq!(q720.filesize_approx, Some(30_000_000));
        assert_eq!(qmp3.filesize_approx, Some(4_000_000));
    }

    #[test]
    fn rf24_estimates_size_from_bitrate_and_mp3_duration() {
        let sample = json!({
            "title": "Bitrate Only",
            "duration": 60.0,
            "formats": [
                { "format_id": "v1080", "vcodec": "avc1", "acodec": "none", "height": 1080, "ext": "mp4", "vbr": 2000.0 },
                { "format_id": "v480", "vcodec": "avc1", "acodec": "mp4a", "height": 480, "ext": "mp4", "tbr": 1000.0 },
                { "format_id": "a1", "vcodec": "none", "acodec": "opus", "ext": "webm", "abr": 128.0 }
            ]
        });
        let p = build_preview_from_json(1, "http://127.0.0.1/b", &sample, &ProbePrefs::default(), false);
        let q1080 = p.available_qualities.iter().find(|q| q.id == "1080").unwrap();
        let q480 = p.available_qualities.iter().find(|q| q.id == "480").unwrap();
        let qmp3 = p.available_qualities.iter().find(|q| q.id == "mp3").unwrap();
        assert_eq!(q1080.filesize_approx, Some(15_960_000));
        assert_eq!(q480.filesize_approx, Some(7_500_000));
        assert_eq!(qmp3.filesize_approx, Some(960_000));

        // No audio format at all -> MP3 falls back to 192 kbps * duration
        let no_audio = json!({
            "title": "No Audio Entry",
            "duration": 100.0,
            "formats": [
                { "format_id": "v720", "vcodec": "avc1", "acodec": "none", "height": 720, "ext": "mp4", "filesize": 10_000_000 }
            ]
        });
        let p2 = build_preview_from_json(2, "http://127.0.0.1/n", &no_audio, &ProbePrefs::default(), false);
        let mp3_2 = p2.available_qualities.iter().find(|q| q.id == "mp3").unwrap();
        assert_eq!(mp3_2.filesize_approx, Some(2_400_000));

        // Live stream with no sizes or duration -> None (never fabricate)
        let live = json!({
            "title": "Live Stream",
            "is_live": true,
            "duration": 120.0,
            "formats": [
                { "format_id": "v720", "vcodec": "avc1", "acodec": "none", "height": 720, "ext": "mp4", "tbr": 2500.0 }
            ]
        });
        let p3 = build_preview_from_json(3, "http://127.0.0.1/live", &live, &ProbePrefs::default(), false);
        assert_eq!(p3.available_qualities.iter().find(|q| q.id == "720").unwrap().filesize_approx, None);
        assert_eq!(p3.available_qualities.iter().find(|q| q.id == "mp3").unwrap().filesize_approx, None);
    }

    #[test]
    fn rf29_synthetic_mp3_alone_does_not_mark_non_media_as_audio_only() {
        // Non-media or empty formats payload must NOT set is_audio_only=true just because MP3 is synthesized.
        let empty = json!({
            "title": "Text Post",
            "formats": []
        });
        let p_empty = build_preview_from_json(1, "https://x.com/user/status/123", &empty, &ProbePrefs::default(), false);
        assert!(!p_empty.is_audio_only);
        assert!(p_empty.audio_tracks.is_empty());

        let image_only = json!({
            "title": "Photo Only",
            "formats": [
                { "format_id": "img", "vcodec": "none", "acodec": "none", "ext": "jpg" }
            ]
        });
        let p_img = build_preview_from_json(2, "https://instagram.com/p/abc", &image_only, &ProbePrefs::default(), false);
        assert!(!p_img.is_audio_only);

        // Genuine audio-only SoundCloud track DOES set is_audio_only=true.
        let sc = json!({
            "title": "Audio Track",
            "duration": 180.0,
            "formats": [
                { "format_id": "hls_mp3", "vcodec": "none", "acodec": "mp3", "ext": "mp3", "abr": 128.0 }
            ]
        });
        let p_sc = build_preview_from_json(3, "https://soundcloud.com/artist/track", &sc, &ProbePrefs::default(), false);
        assert!(p_sc.is_audio_only);
        assert!(!p_sc.audio_tracks.is_empty());
    }
}
