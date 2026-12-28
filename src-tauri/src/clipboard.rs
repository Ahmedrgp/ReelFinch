use crate::intake::{extract_youtube_video_id, parse_clipboard_youtube_url};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

pub const EXTENSION_SUPPRESS_MS: u64 = 60_000;
const SELF_COPY_SUPPRESS_MS: u64 = 30_000;

#[derive(Debug, Clone)]
pub struct ClipboardOffer {
    pub video_id: String,
    pub canonical_url: String,
    pub detected_at_ms: u64,
}

#[derive(Default)]
pub struct ClipboardSuppression {
    self_copied_ids: HashMap<String, u64>,
    extension_recent_ids: HashMap<String, u64>,
    dismissed_ids: HashMap<String, u64>,
    last_seen_video_id: Option<String>,
    quiet_mode: bool,
}

impl ClipboardSuppression {
    pub fn set_quiet_mode(&mut self, quiet: bool) {
        self.quiet_mode = quiet;
    }

    pub fn is_quiet_mode(&self) -> bool {
        self.quiet_mode
    }

    /// Record text copied internally by ReelFinch so the listener never prompts on self-copies.
    pub fn record_self_copy(&mut self, text: &str, now: u64) {
        if let Some((vid, _)) = parse_clipboard_youtube_url(text) {
            self.self_copied_ids.insert(vid, now);
        }
    }

    /// Record a URL recently handled via the browser extension (suppress for >= 60s).
    pub fn record_extension_url(&mut self, url: &str, now: u64) {
        if let Some(vid) = extract_youtube_video_id(url) {
            self.extension_recent_ids.insert(vid, now);
        }
    }

    /// Record a dismissed prompt so we don't nag again for that exact clipboard value.
    pub fn record_dismissed(&mut self, video_id: &str, now: u64) {
        self.dismissed_ids.insert(video_id.to_string(), now);
    }

    /// Evaluate a raw clipboard string strictly locally.
    /// Returns `Some(ClipboardOffer)` ONLY if it is a single YouTube URL passing all suppression gates.
    /// Non-YouTube text is discarded immediately and NEVER stored.
    pub fn evaluate_text(
        &mut self,
        raw_text: &str,
        now: u64,
        fullscreen_busy: bool,
        already_in_queue: impl Fn(&str) -> bool,
    ) -> Option<ClipboardOffer> {
        let (vid, canonical_url) = parse_clipboard_youtube_url(raw_text)?;
        if self.quiet_mode || fullscreen_busy {
            return None;
        }
        if self.last_seen_video_id.as_deref() == Some(vid.as_str()) {
            return None;
        }
        if let Some(&ts) = self.self_copied_ids.get(&vid) {
            if now.saturating_sub(ts) < SELF_COPY_SUPPRESS_MS {
                return None;
            }
        }
        if let Some(&ts) = self.extension_recent_ids.get(&vid) {
            if now.saturating_sub(ts) < EXTENSION_SUPPRESS_MS {
                return None;
            }
        }
        if let Some(&ts) = self.dismissed_ids.get(&vid) {
            if now.saturating_sub(ts) < EXTENSION_SUPPRESS_MS {
                return None;
            }
        }
        if already_in_queue(&vid) {
            return None;
        }
        self.last_seen_video_id = Some(vid.clone());
        Some(ClipboardOffer {
            video_id: vid,
            canonical_url,
            detected_at_ms: now,
        })
    }

    pub fn reset_last_seen(&mut self) {
        self.last_seen_video_id = None;
    }
}

/// Detect whether Windows is currently in fullscreen app/game/presentation mode.
#[cfg(windows)]
pub fn is_fullscreen_or_busy() -> bool {
    use windows_sys::Win32::UI::Shell::{
        SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE,
        QUNS_RUNNING_D3D_FULL_SCREEN,
    };
    let mut state: i32 = 0;
    let hr = unsafe { SHQueryUserNotificationState(&mut state) };
    if hr != 0 {
        return false;
    }
    state == QUNS_BUSY || state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE
}

#[cfg(not(windows))]
pub fn is_fullscreen_or_busy() -> bool {
    false
}

/// Read current clipboard Unicode text strictly read-only. Never modifies clipboard.
#[cfg(windows)]
pub fn read_clipboard_unicode_text() -> Option<String> {
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, OpenClipboard,
    };
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;

    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let hdata = GetClipboardData(CF_UNICODETEXT);
        if hdata.is_null() {
            let _ = CloseClipboard();
            return None;
        }
        let ptr = GlobalLock(hdata) as *const u16;
        if ptr.is_null() {
            let _ = CloseClipboard();
            return None;
        }
        // Cap read to 4096 UTF-16 code units to avoid reading huge clipboard blobs.
        let mut len = 0usize;
        while len < 4096 && *ptr.add(len) != 0 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(ptr, len);
        let text = String::from_utf16_lossy(slice);
        let _ = GlobalUnlock(hdata);
        let _ = CloseClipboard();
        Some(text)
    }
}

#[cfg(not(windows))]
pub fn read_clipboard_unicode_text() -> Option<String> {
    None
}

pub struct ClipboardWatcher {
    enabled: Arc<AtomicBool>,
    hwnd: Arc<AtomicIsize>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

#[cfg(windows)]
static CLIP_CALLBACK: Mutex<Option<Arc<dyn Fn(String) + Send + Sync>>> = Mutex::new(None);

#[cfg(windows)]
unsafe extern "system" fn clip_wnd_proc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DefWindowProcW, DestroyWindow, PostQuitMessage, WM_CLIPBOARDUPDATE, WM_CLOSE, WM_DESTROY,
    };
    if msg == WM_CLIPBOARDUPDATE {
        if let Some(raw) = read_clipboard_unicode_text() {
            // Strictly filter immediately on capture thread: non-YouTube content never leaves this function.
            if parse_clipboard_youtube_url(&raw).is_some() {
                if let Ok(g) = CLIP_CALLBACK.lock() {
                    if let Some(cb) = g.as_ref() {
                        cb(raw);
                    }
                }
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

impl Default for ClipboardWatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl ClipboardWatcher {
    pub fn new() -> Self {
        Self {
            enabled: Arc::new(AtomicBool::new(false)),
            hwnd: Arc::new(AtomicIsize::new(0)),
            worker: Mutex::new(None),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Acquire)
    }

    pub fn start<F>(&self, on_youtube_text: F)
    where
        F: Fn(String) + Send + Sync + 'static,
    {
        if self.enabled.swap(true, Ordering::AcqRel) {
            return;
        }
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::DataExchange::AddClipboardFormatListener;
            use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                CreateWindowExW, DispatchMessageW, GetMessageW, RegisterClassExW,
                TranslateMessage, HWND_MESSAGE, MSG, WNDCLASSEXW,
            };

            if let Ok(mut g) = CLIP_CALLBACK.lock() {
                *g = Some(Arc::new(on_youtube_text));
            }
            let hwnd_slot = Arc::clone(&self.hwnd);
            let enabled_c = Arc::clone(&self.enabled);
            let handle = thread::spawn(move || {
                let class_name: Vec<u16> = "ReelFinchClipListenWnd"
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();
                let hinst = unsafe { GetModuleHandleW(std::ptr::null()) };
                let wc = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    style: 0,
                    lpfnWndProc: Some(clip_wnd_proc),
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
                    enabled_c.store(false, Ordering::Release);
                    return;
                }
                unsafe {
                    let _ = AddClipboardFormatListener(hwnd);
                }
                hwnd_slot.store(hwnd as isize, Ordering::Release);
                let mut msg: MSG = unsafe { std::mem::zeroed() };
                while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
                    unsafe {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                unsafe {
                    let _ = windows_sys::Win32::System::DataExchange::RemoveClipboardFormatListener(hwnd);
                }
                hwnd_slot.store(0, Ordering::Release);
            });
            if let Ok(mut g) = self.worker.lock() {
                *g = Some(handle);
            }
        }
        #[cfg(not(windows))]
        {
            let _ = on_youtube_text;
            let _ = now_ms();
        }
    }

    pub fn stop(&self) {
        if !self.enabled.swap(false, Ordering::AcqRel) {
            return;
        }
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
            if let Ok(mut g) = CLIP_CALLBACK.lock() {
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

impl Drop for ClipboardWatcher {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suppression_discards_private_text_and_respects_self_and_extension_copies() {
        let mut sup = ClipboardSuppression::default();
        let t0 = 1_000_000u64;

        // Non-YouTube private text discarded silently
        assert!(sup
            .evaluate_text("my private bank note 12345", t0, false, |_| false)
            .is_none());

        // Self-copy suppressed
        let yt = "https://www.youtube.com/watch?v=AbCdEf12345";
        sup.record_self_copy(yt, t0);
        assert!(sup.evaluate_text(yt, t0 + 1000, false, |_| false).is_none());

        // Extension action suppresses for 60s
        let yt2 = "https://youtu.be/ZyXwVu98765";
        sup.record_extension_url(yt2, t0);
        assert!(sup
            .evaluate_text(yt2, t0 + 30_000, false, |_| false)
            .is_none());
        assert!(sup
            .evaluate_text(yt2, t0 + 61_000, false, |_| false)
            .is_some());

        // Consecutive identical repeat suppressed
        assert!(sup
            .evaluate_text(yt2, t0 + 62_000, false, |_| false)
            .is_none());

        // Quiet mode & fullscreen suppress
        let yt3 = "https://www.youtube.com/watch?v=QwErTy54321";
        assert!(sup.evaluate_text(yt3, t0, true, |_| false).is_none());
        sup.set_quiet_mode(true);
        assert!(sup.evaluate_text(yt3, t0, false, |_| false).is_none());
    }
}
