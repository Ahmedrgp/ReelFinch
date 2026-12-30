#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};

const IMAGE_DOS_SIGNATURE: u16 = 0x5A4D; // "MZ"
const IMAGE_NT_SIGNATURE: u32 = 0x0000_4550; // "PE\0\0"
const IMAGE_FILE_MACHINE_AMD64: u16 = 0x8664;
const IMAGE_NT_OPTIONAL_HDR64_MAGIC: u16 = 0x020B;
const IMAGE_SUBSYSTEM_WINDOWS_GUI: u16 = 2;
const IMAGE_SUBSYSTEM_WINDOWS_CUI: u16 = 3;

fn read_u16_le(buf: &[u8], off: usize) -> Result<u16, String> {
    let slice = buf
        .get(off..off + 2)
        .ok_or_else(|| format!("PE truncated reading u16 at offset 0x{off:x}"))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(buf: &[u8], off: usize) -> Result<u32, String> {
    let slice = buf
        .get(off..off + 4)
        .ok_or_else(|| format!("PE truncated reading u32 at offset 0x{off:x}"))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

/// Strictly parse Windows x64 PE32+ headers and return the `Subsystem` field.
fn parse_pe64_subsystem(bytes: &[u8]) -> Result<u16, String> {
    if bytes.len() < 0x40 {
        return Err("File is smaller than DOS header (0x40 bytes).".to_string());
    }
    let mz = read_u16_le(bytes, 0)?;
    if mz != IMAGE_DOS_SIGNATURE {
        return Err(format!("Missing MZ DOS header (got 0x{mz:04x})."));
    }
    let pe_off = read_u32_le(bytes, 0x3C)? as usize;
    let sig = read_u32_le(bytes, pe_off)?;
    if sig != IMAGE_NT_SIGNATURE {
        return Err(format!("Invalid PE signature at 0x{pe_off:x} (got 0x{sig:08x})."));
    }
    let coff_off = pe_off
        .checked_add(4)
        .ok_or_else(|| "PE offset overflow".to_string())?;
    let machine = read_u16_le(bytes, coff_off)?;
    if machine != IMAGE_FILE_MACHINE_AMD64 {
        return Err(format!(
            "Expected x64 PE machine 0x{IMAGE_FILE_MACHINE_AMD64:04x}, got 0x{machine:04x}."
        ));
    }
    let opt_size = read_u16_le(bytes, coff_off + 16)? as usize;
    if opt_size < 70 {
        return Err(format!("Optional header too short ({opt_size} bytes)."));
    }
    let opt_off = coff_off
        .checked_add(20)
        .ok_or_else(|| "Optional header offset overflow".to_string())?;
    if opt_off
        .checked_add(opt_size)
        .map(|end| end > bytes.len())
        .unwrap_or(true)
    {
        return Err("Optional header extends past end of file.".to_string());
    }
    let magic = read_u16_le(bytes, opt_off)?;
    if magic != IMAGE_NT_OPTIONAL_HDR64_MAGIC {
        return Err(format!(
            "Expected PE32+ optional magic 0x{IMAGE_NT_OPTIONAL_HDR64_MAGIC:04x}, got 0x{magic:04x}."
        ));
    }
    read_u16_le(bytes, opt_off + 68)
}

fn verify_file_subsystem(path: &Path, expected: u16) -> Result<u16, String> {
    if !path.is_file() {
        return Err(format!("Binary does not exist: {}", path.display()));
    }
    let bytes = fs::read(path).map_err(|e| format!("Failed reading {}: {e}", path.display()))?;
    let got = parse_pe64_subsystem(&bytes)?;
    if got != expected {
        return Err(format!(
            "{}: expected PE subsystem {expected}, got {got}",
            path.display()
        ));
    }
    Ok(got)
}

fn make_synthetic_pe64(machine: u16, magic: u16, opt_size: u16, subsystem: u16) -> Vec<u8> {
    let pe_off: usize = 0x80;
    let total = pe_off + 4 + 20 + (opt_size as usize).max(72);
    let mut buf = vec![0u8; total];
    buf[0..2].copy_from_slice(&IMAGE_DOS_SIGNATURE.to_le_bytes());
    buf[0x3C..0x40].copy_from_slice(&(pe_off as u32).to_le_bytes());
    buf[pe_off..pe_off + 4].copy_from_slice(&IMAGE_NT_SIGNATURE.to_le_bytes());
    let coff = pe_off + 4;
    buf[coff..coff + 2].copy_from_slice(&machine.to_le_bytes());
    buf[coff + 16..coff + 18].copy_from_slice(&opt_size.to_le_bytes());
    let opt = coff + 20;
    if opt + 2 <= buf.len() {
        buf[opt..opt + 2].copy_from_slice(&magic.to_le_bytes());
    }
    if opt + 70 <= buf.len() {
        buf[opt + 68..opt + 70].copy_from_slice(&subsystem.to_le_bytes());
    }
    buf
}

#[test]
fn pe_parser_rejects_malformed_wrong_machine_and_wrong_subsystem() {
    assert!(parse_pe64_subsystem(&[]).is_err());
    assert!(parse_pe64_subsystem(&[0u8; 64]).is_err());

    let mut bad_sig = make_synthetic_pe64(IMAGE_FILE_MACHINE_AMD64, IMAGE_NT_OPTIONAL_HDR64_MAGIC, 240, IMAGE_SUBSYSTEM_WINDOWS_GUI);
    bad_sig[0x80] = b'X';
    assert!(parse_pe64_subsystem(&bad_sig).is_err());

    let wrong_machine = make_synthetic_pe64(0x014C, IMAGE_NT_OPTIONAL_HDR64_MAGIC, 240, IMAGE_SUBSYSTEM_WINDOWS_GUI);
    assert!(parse_pe64_subsystem(&wrong_machine).is_err());

    let wrong_magic = make_synthetic_pe64(IMAGE_FILE_MACHINE_AMD64, 0x010B, 240, IMAGE_SUBSYSTEM_WINDOWS_GUI);
    assert!(parse_pe64_subsystem(&wrong_magic).is_err());

    let short_opt = make_synthetic_pe64(IMAGE_FILE_MACHINE_AMD64, IMAGE_NT_OPTIONAL_HDR64_MAGIC, 40, IMAGE_SUBSYSTEM_WINDOWS_GUI);
    assert!(parse_pe64_subsystem(&short_opt).is_err());

    let valid_gui = make_synthetic_pe64(IMAGE_FILE_MACHINE_AMD64, IMAGE_NT_OPTIONAL_HDR64_MAGIC, 240, IMAGE_SUBSYSTEM_WINDOWS_GUI);
    assert_eq!(parse_pe64_subsystem(&valid_gui).unwrap(), IMAGE_SUBSYSTEM_WINDOWS_GUI);

    let valid_cui = make_synthetic_pe64(IMAGE_FILE_MACHINE_AMD64, IMAGE_NT_OPTIONAL_HDR64_MAGIC, 240, IMAGE_SUBSYSTEM_WINDOWS_CUI);
    assert_eq!(parse_pe64_subsystem(&valid_cui).unwrap(), IMAGE_SUBSYSTEM_WINDOWS_CUI);

    assert!(verify_file_subsystem(Path::new("Z:\\nonexistent_reelfinch_binary.exe"), IMAGE_SUBSYSTEM_WINDOWS_GUI).is_err());
}

#[test]
fn rf29_binaries_match_expected_windows_pe_subsystems() {
    if let Ok(explicit_dir) = std::env::var("REELFINCH_PE_CHECK_DIR") {
        let dir = PathBuf::from(explicit_dir.trim());
        assert!(dir.is_dir(), "REELFINCH_PE_CHECK_DIR is not a directory: {}", dir.display());
        verify_file_subsystem(&dir.join("reelfinch.exe"), IMAGE_SUBSYSTEM_WINDOWS_GUI)
            .expect("staged reelfinch.exe must use IMAGE_SUBSYSTEM_WINDOWS_GUI (2)");
        verify_file_subsystem(&dir.join("rf_updater.exe"), IMAGE_SUBSYSTEM_WINDOWS_GUI)
            .expect("staged rf_updater.exe must use IMAGE_SUBSYSTEM_WINDOWS_GUI (2)");
        verify_file_subsystem(&dir.join("rf_native_host.exe"), IMAGE_SUBSYSTEM_WINDOWS_CUI)
            .expect("staged rf_native_host.exe must use IMAGE_SUBSYSTEM_WINDOWS_CUI (3)");
        return;
    }

    let main_exe = PathBuf::from(env!("CARGO_BIN_EXE_reelfinch"));
    let updater_exe = PathBuf::from(env!("CARGO_BIN_EXE_rf_updater"));
    let native_exe = PathBuf::from(env!("CARGO_BIN_EXE_rf_native_host"));

    if cfg!(debug_assertions) {
        // Debug builds intentionally keep console attached; still validate x64 PE32+ headers cleanly.
        let m_sub = parse_pe64_subsystem(&fs::read(&main_exe).expect("read debug reelfinch")).expect("valid PE64");
        let u_sub = parse_pe64_subsystem(&fs::read(&updater_exe).expect("read debug rf_updater")).expect("valid PE64");
        let n_sub = parse_pe64_subsystem(&fs::read(&native_exe).expect("read debug rf_native_host")).expect("valid PE64");
        assert!(m_sub == IMAGE_SUBSYSTEM_WINDOWS_GUI || m_sub == IMAGE_SUBSYSTEM_WINDOWS_CUI);
        assert!(u_sub == IMAGE_SUBSYSTEM_WINDOWS_GUI || u_sub == IMAGE_SUBSYSTEM_WINDOWS_CUI);
        assert_eq!(n_sub, IMAGE_SUBSYSTEM_WINDOWS_CUI);
    } else {
        // Release builds MUST enforce GUI (2) for reelfinch + rf_updater and CUI (3) for rf_native_host.
        verify_file_subsystem(&main_exe, IMAGE_SUBSYSTEM_WINDOWS_GUI)
            .expect("release reelfinch.exe must be IMAGE_SUBSYSTEM_WINDOWS_GUI (2)");
        verify_file_subsystem(&updater_exe, IMAGE_SUBSYSTEM_WINDOWS_GUI)
            .expect("release rf_updater.exe must be IMAGE_SUBSYSTEM_WINDOWS_GUI (2)");
        verify_file_subsystem(&native_exe, IMAGE_SUBSYSTEM_WINDOWS_CUI)
            .expect("release rf_native_host.exe must be IMAGE_SUBSYSTEM_WINDOWS_CUI (3)");
    }
}
