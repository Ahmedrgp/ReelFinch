#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // 1. Pre-React WebView2 Evergreen gate (zero auto-install, zero network calls).
    if !reelfinch_lib::webview_check::ensure_webview2_or_show_dialog() {
        std::process::exit(reelfinch_lib::webview_check::EXIT_CODE_MISSING_WEBVIEW2);
    }

    // 2. Pre-React interrupted update recovery for BOTH Installed and Portable modes.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            if let Err(e) = reelfinch_lib::update_tx::recover_interrupted_tx(exe_dir) {
                eprintln!("[UPDATE_RECOVERY_WARN] {}", e.message);
            }
        }
    }

    // 3. Pre-React Portable Lite isolation & read-only guard.
    if let Some(pctx) = reelfinch_lib::portable::resolve_portable_context() {
        match reelfinch_lib::portable::check_portable_dir_writable(&pctx.exe_dir) {
            Ok(verified_ctx) => {
                reelfinch_lib::portable::apply_portable_webview2_env(&verified_ctx);
            }
            Err(_) => {
                let lang = reelfinch_lib::webview_check::detect_pre_react_language();
                reelfinch_lib::portable::show_readonly_portable_dialog(lang, &pctx.exe_dir);
                std::process::exit(79);
            }
        }
    }

    reelfinch_lib::run();
}
