use crate::error::AppError;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};

pub const DEFAULT_HOTKEY_CHORD: &str = "Ctrl+Shift+Y";
const HOTKEY_ID: i32 = 0x5246; // "RF"

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedHotkey {
    pub modifiers: u32,
    pub vk: u32,
    pub display: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HotkeyStatus {
    pub enabled: bool,
    pub registered: bool,
    pub chord: String,
    pub conflict_error: Option<String>,
}

/// Parse chords such as "Ctrl+Shift+Y", "Ctrl+Alt+V", "Ctrl+Shift+D".
pub fn parse_hotkey_chord(raw: &str) -> Result<ParsedHotkey, AppError> {
    const MOD_ALT: u32 = 0x0001;
    const MOD_CONTROL: u32 = 0x0002;
    const MOD_SHIFT: u32 = 0x0004;
    const MOD_NOREPEAT: u32 = 0x4000;

    let mut modifiers = MOD_NOREPEAT;
    let mut vk: Option<u32> = None;
    let mut parts_norm = Vec::new();

    for part in raw.split('+').map(str::trim).filter(|s| !s.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => {
                modifiers |= MOD_CONTROL;
                parts_norm.push("Ctrl".to_string());
            }
            "alt" => {
                modifiers |= MOD_ALT;
                parts_norm.push("Alt".to_string());
            }
            "shift" => {
                modifiers |= MOD_SHIFT;
                parts_norm.push("Shift".to_string());
            }
            key if key.len() == 1 => {
                let ch = key.as_bytes()[0].to_ascii_uppercase();
                if ch.is_ascii_alphanumeric() {
                    vk = Some(ch as u32);
                    parts_norm.push((ch as char).to_string());
                } else {
                    return Err(AppError::invalid_input(format!("Unsupported hotkey key '{part}'.")));
                }
            }
            f if f.starts_with('f') => {
                let num: u32 = f[1..]
                    .parse()
                    .map_err(|_| AppError::invalid_input(format!("Invalid function key '{part}'.")))?;
                if (1..=12).contains(&num) {
                    vk = Some(0x6F + num); // VK_F1 = 0x70
                    parts_norm.push(format!("F{num}"));
                } else {
                    return Err(AppError::invalid_input(format!("Unsupported function key '{part}'.")));
                }
            }
            _ => {
                return Err(AppError::invalid_input(format!("Unsupported hotkey token '{part}'.")));
            }
        }
    }

    let final_vk = vk.ok_or_else(|| AppError::invalid_input("Hotkey must include a main key (e.g. Y or V)."))?;
    if modifiers == MOD_NOREPEAT {
        return Err(AppError::invalid_input("Hotkey must include at least one modifier (Ctrl, Alt, or Shift)."));
    }

    Ok(ParsedHotkey {
        modifiers,
        vk: final_vk,
        display: parts_norm.join("+"),
    })
}

pub struct GlobalHotkeyManager {
    hwnd: Arc<AtomicIsize>,
    worker: Mutex<Option<JoinHandle<()>>>,
    status: Arc<Mutex<HotkeyStatus>>,
}

#[cfg(windows)]
static HOTKEY_CB: Mutex<Option<Arc<dyn Fn() + Send + Sync>>> = Mutex::new(None);

#[cfg(windows)]
unsafe extern "system" fn hotkey_wnd_proc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DefWindowProcW, DestroyWindow, PostQuitMessage, WM_CLOSE, WM_DESTROY, WM_HOTKEY,
    };
    if msg == WM_HOTKEY && wparam as i32 == HOTKEY_ID {
        if let Ok(g) = HOTKEY_CB.lock() {
            if let Some(cb) = g.as_ref() {
                cb();
            }
        }
        return 0;
    }
    if msg == WM_CLOSE {
        let _ = DestroyWindow(hwnd);
        return 0;
    }
    if msg == WM_DESTROY {
        PostQuitMessage(0);
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

impl Default for GlobalHotkeyManager {
    fn default() -> Self {
        Self::new()
    }
}

impl GlobalHotkeyManager {
    pub fn new() -> Self {
        Self {
            hwnd: Arc::new(AtomicIsize::new(0)),
            worker: Mutex::new(None),
            status: Arc::new(Mutex::new(HotkeyStatus {
                enabled: false,
                registered: false,
                chord: DEFAULT_HOTKEY_CHORD.to_string(),
                conflict_error: None,
            })),
        }
    }

    pub fn status(&self) -> HotkeyStatus {
        self.status
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    /// Register global shortcut cleanly; on conflict (`ERROR_HOTKEY_ALREADY_REGISTERED` 1409),
    /// returns `Err` and records `conflict_error` without leaving the toggle silently enabled.
    pub fn register<F>(&self, chord: &str, on_trigger: F) -> Result<HotkeyStatus, AppError>
    where
        F: Fn() + Send + Sync + 'static,
    {
        self.unregister();
        let parsed = parse_hotkey_chord(chord)?;

        #[cfg(windows)]
        {
            use windows_sys::Win32::Foundation::{GetLastError, ERROR_HOTKEY_ALREADY_REGISTERED};
            use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                CreateWindowExW, DispatchMessageW, GetMessageW, RegisterClassExW,
                TranslateMessage, HWND_MESSAGE, MSG, WNDCLASSEXW,
            };

            if let Ok(mut g) = HOTKEY_CB.lock() {
                *g = Some(Arc::new(on_trigger));
            }
            let (tx, rx) = mpsc::channel::<Result<(), AppError>>();
            let hwnd_slot = Arc::clone(&self.hwnd);
            let mods = parsed.modifiers;
            let vk = parsed.vk;
            let display = parsed.display.clone();

            let handle = thread::spawn(move || {
                let class_name: Vec<u16> = "ReelFinchGlobalHotkeyWnd"
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();
                let hinst = unsafe { GetModuleHandleW(std::ptr::null()) };
                let wc = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    style: 0,
                    lpfnWndProc: Some(hotkey_wnd_proc),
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
                    let _ = tx.send(Err(AppError::internal("Failed creating hotkey message window.")));
                    return;
                }
                let ok = unsafe { RegisterHotKey(hwnd, HOTKEY_ID, mods, vk) };
                if ok == 0 {
                    let code = unsafe { GetLastError() };
                    unsafe {
                        let _ = windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd);
                    }
                    let err_msg = if code == ERROR_HOTKEY_ALREADY_REGISTERED {
                        format!(
                            "Shortcut {display} is already in use by another application."
                        )
                    } else {
                        format!("Failed registering shortcut {display} (Win32 error {code}).")
                    };
                    let _ = tx.send(Err(AppError::new("hotkey_conflict", err_msg)));
                    return;
                }
                hwnd_slot.store(hwnd as isize, Ordering::Release);
                let _ = tx.send(Ok(()));

                let mut msg: MSG = unsafe { std::mem::zeroed() };
                while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
                    unsafe {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                unsafe {
                    let _ = UnregisterHotKey(hwnd, HOTKEY_ID);
                }
                hwnd_slot.store(0, Ordering::Release);
            });

            let reg_res = rx
                .recv()
                .map_err(|_| AppError::internal("Hotkey worker stopped unexpectedly."))?;

            match reg_res {
                Ok(()) => {
                    if let Ok(mut w) = self.worker.lock() {
                        *w = Some(handle);
                    }
                    let st = HotkeyStatus {
                        enabled: true,
                        registered: true,
                        chord: parsed.display,
                        conflict_error: None,
                    };
                    if let Ok(mut g) = self.status.lock() {
                        *g = st.clone();
                    }
                    Ok(st)
                }
                Err(e) => {
                    let _ = handle.join();
                    if let Ok(mut g) = HOTKEY_CB.lock() {
                        *g = None;
                    }
                    let st = HotkeyStatus {
                        enabled: false,
                        registered: false,
                        chord: parsed.display,
                        conflict_error: Some(e.message.clone()),
                    };
                    if let Ok(mut g) = self.status.lock() {
                        *g = st;
                    }
                    Err(e)
                }
            }
        }
        #[cfg(not(windows))]
        {
            let _ = on_trigger;
            let st = HotkeyStatus {
                enabled: false,
                registered: false,
                chord: parsed.display,
                conflict_error: Some("Global shortcuts are only supported on Windows.".to_string()),
            };
            if let Ok(mut g) = self.status.lock() {
                *g = st.clone();
            }
            Ok(st)
        }
    }

    pub fn unregister(&self) {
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
            if let Ok(mut g) = HOTKEY_CB.lock() {
                *g = None;
            }
        }
        if let Ok(mut w) = self.worker.lock() {
            if let Some(h) = w.take() {
                let _ = h.join();
            }
        }
        if let Ok(mut g) = self.status.lock() {
            g.enabled = false;
            g.registered = false;
            g.conflict_error = None;
        }
    }
}

impl Drop for GlobalHotkeyManager {
    fn drop(&mut self) {
        self.unregister();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkey_parser_validates_chords() {
        let p = parse_hotkey_chord("ctrl+shift+y").unwrap();
        assert_eq!(p.display, "Ctrl+Shift+Y");
        assert_eq!(p.vk, b'Y' as u32);
        let f = parse_hotkey_chord("Ctrl+Alt+F9").unwrap();
        assert_eq!(f.display, "Ctrl+Alt+F9");
        assert!(parse_hotkey_chord("Y").is_err());
        assert!(parse_hotkey_chord("Ctrl+").is_err());
    }
}
