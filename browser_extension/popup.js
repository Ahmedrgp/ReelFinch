import {
  NATIVE_HOST_NAME,
  classifyMediaUrl,
  enqueueViaNative,
  evaluateUrlEligibility,
  formatCompactBytes,
  getNativeStatus,
  isKnownNonMediaPage,
  normalizeQualityChoice,
  openAppViaNative,
  parseYouTubeTabInfo,
  partitionQualityChips,
  pickFolderViaPort,
  pickQualityChoice,
  validateTargetUrl,
} from "./bridge-client.js";

const DEBOUNCE_INPUT_MS = 300;
const PROBE_DEADLINE_MS = 14000;
const BACKOFF_STEPS_MS = [6000, 12000, 24000, 45000];
const ACTIVE_REFRESH_MS = 3000;

const COPY = {
  en: {
    urlLabel: "Video or playlist link",
    pasteBtn: "Paste",
    pasteHintCtrlV: "Press Ctrl+V to paste the link.",
    checkingLink: "Checking link...",
    noMediaFound: "No playable video or audio found at this link.",
    nonMediaPage: "This page is not a supported video or audio link.",
    probeUnavailableManual: "Could not inspect sizes. You can preview in app.",
    previewOnlyHint: "This link cannot be confirmed here. Open it in preview to check.",
    modeLabel: "Format",
    modeVideo: "Video MP4",
    modeAudio: "Audio MP3",
    scopeLabel: "Scope",
    scopeVideo: "This video",
    scopePlaylist: "Playlist",
    playlistDetected: "Playlist",
    qualityLabel: "Quality",
    qualityPrefLabel: "Preferred quality",
    qualityBest: "Best",
    estimatedSize: "Estimated size",
    moreQualities: "More qualities",
    folderLabel: "Download folder",
    defaultFolder: "Default folder",
    sendBtn: "Download",
    previewBtn: "Preview in app",
    ytButtonToggle: "Show ReelFinch button on YouTube",
    openApp: "Open ReelFinch",
    refresh: "Refresh connection",
    browseFolder: "Browse folder",
    switchLang: "Switch to Arabic",
    langBtnText: "AR",
    activeDownloads: "Active downloads",
    viewQueue: "View queue",
    taskQueued: "Queued",
    taskMerging: "Merging",
    taskExtracting: "Preparing",
    outcomeConfirmed: "Added to queue",
    outcomePreview: "Opened in preview",
    outcomeDuplicate: "Already in queue",
    outcomeDisabled: "Enable browser access in ReelFinch Settings.",
    outcomeFolderUnavailable: "Selected folder is missing or disconnected.",
    outcomePickerBusy: "A folder dialog is already open.",
    outcomePolicyBlocked: "Browser policy blocked the connection to ReelFinch.",
    outcomeHostMissing: "Open ReelFinch to connect the extension.",
    outcomeInvalidUrl: "Enter one valid http:// or https:// video link.",
    outcomeError: "Could not send link.",
    folderSaved: "Folder updated:",
    folderPickFailed: "Could not open folder dialog.",
    openAppFailed: "Could not open ReelFinch.",
    youtubeFallbackTitle: "YouTube video",
  },
  ar: {
    urlLabel: "رابط فيديو أو قائمة تشغيل",
    pasteBtn: "لصق",
    pasteHintCtrlV: "اضغط على Ctrl+V للصق الرابط.",
    checkingLink: "جارٍ فحص الرابط...",
    noMediaFound: "لم يتم العثور على فيديو أو صوت قابل للتنزيل في هذا الرابط.",
    nonMediaPage: "هذه الصفحة ليست رابط فيديو أو صوت مدعوما.",
    probeUnavailableManual: "تعذر فحص الأحجام. يمكنك المعاينة داخل التطبيق.",
    previewOnlyHint: "تعذر التأكد من هذا الرابط هنا. افتحه في المعاينة للتحقق.",
    modeLabel: "الصيغة",
    modeVideo: "فيديو MP4",
    modeAudio: "صوت MP3",
    scopeLabel: "النطاق",
    scopeVideo: "هذا الفيديو",
    scopePlaylist: "القائمة",
    playlistDetected: "قائمة تشغيل",
    qualityLabel: "الجودة",
    qualityPrefLabel: "الجودة المفضلة",
    qualityBest: "الأفضل",
    estimatedSize: "الحجم التقديري",
    moreQualities: "جودات أخرى",
    folderLabel: "مجلد التنزيل",
    defaultFolder: "المجلد الافتراضي",
    sendBtn: "تنزيل",
    previewBtn: "معاينة في التطبيق",
    ytButtonToggle: "إظهار زر ReelFinch على YouTube",
    openApp: "فتح ReelFinch",
    refresh: "تحديث الاتصال",
    browseFolder: "اختيار مجلد",
    switchLang: "التبديل إلى الإنجليزية",
    langBtnText: "EN",
    activeDownloads: "التنزيلات الجارية",
    viewQueue: "عرض الطابور",
    taskQueued: "في الانتظار",
    taskMerging: "جارٍ الدمج",
    taskExtracting: "جارٍ التحضير",
    outcomeConfirmed: "تمت الإضافة للطابور",
    outcomePreview: "تم الفتح في المعاينة",
    outcomeDuplicate: "موجود في الطابور",
    outcomeDisabled: "فعّل الوصول من المتصفح في إعدادات ReelFinch.",
    outcomeFolderUnavailable: "المجلد المختار غير موجود أو تم فصله.",
    outcomePickerBusy: "نافذة اختيار المجلد مفتوحة بالفعل.",
    outcomePolicyBlocked: "منعت سياسة المتصفح الاتصال بـ ReelFinch.",
    outcomeHostMissing: "افتح ReelFinch لربط الإضافة.",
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
let mediaControlsVisible = false;
let canDownloadCurrent = false;
let canPreviewCurrent = false;
let audioOnlyLock = false;
let userEditedInput = false;
let userToggledLang = false;
let userPickedQuality = false;
let userPickedQualityForUrl = "";
let lastSyncedAppQuality = "";
let hostStatusState = "unknown";
let hostStatusDetail = "";
let appIsRunning = false;
let sending = false;
let pickerBusy = false;

let probeGeneration = 0;
let probeState = "idle"; // "idle" | "loading" | "settled" | "fallback"
let probeResult = null;
let qualityOverflowOpen = false;
let inputDebounceTimer = null;
let refreshTimer = null;
let refreshInFlight = false;
let idleBackoffIndex = 0;
const recentMap = {};

const els = {
  langToggle: document.getElementById("ext-lang-toggle"),
  btnOpenApp: document.getElementById("ext-btn-open-app"),
  btnRefresh: document.getElementById("ext-btn-refresh"),
  statusAlert: document.getElementById("ext-status-alert"),
  ytCard: document.getElementById("ext-yt-card"),
  ytThumb: document.getElementById("ext-yt-thumb"),
  ytThumbFallback: document.getElementById("ext-yt-thumb-fallback"),
  ytTitle: document.getElementById("ext-yt-title"),
  ytPlaylistBadge: document.getElementById("ext-yt-playlist-badge"),
  urlInput: document.getElementById("ext-url-input"),
  btnPaste: document.getElementById("ext-btn-paste"),
  urlHint: document.getElementById("ext-url-hint"),
  mediaControls: document.getElementById("ext-media-controls"),
  modeField: document.getElementById("ext-mode-field"),
  modeThumb: document.getElementById("ext-mode-thumb"),
  modeVideo: document.getElementById("ext-mode-video"),
  modeAudio: document.getElementById("ext-mode-audio"),
  scopeWrap: document.getElementById("ext-scope-wrap"),
  scopeThumb: document.getElementById("ext-scope-thumb"),
  scopeSingle: document.getElementById("ext-scope-single"),
  scopePlaylist: document.getElementById("ext-scope-playlist"),
  qualityWrap: document.getElementById("ext-quality-wrap"),
  qualityLabel: document.getElementById("ext-quality-label"),
  qualityNote: document.getElementById("ext-quality-note"),
  qualityPills: document.getElementById("ext-quality-pills"),
  qualityOverflow: document.getElementById("ext-quality-overflow"),
  folderField: document.getElementById("ext-folder-field"),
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

function clearBadgeOnPopupOpen() {
  if (!hasChromeExt) return;
  try {
    void chrome.action?.setBadgeText?.({ text: "" });
  } catch {
    // ignore
  }
  try {
    if (chrome.tabs?.query) {
      chrome.tabs.query({ active: true, currentWindow: true }, (tabs) => {
        const tabId = tabs?.[0]?.id;
        if (typeof tabId === "number") {
          try {
            void chrome.action?.setBadgeText?.({ text: "", tabId });
          } catch {
            // ignore
          }
        }
        try {
          chrome.runtime.sendMessage({ type: "RF_CLEAR_BADGE", tabId: typeof tabId === "number" ? tabId : null }, () => {
            void chrome.runtime.lastError;
          });
        } catch {
          // ignore
        }
      });
    } else {
      chrome.runtime.sendMessage({ type: "RF_CLEAR_BADGE" }, () => {
        void chrome.runtime.lastError;
      });
    }
  } catch {
    // ignore
  }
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

function sendProbeMessage({ url, scope, requestId }) {
  return new Promise((resolve) => {
    if (!hasChromeExt || !chrome.runtime?.sendMessage) {
      resolve({ ok: false, requestId, errorCode: "probe_unavailable", appRunning: false });
      return;
    }
    let settled = false;
    const timer = window.setTimeout(() => {
      if (!settled) {
        settled = true;
        resolve({ ok: false, requestId, errorCode: "probe_timeout", appRunning: true });
      }
    }, PROBE_DEADLINE_MS);
    try {
      chrome.runtime.sendMessage({ type: "RF_PROBE", url, scope, requestId }, (res) => {
        if (settled) return;
        settled = true;
        window.clearTimeout(timer);
        if (chrome.runtime.lastError || !res) {
          resolve({ ok: false, requestId, errorCode: "probe_unavailable", appRunning: false });
          return;
        }
        resolve(res);
      });
    } catch {
      if (!settled) {
        settled = true;
        window.clearTimeout(timer);
        resolve({ ok: false, requestId, errorCode: "probe_unavailable", appRunning: false });
      }
    }
  });
}

function formatSpeed(bps) {
  if (!bps || bps <= 0) return "";
  if (bps >= 1024 * 1024) return `${(bps / (1024 * 1024)).toFixed(1)} MB/s`;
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

function setUrlHint(text = "", { isError = false } = {}) {
  if (!text) {
    els.urlHint.textContent = "";
    els.urlHint.classList.add("hidden");
    els.urlHint.classList.remove("is-error");
    return;
  }
  els.urlHint.textContent = text;
  els.urlHint.classList.toggle("is-error", isError);
  els.urlHint.classList.remove("hidden");
}

function clearOutcome() {
  els.outcome.className = "outcome-banner hidden";
  els.outcomeText.textContent = "";
  els.outcomeQueueBtn.classList.add("hidden");
}

function showOutcome(kind, text, { showQueueLink = false } = {}) {
  els.outcome.className = `outcome-banner ${kind}`;
  els.outcomeText.textContent = text;
  els.outcomeQueueBtn.classList.toggle("hidden", !showQueueLink);
}

function updateSegThumb(thumbEl, idx) {
  const shift = currentLang === "ar" ? -idx : idx;
  thumbEl.style.transform = `translateX(${shift * 100}%)`;
}

function resolveCurrentActionTarget() {
  const raw = els.urlInput.value.trim();
  if (!raw) return null;
  const elig = evaluateUrlEligibility(raw);
  if (!elig.syntaxValid) return null;
  const cls = elig.cls;
  if (cls && (cls.kind === "clear" || cls.kind === "ambiguous")) {
    if (cls.ytInfo && cls.ytInfo.kind === "watch" && cls.ytInfo.listId) {
      const scope = selectedScope === "playlist" ? "playlist" : "single";
      return {
        url: scope === "playlist" ? cls.ytInfo.playlistUrl : cls.ytInfo.videoUrl,
        scope,
        mode: audioOnlyLock ? "audio" : selectedMode,
        quality: audioOnlyLock || selectedMode === "audio" ? "mp3" : selectedQuality,
        folderId: selectedFolderId,
        cls,
        canDownload: elig.canDownload,
        canPreview: elig.canPreview,
      };
    }
    const scope = cls.isPlaylistOnly ? "playlist" : "single";
    return {
      url: cls.canonicalUrl,
      scope,
      mode: audioOnlyLock ? "audio" : selectedMode,
      quality: audioOnlyLock || selectedMode === "audio" ? "mp3" : selectedQuality,
      folderId: selectedFolderId,
      cls,
      canDownload: elig.canDownload,
      canPreview: elig.canPreview,
    };
  }
  if (!elig.knownNonMedia) {
    return {
      url: elig.url,
      scope: "single",
      mode: audioOnlyLock ? "audio" : selectedMode,
      quality: audioOnlyLock || selectedMode === "audio" ? "mp3" : selectedQuality,
      folderId: selectedFolderId,
      cls: null,
      canDownload: false,
      canPreview: true,
    };
  }
  return null;
}

function isHostBlocked() {
  return (
    hostStatusState === "disabled" ||
    hostStatusState === "policy_blocked" ||
    hostStatusState === "host_missing"
  );
}

function setVisibility(node, visible) {
  if (!node) return;
  node.classList.toggle("hidden", !visible);
  node.hidden = !visible;
}

function syncControlsEnabledState() {
  const showAny = mediaControlsVisible && (canDownloadCurrent || canPreviewCurrent);
  const showDownload = mediaControlsVisible && canDownloadCurrent;
  const showPreview = mediaControlsVisible && canPreviewCurrent;

  setVisibility(els.mediaControls, showAny);
  setVisibility(els.modeField, showDownload);
  setVisibility(els.qualityWrap, showDownload);
  setVisibility(els.folderField, showDownload);
  setVisibility(els.btnSend, showDownload);
  setVisibility(els.btnPreview, showAny);
  els.btnPreview?.parentElement?.classList?.toggle("preview-only", showPreview && !showDownload);

  const blocked = isHostBlocked();
  const dlDisabled = !showDownload;

  els.modeVideo.disabled = dlDisabled || audioOnlyLock;
  els.modeAudio.disabled = dlDisabled;

  const raw = els.urlInput.value.trim();
  const yt = parseYouTubeTabInfo(raw);
  const hasListSwitch = Boolean(showDownload && yt && yt.kind === "watch" && yt.listId);
  setVisibility(els.scopeWrap, hasListSwitch);
  els.scopeSingle.disabled = !hasListSwitch;
  els.scopePlaylist.disabled = !hasListSwitch;

  els.folderSelect.disabled = dlDisabled || pickerBusy;
  els.btnBrowseFolder.disabled = dlDisabled || pickerBusy || blocked;
  els.btnSend.disabled = dlDisabled || sending || blocked;
  els.btnPreview.disabled = !showPreview || sending || blocked;

  for (const btn of els.qualityPills.querySelectorAll("button")) {
    btn.disabled = dlDisabled;
  }
  for (const btn of els.qualityOverflow.querySelectorAll("button")) {
    btn.disabled = dlDisabled;
  }
}

function setMediaControlsVisible(visible, { canDownload = visible, canPreview = visible } = {}) {
  mediaControlsVisible = Boolean(visible && (canDownload || canPreview));
  canDownloadCurrent = Boolean(mediaControlsVisible && canDownload);
  canPreviewCurrent = Boolean(mediaControlsVisible && canPreview);
  if (!canDownloadCurrent) {
    audioOnlyLock = false;
    qualityOverflowOpen = false;
  }
  syncModeUI();
  syncScopeUI();
  renderQualityChips();
  syncControlsEnabledState();
}

function syncModeUI() {
  if (audioOnlyLock) {
    selectedMode = "audio";
  }
  const isAudio = selectedMode === "audio";
  els.modeVideo.classList.toggle("active", !isAudio);
  els.modeVideo.setAttribute("aria-checked", String(!isAudio));
  els.modeAudio.classList.toggle("active", isAudio);
  els.modeAudio.setAttribute("aria-checked", String(isAudio));
  updateSegThumb(els.modeThumb, isAudio ? 1 : 0);
}

function syncScopeUI() {
  const yt = parseYouTubeTabInfo(els.urlInput.value.trim());
  const hasList = Boolean(mediaControlsVisible && canDownloadCurrent && yt && yt.kind === "watch" && yt.listId);
  setVisibility(els.scopeWrap, hasList);
  els.ytPlaylistBadge.classList.toggle("hidden", !(activeTabYtInfo && activeTabYtInfo.listId));

  const isPlaylist = hasList && selectedScope === "playlist";
  els.scopeSingle.classList.toggle("active", !isPlaylist);
  els.scopeSingle.setAttribute("aria-checked", String(!isPlaylist));
  els.scopePlaylist.classList.toggle("active", isPlaylist);
  els.scopePlaylist.setAttribute("aria-checked", String(isPlaylist));
  updateSegThumb(els.scopeThumb, isPlaylist ? 1 : 0);
}

function syncYtPreviewUI() {
  const dict = COPY[currentLang];
  const raw = els.urlInput.value.trim();
  const ytNow = parseYouTubeTabInfo(raw);
  const matchesActiveTab = Boolean(
    activeTabYtInfo &&
      ytNow &&
      ((activeTabYtInfo.kind === "playlist" && ytNow.kind === "playlist" && ytNow.listId === activeTabYtInfo.listId) ||
        (activeTabYtInfo.id && ytNow.id === activeTabYtInfo.id))
  );
  if (matchesActiveTab && activeTabYtInfo.thumbUrl) {
    els.ytCard.classList.remove("hidden");
    els.ytTitle.textContent = activeTabTitle || dict.youtubeFallbackTitle;
    if (els.ytThumb.getAttribute("src") !== activeTabYtInfo.thumbUrl) {
      els.ytThumbFallback.classList.add("hidden");
      els.ytThumb.classList.remove("hidden");
      els.ytThumb.src = activeTabYtInfo.thumbUrl;
    }
  } else {
    els.ytCard.classList.add("hidden");
    els.ytTitle.textContent = "";
    els.ytThumb.removeAttribute("src");
  }
  syncScopeUI();
}

function buildQualityChipButton({ id, label, sizeBytes, isLoadingSize, active }) {
  const dict = COPY[currentLang];
  const btn = document.createElement("button");
  btn.type = "button";
  btn.className = `pill-btn${active ? " active" : ""}`;
  btn.setAttribute("role", "radio");
  btn.setAttribute("aria-checked", String(active));
  btn.dataset.quality = id;
  btn.disabled = !mediaControlsVisible;

  const sizeText = formatCompactBytes(sizeBytes);
  if (sizeText) {
    btn.setAttribute("aria-label", `${label}, ${dict.estimatedSize} ${sizeText}`);
  } else {
    btn.setAttribute("aria-label", label);
  }

  const top = document.createElement("span");
  top.className = "pill-label";
  top.textContent = label;
  btn.appendChild(top);

  if (isLoadingSize) {
    const sh = document.createElement("span");
    sh.className = "pill-size-shimmer";
    sh.setAttribute("aria-hidden", "true");
    btn.appendChild(sh);
  } else if (sizeText) {
    const sub = document.createElement("span");
    sub.className = "pill-size";
    sub.textContent = sizeText;
    btn.appendChild(sub);
  }

  btn.addEventListener("click", () => {
    if (btn.disabled) return;
    if (id === "mp3") return;
    userPickedQuality = true;
    userPickedQualityForUrl = els.urlInput.value.trim();
    selectedQuality = id;
    renderQualityChips();
    void savePrefs();
  });

  return btn;
}

function buildMoreQualitiesButton() {
  const dict = COPY[currentLang];
  const btn = document.createElement("button");
  btn.type = "button";
  btn.id = "ext-btn-more-qualities";
  btn.className = "pill-btn pill-more-btn";
  btn.setAttribute("aria-expanded", String(qualityOverflowOpen));
  btn.setAttribute("aria-controls", "ext-quality-overflow");
  btn.setAttribute("aria-label", dict.moreQualities);
  btn.title = dict.moreQualities;
  btn.disabled = !mediaControlsVisible;
  btn.innerHTML = `<svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor" aria-hidden="true"><circle cx="5.5" cy="12" r="1.75"/><circle cx="12" cy="12" r="1.75"/><circle cx="18.5" cy="12" r="1.75"/></svg>`;
  btn.addEventListener("click", () => {
    qualityOverflowOpen = !qualityOverflowOpen;
    renderQualityChips();
  });
  return btn;
}

function renderQualityChips() {
  const dict = COPY[currentLang];
  els.qualityPills.innerHTML = "";
  els.qualityOverflow.innerHTML = "";
  els.qualityOverflow.classList.add("hidden");
  els.qualityOverflow.hidden = true;

  const isLoading = probeState === "loading";
  const hasRealProbe = probeState === "settled" && probeResult && probeResult.ok;
  const target = resolveCurrentActionTarget();
  const isPlaylistScope = Boolean(target && target.scope === "playlist") || Boolean(hasRealProbe && probeResult.isPlaylist);
  const isLive = Boolean(hasRealProbe && probeResult.isLive);

  if (selectedMode === "audio" || audioOnlyLock) {
    els.qualityLabel.textContent = dict.qualityLabel;
    els.qualityNote.classList.add("hidden");
    const mp3Entry = hasRealProbe
      ? probeResult.availableQualities.find((q) => q.id === "mp3")
      : null;
    const chip = buildQualityChipButton({
      id: "mp3",
      label: "MP3",
      sizeBytes: isPlaylistScope || isLive ? null : mp3Entry?.filesize_approx ?? null,
      isLoadingSize: isLoading && !isPlaylistScope,
      active: true,
    });
    els.qualityPills.appendChild(chip);
    return;
  }

  const realVideos = hasRealProbe
    ? probeResult.availableQualities.filter((q) => q.height !== null)
    : [];

  if (hasRealProbe && realVideos.length > 0 && !isPlaylistScope) {
    els.qualityLabel.textContent = dict.qualityLabel;
    els.qualityNote.classList.add("hidden");

    const { primary, overflow } = partitionQualityChips(realVideos, selectedQuality);
    if (selectedQuality === "best") {
      els.qualityPills.appendChild(
        buildQualityChipButton({
          id: "best",
          label: dict.qualityBest,
          sizeBytes: null,
          isLoadingSize: false,
          active: true,
        })
      );
    }
    for (const q of primary) {
      els.qualityPills.appendChild(
        buildQualityChipButton({
          id: q.id,
          label: `${q.height}p`,
          sizeBytes: isLive ? null : q.filesize_approx,
          isLoadingSize: false,
          active: selectedQuality === q.id,
        })
      );
    }
    if (overflow.length > 0) {
      els.qualityPills.appendChild(buildMoreQualitiesButton());
      if (qualityOverflowOpen) {
        for (const q of overflow) {
          els.qualityOverflow.appendChild(
            buildQualityChipButton({
              id: q.id,
              label: `${q.height}p`,
              sizeBytes: isLive ? null : q.filesize_approx,
              isLoadingSize: false,
              active: selectedQuality === q.id,
            })
          );
        }
        els.qualityOverflow.classList.remove("hidden");
        els.qualityOverflow.hidden = false;
      }
    }
    return;
  }

  // Fallback preferences (offline, loading, or playlist scope): never label unconfirmed heights as available
  els.qualityLabel.textContent = isLoading ? dict.qualityLabel : dict.qualityPrefLabel;
  els.qualityNote.classList.add("hidden");
  const fallbackIds = ["best", "1080", "720", "480"];
  if (!fallbackIds.includes(selectedQuality) && normalizeQualityChoice(selectedQuality)) {
    fallbackIds.push(selectedQuality);
  }
  for (const qid of fallbackIds) {
    els.qualityPills.appendChild(
      buildQualityChipButton({
        id: qid,
        label: qid === "best" ? dict.qualityBest : `${qid}p`,
        sizeBytes: null,
        isLoadingSize: isLoading && !isPlaylistScope && qid !== "best",
        active: selectedQuality === qid,
      })
    );
  }
}

function renderStatusAlert() {
  const dict = COPY[currentLang];
  els.statusAlert.classList.add("hidden");
  els.statusAlert.classList.remove("warn");
  els.statusAlert.textContent = "";

  if (hostStatusState === "disabled") {
    els.statusAlert.textContent = dict.outcomeDisabled;
    els.statusAlert.classList.add("warn");
    els.statusAlert.classList.remove("hidden");
  } else if (hostStatusState === "policy_blocked") {
    els.statusAlert.textContent = hostStatusDetail || dict.outcomePolicyBlocked;
    els.statusAlert.classList.remove("hidden");
  } else if (hostStatusState === "host_missing") {
    els.statusAlert.textContent = hostStatusDetail || dict.outcomeHostMissing;
    els.statusAlert.classList.remove("hidden");
  } else if (hostStatusState === "error" && hostStatusDetail) {
    els.statusAlert.textContent = hostStatusDetail;
    els.statusAlert.classList.remove("hidden");
  }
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
  els.btnPaste.setAttribute("aria-label", dict.pasteBtn);

  syncModeUI();
  syncYtPreviewUI();
  renderQualityChips();
  renderFolders();
  renderStatusAlert();
  renderMiniQueue();
  syncControlsEnabledState();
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
    if (task.status === "queued") right.textContent = dict.taskQueued;
    else if (task.status === "merging") right.textContent = dict.taskMerging;
    else if (task.status === "extracting") right.textContent = dict.taskExtracting;
    else right.textContent = `${Math.round(pct)}%`;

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

async function runProbeForTarget({ url, scope, isAmbiguous, fromActiveTab = false }) {
  const dict = COPY[currentLang];
  const gen = ++probeGeneration;
  const reqId = `pop_${gen}_${Date.now().toString(36)}`;
  probeResult = null;
  qualityOverflowOpen = false;

  if (isAmbiguous && !fromActiveTab) {
    setUrlHint(dict.checkingLink);
  }
  if (!fromActiveTab) {
    probeState = "loading";
    renderQualityChips();
  }

  const res = await sendProbeMessage({ url, scope, requestId: reqId });
  if (gen !== probeGeneration) return;
  if (fromActiveTab && userEditedInput) return;

  if (!fromActiveTab) {
    const tgtNow = resolveCurrentActionTarget();
    if (!tgtNow || tgtNow.url !== url || tgtNow.scope !== scope) {
      return;
    }
  }

  if (res && res.ok) {
    if (fromActiveTab) {
      els.urlInput.value = url;
      setMediaControlsVisible(true, { canDownload: true, canPreview: true });
    } else {
      setMediaControlsVisible(true, { canDownload: true, canPreview: true });
    }
    setUrlHint("");
    probeResult = res;
    probeState = "settled";
    audioOnlyLock = Boolean(res.isAudioOnly);
    if (audioOnlyLock) {
      selectedMode = "audio";
    }
    const realVideos = res.availableQualities.filter((q) => q.height !== null);
    const currentInput = els.urlInput.value.trim();
    const userDeliberate = userPickedQuality && userPickedQualityForUrl === currentInput;
    if (!audioOnlyLock && realVideos.length > 0 && !userDeliberate) {
      selectedQuality = pickQualityChoice(realVideos, selectedQuality);
    } else if (!audioOnlyLock && realVideos.length > 0 && userDeliberate && selectedQuality !== "best") {
      if (!realVideos.some((q) => q.id === selectedQuality)) {
        selectedQuality = pickQualityChoice(realVideos, selectedQuality);
      }
    }
    syncModeUI();
    renderQualityChips();
    syncControlsEnabledState();
    return;
  }

  const errCode = res?.errorCode || "probe_unavailable";
  if (errCode === "extension_disabled") {
    hostStatusState = "disabled";
    renderStatusAlert();
    syncControlsEnabledState();
  } else if (errCode === "policy_blocked" || errCode === "host_missing") {
    hostStatusState = errCode;
    renderStatusAlert();
    syncControlsEnabledState();
  }

  if (errCode === "no_media" || errCode === "invalid_url") {
    probeState = "idle";
    probeResult = null;
    if (!fromActiveTab) {
      setMediaControlsVisible(false, { canDownload: false, canPreview: false });
      setUrlHint(errCode === "no_media" ? dict.noMediaFound : dict.outcomeInvalidUrl, { isError: true });
    }
    return;
  }

  if (fromActiveTab && isAmbiguous) {
    probeState = "idle";
    return;
  }

  probeState = "fallback";
  probeResult = null;
  const eligNow = evaluateUrlEligibility(els.urlInput.value.trim());
  if (eligNow.recognizedKind === "clear" || eligNow.directMedia) {
    setMediaControlsVisible(true, { canDownload: true, canPreview: true });
    setUrlHint("");
  } else if (isAmbiguous || eligNow.canPreview) {
    // Unconfirmed ambiguous or unrecognized manual link: Preview in app ONLY, never enable Download.
    setMediaControlsVisible(true, { canDownload: false, canPreview: true });
    setUrlHint(isAmbiguous ? dict.probeUnavailableManual : dict.previewOnlyHint);
  } else {
    setMediaControlsVisible(false, { canDownload: false, canPreview: false });
    setUrlHint(dict.nonMediaPage, { isError: true });
  }
  renderQualityChips();
  syncControlsEnabledState();
}

function handleUrlValueChanged({ immediate = false } = {}) {
  const dict = COPY[currentLang];
  if (inputDebounceTimer !== null) {
    window.clearTimeout(inputDebounceTimer);
    inputDebounceTimer = null;
  }
  probeGeneration += 1;
  probeResult = null;
  probeState = "idle";
  audioOnlyLock = false;
  qualityOverflowOpen = false;
  clearOutcome();
  // Synchronously revoke previous controls before any debounce or async probe.
  setMediaControlsVisible(false, { canDownload: false, canPreview: false });

  const raw = els.urlInput.value;
  const trimmed = raw.trim();

  if (!trimmed) {
    activeTabYtInfo = null;
    activeTabTitle = "";
    setUrlHint("");
    syncYtPreviewUI();
    return;
  }

  const ytNow = parseYouTubeTabInfo(trimmed);
  if (!ytNow || !activeTabYtInfo || (ytNow.kind === "playlist" ? ytNow.listId !== activeTabYtInfo.listId : ytNow.id !== activeTabYtInfo.id)) {
    activeTabYtInfo = null;
    activeTabTitle = "";
  }
  syncYtPreviewUI();

  if (/[\r\n]/.test(trimmed)) {
    setUrlHint(dict.outcomeInvalidUrl, { isError: true });
    return;
  }

  const elig = evaluateUrlEligibility(trimmed);
  if (!elig.syntaxValid) {
    setUrlHint("");
    return;
  }

  if (elig.knownNonMedia) {
    setUrlHint(dict.nonMediaPage, { isError: true });
    return;
  }

  const startEvaluation = () => {
    const currentTrimmed = els.urlInput.value.trim();
    if (currentTrimmed !== trimmed) return;
    const cls = elig.cls;
    if (elig.recognizedKind === "clear" && cls) {
      if (cls.isPlaylistOnly) selectedScope = "playlist";
      setUrlHint("");
      setMediaControlsVisible(true, { canDownload: true, canPreview: true });
      const tgt = resolveCurrentActionTarget();
      if (tgt) {
        void runProbeForTarget({ url: tgt.url, scope: tgt.scope, isAmbiguous: false });
      }
      return;
    }
    if (elig.directMedia && cls) {
      setUrlHint("");
      setMediaControlsVisible(true, { canDownload: true, canPreview: true });
      void runProbeForTarget({ url: cls.canonicalUrl, scope: "single", isAmbiguous: false });
      return;
    }
    if (elig.recognizedKind === "ambiguous" && cls) {
      setMediaControlsVisible(false, { canDownload: false, canPreview: false });
      void runProbeForTarget({
        url: cls.canonicalUrl,
        scope: cls.isPlaylistOnly ? "playlist" : "single",
        isAmbiguous: true,
      });
      return;
    }
    if (elig.canPreview && !elig.knownNonMedia) {
      setMediaControlsVisible(true, { canDownload: false, canPreview: true });
      setUrlHint(dict.previewOnlyHint);
      return;
    }
    setMediaControlsVisible(false, { canDownload: false, canPreview: false });
    setUrlHint(dict.nonMediaPage, { isError: true });
  };

  if (immediate) {
    startEvaluation();
  } else {
    inputDebounceTimer = window.setTimeout(startEvaluation, DEBOUNCE_INPUT_MS);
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

async function consumePendingUiNotice() {
  if (!hasChromeExt || !chrome.storage?.session) return;
  try {
    const { rf_pending_ui_notice: notice } = await chrome.storage.session.get({ rf_pending_ui_notice: null });
    if (notice && typeof notice.text === "string" && notice.text.trim()) {
      showOutcome(notice.kind === "ok" || notice.kind === "warn" ? notice.kind : "err", notice.text);
      await chrome.storage.session.remove("rf_pending_ui_notice");
    }
  } catch {
    // ignore
  }
}

async function refreshStatus() {
  if (refreshInFlight) return;
  refreshInFlight = true;
  try {
    const res = await getNativeStatus({ sendNative, browser: detectBrowserName(), lang: currentLang });
    if (res.ok) {
      appIsRunning = Boolean(res.appRunning);
      hostStatusState = res.status;
      hostStatusDetail = "";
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
          if (selectedQuality !== mapped && probeState !== "settled") {
            selectedQuality = mapped;
            renderQualityChips();
          }
          prefsDirty = true;
        }
      }
      if (prefsDirty) void savePrefs();

      foldersList = res.folders || [];
      renderFolders();
      activeTasks = res.activeTasks || [];
      renderMiniQueue();
      renderStatusAlert();
      syncControlsEnabledState();
    } else {
      appIsRunning = false;
      activeTasks = [];
      hostStatusState = res.status || "error";
      hostStatusDetail = res.detail || "";
      renderMiniQueue();
      renderStatusAlert();
      syncControlsEnabledState();
    }
  } finally {
    refreshInFlight = false;
    scheduleNextStatusRefresh();
  }
}

function stopStatusRefresh() {
  if (refreshTimer !== null) {
    window.clearTimeout(refreshTimer);
    refreshTimer = null;
  }
}

function scheduleNextStatusRefresh() {
  stopStatusRefresh();
  if (document.hidden) return;
  if (activeTasks.length > 0) {
    idleBackoffIndex = 0;
    refreshTimer = window.setTimeout(() => void refreshStatus(), ACTIVE_REFRESH_MS);
    return;
  }
  if (idleBackoffIndex >= BACKOFF_STEPS_MS.length) {
    return;
  }
  const delay = BACKOFF_STEPS_MS[idleBackoffIndex];
  idleBackoffIndex += 1;
  refreshTimer = window.setTimeout(() => void refreshStatus(), delay);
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

async function handlePasteClick() {
  const dict = COPY[currentLang];
  els.urlInput.focus();
  if (!navigator.clipboard?.readText) {
    setUrlHint(dict.pasteHintCtrlV);
    return;
  }
  try {
    const clip = await navigator.clipboard.readText();
    const clean = String(clip || "").trim();
    if (!clean) {
      setUrlHint(dict.pasteHintCtrlV);
      return;
    }
    userEditedInput = true;
    els.urlInput.value = clean;
    handleUrlValueChanged({ immediate: true });
  } catch {
    els.urlInput.focus();
    setUrlHint(dict.pasteHintCtrlV);
  }
}

async function handlePickFolder() {
  if (!mediaControlsVisible) return;
  const dict = COPY[currentLang];
  const prev = selectedFolderId || "default";
  pickerBusy = true;
  syncControlsEnabledState();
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
    pickerBusy = false;
    syncControlsEnabledState();
  }
}

async function handleSend({ previewOnly = false } = {}) {
  if (!mediaControlsVisible) return;
  if (previewOnly ? !canPreviewCurrent : !canDownloadCurrent) return;
  const dict = COPY[currentLang];
  const target = resolveCurrentActionTarget();
  if (!target) {
    showOutcome("err", dict.outcomeInvalidUrl);
    return;
  }
  if (!previewOnly && !target.canDownload && !(probeState === "settled" && probeResult && probeResult.ok)) {
    return;
  }
  if (previewOnly && !target.canPreview && !(probeState === "settled" && probeResult && probeResult.ok)) {
    return;
  }

  const mode = previewOnly ? "preview" : target.mode;
  const quality = target.quality;
  const folderId = previewOnly ? "" : target.folderId;
  const titleToSend =
    activeTabYtInfo && (target.url === activeTabYtInfo.videoUrl || target.url === activeTabYtInfo.playlistUrl)
      ? activeTabTitle
      : "";

  sending = true;
  syncControlsEnabledState();
  try {
    const result = await enqueueViaNative({
      sendNative,
      url: target.url,
      mode,
      quality,
      title: titleToSend,
      folderId,
      scope: target.scope,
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
      idleBackoffIndex = 0;
      await refreshStatus();
    } else if (result.outcome === "opened_preview") {
      showOutcome("ok", dict.outcomePreview);
    } else if (result.outcome === "duplicate" || result.outcome === "duplicate_suppressed") {
      showOutcome(
        "warn",
        `${dict.outcomeDuplicate}${result.existingTaskId ? ` (#${result.existingTaskId})` : ""}`,
        { showQueueLink: true }
      );
    } else if (result.outcome === "extension_disabled") {
      hostStatusState = "disabled";
      renderStatusAlert();
      showOutcome("err", dict.outcomeDisabled);
    } else if (result.outcome === "folder_unavailable") {
      showOutcome("err", dict.outcomeFolderUnavailable);
    } else if (result.outcome === "policy_blocked") {
      hostStatusState = "policy_blocked";
      renderStatusAlert();
      showOutcome("err", dict.outcomePolicyBlocked);
    } else if (result.outcome === "host_missing") {
      hostStatusState = "host_missing";
      renderStatusAlert();
      showOutcome("err", dict.outcomeHostMissing);
    } else if (result.outcome === "invalid_url") {
      showOutcome("err", dict.outcomeInvalidUrl);
    } else {
      showOutcome("err", result.detail || dict.outcomeError);
    }
  } finally {
    sending = false;
    syncControlsEnabledState();
  }
}

async function init() {
  // Unconditionally clear toolbar badge before any awaited status or tab work.
  clearBadgeOnPopupOpen();

  els.ytThumb.addEventListener("error", () => {
    els.ytThumb.classList.add("hidden");
    els.ytThumbFallback.classList.remove("hidden");
  });

  els.langToggle.addEventListener("click", async () => {
    userToggledLang = true;
    applyLanguage(currentLang === "ar" ? "en" : "ar");
    await savePrefs();
  });

  els.btnOpenApp.addEventListener("click", () => void handleOpenApp(""));
  els.btnViewQueue.addEventListener("click", () => void handleOpenApp("queue"));
  els.outcomeQueueBtn.addEventListener("click", () => void handleOpenApp("queue"));
  els.btnRefresh.addEventListener("click", () => {
    idleBackoffIndex = 0;
    void refreshStatus();
  });

  els.btnPaste.addEventListener("click", () => void handlePasteClick());

  els.urlInput.addEventListener("input", () => {
    userEditedInput = true;
    handleUrlValueChanged({ immediate: false });
  });

  els.urlInput.addEventListener("paste", () => {
    userEditedInput = true;
    window.setTimeout(() => handleUrlValueChanged({ immediate: true }), 0);
  });

  els.urlInput.addEventListener("keydown", (e) => {
    if (e.key !== "Enter") return;
    e.preventDefault();
    const trimmed = els.urlInput.value.trim();
    if (!trimmed) {
      setUrlHint(COPY[currentLang].outcomeInvalidUrl, { isError: true });
      return;
    }
    if (isKnownNonMediaPage(trimmed)) {
      setMediaControlsVisible(false, { canDownload: false, canPreview: false });
      setUrlHint(COPY[currentLang].nonMediaPage, { isError: true });
      return;
    }
    if (!mediaControlsVisible || inputDebounceTimer !== null) {
      handleUrlValueChanged({ immediate: true });
      if (!validateTargetUrl(trimmed).ok) {
        setUrlHint(COPY[currentLang].outcomeInvalidUrl, { isError: true });
      }
      return;
    }
    if (canDownloadCurrent && !els.btnSend.disabled) {
      void handleSend({ previewOnly: false });
    } else if (canPreviewCurrent && !els.btnPreview.disabled) {
      void handleSend({ previewOnly: true });
    }
  });

  els.modeVideo.addEventListener("click", () => {
    if (els.modeVideo.disabled) return;
    selectedMode = "video";
    syncModeUI();
    renderQualityChips();
    void savePrefs();
  });

  els.modeAudio.addEventListener("click", () => {
    if (els.modeAudio.disabled) return;
    selectedMode = "audio";
    syncModeUI();
    renderQualityChips();
    void savePrefs();
  });

  els.scopeSingle.addEventListener("click", () => {
    if (els.scopeSingle.disabled) return;
    selectedScope = "single";
    syncScopeUI();
    const tgt = resolveCurrentActionTarget();
    if (tgt && mediaControlsVisible) {
      void runProbeForTarget({ url: tgt.url, scope: "single", isAmbiguous: false });
    }
  });

  els.scopePlaylist.addEventListener("click", () => {
    if (els.scopePlaylist.disabled) return;
    selectedScope = "playlist";
    syncScopeUI();
    const tgt = resolveCurrentActionTarget();
    if (tgt && mediaControlsVisible) {
      void runProbeForTarget({ url: tgt.url, scope: "playlist", isAmbiguous: false });
    }
  });

  els.folderSelect.addEventListener("change", () => {
    selectedFolderId = els.folderSelect.value;
    void savePrefs();
  });

  els.btnBrowseFolder.addEventListener("click", () => void handlePickFolder());
  els.ytToggle.addEventListener("change", () => void savePrefs());
  els.btnSend.addEventListener("click", () => void handleSend({ previewOnly: false }));
  els.btnPreview.addEventListener("click", () => void handleSend({ previewOnly: true }));

  const teardown = () => {
    probeGeneration += 1;
    stopStatusRefresh();
    if (inputDebounceTimer !== null) {
      window.clearTimeout(inputDebounceTimer);
      inputDebounceTimer = null;
    }
  };
  window.addEventListener("pagehide", teardown);
  window.addEventListener("beforeunload", teardown);
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) {
      stopStatusRefresh();
    } else {
      idleBackoffIndex = 0;
      void refreshStatus();
    }
  });

  await loadPrefs();
  await consumePendingUiNotice();
  setMediaControlsVisible(false);

  const statusPromise = refreshStatus();

  if (hasChromeExt && chrome.tabs?.query) {
    try {
      const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
      if (!userEditedInput && tab?.url) {
        const cls = classifyMediaUrl(tab.url);
        if (cls.kind === "clear") {
          if (cls.ytInfo) {
            activeTabYtInfo = cls.ytInfo;
            activeTabTitle = String(tab.title || "")
              .replace(/^\(\d+\)\s*/, "")
              .replace(/ - YouTube$/i, "")
              .trim();
          }
          if (cls.isPlaylistOnly) {
            selectedScope = "playlist";
          }
          els.urlInput.value =
            cls.ytInfo && cls.ytInfo.kind === "watch" && cls.ytInfo.listId
              ? cls.ytInfo.playlistUrl
              : cls.canonicalUrl;
          setMediaControlsVisible(true, { canDownload: true, canPreview: true });
          syncYtPreviewUI();
          const tgt = resolveCurrentActionTarget();
          if (tgt) {
            void runProbeForTarget({ url: tgt.url, scope: tgt.scope, isAmbiguous: false });
          }
        } else if (cls.kind === "ambiguous" && !cls.directMedia) {
          // Silently probe recognized ambiguous social post; only prefill & reveal if playable media confirmed.
          await statusPromise;
          if (!userEditedInput && appIsRunning && !isHostBlocked()) {
            void runProbeForTarget({
              url: cls.canonicalUrl,
              scope: cls.isPlaylistOnly ? "playlist" : "single",
              isAmbiguous: true,
              fromActiveTab: true,
            });
          }
        }
      }
    } catch {
      // keep paste-only mode on tab query error
    }
  }
  await statusPromise;
}

void init();
