# Legacy Compatibility and Migration Contract

This document specifies the clean-room compatibility contract that ReelFinch honors when migrating data or integrating with existing workflows from legacy BYload installations. No source code, comments, identity assets, or license text from legacy BYload is copied into ReelFinch.

## 1. Data Directory Resolution

- Default Windows legacy location: `%LOCALAPPDATA%\YouTubeDownloader` (with legacy migration fallback `%LOCALAPPDATA%\YouTubeDownloaderPro` if the primary directory does not exist).
- Legacy environment variable overrides (read-only migration input): `BYLOAD_DATA_DIR`, `YTDN_DATA_DIR`.
- ReelFinch isolated data directory override: `REELFINCH_DATA_DIR` (used for automated tests and isolated runs).
- RF01 rule: ReelFinch does NOT read, write, or mutate the user's live `%LOCALAPPDATA%\YouTubeDownloader` directory during development or testing.

## 2. File Schemas

### 2.1 `settings.json`

- Schema version: `version: 1`.
- Top-level JSON object containing user preferences:
  - UI and locale: `language` (`ar` or `en`), `theme_mode` (`system`, `dark`, `light`), `light_pure_white`, `dark_true_black`, `reduced_motion`, `remember_window`, `window_width`, `window_height`, `window_x`, `window_y`, `window_maximized`.
  - Paths and folders: `default_dir`, `pinned_folders`, `recent_folders`, `filename_template`, `conflict_policy` (`rename`, `skip`, `overwrite`, `ask`).
  - Download defaults: `default_quality` (`best`, `2160`, `1440`, `1080`, `720`, `480`, `360`, `240`, `144`, `mp3`), `concurrent_downloads`, `rate_limit_kbps`, `auto_clean_temp`.
  - Network and auth: `cookie_source` (`none`, `chrome`, `edge`, `firefox`, `brave`, `file`), `cookies_file`, `proxy_url`, `socket_timeout`, `retries_count`, `concurrent_fragments`.
  - Desktop behavior: `minimize_to_tray`, `notify_on_complete`, `clipboard_monitor`.
  - Media enrichments: `default_subs_enabled`, `default_subs_lang`, `default_subs_mode`, `default_subs_auto`, `default_embed_metadata`, `default_embed_thumbnail`, `default_sponsorblock`, `default_sb_categories`.

### 2.2 `queue.json`

- Schema version: `version: 1`.
- Top-level fields: `version`, `next_task_id` (non-negative integer), `tasks` (array of task objects).
- Preserved task fields: `task_id`, `title`, `title_mode`, `playlist_title`, `playlist_count`, `url`, `quality_id`, `download_dir`, `download_type`, `status_key`, `percent`, `size`, `speed`, `eta`, `paused`, `error_detail`, `parent_task_id`, `display_index`, `expected_base`, `filepath`, `estimated_bytes`, `task_options`, `retry_meta`.
- Restart semantics: any in-flight status (`extracting`, `downloading`, `processing`, `retrying`, `queued`, `pending`) normalizes to `paused` with `paused: true` and cleared live `speed`/`eta`.
- Hierarchy semantics: orphaned `parent_task_id` references (pointing to non-existent `task_id`) normalize to `null`.

### 2.3 `history.json`

- Schema version: `version: 1`.
- Top-level fields: `version`, `entries` (newest first, capped at 500 entries).
- Entry fields: `entry_id`, `title`, `url`, `quality_id`, `download_type`, `download_dir`, `filepath`, `size`, `duration`, `channel`, `thumbnail`, `task_options`, `completed_at`.

### 2.4 `archive.txt`

- UTF-8 newline-delimited list of deduplicated download archive keys (`<extractor> <id>`).
- Blank lines and lines beginning with `#` are ignored during reads.

### 2.5 `error.log`

- Append-only UTF-8 diagnostics file with credential/token/cookie redaction applied before write.
- Rotated when exceeding 524,288 bytes (512 KB).

## 3. Legacy Backup Format

- Container: ZIP archive containing `manifest.json`, `settings.json`, `history.json`, and `archive.txt`.
- Accepted `manifest.json` `format` values: `byload_backup_v1` and `ytdn_backup_v1`.
- Required `manifest.json` metadata: `format`, `created_at` (UTC ISO-8601), `hashes` object mapping each of the three payload filenames to its lowercase SHA-256 hex digest.
- Security guards: reject path traversal (`..` or absolute paths), reject entries exceeding 32 MiB, verify ZIP CRC integrity, and verify constant-time SHA-256 equality before applying any write.
- Export privacy rule: clear `proxy_url` before serializing `settings.json` into portable backups so DPAPI-bound secrets never leave the machine.
- Import atomicity requirement (fixes legacy defect 4): stage and validate all payloads in a sibling staging set with rollback snapshot before swapping `settings.json`, `history.json`, and `archive.txt`, so mid-restore failures never leave partially mutated user state.

## 4. Secret Storage (DPAPI Proxy Blob)

- Encrypted value prefix: `dpapi:` followed by standard Base64 ciphertext produced by Windows DPAPI `CryptProtectData` with `CRYPTPROTECT_UI_FORBIDDEN` (`0x01`).
- Migration rule: during import/read, decrypt `dpapi:` blobs using `CryptUnprotectData` for the current Windows user; treat values without the `dpapi:` prefix as legacy plaintext and re-protect on save.
- Logging rule: never write decrypted proxy URLs or credentials to logs, IPC error strings, or UI diagnostics.

## 5. Batch Files, URI Protocol, and Local HTTP Bridge

- Batch import file extensions: `.byload`, `.ytdn`, `.txt` (max file size 512 KiB).
- Custom URI scheme: `byload://open?url=<encoded_url>&type=<mode>`. Per-user HKCU registration is out of scope for RF01 and deferred to RF05.
- Local HTTP bridge authentication headers: accept `X-BYLOAD-Token` and `X-YTDN-Token` (CORS `Access-Control-Allow-Headers: Content-Type, X-BYLOAD-Token, X-YTDN-Token`). Bridge server implementation is deferred to RF05.

## 6. `yt-dlp` Execution and Updater Migration Contract

| Legacy Mechanism | ReelFinch Replacement | Reason |
| --- | --- | --- |
| Python `progress_hooks`, `postprocessor_hooks`, `YdlLogger` | Standalone `yt-dlp.exe` with `PYTHONUTF8=1`, `PYTHONIOENCODING=utf-8`, `--encoding utf-8`, `--newline`, `--no-colors`, `--progress-template "download:RF_DL:%(progress)j"`, `--progress-template "postprocess:RF_PP:%(progress)j"`, `--print "after_move:RF_FINAL:%(filepath)j"` | Removes embedded Python runtime and prevents fragile English console-prose parsing |
| Python `download_ranges` / `download_range_func` | CLI `--download-sections "*start-end"` (RF04 feature scope) | Clean subprocess interface aligned with standalone `yt-dlp.exe` |
| PyPI `.whl` updater (`active_engine.json` + `sys.path` injection) | Standalone `yt-dlp.exe` updater verified against official `SHA2-256SUMS` with staged swap and rollback (RF05/RF06 scope) | Eliminates Python ABI/wheel loading risk and enforces signed/checksummed replacement |
| Python `js_runtimes["quickjs"]` option | CLI `--js-runtimes quickjs:<absolute_qjs_path>` | Preserves QuickJS-ng extraction runtime support in standalone execution |
| Soft `finalize_single_download` without verification | Attempt-bound verification gate checking exit code 0, non-cancelled state, path containment, non-temp filename, size > 0, fresh attempt mtime, and real `ffprobe.exe` stream probe | Eliminates false `finished` states on missing, empty, stale, or corrupt outputs |
