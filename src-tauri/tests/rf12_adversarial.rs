use reelfinch_lib::engine_updater::{
    check_ytdlp_update, download_and_stage_or_apply, get_engine_update_state, smoke_verify_ytdlp,
};
use reelfinch_lib::probe::{build_probe_args, is_youtube_url, probe_media_url, ProbeController};
use reelfinch_lib::resolve_browser_extension_dir_from;
use reelfinch_lib::store::AppStore;
use reelfinch_lib::theme::titlebar_colors_for_theme;
use reelfinch_lib::tools::ToolPaths;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, RwLock};
use std::thread;
use std::time::{Duration, Instant};

const FAST_ARGS: &str = "youtube:player_skip=js;skip=translated_subs";
const YT_URL: &str = "https://youtu.be/abc123";

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("reelfinch_rf12_{tag}_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Tests that start child processes run one at a time. `spawn_in_job` inherits every inheritable
/// handle, so a child started at the same moment can hold another child's stdout pipe open.
fn process_lock() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------- SPEC-RF12-2: probe ----------

#[test]
fn rf12_youtube_host_matching_is_exact() {
    for url in [
        "https://youtube.com/watch?v=a",
        "https://www.youtube.com/watch?v=a",
        "https://m.youtube.com/watch?v=a",
        "https://music.youtube.com/watch?v=a",
        "https://YOUTU.BE/a",
    ] {
        assert!(is_youtube_url(url), "{url}");
    }
    for url in [
        "https://youtube.com.evil.example/watch?v=a",
        "https://notyoutube.com/watch?v=a",
        "https://evil.example/?u=youtube.com",
        "https://youtu.be:x@127.0.0.1/a",
        "http://127.0.0.1/youtube.com/v.mp4",
        "youtu.be/a",
        "",
    ] {
        assert!(!is_youtube_url(url), "{url}");
    }
}

#[test]
fn rf12_probe_args_fast_and_full() {
    let qjs = Path::new(r"C:\tools\qjs.exe");

    let fast = build_probe_args(YT_URL, true, true, Some(qjs));
    let pos = fast.iter().position(|a| a == "--extractor-args").unwrap();
    assert_eq!(fast[pos + 1], FAST_ARGS);
    assert!(!fast.iter().any(|a| a == "--js-runtimes"));
    assert!(fast.iter().any(|a| a == "--no-playlist"));
    assert_eq!(fast[fast.len() - 2..], ["--".to_string(), YT_URL.to_string()]);

    let full = build_probe_args("http://127.0.0.1/v.mp4", false, false, Some(qjs));
    let expected: Vec<String> = [
        "--ignore-config",
        "--encoding",
        "utf-8",
        "--no-colors",
        "--no-warnings",
        "--no-download",
        "--dump-single-json",
        "--flat-playlist",
        "--socket-timeout",
        "15",
        "--js-runtimes",
        r"quickjs:C:\tools\qjs.exe",
        "--",
        "http://127.0.0.1/v.mp4",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    assert_eq!(full, expected, "non-YouTube arguments must stay as they were before RF12");
}

/// Stand-in for yt-dlp.exe. Logs each stage it is asked to run, then acts on `mode.txt` beside it.
const STUB_SOURCE: &str = r##"
use std::io::Write;
fn main() {
    let dir = std::env::current_exe().unwrap().parent().unwrap().to_path_buf();
    let fast = std::env::args().any(|a| a.contains("player_skip=js"));
    let js = std::env::args().any(|a| a == "--js-runtimes");
    let mut log = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("calls.txt")).unwrap();
    writeln!(log, "{}", match (fast, js) { (true, false) => "fast", (false, true) => "full", _ => "bad" }).unwrap();
    let good = r#"{"title":"T","formats":[{"format_id":"v","vcodec":"avc1","acodec":"none","height":720}]}"#;
    let empty = r#"{"title":"T","formats":[{"format_id":"sb0","vcodec":"none","acodec":"none","height":90}]}"#;
    let playlist = r#"{"_type":"playlist","title":"P","entries":[]}"#;
    let mode = std::fs::read_to_string(dir.join("mode.txt")).unwrap();
    match (mode.trim(), fast) {
        ("fast_fails", true) | ("always_fails", true) => { eprintln!("ERROR: fast stage"); std::process::exit(1) }
        ("always_fails", false) => { eprintln!("ERROR: full stage"); std::process::exit(1) }
        ("fast_empty", true) => println!("{empty}"),
        ("playlist", _) => println!("{playlist}"),
        ("fast_hangs", true) => std::thread::sleep(std::time::Duration::from_secs(60)),
        ("fast_slow_fail", true) => {
            std::thread::sleep(std::time::Duration::from_millis(2500));
            eprintln!("ERROR: fast stage");
            std::process::exit(1)
        }
        _ => println!("{good}"),
    }
}
"##;

fn stub_exe() -> &'static Path {
    static STUB: OnceLock<PathBuf> = OnceLock::new();
    STUB.get_or_init(|| {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("rf12_stub");
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("stub.rs");
        let exe = dir.join("stub.exe");
        fs::write(&src, STUB_SOURCE).unwrap();
        let out = Command::new("rustc")
            .args(["--edition", "2021", "-o"])
            .arg(&exe)
            .arg(&src)
            .output()
            .expect("run rustc");
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        exe
    })
}

struct StubTools {
    dir: PathBuf,
    tools: ToolPaths,
}

impl StubTools {
    fn new(mode: &str) -> Self {
        let dir = temp_dir(mode);
        let exe = dir.join("yt-dlp.exe");
        fs::copy(stub_exe(), &exe).unwrap();
        fs::write(dir.join("mode.txt"), mode).unwrap();
        let tools = ToolPaths {
            tools_dir: Some(dir.clone()),
            yt_dlp: Some(exe),
            bundled_yt_dlp: None,
            ffmpeg: None,
            ffprobe: None,
            quickjs: Some(dir.join("qjs.exe")),
        };
        Self { dir, tools }
    }

    fn calls(&self) -> Vec<String> {
        fs::read_to_string(self.dir.join("calls.txt"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }
}

impl Drop for StubTools {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn rf12_probe_falls_back_only_when_fast_stage_is_unusable() {
    let _serial = process_lock();
    for (mode, url, expected_calls) in [
        ("good", YT_URL, vec!["fast"]),
        ("fast_fails", YT_URL, vec!["fast", "full"]),
        ("fast_empty", YT_URL, vec!["fast", "full"]),
        ("good", "http://127.0.0.1/page", vec!["full"]),
    ] {
        let stub = StubTools::new(mode);
        let preview =
            probe_media_url(url, "720", "", "", &stub.tools, &ProbeController::new()).unwrap();
        assert_eq!(stub.calls(), expected_calls, "{mode} {url}");
        assert_eq!(preview.available_qualities[0].id, "720", "{mode} {url}");
    }

    let playlist = StubTools::new("playlist");
    let preview =
        probe_media_url(YT_URL, "720", "", "", &playlist.tools, &ProbeController::new()).unwrap();
    assert!(preview.is_playlist);
    assert_eq!(playlist.calls(), ["fast"]);

    let failing = StubTools::new("always_fails");
    let err = probe_media_url(YT_URL, "720", "", "", &failing.tools, &ProbeController::new())
        .unwrap_err();
    assert!(err.message.contains("full stage"), "{}", err.message);
    assert_eq!(failing.calls(), ["fast", "full"]);
}

#[test]
fn rf12_no_fallback_when_deadline_is_nearly_spent() {
    let _serial = process_lock();
    // A 5s budget minus a 2.5s first stage leaves less than the 3s minimum.
    let stub = StubTools::new("fast_slow_fail");
    std::env::set_var("REELFINCH_PROBE_TIMEOUT_SECS", "5");
    let result = probe_media_url(YT_URL, "720", "", "", &stub.tools, &ProbeController::new());
    std::env::remove_var("REELFINCH_PROBE_TIMEOUT_SECS");
    let err = result.unwrap_err();
    assert!(err.message.contains("fast stage"), "{}", err.message);
    assert_eq!(stub.calls(), ["fast"]);
}

#[test]
fn rf12_cancel_during_fast_stage_never_starts_fallback() {
    let _serial = process_lock();
    let stub = StubTools::new("fast_hangs");
    let controller = Arc::new(ProbeController::new());
    let (tools, ctrl) = (stub.tools.clone(), Arc::clone(&controller));
    let probe = thread::spawn(move || probe_media_url(YT_URL, "720", "", "", &tools, &ctrl));

    let start = Instant::now();
    while stub.calls().is_empty() {
        assert!(start.elapsed() < Duration::from_secs(20), "stub never started");
        thread::sleep(Duration::from_millis(20));
    }
    // A newer probe on the same controller supersedes the hanging one.
    let newer = StubTools::new("good");
    let cancelled_at = Instant::now();
    assert!(probe_media_url(YT_URL, "720", "", "", &newer.tools, &controller).is_ok());

    let err = probe.join().unwrap().unwrap_err();
    assert_eq!(err.code, "probe_cancelled");
    assert!(cancelled_at.elapsed() < Duration::from_secs(10));
    assert_eq!(stub.calls(), ["fast"]);
}

/// Live network benchmark. Run explicitly:
/// `cargo test --release --test rf12_adversarial -- --ignored --nocapture`
#[test]
#[ignore = "needs network access to YouTube"]
fn rf12_live_probe_benchmark() {
    let _serial = process_lock();
    let bins = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries");
    let tools = ToolPaths {
        tools_dir: Some(bins.clone()),
        yt_dlp: Some(bins.join("yt-dlp.exe")),
        bundled_yt_dlp: None,
        ffmpeg: Some(bins.join("ffmpeg.exe")),
        ffprobe: Some(bins.join("ffprobe.exe")),
        quickjs: Some(bins.join("qjs.exe")),
    };
    let url = "https://youtu.be/n-E7ukInTbc";
    let controller = ProbeController::new();
    for run in 1..=3 {
        let start = Instant::now();
        let p = probe_media_url(url, "1080", "", "", &tools, &controller).unwrap();
        let secs = start.elapsed().as_secs_f64();
        let ids: Vec<&str> = p.available_qualities.iter().map(|q| q.id.as_str()).collect();
        println!(
            "run {run}: {secs:.2}s url={url} qualities={ids:?} audio_tracks={} duration={:?} thumbnail={}",
            p.audio_tracks.len(),
            p.duration_secs,
            p.thumbnail_url.is_some()
        );
        assert_eq!(ids, ["720", "480", "360", "240", "144", "mp3"]);
        assert!(!p.audio_tracks.is_empty());
        assert!(secs <= 6.0, "live preview took {secs:.2}s");
    }
}

// ---------- SPEC-RF12-3: titlebar ----------

#[test]
fn rf12_titlebar_colors_match_all_theme_variants() {
    // COLORREF is 0x00BBGGRR.
    let bgr = |r: u32, g: u32, b: u32| (b << 16) | (g << 8) | r;
    let graphite = bgr(0x15, 0x15, 0x15);
    let ivory = bgr(0xFF, 0xF6, 0xEB);
    assert_eq!(titlebar_colors_for_theme(true, false), (graphite, ivory));
    assert_eq!(titlebar_colors_for_theme(true, true), (0x0000_0000, ivory));
    assert_eq!(titlebar_colors_for_theme(false, false), (ivory, graphite));
    assert_eq!(titlebar_colors_for_theme(false, true), (0x00FF_FFFF, graphite));
    assert_eq!(ivory, 0x00EB_F6FF);
}

// ---------- SPEC-RF12-4: engine updater ----------

#[test]
fn rf12_engine_update_stops_when_already_current() {
    let _serial = process_lock();
    let bins = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries");
    let ytdlp = bins.join("yt-dlp.exe");
    assert!(ytdlp.is_file(), "run scripts/fetch_tools.ps1 first");
    let version = smoke_verify_ytdlp(&ytdlp, None).unwrap();

    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let stop = Arc::new(AtomicBool::new(false));
    let hits = Arc::new(Mutex::new(Vec::<String>::new()));
    let (stop_c, hits_c) = (Arc::clone(&stop), Arc::clone(&hits));
    let body = serde_json::json!({
        "tag_name": version,
        "binary_url": format!("http://127.0.0.1:{port}/yt-dlp.exe"),
        "checksums_url": format!("http://127.0.0.1:{port}/SHA2-256SUMS"),
    })
    .to_string();
    let server = thread::spawn(move || {
        while !stop_c.load(Ordering::Acquire) {
            let Ok((mut s, _)) = listener.accept() else {
                thread::sleep(Duration::from_millis(10));
                continue;
            };
            let _ = s.set_nonblocking(false);
            let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
            let mut buf = [0u8; 2048];
            let n = s.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]);
            let path = req.split_whitespace().nth(1).unwrap_or("").to_string();
            hits_c.lock().unwrap().push(path);
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });

    let root = temp_dir("engine");
    let store = AppStore::open_at(root.clone()).unwrap();
    let tools = Arc::new(RwLock::new(ToolPaths {
        tools_dir: Some(bins),
        yt_dlp: Some(ytdlp.clone()),
        bundled_yt_dlp: Some(ytdlp.clone()),
        ffmpeg: None,
        ffprobe: None,
        quickjs: None,
    }));
    std::env::set_var("REELFINCH_ENGINE_UPDATE_URL", format!("http://127.0.0.1:{port}/latest"));

    let checked = check_ytdlp_update(&store, &tools.read().unwrap()).unwrap();
    assert_eq!(checked.status, "up_to_date");
    assert!(checked.download_url.is_none());
    assert!(checked.checksums_url.is_none());

    let applied = download_and_stage_or_apply(&store, &tools, 0).unwrap();
    assert_eq!(applied.status, "up_to_date");

    // State saved by a pre-RF12 build: already current, but the asset URLs are still there.
    let mut old = store.load_engine_state().unwrap();
    old.download_url = Some(format!("http://127.0.0.1:{port}/yt-dlp.exe"));
    old.checksums_url = Some(format!("http://127.0.0.1:{port}/SHA2-256SUMS"));
    store.save_engine_state(&old).unwrap();
    let shown = get_engine_update_state(&store, &tools.read().unwrap()).unwrap();
    assert!(shown.download_url.is_none() && shown.checksums_url.is_none());
    let applied = download_and_stage_or_apply(&store, &tools, 0).unwrap();
    assert_eq!(applied.status, "up_to_date");

    std::env::remove_var("REELFINCH_ENGINE_UPDATE_URL");
    stop.store(true, Ordering::Release);
    server.join().unwrap();
    assert_eq!(*hits.lock().unwrap(), ["/latest", "/latest", "/latest"]);
    assert_eq!(tools.read().unwrap().yt_dlp.as_ref(), Some(&ytdlp));
    assert!(!root.join("engine").join("staging").exists());
    let _ = fs::remove_dir_all(&root);
}

// ---------- SPEC-RF12-5: extension folder ----------

#[test]
fn rf12_extension_folder_needs_manifest_and_respects_order() {
    let root = temp_dir("ext");
    let exe_dir = root.join("src-tauri").join("target").join("debug");
    fs::create_dir_all(&exe_dir).unwrap();
    let exe = exe_dir.join("reelfinch.exe");
    let resolve = || resolve_browser_extension_dir_from(Some(&exe));
    let add = |dir: &Path, manifest: bool| {
        fs::create_dir_all(dir).unwrap();
        if manifest {
            fs::write(dir.join("manifest.json"), "{}").unwrap();
        }
    };

    assert_eq!(resolve_browser_extension_dir_from(None), None);
    assert_eq!(resolve(), None);

    let installed = exe_dir.join("browser_extension");
    add(&installed, false);
    assert_eq!(resolve(), None, "a folder without manifest.json must not count");

    // Add candidates from lowest to highest priority; each one must win over the previous.
    for dir in [
        root.join("browser_extension"),
        root.join("src-tauri").join("browser_extension"),
        exe_dir.join("resources").join("browser_extension"),
        installed,
    ] {
        add(&dir, true);
        assert_eq!(resolve(), Some(dir));
    }
    let _ = fs::remove_dir_all(&root);
}

// ---------- SPEC-RF12-1: installer hooks ----------

#[test]
fn rf12_installer_finishes_without_post_install_dialogs() {
    let hooks = include_str!("../nsis/hooks.nsh");
    let macro_body = |name: &str| {
        let start = hooks.find(&format!("!macro {name}")).expect("macro start");
        let len = hooks[start..].find("!macroend").expect("macro end");
        &hooks[start..start + len]
    };

    assert!(!hooks.contains("Legacy BYload"));
    assert!(!hooks.contains("local release candidate"));
    assert!(!hooks.contains("RfRunMigGuide"));

    let post = macro_body("NSIS_HOOK_POSTINSTALL");
    assert!(!post.contains("MessageBox"));
    assert!(post.contains("DetailPrint"));
    assert!(post.contains("/RF_RELAUNCH"));
    assert!(post.contains(r#"Exec '"$INSTDIR\${MAINBINARYNAME}.exe"'"#));

    let pre = macro_body("NSIS_HOOK_PREINSTALL");
    assert!(pre.contains("RF_WV2_OFFLINE_SRC"));
    assert!(pre.contains("Insufficient disk space"));
    assert!(pre.contains("MB_RETRYCANCEL"));

    let uninstall = macro_body("NSIS_HOOK_POSTUNINSTALL");
    assert!(uninstall.contains("MB_YESNO|MB_DEFBUTTON1"));
    assert!(uninstall.contains("Downloaded videos are never deleted"));
}
