# ReelFinch

Clean-room desktop media downloader built with **Rust + Tauri 2 + React** (licensed `GPL-3.0-only`).

## RF01 Scope

Round RF01 establishes:
- Independent clean-room Git repository with neutral local identity and `GPL-3.0-only` licensing.
- Minimal least-privilege Tauri 2 desktop vertical slice (local authorized media download, structured `yt-dlp` JSON progress, Windows Job Object process-tree cleanup, attempt-bound disk and `ffprobe` media verification, persisted history, pause/resume/cancel, Arabic RTL and English LTR toggle).
- Compatibility and migration contract documentation (`docs/LEGACY_COMPAT_CONTRACT.md`).
- Release benchmark harness (`rf_bench`), local Minisign update verifier (`rf_verify_update`), Authenticode dry-run script (`scripts/sign_authenticode.ps1`), and automated privacy/hygiene audit (`scripts/privacy_audit.ps1`).

## Environment Overrides

- `REELFINCH_DATA_DIR`: Optional directory override for `settings.json`, `queue.json`, and `history.json` (used for isolated testing so user app data is never mutated).
- `REELFINCH_TOOLS_DIR`: Optional directory override for locating `yt-dlp.exe`, `ffmpeg.exe`, `ffprobe.exe`, and `qjs.exe`.

## Scripts

- `scripts/fetch_tools.ps1`: Downloads and SHA-256 verifies pinned official `yt-dlp.exe`, `ffmpeg.exe`, `ffprobe.exe`, and `qjs.exe` into `src-tauri/binaries/` (ignored by Git).
- `scripts/privacy_audit.ps1`: Audits tracked files, Git commit metadata/messages, and optional release binaries for forbidden patterns and personal data leaks.
- `scripts/sign_authenticode.ps1`: Optional Authenticode signing pipeline stub (supports `-DryRun` and environment-supplied certificate variables).

## License

GNU General Public License v3.0 only (`GPL-3.0-only`). See [LICENSE](LICENSE).
