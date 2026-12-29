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

/// Titlebar `(caption, text)` colors for a theme variant, as Windows COLORREF (`0x00BBGGRR`).
/// `pure_variant` means OLED True Black when dark and Crisp Pure White when light.
pub fn titlebar_colors_for_theme(dark: bool, pure_variant: bool) -> (u32, u32) {
    match (dark, pure_variant) {
        (true, false) => (0x0015_1515, 0x00EB_F6FF),
        (true, true) => (0x0000_0000, 0x00EB_F6FF),
        (false, false) => (0x00EB_F6FF, 0x0015_1515),
        (false, true) => (0x00FF_FFFF, 0x0015_1515),
    }
}

/// Sync the native titlebar: light/dark chrome via DWMWA_USE_IMMERSIVE_DARK_MODE (20/19), plus exact
/// caption and text colors on Windows 11. Returns whether the light/dark attribute was accepted.
#[cfg(windows)]
pub fn apply_window_titlebar_theme(hwnd_isize: isize, dark: bool, pure_variant: bool) -> bool {
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR,
    };

    if hwnd_isize == 0 {
        return false;
    }
    let set_attr = |attr: u32, value: u32| -> bool {
        let hr = unsafe {
            DwmSetWindowAttribute(
                hwnd_isize as _,
                attr,
                &value as *const u32 as *const _,
                std::mem::size_of::<u32>() as u32,
            )
        };
        hr == 0
    };

    // Attribute 20 works on Win10 20H1+ and Win11; attribute 19 covers older Win10 builds.
    let dark_applied = set_attr(20, dark as u32) || set_attr(19, dark as u32);

    // Windows 10 rejects these two attributes; it keeps the plain light/dark titlebar set above.
    let (caption, text) = titlebar_colors_for_theme(dark, pure_variant);
    let _ = set_attr(DWMWA_CAPTION_COLOR as u32, caption);
    let _ = set_attr(DWMWA_TEXT_COLOR as u32, text);
    dark_applied
}

#[cfg(not(windows))]
pub fn apply_window_titlebar_theme(_hwnd_isize: isize, _dark: bool, _pure_variant: bool) -> bool {
    false
}
