use crate::models::ThemeState;

/// Read Windows user app theme preference (AppsUseLightTheme). Returns true when dark mode is preferred.
#[cfg(windows)]
pub fn system_prefers_dark() -> bool {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_DWORD,
    };

    let subkey: Vec<u16> = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut hkey: HKEY = std::ptr::null_mut();
    let st = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) };
    if st != 0 || hkey.is_null() {
        return true;
    }
    let val_name: Vec<u16> = "AppsUseLightTheme"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut val_type: u32 = 0;
    let mut data: u32 = 0;
    let mut data_len: u32 = std::mem::size_of::<u32>() as u32;
    let qst = unsafe {
        RegQueryValueExW(
            hkey,
            val_name.as_ptr(),
            std::ptr::null_mut(),
            &mut val_type,
            &mut data as *mut u32 as *mut u8,
            &mut data_len,
        )
    };
    unsafe { RegCloseKey(hkey) };
    if qst == 0 && val_type == REG_DWORD {
        return data == 0;
    }
    true
}

#[cfg(not(windows))]
pub fn system_prefers_dark() -> bool {
    true
}

pub fn resolve_theme_state(theme_mode: &str) -> ThemeState {
    let sys_dark = system_prefers_dark();
    let resolved_dark = match theme_mode.trim().to_ascii_lowercase().as_str() {
        "dark" => true,
        "light" => false,
        _ => sys_dark,
    };
    ThemeState {
        system_prefers_dark: sys_dark,
        resolved_dark,
    }
}

/// Sync native Windows 10/11 titlebar light/dark chrome via DWMWA_USE_IMMERSIVE_DARK_MODE (20/19).
#[cfg(windows)]
pub fn apply_window_titlebar_theme(hwnd_isize: isize, dark: bool) -> bool {
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;

    if hwnd_isize == 0 {
        return false;
    }
    let hwnd = hwnd_isize as _;
    let enabled: i32 = if dark { 1 } else { 0 };
    // Attribute 20 works on Win10 20H1+ and Win11; attribute 19 covers older Win10 builds.
    let hr20 = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            20,
            &enabled as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        )
    };
    if hr20 == 0 {
        return true;
    }
    let hr19 = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            19,
            &enabled as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        )
    };
    hr19 == 0
}

#[cfg(not(windows))]
pub fn apply_window_titlebar_theme(_hwnd_isize: isize, _dark: bool) -> bool {
    false
}
