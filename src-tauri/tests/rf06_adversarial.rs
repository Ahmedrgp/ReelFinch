use reelfinch_lib::app_updater::{
    apply_portable_zip_with_rollback, download_and_verify_app_update, is_version_newer,
    resolve_app_update_url, validate_manifest_package_kind, AppUpdateManifest,
};
use reelfinch_lib::models::Language;
use reelfinch_lib::portable::{
    check_portable_dir_writable, detect_portable_for_exe, normalize_portable_dir_for_save,
    readonly_dialog_text, resolve_portable_download_dir, PORTABLE_MARKER_FILE,
};
use reelfinch_lib::webview_check::{
    detect_pre_react_language, is_webview2_available, missing_webview2_dialog_text,
    WEBVIEW2_DOWNLOAD_URL,
};
use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

#[test]
fn rf06_portable_isolation_and_drive_letter_resilience() {
    let root = std::env::temp_dir().join(format!("rf06_port_{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir_all(&root).unwrap();

    // Marker detection
    assert!(!detect_portable_for_exe(&root, false));
    assert!(detect_portable_for_exe(&root, true));
    fs::write(root.join(PORTABLE_MARKER_FILE), b"portable").unwrap();
    assert!(detect_portable_for_exe(&root, false));

    // Write probe creates <exe_dir>\data and <exe_dir>\data\webview2
    let ctx = check_portable_dir_writable(&root).unwrap();
    assert!(ctx.data_dir.is_dir());
    assert!(ctx.webview2_dir.is_dir());
    assert_eq!(ctx.data_dir, root.join("data"));
    assert_eq!(ctx.webview2_dir, root.join("data").join("webview2"));

    // Drive letter swap X: -> Y:
    let x_dir = PathBuf::from(r"X:\USB_Stick\ReelFinch");
    let y_dir = PathBuf::from(r"Y:\USB_Stick\ReelFinch");
    let saved = normalize_portable_dir_for_save(r"X:\USB_Stick\ReelFinch\downloads", &x_dir);
    assert_eq!(saved, ".\\downloads");
    let reloaded = resolve_portable_download_dir(&saved, &y_dir);
    assert_eq!(reloaded, r"Y:\USB_Stick\ReelFinch\downloads");

    // Non-existent legacy absolute drive path ending in downloads also re-anchors
    assert_eq!(
        resolve_portable_download_dir(r"Z:\MissingDrive\ReelFinch\downloads", &y_dir),
        r"Y:\USB_Stick\ReelFinch\downloads"
    );

    // Bilingual read-only dialog explicitly warns AppData is NOT used
    let (ar_t, ar_b) = readonly_dialog_text(Language::Ar, &root);
    assert!(ar_t.contains("للقراءة فقط") && ar_b.contains("AppData"));
    let (en_t, en_b) = readonly_dialog_text(Language::En, &root);
    assert!(en_t.contains("Read-Only") && en_b.contains("AppData"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rf06_pre_react_webview2_dialog_and_lang_override() {
    let (ar_t, ar_b) = missing_webview2_dialog_text(Language::Ar);
    assert!(ar_t.contains("WebView2"));
    assert!(ar_b.contains(WEBVIEW2_DOWNLOAD_URL));
    assert!(ar_b.contains("Portable Lite"));

    let (en_t, en_b) = missing_webview2_dialog_text(Language::En);
    assert!(en_t.contains("WebView2 Required"));
    assert!(en_b.contains(WEBVIEW2_DOWNLOAD_URL));
    assert!(en_b.contains("automatically"));

    std::env::set_var("REELFINCH_FORCE_MISSING_WEBVIEW2", "1");
    std::env::set_var("REELFINCH_FORCE_LANG", "ar");
    assert!(!is_webview2_available());
    assert_eq!(detect_pre_react_language(), Language::Ar);
    std::env::set_var("REELFINCH_FORCE_LANG", "en");
    assert_eq!(detect_pre_react_language(), Language::En);
    std::env::remove_var("REELFINCH_FORCE_MISSING_WEBVIEW2");
    std::env::remove_var("REELFINCH_FORCE_LANG");
}

#[test]
fn rf06_app_updater_cross_package_and_loopback_guards() {
    assert!(is_version_newer("1.0.0", "1.0.1"));
    assert!(!is_version_newer("1.0.0", "1.0.0"));
    assert!(!is_version_newer("1.0.1", "1.0.0"));

    // Cross-package manifest rejection
    let inst_m = AppUpdateManifest {
        version: "1.0.1".into(),
        package_kind: "installer".into(),
        arch: "x86_64".into(),
        size_bytes: 1024,
        url: "http://127.0.0.1:9999/ReelFinch_1.0.1_x64-setup.exe".into(),
        sha256: Some("a".repeat(64)),
        signature: Some("sig".into()),
        min_compatible_data_version: Some(1),
        notes: None,
        notes_ar: None,
        notes_en: None,
    };
    let port_m = AppUpdateManifest {
        version: "1.0.1".into(),
        package_kind: "portable".into(),
        arch: "x86_64".into(),
        size_bytes: 1024,
        url: "http://127.0.0.1:9999/ReelFinch_1.0.1_x64-portable.zip".into(),
        sha256: Some("a".repeat(64)),
        signature: Some("sig".into()),
        min_compatible_data_version: Some(1),
        notes: None,
        notes_ar: None,
        notes_en: None,
    };
    let disguised_exe = AppUpdateManifest {
        version: "1.0.1".into(),
        package_kind: "portable".into(),
        arch: "x86_64".into(),
        size_bytes: 1024,
        url: "http://127.0.0.1:9999/setup.exe".into(),
        sha256: Some("a".repeat(64)),
        signature: Some("sig".into()),
        min_compatible_data_version: Some(1),
        notes: None,
        notes_ar: None,
        notes_en: None,
    };
    let disguised_zip = AppUpdateManifest {
        version: "1.0.1".into(),
        package_kind: "installer".into(),
        arch: "x86_64".into(),
        size_bytes: 1024,
        url: "http://127.0.0.1:9999/portable.zip".into(),
        sha256: Some("a".repeat(64)),
        signature: Some("sig".into()),
        min_compatible_data_version: Some(1),
        notes: None,
        notes_ar: None,
        notes_en: None,
    };

    assert!(validate_manifest_package_kind(&inst_m, "installer").is_ok());
    assert!(validate_manifest_package_kind(&inst_m, "portable").is_err());
    assert!(validate_manifest_package_kind(&port_m, "portable").is_ok());
    assert!(validate_manifest_package_kind(&port_m, "installer").is_err());
    assert!(validate_manifest_package_kind(&disguised_exe, "portable").is_err());
    assert!(validate_manifest_package_kind(&disguised_zip, "installer").is_err());

    // Feature-aware REELFINCH_APP_UPDATE_URL check:
    // - Production builds ignore REELFINCH_APP_UPDATE_URL cleanly and return Ok(None) (no env override).
    // - test-updater-overrides builds parse the override and reject non-loopback HTTP.
    std::env::set_var("REELFINCH_APP_UPDATE_URL", "http://evil.example/latest.json");
    #[cfg(feature = "test-updater-overrides")]
    assert!(resolve_app_update_url("installer").is_err());
    #[cfg(not(feature = "test-updater-overrides"))]
    assert_eq!(resolve_app_update_url("installer").unwrap(), None);
    std::env::remove_var("REELFINCH_APP_UPDATE_URL");

    let tmp_stage = std::env::temp_dir().join(format!("rf06_stg_{}", uuid::Uuid::new_v4().simple()));
    let res = download_and_verify_app_update(
        Some("http://evil.example/latest.json"),
        "portable",
        Some("dummy"),
        &tmp_stage,
    );
    assert!(res.is_err());
    let _ = fs::remove_dir_all(&tmp_stage);
}

#[test]
fn rf06_portable_zip_rollback_preserves_user_data_and_blocks_traversal() {
    let root = std::env::temp_dir().join(format!("rf06_zip_{}", uuid::Uuid::new_v4().simple()));
    let app_dir = root.join("app");
    let data_dir = app_dir.join("data");
    let dl_dir = app_dir.join("downloads");
    fs::create_dir_all(&data_dir).unwrap();
    fs::create_dir_all(&dl_dir).unwrap();
    fs::write(app_dir.join("reelfinch.exe"), b"old_bin").unwrap();
    fs::write(app_dir.join("README_PORTABLE.txt"), b"old_doc").unwrap();
    fs::write(data_dir.join("queue.json"), b"{\"tasks\":[1]}").unwrap();
    fs::write(dl_dir.join("video.mp4"), b"user_video").unwrap();

    // Traversal attack ZIP must be rejected
    let evil_zip = root.join("evil.zip");
    {
        let f = File::create(&evil_zip).unwrap();
        let mut zw = ZipWriter::new(f);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zw.start_file("../escape.txt", opts).unwrap();
        zw.write_all(b"pwned").unwrap();
        zw.finish().unwrap();
    }
    assert!(apply_portable_zip_with_rollback(&evil_zip, &app_dir, None).is_err());
    assert!(!root.join("escape.txt").exists());

    // Valid ZIP with injected mid-swap failure rolls back cleanly
    let upd_zip = root.join("upd.zip");
    {
        let f = File::create(&upd_zip).unwrap();
        let mut zw = ZipWriter::new(f);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zw.start_file("reelfinch.exe", opts).unwrap();
        zw.write_all(b"new_bin").unwrap();
        zw.start_file("README_PORTABLE.txt", opts).unwrap();
        zw.write_all(b"new_doc").unwrap();
        zw.start_file("data/queue.json", opts).unwrap();
        zw.write_all(b"{\"corrupt\":true}").unwrap();
        zw.start_file("downloads/video.mp4", opts).unwrap();
        zw.write_all(b"wiped").unwrap();
        zw.finish().unwrap();
    }
    assert!(apply_portable_zip_with_rollback(&upd_zip, &app_dir, Some(1)).is_err());
    assert_eq!(fs::read(app_dir.join("reelfinch.exe")).unwrap(), b"old_bin");
    assert_eq!(fs::read(app_dir.join("README_PORTABLE.txt")).unwrap(), b"old_doc");
    assert_eq!(fs::read(data_dir.join("queue.json")).unwrap(), b"{\"tasks\":[1]}");
    assert_eq!(fs::read(dl_dir.join("video.mp4")).unwrap(), b"user_video");

    // Full apply updates app files while leaving data/ and downloads/ untouched
    let n = apply_portable_zip_with_rollback(&upd_zip, &app_dir, None).unwrap();
    assert_eq!(n, 2);
    assert_eq!(fs::read(app_dir.join("reelfinch.exe")).unwrap(), b"new_bin");
    assert_eq!(fs::read(data_dir.join("queue.json")).unwrap(), b"{\"tasks\":[1]}");
    assert_eq!(fs::read(dl_dir.join("video.mp4")).unwrap(), b"user_video");

    let _ = fs::remove_dir_all(&root);
}
