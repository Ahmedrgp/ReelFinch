import {
  NATIVE_HOST_NAME,
  enqueueViaNative,
  getNativeStatus,
  pickFolderViaPort,
} from "./bridge-client.js";

const PICK_SENTINEL = "__pick__";

const COPY = {
  en: {
    subtitle: "Browser Companion",
    urlLabel: "Target URL",
    modeLabel: "Mode",
    modeVideo: "Video MP4",
    modeAudio: "Audio MP3",
    modePlaylist: "Playlist",
    modePreview: "Preview",
    qualityLabel: "Quality",
    qualityBest: "Best",
    folderLabel: "Download folder",
    defaultFolder: "Default folder",
    chooseAnotherFolder: "Choose another folder...",
    sendBtn: "Send to ReelFinch",
    ytButtonToggle: "Show ReelFinch button on YouTube",
    statusConnected: "Connected to ReelFinch",
    statusReady: "Ready (opens ReelFinch when you send)",
    statusDisabled: "Extension disabled in ReelFinch Settings",
    statusPolicyBlocked: "Browser policy blocked connection",
    statusHostMissing: "Host not registered",
    statusError: "Connection error",
    statusChecking: "Checking ReelFinch",
    queueCount: "In queue:",
    outcomeConfirmed: "Added to ReelFinch queue",
    outcomePreview: "Opened in ReelFinch preview",
    outcomeDuplicate: "Already in queue",
    outcomeDisabled: "Turn on browser extension access in ReelFinch Settings.",
    outcomeFolderUnavailable: "Selected folder is missing or its drive is disconnected.",
    outcomePickerBusy: "A folder dialog is already open.",
    outcomePolicyBlocked: "Browser policy blocked the connection to ReelFinch.",
    outcomeHostMissing: "Open ReelFinch Settings and connect browsers.",
    outcomeInvalidUrl: "Enter a valid http:// or https:// media URL.",
    outcomeError: "Could not send link:",
    folderSaved: "Folder updated.",
    folderPickFailed: "Could not open folder dialog.",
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
    qualityBest: "الأفضل",
    folderLabel: "مجلد التنزيل",
    defaultFolder: "المجلد الافتراضي",
    chooseAnotherFolder: "اختيار مجلد آخر...",
    sendBtn: "إرسال إلى ReelFinch",
    ytButtonToggle: "إظهار زر ReelFinch على YouTube",
    statusConnected: "متصل ببرنامج ReelFinch",
    statusReady: "جاهز (يفتح ReelFinch عند الإرسال)",
    statusDisabled: "الإضافة متوقفة من إعدادات ReelFinch",
    statusPolicyBlocked: "منعت سياسة المتصفح الاتصال",
    statusHostMissing: "أداة الاتصال غير مسجلة",
    statusError: "خطأ في الاتصال",
    statusChecking: "جاري فحص ReelFinch",
    queueCount: "في الطابور:",
    outcomeConfirmed: "تمت الإضافة إلى طابور ReelFinch",
    outcomePreview: "تم الفتح في معاينة ReelFinch",
    outcomeDuplicate: "موجود بالفعل في الطابور",
    outcomeDisabled: "فعّل السماح لإضافة المتصفح من إعدادات ReelFinch.",
    outcomeFolderUnavailable: "المجلد المختار غير موجود أو تم فصل القرص.",
    outcomePickerBusy: "نافذة اختيار المجلد مفتوحة بالفعل.",
    outcomePolicyBlocked: "منعت سياسة المتصفح الاتصال ببرنامج ReelFinch.",
    outcomeHostMissing: "افتح إعدادات ReelFinch واضغط ربط المتصفحات.",
    outcomeInvalidUrl: "أدخل رابط http:// أو https:// صالحا.",
    outcomeError: "تعذر إرسال الرابط:",
    folderSaved: "تم حفظ المجلد المختار.",
    folderPickFailed: "تعذر فتح نافذة اختيار المجلد.",
  },
};

const hasChromeExt = typeof globalThis.chrome !== "undefined" && Boolean(globalThis.chrome?.runtime?.id);

let currentLang = "en";
let selectedFolderId = "";
let foldersList = [];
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
  folderSelect: document.getElementById("ext-folder-select"),
  btnSend: document.getElementById("ext-btn-send"),
  outcome: document.getElementById("ext-outcome"),
  ytToggle: document.getElementById("ext-yt-toggle"),
};

function detectBrowserName() {
  const ua = navigator.userAgent || "";
  if (ua.includes("Brave")) return "Brave";
  if (ua.includes("Edg/")) return "Edge";
  if (ua.includes("Chrome/")) return "Chrome";
  return "Browser";
}

function sendNative(payload) {
  return new Promise((resolve, reject) => {
    if (!hasChromeExt || !chrome.runtime?.sendNativeMessage) {
      reject(new Error("Native host unavailable outside extension."));
      return;
    }
    chrome.runtime.sendNativeMessage(NATIVE_HOST_NAME, payload, (response) => {
      if (chrome.runtime.lastError) {
        reject(new Error(chrome.runtime.lastError.message || "Native messaging failed."));
        return;
      }
      resolve(response);
    });
  });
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
  renderFolders();
}

function renderFolders() {
  const dict = COPY[currentLang];
  els.folderSelect.innerHTML = "";
  const seen = new Set();

  const items = foldersList.length > 0
    ? foldersList
    : [{ folder_id: "default", label: dict.defaultFolder, kind: "default" }];

  for (const f of items) {
    if (!f?.folder_id || seen.has(f.folder_id)) continue;
    seen.add(f.folder_id);
    const opt = document.createElement("option");
    opt.value = f.folder_id;
    opt.textContent = f.label || dict.defaultFolder;
    els.folderSelect.appendChild(opt);
  }

  const pickOpt = document.createElement("option");
  pickOpt.value = PICK_SENTINEL;
  pickOpt.textContent = dict.chooseAnotherFolder;
  els.folderSelect.appendChild(pickOpt);

  if (selectedFolderId && seen.has(selectedFolderId)) {
    els.folderSelect.value = selectedFolderId;
  } else if (foldersList.length > 0) {
    els.folderSelect.value = items[0].folder_id;
    selectedFolderId = els.folderSelect.value;
  } else {
    els.folderSelect.value = items[0].folder_id;
  }
}

function setStatusUI(state, detail = "") {
  const dict = COPY[currentLang];
  els.statusCard.classList.remove("connected", "closed", "error");
  if (state === "connected") {
    els.statusCard.classList.add("connected");
    els.statusLabel.textContent = dict.statusConnected;
  } else if (state === "ready") {
    els.statusCard.classList.add("closed");
    els.statusLabel.textContent = dict.statusReady;
  } else if (state === "disabled") {
    els.statusCard.classList.add("closed");
    els.statusLabel.textContent = dict.statusDisabled;
  } else if (state === "policy_blocked") {
    els.statusCard.classList.add("error");
    els.statusLabel.textContent = dict.statusPolicyBlocked;
  } else if (state === "host_missing") {
    els.statusCard.classList.add("error");
    els.statusLabel.textContent = dict.statusHostMissing;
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

async function savePrefs() {
  if (!hasChromeExt) return;
  await chrome.storage.local.set({
    uiLang: currentLang,
    ytPrefMode: els.modeSelect.value,
    ytPrefQuality: els.qualitySelect.value,
    ytPrefFolderId: selectedFolderId === PICK_SENTINEL ? "" : selectedFolderId,
    ytButtonEnabled: els.ytToggle.checked,
  });
}

async function loadPrefs() {
  if (!hasChromeExt) return;
  const stored = await chrome.storage.local.get({
    uiLang: "en",
    ytPrefMode: "video",
    ytPrefQuality: "1080",
    ytPrefFolderId: "",
    ytButtonEnabled: true,
  });
  els.modeSelect.value = String(stored.ytPrefMode || "video");
  els.qualitySelect.value = String(stored.ytPrefQuality || "1080");
  selectedFolderId = String(stored.ytPrefFolderId || "");
  els.ytToggle.checked = stored.ytButtonEnabled !== false;
  applyLanguage(stored.uiLang === "ar" ? "ar" : "en");
}

async function refreshStatus() {
  const dict = COPY[currentLang];
  setStatusUI("checking", "");
  const res = await getNativeStatus({ sendNative, browser: detectBrowserName(), lang: currentLang });
  if (res.ok) {
    foldersList = res.folders || [];
    renderFolders();
    if (res.status === "connected") {
      setStatusUI("connected", `v${res.appVersion || ""} · ${dict.queueCount} ${res.activeCount}`);
    } else if (res.status === "disabled") {
      setStatusUI("disabled", dict.outcomeDisabled);
    } else {
      setStatusUI("ready", "");
    }
  } else {
    setStatusUI(res.status || "error", res.detail || "");
  }
}

async function handlePickFolder() {
  const dict = COPY[currentLang];
  const prev = selectedFolderId || "default";
  els.folderSelect.disabled = true;
  try {
    const res = await pickFolderViaPort({
      openPort: () => chrome.runtime.connectNative(NATIVE_HOST_NAME),
      browser: detectBrowserName(),
      lang: currentLang,
    });
    if (res.ok && !res.cancelled && res.folder?.folder_id) {
      const existing = foldersList.find((f) => f.folder_id === res.folder.folder_id);
      if (!existing) {
        foldersList = [
          ...foldersList.filter((f) => f.kind === "default"),
          res.folder,
          ...foldersList.filter((f) => f.kind !== "default"),
        ];
      }
      selectedFolderId = res.folder.folder_id;
      renderFolders();
      await savePrefs();
      showOutcome("ok", `${dict.folderSaved} ${res.folder.label}`);
    } else if (res.ok && res.cancelled) {
      selectedFolderId = prev;
      renderFolders();
    } else {
      selectedFolderId = prev;
      renderFolders();
      const msg = res.code === "picker_busy"
        ? dict.outcomePickerBusy
        : res.detail || dict.folderPickFailed;
      showOutcome("err", msg);
    }
  } finally {
    els.folderSelect.disabled = false;
  }
}

async function handleSend() {
  const dict = COPY[currentLang];
  const url = els.urlInput.value.trim();
  const mode = els.modeSelect.value;
  const quality = els.qualitySelect.value;
  const folderId = selectedFolderId && selectedFolderId !== PICK_SENTINEL ? selectedFolderId : "";

  els.btnSend.disabled = true;
  try {
    const result = await enqueueViaNative({
      sendNative,
      url,
      mode,
      quality,
      folderId,
      openPreviewOnly: mode === "preview",
      browser: detectBrowserName(),
      lang: currentLang,
      recentMap,
    });
    if (result.outcome === "confirmed") {
      showOutcome("ok", `${dict.outcomeConfirmed}${result.taskId ? ` (#${result.taskId})` : ""}`);
      await refreshStatus();
    } else if (result.outcome === "opened_preview") {
      showOutcome("ok", dict.outcomePreview);
    } else if (result.outcome === "duplicate" || result.outcome === "duplicate_suppressed") {
      showOutcome("warn", `${dict.outcomeDuplicate}${result.existingTaskId ? ` (#${result.existingTaskId})` : ""}`);
    } else if (result.outcome === "extension_disabled") {
      showOutcome("err", dict.outcomeDisabled);
    } else if (result.outcome === "folder_unavailable") {
      showOutcome("err", dict.outcomeFolderUnavailable);
    } else if (result.outcome === "policy_blocked") {
      showOutcome("err", dict.outcomePolicyBlocked);
    } else if (result.outcome === "host_missing") {
      showOutcome("err", dict.outcomeHostMissing);
    } else if (result.outcome === "invalid_url") {
      showOutcome("err", dict.outcomeInvalidUrl);
    } else {
      showOutcome("err", `${dict.outcomeError} ${result.detail || ""}`.trim());
    }
  } finally {
    els.btnSend.disabled = false;
  }
}

async function init() {
  els.langAr.addEventListener("click", async () => {
    applyLanguage("ar");
    await savePrefs();
    await refreshStatus();
  });
  els.langEn.addEventListener("click", async () => {
    applyLanguage("en");
    await savePrefs();
    await refreshStatus();
  });
  els.btnRefresh.addEventListener("click", () => void refreshStatus());
  els.modeSelect.addEventListener("change", () => void savePrefs());
  els.qualitySelect.addEventListener("change", () => void savePrefs());
  els.ytToggle.addEventListener("change", () => void savePrefs());
  els.folderSelect.addEventListener("change", () => {
    if (els.folderSelect.value === PICK_SENTINEL) {
      void handlePickFolder();
      return;
    }
    selectedFolderId = els.folderSelect.value;
    void savePrefs();
  });
  els.btnSend.addEventListener("click", () => void handleSend());

  await loadPrefs();
  if (hasChromeExt) {
    const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
    if (tab?.url && /^https?:\/\//i.test(tab.url)) {
      els.urlInput.value = tab.url;
    }
  }
  await refreshStatus();
}

void init();
