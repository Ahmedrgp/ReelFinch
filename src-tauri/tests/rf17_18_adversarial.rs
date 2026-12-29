use reelfinch_lib::app_updater::{
    clamp_snooze_until, evaluate_whats_new_on_launch, get_compiled_whats_new, is_update_snoozed,
    select_core_or_full_package, sha256_hex, should_auto_show_update_dialog, CoreFullFallbacks,
    CoreToolsRequirements, CoreUpdateManifest, FullPackageRef, WhatsNewDecision, APP_VERSION,
    UPDATE_SNOOZE_MS,
};
use reelfinch_lib::models::{PersistedSettings, SettingsPatch};
use reelfinch_lib::store::{now_ms, AppStore, SETTINGS_VERSION};
use reelfinch_lib::tools::ToolPaths;
use reelfinch_lib::update_tx::{
    apply_staged_core_update, check_free_space_against, recover_interrupted_tx,
    stage_core_zip_verified, take_rollback_notice, validate_core_rel_path, write_health_ok_signal,
    CoreManifestFileEntry, CorePackageManifest, RecoveryOutcome, TouchedFileRecord,
    UpdateTxJournal, BACKUP_DIR_NAME, CORE_MANIFEST_FILE, HEALTH_OK_FILE, MAX_CORE_PACKAGE_BYTES,
    TX_JOURNAL_FILE,
};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("{prefix}_{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn build_core_zip(zip_path: &Path, version: &str, files: &[(&str, &[u8])]) -> CorePackageManifest {
    let f = File::create(zip_path).expect("create core zip");
    let mut zw = ZipWriter::new(f);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut manifest_files = Vec::new();
    for (rel, bytes) in files {
        zw.start_file(*rel, opts).expect("start zip entry");
        zw.write_all(bytes).expect("write zip entry");
        manifest_files.push(CoreManifestFileEntry {
            path: rel.to_string(),
            sha256: sha256_hex(bytes),
            size_bytes: bytes.len() as u64,
        });
    }
    let manifest = CorePackageManifest {
        schema: 1,
        version: version.to_string(),
        files: manifest_files,
    };
    let m_json = serde_json::to_vec_pretty(&manifest).expect("serialize core manifest");
    zw.start_file(CORE_MANIFEST_FILE, opts).expect("start manifest entry");
    zw.write_all(&m_json).expect("write manifest entry");
    zw.finish().expect("finish zip");
    manifest
}

fn run_pnpm(args: &[&str], envs: &[(&str, &str)]) -> (bool, String) {
    let program = if cfg!(windows) { "pnpm.cmd" } else { "pnpm" };
    let mut cmd = Command::new(program);
    cmd.current_dir(repo_root()).args(args);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let out = cmd.output().expect("spawn pnpm");
    (
        out.status.success(),
        format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

#[test]
fn rf17_strict_allow_list_accepts_app_files_and_rejects_data_tools_and_traversal() {
    for good in [
        "reelfinch.exe",
        "rf_updater.exe",
        "rf_portable_updater.exe",
        "rf_manifest.json",
        "LICENSE",
        "NOTICE",
        "THIRD_PARTY_NOTICES.md",
        "browser_extension/manifest.json",
        "browser_extension/icons/icon16.png",
        r"browser_extension\popup.js",
    ] {
        assert!(
            validate_core_rel_path(good).is_ok(),
            "expected allow-list to accept '{good}'"
        );
    }

    for bad in [
        "",
        "settings.json",
        "queue.json",
        "history.json",
        "archive.txt",
        "data/settings.json",
        "downloads/video.mp4",
        "binaries/ffmpeg.exe",
        "portable.marker",
        "README_PORTABLE.txt",
        "../evil.exe",
        "browser_extension/../secret.json",
        r"C:\Windows\System32\cmd.exe",
        "/etc/passwd",
        r"\\server\share\evil.exe",
        "sub/rf_updater.exe",
        "sub/rf_manifest.json",
        "reelfinch.exe:stream",
        "rf_.exe",
        "rf_.json",
        "bad\0name.exe",
    ] {
        assert!(
            validate_core_rel_path(bad).is_err(),
            "expected allow-list to reject '{bad}'"
        );
    }
}

#[test]
fn rf17_stage_core_zip_rejects_disallowed_tampered_and_low_space() {
    let tmp = TempDirGuard::new("rf17_stage");
    let stage = tmp.path().join("stage");

    // 1. Disallowed entry (settings.json) rejects whole package before writing anything.
    let bad_zip = tmp.path().join("bad_entry.zip");
    build_core_zip(
        &bad_zip,
        "1.0.2",
        &[
            ("reelfinch.exe", b"new_exe"),
            ("settings.json", b"{\"evil\":true}"),
        ],
    );
    assert!(stage_core_zip_verified(&bad_zip, &stage, tmp.path()).is_err());
    assert!(!stage.exists(), "staging must not be written when allow-list fails");

    // 2. Tampered file hash inside rf_manifest.json rejects cleanly.
    let tamper_zip = tmp.path().join("tampered_manifest.zip");
    {
        let f = File::create(&tamper_zip).expect("create tamper zip");
        let mut zw = ZipWriter::new(f);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zw.start_file("reelfinch.exe", opts).unwrap();
        zw.write_all(b"tampered_bytes").unwrap();
        let manifest = CorePackageManifest {
            schema: 1,
            version: "1.0.2".to_string(),
            files: vec![CoreManifestFileEntry {
                path: "reelfinch.exe".to_string(),
                sha256: sha256_hex(b"expected_bytes"),
                size_bytes: b"tampered_bytes".len() as u64,
            }],
        };
        zw.start_file(CORE_MANIFEST_FILE, opts).unwrap();
        zw.write_all(&serde_json::to_vec(&manifest).unwrap()).unwrap();
        zw.finish().unwrap();
    }
    assert!(stage_core_zip_verified(&tamper_zip, &stage, tmp.path()).is_err());

    // 3. Low disk space check rejects before touching any file.
    assert!(check_free_space_against(500, 1000).is_err());
    assert!(check_free_space_against(3000, 3000).is_ok());

    // 4. Valid core ZIP stages cleanly.
    let good_zip = tmp.path().join("good.zip");
    build_core_zip(
        &good_zip,
        "1.0.2",
        &[
            ("reelfinch.exe", b"v102_exe"),
            ("rf_updater.exe", b"v102_updater"),
            ("browser_extension/manifest.json", b"{\"version\":\"1.0.2\"}"),
        ],
    );
    let (m, count, bytes) = stage_core_zip_verified(&good_zip, &stage, tmp.path()).expect("valid stage");
    assert_eq!(m.version, "1.0.2");
    assert_eq!(count, 4);
    assert!(bytes > 0);
}

#[test]
fn rf17_swap_preserves_user_data_removes_retired_files_and_rolls_back_all_states() {
    let tmp = TempDirGuard::new("rf17_tx");
    let app_dir = tmp.path().join("app");
    let data_dir = app_dir.join("data");
    let dl_dir = app_dir.join("downloads");
    fs::create_dir_all(&data_dir).unwrap();
    fs::create_dir_all(&dl_dir).unwrap();

    // Shared Installed-layout user data right beside reelfinch.exe AND Portable layout under data/.
    let settings_bytes = b"{\"version\":1,\"language\":\"ar\"}".to_vec();
    let queue_bytes = b"{\"tasks\":[1,2]}".to_vec();
    let history_bytes = b"{\"entries\":[3]}".to_vec();
    let archive_bytes = b"youtube abc123\n".to_vec();
    let video_bytes = b"real_user_video_payload".to_vec();

    fs::write(app_dir.join("settings.json"), &settings_bytes).unwrap();
    fs::write(app_dir.join("queue.json"), &queue_bytes).unwrap();
    fs::write(app_dir.join("history.json"), &history_bytes).unwrap();
    fs::write(app_dir.join("archive.txt"), &archive_bytes).unwrap();
    fs::write(dl_dir.join("clip.mp4"), &video_bytes).unwrap();
    fs::write(app_dir.join("reelfinch.exe"), b"v101_exe").unwrap();
    fs::write(app_dir.join("rf_retired_tool.exe"), b"old_retired").unwrap();
    fs::write(app_dir.join("rf_updater.exe"), b"v101_updater").unwrap();

    let old_manifest = CorePackageManifest {
        schema: 1,
        version: "1.0.1".to_string(),
        files: vec![
            CoreManifestFileEntry {
                path: "reelfinch.exe".to_string(),
                sha256: sha256_hex(b"v101_exe"),
                size_bytes: b"v101_exe".len() as u64,
            },
            CoreManifestFileEntry {
                path: "rf_updater.exe".to_string(),
                sha256: sha256_hex(b"v101_updater"),
                size_bytes: b"v101_updater".len() as u64,
            },
            CoreManifestFileEntry {
                path: "rf_retired_tool.exe".to_string(),
                sha256: sha256_hex(b"old_retired"),
                size_bytes: b"old_retired".len() as u64,
            },
        ],
    };
    fs::write(
        app_dir.join(CORE_MANIFEST_FILE),
        serde_json::to_vec_pretty(&old_manifest).unwrap(),
    )
    .unwrap();

    let zip_102 = tmp.path().join("core_102.zip");
    build_core_zip(
        &zip_102,
        "1.0.2",
        &[
            ("reelfinch.exe", b"v102_exe"),
            ("rf_updater.exe", b"v102_updater"),
            ("browser_extension/manifest.json", b"{\"version\":\"1.0.2\"}"),
        ],
    );
    let stage = tmp.path().join("stage_102");
    stage_core_zip_verified(&zip_102, &stage, &app_dir).unwrap();

    // 1. Mid-swap failure after 1 file leaves old reelfinch.exe, retired file, and user data intact.
    assert!(apply_staged_core_update(&stage, &app_dir, "installed", "1.0.1", Some(1), true).is_err());
    assert_eq!(fs::read(app_dir.join("reelfinch.exe")).unwrap(), b"v101_exe");
    assert_eq!(fs::read(app_dir.join("rf_retired_tool.exe")).unwrap(), b"old_retired");
    assert!(!app_dir.join("browser_extension/manifest.json").exists());
    assert_eq!(fs::read(app_dir.join("settings.json")).unwrap(), settings_bytes);
    assert!(!app_dir.join(TX_JOURNAL_FILE).exists());
    assert!(!app_dir.join(BACKUP_DIR_NAME).exists());

    // 2. Simulated interrupted journal in every active swap state recovers completely.
    for state in ["staging", "swapping", "verifying", "rolling_back"] {
        let bak_dir = app_dir.join(BACKUP_DIR_NAME);
        fs::create_dir_all(&bak_dir).unwrap();
        fs::write(bak_dir.join("reelfinch.exe"), b"v101_exe").unwrap();
        fs::write(app_dir.join("reelfinch.exe"), b"HALF_WRITTEN").unwrap();
        let j = UpdateTxJournal {
            state: state.to_string(),
            from_version: "1.0.1".to_string(),
            to_version: "1.0.2".to_string(),
            package_kind: "installed".to_string(),
            backup_dir: BACKUP_DIR_NAME.to_string(),
            staging_dir: None,
            touched_files: vec![TouchedFileRecord {
                rel_path: "reelfinch.exe".to_string(),
                had_backup: true,
                backup_rel: Some("reelfinch.exe".to_string()),
                old_sha256: Some(sha256_hex(b"v101_exe")),
            }],
            restore_errors: Vec::new(),
            updated_at_ms: now_ms(),
        };
        fs::write(
            app_dir.join(TX_JOURNAL_FILE),
            serde_json::to_vec_pretty(&j).unwrap(),
        )
        .unwrap();
        let outcome = recover_interrupted_tx(&app_dir).unwrap();
        assert!(
            matches!(outcome, RecoveryOutcome::RolledBack { .. }),
            "state {state} must roll back"
        );
        assert_eq!(fs::read(app_dir.join("reelfinch.exe")).unwrap(), b"v101_exe");
        assert!(!bak_dir.exists());
        assert!(!app_dir.join(TX_JOURNAL_FILE).exists());
        let _ = take_rollback_notice(&app_dir);
    }

    // 3. Deferred-commit swap removes retired file, keeps backup until health-ok, and leaves user data byte-identical!
    let (_m, _cnt) = apply_staged_core_update(&stage, &app_dir, "installed", "1.0.1", None, true).unwrap();
    assert_eq!(fs::read(app_dir.join("reelfinch.exe")).unwrap(), b"v102_exe");
    assert!(!app_dir.join("rf_retired_tool.exe").exists(), "retired file must be removed");
    assert!(app_dir.join(BACKUP_DIR_NAME).exists(), "backup MUST remain until health-ok signal");
    assert_eq!(fs::read(app_dir.join("settings.json")).unwrap(), settings_bytes);
    assert_eq!(fs::read(app_dir.join("queue.json")).unwrap(), queue_bytes);
    assert_eq!(fs::read(app_dir.join("history.json")).unwrap(), history_bytes);
    assert_eq!(fs::read(app_dir.join("archive.txt")).unwrap(), archive_bytes);
    assert_eq!(fs::read(dl_dir.join("clip.mp4")).unwrap(), video_bytes);

    // Without health-ok, startup recovery keeps backup intact (no false rollback!).
    assert!(matches!(
        recover_interrupted_tx(&app_dir).unwrap(),
        RecoveryOutcome::PendingHealthCheck { .. }
    ));
    assert!(app_dir.join(BACKUP_DIR_NAME).exists());

    // After health-ok matches 1.0.2, commit removes backup and journal cleanly.
    write_health_ok_signal(&app_dir, "1.0.2").unwrap();
    let reg_subkey = format!(r"Software\ReelFinchTest\rf17_{}", uuid::Uuid::new_v4().simple());
    std::env::set_var("REELFINCH_TEST_REG_BASE", &reg_subkey);
    let outcome = recover_interrupted_tx(&app_dir).unwrap();
    assert!(matches!(outcome, RecoveryOutcome::Committed { .. }));
    assert!(!app_dir.join(BACKUP_DIR_NAME).exists());
    assert!(!app_dir.join(TX_JOURNAL_FILE).exists());
    assert!(!app_dir.join(HEALTH_OK_FILE).exists());
    let _ = reelfinch_lib::win_integration::hkcu_delete_tree(&reg_subkey);
    std::env::remove_var("REELFINCH_TEST_REG_BASE");
}

#[test]
fn rf17_core_vs_full_package_fallback_and_flexible_notes_schema() {
    let tmp = TempDirGuard::new("rf17_fallback");
    let exe_dir = tmp.path().join("app");
    let bin_dir = exe_dir.join("binaries");
    fs::create_dir_all(&bin_dir).unwrap();

    let ff = b"ffmpeg_bytes_v91";
    let fp = b"ffprobe_bytes_v91";
    let qj = b"qjs_bytes_v019";
    fs::write(bin_dir.join("ffmpeg.exe"), ff).unwrap();
    fs::write(bin_dir.join("ffprobe.exe"), fp).unwrap();
    fs::write(bin_dir.join("qjs.exe"), qj).unwrap();

    let manifest = CoreUpdateManifest {
        schema: 1,
        version: "1.0.2".to_string(),
        package_kind: "core".to_string(),
        arch: "x86_64".to_string(),
        url: "https://example.com/ReelFinch_1.0.2_x64-core.zip".to_string(),
        size_bytes: 6_300_000,
        sha256: "a".repeat(64),
        signature: "sig".to_string(),
        min_compatible_data_version: Some(1),
        min_updater_version: Some("1.0.1".to_string()),
        tools: CoreToolsRequirements {
            ffmpeg_exe: sha256_hex(ff),
            ffprobe_exe: sha256_hex(fp),
            qjs_exe: sha256_hex(qj),
            yt_dlp_min_version: "2026.12.12".to_string(),
        },
        full: CoreFullFallbacks {
            installer: FullPackageRef {
                url: "https://example.com/ReelFinch_1.0.2_x64-setup.exe".to_string(),
                size_bytes: 92_000_000,
                sha256: "b".repeat(64),
                signature: "sig_inst".to_string(),
            },
            portable: FullPackageRef {
                url: "https://example.com/ReelFinch_1.0.2_x64-portable.zip".to_string(),
                size_bytes: 112_000_000,
                sha256: "c".repeat(64),
                signature: "sig_port".to_string(),
            },
        },
        notes: None,
        notes_en: Some("Fixes updater.".to_string()),
        notes_ar: Some("يصلح التحديث.".to_string()),
    };

    let empty_tools = ToolPaths {
        tools_dir: None,
        yt_dlp: None,
        bundled_yt_dlp: None,
        ffmpeg: None,
        ffprobe: None,
        quickjs: None,
    };

    // Matching tools -> selects lightweight core package (~6.3 MB).
    let sel_core = select_core_or_full_package(&manifest, "installed", &exe_dir, &empty_tools, Some("2026.12.12")).unwrap();
    assert_eq!(sel_core.selected_kind, "core");
    assert_eq!(sel_core.size_bytes, 6_300_000);
    assert!(sel_core.fallback_reason.is_none());

    // Modified ffmpeg.exe -> automatic fallback to full installer (92 MB) or portable (112 MB).
    fs::write(bin_dir.join("ffmpeg.exe"), b"modified_ffmpeg").unwrap();
    let sel_inst = select_core_or_full_package(&manifest, "installed", &exe_dir, &empty_tools, Some("2026.12.12")).unwrap();
    assert_eq!(sel_inst.selected_kind, "installer");
    assert_eq!(sel_inst.size_bytes, 92_000_000);
    assert_eq!(sel_inst.fallback_reason.as_deref(), Some("tool_hash_mismatch:ffmpeg.exe"));

    let sel_port = select_core_or_full_package(&manifest, "portable", &exe_dir, &empty_tools, Some("2026.12.12")).unwrap();
    assert_eq!(sel_port.selected_kind, "portable");
    assert_eq!(sel_port.size_bytes, 112_000_000);

    // Core > 8 MB must be rejected.
    fs::write(bin_dir.join("ffmpeg.exe"), ff).unwrap();
    let mut oversized = manifest.clone();
    oversized.size_bytes = MAX_CORE_PACKAGE_BYTES + 1;
    assert!(select_core_or_full_package(&oversized, "installed", &exe_dir, &empty_tools, Some("2026.12.12")).is_err());

    // Flexible notes deserialization: both array and string parse cleanly.
    let json_arr = serde_json::json!({
        "schema": 1, "version": "1.0.2", "package_kind": "core", "arch": "x86_64",
        "url": "https://example.com/c.zip", "size_bytes": 1000,
        "sha256": "a".repeat(64), "signature": "sig",
        "tools": { "ffmpeg.exe": "", "ffprobe.exe": "", "qjs.exe": "", "yt_dlp_min_version": "" },
        "full": {
            "installer": { "url": "https://example.com/i.exe", "size_bytes": 1000, "sha256": "b".repeat(64), "signature": "s" },
            "portable": { "url": "https://example.com/p.zip", "size_bytes": 1000, "sha256": "c".repeat(64), "signature": "s" }
        },
        "notes_en": ["Line 1", "Line 2"],
        "notes_ar": ["سطر 1", "سطر 2"]
    });
    let parsed: CoreUpdateManifest = serde_json::from_value(json_arr).unwrap();
    assert_eq!(parsed.notes_en.as_deref(), Some("Line 1\nLine 2"));
    assert_eq!(parsed.notes_ar.as_deref(), Some("سطر 1\nسطر 2"));
}

#[test]
fn rf17_helper_rolls_back_crashing_app_and_preserves_backup_on_clean_exit() {
    let updater_exe = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("debug")
        .join("rf_updater.exe");
    if !updater_exe.is_file() {
        eprintln!("rf_updater.exe not yet built; build bins first to exercise full process test");
        return;
    }

    let tmp = TempDirGuard::new("rf17_helper_proc");
    let key_base = tmp.path().join("ephem.key");
    let pub_path = tmp.path().join("ephem.key.pub");
    let pw = "rf17_ephem_pw";
    let (ok_gen, gen_out) = run_pnpm(
        &[
            "tauri",
            "signer",
            "generate",
            "--ci",
            "-f",
            "-w",
            &key_base.to_string_lossy(),
            "-p",
            pw,
        ],
        &[],
    );
    assert!(ok_gen, "keygen failed:\n{gen_out}");

    // Use cmd.exe wrappers as fake v1.0.1 / crashing v1.0.2 / clean-exit v1.0.2 binaries (zero rebuild cost!).
    let crash_bat = tmp.path().join("crash.bat");
    fs::write(&crash_bat, "@echo off\r\nexit /b 1\r\n").unwrap();
    let app_dir = tmp.path().join("app_crash");
    fs::create_dir_all(&app_dir).unwrap();
    let old_exe_bytes = b"ORIGINAL_V101_BYTES".to_vec();
    fs::write(app_dir.join("reelfinch.exe"), &old_exe_bytes).unwrap();
    fs::write(app_dir.join("settings.json"), b"{\"keep\":1}").unwrap();

    // Case 1: Crashing launch (exit 1 before health-ok) -> helper rolls back automatically!
    let crash_pkg = tmp.path().join("crash_core.zip");
    build_core_zip(
        &crash_pkg,
        "1.0.2",
        &[("reelfinch.exe", b"CRASHING_V102_BYTES")],
    );
    let crash_sha = sha256_hex(&fs::read(&crash_pkg).unwrap());
    let crash_size = fs::metadata(&crash_pkg).unwrap().len();
    let (ok_sign, sign_out) = run_pnpm(
        &["tauri", "signer", "sign", "-f", &key_base.to_string_lossy(), &crash_pkg.to_string_lossy()],
        &[("TAURI_SIGNING_PRIVATE_KEY_PASSWORD", pw)],
    );
    assert!(ok_sign, "sign failed:\n{sign_out}");
    let crash_sig_path = tmp.path().join("crash_core.zip.sig");

    let stage_crash = tmp.path().join("stage_crash");
    stage_core_zip_verified(&crash_pkg, &stage_crash, &app_dir).unwrap();

    let out_crash = Command::new(&updater_exe)
        .env("REELFINCH_UPDATER_SUPPRESS_UI", "1")
        .args([
            "--apply",
            "--package",
            &crash_pkg.to_string_lossy(),
            "--expected-sig",
            &crash_sig_path.to_string_lossy(),
            "--pubkey",
            &pub_path.to_string_lossy(),
            "--expected-sha256",
            &crash_sha,
            "--expected-size",
            &crash_size.to_string(),
            "--staging",
            &stage_crash.to_string_lossy(),
            "--target",
            &app_dir.to_string_lossy(),
            "--mode",
            "portable",
            "--from-version",
            "1.0.1",
            "--to-version",
            "1.0.2",
            "--relaunch",
            &crash_bat.to_string_lossy(),
            "--health-timeout-secs",
            "5",
        ])
        .output()
        .expect("run rf_updater crash test");
    assert!(
        !out_crash.status.success(),
        "helper must report failure when relaunched app crashes"
    );
    assert_eq!(
        fs::read(app_dir.join("reelfinch.exe")).unwrap(),
        old_exe_bytes,
        "crashing v1.0.2 must roll back to v1.0.1 bytes"
    );
    assert_eq!(fs::read(app_dir.join("settings.json")).unwrap(), b"{\"keep\":1}");
    let notice = take_rollback_notice(&app_dir).expect("rollback notice marker written");
    assert_eq!(notice.restored_version, "1.0.1");
    assert_eq!(notice.failed_version, "1.0.2");

    // Case 2: Clean user exit (exit 0 before health-ok) -> must NOT falsely roll back!
    let clean_bat = tmp.path().join("clean_exit.bat");
    fs::write(&clean_bat, "@echo off\r\nexit /b 0\r\n").unwrap();
    let app_clean = tmp.path().join("app_clean");
    fs::create_dir_all(&app_clean).unwrap();
    fs::write(app_clean.join("reelfinch.exe"), &old_exe_bytes).unwrap();
    let stage_clean = tmp.path().join("stage_clean");
    stage_core_zip_verified(&crash_pkg, &stage_clean, &app_clean).unwrap();

    let out_clean = Command::new(&updater_exe)
        .env("REELFINCH_UPDATER_SUPPRESS_UI", "1")
        .args([
            "--apply",
            "--package",
            &crash_pkg.to_string_lossy(),
            "--expected-sig",
            &crash_sig_path.to_string_lossy(),
            "--pubkey",
            &pub_path.to_string_lossy(),
            "--expected-sha256",
            &crash_sha,
            "--expected-size",
            &crash_size.to_string(),
            "--staging",
            &stage_clean.to_string_lossy(),
            "--target",
            &app_clean.to_string_lossy(),
            "--mode",
            "portable",
            "--from-version",
            "1.0.1",
            "--to-version",
            "1.0.2",
            "--relaunch",
            &clean_bat.to_string_lossy(),
            "--health-timeout-secs",
            "5",
        ])
        .output()
        .expect("run rf_updater clean exit test");
    assert!(out_clean.status.success(), "clean exit before health must not fail");
    assert_eq!(
        fs::read(app_clean.join("reelfinch.exe")).unwrap(),
        b"CRASHING_V102_BYTES",
        "clean exit must NOT falsely roll back"
    );
    assert!(app_clean.join(BACKUP_DIR_NAME).exists(), "backup must stay until healthy launch");
}

#[test]
fn rf18_snooze_clock_skew_metered_guard_whats_new_and_settings_compat() {
    let t0: u64 = 1_767_000_000_000;
    let snoozed_until = t0 + UPDATE_SNOOZE_MS;

    // 1. Controlled-clock 7-day snooze.
    let at_6d_23h = t0 + UPDATE_SNOOZE_MS - (60 * 60 * 1000);
    assert!(is_update_snoozed(Some(snoozed_until), at_6d_23h));
    assert!(!should_auto_show_update_dialog(true, true, true, false, true, false, false, Some(snoozed_until), at_6d_23h));

    let after_7d = t0 + UPDATE_SNOOZE_MS + 1;
    assert!(!is_update_snoozed(Some(snoozed_until), after_7d));
    assert!(should_auto_show_update_dialog(true, true, true, false, true, false, false, Some(snoozed_until), after_7d));

    // Clock moved backward so saved time is 30 days ahead -> clamped to now + 7 days!
    let way_future = t0 + (30 * 24 * 60 * 60 * 1000);
    assert_eq!(clamp_snooze_until(Some(way_future), t0), Some(t0 + UPDATE_SNOOZE_MS));

    // 2. Metered guard + window/modal/fullscreen gates.
    assert!(!should_auto_show_update_dialog(true, true, true, true, true, false, false, None, t0));
    assert!(should_auto_show_update_dialog(true, true, false, true, true, false, false, None, t0));
    assert!(!should_auto_show_update_dialog(true, true, true, false, false, false, false, None, t0));
    assert!(!should_auto_show_update_dialog(true, true, true, false, true, true, false, None, t0));
    assert!(!should_auto_show_update_dialog(true, true, true, false, true, false, true, None, t0));
    assert!(!should_auto_show_update_dialog(true, false, true, false, true, false, false, None, t0));

    // 3. What's New state machine.
    assert_eq!(evaluate_whats_new_on_launch(None, "1.0.1", true, false, false), WhatsNewDecision::SeedOnly);
    assert_eq!(evaluate_whats_new_on_launch(Some("1.0.0"), "1.0.1", false, true, false), WhatsNewDecision::Suppress);
    assert_eq!(evaluate_whats_new_on_launch(Some("1.0.1"), "1.0.1", false, false, false), WhatsNewDecision::AlreadySeen);
    assert_eq!(evaluate_whats_new_on_launch(Some("1.0.0"), "1.0.1", false, false, true), WhatsNewDecision::DeferUntilShown);
    assert_eq!(evaluate_whats_new_on_launch(Some("1.0.0"), "1.0.1", false, false, false), WhatsNewDecision::ShowNow);

    // Offline-compiled release notes match APP_VERSION.
    let wn = get_compiled_whats_new();
    assert_eq!(wn.version, APP_VERSION);
    assert!(!wn.notes_en.is_empty());
    assert!(!wn.notes_ar.is_empty());

    // 4. Settings persistence & v1.0.0 backward compatibility.
    assert_eq!(SETTINGS_VERSION, 1);
    let legacy_json = r#"{"version":1,"language":"en","default_dir":"D:\\Downloads"}"#;
    let parsed: PersistedSettings = serde_json::from_str(legacy_json).expect("v1.0.0 settings load");
    assert_eq!(parsed.update_snoozed_until_ms, None);
    assert_eq!(parsed.last_seen_whats_new_version, None);

    let tmp = TempDirGuard::new("rf18_settings");
    let store = AppStore::open_at(tmp.path().to_path_buf()).unwrap();
    let snooze_ts = now_ms() + UPDATE_SNOOZE_MS;
    let updated = store
        .update_settings(SettingsPatch {
            update_snoozed_until_ms: Some(snooze_ts),
            last_seen_whats_new_version: Some("1.0.1".to_string()),
            ..SettingsPatch::default()
        })
        .unwrap();
    assert_eq!(updated.last_seen_whats_new_version.as_deref(), Some("1.0.1"));
    assert!(updated.update_snoozed_until_ms.is_some());

    // Reopen store to confirm persistence across restart.
    let reopened = AppStore::open_at(tmp.path().to_path_buf()).unwrap();
    let reloaded = reopened.load_settings().unwrap();
    assert_eq!(reloaded.last_seen_whats_new_version.as_deref(), Some("1.0.1"));
    assert!(reloaded.update_snoozed_until_ms.is_some());

    // Confirm written settings.json remains readable by a v1.0.0-style subset schema.
    #[derive(serde::Deserialize)]
    struct LegacySubset {
        version: u32,
        language: String,
    }
    let disk_raw = fs::read_to_string(&store.settings_path).unwrap();
    let legacy_read: LegacySubset = serde_json::from_str(&disk_raw).unwrap();
    assert_eq!(legacy_read.version, 1);
    assert_eq!(legacy_read.language, "ar");
}

#[test]
fn rf18_ui_hygiene_copy_and_settings_cleanup() {
    let root = repo_root();
    for rel in [
        "src/components/UpdateDialog.tsx",
        "src/components/WhatsNewDialog.tsx",
        "src/i18n.ts",
        "src/index.css",
        "src/App.tsx",
        "src-tauri/src/update_tx.rs",
        "src-tauri/src/bin/rf_updater.rs",
    ] {
        let text = fs::read_to_string(root.join(rel)).expect("read file");
        assert!(!text.contains('\u{2013}'), "en-dash forbidden in {rel}");
        assert!(!text.contains('\u{2014}'), "em-dash forbidden in {rel}");
    }

    let app_tsx = fs::read_to_string(root.join("src/App.tsx")).unwrap();
    assert!(!app_tsx.contains("id=\"app-update-status-badge\""), "redundant status pill must be removed");
    assert!(!app_tsx.contains("id=\"app-update-metered-badge\""), "redundant metered pill must be removed");
    assert!(app_tsx.contains("id=\"app-update-version-mode\""), "merged version + mode line must exist");
    assert!(app_tsx.contains("!appUpdate?.is_snoozed"), "sidebar badge must hide during snooze");
}
