// Clean-room ReelFinch Companion bridge client (pure ES module, zero browser-only globals required).

export const DEFAULT_BRIDGE_PORT = 48921;
export const DEFAULT_BRIDGE_HOST = "127.0.0.1";
const RECENT_DEDUP_WINDOW_MS = 5000;

export function validateTargetUrl(rawUrl) {
  if (typeof rawUrl !== "string") {
    return { ok: false, error: "URL is required." };
  }
  const trimmed = rawUrl.trim();
  if (!trimmed) {
    return { ok: false, error: "URL is required." };
  }
  let parsed;
  try {
    parsed = new URL(trimmed);
  } catch {
    return { ok: false, error: "Malformed URL." };
  }
  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
    return { ok: false, error: `Unsupported URL scheme '${parsed.protocol}'.` };
  }
  if (!parsed.hostname) {
    return { ok: false, error: "URL must include a valid host." };
  }
  return { ok: true, url: parsed.toString() };
}

export function buildProtocolHandoffUrl({ url, mode = "video", quality = "1080" }) {
  const checked = validateTargetUrl(url);
  if (!checked.ok) {
    throw new Error(checked.error);
  }
  const params = new URLSearchParams();
  params.set("url", checked.url);
  if (mode) params.set("mode", String(mode).trim().toLowerCase());
  if (quality) params.set("quality", String(quality).trim().toLowerCase());
  return `reelfinch://open?${params.toString()}`;
}

export async function pingBridge({
  host = DEFAULT_BRIDGE_HOST,
  port = DEFAULT_BRIDGE_PORT,
  token = "",
  fetchImpl = globalThis.fetch,
} = {}) {
  const cleanPort = Number(port) || DEFAULT_BRIDGE_PORT;
  const endpoint = `http://${host}:${cleanPort}/v1/ping`;
  let response;
  try {
    response = await fetchImpl(endpoint, {
      method: "GET",
      headers: token ? { "X-REELFINCH-Token": token } : {},
    });
  } catch (err) {
    return {
      status: "closed",
      reachable: false,
      detail: err instanceof Error ? err.message : String(err),
    };
  }

  if (response.status === 401 || response.status === 403) {
    return {
      status: "bridge_error",
      reachable: true,
      httpStatus: response.status,
      code: response.status === 401 ? "unauthorized" : "forbidden",
      detail: response.status === 401 ? "Invalid or missing bridge token." : "Origin rejected by bridge.",
    };
  }
  if (!response.ok) {
    return {
      status: "bridge_error",
      reachable: true,
      httpStatus: response.status,
      code: "http_error",
      detail: `Bridge returned HTTP ${response.status}.`,
    };
  }

  let data;
  try {
    data = await response.json();
  } catch {
    return {
      status: "bridge_error",
      reachable: true,
      httpStatus: response.status,
      code: "invalid_json",
      detail: "Bridge returned malformed JSON.",
    };
  }

  if (data && data.ok === true && data.app === "ReelFinch") {
    return {
      status: "connected",
      reachable: true,
      info: data,
    };
  }
  return {
    status: "bridge_error",
    reachable: true,
    code: "unexpected_payload",
    detail: "Unexpected response from local bridge.",
  };
}

export function makeDedupFingerprint({ url, mode = "video", quality = "1080" }) {
  return `${String(url).trim()}|${String(mode).trim().toLowerCase()}|${String(quality).trim().toLowerCase()}`;
}

export async function sendMediaToReelFinch({
  url,
  mode = "video",
  quality = "1080",
  title = "",
  requestId = "",
  host = DEFAULT_BRIDGE_HOST,
  port = DEFAULT_BRIDGE_PORT,
  token = "",
  fetchImpl = globalThis.fetch,
  openProtocolFn = null,
  recentMap = null,
  nowMs = Date.now(),
}) {
  const checked = validateTargetUrl(url);
  if (!checked.ok) {
    return {
      outcome: "invalid_url",
      confirmed: false,
      detail: checked.error,
    };
  }

  const fingerprint = makeDedupFingerprint({ url: checked.url, mode, quality });
  if (recentMap && typeof recentMap === "object") {
    const prevTs = recentMap[fingerprint];
    if (typeof prevTs === "number" && nowMs - prevTs < RECENT_DEDUP_WINDOW_MS) {
      return {
        outcome: "duplicate_suppressed",
        confirmed: false,
        detail: "Duplicate click suppressed within 5 seconds.",
      };
    }
    recentMap[fingerprint] = nowMs;
  }

  const cleanPort = Number(port) || DEFAULT_BRIDGE_PORT;
  const endpoint = `http://${host}:${cleanPort}/v1/enqueue`;
  const reqId = requestId || `ext_${nowMs}_${Math.random().toString(16).slice(2, 10)}`;

  let response;
  try {
    response = await fetchImpl(endpoint, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        ...(token ? { "X-REELFINCH-Token": token } : {}),
      },
      body: JSON.stringify({
        url: checked.url,
        mode: String(mode).trim().toLowerCase(),
        quality: String(quality).trim().toLowerCase(),
        title: title ? String(title).trim() : undefined,
        request_id: reqId,
      }),
    });
  } catch (err) {
    // Bridge unreachable (app closed): honestly fall back to protocol launch handoff WITHOUT claiming confirmation.
    const protocolUrl = buildProtocolHandoffUrl({ url: checked.url, mode, quality });
    if (typeof openProtocolFn === "function") {
      try {
        await openProtocolFn(protocolUrl);
      } catch (openErr) {
        return {
          outcome: "bridge_error",
          confirmed: false,
          detail: openErr instanceof Error ? openErr.message : String(openErr),
        };
      }
    }
    return {
      outcome: "launch_requested",
      confirmed: false,
      protocolUrl,
      detail: err instanceof Error ? err.message : "ReelFinch bridge unreachable; protocol launch requested.",
    };
  }

  let body = null;
  try {
    body = await response.json();
  } catch {
    body = null;
  }

  if (response.status === 200 && body && body.ok === true) {
    if (body.status === "duplicate") {
      return {
        outcome: "duplicate",
        confirmed: true,
        taskId: body.task_id ?? null,
      };
    }
    if (body.status === "opened_preview") {
      return {
        outcome: "opened_preview",
        confirmed: true,
        taskId: null,
      };
    }
    return {
      outcome: "confirmed",
      confirmed: true,
      taskId: body.task_id ?? null,
    };
  }

  // Non-200 HTTP response from running bridge -> explicit bridge error, NEVER fake success.
  return {
    outcome: "bridge_error",
    confirmed: false,
    httpStatus: response.status,
    errorCode: body?.error || `http_${response.status}`,
    detail: body?.message || `Bridge rejected request with HTTP ${response.status}.`,
  };
}
