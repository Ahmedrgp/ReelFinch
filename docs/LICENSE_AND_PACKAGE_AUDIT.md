# ReelFinch License and Dual-Package Audit (v1.0.0)

This audit is maintained independently for ReelFinch (`GPL-3.0-only`). It documents every bundled runtime component, package layout difference, and the FFmpeg static vs shared footprint trade-off.

## 1. Project License

- **ReelFinch:** `GPL-3.0-only` (see `LICENSE` and `BUILD_FROM_SOURCE.md`).
- **Corresponding Source:** Distributed as `ReelFinch_1.0.0_source.zip` (clean `git archive` with zero binaries, zero signing keys, and zero personal data).

## 2. Shipped Files Inventory

### A. NSIS Installer (`ReelFinch_1.0.0_x64-setup.exe`)
Installed per-user with a verified offline Microsoft Edge WebView2 Evergreen prerequisite path (invoked only if usable runtime >= 109.0.0.0 is missing):
- `reelfinch.exe` (ReelFinch desktop host + Rust core)
- `MicrosoftEdgeWebView2RuntimeInstallerX64.exe` (temporary offline prerequisite extracted to `$PLUGINSDIR` only when missing; v1.3.329.19, SHA-256 `3676000d661ef2532b384d985c4e508862f3f7c0426a9e7c66895c28d9f0c8ac`, Microsoft Authenticode `Valid`)
- `LICENSE` (GPL-3.0-only full text)
- `THIRD_PARTY_NOTICES.md`
- `binaries/yt-dlp.exe`
- `binaries/ffmpeg.exe`
- `binaries/ffprobe.exe`
- `binaries/qjs.exe`
- `browser_extension/` (`manifest.json`, `bridge-client.js`, `youtube-content.js`, `service-worker.js`, `popup.html`, `popup.css`, `popup.js`, `icons/icon{16,48,128}.png`, `fonts/*.woff2`)

Note: Automated test files (`bridge-client.test.mjs`) are excluded from both release packages.

### B. Portable Lite ZIP (`ReelFinch_1.0.0_x64-portable.zip`)
Contains the Portable runtime layout (strictly **omitting** `MicrosoftEdgeWebView2RuntimeInstallerX64.exe`) plus:
- `portable.marker` (triggers strict `<exe_dir>\data\` and `<exe_dir>\data\webview2\` isolation)
- `rf_portable_updater.exe` (atomic portable ZIP swap helper with automatic rollback preserving `data/` and `downloads/`)
- `README_PORTABLE.txt` (usage, read-only folder policy, WebView2 Evergreen requirement)

## 3. Bundled Media Binaries & Footprint Analysis

| Binary | Size (bytes) | License | Upstream Project |
|---|---:|---|---|
| `yt-dlp.exe` | 23,676,803 | Unlicense | yt-dlp/yt-dlp |
| `ffmpeg.exe` | 110,590,976 | GPL-3.0 (GyanD essentials static build) | FFmpeg / GyanD/codexffmpeg |
| `ffprobe.exe` | 110,374,912 | GPL-3.0 (GyanD essentials static build) | FFmpeg / GyanD/codexffmpeg |
| `qjs.exe` | 1,979,896 | MIT | bellard/quickjs / quickjs-ng |

### Static Essentials vs Shared FFmpeg Trade-off
GyanD/codexffmpeg `9.1` release assets were checked directly:
- `ffmpeg-9.1-essentials_build.zip` (static essentials): **119,467,219 bytes** (~113.9 MB compressed)
- `ffmpeg-9.1-full_build-shared.zip` (shared DLLs, full codec matrix): **104,990,867 bytes** (~100.1 MB compressed)
- `ffmpeg-9.1-full_build.zip` (static full): **264,268,459 bytes** (~252.0 MB compressed)
- Note: GyanD does **not** publish an `essentials_shared` build for `9.1`.

**Decision:** Keep the pinned static `essentials` build (`ffmpeg.exe` + `ffprobe.exe`). Switching to `full_build-shared` would save only ~13.8 MB compressed while pulling in dozens of extra external codec DLLs (expanding supply-chain, antivirus false-positive, and patent/license review surface).

## 4. Direct Rust, JS & Font Components

| Ecosystem | Package / Asset | License |
|---|---|---|
| Rust | `tauri`, `tauri-build`, `tauri-plugin-updater` | Apache-2.0 OR MIT |
| Rust | `serde`, `serde_json`, `tokio`, `uuid`, `url`, `sha2`, `base64`, `subtle` | Apache-2.0 OR MIT |
| Rust | `chrono`, `rfd`, `zip`, `windows-sys` | MIT / Apache-2.0 |
| Rust | `minisign-verify` | ISC |
| Rust | `subtle` (`2.6`) | BSD-3-Clause |
| JS | `react`, `react-dom`, `@tauri-apps/api`, `@tauri-apps/cli`, `vite`, `typescript` | MIT / Apache-2.0 |
| Font | Cairo (`cairo-arabic.woff2`, `cairo-latin.woff2`) | SIL OFL 1.1 |
| Font | Plus Jakarta Sans (`plus-jakarta-sans-latin.woff2`) | SIL OFL 1.1 |

## 5. Signing Status Note
- **Minisign:** Used strictly for cryptographic verification of ReelFinch app updates (`installer-latest.json` and `portable-latest.json`).
- **Windows Authenticode:** Not embedded in local release candidate builds (`NotSigned`). Certificate purchase and publisher identity remain an owner pre-release decision; Minisign does not replace Authenticode.

## 6. RF10 Verification & Module Coverage
- Includes RF08 crash-safe persistence, offline WebView2 NSIS prerequisite path, dual-channel HTTPS app updater, and RF09 unified intake (`intake.rs`), explicit pairing (`bridge.rs`), YouTube-only MV3 content script (`youtube-content.js`), opt-in clipboard listener (`clipboard.rs`), native taskbar progress (`taskbar.rs`), grouped privacy notifications (`notifications.rs`), global hotkey manager (`hotkeys.rs`), and static-only Jump List (`jumplist.rs`).
- Zero proprietary SDKs added in RF08 through RF10; all Windows APIs use `windows-sys` (`Apache-2.0 OR MIT`) and raw documented COM vtables.
