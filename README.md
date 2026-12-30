<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/hero-banner-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/hero-banner-light.svg" />
    <img src="docs/assets/hero-banner-dark.svg" alt="ReelFinch 1.1.1: YouTube and media downloader for Windows 10/11" width="100%" />
  </picture>
</p>

<p align="center">
  <strong>English</strong> &nbsp;|&nbsp; <a href="README.ar.md">العربية</a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Windows-10%2F11%20x64-FF812D?style=flat-square&amp;labelColor=151515" alt="Windows 10/11 x64" />
  <img src="https://img.shields.io/badge/version-1.1.1-FF812D?style=flat-square&amp;labelColor=151515" alt="Version 1.1.1" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--only-FF812D?style=flat-square&amp;labelColor=151515" alt="License GPL-3.0-only" /></a>
  <img src="https://img.shields.io/badge/telemetry-zero-FF812D?style=flat-square&amp;labelColor=151515" alt="Zero telemetry" />
  <a href="https://t.me/ApkBlitz"><img src="https://img.shields.io/badge/Telegram-Updates-FF812D?style=flat-square&amp;labelColor=151515" alt="Telegram" /></a>
</p>

<p align="center">
  <a href="#download">Download</a> ·
  <a href="#screenshots">Screenshots</a> ·
  <a href="#how-it-works">How It Works</a> ·
  <a href="#browser-extension">Browser Extension</a> ·
  <a href="#build-from-source">Build from Source</a>
</p>

ReelFinch is a free Windows app that downloads videos, audio, playlists, and channels from YouTube and other sites supported by [yt-dlp](https://github.com/yt-dlp/yt-dlp). It checks every finished file with `ffprobe` before moving it to your folder, so a broken download never shows up as done.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/home-idle-en-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/home-idle-en-light.png" />
    <img src="docs/assets/home-idle-en-dark.png" alt="ReelFinch home screen centered on the paste box in English" width="100%" />
  </picture>
</p>

## Screenshots

<table>
  <tr>
    <td width="50%" valign="top">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/assets/hero-download-en-dark.png" />
        <source media="(prefers-color-scheme: light)" srcset="docs/assets/hero-download-en-light.png" />
        <img src="docs/assets/hero-download-en-dark.png" alt="ReelFinch download screen with video preview, popular quality pills, and estimated file sizes" width="100%" />
      </picture><br />
      <strong>Video preview &amp; file sizes</strong><br />
      <sub>Popular qualities (1080p, 720p, 480p, MP3) appear first with estimated sizes; click <code>...</code> for the rest.</sub>
    </td>
    <td width="50%" valign="top">
      <img src="docs/assets/download-ar-dark.png" alt="ReelFinch download screen in Arabic, laid out right to left" width="100%" /><br />
      <strong>Arabic, right to left</strong><br />
      <sub>The whole window mirrors, not only the text.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/assets/hero-download-en-light.png" />
        <source media="(prefers-color-scheme: light)" srcset="docs/assets/hero-download-en-dark.png" />
        <img src="docs/assets/hero-download-en-light.png" alt="The same download screen in the ivory light theme" width="100%" />
      </picture><br />
      <strong>4 themes</strong><br />
      <sub>Graphite, true black, ivory, and white. The Windows 11 title bar follows.</sub>
    </td>
    <td width="50%" valign="top">
      <img src="docs/assets/queue-en-dark.png" alt="ReelFinch queue with one saved video and two downloads showing percent, speed, and time left" width="100%" /><br />
      <strong>Queue</strong><br />
      <sub>Percent, speed, and time left for each download. An item shows Saved only after <code>ffprobe</code> has read the file.</sub>
    </td>
  </tr>
</table>

<p align="center">
  <img src="docs/assets/update-dialog-dark.png" alt="ReelFinch update window with the download size, release notes, Update now, and Remind me later" width="100%" /><br />
  <sub>Updates of about 7 MB. You see the size and the notes first. Remind me later hides the prompt for 7 days.</sub>
</p>

<p align="center">
  <img src="docs/assets/settings-ar-oled.png" alt="ReelFinch settings in Arabic on true black: the four tabs, and the three browser extension steps" width="100%" /><br />
  <sub>Settings in 4 tabs, shown in Arabic on true black. Switches save right away. The browser extension steps are on the left.</sub>
</p>

<p align="center">
  <img src="docs/assets/installer-dark-bilingual.png" alt="ReelFinch setup window in English and in Arabic, side by side" width="100%" /><br />
  <sub>The Windows setup in English and Arabic. It follows your Windows language.</sub>
</p>

## Download

Get the files from the [latest release](../../releases/latest).

| Package | Size | Best for | WebView2 |
| --- | --- | --- | --- |
| **`ReelFinch_1.1.1_x64-setup.exe`** | ~86&nbsp;MB | Most people. Start here. | Downloaded from Microsoft only if your PC does not have it |
| `ReelFinch_1.1.1_x64-offline-setup.exe` | ~370&nbsp;MB | PCs with no internet | Included |
| `ReelFinch_1.1.1_x64-portable.zip` | ~107&nbsp;MB | USB drives and folders you move around | Uses the one on the PC, and tells you if it is missing |

- **Updates:** after the first install, the app downloads one `core.zip` of about 7 MB. Its Minisign signature and SHA-256 are checked before anything is replaced.
- **Portable:** settings, queue, and logs stay in `data\` next to the app, downloads go to `.\downloads`, and nothing is written to AppData.
- **SmartScreen:** the files do not have a Windows (Authenticode) publisher signature yet, so Windows may show an unknown publisher warning. Compare the file with `SHA256SUMS.txt` from the release page.

## What it does

| Area | Details |
| --- | --- |
| **Preview** | Paste or type a YouTube link and details load automatically in about 4 to 5 seconds on our test connection, with no Preview button needed. Popular qualities (`1080p`, `720p`, `480p`, `MP3`) show first with estimated file sizes; click `...` to reveal the rest. Save as MP4 or MP3. |
| **Queue** | Files download to a temporary folder, get checked, then move into place. The queue survives a crash or a restart. |
| **Cut and choose** | Trim by time, pick chapters, choose the audio track, and save subtitles inside the video or as `.srt`. SponsorBlock can mark or remove sponsor segments. |
| **Channels** | Follow a channel and get only new uploads. The old ones are recorded as already seen, not downloaded. |
| **Schedule** | Run once, daily, or weekly. If the PC was asleep, the job runs once after it wakes up. |
| **Windows** | Taskbar progress, tray menu, grouped notifications, a global paste shortcut, drag-and-drop `.txt` link lists, and `.txt` import under Settings, Network, Updates and Data. |
| **Privacy** | No account and no telemetry. Proxy settings are encrypted with Windows DPAPI and kept out of the logs. |

## How It Works

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/architecture-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/architecture-light.svg" />
    <img src="docs/assets/architecture-dark.svg" alt="Download path: browser extension, rf_native_host.exe, ReelFinch, yt-dlp with QuickJS, ffprobe check, then your folder. Update path: core.zip, verify, rf_updater.exe, first 60 seconds, keep or roll back." width="100%" />
  </picture>
</p>

- `yt-dlp`, `ffmpeg`, and `qjs` run inside a Windows Job Object, so cancelling a download also ends every process it started.
- `rf_native_host.exe` answers only the ReelFinch extension ID. The extension never sees a token, a port, or a full folder path.
- The updater keeps the old files until the new version reports that it started. If the new version crashes in its first 60 seconds, the old files come back.

## Browser Extension

<table>
  <tr>
    <td width="64%" valign="middle" align="center">
      <img src="docs/assets/extension-youtube-dark.png" alt="A YouTube video page with the ReelFinch button and panel: video title, MP4 or MP3 toggle, playlist scope, quality pills, and inline Browse folder button" width="100%" /><br />
      <sub>In-page YouTube panel with pills, video title, playlist scope, and a folder button.</sub>
    </td>
    <td width="36%" valign="middle" align="center">
      <img src="docs/assets/extension-popup-dark.png" alt="ReelFinch toolbar popup showing video thumbnail, format toggle, quality pills, folder picker, and active download progress bar" width="100%" /><br />
      <sub>Toolbar popup with video preview, live active downloads, and Open ReelFinch.</sub>
    </td>
  </tr>
</table>

The extension adds a ReelFinch button under YouTube videos and a toolbar popup that matches your app theme and language. Pick MP4 or MP3, choose a quality pill, select or browse for a folder, and click **Download**. Active downloads show live progress inside the popup, with a button to jump straight to the queue. It works in Chrome, Edge, and Brave.

It is not on the Chrome Web Store, and setup never installs it for you. To add it:

1. Open your browser's extensions page (`chrome://extensions`, `edge://extensions`, or `brave://extensions`).
2. Turn on **Developer mode**.
3. Click **Load unpacked** and pick the `browser_extension` folder from the ReelFinch folder.

The same steps are in **Settings, System and Browser**, with buttons that open the page and copy the folder path. There is no pairing code. The portable version asks before it connects to your browsers.

## Build from Source

You need Rust (MSVC), Node.js 22 or newer, pnpm 10, and the Visual Studio C++ build tools.

```powershell
pnpm install --frozen-lockfile
powershell -ExecutionPolicy Bypass -File .\scripts\fetch_tools.ps1
pnpm build
cargo test --manifest-path .\src-tauri\Cargo.toml
```

`fetch_tools.ps1` downloads `yt-dlp`, `ffmpeg`, `ffprobe`, and `qjs`, and checks their SHA-256. Packaging and signing steps are in [BUILD_FROM_SOURCE.md](BUILD_FROM_SOURCE.md). Licenses of the bundled tools are in [LICENSE_AND_PACKAGE_AUDIT.md](docs/LICENSE_AND_PACKAGE_AUDIT.md).

## License and Community

ReelFinch is licensed under [GPL-3.0-only](LICENSE). If you share a modified build, keep [NOTICE](NOTICE) and the copyright lines, say that you changed it, and publish the matching source. Third-party licenses are in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

Release news and questions: [Telegram](https://t.me/ApkBlitz). If the app is useful to you, a star on this repository helps other people find it.

Copyright (c) 2026 ReelFinch Project
