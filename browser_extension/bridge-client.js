// ReelFinch Companion native messaging client (pure ES module, zero secrets, zero loopback HTTP).

export const NATIVE_HOST_NAME = "app.reelfinch.companion";
const RECENT_DEDUP_WINDOW_MS = 5000;
const MAX_URL_LEN = 4096;
const MAX_SAFE_BYTES = 9007199254740991;

const DIRECT_MEDIA_EXTS = [
  ".mp4",
  ".mkv",
  ".webm",
  ".mov",
  ".m4a",
  ".mp3",
  ".ogg",
  ".flac",
  ".m3u8",
  ".mpd",
];

const X_RESERVED_USERS = new Set([
  "home",
  "explore",
  "search",
  "settings",
  "notifications",
  "messages",
  "compose",
  "i",
  "intent",
  "login",
  "signup",
  "tos",
  "privacy",
]);

const TWITCH_RESERVED_PATHS = new Set([
  "directory",
  "downloads",
  "jobs",
  "p",
  "products",
  "search",
  "settings",
  "subscriptions",
  "inventory",
  "wallet",
  "drops",
  "turbo",
  "videos",
  "following",
  "friends",
  "messages",
  "login",
  "signup",
  "clips",
  "embed",
]);

const SOUNDCLOUD_RESERVED_FIRST = new Set([
  "discover",
  "stream",
  "you",
  "upload",
  "search",
  "charts",
  "pages",
  "terms-of-use",
  "people",
  "popular",
  "stations",
  "messages",
  "settings",
  "notifications",
  "pro",
  "go",
  "mobile",
  "imprint",
  "jobs",
  "signin",
  "signup",
  "logout",
  "creators",
  "artists",
]);

const SOUNDCLOUD_RESERVED_SECOND = new Set([
  "likes",
  "reposts",
  "following",
  "followers",
  "tracks",
  "albums",
  "sets",
  "popular-tracks",
  "comments",
  "recommended",
]);

export function validateTargetUrl(rawUrl) {
  if (typeof rawUrl !== "string") {
    return { ok: false, error: "URL is required." };
  }
  const trimmed = rawUrl.trim();
  if (!trimmed || trimmed.length > MAX_URL_LEN) {
    return { ok: false, error: "URL is required." };
  }
  if (/[\r\n\u0000-\u001f\u007f]/.test(trimmed)) {
    return { ok: false, error: "Enter one valid link." };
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
  if (parsed.username || parsed.password) {
    return { ok: false, error: "Links with embedded credentials are not supported." };
  }
  if (!parsed.hostname) {
    return { ok: false, error: "URL must include a valid host." };
  }
  return { ok: true, url: parsed.toString() };
}

function isNonPublicHost(host) {
  const clean = String(host || "").toLowerCase().replace(/\.$/, "");
  if (!clean) return true;
  if (
    clean === "localhost" ||
    clean.endsWith(".localhost") ||
    clean.endsWith(".local") ||
    clean.endsWith(".internal") ||
    clean.endsWith(".lan") ||
    clean.endsWith(".home") ||
    clean.endsWith(".arpa")
  ) {
    return true;
  }
  const bare = clean.startsWith("[") && clean.endsWith("]") ? clean.slice(1, -1) : clean;
  if (bare === "::1" || bare === "::" || bare.includes(":")) {
    return true;
  }
  const ipv4 = bare.match(/^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/);
  if (ipv4) {
    const [a, b] = [Number(ipv4[1]), Number(ipv4[2])];
    if (
      a === 0 ||
      a === 10 ||
      a === 127 ||
      (a === 100 && b >= 64 && b <= 127) ||
      (a === 169 && b === 254) ||
      (a === 172 && b >= 16 && b <= 31) ||
      (a === 192 && b === 168) ||
      a >= 224
    ) {
      return true;
    }
  }
  return !clean.includes(".");
}

const KNOWN_NON_MEDIA_HOSTS = new Set([
  "github.com",
  "www.github.com",
  "gitlab.com",
  "www.gitlab.com",
  "google.com",
  "www.google.com",
  "bing.com",
  "www.bing.com",
  "duckduckgo.com",
  "www.duckduckgo.com",
  "developer.mozilla.org",
  "stackoverflow.com",
  "www.stackoverflow.com",
  "stackexchange.com",
  "wikipedia.org",
  "en.wikipedia.org",
  "ar.wikipedia.org",
  "docs.rs",
  "npmjs.com",
  "www.npmjs.com",
  "crates.io",
  "pypi.org",
]);

const KNOWN_NON_MEDIA_PATH_RE = /(?:^|\/)(?:docs|documentation|wiki|article|articles|blog|search|help|support|faq|issues|pull|pulls|releases|settings|account|login|signup|pricing|about|terms|privacy)(?:\/|$)/i;

export function isKnownNonMediaPage(rawUrl) {
  const checked = validateTargetUrl(rawUrl);
  if (!checked.ok) return false;
  let parsed;
  try {
    parsed = new URL(checked.url);
  } catch {
    return false;
  }
  const host = parsed.hostname.toLowerCase().replace(/\.$/, "");
  const pathLow = parsed.pathname.toLowerCase();
  if (DIRECT_MEDIA_EXTS.some((ext) => pathLow.endsWith(ext))) {
    return false;
  }
  if (
    KNOWN_NON_MEDIA_HOSTS.has(host) ||
    host.startsWith("docs.") ||
    host.endsWith(".readthedocs.io") ||
    host.endsWith(".wikipedia.org") ||
    /^www\.google\.[a-z.]{2,6}$/.test(host) ||
    /^google\.[a-z.]{2,6}$/.test(host)
  ) {
    return true;
  }
  return KNOWN_NON_MEDIA_PATH_RE.test(pathLow);
}

export function isPlausibleManualMediaUrl(rawUrl) {
  const checked = validateTargetUrl(rawUrl);
  if (!checked.ok) return { ok: false, isDirectMedia: false, url: "" };
  let parsed;
  try {
    parsed = new URL(checked.url);
  } catch {
    return { ok: false, isDirectMedia: false, url: "" };
  }
  if (isNonPublicHost(parsed.hostname)) {
    return { ok: false, isDirectMedia: false, url: "" };
  }
  const pathLow = parsed.pathname.toLowerCase();
  const isDirectMedia = DIRECT_MEDIA_EXTS.some((ext) => pathLow.endsWith(ext));
  if (!isDirectMedia && isKnownNonMediaPage(checked.url)) {
    return { ok: false, isDirectMedia: false, url: "" };
  }
  return { ok: true, isDirectMedia, url: parsed.toString() };
}

export function evaluateUrlEligibility(rawUrl) {
  const checked = validateTargetUrl(rawUrl);
  if (!checked.ok) {
    return {
      syntaxValid: false,
      recognizedKind: "none",
      directMedia: false,
      knownNonMedia: false,
      canDownload: false,
      canPreview: false,
      url: "",
      cls: null,
      reason: "invalid_url",
    };
  }
  const cls = classifyMediaUrl(checked.url);
  if (cls.kind === "clear") {
    return {
      syntaxValid: true,
      recognizedKind: "clear",
      directMedia: false,
      knownNonMedia: false,
      canDownload: true,
      canPreview: true,
      url: cls.ytInfo && cls.ytInfo.kind === "watch" && cls.ytInfo.listId
        ? cls.ytInfo.playlistUrl
        : cls.canonicalUrl,
      cls,
      reason: "ok",
    };
  }
  if (cls.kind === "ambiguous" && cls.directMedia) {
    return {
      syntaxValid: true,
      recognizedKind: "ambiguous",
      directMedia: true,
      knownNonMedia: false,
      canDownload: true,
      canPreview: true,
      url: cls.canonicalUrl,
      cls,
      reason: "direct_media",
    };
  }
  if (cls.kind === "ambiguous") {
    return {
      syntaxValid: true,
      recognizedKind: "ambiguous",
      directMedia: false,
      knownNonMedia: false,
      canDownload: false,
      canPreview: false,
      url: cls.canonicalUrl,
      cls,
      reason: "needs_probe",
    };
  }
  let parsed;
  try {
    parsed = new URL(checked.url);
  } catch {
    return {
      syntaxValid: false,
      recognizedKind: "none",
      directMedia: false,
      knownNonMedia: false,
      canDownload: false,
      canPreview: false,
      url: "",
      cls: null,
      reason: "invalid_url",
    };
  }
  if (isNonPublicHost(parsed.hostname)) {
    return {
      syntaxValid: false,
      recognizedKind: "none",
      directMedia: false,
      knownNonMedia: false,
      canDownload: false,
      canPreview: false,
      url: "",
      cls: null,
      reason: "invalid_url",
    };
  }
  if (isKnownNonMediaPage(checked.url)) {
    return {
      syntaxValid: true,
      recognizedKind: "none",
      directMedia: false,
      knownNonMedia: true,
      canDownload: false,
      canPreview: false,
      url: checked.url,
      cls: null,
      reason: "non_media_page",
    };
  }
  return {
    syntaxValid: true,
    recognizedKind: "none",
    directMedia: false,
    knownNonMedia: false,
    canDownload: false,
    canPreview: true,
    url: checked.url,
    cls: null,
    reason: "preview_only",
  };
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
  const info = parseYouTubeTabInfo(rawUrl);
  if (!info) return false;
  try {
    const parsed = new URL(String(rawUrl || ""));
    return parsed.protocol === "https:";
  } catch {
    return false;
  }
}

export function isAllowedMessageSender(
  sender,
  expectedExtId,
  { requireYouTubePage = false, requireTopFrame = false, requirePopup = false, popupUrlPrefix = "" } = {}
) {
  if (!sender || typeof sender !== "object") return false;
  if (!expectedExtId || sender.id !== expectedExtId) return false;
  if (requirePopup) {
    if (sender.tab) return false;
    const sUrl = String(sender.url || "");
    if (!popupUrlPrefix || !sUrl.startsWith(popupUrlPrefix)) return false;
    return true;
  }
  if (requireYouTubePage) {
    if (requireTopFrame && sender.frameId !== undefined && sender.frameId !== 0) {
      return false;
    }
    const origin = sender.tab?.url || sender.url || "";
    return isAllowedYouTubeOrigin(origin);
  }
  return true;
}

export function parseYouTubeTabInfo(rawUrl) {
  try {
    if (typeof rawUrl !== "string") return null;
    const trimmed = rawUrl.trim();
    if (!trimmed || /[\r\n]/.test(trimmed)) return null;
    const parsed = new URL(trimmed);
    if (parsed.protocol !== "https:" && parsed.protocol !== "http:") return null;
    if (parsed.username || parsed.password) return null;
    const host = parsed.hostname.toLowerCase().replace(/\.$/, "");
    const segs = parsed.pathname.split("/").filter(Boolean);

    if (host === "youtu.be") {
      if (segs.length !== 1 || !/^[A-Za-z0-9_-]{6,20}$/.test(segs[0])) return null;
      const vid = segs[0];
      const listRaw = parsed.searchParams.get("list") || "";
      const listId = /^[A-Za-z0-9_-]{6,80}$/.test(listRaw) ? listRaw : "";
      return {
        kind: "watch",
        id: vid,
        listId,
        videoUrl: `https://www.youtube.com/watch?v=${vid}`,
        playlistUrl: listId ? `https://www.youtube.com/watch?v=${vid}&list=${listId}` : "",
        thumbUrl: `https://i.ytimg.com/vi/${vid}/mqdefault.jpg`,
      };
    }

    if (
      host !== "youtube.com" &&
      host !== "www.youtube.com" &&
      host !== "m.youtube.com" &&
      host !== "music.youtube.com"
    ) {
      return null;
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

    if (segs.length === 2 && (segs[0] === "shorts" || segs[0] === "live")) {
      const vid = segs[1];
      if (!/^[A-Za-z0-9_-]{6,20}$/.test(vid)) return null;
      return {
        kind: segs[0],
        id: vid,
        listId: "",
        videoUrl:
          segs[0] === "shorts"
            ? `https://www.youtube.com/shorts/${vid}`
            : `https://www.youtube.com/live/${vid}`,
        playlistUrl: "",
        thumbUrl: `https://i.ytimg.com/vi/${vid}/mqdefault.jpg`,
      };
    }

    if (parsed.pathname === "/playlist") {
      const listRaw = parsed.searchParams.get("list") || "";
      if (!/^[A-Za-z0-9_-]{6,80}$/.test(listRaw)) return null;
      return {
        kind: "playlist",
        id: "",
        listId: listRaw,
        videoUrl: `https://www.youtube.com/playlist?list=${listRaw}`,
        playlistUrl: `https://www.youtube.com/playlist?list=${listRaw}`,
        thumbUrl: "",
      };
    }

    return null;
  } catch {
    return null;
  }
}

export function classifyMediaUrl(rawUrl) {
  const empty = {
    kind: "none",
    provider: null,
    canonicalUrl: "",
    playlistUrl: "",
    hasPlaylist: false,
    isPlaylistOnly: false,
    ytInfo: null,
    directMedia: false,
  };
  const checked = validateTargetUrl(rawUrl);
  if (!checked.ok) return empty;

  let parsed;
  try {
    parsed = new URL(checked.url);
  } catch {
    return empty;
  }
  const host = parsed.hostname.toLowerCase().replace(/\.$/, "");
  if (isNonPublicHost(host)) return empty;

  const segs = parsed.pathname.split("/").filter(Boolean);
  const cleanUrl = () => {
    const copy = new URL(parsed.toString());
    copy.hash = "";
    return copy.toString();
  };

  // 1. YouTube (youtube.com, www, m, music, youtu.be)
  if (
    host === "youtube.com" ||
    host === "www.youtube.com" ||
    host === "m.youtube.com" ||
    host === "music.youtube.com" ||
    host === "youtu.be"
  ) {
    const yt = parseYouTubeTabInfo(checked.url);
    if (!yt) return empty;
    return {
      kind: "clear",
      provider: "youtube",
      canonicalUrl: yt.videoUrl,
      playlistUrl: yt.playlistUrl,
      hasPlaylist: Boolean(yt.listId),
      isPlaylistOnly: yt.kind === "playlist",
      ytInfo: yt,
      directMedia: false,
    };
  }

  // 2. Vimeo & player.vimeo.com
  if (host === "vimeo.com" || host === "www.vimeo.com" || host === "player.vimeo.com") {
    const isNum = (s) => /^\d{5,15}$/.test(s);
    const isHash = (s) => /^[A-Za-z0-9]{6,32}$/.test(s);
    if (host === "player.vimeo.com") {
      if (segs[0] === "video" && isNum(segs[1] || "") && (segs.length === 2 || (segs.length === 3 && isHash(segs[2])))) {
        return { ...empty, kind: "clear", provider: "vimeo", canonicalUrl: cleanUrl() };
      }
      return empty;
    }
    if (segs.length === 1 && isNum(segs[0])) {
      return { ...empty, kind: "clear", provider: "vimeo", canonicalUrl: cleanUrl() };
    }
    if (segs.length === 2 && isNum(segs[0]) && isHash(segs[1])) {
      return { ...empty, kind: "clear", provider: "vimeo", canonicalUrl: cleanUrl() };
    }
    if (segs[0] === "video" && isNum(segs[1] || "") && (segs.length === 2 || (segs.length === 3 && isHash(segs[2])))) {
      return { ...empty, kind: "clear", provider: "vimeo", canonicalUrl: cleanUrl() };
    }
    if (segs[0] === "channels" && segs.length === 3 && segs[1].length > 0 && isNum(segs[2])) {
      return { ...empty, kind: "clear", provider: "vimeo", canonicalUrl: cleanUrl() };
    }
    if (segs[0] === "groups" && segs[2] === "videos" && segs.length === 4 && isNum(segs[3])) {
      return { ...empty, kind: "clear", provider: "vimeo", canonicalUrl: cleanUrl() };
    }
    if (segs[0] === "ondemand" && segs.length === 3 && segs[1].length > 0 && isNum(segs[2])) {
      return { ...empty, kind: "clear", provider: "vimeo", canonicalUrl: cleanUrl() };
    }
    return empty;
  }

  // 3. TikTok
  if (host === "tiktok.com" || host === "www.tiktok.com") {
    if (
      segs.length >= 3 &&
      /^@[A-Za-z0-9_.-]{1,64}$/.test(segs[0]) &&
      segs[1] === "video" &&
      /^\d{6,30}$/.test(segs[2])
    ) {
      return { ...empty, kind: "clear", provider: "tiktok", canonicalUrl: cleanUrl() };
    }
    return empty;
  }
  if (host === "vm.tiktok.com" || host === "vt.tiktok.com") {
    if (segs.length === 1 && /^[A-Za-z0-9_-]{5,32}$/.test(segs[0])) {
      return { ...empty, kind: "ambiguous", provider: "tiktok", canonicalUrl: cleanUrl() };
    }
    return empty;
  }

  // 4. X & Twitter (ambiguous status posts require confirmed playable media)
  if (
    host === "x.com" ||
    host === "www.x.com" ||
    host === "mobile.x.com" ||
    host === "twitter.com" ||
    host === "www.twitter.com" ||
    host === "mobile.twitter.com"
  ) {
    if (segs.length >= 4 && segs[0] === "i" && segs[1] === "web" && segs[2] === "status" && /^\d{5,30}$/.test(segs[3])) {
      return { ...empty, kind: "ambiguous", provider: "x", canonicalUrl: cleanUrl() };
    }
    if (
      segs.length >= 3 &&
      !X_RESERVED_USERS.has(segs[0].toLowerCase()) &&
      /^[A-Za-z0-9_]{1,32}$/.test(segs[0]) &&
      segs[1] === "status" &&
      /^\d{5,30}$/.test(segs[2])
    ) {
      if (segs.length === 3 || (segs.length === 5 && segs[3] === "video" && /^\d+$/.test(segs[4]))) {
        return { ...empty, kind: "ambiguous", provider: "x", canonicalUrl: cleanUrl() };
      }
    }
    return empty;
  }

  // 5. Instagram
  if (host === "instagram.com" || host === "www.instagram.com") {
    if (segs.length >= 2 && (segs[0] === "reel" || segs[0] === "reels" || segs[0] === "tv") && /^[A-Za-z0-9_-]{5,40}$/.test(segs[1])) {
      return { ...empty, kind: "clear", provider: "instagram", canonicalUrl: cleanUrl() };
    }
    if (segs.length >= 2 && segs[0] === "p" && /^[A-Za-z0-9_-]{5,40}$/.test(segs[1])) {
      return { ...empty, kind: "ambiguous", provider: "instagram", canonicalUrl: cleanUrl() };
    }
    return empty;
  }

  // 6. Facebook & fb.watch
  if (host === "facebook.com" || host === "www.facebook.com" || host === "m.facebook.com") {
    if (parsed.pathname === "/watch" || parsed.pathname === "/watch/") {
      const v = parsed.searchParams.get("v") || "";
      if (/^\d{5,30}$/.test(v)) {
        return { ...empty, kind: "clear", provider: "facebook", canonicalUrl: cleanUrl() };
      }
      return empty;
    }
    if (segs.length >= 2 && segs[0] === "reel" && /^[A-Za-z0-9_-]{5,30}$/.test(segs[1])) {
      return { ...empty, kind: "clear", provider: "facebook", canonicalUrl: cleanUrl() };
    }
    const vidIdx = segs.indexOf("videos");
    if (vidIdx >= 0 && segs.length > vidIdx + 1) {
      const tail = segs[segs.length - 1];
      if (/^\d{5,30}$/.test(tail)) {
        return { ...empty, kind: "clear", provider: "facebook", canonicalUrl: cleanUrl() };
      }
    }
    return empty;
  }
  if (host === "fb.watch") {
    if (segs.length === 1 && /^[A-Za-z0-9_-]{5,40}$/.test(segs[0])) {
      return { ...empty, kind: "ambiguous", provider: "facebook", canonicalUrl: cleanUrl() };
    }
    return empty;
  }

  // 7. Twitch & clips.twitch.tv
  if (host === "clips.twitch.tv") {
    if (segs.length === 1 && /^[A-Za-z0-9_-]{6,100}$/.test(segs[0]) && !TWITCH_RESERVED_PATHS.has(segs[0].toLowerCase())) {
      return { ...empty, kind: "clear", provider: "twitch", canonicalUrl: cleanUrl() };
    }
    return empty;
  }
  if (host === "twitch.tv" || host === "www.twitch.tv" || host === "m.twitch.tv") {
    if (segs.length === 2 && segs[0] === "videos" && /^\d{5,20}$/.test(segs[1])) {
      return { ...empty, kind: "clear", provider: "twitch", canonicalUrl: cleanUrl() };
    }
    if (
      segs.length === 3 &&
      /^[A-Za-z0-9_]{2,32}$/.test(segs[0]) &&
      !TWITCH_RESERVED_PATHS.has(segs[0].toLowerCase()) &&
      segs[1] === "clip" &&
      /^[A-Za-z0-9_-]{6,100}$/.test(segs[2])
    ) {
      return { ...empty, kind: "clear", provider: "twitch", canonicalUrl: cleanUrl() };
    }
    if (
      segs.length === 1 &&
      /^[A-Za-z0-9_]{2,32}$/.test(segs[0]) &&
      !TWITCH_RESERVED_PATHS.has(segs[0].toLowerCase())
    ) {
      return { ...empty, kind: "ambiguous", provider: "twitch", canonicalUrl: cleanUrl() };
    }
    return empty;
  }

  // 8. Reddit & v.redd.it
  if (host === "v.redd.it") {
    if (segs.length === 1 && /^[A-Za-z0-9_-]{5,32}$/.test(segs[0])) {
      return { ...empty, kind: "clear", provider: "reddit", canonicalUrl: cleanUrl() };
    }
    return empty;
  }
  if (host === "reddit.com" || host === "www.reddit.com" || host === "old.reddit.com") {
    if (
      segs.length >= 4 &&
      segs[0] === "r" &&
      /^[A-Za-z0-9_]{2,40}$/.test(segs[1]) &&
      segs[2] === "comments" &&
      /^[A-Za-z0-9]{4,16}$/.test(segs[3])
    ) {
      return { ...empty, kind: "ambiguous", provider: "reddit", canonicalUrl: cleanUrl() };
    }
    if (segs.length >= 2 && segs[0] === "comments" && /^[A-Za-z0-9]{4,16}$/.test(segs[1])) {
      return { ...empty, kind: "ambiguous", provider: "reddit", canonicalUrl: cleanUrl() };
    }
    return empty;
  }

  // 9. Dailymotion & dai.ly
  if (host === "dailymotion.com" || host === "www.dailymotion.com") {
    if (segs.length === 2 && segs[0] === "video" && /^[A-Za-z0-9_-]{4,32}$/.test(segs[1])) {
      return { ...empty, kind: "clear", provider: "dailymotion", canonicalUrl: cleanUrl() };
    }
    if (segs.length === 3 && segs[0] === "embed" && segs[1] === "video" && /^[A-Za-z0-9_-]{4,32}$/.test(segs[2])) {
      return { ...empty, kind: "clear", provider: "dailymotion", canonicalUrl: cleanUrl() };
    }
    return empty;
  }
  if (host === "dai.ly") {
    if (segs.length === 1 && /^[A-Za-z0-9_-]{4,32}$/.test(segs[0])) {
      return { ...empty, kind: "clear", provider: "dailymotion", canonicalUrl: cleanUrl() };
    }
    return empty;
  }

  // 10. SoundCloud
  if (host === "soundcloud.com" || host === "www.soundcloud.com" || host === "m.soundcloud.com") {
    if (segs.length === 2) {
      const a = segs[0].toLowerCase();
      const b = segs[1].toLowerCase();
      if (!SOUNDCLOUD_RESERVED_FIRST.has(a) && !SOUNDCLOUD_RESERVED_SECOND.has(b) && /^[A-Za-z0-9_-]{1,80}$/.test(segs[0]) && /^[A-Za-z0-9_.-]{1,120}$/.test(segs[1])) {
        return { ...empty, kind: "ambiguous", provider: "soundcloud", canonicalUrl: cleanUrl() };
      }
    }
    if (segs.length === 3 && segs[1].toLowerCase() === "sets") {
      const a = segs[0].toLowerCase();
      if (!SOUNDCLOUD_RESERVED_FIRST.has(a) && /^[A-Za-z0-9_-]{1,80}$/.test(segs[0]) && /^[A-Za-z0-9_.-]{1,120}$/.test(segs[2])) {
        return { ...empty, kind: "ambiguous", provider: "soundcloud", canonicalUrl: cleanUrl(), hasPlaylist: true, isPlaylistOnly: true };
      }
    }
    return empty;
  }

  // Direct media links (for explicit manual paste beyond provider table)
  const pathLow = parsed.pathname.toLowerCase();
  if (DIRECT_MEDIA_EXTS.some((ext) => pathLow.endsWith(ext))) {
    return {
      ...empty,
      kind: "ambiguous",
      provider: "direct",
      canonicalUrl: cleanUrl(),
      directMedia: true,
    };
  }

  return empty;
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
    detail: raw || (ar ? "افتح ReelFinch لربط الإضافة." : "Open ReelFinch to connect the extension."),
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

export function makeDedupFingerprint({ url, scope = "single", mode = "video", quality = "1080", folderId = "" }) {
  return `${String(url).trim()}|${String(scope || "single").trim().toLowerCase()}|${String(mode).trim().toLowerCase()}|${String(quality).trim().toLowerCase()}|${String(folderId).trim()}`;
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
  if (low === "best") return "best";
  if (/^\d{3,4}$/.test(low)) {
    const h = Number.parseInt(low, 10);
    if (h >= 144 && h <= 8640) {
      return String(h);
    }
  }
  return null;
}

export function formatCompactBytes(bytes) {
  if (bytes === null || bytes === undefined) return "";
  const n = Number(bytes);
  if (!Number.isFinite(n) || n <= 0) return "";
  if (n >= 1024 * 1024 * 1024) {
    return `${(n / (1024 * 1024 * 1024)).toFixed(2)} GB`;
  }
  if (n >= 1024 * 1024) {
    const mb = n / (1024 * 1024);
    return `${mb >= 100 ? mb.toFixed(0) : mb.toFixed(1)} MB`;
  }
  return `${Math.max(1, Math.round(n / 1024))} KB`;
}

export function sanitizeProbeResponse(res) {
  if (!res || typeof res !== "object") {
    return { ok: false, requestId: "", errorCode: "probe_unavailable", appRunning: false };
  }
  const requestId = typeof res.request_id === "string" ? res.request_id.slice(0, 64) : "";
  if (res.ok !== true) {
    const allowedErrs = new Set([
      "invalid_url",
      "extension_disabled",
      "no_media",
      "probe_busy",
      "probe_timeout",
      "cancelled",
      "probe_unavailable",
      "policy_blocked",
      "host_missing",
    ]);
    const rawErr = typeof res.error === "string" ? res.error : "probe_unavailable";
    return {
      ok: false,
      requestId,
      errorCode: allowedErrs.has(rawErr) ? rawErr : "probe_unavailable",
      appRunning: res.app_running !== false,
    };
  }
  const isLive = Boolean(res.is_live);
  const isPlaylist = Boolean(res.is_playlist);
  const isAudioOnly = Boolean(res.is_audio_only);
  const rawList = Array.isArray(res.available_qualities) ? res.available_qualities : [];
  const seenHeights = new Set();
  const videos = [];
  let mp3 = null;

  for (const item of rawList) {
    if (!item || typeof item !== "object" || typeof item.id !== "string") continue;
    const rawSize = item.filesize_approx;
    const size =
      !isLive &&
      !isPlaylist &&
      typeof rawSize === "number" &&
      Number.isInteger(rawSize) &&
      rawSize > 0 &&
      rawSize <= MAX_SAFE_BYTES
        ? rawSize
        : null;

    if (item.id === "mp3" && (item.height === null || item.height === undefined)) {
      if (!mp3) {
        mp3 = { id: "mp3", height: null, filesize_approx: size };
      }
      continue;
    }
    const h = item.height;
    if (
      typeof h === "number" &&
      Number.isInteger(h) &&
      h >= 144 &&
      h <= 8640 &&
      item.id === String(h) &&
      !seenHeights.has(h)
    ) {
      seenHeights.add(h);
      videos.push({ id: String(h), height: h, filesize_approx: size });
    }
  }

  videos.sort((a, b) => b.height - a.height);
  const trimmedVideos = videos.slice(0, 64);
  const availableQualities = isAudioOnly ? [] : [...trimmedVideos];
  if (mp3) availableQualities.push(mp3);

  const hasVideo = trimmedVideos.length > 0 && !isAudioOnly;
  const hasAudio = isAudioOnly && Boolean(mp3);
  if (!hasVideo && !hasAudio && !isPlaylist) {
    return { ok: false, requestId, errorCode: "no_media", appRunning: true };
  }

  return {
    ok: true,
    requestId,
    isLive,
    isPlaylist,
    isAudioOnly: isAudioOnly && !hasVideo,
    availableQualities,
  };
}

export function pickQualityChoice(videoQualities, preferredId) {
  if (!Array.isArray(videoQualities) || videoQualities.length === 0) {
    return normalizeQualityChoice(preferredId) || "1080";
  }
  if (preferredId === "best") return "best";
  const prefNorm = normalizeQualityChoice(preferredId);
  if (prefNorm && prefNorm !== "best" && videoQualities.some((q) => q.id === prefNorm)) {
    return prefNorm;
  }
  const targetH = Number.parseInt(prefNorm || "1080", 10);
  const sorted = [...videoQualities].sort((a, b) => b.height - a.height);
  if (Number.isFinite(targetH)) {
    const atOrBelow = sorted.find((q) => q.height <= targetH);
    if (atOrBelow) return atOrBelow.id;
  }
  return sorted[0].id;
}

export function partitionQualityChips(videoQualities, selectedId) {
  if (!Array.isArray(videoQualities) || videoQualities.length === 0) {
    return { primary: [], overflow: [] };
  }
  const commonOrder = [1080, 720, 480];
  const byHeight = new Map(videoQualities.map((q) => [q.height, q]));
  const ordered = [];
  const used = new Set();

  for (const h of commonOrder) {
    const hit = byHeight.get(h);
    if (hit && !used.has(hit.id)) {
      ordered.push(hit);
      used.add(hit.id);
    }
  }
  const restDesc = videoQualities
    .filter((q) => !used.has(q.id))
    .sort((a, b) => b.height - a.height);
  const all = [...ordered, ...restDesc];

  if (all.length <= 4) {
    return { primary: all, overflow: [] };
  }

  let primary = all.slice(0, 3);
  const selItem = all.find((q) => q.id === selectedId);
  if (selItem && !primary.some((q) => q.id === selItem.id)) {
    primary.push(selItem);
  } else if (all[3]) {
    primary.push(all[3]);
  }
  const primarySet = new Set(primary.map((q) => q.id));
  const overflow = videoQualities
    .filter((q) => !primarySet.has(q.id))
    .sort((a, b) => b.height - a.height);
  return { primary, overflow };
}

export async function probeMediaViaNative({
  sendNative,
  url,
  scope = "single",
  requestId = "",
  browser = "",
  lang = "en",
}) {
  const checked = validateTargetUrl(url);
  if (!checked.ok) {
    return { ok: false, requestId, errorCode: "invalid_url", appRunning: true };
  }
  const cleanScope = scope === "playlist" ? "playlist" : "single";
  const reqId = requestId || `p_${Date.now()}_${Math.random().toString(16).slice(2, 8)}`;
  try {
    const res = await sendNative({
      action: "probe",
      request_id: reqId,
      url: checked.url,
      scope: cleanScope,
      browser: browser || undefined,
      lang,
    });
    return sanitizeProbeResponse({ ...res, request_id: res?.request_id || reqId });
  } catch (err) {
    const classified = classifyNativeError(err, lang);
    return {
      ok: false,
      requestId: reqId,
      errorCode:
        classified.code === "policy_blocked" || classified.code === "host_missing"
          ? classified.code
          : "probe_unavailable",
      appRunning: false,
    };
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
  scope = "single",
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

  const normMode = String(mode).trim().toLowerCase();
  const normScope = scope === "playlist" ? "playlist" : "single";
  const normQuality = normMode === "audio" ? "mp3" : normalizeQualityChoice(quality) || "1080";

  const fingerprint = makeDedupFingerprint({
    url: checked.url,
    scope: normScope,
    mode: normMode,
    quality: normQuality,
    folderId,
  });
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
      mode: normMode,
      quality: normQuality,
      title: title ? String(title).trim() : undefined,
      folder_id: folderId ? String(folderId).trim() : undefined,
      scope: normScope,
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

  const errCode = body?.error || "enqueue_failed";
  return {
    outcome: errCode,
    confirmed: false,
    errorCode: errCode,
    detail: body?.message || (lang === "ar" ? "تعذر تسليم الرابط إلى ReelFinch." : "Could not deliver link to ReelFinch."),
  };
}
