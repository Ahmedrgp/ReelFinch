import {
  NATIVE_HOST_NAME,
  enqueueViaNative,
  getNativeStatus,
  normalizeQualityChoice,
  openAppViaNative,
  parseYouTubeTabInfo,
  pickFolderViaPort,
} from "./bridge-client.js";

const POLL_INTERVAL_MS = 2000;

const COPY = {
  en: {
    urlLabel: "Link",
    modeLabel: "Format",
    modeVideo: "Video MP4",
    modeAudio: "Audio MP3",
    scopeLabel: "Scope",
    scopeVideo: "This video",
    scopePlaylist: "Playlist",
    playlistDetected: "Playlist",
    qualityLabel: "Quality",
    qualityBest: "Best",
    folderLabel: "Download folder",
    defaultFolder: "Default folder",
    sendBtn: "Download",
    previewBtn: "Preview in app",
    ytButtonToggle: "Show ReelFinch button on YouTube",
    openApp: "Open ReelFinch",
    refresh: "Refresh connection",
    browseFolder: "Browse folder",
    editLink: "Edit link",
    switchLang: "Switch to Arabic",
    langBtnText: "AR",
    statusConnected: "Connected",
    statusReady: "Ready",
    statusDisabled: "Turned off",
    statusPolicyBlocked: "Blocked",
    statusHostMissing: "Not linked",
    statusError: "Error",
    statusChecking: "Checking",
    activeDownloads: "Active downloads",
    viewQueue: "View queue",
    taskQueued: "Queued",
    taskMerging: "Merging",
    taskExtracting: "Preparing",
    outcomeConfirmed: "Added to queue",
    outcomePreview: "Opened in preview",
    outcomeDuplicate: "Already in queue",
    outcomeDisabled: "Turn on browser extension access in ReelFinch Settings.",
    outcomeFolderUnavailable: "Selected folder is missing or disconnected.",
    outcomePickerBusy: "A folder dialog is already open.",
    outcomePolicyBlocked: "Browser policy blocked the connection to ReelFinch.",
    outcomeHostMissing: "Open ReelFinch Settings and connect browsers.",
    outcomeInvalidUrl: "Enter a valid http:// or https:// media link.",
    outcomeError: "Could not send link.",
    folderSaved: "Folder updated:",
    folderPickFailed: "Could not open folder dialog.",
    openAppFailed: "Could not open ReelFinch.",
    youtubeFallbackTitle: "YouTube video",
  },
  ar: {
    urlLabel: "الرابط",
    modeLabel: "الصيغة",
    modeVideo: "فيديو MP4",
    modeAudio: "صوت MP3",
    scopeLabel: "النطاق",
    scopeVideo: "هذا الفيديو",
    scopePlaylist: "القائمة",
    playlistDetected: "قائمة تشغيل",
    qualityLabel: "الجودة",
    qualityBest: "الأفضل",
    folderLabel: "مجلد التنزيل",
    defaultFolder: "المجلد الافتراضي",
    sendBtn: "تنزيل",
    previewBtn: "معاينة في التطبيق",
    ytButtonToggle: "إظهار زر ReelFinch على YouTube",
    openApp: "فتح ReelFinch",
    refresh: "تحديث الاتصال",
    browseFolder: "اختيار مجلد",
    editLink: "تعديل الرابط",
    switchLang: "التبديل إلى الإنجليزية",
    langBtnText: "EN",
    statusConnected: "متصل",
    statusReady: "جاهز",
    statusDisabled: "متوقف",
    statusPolicyBlocked: "محظور",
    statusHostMissing: "غير مرتبط",
    statusError: "خطأ",
    statusChecking: "فحص",
    activeDownloads: "التنزيلات الجارية",
    viewQueue: "عرض الطابور",
    taskQueued: "في الانتظار",
    taskMerging: "جارٍ الدمج",
    taskExtracting: "جارٍ التحضير",
    outcomeConfirmed: "تمت الإضافة للطابور",
    outcomePreview: "تم الفتح في المعاينة",
    outcomeDuplicate: "موجود في الطابور",
    outcomeDisabled: "فعّل إضافة المتصفح من إعدادات ReelFinch.",
    outcomeFolderUnavailable: "المجلد المختار غير موجود أو تم فصله.",
    outcomePickerBusy: "نافذة اختيار المجلد مفتوحة بالفعل.",
    outcomePolicyBlocked: "منعت سياسة المتصفح الاتصال بـ ReelFinch.",
    outcomeHostMissing: "افتح إعدادات ReelFinch واضغط ربط المتصفحات.",
    outcomeInvalidUrl: "أدخل رابط http:// أو https:// صالحا.",
    outcomeError: "تعذر إرسال الرابط.",
    folderSaved: "تم حفظ المجلد:",
    folderPickFailed: "تعذر فتح نافذة اختيار المجلد.",
    openAppFailed: "تعذر فتح ReelFinch.",
    youtubeFallbackTitle: "فيديو YouTube",
  },
};

const hasChromeExt = typeof globalThis.chrome !== "undefined" && Boolean(globalThis.chrome?.runtime?.id);

let currentLang = "en";
let currentTheme = "dark";
let selectedMode = "video";
let selectedScope = "single";
let selectedQuality = "1080";
let selectedFolderId = "";
let foldersList = [];
let activeTasks = [];
let activeTabYtInfo = null;
let activeTabTitle = "";
let editingUrl = false;
let userToggledLang = false;
let userPickedQuality = false;
let lastSyncedAppQuality = "";
let pollTimer = null;
let pollInFlight = false;
const recentMap = {};

const els = {
  langToggle: document.getElementById("ext-lang-toggle"),
  btnOpenApp: document.getElementById("ext-btn-open-app"),
  btnRefresh: document.getElementById("ext-btn-refresh"),
  statusPill: document.getElementById("ext-status-pill"),
  statusLabel: document.getElementById("ext-status-label"),
  statusAlert: document.getElementById("ext-status-alert"),
  ytCard: document.getElementById("ext-yt-card"),
  ytThumb: document.getElementById("ext-yt-thumb"),
  ytThumbFallback: document.getElementById("ext-yt-thumb-fallback"),
  ytTitle: document.getElementById("ext-yt-title"),
  ytPlaylistBadge: document.getElementById("ext-yt-playlist-badge"),
  btnEditLink: document.getElementById("ext-btn-edit-link"),
  urlWrap: document.getElementById("ext-url-wrap"),
  urlInput: document.getElementById("ext-url-input"),
  modeThumb: document.getElementById("ext-mode-thumb"),
  modeVideo: document.getElementById("ext-mode-video"),
  modeAudio: document.getElementById("ext-mode-audio"),
  scopeWrap: document.getElementById("ext-scope-wrap"),
  scopeThumb: document.getElementById("ext-scope-thumb"),
  scopeSingle: document.getElementById("ext-scope-single"),
  scopePlaylist: document.getElementById("ext-scope-playlist"),
  qualityWrap: document.getElementById("ext-quality-wrap"),
  qualityButtons: Array.from(document.querySelectorAll("[data-quality]")),
  folderSelect: document.getElementById("ext-folder-select"),
  btnBrowseFolder: document.getElementById("ext-btn-browse-folder"),
  btnSend: document.getElementById("ext-btn-send"),
  btnPreview: document.getElementById("ext-btn-preview"),
  outcome: document.getElementById("ext-outcome"),
  outcomeText: document.getElementById("ext-outcome-text"),
  outcomeQueueBtn: document.getElementById("ext-outcome-queue-btn"),
  miniQueue: document.getElementById("ext-mini-queue"),
  miniQueueCount: document.getElementById("ext-mini-queue-count"),
  miniQueueList: document.getElementById("ext-mini-queue-list"),
  btnViewQueue: document.getElementById("ext-btn-view-queue"),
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

function formatSpeed(bps) {
  if (!bps || bps <= 0) return "";
  if (bps >= 1024 * 1024) {
    return `${(bps / (1024 * 1024)).toFixed(1)} MB/s`;
  }
  return `${Math.round(bps / 1024)} KB/s`;
}

function formatEta(secs) {
  if (secs === null || secs === undefined || !Number.isFinite(secs) || secs < 0) return "";
  const s = Math.round(secs);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const rem = s % 60;
  if (h > 0) return `${h}:${String(m).padStart(2, "0")}:${String(rem).padStart(2, "0")}`;
  return `${m}:${String(rem).padStart(2, "0")}`;
}

function applyTheme(theme) {
  currentTheme = theme === "light" ? "light" : "dark";
  document.documentElement.dataset.theme = currentTheme;
}

function updateSegThumb(thumbEl, idx) {
  const shift = currentLang === "ar" ? -idx : idx;
  thumbEl.style.transform = `translateX(${shift * 100}%)`;
}

function syncModeUI() {
  const isAudio = selectedMode === "audio";
  els.modeVideo.classList.toggle("active", !isAudio);
  els.modeVideo.setAttribute("aria-checked", String(!isAudio));
  els.modeAudio.classList.toggle("active", isAudio);
  els.modeAudio.setAttribute("aria-checked", String(isAudio));
  updateSegThumb(els.modeThumb, isAudio ? 1 : 0);

  els.qualityWrap.classList.toggle("is-collapsed", isAudio);
  for (const btn of els.qualityButtons) {
    btn.disabled = isAudio;
  }
}

function syncScopeUI() {
  const activeInfo = parseYouTubeTabInfo(els.urlInput.value.trim()) || activeTabYtInfo;
  const hasList = Boolean(activeInfo && activeInfo.kind === "watch" && activeInfo.listId);
  els.scopeWrap.classList.toggle("hidden", !hasList);
  els.ytPlaylistBadge.classList.toggle("hidden", !(activeTabYtInfo && activeTabYtInfo.listId));

  const isPlaylist = hasList && selectedScope === "playlist";
  els.scopeSingle.classList.toggle("active", !isPlaylist);
  els.scopeSingle.setAttribute("aria-checked", String(!isPlaylist));
  els.scopePlaylist.classList.toggle("active", isPlaylist);
  els.scopePlaylist.setAttribute("aria-checked", String(isPlaylist));
  updateSegThumb(els.scopeThumb, isPlaylist ? 1 : 0);
}

function syncQualityUI() {
  for (const btn of els.qualityButtons) {
    const active = btn.dataset.quality === selectedQuality;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-checked", String(active));
  }
}

function syncYtPreviewUI() {
  const dict = COPY[currentLang];
  if (activeTabYtInfo) {
    els.ytCard.classList.remove("hidden");
    els.ytTitle.textContent = activeTabTitle || dict.youtubeFallbackTitle;
    if (els.ytThumb.getAttribute("src") !== activeTabYtInfo.thumbUrl) {
      els.ytThumbFallback.classList.add("hidden");
      els.ytThumb.classList.remove("hidden");
      els.ytThumb.src = activeTabYtInfo.thumbUrl;
    }
    els.urlWrap.classList.toggle("hidden", !editingUrl);
    els.btnEditLink.setAttribute("aria-expanded", String(editingUrl));
  } else {
    els.ytCard.classList.add("hidden");
    els.urlWrap.classList.remove("hidden");
  }
  syncScopeUI();
}

function applyLanguage(lang) {
  currentLang = lang === "ar" ? "ar" : "en";
  document.documentElement.lang = currentLang;
  document.documentElement.dir = currentLang === "ar" ? "rtl" : "ltr";

  const dict = COPY[currentLang];
  for (const node of document.querySelectorAll("[data-i18n]")) {
    const key = node.getAttribute("data-i18n");
    if (key && dict[key]) {
      node.textContent = dict[key];
    }
  }

  els.langToggle.textContent = dict.langBtnText;
  els.langToggle.setAttribute("aria-label", dict.switchLang);
  els.langToggle.title = dict.switchLang;
  els.btnOpenApp.setAttribute("aria-label", dict.openApp);
  els.btnOpenApp.title = dict.openApp;
  els.btnRefresh.setAttribute("aria-label", dict.refresh);
  els.btnRefresh.title = dict.refresh;
  els.btnBrowseFolder.setAttribute("aria-label", dict.browseFolder);
  els.btnBrowseFolder.title = dict.browseFolder;
  els.btnEditLink.setAttribute("aria-label", dict.editLink);
  els.btnEditLink.title = dict.editLink;

  syncModeUI();
  syncQualityUI();
  syncYtPreviewUI();
  renderFolders();
  renderMiniQueue();
}

function renderFolders() {
  const dict = COPY[currentLang];
  const seen = new Set();
  const items = foldersList.length > 0
    ? foldersList
    : [{ folder_id: "default", label: dict.defaultFolder, kind: "default" }];

  els.folderSelect.innerHTML = "";
  for (const f of items) {
    if (!f?.folder_id || seen.has(f.folder_id)) continue;
    seen.add(f.folder_id);
    const opt = document.createElement("option");
    opt.value = f.folder_id;
    opt.textContent = f.label || dict.defaultFolder;
    els.folderSelect.appendChild(opt);
  }

  if (selectedFolderId && seen.has(selectedFolderId)) {
    els.folderSelect.value = selectedFolderId;
  } else {
    selectedFolderId = items[0].folder_id;
    els.folderSelect.value = selectedFolderId;
  }
}

function setStatusUI(state, detail = "", version = "") {
  const dict = COPY[currentLang];
  els.statusPill.classList.remove("connected", "ready", "disabled", "error", "checking");
  els.statusAlert.classList.add("hidden");
  els.statusAlert.classList.remove("warn");

  if (state === "connected") {
    els.statusPill.classList.add("connected");
    els.statusLabel.textContent = "";
    const statusText = document.createTextNode(dict.statusConnected);
    els.statusLabel.appendChild(statusText);
    if (version) {
      els.statusLabel.appendChild(document.createTextNode(" · "));
      const bdi = document.createElement("bdi");
      bdi.dir = "ltr";
      bdi.textContent = `v${version}`;
      els.statusLabel.appendChild(bdi);
    }
    els.statusPill.title = detail || dict.statusConnected;
  } else if (state === "ready") {
    els.statusPill.classList.add("ready");
    els.statusLabel.textContent = dict.statusReady;
    els.statusPill.title = dict.statusReady;
  } else if (state === "disabled") {
    els.statusPill.classList.add("disabled");
    els.statusLabel.textContent = dict.statusDisabled;
    els.statusAlert.textContent = dict.outcomeDisabled;
    els.statusAlert.classList.add("warn");
    els.statusAlert.classList.remove("hidden");
  } else if (state === "policy_blocked") {
    els.statusPill.classList.add("error");
    els.statusLabel.textContent = dict.statusPolicyBlocked;
    els.statusAlert.textContent = detail || dict.outcomePolicyBlocked;
    els.statusAlert.classList.remove("hidden");
  } else if (state === "host_missing") {
    els.statusPill.classList.add("error");
    els.statusLabel.textContent = dict.statusHostMissing;
    els.statusAlert.textContent = detail || dict.outcomeHostMissing;
    els.statusAlert.classList.remove("hidden");
  } else if (state === "error") {
    els.statusPill.classList.add("error");
    els.statusLabel.textContent = dict.statusError;
    if (detail) {
      els.statusAlert.textContent = detail;
      els.statusAlert.classList.remove("hidden");
    }
  } else {
    els.statusPill.classList.add("checking");
    els.statusLabel.textContent = dict.statusChecking;
  }
}

function showOutcome(kind, text, { showQueueLink = false } = {}) {
  els.outcome.className = `outcome-banner ${kind}`;
  els.outcomeText.textContent = text;
  els.outcomeQueueBtn.classList.toggle("hidden", !showQueueLink);
}

function renderMiniQueue() {
  const dict = COPY[currentLang];
  const list = Array.isArray(activeTasks) ? activeTasks.slice(0, 3) : [];
  if (list.length === 0) {
    els.miniQueue.classList.add("hidden");
    els.miniQueueList.innerHTML = "";
    els.miniQueueCount.textContent = "0";
    return;
  }

  els.miniQueue.classList.remove("hidden");
  els.miniQueueCount.textContent = String(list.length);
  els.miniQueueList.innerHTML = "";

  for (const task of list) {
    const li = document.createElement("li");
    li.className = "mini-queue-item";

    const row = document.createElement("div");
    row.className = "mini-queue-row";

    const name = document.createElement("span");
    name.className = "mini-queue-name";
    name.textContent = task.title || `#${task.id}`;
    name.title = name.textContent;

    const pct = Math.max(0, Math.min(100, Number(task.percent) || 0));
    const right = document.createElement("span");
    right.className = "mini-queue-pct";
    if (task.status === "queued") {
      right.textContent = dict.taskQueued;
    } else if (task.status === "merging") {
      right.textContent = dict.taskMerging;
    } else if (task.status === "extracting") {
      right.textContent = dict.taskExtracting;
    } else {
      right.textContent = `${Math.round(pct)}%`;
    }

    row.appendChild(name);
    row.appendChild(right);
    li.appendChild(row);

    const track = document.createElement("div");
    track.className = "mini-progress-track";
    const fill = document.createElement("div");
    fill.className = "mini-progress-fill";
    fill.style.width = `${task.status === "queued" ? 0 : pct}%`;
    track.appendChild(fill);
    li.appendChild(track);

    const speed = formatSpeed(task.speed_bps);
    const eta = formatEta(task.eta_secs);
    if (speed || eta) {
      const meta = document.createElement("div");
      meta.className = "mini-queue-meta";
      meta.textContent = [speed, eta].filter(Boolean).join(" · ");
      li.appendChild(meta);
    }

    els.miniQueueList.appendChild(li);
  }
}

async function savePrefs() {
  if (!hasChromeExt) return;
  await chrome.storage.local.set({
    uiLang: currentLang,
    appTheme: currentTheme,
    ytPrefMode: selectedMode,
    ytPrefQuality: selectedQuality,
    ytPrefFolderId: selectedFolderId,
    ytButtonEnabled: els.ytToggle.checked,
    lastSyncedAppQuality,
  });
}

async function loadPrefs() {
  if (!hasChromeExt) {
    applyTheme(window.matchMedia?.("(prefers-color-scheme: light)")?.matches ? "light" : "dark");
    applyLanguage("en");
    return;
  }
  const stored = await chrome.storage.local.get({
    uiLang: "en",
    appTheme: "",
    ytPrefMode: "video",
    ytPrefQuality: "1080",
    ytPrefFolderId: "",
    ytButtonEnabled: true,
    lastSyncedAppQuality: "",
  });
  selectedMode = stored.ytPrefMode === "audio" ? "audio" : "video";
  selectedQuality = normalizeQualityChoice(stored.ytPrefQuality) || "1080";
  selectedFolderId = String(stored.ytPrefFolderId || "");
  lastSyncedAppQuality = String(stored.lastSyncedAppQuality || "");
  els.ytToggle.checked = stored.ytButtonEnabled !== false;

  const fallbackTheme = window.matchMedia?.("(prefers-color-scheme: light)")?.matches ? "light" : "dark";
  applyTheme(stored.appTheme === "light" || stored.appTheme === "dark" ? stored.appTheme : fallbackTheme);
  applyLanguage(stored.uiLang === "ar" ? "ar" : "en");
}

async function refreshStatus({ silent = false } = {}) {
  if (pollInFlight) return;
  pollInFlight = true;
  if (!silent) {
    setStatusUI("checking");
  }
  try {
    const res = await getNativeStatus({ sendNative, browser: detectBrowserName(), lang: currentLang });
    if (res.ok) {
      let prefsDirty = false;
      if (res.appRunning && (res.theme === "dark" || res.theme === "light") && res.theme !== currentTheme) {
        applyTheme(res.theme);
        prefsDirty = true;
      }
      if (
        res.appRunning &&
        !userToggledLang &&
        (res.appLang === "ar" || res.appLang === "en") &&
        res.appLang !== currentLang
      ) {
        applyLanguage(res.appLang);
        prefsDirty = true;
      }
      if (res.appRunning && !userPickedQuality && res.defaultQuality) {
        const mapped = normalizeQualityChoice(res.defaultQuality);
        if (mapped && res.defaultQuality !== lastSyncedAppQuality) {
          lastSyncedAppQuality = res.defaultQuality;
          if (selectedQuality !== mapped) {
            selectedQuality = mapped;
            syncQualityUI();
          }
          prefsDirty = true;
        }
      }
      if (prefsDirty) {
        void savePrefs();
      }

      foldersList = res.folders || [];
      renderFolders();
      activeTasks = res.activeTasks || [];
      renderMiniQueue();

      if (res.status === "connected") {
        setStatusUI("connected", "", res.appVersion || "");
      } else if (res.status === "disabled") {
        setStatusUI("disabled");
      } else {
        setStatusUI("ready");
      }
    } else {
      activeTasks = [];
      renderMiniQueue();
      setStatusUI(res.status || "error", res.detail || "");
    }
  } finally {
    pollInFlight = false;
  }
}

function startPolling() {
  stopPolling();
  pollTimer = window.setInterval(() => {
    if (!document.hidden) {
      void refreshStatus({ silent: true });
    }
  }, POLL_INTERVAL_MS);
}

function stopPolling() {
  if (pollTimer !== null) {
    window.clearInterval(pollTimer);
    pollTimer = null;
  }
}

async function handleOpenApp(tab = "") {
  const dict = COPY[currentLang];
  const res = await openAppViaNative({
    sendNative,
    tab,
    browser: detectBrowserName(),
    lang: currentLang,
  });
  if (!res.ok) {
    showOutcome("err", res.detail || dict.openAppFailed);
  }
}

async function handlePickFolder() {
  const dict = COPY[currentLang];
  const prev = selectedFolderId || "default";
  els.btnBrowseFolder.disabled = true;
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
    els.btnBrowseFolder.disabled = false;
    els.folderSelect.disabled = false;
  }
}

function resolveTargetUrl() {
  const raw = els.urlInput.value.trim();
  const parsed = parseYouTubeTabInfo(raw);
  if (parsed && parsed.kind === "watch" && parsed.listId) {
    return selectedScope === "playlist" ? parsed.playlistUrl : parsed.videoUrl;
  }
  return raw;
}

async function handleSend({ previewOnly = false } = {}) {
  const dict = COPY[currentLang];
  const url = resolveTargetUrl();
  const parsed = parseYouTubeTabInfo(url);
  const scope = parsed && parsed.kind === "watch" && parsed.listId && selectedScope === "playlist"
    ? "playlist"
    : "single";
  const mode = previewOnly ? "preview" : selectedMode;
  const quality = selectedQuality;
  const folderId = previewOnly ? "" : selectedFolderId;

  const titleToSend =
    activeTabYtInfo && (url === activeTabYtInfo.videoUrl || url === activeTabYtInfo.playlistUrl)
      ? activeTabTitle
      : "";
  els.btnSend.disabled = true;
  els.btnPreview.disabled = true;
  try {
    const result = await enqueueViaNative({
      sendNative,
      url,
      mode,
      quality,
      title: titleToSend,
      folderId,
      scope,
      openPreviewOnly: previewOnly,
      browser: detectBrowserName(),
      lang: currentLang,
      recentMap,
    });
    if (result.outcome === "confirmed") {
      showOutcome(
        "ok",
        `${dict.outcomeConfirmed}${result.taskId ? ` (#${result.taskId})` : ""}`,
        { showQueueLink: true }
      );
      await refreshStatus({ silent: true });
    } else if (result.outcome === "opened_preview") {
      showOutcome("ok", dict.outcomePreview);
    } else if (result.outcome === "duplicate" || result.outcome === "duplicate_suppressed") {
      showOutcome(
        "warn",
        `${dict.outcomeDuplicate}${result.existingTaskId ? ` (#${result.existingTaskId})` : ""}`,
        { showQueueLink: true }
      );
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
      showOutcome("err", result.detail || dict.outcomeError);
    }
  } finally {
    els.btnSend.disabled = false;
    els.btnPreview.disabled = false;
  }
}

async function init() {
  els.ytThumb.addEventListener("error", () => {
    els.ytThumb.classList.add("hidden");
    els.ytThumbFallback.classList.remove("hidden");
  });

  els.langToggle.addEventListener("click", async () => {
    userToggledLang = true;
    applyLanguage(currentLang === "ar" ? "en" : "ar");
    await savePrefs();
    await refreshStatus({ silent: true });
  });

  els.btnOpenApp.addEventListener("click", () => void handleOpenApp(""));
  els.btnViewQueue.addEventListener("click", () => void handleOpenApp("queue"));
  els.outcomeQueueBtn.addEventListener("click", () => void handleOpenApp("queue"));
  els.btnRefresh.addEventListener("click", () => void refreshStatus());

  els.btnEditLink.addEventListener("click", () => {
    editingUrl = !editingUrl;
    els.urlWrap.classList.toggle("hidden", !editingUrl);
    els.btnEditLink.setAttribute("aria-expanded", String(editingUrl));
    if (editingUrl) {
      els.urlInput.focus();
      els.urlInput.select();
    }
  });

  els.urlInput.addEventListener("input", () => syncScopeUI());

  els.modeVideo.addEventListener("click", () => {
    selectedMode = "video";
    syncModeUI();
    void savePrefs();
  });
  els.modeAudio.addEventListener("click", () => {
    selectedMode = "audio";
    syncModeUI();
    void savePrefs();
  });

  els.scopeSingle.addEventListener("click", () => {
    selectedScope = "single";
    syncScopeUI();
  });
  els.scopePlaylist.addEventListener("click", () => {
    selectedScope = "playlist";
    syncScopeUI();
  });

  for (const btn of els.qualityButtons) {
    btn.addEventListener("click", () => {
      if (btn.disabled) return;
      userPickedQuality = true;
      selectedQuality = btn.dataset.quality || "1080";
      syncQualityUI();
      void savePrefs();
    });
  }

  els.folderSelect.addEventListener("change", () => {
    selectedFolderId = els.folderSelect.value;
    void savePrefs();
  });
  els.btnBrowseFolder.addEventListener("click", () => void handlePickFolder());
  els.ytToggle.addEventListener("change", () => void savePrefs());
  els.btnSend.addEventListener("click", () => void handleSend({ previewOnly: false }));
  els.btnPreview.addEventListener("click", () => void handleSend({ previewOnly: true }));

  window.addEventListener("pagehide", stopPolling);
  window.addEventListener("beforeunload", stopPolling);
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) {
      stopPolling();
    } else {
      void refreshStatus({ silent: true });
      startPolling();
    }
  });

  await loadPrefs();
  if (hasChromeExt && chrome.tabs?.query) {
    try {
      const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
      if (tab?.url && /^https?:\/\//i.test(tab.url)) {
        els.urlInput.value = tab.url;
        const yt = parseYouTubeTabInfo(tab.url);
        if (yt) {
          activeTabYtInfo = yt;
          activeTabTitle = String(tab.title || "")
            .replace(/^\(\d+\)\s*/, "")
            .replace(/ - YouTube$/i, "")
            .trim();
        }
      }
    } catch {
      // ignore tab query failure
    }
  }
  syncYtPreviewUI();
  await refreshStatus();
  startPolling();
}

void init();
