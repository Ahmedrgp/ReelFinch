# Third-Party Notices

This file documents the third-party components actually fetched or referenced by ReelFinch across all rounds through RF10.

## Application Framework and UI Libraries

- **Tauri 2** (`tauri` with `tray-icon` feature, `tauri-build`, `tauri-plugin-updater`, `@tauri-apps/api`, `@tauri-apps/cli`) - Apache-2.0 OR MIT. Copyright The Tauri Programme within The Commons Conservancy.
- **React / React DOM** (`react`, `react-dom`) - MIT. Copyright Meta Platforms, Inc. and affiliates.
- **Vite** (`vite`, `@vitejs/plugin-react`) - MIT.
- **TypeScript** (`typescript`) - Apache-2.0.

## Rust Crates (Direct Dependencies)

- **serde / serde_json** - Apache-2.0 OR MIT.
- **tokio** - MIT.
- **uuid** - Apache-2.0 OR MIT.
- **chrono** - Apache-2.0 OR MIT.
- **url** - Apache-2.0 OR MIT.
- **rfd** - MIT.
- **minisign-verify** - ISC / MIT.
- **base64** - Apache-2.0 OR MIT.
- **zip** (`9.10.1`, deflate only) - MIT.
- **sha2** (`0.11`) - Apache-2.0 OR MIT.
- **subtle** (`2.6`) - BSD-3-Clause.
- **windows-sys** - Apache-2.0 OR MIT.

## External Media and JavaScript Runtime Binaries (Not Committed to Git)

Downloaded locally by `scripts/fetch_tools.ps1` with pinned SHA-256 verification:

- **yt-dlp** (`2026.12.12`, `yt-dlp.exe`) - The Unlicense. Source: https://github.com/yt-dlp/yt-dlp
- **FFmpeg / ffprobe** (`9.1` essentials build by gyan.dev, `ffmpeg.exe`, `ffprobe.exe`) - GPL-3.0-or-later (essentials build includes GPL-licensed components). Source: https://github.com/GyanD/codexffmpeg
- **QuickJS-ng** (`v0.19.0`, `qjs.exe`) - MIT. Source: https://github.com/quickjs-ng/quickjs

## Bundled Typography (SIL Open Font License 1.1)

- **Cairo** (variable WOFF2, weights 400 to 700, Arabic and Latin subsets) - SIL OFL 1.1. Source: Google Fonts (`src/assets/fonts/Cairo-OFL.txt`).
- **Plus Jakarta Sans** (variable WOFF2, weights 400 to 700, Latin subset) - SIL OFL 1.1. Source: Google Fonts (`src/assets/fonts/PlusJakartaSans-OFL.txt`).

## Runtime Platform Dependency

- **Microsoft Edge WebView2 Evergreen Runtime** - Proprietary Microsoft system component.
  - **Windows Installer (`ReelFinch_*_x64-setup.exe`):** Bundles the verified official Microsoft Edge WebView2 Evergreen Standalone x64 Installer (`MicrosoftEdgeWebView2RuntimeInstallerX64.exe`, v1.3.329.19, SHA-256 `3676000d661ef2532b384d985c4e508862f3f7c0426a9e7c66895c28d9f0c8ac`, Microsoft Authenticode `Valid`) strictly as an offline prerequisite invoked only when a usable Evergreen runtime is missing.
  - **Portable Lite ZIP (`ReelFinch_*_x64-portable.zip`):** Does NOT bundle or auto-install WebView2; shows a bilingual guidance-only dialog with the official Microsoft link.
