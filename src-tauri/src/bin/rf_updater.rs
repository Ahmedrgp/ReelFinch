#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use reelfinch_lib::app_updater::{apply_portable_zip_with_rollback, reverify_staged_artifact};
use reelfinch_lib::update_tx::{
    apply_staged_core_update, commit_update_tx, read_health_ok_signal, recover_interrupted_tx,
    rollback_after_crash, DEFAULT_HEALTH_TIMEOUT_SECS,
};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

fn parse_arg(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

#[cfg(windows)]
fn wait_for_pid_exit(pid: u32, max_wait: Duration) {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
    };
    let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
    if handle.is_null() {
        return;
    }
    let deadline = Instant::now() + max_wait;
    while Instant::now() < deadline {
        let rc = unsafe { WaitForSingleObject(handle, 200) };
        if rc == WAIT_OBJECT_0 {
            break;
        }
    }
    unsafe { CloseHandle(handle) };
}

#[cfg(not(windows))]
fn wait_for_pid_exit(_pid: u32, _max_wait: Duration) {
    thread::sleep(Duration::from_millis(500));
}

// ---------- Branded Native Win32 Swap Helper Window (Zero WebView2, DPI-Aware) ----------

#[derive(Clone)]
struct HelperUiState {
    lang: String,
    dark: bool,
    message: String,
    is_error: bool,
}

#[cfg(windows)]
mod win32_ui {
    use super::*;
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    use windows_sys::Win32::Graphics::Gdi::{
        BeginPaint, CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint,
        FillRect, InvalidateRect, Polygon, RoundRect, SelectObject, SetBkMode, SetTextColor,
        DT_CENTER, DT_END_ELLIPSIS, DT_NOPREFIX, DT_RTLREADING, DT_SINGLELINE, DT_VCENTER,
        DT_WORDBREAK, PAINTSTRUCT, PS_SOLID, TRANSPARENT,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
        GetMessageW, GetSystemMetrics, LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassW,
        SetForegroundWindow, ShowWindow, TranslateMessage, BS_PUSHBUTTON, CS_HREDRAW,
        CS_VREDRAW, IDC_ARROW, MSG, SM_CXSCREEN, SM_CYSCREEN, SW_SHOW, WM_CLOSE, WM_COMMAND,
        WM_DESTROY, WM_PAINT, WNDCLASSW, WS_CAPTION, WS_CHILD, WS_EX_TOPMOST, WS_MINIMIZEBOX,
        WS_SYSMENU, WS_VISIBLE,
    };

    const WM_APP_UPDATE_UI: u32 = 0x8000 + 41;
    const BTN_OK_ID: usize = 101;
    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;

    #[link(name = "user32")]
    extern "system" {
        fn SetProcessDpiAwarenessContext(value: isize) -> i32;
        fn GetDpiForWindow(hwnd: HWND) -> u32;
        fn GetDpiForSystem() -> u32;
        fn AdjustWindowRectExForDpi(
            lp_rect: *mut RECT,
            dw_style: u32,
            b_menu: i32,
            dw_ex_style: u32,
            dpi: u32,
        ) -> i32;
    }

    static UI_STATE: Mutex<Option<HelperUiState>> = Mutex::new(None);
    static OK_BTN_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

    fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
        (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
    }

    fn to_wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn scale_px(px: i32, dpi: u32) -> i32 {
        ((px as i64 * dpi as i64 + 48) / 96) as i32
    }

    fn draw_finch_mark(hdc: *mut c_void, ox: i32, oy: i32, size: i32) {
        let poly = |pts: &[(f32, f32)], color: COLORREF| {
            let scaled: Vec<POINT> = pts
                .iter()
                .map(|(x, y)| POINT {
                    x: ox + ((x * size as f32) / 100.0).round() as i32,
                    y: oy + ((y * size as f32) / 100.0).round() as i32,
                })
                .collect();
            unsafe {
                let brush = CreateSolidBrush(color);
                let pen = CreatePen(PS_SOLID, 0, color);
                let old_b = SelectObject(hdc, brush as *mut c_void);
                let old_p = SelectObject(hdc, pen as *mut c_void);
                let _ = Polygon(hdc, scaled.as_ptr(), scaled.len() as i32);
                SelectObject(hdc, old_b);
                SelectObject(hdc, old_p);
                let _ = DeleteObject(brush as *mut c_void);
                let _ = DeleteObject(pen as *mut c_void);
            }
        };

        // Folded-finch silhouette without play triangle, crisp geometric facets.
        poly(&[(4.0, 77.0), (34.0, 42.0), (43.0, 60.0), (10.0, 79.0)], rgb(0xDC, 0x56, 0x10));
        poly(&[(4.0, 77.0), (10.0, 79.0), (28.0, 70.0), (34.0, 54.0)], rgb(0xB0, 0x38, 0x06));
        poly(&[(30.0, 62.0), (58.0, 60.0), (29.0, 95.0), (26.0, 90.0)], rgb(0xDC, 0x56, 0x10));
        poly(&[(29.0, 95.0), (58.0, 60.0), (47.0, 75.0)], rgb(0xB0, 0x38, 0x06));
        poly(&[(40.0, 27.0), (73.0, 30.0), (59.0, 64.0), (24.0, 66.0), (32.0, 41.0)], rgb(0xFF, 0x81, 0x2D));
        poly(&[(73.0, 30.0), (77.0, 46.0), (59.0, 64.0)], rgb(0xDC, 0x56, 0x10));
        poly(&[(73.0, 30.0), (56.0, 46.0), (59.0, 64.0)], rgb(0xF4, 0x6C, 0x18));
        poly(&[(40.0, 27.0), (61.0, 18.0), (73.0, 30.0), (54.0, 33.0)], rgb(0xFF, 0x96, 0x44));
        poly(&[(48.0, 11.0), (70.0, 9.0), (83.0, 16.0), (61.0, 20.0), (40.0, 27.0)], rgb(0xFF, 0x96, 0x44));
        poly(&[(61.0, 20.0), (83.0, 16.0), (95.0, 25.0), (75.0, 28.0), (73.0, 30.0)], rgb(0xFF, 0x81, 0x2D));
        poly(&[(75.0, 28.0), (95.0, 25.0), (77.0, 23.0)], rgb(0xB0, 0x38, 0x06));
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_APP_UPDATE_UI => {
                let st_opt = UI_STATE.lock().ok().and_then(|g| g.clone());
                if let Some(st) = st_opt {
                    let btn_raw = OK_BTN_HWND.load(Ordering::Acquire);
                    if st.is_error && btn_raw != 0 {
                        let _ = ShowWindow(btn_raw as HWND, SW_SHOW);
                    }
                    let _ = InvalidateRect(hwnd, std::ptr::null(), 1);
                }
                0
            }
            WM_COMMAND => {
                let ctrl_id = (wparam & 0xFFFF) as usize;
                let notify_code = (wparam >> 16) & 0xFFFF;
                if ctrl_id == BTN_OK_ID && notify_code == 0 {
                    let _ = DestroyWindow(hwnd);
                    return 0;
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_PAINT => {
                let st = UI_STATE.lock().ok().and_then(|g| g.clone()).unwrap_or(HelperUiState {
                    lang: "en".to_string(),
                    dark: true,
                    message: "Updating ReelFinch...".to_string(),
                    is_error: false,
                });
                let dpi = {
                    let d = GetDpiForWindow(hwnd);
                    if d == 0 { 96 } else { d }
                };
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                let hdc = BeginPaint(hwnd, &mut ps);
                let mut rc: RECT = std::mem::zeroed();
                let _ = GetClientRect(hwnd, &mut rc);

                let (bg_col, card_col, border_col, text_col, sub_col, bar_bg) = if st.dark {
                    (
                        rgb(0x15, 0x15, 0x15),
                        rgb(0x1F, 0x1F, 0x1F),
                        rgb(0x3A, 0x36, 0x32),
                        rgb(0xFF, 0xF6, 0xEB),
                        rgb(0xC8, 0xBC, 0xB0),
                        rgb(0x2F, 0x2D, 0x2B),
                    )
                } else {
                    (
                        rgb(0xFF, 0xF6, 0xEB),
                        rgb(0xFF, 0xFF, 0xFF),
                        rgb(0xDC, 0xD2, 0xC6),
                        rgb(0x15, 0x15, 0x15),
                        rgb(0x52, 0x49, 0x3F),
                        rgb(0xEA, 0xDF, 0xD3),
                    )
                };

                let bg_brush = CreateSolidBrush(bg_col);
                let _ = FillRect(hdc, &rc, bg_brush);
                let _ = DeleteObject(bg_brush as *mut c_void);

                // Inner surface card
                let pad = scale_px(14, dpi);
                let card_brush = CreateSolidBrush(card_col);
                let border_pen = CreatePen(PS_SOLID, scale_px(1, dpi).max(1), border_col);
                let old_b = SelectObject(hdc, card_brush as *mut c_void);
                let old_p = SelectObject(hdc, border_pen as *mut c_void);
                let radius = scale_px(12, dpi);
                let _ = RoundRect(
                    hdc,
                    pad,
                    pad,
                    rc.right - pad,
                    rc.bottom - pad,
                    radius,
                    radius,
                );
                SelectObject(hdc, old_b);
                SelectObject(hdc, old_p);
                let _ = DeleteObject(card_brush as *mut c_void);
                let _ = DeleteObject(border_pen as *mut c_void);

                // Folded-finch mark
                let icon_size = scale_px(44, dpi);
                let icon_x = if st.lang == "ar" {
                    rc.right - pad - scale_px(22, dpi) - icon_size
                } else {
                    pad + scale_px(22, dpi)
                };
                let icon_y = pad + scale_px(20, dpi);
                draw_finch_mark(hdc, icon_x, icon_y, icon_size);

                // Typography: Cairo for Arabic if installed, Segoe UI fallback.
                let _ = SetBkMode(hdc, TRANSPARENT as i32);
                let font_name = if st.lang == "ar" { "Cairo" } else { "Segoe UI" };
                let font_w = to_wide_null(font_name);
                let title_font = CreateFontW(
                    -scale_px(15, dpi),
                    0,
                    0,
                    0,
                    700,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    5,
                    0,
                    font_w.as_ptr(),
                );
                let body_font = CreateFontW(
                    -scale_px(13, dpi),
                    0,
                    0,
                    0,
                    400,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    5,
                    0,
                    font_w.as_ptr(),
                );

                let text_left = if st.lang == "ar" {
                    pad + scale_px(20, dpi)
                } else {
                    icon_x + icon_size + scale_px(16, dpi)
                };
                let text_right = if st.lang == "ar" {
                    icon_x - scale_px(16, dpi)
                } else {
                    rc.right - pad - scale_px(20, dpi)
                };

                let mut title_rc = RECT {
                    left: text_left,
                    top: pad + scale_px(18, dpi),
                    right: text_right,
                    bottom: pad + scale_px(42, dpi),
                };
                let mut msg_rc = RECT {
                    left: text_left,
                    top: pad + scale_px(46, dpi),
                    right: text_right,
                    bottom: if st.is_error {
                        rc.bottom - pad - scale_px(52, dpi)
                    } else {
                        rc.bottom - pad - scale_px(34, dpi)
                    },
                };

                let align_flag = if st.lang == "ar" {
                    DT_RTLREADING | 0x0000_0002 // DT_RIGHT
                } else {
                    0
                };

                let old_f = SelectObject(hdc, title_font as *mut c_void);
                let _ = SetTextColor(hdc, text_col);
                let mut title_txt = to_wide_null("ReelFinch");
                let _ = DrawTextW(
                    hdc,
                    title_txt.as_mut_ptr(),
                    -1,
                    &mut title_rc,
                    DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | align_flag,
                );

                SelectObject(hdc, body_font as *mut c_void);
                let err_col = if st.dark {
                    rgb(0xFF, 0x8D, 0x8D)
                } else {
                    rgb(0xA8, 0x24, 0x24)
                };
                let _ = SetTextColor(hdc, if st.is_error { err_col } else { sub_col });
                let mut body_txt = to_wide_null(&st.message);
                let _ = DrawTextW(
                    hdc,
                    body_txt.as_mut_ptr(),
                    -1,
                    &mut msg_rc,
                    DT_WORDBREAK | DT_END_ELLIPSIS | DT_NOPREFIX | align_flag,
                );

                // Subtle bottom bar for non-error swap progress
                if !st.is_error {
                    let bar_l = pad + scale_px(22, dpi);
                    let bar_r = rc.right - pad - scale_px(22, dpi);
                    let bar_t = rc.bottom - pad - scale_px(22, dpi);
                    let bar_b = bar_t + scale_px(6, dpi);
                    let track_rc = RECT {
                        left: bar_l,
                        top: bar_t,
                        right: bar_r,
                        bottom: bar_b,
                    };
                    let track_br = CreateSolidBrush(bar_bg);
                    let _ = FillRect(hdc, &track_rc, track_br);
                    let _ = DeleteObject(track_br as *mut c_void);

                    let seg_w = ((bar_r - bar_l) * 62) / 100;
                    let fill_rc = if st.lang == "ar" {
                        RECT {
                            left: bar_r - seg_w,
                            top: bar_t,
                            right: bar_r,
                            bottom: bar_b,
                        }
                    } else {
                        RECT {
                            left: bar_l,
                            top: bar_t,
                            right: bar_l + seg_w,
                            bottom: bar_b,
                        }
                    };
                    let fill_br = CreateSolidBrush(rgb(0xFF, 0x81, 0x2D));
                    let _ = FillRect(hdc, &fill_rc, fill_br);
                    let _ = DeleteObject(fill_br as *mut c_void);
                } else {
                    let _ = DT_CENTER;
                }

                SelectObject(hdc, old_f);
                let _ = DeleteObject(title_font as *mut c_void);
                let _ = DeleteObject(body_font as *mut c_void);
                let _ = EndPaint(hwnd, &mut ps);
                0
            }
            WM_CLOSE => {
                let _ = DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                OK_BTN_HWND.store(0, Ordering::Release);
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    pub fn run_window_blocking(initial: HelperUiState, hwnd_out: Arc<std::sync::atomic::AtomicIsize>) {
        // Per-Monitor DPI v2 (-4) for razor-sharp rendering at 200% scaling.
        unsafe {
            let _ = SetProcessDpiAwarenessContext(-4isize);
        }
        if let Ok(mut g) = UI_STATE.lock() {
            *g = Some(initial.clone());
        }
        let hinst = unsafe { GetModuleHandleW(std::ptr::null()) };
        let class_w = to_wide_null("ReelFinchUpdaterWnd");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: std::ptr::null_mut(),
            hCursor: unsafe { LoadCursorW(std::ptr::null_mut(), IDC_ARROW) },
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_w.as_ptr(),
        };
        unsafe {
            let _ = RegisterClassW(&wc);
        }

        let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let screen_h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        let sys_dpi = unsafe { GetDpiForSystem() };
        let dpi = if sys_dpi >= 96 { sys_dpi } else { 96u32 };
        let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut desired = RECT {
            left: 0,
            top: 0,
            right: scale_px(440, dpi),
            bottom: if initial.is_error {
                scale_px(176, dpi)
            } else {
                scale_px(138, dpi)
            },
        };
        unsafe {
            let _ = AdjustWindowRectExForDpi(&mut desired, style, 0, WS_EX_TOPMOST, dpi);
        }
        let win_w = desired.right - desired.left;
        let win_h = desired.bottom - desired.top;
        let x = ((screen_w - win_w) / 2).max(0);
        let y = ((screen_h - win_h) / 2).max(0);
        let title_w = to_wide_null("ReelFinch");

        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST,
                class_w.as_ptr(),
                title_w.as_ptr(),
                style,
                x,
                y,
                win_w,
                win_h,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinst,
                std::ptr::null(),
            )
        };
        if hwnd.is_null() {
            return;
        }

        let win_dpi = unsafe {
            let d = GetDpiForWindow(hwnd);
            if d == 0 { 96 } else { d }
        };
        let dark_val: i32 = if initial.dark { 1 } else { 0 };
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark_val as *const _ as *const c_void,
                std::mem::size_of::<i32>() as u32,
            );
        }

        let mut cr: RECT = unsafe { std::mem::zeroed() };
        unsafe {
            let _ = GetClientRect(hwnd, &mut cr);
        }
        let btn_label = if initial.lang == "ar" { "تمام" } else { "OK" };
        let btn_w_txt = to_wide_null(btn_label);
        let btn_cls = to_wide_null("BUTTON");
        let btn_w = scale_px(88, win_dpi);
        let btn_h = scale_px(32, win_dpi);
        let btn_x = if initial.lang == "ar" {
            scale_px(30, win_dpi)
        } else {
            cr.right - scale_px(30, win_dpi) - btn_w
        };
        let btn_y = cr.bottom - scale_px(24, win_dpi) - btn_h;
        let btn_style = WS_CHILD | (BS_PUSHBUTTON as u32) | if initial.is_error { WS_VISIBLE } else { 0 };
        let btn = unsafe {
            CreateWindowExW(
                0,
                btn_cls.as_ptr(),
                btn_w_txt.as_ptr(),
                btn_style,
                btn_x,
                btn_y,
                btn_w,
                btn_h,
                hwnd,
                BTN_OK_ID as _,
                hinst,
                std::ptr::null(),
            )
        };
        OK_BTN_HWND.store(btn as isize, Ordering::Release);
        hwnd_out.store(hwnd as isize, Ordering::Release);

        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
        }

        let mut msg: MSG = unsafe { std::mem::zeroed() };
        while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        hwnd_out.store(0, Ordering::Release);
    }

    pub fn close_window(hwnd_raw: isize) {
        if hwnd_raw != 0 {
            unsafe {
                let _ = PostMessageW(hwnd_raw as HWND, WM_CLOSE, 0, 0);
            }
        }
    }
}

struct HelperUiController {
    suppress: bool,
    state: HelperUiState,
    shown: Arc<AtomicBool>,
    mode: Arc<AtomicU8>, // 0=normal, 1=error
    hwnd: Arc<std::sync::atomic::AtomicIsize>,
    thread: Mutex<Option<thread::JoinHandle<()>>>,
}

impl HelperUiController {
    fn new(lang: String, dark: bool, message: String) -> Self {
        let suppress = env::var("REELFINCH_UPDATER_SUPPRESS_UI")
            .ok()
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        Self {
            suppress,
            state: HelperUiState {
                lang,
                dark,
                message,
                is_error: false,
            },
            shown: Arc::new(AtomicBool::new(false)),
            mode: Arc::new(AtomicU8::new(0)),
            hwnd: Arc::new(std::sync::atomic::AtomicIsize::new(0)),
            thread: Mutex::new(None),
        }
    }

    fn ensure_shown(&self, is_error: bool, message: Option<String>) {
        if self.suppress {
            return;
        }
        if is_error {
            self.mode.store(1, Ordering::Release);
        }
        if self.shown.swap(true, Ordering::AcqRel) {
            return;
        }
        #[cfg(windows)]
        {
            let mut st = self.state.clone();
            st.is_error = is_error;
            if let Some(m) = message {
                st.message = m;
            }
            let hwnd_out = Arc::clone(&self.hwnd);
            if let Ok(jh) = thread::Builder::new()
                .name("rf-updater-ui".to_string())
                .spawn(move || win32_ui::run_window_blocking(st, hwnd_out))
            {
                if let Ok(mut g) = self.thread.lock() {
                    *g = Some(jh);
                }
            }
        }
        #[cfg(not(windows))]
        {
            let _ = message;
        }
    }

    fn finish_success(&self) {
        #[cfg(windows)]
        {
            if self.shown.load(Ordering::Acquire) {
                let raw = self.hwnd.load(Ordering::Acquire);
                win32_ui::close_window(raw);
                if let Ok(mut g) = self.thread.lock() {
                    if let Some(h) = g.take() {
                        let _ = h.join();
                    }
                }
            }
        }
    }

    fn show_error_and_wait(&self, msg: String) {
        if self.suppress {
            return;
        }
        #[cfg(windows)]
        {
            if !self.shown.load(Ordering::Acquire) {
                self.ensure_shown(true, Some(msg));
            }
            if let Ok(mut g) = self.thread.lock() {
                if let Some(h) = g.take() {
                    let _ = h.join();
                }
            }
        }
        #[cfg(not(windows))]
        {
            let _ = msg;
        }
    }
}

fn localized_updating_text(lang: &str) -> String {
    if lang == "ar" {
        "جاري تحديث ReelFinch...".to_string()
    } else {
        "Updating ReelFinch...".to_string()
    }
}

fn localized_restored_text(lang: &str, restored_version: &str) -> String {
    if lang == "ar" {
        format!("لم ينجح التحديث. تمت استعادة الإصدار {restored_version} ولم تتغير بياناتك.")
    } else {
        format!("The update did not work. ReelFinch {restored_version} was restored and your data was not changed.")
    }
}

fn spawn_child_app(exe: &Path, target_dir: &Path) -> Result<std::process::Child, String> {
    let mut cmd = Command::new(exe);
    cmd.current_dir(target_dir);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.spawn()
        .map_err(|e| format!("Failed launching {}: {e}", exe.display()))
}

fn run_core_apply(args: &[String]) -> Result<(), (String, String)> {
    let target_raw = parse_arg(args, "--target")
        .ok_or_else(|| ("missing --target".to_string(), "Missing --target <app_dir>".to_string()))?;
    let staging_raw = parse_arg(args, "--staging")
        .ok_or_else(|| ("missing --staging".to_string(), "Missing --staging <staging_dir>".to_string()))?;
    let package_raw = parse_arg(args, "--package")
        .ok_or_else(|| ("missing --package".to_string(), "Missing --package <core.zip>".to_string()))?;
    let pubkey_file = parse_arg(args, "--pubkey")
        .ok_or_else(|| ("missing --pubkey".to_string(), "Missing --pubkey <pubkey_file>".to_string()))?;
    let expected_sha = parse_arg(args, "--expected-sha256")
        .ok_or_else(|| ("missing --expected-sha256".to_string(), "Missing --expected-sha256 <hex>".to_string()))?;
    let expected_sig = parse_arg(args, "--expected-sig")
        .ok_or_else(|| ("missing --expected-sig".to_string(), "Missing --expected-sig <sig_file_or_inline>".to_string()))?;
    let expected_size = parse_arg(args, "--expected-size").and_then(|s| s.parse::<u64>().ok());
    let mode = parse_arg(args, "--mode").unwrap_or_else(|| "portable".to_string());
    let from_version = parse_arg(args, "--from-version").unwrap_or_else(|| "0.0.0".to_string());
    let wait_pid = parse_arg(args, "--wait-pid").and_then(|s| s.parse::<u32>().ok());
    let relaunch_exe = parse_arg(args, "--relaunch").map(PathBuf::from);
    let no_relaunch = has_flag(args, "--no-relaunch");
    let fail_after = parse_arg(args, "--fail-after").and_then(|s| s.parse::<usize>().ok());
    let health_timeout_secs = parse_arg(args, "--health-timeout-secs")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(DEFAULT_HEALTH_TIMEOUT_SECS);
    let lang = parse_arg(args, "--lang").unwrap_or_else(|| "en".to_string());
    let dark = parse_arg(args, "--theme").unwrap_or_else(|| "dark".to_string()) != "light";

    let target_dir = PathBuf::from(&target_raw);
    let staging_dir = PathBuf::from(&staging_raw);
    let package_path = PathBuf::from(&package_raw);
    let pubkey = fs::read_to_string(&pubkey_file)
        .map_err(|e| (from_version.clone(), format!("Cannot read pubkey file: {e}")))?;
    let sig_text = if Path::new(&expected_sig).is_file() {
        fs::read_to_string(&expected_sig)
            .map_err(|e| (from_version.clone(), format!("Cannot read signature file: {e}")))?
    } else {
        expected_sig.clone()
    };

    let ui = HelperUiController::new(lang.clone(), dark, localized_updating_text(&lang));
    let done_flag = Arc::new(AtomicBool::new(false));
    let done_clone = Arc::clone(&done_flag);
    let ui_ref_shown = Arc::clone(&ui.shown);
    let suppress_ui = ui.suppress;
    let lang_timer = lang.clone();
    let timer_hwnd = Arc::clone(&ui.hwnd);
    let timer_thread = std::cell::RefCell::new(Some(thread::spawn(move || {
        thread::sleep(Duration::from_millis(500));
        if !done_clone.load(Ordering::Acquire) && !suppress_ui && !ui_ref_shown.swap(true, Ordering::AcqRel) {
            #[cfg(windows)]
            {
                let st = HelperUiState {
                    lang: lang_timer.clone(),
                    dark,
                    message: localized_updating_text(&lang_timer),
                    is_error: false,
                };
                win32_ui::run_window_blocking(st, timer_hwnd);
            }
        }
    })));

    let finish_err = |msg: String| -> Result<(), (String, String)> {
        done_flag.store(true, Ordering::Release);
        ui.finish_success();
        if let Some(jh) = timer_thread.borrow_mut().take() {
            let _ = jh.join();
        }
        ui.show_error_and_wait(localized_restored_text(&lang, &from_version));
        Err((from_version.clone(), msg))
    };

    if let Some(pid) = wait_pid {
        wait_for_pid_exit(pid, Duration::from_secs(20));
        thread::sleep(Duration::from_millis(250));
    }

    // Double cryptographic verification inside the helper BEFORE touching any target file.
    if let Err(e) = reverify_staged_artifact(
        &package_path,
        &expected_sha,
        sig_text.trim(),
        expected_size,
        pubkey.trim(),
    ) {
        return finish_err(format!("Helper signature re-verification failed: {}", e.message));
    }

    // Apply staged core update with backup RETAINED until health-ok signal arrives!
    let (manifest, applied_count) = match apply_staged_core_update(
        &staging_dir,
        &target_dir,
        &mode,
        &from_version,
        fail_after,
        true,
    ) {
        Ok(res) => res,
        Err(e) => return finish_err(e.message),
    };

    // Hide progress UI once swap completes quickly and launch the new binary.
    done_flag.store(true, Ordering::Release);
    ui.finish_success();
    if let Some(jh) = timer_thread.borrow_mut().take() {
        let _ = jh.join();
    }

    if no_relaunch {
        println!(
            "{{\"ok\":true,\"applied_files\":{applied_count},\"pending_health_check\":true,\"to_version\":\"{}\"}}",
            manifest.version
        );
        return Ok(());
    }

    let launch_exe = relaunch_exe.unwrap_or_else(|| target_dir.join("reelfinch.exe"));
    if !launch_exe.is_file() {
        let _ = rollback_after_crash(&target_dir, "Updated reelfinch.exe missing after swap.");
        ui.show_error_and_wait(localized_restored_text(&lang, &from_version));
        return Err((from_version, "Updated reelfinch.exe missing after swap.".to_string()));
    }

    let mut child = match spawn_child_app(&launch_exe, &target_dir) {
        Ok(c) => c,
        Err(e) => {
            let _ = rollback_after_crash(&target_dir, &e);
            ui.show_error_and_wait(localized_restored_text(&lang, &from_version));
            return Err((from_version, e));
        }
    };

    // Monitor child process for up to health_timeout_secs (default 60s).
    let deadline = Instant::now() + Duration::from_secs(health_timeout_secs);
    while Instant::now() < deadline {
        if let Some(health) = read_health_ok_signal(&target_dir) {
            if health.version == manifest.version {
                if let Err(e) = commit_update_tx(&target_dir, &mode, &manifest.version) {
                    eprintln!("[RF_UPDATER_COMMIT_WARN] {}", e.message);
                }
                println!(
                    "{{\"ok\":true,\"committed\":true,\"applied_files\":{applied_count},\"to_version\":\"{}\"}}",
                    manifest.version
                );
                return Ok(());
            }
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if status.success() {
                    // Clean user exit (exit 0) before health signal: do NOT falsely roll back!
                    println!(
                        "{{\"ok\":true,\"committed\":false,\"reason\":\"clean_exit_before_health\",\"applied_files\":{applied_count}}}"
                    );
                    return Ok(());
                }
                // Non-zero exit code (crash) within 60s before healthy -> roll back automatically!
                let code_str = status
                    .code()
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "terminated".to_string());
                let detail = format!(
                    "New version {} exited with code {} before reporting healthy.",
                    manifest.version, code_str
                );
                let _ = rollback_after_crash(&target_dir, &detail);
                if let Err(relaunch_err) = spawn_child_app(&launch_exe, &target_dir) {
                    eprintln!("[RF_UPDATER_ROLLBACK_RELAUNCH_ERR] {relaunch_err}");
                }
                ui.show_error_and_wait(localized_restored_text(&lang, &from_version));
                return Err((from_version, detail));
            }
            Ok(None) => {}
            Err(e) => {
                eprintln!("[RF_UPDATER_WAIT_WARN] {e}");
                break;
            }
        }
        thread::sleep(Duration::from_millis(200));
    }

    // Check one last time right at timeout boundary.
    if let Some(health) = read_health_ok_signal(&target_dir) {
        if health.version == manifest.version {
            let _ = commit_update_tx(&target_dir, &mode, &manifest.version);
            println!(
                "{{\"ok\":true,\"committed\":true,\"applied_files\":{applied_count},\"to_version\":\"{}\"}}",
                manifest.version
            );
            return Ok(());
        }
    }

    // Still running at 60s without crashing (slow PC): keep backup intact until next healthy start.
    println!(
        "{{\"ok\":true,\"committed\":false,\"reason\":\"health_timeout_still_running\",\"applied_files\":{applied_count}}}"
    );
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().collect();

    // Preview window mode (used strictly for capturing real Win32 helper screenshots without touching app files).
    if let Some(ms_raw) = parse_arg(&args, "--show-preview-window") {
        let ms = ms_raw.parse::<u64>().unwrap_or(2000).min(15_000);
        let lang = parse_arg(&args, "--lang").unwrap_or_else(|| "en".to_string());
        let dark = parse_arg(&args, "--theme").unwrap_or_else(|| "dark".to_string()) != "light";
        let is_err = parse_arg(&args, "--preview-text-mode").as_deref() == Some("failed");
        let msg = if is_err {
            localized_restored_text(&lang, "1.0.1")
        } else {
            localized_updating_text(&lang)
        };
        let ui = HelperUiController::new(lang, dark, msg);
        ui.ensure_shown(is_err, None);
        thread::sleep(Duration::from_millis(ms));
        ui.finish_success();
        return;
    }

    if has_flag(&args, "--recover") {
        let Some(target_raw) = parse_arg(&args, "--target") else {
            eprintln!("Usage: rf_updater --recover --target <app_dir>");
            std::process::exit(2);
        };
        let target_dir = PathBuf::from(target_raw);
        match recover_interrupted_tx(&target_dir) {
            Ok(outcome) => {
                println!("{{\"ok\":true,\"outcome\":\"{outcome:?}\"}}");
            }
            Err(e) => {
                eprintln!(
                    "{{\"ok\":false,\"error\":\"{}\"}}",
                    e.message.replace('"', "'")
                );
                std::process::exit(1);
            }
        }
        return;
    }

    if has_flag(&args, "--apply") {
        if let Err((_from_v, err_msg)) = run_core_apply(&args) {
            eprintln!(
                "{{\"ok\":false,\"error\":\"{}\"}}",
                err_msg.replace('"', "'")
            );
            std::process::exit(1);
        }
        return;
    }

    // Legacy 1-release compatibility path for v1.0.0 Portable callers using --zip.
    let Some(zip_raw) = parse_arg(&args, "--zip") else {
        eprintln!("Usage: rf_updater --apply --package <core.zip> --staging <dir> --target <app_dir> --pubkey <file> --expected-sha256 <hex> --expected-sig <file>");
        std::process::exit(2);
    };
    let Some(target_raw) = parse_arg(&args, "--target") else {
        eprintln!("Missing --target <app_dir>");
        std::process::exit(2);
    };
    let fail_after = parse_arg(&args, "--fail-after").and_then(|s| s.parse::<usize>().ok());
    let wait_pid = parse_arg(&args, "--wait-pid").and_then(|s| s.parse::<u32>().ok());
    let relaunch_exe = parse_arg(&args, "--relaunch").map(PathBuf::from);

    if let Some(pid) = wait_pid {
        wait_for_pid_exit(pid, Duration::from_secs(20));
        thread::sleep(Duration::from_millis(250));
    }

    let result = apply_portable_zip_with_rollback(&PathBuf::from(zip_raw), &PathBuf::from(&target_raw), fail_after);
    if let Some(exe) = relaunch_exe {
        if exe.is_file() {
            if let Err(relaunch_err) = spawn_child_app(&exe, Path::new(&target_raw)) {
                eprintln!("[RF_UPDATER_PORTABLE_RELAUNCH_ERR] {relaunch_err}");
            }
        }
    }

    match result {
        Ok(n) => println!("{{\"ok\":true,\"applied_files\":{n}}}"),
        Err(e) => {
            eprintln!(
                "{{\"ok\":false,\"error\":\"{}\"}}",
                e.message.replace('"', "'")
            );
            std::process::exit(1);
        }
    }
}
