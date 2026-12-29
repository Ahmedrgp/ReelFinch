use reelfinch_lib::tray::select_tray_icon_bytes;
use reelfinch_lib::win_integration::{
    apply_startup_setting, get_windows_integration_status, hkcu_delete_tree,
};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static REG_LOCK: Mutex<()> = Mutex::new(());

struct RegGuard(String);
impl Drop for RegGuard {
    fn drop(&mut self) {
        let _ = hkcu_delete_tree(&self.0);
        std::env::remove_var("REELFINCH_REG_TEST_SUBKEY");
    }
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn parse_ico_sizes(bytes: &[u8]) -> Vec<u32> {
    assert!(bytes.len() >= 6);
    let reserved = u16::from_le_bytes([bytes[0], bytes[1]]);
    let img_type = u16::from_le_bytes([bytes[2], bytes[3]]);
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    assert_eq!(reserved, 0);
    assert_eq!(img_type, 1);
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = 6 + i * 16;
        let w = bytes[off] as u32;
        let h = bytes[off + 1] as u32;
        let dim = if w == 0 { 256 } else { w };
        let dim_h = if h == 0 { 256 } else { h };
        assert_eq!(dim, dim_h, "ICO frame must be square");
        out.push(dim);
    }
    out
}

#[test]
fn rf16_ico_has_exact_11_frames_and_sources_exist() {
    let root = repo_root();
    let large_svg = std::fs::read_to_string(root.join("design").join("finch-mark.svg")).expect("large svg");
    let small_svg = std::fs::read_to_string(root.join("design").join("finch-mark-small.svg")).expect("small svg");
    assert!(large_svg.contains("#151515"), "large SVG must keep black play triangle");
    assert!(!small_svg.contains("#151515"), "small SVG must omit black play triangle");
    for wing_color in ["#9E2F04", "#FFB26B", "#FFE1C2"] {
        assert!(
            small_svg.contains(wing_color),
            "small SVG must include origami wing facet {wing_color}"
        );
    }

    for ext_file in ["browser_extension/youtube-content.js", "browser_extension/popup.html"] {
        let txt = std::fs::read_to_string(root.join(ext_file)).expect("extension file");
        let svg_start = txt.find("viewBox=\"0 0 100 100\"").expect("finch svg start");
        let svg_end = txt[svg_start..].find("</svg>").expect("finch svg end") + svg_start;
        let svg_slice = &txt[svg_start..svg_end];
        assert!(
            !svg_slice.contains("fill=\"#151515\""),
            "{ext_file} finch SVG must omit black play triangle"
        );
        for wing_color in ["#9E2F04", "#FFB26B", "#FFE1C2"] {
            assert!(
                svg_slice.contains(wing_color),
                "{ext_file} finch SVG must match winged small finch facet {wing_color}"
            );
        }
    }

    let ico = std::fs::read(root.join("src-tauri").join("icons").join("icon.ico")).expect("icon.ico");
    let sizes = parse_ico_sizes(&ico);
    assert_eq!(
        sizes,
        vec![16, 20, 24, 30, 32, 36, 40, 48, 64, 128, 256],
        "icon.ico must contain exact 11 frames"
    );

    for name in ["tray-16.png", "tray-24.png", "tray-32.png", "tray-48.png"] {
        assert!(root.join("src-tauri").join("icons").join(name).is_file(), "missing {name}");
    }
    for name in ["icon16.png", "icon32.png", "icon48.png", "icon128.png"] {
        assert!(root.join("browser_extension").join("icons").join(name).is_file(), "missing ext {name}");
    }
    assert!(root.join("src-tauri").join("nsis").join("sidebar.bmp").is_file());
    assert!(root.join("src-tauri").join("nsis").join("header.bmp").is_file());

    // DPI selection buckets match small triangle-free PNGs
    assert_eq!(select_tray_icon_bytes(16), std::fs::read(root.join("src-tauri/icons/tray-16.png")).expect("t16").as_slice());
    assert_eq!(select_tray_icon_bytes(24), std::fs::read(root.join("src-tauri/icons/tray-24.png")).expect("t24").as_slice());
    assert_eq!(select_tray_icon_bytes(32), std::fs::read(root.join("src-tauri/icons/tray-32.png")).expect("t32").as_slice());
    assert_eq!(select_tray_icon_bytes(48), std::fs::read(root.join("src-tauri/icons/tray-48.png")).expect("t48").as_slice());
}

#[test]
fn rf16_startup_switch_status_reflects_external_registry_deletion() {
    let _guard = REG_LOCK.lock().expect("lock");
    let subkey = format!(r"Software\ReelFinchTest\rf16_startup_{}", uuid::Uuid::new_v4().simple());
    std::env::set_var("REELFINCH_REG_TEST_SUBKEY", &subkey);
    let _cleanup = RegGuard(subkey.clone());

    let fake_exe = PathBuf::from(r"C:\Temp\ReelFinch\reelfinch.exe");
    apply_startup_setting(true, &fake_exe).expect("enable startup");
    let st_on = get_windows_integration_status(true);
    assert!(st_on.startup_registry_present);

    // Simulate external deletion of the Run registry entry while saved setting is still true.
    hkcu_delete_tree(&format!(r"{subkey}\Run")).expect("delete Run externally");
    let st_after_delete = get_windows_integration_status(true);
    assert!(!st_after_delete.startup_registry_present);
}

#[test]
fn rf16_settings_clutter_removed_and_true_state_wired() {
    let app_tsx = std::fs::read_to_string(repo_root().join("src").join("App.tsx")).expect("App.tsx");
    for removed in [
        "startup-reg-badge",
        "runtime-mode-badge",
        "engine-update-status-badge",
        "aboutLicenseLabel",
        "proxyNotConfigured",
    ] {
        assert!(!app_tsx.contains(removed), "Clutter '{removed}' must be removed from App.tsx");
    }
    assert!(app_tsx.contains("checked={Boolean(winIntegration?.startup_registry_present)}"));
    assert!(!app_tsx.contains("Seamless"));

    let sign_ps1 = std::fs::read_to_string(repo_root().join("scripts").join("sign_authenticode.ps1"))
        .expect("sign_authenticode.ps1");
    assert!(sign_ps1.contains("rf_updater.exe"));
    assert!(!sign_ps1.contains("rf_portable_updater.exe"));
    assert!(!sign_ps1.contains("rf_verify_update.exe"));
}

#[test]
fn rf21_nsis_hooks_and_template_fix_retry_and_support_bilingual_high_contrast() {
    let root = repo_root();
    let hooks = std::fs::read_to_string(root.join("src-tauri").join("nsis").join("hooks.nsh")).expect("hooks.nsh");
    let tpl = std::fs::read_to_string(root.join("src-tauri").join("nsis").join("installer.nsi")).expect("installer.nsi");
    let chk = std::fs::read_to_string(root.join("scripts").join("check_release.ps1")).expect("check_release.ps1");

    // F17 fix: real retry loop, zero IDRETRY +2 skip bug
    assert!(hooks.contains("rf_disk_space_check:"));
    assert!(hooks.contains("IDRETRY rf_disk_space_check"));
    assert!(!hooks.contains("IDRETRY +2"));
    assert!(hooks.contains("LangString RF_DISK_SPACE_MSG ${LANG_ENGLISH}"));
    assert!(hooks.contains("LangString RF_DISK_SPACE_MSG ${LANG_ARABIC}"));
    assert!(hooks.contains("LangString RF_UNINST_KEEP_DATA ${LANG_ARABIC}"));
    assert!(hooks.contains("rf_native_host.exe"));

    // Template pins CLI version, applies DWM dark mode, checks High Contrast, keeps Arabic+English
    assert!(tpl.contains("PINNED_TAURI_CLI_VERSION=2.13.1"));
    assert!(tpl.contains("SPI_GETHIGHCONTRAST"));
    assert!(tpl.contains("DwmSetWindowAttribute"));
    assert!(tpl.contains("RF_STYLE_CHROME"));
    assert!(tpl.contains("un.RfConfirmAndStyle"));
    assert!(tpl.contains("GetUserDefaultUILanguage"));
    assert!(chk.contains("PINNED_TAURI_CLI_VERSION"));

    // Zero forbidden dashes in NSIS files
    assert!(!hooks.contains('\u{2013}') && !hooks.contains('\u{2014}'));
    assert!(!tpl.contains('\u{2013}') && !tpl.contains('\u{2014}'));
}
