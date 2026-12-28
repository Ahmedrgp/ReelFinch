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

export async function requestPairing({
  host = DEFAULT_BRIDGE_HOST,
  port = DEFAULT_BRIDGE_PORT,
  browser = "Browser",
  fetchImpl = globalThis.fetch,
} = {}) {
  const cleanPort = Number(port) || DEFAULT_BRIDGE_PORT;
  const endpoint = `http://${host}:${cleanPort}/v1/pair/request`;
  let response;
  try {
    response = await fetchImpl(endpoint, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ browser }),
    });
  } catch (err) {
    return {
      ok: false,
      status: "closed",
      detail: err instanceof Error ? err.message : String(err),
    };
  }
  let body = null;
  try {
    body = await response.json();
  } catch {
    body = null;
  }
  if (!response.ok || !body?.ok) {
    return {
      ok: false,
      status: response.status === 429 ? "rate_limited" : "error",
      httpStatus: response.status,
      detail: body?.message || `Bridge returned HTTP ${response.status}.`,
    };
  }
  return {
    ok: true,
    status: "pending",
    challengeId: body.challenge_id,
    code: body.code,
    expiresAtMs: body.expires_at_ms,
    ttlSecs: body.ttl_secs,
  };
}

export async function completePairing({
  host = DEFAULT_BRIDGE_HOST,
  port = DEFAULT_BRIDGE_PORT,
  challengeId,
  fetchImpl = globalThis.fetch,
} = {}) {
  const cleanPort = Number(port) || DEFAULT_BRIDGE_PORT;
  const endpoint = `http://${host}:${cleanPort}/v1/pair/complete`;
  let response;
  try {
    response = await fetchImpl(endpoint, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ challenge_id: challengeId }),
    });
  } catch (err) {
    return {
      ok: false,
      status: "closed",
      detail: err instanceof Error ? err.message : String(err),
    };
  }
  let body = null;
  try {
    body = await response.json();
  } catch {
    body = null;
  }
  if (response.status === 202 && body?.status === "pending_approval") {
    return { ok: true, status: "pending_approval" };
  }
  if (response.status === 200 && body?.ok && body?.status === "paired" && body?.token) {
    return {
      ok: true,
      status: "paired",
      clientId: body.client_id,
      token: body.token,
    };
  }
  return {
    ok: false,
    status: body?.error || `http_${response.status}`,
    httpStatus: response.status,
    detail: body?.message || `Pairing failed (HTTP ${response.status}).`,
  };
}

export async function unpairClient({
  host = DEFAULT_BRIDGE_HOST,
  port = DEFAULT_BRIDGE_PORT,
  token = "",
  fetchImpl = globalThis.fetch,
} = {}) {
  if (!token) return { ok: true };
  const cleanPort = Number(port) || DEFAULT_BRIDGE_PORT;
  try {
    await fetchImpl(`http://${host}:${cleanPort}/v1/pair/unpair`, {
      method: "POST",
      headers: { "X-REELFINCH-Token": token },
    });
  } catch {
    // Local storage cleanup still succeeds even if app is closed.
  }
  return { ok: true };
}

export async function fetchFolders({
  host = DEFAULT_BRIDGE_HOST,
  port = DEFAULT_BRIDGE_PORT,
  token = "",
  fetchImpl = globalThis.fetch,
} = {}) {
  if (!token) return { ok: false, status: "unpaired", folders: [] };
  const cleanPort = Number(port) || DEFAULT_BRIDGE_PORT;
  try {
    const res = await fetchImpl(`http://${host}:${cleanPort}/v1/folders`, {
      method: "GET",
      headers: { "X-REELFINCH-Token": token },
    });
    if (res.status === 401) {
      return { ok: false, status: "unpaired", folders: [] };
    }
    if (!res.ok) {
      return { ok: false, status: "error", folders: [] };
    }
    const data = await res.json();
    if (data?.ok && Array.isArray(data.folders)) {
      return { ok: true, status: "ok", folders: data.folders };
    }
    return { ok: false, status: "error", folders: [] };
  } catch {
    return { ok: false, status: "closed", folders: [] };
  }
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

  if (response.status === 401) {
    return {
      status: "unpaired",
      reachable: true,
      httpStatus: 401,
      code: "unauthorized",
      detail: "Extension is not paired or access was revoked.",
    };
  }
  if (response.status === 403) {
    return {
      status: "bridge_error",
      reachable: true,
      httpStatus: 403,
      code: "forbidden",
      detail: "Origin rejected by bridge.",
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

export function makeDedupFingerprint({ url, mode = "video", quality = "1080", destDir = "" }) {
  return `${String(url).trim()}|${String(mode).trim().toLowerCase()}|${String(quality).trim().toLowerCase()}|${String(destDir).trim()}`;
}

export async function sendMediaToReelFinch({
  url,
  mode = "video",
  quality = "1080",
  title = "",
  destDir = "",
  scope = "",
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

  const fingerprint = makeDedupFingerprint({ url: checked.url, mode, quality, destDir });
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
        dest_dir: destDir ? String(destDir).trim() : undefined,
        scope: scope ? String(scope).trim().toLowerCase() : undefined,
        request_id: reqId,
      }),
    });
  } catch (err) {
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

  if (response.status === 401) {
    return {
      outcome: "unpaired",
      confirmed: false,
      httpStatus: 401,
      errorCode: "unauthorized",
      detail: body?.message || "Extension is not paired or access was revoked. Open the ReelFinch popup to pair.",
    };
  }

  if (response.status === 200 && body && body.ok === true) {
    if (body.status === "duplicate") {
      return {
        outcome: "duplicate",
        confirmed: true,
        taskId: body.task_id ?? body.existing_task_id ?? null,
        existingTaskId: body.existing_task_id ?? body.task_id ?? null,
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

  return {
    outcome: "bridge_error",
    confirmed: false,
    httpStatus: response.status,
    errorCode: body?.error || `http_${response.status}`,
    detail: body?.message || `Bridge rejected request with HTTP ${response.status}.`,
  };
}
