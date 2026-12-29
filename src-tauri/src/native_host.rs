use crate::error::AppError;
use crate::portable::PORTABLE_MARKER_FILE;
use crate::store::atomic_write;
use crate::win_integration::{hkcu_delete_tree, hkcu_read_sz, hkcu_write_sz, test_registry_root};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const NATIVE_HOST_NAME: &str = "app.reelfinch.companion";
pub const NATIVE_HOST_EXE_NAME: &str = "rf_native_host.exe";
pub const NATIVE_HOST_MANIFEST_FILE: &str = "rf_native_host.json";
pub const MAX_NATIVE_MSG_BYTES: usize = 8192;

/// Fixed Chrome/Edge/Brave Extension ID derived from the public RSA key in `browser_extension/manifest.json`.
pub const CANONICAL_EXTENSION_ID: &str = "fccnaikfnkdlmmnancfboocbhfajeihm";
pub const ALLOWED_EXTENSION_IDS: &[&str] = &[CANONICAL_EXTENSION_ID];

pub const NATIVE_HOST_REGISTRY_PATHS: &[(&str, &str)] = &[
    (
        "chrome",
        r"Software\Google\Chrome\NativeMessagingHosts\app.reelfinch.companion",
    ),
    (
        "edge",
        r"Software\Microsoft\Edge\NativeMessagingHosts\app.reelfinch.companion",
    ),
    (
        "chromium",
        r"Software\Chromium\NativeMessagingHosts\app.reelfinch.companion",
    ),
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NativeHostBrowserReg {
    pub browser: String,
    pub registered: bool,
    pub target_manifest: Option<String>,
    pub target_exists: bool,
    pub target_is_portable: bool,
    pub points_to_current: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NativeHostStatus {
    pub host_name: String,
    pub manifest_path: String,
    pub manifest_exists: bool,
    pub host_exe_exists: bool,
    pub connected_to_current: bool,
    pub any_working_other: bool,
    pub other_mode: Option<String>,
    pub browsers: Vec<NativeHostBrowserReg>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DetectedBrowserInfo {
    pub id: String,
    pub name: String,
    pub exe_path: String,
    pub extensions_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeMsgError {
    EmptyLength,
    Oversized(u32),
    Truncated,
    Io(String),
}

impl std::fmt::Display for NativeMsgError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyLength => write!(f, "Message length must be greater than zero."),
            Self::Oversized(n) => write!(
                f,
                "Message length {n} exceeds {MAX_NATIVE_MSG_BYTES} byte limit."
            ),
            Self::Truncated => write!(f, "Message body ended before promised byte length."),
            Self::Io(e) => write!(f, "Native messaging I/O error: {e}"),
        }
    }
}

/// Derive Chrome/Edge 32-character `a..p` extension ID from a base64-encoded SubjectPublicKeyInfo DER key.
pub fn derive_chrome_extension_id_from_b64_key(b64_key: &str) -> Result<String, AppError> {
    let clean: String = b64_key.chars().filter(|c| !c.is_whitespace()).collect();
    let der = base64::engine::general_purpose::STANDARD
        .decode(clean.as_bytes())
        .map_err(|e| AppError::invalid_input(format!("Invalid base64 extension key: {e}")))?;
    let digest = Sha256::digest(&der);
    let mut id = String::with_capacity(32);
    for byte in &digest[..16] {
        id.push((b'a' + (byte >> 4)) as char);
        id.push((b'a' + (byte & 0x0F)) as char);
    }
    Ok(id)
}

/// Validate Chrome/Edge caller origin argument (`chrome-extension://<id>/`).
pub fn is_allowed_origin_arg(raw_origin: &str) -> bool {
    let trimmed = raw_origin.trim();
    let low = trimmed.to_ascii_lowercase();
    let Some(rest) = low.strip_prefix("chrome-extension://") else {
        return false;
    };
    let id = rest.trim_end_matches('/');
    ALLOWED_EXTENSION_IDS
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(id))
}

/// Build the Native Messaging host manifest JSON pointing to `host_exe_path`.
pub fn build_host_manifest_json(host_exe_path: &Path) -> String {
    let allowed_origins: Vec<String> = ALLOWED_EXTENSION_IDS
        .iter()
        .map(|id| format!("chrome-extension://{id}/"))
        .collect();
    let obj = serde_json::json!({
        "name": NATIVE_HOST_NAME,
        "description": "ReelFinch native messaging companion host",
        "path": host_exe_path.to_string_lossy().to_string(),
        "type": "stdio",
        "allowed_origins": allowed_origins,
    });
    serde_json::to_string_pretty(&obj).unwrap_or_else(|_| "{}".to_string()) + "\n"
}

pub fn write_host_manifest(target_dir: &Path, host_exe_path: &Path) -> Result<PathBuf, AppError> {
    std::fs::create_dir_all(target_dir)
        .map_err(|e| AppError::io(format!("Failed creating host manifest dir: {e}")))?;
    let manifest_path = target_dir.join(NATIVE_HOST_MANIFEST_FILE);
    let json = build_host_manifest_json(host_exe_path);
    atomic_write(&manifest_path, json.as_bytes())?;
    Ok(manifest_path)
}

/// Read one standard Chrome Native Messaging frame (4-byte LE length prefix + UTF-8 JSON bytes).
/// Returns `Ok(None)` on clean EOF before the 4-byte header.
/// Refuses zero or > `MAX_NATIVE_MSG_BYTES` BEFORE allocating a payload buffer.
pub fn read_native_message<R: Read>(reader: &mut R) -> Result<Option<Vec<u8>>, NativeMsgError> {
    let mut len_buf = [0u8; 4];
    let mut read_len = 0usize;
    while read_len < 4 {
        match reader.read(&mut len_buf[read_len..]) {
            Ok(0) => {
                if read_len == 0 {
                    return Ok(None);
                }
                return Err(NativeMsgError::Truncated);
            }
            Ok(n) => read_len += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(NativeMsgError::Io(e.to_string())),
        }
    }

    let msg_len = u32::from_le_bytes(len_buf);
    if msg_len == 0 {
        return Err(NativeMsgError::EmptyLength);
    }
    if msg_len as usize > MAX_NATIVE_MSG_BYTES {
        return Err(NativeMsgError::Oversized(msg_len));
    }

    let mut payload = vec![0u8; msg_len as usize];
    let mut offset = 0usize;
    while offset < payload.len() {
        match reader.read(&mut payload[offset..]) {
            Ok(0) => return Err(NativeMsgError::Truncated),
            Ok(n) => offset += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(NativeMsgError::Io(e.to_string())),
        }
    }
    Ok(Some(payload))
}

pub fn write_native_message<W: Write>(
    writer: &mut W,
    value: &serde_json::Value,
) -> Result<(), AppError> {
    let body = serde_json::to_vec(value)
        .map_err(|e| AppError::internal(format!("Failed serializing native message: {e}")))?;
    let len = u32::try_from(body.len())
        .map_err(|_| AppError::internal("Native message response exceeded u32 length."))?;
    writer
        .write_all(&len.to_le_bytes())
        .map_err(|e| AppError::io(format!("Native stdout write failed: {e}")))?;
    writer
        .write_all(&body)
        .map_err(|e| AppError::io(format!("Native stdout write failed: {e}")))?;
    writer
        .flush()
        .map_err(|e| AppError::io(format!("Native stdout flush failed: {e}")))?;
    Ok(())
}

pub fn native_host_subkey(rel_subkey: &str) -> String {
    match test_registry_root() {
        Some(base) => format!(r"{base}\{rel_subkey}"),
        None => rel_subkey.to_string(),
    }
}

fn norm_path_str(p: &Path) -> String {
    let s = p.to_string_lossy().replace('/', "\\");
    let stripped = s.strip_prefix(r"\\?\").unwrap_or(&s);
    stripped.trim_end_matches('\\').to_ascii_lowercase()
}

pub fn path_is_under_dir(candidate: &Path, root_dir: &Path) -> bool {
    let c = norm_path_str(candidate);
    let r = norm_path_str(root_dir);
    if c.is_empty() || r.is_empty() {
        return false;
    }
    c == r || c.starts_with(&format!("{r}\\"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ManifestTargetKind {
    MissingOrBroken,
    WorkingPortable(PathBuf),
    WorkingInstalled(PathBuf),
}

fn classify_registered_manifest(manifest_path_str: Option<&str>) -> ManifestTargetKind {
    let Some(raw) = manifest_path_str.map(str::trim).filter(|s| !s.is_empty()) else {
        return ManifestTargetKind::MissingOrBroken;
    };
    let mpath = PathBuf::from(raw);
    if !mpath.is_file() {
        return ManifestTargetKind::MissingOrBroken;
    }
    let Ok(text) = std::fs::read_to_string(&mpath) else {
        return ManifestTargetKind::MissingOrBroken;
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) else {
        return ManifestTargetKind::MissingOrBroken;
    };
    let Some(exe_str) = val.get("path").and_then(|v| v.as_str()).map(str::trim) else {
        return ManifestTargetKind::MissingOrBroken;
    };
    if exe_str.is_empty() {
        return ManifestTargetKind::MissingOrBroken;
    }
    let exe_path = PathBuf::from(exe_str);
    if !exe_path.is_file() {
        return ManifestTargetKind::MissingOrBroken;
    }
    let dir = exe_path
        .parent()
        .or_else(|| mpath.parent())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    if dir.join(PORTABLE_MARKER_FILE).is_file() {
        ManifestTargetKind::WorkingPortable(mpath)
    } else {
        ManifestTargetKind::WorkingInstalled(mpath)
    }
}

pub fn get_native_host_status(exe_dir: &Path) -> NativeHostStatus {
    let manifest_path = exe_dir.join(NATIVE_HOST_MANIFEST_FILE);
    let host_exe_path = exe_dir.join(NATIVE_HOST_EXE_NAME);
    let mut browsers = Vec::with_capacity(NATIVE_HOST_REGISTRY_PATHS.len());
    let mut connected_any = false;
    let mut other_mode: Option<String> = None;

    for (browser, rel_key) in NATIVE_HOST_REGISTRY_PATHS {
        let full_key = native_host_subkey(rel_key);
        let raw_val = hkcu_read_sz(&full_key, "");
        let registered = raw_val
            .as_deref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        let kind = classify_registered_manifest(raw_val.as_deref());
        let (target_exists, target_is_portable) = match &kind {
            ManifestTargetKind::MissingOrBroken => (false, false),
            ManifestTargetKind::WorkingPortable(_) => (true, true),
            ManifestTargetKind::WorkingInstalled(_) => (true, false),
        };
        let points_to_current = raw_val
            .as_deref()
            .map(|s| path_is_under_dir(Path::new(s.trim()), exe_dir))
            .unwrap_or(false);
        if points_to_current && target_exists {
            connected_any = true;
        } else if !points_to_current && target_exists && other_mode.is_none() {
            other_mode = Some(if target_is_portable {
                "portable".to_string()
            } else {
                "installed".to_string()
            });
        }
        browsers.push(NativeHostBrowserReg {
            browser: (*browser).to_string(),
            registered,
            target_manifest: raw_val,
            target_exists,
            target_is_portable,
            points_to_current,
        });
    }

    NativeHostStatus {
        host_name: NATIVE_HOST_NAME.to_string(),
        manifest_path: manifest_path.to_string_lossy().to_string(),
        manifest_exists: manifest_path.is_file(),
        host_exe_exists: host_exe_path.is_file(),
        connected_to_current: connected_any,
        any_working_other: other_mode.is_some(),
        other_mode,
        browsers,
    }
}

/// Register or auto-repair the 3 HKCU Native Messaging keys for Installed mode.
/// Repairs missing or broken entries (including after core ZIP upgrades from v1.1.x),
/// and NEVER overwrites a working Portable registration.
pub fn ensure_installed_native_host_registered(exe_dir: &Path) -> Result<NativeHostStatus, AppError> {
    let host_exe = exe_dir.join(NATIVE_HOST_EXE_NAME);
    if !host_exe.is_file() {
        return Ok(get_native_host_status(exe_dir));
    }
    let manifest_path = write_host_manifest(exe_dir, &host_exe)?;
    let manifest_str = manifest_path.to_string_lossy().to_string();

    for (_browser, rel_key) in NATIVE_HOST_REGISTRY_PATHS {
        let full_key = native_host_subkey(rel_key);
        let existing = hkcu_read_sz(&full_key, "");
        match classify_registered_manifest(existing.as_deref()) {
            ManifestTargetKind::WorkingPortable(_) => {
                // Never overwrite a working Portable registration.
            }
            ManifestTargetKind::WorkingInstalled(p) if path_is_under_dir(&p, exe_dir) => {
                if existing.as_deref() != Some(manifest_str.as_str()) {
                    hkcu_write_sz(&full_key, "", &manifest_str)?;
                }
            }
            ManifestTargetKind::WorkingInstalled(_) => {
                // Keep another working Installed copy untouched if distinct.
            }
            ManifestTargetKind::MissingOrBroken => {
                hkcu_write_sz(&full_key, "", &manifest_str)?;
            }
        }
    }
    Ok(get_native_host_status(exe_dir))
}

/// Explicitly connect Portable Lite to the 3 HKCU Native Messaging keys.
/// NEVER overwrites a working Installed registration.
pub fn connect_portable_native_host(exe_dir: &Path) -> Result<NativeHostStatus, AppError> {
    let host_exe = exe_dir.join(NATIVE_HOST_EXE_NAME);
    if !host_exe.is_file() {
        return Err(AppError::not_found(
            "rf_native_host.exe is missing beside reelfinch.exe.",
        ));
    }
    let manifest_path = write_host_manifest(exe_dir, &host_exe)?;
    let manifest_str = manifest_path.to_string_lossy().to_string();

    for (_browser, rel_key) in NATIVE_HOST_REGISTRY_PATHS {
        let full_key = native_host_subkey(rel_key);
        let existing = hkcu_read_sz(&full_key, "");
        match classify_registered_manifest(existing.as_deref()) {
            ManifestTargetKind::WorkingInstalled(_) => {
                // Never overwrite a working Installed registration.
            }
            ManifestTargetKind::MissingOrBroken | ManifestTargetKind::WorkingPortable(_) => {
                hkcu_write_sz(&full_key, "", &manifest_str)?;
            }
        }
    }
    Ok(get_native_host_status(exe_dir))
}

/// Refresh Portable Lite manifest path if user previously opted in (e.g. after USB drive letter change).
/// Writes ZERO registry entries when `opted_in == false`.
pub fn refresh_portable_native_host_if_connected(
    exe_dir: &Path,
    opted_in: bool,
) -> Result<Option<NativeHostStatus>, AppError> {
    if !opted_in {
        return Ok(None);
    }
    let host_exe = exe_dir.join(NATIVE_HOST_EXE_NAME);
    if !host_exe.is_file() {
        return Ok(Some(get_native_host_status(exe_dir)));
    }
    let status = connect_portable_native_host(exe_dir)?;
    Ok(Some(status))
}

/// Remove HKCU Native Messaging host keys ONLY when their target manifest lives inside `target_dir`.
/// Safe for both Portable Disconnect and NSIS uninstall.
pub fn unregister_native_host_if_under(target_dir: &Path) -> Result<usize, AppError> {
    let mut removed = 0usize;
    for (_browser, rel_key) in NATIVE_HOST_REGISTRY_PATHS {
        let full_key = native_host_subkey(rel_key);
        let existing = hkcu_read_sz(&full_key, "");
        if let Some(raw) = existing {
            if path_is_under_dir(Path::new(raw.trim()), target_dir) {
                hkcu_delete_tree(&full_key)?;
                removed += 1;
            }
        }
    }
    Ok(removed)
}

/// Remove legacy `reelfinch://` and `byload://` HKCU protocol keys ONLY when their command points inside `target_dir`.
pub fn unregister_protocols_if_under(target_dir: &Path) -> Result<usize, AppError> {
    let mut removed = 0usize;
    let target_norm = norm_path_str(target_dir);
    if target_norm.is_empty() {
        return Ok(0);
    }
    for scheme in ["reelfinch", "byload"] {
        let root = crate::win_integration::protocol_scheme_subkey(scheme);
        let cmd_key = format!(r"{root}\shell\open\command");
        if let Some(cmd) = hkcu_read_sz(&cmd_key, "") {
            let cmd_norm = cmd.replace('/', "\\").to_ascii_lowercase();
            let exe_candidate = extract_exe_from_command(&cmd_norm);
            let matches_dir = exe_candidate
                .as_deref()
                .map(|p| path_is_under_dir(Path::new(p), target_dir))
                .unwrap_or_else(|| cmd_norm.contains(&target_norm));
            if matches_dir {
                hkcu_delete_tree(&root)?;
                removed += 1;
            }
        }
    }
    Ok(removed)
}

fn extract_exe_from_command(cmd: &str) -> Option<String> {
    let trimmed = cmd.trim();
    if let Some(rest) = trimmed.strip_prefix('"') {
        let end = rest.find('"')?;
        Some(rest[..end].to_string())
    } else {
        trimmed.split_whitespace().next().map(str::to_string)
    }
}

/// Read `<app_dir>/browser_extension/manifest.json` version string (checking common dev layouts too).
pub fn read_extension_disk_version(app_dir: &Path) -> Option<String> {
    let candidates = [
        Some(app_dir.join("browser_extension").join("manifest.json")),
        Some(
            app_dir
                .join("resources")
                .join("browser_extension")
                .join("manifest.json"),
        ),
        app_dir
            .ancestors()
            .nth(2)
            .map(|d| d.join("browser_extension").join("manifest.json")),
        app_dir
            .ancestors()
            .nth(3)
            .map(|d| d.join("browser_extension").join("manifest.json")),
    ];
    for path in candidates.into_iter().flatten() {
        if path.is_file() {
            if let Ok(text) = std::fs::read_to_string(&path) {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) {
                    if let Some(ver) = val.get("version").and_then(|v| v.as_str()) {
                        let clean = ver.trim();
                        if !clean.is_empty() {
                            return Some(clean.to_string());
                        }
                    }
                }
            }
        }
    }
    None
}

/// Detect installed Chromium browsers (Chrome, Edge, Brave) from standard Windows install locations.
pub fn detect_installed_browsers() -> Vec<DetectedBrowserInfo> {
    let mut found = Vec::new();
    let pf = std::env::var_os("ProgramFiles").map(PathBuf::from);
    let pf86 = std::env::var_os("ProgramFiles(x86)").map(PathBuf::from);
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);

    let specs: &[(&str, &str, &str, &str)] = &[
        (
            "chrome",
            "Chrome",
            r"Google\Chrome\Application\chrome.exe",
            "chrome://extensions",
        ),
        (
            "edge",
            "Edge",
            r"Microsoft\Edge\Application\msedge.exe",
            "edge://extensions",
        ),
        (
            "brave",
            "Brave",
            r"BraveSoftware\Brave-Browser\Application\brave.exe",
            "brave://extensions",
        ),
    ];

    for (id, name, rel, ext_url) in specs {
        let mut hit: Option<PathBuf> = None;
        for root in [pf.as_ref(), pf86.as_ref(), local.as_ref()]
            .into_iter()
            .flatten()
        {
            let cand = root.join(rel);
            if cand.is_file() {
                hit = Some(cand);
                break;
            }
        }
        if let Some(exe) = hit {
            found.push(DetectedBrowserInfo {
                id: (*id).to_string(),
                name: (*name).to_string(),
                exe_path: exe.to_string_lossy().to_string(),
                extensions_url: (*ext_url).to_string(),
            });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn native_framing_enforces_size_limits_and_truncation() {
        let mut zero_buf = Cursor::new(0u32.to_le_bytes().to_vec());
        assert_eq!(read_native_message(&mut zero_buf), Err(NativeMsgError::EmptyLength));

        let mut big_buf = Cursor::new(8193u32.to_le_bytes().to_vec());
        assert_eq!(read_native_message(&mut big_buf), Err(NativeMsgError::Oversized(8193)));

        let mut trunc = Cursor::new([10u8, 0, 0, 0, b'{', b'"']);
        assert_eq!(read_native_message(&mut trunc), Err(NativeMsgError::Truncated));

        let mut eof = Cursor::new(Vec::<u8>::new());
        assert_eq!(read_native_message(&mut eof), Ok(None));

        let mut ok_out = Vec::new();
        let val = serde_json::json!({"ok": true, "action": "status"});
        write_native_message(&mut ok_out, &val).expect("write ok");
        let mut reader = Cursor::new(ok_out);
        let decoded = read_native_message(&mut reader)
            .expect("read ok")
            .expect("some frame");
        let parsed: serde_json::Value = serde_json::from_slice(&decoded).expect("json");
        assert_eq!(parsed["ok"], true);
    }
}
