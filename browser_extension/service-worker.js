import {
  DEFAULT_BRIDGE_PORT,
  sendMediaToReelFinch,
} from "./bridge-client.js";

const MENU_VIDEO = "rf_send_video";
const MENU_PLAYLIST = "rf_send_playlist";
const MENU_THUMBNAIL = "rf_send_thumbnail";

chrome.runtime.onInstalled.addListener(async () => {
  try {
    await chrome.contextMenus.removeAll();
    chrome.contextMenus.create({
      id: MENU_VIDEO,
      title: "Download video with ReelFinch",
      contexts: ["page", "link", "video"],
    });
    chrome.contextMenus.create({
      id: MENU_PLAYLIST,
      title: "Send playlist to ReelFinch",
      contexts: ["page", "link"],
    });
    chrome.contextMenus.create({
      id: MENU_THUMBNAIL,
      title: "Inspect media / thumbnail in ReelFinch",
      contexts: ["page", "link", "image", "video"],
    });
  } catch (err) {
    console.error("Failed registering ReelFinch context menus:", err);
  }
});

async function getStoredBridgeConfig() {
  const data = await chrome.storage.local.get({
    bridgePort: DEFAULT_BRIDGE_PORT,
    bridgeToken: "",
    defaultQuality: "1080",
  });
  return {
    port: Number(data.bridgePort) || DEFAULT_BRIDGE_PORT,
    token: String(data.bridgeToken || ""),
    quality: String(data.defaultQuality || "1080"),
  };
}

async function openProtocolInBrowser(protocolUrl) {
  const [activeTab] = await chrome.tabs.query({ active: true, currentWindow: true });
  if (activeTab && typeof activeTab.id === "number") {
    await chrome.tabs.create({ url: protocolUrl, active: false });
  } else {
    await chrome.tabs.create({ url: protocolUrl, active: true });
  }
}

async function notifyOutcome(result) {
  let title = "ReelFinch Companion";
  let message = "";
  let badgeText = "";
  let badgeColor = "#FF812D";

  switch (result.outcome) {
    case "confirmed":
      message = "Confirmed received by ReelFinch.";
      badgeText = "OK";
      badgeColor = "#2E9E68";
      break;
    case "opened_preview":
      message = "Opened preview in ReelFinch.";
      badgeText = "OK";
      badgeColor = "#2E9E68";
      break;
    case "duplicate":
    case "duplicate_suppressed":
      message = "Already in queue.";
      badgeText = "DUP";
      badgeColor = "#D49B35";
      break;
    case "launch_requested":
      message = "Launch requested (app not confirmed yet).";
      badgeText = "APP";
      badgeColor = "#FF812D";
      break;
    default:
      message = result.detail || "Bridge error: could not deliver link.";
      badgeText = "ERR";
      badgeColor = "#C73636";
      break;
  }

  try {
    await chrome.action.setBadgeText({ text: badgeText });
    await chrome.action.setBadgeBackgroundColor({ color: badgeColor });
    await chrome.notifications.create(`rf_${Date.now()}`, {
      type: "basic",
      iconUrl: "icons/icon128.png",
      title,
      message,
    });
  } catch (err) {
    console.error("Notification failed:", err);
  }
}

chrome.contextMenus.onClicked.addListener(async (info, tab) => {
  const targetUrl = info.linkUrl || info.srcUrl || info.pageUrl || tab?.url || "";
  const mode =
    info.menuItemId === MENU_PLAYLIST
      ? "playlist"
      : info.menuItemId === MENU_THUMBNAIL
      ? "thumbnail"
      : "video";

  const cfg = await getStoredBridgeConfig();
  const { recentMap = {} } = await chrome.storage.session.get({ recentMap: {} });
  const result = await sendMediaToReelFinch({
    url: targetUrl,
    mode,
    quality: cfg.quality,
    title: tab?.title || "",
    port: cfg.port,
    token: cfg.token,
    openProtocolFn: openProtocolInBrowser,
    recentMap,
  });
  await chrome.storage.session.set({ recentMap });
  await notifyOutcome(result);
});

chrome.runtime.onMessage.addListener((message, _sender, sendResponse) => {
  if (message?.type === "RF_OPEN_PROTOCOL" && typeof message.protocolUrl === "string") {
    (async () => {
      try {
        await openProtocolInBrowser(message.protocolUrl);
        sendResponse({ ok: true });
      } catch (err) {
        sendResponse({ ok: false, error: err instanceof Error ? err.message : String(err) });
      }
    })();
    return true;
  }
  return false;
});
