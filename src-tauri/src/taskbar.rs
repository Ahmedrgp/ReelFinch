use crate::models::{Language, TaskRecord, TaskStatus};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicIsize, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskbarProgressMode {
    NoProgress,
    Indeterminate,
    Normal,
    Error,
    Paused,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskbarState {
    pub mode: TaskbarProgressMode,
    pub percent: Option<u32>,
    pub overlay_digit: Option<u32>,
    pub title: String,
    pub description: String,
    pub tracked_task_id: Option<u64>,
    pub active_count: usize,
    pub is_pinned: bool,
}

/// Pure, honest taskbar state computation.
/// - Extracting / unknown size -> Indeterminate
/// - Processing / Verifying -> Indeterminate (never fake 100% before ffprobe finishes!)
/// - Paused -> Paused
/// - Error / PartialFailure -> Error
/// - Pinned job overrides aggregate when still present and non-terminal (or paused/error).
pub fn compute_taskbar_state(
    tasks: &[TaskRecord],
    pinned_task_id: Option<u64>,
    privacy_mode: bool,
    lang: Language,
    overlay_enabled: bool,
) -> TaskbarState {
    let leaves: Vec<&TaskRecord> = tasks.iter().filter(|t| !t.is_parent).collect();
    let active_leaves: Vec<&&TaskRecord> = leaves
        .iter()
        .filter(|t| t.status.is_queued_or_active())
        .collect();
    let paused_leaves: Vec<&&TaskRecord> = leaves
        .iter()
        .filter(|t| t.status == TaskStatus::Paused)
        .collect();
    let error_leaves: Vec<&&TaskRecord> = leaves
        .iter()
        .filter(|t| matches!(t.status, TaskStatus::Error | TaskStatus::PartialFailure))
        .collect();

    // Respect explicit pin if that job exists and is active, paused, or errored.
    let pinned_job = pinned_task_id.and_then(|pid| {
        leaves.iter().copied().find(|t| {
            t.task_id == pid
                && (t.status.is_queued_or_active()
                    || t.status == TaskStatus::Paused
                    || matches!(t.status, TaskStatus::Error | TaskStatus::PartialFailure))
        })
    });

    if let Some(job) = pinned_job {
        return state_for_single_job(job, privacy_mode, lang, overlay_enabled, true, active_leaves.len().max(1));
    }

    if active_leaves.len() == 1 {
        return state_for_single_job(active_leaves[0], privacy_mode, lang, overlay_enabled, false, 1);
    }

    if active_leaves.len() > 1 {
        let count = active_leaves.len();
        let any_known = active_leaves.iter().any(|t| {
            t.status == TaskStatus::Downloading
                && (t.total_bytes.unwrap_or(0) > 0 || t.percent > 0.0)
        });
        let avg_pct = if any_known {
            let sum: f64 = active_leaves
                .iter()
                .map(|t| match t.status {
                    TaskStatus::Processing | TaskStatus::Verifying => t.percent.clamp(0.0, 99.0),
                    TaskStatus::Downloading => t.percent.clamp(0.0, 99.0),
                    _ => 0.0,
                })
                .sum();
            Some(((sum / count as f64).round() as u32).min(99))
        } else {
            None
        };
        let title = match (lang, avg_pct) {
            (Language::Ar, Some(p)) => format!("{count} نشط · {p}% · ReelFinch"),
            (Language::En, Some(p)) => format!("{count} active · {p}% · ReelFinch"),
            (Language::Ar, None) => format!("{count} نشط · ReelFinch"),
            (Language::En, None) => format!("{count} active · ReelFinch"),
        };
        let mode = if avg_pct.is_some() {
            TaskbarProgressMode::Normal
        } else {
            TaskbarProgressMode::Indeterminate
        };
        return TaskbarState {
            mode,
            percent: avg_pct,
            overlay_digit: if overlay_enabled { avg_pct } else { None },
            title,
            description: match avg_pct {
                Some(p) => format!("{count} active downloads ({p}%)"),
                None => format!("{count} active downloads"),
            },
            tracked_task_id: None,
            active_count: count,
            is_pinned: false,
        };
    }

    if !paused_leaves.is_empty() {
        let j = paused_leaves[0];
        return state_for_single_job(j, privacy_mode, lang, overlay_enabled, false, 0);
    }

    if !error_leaves.is_empty() {
        let j = error_leaves[0];
        let pct = (j.percent.round() as u32).min(100);
        let title = match lang {
            Language::Ar => "تعذر التنزيل · ReelFinch".to_string(),
            Language::En => "Download error · ReelFinch".to_string(),
        };
        return TaskbarState {
            mode: TaskbarProgressMode::Error,
            percent: Some(pct),
            overlay_digit: None,
            title,
            description: "Download error".to_string(),
            tracked_task_id: Some(j.task_id),
            active_count: 0,
            is_pinned: false,
        };
    }

    TaskbarState {
        mode: TaskbarProgressMode::NoProgress,
        percent: None,
        overlay_digit: None,
        title: "ReelFinch".to_string(),
        description: "Idle".to_string(),
        tracked_task_id: None,
        active_count: 0,
        is_pinned: false,
    }
}

fn state_for_single_job(
    job: &TaskRecord,
    privacy_mode: bool,
    lang: Language,
    overlay_enabled: bool,
    is_pinned: bool,
    active_count: usize,
) -> TaskbarState {
    let short_title = if privacy_mode {
        None
    } else {
        let t = job.title.trim();
        if t.is_empty() {
            None
        } else {
            let cut: String = t.chars().take(36).collect();
            Some(cut)
        }
    };

    match job.status {
        TaskStatus::Queued | TaskStatus::Extracting => {
            let label = match lang {
                Language::Ar => "جاري التحضير",
                Language::En => "Preparing",
            };
            let title = match short_title {
                Some(ref st) => format!("{label} · {st} · ReelFinch"),
                None => format!("{label} · ReelFinch"),
            };
            TaskbarState {
                mode: TaskbarProgressMode::Indeterminate,
                percent: None,
                overlay_digit: None,
                title,
                description: label.to_string(),
                tracked_task_id: Some(job.task_id),
                active_count,
                is_pinned,
            }
        }
        TaskStatus::Downloading => {
            let known_total = job.total_bytes.unwrap_or(0) > 0 || job.percent > 0.0;
            if !known_total {
                let title = match short_title {
                    Some(ref st) => format!("{st} · ReelFinch"),
                    None => "ReelFinch".to_string(),
                };
                return TaskbarState {
                    mode: TaskbarProgressMode::Indeterminate,
                    percent: None,
                    overlay_digit: None,
                    title,
                    description: "Downloading (size unknown)".to_string(),
                    tracked_task_id: Some(job.task_id),
                    active_count,
                    is_pinned,
                };
            }
            let pct = (job.percent.round() as u32).min(99);
            let title = match short_title {
                Some(ref st) => format!("{pct}% · {st} · ReelFinch"),
                None => format!("{pct}% · ReelFinch"),
            };
            TaskbarState {
                mode: TaskbarProgressMode::Normal,
                percent: Some(pct),
                overlay_digit: if overlay_enabled { Some(pct) } else { None },
                title,
                description: format!("Downloading {pct}%"),
                tracked_task_id: Some(job.task_id),
                active_count,
                is_pinned,
            }
        }
        TaskStatus::Processing | TaskStatus::Verifying => {
            // Honest non-complete state: NEVER report 100% / complete before ffprobe verification succeeds.
            let label = match (lang, job.status) {
                (Language::Ar, TaskStatus::Processing) => "جاري المعالجة",
                (Language::En, TaskStatus::Processing) => "Processing",
                (Language::Ar, _) => "جاري التحقق",
                (Language::En, _) => "Verifying",
            };
            let title = match short_title {
                Some(ref st) => format!("{label} · {st} · ReelFinch"),
                None => format!("{label} · ReelFinch"),
            };
            TaskbarState {
                mode: TaskbarProgressMode::Indeterminate,
                percent: Some(99),
                overlay_digit: None,
                title,
                description: label.to_string(),
                tracked_task_id: Some(job.task_id),
                active_count,
                is_pinned,
            }
        }
        TaskStatus::Paused => {
            let pct = (job.percent.round() as u32).min(99);
            let label = match lang {
                Language::Ar => "متوقف",
                Language::En => "Paused",
            };
            let title = match short_title {
                Some(ref st) => format!("{label} {pct}% · {st} · ReelFinch"),
                None => format!("{label} {pct}% · ReelFinch"),
            };
            TaskbarState {
                mode: TaskbarProgressMode::Paused,
                percent: Some(pct),
                overlay_digit: if overlay_enabled { Some(pct) } else { None },
                title,
                description: format!("Paused at {pct}%"),
                tracked_task_id: Some(job.task_id),
                active_count,
                is_pinned,
            }
        }
        TaskStatus::Error | TaskStatus::PartialFailure => {
            let pct = (job.percent.round() as u32).min(100);
            let label = match lang {
                Language::Ar => "خطأ",
                Language::En => "Error",
            };
            let title = match short_title {
                Some(ref st) => format!("{label} · {st} · ReelFinch"),
                None => format!("{label} · ReelFinch"),
            };
            TaskbarState {
                mode: TaskbarProgressMode::Error,
                percent: Some(pct),
                overlay_digit: None,
                title,
                description: "Error".to_string(),
                tracked_task_id: Some(job.task_id),
                active_count,
                is_pinned,
            }
        }
        _ => TaskbarState {
            mode: TaskbarProgressMode::NoProgress,
            percent: None,
            overlay_digit: None,
            title: "ReelFinch".to_string(),
            description: "Idle".to_string(),
            tracked_task_id: None,
            active_count: 0,
            is_pinned: false,
        },
    }
}

/// Crisp 3x5 bitmap font glyphs for high-contrast numeric overlay icons (`0`..`9`).
const DIGITS_3X5: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111], // 0
    [0b010, 0b110, 0b010, 0b010, 0b111], // 1
    [0b111, 0b001, 0b111, 0b100, 0b111], // 2
    [0b111, 0b001, 0b111, 0b001, 0b111], // 3
    [0b101, 0b101, 0b111, 0b001, 0b001], // 4
    [0b111, 0b100, 0b111, 0b001, 0b111], // 5
    [0b111, 0b100, 0b111, 0b101, 0b111], // 6
    [0b111, 0b001, 0b010, 0b010, 0b010], // 7
    [0b111, 0b101, 0b111, 0b101, 0b111], // 8
    [0b111, 0b101, 0b111, 0b001, 0b111], // 9
];

/// Render a high-contrast rounded numeric overlay badge (`#151515` fill, `#FF812D` border, `#F3F0EC` digits)
/// as top-down BGRA pixels of dimensions `size x size`.
pub fn render_numeric_overlay_bgra(percent: u32, size: usize) -> Vec<u8> {
    let pct = percent.min(99);
    let s = size.max(16);
    let mut buf = vec![0u8; s * s * 4];

    let set_px = |buf: &mut [u8], x: usize, y: usize, b: u8, g: u8, r: u8, a: u8| {
        if x < s && y < s {
            let idx = (y * s + x) * 4;
            buf[idx] = b;
            buf[idx + 1] = g;
            buf[idx + 2] = r;
            buf[idx + 3] = a;
        }
    };

    let border = (s / 16).max(1);
    let corner = (s / 5).max(2);

    // Draw rounded square badge with #FF812D border and #151515 interior.
    for y in 0..s {
        for x in 0..s {
            let dx = if x < corner {
                corner - x
            } else if x >= s - corner {
                x - (s - 1 - corner)
            } else {
                0
            };
            let dy = if y < corner {
                corner - y
            } else if y >= s - corner {
                y - (s - 1 - corner)
            } else {
                0
            };
            if dx * dx + dy * dy <= corner * corner + 1 {
                let is_border = x < border
                    || x >= s - border
                    || y < border
                    || y >= s - border
                    || (dx > 0 && dy > 0 && dx * dx + dy * dy >= (corner.saturating_sub(border)) * (corner.saturating_sub(border)));
                if is_border {
                    // #FF812D -> B=0x2D, G=0x81, R=0xFF
                    set_px(&mut buf, x, y, 0x2D, 0x81, 0xFF, 0xFF);
                } else {
                    // #151515
                    set_px(&mut buf, x, y, 0x15, 0x15, 0x15, 0xFF);
                }
            }
        }
    }

    let text = if pct < 10 {
        vec![pct as usize]
    } else {
        vec![(pct / 10) as usize, (pct % 10) as usize]
    };

    let scale = (s / 10).max(1);
    let glyph_w = 3 * scale;
    let glyph_h = 5 * scale;
    let gap = if text.len() > 1 { (scale).max(1) } else { 0 };
    let total_w = text.len() * glyph_w + if text.len() > 1 { gap } else { 0 };
    let start_x = (s.saturating_sub(total_w)) / 2;
    let start_y = (s.saturating_sub(glyph_h)) / 2;

    for (gi, &digit) in text.iter().enumerate() {
        let ox = start_x + gi * (glyph_w + gap);
        let rows = DIGITS_3X5[digit.min(9)];
        for (ry, bits) in rows.iter().enumerate() {
            for rx in 0..3 {
                if (bits >> (2 - rx)) & 1 == 1 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            // #F3F0EC -> B=0xEC, G=0xF0, R=0xF3
                            set_px(
                                &mut buf,
                                ox + rx * scale + sx,
                                start_y + ry * scale + sy,
                                0xEC,
                                0xF0,
                                0xF3,
                                0xFF,
                            );
                        }
                    }
                }
            }
        }
    }

    buf
}

/// Native Windows ITaskbarList3 COM controller + Explorer restart (`TaskbarButtonCreated`) rebind.
#[cfg(windows)]
mod win_taskbar {
    use super::*;
    use std::ffi::c_void;
    use std::sync::Mutex;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        DIB_RGB_COLORS,
    };
    use windows_sys::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    };
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateIconIndirect, DestroyIcon, RegisterWindowMessageW, HICON, ICONINFO,
    };

    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    // CLSID_TaskbarList: {56FDF344-FD6D-11D0-958A-006097C9A090}
    const CLSID_TASKBAR_LIST: Guid = Guid {
        data1: 0x56FDF344,
        data2: 0xFD6D,
        data3: 0x11D0,
        data4: [0x95, 0x8A, 0x00, 0x60, 0x97, 0xC9, 0xA0, 0x90],
    };

    // IID_ITaskbarList3: {EA1AFB91-9E28-4B86-90E9-9E9F8A5EEFAF}
    const IID_ITASKBAR_LIST3: Guid = Guid {
        data1: 0xEA1AFB91,
        data2: 0x9E28,
        data3: 0x4B86,
        data4: [0x90, 0xE9, 0x9E, 0x9F, 0x8A, 0x5E, 0xEF, 0xAF],
    };

    const TBPF_NOPROGRESS: u32 = 0x0;
    const TBPF_INDETERMINATE: u32 = 0x1;
    const TBPF_NORMAL: u32 = 0x2;
    const TBPF_ERROR: u32 = 0x4;
    const TBPF_PAUSED: u32 = 0x8;

    #[repr(C)]
    struct ITaskbarList3Vtbl {
        // IUnknown (0..2)
        query_interface: usize,
        add_ref: usize,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        // ITaskbarList (3..7)
        hr_init: unsafe extern "system" fn(*mut c_void) -> i32,
        add_tab: usize,
        delete_tab: usize,
        activate_tab: usize,
        set_active_alt: usize,
        // ITaskbarList2 (8)
        mark_fullscreen_window: usize,
        // ITaskbarList3 (9..20)
        set_progress_value: unsafe extern "system" fn(*mut c_void, HWND, u64, u64) -> i32,
        set_progress_state: unsafe extern "system" fn(*mut c_void, HWND, u32) -> i32,
        register_tab: usize,
        unregister_tab: usize,
        set_tab_order: usize,
        set_tab_active: usize,
        thumb_bar_add_buttons: usize,
        thumb_bar_update_buttons: usize,
        thumb_bar_set_image_list: usize,
        set_overlay_icon: unsafe extern "system" fn(*mut c_void, HWND, HICON, *const u16) -> i32,
        set_thumbnail_tooltip: usize,
        set_thumbnail_clip: usize,
    }

    #[repr(C)]
    struct ITaskbarList3Raw {
        vtbl: *const ITaskbarList3Vtbl,
    }

    static TASKBAR_MSG_ID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    static REBIND_COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static LAST_STATE: Mutex<Option<TaskbarState>> = Mutex::new(None);
    static LAST_HWND: AtomicIsize = AtomicIsize::new(0);

    pub fn rebind_count() -> u64 {
        REBIND_COUNT.load(Ordering::Acquire)
    }

    fn create_overlay_hicon(pct: u32, size: usize) -> Option<HICON> {
        let pixels = render_numeric_overlay_bgra(pct, size);
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size as i32,
                biHeight: -(size as i32), // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [unsafe { std::mem::zeroed() }],
        };
        let mut bits_ptr: *mut c_void = std::ptr::null_mut();
        let hbm_color = unsafe {
            CreateDIBSection(
                std::ptr::null_mut(),
                &bmi,
                DIB_RGB_COLORS,
                &mut bits_ptr,
                std::ptr::null_mut(),
                0,
            )
        };
        if hbm_color.is_null() || bits_ptr.is_null() {
            return None;
        }
        unsafe {
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits_ptr as *mut u8, pixels.len());
        }
        let hbm_mask = unsafe { CreateBitmap(size as i32, size as i32, 1, 1, std::ptr::null()) };
        if hbm_mask.is_null() {
            unsafe {
                let _ = DeleteObject(hbm_color);
            }
            return None;
        }
        let ii = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };
        let hicon = unsafe { CreateIconIndirect(&ii) };
        unsafe {
            let _ = DeleteObject(hbm_mask);
            let _ = DeleteObject(hbm_color);
        }
        if hicon.is_null() {
            None
        } else {
            Some(hicon)
        }
    }

    pub fn apply_to_hwnd(hwnd_raw: isize, state: &TaskbarState) -> bool {
        if hwnd_raw == 0 {
            return false;
        }
        let hwnd = hwnd_raw as HWND;
        LAST_HWND.store(hwnd_raw, Ordering::Release);
        if let Ok(mut g) = LAST_STATE.lock() {
            *g = Some(state.clone());
        }

        unsafe {
            let _ = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
            let mut ptr: *mut c_void = std::ptr::null_mut();
            let hr = CoCreateInstance(
                &CLSID_TASKBAR_LIST as *const Guid as *const _,
                std::ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_ITASKBAR_LIST3 as *const Guid as *const _,
                &mut ptr,
            );
            if hr != 0 || ptr.is_null() {
                return false;
            }
            let tbl = ptr as *mut ITaskbarList3Raw;
            let vtbl = (*tbl).vtbl;
            let _ = ((*vtbl).hr_init)(ptr);

            let flag = match state.mode {
                TaskbarProgressMode::NoProgress => TBPF_NOPROGRESS,
                TaskbarProgressMode::Indeterminate => TBPF_INDETERMINATE,
                TaskbarProgressMode::Normal => TBPF_NORMAL,
                TaskbarProgressMode::Error => TBPF_ERROR,
                TaskbarProgressMode::Paused => TBPF_PAUSED,
            };
            let _ = ((*vtbl).set_progress_state)(ptr, hwnd, flag);
            if let Some(p) = state.percent {
                if matches!(
                    state.mode,
                    TaskbarProgressMode::Normal | TaskbarProgressMode::Paused | TaskbarProgressMode::Error
                ) {
                    let _ = ((*vtbl).set_progress_value)(ptr, hwnd, p.min(100) as u64, 100);
                }
            }

            if let Some(digit) = state.overlay_digit {
                if let Some(hicon) = create_overlay_hicon(digit, 20) {
                    let desc_w: Vec<u16> = state
                        .description
                        .encode_utf16()
                        .chain(std::iter::once(0))
                        .collect();
                    let _ = ((*vtbl).set_overlay_icon)(ptr, hwnd, hicon, desc_w.as_ptr());
                    let _ = DestroyIcon(hicon);
                }
            } else {
                let _ = ((*vtbl).set_overlay_icon)(ptr, hwnd, std::ptr::null_mut(), std::ptr::null());
            }

            let _ = ((*vtbl).release)(ptr);
            true
        }
    }

    unsafe extern "system" fn taskbar_subclass_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _uid_subclass: usize,
        _dw_ref_data: usize,
    ) -> LRESULT {
        let target_msg = TASKBAR_MSG_ID.load(Ordering::Acquire);
        if target_msg != 0 && msg == target_msg {
            REBIND_COUNT.fetch_add(1, Ordering::AcqRel);
            let snapshot = LAST_STATE.lock().ok().and_then(|g| g.clone());
            if let Some(st) = snapshot {
                let _ = apply_to_hwnd(hwnd as isize, &st);
            }
            return 0;
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }

    pub fn install_rebind_subclass(hwnd_raw: isize) -> u32 {
        if hwnd_raw == 0 {
            return 0;
        }
        let msg_name: Vec<u16> = "TaskbarButtonCreated"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let msg_id = unsafe { RegisterWindowMessageW(msg_name.as_ptr()) };
        if msg_id != 0 {
            TASKBAR_MSG_ID.store(msg_id, Ordering::Release);
            unsafe {
                let _ = SetWindowSubclass(hwnd_raw as HWND, Some(taskbar_subclass_proc), 0x5246, 0);
            }
        }
        msg_id
    }
}

pub fn apply_taskbar_state_to_hwnd(hwnd_raw: isize, state: &TaskbarState) -> bool {
    #[cfg(windows)]
    {
        win_taskbar::apply_to_hwnd(hwnd_raw, state)
    }
    #[cfg(not(windows))]
    {
        let _ = (hwnd_raw, state);
        false
    }
}

pub fn install_taskbar_rebind_listener(hwnd_raw: isize) -> u32 {
    #[cfg(windows)]
    {
        win_taskbar::install_rebind_subclass(hwnd_raw)
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd_raw;
        0
    }
}

pub fn get_taskbar_rebind_count() -> u64 {
    #[cfg(windows)]
    {
        win_taskbar::rebind_count()
    }
    #[cfg(not(windows))]
    {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ConflictPolicy, DownloadFormat, DownloadOptions};

    fn task(id: u64, title: &str, status: TaskStatus, pct: f64, total: Option<u64>) -> TaskRecord {
        TaskRecord {
            task_id: id,
            attempt_id: format!("a{id}"),
            title: title.to_string(),
            url: "https://example.com/v".to_string(),
            format: DownloadFormat::Mp4,
            dest_dir: ".".to_string(),
            status,
            percent: pct,
            downloaded_bytes: 0,
            total_bytes: total,
            speed_bps: None,
            eta_secs: None,
            filepath: None,
            file_size_bytes: None,
            error_detail: None,
            parent_task_id: None,
            is_parent: false,
            child_summary: None,
            use_archive: false,
            conflict_policy: ConflictPolicy::Rename,
            quality_override: None,
            options: DownloadOptions::default(),
            duplicate_key: None,
            updated_at_ms: 0,
        }
    }

    #[test]
    fn taskbar_states_stay_honest_and_respect_pin_and_privacy() {
        // Extracting -> indeterminate, no fake percent
        let t_ext = task(1, "Clip A", TaskStatus::Extracting, 0.0, None);
        let s1 = compute_taskbar_state(&[t_ext], None, false, Language::En, true);
        assert_eq!(s1.mode, TaskbarProgressMode::Indeterminate);
        assert_eq!(s1.percent, None);

        // Verifying -> never 100% / complete before ffprobe finishes
        let t_ver = task(2, "Clip B", TaskStatus::Verifying, 100.0, Some(1000));
        let s2 = compute_taskbar_state(&[t_ver], None, false, Language::En, true);
        assert_eq!(s2.mode, TaskbarProgressMode::Indeterminate);
        assert_ne!(s2.percent, Some(100));

        // Privacy mode masks title
        let t_dl = task(3, "Secret Video", TaskStatus::Downloading, 42.0, Some(1000));
        let s3 = compute_taskbar_state(&[t_dl.clone()], None, true, Language::En, true);
        assert_eq!(s3.mode, TaskbarProgressMode::Normal);
        assert_eq!(s3.percent, Some(42));
        assert!(!s3.title.contains("Secret"));

        // Pinned job overrides aggregate
        let t_dl2 = task(4, "Other Video", TaskStatus::Downloading, 80.0, Some(1000));
        let s4 = compute_taskbar_state(&[t_dl.clone(), t_dl2.clone()], Some(4), false, Language::En, true);
        assert!(s4.is_pinned);
        assert_eq!(s4.percent, Some(80));

        // Unpinned multi-job aggregate
        let s5 = compute_taskbar_state(&[t_dl, t_dl2], None, false, Language::En, true);
        assert!(!s5.is_pinned);
        assert_eq!(s5.percent, Some(61));
        assert!(s5.title.contains("2 active"));
    }

    #[test]
    fn numeric_overlay_renders_at_all_dpi_sizes() {
        for sz in [16, 20, 24, 32] {
            let px = render_numeric_overlay_bgra(75, sz);
            assert_eq!(px.len(), sz * sz * 4);
            let opaque = px.chunks(4).filter(|c| c[3] == 255).count();
            assert!(opaque > sz * sz / 2);
        }
    }
}
