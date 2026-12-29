import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";
import { fileURLToPath } from "node:url";
import {
  NATIVE_HOST_NAME,
  classifyNativeError,
  compareSemver,
  enqueueViaNative,
  getNativeStatus,
  isAllowedMessageSender,
  isAllowedYouTubeVideoUrl,
  listFolders,
  sanitizePublicFolders,
  shouldAutoReloadUnpacked,
  validateTargetUrl,
} from "./bridge-client.js";

const __dirname = path.dirname(fileURLToPath(import.meta.url));

test("validateTargetUrl allows http/https and blocks dangerous schemes", () => {
  assert.equal(validateTargetUrl("https://www.youtube.com/watch?v=abc12345").ok, true);
  assert.equal(validateTargetUrl("javascript:alert(1)").ok, false);
  assert.equal(validateTargetUrl("file:///C:/Windows/win.ini").ok, false);
  assert.equal(validateTargetUrl("").ok, false);
});

test("sender and YouTube URL guards block untrusted callers and non-video links", () => {
  const id = "fccnaikfnkdlmmnancfboocbhfajeihm";
  assert.equal(isAllowedMessageSender({ id, tab: { url: "https://www.youtube.com/watch?v=abc12345" } }, id, { requireYouTubePage: true }), true);
  assert.equal(isAllowedMessageSender({ id, tab: { url: "https://m.youtube.com/shorts/abc12345" } }, id, { requireYouTubePage: true }), true);
  assert.equal(isAllowedMessageSender({ id: "otherextension", tab: { url: "https://www.youtube.com/watch?v=abc12345" } }, id, { requireYouTubePage: true }), false);
  assert.equal(isAllowedMessageSender({ id, tab: { url: "https://evil.example/" } }, id, { requireYouTubePage: true }), false);

  assert.equal(isAllowedYouTubeVideoUrl("https://www.youtube.com/watch?v=dQw4w9WgXcQ"), true);
  assert.equal(isAllowedYouTubeVideoUrl("https://m.youtube.com/shorts/AbCdEf12345"), true);
  assert.equal(isAllowedYouTubeVideoUrl("https://youtu.be/AbCdEf12345"), true);
  assert.equal(isAllowedYouTubeVideoUrl("https://www.youtube.com/results?search_query=cat"), false);
  assert.equal(isAllowedYouTubeVideoUrl("https://evil.example/watch?v=dQw4w9WgXcQ"), false);
});

test("getNativeStatus, listFolders, and enqueueViaNative handle native host outcomes cleanly", async () => {
  assert.equal(NATIVE_HOST_NAME, "app.reelfinch.companion");

  const stOk = await getNativeStatus({
    browser: "Chrome",
    sendNative: async (p) => {
      assert.equal(p.action, "status");
      return {
        ok: true,
        app_running: true,
        extension_allowed: true,
        app_version: "1.0.1",
        active_count: 2,
        extension_disk_version: "1.0.2",
        folders: [{ folder_id: "default", label: "Downloads", kind: "default", path: "SHOULD_BE_STRIPPED" }],
      };
    },
  });
  assert.equal(stOk.status, "connected");
  assert.equal(stOk.folders.length, 1);
  assert.equal("path" in stOk.folders[0], false);

  const stOff = await getNativeStatus({
    sendNative: async () => ({ ok: true, app_running: true, extension_allowed: false, folders: [] }),
  });
  assert.equal(stOff.status, "disabled");

  const stPolicy = await getNativeStatus({
    lang: "ar",
    sendNative: async () => { throw new Error("Access prohibited by enterprise policy"); },
  });
  assert.equal(stPolicy.status, "policy_blocked");
  assert.ok(stPolicy.detail.includes("سياسة"));

  const fl = await listFolders({
    sendNative: async () => ({
      ok: true,
      app_running: true,
      folders: sanitizePublicFolders([{ folder_id: "fld_1234567890ab", label: "Work", kind: "pinned", path: "C:\\Secret" }]),
    }),
  });
  assert.equal(fl.ok, true);
  assert.equal(fl.folders[0].folder_id, "fld_1234567890ab");
  assert.equal("path" in fl.folders[0], false);

  const enqOk = await enqueueViaNative({
    url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
    folderId: "fld_1234567890ab",
    sendNative: async (p) => {
      assert.equal(p.action, "enqueue");
      assert.equal(p.folder_id, "fld_1234567890ab");
      return { ok: true, status: "enqueued", task_id: 9 };
    },
  });
  assert.equal(enqOk.outcome, "confirmed");
  assert.equal(enqOk.taskId, 9);

  const enqDup = await enqueueViaNative({
    url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
    sendNative: async () => ({ ok: true, status: "duplicate", existing_task_id: 4 }),
  });
  assert.equal(enqDup.outcome, "duplicate");
  assert.equal(enqDup.existingTaskId, 4);

  const enqMissingFolder = await enqueueViaNative({
    url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
    folderId: "fld_deadbeef0000",
    sendNative: async () => ({ ok: false, error: "folder_unavailable", message: "Folder missing." }),
  });
  assert.equal(enqMissingFolder.outcome, "folder_unavailable");
  assert.equal(enqMissingFolder.confirmed, false);
});

test("unpacked auto-reload runs once per newer version and never reloads store installs", () => {
  assert.equal(compareSemver("1.0.2", "1.0.1"), 1);
  assert.equal(compareSemver("1.0.1", "1.0.1"), 0);
  assert.equal(shouldAutoReloadUnpacked({
    updateUrl: undefined,
    runningVersion: "1.0.1",
    diskVersion: "1.0.2",
    alreadyReloadedVersion: "",
  }), true);
  assert.equal(shouldAutoReloadUnpacked({
    updateUrl: undefined,
    runningVersion: "1.0.1",
    diskVersion: "1.0.2",
    alreadyReloadedVersion: "1.0.2",
  }), false);
  assert.equal(shouldAutoReloadUnpacked({
    updateUrl: "https://clients2.google.com/service/update2/crx",
    runningVersion: "1.0.1",
    diskVersion: "1.0.2",
    alreadyReloadedVersion: "",
  }), false);
  assert.equal(classifyNativeError("Specified native messaging host not found.").code, "host_missing");
});

test("manifest has fixed public key, nativeMessaging only, zero 127.0.0.1/token/protocol/banned copy", () => {
  const manifest = JSON.parse(fs.readFileSync(path.join(__dirname, "manifest.json"), "utf8"));
  assert.ok(manifest.permissions.includes("nativeMessaging"));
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
    for (const pat of bannedCopy) {
      assert.ok(!pat.test(raw), `${name} contains banned copy matching ${pat}`);
    }
  }

  const contentJs = fs.readFileSync(path.join(__dirname, "youtube-content.js"), "utf8");
  assert.ok(contentJs.includes('attachShadow({ mode: "closed" })'));
  assert.ok(contentJs.includes("ytPrefFolderId"));
  assert.ok(contentJs.includes("min-height: 44px"));
  // YouTube's button row clips overflow; an absolutely positioned panel is invisible there.
  assert.ok(contentJs.includes('popover="manual"') && contentJs.includes("showPopover()"));
  assert.match(contentJs, /\.rf-pop \{\s*position: fixed;/);
});
