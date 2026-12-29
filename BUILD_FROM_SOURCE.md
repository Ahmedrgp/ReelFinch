# Building ReelFinch From Corresponding Source (Windows x64)

ReelFinch is licensed under **GPL-3.0-only**. This document provides reproducible instructions to build both the Windows x64 NSIS Installer and the Portable Lite ZIP from the Corresponding Source archive (`ReelFinch_1.1.0_source.zip`).

## 1. Prerequisites

- Windows 10 or Windows 11 (64-bit)
- Rust stable toolchain (`rustc` / `cargo`, MSVC target `x86_64-pc-windows-msvc`)
- Node.js 22+ and `pnpm` 10+
- Visual Studio Build Tools with C++ desktop workload and Windows SDK
- Microsoft Edge WebView2 Evergreen Runtime (only needed to run the built app, not bundled)
- PowerShell 5.1+

## 2. Unpack and Install Dependencies

```powershell
Expand-Archive -Path .\ReelFinch_1.1.0_source.zip -DestinationPath .\ReelFinch-build
Set-Location .\ReelFinch-build
pnpm install --frozen-lockfile
```

## 3. Fetch Pinned Media Tools

Download the pinned official media tools (`yt-dlp.exe`, `ffmpeg.exe`, `ffprobe.exe`, `qjs.exe`) with SHA-256 verification into `src-tauri\binaries\`:

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\fetch_tools.ps1
```

## 4. Build Frontend and Run Tests

```powershell
pnpm build
cargo test --manifest-path .\src-tauri\Cargo.toml
node --test .\browser_extension\bridge-client.test.mjs
```

## 5. Build Dual Release Packages (NSIS Installer + Portable Lite ZIP)

Provide an `-OutDir` path outside the source tree:

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\package_release.ps1 `
  -Version 1.1.0 `
  -OutDir ..\ReelFinch-out `
  -SkipSourceArchive
```

Outputs placed in `..\ReelFinch-out\`:
- `ReelFinch_1.1.0_x64-setup.exe` (NSIS per-user installer, `webviewInstallMode: skip`)
- `ReelFinch_1.1.0_x64-portable.zip` (Portable Lite with `portable.marker` and `rf_portable_updater.exe`)
- `SHA256SUMS.txt`
- `installer-latest.json` and `portable-latest.json`
- `RELEASE_NOTES.md`

## 6. Optional Signing

- **Minisign (app updates):** Pass `-SignKeyPath <external-key>` (never commit keys into Git).
- **Authenticode (Windows SmartScreen/publisher):** Run `scripts\sign_authenticode.ps1` with `REELFINCH_CERT_THUMBPRINT` or `REELFINCH_CERT_PFX_PATH` supplied via environment variables. Note that Minisign update verification does not substitute for Windows Authenticode.
