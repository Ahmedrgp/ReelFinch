use crate::bridge::{constant_time_token_eq, generate_csprng_hex_32};
use crate::error::AppError;
use crate::models::{PostQueueAction, WindowsIntegrationStatus};
use crate::queue::PowerActionExecutor;
use crate::store::atomic_write;
use crate::verify::validate_media_url;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use url::Url;

const MAX_PROTOCOL_URI_BYTES: usize = 4096;
const STARTUP_VALUE_NAME: &str = "ReelFinch";
const DEFAULT_RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const DEFAULT_CLASSES_SUBKEY: &str = r"Software\Classes";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedProtocolAction {
    pub scheme: String,
    pub action: String,
    pub url: String,
    pub mode: Option<String>,
    pub quality: Option<String>,
}

/// Strictly parse `reelfinch://` and legacy `byload://` protocol URIs.
/// Rejects dangerous inner URL schemes (`javascript:`, `file:`, etc.), blank, or malformed URIs.
pub fn parse_protocol_uri(raw: &str) -> Result<ParsedProtocolAction, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_PROTOCOL_URI_BYTES {
        return Err(AppError::invalid_input("Protocol URI is empty or oversized."));
    }
    let parsed = Url::parse(trimmed)
        .map_err(|_| AppError::invalid_input("Malformed protocol URI."))?;
    let scheme = parsed.scheme().to_ascii_lowercase();
    if scheme != "reelfinch" && scheme != "byload" {
        return Err(AppError::invalid_input(format!(
            "Unsupported protocol scheme '{scheme}'. Expected reelfinch:// or byload://."
        )));
    }
    let action = parsed
        .host_str()
        .unwrap_or("open")
        .trim()
        .to_ascii_lowercase();
    if !matches!(action.as_str(), "open" | "download" | "enqueue" | "preview" | "") {
        return Err(AppError::invalid_input(format!(
            "Unsupported protocol action '{action}'."
        )));
    }

    let mut target_url: Option<String> = None;
    let mut mode: Option<String> = None;
    let mut quality: Option<String> = None;

    for (k, v) in parsed.query_pairs() {
        match k.to_ascii_lowercase().as_str() {
            "url" | "u" => {
                if !v.trim().is_empty() {
                    target_url = Some(v.trim().to_string());
                }
            }
            "mode" | "type" | "format" => {
                let m = v.trim().to_ascii_lowercase();
                if matches!(m.as_str(), "video" | "mp4" | "audio" | "mp3" | "playlist" | "preview" | "thumbnail") {
                    mode = Some(m);
                }
            }
            "quality" | "q" => {
                let q = v.trim().to_ascii_lowercase();
                if !q.is_empty() && q.len() <= 12 && q.chars().all(|c| c.is_ascii_alphanumeric()) {
                    quality = Some(q);
                }
            }
            _ => {}
        }
    }

    let raw_target = target_url
        .ok_or_else(|| AppError::invalid_input("Protocol URI is missing required 'url' parameter."))?;
    let valid_target = validate_media_url(&raw_target)?;

    Ok(ParsedProtocolAction {
        scheme,
        action: if action.is_empty() { "open".to_string() } else { action },
        url: valid_target,
        mode,
        quality,
    })
}

// ---------- HKCU Registry Helpers (with REELFINCH_REG_TEST_SUBKEY isolation) ----------

pub fn test_registry_root() -> Option<String> {
    std::env::var("REELFINCH_REG_TEST_SUBKEY")
        .or_else(|_| std::env::var("REELFINCH_TEST_REG_BASE"))
        .ok()
        .map(|s| s.trim().trim_matches('\\').to_string())
        .filter(|s| !s.is_empty())
}

pub fn startup_run_subkey() -> String {
    match test_registry_root() {
        Some(base) => format!(r"{base}\Run"),
        None => DEFAULT_RUN_SUBKEY.to_string(),
    }
}

pub fn protocol_scheme_subkey(scheme: &str) -> String {
    match test_registry_root() {
        Some(base) => format!(r"{base}\Classes\{scheme}"),
        None => format!(r"{DEFAULT_CLASSES_SUBKEY}\{scheme}"),
    }
}

#[cfg(windows)]
pub fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
pub fn hkcu_read_sz(subkey: &str, value_name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_SZ,
    };
    let sub_w = to_wide_null(subkey);
    let mut hkey: HKEY = std::ptr::null_mut();
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, sub_w.as_ptr(), 0, KEY_READ, &mut hkey) };
    if status != 0 || hkey.is_null() {
        return None;
    }
    let val_w = to_wide_null(value_name);
    let mut vtype: u32 = 0;
    let mut buf = vec![0u16; 1024];
    let mut bytes = (buf.len() * 2) as u32;
    let q = unsafe {
        RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            std::ptr::null_mut(),
            &mut vtype,
            buf.as_mut_ptr() as *mut u8,
            &mut bytes,
        )
    };
    unsafe { RegCloseKey(hkey) };
    if q != 0 || vtype != REG_SZ {
        return None;
    }
    let units = (bytes as usize) / 2;
    let slice = &buf[..units.min(buf.len())];
    let clean: Vec<u16> = slice.iter().copied().take_while(|&c| c != 0).collect();
    Some(String::from_utf16_lossy(&clean))
}

#[cfg(windows)]
pub fn hkcu_write_sz(subkey: &str, value_name: &str, data: &str) -> Result<(), AppError> {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_WRITE,
        REG_OPTION_NON_VOLATILE, REG_SZ,
    };
    let sub_w = to_wide_null(subkey);
    let mut hkey: HKEY = std::ptr::null_mut();
    let mut disp: u32 = 0;
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            sub_w.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            std::ptr::null(),
            &mut hkey,
            &mut disp,
        )
    };
    if status != 0 || hkey.is_null() {
        return Err(AppError::io(format!(
            "RegCreateKeyExW failed for HKCU\\{subkey} (error {status})"
        )));
    }
    let val_w = to_wide_null(value_name);
    let data_w = to_wide_null(data);
    let wstatus = unsafe {
        RegSetValueExW(
            hkey,
            val_w.as_ptr(),
            0,
            REG_SZ,
            data_w.as_ptr() as *const u8,
            (data_w.len() * 2) as u32,
        )
    };
    unsafe { RegCloseKey(hkey) };
    if wstatus != 0 {
        return Err(AppError::io(format!(
            "RegSetValueExW failed for HKCU\\{subkey} (error {wstatus})"
        )));
    }
    Ok(())
}

#[cfg(windows)]
pub fn hkcu_delete_value(subkey: &str, value_name: &str) -> Result<(), AppError> {
    use windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
    };
    let sub_w = to_wide_null(subkey);
    let mut hkey: HKEY = std::ptr::null_mut();
    let status =
        unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, sub_w.as_ptr(), 0, KEY_SET_VALUE, &mut hkey) };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    if status != 0 || hkey.is_null() {
        return Err(AppError::io(format!(
            "RegOpenKeyExW failed for HKCU\\{subkey} (error {status})"
        )));
    }
    let val_w = to_wide_null(value_name);
    let dstatus = unsafe { RegDeleteValueW(hkey, val_w.as_ptr()) };
    unsafe { RegCloseKey(hkey) };
    if dstatus != 0 && dstatus != ERROR_FILE_NOT_FOUND {
        return Err(AppError::io(format!(
            "RegDeleteValueW failed for HKCU\\{subkey} (error {dstatus})"
        )));
    }
    Ok(())
}

#[cfg(windows)]
pub fn hkcu_delete_tree(subkey: &str) -> Result<(), AppError> {
    use windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows_sys::Win32::System::Registry::{RegDeleteTreeW, HKEY_CURRENT_USER};
    let sub_w = to_wide_null(subkey);
    let status = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, sub_w.as_ptr()) };
    if status != 0 && status != ERROR_FILE_NOT_FOUND {
        return Err(AppError::io(format!(
            "RegDeleteTreeW failed for HKCU\\{subkey} (error {status})"
        )));
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn hkcu_read_sz(_subkey: &str, _value_name: &str) -> Option<String> {
    None
}
#[cfg(not(windows))]
pub fn hkcu_write_sz(_subkey: &str, _value_name: &str, _data: &str) -> Result<(), AppError> {
    Ok(())
}
#[cfg(not(windows))]
pub fn hkcu_delete_value(_subkey: &str, _value_name: &str) -> Result<(), AppError> {
    Ok(())
}
#[cfg(not(windows))]
pub fn hkcu_delete_tree(_subkey: &str) -> Result<(), AppError> {
    Ok(())
}

pub fn is_startup_registry_present() -> bool {
    hkcu_read_sz(&startup_run_subkey(), STARTUP_VALUE_NAME)
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
}

/// Strictly opt-in Windows Startup registration. When `enabled == false`, removes value if present
/// and NEVER creates new keys.
pub fn apply_startup_setting(enabled: bool, exe_path: &Path) -> Result<bool, AppError> {
    let subkey = startup_run_subkey();
    if enabled {
        let cmd = format!("\"{}\" --minimized", exe_path.to_string_lossy());
        hkcu_write_sz(&subkey, STARTUP_VALUE_NAME, &cmd)?;
        Ok(true)
    } else {
        hkcu_delete_value(&subkey, STARTUP_VALUE_NAME)?;
        Ok(false)
    }
}

pub fn is_protocol_registered(scheme: &str) -> bool {
    let cmd_key = format!(r"{}\shell\open\command", protocol_scheme_subkey(scheme));
    hkcu_read_sz(&cmd_key, "")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
}

pub fn register_protocols(exe_path: &Path) -> Result<(), AppError> {
    let cmd = format!("\"{}\" \"%1\"", exe_path.to_string_lossy());
    for (scheme, label) in [
        ("reelfinch", "URL:ReelFinch Protocol"),
        ("byload", "URL:BYload Legacy Protocol (ReelFinch)"),
    ] {
        let root = protocol_scheme_subkey(scheme);
        hkcu_write_sz(&root, "", label)?;
        hkcu_write_sz(&root, "URL Protocol", "")?;
        hkcu_write_sz(&format!(r"{root}\DefaultIcon"), "", &format!("\"{}\",0", exe_path.to_string_lossy()))?;
        hkcu_write_sz(&format!(r"{root}\shell\open\command"), "", &cmd)?;
    }
    Ok(())
}

pub fn unregister_protocols() -> Result<(), AppError> {
    for scheme in ["reelfinch", "byload"] {
        hkcu_delete_tree(&protocol_scheme_subkey(scheme))?;
    }
    Ok(())
}

pub fn get_windows_integration_status(start_with_windows_setting: bool) -> WindowsIntegrationStatus {
    WindowsIntegrationStatus {
        start_with_windows: start_with_windows_setting,
        startup_registry_present: is_startup_registry_present(),
        reelfinch_protocol_registered: is_protocol_registered("reelfinch"),
        byload_protocol_registered: is_protocol_registered("byload"),
        registry_base_override: test_registry_root().is_some(),
    }
}

// ---------- Single-Instance Mutex + Loopback IPC ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
struct IpcEndpointInfo {
    port: u16,
    token: String,
    pid: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct IpcForwardMessage {
    token: String,
    args: Vec<String>,
}

pub struct SingleInstanceGuard {
    #[cfg(windows)]
    mutex_handle: isize,
    ipc_file: PathBuf,
    shutdown: Arc<AtomicBool>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

pub enum SingleInstanceOutcome {
    Primary(SingleInstanceGuard),
    SecondaryForwarded,
}

fn data_dir_mutex_name(data_dir: &Path) -> String {
    let canon = std::fs::canonicalize(data_dir).unwrap_or_else(|_| data_dir.to_path_buf());
    let norm = canon.to_string_lossy().to_ascii_lowercase();
    let digest = Sha256::digest(norm.as_bytes());
    let mut hex = String::with_capacity(16);
    for b in &digest[..8] {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    format!(r"Local\ReelFinch_SingleInstance_{hex}")
}

/// Acquire a per-data-dir Windows named mutex. If another primary instance already owns it,
/// forward CLI args over authenticated loopback IPC and return `SecondaryForwarded`.
pub fn acquire_single_instance(
    data_dir: &Path,
    cli_args: &[String],
) -> Result<SingleInstanceOutcome, AppError> {
    let ipc_file = data_dir.join("ipc_port.json");

    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
        use windows_sys::Win32::System::Threading::CreateMutexW;

        let mutex_name = data_dir_mutex_name(data_dir);
        let wide = to_wide_null(&mutex_name);
        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, wide.as_ptr()) };
        if handle.is_null() {
            return Err(AppError::internal("CreateMutexW failed for single-instance lock"));
        }
        let err = unsafe { GetLastError() };
        if err == ERROR_ALREADY_EXISTS {
            unsafe { CloseHandle(handle) };
            let _ = forward_args_to_primary(&ipc_file, cli_args);
            return Ok(SingleInstanceOutcome::SecondaryForwarded);
        }
        Ok(SingleInstanceOutcome::Primary(SingleInstanceGuard {
            mutex_handle: handle as isize,
            ipc_file,
            shutdown: Arc::new(AtomicBool::new(false)),
            worker: Mutex::new(None),
        }))
    }

    #[cfg(not(windows))]
    {
        let _ = cli_args;
        Ok(SingleInstanceOutcome::Primary(SingleInstanceGuard {
            ipc_file,
            shutdown: Arc::new(AtomicBool::new(false)),
            worker: Mutex::new(None),
        }))
    }
}

impl SingleInstanceGuard {
    pub fn start_ipc_listener<F>(&self, on_args: F) -> Result<u16, AppError>
    where
        F: Fn(Vec<String>) + Send + Sync + 'static,
    {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .map_err(|e| AppError::io(format!("Bind single-instance IPC failed: {e}")))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| AppError::io(format!("Configure single-instance IPC failed: {e}")))?;
        let port = listener
            .local_addr()
            .map_err(|e| AppError::io(format!("Query IPC addr failed: {e}")))?
            .port();
        let token = generate_csprng_hex_32();
        let info = IpcEndpointInfo {
            port,
            token: token.clone(),
            pid: std::process::id(),
        };
        if let Ok(bytes) = serde_json::to_vec_pretty(&info) {
            let _ = atomic_write(&self.ipc_file, &bytes);
        }

        let shutdown = Arc::clone(&self.shutdown);
        let cb = Arc::new(on_args);
        let handle = thread::spawn(move || {
            while !shutdown.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                        let mut buf = Vec::new();
                        let mut chunk = [0u8; 1024];
                        loop {
                            match stream.read(&mut chunk) {
                                Ok(0) => break,
                                Ok(n) => {
                                    buf.extend_from_slice(&chunk[..n]);
                                    if buf.len() > 16_384 || buf.ends_with(b"\n") {
                                        break;
                                    }
                                }
                                Err(_) => break,
                            }
                        }
                        if let Ok(msg) = serde_json::from_slice::<IpcForwardMessage>(&buf) {
                            if constant_time_token_eq(&token, &msg.token) {
                                let _ = stream.write_all(b"OK\n");
                                cb(msg.args);
                            } else {
                                let _ = stream.write_all(b"ERR\n");
                            }
                        }
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(30));
                    }
                    Err(_) => {
                        thread::sleep(Duration::from_millis(50));
                    }
                }
            }
        });
        if let Ok(mut guard) = self.worker.lock() {
            *guard = Some(handle);
        }
        Ok(port)
    }

    pub fn stop(&self) {
        self.shutdown.store(true, Ordering::Release);
        if let Ok(mut guard) = self.worker.lock() {
            if let Some(h) = guard.take() {
                let _ = h.join();
            }
        }
        let _ = std::fs::remove_file(&self.ipc_file);
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        self.stop();
        #[cfg(windows)]
        {
            if self.mutex_handle != 0 {
                unsafe {
                    let _ = windows_sys::Win32::Foundation::CloseHandle(
                        self.mutex_handle as windows_sys::Win32::Foundation::HANDLE,
                    );
                }
                self.mutex_handle = 0;
            }
        }
    }
}

fn forward_args_to_primary(ipc_file: &Path, args: &[String]) -> Result<(), AppError> {
    // Wait briefly if primary is still writing ipc_port.json.
    for _ in 0..20 {
        if let Ok(raw) = std::fs::read(ipc_file) {
            if let Ok(info) = serde_json::from_slice::<IpcEndpointInfo>(&raw) {
                if let Ok(mut stream) = TcpStream::connect(("127.0.0.1", info.port)) {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                    let msg = IpcForwardMessage {
                        token: info.token,
                        args: args.to_vec(),
                    };
                    if let Ok(mut payload) = serde_json::to_vec(&msg) {
                        payload.push(b'\n');
                        let _ = stream.write_all(&payload);
                        let mut ack = [0u8; 16];
                        let _ = stream.read(&mut ack);
                        return Ok(());
                    }
                }
            }
        }
        thread::sleep(Duration::from_millis(50));
    }
    Err(AppError::io("Could not forward handoff args to running ReelFinch instance."))
}

// ---------- Windows WM_POWERBROADCAST Wake Listener ----------

pub struct PowerBroadcastListener {
    #[cfg(windows)]
    hwnd: Arc<std::sync::atomic::AtomicIsize>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

#[cfg(windows)]
static WAKE_CALLBACK: Mutex<Option<Arc<dyn Fn() + Send + Sync>>> = Mutex::new(None);

#[cfg(windows)]
unsafe extern "system" fn power_wnd_proc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DefWindowProcW, PostQuitMessage, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, WM_CLOSE,
        WM_DESTROY, WM_POWERBROADCAST,
    };
    if msg == WM_POWERBROADCAST {
        let wp = wparam as u32;
        if wp == PBT_APMRESUMEAUTOMATIC || wp == PBT_APMRESUMESUSPEND {
            if let Ok(guard) = WAKE_CALLBACK.lock() {
                if let Some(cb) = guard.as_ref() {
                    cb();
                }
            }
        }
        return 1;
    }
    if msg == WM_CLOSE {
        let _ = windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd);
        return 0;
    }
    if msg == WM_DESTROY {
        PostQuitMessage(0);
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

impl PowerBroadcastListener {
    pub fn start<F>(on_wake: F) -> Self
    where
        F: Fn() + Send + Sync + 'static,
    {
        #[cfg(windows)]
        {
            if let Ok(mut g) = WAKE_CALLBACK.lock() {
                *g = Some(Arc::new(on_wake));
            }
            let hwnd_slot = Arc::new(std::sync::atomic::AtomicIsize::new(0));
            let hwnd_c = Arc::clone(&hwnd_slot);
            let handle = thread::spawn(move || {
                use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
                use windows_sys::Win32::UI::WindowsAndMessaging::{
                    CreateWindowExW, DispatchMessageW, GetMessageW, RegisterClassExW,
                    TranslateMessage, HWND_MESSAGE, MSG, WNDCLASSEXW,
                };
                let class_name = to_wide_null("ReelFinchPowerBroadcastHiddenWnd");
                let hinst = unsafe { GetModuleHandleW(std::ptr::null()) };
                let wc = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    style: 0,
                    lpfnWndProc: Some(power_wnd_proc),
                    cbClsExtra: 0,
                    cbWndExtra: 0,
                    hInstance: hinst,
                    hIcon: std::ptr::null_mut(),
                    hCursor: std::ptr::null_mut(),
                    hbrBackground: std::ptr::null_mut(),
                    lpszMenuName: std::ptr::null(),
                    lpszClassName: class_name.as_ptr(),
                    hIconSm: std::ptr::null_mut(),
                };
                unsafe {
                    let _ = RegisterClassExW(&wc);
                }
                let hwnd = unsafe {
                    CreateWindowExW(
                        0,
                        class_name.as_ptr(),
                        class_name.as_ptr(),
                        0,
                        0,
                        0,
                        0,
                        0,
                        HWND_MESSAGE,
                        std::ptr::null_mut(),
                        hinst,
                        std::ptr::null(),
                    )
                };
                if hwnd.is_null() {
                    return;
                }
                hwnd_c.store(hwnd as isize, Ordering::Release);
                let mut msg: MSG = unsafe { std::mem::zeroed() };
                while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
                    unsafe {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                hwnd_c.store(0, Ordering::Release);
            });
            Self {
                hwnd: hwnd_slot,
                worker: Mutex::new(Some(handle)),
            }
        }
        #[cfg(not(windows))]
        {
            let _ = on_wake;
            Self {
                worker: Mutex::new(None),
            }
        }
    }

    pub fn stop(&self) {
        #[cfg(windows)]
        {
            let raw = self.hwnd.swap(0, Ordering::AcqRel);
            if raw != 0 {
                unsafe {
                    let _ = windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                        raw as windows_sys::Win32::Foundation::HWND,
                        windows_sys::Win32::UI::WindowsAndMessaging::WM_CLOSE,
                        0,
                        0,
                    );
                }
            }
            if let Ok(mut g) = WAKE_CALLBACK.lock() {
                *g = None;
            }
        }
        if let Ok(mut g) = self.worker.lock() {
            if let Some(h) = g.take() {
                let _ = h.join();
            }
        }
    }
}

impl Drop for PowerBroadcastListener {
    fn drop(&mut self) {
        self.stop();
    }
}

// ---------- Host Power Action Executor (honoring REELFINCH_POWER_ACTION_DRYRUN=1) ----------

pub struct HostPowerExecutor;

impl PowerActionExecutor for HostPowerExecutor {
    fn execute(&self, action: PostQueueAction) -> Result<String, AppError> {
        let dry_run = std::env::var("REELFINCH_POWER_ACTION_DRYRUN")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        if dry_run {
            return Ok(format!("dry_run:{action:?}"));
        }
        match action {
            PostQueueAction::None => Ok("none".to_string()),
            PostQueueAction::Exit => Ok("exit".to_string()),
            PostQueueAction::Sleep => {
                #[cfg(windows)]
                {
                    let ok = unsafe {
                        windows_sys::Win32::System::Power::SetSuspendState(0, 0, 0)
                    };
                    if ok != 0 {
                        Ok("sleep_executed".to_string())
                    } else {
                        Err(AppError::process("Windows SetSuspendState failed."))
                    }
                }
                #[cfg(not(windows))]
                Ok("sleep_unsupported".to_string())
            }
            PostQueueAction::Shutdown => {
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    let status = std::process::Command::new("shutdown.exe")
                        .args(["/s", "/t", "0"])
                        .creation_flags(0x0800_0000)
                        .status()
                        .map_err(|e| AppError::process(format!("shutdown.exe failed: {e}")))?;
                    if status.success() {
                        Ok("shutdown_executed".to_string())
                    } else {
                        Err(AppError::process("shutdown.exe returned non-zero status."))
                    }
                }
                #[cfg(not(windows))]
                Ok("shutdown_unsupported".to_string())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_parser_accepts_reelfinch_and_byload_and_rejects_dangerous_uris() {
        let ok1 = parse_protocol_uri(
            "reelfinch://open?url=https%3A%2F%2Fexample.com%2Fwatch%3Fv%3D123&mode=video&quality=1080",
        )
        .unwrap();
        assert_eq!(ok1.scheme, "reelfinch");
        assert_eq!(ok1.action, "open");
        assert_eq!(ok1.url, "https://example.com/watch?v=123");
        assert_eq!(ok1.mode.as_deref(), Some("video"));
        assert_eq!(ok1.quality.as_deref(), Some("1080"));

        let ok2 = parse_protocol_uri("byload://open?url=http%3A%2F%2F127.0.0.1%2Fclip.mp4&mode=audio").unwrap();
        assert_eq!(ok2.scheme, "byload");
        assert_eq!(ok2.mode.as_deref(), Some("audio"));

        assert!(parse_protocol_uri("reelfinch://open?url=javascript:alert(1)").is_err());
        assert!(parse_protocol_uri("byload://open?url=file:///C:/Windows/win.ini").is_err());
        assert!(parse_protocol_uri("reelfinch://open").is_err());
        assert!(parse_protocol_uri("javascript:alert(1)").is_err());
        assert!(parse_protocol_uri("").is_err());
    }

    #[test]
    fn isolated_hkcu_registry_startup_opt_in_and_protocols() {
        let test_sub = format!(
            r"Software\ReelFinchTest\rf05_{}",
            uuid::Uuid::new_v4().simple()
        );
        std::env::set_var("REELFINCH_REG_TEST_SUBKEY", &test_sub);

        let fake_exe = PathBuf::from(r"D:\ytdn\ReelFinch\reelfinch.exe");

        // Initially absent: disabling MUST NOT create any key.
        assert!(!is_startup_registry_present());
        assert!(!apply_startup_setting(false, &fake_exe).unwrap());
        assert!(!is_startup_registry_present());

        // Explicit opt-in writes isolated test subkey; opt-out removes cleanly.
        assert!(apply_startup_setting(true, &fake_exe).unwrap());
        assert!(is_startup_registry_present());
        assert!(!apply_startup_setting(false, &fake_exe).unwrap());
        assert!(!is_startup_registry_present());

        // Protocols register and unregister cleanly under isolated test subkey.
        assert!(!is_protocol_registered("reelfinch"));
        assert!(!is_protocol_registered("byload"));
        register_protocols(&fake_exe).unwrap();
        assert!(is_protocol_registered("reelfinch"));
        assert!(is_protocol_registered("byload"));
        unregister_protocols().unwrap();
        assert!(!is_protocol_registered("reelfinch"));
        assert!(!is_protocol_registered("byload"));

        let _ = hkcu_delete_tree(&test_sub);
        std::env::remove_var("REELFINCH_REG_TEST_SUBKEY");
    }
}
