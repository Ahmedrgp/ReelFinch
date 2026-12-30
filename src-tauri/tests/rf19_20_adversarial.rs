use reelfinch_lib::bridge::{
    build_extension_folders, compute_folder_id, is_allowed_host_header, BridgeEnqueueOutcome,
    BridgeEnqueuePayload, BridgeHandler, BridgePingInfo, LocalBridgeServer, PublicFolderItem,
};
use reelfinch_lib::error::AppError;
use reelfinch_lib::native_host::{
    build_host_manifest_json, connect_portable_native_host,
    derive_chrome_extension_id_from_b64_key, ensure_installed_native_host_registered,
    get_native_host_status, is_allowed_origin_arg, read_native_message,
    refresh_portable_native_host_if_connected, unregister_native_host_if_under,
    unregister_protocols_if_under, CANONICAL_EXTENSION_ID, NATIVE_HOST_EXE_NAME,
    NATIVE_HOST_MANIFEST_FILE,
};
use reelfinch_lib::win_integration::{hkcu_delete_tree, register_protocols};
use serde_json::{json, Value};
use std::io::{Cursor, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

struct RegGuard(String);
impl Drop for RegGuard {
    fn drop(&mut self) {
        let _ = hkcu_delete_tree(&self.0);
        std::env::remove_var("REELFINCH_REG_TEST_SUBKEY");
    }
}

static REG_TEST_LOCK: Mutex<()> = Mutex::new(());

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn find_native_host_exe() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let debug = manifest_dir.join("target").join("debug").join(NATIVE_HOST_EXE_NAME);
    if debug.is_file() {
        return debug;
    }
    manifest_dir.join("target").join("release").join(NATIVE_HOST_EXE_NAME)
}

fn send_frame(stdin: &mut impl Write, payload: &Value) {
    let bytes = serde_json::to_vec(payload).expect("json bytes");
    let len = (bytes.len() as u32).to_le_bytes();
    stdin.write_all(&len).expect("write len");
    stdin.write_all(&bytes).expect("write body");
    stdin.flush().expect("flush");
}

fn raw_http(port: u16, req: &str) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    s.write_all(req.as_bytes()).expect("write");
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    let (head, body) = out.split_once("\r\n\r\n").unwrap_or((&out, ""));
    let code = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse::<u16>().ok())
        .unwrap_or(0);
    (code, body.to_string())
}

struct MockHandler {
    allowed: Arc<AtomicBool>,
    legacy_seen: Arc<AtomicBool>,
}

impl BridgeHandler for MockHandler {
    fn on_ping(&self) -> BridgePingInfo {
        BridgePingInfo {
            active_count: 1,
            in_tray: false,
            theme: "dark".to_string(),
            default_quality: "1080".to_string(),
            active_tasks: Vec::new(),
        }
    }
    fn on_enqueue(&self, _payload: BridgeEnqueuePayload) -> Result<BridgeEnqueueOutcome, AppError> {
        if !self.allowed.load(Ordering::Acquire) {
            return Err(AppError::new("extension_disabled", "Disabled."));
        }
        Ok(BridgeEnqueueOutcome {
            status: "enqueued".to_string(),
            task_id: Some(11),
            existing_task_id: None,
            message: None,
        })
    }
    fn on_list_public_folders(&self) -> Vec<PublicFolderItem> {
        vec![PublicFolderItem {
            folder_id: "default".to_string(),
            label: "Downloads".to_string(),
            kind: "default".to_string(),
        }]
    }
    fn on_register_folder(&self, raw_path: &str) -> Result<PublicFolderItem, AppError> {
        Ok(PublicFolderItem {
            folder_id: compute_folder_id(raw_path),
            label: "Picked".to_string(),
            kind: "recent".to_string(),
        })
    }
    fn on_extension_allowed(&self) -> bool {
        self.allowed.load(Ordering::Acquire)
    }
    fn on_legacy_extension_detected(&self) {
        self.legacy_seen.store(true, Ordering::Release);
    }
}

#[test]
fn rf19_extension_id_matches_manifest_key_and_host_manifest() {
    let manifest_path = repo_root().join("browser_extension").join("manifest.json");
    let raw = std::fs::read_to_string(&manifest_path).expect("read manifest.json");
    let manifest: Value = serde_json::from_str(&raw).expect("parse manifest");
    let b64_key = manifest["key"].as_str().expect("fixed public key");

    let derived = derive_chrome_extension_id_from_b64_key(b64_key).expect("derive id");
    assert_eq!(derived.len(), 32);
    assert_eq!(derived, CANONICAL_EXTENSION_ID);
    assert!(is_allowed_origin_arg(&format!("chrome-extension://{derived}/")));
    assert!(is_allowed_origin_arg(&format!("chrome-extension://{derived}")));
    assert!(!is_allowed_origin_arg("chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/"));
    assert!(!is_allowed_origin_arg("https://www.youtube.com/"));

    let host_json = build_host_manifest_json(Path::new(r"C:\Program Files\ReelFinch\rf_native_host.exe"));
    let parsed_host: Value = serde_json::from_str(&host_json).expect("host json");
    assert_eq!(
        parsed_host["allowed_origins"][0].as_str(),
        Some(format!("chrome-extension://{derived}/").as_str())
    );

    let pkg_ps1 = std::fs::read_to_string(repo_root().join("scripts").join("package_release.ps1"))
        .expect("read package_release.ps1");
    assert!(pkg_ps1.contains(&format!("chrome-extension://{derived}/")));
}

#[test]
fn rf19_native_host_binary_enforces_origin_framing_limits_and_safe_status() {
    let exe = find_native_host_exe();
    if !exe.is_file() {
        panic!("rf_native_host.exe must be built before running rf19_20_adversarial: {:?}", exe);
    }

    let tmp = std::env::temp_dir().join(format!("rf19_host_test_{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&tmp).expect("mkdir tmp");
    let origin_ok = format!("chrome-extension://{CANONICAL_EXTENSION_ID}/");

    // 1. Wrong origin rejected immediately
    let out_bad_origin = Command::new(&exe)
        .arg("chrome-extension://bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb/")
        .env("REELFINCH_DATA_DIR", &tmp)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .expect("spawn bad origin");
    assert!(!out_bad_origin.status.success());
    let resp_bad = read_native_message(&mut Cursor::new(&out_bad_origin.stdout))
        .expect("frame")
        .expect("body");
    assert!(String::from_utf8_lossy(&resp_bad).contains("forbidden_origin"));

    // 2. Oversized length (> 8192) rejected before reading payload
    let mut child_big = Command::new(&exe)
        .arg(&origin_ok)
        .env("REELFINCH_DATA_DIR", &tmp)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn oversized");
    child_big
        .stdin
        .as_mut()
        .expect("stdin")
        .write_all(&8193u32.to_le_bytes())
        .expect("write oversized len");
    let out_big = child_big.wait_with_output().expect("wait big");
    assert!(!out_big.status.success());
    let resp_big = read_native_message(&mut Cursor::new(&out_big.stdout))
        .expect("frame")
        .expect("body");
    assert!(String::from_utf8_lossy(&resp_big).contains("message_too_large"));

    // 3. Truncated message rejected
    let mut child_trunc = Command::new(&exe)
        .arg(&origin_ok)
        .env("REELFINCH_DATA_DIR", &tmp)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn trunc");
    {
        let stdin = child_trunc.stdin.as_mut().expect("stdin");
        stdin.write_all(&20u32.to_le_bytes()).expect("len");
        stdin.write_all(b"{\"a").expect("partial");
    }
    let out_trunc = child_trunc.wait_with_output().expect("wait trunc");
    assert!(!out_trunc.status.success());
    let resp_trunc = read_native_message(&mut Cursor::new(&out_trunc.stdout))
        .expect("frame")
        .expect("body");
    assert!(String::from_utf8_lossy(&resp_trunc).contains("framing_error"));

    // 4. Invalid JSON + unknown action + status (does not start app)
    let mut child = Command::new(&exe)
        .arg(&origin_ok)
        .env("REELFINCH_DATA_DIR", &tmp)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn valid");
    {
        let stdin = child.stdin.as_mut().expect("stdin");
        let bad_json = b"{not-json";
        stdin.write_all(&(bad_json.len() as u32).to_le_bytes()).expect("len");
        stdin.write_all(bad_json).expect("bad json");
        send_frame(stdin, &json!({ "action": "exec_shell", "id": 1 }));
        send_frame(stdin, &json!({ "action": "status", "id": 2, "lang": "en" }));
    }
    let out = child.wait_with_output().expect("wait valid");
    assert!(out.status.success());
    let mut cur = Cursor::new(&out.stdout);
    let r1: Value = serde_json::from_slice(&read_native_message(&mut cur).expect("r1").expect("b1")).expect("j1");
    let r2: Value = serde_json::from_slice(&read_native_message(&mut cur).expect("r2").expect("b2")).expect("j2");
    let r3: Value = serde_json::from_slice(&read_native_message(&mut cur).expect("r3").expect("b3")).expect("j3");
    assert_eq!(r1["error"], "invalid_json");
    assert_eq!(r2["error"], "unknown_action");
    assert_eq!(r3["ok"], true);
    assert_eq!(r3["app_running"], false);
    assert_eq!(r3["folders"][0]["folder_id"], "default");
    assert!(r3["folders"][0].get("path").is_none());

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn rf19_registry_isolation_repair_and_side_by_side_protection() {
    let _guard = REG_TEST_LOCK.lock().expect("reg lock");
    let subkey = format!(r"Software\ReelFinchTest\rf19_{}", uuid::Uuid::new_v4().simple());
    std::env::set_var("REELFINCH_REG_TEST_SUBKEY", &subkey);
    let _reg_cleanup = RegGuard(subkey);

    let tmp = std::env::temp_dir().join(format!("rf19_reg_{}", uuid::Uuid::new_v4().simple()));
    let installed_dir = tmp.join("installed");
    let portable_dir = tmp.join("portable");
    let moved_portable_dir = tmp.join("portable_usb_e");
    std::fs::create_dir_all(&installed_dir).expect("mk installed");
    std::fs::create_dir_all(&portable_dir).expect("mk portable");
    std::fs::create_dir_all(&moved_portable_dir).expect("mk moved");

    std::fs::write(installed_dir.join(NATIVE_HOST_EXE_NAME), b"host").expect("inst exe");
    std::fs::write(portable_dir.join(NATIVE_HOST_EXE_NAME), b"host").expect("port exe");
    std::fs::write(portable_dir.join("portable.marker"), b"portable").expect("marker");
    std::fs::write(moved_portable_dir.join(NATIVE_HOST_EXE_NAME), b"host").expect("moved exe");
    std::fs::write(moved_portable_dir.join("portable.marker"), b"portable").expect("moved marker");

    // 1. Portable writes ZERO registry entries before opt-in!
    assert!(refresh_portable_native_host_if_connected(&portable_dir, false)
        .expect("no opt in")
        .is_none());
    let st_before = get_native_host_status(&portable_dir);
    assert!(st_before.browsers.iter().all(|b| !b.registered));

    // 2. Installed auto-registers/repairs all 3 keys (simulates upgrade from v1.1.x core ZIP).
    let st_inst = ensure_installed_native_host_registered(&installed_dir).expect("reg installed");
    assert!(st_inst.connected_to_current);
    assert!(st_inst.browsers.iter().all(|b| b.registered && b.points_to_current));
    assert!(installed_dir.join(NATIVE_HOST_MANIFEST_FILE).is_file());

    // 3. Portable Connect NEVER overwrites a working Installed registration!
    let st_port_blocked = connect_portable_native_host(&portable_dir).expect("port connect");
    assert!(!st_port_blocked.connected_to_current);
    assert!(st_port_blocked.any_working_other);
    assert_eq!(st_port_blocked.other_mode.as_deref(), Some("installed"));

    // 4. Uninstall with WRONG dir leaves Installed registration untouched!
    assert_eq!(unregister_native_host_if_under(&portable_dir).expect("unreg wrong"), 0);
    assert!(get_native_host_status(&installed_dir).connected_to_current);

    // 5. Uninstall with Installed dir removes all 3 keys.
    assert_eq!(unregister_native_host_if_under(&installed_dir).expect("unreg inst"), 3);
    assert!(!get_native_host_status(&installed_dir).connected_to_current);

    // 6. Portable connects, refreshes after simulated USB move, and Disconnect cleans everything.
    assert!(connect_portable_native_host(&portable_dir).expect("port ok").connected_to_current);
    assert!(refresh_portable_native_host_if_connected(&moved_portable_dir, true)
        .expect("refresh")
        .expect("some")
        .connected_to_current);
    // Installed repair MUST NOT overwrite a working Portable registration!
    let st_inst_respect = ensure_installed_native_host_registered(&installed_dir).expect("inst respect");
    assert!(!st_inst_respect.connected_to_current);
    assert_eq!(st_inst_respect.other_mode.as_deref(), Some("portable"));
    // Disconnect removes portable entries cleanly.
    assert_eq!(unregister_native_host_if_under(&moved_portable_dir).expect("disconnect"), 3);
    assert!(get_native_host_status(&moved_portable_dir)
        .browsers
        .iter()
        .all(|b| !b.registered));

    // 7. Protocol uninstall removes ONLY entries pointing inside target dir.
    let other_exe = portable_dir.join("reelfinch.exe");
    register_protocols(&other_exe).expect("reg proto");
    assert_eq!(unregister_protocols_if_under(&installed_dir).expect("unreg wrong proto"), 0);
    assert_eq!(unregister_protocols_if_under(&portable_dir).expect("unreg match proto"), 2);

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn rf19_bridge_host_guard_legacy_notice_extension_disabled_and_no_raw_paths() {
    let allowed = Arc::new(AtomicBool::new(true));
    let legacy_seen = Arc::new(AtomicBool::new(false));
    let tmp = std::env::temp_dir().join(format!("rf19_bridge_{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&tmp).expect("mkdir");
    let srv = LocalBridgeServer::start(
        tmp.join("bridge_state.json"),
        Some(0),
        Arc::new(MockHandler {
            allowed: Arc::clone(&allowed),
            legacy_seen: Arc::clone(&legacy_seen),
        }),
    )
    .expect("start bridge");
    let port = srv.port();
    let tok = srv.token().to_string();

    assert!(is_allowed_host_header(Some("127.0.0.1"), port));
    assert!(is_allowed_host_header(Some(&format!("localhost:{port}")), port));
    assert!(!is_allowed_host_header(Some("evil.attacker"), port));
    assert!(!is_allowed_host_header(None, port));

    // DNS rebinding Host rejected
    let (c_reb, b_reb) = raw_http(
        port,
        "GET /v1/ping HTTP/1.1\r\nHost: evil.attacker\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(c_reb, 403);
    assert!(b_reb.contains("forbidden_host"));

    // Legacy /v1/pair/request returns update_extension_required and triggers UI notice
    let (c_leg, b_leg) = raw_http(
        port,
        "POST /v1/pair/request HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: chrome-extension://abcdef\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
    );
    assert_eq!(c_leg, 410);
    assert!(b_leg.contains("update_extension_required"));
    assert!(legacy_seen.load(Ordering::Acquire));

    // /v1/folders never emits raw disk paths
    let (c_fld, b_fld) = raw_http(
        port,
        &format!("GET /v1/folders HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-REELFINCH-Token: {tok}\r\nConnection: close\r\n\r\n"),
    );
    assert_eq!(c_fld, 200);
    assert!(b_fld.contains("\"folder_id\":\"default\""));
    assert!(!b_fld.contains("\"path\""));

    // /v1/folders/register succeeds with session token
    let body = r#"{"path":"D:\\Media\\New"}"#;
    let (c_reg, b_reg) = raw_http(
        port,
        &format!("POST /v1/folders/register HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-REELFINCH-Token: {tok}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()),
    );
    assert_eq!(c_reg, 200);
    assert!(b_reg.contains("fld_"));
    assert!(!b_reg.contains("D:\\\\Media"));

    // Turning off extension_enabled refuses /v1/folders and /v1/enqueue cleanly
    allowed.store(false, Ordering::Release);
    let (c_dis, b_dis) = raw_http(
        port,
        &format!("GET /v1/folders HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-REELFINCH-Token: {tok}\r\nConnection: close\r\n\r\n"),
    );
    assert_eq!(c_dis, 403);
    assert!(b_dis.contains("extension_disabled"));

    srv.stop();
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn rf20_folder_ids_stable_disambiguated_and_ordered() {
    let default_dir = r"D:\Downloads";
    let last_dir = r"E:\Archive\Videos";
    let pinned_a = vec![r"D:\Work\Videos".to_string(), r"E:\Archive\Videos".to_string()];
    let pinned_b = vec![r"E:\Archive\Videos".to_string(), r"D:\Work\Videos".to_string()];
    let recent = vec![r"F:\Temp\Clips".to_string(), r"D:\Downloads".to_string()];

    let list_a = build_extension_folders(default_dir, Some(last_dir), &pinned_a, &recent);
    let list_b = build_extension_folders(default_dir, Some(last_dir), &pinned_b, &recent);

    // Order: default -> last -> pinned (deduped) -> recent (deduped)
    assert_eq!(list_a[0].0.folder_id, "default");
    assert_eq!(list_a[0].0.kind, "default");
    assert_eq!(list_a[1].0.kind, "last");
    assert_eq!(list_a[2].0.kind, "pinned");
    assert_eq!(list_a[3].0.kind, "recent");
    assert_eq!(list_a.len(), 4);

    // Duplicate leaf name "Videos" gets parent disambiguation!
    let archive_lbl = &list_a[1].0.label;
    let work_lbl = &list_a[2].0.label;
    assert_ne!(archive_lbl, work_lbl);
    assert!(archive_lbl.contains("Archive"));
    assert!(work_lbl.contains("Work"));

    // IDs stay identical even after pin reordering!
    let id_work_a = list_a.iter().find(|(_, p)| p == r"D:\Work\Videos").expect("a").0.folder_id.clone();
    let id_work_b = list_b.iter().find(|(_, p)| p == r"D:\Work\Videos").expect("b").0.folder_id.clone();
    assert_eq!(id_work_a, id_work_b);
    assert!(id_work_a.starts_with("fld_"));
}

#[cfg(windows)]
#[test]
fn rf20_concurrent_picker_returns_picker_busy() {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::CreateMutexW;

    let exe = find_native_host_exe();
    if !exe.is_file() {
        panic!("rf_native_host.exe missing: {:?}", exe);
    }
    let wide: Vec<u16> = r"Local\ReelFinch_NativeFolderPicker"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let hold = unsafe { CreateMutexW(std::ptr::null(), 0, wide.as_ptr()) };
    assert!(!hold.is_null());

    let origin_ok = format!("chrome-extension://{CANONICAL_EXTENSION_ID}/");
    let mut child = Command::new(&exe)
        .arg(&origin_ok)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn picker busy");
    {
        let stdin = child.stdin.as_mut().expect("stdin");
        send_frame(stdin, &json!({ "action": "folders.pick", "id": 7, "lang": "en" }));
    }
    let out = child.wait_with_output().expect("wait");
    unsafe { CloseHandle(hold) };

    let mut cur = Cursor::new(&out.stdout);
    let resp: Value = serde_json::from_slice(&read_native_message(&mut cur).expect("f").expect("b")).expect("j");
    assert_eq!(resp["ok"], false);
    assert_eq!(resp["error"], "picker_busy");
}

#[test]
fn rf19_20_ui_clutter_removed_and_clean_controls_present() {
    let app_tsx = std::fs::read_to_string(repo_root().join("src").join("App.tsx")).expect("App.tsx");
    for removed in [
        "btn-copy-bridge-token",
        "bridge-token-preview",
        "rf09-paired-clients-list",
        "rf09-pair-pending-",
        "protocols-status-badge",
        "btn-register-protocols",
        "btn-unregister-protocols",
        "bridge-status-badge",
    ] {
        assert!(!app_tsx.contains(removed), "Legacy clutter '{removed}' must be removed from App.tsx");
    }
    assert!(app_tsx.contains("chk-extension-enabled"));
    assert!(app_tsx.contains("btn-portable-connect-browsers"));
    assert!(app_tsx.contains("btn-portable-disconnect-browsers"));
    assert!(app_tsx.contains("<ExtensionGuide"));
}
