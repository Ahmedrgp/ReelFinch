import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import crypto from "node:crypto";
import { fileURLToPath, pathToFileURL } from "node:url";
import {
  NATIVE_HOST_NAME,
  classifyMediaUrl,
  classifyNativeError,
  compareSemver,
  enqueueViaNative,
  evaluateUrlEligibility,
  formatCompactBytes,
  getNativeStatus,
  isAllowedMessageSender,
  isAllowedYouTubeVideoUrl,
  isKnownNonMediaPage,
  isPlausibleManualMediaUrl,
  listFolders,
  makeDedupFingerprint,
  normalizeQualityChoice,
  openAppViaNative,
  parseYouTubeTabInfo,
  partitionQualityChips,
  pickQualityChoice,
  probeMediaViaNative,
  sanitizeProbeResponse,
  sanitizePublicActiveTasks,
  sanitizePublicFolders,
  shouldAutoReloadUnpacked,
  validateTargetUrl,
} from "./bridge-client.js";
import { clearAllToolbarBadges } from "./service-worker.js";

const __dirname = path.dirname(fileURLToPath(import.meta.url));

test("validateTargetUrl allows http/https and blocks dangerous schemes, credentials, and multiline", () => {
  assert.equal(validateTargetUrl("https://www.youtube.com/watch?v=abc12345").ok, true);
  assert.equal(validateTargetUrl("javascript:alert(1)").ok, false);
  assert.equal(validateTargetUrl("file:///C:/Windows/win.ini").ok, false);
  assert.equal(validateTargetUrl("https://noreply@youtube.com/watch?v=abc12345").ok, false);
  assert.equal(validateTargetUrl("https://user:pass@127.0.0.1/watch?v=abc12345").ok, false);
  assert.equal(validateTargetUrl("https://youtube.com/watch?v=abc12345\nhttps://example.com").ok, false);
  assert.equal(validateTargetUrl("").ok, false);
});

test("SPEC-RF29-3 table-driven URL media classifier covers all 10 providers, lookalikes, and negatives", () => {
  const clearPositives = [
    ["https://www.youtube.com/watch?v=dQw4w9WgXcQ", "youtube"],
    ["https://m.youtube.com/watch?v=dQw4w9WgXcQ&list=PL1234567890", "youtube"],
    ["https://music.youtube.com/watch?v=dQw4w9WgXcQ", "youtube"],
    ["https://youtu.be/dQw4w9WgXcQ", "youtube"],
    ["https://www.youtube.com/shorts/AbCdEf12345", "youtube"],
    ["https://www.youtube.com/live/AbCdEf12345", "youtube"],
    ["https://www.youtube.com/playlist?list=PL1234567890abcd", "youtube"],
    ["https://vimeo.com/123456789", "vimeo"],
    ["https://vimeo.com/123456789/abcdef1234", "vimeo"],
    ["https://player.vimeo.com/video/123456789", "vimeo"],
    ["https://vimeo.com/channels/staffpicks/123456789", "vimeo"],
    ["https://www.tiktok.com/@creator_name/video/7123456789012345678", "tiktok"],
    ["https://www.instagram.com/reel/CxYzAbCd123/", "instagram"],
    ["https://www.instagram.com/tv/CxYzAbCd123/", "instagram"],
    ["https://www.facebook.com/watch/?v=123456789012345", "facebook"],
    ["https://www.facebook.com/page/videos/123456789012345/", "facebook"],
    ["https://www.facebook.com/reel/123456789012345", "facebook"],
    ["https://www.twitch.tv/videos/1234567890", "twitch"],
    ["https://www.twitch.tv/somechannel/clip/AmazingClipSlug123", "twitch"],
    ["https://clips.twitch.tv/AmazingClipSlug123", "twitch"],
    ["https://v.redd.it/abcdef12345", "reddit"],
    ["https://www.dailymotion.com/video/x8abcde", "dailymotion"],
    ["https://www.dailymotion.com/embed/video/x8abcde", "dailymotion"],
    ["https://dai.ly/x8abcde", "dailymotion"],
  ];

  for (const [u, provider] of clearPositives) {
    const res = classifyMediaUrl(u);
    assert.equal(res.kind, "clear", `Expected clear for ${u}`);
    assert.equal(res.provider, provider, `Expected provider ${provider} for ${u}`);
    assert.ok(res.canonicalUrl.startsWith("http"));
    // Normalized desktop target must also classify as clear
    const normRes = classifyMediaUrl(res.canonicalUrl);
    assert.equal(normRes.kind, "clear", `Expected normalized target clear for ${res.canonicalUrl}`);
  }

  // Distinguish YouTube video+list from playlist-only
  const ytBoth = classifyMediaUrl("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PL1234567890");
  assert.equal(ytBoth.hasPlaylist, true);
  assert.equal(ytBoth.isPlaylistOnly, false);
  const ytListOnly = classifyMediaUrl("https://www.youtube.com/playlist?list=PL1234567890");
  assert.equal(ytListOnly.hasPlaylist, true);
  assert.equal(ytListOnly.isPlaylistOnly, true);

  const ambiguousRoutes = [
    ["https://vm.tiktok.com/ZM8abc123/", "tiktok"],
    ["https://vt.tiktok.com/ZS8abc123/", "tiktok"],
    ["https://x.com/someuser/status/1234567890123456789", "x"],
    ["https://twitter.com/i/web/status/1234567890123456789", "x"],
    ["https://x.com/someuser/status/1234567890123456789/video/1", "x"],
    ["https://www.instagram.com/p/CxYzAbCd123/", "instagram"],
    ["https://fb.watch/abcDef1234/", "facebook"],
    ["https://www.twitch.tv/livechannelname", "twitch"],
    ["https://www.reddit.com/r/videos/comments/1abcde/some_post/", "reddit"],
    ["https://old.reddit.com/comments/1abcde/some_post/", "reddit"],
    ["https://soundcloud.com/artist-one/track-name", "soundcloud"],
    ["https://soundcloud.com/artist-one/sets/my-playlist", "soundcloud"],
  ];

  for (const [u, provider] of ambiguousRoutes) {
    const res = classifyMediaUrl(u);
    assert.equal(res.kind, "ambiguous", `Expected ambiguous for ${u}`);
    assert.equal(res.provider, provider);
  }

  const negatives = [
    "https://github.com/Ahmedrgp/ReelFinch#download",
    "https://github.com/Ahmedrgp/ReelFinch#https://www.youtube.com/watch?v=dQw4w9WgXcQ",
    "https://www.google.com/search?q=https://www.youtube.com/watch?v=dQw4w9WgXcQ",
    "https://docs.rs/tauri/latest/tauri/",
    "https://www.youtube.com/",
    "https://www.youtube.com/results?search_query=music",
    "https://www.youtube.com/@channelname",
    "https://www.youtube.com/watch?v=",
    "https://youtube.com.evil.example/watch?v=dQw4w9WgXcQ",
    "https://notyoutube.com/watch?v=dQw4w9WgXcQ",
    "https://noreply@evil.example/watch?v=dQw4w9WgXcQ",
    "https://vimeo.com/categories",
    "https://vimeo.com/manage/videos",
    "https://www.tiktok.com/@creator_name",
    "https://x.com/home",
    "https://x.com/settings/profile",
    "https://www.instagram.com/explore/",
    "https://www.facebook.com/groups/123456/",
    "https://www.facebook.com/watch/",
    "https://www.twitch.tv/directory",
    "https://www.twitch.tv/settings/profile",
    "https://www.reddit.com/r/videos/",
    "https://www.dailymotion.com/us",
    "https://soundcloud.com/discover",
    "https://soundcloud.com/artist-one/likes",
    "chrome://extensions",
    "edge://extensions",
    "brave://extensions",
    "about:blank",
    "http://localhost/watch?v=dQw4w9WgXcQ",
    "http://192.168.1.5/video.mp4",
  ];

  for (const u of negatives) {
    const res = classifyMediaUrl(u);
    assert.equal(res.kind, "none", `Expected none for ${u}, got ${res.kind}`);
  }

  // Plausible manual media URL allows direct public media, blocks local/private and known non-media pages
  assert.equal(isPlausibleManualMediaUrl("https://cdn.example.org/clip.mp4").isDirectMedia, true);
  assert.equal(isPlausibleManualMediaUrl("http://127.0.0.1/clip.mp4").ok, false);
  assert.equal(isKnownNonMediaPage("https://github.com/example/docs"), true);
  assert.equal(isKnownNonMediaPage("https://www.google.com/search?q=test"), true);
  assert.equal(isKnownNonMediaPage("https://www.youtube.com/watch?v=dQw4w9WgXcQ"), false);
  assert.equal(evaluateUrlEligibility("https://github.com/example/docs").canDownload, false);
  assert.equal(evaluateUrlEligibility("https://github.com/example/docs").canPreview, false);
  assert.equal(evaluateUrlEligibility("https://example.org/some-video-page").canDownload, false);
  assert.equal(evaluateUrlEligibility("https://example.org/some-video-page").canPreview, true);
  assert.equal(evaluateUrlEligibility("https://cdn.example.org/clip.mp4").canDownload, true);
  assert.equal(evaluateUrlEligibility("https://www.youtube.com/watch?v=abcdefghijk&list=PL1234567890").url, "https://www.youtube.com/watch?v=abcdefghijk&list=PL1234567890");
});

test("sender and YouTube URL guards block untrusted callers, subframes, and non-video links", () => {
  const id = "fccnaikfnkdlmmnancfboocbhfajeihm";
  assert.equal(
    isAllowedMessageSender(
      { id, frameId: 0, tab: { url: "https://www.youtube.com/watch?v=abc12345" } },
      id,
      { requireYouTubePage: true, requireTopFrame: true }
    ),
    true
  );
  assert.equal(
    isAllowedMessageSender(
      { id, frameId: 2, tab: { url: "https://www.youtube.com/watch?v=abc12345" } },
      id,
      { requireYouTubePage: true, requireTopFrame: true }
    ),
    false
  );
  assert.equal(
    isAllowedMessageSender(
      { id, url: `chrome-extension://${id}/popup.html` },
      id,
      { requirePopup: true, popupUrlPrefix: `chrome-extension://${id}/popup.html` }
    ),
    true
  );
  assert.equal(
    isAllowedMessageSender({ id: "otherextension", tab: { url: "https://www.youtube.com/watch?v=abc12345" } }, id, { requireYouTubePage: true }),
    false
  );
  assert.equal(isAllowedYouTubeVideoUrl("https://www.youtube.com/watch?v=dQw4w9WgXcQ"), true);
  assert.equal(isAllowedYouTubeVideoUrl("https://m.youtube.com/shorts/AbCdEf12345"), true);
  assert.equal(isAllowedYouTubeVideoUrl("https://youtu.be/AbCdEf12345"), true);
  assert.equal(isAllowedYouTubeVideoUrl("https://www.youtube.com/results?search_query=cat"), false);
  assert.equal(isAllowedYouTubeVideoUrl("https://evil.example/watch?v=dQw4w9WgXcQ"), false);
});

test("SPEC-RF29-4 numeric qualities preserved end-to-end, chip partitioning, bytes, and probe validation", async () => {
  // Exact numeric IDs retained: 2160 stays 2160, 360 stays 360
  assert.equal(normalizeQualityChoice("2160"), "2160");
  assert.equal(normalizeQualityChoice("1440p"), "1440");
  assert.equal(normalizeQualityChoice("1080p"), "1080");
  assert.equal(normalizeQualityChoice("360"), "360");
  assert.equal(normalizeQualityChoice("240"), "240");
  assert.equal(normalizeQualityChoice("best"), "best");
  assert.equal(normalizeQualityChoice("mp3"), null);
  assert.equal(normalizeQualityChoice("4k"), null);
  assert.equal(normalizeQualityChoice("99999"), null);
  assert.equal(normalizeQualityChoice("1080;evil"), null);

  // Scope is kept in dedup fingerprint
  const kSingle = makeDedupFingerprint({ url: "https://www.youtube.com/watch?v=abc&list=PL1", scope: "single", quality: "2160" });
  const kList = makeDedupFingerprint({ url: "https://www.youtube.com/watch?v=abc&list=PL1", scope: "playlist", quality: "2160" });
  assert.notEqual(kSingle, kList);

  // Compact byte formatting matches desktop conventions
  assert.equal(formatCompactBytes(44040192), "42.0 MB");
  assert.equal(formatCompactBytes(1610612736), "1.50 GB");
  assert.equal(formatCompactBytes(512000), "500 KB");
  assert.equal(formatCompactBytes(null), "");
  assert.equal(formatCompactBytes(0), "");

  // Partitioning: common 1080/720/480 first, selected always visible, >4 puts rest descending in overflow
  const sixQuals = [
    { id: "2160", height: 2160, filesize_approx: 200000000 },
    { id: "1440", height: 1440, filesize_approx: 100000000 },
    { id: "1080", height: 1080, filesize_approx: 44040192 },
    { id: "720", height: 720, filesize_approx: 25165824 },
    { id: "480", height: 480, filesize_approx: 14000000 },
    { id: "360", height: 360, filesize_approx: 9000000 },
  ];
  const part360 = partitionQualityChips(sixQuals, "360");
  assert.deepEqual(part360.primary.map((q) => q.id), ["1080", "720", "480", "360"]);
  assert.deepEqual(part360.overflow.map((q) => q.id), ["2160", "1440"]);

  const fourOrFewer = sixQuals.slice(2);
  const part4 = partitionQualityChips(fourOrFewer, "720");
  assert.equal(part4.primary.length, 4);
  assert.equal(part4.overflow.length, 0);

  // pickQualityChoice fallback
  assert.equal(pickQualityChoice(sixQuals, "2160"), "2160");
  assert.equal(pickQualityChoice(sixQuals, "360"), "360");
  assert.equal(pickQualityChoice(sixQuals, "best"), "best");
  assert.equal(pickQualityChoice(sixQuals.slice(3), "1080"), "720");

  // sanitizeProbeResponse & probeMediaViaNative
  const probeOk = await probeMediaViaNative({
    url: "https://www.youtube.com/watch?v=abcdefghijk",
    scope: "single",
    requestId: "p17",
    sendNative: async (p) => {
      assert.equal(p.action, "probe");
      assert.equal(p.request_id, "p17");
      return {
        ok: true,
        request_id: "p17",
        is_live: false,
        is_playlist: false,
        is_audio_only: false,
        title: "SHOULD_BE_IGNORED",
        available_qualities: [
          { id: "2160", height: 2160, filesize_approx: 120000000 },
          { id: "1080", height: 1080, filesize_approx: 44040192 },
          { id: "360", height: 360, filesize_approx: 8500000 },
          { id: "mp3", height: null, filesize_approx: 5033165 },
          { id: "bad", height: 99999, filesize_approx: -5 },
        ],
      };
    },
  });
  assert.equal(probeOk.ok, true);
  assert.equal("title" in probeOk, false);
  assert.deepEqual(probeOk.availableQualities.map((q) => q.id), ["2160", "1080", "360", "mp3"]);

  // Live stream strips sizes; empty non-media returns no_media
  const liveSan = sanitizeProbeResponse({
    ok: true,
    request_id: "p18",
    is_live: true,
    is_playlist: false,
    is_audio_only: false,
    available_qualities: [{ id: "1080", height: 1080, filesize_approx: 99999 }],
  });
  assert.equal(liveSan.ok, true);
  assert.equal(liveSan.availableQualities[0].filesize_approx, null);

  const emptySan = sanitizeProbeResponse({
    ok: true,
    request_id: "p19",
    is_live: false,
    is_playlist: false,
    is_audio_only: false,
    available_qualities: [{ id: "mp3", height: null, filesize_approx: 1000 }],
  });
  assert.equal(emptySan.ok, false);
  assert.equal(emptySan.errorCode, "no_media");

  // enqueueViaNative preserves numeric 2160 and 360 verbatim
  for (const q of ["2160", "360", "best"]) {
    let seenQ = "";
    const enq = await enqueueViaNative({
      url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
      quality: q,
      sendNative: async (p) => {
        seenQ = p.quality;
        return { ok: true, status: "enqueued", task_id: 12 };
      },
    });
    assert.equal(enq.outcome, "confirmed");
    assert.equal(seenQ, q);
  }
});

test("SPEC-RF29-5 behavioral badge clearing wipes seeded global and per-tab PAIR overrides safely", async () => {
  const prevChrome = globalThis.chrome;
  let globalBadge = "PAIR";
  const tabBadges = new Map([
    [101, "PAIR"],
    [102, "OK"],
    [103, "PAIR"], // simulates a tab that closed mid-clear
  ]);
  globalThis.chrome = {
    action: {
      setBadgeText: async ({ text, tabId }) => {
        if (tabId === 103) throw new Error("No tab with id: 103");
        if (tabId === undefined) globalBadge = text;
        else tabBadges.set(tabId, text);
      },
      getBadgeText: async ({ tabId } = {}) => (tabId === undefined ? globalBadge : tabBadges.get(tabId) || ""),
    },
    tabs: {
      query: async () => [{ id: 101 }, { id: 102 }, { id: 103 }],
    },
  };
  try {
    await clearAllToolbarBadges(101);
    assert.equal(await globalThis.chrome.action.getBadgeText({}), "");
    assert.equal(await globalThis.chrome.action.getBadgeText({ tabId: 101 }), "");
    assert.equal(await globalThis.chrome.action.getBadgeText({ tabId: 102 }), "");
  } finally {
    globalThis.chrome = prevChrome;
  }
});

test("getNativeStatus, listFolders, openAppViaNative, and auto-reload contracts remain intact", async () => {
  assert.equal(NATIVE_HOST_NAME, "app.reelfinch.companion");
  const st = await getNativeStatus({
    sendNative: async () => ({
      ok: true,
      app_running: true,
      extension_allowed: true,
      app_version: "1.1.3",
      app_lang: "ar",
      theme: "light",
      default_quality: "720",
      active_count: 4,
      active_tasks: [
        { id: 1, title: "Clip 1", status: "downloading", percent: 64.5, speed_bps: 3100000, eta_secs: 18, filepath: "C:\\secret.mp4" },
        { id: 2, title: "Clip 2", status: "merging", percent: 99, speed_bps: null, eta_secs: null, dest_dir: "D:\\Videos" },
        { id: 3, title: "Clip 3", status: "queued", percent: 0 },
        { id: 4, title: "Clip 4", status: "queued", percent: 0 },
      ],
      folders: [{ folder_id: "default", label: "Downloads", kind: "default", path: "STRIP_ME" }],
    }),
  });
  assert.equal(st.theme, "light");
  assert.equal(st.activeTasks.length, 3);
  assert.equal("filepath" in st.activeTasks[0], false);
  assert.equal("path" in st.folders[0], false);
  assert.equal(sanitizePublicActiveTasks([{ id: 1, title: "X", percent: 150 }])[0].percent, 100);
  assert.equal(sanitizePublicFolders([{ folder_id: "fld_1", label: "Work", path: "X" }])[0].path, undefined);

  const fl = await listFolders({
    sendNative: async () => ({ ok: true, app_running: true, folders: [{ folder_id: "default", label: "Downloads" }] }),
  });
  assert.equal(fl.ok, true);

  let sentPayload = null;
  const openRes = await openAppViaNative({
    tab: "queue",
    browser: "Chrome",
    sendNative: async (p) => {
      sentPayload = p;
      return { ok: true, app_running: true, focused: true, launched: false, tab: "queue" };
    },
  });
  assert.equal(openRes.ok, true);
  assert.equal(sentPayload.tab, "queue");

  assert.equal(compareSemver("1.1.3", "1.1.2"), 1);
  assert.equal(
    shouldAutoReloadUnpacked({ updateUrl: undefined, runningVersion: "1.1.2", diskVersion: "1.1.3", alreadyReloadedVersion: "" }),
    true
  );
  assert.equal(
    shouldAutoReloadUnpacked({ updateUrl: "https://store", runningVersion: "1.1.2", diskVersion: "1.1.3", alreadyReloadedVersion: "" }),
    false
  );
  for (const [alreadyReloadedVersion, expected] of [["", true], ["1.1.3", true], ["1.1.4", false]]) {
    assert.equal(
      shouldAutoReloadUnpacked({ updateUrl: undefined, runningVersion: "1.1.3", diskVersion: "1.1.4", alreadyReloadedVersion }),
      expected
    );
  }
  assert.equal(
    shouldAutoReloadUnpacked({ updateUrl: undefined, runningVersion: "1.1.4", diskVersion: "1.1.3", alreadyReloadedVersion: "" }),
    false
  );
  assert.equal(classifyNativeError("Specified native messaging host not found.").code, "host_missing");
  assert.equal(parseYouTubeTabInfo("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PL1234567890abcd").listId, "PL1234567890abcd");
});

test("manifest and runtime files enforce RF29 security, zero badge clutter, hidden initial controls, and clean copy", () => {
  const manifest = JSON.parse(fs.readFileSync(path.join(__dirname, "manifest.json"), "utf8"));
  const pkg = JSON.parse(fs.readFileSync(path.join(__dirname, "..", "package.json"), "utf8"));
  assert.ok(manifest.permissions.includes("nativeMessaging"));
  assert.ok(!manifest.permissions.includes("alarms"), "Unused alarms permission must be dropped");
  assert.equal(manifest.version, pkg.version);
  assert.equal(manifest.host_permissions, undefined);
  assert.ok(typeof manifest.key === "string" && manifest.key.length > 200);

  const der = Buffer.from(manifest.key, "base64");
  const digest = crypto.createHash("sha256").update(der).digest().subarray(0, 16);
  const derivedId = Array.from(digest)
    .map((b) => String.fromCharCode(97 + (b >> 4)) + String.fromCharCode(97 + (b & 0xf)))
    .join("");
  assert.equal(derivedId, "fccnaikfnkdlmmnancfboocbhfajeihm");

  const runtimeFiles = [
    "manifest.json",
    "bridge-client.js",
    "service-worker.js",
    "popup.html",
    "popup.js",
    "popup.css",
    "youtube-content.js",
  ];
  const bannedCopy = [
    /\bquiet\b/i,
    /\bcalm\b/i,
    /\bseamless\b/i,
    /\blocal-first\b/i,
    /\bworkflow\b/i,
    /\bsmart\b/i,
    /هادئ/,
    /ذكي/,
    /احتراف/,
    /سلس/,
  ];
  for (const name of runtimeFiles) {
    const raw = fs.readFileSync(path.join(__dirname, name), "utf8");
    assert.ok(!raw.includes("127.0.0.1"), `${name} must not contain 127.0.0.1`);
    assert.ok(!raw.includes("48921"), `${name} must not contain hardcoded port 48921`);
    assert.ok(!raw.includes("X-REELFINCH-Token"), `${name} must not contain bridge token header`);
    assert.ok(!raw.includes("bridgeToken"), `${name} must not reference bridgeToken`);
    assert.ok(!raw.includes("reelfinch://"), `${name} must not contain reelfinch:// fallback`);
    assert.ok(!raw.includes("\u2014") && !raw.includes("\u2013"), `${name} must not contain em/en dashes`);
    assert.ok(!raw.includes("PAIR"), `${name} must not contain legacy PAIR badge text`);
    for (const pat of bannedCopy) {
      assert.ok(!pat.test(raw), `${name} contains banned copy matching ${pat}`);
    }
  }

  // SPEC-RF29-3 & SPEC-RF29-5 popup invariants
  const popupHtml = fs.readFileSync(path.join(__dirname, "popup.html"), "utf8");
  assert.ok(!popupHtml.includes("ext-status-pill"), "Popup header must not include #ext-status-pill");
  assert.ok(popupHtml.includes('id="ext-btn-paste"'), "Popup must include always-visible Paste button");
  assert.ok(popupHtml.includes('id="ext-media-controls" class="media-controls hidden" hidden'), "Media controls must start hidden in HTML");
  assert.ok(popupHtml.includes('id="ext-btn-send" class="btn-cta" disabled'), "Download CTA must start disabled in HTML");
  assert.ok(popupHtml.includes('id="ext-btn-preview" class="btn-secondary" data-i18n="previewBtn" disabled'), "Preview button must start disabled in HTML");

  // SPEC-RF29-4 & SPEC-RF29-5 YouTube panel invariants
  const contentJs = fs.readFileSync(path.join(__dirname, "youtube-content.js"), "utf8");
  assert.ok(contentJs.includes('attachShadow({ mode: "closed" })'));
  assert.ok(contentJs.includes("ytPrefFolderId"));
  assert.ok(contentJs.includes("min-height: 44px"));
  assert.ok(contentJs.includes('popover="manual"') && contentJs.includes("showPopover()"));
  assert.match(contentJs, /\.rf-pop \{\s*position: fixed;/);
  assert.ok(!contentJs.includes("rf-status-dot"), "YouTube panel must remove .rf-status-dot");
  assert.ok(!contentJs.includes("statusDotMeta"), "YouTube panel must remove statusDotMeta");
  assert.ok(contentJs.includes("RF_PROBE"), "YouTube panel must query live sizes via RF_PROBE");
  assert.ok(contentJs.includes("rf-btn-browse-folder"));
  assert.ok(contentJs.includes("RF_OPEN_APP"));

  // SPEC-RF29-5 service worker invariants
  const swJs = fs.readFileSync(path.join(__dirname, "service-worker.js"), "utf8");
  assert.ok(!swJs.includes("setBadgeBackgroundColor"), "Service worker must not set badge background colors");
  assert.ok(!swJs.includes("chrome.alarms"), "Service worker must remove obsolete badge alarms");
  assert.ok(swJs.includes("clearAllToolbarBadges"), "Service worker must clear toolbar badges unconditionally");
  assert.ok(swJs.includes("RF_PROBE"), "Service worker must handle RF_PROBE");
  assert.ok(swJs.includes("RF_CLEAR_BADGE"), "Service worker must handle RF_CLEAR_BADGE");
  assert.ok(swJs.includes("RF_OPEN_APP"));
});

test("SPEC-RF29-R1-1 & R1-2 popup regression matrix preserves playlists, revokes stale controls, and blocks non-media download", async () => {
  const api = await import(pathToFileURL(path.join(__dirname, "bridge-client.js")));
  const popupCode = fs
    .readFileSync(path.join(__dirname, "popup.js"), "utf8")
    .replace(/^import [\s\S]*?from "\.\/bridge-client\.js";/, "")
    .replace("void init();", "globalThis.loaded = init();");

  function makeEl() {
    return {
      value: "",
      disabled: false,
      hidden: false,
      textContent: "",
      innerHTML: "",
      dataset: {},
      style: {},
      classList: {
        _set: new Set(),
        add(...xs) { xs.forEach((x) => this._set.add(x)); },
        remove(...xs) { xs.forEach((x) => this._set.delete(x)); },
        toggle(x, force) {
          if (force === undefined) {
            if (this._set.has(x)) this._set.delete(x); else this._set.add(x);
          } else if (force) this._set.add(x); else this._set.delete(x);
        },
        contains(x) { return this._set.has(x); },
      },
      getAttribute() { return null; },
      setAttribute() {},
      removeAttribute() {},
      appendChild() {},
      querySelectorAll() { return []; },
      focus() {},
      events: {},
      addEventListener(k, fn) { this.events[k] = fn; },
    };
  }

  async function boot(tabUrl, { probeHandler } = {}) {
    const nodes = new Map();
    const get = (id) => {
      if (!nodes.has(id)) nodes.set(id, makeEl());
      return nodes.get(id);
    };
    const document = { ...makeEl(), getElementById: get, createElement: makeEl, documentElement: makeEl() };
    const tab = { url: tabUrl, id: 1, title: "fixture" };
    const sentNative = [];
    const chrome = {
      runtime: {
        id: "fake",
        sendMessage: (msg, cb) => {
          if (probeHandler) probeHandler(msg, cb);
          else cb({ ok: false, requestId: msg.requestId, errorCode: "probe_unavailable" });
        },
      },
      tabs: { query: async (_arg, cb) => { cb?.([tab]); return [tab]; } },
      storage: { local: { get: async () => ({}), set: async () => {} } },
    };
    const context = vm.createContext({
      ...api,
      chrome,
      URL,
      document,
      navigator: { userAgent: "fixture" },
      window: { ...makeEl(), setTimeout, clearTimeout },
      console,
      getNativeStatus: async () => ({ ok: true, status: "connected", appRunning: true, folders: [], activeTasks: [] }),
      enqueueViaNative: async (args) => {
        sentNative.push(args);
        return { outcome: "confirmed", confirmed: true, taskId: 1 };
      },
    });
    vm.runInContext(popupCode, context);
    await context.loaded;
    const snap = () =>
      vm.runInContext(
        "({value:els.urlInput.value,scopeVisible:!els.scopeWrap.hidden,canSend:!els.btnSend.disabled,canPreview:!els.btnPreview.disabled,scope:resolveCurrentActionTarget()?.scope,probe:probeState})",
        context
      );
    return { context, snap, sentNative, run: (s) => vm.runInContext(s, context) };
  }

  // 1. Mixed watch+list preserves &list=..., shows scope switch, defaults to single, survives single->playlist->single
  for (const mixed of [
    "https://www.youtube.com/watch?v=abcdefghijk&list=PL1234567890",
    "https://youtu.be/abcdefghijk?list=PL1234567890",
  ]) {
    const p = await boot(mixed);
    const before = p.snap();
    assert.ok(before.value.includes("list=PL1234567890"), `Missing list in ${before.value}`);
    assert.equal(before.scopeVisible, true, `Expected scope switch visible for ${mixed}`);
    assert.equal(before.scope, "single");
    assert.equal(before.canSend, true);

    p.run("els.scopePlaylist.events.click()");
    assert.equal(p.snap().scope, "playlist");
    assert.ok(p.snap().value.includes("list=PL1234567890"));
    p.run("els.scopeSingle.events.click()");
    assert.equal(p.snap().scope, "single");
    assert.ok(p.snap().value.includes("list=PL1234567890"));

    // Typing a known non-media page synchronously revokes Download & Preview BEFORE debounce and stays revoked after
    p.run('els.urlInput.value="https://github.com/example/docs"; els.urlInput.events.input()');
    assert.equal(p.snap().canSend, false);
    assert.equal(p.snap().canPreview, false);
    p.run('els.urlInput.events.keydown({key:"Enter",preventDefault(){}})');
    assert.equal(p.sentNative.length, 0);
    await new Promise((r) => setTimeout(r, 360));
    assert.equal(p.snap().canSend, false);
    assert.equal(p.snap().canPreview, false);
    p.context.window.events.pagehide();
  }

  // 2. Starting on a GitHub page keeps Download & Preview disabled initially and after debounce
  const gh = await boot("https://github.com/example/docs");
  assert.equal(gh.snap().canSend, false);
  assert.equal(gh.snap().canPreview, false);
  await new Promise((r) => setTimeout(r, 360));
  assert.equal(gh.snap().canSend, false);
  assert.equal(gh.snap().canPreview, false);
  gh.context.window.events.pagehide();

  // 3. Playlist-only URL stays playlist scope
  const pl = await boot("https://www.youtube.com/playlist?list=PL1234567890");
  assert.equal(pl.snap().scope, "playlist");
  assert.equal(pl.snap().canSend, true);
  pl.context.window.events.pagehide();

  // 4. Late probe reply for URL A must not overwrite URL B or blank state
  let deferredCb = null;
  const race = await boot("https://www.youtube.com/watch?v=abcdefghijk", {
    probeHandler: (msg, cb) => {
      if (msg.url.includes("abcdefghijk")) deferredCb = { msg, cb };
      else cb({ ok: false, requestId: msg.requestId, errorCode: "probe_unavailable" });
    },
  });
  race.run('els.urlInput.value=""; els.urlInput.events.input()');
  assert.equal(race.snap().canSend, false);
  deferredCb?.cb({
    ok: true,
    requestId: deferredCb.msg.requestId,
    is_live: false,
    is_playlist: false,
    is_audio_only: false,
    available_qualities: [{ id: "720", height: 720, filesize_approx: 1234567 }],
  });
  await new Promise((r) => setTimeout(r, 20));
  assert.equal(race.snap().canSend, false);
  assert.equal(race.snap().probe, "idle");
  race.context.window.events.pagehide();
});
