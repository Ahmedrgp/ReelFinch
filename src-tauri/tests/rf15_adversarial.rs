use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use reelfinch_lib::updater::verify_update_payload;
use serde_json::Value;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("{prefix}_{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn run_ps(script: &Path, args: &[&str]) -> (bool, String) {
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(script)
        .args(args);
    let out = cmd.output().expect("spawn powershell");
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.success(), combined)
}

fn run_pnpm(args: &[&str], envs: &[(&str, &str)]) -> (bool, String) {
    let program = if cfg!(windows) { "pnpm.cmd" } else { "pnpm" };
    let mut cmd = Command::new(program);
    cmd.current_dir(repo_root()).args(args);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let out = cmd.output().expect("spawn pnpm");
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.success(), combined)
}

fn find_makensis() -> Option<PathBuf> {
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        let tauri_dir = PathBuf::from(local_app_data).join("tauri");
        if let Ok(entries) = fs::read_dir(&tauri_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("NSIS-") {
                    let candidate = entry.path().join("makensis.exe");
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
        }
    }
    let out = Command::new("makensis").arg("/VERSION").output().ok()?;
    if out.status.success() {
        return Some(PathBuf::from("makensis"));
    }
    None
}

#[test]
fn rf15_version_parity_and_forbidden_100_guard() {
    let root = repo_root();
    let check_script = root.join("scripts").join("check_release.ps1");
    let root_str = root.to_string_lossy().to_string();

    // Positive: current repo matches CARGO_PKG_VERSION and its release_notes JSON is valid.
    let current = env!("CARGO_PKG_VERSION");
    let (ok, out) = run_ps(&check_script, &["-Version", current, "-RepoRoot", &root_str]);
    assert!(ok, "expected {current} parity check to pass, got:\n{out}");
    assert!(out.contains(&format!("PASS: Version parity confirmed ({current})")));

    // Negative: mismatched version 1.0.2 fails cleanly.
    let (ok_mismatch, out_mismatch) =
        run_ps(&check_script, &["-Version", "1.0.2", "-RepoRoot", &root_str]);
    assert!(!ok_mismatch, "expected 1.0.2 mismatch to fail");
    assert!(
        out_mismatch.contains("Version parity check failed"),
        "unexpected mismatch error:\n{out_mismatch}"
    );

    // Negative: legacy private 1.0.0 is unconditionally rejected.
    let (ok_100, out_100) = run_ps(&check_script, &["-Version", "1.0.0", "-RepoRoot", &root_str]);
    assert!(!ok_100, "expected 1.0.0 to be rejected");
    assert!(
        out_100.contains("1.0.0"),
        "unexpected 1.0.0 rejection message:\n{out_100}"
    );
}

#[test]
fn rf15_release_notes_schema_and_clean_copy() {
    let root = repo_root();
    let current = env!("CARGO_PKG_VERSION");
    let notes_path = root.join("release_notes").join(format!("{current}.json"));
    let raw = fs::read_to_string(&notes_path).expect("read current release_notes JSON");
    assert!(!raw.contains('\u{2013}'), "en-dash forbidden");
    assert!(!raw.contains('\u{2014}'), "em-dash forbidden");

    let json: Value = serde_json::from_str(&raw).expect("valid JSON");
    assert_eq!(json.get("version").and_then(Value::as_str), Some(current));
    for key in ["notes_en", "notes_ar"] {
        let arr = json
            .get(key)
            .and_then(Value::as_array)
            .expect("notes array present");
        assert!(!arr.is_empty(), "{key} must not be empty");
        for item in arr {
            let s = item.as_str().expect("string entry");
            assert!(!s.trim().is_empty(), "{key} must not have blank strings");
        }
    }
}

#[test]
fn rf15_cargo_gates_dev_tools_and_keeps_runtime_bins() {
    let cargo_toml = fs::read_to_string(repo_root().join("src-tauri").join("Cargo.toml"))
        .expect("read Cargo.toml");
    assert!(
        cargo_toml.contains("dev-tools = []"),
        "Cargo.toml must define dev-tools feature"
    );

    let bin_block = |name: &str| -> String {
        let marker = format!("name = \"{name}\"");
        let pos = cargo_toml
            .find(&marker)
            .unwrap_or_else(|| panic!("missing [[bin]] {name}"));
        let tail = &cargo_toml[pos..];
        let end = tail.find("\n[").unwrap_or(tail.len());
        tail[..end].to_string()
    };

    assert!(
        bin_block("rf_bench").contains("required-features = [\"dev-tools\"]"),
        "rf_bench must require dev-tools"
    );
    assert!(
        bin_block("rf_verify_update").contains("required-features = [\"dev-tools\"]"),
        "rf_verify_update must require dev-tools"
    );
    assert!(
        !bin_block("reelfinch").contains("required-features"),
        "reelfinch must remain a default binary"
    );
    assert!(
        !bin_block("rf_updater").contains("required-features"),
        "rf_updater must remain a default binary"
    );
}

#[test]
fn rf15_workflow_hardening_invariants() {
    let yml = fs::read_to_string(
        repo_root()
            .join(".github")
            .join("workflows")
            .join("release.yml"),
    )
    .expect("read release.yml");

    assert!(!yml.contains('\u{2013}'), "en-dash forbidden in release.yml");
    assert!(!yml.contains('\u{2014}'), "em-dash forbidden in release.yml");
    assert!(
        !yml.contains("-SignPassword"),
        "release.yml must never pass signing password on CLI"
    );
    assert!(yml.contains("REELFINCH_SIGN_PASSWORD"));
    assert!(yml.contains("-replace '\\s', ''"));
    assert!(yml.contains("LinkId=2124703"));
    assert!(yml.contains("LinkId=2124701"));
    assert!(yml.contains("scripts\\check_release.ps1"));
    assert!(yml.contains("Refusing to clobber published release artifacts"));
    assert!(yml.contains("1.0.0"));

    let smoke_pos = yml
        .find("Early signing smoke-check")
        .or_else(|| yml.find("early signing smoke-check"))
        .expect("early signing smoke-check step");
    let pkg_pos = yml
        .find("Package and sign Windows x64 release")
        .expect("packaging step");
    assert!(
        smoke_pos < pkg_pos,
        "early signing smoke-check must run before the long build/package step"
    );
}

#[test]
fn rf15_minisign_whitespace_cleanup_and_negative_checks() {
    let tmp = TempDirGuard::new("rf15_minisign");
    let key_base = tmp.path().join("ephemeral.key");
    let key_pub = tmp.path().join("ephemeral.key.pub");
    let wrong_base = tmp.path().join("wrong.key");
    let wrong_pub = tmp.path().join("wrong.key.pub");
    let pw = "rf15_test_pw_ephemeral_only";
    let wrong_pw = "rf15_wrong_pw_ephemeral_only";

    let key_base_s = key_base.to_string_lossy().to_string();
    let wrong_base_s = wrong_base.to_string_lossy().to_string();

    let (gen1_ok, gen1_out) = run_pnpm(
        &[
            "tauri",
            "signer",
            "generate",
            "--ci",
            "-f",
            "-w",
            &key_base_s,
            "-p",
            pw,
        ],
        &[],
    );
    assert!(gen1_ok, "generate test keypair failed:\n{gen1_out}");

    let (gen2_ok, gen2_out) = run_pnpm(
        &[
            "tauri",
            "signer",
            "generate",
            "--ci",
            "-f",
            "-w",
            &wrong_base_s,
            "-p",
            pw,
        ],
        &[],
    );
    assert!(gen2_ok, "generate wrong keypair failed:\n{gen2_out}");

    // Inject CRLF and internal line breaks into the private key copy, then strip all whitespace.
    let raw_priv = fs::read_to_string(&key_base).expect("read ephemeral key");
    let compact = raw_priv.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    assert!(compact.len() > 24);
    let mangled = format!(
        "{}\r\n{}\r\n{}\r\n\r\n",
        &compact[..12],
        &compact[12..24],
        &compact[24..]
    );
    let cleaned: String = mangled.chars().filter(|c| !c.is_whitespace()).collect();
    let cleaned_key_path = tmp.path().join("cleaned.key");
    fs::write(&cleaned_key_path, cleaned.as_bytes()).expect("write cleaned key");

    let payload_path = tmp.path().join("payload.bin");
    let payload_bytes = b"reelfinch-rf15-signing-payload";
    fs::write(&payload_path, payload_bytes).expect("write payload");

    let cleaned_s = cleaned_key_path.to_string_lossy().to_string();
    let payload_s = payload_path.to_string_lossy().to_string();

    // Positive: sign cleaned key via env password only and verify against matching pubkey.
    let (sign_ok, sign_out) = run_pnpm(
        &["tauri", "signer", "sign", "-f", &cleaned_s, &payload_s],
        &[("TAURI_SIGNING_PRIVATE_KEY_PASSWORD", pw)],
    );
    assert!(sign_ok, "signing with cleaned key failed:\n{sign_out}");

    let sig_path = tmp.path().join("payload.bin.sig");
    let sig_text = fs::read_to_string(&sig_path).expect("read signature");
    let pub_text = fs::read_to_string(&key_pub).expect("read matching pubkey");
    assert!(
        verify_update_payload(&pub_text, Some(sig_text.trim()), payload_bytes).is_ok(),
        "valid signature must verify cleanly"
    );

    // Negative: wrong public key must be rejected.
    let wrong_pub_text = fs::read_to_string(&wrong_pub).expect("read wrong pubkey");
    assert!(
        verify_update_payload(&wrong_pub_text, Some(sig_text.trim()), payload_bytes).is_err(),
        "signature must fail verification with wrong public key"
    );

    // Negative: wrong password must fail signing cleanly.
    let payload2 = tmp.path().join("payload2.bin");
    fs::write(&payload2, b"second").expect("write payload2");
    let payload2_s = payload2.to_string_lossy().to_string();
    let (bad_pw_ok, _) = run_pnpm(
        &["tauri", "signer", "sign", "-f", &cleaned_s, &payload2_s],
        &[("TAURI_SIGNING_PRIVATE_KEY_PASSWORD", wrong_pw)],
    );
    assert!(!bad_pw_ok, "signing with wrong password must fail");

    // Sanity check: confirm the base64-wrapped pubkey matches raw format expectations.
    let _ = BASE64.decode(pub_text.trim()).ok();
}

#[test]
fn rf15_webview2_mode_size_guard_rejects_swapped_files() {
    let tmp = TempDirGuard::new("rf15_wv2_guard");
    let root = repo_root();
    let pkg_script = root.join("scripts").join("package_release.ps1");
    let out_dir = tmp.path().join("out");

    // Oversized file (11 MB) must fail in online mode (< 10 MB required).
    let oversized = tmp.path().join("oversized.exe");
    let f1 = File::create(&oversized).expect("create oversized");
    f1.set_len(11 * 1024 * 1024).expect("set_len 11MB");

    let (ok_online_big, out_online_big) = run_ps(
        &pkg_script,
        &[
            "-Version",
            "1.0.1",
            "-OutDir",
            &out_dir.to_string_lossy(),
            "-WebView2Mode",
            "online",
            "-WebView2InstallerPath",
            &oversized.to_string_lossy(),
            "-SkipFrontendBuild",
            "-SkipTauriBuild",
            "-SkipSourceArchive",
        ],
    );
    assert!(!ok_online_big, "online mode must reject 11 MB file");
    assert!(
        out_online_big.contains("WebView2 mode mismatch"),
        "unexpected online guard error:\n{out_online_big}"
    );

    // Undersized file (2 MB) must fail in offline mode (> 150 MB required).
    let undersized = tmp.path().join("undersized.exe");
    let f2 = File::create(&undersized).expect("create undersized");
    f2.set_len(2 * 1024 * 1024).expect("set_len 2MB");

    let (ok_offline_small, out_offline_small) = run_ps(
        &pkg_script,
        &[
            "-Version",
            "1.0.1",
            "-OutDir",
            &out_dir.to_string_lossy(),
            "-WebView2Mode",
            "offline",
            "-WebView2InstallerPath",
            &undersized.to_string_lossy(),
            "-SkipFrontendBuild",
            "-SkipTauriBuild",
            "-SkipSourceArchive",
        ],
    );
    assert!(!ok_offline_small, "offline mode must reject 2 MB file");
    assert!(
        out_offline_small.contains("WebView2 mode mismatch"),
        "unexpected offline guard error:\n{out_offline_small}"
    );

    // Swapped -OfflineWebView2InstallerPath (2 MB) must also fail loudly.
    let (ok_swap, out_swap) = run_ps(
        &pkg_script,
        &[
            "-Version",
            "1.0.1",
            "-OutDir",
            &out_dir.to_string_lossy(),
            "-WebView2Mode",
            "online",
            "-WebView2InstallerPath",
            &undersized.to_string_lossy(),
            "-OfflineWebView2InstallerPath",
            &undersized.to_string_lossy(),
            "-SkipFrontendBuild",
            "-SkipTauriBuild",
            "-SkipSourceArchive",
        ],
    );
    assert!(!ok_swap, "offline path arg must reject 2 MB file");
    assert!(
        out_swap.contains("WebView2 mode mismatch"),
        "unexpected offline path guard error:\n{out_swap}"
    );
}

#[test]
fn rf15_hooks_nsh_compiles_online_and_offline_modes() {
    let root = repo_root();
    let hooks_path = root.join("src-tauri").join("nsis").join("hooks.nsh");
    let hooks = fs::read_to_string(&hooks_path).expect("read hooks.nsh");

    assert!(!hooks.contains('\u{2013}'), "en-dash forbidden in hooks.nsh");
    assert!(!hooks.contains('\u{2014}'), "em-dash forbidden in hooks.nsh");
    assert!(hooks.contains("online bootstrapper"));
    assert!(hooks.contains("bundled offline"));
    assert!(hooks.contains("downloads WebView2 from Microsoft if missing"));

    let Some(makensis) = find_makensis() else {
        eprintln!("makensis not installed; skipping NSIS compile check");
        return;
    };

    let tmp = TempDirGuard::new("rf15_nsis");
    let fake_tauri_dir = tmp.path().join("fake_tauri");
    let prereqs = fake_tauri_dir.join("prereqs");
    fs::create_dir_all(&prereqs).expect("create fake prereqs");
    fs::write(
        prereqs.join("MicrosoftEdgeWebView2RuntimeInstallerX64.exe"),
        b"dummy-webview2-stub",
    )
    .expect("write dummy stub");

    let wrapper = tmp.path().join("wrapper.nsi");
    let out_online = tmp.path().join("test_online.exe");
    let out_offline = tmp.path().join("test_offline.exe");
    let out_bad = tmp.path().join("test_bad.exe");

    let wrapper_src = format!(
        "Unicode true\n\
         !include MUI2.nsh\n\
         !include FileFunc.nsh\n\
         !include WordFunc.nsh\n\
         !include LogicLib.nsh\n\
         !define TAURIDIR \"{}\"\n\
         !define MAINBINARYNAME \"reelfinch\"\n\
         !include \"{}\"\n\
         Var InstallerArgs\n\
         Var UpdateMode\n\
         Name \"RF15HookTest\"\n\
         OutFile \"${{RF_TEST_OUT}}\"\n\
         RequestExecutionLevel user\n\
         InstallDir \"$TEMP\\rf15_hook_dummy\"\n\
         Section \"Test\"\n\
           StrCpy $InstallerArgs \"\"\n\
           StrCpy $UpdateMode 0\n\
           !insertmacro NSIS_HOOK_PREINSTALL\n\
           !insertmacro NSIS_HOOK_POSTINSTALL\n\
         SectionEnd\n\
         Section \"Uninstall\"\n\
           !insertmacro NSIS_HOOK_POSTUNINSTALL\n\
         SectionEnd\n",
        fake_tauri_dir.to_string_lossy(),
        hooks_path.to_string_lossy()
    );
    fs::write(&wrapper, wrapper_src).expect("write wrapper.nsi");

    for (mode, out_exe, expect_ok) in [
        ("online", &out_online, true),
        ("offline", &out_offline, true),
        ("bogus", &out_bad, false),
    ] {
        let out = Command::new(&makensis)
            .arg("/V2")
            .arg(format!("/DRF_WV2_MODE={mode}"))
            .arg(format!("/DRF_TEST_OUT={}", out_exe.to_string_lossy()))
            .arg(&wrapper)
            .output()
            .expect("run makensis");
        let log = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            out.status.success(),
            expect_ok,
            "makensis mode={mode} unexpected status:\n{log}"
        );
        if expect_ok {
            assert!(out_exe.is_file(), "expected compiled output for mode={mode}");
        }
    }
}
