import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  buildProtocolHandoffUrl,
  completePairing,
  fetchFolders,
  pingBridge,
  requestPairing,
  sendMediaToReelFinch,
  validateTargetUrl,
} from "./bridge-client.js";

const __dirname = path.dirname(fileURLToPath(import.meta.url));

test("validateTargetUrl allows http/https and blocks dangerous schemes", () => {
  assert.equal(validateTargetUrl("https://www.youtube.com/watch?v=abc12345").ok, true);
  assert.equal(validateTargetUrl("javascript:alert(1)").ok, false);
  assert.equal(validateTargetUrl("file:///C:/Windows/win.ini").ok, false);
  assert.equal(validateTargetUrl("").ok, false);
});

test("buildProtocolHandoffUrl produces reelfinch:// URI with encoded query params", () => {
  const uri = buildProtocolHandoffUrl({
    url: "https://example.com/v?a=1&b=2",
    mode: "audio",
    quality: "best",
  });
  assert.ok(uri.startsWith("reelfinch://open?"));
  assert.ok(uri.includes("mode=audio"));
});

test("pingBridge reports closed, unpaired (401), bridge_error (403), and connected", async () => {
  const rClosed = await pingBridge({
    port: 48999,
    fetchImpl: async () => { throw new Error("ECONNREFUSED"); },
  });
  assert.equal(rClosed.status, "closed");

  const r401 = await pingBridge({
    port: 48921,
    fetchImpl: async () => new Response("{}", { status: 401 }),
  });
  assert.equal(r401.status, "unpaired");

  const r403 = await pingBridge({
    port: 48921,
    fetchImpl: async () => new Response("{}", { status: 403 }),
  });
  assert.equal(r403.status, "bridge_error");

  const rOk = await pingBridge({
    port: 48921,
    token: "tok",
    fetchImpl: async () => new Response(JSON.stringify({ ok: true, app: "ReelFinch", version: "1.0.0", active_count: 1 }), { status: 200 }),
  });
  assert.equal(rOk.status, "connected");
});

test("sendMediaToReelFinch distinguishes confirmed, duplicate, unpaired, and launch_requested", async () => {
  const rOk = await sendMediaToReelFinch({
    url: "https://www.youtube.com/watch?v=abc12345",
    token: "t",
    fetchImpl: async () => new Response(JSON.stringify({ ok: true, status: "enqueued", task_id: 42 }), { status: 200 }),
  });
  assert.equal(rOk.outcome, "confirmed");
  assert.equal(rOk.taskId, 42);

  const rDup = await sendMediaToReelFinch({
    url: "https://www.youtube.com/watch?v=abc12345",
    token: "t",
    fetchImpl: async () => new Response(JSON.stringify({ ok: true, status: "duplicate", existing_task_id: 7 }), { status: 200 }),
  });
  assert.equal(rDup.outcome, "duplicate");
  assert.equal(rDup.existingTaskId, 7);

  const rUnpaired = await sendMediaToReelFinch({
    url: "https://www.youtube.com/watch?v=abc12345",
    token: "bad",
    fetchImpl: async () => new Response(JSON.stringify({ ok: false, error: "unauthorized" }), { status: 401 }),
  });
  assert.equal(rUnpaired.outcome, "unpaired");
  assert.equal(rUnpaired.confirmed, false);

  let calledProto = "";
  const rClosed = await sendMediaToReelFinch({
    url: "https://www.youtube.com/watch?v=abc12345",
    fetchImpl: async () => { throw new Error("ECONNREFUSED"); },
    openProtocolFn: async (u) => { calledProto = u; },
  });
  assert.equal(rClosed.outcome, "launch_requested");
  assert.equal(rClosed.confirmed, false);
  assert.ok(calledProto.startsWith("reelfinch://open?"));
});

test("explicit 6-digit pairing request -> pending -> paired flow", async () => {
  const req = await requestPairing({
    browser: "Chrome",
    fetchImpl: async () => new Response(JSON.stringify({ ok: true, challenge_id: "c1", code: "123456", ttl_secs: 120 }), { status: 200 }),
  });
  assert.equal(req.ok, true);
  assert.equal(req.code, "123456");

  const wait = await completePairing({
    challengeId: "c1",
    fetchImpl: async () => new Response(JSON.stringify({ ok: true, status: "pending_approval" }), { status: 202 }),
  });
  assert.equal(wait.status, "pending_approval");

  const paired = await completePairing({
    challengeId: "c1",
    fetchImpl: async () => new Response(JSON.stringify({ ok: true, status: "paired", client_id: "cli1", token: "tok1" }), { status: 200 }),
  });
  assert.equal(paired.status, "paired");
  assert.equal(paired.token, "tok1");
});

test("fetchFolders handles paired success and revoked 401", async () => {
  const ok = await fetchFolders({
    token: "tok",
    fetchImpl: async () => new Response(JSON.stringify({ ok: true, folders: [{ id: "default", label: "Downloads", path: "D:\\DL", is_default: true }] }), { status: 200 }),
  });
  assert.equal(ok.ok, true);
  assert.equal(ok.folders.length, 1);

  const revoked = await fetchFolders({
    token: "revoked",
    fetchImpl: async () => new Response("{}", { status: 401 }),
  });
  assert.equal(revoked.ok, false);
  assert.equal(revoked.status, "unpaired");
});

test("youtube-content.js keeps closed Shadow DOM, YouTube-only scope, zero tokens, zero emoji", () => {
  const manifest = JSON.parse(fs.readFileSync(path.join(__dirname, "manifest.json"), "utf8"));
  assert.deepEqual(manifest.content_scripts[0].matches, ["https://www.youtube.com/*"]);
  const contentJs = fs.readFileSync(path.join(__dirname, "youtube-content.js"), "utf8");
  assert.ok(contentJs.includes('attachShadow({ mode: "closed" })'));
  assert.ok(!contentJs.includes("bridgeToken"));
  assert.ok(!contentJs.includes("X-REELFINCH-Token"));
  assert.ok(!contentJs.includes("\u2014") && !contentJs.includes("\u2013"));
});
