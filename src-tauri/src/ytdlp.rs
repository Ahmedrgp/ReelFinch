use crate::error::{sanitize_sensitive_text, AppError};
use crate::job::{spawn_in_job, JobHandle};
use crate::models::{DownloadFormat, DownloadOptions, SponsorBlockMode, SubsMode};
use crate::tools::ToolPaths;
use serde_json::Value;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

pub const PREFIX_DL: &str = "RF_DL:";
pub const PREFIX_PP: &str = "RF_PP:";
pub const PREFIX_FINAL: &str = "RF_FINAL:";

#[derive(Debug, Clone, PartialEq)]
pub enum StructuredSignal {
    DownloadProgress {
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
        percent: f64,
        speed_bps: Option<f64>,
        eta_secs: Option<f64>,
        filename: Option<String>,
    },
    PostProcess {
        status: String,
    },
    FinalFilepath(String),
}

/// Subtitles download before the video and would push the task to 99% too early.
fn is_subtitle_file(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "vtt" | "srt" | "ass" | "ssa" | "ttml" | "lrc" | "json3" | "srv1" | "srv2" | "srv3"
            )
        })
}

/// Title to show while downloading. Separate video and audio streams are staged as
/// `Name.f137.mp4` and `Name.f140.m4a`; both should read as `Name`.
pub fn title_from_progress_filename(path: &str) -> Option<String> {
    let name = Path::new(path).file_name()?.to_string_lossy().to_string();
    if let Some((stem, format_id)) = name
        .rsplit_once('.')
        .and_then(|(without_ext, _)| without_ext.rsplit_once(".f"))
    {
        let is_format_id = format_id.chars().any(|c| c.is_ascii_digit())
            && format_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if is_format_id && !stem.is_empty() {
            return Some(stem.to_string());
        }
    }
    Some(name)
}

pub fn parse_structured_line(line: &str) -> Option<StructuredSignal> {
    let trimmed = line.trim();
    if let Some(json_str) = trimmed.strip_prefix(PREFIX_DL) {
        let val: Value = serde_json::from_str(json_str.trim()).ok()?;
        let status = val.get("status").and_then(Value::as_str).unwrap_or("");
        let filename = val
            .get("filename")
            .and_then(Value::as_str)
            .map(str::to_string);
        if filename.as_deref().is_some_and(is_subtitle_file) {
            return None;
        }
        if status == "downloading" || status == "finished" {
            let downloaded = val
                .get("downloaded_bytes")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let total = val
                .get("total_bytes")
                .and_then(Value::as_u64)
                .or_else(|| {
                    // Fragmented downloads (HLS/DASH) report the estimate as a float.
                    val.get("total_bytes_estimate")
                        .and_then(Value::as_f64)
                        .filter(|v| v.is_finite() && *v > 0.0)
                        .map(|v| v as u64)
                });
            let percent = match (total, status) {
                (_, "finished") => 99.0,
                (Some(t), _) if t > 0 => ((downloaded as f64 / t as f64) * 100.0).clamp(0.0, 99.0),
                _ => 0.0,
            };
            let speed_bps = val
                .get("speed")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite() && *v >= 0.0);
            let eta_secs = val
                .get("eta")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite() && *v >= 0.0);
            return Some(StructuredSignal::DownloadProgress {
                downloaded_bytes: downloaded,
                total_bytes: total,
                percent,
                speed_bps,
                eta_secs,
                filename,
            });
        }
        return None;
    }

    if let Some(json_str) = trimmed.strip_prefix(PREFIX_PP) {
        let val: Value = serde_json::from_str(json_str.trim()).ok()?;
        let status = val
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("processing")
            .to_string();
        return Some(StructuredSignal::PostProcess { status });
    }

    if let Some(json_str) = trimmed.strip_prefix(PREFIX_FINAL) {
        let path: String = serde_json::from_str(json_str.trim()).ok()?;
        if !path.trim().is_empty() {
            return Some(StructuredSignal::FinalFilepath(path));
        }
    }

    None
}

pub struct YtdlpRunOptions<'a> {
    pub url: &'a str,
    pub format: DownloadFormat,
    pub quality_override: Option<&'a str>,
    pub stage_dir: &'a Path,
    pub tools: &'a ToolPaths,
    pub rate_limit_bps: Option<u64>,
    pub archive_path: Option<&'a Path>,
    pub proxy_url: Option<&'a str>,
    pub socket_timeout: u32,
    pub retries: u32,
    pub download_options: &'a DownloadOptions,
    pub filename_template: Option<&'a str>,
}

/// Convert a user filename template into a safe yt-dlp output template strictly inside `stage_dir`.
/// Strips path separators, traversal markers, colons, quotes, and Windows-reserved characters.
fn render_safe_filename_template(raw: &str) -> String {
    let mut cleaned = raw.trim().replace("..", "");
    cleaned.retain(|ch| {
        !ch.is_control()
            && !matches!(ch, '/' | '\\' | ':' | '"' | '<' | '>' | '|' | '?' | '*')
    });
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        return "%(title).120B.%(ext)s".to_string();
    }
    let mapped = trimmed
        .replace("{title}", "%(title).120B")
        .replace("{uploader}", "%(uploader).60B")
        .replace("{channel}", "%(channel).60B")
        .replace("{id}", "%(id)s")
        .replace("{date}", "%(upload_date)s")
        .replace("{upload_date}", "%(upload_date)s")
        .replace("{resolution}", "%(resolution)s")
        .replace("{playlist_index}", "%(playlist_index)02d")
        .replace("{ext}", "%(ext)s");
    let final_stem = mapped.trim().trim_matches('.');
    if final_stem.is_empty() {
        return "%(title).120B.%(ext)s".to_string();
    }
    if final_stem.contains("%(ext)s") {
        final_stem.to_string()
    } else {
        format!("{final_stem}.%(ext)s")
    }
}

/// Build yt-dlp CLI arguments outputting clean filenames into an isolated per-attempt staging directory.
pub fn build_ytdlp_args(opts: &YtdlpRunOptions<'_>) -> Vec<String> {
    let dl_opts = opts.download_options;
    let output_template = if let Some(prefix) = dl_opts
        .output_prefix
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let safe = crate::verify::sanitize_filename_segment(prefix, "item", 120);
        opts.stage_dir
            .join(format!("{safe}.%(ext)s"))
            .to_string_lossy()
            .to_string()
    } else {
        let effective_tpl = dl_opts
            .filename_template
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                opts.filename_template
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or("{title}");
        let rendered = render_safe_filename_template(effective_tpl);
        opts.stage_dir.join(rendered).to_string_lossy().to_string()
    };

    let mut args = vec![
        "--ignore-config".to_string(),
        "--encoding".to_string(),
        "utf-8".to_string(),
        "--newline".to_string(),
        "--no-colors".to_string(),
        "--no-playlist".to_string(),
        "--no-simulate".to_string(),
        // --print implies --quiet, which hides progress lines and the "already in archive" message.
        "--no-quiet".to_string(),
        "--progress-delta".to_string(),
        "0.25".to_string(),
        "--continue".to_string(),
        "--windows-filenames".to_string(),
        "--socket-timeout".to_string(),
        opts.socket_timeout.clamp(5, 300).to_string(),
        "--retries".to_string(),
        opts.retries.clamp(0, 20).to_string(),
        "--progress-template".to_string(),
        format!("download:{PREFIX_DL}%(progress)j"),
        "--progress-template".to_string(),
        format!("postprocess:{PREFIX_PP}%(progress)j"),
        "--print".to_string(),
        format!("after_move:{PREFIX_FINAL}%(filepath)j"),
    ];

    if let Some(bps) = opts.rate_limit_bps {
        if bps >= 1024 {
            args.push("--limit-rate".to_string());
            args.push(bps.to_string());
        }
    }
    if let Some(arc) = opts.archive_path {
        args.push("--download-archive".to_string());
        args.push(arc.to_string_lossy().to_string());
    }
    if let Some(proxy) = opts.proxy_url {
        let p = proxy.trim();
        if !p.is_empty() {
            args.push("--proxy".to_string());
            args.push(p.to_string());
        }
    }
    if let Some(ff_dir) = &opts.tools.tools_dir {
        args.push("--ffmpeg-location".to_string());
        args.push(ff_dir.to_string_lossy().to_string());
    }
    if let Some(qjs) = &opts.tools.quickjs {
        args.push("--js-runtimes".to_string());
        args.push(format!("quickjs:{}", qjs.to_string_lossy()));
    }

    // Visual trim / non-contiguous chapter section
    if let (Some(start), Some(end)) = (dl_opts.trim_start_secs, dl_opts.trim_end_secs) {
        if start.is_finite() && end.is_finite() && end > start && start >= 0.0 {
            args.push("--download-sections".to_string());
            args.push(format!("*{start:.3}-{end:.3}"));
            args.push("--force-keyframes-at-cuts".to_string());
        }
    }

    match opts.format {
        DownloadFormat::Mp4 => {
            args.push("-f".to_string());
            let h_opt = opts
                .quality_override
                .map(str::trim)
                .filter(|q| !q.is_empty() && q.chars().all(|c| c.is_ascii_digit()));
            let aud_fid = dl_opts
                .audio_format_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let aud_lang = dl_opts
                .audio_lang
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());

            let fmt_expr = match (h_opt, aud_fid, aud_lang) {
                (Some(h), Some(fid), _) => {
                    format!("bv*[height<={h}]+{fid}/bv*+{fid}/{fid}/bv*[height<={h}]+ba/b[height<={h}]/b")
                }
                (None, Some(fid), _) => format!("bv*+{fid}/{fid}/bv*+ba/b"),
                (Some(h), None, Some(lang)) => {
                    format!("bv*[height<={h}]+ba[language={lang}]/bv*[height<={h}]+ba/b[height<={h}]/b")
                }
                (None, None, Some(lang)) => format!("bv*+ba[language={lang}]/bv*+ba/b"),
                (Some(h), None, None) => format!("bv*[height<={h}]+ba/b[height<={h}]/b"),
                (None, None, None) => "bv*+ba/b".to_string(),
            };
            args.push(fmt_expr);
            args.push("--merge-output-format".to_string());
            args.push("mp4".to_string());

            // Subtitles (embed or SRT sidecar)
            if dl_opts.subs_mode != SubsMode::Off && !dl_opts.subs_langs.is_empty() {
                let langs = dl_opts
                    .subs_langs
                    .iter()
                    .map(|l| l.trim().to_ascii_lowercase())
                    .filter(|l| !l.is_empty())
                    .collect::<Vec<_>>()
                    .join(",");
                if !langs.is_empty() {
                    args.push("--write-subs".to_string());
                    if dl_opts.subs_auto {
                        args.push("--write-auto-subs".to_string());
                    }
                    args.push("--sub-langs".to_string());
                    args.push(langs);
                    args.push("--sub-format".to_string());
                    args.push("srt/best".to_string());
                    args.push("--convert-subs".to_string());
                    args.push("srt".to_string());
                    if dl_opts.subs_mode == SubsMode::Embed {
                        args.push("--embed-subs".to_string());
                    }
                }
            }
        }
        DownloadFormat::Mp3 => {
            args.push("-x".to_string());
            if let Some(fid) = dl_opts
                .audio_format_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                args.push("-f".to_string());
                args.push(format!("{fid}/ba/b"));
            } else if let Some(lang) = dl_opts
                .audio_lang
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                args.push("-f".to_string());
                args.push(format!("ba[language={lang}]/ba/b"));
            }
            args.push("--audio-format".to_string());
            args.push("mp3".to_string());
            args.push("--audio-quality".to_string());
            args.push("0".to_string());
        }
    }

    // SponsorBlock mark/remove
    let sb_cats = crate::media_ops::filter_sponsorblock_categories(&dl_opts.sponsorblock_categories);
    if !sb_cats.is_empty() {
        let joined = sb_cats.join(",");
        match dl_opts.sponsorblock_mode {
            SponsorBlockMode::Mark => {
                args.push("--sponsorblock-mark".to_string());
                args.push(joined);
            }
            SponsorBlockMode::Remove => {
                args.push("--sponsorblock-remove".to_string());
                args.push(joined);
            }
            SponsorBlockMode::Off => {}
        }
    }

    if dl_opts.embed_metadata {
        args.push("--embed-metadata".to_string());
    }
    if dl_opts.embed_chapters {
        args.push("--embed-chapters".to_string());
    }
    if dl_opts.embed_thumbnail {
        args.push("--embed-thumbnail".to_string());
    }

    args.push("-o".to_string());
    args.push(output_template);
    args.push("--".to_string());
    args.push(opts.url.to_string());
    args
}

/// How one worker attempt ended once its processes were gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttemptEnd {
    Completed,
    Paused,
    Cancelled,
}

#[derive(Default)]
struct ControlState {
    job: Option<Arc<JobHandle>>,
    /// Windows accepted a request to end this attempt's processes.
    stop_accepted: bool,
    /// The worker has decided how the attempt ended, so a later pause cannot change it.
    concluded: bool,
    /// The worker has returned. Nothing can run for this attempt any more.
    finished: bool,
}

/// Shared between one worker attempt and the commands that act on it.
pub struct TaskControl {
    pub cancel_requested: AtomicBool,
    pub pause_requested: AtomicBool,
    state: Mutex<ControlState>,
    changed: Condvar,
}

impl Default for TaskControl {
    fn default() -> Self {
        Self::new()
    }
}

impl TaskControl {
    pub fn new() -> Self {
        Self {
            cancel_requested: AtomicBool::new(false),
            pause_requested: AtomicBool::new(false),
            state: Mutex::new(ControlState::default()),
            changed: Condvar::new(),
        }
    }

    /// The state holds plain flags, so it stays usable even if a worker panicked while holding it.
    fn state(&self) -> MutexGuard<'_, ControlState> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn attach_job(&self, job: Arc<JobHandle>) {
        self.state().job = Some(job);
    }

    pub fn clear_job(&self) {
        self.state().job = None;
    }

    pub fn terminate_job(&self) -> Result<(), AppError> {
        let Some(job) = self.state().job.clone() else {
            return Ok(());
        };
        job.terminate()?;
        self.state().stop_accepted = true;
        Ok(())
    }

    /// Swap the job handle for one Windows refuses to terminate through, or back.
    #[cfg(all(test, windows))]
    pub fn refuse_termination(&self, refuse: bool) {
        static FULL: Mutex<Vec<(usize, Arc<JobHandle>)>> = Mutex::new(Vec::new());
        let me = self as *const Self as usize;
        let mut full = FULL.lock().unwrap();
        let mut st = self.state();
        if refuse {
            let job = st.job.take().unwrap();
            st.job = Some(Arc::new(job.without_terminate_right()));
            full.push((me, job));
        } else if let Some(i) = full.iter().position(|(k, _)| *k == me) {
            st.job = Some(full.swap_remove(i).1);
        }
    }

    /// Process ids still inside this attempt's job. An error is not proof that it is empty.
    pub fn active_pids(&self) -> Result<Vec<u32>, AppError> {
        let job = self.state().job.clone();
        job.map_or_else(|| Ok(Vec::new()), |j| j.try_active_pids())
    }

    /// Ask the worker to pause. Has no effect once the attempt's outcome is already decided.
    pub fn request_pause(&self) {
        let st = self.state();
        if !st.concluded && !st.finished {
            self.pause_requested.store(true, Ordering::Release);
        }
    }

    /// Drop a pause that Windows refused, so the running download carries on normally.
    /// A pause that was accepted, or that precedes the process, stays and completes when it can.
    pub fn withdraw_pause(&self) {
        let st = self.state();
        if st.job.is_some() && !st.stop_accepted && !st.concluded {
            self.pause_requested.store(false, Ordering::Release);
        }
    }

    /// End an attempt before it starts a process, when a stop was already requested.
    pub fn conclude_if_stopped(&self) -> Option<AttemptEnd> {
        let mut st = self.state();
        let end = self.requested_end(None)?;
        st.concluded = true;
        Some(end)
    }

    /// Decide how the attempt ended. A download that finished on its own (exit code 0) before the
    /// pause took effect is kept rather than reported as paused.
    pub fn conclude(&self, exit_code: Option<u32>) -> AttemptEnd {
        let mut st = self.state();
        st.concluded = true;
        self.requested_end(exit_code).unwrap_or_else(|| {
            self.pause_requested.store(false, Ordering::Release);
            AttemptEnd::Completed
        })
    }

    fn requested_end(&self, exit_code: Option<u32>) -> Option<AttemptEnd> {
        if self.cancel_requested.load(Ordering::Acquire) {
            Some(AttemptEnd::Cancelled)
        } else if self.pause_requested.load(Ordering::Acquire) && exit_code != Some(0) {
            Some(AttemptEnd::Paused)
        } else {
            None
        }
    }

    /// Mark the worker as gone and wake everyone waiting for it.
    pub fn finish(&self) {
        let mut st = self.state();
        st.finished = true;
        st.job = None;
        self.changed.notify_all();
    }

    pub fn is_finished(&self) -> bool {
        self.state().finished
    }

    /// Wait until the worker is gone or `timeout` passes. Returns whether it is gone.
    pub fn wait_finished(&self, timeout: Duration) -> bool {
        self.changed
            .wait_timeout_while(self.state(), timeout, |st| !st.finished)
            .map(|(st, _)| st.finished)
            .unwrap_or_else(|p| p.into_inner().0.finished)
    }

    /// End whatever the attempt left behind. While a pause is pending, hold on until the job is
    /// confirmed empty: resuming reuses the same partial files, so nothing may still write to them.
    pub fn reap_job(&self) {
        loop {
            let _ = self.terminate_job();
            let pausing = self.pause_requested.load(Ordering::Acquire)
                && !self.cancel_requested.load(Ordering::Acquire);
            if !pausing || matches!(self.active_pids(), Ok(p) if p.is_empty()) {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        self.clear_job();
    }
}

pub struct RunOutcome {
    pub exit_code: u32,
    pub root_pid: u32,
    pub captured_filepath: Option<String>,
    pub archive_skipped: bool,
    pub stderr_tail: String,
    pub residual_pids: Vec<u32>,
}

pub fn run_ytdlp_attempt<F>(
    ytdlp_exe: &Path,
    args: &[String],
    control: &Arc<TaskControl>,
    mut on_signal: F,
) -> Result<RunOutcome, AppError>
where
    F: FnMut(StructuredSignal) + Send,
{
    if control.cancel_requested.load(Ordering::Acquire)
        || control.pause_requested.load(Ordering::Acquire)
    {
        return Ok(RunOutcome {
            exit_code: 1,
            root_pid: 0,
            captured_filepath: None,
            archive_skipped: false,
            stderr_tail: String::new(),
            residual_pids: Vec::new(),
        });
    }

    let job = Arc::new(JobHandle::new()?);
    let env_overrides = [("PYTHONUTF8", "1"), ("PYTHONIOENCODING", "utf-8")];
    let child = spawn_in_job(&job, ytdlp_exe, args, &env_overrides, None)?;
    let root_pid = child.pid;
    control.attach_job(Arc::clone(&job));

    // Re-check immediately after attach so a racing cancel/pause never misses this job handle.
    if control.cancel_requested.load(Ordering::Acquire)
        || control.pause_requested.load(Ordering::Acquire)
    {
        let _ = control.terminate_job();
    }

    let stdout_file = child
        .stdout
        .try_clone()
        .map_err(|e| AppError::io(format!("clone stdout pipe failed: {e}")))?;
    let stderr_file = child
        .stderr
        .try_clone()
        .map_err(|e| AppError::io(format!("clone stderr pipe failed: {e}")))?;

    let archive_skipped = Arc::new(AtomicBool::new(false));
    let archive_flag_err = Arc::clone(&archive_skipped);
    let stderr_ring: Arc<Mutex<VecDeque<String>>> =
        Arc::new(Mutex::new(VecDeque::with_capacity(20)));
    let stderr_ring_clone = Arc::clone(&stderr_ring);
    let stderr_thread = thread::spawn(move || {
        let reader = BufReader::new(stderr_file);
        for line in reader.lines().map_while(Result::ok) {
            if line
                .to_lowercase()
                .contains("has already been recorded in the archive")
            {
                archive_flag_err.store(true, Ordering::Release);
            }
            let clean = sanitize_sensitive_text(&line);
            if !clean.trim().is_empty() {
                if let Ok(mut q) = stderr_ring_clone.lock() {
                    if q.len() >= 20 {
                        q.pop_front();
                    }
                    q.push_back(clean);
                }
            }
        }
    });

    let mut captured_filepath: Option<String> = None;
    let stdout_reader = BufReader::new(stdout_file);
    for line in stdout_reader.lines().map_while(Result::ok) {
        if line
            .to_lowercase()
            .contains("has already been recorded in the archive")
        {
            archive_skipped.store(true, Ordering::Release);
        }
        if let Some(sig) = parse_structured_line(&line) {
            if let StructuredSignal::FinalFilepath(ref p) = sig {
                captured_filepath = Some(p.clone());
            }
            on_signal(sig);
        }
    }

    let exit_code = child.wait()?;
    let _ = stderr_thread.join();

    control.reap_job();
    let residual_pids = job.active_pids();

    let stderr_tail = stderr_ring
        .lock()
        .ok()
        .map(|q| q.iter().cloned().collect::<Vec<_>>().join(" | "))
        .unwrap_or_default();

    Ok(RunOutcome {
        exit_code,
        root_pid,
        captured_filepath,
        archive_skipped: archive_skipped.load(Ordering::Acquire),
        stderr_tail,
        residual_pids,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_structured_templates_and_ignores_prose() {
        assert_eq!(
            parse_structured_line("[download] 42.3% of 10.00MiB at 1.2MiB/s"),
            None
        );
        let dl = parse_structured_line(
            r#"RF_DL:{"status":"downloading","downloaded_bytes":500,"total_bytes":1000,"speed":250.5,"eta":2.0,"filename":"a.mp4"}"#,
        );
        match dl {
            Some(StructuredSignal::DownloadProgress {
                downloaded_bytes,
                total_bytes,
                percent,
                ..
            }) => {
                assert_eq!(downloaded_bytes, 500);
                assert_eq!(total_bytes, Some(1000));
                assert!((percent - 50.0).abs() < 0.01);
            }
            _ => panic!("expected DownloadProgress"),
        }
        assert_eq!(
            parse_structured_line(r#"RF_PP:{"status":"started"}"#),
            Some(StructuredSignal::PostProcess {
                status: "started".to_string()
            })
        );
        assert_eq!(
            parse_structured_line(r#"RF_FINAL:"D:\\media\\تجربة.mp4""#),
            Some(StructuredSignal::FinalFilepath(
                r"D:\media\تجربة.mp4".to_string()
            ))
        );
    }

    #[test]
    fn progress_handles_float_estimates_subtitles_and_split_streams() {
        let hls = parse_structured_line(
            r#"RF_DL:{"status":"downloading","downloaded_bytes":250,"total_bytes":null,"total_bytes_estimate":1000.0,"filename":"a.mp4"}"#,
        );
        match hls {
            Some(StructuredSignal::DownloadProgress {
                total_bytes,
                percent,
                ..
            }) => {
                assert_eq!(total_bytes, Some(1000));
                assert!((percent - 25.0).abs() < 0.01);
            }
            _ => panic!("expected DownloadProgress"),
        }
        assert_eq!(
            parse_structured_line(
                r#"RF_DL:{"status":"finished","downloaded_bytes":9,"total_bytes":9,"filename":"D:\\s\\a.en.vtt"}"#
            ),
            None
        );
        for (raw, want) in [
            (r"D:\stage\My video.f137.mp4", "My video"),
            (r"D:\stage\My video.f140-drc.m4a", "My video"),
            (r"D:\stage\My video.mp4", "My video.mp4"),
            (r"D:\stage\Dr.fun.mp4", "Dr.fun.mp4"),
        ] {
            assert_eq!(title_from_progress_filename(raw).as_deref(), Some(want));
        }
    }

    #[test]
    fn builds_rf04_args_for_trim_audio_subs_sponsorblock_and_prefix() {
        let tools = ToolPaths {
            tools_dir: None,
            yt_dlp: None,
            bundled_yt_dlp: None,
            ffmpeg: None,
            ffprobe: None,
            quickjs: None,
        };
        let dl_opts = DownloadOptions {
            audio_format_id: Some("aud-Arabic".to_string()),
            audio_lang: Some("ar".to_string()),
            subs_mode: SubsMode::Embed,
            subs_langs: vec!["ar".to_string(), "en".to_string()],
            subs_auto: true,
            trim_start_secs: Some(4.0),
            trim_end_secs: Some(9.0),
            chapter_index: Some(2),
            chapter_title: Some("Highlight".to_string()),
            output_prefix: Some("02 - Highlight".to_string()),
            filename_template: None,
            sponsorblock_mode: SponsorBlockMode::Remove,
            sponsorblock_categories: vec!["sponsor".to_string(), "intro".to_string(), "invalid".to_string()],
            embed_metadata: true,
            embed_chapters: true,
            embed_thumbnail: true,
        };
        let args = build_ytdlp_args(&YtdlpRunOptions {
            url: "http://127.0.0.1/v.mp4",
            format: DownloadFormat::Mp4,
            quality_override: Some("720"),
            stage_dir: Path::new(r"D:\stage"),
            tools: &tools,
            rate_limit_bps: None,
            archive_path: None,
            proxy_url: None,
            socket_timeout: 30,
            retries: 3,
            download_options: &dl_opts,
            filename_template: None,
        });
        assert!(args.contains(&"--no-quiet".to_string()));
        assert!(args.contains(&"--download-sections".to_string()));
        assert!(args.contains(&"*4.000-9.000".to_string()));
        assert!(args.contains(&"--force-keyframes-at-cuts".to_string()));
        assert!(args.contains(&"--embed-subs".to_string()));
        assert!(args.contains(&"--write-auto-subs".to_string()));
        assert!(args.contains(&"--sponsorblock-remove".to_string()));
        assert!(args.contains(&"sponsor,intro".to_string()));
        assert!(args.contains(&"--embed-metadata".to_string()));
        assert!(args.contains(&"--embed-chapters".to_string()));
        assert!(args.contains(&"--embed-thumbnail".to_string()));
        assert!(args.iter().any(|a| a.contains("aud-Arabic")));
        assert!(args.iter().any(|a| a.contains("02 - Highlight.%(ext)s")));
    }
}
