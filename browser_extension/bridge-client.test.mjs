import test from "node:test";
import assert from "node:assert/strict";
import {
  buildProtocolHandoffUrl,
  pingBridge,
  sendMediaToReelFinch,
  validateTargetUrl,
} from "./bridge-client.js";

test("validateTargetUrl accepts http/https and rejects dangerous schemes", () => {
  assert.equal(validateTargetUrl("https://www.youtube.com/watch?v=abc123").ok, true);
  assert.equal(validateTargetUrl("http://127.0.0.1:8080/video.mp4").ok, true);
  assert.equal(validateTargetUrl("javascript:alert(1)").ok, false);
  assert.equal(validateTargetUrl("file:///C:/Windows/win.ini").ok, false);
  assert.equal(validateTargetUrl("chrome://extensions").ok, false);
  assert.equal(validateTargetUrl("").ok, false);
});

test("pingBridge distinguishes connected, closed, and auth error honestly", async () => {
  const okFetch = async () => ({
    ok: true,
    status: 200,
    json: async () => ({ ok: true, app: "ReelFinch", version: "0.1.0", active_count: 2 }),
  });
  const conn = await pingBridge({ port: 48921, token: "abc", fetchImpl: okFetch });
  assert.equal(conn.status, "connected");
  assert.equal(conn.info.active_count, 2);

  const err401 = await pingBridge({
    port: 48921,
    token: "bad",
    fetchImpl: async () => ({ ok: false, status: 401, json: async () => ({ ok: false }) }),
  });
  assert.equal(err401.status, "bridge_error");
  assert.equal(err401.code, "unauthorized");

  const closed = await pingBridge({
    port: 48921,
    token: "abc",
    fetchImpl: async () => {
      throw new Error("ECONNREFUSED");
    },
  });
  assert.equal(closed.status, "closed");
  assert.equal(closed.reachable, false);
});

test("sendMediaToReelFinch confirms receipt ONLY after HTTP 200 ACK", async () => {
  let receivedHeaders = null;
  const fetchImpl = async (_url, init) => {
    receivedHeaders = init.headers;
    return {
      ok: true,
      status: 200,
      json: async () => ({ ok: true, status: "enqueued", task_id: 42 }),
    };
  };
  let protocolInvoked = false;
  const res = await sendMediaToReelFinch({
    url: "https://example.com/watch?v=1",
    mode: "video",
    quality: "1080",
    token: "tok_real",
    fetchImpl,
    openProtocolFn: async () => {
      protocolInvoked = true;
    },
  });
  assert.equal(res.outcome, "confirmed");
  assert.equal(res.confirmed, true);
  assert.equal(res.taskId, 42);
  assert.equal(protocolInvoked, false);
  assert.equal(receivedHeaders["X-REELFINCH-Token"], "tok_real");
});

test("sendMediaToReelFinch closed app triggers reelfinch:// handoff without faking confirmation", async () => {
  let openedProtocolUrl = null;
  const res = await sendMediaToReelFinch({
    url: "https://example.com/watch?v=closed1",
    mode: "audio",
    quality: "mp3",
    token: "tok_real",
    fetchImpl: async () => {
      throw new Error("Failed to fetch");
    },
    openProtocolFn: async (u) => {
      openedProtocolUrl = u;
    },
  });
  assert.equal(res.outcome, "launch_requested");
  assert.equal(res.confirmed, false);
  assert.ok(openedProtocolUrl.startsWith("reelfinch://open?"));
  assert.ok(openedProtocolUrl.includes("mode=audio"));
});

test("sendMediaToReelFinch surfaces explicit bridge error on 401/403/500 without faking confirmation", async () => {
  for (const status of [401, 403, 500]) {
    const res = await sendMediaToReelFinch({
      url: "https://example.com/watch?v=err",
      mode: "video",
      quality: "1080",
      token: "wrong",
      fetchImpl: async () => ({
        ok: false,
        status,
        json: async () => ({ ok: false, error: "rejected", message: `HTTP ${status}` }),
      }),
    });
    assert.equal(res.outcome, "bridge_error");
    assert.equal(res.confirmed, false);
    assert.equal(res.httpStatus, status);
  }
});

test("sendMediaToReelFinch suppresses rapid duplicate clicks and reports server duplicate", async () => {
  const recentMap = {};
  const fetchImpl = async () => ({
    ok: true,
    status: 200,
    json: async () => ({ ok: true, status: "duplicate", task_id: 7 }),
  });

  const first = await sendMediaToReelFinch({
    url: "https://example.com/watch?v=dup",
    mode: "video",
    quality: "1080",
    token: "tok",
    fetchImpl,
    recentMap,
    nowMs: 10_000,
  });
  assert.equal(first.outcome, "duplicate");
  assert.equal(first.confirmed, true);
  assert.equal(first.taskId, 7);

  // Rapid second click within 5 seconds suppressed locally.
  const second = await sendMediaToReelFinch({
    url: "https://example.com/watch?v=dup",
    mode: "video",
    quality: "1080",
    token: "tok",
    fetchImpl,
    recentMap,
    nowMs: 11_500,
  });
  assert.equal(second.outcome, "duplicate_suppressed");
  assert.equal(second.confirmed, false);
});

test("buildProtocolHandoffUrl rejects invalid schemes", () => {
  assert.throws(() => buildProtocolHandoffUrl({ url: "javascript:alert(1)" }));
  const built = buildProtocolHandoffUrl({ url: "https://example.com/a", mode: "playlist", quality: "720" });
  assert.ok(built.startsWith("reelfinch://open?"));
  assert.ok(built.includes("mode=playlist"));
  assert.ok(built.includes("quality=720"));
});
