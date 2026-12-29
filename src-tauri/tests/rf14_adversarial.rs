use reelfinch_lib::intake::apply_smart_defaults;
use reelfinch_lib::job::{spawn_in_job, JobHandle};
use reelfinch_lib::models::{
    AppSettings, ConflictPolicy, DownloadFormat, DownloadOptions, Language, PostQueueAction,
    SponsorBlockMode, SubsMode,
};
use reelfinch_lib::tools::{verify_quickjs_with_ytdlp, ToolPaths};
use reelfinch_lib::verify::{attempt_stage_dir, cleanup_failed_stage_dir, cleanup_stage_dir};
use reelfinch_lib::ytdlp::{build_ytdlp_args, YtdlpRunOptions};
use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, Instant};

fn sample_settings(smart_enabled: bool) -> AppSettings {
    AppSettings {
        version: 1,
        language: Language::Ar,
        default_dir: r"D:\Downloads".to_string(),
        default_quality: "1080".to_string(),
        conflict_policy: ConflictPolicy::Rename,
        concurrent_downloads: 2,
        rate_limit_kbps: 0,
        auto_clean_temp: true,
        proxy_configured: false,
        proxy_warning: None,
        socket_timeout: 30,
        retries_count: 5,
        filename_template: "{uploader} - {title}".to_string(),
        theme_mode: "system".to_string(),
        dark_true_black: false,
        light_pure_white: false,
        reduced_motion: false,
        pinned_folders: Vec::new(),
        recent_folders: Vec::new(),
        use_download_archive: false,
        post_queue_action: PostQueueAction::None,
        allow_power_action_on_failure: false,
        smart_download_enabled: smart_enabled,
        preferred_audio_lang: "ar".to_string(),
        preferred_sub_langs: "ar, en".to_string(),
        preferred_subs_mode: SubsMode::Srt,
        preferred_subs_auto: true,
        sponsorblock_mode: SponsorBlockMode::Off,
        sponsorblock_categories: vec!["sponsor".to_string()],
        embed_metadata: true,
        embed_chapters: true,
        embed_thumbnail: true,
        create_playlist_subfolder: true,
        number_playlist_files: true,
        minimize_to_tray: true,
        start_with_windows: false,
        auto_check_app_updates: true,
        skip_update_download_on_metered: true,
        clipboard_watch_enabled: false,
        clipboard_quiet_mode: false,
        taskbar_numeric_overlay_enabled: true,
        notifications_enabled: true,
        notification_privacy_mode: false,
        global_hotkey_enabled: false,
        global_hotkey_chord: "Ctrl+Shift+Y".to_string(),
        jump_list_enabled: true,
        pinned_taskbar_task_id: None,
        completed_downloads_count: 0,
        community_prompt_dismissed: false,
        update_snoozed_until_ms: None,
        last_seen_whats_new_version: None,
        extension_enabled: true,
        portable_native_host_connected: false,
        last_extension_dir: None,
    }
}

fn empty_tools() -> ToolPaths {
    ToolPaths {
        tools_dir: None,
        yt_dlp: None,
        bundled_yt_dlp: None,
        ffmpeg: None,
        ffprobe: None,
        quickjs: None,
    }
}

fn extract_output_arg(args: &[String]) -> String {
    let idx = args
        .iter()
        .position(|a| a == "-o")
        .expect("yt-dlp args must include -o");
    args[idx + 1].clone()
}

#[test]
fn rf14_auto_clean_temp_controls_failed_stage_retention() {
    let base = std::env::temp_dir().join(format!("rf14_clean_{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir_all(&base).unwrap();

    let attempt_id = "att123456789";
    let stage = attempt_stage_dir(&base, attempt_id);
    fs::create_dir_all(&stage).unwrap();
    fs::write(stage.join("partial.mp4.part"), b"partial-bytes").unwrap();

    // auto_clean_temp == false preserves failed staging files.
    let kept = cleanup_failed_stage_dir(&base, attempt_id, false).unwrap();
    assert_eq!(kept, 0);
    assert!(stage.exists());
    assert!(stage.join("partial.mp4.part").exists());

    // auto_clean_temp == true deletes failed staging files.
    let removed = cleanup_failed_stage_dir(&base, attempt_id, true).unwrap();
    assert_eq!(removed, 1);
    assert!(!stage.exists());

    // Explicit cancel cleanup always deletes regardless of toggle.
    let stage2 = attempt_stage_dir(&base, "att987654321");
    fs::create_dir_all(&stage2).unwrap();
    fs::write(stage2.join("temp.ytdl"), b"meta").unwrap();
    let cancel_removed = cleanup_stage_dir(&base, "att987654321").unwrap();
    assert_eq!(cancel_removed, 1);
    assert!(!stage2.exists());

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn rf14_filename_template_override_and_settings_fallback() {
    let tools = empty_tools();
    let stage = PathBuf::from(r"D:\rf14_stage");

    // 1. Task-level override wins over settings template.
    let mut override_opts = DownloadOptions::default();
    override_opts.filename_template = Some("{title}_{id}".to_string());
    let args_override = build_ytdlp_args(&YtdlpRunOptions {
        url: "https://example.com/watch?v=abc",
        format: DownloadFormat::Mp4,
        quality_override: Some("720"),
        stage_dir: &stage,
        tools: &tools,
        rate_limit_bps: None,
        archive_path: None,
        proxy_url: None,
        socket_timeout: 30,
        retries: 3,
        download_options: &override_opts,
        filename_template: Some("{uploader} - {title}"),
    });
    let out_override = extract_output_arg(&args_override);
    assert!(
        out_override.ends_with("%(title).120B_%(id)s.%(ext)s"),
        "unexpected override template: {out_override}"
    );

    // 2. When task-level override is None, fall back to settings template.
    let default_opts = DownloadOptions::default();
    let args_fallback = build_ytdlp_args(&YtdlpRunOptions {
        url: "https://example.com/watch?v=abc",
        format: DownloadFormat::Mp4,
        quality_override: Some("720"),
        stage_dir: &stage,
        tools: &tools,
        rate_limit_bps: None,
        archive_path: None,
        proxy_url: None,
        socket_timeout: 30,
        retries: 3,
        download_options: &default_opts,
        filename_template: Some("{uploader} - {title}"),
    });
    let out_fallback = extract_output_arg(&args_fallback);
    assert!(
        out_fallback.ends_with("%(uploader).60B - %(title).120B.%(ext)s"),
        "unexpected fallback template: {out_fallback}"
    );

    // 3. Traversal markers and path separators are stripped so template stays inside stage_dir.
    let mut evil_opts = DownloadOptions::default();
    evil_opts.filename_template = Some(r"..\..\escape/{title}".to_string());
    let args_evil = build_ytdlp_args(&YtdlpRunOptions {
        url: "https://example.com/watch?v=abc",
        format: DownloadFormat::Mp4,
        quality_override: Some("720"),
        stage_dir: &stage,
        tools: &tools,
        rate_limit_bps: None,
        archive_path: None,
        proxy_url: None,
        socket_timeout: 30,
        retries: 3,
        download_options: &evil_opts,
        filename_template: Some("{title}"),
    });
    let out_evil = extract_output_arg(&args_evil);
    let rel = PathBuf::from(&out_evil)
        .strip_prefix(&stage)
        .expect("output template must remain inside stage_dir")
        .to_string_lossy()
        .to_string();
    assert!(!rel.contains(".."));
    assert!(!rel.contains('/'));
    assert!(!rel.contains('\\'));
    assert!(rel.contains("%(title).120B"));
}

#[test]
fn rf14_smart_defaults_apply_only_when_enabled_and_respect_overrides() {
    // Enabled: populates all saved defaults when request leaves options at defaults.
    let smart_on = sample_settings(true);
    let mut opts = DownloadOptions::default();
    apply_smart_defaults(&mut opts, &smart_on, false, false);
    assert_eq!(opts.audio_lang.as_deref(), Some("ar"));
    assert_eq!(opts.subs_mode, SubsMode::Srt);
    assert_eq!(opts.subs_langs, vec!["ar".to_string(), "en".to_string()]);
    assert!(opts.subs_auto);
    assert!(opts.embed_metadata);
    assert!(opts.embed_chapters);
    assert!(opts.embed_thumbnail);

    // Enabled + explicit request values: preserves explicit subs_mode/subs_langs.
    let mut explicit = DownloadOptions {
        subs_mode: SubsMode::Embed,
        subs_langs: vec!["fr".to_string()],
        ..DownloadOptions::default()
    };
    apply_smart_defaults(&mut explicit, &smart_on, true, true);
    assert_eq!(explicit.subs_mode, SubsMode::Embed);
    assert_eq!(explicit.subs_langs, vec!["fr".to_string()]);
    assert!(!explicit.subs_auto);
    assert!(explicit.embed_metadata);

    // Disabled: leaves DownloadOptions completely untouched.
    let smart_off = sample_settings(false);
    let mut untouched = DownloadOptions::default();
    apply_smart_defaults(&mut untouched, &smart_off, false, false);
    assert_eq!(untouched, DownloadOptions::default());
}

#[test]
fn rf14_tools_output_with_spawn_lock_does_not_leak_pipes_into_job_children() {
    let sys_root = PathBuf::from(std::env::var("SystemRoot").unwrap());
    let ping_exe = sys_root.join("System32").join("ping.exe");
    let ping_args: Vec<String> = ["-n", "30", "127.0.0.1"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    // A fast system exe stands in for yt-dlp to exercise tools::verify_quickjs_with_ytdlp
    // (which calls job::output_with_spawn_lock) concurrently with spawn_in_job.
    let probe_exe = sys_root.join("System32").join("hostname.exe");
    let dummy_qjs = std::env::temp_dir().join(format!("rf14_qjs_{}.bin", uuid::Uuid::new_v4().simple()));
    fs::write(&dummy_qjs, b"qjs").unwrap();

    const ROUNDS: usize = 25;
    let mut slowest = Duration::ZERO;
    for round in 0..ROUNDS {
        let barrier = Arc::new(Barrier::new(2));
        let b_probe = Arc::clone(&barrier);
        let p_exe = probe_exe.clone();
        let q_path = dummy_qjs.clone();
        let probe_thread = thread::spawn(move || {
            b_probe.wait();
            verify_quickjs_with_ytdlp(&Some(p_exe), &Some(q_path))
        });

        let job = JobHandle::new().unwrap();
        barrier.wait();
        let mut child = spawn_in_job(&job, &ping_exe, &ping_args, &[], None).unwrap();

        let (tx, rx) = std::sync::mpsc::channel();
        let started = Instant::now();
        job.terminate().unwrap();
        thread::spawn(move || {
            let mut sink = Vec::new();
            let _ = child.stdout.read_to_end(&mut sink);
            let _ = child.stderr.read_to_end(&mut sink);
            let _ = child.wait();
            let _ = tx.send(());
        });

        let closed = rx.recv_timeout(Duration::from_secs(2));
        let elapsed = started.elapsed();
        let _ = probe_thread.join().unwrap();

        assert!(
            closed.is_ok(),
            "round {round}: cancelled job child pipes hung past 2s ({elapsed:?})"
        );
        slowest = slowest.max(elapsed);
    }

    let _ = fs::remove_file(&dummy_qjs);
    println!("rounds={ROUNDS} slowest_cancel_ms={}", slowest.as_millis());
}
