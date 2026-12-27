# ReelFinch Pre-Release Review Notes

This file records external integration behaviors relevant to pre-release policy review (no action required during clean-room engineering rounds).

## YouTube Search and Channel Metadata Integration (RF04)

- **Mechanism:** ReelFinch invokes the pinned external CLI binary `yt-dlp.exe` (`2026.12.12`, Unlicense, installed outside the repository) inside a Windows Job Object (`CREATE_NO_WINDOW`).
- **Search queries:**
  - Videos scope: `yt-dlp.exe --ignore-config --encoding utf-8 --no-colors --no-warnings --flat-playlist --dump-single-json --playlist-end <N> -- ytsearch<N>:<query>`
  - Channels scope: `yt-dlp.exe --ignore-config --encoding utf-8 --no-colors --no-warnings --flat-playlist --dump-single-json --playlist-end <N> -- https://www.youtube.com/results?search_query=<query>&sp=EgIQAg==`
- **API Keys / Credentials:** None. ReelFinch ships zero Google/YouTube API keys, zero OAuth client secrets, and never reads browser cookies silently.
- **Rate Limits & Outage Isolation:** `SearchController` tracks a monotonic sequence token and terminates superseded `yt-dlp.exe` Job Objects immediately so stale responses cannot overwrite newer queries. HTTP 429 (`search_rate_limited`) and HTTP 503 / network failures (`search_unavailable`) surface solely inside the Search view while Download Queue, Downloads Library, and local playback/management continue uninterrupted.
- **Test Override:** Automated E2E tests may set `REELFINCH_SEARCH_TEST_URL`, which Rust restricts strictly to `127.0.0.1` or `localhost` to avoid external network dependency during CI/offline verification.
- **Pre-Release Checklist Item:** Confirm distribution and user-facing terms regarding third-party media retrieval and YouTube Terms of Service prior to any public release.

## Channel Monitoring Integration (RF05)

- **Mechanism:** User-configured channel subscriptions poll recent uploads using `yt-dlp.exe --ignore-config --encoding utf-8 --no-colors --no-warnings --flat-playlist --dump-single-json --playlist-end 25 --socket-timeout 15 -- <channel_url>` executed inside a Windows Job Object (`CREATE_NO_WINDOW`).
- **Baseline-on-Subscribe & Deduplication:** Subscribing captures existing uploads into `seen_ids` (`subscriptions.json`) with zero historical archive downloads. Subsequent polls only enqueue genuinely unseen uploads once, cross-checking `seen_ids`, active/queued canonical duplicate keys, and `archive.txt`.
- **Bounded Intervals & Zero Credentials:** Poll intervals are clamped to `5..=1440` minutes (default `60` minutes). Polling begins only after startup settle (never blocking cold launch), uses zero API keys, zero OAuth secrets, and zero silent browser cookie access.
- **Test Override:** Automated E2E verification may set `REELFINCH_MONITOR_TEST_URL`, which Rust restricts strictly to `127.0.0.1` or `localhost`.
