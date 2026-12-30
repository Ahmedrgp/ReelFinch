use reelfinch_lib::bridge::{
    BridgeEnqueueOutcome, BridgeEnqueuePayload, BridgeHandler, BridgePingInfo, LocalBridgeServer,
};
use reelfinch_lib::engine_updater::{
    activate_pending_update, check_ytdlp_update, download_and_stage_or_apply,
    resolve_update_metadata_url,
};
use reelfinch_lib::error::{sanitize_sensitive_text, AppError};
use reelfinch_lib::models::{DownloadFormat, ScheduleRecurrence};
use reelfinch_lib::monitor::{
    has_enabled_subscriptions, poll_subscription, remove_subscription, subscribe_channel,
    ChannelFeed, ChannelFeedEntry, ChannelFeedFetcher,
};
use reelfinch_lib::scheduler::ScheduleCoordinator;
use reelfinch_lib::store::AppStore;
use reelfinch_lib::tools::ToolPaths;
use reelfinch_lib::tray::should_hide_to_tray_on_close;
use reelfinch_lib::win_integration::{
    apply_startup_setting, hkcu_delete_tree, is_protocol_registered, is_startup_registry_present,
    parse_protocol_uri, register_protocols, unregister_protocols,
};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::Duration;

fn temp_dir(label: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("rf05_{label}_{}", uuid::Uuid::new_v4().simple()));
    let _ = fs::create_dir_all(&p);
    p
}

fn sha256_hex(bytes: &[u8]) -> String {
    let d = Sha256::digest(bytes);
    let mut s = String::with_capacity(64);
    for b in d {
        use std::fmt::Write as _;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

struct MockFeed(Mutex<Vec<Result<ChannelFeed, AppError>>>);
impl ChannelFeedFetcher for MockFeed {
    fn fetch_channel_feed(&self, _url: &str) -> Result<ChannelFeed, AppError> {
        let mut g = self.0.lock().unwrap();
        if g.len() > 1 {
            g.remove(0)
        } else {
            g[0].clone()
        }
    }
}

#[test]
fn rf05_channel_monitoring_baseline_dedup_archive_and_unsubscribe() -> Result<(), Box<dyn std::error::Error>> {
    let root = temp_dir("channel_mon");
    let dl = root.join("downloads");
    fs::create_dir_all(&dl)?;
    let store = AppStore::open_at(root.join("store"))?;
    store.save_archive_entries(&["youtube archived_vid".to_string()])?;

    let base = ChannelFeed {
        title: Some("Tech Arabic".to_string()),
        entries: vec![
            ChannelFeedEntry { id: "old_a".into(), title: "Old A".into(), url: "http://127.0.0.1/a.mp4".into() },
            ChannelFeedEntry { id: "old_b".into(), title: "Old B".into(), url: "http://127.0.0.1/b.mp4".into() },
        ],
    };
    let next = ChannelFeed {
        title: Some("Tech Arabic".to_string()),
        entries: vec![
            ChannelFeedEntry { id: "brand_new".into(), title: "New Episode".into(), url: "http://127.0.0.1/new.mp4".into() },
            ChannelFeedEntry { id: "archived_vid".into(), title: "Already Archived".into(), url: "http://127.0.0.1/arc.mp4".into() },
            ChannelFeedEntry { id: "old_a".into(), title: "Old A".into(), url: "http://127.0.0.1/a.mp4".into() },
        ],
    };
    let fetcher = MockFeed(Mutex::new(vec![
        Ok(base),
        Err(AppError::process("X-REELFINCH-Token: secret123 network failed")),
        Ok(next.clone()),
        Ok(next),
    ]));

    let sub = subscribe_channel(
        &store,
        &fetcher,
        "https://example.com/@techarabic",
        None,
        30,
        "1080",
        DownloadFormat::Mp4,
        &dl.to_string_lossy(),
    )?;
    assert_eq!(sub.baseline_count, 2);
    assert_eq!(sub.seen_ids.len(), 2);

    // Network error preserves seen_ids and sanitizes token from last_error.
    let archive_set: HashSet<String> = store.load_archive_entries()?.into_iter().collect();
    let r_err = poll_subscription(&store, &fetcher, &sub.id, &HashSet::new(), &archive_set, |_, _| Ok(1))?;
    assert!(r_err.error.is_some());
    assert!(!r_err.error.as_deref().unwrap_or("").contains("secret123"));
    assert_eq!(store.load_subscriptions()?[0].seen_ids.len(), 2);

    // Next poll enqueues ONLY brand_new (archived_vid skipped by archive, old_a skipped by baseline).
    let mut fired = Vec::new();
    let r_new = poll_subscription(&store, &fetcher, &sub.id, &HashSet::new(), &archive_set, |_, e| {
        fired.push(e.id.clone());
        Ok(10)
    })?;
    assert_eq!(r_new.new_enqueued, 1);
    assert_eq!(fired, vec!["brand_new".to_string()]);

    // Repeat poll -> 0 duplicates.
    let r_rep = poll_subscription(&store, &fetcher, &sub.id, &HashSet::new(), &archive_set, |_, e| {
        fired.push(e.id.clone());
        Ok(11)
    })?;
    assert_eq!(r_rep.new_enqueued, 0);
    assert_eq!(fired.len(), 1);

    assert!(has_enabled_subscriptions(&store));
    assert!(remove_subscription(&store, &sub.id)?);
    assert!(!has_enabled_subscriptions(&store));

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

#[test]
fn rf05_scheduler_wake_single_fire_and_full_exit_review() -> Result<(), Box<dyn std::error::Error>> {
    let root = temp_dir("sched_wake");
    let dl = root.join("dl");
    fs::create_dir_all(&dl)?;
    let store = AppStore::open_at(root.join("store"))?;
    let coord = ScheduleCoordinator::new();

    // 02:50 UTC
    let t_0250 = chrono::DateTime::parse_from_rfc3339("2026-12-27T02:50:00Z")?.timestamp_millis() as u64;
    coord.clock.set_wall_ms(t_0250);

    let s1 = coord.add_schedule(
        &store,
        "http://127.0.0.1/nightly.mp4",
        Some("Nightly Lecture".into()),
        "2026-12-27T03:00:00Z",
        ScheduleRecurrence::Once,
        DownloadFormat::Mp4,
        "1080",
        &dl.to_string_lossy(),
        true,
    )?;
    let _s_disabled = coord.add_schedule(
        &store,
        "http://127.0.0.1/disabled.mp4",
        Some("Disabled".into()),
        "2026-12-27T03:00:00Z",
        ScheduleRecurrence::Once,
        DownloadFormat::Mp4,
        "720",
        &dl.to_string_lossy(),
        false,
    )?;

    // Sleep to 08:00 UTC with offline network first.
    let t_0800 = chrono::DateTime::parse_from_rfc3339("2026-12-27T08:00:00Z")?.timestamp_millis() as u64;
    coord.clock.set_wall_ms(t_0800);
    coord.network.set_test_offline(true);

    let mut fired = Vec::new();
    let r_off = coord.evaluate_due(&store, true, |s| {
        fired.push(s.id.clone());
        Ok(1)
    })?;
    assert!(r_off.enqueued_task_ids.is_empty());
    assert_eq!(r_off.waiting_network_ids, vec![s1.id.clone()]);

    // Network returns; fire 3 duplicate wake signals -> exact 1 execution.
    coord.network.set_test_offline(false);
    for _ in 0..3 {
        let _ = coord.evaluate_due(&store, true, |s| {
            fired.push(s.id.clone());
            Ok(2)
        })?;
    }
    assert_eq!(fired, vec![s1.id.clone()]);

    // Now test explicit Full Exit at 08:30 with schedule at 09:00, reopen at 10:15.
    let t_0830 = chrono::DateTime::parse_from_rfc3339("2026-12-27T08:30:00Z")?.timestamp_millis() as u64;
    coord.clock.set_wall_ms(t_0830);
    let s2 = coord.add_schedule(
        &store,
        "http://127.0.0.1/full_exit_item.mp4",
        Some("Missed Review Item".into()),
        "2026-12-27T09:00:00Z",
        ScheduleRecurrence::Once,
        DownloadFormat::Mp4,
        "1080",
        &dl.to_string_lossy(),
        true,
    )?;
    coord.record_clean_full_exit(&store)?;

    let coord_reopen = ScheduleCoordinator::new();
    let t_1015 = chrono::DateTime::parse_from_rfc3339("2026-12-27T10:15:00Z")?.timestamp_millis() as u64;
    coord_reopen.clock.set_wall_ms(t_1015);
    let missed = coord_reopen.reconcile_on_startup(&store)?;
    assert_eq!(missed.len(), 1);
    assert_eq!(missed[0].schedule_id, s2.id);

    // Must not auto-fire on evaluate_due.
    let mut auto_count = 0usize;
    let _ = coord_reopen.evaluate_due(&store, false, |_| {
        auto_count += 1;
        Ok(9)
    })?;
    assert_eq!(auto_count, 0);

    // Dismiss clears review without firing.
    let (enq, rem) = coord_reopen.resolve_missed_schedules(&store, "dismiss", &[s2.id.clone()], |_| {
        auto_count += 1;
        Ok(10)
    })?;
    assert!(enq.is_empty());
    assert!(rem.is_empty());
    assert_eq!(auto_count, 0);

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

struct StubBridge(AtomicU64);
impl BridgeHandler for StubBridge {
    fn on_ping(&self) -> BridgePingInfo {
        BridgePingInfo {
            active_count: 0,
            in_tray: true,
            theme: "dark".to_string(),
            default_quality: "1080".to_string(),
            active_tasks: Vec::new(),
        }
    }
    fn on_enqueue(&self, _payload: BridgeEnqueuePayload) -> Result<BridgeEnqueueOutcome, AppError> {
        let id = self.0.fetch_add(1, Ordering::SeqCst) + 1;
        Ok(BridgeEnqueueOutcome {
            status: "enqueued".into(),
            task_id: Some(id),
            existing_task_id: None,
            message: None,
        })
    }
}

fn send_raw_http(port: u16, req: &str) -> (u16, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.write_all(req.as_bytes()).unwrap();
    let mut raw = String::new();
    let _ = stream.read_to_string(&mut raw);
    let (h, b) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let code = h.lines().next().unwrap_or("").split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
    (code, b.to_string())
}

#[test]
fn rf05_bridge_security_headers_protocol_parser_tray_and_registry_isolation() -> Result<(), Box<dyn std::error::Error>> {
    // 1. Token redaction check
    let sanitized = sanitize_sensitive_text("Header X-REELFINCH-Token: supersecret999 leaked");
    assert!(!sanitized.contains("supersecret999"));
    assert!(sanitized.contains("X-REELFINCH-Token: [REDACTED]"));

    // 2. Tray close policy
    assert!(!should_hide_to_tray_on_close(false, false, false, false));
    assert!(should_hide_to_tray_on_close(true, false, false, false));
    assert!(should_hide_to_tray_on_close(false, true, false, false));
    assert!(should_hide_to_tray_on_close(false, false, true, false));
    assert!(should_hide_to_tray_on_close(false, false, false, true));

    // 3. Protocol parser
    assert!(parse_protocol_uri("reelfinch://open?url=https%3A%2F%2Fexample.com%2Fv&mode=video").is_ok());
    assert!(parse_protocol_uri("byload://open?url=http%3A%2F%2F127.0.0.1%2Fv.mp4&mode=audio").is_ok());
    assert!(parse_protocol_uri("reelfinch://open?url=javascript:alert(1)").is_err());
    assert!(parse_protocol_uri("byload://open?url=file:///C:/Windows/win.ini").is_err());

    // 4. Bridge security matrix
    let root = temp_dir("bridge_sec");
    let srv = LocalBridgeServer::start(root.join("bridge_state.json"), Some(0), Arc::new(StubBridge(AtomicU64::new(0))))?;
    let port = srv.port();
    let tok = srv.token().to_string();

    assert_eq!(send_raw_http(port, "GET /v1/ping HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").0, 401);
    assert_eq!(send_raw_http(port, &format!("GET /v1/ping HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: https://evil.example\r\nX-REELFINCH-Token: {tok}\r\nConnection: close\r\n\r\n")).0, 403);
    for hdr in ["X-REELFINCH-Token", "X-BYLOAD-Token", "X-YTDN-Token"] {
        let (code, body) = send_raw_http(port, &format!("GET /v1/ping HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: chrome-extension://abcdef\r\n{hdr}: {tok}\r\nConnection: close\r\n\r\n"));
        assert_eq!(code, 200);
        assert!(body.contains("\"ReelFinch\""));
    }
    let big = "x".repeat(9000);
    assert_eq!(send_raw_http(port, &format!("POST /v1/enqueue HTTP/1.1\r\nHost: 127.0.0.1\r\nX-REELFINCH-Token: {tok}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{big}", big.len())).0, 413);
    let bad = r#"{"url":"javascript:alert(1)"}"#;
    assert_eq!(send_raw_http(port, &format!("POST /v1/enqueue HTTP/1.1\r\nHost: 127.0.0.1\r\nX-REELFINCH-Token: {tok}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{bad}", bad.len())).0, 400);
    srv.stop();

    // 5. Isolated HKCU registry startup opt-in + protocols
    let sub = format!(r"Software\ReelFinchTest\rf05_adv_{}", uuid::Uuid::new_v4().simple());
    std::env::set_var("REELFINCH_REG_TEST_SUBKEY", &sub);
    let fake_exe = PathBuf::from(r"D:\ytdn\ReelFinch\reelfinch.exe");
    assert!(!is_startup_registry_present());
    apply_startup_setting(false, &fake_exe)?;
    assert!(!is_startup_registry_present());
    apply_startup_setting(true, &fake_exe)?;
    assert!(is_startup_registry_present());
    apply_startup_setting(false, &fake_exe)?;
    assert!(!is_startup_registry_present());

    register_protocols(&fake_exe)?;
    assert!(is_protocol_registered("reelfinch"));
    assert!(is_protocol_registered("byload"));
    unregister_protocols()?;
    assert!(!is_protocol_registered("reelfinch"));
    assert!(!is_protocol_registered("byload"));
    let _ = hkcu_delete_tree(&sub);
    std::env::remove_var("REELFINCH_REG_TEST_SUBKEY");

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

#[test]
fn rf05_engine_updater_deferral_tamper_rejection_and_broken_binary_rollback() -> Result<(), Box<dyn std::error::Error>> {
    // Reject non-loopback test override
    std::env::set_var("REELFINCH_ENGINE_UPDATE_URL", "https://evil.example/latest");
    assert!(resolve_update_metadata_url().is_err());
    std::env::remove_var("REELFINCH_ENGINE_UPDATE_URL");

    let repo_bins = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries");
    let real_ytdlp = repo_bins.join("yt-dlp.exe");
    let real_qjs = repo_bins.join("qjs.exe");
    if !real_ytdlp.is_file() {
        return Ok(());
    }
    let valid_bytes = Arc::new(fs::read(&real_ytdlp)?);
    let valid_sha = sha256_hex(&valid_bytes);
    let broken_bytes = Arc::new(b"MZ_THIS_IS_A_BROKEN_NON_RUNNABLE_CANDIDATE_BINARY".to_vec());
    let broken_sha = sha256_hex(&broken_bytes);

    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_c = Arc::clone(&stop);
    let valid_b_c = Arc::clone(&valid_bytes);
    let broken_b_c = Arc::clone(&broken_bytes);
    let valid_sha_c = valid_sha.clone();
    let broken_sha_c = broken_sha.clone();

    let srv_thread = thread::spawn(move || {
        while !stop_c.load(Ordering::Acquire) {
            match listener.accept() {
                Ok((mut s, _)) => {
                    let _ = s.set_nonblocking(false);
                    let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
                    let mut buf = [0u8; 2048];
                    let n = s.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let path = req.lines().next().unwrap_or("").split_whitespace().nth(1).unwrap_or("/");
                    let (ctype, body): (&str, Vec<u8>) = match path {
                        "/valid/latest" => (
                            "application/json",
                            serde_json::to_vec(&serde_json::json!({
                                "tag_name": "2099.01.01",
                                "assets": [
                                    {"name": "yt-dlp.exe", "browser_download_url": format!("http://127.0.0.1:{port}/valid/yt-dlp.exe")},
                                    {"name": "SHA2-256SUMS", "browser_download_url": format!("http://127.0.0.1:{port}/valid/SHA2-256SUMS")}
                                ]
                            })).unwrap(),
                        ),
                        "/valid/SHA2-256SUMS" => ("text/plain", format!("{valid_sha_c}  yt-dlp.exe\n").into_bytes()),
                        "/valid/yt-dlp.exe" => ("application/octet-stream", (*valid_b_c).clone()),
                        "/tampered/latest" => (
                            "application/json",
                            serde_json::to_vec(&serde_json::json!({
                                "tag_name": "2099.02.02",
                                "assets": [
                                    {"name": "yt-dlp.exe", "browser_download_url": format!("http://127.0.0.1:{port}/tampered/yt-dlp.exe")},
                                    {"name": "SHA2-256SUMS", "browser_download_url": format!("http://127.0.0.1:{port}/valid/SHA2-256SUMS")}
                                ]
                            })).unwrap(),
                        ),
                        "/tampered/yt-dlp.exe" => ("application/octet-stream", b"tampered_payload".to_vec()),
                        "/broken/latest" => (
                            "application/json",
                            serde_json::to_vec(&serde_json::json!({
                                "tag_name": "2099.03.03",
                                "assets": [
                                    {"name": "yt-dlp.exe", "browser_download_url": format!("http://127.0.0.1:{port}/broken/yt-dlp.exe")},
                                    {"name": "SHA2-256SUMS", "browser_download_url": format!("http://127.0.0.1:{port}/broken/SHA2-256SUMS")}
                                ]
                            })).unwrap(),
                        ),
                        "/broken/SHA2-256SUMS" => ("text/plain", format!("{broken_sha_c}  yt-dlp.exe\n").into_bytes()),
                        "/broken/yt-dlp.exe" => ("application/octet-stream", (*broken_b_c).clone()),
                        _ => ("text/plain", b"not found".to_vec()),
                    };
                    let head = format!("HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                    let _ = s.write_all(head.as_bytes());
                    let _ = s.write_all(&body);
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(20));
                }
                Err(_) => break,
            }
        }
    });

    let root = temp_dir("engine_upd");
    let store = AppStore::open_at(root.join("store"))?;
    let tools = Arc::new(RwLock::new(ToolPaths {
        tools_dir: Some(repo_bins.clone()),
        yt_dlp: Some(real_ytdlp.clone()),
        bundled_yt_dlp: Some(real_ytdlp.clone()),
        ffmpeg: Some(repo_bins.join("ffmpeg.exe")),
        ffprobe: Some(repo_bins.join("ffprobe.exe")),
        quickjs: if real_qjs.is_file() { Some(real_qjs.clone()) } else { None },
    }));

    // 1. Valid update while queue is ACTIVE (active_download_count = 1) -> deferred (pending_apply)!
    std::env::set_var("REELFINCH_ENGINE_UPDATE_URL", format!("http://127.0.0.1:{port}/valid/latest"));
    let chk = check_ytdlp_update(&store, &tools.read().unwrap())?;
    assert_eq!(chk.status, "available");
    let deferred = download_and_stage_or_apply(&store, &tools, 1)?;
    assert_eq!(deferred.status, "pending_apply");
    assert_eq!(tools.read().unwrap().yt_dlp.as_ref(), Some(&real_ytdlp));

    // 2. Queue becomes idle -> activate_pending_update succeeds and smoke-verifies with QuickJS!
    let applied = activate_pending_update(&store, &tools)?;
    assert_eq!(applied.status, "applied");
    let active_after_valid = tools.read().unwrap().yt_dlp.clone().unwrap();
    assert!(active_after_valid.to_string_lossy().contains("engine"));
    assert!(active_after_valid.is_file());

    // 3. Tampered checksum mismatch -> rejected cleanly, active engine untouched!
    std::env::set_var("REELFINCH_ENGINE_UPDATE_URL", format!("http://127.0.0.1:{port}/tampered/latest"));
    let _ = check_ytdlp_update(&store, &tools.read().unwrap())?;
    assert!(download_and_stage_or_apply(&store, &tools, 0).is_err());
    assert_eq!(tools.read().unwrap().yt_dlp.as_ref(), Some(&active_after_valid));

    // 4. Checksum-matching BROKEN candidate -> fails smoke test and auto-rolls back cleanly!
    std::env::set_var("REELFINCH_ENGINE_UPDATE_URL", format!("http://127.0.0.1:{port}/broken/latest"));
    let _ = check_ytdlp_update(&store, &tools.read().unwrap())?;
    let rb = download_and_stage_or_apply(&store, &tools, 0)?;
    assert_eq!(rb.status, "rolled_back");
    assert_eq!(rb.rolled_back_from.as_deref(), Some("2099.03.03"));
    let restored = tools.read().unwrap().yt_dlp.clone().unwrap();
    assert!(restored.is_file());
    assert!(reelfinch_lib::engine_updater::smoke_verify_ytdlp(&restored, None).is_ok());

    std::env::remove_var("REELFINCH_ENGINE_UPDATE_URL");
    stop.store(true, Ordering::Release);
    let _ = srv_thread.join();
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
