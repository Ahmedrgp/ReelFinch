import {
  NATIVE_HOST_NAME,
  enqueueViaNative,
  getNativeStatus,
  isAllowedMessageSender,
  isAllowedYouTubeVideoUrl,
  listFolders,
  openAppViaNative,
  pickFolderViaPort,
  shouldAutoReloadUnpacked,
} from "./bridge-client.js";

const MENU_VIDEO = "rf_send_video";
const MENU_PLAYLIST = "rf_send_playlist";
const MENU_PREVIEW = "rf_send_preview";
const BADGE_CLEAR_ALARM = "rf_clear_badge";
const BADGE_CLEAR_DELAY_MS = 5000;

const TEXT = {
  en: {
    menuVideo: "Download video with ReelFinch",
    menuPlaylist: "Send playlist to ReelFinch",
    menuPreview: "Open media in ReelFinch preview",
    confirmed: "Added to ReelFinch queue.",
    preview: "Opened in ReelFinch preview.",
    duplicate: "Already in queue.",
    disabled: "Extension access is turned off in ReelFinch Settings.",
    folderUnavailable: "Selected folder is missing or its drive is disconnected.",
    pickerBusy: "A folder dialog is already open.",
    policyBlocked: "Browser policy blocked the connection to ReelFinch.",
    hostMissing: "Open ReelFinch Settings and connect browsers.",
    failed: "Could not deliver link to ReelFinch.",
  },
  ar: {
    menuVideo: "تنزيل الفيديو عبر ReelFinch",
    menuPlaylist: "إرسال قائمة التشغيل إلى ReelFinch",
    menuPreview: "فتح الوسائط في معاينة ReelFinch",
    confirmed: "تمت الإضافة إلى طابور ReelFinch.",
    preview: "تم الفتح في معاينة ReelFinch.",
    duplicate: "موجود بالفعل في الطابور.",
    disabled: "تم إيقاف الإضافة من إعدادات ReelFinch.",
    folderUnavailable: "المجلد المختار غير موجود أو تم فصل القرص.",
    pickerBusy: "نافذة اختيار المجلد مفتوحة بالفعل.",
    policyBlocked: "منعت سياسة المتصفح الاتصال ببرنامج ReelFinch.",
    hostMissing: "افتح إعدادات ReelFinch واضغط ربط المتصفحات.",
    failed: "تعذر تسليم الرابط إلى ReelFinch.",
  },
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
    chrome.runtime.sendNativeMessage(NATIVE_HOST_NAME, payload, (response) => {
      if (chrome.runtime.lastError) {
        reject(new Error(chrome.runtime.lastError.message || "Native messaging failed."));
        return;
      }
      resolve(response);
    });
  });
}

async function getUiLang() {
  try {
    const stored = await chrome.storage.local.get({ uiLang: "" });
    if (stored.uiLang === "ar" || stored.uiLang === "en") return stored.uiLang;
  } catch {
    // ignore
  }
  const sys = (chrome.i18n?.getUILanguage?.() || "en").toLowerCase();
  return sys.startsWith("ar") ? "ar" : "en";
}

async function registerContextMenus(lang) {
  const dict = TEXT[lang] || TEXT.en;
  try {
    await chrome.contextMenus.removeAll();
    chrome.contextMenus.create({
      id: MENU_VIDEO,
      title: dict.menuVideo,
      contexts: ["page", "link", "video"],
    });
    chrome.contextMenus.create({
      id: MENU_PLAYLIST,
      title: dict.menuPlaylist,
      contexts: ["page", "link"],
    });
    chrome.contextMenus.create({
      id: MENU_PREVIEW,
      title: dict.menuPreview,
      contexts: ["page", "link", "image", "video"],
    });
  } catch (err) {
    console.error("Failed registering ReelFinch context menus:", err);
  }
}

async function maybeReloadUnpackedFromDisk(status) {
  if (!status?.ok || !status.extensionDiskVersion) return;
  const manifest = chrome.runtime.getManifest();
  const stored = await chrome.storage.local.get({ rf_reloaded_for_version: "" });
  const shouldReload = shouldAutoReloadUnpacked({
    updateUrl: manifest.update_url,
    runningVersion: manifest.version,
    diskVersion: status.extensionDiskVersion,
    alreadyReloadedVersion: String(stored.rf_reloaded_for_version || ""),
  });
  if (shouldReload) {
    await chrome.storage.local.set({ rf_reloaded_for_version: status.extensionDiskVersion });
    chrome.runtime.reload();
  }
}

async function notifyOutcome(result, lang) {
  const dict = TEXT[lang] || TEXT.en;
  let message = dict.failed;
  let badgeText = "ERR";
  let badgeColor = "#C73636";

  if (result.outcome === "confirmed") {
    message = dict.confirmed;
    badgeText = "OK";
    badgeColor = "#2E9E68";
  } else if (result.outcome === "opened_preview") {
    message = dict.preview;
    badgeText = "OK";
    badgeColor = "#2E9E68";
  } else if (result.outcome === "duplicate" || result.outcome === "duplicate_suppressed") {
    message = dict.duplicate;
    badgeText = "DUP";
    badgeColor = "#D49B35";
  } else if (result.outcome === "extension_disabled") {
    message = dict.disabled;
    badgeText = "OFF";
    badgeColor = "#D49B35";
  } else if (result.outcome === "folder_unavailable") {
    message = dict.folderUnavailable;
  } else if (result.outcome === "picker_busy") {
    message = dict.pickerBusy;
  } else if (result.outcome === "policy_blocked") {
    message = dict.policyBlocked;
  } else if (result.outcome === "host_missing") {
    message = dict.hostMissing;
  } else if (result.detail) {
    message = result.detail;
  }

  try {
    await chrome.action.setBadgeText({ text: badgeText });
    await chrome.action.setBadgeBackgroundColor({ color: badgeColor });
    if (chrome.alarms?.create) {
      await chrome.alarms.clear(BADGE_CLEAR_ALARM);
      chrome.alarms.create(BADGE_CLEAR_ALARM, { when: Date.now() + BADGE_CLEAR_DELAY_MS });
    }
    await chrome.notifications.create(`rf_${Date.now()}`, {
      type: "basic",
      iconUrl: "icons/icon128.png",
      title: "ReelFinch",
      message,
    });
  } catch (err) {
    console.error("Notification failed:", err);
  }
}

if (chrome.alarms?.onAlarm) {
  chrome.alarms.onAlarm.addListener(async (alarm) => {
    if (alarm?.name === BADGE_CLEAR_ALARM) {
      try {
        await chrome.action.setBadgeText({ text: "" });
      } catch {
        // ignore
      }
    }
  });
}

chrome.runtime.onInstalled.addListener(async () => {
  const lang = await getUiLang();
  await registerContextMenus(lang);
  const status = await getNativeStatus({ sendNative, browser: detectBrowserName(), lang });
  if (status.appLang === "ar" || status.appLang === "en") {
    await chrome.storage.local.set({ uiLang: status.appLang });
    await registerContextMenus(status.appLang);
  }
  await maybeReloadUnpackedFromDisk(status);
});

chrome.runtime.onStartup.addListener(async () => {
  const lang = await getUiLang();
  await registerContextMenus(lang);
  const status = await getNativeStatus({ sendNative, browser: detectBrowserName(), lang });
  await maybeReloadUnpackedFromDisk(status);
});

chrome.storage.onChanged.addListener((changes, area) => {
  if (area === "local" && changes.uiLang?.newValue) {
    const next = changes.uiLang.newValue === "ar" ? "ar" : "en";
    void registerContextMenus(next);
  }
});

chrome.contextMenus.onClicked.addListener(async (info, tab) => {
  const lang = await getUiLang();
  const targetUrl = info.linkUrl || info.srcUrl || info.pageUrl || tab?.url || "";
  const mode =
    info.menuItemId === MENU_PLAYLIST
      ? "playlist"
      : info.menuItemId === MENU_PREVIEW
      ? "preview"
      : "video";

  const stored = await chrome.storage.local.get({ ytPrefQuality: "1080", ytPrefFolderId: "" });
  const { recentMap = {} } = await chrome.storage.session.get({ recentMap: {} });
  const result = await enqueueViaNative({
    sendNative,
    url: targetUrl,
    mode,
    quality: String(stored.ytPrefQuality || "1080"),
    title: tab?.title || "",
    folderId: String(stored.ytPrefFolderId || ""),
    openPreviewOnly: mode === "preview" || mode === "playlist",
    browser: detectBrowserName(),
    lang,
    recentMap,
  });
  await chrome.storage.session.set({ recentMap });
  await notifyOutcome(result, lang);
});

chrome.runtime.onMessage.addListener((message, sender, sendResponse) => {
  if (!isAllowedMessageSender(sender, chrome.runtime.id)) {
    sendResponse({ ok: false, outcome: "forbidden_sender", detail: "Untrusted message sender." });
    return false;
  }

  const fromContentScript =
    message?.type === "RF_YT_ACTION" ||
    message?.type === "RF_GET_FOLDERS" ||
    message?.type === "RF_PICK_FOLDER" ||
    message?.type === "RF_OPEN_APP" ||
    message?.type === "RF_STATUS";

  if (fromContentScript && sender.tab && !isAllowedMessageSender(sender, chrome.runtime.id, { requireYouTubePage: true })) {
    sendResponse({ ok: false, outcome: "forbidden_sender", detail: "Content action restricted to YouTube." });
    return false;
  }

  if (message?.type === "RF_STATUS") {
    (async () => {
      const lang = await getUiLang();
      const status = await getNativeStatus({ sendNative, browser: detectBrowserName(), lang });
      await maybeReloadUnpackedFromDisk(status);
      sendResponse(status);
    })();
    return true;
  }

  if (message?.type === "RF_OPEN_APP") {
    (async () => {
      const lang = await getUiLang();
      const tab = message.tab === "queue" || message.tab === "download" ? message.tab : "";
      const res = await openAppViaNative({
        sendNative,
        tab,
        browser: detectBrowserName(),
        lang,
      });
      sendResponse(res);
    })();
    return true;
  }

  if (message?.type === "RF_GET_FOLDERS") {
    (async () => {
      const lang = await getUiLang();
      const res = await listFolders({ sendNative, browser: detectBrowserName(), lang });
      sendResponse(res);
    })();
    return true;
  }

  if (message?.type === "RF_PICK_FOLDER") {
    (async () => {
      const lang = await getUiLang();
      const res = await pickFolderViaPort({
        openPort: () => chrome.runtime.connectNative(NATIVE_HOST_NAME),
        browser: detectBrowserName(),
        lang,
      });
      if (res.ok && !res.cancelled && res.folder?.folder_id) {
        await chrome.storage.local.set({ ytPrefFolderId: res.folder.folder_id });
      }
      sendResponse(res);
    })();
    return true;
  }

  if (message?.type === "RF_YT_ACTION") {
    (async () => {
      const lang = await getUiLang();
      const url = String(message.url || "");
      if (sender.tab && !isAllowedYouTubeVideoUrl(url)) {
        sendResponse({
          outcome: "invalid_url",
          confirmed: false,
          detail: lang === "ar" ? "الرابط ليس فيديو YouTube صالحا." : "URL is not a valid YouTube video link.",
        });
        return;
      }
      const { recentMap = {} } = await chrome.storage.session.get({ recentMap: {} });
      const mode = String(message.mode || "video");
      const scope = message.scope === "playlist" ? "playlist" : "single";
      const result = await enqueueViaNative({
        sendNative,
        url,
        mode,
        quality: String(message.quality || "1080"),
        title: String(message.title || ""),
        folderId: String(message.folderId || ""),
        scope,
        openPreviewOnly: mode === "preview",
        browser: detectBrowserName(),
        lang,
        recentMap,
      });
      await chrome.storage.session.set({ recentMap });
      await notifyOutcome(result, lang);
      sendResponse({
        outcome: result.outcome,
        confirmed: result.confirmed,
        taskId: result.taskId ?? null,
        existingTaskId: result.existingTaskId ?? null,
        detail: result.detail ?? "",
      });
    })();
    return true;
  }

  return false;
});
