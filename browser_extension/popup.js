import {
  DEFAULT_BRIDGE_PORT,
  completePairing,
  pingBridge,
  requestPairing,
  sendMediaToReelFinch,
  unpairClient,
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
    bridgeConfigTitle: "Local Bridge Port",
    portLabel: "Bridge Port",
    saveCfgBtn: "Save and reconnect",
    pairingTitle: "Browser Pairing",
    pairingCodeHint: "Approve this 6-digit code in ReelFinch Settings:",
    btnPair: "Pair with ReelFinch",
    btnUnpair: "Unpair",
    pairedLabel: "Paired",
    unpairedLabel: "Unpaired",
    pendingLabel: "Waiting",
    ytButtonToggle: "Show quiet ReelFinch button on YouTube",
    statusConnected: "Connected (ReelFinch running)",
    statusUnpaired: "Not paired (approval required)",
    statusClosed: "App closed (launch handoff)",
    statusError: "Bridge error",
    statusChecking: "Checking local bridge",
    outcomeConfirmed: "Confirmed received by ReelFinch",
    outcomePreview: "Opened in ReelFinch Preview",
    outcomeDuplicate: "Already in queue",
    outcomeUnpaired: "Pair with ReelFinch first (no raw token copy needed).",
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
    bridgeConfigTitle: "منفذ الجسر المحلي",
    portLabel: "منفذ الجسر",
    saveCfgBtn: "حفظ وإعادة الاتصال",
    pairingTitle: "اقتران المتصفح",
    pairingCodeHint: "وافق على هذا الرمز المكون من 6 أرقام في إعدادات ReelFinch:",
    btnPair: "اقتران مع ReelFinch",
    btnUnpair: "إلغاء الاقتران",
    pairedLabel: "مقترن",
    unpairedLabel: "غير مقترن",
    pendingLabel: "بانتظار الموافقة",
    ytButtonToggle: "إظهار زر ReelFinch الهادئ على YouTube",
    statusConnected: "متصل (ReelFinch يعمل الآن)",
    statusUnpaired: "غير مقترن (يتطلب الموافقة)",
    statusClosed: "التطبيق مغلق (تسليم تشغيل)",
    statusError: "خطأ في الجسر المحلي",
    statusChecking: "جاري فحص الجسر المحلي",
    outcomeConfirmed: "تم تأكيد الاستلام في ReelFinch",
    outcomePreview: "تم الفتح في معاينة ReelFinch",
    outcomeDuplicate: "موجود بالفعل في الطابور",
    outcomeUnpaired: "اقترن مع ReelFinch أولا (دون نسخ رموز يدويا).",
    outcomeLaunchRequested: "تم طلب التشغيل (لم يؤكد التطبيق الاستلام بعد)",
    outcomeInvalidUrl: "أدخل رابط http:// أو https:// صالحا.",
    outcomeBridgeError: "خطأ في الجسر:",
  },
};

const hasChromeExt = typeof globalThis.chrome !== "undefined" && Boolean(globalThis.chrome?.runtime?.id);

let currentLang = "en";
let currentToken = "";
let pairPollTimer = null;
const recentMap = {};

const els = {
  langAr: document.getElementById("ext-lang-ar"),
  langEn: document.getElementById("ext-lang-en"),
  statusCard: document.getElementById("ext-status-card"),
  statusLabel: document.getElementById("ext-status-label"),
  statusDetail: document.getElementById("ext-status-detail"),
  btnRefresh: document.getElementById("ext-btn-refresh"),
  pairBadge: document.getElementById("ext-pair-badge"),
  pairCodeBox: document.getElementById("ext-pair-code-box"),
  pairCode: document.getElementById("ext-pair-code"),
  btnPair: document.getElementById("ext-btn-pair"),
  btnUnpair: document.getElementById("ext-btn-unpair"),
  urlInput: document.getElementById("ext-url-input"),
  modeSelect: document.getElementById("ext-mode-select"),
  qualitySelect: document.getElementById("ext-quality-select"),
  btnSend: document.getElementById("ext-btn-send"),
  outcome: document.getElementById("ext-outcome"),
  ytToggle: document.getElementById("ext-yt-toggle"),
  portInput: document.getElementById("ext-port-input"),
  btnSaveCfg: document.getElementById("ext-btn-save-cfg"),
};

function detectBrowserName() {
  const ua = navigator.userAgent || "";
  if (ua.includes("Edg/")) return "Edge";
  if (ua.includes("Chrome/")) return "Chrome";
  return "Browser";
}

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

function setPairUI(state, code = "") {
  const dict = COPY[currentLang];
  els.pairBadge.classList.toggle("paired", state === "paired");
  if (state === "paired") {
    els.pairBadge.textContent = dict.pairedLabel;
    els.pairCodeBox.classList.add("hidden");
    els.btnPair.classList.add("hidden");
    els.btnUnpair.classList.remove("hidden");
  } else if (state === "pending") {
    els.pairBadge.textContent = dict.pendingLabel;
    els.pairCode.textContent = code;
    els.pairCodeBox.classList.remove("hidden");
    els.btnPair.classList.remove("hidden");
    els.btnUnpair.classList.add("hidden");
  } else {
    els.pairBadge.textContent = dict.unpairedLabel;
    els.pairCodeBox.classList.add("hidden");
    els.btnPair.classList.remove("hidden");
    els.btnUnpair.classList.add("hidden");
  }
}

function setStatusUI(state, detail) {
  const dict = COPY[currentLang];
  els.statusCard.classList.remove("connected", "closed", "error", "unpaired");
  if (state === "connected") {
    els.statusCard.classList.add("connected");
    els.statusLabel.textContent = dict.statusConnected;
    setPairUI("paired");
  } else if (state === "unpaired") {
    els.statusCard.classList.add("unpaired");
    els.statusLabel.textContent = dict.statusUnpaired;
    setPairUI("unpaired");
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
    return { port: Number(els.portInput.value) || DEFAULT_BRIDGE_PORT, token: currentToken };
  }
  const stored = await chrome.storage.local.get({
    bridgePort: DEFAULT_BRIDGE_PORT,
    bridgeToken: "",
    uiLang: "en",
    defaultQuality: "1080",
    ytButtonEnabled: true,
  });
  els.portInput.value = String(stored.bridgePort || DEFAULT_BRIDGE_PORT);
  currentToken = String(stored.bridgeToken || "");
  els.qualitySelect.value = String(stored.defaultQuality || "1080");
  els.ytToggle.checked = stored.ytButtonEnabled !== false;
  applyLanguage(stored.uiLang || "en");
  return { port: Number(stored.bridgePort) || DEFAULT_BRIDGE_PORT, token: currentToken };
}

async function refreshConnection() {
  const port = Number(els.portInput.value) || DEFAULT_BRIDGE_PORT;
  setStatusUI("checking", `127.0.0.1:${port}`);
  const res = await pingBridge({ port, token: currentToken });
  if (res.status === "connected") {
    const active = res.info?.active_count ?? 0;
    setStatusUI("connected", `127.0.0.1:${port} · v${res.info?.version || "1.0.0"} · queue ${active}`);
  } else if (res.status === "unpaired") {
    setStatusUI("unpaired", `127.0.0.1:${port}`);
  } else if (res.status === "closed") {
    setStatusUI("closed", `127.0.0.1:${port} · reelfinch://`);
  } else {
    setStatusUI("error", res.detail || `127.0.0.1:${port}`);
  }
}

async function handlePair() {
  const port = Number(els.portInput.value) || DEFAULT_BRIDGE_PORT;
  const browser = detectBrowserName();
  if (pairPollTimer) {
    clearInterval(pairPollTimer);
    pairPollTimer = null;
  }
  const reqRes = await requestPairing({ port, browser });
  if (!reqRes.ok) {
    showOutcome("err", reqRes.detail || COPY[currentLang].statusError);
    return;
  }
  setPairUI("pending", reqRes.code);
  const challengeId = reqRes.challengeId;
  const started = Date.now();
  pairPollTimer = setInterval(async () => {
    if (Date.now() - started > 125_000) {
      clearInterval(pairPollTimer);
      pairPollTimer = null;
      setPairUI("unpaired");
      return;
    }
    const comp = await completePairing({ port, challengeId });
    if (comp.ok && comp.status === "paired" && comp.token) {
      clearInterval(pairPollTimer);
      pairPollTimer = null;
      currentToken = comp.token;
      if (hasChromeExt) {
        await chrome.storage.local.set({ bridgeToken: comp.token, pairedClientId: comp.clientId || "" });
      }
      setPairUI("paired");
      await refreshConnection();
    } else if (!comp.ok) {
      clearInterval(pairPollTimer);
      pairPollTimer = null;
      setPairUI("unpaired");
      showOutcome("err", comp.detail || COPY[currentLang].statusError);
    }
  }, 900);
}

async function handleUnpair() {
  const port = Number(els.portInput.value) || DEFAULT_BRIDGE_PORT;
  await unpairClient({ port, token: currentToken });
  currentToken = "";
  if (hasChromeExt) {
    await chrome.storage.local.set({ bridgeToken: "", pairedClientId: "" });
  }
  setPairUI("unpaired");
  await refreshConnection();
}

async function handleSend() {
  const dict = COPY[currentLang];
  const url = els.urlInput.value.trim();
  const mode = els.modeSelect.value;
  const quality = els.qualitySelect.value;
  const port = Number(els.portInput.value) || DEFAULT_BRIDGE_PORT;

  els.btnSend.disabled = true;
  try {
    const result = await sendMediaToReelFinch({
      url,
      mode,
      quality,
      port,
      token: currentToken,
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
      showOutcome("warn", `${dict.outcomeDuplicate}${result.existingTaskId ? ` (#${result.existingTaskId})` : ""}`);
    } else if (result.outcome === "unpaired") {
      showOutcome("err", dict.outcomeUnpaired);
      setStatusUI("unpaired", `127.0.0.1:${port}`);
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
  els.btnRefresh.addEventListener("click", () => void refreshConnection());
  els.btnPair.addEventListener("click", () => void handlePair());
  els.btnUnpair.addEventListener("click", () => void handleUnpair());
  els.btnSend.addEventListener("click", () => void handleSend());
  els.ytToggle.addEventListener("change", async () => {
    if (hasChromeExt) {
      await chrome.storage.local.set({ ytButtonEnabled: els.ytToggle.checked });
    }
  });
  els.btnSaveCfg.addEventListener("click", async () => {
    if (hasChromeExt) {
      await chrome.storage.local.set({
        bridgePort: Number(els.portInput.value) || DEFAULT_BRIDGE_PORT,
        defaultQuality: els.qualitySelect.value,
      });
    }
    await refreshConnection();
  });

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
