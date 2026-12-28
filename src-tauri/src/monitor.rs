use crate::error::{sanitize_sensitive_text, AppError};
use crate::job::{spawn_in_job, JobHandle};
use crate::media_ops::build_canonical_duplicate_key;
use crate::models::{
    ChannelCheckResult, ChannelSubscription, DownloadFormat, DownloadOptions,
};
use crate::store::{now_ms, AppStore};
use crate::tools::ToolPaths;
use crate::verify::{validate_dest_dir, validate_media_url};
use serde_json::Value;
use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use url::Url;

pub const MAX_SEEN_IDS_PER_CHANNEL: usize = 500;
pub const CHANNEL_POLL_PLAYLIST_END: usize = 25;

#[derive(Debug, Clone)]
pub struct ChannelFeedEntry {
    pub id: String,
    pub title: String,
    pub url: String,
}

#[derive(Debug, Clone)]
pub struct ChannelFeed {
    pub title: Option<String>,
    pub entries: Vec<ChannelFeedEntry>,
}

pub trait ChannelFeedFetcher: Send + Sync {
    fn fetch_channel_feed(&self, channel_url: &str) -> Result<ChannelFeed, AppError>;
}

pub struct DefaultChannelFeedFetcher {
    pub tools: ToolPaths,
}

impl ChannelFeedFetcher for DefaultChannelFeedFetcher {
    fn fetch_channel_feed(&self, channel_url: &str) -> Result<ChannelFeed, AppError> {
        let valid_url = validate_media_url(channel_url)?;

        // Deterministic offline test override (restricted strictly to 127.0.0.1 / localhost).
        if let Ok(test_base) = std::env::var("REELFINCH_MONITOR_TEST_URL") {
            let base = test_base.trim();
            if !base.is_empty() {
                return fetch_feed_from_local_test_endpoint(base, &valid_url);
            }
        }

        let Some(ytdlp_exe) = self.tools.yt_dlp.as_ref().filter(|p| p.is_file()) else {
            return Err(AppError::process(
                "yt-dlp.exe is missing from tools directory.",
            ));
        };

        let job = Arc::new(JobHandle::new()?);
        let mut args = vec![
            "--ignore-config".to_string(),
            "--encoding".to_string(),
            "utf-8".to_string(),
            "--no-colors".to_string(),
            "--no-warnings".to_string(),
            "--flat-playlist".to_string(),
            "--dump-single-json".to_string(),
            "--playlist-end".to_string(),
            CHANNEL_POLL_PLAYLIST_END.to_string(),
            "--socket-timeout".to_string(),
            "15".to_string(),
        ];
        if let Some(qjs) = &self.tools.quickjs {
            args.push("--js-runtimes".to_string());
            args.push(format!("quickjs:{}", qjs.to_string_lossy()));
        }
        args.push("--".to_string());
        args.push(valid_url);

        let env_overrides = [("PYTHONUTF8", "1"), ("PYTHONIOENCODING", "utf-8")];
        let mut child = spawn_in_job(&job, ytdlp_exe, &args, &env_overrides, None)?;

        let mut stderr_pipe = child
            .stderr
            .try_clone()
            .map_err(|e| AppError::io(format!("clone monitor stderr failed: {e}")))?;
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
                .unwrap_or("Channel check failed.");
            return Err(AppError::process(first_err));
        }

        let json: Value = serde_json::from_str(stdout_buf.trim())
            .map_err(|e| AppError::process(format!("Invalid channel feed JSON: {e}")))?;
        Ok(parse_channel_feed_json(&json))
    }
}

fn fetch_feed_from_local_test_endpoint(
    base: &str,
    channel_url: &str,
) -> Result<ChannelFeed, AppError> {
    let mut u = Url::parse(base)
        .map_err(|_| AppError::invalid_input("Invalid REELFINCH_MONITOR_TEST_URL."))?;
    let host = u.host_str().unwrap_or("").to_string();
    if host != "127.0.0.1" && host != "localhost" {
        return Err(AppError::security(
            "REELFINCH_MONITOR_TEST_URL must target 127.0.0.1 or localhost.",
        ));
    }
    u.query_pairs_mut().append_pair("url", channel_url);
    let port = u.port_or_known_default().unwrap_or(80);
    let addr = format!("{host}:{port}");
    let path_and_query = match u.query() {
        Some(q) => format!("{}?{q}", u.path()),
        None => u.path().to_string(),
    };
    let (status, body) = http_get_local_json(&addr, &path_and_query, Duration::from_secs(10))
        .map_err(|e| AppError::process(format!("Channel endpoint unreachable: {e}")))?;
    if !(200..300).contains(&status) {
        return Err(AppError::process(format!(
            "Channel check returned HTTP {status}."
        )));
    }
    let json: Value = serde_json::from_str(body.trim())
        .map_err(|e| AppError::process(format!("Invalid channel feed JSON: {e}")))?;
    Ok(parse_channel_feed_json(&json))
}

fn http_get_local_json(
    addr: &str,
    path_and_query: &str,
    timeout: Duration,
) -> Result<(u16, String), String> {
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
    let status = head
        .lines()
        .next()
        .unwrap_or("")
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    Ok((status, body.to_string()))
}

pub fn parse_channel_feed_json(json: &Value) -> ChannelFeed {
    let title = json
        .get("title")
        .or_else(|| json.get("channel"))
        .or_else(|| json.get("uploader"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let mut entries = Vec::new();
    let mut seen_local = HashSet::new();
    if let Some(arr) = json
        .get("entries")
        .or_else(|| json.get("items"))
        .and_then(Value::as_array)
    {
        for item in arr.iter().take(CHANNEL_POLL_PLAYLIST_END) {
            let raw_id = item
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let raw_url = item
                .get("url")
                .or_else(|| item.get("webpage_url"))
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let item_url = if raw_url.starts_with("http://") || raw_url.starts_with("https://") {
                raw_url.to_string()
            } else if !raw_id.is_empty() {
                format!("https://www.youtube.com/watch?v={raw_id}")
            } else {
                continue;
            };
            let id = if !raw_id.is_empty() {
                raw_id.to_string()
            } else {
                item_url.clone()
            };
            if !seen_local.insert(id.clone()) {
                continue;
            }
            let item_title = item
                .get("title")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Untitled Video")
                .to_string();
            entries.push(ChannelFeedEntry {
                id,
                title: item_title,
                url: item_url,
            });
        }
    }
    ChannelFeed { title, entries }
}

/// Subscribe to a channel, capturing existing uploads as baseline WITHOUT downloading old archive.
#[allow(clippy::too_many_arguments)]
pub fn subscribe_channel(
    store: &AppStore,
    fetcher: &dyn ChannelFeedFetcher,
    url: &str,
    title: Option<String>,
    interval_mins: u32,
    quality: &str,
    format: DownloadFormat,
    dest_dir: &str,
) -> Result<ChannelSubscription, AppError> {
    let valid_url = validate_media_url(url)?;
    let valid_dest = validate_dest_dir(dest_dir)?;
    let clamped_interval = interval_mins.clamp(5, 1440);
    let clean_quality = {
        let q = quality.trim();
        if q.is_empty() {
            "1080".to_string()
        } else {
            q.to_string()
        }
    };

    let mut existing = store.load_subscriptions()?;
    let norm_url = valid_url.to_ascii_lowercase();
    if existing
        .iter()
        .any(|s| s.url.to_ascii_lowercase() == norm_url)
    {
        return Err(AppError::invalid_input(
            "You are already subscribed to this channel URL.",
        ));
    }

    // Mandatory Baseline-on-Subscribe: fetch current uploads and record IDs without enqueueing.
    let feed = fetcher.fetch_channel_feed(&valid_url)?;
    let seen_ids: Vec<String> = feed.entries.iter().map(|e| e.id.clone()).collect();
    let baseline_count = seen_ids.len();
    let now = now_ms();
    let next_check = now.saturating_add((clamped_interval as u64).saturating_mul(60_000));

    let display_title = title
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .or(feed.title)
        .unwrap_or_else(|| derive_channel_name(&valid_url));

    let sub = ChannelSubscription {
        id: format!("sub_{}", &uuid::Uuid::new_v4().simple().to_string()[..10]),
        url: valid_url,
        title: display_title,
        interval_mins: clamped_interval,
        quality: clean_quality,
        format,
        dest_dir: valid_dest.to_string_lossy().to_string(),
        enabled: true,
        seen_ids,
        baseline_count,
        new_enqueued_total: 0,
        created_at_ms: now,
        last_checked_at_ms: Some(now),
        next_check_at_ms: Some(next_check),
        last_error: None,
    };

    existing.push(sub.clone());
    store.save_subscriptions(&existing)?;
    Ok(sub)
}

/// Poll one channel subscription, enqueueing ONLY genuinely new unseen entries once.
pub fn poll_subscription<F>(
    store: &AppStore,
    fetcher: &dyn ChannelFeedFetcher,
    subscription_id: &str,
    active_queue_keys: &HashSet<String>,
    archive_entries: &HashSet<String>,
    mut enqueue_fn: F,
) -> Result<ChannelCheckResult, AppError>
where
    F: FnMut(&ChannelSubscription, &ChannelFeedEntry) -> Result<u64, AppError>,
{
    let mut subs = store.load_subscriptions()?;
    let Some(idx) = subs.iter().position(|s| s.id == subscription_id) else {
        return Err(AppError::not_found("Channel subscription not found."));
    };
    let sub_snapshot = subs[idx].clone();
    let now = now_ms();
    let next_check = now.saturating_add((sub_snapshot.interval_mins as u64).saturating_mul(60_000));

    let feed = match fetcher.fetch_channel_feed(&sub_snapshot.url) {
        Ok(f) => f,
        Err(e) => {
            let clean_err = sanitize_sensitive_text(&e.message);
            subs[idx].last_checked_at_ms = Some(now);
            subs[idx].next_check_at_ms = Some(next_check);
            subs[idx].last_error = Some(clean_err.clone());
            // Preserve seen_ids intact on network failure!
            store.save_subscriptions(&subs)?;
            let _ = store.append_error_log("monitor", &format!("{}: {}", sub_snapshot.id, clean_err));
            return Ok(ChannelCheckResult {
                subscription_id: sub_snapshot.id,
                checked_entries: 0,
                new_enqueued: 0,
                failed_entries: 0,
                skipped_existing: 0,
                error: Some(clean_err),
            });
        }
    };

    let mut seen_set: HashSet<String> = subs[idx].seen_ids.iter().cloned().collect();
    let mut new_enqueued = 0usize;
    let mut skipped_existing = 0usize;
    let mut failed_in_poll = 0usize;
    let mut failure_details: Vec<String> = Vec::new();
    let checked_entries = feed.entries.len();

    for entry in &feed.entries {
        if seen_set.contains(&entry.id) {
            skipped_existing += 1;
            continue;
        }
        let dup_key = build_canonical_duplicate_key(
            &entry.url,
            sub_snapshot.format,
            &DownloadOptions::default(),
        );
        let in_queue = active_queue_keys.contains(&dup_key);
        let in_archive = archive_entries.contains(&entry.id)
            || archive_entries.iter().any(|line| {
                line == &entry.id || line.ends_with(&format!(" {}", entry.id))
            });

        if in_queue || in_archive {
            seen_set.insert(entry.id.clone());
            subs[idx].seen_ids.push(entry.id.clone());
            skipped_existing += 1;
            continue;
        }

        match enqueue_fn(&sub_snapshot, entry) {
            Ok(_) => {
                seen_set.insert(entry.id.clone());
                subs[idx].seen_ids.push(entry.id.clone());
                new_enqueued += 1;
                subs[idx].new_enqueued_total = subs[idx].new_enqueued_total.saturating_add(1);
            }
            Err(e) => {
                // If duplicate_task error came back from queue race, mark as seen without failing poll.
                if e.code == "duplicate_task" {
                    seen_set.insert(entry.id.clone());
                    subs[idx].seen_ids.push(entry.id.clone());
                    skipped_existing += 1;
                } else {
                    failed_in_poll += 1;
                    let clean = sanitize_sensitive_text(&e.message);
                    if failure_details.len() < 3 {
                        failure_details.push(format!("{}: {clean}", entry.id));
                    }
                }
            }
        }
    }

    if subs[idx].seen_ids.len() > MAX_SEEN_IDS_PER_CHANNEL {
        let excess = subs[idx].seen_ids.len() - MAX_SEEN_IDS_PER_CHANNEL;
        subs[idx].seen_ids.drain(0..excess);
    }
    subs[idx].last_checked_at_ms = Some(now);
    subs[idx].next_check_at_ms = Some(next_check);
    if failed_in_poll > 0 {
        let joined = failure_details.join("; ");
        let summary = if new_enqueued > 0 {
            format!("{failed_in_poll} failed while {new_enqueued} succeeded: {joined}")
        } else {
            format!("{failed_in_poll} failed: {joined}")
        };
        let _ = store.append_error_log("monitor", &format!("{}: {}", sub_snapshot.id, summary));
        subs[idx].last_error = Some(summary);
    } else {
        subs[idx].last_error = None;
    }
    store.save_subscriptions(&subs)?;

    Ok(ChannelCheckResult {
        subscription_id: sub_snapshot.id,
        checked_entries,
        new_enqueued,
        failed_entries: failed_in_poll,
        skipped_existing,
        error: subs[idx].last_error.clone(),
    })
}

pub fn update_subscription(
    store: &AppStore,
    id: &str,
    title: Option<String>,
    interval_mins: Option<u32>,
    quality: Option<String>,
    format: Option<DownloadFormat>,
    dest_dir: Option<String>,
    enabled: Option<bool>,
) -> Result<ChannelSubscription, AppError> {
    let mut subs = store.load_subscriptions()?;
    let Some(sub) = subs.iter_mut().find(|s| s.id == id) else {
        return Err(AppError::not_found("Channel subscription not found."));
    };
    if let Some(t) = title.map(|v| v.trim().to_string()).filter(|v| !v.is_empty()) {
        sub.title = t;
    }
    if let Some(iv) = interval_mins {
        sub.interval_mins = iv.clamp(5, 1440);
    }
    if let Some(q) = quality.map(|v| v.trim().to_string()).filter(|v| !v.is_empty()) {
        sub.quality = q;
    }
    if let Some(f) = format {
        sub.format = f;
    }
    if let Some(d) = dest_dir {
        let valid = validate_dest_dir(&d)?;
        sub.dest_dir = valid.to_string_lossy().to_string();
    }
    if let Some(en) = enabled {
        sub.enabled = en;
    }
    let updated = sub.clone();
    store.save_subscriptions(&subs)?;
    Ok(updated)
}

pub fn remove_subscription(store: &AppStore, id: &str) -> Result<bool, AppError> {
    let mut subs = store.load_subscriptions()?;
    let before = subs.len();
    subs.retain(|s| s.id != id);
    if subs.len() == before {
        return Ok(false);
    }
    store.save_subscriptions(&subs)?;
    Ok(true)
}

pub fn has_enabled_subscriptions(store: &AppStore) -> bool {
    store
        .load_subscriptions()
        .map(|list| list.iter().any(|s| s.enabled))
        .unwrap_or(false)
}

pub fn due_subscription_ids(store: &AppStore, now: u64) -> Vec<String> {
    store
        .load_subscriptions()
        .unwrap_or_default()
        .into_iter()
        .filter(|s| s.enabled && s.next_check_at_ms.unwrap_or(0) <= now)
        .map(|s| s.id)
        .collect()
}

fn derive_channel_name(url: &str) -> String {
    if let Ok(parsed) = Url::parse(url) {
        if let Some(seg) = parsed
            .path_segments()
            .and_then(|mut s| s.rfind(|p| !p.is_empty()))
        {
            return seg.to_string();
        }
        if let Some(host) = parsed.host_str() {
            return host.to_string();
        }
    }
    url.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct MockFetcher {
        responses: Mutex<Vec<Result<ChannelFeed, AppError>>>,
    }
    impl ChannelFeedFetcher for MockFetcher {
        fn fetch_channel_feed(&self, _url: &str) -> Result<ChannelFeed, AppError> {
            let mut guard = self.responses.lock().unwrap();
            if guard.len() > 1 {
                guard.remove(0)
            } else {
                guard[0].clone()
            }
        }
    }

    #[test]
    fn channel_baseline_skips_old_archive_detects_new_once_and_deduplicates() {
        let tmp = std::env::temp_dir().join(format!("rf_mon_{}", uuid::Uuid::new_v4().simple()));
        let dl = tmp.join("dl");
        std::fs::create_dir_all(&dl).unwrap();
        let store = AppStore::open_at(tmp.join("store")).unwrap();

        let feed_baseline = ChannelFeed {
            title: Some("Creator Studio".to_string()),
            entries: vec![
                ChannelFeedEntry { id: "old_1".into(), title: "Old 1".into(), url: "http://127.0.0.1/old1.mp4".into() },
                ChannelFeedEntry { id: "old_2".into(), title: "Old 2".into(), url: "http://127.0.0.1/old2.mp4".into() },
            ],
        };
        let feed_with_new = ChannelFeed {
            title: Some("Creator Studio".to_string()),
            entries: vec![
                ChannelFeedEntry { id: "new_3".into(), title: "Fresh Upload".into(), url: "http://127.0.0.1/new3.mp4".into() },
                ChannelFeedEntry { id: "old_1".into(), title: "Old 1".into(), url: "http://127.0.0.1/old1.mp4".into() },
                ChannelFeedEntry { id: "old_2".into(), title: "Old 2".into(), url: "http://127.0.0.1/old2.mp4".into() },
            ],
        };
        let fetcher = MockFetcher {
            responses: Mutex::new(vec![
                Ok(feed_baseline),
                Err(AppError::process("network offline")),
                Ok(feed_with_new.clone()),
                Ok(feed_with_new),
            ]),
        };

        // 1. Subscribe: baseline captured, 0 old videos enqueued.
        let sub = subscribe_channel(
            &store,
            &fetcher,
            "https://example.com/@creator",
            None,
            30,
            "1080",
            DownloadFormat::Mp4,
            &dl.to_string_lossy(),
        )
        .unwrap();
        assert_eq!(sub.baseline_count, 2);
        assert_eq!(sub.seen_ids.len(), 2);

        // 2. Network outage: records last_error, preserves seen_ids, 0 enqueued.
        let mut enqueued = Vec::new();
        let r_err = poll_subscription(&store, &fetcher, &sub.id, &HashSet::new(), &HashSet::new(), |_, e| {
            enqueued.push(e.id.clone());
            Ok(1)
        })
        .unwrap();
        assert!(r_err.error.is_some());
        assert_eq!(r_err.new_enqueued, 0);
        assert_eq!(store.load_subscriptions().unwrap()[0].seen_ids.len(), 2);

        // 3. New upload appears: enqueues exactly once.
        let r_new = poll_subscription(&store, &fetcher, &sub.id, &HashSet::new(), &HashSet::new(), |_, e| {
            enqueued.push(e.id.clone());
            Ok(2)
        })
        .unwrap();
        assert_eq!(r_new.new_enqueued, 1);
        assert_eq!(enqueued, vec!["new_3".to_string()]);

        // 4. Repeat poll: 0 duplicates.
        let r_dup = poll_subscription(&store, &fetcher, &sub.id, &HashSet::new(), &HashSet::new(), |_, e| {
            enqueued.push(e.id.clone());
            Ok(3)
        })
        .unwrap();
        assert_eq!(r_dup.new_enqueued, 0);
        assert_eq!(enqueued.len(), 1);

        // 5. Unsubscribe cleanly.
        assert!(remove_subscription(&store, &sub.id).unwrap());
        assert!(!has_enabled_subscriptions(&store));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn partial_enqueue_failure_retains_last_error_until_clean_poll() {
        let tmp = std::env::temp_dir().join(format!("rf_mon_part_{}", uuid::Uuid::new_v4().simple()));
        let dl = tmp.join("dl");
        std::fs::create_dir_all(&dl).unwrap();
        let store = AppStore::open_at(tmp.join("store")).unwrap();

        let feed_base = ChannelFeed {
            title: Some("Partial Test".to_string()),
            entries: vec![],
        };
        let feed_two = ChannelFeed {
            title: Some("Partial Test".to_string()),
            entries: vec![
                ChannelFeedEntry { id: "ok_1".into(), title: "OK 1".into(), url: "http://127.0.0.1/ok1.mp4".into() },
                ChannelFeedEntry { id: "bad_2".into(), title: "Bad 2".into(), url: "http://127.0.0.1/bad2.mp4".into() },
            ],
        };
        let fetcher = MockFetcher {
            responses: Mutex::new(vec![
                Ok(feed_base),
                Ok(feed_two.clone()),
                Ok(feed_two),
            ]),
        };
        let sub = subscribe_channel(
            &store,
            &fetcher,
            "https://example.com/@partial",
            None,
            30,
            "1080",
            DownloadFormat::Mp4,
            &dl.to_string_lossy(),
        )
        .unwrap();

        // Entry 1 succeeds, Entry 2 fails -> last_error MUST be retained!
        let r_part = poll_subscription(&store, &fetcher, &sub.id, &HashSet::new(), &HashSet::new(), |_, e| {
            if e.id == "bad_2" {
                Err(AppError::io("disk busy for bad_2"))
            } else {
                Ok(10)
            }
        })
        .unwrap();
        assert_eq!(r_part.new_enqueued, 1);
        assert_eq!(r_part.failed_entries, 1);
        let err_msg = r_part.error.expect("partial error must be retained");
        assert!(err_msg.contains("1 failed while 1 succeeded"), "got: {err_msg}");
        assert!(err_msg.contains("bad_2"), "got: {err_msg}");
        assert_eq!(
            store.load_subscriptions().unwrap()[0].last_error.as_deref(),
            Some(err_msg.as_str())
        );

        // Next poll succeeds cleanly for bad_2 -> last_error clears.
        let r_clean = poll_subscription(&store, &fetcher, &sub.id, &HashSet::new(), &HashSet::new(), |_, _| Ok(11)).unwrap();
        assert_eq!(r_clean.new_enqueued, 1);
        assert_eq!(r_clean.failed_entries, 0);
        assert!(r_clean.error.is_none());
        assert!(store.load_subscriptions().unwrap()[0].last_error.is_none());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
