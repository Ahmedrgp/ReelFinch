<p align="center">
  <img src="docs/assets/reelfinch-hero-banner.svg" alt="ReelFinch: Calm, fast desktop YouTube and media downloader for Windows" width="100%" />
</p>

<p align="center">
  <strong>Calm, fast, local-first desktop YouTube &amp; media downloader for Windows 10/11 x64.</strong><br />
  Built with Rust, Tauri 2, and React. Every completed download is staged, verified with <code>ffprobe</code>, and committed atomically.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-1F1F1F?style=flat-square&amp;labelColor=151515&amp;color=FF812D" alt="Platform Windows 10/11 x64" />
  <img src="https://img.shields.io/badge/Stack-Rust%20%2B%20Tauri%202%20%2B%20React-1F1F1F?style=flat-square&amp;labelColor=151515&amp;color=C8BCB0" alt="Stack Rust Tauri 2 React" />
  <img src="https://img.shields.io/badge/License-GPL--3.0--only-1F1F1F?style=flat-square&amp;labelColor=151515&amp;color=63D49B" alt="License GPL-3.0-only" />
  <img src="https://img.shields.io/badge/Privacy-Zero%20Telemetry-1F1F1F?style=flat-square&amp;labelColor=151515&amp;color=63D49B" alt="Privacy Zero Telemetry" />
  <img src="https://img.shields.io/badge/Languages-AR%20RTL%20%C2%B7%20EN%20LTR-1F1F1F?style=flat-square&amp;labelColor=151515&amp;color=FF9644" alt="Languages Arabic RTL and English LTR" />
  <a href="https://t.me/ApkBlitz"><img src="https://img.shields.io/badge/Telegram-ApkBlitz-1F1F1F?style=flat-square&amp;labelColor=151515&amp;color=FF812D" alt="Telegram ApkBlitz" /></a>
</p>

---

## Interface Preview

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/preview-en-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/preview-en-light.png" />
    <img src="docs/assets/preview-en-dark.png" alt="ReelFinch Download view showing live preview, format selection, and calm dark glass interface" width="92%" />
  </picture>
</p>

<table align="center">
  <tr>
    <td align="center" width="33.3%">
      <img src="docs/assets/preview-ar-dark.png" alt="ReelFinch native Arabic RTL interface" width="100%" /><br />
      <sub><strong>Native Arabic RTL</strong> (bundled Cairo)</sub>
    </td>
    <td align="center" width="33.3%">
      <img src="docs/assets/automation-ar-dark.png" alt="ReelFinch Channel Monitoring and Scheduler" width="100%" /><br />
      <sub><strong>Baseline Channel Monitoring &amp; Scheduler</strong></sub>
    </td>
    <td align="center" width="33.3%">
      <img src="docs/assets/queue-en-dark.png" alt="ReelFinch Verified Queue view" width="100%" /><br />
      <sub><strong>Verified Queue &amp; Real Progress</strong></sub>
    </td>
  </tr>
</table>

---

<div dir="rtl" align="right">

## نظرة سريعة بالعربية

**ReelFinch** أداة سطح مكتب مفتوحة المصدر وسريعة وهادئة لتنزيل الفيديوهات والصوتيات وقوائم التشغيل على نظام **Windows 10/11 x64**، مبنية باستخدام **Rust + Tauri 2 + React** بواجهة عربية كاملة من اليمين إلى اليسار (خط Cairo مدمج) وواجهة إنجليزية كاملة.

- **دقة وموثوقية:** كل ملف يُنزَّل في مجلد تجهيز مؤقت ويُفحص فعليًا عبر `ffprobe` قبل نقله إلى المكتبة. لا توجد حالات نجاح وهمية.
- **خصوصية كاملة:** صفر تتبع (Zero Telemetry)، حفظ آمن لبيانات البروكسي ورموز الاقتران عبر Windows DPAPI، وقائمة Jump List ثابتة بلا روابط أو عناوين خاصة.
- **ميزات احترافية:** معاينة فورية مرتبطة بالرابط، قص زمني مرئي، اختيار فصول غير متتالية، مسارات الصوت والترجمة، مراقبة القنوات دون تنزيل الأرشيف القديم، جدولة ذكية بعد الاستيقاظ، وإضافة متصفح Manifest V3 باقتران صريح من 6 أرقام.
- **قناة المجتمع الرسمية على تيليجرام:** [t.me/ApkBlitz](https://t.me/ApkBlitz)

</div>

---

## Core Capabilities

| Area | What ReelFinch Does |
| --- | --- |
| **Live Preview &amp; Formats** | URL-bound preview with monotonic request cancellation, bounded timeout, MP4/MP3 output, quality fallback warnings, live-stream detection, and bilingual retry. |
| **Visual Trim &amp; Chapters** | Interactive dual-handle timeline trim (`HH:MM:SS`) with duration validation, plus selective non-contiguous chapter downloads as cleanly numbered standalone files. |
| **Audio, Subtitles &amp; Smart Presets** | Audio track selection, embedded or `.srt` sidecar subtitles, optional SponsorBlock mark/remove, metadata/chapter/thumbnail embedding, and saved Smart Download defaults. |
| **Search &amp; Baseline Channel Monitoring** | Built-in YouTube video/channel search plus baseline-seeded subscriptions that track only new uploads without downloading historical backlogs; partial enqueue errors are retained honestly. |
| **Wake-Safe Scheduler &amp; Smart Tray** | One-time/daily/weekly schedules with single-fire sleep/wake catch-up and missed-schedule review after full exit; System Tray tooltip with live speed/ETA, per-job Pause/Resume, and Privacy Mode. |
| **Unified Intake &amp; Companion Extension** | Single validated Rust intake pipeline for direct URLs, batch files (`.byload`, `.ytdn`, `.txt`), `reelfinch://`/`byload://` protocol URIs, drag-and-drop, and Chromium MV3 extension with canonical media+options deduplication. |
| **Native Windows Integration** | `ITaskbarList3` progress with pinned-job support, high-contrast numeric overlay badge trial, Explorer restart rebind, grouped completion notifications with Privacy Mode, opt-in Win32 clipboard listener (OFF by default), opt-in global paste hotkey with conflict detection, and static Jump List tasks. |
| **Crash-Safe Storage &amp; Dual-Channel Updates** | Atomic queue writes with coalesced background saving, `queue.recovery.json` fallback banner with Retry Save, journaled portable self-updates with interrupted-swap recovery, and detached Minisign-verified HTTPS update channels (`installer` and `portable`). |

---

## Windows Installer vs Portable Lite ZIP

ReelFinch ships two separate Windows x64 packages sharing the same core engine and bundled media tools (`yt-dlp.exe`, `ffmpeg.exe`, `ffprobe.exe`, `qjs.exe`):

| Feature | Windows Setup EXE (`x64-setup.exe`) | Portable Lite ZIP (`x64-portable.zip`) |
| --- | --- | --- |
| **Storage location** | Standard user profile (`%LOCALAPPDATA%\ReelFinch`) | Strictly isolated next to `reelfinch.exe` (`data/`, `downloads/`) |
| **WebView2 Evergreen runtime** | Verified offline Microsoft Evergreen installer bundled and run **only if missing** | Omitted to keep ZIP compact; shows bilingual guidance dialog with official Microsoft link if missing |
| **Updates** | Signed `installer` HTTPS channel (`Minisign` + `SHA-256`) | Signed `portable` HTTPS channel with journaled crash-safe rollback |
| **Shortcuts &amp; uninstall** | Desktop/Start Menu options; preserves user downloads &amp; data by default on upgrade/uninstall | Extract anywhere (USB/folder); zero registry writes by default |
| **Browser extension** | Optional pairing guidance only (never silently installs) | Optional pairing guidance only (never silently installs) |

---

## Browser Companion Extension (`browser_extension/`)

ReelFinch includes a lightweight, local-only **Manifest V3** companion extension located inside `browser_extension/`. It never injects authentication tokens into web pages, never installs silently, and pairs explicitly via a short-lived **6-digit code** approved inside ReelFinch (`Settings -> Browser Companion`).

### Supported Chromium Browsers (Manual Load Unpacked)
- **Google Chrome** (`chrome://extensions`)
- **Brave** (`brave://extensions`)
- **Comet** (`chrome://extensions`)
- **Microsoft Edge** (`edge://extensions`)
- **Opera** (`opera://extensions`)
- **Vivaldi** (`vivaldi://extensions`)

To load locally:
1. Open your browser's Extensions page and enable **Developer mode**.
2. Click **Load unpacked** and select the `browser_extension` folder inside your ReelFinch installation or portable directory.
3. Click **Pair** in the extension popup, confirm the matching 6-digit code in ReelFinch Settings, and click **Approve Pairing**.

Features include one quiet button under YouTube videos (off the player controls, auto-hidden in fullscreen), an on-demand popover for Quality/Audio/Folder, quick Hide/Snooze/Disable controls, toolbar popup fallback, and instant client revocation (`HTTP 401`).

> **Note:** Firefox (WebExtensions MV2/MV3 packaging) is planned separately and is not yet bundled in `v1.0.0`.

---

## Security, Verification &amp; Signing Transparency

- **Cryptographic Release Verification:** Every release candidate generates `SHA256SUMS.txt`, detached `Minisign` `.sig` files, and signed dual-channel manifests (`installer-latest.json.sig`, `portable-latest.json.sig`). Update checks strictly enforce version (rejecting downgrades/replays), architecture (`x86_64`), channel separation, exact byte size, and SHA-256 match.
- **Production vs Test Isolation:** Test updater override variables are compiled out of default production release binaries (`test-updater-overrides` disabled).
- **Authenticode Code-Signing Status:** Binaries are currently **`NotSigned`** for Windows Authenticode pending certificate provisioning (free open-source code signing via SignPath.io or an owner-provisioned certificate is tracked for public release). Minisign update verification is independent of Authenticode.
- **Local-First Privacy:** Zero telemetry, zero analytics beacons, zero cloud accounts. Sensitive proxy settings and paired extension client records are encrypted at rest with Windows DPAPI and redacted from logs, notifications, and Jump Lists.
- **Build &amp; Audit Docs:**
  - [BUILD_FROM_SOURCE.md](BUILD_FROM_SOURCE.md) for reproducing builds from source or `ReelFinch_1.0.0_source.zip`
  - [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) and [docs/LICENSE_AND_PACKAGE_AUDIT.md](docs/LICENSE_AND_PACKAGE_AUDIT.md) for exact per-artifact license and dependency details
  - [NOTICE](NOTICE) for formal copyright and attribution terms

---

## Community &amp; Support

If ReelFinch helps your daily media workflow:
- Star this repository to help others discover calm, local-first open-source software.
- Join the official community channel on Telegram for announcements, tips, and feedback: **[t.me/ApkBlitz](https://t.me/ApkBlitz)**.

Inside the app, you will also find a quiet **About ReelFinch** card in **Settings** and a single dismissible support banner after your first 5 verified downloads (zero popups, zero tracking).

---

## Environment Overrides (Testing &amp; Isolation)

- `REELFINCH_DATA_DIR`: Redirects `settings.json`, `queue.json`, `history.json`, and `error.log` to an isolated folder.
- `REELFINCH_TOOLS_DIR`: Overrides discovery of `yt-dlp.exe`, `ffmpeg.exe`, `ffprobe.exe`, and `qjs.exe`.
- `REELFINCH_REPO_URL`: Optional compile-time variable to enable the in-app GitHub repository / Star button without hardcoding personal repository paths in source.

---

## Copyright &amp; GNU GPL v3.0 Enforcement Notice

```text
ReelFinch
Copyright (c) 2026 ReelFinch Project
License: GNU General Public License v3.0 only (GPL-3.0-only)
```

This program is free software licensed exclusively under the **GNU General Public License v3.0 (`GPL-3.0-only`)**. See [LICENSE](LICENSE) and [NOTICE](NOTICE).

In compliance with GNU GPL v3.0 Sections 4, 5, and 7:
- Redistributions and forks **must preserve** all original copyright notices, `LICENSE`, and `NOTICE` files intact.
- Anyone conveying modified binaries, installers, or portable bundles **must prominently mark** the work as modified and provide the complete **Corresponding Source code** under `GPL-3.0-only`.
- Removing attribution notices or distributing closed-source derivatives violates GNU GPL v3.0.
