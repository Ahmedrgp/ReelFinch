use crate::error::{sanitize_sensitive_text, AppError};
use crate::job::{spawn_in_job, JobHandle};
use crate::models::DownloadFormat;
use crate::tools::ToolPaths;
use serde_json::Value;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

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

/// Parse strictly prefixed machine-readable JSON lines emitted by yt-dlp templates.
pub fn parse_structured_line(line: &str) -> Option<StructuredSignal> {
    let trimmed = line.trim();
    if let Some(json_str) = trimmed.strip_prefix(PREFIX_DL) {
        let val: Value = serde_json::from_str(json_str.trim()).ok()?;
        let status = val.get("status").and_then(Value::as_str).unwrap_or("");
        if status == "downloading" || status == "finished" {
            let downloaded = val
                .get("downloaded_bytes")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let total = val
                .get("total_bytes")
                .and_then(Value::as_u64)
                .or_else(|| val.get("total_bytes_estimate").and_then(Value::as_u64));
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
            let filename = val
                .get("filename")
                .and_then(Value::as_str)
                .map(str::to_string);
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

pub fn build_ytdlp_args(
    url: &str,
    format: DownloadFormat,
    dest_dir: &Path,
    attempt_id: &str,
    tools: &ToolPaths,
) -> Vec<String> {
    let output_template = dest_dir
        .join(format!("%(title).90B [rf_{attempt_id}].%(ext)s"))
        .to_string_lossy()
        .to_string();

    let mut args = vec![
        "--ignore-config".to_string(),
        "--encoding".to_string(),
        "utf-8".to_string(),
        "--newline".to_string(),
        "--no-colors".to_string(),
        "--no-playlist".to_string(),
        "--no-simulate".to_string(),
        "--continue".to_string(),
        "--windows-filenames".to_string(),
        "--progress-template".to_string(),
        format!("download:{PREFIX_DL}%(progress)j"),
        "--progress-template".to_string(),
        format!("postprocess:{PREFIX_PP}%(progress)j"),
        "--print".to_string(),
        format!("after_move:{PREFIX_FINAL}%(filepath)j"),
    ];

    if let Some(ff_dir) = &tools.tools_dir {
        args.push("--ffmpeg-location".to_string());
        args.push(ff_dir.to_string_lossy().to_string());
    }
    if let Some(qjs) = &tools.quickjs {
        args.push("--js-runtimes".to_string());
        args.push(format!("quickjs:{}", qjs.to_string_lossy()));
    }

    match format {
        DownloadFormat::Mp4 => {
            args.push("-f".to_string());
            args.push("bv*+ba/b".to_string());
            args.push("--merge-output-format".to_string());
            args.push("mp4".to_string());
        }
        DownloadFormat::Mp3 => {
            args.push("-x".to_string());
            args.push("--audio-format".to_string());
            args.push("mp3".to_string());
            args.push("--audio-quality".to_string());
            args.push("0".to_string());
        }
    }

    args.push("-o".to_string());
    args.push(output_template);
    args.push("--".to_string());
    args.push(url.to_string());
    args
}

pub struct TaskControl {
    pub cancel_requested: AtomicBool,
    pub pause_requested: AtomicBool,
    job: Mutex<Option<Arc<JobHandle>>>,
}

impl TaskControl {
    pub fn new() -> Self {
        Self {
            cancel_requested: AtomicBool::new(false),
            pause_requested: AtomicBool::new(false),
            job: Mutex::new(None),
        }
    }

    pub fn attach_job(&self, job: Arc<JobHandle>) {
        if let Ok(mut guard) = self.job.lock() {
            *guard = Some(job);
        }
    }

    pub fn clear_job(&self) {
        if let Ok(mut guard) = self.job.lock() {
            *guard = None;
        }
    }

    pub fn terminate_job(&self) -> Result<(), AppError> {
        let maybe_job = self.job.lock().ok().and_then(|g| g.clone());
        if let Some(job) = maybe_job {
            job.terminate()?;
        }
        Ok(())
    }

    pub fn active_pids(&self) -> Vec<u32> {
        self.job
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .map(|j| j.active_pids())
            .unwrap_or_default()
    }
}

pub struct RunOutcome {
    pub exit_code: u32,
    pub root_pid: u32,
    pub captured_filepath: Option<String>,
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
    let job = Arc::new(JobHandle::new()?);
    let env_overrides = [("PYTHONUTF8", "1"), ("PYTHONIOENCODING", "utf-8")];
    let child = spawn_in_job(&job, ytdlp_exe, args, &env_overrides, None)?;
    let root_pid = child.pid;
    control.attach_job(Arc::clone(&job));

    let stdout_file = child.stdout.try_clone()
        .map_err(|e| AppError::io(format!("clone stdout pipe failed: {e}")))?;
    let stderr_file = child.stderr.try_clone()
        .map_err(|e| AppError::io(format!("clone stderr pipe failed: {e}")))?;

    let stderr_ring: Arc<Mutex<VecDeque<String>>> = Arc::new(Mutex::new(VecDeque::with_capacity(20)));
    let stderr_ring_clone = Arc::clone(&stderr_ring);
    let stderr_thread = thread::spawn(move || {
        let reader = BufReader::new(stderr_file);
        for line in reader.lines().map_while(Result::ok) {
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
        if let Some(sig) = parse_structured_line(&line) {
            if let StructuredSignal::FinalFilepath(ref p) = sig {
                captured_filepath = Some(p.clone());
            }
            on_signal(sig);
        }
    }

    let exit_code = child.wait()?;
    let _ = stderr_thread.join();

    // Ensure no orphaned child processes remain in the Job Object.
    let _ = job.terminate();
    let residual_pids = job.active_pids();
    control.clear_job();

    let stderr_tail = stderr_ring
        .lock()
        .ok()
        .map(|q| q.iter().cloned().collect::<Vec<_>>().join(" | "))
        .unwrap_or_default();

    Ok(RunOutcome {
        exit_code,
        root_pid,
        captured_filepath,
        stderr_tail,
        residual_pids,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_structured_templates_and_ignores_prose() {
        assert_eq!(parse_structured_line("[download] 42.3% of 10.00MiB at 1.2MiB/s"), None);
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
        let pp = parse_structured_line(r#"RF_PP:{"status":"started"}"#);
        assert_eq!(
            pp,
            Some(StructuredSignal::PostProcess {
                status: "started".to_string()
            })
        );
        let fin = parse_structured_line(r#"RF_FINAL:"D:\\media\\تجربة [rf_1].mp4""#);
        assert_eq!(
            fin,
            Some(StructuredSignal::FinalFilepath(
                r"D:\media\تجربة [rf_1].mp4".to_string()
            ))
        );
    }
}
