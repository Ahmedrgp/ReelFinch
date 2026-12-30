import {
  NATIVE_HOST_NAME,
  enqueueViaNative,
  getNativeStatus,
  isAllowedMessageSender,
  isAllowedYouTubeVideoUrl,
  listFolders,
  openAppViaNative,
  parseYouTubeTabInfo,
  pickFolderViaPort,
  probeMediaViaNative,
  shouldAutoReloadUnpacked,
  validateTargetUrl,
} from "./bridge-client.js";

const MENU_VIDEO = "rf_send_video";
const MENU_PLAYLIST = "rf_send_playlist";
const MENU_PREVIEW = "rf_send_preview";

const TEXT = {
  en: {
    menuVideo: "Download video with ReelFinch",
    menuPlaylist: "Send playlist to ReelFinch",
    menuPreview: "Open media in ReelFinch preview",
    confirmed: "Added to ReelFinch queue.",
    preview: "Opened in ReelFinch preview.",
    duplicate: "Already in queue.",
    disabled: "Enable browser access in ReelFinch Settings.",
    folderUnavailable: "Selected folder is missing or its drive is disconnected.",
    pickerBusy: "A folder dialog is already open.",
    policyBlocked: "Browser policy blocked the connection to ReelFinch.",
    hostMissing: "Open ReelFinch to connect the extension.",
    failed: "Could not deliver link to ReelFinch.",
  },
  ar: {
    menuVideo: "تنزيل الفيديو عبر ReelFinch",
    menuPlaylist: "إرسال قائمة التشغيل إلى ReelFinch",
    menuPreview: "فتح الوسائط في معاينة ReelFinch",
    confirmed: "تمت الإضافة إلى طابور ReelFinch.",
    preview: "تم الفتح في معاينة ReelFinch.",
    duplicate: "موجود بالفعل في الطابور.",
    disabled: "فعّل الوصول من المتصفح في إعدادات ReelFinch.",
    folderUnavailable: "المجلد المختار غير موجود أو تم فصل القرص.",
    pickerBusy: "نافذة اختيار المجلد مفتوحة بالفعل.",
    policyBlocked: "منعت سياسة المتصفح الاتصال ببرنامج ReelFinch.",
    hostMissing: "افتح ReelFinch لربط الإضافة.",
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

// Clear global toolbar badge and every legacy per-tab override unconditionally.
export async function clearAllToolbarBadges(extraTabId = null) {
  try {
    await chrome.action.setBadgeText({ text: "" });
  } catch {
    // ignore
  }
  const tabIds = new Set();
  if (typeof extraTabId === "number" && Number.isInteger(extraTabId)) {
    tabIds.add(extraTabId);
  }
  try {
    if (chrome.tabs?.query) {
      const tabs = await chrome.tabs.query({});
      for (const tab of tabs || []) {
        if (typeof tab?.id === "number") {
          tabIds.add(tab.id);
        }
      }
    }
  } catch {
    // ignore tab query errors
  }
  for (const tabId of tabIds) {
    try {
      await chrome.action.setBadgeText({ text: "", tabId });
    } catch {
      // ignore closed or restricted tabs
    }
  }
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

async function notifyContextMenuOutcome(result, lang) {
  const dict = TEXT[lang] || TEXT.en;
  let message = dict.failed;
  let kind = "err";

  if (result.outcome === "confirmed") {
    message = dict.confirmed;
    kind = "ok";
  } else if (result.outcome === "opened_preview") {
    message = dict.preview;
    kind = "ok";
  } else if (result.outcome === "duplicate" || result.outcome === "duplicate_suppressed") {
    message = dict.duplicate;
    kind = "warn";
  } else if (result.outcome === "extension_disabled") {
    message = dict.disabled;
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

  let delivered = false;
  try {
    await new Promise((resolve, reject) => {
      chrome.notifications.create(
        `rf_${Date.now()}`,
        {
          type: "basic",
          iconUrl: "icons/icon128.png",
          title: "ReelFinch",
          message,
        },
        () => {
          if (chrome.runtime.lastError) {
            reject(new Error(chrome.runtime.lastError.message || "Notification error"));
          } else {
            resolve();
          }
        }
      );
    });
    delivered = true;
  } catch {
    delivered = false;
  }

  if (!delivered) {
    try {
      await chrome.storage.session.set({
        rf_pending_ui_notice: {
          kind,
          text: message,
          ts: Date.now(),
        },
      });
    } catch {
      // ignore session storage failure
    }
  }
}

function respondOnce(sendResponse) {
  let done = false;
  return (payload) => {
    if (done) return;
    done = true;
    try {
      sendResponse(payload);
    } catch {
      // ignore closed channel
    }
  };
}

function isAuthorizedProbeSender(sender, targetUrl, scope) {
  const popupPrefix = chrome.runtime.getURL("popup.html");
  if (!sender.tab) {
    return isAllowedMessageSender(sender, chrome.runtime.id, {
      requirePopup: true,
      popupUrlPrefix: popupPrefix,
    });
  }
  if (
    !isAllowedMessageSender(sender, chrome.runtime.id, {
      requireYouTubePage: true,
      requireTopFrame: true,
    })
  ) {
    return false;
  }
  const tabYt = parseYouTubeTabInfo(sender.tab.url || "");
  const reqYt = parseYouTubeTabInfo(targetUrl);
  if (!tabYt || !reqYt) return false;
  if (tabYt.id && reqYt.id && tabYt.id !== reqYt.id) return false;
  if (scope === "playlist") {
    if (!tabYt.listId || tabYt.listId !== reqYt.listId) return false;
  }
  return true;
}

if (typeof chrome !== "undefined" && chrome.runtime) {
  chrome.runtime.onInstalled.addListener(async () => {
    await clearAllToolbarBadges();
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
    await clearAllToolbarBadges();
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
      scope: mode === "playlist" ? "playlist" : "single",
      openPreviewOnly: mode === "preview" || mode === "playlist",
      browser: detectBrowserName(),
      lang,
      recentMap,
    });
    await chrome.storage.session.set({ recentMap });
    await notifyContextMenuOutcome(result, lang);
  });

  chrome.runtime.onMessage.addListener((message, sender, sendResponse) => {
    const reply = respondOnce(sendResponse);
    if (!isAllowedMessageSender(sender, chrome.runtime.id)) {
      reply({ ok: false, outcome: "forbidden_sender", detail: "Untrusted message sender." });
      return false;
    }

    if (message?.type === "RF_CLEAR_BADGE") {
      (async () => {
        const extraTabId = typeof message.tabId === "number" ? message.tabId : sender.tab?.id ?? null;
        await clearAllToolbarBadges(extraTabId);
        reply({ ok: true });
      })();
      return true;
    }

    if (message?.type === "RF_PROBE") {
      const targetUrl = String(message.url || "");
      const scope = message.scope === "playlist" ? "playlist" : "single";
      const requestId = String(message.requestId || "").slice(0, 64);
      if (!isAuthorizedProbeSender(sender, targetUrl, scope)) {
        reply({ ok: false, requestId, errorCode: "invalid_url" });
        return false;
      }
      const checked = validateTargetUrl(targetUrl);
      if (!checked.ok) {
        reply({ ok: false, requestId, errorCode: "invalid_url" });
        return false;
      }
      (async () => {
        const lang = await getUiLang();
        const res = await probeMediaViaNative({
          sendNative,
          url: checked.url,
          scope,
          requestId,
          browser: detectBrowserName(),
          lang,
        });
        reply(res);
      })();
      return true;
    }

    const fromContentScript =
      message?.type === "RF_YT_ACTION" ||
      message?.type === "RF_GET_FOLDERS" ||
      message?.type === "RF_PICK_FOLDER" ||
      message?.type === "RF_OPEN_APP" ||
      message?.type === "RF_STATUS";

    if (
      fromContentScript &&
      sender.tab &&
      !isAllowedMessageSender(sender, chrome.runtime.id, { requireYouTubePage: true })
    ) {
      reply({ ok: false, outcome: "forbidden_sender", detail: "Content action restricted to YouTube." });
      return false;
    }

    if (message?.type === "RF_STATUS") {
      (async () => {
        const lang = await getUiLang();
        const status = await getNativeStatus({ sendNative, browser: detectBrowserName(), lang });
        await maybeReloadUnpackedFromDisk(status);
        reply(status);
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
        reply(res);
      })();
      return true;
    }

    if (message?.type === "RF_GET_FOLDERS") {
      (async () => {
        const lang = await getUiLang();
        const res = await listFolders({ sendNative, browser: detectBrowserName(), lang });
        reply(res);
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
        reply(res);
      })();
      return true;
    }

    if (message?.type === "RF_YT_ACTION") {
      (async () => {
        const lang = await getUiLang();
        const url = String(message.url || "");
        if (sender.tab && !isAllowedYouTubeVideoUrl(url)) {
          reply({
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
        reply({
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
}
