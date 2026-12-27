use crate::error::AppError;
use crate::job::{spawn_in_job, JobHandle};
use crate::models::{SearchResponse, SearchResultItem};
use crate::tools::ToolPaths;
use serde_json::Value;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use url::Url;

/// Owns the active YouTube Search Job Object so newer queries cancel stale searches immediately.
pub struct SearchController {
    seq: AtomicU64,
    active_job: Mutex<Option<Arc<JobHandle>>>,
}

impl Default for SearchController {
    fn default() -> Self {
        Self::new()
    }
}

impl SearchController {
    pub fn new() -> Self {
        Self {
            seq: AtomicU64::new(0),
            active_job: Mutex::new(None),
        }
    }

    pub fn begin_seq(&self) -> u64 {
        let req_id = self.seq.fetch_add(1, Ordering::AcqRel) + 1;
        if let Ok(mut guard) = self.active_job.lock() {
            if let Some(prev) = guard.take() {
                let _ = prev.terminate();
            }
        }
        req_id
    }

    pub fn attach_job(&self, req_id: u64, job: Arc<JobHandle>) -> bool {
        if !self.is_latest(req_id) {
            let _ = job.terminate();
            return false;
        }
        if let Ok(mut guard) = self.active_job.lock() {
            if let Some(prev) = guard.replace(job) {
                let _ = prev.terminate();
            }
        }
        true
    }

    pub fn cancel_active(&self) {
        self.seq.fetch_add(1, Ordering::AcqRel);
        if let Ok(mut guard) = self.active_job.lock() {
            if let Some(prev) = guard.take() {
                let _ = prev.terminate();
            }
        }
    }

    pub fn is_latest(&self, req_id: u64) -> bool {
        self.seq.load(Ordering::Acquire) == req_id
    }

    pub fn finish(&self, req_id: u64) {
        if self.is_latest(req_id) {
            if let Ok(mut guard) = self.active_job.lock() {
                *guard = None;
            }
        }
    }
}

pub fn search_youtube(
    query: &str,
    scope: &str,
    limit: usize,
    tools: &ToolPaths,
    controller: &SearchController,
) -> Result<SearchResponse, AppError> {
    let trimmed_q = query.trim();
    if trimmed_q.is_empty() {
        return Err(AppError::invalid_input("Search query cannot be empty."));
    }
    let norm_scope = if scope.trim().eq_ignore_ascii_case("channels") {
        "channels"
    } else {
        "videos"
    };
    let clamped_limit = limit.clamp(1, 25);
    let req_id = controller.begin_seq();

    // Deterministic offline test override (restricted strictly to 127.0.0.1 / localhost).
    if let Ok(test_base) = std::env::var("REELFINCH_SEARCH_TEST_URL") {
        let base = test_base.trim();
        if !base.is_empty() {
            return search_via_local_test_endpoint(
                req_id,
                base,
                trimmed_q,
                norm_scope,
                clamped_limit,
                controller,
            );
        }
    }

    let Some(ytdlp_exe) = tools.yt_dlp.as_ref().filter(|p| p.is_file()) else {
        controller.finish(req_id);
        return Err(AppError::process("yt-dlp.exe is missing from tools directory."));
    };

    let search_target = if norm_scope == "channels" {
        let mut u = Url::parse("https://www.youtube.com/results")
            .map_err(|_| AppError::internal("failed building channel search URL"))?;
        u.query_pairs_mut()
            .append_pair("search_query", trimmed_q)
            .append_pair("sp", "EgIQAg==");
        u.to_string()
    } else {
        format!("ytsearch{clamped_limit}:{trimmed_q}")
    };

    let job = Arc::new(JobHandle::new()?);
    if !controller.attach_job(req_id, Arc::clone(&job)) {
        return Err(AppError::new("search_cancelled", "Superseded by newer search."));
    }

    let mut args = vec![
        "--ignore-config".to_string(),
        "--encoding".to_string(),
        "utf-8".to_string(),
        "--no-colors".to_string(),
        "--no-warnings".to_string(),
        "--flat-playlist".to_string(),
        "--dump-single-json".to_string(),
        "--playlist-end".to_string(),
        clamped_limit.to_string(),
        "--socket-timeout".to_string(),
        "15".to_string(),
    ];
    if let Some(qjs) = &tools.quickjs {
        args.push("--js-runtimes".to_string());
        args.push(format!("quickjs:{}", qjs.to_string_lossy()));
    }
    args.push("--".to_string());
    args.push(search_target);

    let env_overrides = [("PYTHONUTF8", "1"), ("PYTHONIOENCODING", "utf-8")];
    let mut child = match spawn_in_job(&job, ytdlp_exe, &args, &env_overrides, None) {
        Ok(c) => c,
        Err(e) => {
            controller.finish(req_id);
            return Err(e);
        }
    };

    let mut stderr_pipe = child
        .stderr
        .try_clone()
        .map_err(|e| AppError::io(format!("clone search stderr failed: {e}")))?;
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
    controller.finish(req_id);

    if !controller.is_latest(req_id) {
        return Err(AppError::new("search_cancelled", "Superseded by newer search."));
    }

    if exit_code != 0 {
        let low = stderr_buf.to_lowercase();
        let code = if low.contains("429") || low.contains("too many requests") || low.contains("quota") {
            "search_rate_limited"
        } else {
            "search_unavailable"
        };
        let first_err = stderr_buf
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("Search provider is temporarily unavailable.");
        return Err(AppError::new(code, first_err));
    }

    let json: Value = serde_json::from_str(stdout_buf.trim())
        .map_err(|e| AppError::new("search_unavailable", format!("Invalid search JSON: {e}")))?;
    let items = parse_search_json(&json, norm_scope == "channels", clamped_limit);
    Ok(SearchResponse {
        request_id: req_id,
        query: trimmed_q.to_string(),
        scope: norm_scope.to_string(),
        items,
        provider_mode: "ytdlp".to_string(),
    })
}

fn search_via_local_test_endpoint(
    req_id: u64,
    base: &str,
    query: &str,
    scope: &str,
    limit: usize,
    controller: &SearchController,
) -> Result<SearchResponse, AppError> {
    let mut u = Url::parse(base)
        .map_err(|_| AppError::invalid_input("Invalid REELFINCH_SEARCH_TEST_URL."))?;
    let host = u.host_str().unwrap_or("").to_string();
    if host != "127.0.0.1" && host != "localhost" {
        controller.finish(req_id);
        return Err(AppError::security(
            "REELFINCH_SEARCH_TEST_URL must target 127.0.0.1 or localhost.",
        ));
    }
    u.query_pairs_mut()
        .append_pair("q", query)
        .append_pair("scope", scope)
        .append_pair("limit", &limit.to_string());

    let port = u.port_or_known_default().unwrap_or(80);
    let addr = format!("{host}:{port}");
    let path_and_query = match u.query() {
        Some(q) => format!("{}?{q}", u.path()),
        None => u.path().to_string(),
    };

    let (status, body) = http_get_local(&addr, &path_and_query, Duration::from_secs(12))
        .map_err(|e| {
            controller.finish(req_id);
            AppError::new("search_unavailable", format!("Search service unreachable: {e}"))
        })?;
    controller.finish(req_id);

    if !controller.is_latest(req_id) {
        return Err(AppError::new("search_cancelled", "Superseded by newer search."));
    }

    if status == 429 {
        return Err(AppError::new(
            "search_rate_limited",
            "Search rate limit or quota reached (HTTP 429). Try again shortly.",
        ));
    }
    if !(200..300).contains(&status) {
        return Err(AppError::new(
            "search_unavailable",
            format!("Search service returned HTTP {status}."),
        ));
    }

    let json: Value = serde_json::from_str(body.trim())
        .map_err(|e| AppError::new("search_unavailable", format!("Invalid search response JSON: {e}")))?;
    let items = parse_search_json(&json, scope == "channels", limit);
    Ok(SearchResponse {
        request_id: req_id,
        query: query.to_string(),
        scope: scope.to_string(),
        items,
        provider_mode: "local_test".to_string(),
    })
}

fn http_get_local(addr: &str, path_and_query: &str, timeout: Duration) -> Result<(u16, String), String> {
    let mut stream = TcpStream::connect(addr).map_err(|e| e.to_string())?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let req = format!(
        "GET {path_and_query} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nAccept: application/json\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&raw).to_string();
    let (head, body) = text
        .split_once("\r\n\r\n")
        .or_else(|| text.split_once("\n\n"))
        .ok_or_else(|| "Malformed HTTP response".to_string())?;
    let status_line = head.lines().next().unwrap_or("");
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    Ok((status, body.to_string()))
}

pub fn parse_search_json(json: &Value, default_channel: bool, limit: usize) -> Vec<SearchResultItem> {
    let entries = json
        .get("entries")
        .or_else(|| json.get("items"))
        .and_then(Value::as_array);
    let Some(arr) = entries else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in arr.iter().take(limit) {
        let title = entry
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Untitled")
            .to_string();
        let id = entry
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let raw_url = entry
            .get("url")
            .or_else(|| entry.get("webpage_url"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let url = if raw_url.starts_with("http://") || raw_url.starts_with("https://") {
            raw_url.to_string()
        } else if !id.is_empty() {
            if default_channel {
                format!("https://www.youtube.com/channel/{id}")
            } else {
                format!("https://www.youtube.com/watch?v={id}")
            }
        } else {
            continue;
        };
        let is_channel = entry
            .get("is_channel")
            .and_then(Value::as_bool)
            .unwrap_or(default_channel || entry.get("_type").and_then(Value::as_str) == Some("channel"));
        let channel = entry
            .get("channel")
            .or_else(|| entry.get("uploader"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let duration_secs = entry
            .get("duration")
            .or_else(|| entry.get("duration_secs"))
            .and_then(Value::as_f64)
            .filter(|d| d.is_finite() && *d > 0.0);
        let video_count = entry
            .get("playlist_count")
            .or_else(|| entry.get("video_count"))
            .and_then(Value::as_u64)
            .map(|v| v as usize);
        let thumbnail_url = entry
            .get("thumbnail")
            .or_else(|| entry.get("thumbnail_url"))
            .and_then(Value::as_str)
            .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
            .map(str::to_string)
            .or_else(|| {
                entry
                    .get("thumbnails")
                    .and_then(Value::as_array)
                    .and_then(|ts| ts.last())
                    .and_then(|t| t.get("url"))
                    .and_then(Value::as_str)
                    .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
                    .map(str::to_string)
            });

        out.push(SearchResultItem {
            id: if id.is_empty() { title.clone() } else { id },
            title,
            url,
            channel,
            duration_secs,
            video_count,
            thumbnail_url,
            is_channel,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn search_controller_invalidates_stale_sequences() {
        let ctrl = SearchController::new();
        let r1 = ctrl.begin_seq();
        assert!(ctrl.is_latest(r1));
        let r2 = ctrl.begin_seq();
        assert!(!ctrl.is_latest(r1));
        assert!(ctrl.is_latest(r2));
        ctrl.cancel_active();
        assert!(!ctrl.is_latest(r2));
    }

    #[test]
    fn parses_video_and_channel_search_results() {
        let sample = json!({
            "entries": [
                { "id": "vid1", "title": "Arabic Guide", "uploader": "Studio A", "duration": 120.0, "thumbnail": "http://127.0.0.1/t.svg" },
                { "id": "ch1", "title": "Channel One", "playlist_count": 42, "url": "https://www.youtube.com/@one", "is_channel": true }
            ]
        });
        let items = parse_search_json(&sample, false, 10);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].url, "https://www.youtube.com/watch?v=vid1");
        assert!(!items[0].is_channel);
        assert!(items[1].is_channel);
        assert_eq!(items[1].video_count, Some(42));
    }
}
