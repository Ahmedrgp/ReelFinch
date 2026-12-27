import {
  DEFAULT_BRIDGE_PORT,
  pingBridge,
  sendMediaToReelFinch,
} from "./bridge-client.js";

const COPY = {
  en: {
    subtitle: "Companion Extension",
    urlLabel: "Target URL",
    modeLabel: "Mode",
    modeVideo: "Video MP4",
    modeAudio: "Audio MP3",
    modePlaylist: "Playlist",
    modePreview: "Preview",
    qualityLabel: "Quality",
    sendBtn: "Send to ReelFinch",
    bridgeConfigTitle: "Local Bridge Settings",
    portLabel: "Bridge Port",
    tokenLabel: "Auth Token (X-REELFINCH-Token)",
    saveCfgBtn: "Save and reconnect",
    statusConnected: "Connected (ReelFinch running)",
    statusClosed: "App closed (launch handoff)",
    statusError: "Bridge error",
    statusChecking: "Checking local bridge",
    outcomeConfirmed: "Confirmed received by ReelFinch",
    outcomePreview: "Opened in ReelFinch Preview",
    outcomeDuplicate: "Already in queue",
    outcomeLaunchRequested: "Launch requested (app not confirmed yet)",
    outcomeInvalidUrl: "Enter a valid http:// or https:// media URL.",
    outcomeBridgeError: "Bridge error:",
  },
  ar: {
    subtitle: "إضافة المتصفح المرافقة",
    urlLabel: "رابط الوسائط",
    modeLabel: "الوضع",
    modeVideo: "فيديو MP4",
    modeAudio: "صوت MP3",
    modePlaylist: "قائمة تشغيل",
    modePreview: "معاينة",
    qualityLabel: "الجودة",
    sendBtn: "إرسال إلى ReelFinch",
    bridgeConfigTitle: "إعدادات الجسر المحلي",
    portLabel: "منفذ الجسر",
    tokenLabel: "رمز المصادقة (X-REELFINCH-Token)",
    saveCfgBtn: "حفظ وإعادة الاتصال",
    statusConnected: "متصل (ReelFinch يعمل الآن)",
    statusClosed: "التطبيق مغلق (تسليم تشغيل)",
    statusError: "خطأ في الجسر المحلي",
    statusChecking: "جاري فحص الجسر المحلي",
    outcomeConfirmed: "تم تأكيد الاستلام في ReelFinch",
    outcomePreview: "تم الفتح في معاينة ReelFinch",
    outcomeDuplicate: "موجود بالفعل في الطابور",
    outcomeLaunchRequested: "تم طلب التشغيل (لم يؤكد التطبيق الاستلام بعد)",
    outcomeInvalidUrl: "أدخل رابط http:// أو https:// صالحا.",
    outcomeBridgeError: "خطأ في الجسر:",
  },
};

const hasChromeExt = typeof globalThis.chrome !== "undefined" && Boolean(globalThis.chrome?.runtime?.id);

let currentLang = "en";
const recentMap = {};

const els = {
  langAr: document.getElementById("ext-lang-ar"),
  langEn: document.getElementById("ext-lang-en"),
  statusCard: document.getElementById("ext-status-card"),
  statusLabel: document.getElementById("ext-status-label"),
  statusDetail: document.getElementById("ext-status-detail"),
  btnRefresh: document.getElementById("ext-btn-refresh"),
  urlInput: document.getElementById("ext-url-input"),
  modeSelect: document.getElementById("ext-mode-select"),
  qualitySelect: document.getElementById("ext-quality-select"),
  btnSend: document.getElementById("ext-btn-send"),
  outcome: document.getElementById("ext-outcome"),
  portInput: document.getElementById("ext-port-input"),
  tokenInput: document.getElementById("ext-token-input"),
  btnSaveCfg: document.getElementById("ext-btn-save-cfg"),
};

function applyLanguage(lang) {
  currentLang = lang === "ar" ? "ar" : "en";
  document.documentElement.lang = currentLang;
  document.documentElement.dir = currentLang === "ar" ? "rtl" : "ltr";
  els.langAr.classList.toggle("active", currentLang === "ar");
  els.langAr.setAttribute("aria-pressed", String(currentLang === "ar"));
  els.langEn.classList.toggle("active", currentLang === "en");
  els.langEn.setAttribute("aria-pressed", String(currentLang === "en"));

  const dict = COPY[currentLang];
  for (const node of document.querySelectorAll("[data-i18n]")) {
    const key = node.getAttribute("data-i18n");
    if (key && dict[key]) {
      node.textContent = dict[key];
    }
  }
}

function setStatusUI(state, detail) {
  const dict = COPY[currentLang];
  els.statusCard.classList.remove("connected", "closed", "error");
  if (state === "connected") {
    els.statusCard.classList.add("connected");
    els.statusLabel.textContent = dict.statusConnected;
  } else if (state === "closed") {
    els.statusCard.classList.add("closed");
    els.statusLabel.textContent = dict.statusClosed;
  } else if (state === "error") {
    els.statusCard.classList.add("error");
    els.statusLabel.textContent = dict.statusError;
  } else {
    els.statusLabel.textContent = dict.statusChecking;
  }
  els.statusDetail.textContent = detail;
}

function showOutcome(kind, text) {
  els.outcome.className = `outcome-banner ${kind}`;
  els.outcome.textContent = text;
}

async function loadConfig() {
  if (!hasChromeExt) {
    return { port: Number(els.portInput.value) || DEFAULT_BRIDGE_PORT, token: els.tokenInput.value.trim(), lang: currentLang };
  }
  const stored = await chrome.storage.local.get({
    bridgePort: DEFAULT_BRIDGE_PORT,
    bridgeToken: "",
    uiLang: "en",
    defaultQuality: "1080",
  });
  els.portInput.value = String(stored.bridgePort || DEFAULT_BRIDGE_PORT);
  els.tokenInput.value = String(stored.bridgeToken || "");
  els.qualitySelect.value = String(stored.defaultQuality || "1080");
  applyLanguage(stored.uiLang || "en");
  return {
    port: Number(stored.bridgePort) || DEFAULT_BRIDGE_PORT,
    token: String(stored.bridgeToken || ""),
    lang: stored.uiLang || "en",
  };
}

async function refreshConnection() {
  const port = Number(els.portInput.value) || DEFAULT_BRIDGE_PORT;
  const token = els.tokenInput.value.trim();
  setStatusUI("checking", `127.0.0.1:${port}`);
  const res = await pingBridge({ port, token });
  if (res.status === "connected") {
    const active = res.info?.active_count ?? 0;
    setStatusUI("connected", `127.0.0.1:${port} · v${res.info?.version || "0.1.0"} · queue ${active}`);
  } else if (res.status === "closed") {
    setStatusUI("closed", `127.0.0.1:${port} · reelfinch://`);
  } else {
    setStatusUI("error", res.detail || `127.0.0.1:${port}`);
  }
}

async function handleSend() {
  const dict = COPY[currentLang];
  const url = els.urlInput.value.trim();
  const mode = els.modeSelect.value;
  const quality = els.qualitySelect.value;
  const port = Number(els.portInput.value) || DEFAULT_BRIDGE_PORT;
  const token = els.tokenInput.value.trim();

  els.btnSend.disabled = true;
  try {
    const result = await sendMediaToReelFinch({
      url,
      mode,
      quality,
      port,
      token,
      recentMap,
      openProtocolFn: async (protocolUrl) => {
        if (hasChromeExt) {
          await chrome.runtime.sendMessage({ type: "RF_OPEN_PROTOCOL", protocolUrl });
        }
      },
    });
    if (result.outcome === "confirmed") {
      showOutcome("ok", `${dict.outcomeConfirmed}${result.taskId ? ` (#${result.taskId})` : ""}`);
      setStatusUI("connected", `127.0.0.1:${port}`);
    } else if (result.outcome === "opened_preview") {
      showOutcome("ok", dict.outcomePreview);
    } else if (result.outcome === "duplicate" || result.outcome === "duplicate_suppressed") {
      showOutcome("warn", dict.outcomeDuplicate);
    } else if (result.outcome === "launch_requested") {
      showOutcome("warn", dict.outcomeLaunchRequested);
      setStatusUI("closed", `127.0.0.1:${port} · reelfinch://`);
    } else if (result.outcome === "invalid_url") {
      showOutcome("err", dict.outcomeInvalidUrl);
    } else {
      showOutcome("err", `${dict.outcomeBridgeError} ${result.detail || ""}`.trim());
      setStatusUI("error", result.detail || `127.0.0.1:${port}`);
    }
  } finally {
    els.btnSend.disabled = false;
  }
}

async function init() {
  els.langAr.addEventListener("click", async () => {
    applyLanguage("ar");
    if (hasChromeExt) await chrome.storage.local.set({ uiLang: "ar" });
    await refreshConnection();
  });
  els.langEn.addEventListener("click", async () => {
    applyLanguage("en");
    if (hasChromeExt) await chrome.storage.local.set({ uiLang: "en" });
    await refreshConnection();
  });
  els.btnRefresh.addEventListener("click", () => {
    void refreshConnection();
  });
  els.btnSend.addEventListener("click", () => {
    void handleSend();
  });
  els.btnSaveCfg.addEventListener("click", async () => {
    if (hasChromeExt) {
      await chrome.storage.local.set({
        bridgePort: Number(els.portInput.value) || DEFAULT_BRIDGE_PORT,
        bridgeToken: els.tokenInput.value.trim(),
        defaultQuality: els.qualitySelect.value,
      });
    }
    await refreshConnection();
  });

  // Standalone visual preview helper when opened outside Chrome runtime (for screenshot verification).
  if (!hasChromeExt) {
    const qp = new URLSearchParams(window.location.search);
    const demo = qp.get("demo");
    const langParam = qp.get("lang");
    if (langParam) applyLanguage(langParam);
    if (demo === "open") {
      els.urlInput.value = "https://www.youtube.com/watch?v=rf05_demo_clip";
      setStatusUI("connected", "127.0.0.1:48921 · v0.1.0 · queue 1");
      showOutcome("ok", `${COPY[currentLang].outcomeConfirmed} (#4)`);
      return;
    }
    if (demo === "closed") {
      els.urlInput.value = "https://www.youtube.com/watch?v=rf05_closed_handoff";
      setStatusUI("closed", "127.0.0.1:48921 · reelfinch://");
      showOutcome("warn", COPY[currentLang].outcomeLaunchRequested);
      return;
    }
    if (demo === "error") {
      els.urlInput.value = "https://www.youtube.com/watch?v=rf05_err";
      setStatusUI("error", "Invalid or missing bridge token.");
      showOutcome("err", `${COPY[currentLang].outcomeBridgeError} HTTP 401`);
      return;
    }
  }

  await loadConfig();
  if (hasChromeExt) {
    const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
    if (tab?.url && /^https?:\/\//i.test(tab.url)) {
      els.urlInput.value = tab.url;
    }
  }
  await refreshConnection();
}

void init();
