use reelfinch_lib::native_host::{
    ensure_installed_native_host_registered, is_allowed_origin_arg, read_extension_disk_version,
    read_native_message, unregister_native_host_if_under, unregister_protocols_if_under,
    write_native_message, NativeMsgError,
};
use reelfinch_lib::portable::PORTABLE_MARKER_FILE;
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const PICKER_MUTEX_NAME: &str = r"Local\ReelFinch_NativeFolderPicker";
const APP_START_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Deserialize)]
struct BridgeStateFile {
    port: u16,
    token: String,
}

#[derive(Debug, Deserialize)]
struct NativeRequest {
    action: String,
    #[serde(default)]
    id: Option<Value>,
    #[serde(default)]
    browser: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    quality: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    folder_id: Option<String>,
    #[serde(default)]
    scope: Option<String>,
    #[serde(default)]
    request_id: Option<String>,
    #[serde(default)]
    open_preview_only: Option<bool>,
    #[serde(default)]
    lang: Option<String>,
    #[serde(default)]
    tab: Option<String>,
}

fn reply_with_id(stdout: &mut io::Stdout, id: &Option<Value>, mut payload: Value) {
    if let (Some(req_id), Some(obj)) = (id, payload.as_object_mut()) {
        obj.insert("id".to_string(), req_id.clone());
    }
    let _ = write_native_message(stdout, &payload);
}

fn resolve_exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn resolve_data_dir(exe_dir: &Path) -> PathBuf {
    if let Ok(ovr) = std::env::var("REELFINCH_DATA_DIR") {
        let trimmed = ovr.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    let force_portable = std::env::var("REELFINCH_PORTABLE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    if force_portable || exe_dir.join(PORTABLE_MARKER_FILE).is_file() {
        return exe_dir.join("data");
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join("ReelFinch");
    }
    exe_dir.join("data")
}

fn read_bridge_state(data_dir: &Path) -> Option<BridgeStateFile> {
    let raw = std::fs::read_to_string(data_dir.join("bridge_state.json")).ok()?;
    let st: BridgeStateFile = serde_json::from_str(&raw).ok()?;
    if st.port == 0 || st.token.trim().is_empty() {
        return None;
    }
    Some(st)
}

fn local_http_json(
    state: &BridgeStateFile,
    method: &str,
    path: &str,
    body: Option<&Value>,
    browser: Option<&str>,
    timeout: Duration,
) -> Result<(u16, Value), String> {
    let addr = format!("127.0.0.1:{}", state.port);
    let sock_addr = addr
        .parse()
        .map_err(|e| format!("Invalid loopback address: {e}"))?;
    let mut stream = TcpStream::connect_timeout(&sock_addr, timeout)
        .map_err(|e| format!("Bridge connect failed: {e}"))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let body_bytes = match body {
        Some(v) => serde_json::to_vec(v).unwrap_or_else(|_| b"{}".to_vec()),
        None => Vec::new(),
    };
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nX-REELFINCH-Token: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        state.port,
        state.token,
        body_bytes.len()
    );
    if let Some(b) = browser.map(str::trim).filter(|s| !s.is_empty()) {
        let safe: String = b
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
            .take(24)
            .collect();
        if !safe.is_empty() {
            req.push_str(&format!("X-REELFINCH-Browser: {safe}\r\n"));
        }
    }
    req.push_str("\r\n");

    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("Bridge write failed: {e}"))?;
    if !body_bytes.is_empty() {
        stream
            .write_all(&body_bytes)
            .map_err(|e| format!("Bridge body write failed: {e}"))?;
    }

    let mut resp = Vec::new();
    let _ = stream.read_to_end(&mut resp);
    let text = String::from_utf8_lossy(&resp);
    let (head, body_str) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| "Malformed HTTP response from bridge.".to_string())?;
    let status = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse::<u16>().ok())
        .unwrap_or(0);
    let parsed: Value = serde_json::from_str(body_str)
        .unwrap_or_else(|_| json!({ "ok": false, "error": "invalid_json" }));
    Ok((status, parsed))
}

fn try_ping(data_dir: &Path, browser: Option<&str>) -> Option<(BridgeStateFile, Value)> {
    let st = read_bridge_state(data_dir)?;
    let (code, val) = local_http_json(
        &st,
        "GET",
        "/v1/ping",
        None,
        browser,
        Duration::from_millis(600),
    )
    .ok()?;
    if code == 200 && val.get("ok").and_then(Value::as_bool) == Some(true) {
        Some((st, val))
    } else {
        None
    }
}

fn fetch_folders_from_bridge(st: &BridgeStateFile, browser: Option<&str>) -> Vec<Value> {
    let Ok((code, val)) = local_http_json(
        st,
        "GET",
        "/v1/folders",
        None,
        browser,
        Duration::from_millis(800),
    ) else {
        return Vec::new();
    };
    if code == 200 {
        if let Some(arr) = val.get("folders").and_then(Value::as_array) {
            return arr.clone();
        }
    }
    Vec::new()
}

fn default_folder_entry(lang: Option<&str>) -> Value {
    let label = if lang == Some("ar") {
        "التنزيلات"
    } else {
        "Downloads"
    };
    json!({
        "folder_id": "default",
        "label": label,
        "kind": "default"
    })
}

#[cfg(windows)]
fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Launch `reelfinch.exe` detached outside the browser's Job Object.
/// When `minimized` is true, starts in tray/minimized mode; when false, launches visible normally.
/// Falls back to ShellExecuteW if Job Object breakaway is disallowed.
#[cfg(windows)]
fn spawn_reelfinch_detached_mode(exe_dir: &Path, minimized: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SW_SHOWMINNOACTIVE, SW_SHOWNORMAL};

    let app_exe = exe_dir.join("reelfinch.exe");
    if !app_exe.is_file() {
        return Err("reelfinch.exe was not found next to rf_native_host.exe.".to_string());
    }

    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;

    let mut primary_cmd = std::process::Command::new(&app_exe);
    if minimized {
        primary_cmd.arg("--minimized");
    }
    let primary = primary_cmd
        .current_dir(exe_dir)
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_BREAKAWAY_FROM_JOB)
        .spawn();
    if primary.is_ok() {
        return Ok(());
    }

    // Fallback: ask Windows Shell to launch the executable so it runs outside the browser Job Object.
    let op = to_wide_null("open");
    let file = to_wide_null(&app_exe.to_string_lossy());
    let params = to_wide_null(if minimized { "--minimized" } else { "" });
    let dir = to_wide_null(&exe_dir.to_string_lossy());
    let show_cmd = if minimized { SW_SHOWMINNOACTIVE } else { SW_SHOWNORMAL };
    let rc = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            params.as_ptr(),
            dir.as_ptr(),
            show_cmd,
        )
    };
    if (rc as isize) > 32 {
        return Ok(());
    }

    // Final fallback without breakaway flag if shell launch returned an error.
    let mut fallback_cmd = std::process::Command::new(&app_exe);
    if minimized {
        fallback_cmd.arg("--minimized");
    }
    fallback_cmd
        .current_dir(exe_dir)
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Failed launching ReelFinch: {e}"))
}

#[cfg(windows)]
fn spawn_reelfinch_detached(exe_dir: &Path) -> Result<(), String> {
    spawn_reelfinch_detached_mode(exe_dir, true)
}

#[cfg(windows)]
fn spawn_reelfinch_visible(exe_dir: &Path) -> Result<(), String> {
    spawn_reelfinch_detached_mode(exe_dir, false)
}

#[cfg(not(windows))]
fn spawn_reelfinch_detached(_exe_dir: &Path) -> Result<(), String> {
    Err("Detached Windows app launch is only supported on Windows.".to_string())
}

#[cfg(not(windows))]
fn spawn_reelfinch_visible(_exe_dir: &Path) -> Result<(), String> {
    Err("Detached Windows app launch is only supported on Windows.".to_string())
}

fn ensure_app_running(
    exe_dir: &Path,
    data_dir: &Path,
    browser: Option<&str>,
) -> Result<(BridgeStateFile, Value), (String, String)> {
    if let Some(hit) = try_ping(data_dir, browser) {
        return Ok(hit);
    }
    spawn_reelfinch_detached(exe_dir).map_err(|msg| ("app_start_failed".to_string(), msg))?;

    let deadline = Instant::now() + APP_START_TIMEOUT;
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(200));
        if let Some(hit) = try_ping(data_dir, browser) {
            return Ok(hit);
        }
    }
    Err((
        "app_start_timeout".to_string(),
        "ReelFinch did not start within 10 seconds.".to_string(),
    ))
}

#[cfg(windows)]
struct PickerMutexGuard {
    handle: windows_sys::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
impl Drop for PickerMutexGuard {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}

#[cfg(windows)]
fn try_acquire_picker_lock() -> Option<PickerMutexGuard> {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;

    let name = to_wide_null(PICKER_MUTEX_NAME);
    let h = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    if h.is_null() {
        return None;
    }
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe { CloseHandle(h) };
        return None;
    }
    Some(PickerMutexGuard { handle: h })
}

#[cfg(not(windows))]
fn try_acquire_picker_lock() -> Option<()> {
    Some(())
}

#[cfg(windows)]
fn raise_own_dialog_above_browser(stop_flag: std::sync::Arc<std::sync::atomic::AtomicBool>) {
    use std::sync::atomic::Ordering;
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AllowSetForegroundWindow, BringWindowToTop, EnumWindows, GetClassNameW,
        GetWindowThreadProcessId, IsWindowVisible, SetForegroundWindow, SetWindowPos,
        HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    };

    struct SearchCtx {
        pid: u32,
        found: HWND,
    }

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam as *mut SearchCtx);
        let mut wpid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut wpid);
        if wpid == ctx.pid && IsWindowVisible(hwnd) != 0 {
            let mut cls = [0u16; 32];
            let n = GetClassNameW(hwnd, cls.as_mut_ptr(), cls.len() as i32);
            if n > 0 {
                let name = String::from_utf16_lossy(&cls[..n as usize]);
                if name == "#32770" {
                    ctx.found = hwnd;
                    return 0;
                }
            }
        }
        1
    }

    let pid = std::process::id();
    let _ = unsafe { AllowSetForegroundWindow(pid) };
    let deadline = Instant::now() + Duration::from_secs(3);
    while !stop_flag.load(Ordering::Acquire) && Instant::now() < deadline {
        let mut ctx = SearchCtx {
            pid,
            found: std::ptr::null_mut(),
        };
        unsafe {
            EnumWindows(Some(enum_cb), &mut ctx as *mut SearchCtx as LPARAM);
        }
        if !ctx.found.is_null() {
            unsafe {
                let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW;
                BringWindowToTop(ctx.found);
                SetWindowPos(ctx.found, HWND_TOPMOST, 0, 0, 0, 0, flags);
                SetForegroundWindow(ctx.found);
                SetWindowPos(ctx.found, HWND_NOTOPMOST, 0, 0, 0, 0, flags);
            }
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

fn pick_folder_foreground(lang: Option<&str>) -> Option<PathBuf> {
    let title = if lang == Some("ar") {
        "اختر مجلد التنزيل"
    } else {
        "Choose a download folder"
    };
    let stop_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    #[cfg(windows)]
    let watcher = {
        let stop_c = std::sync::Arc::clone(&stop_flag);
        Some(std::thread::spawn(move || {
            raise_own_dialog_above_browser(stop_c);
        }))
    };
    let picked = rfd::FileDialog::new().set_title(title).pick_folder();
    stop_flag.store(true, std::sync::atomic::Ordering::Release);
    #[cfg(windows)]
    if let Some(h) = watcher {
        let _ = h.join();
    }
    picked
}

fn handle_request(exe_dir: &Path, data_dir: &Path, req: NativeRequest) -> Value {
    let browser = req.browser.as_deref();
    let disk_ver = read_extension_disk_version(exe_dir);

    match req.action.trim() {
        "status" => {
            // NEVER starts the app!
            if let Some((st, ping)) = try_ping(data_dir, browser) {
                let allowed = ping
                    .get("extension_allowed")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let folders = if allowed {
                    fetch_folders_from_bridge(&st, browser)
                } else {
                    Vec::new()
                };
                let active_tasks: Vec<Value> = ping
                    .get("active_tasks")
                    .and_then(Value::as_array)
                    .map(|arr| arr.iter().take(3).cloned().collect())
                    .unwrap_or_default();
                json!({
                    "ok": true,
                    "app_running": true,
                    "extension_allowed": allowed,
                    "app_version": ping.get("version").and_then(Value::as_str),
                    "app_lang": ping.get("app_lang").and_then(Value::as_str),
                    "theme": ping.get("theme").and_then(Value::as_str),
                    "default_quality": ping.get("default_quality").and_then(Value::as_str),
                    "active_count": ping.get("active_count").and_then(Value::as_u64).unwrap_or(0),
                    "active_tasks": active_tasks,
                    "extension_disk_version": disk_ver,
                    "folders": folders
                })
            } else {
                json!({
                    "ok": true,
                    "app_running": false,
                    "extension_allowed": true,
                    "app_version": Value::Null,
                    "app_lang": Value::Null,
                    "theme": Value::Null,
                    "default_quality": Value::Null,
                    "active_count": 0,
                    "active_tasks": [],
                    "extension_disk_version": disk_ver,
                    "folders": [default_folder_entry(req.lang.as_deref())]
                })
            }
        }
        "open_app" => {
            let tab = req
                .tab
                .as_deref()
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| s == "queue" || s == "download");
            let body = match tab {
                Some(ref t) => json!({ "tab": t }),
                None => json!({}),
            };
            if let Some((st, _ping)) = try_ping(data_dir, browser) {
                return match local_http_json(
                    &st,
                    "POST",
                    "/v1/focus",
                    Some(&body),
                    browser,
                    Duration::from_secs(3),
                ) {
                    Ok((200, _val)) => json!({
                        "ok": true,
                        "app_running": true,
                        "focused": true,
                        "launched": false,
                        "tab": tab
                    }),
                    Ok((_code, val)) => json!({
                        "ok": false,
                        "error": val.get("error").and_then(Value::as_str).unwrap_or("focus_failed"),
                        "message": val.get("message").and_then(Value::as_str).unwrap_or("Could not bring ReelFinch to the front.")
                    }),
                    Err(msg) => json!({
                        "ok": false,
                        "error": "bridge_unreachable",
                        "message": msg
                    }),
                };
            }
            if let Err(msg) = spawn_reelfinch_visible(exe_dir) {
                return json!({
                    "ok": false,
                    "error": "app_start_failed",
                    "message": msg
                });
            }
            if tab.is_some() {
                let deadline = Instant::now() + APP_START_TIMEOUT;
                while Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(200));
                    if let Some((st, _ping)) = try_ping(data_dir, browser) {
                        let _ = local_http_json(
                            &st,
                            "POST",
                            "/v1/focus",
                            Some(&body),
                            browser,
                            Duration::from_secs(3),
                        );
                        return json!({
                            "ok": true,
                            "app_running": true,
                            "focused": true,
                            "launched": true,
                            "tab": tab
                        });
                    }
                }
            }
            json!({
                "ok": true,
                "app_running": false,
                "focused": true,
                "launched": true,
                "tab": tab
            })
        }
        "folders.list" => {
            if let Some((st, ping)) = try_ping(data_dir, browser) {
                let allowed = ping
                    .get("extension_allowed")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                if !allowed {
                    return json!({
                        "ok": false,
                        "error": "extension_disabled",
                        "message": "Browser extension access is turned off in ReelFinch Settings.",
                        "folders": []
                    });
                }
                let folders = fetch_folders_from_bridge(&st, browser);
                json!({
                    "ok": true,
                    "app_running": true,
                    "folders": folders
                })
            } else {
                json!({
                    "ok": true,
                    "app_running": false,
                    "folders": [default_folder_entry(req.lang.as_deref())]
                })
            }
        }
        "probe" => {
            // Passive probing MUST NEVER launch the desktop app.
            let url = req.url.unwrap_or_default().trim().to_string();
            let req_id = req
                .request_id
                .unwrap_or_default()
                .trim()
                .to_string();
            let scope = match req.scope.as_deref().map(str::trim) {
                Some("playlist") => "playlist",
                Some("single") | None | Some("") => "single",
                _ => {
                    return json!({
                        "ok": false,
                        "request_id": req_id,
                        "error": "invalid_scope"
                    });
                }
            };
            if url.is_empty() || url.len() > 4096 || req_id.is_empty() || req_id.len() > 64 {
                return json!({
                    "ok": false,
                    "request_id": req_id,
                    "error": "invalid_url"
                });
            }
            let Some((st, ping)) = try_ping(data_dir, browser) else {
                return json!({
                    "ok": false,
                    "request_id": req_id,
                    "app_running": false,
                    "error": "probe_unavailable"
                });
            };
            if ping.get("extension_allowed").and_then(Value::as_bool) == Some(false) {
                return json!({
                    "ok": false,
                    "request_id": req_id,
                    "error": "extension_disabled"
                });
            }
            let body = json!({
                "request_id": req_id,
                "scope": scope,
                "url": url,
            });
            match local_http_json(
                &st,
                "POST",
                "/v1/probe",
                Some(&body),
                browser,
                Duration::from_secs(12),
            ) {
                Ok((200, val)) if val.get("ok").and_then(Value::as_bool) == Some(true) => {
                    let mut clean_q = Vec::new();
                    if let Some(arr) = val.get("available_qualities").and_then(Value::as_array) {
                        for item in arr.iter().take(65) {
                            let Some(id_str) = item.get("id").and_then(Value::as_str) else {
                                continue;
                            };
                            let height = item.get("height").and_then(Value::as_u64).and_then(|h| u32::try_from(h).ok());
                            let fs_approx = item
                                .get("filesize_approx")
                                .and_then(Value::as_u64)
                                .filter(|&b| b > 0 && b <= 9_007_199_254_740_991);
                            if (id_str == "mp3" && height.is_none())
                                || height.map(|h| id_str == h.to_string()).unwrap_or(false)
                            {
                                clean_q.push(json!({
                                    "id": id_str,
                                    "height": height,
                                    "filesize_approx": fs_approx
                                }));
                            }
                        }
                    }
                    json!({
                        "ok": true,
                        "request_id": val.get("request_id").and_then(Value::as_str).unwrap_or(&req_id),
                        "is_live": val.get("is_live").and_then(Value::as_bool).unwrap_or(false),
                        "is_playlist": val.get("is_playlist").and_then(Value::as_bool).unwrap_or(false),
                        "is_audio_only": val.get("is_audio_only").and_then(Value::as_bool).unwrap_or(false),
                        "available_qualities": clean_q
                    })
                }
                Ok((_code, val)) => json!({
                    "ok": false,
                    "request_id": req_id,
                    "error": val.get("error").and_then(Value::as_str).unwrap_or("probe_unavailable")
                }),
                Err(_) => json!({
                    "ok": false,
                    "request_id": req_id,
                    "error": "probe_timeout"
                }),
            }
        }
        "enqueue" => {
            let url = req.url.unwrap_or_default();
            if url.trim().is_empty() {
                return json!({
                    "ok": false,
                    "error": "invalid_url",
                    "message": "URL is required."
                });
            }
            let (st, ping) = match ensure_app_running(exe_dir, data_dir, browser) {
                Ok(v) => v,
                Err((code, msg)) => {
                    return json!({
                        "ok": false,
                        "error": code,
                        "message": msg
                    });
                }
            };
            if ping.get("extension_allowed").and_then(Value::as_bool) == Some(false) {
                return json!({
                    "ok": false,
                    "error": "extension_disabled",
                    "message": "Browser extension access is turned off in ReelFinch Settings."
                });
            }

            let mut body = json!({
                "url": url,
                "mode": req.mode.unwrap_or_else(|| "video".to_string()),
                "quality": req.quality.unwrap_or_else(|| "1080".to_string()),
            });
            if let Some(obj) = body.as_object_mut() {
                if let Some(t) = req.title.filter(|s| !s.trim().is_empty()) {
                    obj.insert("title".to_string(), json!(t));
                }
                if let Some(fid) = req.folder_id.filter(|s| !s.trim().is_empty()) {
                    obj.insert("folder_id".to_string(), json!(fid));
                }
                if let Some(sc) = req.scope.filter(|s| !s.trim().is_empty()) {
                    obj.insert("scope".to_string(), json!(sc));
                }
                if let Some(rid) = req.request_id.filter(|s| !s.trim().is_empty()) {
                    obj.insert("request_id".to_string(), json!(rid));
                }
                if let Some(op) = req.open_preview_only {
                    obj.insert("open_preview_only".to_string(), json!(op));
                }
                if let Some(b) = browser.filter(|s| !s.trim().is_empty()) {
                    obj.insert("browser".to_string(), json!(b));
                }
            }

            match local_http_json(
                &st,
                "POST",
                "/v1/enqueue",
                Some(&body),
                browser,
                Duration::from_secs(5),
            ) {
                Ok((_code, mut val)) => {
                    if let Some(obj) = val.as_object_mut() {
                        obj.remove("token");
                    }
                    val
                }
                Err(msg) => json!({
                    "ok": false,
                    "error": "bridge_unreachable",
                    "message": msg
                }),
            }
        }
        "folders.pick" => {
            let Some(_picker_guard) = try_acquire_picker_lock() else {
                return json!({
                    "ok": false,
                    "error": "picker_busy",
                    "message": "A folder dialog is already open."
                });
            };

            let Some(chosen) = pick_folder_foreground(req.lang.as_deref()) else {
                return json!({
                    "ok": true,
                    "cancelled": true
                });
            };

            let (st, ping) = match ensure_app_running(exe_dir, data_dir, browser) {
                Ok(v) => v,
                Err((code, msg)) => {
                    return json!({
                        "ok": false,
                        "error": code,
                        "message": msg
                    });
                }
            };
            if ping.get("extension_allowed").and_then(Value::as_bool) == Some(false) {
                return json!({
                    "ok": false,
                    "error": "extension_disabled",
                    "message": "Browser extension access is turned off in ReelFinch Settings."
                });
            }

            let body = json!({
                "path": chosen.to_string_lossy().to_string(),
                "browser": browser.unwrap_or(""),
            });
            match local_http_json(
                &st,
                "POST",
                "/v1/folders/register",
                Some(&body),
                browser,
                Duration::from_secs(5),
            ) {
                Ok((200, val)) if val.get("ok").and_then(Value::as_bool) == Some(true) => json!({
                    "ok": true,
                    "cancelled": false,
                    "folder_id": val.get("folder_id"),
                    "label": val.get("label"),
                    "kind": val.get("kind").and_then(Value::as_str).unwrap_or("recent")
                }),
                Ok((_code, val)) => json!({
                    "ok": false,
                    "error": val.get("error").and_then(Value::as_str).unwrap_or("register_failed"),
                    "message": val.get("message").and_then(Value::as_str).unwrap_or("Could not save the selected folder.")
                }),
                Err(msg) => json!({
                    "ok": false,
                    "error": "bridge_unreachable",
                    "message": msg
                }),
            }
        }
        _ => json!({
            "ok": false,
            "error": "unknown_action",
            "message": "Unsupported native messaging action."
        }),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let exe_dir = resolve_exe_dir();

    // Installer/uninstaller CLI hooks sharing the exact same single-source registry logic.
    if let Some(flag) = args.get(1).map(String::as_str) {
        if flag == "--register-installed" {
            let _ = ensure_installed_native_host_registered(&exe_dir);
            return;
        }
        if flag == "--unregister-if-under" {
            if let Some(dir) = args.get(2) {
                let p = Path::new(dir);
                let _ = unregister_native_host_if_under(p);
                let _ = unregister_protocols_if_under(p);
            }
            return;
        }
    }

    let mut stdout = io::stdout();
    let origin = args.get(1).map(String::as_str).unwrap_or("");
    if !is_allowed_origin_arg(origin) {
        let _ = write_native_message(
            &mut stdout,
            &json!({
                "ok": false,
                "error": "forbidden_origin",
                "message": "Caller extension origin is not allowed."
            }),
        );
        std::process::exit(1);
    }

    let data_dir = resolve_data_dir(&exe_dir);
    let mut stdin = io::stdin();

    loop {
        match read_native_message(&mut stdin) {
            Ok(None) => break,
            Ok(Some(bytes)) => {
                let text = match std::str::from_utf8(&bytes) {
                    Ok(s) => s,
                    Err(_) => {
                        let _ = write_native_message(
                            &mut stdout,
                            &json!({
                                "ok": false,
                                "error": "invalid_utf8",
                                "message": "Request must be valid UTF-8."
                            }),
                        );
                        continue;
                    }
                };
                let req: NativeRequest = match serde_json::from_str(text) {
                    Ok(r) => r,
                    Err(_) => {
                        let _ = write_native_message(
                            &mut stdout,
                            &json!({
                                "ok": false,
                                "error": "invalid_json",
                                "message": "Request body must be valid JSON."
                            }),
                        );
                        continue;
                    }
                };
                let id = req.id.clone();
                let resp = handle_request(&exe_dir, &data_dir, req);
                reply_with_id(&mut stdout, &id, resp);
            }
            Err(NativeMsgError::Oversized(n)) => {
                let _ = write_native_message(
                    &mut stdout,
                    &json!({
                        "ok": false,
                        "error": "message_too_large",
                        "message": format!("Message length {n} exceeds limit.")
                    }),
                );
                std::process::exit(1);
            }
            Err(err) => {
                let _ = write_native_message(
                    &mut stdout,
                    &json!({
                        "ok": false,
                        "error": "framing_error",
                        "message": err.to_string()
                    }),
                );
                std::process::exit(1);
            }
        }
    }
}
