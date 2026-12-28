use reelfinch_lib::bridge::{
    BridgeEnqueueOutcome, BridgeEnqueuePayload, BridgeFolderItem, BridgeHandler, BridgePingInfo,
    LocalBridgeServer,
};
use reelfinch_lib::clipboard::ClipboardSuppression;
use reelfinch_lib::error::AppError;
use reelfinch_lib::hotkeys::GlobalHotkeyManager;
use reelfinch_lib::intake::{
    build_intake_duplicate_key, normalize_intake_url, parse_clipboard_youtube_url,
    redact_url_for_log, IntakeReceipt, IntakeSource,
};
use reelfinch_lib::models::{
    ConflictPolicy, DownloadFormat, DownloadOptions, Language, TaskRecord, TaskStatus,
};
use reelfinch_lib::taskbar::{compute_taskbar_state, render_numeric_overlay_bgra, TaskbarProgressMode};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

struct StubBridge(AtomicU64);
impl BridgeHandler for StubBridge {
    fn on_ping(&self) -> BridgePingInfo {
        BridgePingInfo {
            active_count: 0,
            in_tray: false,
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
    fn on_list_folders(&self) -> Vec<BridgeFolderItem> {
        vec![BridgeFolderItem {
            id: "default".into(),
            label: "Default".into(),
            path: r"D:\Downloads".into(),
            is_default: true,
        }]
    }
}

fn raw_http(port: u16, req: &str) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.write_all(req.as_bytes()).unwrap();
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    let (head, body) = out.split_once("\r\n\r\n").unwrap_or((&out, ""));
    let code = head
        .lines()
        .next()
        .unwrap_or("")
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse::<u16>().ok())
        .unwrap_or(0);
    (code, body.to_string())
}

#[test]
fn rf09_unified_intake_defaults_dedup_receipt_and_redaction() {
    let vip = "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PLxyz&index=2&si=abc";
    let (canon, ident, scope, is_vip) = normalize_intake_url(vip, None).unwrap();
    assert!(is_vip);
    assert_eq!(scope, "video");
    assert_eq!(ident, "yt:dQw4w9WgXcQ");
    assert_eq!(canon, "https://www.youtube.com/watch?v=dQw4w9WgXcQ");

    let (_, p_ident, p_scope, _) = normalize_intake_url(vip, Some("playlist")).unwrap();
    assert_eq!(p_scope, "playlist");
    assert_eq!(p_ident, "ytlist:PLxyz");

    // Distinct options MUST NOT collapse
    let k_mp4 = build_intake_duplicate_key(&ident, "video", DownloadFormat::Mp4, Some("1080"), &DownloadOptions::default());
    let k_mp3 = build_intake_duplicate_key(&ident, "video", DownloadFormat::Mp3, Some("1080"), &DownloadOptions::default());
    let k_trim = build_intake_duplicate_key(
        &ident,
        "video",
        DownloadFormat::Mp4,
        Some("1080"),
        &DownloadOptions { trim_start_secs: Some(5.0), trim_end_secs: Some(15.0), ..DownloadOptions::default() },
    );
    let k_chap = build_intake_duplicate_key(
        &ident,
        "video",
        DownloadFormat::Mp4,
        Some("1080"),
        &DownloadOptions { chapter_index: Some(1), ..DownloadOptions::default() },
    );
    assert_ne!(k_mp4, k_mp3);
    assert_ne!(k_mp4, k_trim);
    assert_ne!(k_mp4, k_chap);

    // Launch request is NEVER a confirmed receipt
    let lr = IntakeReceipt::protocol_launch_requested(
        "https://example.com/v?token=SECRET",
        "video",
    );
    assert_eq!(lr.status, "launch_requested");
    assert!(lr.task_id.is_none());
    assert_eq!(lr.source, IntakeSource::Protocol.as_str());
    assert!(!lr.canonical_url.contains("SECRET"));

    let dirty = format!(
        "https://{}:{}@example.com/a?access_token=ZZZ&sig=YYY",
        "u", "p"
    );
    let redacted = redact_url_for_log(&dirty);
    assert!(!redacted.contains("u:p"));
    assert!(!redacted.contains("ZZZ"));
    assert!(!redacted.contains("YYY"));
}

#[test]
fn rf09_pairing_lifecycle_wrong_origin_single_use_and_instant_revoke() {
    let tmp = std::env::temp_dir().join(format!("rf09_pair_{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&tmp).unwrap();
    let srv = LocalBridgeServer::start(tmp.join("bridge_state.json"), Some(0), Arc::new(StubBridge(AtomicU64::new(0)))).unwrap();
    let port = srv.port();

    // Foreign web origin blocked
    let body = r#"{"browser":"Chrome"}"#;
    let (c_bad, _) = raw_http(
        port,
        &format!("POST /v1/pair/request HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: https://evil.example\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()),
    );
    assert_eq!(c_bad, 403);

    // Request pairing from extension origin
    let (c1, b1) = raw_http(
        port,
        &format!("POST /v1/pair/request HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: chrome-extension://rf09test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()),
    );
    assert_eq!(c1, 200);
    let v1: serde_json::Value = serde_json::from_str(&b1).unwrap();
    let cid = v1["challenge_id"].as_str().unwrap();
    let code = v1["code"].as_str().unwrap();
    assert_eq!(code.len(), 6);

    // Cannot complete before approval
    let comp = format!(r#"{{"challenge_id":"{cid}"}}"#);
    let comp_req = format!("POST /v1/pair/complete HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: chrome-extension://rf09test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{comp}", comp.len());
    let (c2, b2) = raw_http(port, &comp_req);
    assert_eq!(c2, 202);
    assert!(!b2.contains("token"));

    // Approve & consume once
    let approved = srv.approve_challenge(cid).unwrap();
    let (c3, b3) = raw_http(port, &comp_req);
    assert_eq!(c3, 200);
    let tok = serde_json::from_str::<serde_json::Value>(&b3).unwrap()["token"].as_str().unwrap().to_string();

    // Replay blocked (409 Conflict or 404 Not Found after prune)
    let (c4, _) = raw_http(port, &comp_req);
    assert!(c4 == 409 || c4 == 404, "expected replay rejection, got {c4}");

    // Revoke immediately blocks token with 401
    assert!(srv.revoke_client(&approved.client_id));
    let (c5, _) = raw_http(
        port,
        &format!("GET /v1/folders HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: chrome-extension://rf09test\r\nX-REELFINCH-Token: {tok}\r\nConnection: close\r\n\r\n"),
    );
    assert_eq!(c5, 401);

    srv.stop();
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn rf09_clipboard_local_filter_privacy_and_suppression() {
    assert!(parse_clipboard_youtube_url("my private bank note 12345").is_none());
    assert!(parse_clipboard_youtube_url("https://bank.example/login").is_none());
    let (vid, canon) = parse_clipboard_youtube_url("https://youtu.be/AbCdEf12345?si=tracking").unwrap();
    assert_eq!(vid, "AbCdEf12345");
    assert_eq!(canon, "https://www.youtube.com/watch?v=AbCdEf12345");

    let mut sup = ClipboardSuppression::default();
    let t = 500_000u64;
    sup.record_self_copy(&canon, t);
    assert!(sup.evaluate_text(&canon, t + 500, false, |_| false).is_none());
    let ext_url = "https://www.youtube.com/watch?v=ZyXwVu98765";
    sup.record_extension_url(ext_url, t);
    assert!(sup.evaluate_text(ext_url, t + 10_000, false, |_| false).is_none());
    assert!(sup.evaluate_text(ext_url, t + 65_000, false, |_| false).is_some());
}

#[test]
fn rf09_taskbar_honest_states_and_dpi_overlay_pixels() {
    let mk = |id, title: &str, status, pct, total| TaskRecord {
        task_id: id,
        attempt_id: format!("a{id}"),
        title: title.to_string(),
        url: "https://example.com/v".to_string(),
        format: DownloadFormat::Mp4,
        dest_dir: ".".to_string(),
        status,
        percent: pct,
        downloaded_bytes: 0,
        total_bytes: total,
        speed_bps: None,
        eta_secs: None,
        filepath: None,
        file_size_bytes: None,
        error_detail: None,
        parent_task_id: None,
        is_parent: false,
        child_summary: None,
        use_archive: false,
        conflict_policy: ConflictPolicy::Rename,
        quality_override: None,
        options: DownloadOptions::default(),
        duplicate_key: None,
        updated_at_ms: 0,
    };
    let s_ext = compute_taskbar_state(&[mk(1, "A", TaskStatus::Extracting, 0.0, None)], None, false, Language::En, true);
    assert_eq!(s_ext.mode, TaskbarProgressMode::Indeterminate);

    let s_ver = compute_taskbar_state(&[mk(2, "B", TaskStatus::Verifying, 100.0, Some(100))], None, false, Language::En, true);
    assert_eq!(s_ver.mode, TaskbarProgressMode::Indeterminate);
    assert_ne!(s_ver.percent, Some(100));

    let s_priv = compute_taskbar_state(&[mk(3, "PrivateClip", TaskStatus::Downloading, 55.0, Some(100))], None, true, Language::Ar, true);
    assert!(!s_priv.title.contains("PrivateClip"));

    for sz in [16, 20, 24, 32] {
        let px = render_numeric_overlay_bgra(88, sz);
        assert_eq!(px.len(), sz * sz * 4);
    }
}

#[test]
fn rf09_hotkey_conflict_detection_and_clean_unregister() {
    let hk1 = GlobalHotkeyManager::new();
    let hk2 = GlobalHotkeyManager::new();
    let chord = "Ctrl+Alt+Shift+F11";
    let r1 = hk1.register(chord, || {}).unwrap();
    assert!(r1.registered);

    // Second registration of same chord MUST fail honestly with hotkey_conflict!
    let r2 = hk2.register(chord, || {});
    assert!(r2.is_err());
    let err = r2.unwrap_err();
    assert_eq!(err.code, "hotkey_conflict");
    assert!(!hk2.status().registered);

    // Release hk1 -> hk2 can now register cleanly!
    hk1.unregister();
    let r3 = hk2.register(chord, || {}).unwrap();
    assert!(r3.registered);
    hk2.unregister();
    assert!(!hk2.status().registered);
}
