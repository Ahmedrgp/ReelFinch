# ReelFinch Legacy BYload Media Parity Matrix

This matrix maps each media feature from the legacy BYload specification (reference repo read-only) to ReelFinch's clean-room Rust + Tauri 2 + React implementation and verification coverage in Round RF04.

| Legacy BYload Feature | ReelFinch Implementation | CLI / Mechanism | Verification |
|---|---|---|---|
| Single video (MP4) | `enqueue_download` (`src-tauri/src/lib.rs`) | `yt-dlp.exe -f bv*[height<=H]+ba/b` + `ffprobe` gate | RF01/RF02/RF03/RF04 E2E |
| Audio extraction (MP3) | `enqueue_download` (`DownloadFormat::Mp3`) | `yt-dlp.exe -x --audio-format mp3 --audio-quality 0` | RF01/RF02/RF03 E2E |
| Shorts URLs (`/shorts/...`) | `validate_media_url` + `probe_media_url` + `enqueue_download` | Standard `yt-dlp.exe` extraction | `probe.rs` + `verify.rs` |
| Playlists (range, search, multi-select, subfolder, numbering) | `expand_playlist_entries` + Playlist Picker modal + `enqueue_batch_group` | `media_ops::parse_range_expression`, `safe_playlist_subfolder`, `format_numbered_stem` | Rust unit tests + RF04 E2E |
| Channels (`/@handle`, `/channel/...`) | `expand_playlist_entries` + Search `channels` scope | `yt-dlp.exe --flat-playlist --dump-single-json` | `search.rs` + `probe.rs` tests + RF04 E2E |
| Video-in-playlist scope choice (`?v=...&list=...`) | `probe::is_video_in_playlist_url` + Download Preview toggle | `--no-playlist` default or `--yes-playlist` batch | RF03/RF04 E2E |
| Audio track selection & fallback alert | `probe.rs` (`audio_tracks`) + `ytdlp.rs` (`audio_format_id`/`audio_lang`) | Exact `format_id` or `ba[language=...]` merge + amber notice | `probe.rs` + `ytdlp.rs` tests + RF04 HLS E2E |
| Subtitle track selection (Embed / SRT sidecar) | `probe.rs` (`subtitle_tracks`) + `ytdlp.rs` + `verify::commit_srt_sidecars` | `--write-subs`, `--write-auto-subs`, `--sub-langs`, `--convert-subs srt`, `--embed-subs` | `ytdlp.rs` test + RF04 HLS E2E |
| Visual Timeline Trim | Accessible dual-handle scrubber + `HH:MM:SS` inputs + `media_ops::validate_trim_range` | `--download-sections "*start-end" --force-keyframes-at-cuts` + `ffprobe` duration/AV sync gate | `media_ops.rs` tests + RF04 E2E |
| Non-contiguous chapters (independent files) | `probe.rs` (`chapters`) + `enqueue_chapters` + `format_numbered_stem` | Original 1-based index prefix (`02 - <title>.mp4`, `05 - <title>.mp4`) | RF04 mid-batch drop + restart + Retry Failed Only E2E |
| No-chapters fallback | Chapter Picker empty state CTA | Opens Visual Manual Trim directly | RF04 UI + E2E |
| SponsorBlock (`off` / `mark` / `remove`) | `media_ops::filter_sponsorblock_categories` + `ytdlp.rs` | `--sponsorblock-mark` / `--sponsorblock-remove` | `ytdlp.rs` unit test |
| Embed Metadata / Chapters / Thumbnail | `DownloadOptions` toggles in Advanced Options & Settings | `--embed-metadata`, `--embed-chapters`, `--embed-thumbnail` | `ytdlp.rs` unit test |
| Batch link files (`.byload`, `.ytdn`, `.txt`) | `pick_batch_file` + `import_batch_file` (`media_ops::parse_batch_links_file`) | Max 512 KiB, skips comments/blanks, validates `http(s)` | `media_ops.rs` test + RF04 E2E |
| Deduplication Archive (`archive.txt`) | `store.rs` + `ytdlp.rs` | `--download-archive`, reports `skipped_archive` | RF02 tests & E2E |
| Conflict policies (`rename` / `skip` / `overwrite` / `ask`) | `verify::resolve_conflict_plan` + Ask modal (`apply_to_remaining`) | Reservation lock + atomic commit | RF02/RF03 E2E |
| Smart Download & Duplicate Guard | `settings.json` preset + `media_ops::build_canonical_duplicate_key` + `check_duplicate_task` | Effective quality fallback badge + duplicate warning | `media_ops.rs` test + RF04 E2E |
