use reelfinch_lib::native_host::{
    read_native_message, CANONICAL_EXTENSION_ID, NATIVE_HOST_EXE_NAME,
};
use reelfinch_lib::tray::{
    compute_tray_popover_placement, select_monitor_work_area, MonitorMetrics, WorkAreaRect,
};
use reelfinch_lib::verify::validate_extension_probe_url;
use reelfinch_lib::{build_explorer_select_raw_arg, resolve_browser_extension_dir_from};
use serde_json::{json, Value};
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn find_native_host_exe() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let debug = manifest_dir
        .join("target")
        .join("debug")
        .join(NATIVE_HOST_EXE_NAME);
    if debug.is_file() {
        return debug;
    }
    manifest_dir
        .join("target")
        .join("release")
        .join(NATIVE_HOST_EXE_NAME)
}

fn send_frame(stdin: &mut impl Write, payload: &Value) {
    let bytes = serde_json::to_vec(payload).expect("json bytes");
    let len = (bytes.len() as u32).to_le_bytes();
    stdin.write_all(&len).expect("write len");
    stdin.write_all(&bytes).expect("write body");
    stdin.flush().expect("flush");
}

#[test]
fn rf29_explorer_select_arg_handles_spaces_commas_arabic_and_blocks_quotes() {
    let tricky = Path::new(r"\\?\C:\Users\Public\Test Folder, One\مجلد البرنامج\browser_extension");
    let arg = build_explorer_select_raw_arg(tricky).expect("valid raw arg");
    assert_eq!(
        arg,
        r#"/select,"C:\Users\Public\Test Folder, One\مجلد البرنامج\browser_extension""#
    );

    let with_quote = Path::new(r#"C:\bad"path\browser_extension"#);
    assert!(build_explorer_select_raw_arg(with_quote).is_err());

    let with_ctrl = Path::new("C:\\bad\npath\\browser_extension");
    assert!(build_explorer_select_raw_arg(with_ctrl).is_err());
}

#[test]
fn rf29_locate_extension_folder_checks_manifest_across_installed_and_portable_layouts() {
    let tmp = std::env::temp_dir().join(format!(
        "rf29_ext_dir_{}",
        uuid::Uuid::new_v4().simple()
    ));
    let app_dir = tmp.join("ReelFinch, عربي Portable");
    let ext_dir = app_dir.join("browser_extension");
    std::fs::create_dir_all(&ext_dir).expect("mkdir");
    let fake_exe = app_dir.join("reelfinch.exe");
    std::fs::write(&fake_exe, b"stub").expect("exe");

    // Without manifest.json it must fail closed (None)
    assert!(resolve_browser_extension_dir_from(Some(&fake_exe)).is_none());

    // Once manifest.json exists, resolves the exact directory
    std::fs::write(ext_dir.join("manifest.json"), b"{}").expect("manifest");
    let found = resolve_browser_extension_dir_from(Some(&fake_exe)).expect("found ext dir");
    assert_eq!(found, ext_dir);

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn rf29_native_host_probe_never_launches_app_and_rejects_bad_scope_or_url() {
    let exe = find_native_host_exe();
    if !exe.is_file() {
        panic!("rf_native_host.exe must be built before running rf29_adversarial: {:?}", exe);
    }

    let tmp = std::env::temp_dir().join(format!(
        "rf29_host_probe_{}",
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&tmp).expect("mkdir");
    let origin_ok = format!("chrome-extension://{CANONICAL_EXTENSION_ID}/");

    let mut child = Command::new(&exe)
        .arg(&origin_ok)
        .env("REELFINCH_DATA_DIR", &tmp)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn rf_native_host");

    {
        let stdin = child.stdin.as_mut().expect("stdin");
        // 1. Valid probe while app is closed -> probe_unavailable with app_running: false (no app launch!)
        send_frame(
            stdin,
            &json!({
                "id": 10,
                "action": "probe",
                "request_id": "p_closed",
                "scope": "single",
                "url": "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
            }),
        );
        // 2. Invalid scope rejected before bridge call
        send_frame(
            stdin,
            &json!({
                "id": 11,
                "action": "probe",
                "request_id": "p_bad_scope",
                "scope": "channel",
                "url": "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
            }),
        );
        // 3. Empty URL rejected
        send_frame(
            stdin,
            &json!({
                "id": 12,
                "action": "probe",
                "request_id": "p_empty",
                "scope": "single",
                "url": ""
            }),
        );
    }

    let out = child.wait_with_output().expect("wait host");
    assert!(out.status.success());
    let mut cur = Cursor::new(&out.stdout);
    let r1: Value =
        serde_json::from_slice(&read_native_message(&mut cur).expect("r1").expect("b1")).expect("j1");
    let r2: Value =
        serde_json::from_slice(&read_native_message(&mut cur).expect("r2").expect("b2")).expect("j2");
    let r3: Value =
        serde_json::from_slice(&read_native_message(&mut cur).expect("r3").expect("b3")).expect("j3");

    assert_eq!(r1["ok"], false);
    assert_eq!(r1["error"], "probe_unavailable");
    assert_eq!(r1["app_running"], false);
    assert_eq!(r1["request_id"], "p_closed");

    assert_eq!(r2["ok"], false);
    assert_eq!(r2["error"], "invalid_scope");

    assert_eq!(r3["ok"], false);
    assert_eq!(r3["error"], "invalid_url");

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn rf29_tray_placement_capabilities_and_release_metadata_consistency() {
    // 1. Multi-monitor negative origin + mixed DPI clamping
    let monitors = vec![
        MonitorMetrics {
            bounds: WorkAreaRect {
                left: -1920,
                top: 0,
                right: 0,
                bottom: 1080,
            },
            work_area: WorkAreaRect {
                left: -1920,
                top: 0,
                right: 0,
                bottom: 1040,
            },
            scale_factor: 1.5,
        },
        MonitorMetrics {
            bounds: WorkAreaRect {
                left: 0,
                top: 0,
                right: 2560,
                bottom: 1440,
            },
            work_area: WorkAreaRect {
                left: 0,
                top: 0,
                right: 2560,
                bottom: 1400,
            },
            scale_factor: 1.25,
        },
    ];
    let (left_wa, left_scale) =
        select_monitor_work_area((-1910, 1020), &monitors).expect("left monitor");
    let placement = compute_tray_popover_placement((-1910, 1020), left_wa, left_scale, (344.0, 480.0));
    assert!(placement.x >= left_wa.left + 12);
    assert!(placement.x + placement.width as i32 <= left_wa.right - 12);
    assert!(placement.y >= left_wa.top + 12);
    assert!(placement.y + placement.height as i32 <= left_wa.bottom - 12);

    // 2. Capability isolation: default.json stays main-only; tray-popover.json stays tray-popover-only
    let root = repo_root();
    let def_cap: Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("src-tauri/capabilities/default.json")).expect("default.json"),
    )
    .expect("parse default.json");
    assert_eq!(def_cap["windows"], json!(["main"]));

    let tray_cap: Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("src-tauri/capabilities/tray-popover.json"))
            .expect("tray-popover.json"),
    )
    .expect("parse tray-popover.json");
    assert_eq!(tray_cap["windows"], json!(["tray-popover"]));

    // 3. Version parity across the shipped files, and the 1.1.3 notes stay as published
    let pkg: Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("package.json")).expect("pkg"))
            .expect("parse pkg");
    let tauri_conf: Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("src-tauri/tauri.conf.json")).expect("tauri conf"),
    )
    .expect("parse tauri conf");
    let ext_man: Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("browser_extension/manifest.json")).expect("ext man"),
    )
    .expect("parse ext man");
    let notes_113: Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("release_notes/1.1.3.json")).expect("1.1.3.json"),
    )
    .expect("parse 1.1.3.json");

    for manifest in [&pkg, &tauri_conf, &ext_man] {
        assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    }
    assert_eq!(notes_113["version"], "1.1.3");
    assert_eq!(notes_113["notes_en"].as_array().unwrap().len(), 3);
    assert_eq!(notes_113["notes_ar"].as_array().unwrap().len(), 3);

    // 4. SSRF probe validation rejects non-public & unapproved hosts
    assert!(validate_extension_probe_url("http://127.0.0.1:48921/v1/ping", false).is_err());
    assert!(validate_extension_probe_url("https://github.com/Ahmedrgp/ReelFinch", false).is_err());
    assert!(validate_extension_probe_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ", false).is_ok());

    // 5. Six distinct empty-state SVGs wired; old FinchIdle removed
    let illus = std::fs::read_to_string(root.join("src/components/Illustrations.tsx")).expect("illus");
    assert!(!illus.contains("export function FinchIdle"));
    for comp in [
        "export function FinchQueueEmpty",
        "export function FinchLibraryEmpty",
        "export function FinchSearchReady",
        "export function FinchSearchEmpty",
        "export function FinchChannelsEmpty",
        "export function FinchSchedulesEmpty",
    ] {
        assert!(illus.contains(comp), "Missing scene component {comp}");
    }
}

#[test]
fn rf29_r1_window_command_policy_is_deny_by_default_and_isolates_restricted_windows() {
    use reelfinch_lib::is_command_allowed_for_window;

    // main window allowed
    assert!(is_command_allowed_for_window("main", "get_runtime_mode"));
    assert!(is_command_allowed_for_window("main", "update_settings"));

    // tray-popover strictly allowlisted
    for cmd in [
        "get_tray_popover_snapshot",
        "tray_popover_resize",
        "tray_popover_hide",
        "tray_popover_action",
    ] {
        assert!(is_command_allowed_for_window("tray-popover", cmd), "Expected allowed: {cmd}");
    }
    for cmd in [
        "get_runtime_mode",
        "get_settings",
        "update_settings",
        "enqueue_download",
        "future_unlisted_command",
    ] {
        assert!(!is_command_allowed_for_window("tray-popover", cmd), "Expected denied: {cmd}");
    }

    // clipboard-prompt strictly allowlisted
    for cmd in [
        "get_settings",
        "get_theme_state",
        "get_pending_clipboard_offer",
        "submit_intake",
        "dismiss_clipboard_prompt",
    ] {
        assert!(is_command_allowed_for_window("clipboard-prompt", cmd), "Expected allowed: {cmd}");
    }
    for cmd in [
        "get_runtime_mode",
        "update_settings",
        "tray_popover_action",
        "future_unlisted_command",
    ] {
        assert!(!is_command_allowed_for_window("clipboard-prompt", cmd), "Expected denied: {cmd}");
    }

    // Unknown window denied everything
    assert!(!is_command_allowed_for_window("evil-popup", "get_settings"));
    assert!(!is_command_allowed_for_window("evil-popup", "get_runtime_mode"));

    // Capability file for clipboard-prompt exists and stays minimal
    let root = repo_root();
    let clip_cap: Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("src-tauri/capabilities/clipboard-prompt.json"))
            .expect("clipboard-prompt.json"),
    )
    .expect("parse clipboard-prompt.json");
    assert_eq!(clip_cap["windows"], json!(["clipboard-prompt"]));
    assert_eq!(clip_cap["permissions"], json!(["core:event:default"]));
}

#[test]
fn rf29_r1_tray_action_rejects_legacy_toggle_and_requires_explicit_pause_or_resume() {
    use reelfinch_lib::tray::TrayPopoverAction;

    let p: TrayPopoverAction =
        serde_json::from_str(r#"{"kind":"pause_task","task_id":42}"#).expect("pause_task");
    assert_eq!(p, TrayPopoverAction::PauseTask { task_id: 42 });

    let r: TrayPopoverAction =
        serde_json::from_str(r#"{"kind":"resume_task","task_id":42}"#).expect("resume_task");
    assert_eq!(r, TrayPopoverAction::ResumeTask { task_id: 42 });

    assert!(serde_json::from_str::<TrayPopoverAction>(r#"{"kind":"toggle_task","task_id":42}"#).is_err());
}
