// ReelFinch Companion native messaging client (pure ES module, zero secrets, zero loopback HTTP).

export const NATIVE_HOST_NAME = "app.reelfinch.companion";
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

export function isAllowedYouTubeOrigin(rawUrl) {
  try {
    const parsed = new URL(String(rawUrl || ""));
    return (
      parsed.protocol === "https:" &&
      (parsed.hostname === "www.youtube.com" || parsed.hostname === "m.youtube.com")
    );
  } catch {
    return false;
  }
}

export function isAllowedYouTubeVideoUrl(rawUrl) {
  try {
    const parsed = new URL(String(rawUrl || ""));
    if (parsed.protocol !== "https:") return false;
    const host = parsed.hostname.toLowerCase();
    if (host === "youtu.be") {
      return /^\/[A-Za-z0-9_-]{6,20}\/?$/.test(parsed.pathname);
    }
    if (host !== "www.youtube.com" && host !== "m.youtube.com") {
      return false;
    }
    if (parsed.pathname === "/watch") {
      const v = parsed.searchParams.get("v") || "";
      return /^[A-Za-z0-9_-]{6,20}$/.test(v);
    }
    if (/^\/shorts\/[A-Za-z0-9_-]{6,20}\/?$/.test(parsed.pathname)) {
      return true;
    }
    return false;
  } catch {
    return false;
  }
}

export function isAllowedMessageSender(sender, expectedExtId, { requireYouTubePage = false } = {}) {
  if (!sender || typeof sender !== "object") return false;
  if (!expectedExtId || sender.id !== expectedExtId) return false;
  if (requireYouTubePage) {
    const origin = sender.tab?.url || sender.url || "";
    return isAllowedYouTubeOrigin(origin);
  }
  return true;
}

export function compareSemver(a, b) {
  const parse = (v) =>
    String(v || "0.0.0")
      .split("-")[0]
      .split(".")
      .map((n) => Number.parseInt(n, 10) || 0);
  const pa = parse(a);
  const pb = parse(b);
  for (let i = 0; i < 3; i += 1) {
    if ((pa[i] || 0) > (pb[i] || 0)) return 1;
    if ((pa[i] || 0) < (pb[i] || 0)) return -1;
  }
  return 0;
}

export function shouldAutoReloadUnpacked({
  updateUrl,
  runningVersion,
  diskVersion,
  alreadyReloadedVersion,
}) {
  if (updateUrl) return false;
  if (!diskVersion || !runningVersion) return false;
  if (compareSemver(diskVersion, runningVersion) <= 0) return false;
  if (alreadyReloadedVersion === diskVersion) return false;
  return true;
}

export function classifyNativeError(err, lang = "en") {
  const raw = err instanceof Error ? err.message : String(err || "");
  const low = raw.toLowerCase();
  const ar = lang === "ar";
  if (low.includes("policy") || low.includes("disabled by") || low.includes("blocked by") || low.includes("prohibited")) {
    return {
      code: "policy_blocked",
      detail: ar
        ? "منعت سياسة المتصفح الاتصال ببرنامج ReelFinch."
        : "Browser policy blocked the connection to ReelFinch.",
    };
  }
  if (
    low.includes("not found") ||
    low.includes("specified native messaging host") ||
    low.includes("access to the specified native")
  ) {
    return {
      code: "host_missing",
      detail: ar
        ? "أداة الاتصال غير مسجلة. افتح إعدادات ReelFinch واضغط ربط المتصفحات."
        : "Native host is not registered. Open ReelFinch Settings and connect browsers.",
    };
  }
  return {
    code: "native_error",
    detail: raw || (ar ? "تعذر الاتصال ببرنامج ReelFinch." : "Could not connect to ReelFinch."),
  };
}

export function sanitizePublicFolders(rawList) {
  if (!Array.isArray(rawList)) return [];
  return rawList
    .filter((item) => item && typeof item === "object" && typeof item.folder_id === "string" && typeof item.label === "string")
    .map((item) => ({
      folder_id: String(item.folder_id).trim(),
      label: String(item.label).trim(),
      kind: typeof item.kind === "string" ? item.kind : "recent",
    }))
    .filter((item) => item.folder_id.length > 0 && item.label.length > 0);
}

export function makeDedupFingerprint({ url, mode = "video", quality = "1080", folderId = "" }) {
  return `${String(url).trim()}|${String(mode).trim().toLowerCase()}|${String(quality).trim().toLowerCase()}|${String(folderId).trim()}`;
}

export function sanitizePublicActiveTasks(rawList) {
  if (!Array.isArray(rawList)) return [];
  return rawList
    .filter((item) => item && typeof item === "object" && (typeof item.id === "number" || typeof item.id === "string"))
    .slice(0, 3)
    .map((item) => {
      const pctNum = Number(item.percent);
      const percent = Number.isFinite(pctNum) ? Math.max(0, Math.min(100, pctNum)) : 0;
      const speedRaw = item.speed_bps === null || item.speed_bps === undefined ? null : Number(item.speed_bps);
      const etaRaw = item.eta_secs === null || item.eta_secs === undefined ? null : Number(item.eta_secs);
      return {
        id: Number(item.id) || 0,
        title: String(item.title || "").trim().slice(0, 120),
        status: String(item.status || "queued").trim().toLowerCase(),
        percent,
        speed_bps: speedRaw !== null && Number.isFinite(speedRaw) && speedRaw > 0 ? Math.round(speedRaw) : null,
        eta_secs: etaRaw !== null && Number.isFinite(etaRaw) && etaRaw >= 0 ? Math.round(etaRaw) : null,
      };
    });
}

export function normalizeQualityChoice(raw) {
  const low = String(raw || "").trim().toLowerCase().replace(/p$/, "");
  if (low === "best" || low === "1080" || low === "720" || low === "480") {
    return low;
  }
  if (low === "2160" || low === "1440" || low === "4k") return "best";
  if (low === "360" || low === "240") return "480";
  return null;
}

export function parseYouTubeTabInfo(rawUrl) {
  try {
    const parsed = new URL(String(rawUrl || ""));
    if (parsed.protocol !== "https:" && parsed.protocol !== "http:") return null;
    const host = parsed.hostname.toLowerCase();
    if (host !== "www.youtube.com" && host !== "m.youtube.com" && host !== "youtu.be") {
      return null;
    }
    if (host === "youtu.be") {
      const m = parsed.pathname.match(/^\/([A-Za-z0-9_-]{6,20})\/?$/);
      if (!m) return null;
      const listRaw = parsed.searchParams.get("list") || "";
      const listId = /^[A-Za-z0-9_-]{6,80}$/.test(listRaw) ? listRaw : "";
      return {
        kind: "watch",
        id: m[1],
        listId,
        videoUrl: `https://www.youtube.com/watch?v=${m[1]}`,
        playlistUrl: listId ? `https://www.youtube.com/watch?v=${m[1]}&list=${listId}` : "",
        thumbUrl: `https://i.ytimg.com/vi/${m[1]}/mqdefault.jpg`,
      };
    }
    if (parsed.pathname === "/watch") {
      const v = parsed.searchParams.get("v") || "";
      if (!/^[A-Za-z0-9_-]{6,20}$/.test(v)) return null;
      const listRaw = parsed.searchParams.get("list") || "";
      const listId = /^[A-Za-z0-9_-]{6,80}$/.test(listRaw) ? listRaw : "";
      return {
        kind: "watch",
        id: v,
        listId,
        videoUrl: `https://www.youtube.com/watch?v=${v}`,
        playlistUrl: listId ? `https://www.youtube.com/watch?v=${v}&list=${listId}` : "",
        thumbUrl: `https://i.ytimg.com/vi/${v}/mqdefault.jpg`,
      };
    }
    const shortsMatch = parsed.pathname.match(/^\/shorts\/([A-Za-z0-9_-]{6,20})\/?$/);
    if (shortsMatch) {
      return {
        kind: "shorts",
        id: shortsMatch[1],
        listId: "",
        videoUrl: `https://www.youtube.com/shorts/${shortsMatch[1]}`,
        playlistUrl: "",
        thumbUrl: `https://i.ytimg.com/vi/${shortsMatch[1]}/mqdefault.jpg`,
      };
    }
    return null;
  } catch {
    return null;
  }
}

export async function getNativeStatus({ sendNative, browser = "", lang = "en" }) {
  try {
    const res = await sendNative({
      action: "status",
      browser: browser || undefined,
      lang,
    });
    if (!res || res.ok !== true) {
      return {
        ok: false,
        status: "error",
        code: res?.error || "native_error",
        detail: res?.message || "Could not read ReelFinch status.",
        folders: [],
        activeTasks: [],
        theme: null,
        defaultQuality: null,
      };
    }
    const allowed = res.extension_allowed !== false;
    const appRunning = Boolean(res.app_running);
    const theme = res.theme === "light" || res.theme === "dark" ? res.theme : null;
    const defaultQuality = typeof res.default_quality === "string" && res.default_quality.trim()
      ? res.default_quality.trim()
      : null;
    return {
      ok: true,
      status: !allowed ? "disabled" : appRunning ? "connected" : "ready",
      appRunning,
      extensionAllowed: allowed,
      appVersion: res.app_version || null,
      appLang: res.app_lang || null,
      theme,
      defaultQuality,
      activeCount: Number(res.active_count) || 0,
      activeTasks: sanitizePublicActiveTasks(res.active_tasks),
      extensionDiskVersion: res.extension_disk_version || null,
      folders: sanitizePublicFolders(res.folders),
    };
  } catch (err) {
    const classified = classifyNativeError(err, lang);
    return {
      ok: false,
      status: classified.code,
      code: classified.code,
      detail: classified.detail,
      folders: [],
      activeTasks: [],
      theme: null,
      defaultQuality: null,
    };
  }
}

export async function openAppViaNative({ sendNative, tab = "", browser = "", lang = "en" }) {
  const normTab = String(tab || "").trim().toLowerCase();
  const safeTab = normTab === "queue" || normTab === "download" ? normTab : undefined;
  try {
    const res = await sendNative({
      action: "open_app",
      tab: safeTab,
      browser: browser || undefined,
      lang,
    });
    if (!res || res.ok !== true) {
      return {
        ok: false,
        code: res?.error || "focus_failed",
        detail: res?.message || (lang === "ar" ? "تعذر فتح ReelFinch." : "Could not open ReelFinch."),
      };
    }
    return {
      ok: true,
      appRunning: Boolean(res.app_running),
      focused: Boolean(res.focused),
      launched: Boolean(res.launched),
      tab: res.tab || null,
    };
  } catch (err) {
    const classified = classifyNativeError(err, lang);
    return {
      ok: false,
      code: classified.code,
      detail: classified.detail,
    };
  }
}

export async function listFolders({ sendNative, browser = "", lang = "en" }) {
  try {
    const res = await sendNative({
      action: "folders.list",
      browser: browser || undefined,
      lang,
    });
    if (!res || res.ok !== true) {
      return {
        ok: false,
        code: res?.error || "native_error",
        detail: res?.message || "",
        folders: [],
      };
    }
    return {
      ok: true,
      appRunning: Boolean(res.app_running),
      folders: sanitizePublicFolders(res.folders),
    };
  } catch (err) {
    const classified = classifyNativeError(err, lang);
    return {
      ok: false,
      code: classified.code,
      detail: classified.detail,
      folders: [],
    };
  }
}

export async function pickFolderViaPort({ openPort, browser = "", lang = "en" }) {
  return new Promise((resolve) => {
    let settled = false;
    let port = null;
    const finish = (val) => {
      if (settled) return;
      settled = true;
      try {
        port?.disconnect();
      } catch {
        // ignore
      }
      resolve(val);
    };
    try {
      port = openPort();
    } catch (err) {
      const classified = classifyNativeError(err, lang);
      finish({ ok: false, code: classified.code, detail: classified.detail });
      return;
    }

    port.onMessage.addListener((msg) => {
      if (!msg || msg.ok !== true) {
        finish({
          ok: false,
          code: msg?.error || "picker_failed",
          detail: msg?.message || "",
        });
        return;
      }
      if (msg.cancelled) {
        finish({ ok: true, cancelled: true });
        return;
      }
      finish({
        ok: true,
        cancelled: false,
        folder: {
          folder_id: String(msg.folder_id || ""),
          label: String(msg.label || ""),
          kind: String(msg.kind || "recent"),
        },
      });
    });

    port.onDisconnect.addListener(() => {
      const lastErr = globalThis.chrome?.runtime?.lastError?.message || "";
      const classified = classifyNativeError(lastErr || "Native host disconnected.", lang);
      finish({ ok: false, code: classified.code, detail: classified.detail });
    });

    try {
      port.postMessage({
        action: "folders.pick",
        browser: browser || undefined,
        lang,
      });
    } catch (err) {
      const classified = classifyNativeError(err, lang);
      finish({ ok: false, code: classified.code, detail: classified.detail });
    }
  });
}

export async function enqueueViaNative({
  sendNative,
  url,
  mode = "video",
  quality = "1080",
  title = "",
  folderId = "",
  scope = "",
  requestId = "",
  openPreviewOnly = false,
  browser = "",
  lang = "en",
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

  const fingerprint = makeDedupFingerprint({ url: checked.url, mode, quality, folderId });
  if (recentMap && typeof recentMap === "object") {
    const prevTs = recentMap[fingerprint];
    if (typeof prevTs === "number" && nowMs - prevTs < RECENT_DEDUP_WINDOW_MS) {
      return {
        outcome: "duplicate_suppressed",
        confirmed: false,
        detail: lang === "ar" ? "تم تجاهل نقرة مكررة خلال 5 ثوان." : "Duplicate click suppressed within 5 seconds.",
      };
    }
    recentMap[fingerprint] = nowMs;
  }

  const reqId = requestId || `ext_${nowMs}_${Math.random().toString(16).slice(2, 10)}`;
  let body;
  try {
    body = await sendNative({
      action: "enqueue",
      url: checked.url,
      mode: String(mode).trim().toLowerCase(),
      quality: String(quality).trim().toLowerCase(),
      title: title ? String(title).trim() : undefined,
      folder_id: folderId ? String(folderId).trim() : undefined,
      scope: scope ? String(scope).trim().toLowerCase() : undefined,
      request_id: reqId,
      open_preview_only: Boolean(openPreviewOnly),
      browser: browser || undefined,
      lang,
    });
  } catch (err) {
    const classified = classifyNativeError(err, lang);
    return {
      outcome: classified.code,
      confirmed: false,
      errorCode: classified.code,
      detail: classified.detail,
    };
  }

  if (body && body.ok === true) {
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
    outcome: body?.error || "native_error",
    confirmed: false,
    errorCode: body?.error || "native_error",
    detail: body?.message || (lang === "ar" ? "تعذر تسليم الرابط إلى ReelFinch." : "Could not deliver link to ReelFinch."),
  };
}
