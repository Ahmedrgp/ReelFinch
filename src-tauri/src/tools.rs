use crate::models::{EngineStatus, EngineToolInfo};
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone)]
pub struct ToolPaths {
    pub tools_dir: Option<PathBuf>,
    pub yt_dlp: Option<PathBuf>,
    pub bundled_yt_dlp: Option<PathBuf>,
    pub ffmpeg: Option<PathBuf>,
    pub ffprobe: Option<PathBuf>,
    pub quickjs: Option<PathBuf>,
}

impl ToolPaths {
    pub fn discover() -> Self {
        Self::discover_inner(None)
    }

    pub fn discover_with_data_dir(data_dir: &Path) -> Self {
        Self::discover_inner(Some(data_dir))
    }

    fn discover_inner(data_dir: Option<&Path>) -> Self {
        let mut search_dirs: Vec<PathBuf> = Vec::new();
        if let Ok(env_dir) = std::env::var("REELFINCH_TOOLS_DIR") {
            let trimmed = env_dir.trim();
            if !trimmed.is_empty() {
                search_dirs.push(PathBuf::from(trimmed));
            }
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(parent) = exe.parent() {
                search_dirs.push(parent.join("binaries"));
                search_dirs.push(parent.to_path_buf());
                if let Some(gparent) = parent.parent() {
                    if let Some(ggparent) = gparent.parent() {
                        search_dirs.push(ggparent.join("binaries"));
                    }
                }
            }
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            search_dirs.push(PathBuf::from(local).join("ReelFinch").join("tools"));
        }

        let bundled_yt_dlp = find_in_dirs(&search_dirs, "yt-dlp.exe");
        let mut yt_dlp = bundled_yt_dlp.clone();
        if let Some(dd) = data_dir {
            let active_updated = dd.join("engine").join("active").join("yt-dlp.exe");
            if active_updated.is_file() {
                yt_dlp = Some(active_updated);
            }
        }
        let ffmpeg = find_in_dirs(&search_dirs, "ffmpeg.exe");
        let ffprobe = find_in_dirs(&search_dirs, "ffprobe.exe");
        let quickjs = find_in_dirs(&search_dirs, "qjs.exe");

        let tools_dir = ffmpeg
            .as_ref()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .or_else(|| bundled_yt_dlp.as_ref().and_then(|p| p.parent().map(Path::to_path_buf)))
            .or_else(|| yt_dlp.as_ref().and_then(|p| p.parent().map(Path::to_path_buf)));

        Self {
            tools_dir,
            yt_dlp,
            bundled_yt_dlp,
            ffmpeg,
            ffprobe,
            quickjs,
        }
    }

    pub fn probe_status(&self, data_dir: &Path) -> EngineStatus {
        let (yt_info, ff_info, fp_info, qj_info, quickjs_recognized) = std::thread::scope(|s| {
            let h_yt = s.spawn(|| probe_tool(&self.yt_dlp, &["--version"]));
            let h_ff = s.spawn(|| probe_tool(&self.ffmpeg, &["-version"]));
            let h_fp = s.spawn(|| probe_tool(&self.ffprobe, &["-version"]));
            let h_qj = s.spawn(|| probe_tool(&self.quickjs, &["--help"]));
            let h_rec = s.spawn(|| verify_quickjs_with_ytdlp(&self.yt_dlp, &self.quickjs));
            (
                h_yt.join().unwrap_or(EngineToolInfo { present: false, path: None, version: None }),
                h_ff.join().unwrap_or(EngineToolInfo { present: false, path: None, version: None }),
                h_fp.join().unwrap_or(EngineToolInfo { present: false, path: None, version: None }),
                h_qj.join().unwrap_or(EngineToolInfo { present: false, path: None, version: None }),
                h_rec.join().unwrap_or(false),
            )
        });

        EngineStatus {
            data_dir: data_dir.to_string_lossy().to_string(),
            webview2_version: detect_webview2_version(),
            yt_dlp: yt_info,
            ffmpeg: ff_info,
            ffprobe: fp_info,
            quickjs: qj_info,
            quickjs_recognized,
        }
    }
}

fn find_in_dirs(dirs: &[PathBuf], file_name: &str) -> Option<PathBuf> {
    for dir in dirs {
        let candidate = dir.join(file_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn run_capture_first_line(exe: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8");
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let output = crate::job::output_with_spawn_lock(&mut cmd).ok()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let combined = if !stdout.trim().is_empty() {
        stdout
    } else {
        stderr
    };
    combined
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_string)
}

fn probe_tool(path_opt: &Option<PathBuf>, args: &[&str]) -> EngineToolInfo {
    match path_opt {
        Some(path) if path.is_file() => {
            let version = run_capture_first_line(path, args);
            EngineToolInfo {
                present: true,
                path: Some(path.to_string_lossy().to_string()),
                version,
            }
        }
        _ => EngineToolInfo {
            present: false,
            path: None,
            version: None,
        },
    }
}

/// Confirm yt-dlp accepts --js-runtimes quickjs:<path> without runtime configuration errors.
pub fn verify_quickjs_with_ytdlp(yt_dlp: &Option<PathBuf>, quickjs: &Option<PathBuf>) -> bool {
    let (Some(yt), Some(qj)) = (yt_dlp, quickjs) else {
        return false;
    };
    if !yt.is_file() || !qj.is_file() {
        return false;
    }
    let runtime_arg = format!("quickjs:{}", qj.to_string_lossy());
    let mut cmd = Command::new(yt);
    cmd.args([
        "--ignore-config",
        "--verbose",
        "--no-warnings",
        "--js-runtimes",
        &runtime_arg,
        "--version",
    ])
    .env("PYTHONUTF8", "1")
    .env("PYTHONIOENCODING", "utf-8");
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let Ok(output) = crate::job::output_with_spawn_lock(&mut cmd) else {
        return false;
    };
    if !output.status.success() {
        return false;
    }
    let stderr = String::from_utf8_lossy(&output.stderr).to_lowercase();
    let stdout = String::from_utf8_lossy(&output.stdout);
    !stdout.trim().is_empty() && !stderr.contains("invalid js runtime") && !stderr.contains("unavailable")
}

#[cfg(windows)]
pub fn detect_webview2_version() -> Option<String> {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
        KEY_READ, REG_SZ,
    };

    let subkeys = [
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        ),
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        ),
        (
            HKEY_CURRENT_USER,
            r"SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        ),
    ];

    for (root, subkey) in subkeys {
        let mut hkey: HKEY = std::ptr::null_mut();
        let sub_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
        let status = unsafe { RegOpenKeyExW(root, sub_w.as_ptr(), 0, KEY_READ, &mut hkey) };
        if status != 0 || hkey.is_null() {
            continue;
        }
        let val_name: Vec<u16> = "pv".encode_utf16().chain(std::iter::once(0)).collect();
        let mut val_type: u32 = 0;
        let mut buf = vec![0u16; 128];
        let mut buf_bytes = (buf.len() * 2) as u32;
        let qstatus = unsafe {
            RegQueryValueExW(
                hkey,
                val_name.as_ptr(),
                std::ptr::null_mut(),
                &mut val_type,
                buf.as_mut_ptr() as *mut u8,
                &mut buf_bytes,
            )
        };
        unsafe { RegCloseKey(hkey) };
        if qstatus == 0 && val_type == REG_SZ {
            let units = (buf_bytes as usize) / 2;
            let slice = &buf[..units.min(buf.len())];
            let trimmed: Vec<u16> = slice.iter().copied().take_while(|&c| c != 0).collect();
            let ver = String::from_utf16_lossy(&trimmed).trim().to_string();
            if !ver.is_empty() && ver != "0.0.0.0" {
                return Some(ver);
            }
        }
    }
    None
}

#[cfg(not(windows))]
pub fn detect_webview2_version() -> Option<String> {
    None
}
