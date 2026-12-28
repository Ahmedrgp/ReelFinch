#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // 1. Pre-React WebView2 Evergreen gate (zero auto-install, zero network calls).
    if !reelfinch_lib::webview_check::ensure_webview2_or_show_dialog() {
        std::process::exit(reelfinch_lib::webview_check::EXIT_CODE_MISSING_WEBVIEW2);
    }

    // 2. Pre-React Portable Lite isolation & read-only guard.
    if let Some(pctx) = reelfinch_lib::portable::resolve_portable_context() {
        match reelfinch_lib::portable::check_portable_dir_writable(&pctx.exe_dir) {
            Ok(verified_ctx) => {
                // Recover any interrupted portable update transaction BEFORE launching UI.
                if let Err(e) =
                    reelfinch_lib::app_updater::recover_interrupted_portable_tx(&verified_ctx.exe_dir)
                {
                    eprintln!("[PORTABLE_RECOVERY_WARN] {}", e.message);
                }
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
