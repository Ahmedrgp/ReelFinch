// ReelFinch YouTube Companion Content Script (RF29)
// Scoped to https://www.youtube.com/* and https://m.youtube.com/* inside a closed Shadow DOM.
// Zero tokens, zero loopback HTTP addresses, and zero raw filesystem paths ever enter this script.

(() => {
  const HOST_ID = "reelfinch-yt-anchor-host";
  const SNOOZE_KEY = "rf_yt_snoozed_session";
  const PROBE_DEADLINE_MS = 14000;

  let shadowHost = null;
  let shadowRoot = null;
  let currentVideoUrl = "";
  let currentPlaylistUrl = "";
  let currentVideoId = "";
  let currentListId = "";
  let currentKind = "watch";
  let popoverOpen = false;
  let optionsMenuOpen = false;
  let qualityOverflowOpen = false;
  let pageHidden = false;
  let globallyDisabled = false;
  let foldersCache = [];
  let hostBlockState = "";
  let hostBlockDetail = "";
  let currentLang = "en";
  let selectedQuality = "1080";
  let selectedMode = "video";
  let selectedScope = "single";
  let selectedFolderId = "";
  let audioOnlyLock = false;
  let userDeliberateQuality = false;
  let probeGen = 0;
  let probeState = "idle"; // "idle" | "loading" | "settled" | "fallback"
  let probeResult = null;
  let lastOutcome = null;
  let pickerBusy = false;
  let sending = false;
  let observer = null;
  let lastHref = location.href;

  const I18N = {
    en: {
      btnLabel: "ReelFinch",
      btnTitle: "Send to ReelFinch",
      quality: "Quality",
      qualityPref: "Preferred quality",
      estimatedSize: "Estimated size",
      moreQualities: "More qualities",
      mode: "Format",
      videoMp4: "MP4",
      audioMp3: "MP3",
      scope: "Scope",
      thisVideo: "This video",
      fullPlaylist: "Full playlist",
      folder: "Folder",
      defaultFolder: "Default folder",
      browseFolder: "Browse folder",
      download: "Download",
      preview: "Preview in app",
      moreOptions: "Hide options",
      hidePage: "Hide here",
      snoozeSession: "Hide session",
      disableBtn: "Turn off",
      openQueue: "Open queue",
      confirmed: "Added to queue",
      duplicate: "Already in queue",
      openedPreview: "Opened in preview",
      disabled: "Enable browser access in ReelFinch Settings.",
      folderUnavailable: "Selected folder is missing or disconnected.",
      pickerBusy: "A folder dialog is already open.",
      policyBlocked: "Browser policy blocked the connection to ReelFinch.",
      hostMissing: "Open ReelFinch to connect the extension.",
      error: "Could not send to ReelFinch.",
      openQueueFailed: "Could not open ReelFinch queue.",
      folderSaved: "Folder selected:",
      best: "Best",
      fallbackTitle: "YouTube video",
    },
    ar: {
      btnLabel: "ReelFinch",
      btnTitle: "إرسال إلى ReelFinch",
      quality: "الجودة",
      qualityPref: "الجودة المفضلة",
      estimatedSize: "الحجم التقديري",
      moreQualities: "جودات أخرى",
      mode: "الصيغة",
      videoMp4: "MP4",
      audioMp3: "MP3",
      scope: "النطاق",
      thisVideo: "هذا الفيديو",
      fullPlaylist: "القائمة كاملة",
      folder: "المجلد",
      defaultFolder: "المجلد الافتراضي",
      browseFolder: "اختيار مجلد",
      download: "تنزيل",
      preview: "معاينة في التطبيق",
      moreOptions: "خيارات الإخفاء",
      hidePage: "إخفاء هنا",
      snoozeSession: "إخفاء الجلسة",
      disableBtn: "إيقاف الزر",
      openQueue: "فتح الطابور",
      confirmed: "تمت الإضافة للطابور",
      duplicate: "موجود في الطابور",
      openedPreview: "تم الفتح في المعاينة",
      disabled: "فعّل الوصول من المتصفح في إعدادات ReelFinch.",
      folderUnavailable: "المجلد المختار غير موجود أو تم فصله.",
      pickerBusy: "نافذة اختيار المجلد مفتوحة بالفعل.",
      policyBlocked: "منعت سياسة المتصفح الاتصال بـ ReelFinch.",
      hostMissing: "افتح ReelFinch لربط الإضافة.",
      error: "تعذر الإرسال إلى ReelFinch.",
      openQueueFailed: "تعذر فتح طابور ReelFinch.",
      folderSaved: "تم اختيار المجلد:",
      best: "الأفضل",
      fallbackTitle: "فيديو YouTube",
    },
  };

  function normalizeQuality(raw) {
    const low = String(raw || "").trim().toLowerCase().replace(/p$/, "");
    if (low === "best") return "best";
    if (/^\d{3,4}$/.test(low)) {
      const h = Number.parseInt(low, 10);
      if (h >= 144 && h <= 8640) return String(h);
    }
    return null;
  }

  function formatCompactBytes(bytes) {
    if (bytes === null || bytes === undefined) return "";
    const n = Number(bytes);
    if (!Number.isFinite(n) || n <= 0) return "";
    if (n >= 1024 * 1024 * 1024) return `${(n / (1024 * 1024 * 1024)).toFixed(2)} GB`;
    if (n >= 1024 * 1024) {
      const mb = n / (1024 * 1024);
      return `${mb >= 100 ? mb.toFixed(0) : mb.toFixed(1)} MB`;
    }
    return `${Math.max(1, Math.round(n / 1024))} KB`;
  }

  function pickQuality(videos, preferredId) {
    if (!Array.isArray(videos) || videos.length === 0) return normalizeQuality(preferredId) || "1080";
    if (preferredId === "best") return "best";
    const norm = normalizeQuality(preferredId);
    if (norm && norm !== "best" && videos.some((q) => q.id === norm)) return norm;
    const targetH = Number.parseInt(norm || "1080", 10);
    const sorted = [...videos].sort((a, b) => b.height - a.height);
    if (Number.isFinite(targetH)) {
      const hit = sorted.find((q) => q.height <= targetH);
      if (hit) return hit.id;
    }
    return sorted[0].id;
  }

  function partitionChips(videos, selectedId) {
    if (!Array.isArray(videos) || videos.length === 0) return { primary: [], overflow: [] };
    const common = [1080, 720, 480];
    const byH = new Map(videos.map((q) => [q.height, q]));
    const ordered = [];
    const used = new Set();
    for (const h of common) {
      const item = byH.get(h);
      if (item && !used.has(item.id)) {
        ordered.push(item);
        used.add(item.id);
      }
    }
    const rest = videos.filter((q) => !used.has(q.id)).sort((a, b) => b.height - a.height);
    const all = [...ordered, ...rest];
    if (all.length <= 4) return { primary: all, overflow: [] };
    const primary = all.slice(0, 3);
    const sel = all.find((q) => q.id === selectedId);
    if (sel && !primary.some((q) => q.id === sel.id)) primary.push(sel);
    else if (all[3]) primary.push(all[3]);
    const pSet = new Set(primary.map((q) => q.id));
    const overflow = videos.filter((q) => !pSet.has(q.id)).sort((a, b) => b.height - a.height);
    return { primary, overflow };
  }

  function extractYouTubeInfo(href) {
    try {
      const u = new URL(href);
      const path = u.pathname || "";
      if (path.startsWith("/watch")) {
        const v = u.searchParams.get("v");
        if (v && /^[A-Za-z0-9_-]{6,20}$/.test(v)) {
          const listRaw = u.searchParams.get("list") || "";
          const listId = /^[A-Za-z0-9_-]{6,80}$/.test(listRaw) ? listRaw : "";
          return {
            kind: "watch",
            id: v,
            listId,
            url: `https://www.youtube.com/watch?v=${v}`,
            playlistUrl: listId ? `https://www.youtube.com/watch?v=${v}&list=${listId}` : "",
          };
        }
      }
      const m = path.match(/^\/shorts\/([A-Za-z0-9_-]{6,20})/);
      if (m) {
        return {
          kind: "shorts",
          id: m[1],
          listId: "",
          url: `https://www.youtube.com/shorts/${m[1]}`,
          playlistUrl: "",
        };
      }
    } catch {
      return null;
    }
    return null;
  }

  function extractVideoTitle() {
    const dict = I18N[currentLang] || I18N.en;
    const selectors = currentKind === "shorts"
      ? [
          "ytd-reel-video-renderer[is-active] h2.title yt-formatted-string",
          "ytd-reel-video-renderer[is-active] .ytShortsVideoTitleViewModelShortsVideoTitle",
          "ytd-reel-video-renderer[is-active] h2",
        ]
      : [
          "ytd-watch-metadata #title h1 yt-formatted-string",
          "ytd-watch-metadata h1 yt-formatted-string",
          "h1.ytd-watch-metadata yt-formatted-string",
          "ytd-watch-metadata h1",
        ];
    for (const sel of selectors) {
      const el = document.querySelector(sel);
      const txt = el?.textContent?.replace(/\s+/g, " ").trim() || "";
      if (txt.length > 0) return txt;
    }
    const fromDoc = (document.title || "")
      .replace(/^\(\d+\)\s*/, "")
      .replace(/ - YouTube$/i, "")
      .trim();
    return fromDoc || dict.fallbackTitle;
  }

  function detectYouTubeDark() {
    if (document.documentElement.hasAttribute("dark")) return true;
    for (const el of [document.body, document.documentElement]) {
      if (!el) continue;
      const bg = getComputedStyle(el).backgroundColor || "";
      const m = bg.match(/rgba?\((\d+),\s*(\d+),\s*(\d+)(?:,\s*([\d.]+))?/);
      if (!m) continue;
      const alpha = m[4] !== undefined ? Number(m[4]) : 1;
      if (alpha < 0.5) continue;
      const lum = Number(m[1]) * 0.299 + Number(m[2]) * 0.587 + Number(m[3]) * 0.114;
      return lum < 128;
    }
    return false;
  }

  function detectRtl() {
    return currentLang === "ar" || document.documentElement.dir === "rtl";
  }

  function isFullscreen() {
    return Boolean(document.fullscreenElement || document.webkitFullscreenElement);
  }

  function findSafeAnchor(kind) {
    if (kind === "watch") {
      const candidates = [
        "#actions #actions-inner #menu ytd-menu-renderer #top-level-buttons-computed",
        "#top-level-buttons-computed",
        "ytd-watch-metadata #actions #menu",
        "#above-the-fold #actions",
      ];
      for (const sel of candidates) {
        const el = document.querySelector(sel);
        if (el && !el.closest(".html5-video-player") && el.getBoundingClientRect().width >= 40) {
          return el;
        }
      }
      return null;
    }
    if (kind === "shorts") {
      const shortsRail = document.querySelector("ytd-reel-video-renderer[is-active] #actions, #actions.ytd-reel-player-overlay-renderer");
      if (shortsRail && !shortsRail.closest(".html5-video-player")) {
        return shortsRail;
      }
      return null;
    }
    return null;
  }

  function removeHost() {
    probeGen += 1;
    if (shadowHost && shadowHost.parentNode) {
      shadowHost.parentNode.removeChild(shadowHost);
    }
    shadowHost = null;
    shadowRoot = null;
    popoverOpen = false;
    optionsMenuOpen = false;
    qualityOverflowOpen = false;
  }

  function finchSvg(size = 18) {
    return `<svg viewBox="0 0 100 100" width="${size}" height="${size}" aria-hidden="true" fill="none">
      <polygon points="4,76 34,40 44,60 10,80" fill="#DC5610" />
      <polygon points="4,76 10,80 30,69 34,54" fill="#B03806" />
      <polygon points="29,61 59,59 28,96 25,90" fill="#DC5610" />
      <polygon points="28,96 59,59 47,76" fill="#B03806" />
      <polygon points="39,26 74,29 59,65 23,67 31,40" fill="#FF812D" />
      <polygon points="74,29 78,46 59,65" fill="#DC5610" />
      <polygon points="74,29 56,47 59,65" fill="#F46C18" />
      <polygon points="39,26 62,16 74,29 54,32" fill="#FF9644" />
      <polygon points="48,10 71,8 84,15 62,19 39,26" fill="#FF9644" />
      <polygon points="62,19 84,15 96,25 75,28 74,29" fill="#FF812D" />
      <polygon points="75,28 96,25 78,22" fill="#B03806" />
      <polygon points="25,65 58,58 68,34 40,46" fill="#9E2F04" />
      <polygon points="26,63 40,37 66,35 48,50" fill="#FFB26B" />
      <polygon points="34,47 40,37 66,35 48,46" fill="#FFE1C2" />
    </svg>`;
  }

  function folderSvg() {
    return `<svg viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <path d="M3.5 7.5a2 2 0 0 1 2-2H9l2 2h7.5a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2Z" />
    </svg>`;
  }

  function moreSvg() {
    return `<svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor" aria-hidden="true">
      <circle cx="5.5" cy="12" r="1.75" />
      <circle cx="12" cy="12" r="1.75" />
      <circle cx="18.5" cy="12" r="1.75" />
    </svg>`;
  }

  function fontCss() {
    try {
      if (typeof chrome !== "undefined" && chrome?.runtime?.getURL) {
        const ca = chrome.runtime.getURL("fonts/cairo-arabic.woff2");
        const pj = chrome.runtime.getURL("fonts/plus-jakarta-sans-latin.woff2");
        return `
          @font-face { font-family: 'RFCairo'; src: url('${ca}') format('woff2'); font-weight: 400 700; font-display: swap; }
          @font-face { font-family: 'RFPJS'; src: url('${pj}') format('woff2'); font-weight: 400 700; font-display: swap; }
        `;
      }
    } catch {
      // Fallback system font in non-extension DOM harness.
    }
    return "";
  }

  function persistChoices() {
    if (typeof chrome !== "undefined" && chrome?.storage?.local) {
      void chrome.storage.local.set({
        ytPrefQuality: selectedQuality,
        ytPrefMode: selectedMode,
        ytPrefFolderId: selectedFolderId,
      });
    }
  }

  function placePopover() {
    const btn = shadowRoot?.getElementById("rf-btn-toggle");
    const pop = shadowRoot?.getElementById("rf-popover");
    if (!btn || !pop) return;
    if (pop.showPopover && !pop.matches(":popover-open")) pop.showPopover();
    const b = btn.getBoundingClientRect();
    const gap = 6;
    const edge = 12;
    const width = pop.offsetWidth;
    const height = pop.offsetHeight;
    const fitsBelow = b.bottom + gap + height + edge <= window.innerHeight;
    const top = fitsBelow || b.top - gap - height < edge ? b.bottom + gap : b.top - gap - height;
    const left = detectRtl() ? b.left : b.right - width;
    pop.style.top = `${Math.max(edge, Math.min(top, window.innerHeight - height - edge))}px`;
    pop.style.left = `${Math.max(edge, Math.min(left, window.innerWidth - width - edge))}px`;
  }

  function followButton() {
    if (!popoverOpen || !shadowRoot) return;
    const b = shadowRoot.getElementById("rf-btn-toggle")?.getBoundingClientRect();
    if (!b || b.bottom < 0 || b.top > window.innerHeight) {
      popoverOpen = false;
      optionsMenuOpen = false;
      probeGen += 1;
      renderUI();
      return;
    }
    placePopover();
  }

  function activeRecoveryLine(dict) {
    if (hostBlockState === "disabled") return dict.disabled;
    if (hostBlockState === "policy_blocked") return hostBlockDetail || dict.policyBlocked;
    if (hostBlockState === "host_missing") return hostBlockDetail || dict.hostMissing;
    return "";
  }

  function renderQualityMarkup(dict, isAudio, isPlaylist) {
    const isLoading = probeState === "loading";
    const hasReal = probeState === "settled" && probeResult && probeResult.ok;
    const isLive = Boolean(hasReal && probeResult.isLive);

    const makeBtn = ({ id, label, sizeBytes, shimmer, active }) => {
      const sizeStr = formatCompactBytes(sizeBytes);
      const aria = sizeStr ? `${label}, ${dict.estimatedSize} ${sizeStr}` : label;
      const subHtml = shimmer
        ? `<span class="rf-size-shimmer" aria-hidden="true"></span>`
        : sizeStr
        ? `<span class="rf-pill-size">${escapeHtml(sizeStr)}</span>`
        : "";
      return `<button type="button" class="rf-pill${active ? " active" : ""}" role="radio" aria-checked="${String(active)}" aria-label="${escapeAttr(aria)}" data-rf-quality="${escapeAttr(id)}" id="rf-q-${escapeAttr(id)}">
        <span class="rf-pill-top">${escapeHtml(label)}</span>
        ${subHtml}
      </button>`;
    };

    if (isAudio || audioOnlyLock) {
      const mp3Entry = hasReal
        ? probeResult.availableQualities.find((q) => q.id === "mp3")
        : null;
      return `
        <div class="rf-field">
          <span class="rf-label">${escapeHtml(dict.quality)}</span>
          <div class="rf-pills" role="radiogroup" aria-label="${escapeAttr(dict.quality)}">
            ${makeBtn({
              id: "mp3",
              label: "MP3",
              sizeBytes: isPlaylist || isLive ? null : mp3Entry?.filesize_approx ?? null,
              shimmer: isLoading && !isPlaylist,
              active: true,
            })}
          </div>
        </div>
      `;
    }

    const videos = hasReal ? probeResult.availableQualities.filter((q) => q.height !== null) : [];
    if (hasReal && videos.length > 0 && !isPlaylist) {
      const { primary, overflow } = partitionChips(videos, selectedQuality);
      const chips = [];
      if (selectedQuality === "best") {
        chips.push(makeBtn({ id: "best", label: dict.best, sizeBytes: null, shimmer: false, active: true }));
      }
      for (const q of primary) {
        chips.push(
          makeBtn({
            id: q.id,
            label: `${q.height}p`,
            sizeBytes: isLive ? null : q.filesize_approx,
            shimmer: false,
            active: selectedQuality === q.id,
          })
        );
      }
      if (overflow.length > 0) {
        chips.push(
          `<button type="button" class="rf-pill rf-pill-more" id="rf-btn-more-qualities" aria-expanded="${String(qualityOverflowOpen)}" aria-controls="rf-qual-overflow" aria-label="${escapeAttr(dict.moreQualities)}" title="${escapeAttr(dict.moreQualities)}">${moreSvg()}</button>`
        );
      }
      const overflowHtml = overflow.length > 0 && qualityOverflowOpen
        ? `<div class="rf-pills rf-pills-overflow" id="rf-qual-overflow">${overflow
            .map((q) =>
              makeBtn({
                id: q.id,
                label: `${q.height}p`,
                sizeBytes: isLive ? null : q.filesize_approx,
                shimmer: false,
                active: selectedQuality === q.id,
              })
            )
            .join("")}</div>`
        : "";
      return `
        <div class="rf-field">
          <span class="rf-label">${escapeHtml(dict.quality)}</span>
          <div class="rf-pills" role="radiogroup" aria-label="${escapeAttr(dict.quality)}">${chips.join("")}</div>
          ${overflowHtml}
        </div>
      `;
    }

    const fallbackIds = ["best", "1080", "720", "480"];
    if (!fallbackIds.includes(selectedQuality) && normalizeQuality(selectedQuality)) {
      fallbackIds.push(selectedQuality);
    }
    const labelText = isLoading ? dict.quality : dict.qualityPref;
    const chips = fallbackIds.map((qid) =>
      makeBtn({
        id: qid,
        label: qid === "best" ? dict.best : `${qid}p`,
        sizeBytes: null,
        shimmer: isLoading && !isPlaylist && qid !== "best",
        active: selectedQuality === qid,
      })
    );
    return `
      <div class="rf-field">
        <span class="rf-label">${escapeHtml(labelText)}</span>
        <div class="rf-pills" role="radiogroup" aria-label="${escapeAttr(labelText)}">${chips.join("")}</div>
      </div>
    `;
  }

  function renderUI(restoreFocusId = "") {
    if (!shadowRoot) return;
    const dict = I18N[currentLang] || I18N.en;
    const dark = detectYouTubeDark();
    const rtl = detectRtl();
    const videoTitle = extractVideoTitle();
    const hasPlaylist = currentKind === "watch" && Boolean(currentListId);
    if (audioOnlyLock) selectedMode = "audio";
    const isAudio = selectedMode === "audio";
    const isPlaylist = hasPlaylist && selectedScope === "playlist";
    const recoveryText = activeRecoveryLine(dict);
    const blocked = Boolean(recoveryText);

    const surface = dark ? "rgba(23, 23, 23, 0.97)" : "rgba(255, 246, 235, 0.98)";
    const subSurface = dark ? "rgba(255, 246, 235, 0.06)" : "rgba(21, 21, 21, 0.055)";
    const pillElev = dark ? "#343434" : "#FFFFFF";
    const pillBg = dark ? "rgba(255, 255, 255, 0.1)" : "rgba(21, 21, 21, 0.08)";
    const pillHover = dark ? "rgba(255, 255, 255, 0.16)" : "rgba(21, 21, 21, 0.14)";
    const ink = dark ? "#FFF6EB" : "#151515";
    const muted = dark ? "rgba(255, 246, 235, 0.72)" : "rgba(21, 21, 21, 0.7)";
    const border = dark ? "rgba(255, 246, 235, 0.13)" : "rgba(21, 21, 21, 0.15)";
    const borderStrong = dark ? "rgba(255, 246, 235, 0.22)" : "rgba(21, 21, 21, 0.22)";
    const fieldBg = dark ? "rgba(16, 16, 16, 0.95)" : "#FFFFFF";
    const accentText = dark ? "#FF9A54" : "#9E3E04";
    const accentSoft = dark ? "rgba(255, 129, 45, 0.16)" : "rgba(255, 129, 45, 0.18)";
    const shimmerBase = dark ? "rgba(255, 246, 235, 0.09)" : "rgba(21, 21, 21, 0.09)";
    const shimmerHi = dark ? "rgba(255, 246, 235, 0.2)" : "rgba(21, 21, 21, 0.19)";
    const scrollThumb = dark ? "#685E55" : "#8A7D70";

    const showQueueBtn = lastOutcome && (lastOutcome.kind === "ok" || lastOutcome.kind === "warn") && lastOutcome.showQueue;
    const outcomeHtml = lastOutcome
      ? `<div class="rf-outcome rf-${lastOutcome.kind}" role="status" aria-live="polite">
           <span class="rf-outcome-text">${escapeHtml(lastOutcome.text)}</span>
           ${showQueueBtn ? `<button type="button" class="rf-queue-link" id="rf-btn-open-queue">${escapeHtml(dict.openQueue)}</button>` : ""}
         </div>`
      : "";

    const recoveryHtml = recoveryText
      ? `<div class="rf-recovery" role="alert">${escapeHtml(recoveryText)}</div>`
      : "";

    const seen = new Set();
    const baseFolders = foldersCache.length > 0
      ? foldersCache
      : [{ folder_id: "default", label: dict.defaultFolder, kind: "default" }];

    const folderOptionsArr = [];
    for (const f of baseFolders) {
      if (!f?.folder_id || seen.has(f.folder_id)) continue;
      seen.add(f.folder_id);
      const isSel = (selectedFolderId && f.folder_id === selectedFolderId) || (!selectedFolderId && f.folder_id === baseFolders[0].folder_id);
      folderOptionsArr.push(
        `<option value="${escapeAttr(f.folder_id)}"${isSel ? " selected" : ""}>${escapeHtml(f.label || dict.defaultFolder)}</option>`
      );
    }
    if (foldersCache.length > 0 && (!selectedFolderId || !seen.has(selectedFolderId))) {
      selectedFolderId = baseFolders[0].folder_id;
    }

    const modeThumbShift = rtl ? (isAudio ? -100 : 0) : (isAudio ? 100 : 0);
    const scopeThumbShift = rtl ? (isPlaylist ? -100 : 0) : (isPlaylist ? 100 : 0);

    const scopeHtml = hasPlaylist
      ? `<div class="rf-field">
           <span class="rf-label">${escapeHtml(dict.scope)}</span>
           <div class="rf-seg" role="radiogroup" aria-label="${escapeAttr(dict.scope)}">
             <span class="rf-seg-thumb" style="transform: translateX(${scopeThumbShift}%);" aria-hidden="true"></span>
             <button type="button" class="rf-seg-btn${!isPlaylist ? " active" : ""}" role="radio" aria-checked="${String(!isPlaylist)}" id="rf-scope-single">${escapeHtml(dict.thisVideo)}</button>
             <button type="button" class="rf-seg-btn${isPlaylist ? " active" : ""}" role="radio" aria-checked="${String(isPlaylist)}" id="rf-scope-playlist">${escapeHtml(dict.fullPlaylist)}</button>
           </div>
         </div>`
      : "";

    const optionsMenuHtml = optionsMenuOpen
      ? `<div class="rf-more-menu" role="menu" id="rf-more-menu">
           <button type="button" class="rf-menu-item" role="menuitem" id="rf-btn-hide">${escapeHtml(dict.hidePage)}</button>
           <button type="button" class="rf-menu-item" role="menuitem" id="rf-btn-snooze">${escapeHtml(dict.snoozeSession)}</button>
           <button type="button" class="rf-menu-item rf-menu-danger" role="menuitem" id="rf-btn-disable">${escapeHtml(dict.disableBtn)}</button>
         </div>`
      : "";

    shadowRoot.innerHTML = `
      <style>
        ${fontCss()}
        :host {
          all: initial;
          display: inline-flex;
          align-items: center;
          position: relative;
          margin-inline-start: 8px;
          font-family: ${rtl ? "'RFCairo', 'Cairo', system-ui, sans-serif" : "'RFPJS', 'Plus Jakarta Sans', system-ui, sans-serif"};
          z-index: 2000;
        }
        * { box-sizing: border-box; }
        .rf-wrap {
          position: relative;
          display: inline-flex;
          align-items: center;
          direction: ${rtl ? "rtl" : "ltr"};
        }
        .rf-anchor-btn {
          display: inline-flex;
          align-items: center;
          gap: 7px;
          min-height: 44px;
          min-width: 44px;
          padding: 0 14px;
          border-radius: 999px;
          border: 1px solid ${border};
          background: ${pillBg};
          color: ${ink};
          font: inherit;
          font-size: 13px;
          font-weight: 600;
          cursor: pointer;
          white-space: nowrap;
          transition: background 100ms ease, transform 80ms ease;
        }
        .rf-anchor-btn:hover { background: ${pillHover}; }
        .rf-anchor-btn:active { transform: scale(0.97); }
        .rf-anchor-btn:focus-visible,
        .rf-pop button:focus-visible,
        .rf-pop select:focus-visible {
          outline: 2px solid #FF812D;
          outline-offset: 2px;
        }
        .rf-pop .rf-cta:focus-visible {
          outline: 2px solid ${ink};
          outline-offset: 2px;
        }
        .rf-pop {
          position: fixed;
          inset: auto;
          margin: 0;
          width: 356px;
          max-width: calc(100vw - 24px);
          max-height: calc(100vh - 24px);
          overflow-y: auto;
          scrollbar-width: thin;
          scrollbar-color: ${scrollThumb} transparent;
          background: ${surface};
          color: ${ink};
          border: 1px solid ${borderStrong};
          border-radius: 15px;
          padding: 12px;
          box-shadow: 0 18px 42px rgba(0,0,0,0.42);
          backdrop-filter: blur(14px);
          display: ${popoverOpen ? "flex" : "none"};
          flex-direction: column;
          gap: 10px;
          color-scheme: ${dark ? "dark" : "light"};
          animation: rfPopIn 150ms cubic-bezier(0.22, 1, 0.36, 1);
        }
        @keyframes rfPopIn {
          from { opacity: 0; transform: translateY(-4px) scale(0.98); }
          to { opacity: 1; transform: translateY(0) scale(1); }
        }
        @keyframes rfShimmer {
          from { background-position: 200% 0; }
          to { background-position: -200% 0; }
        }
        @media (prefers-reduced-motion: reduce) {
          .rf-anchor-btn, .rf-pop, .rf-seg-thumb, .rf-pill {
            transition: none !important;
            animation: none !important;
          }
          .rf-size-shimmer {
            background: ${shimmerBase} !important;
            animation: none !important;
          }
        }
        .rf-head {
          display: flex;
          align-items: center;
          gap: 8px;
          padding-bottom: 8px;
          border-bottom: 1px solid ${border};
          min-width: 0;
        }
        .rf-head-mark {
          flex-shrink: 0;
          display: inline-flex;
        }
        .rf-head-meta {
          display: flex;
          flex-direction: column;
          gap: 1px;
          min-width: 0;
          flex: 1;
        }
        .rf-title {
          font-size: 12.5px;
          font-weight: 700;
          color: ${ink};
          white-space: nowrap;
          overflow: hidden;
          text-overflow: ellipsis;
          min-width: 0;
        }
        .rf-sub {
          font-size: 10.5px;
          font-weight: 600;
          color: ${muted};
          white-space: nowrap;
        }
        .rf-recovery {
          padding: 7px 10px;
          border-radius: 9px;
          border: 1px solid rgba(255, 141, 141, 0.48);
          background: rgba(199, 54, 54, 0.14);
          color: ${ink};
          font-size: 11.5px;
          font-weight: 600;
        }
        .rf-icon-btn {
          width: 44px;
          height: 44px;
          min-width: 44px;
          min-height: 44px;
          flex-shrink: 0;
          border-radius: 10px;
          border: 1px solid ${borderStrong};
          background: ${fieldBg};
          color: ${ink};
          display: inline-flex;
          align-items: center;
          justify-content: center;
          cursor: pointer;
          transition: border-color 100ms ease, background 100ms ease, transform 80ms ease;
        }
        .rf-icon-btn:hover:not(:disabled) {
          border-color: #FF812D;
          background: ${pillHover};
        }
        .rf-icon-btn:active:not(:disabled) { transform: scale(0.96); }
        .rf-icon-btn:disabled { opacity: 0.5; cursor: not-allowed; }
        .rf-more-btn {
          border-color: transparent;
          background: transparent;
          color: ${muted};
        }
        .rf-more-btn:hover,
        .rf-more-btn[aria-expanded="true"] {
          border-color: ${border};
          background: ${subSurface};
          color: ${ink};
        }
        .rf-more-menu {
          display: grid;
          grid-template-columns: repeat(3, minmax(0, 1fr));
          gap: 4px;
          padding: 4px;
          border-radius: 10px;
          border: 1px solid ${border};
          background: ${subSurface};
        }
        .rf-menu-item {
          min-height: 44px;
          padding: 4px 6px;
          border-radius: 8px;
          border: 1px solid transparent;
          background: transparent;
          color: ${ink};
          font: inherit;
          font-size: 11px;
          font-weight: 600;
          cursor: pointer;
          text-align: center;
          line-height: 1.2;
        }
        .rf-menu-item:hover { background: ${pillBg}; }
        .rf-menu-danger:hover {
          background: rgba(199, 54, 54, 0.16);
          color: ${dark ? "#FF9A9A" : "#A82424"};
        }
        .rf-field {
          display: flex;
          flex-direction: column;
          gap: 4px;
        }
        .rf-label {
          font-size: 11px;
          font-weight: 600;
          color: ${muted};
        }
        .rf-seg {
          position: relative;
          display: grid;
          grid-template-columns: 1fr 1fr;
          padding: 3px;
          border-radius: 11px;
          background: ${subSurface};
          border: 1px solid ${border};
        }
        .rf-seg-thumb {
          position: absolute;
          top: 3px;
          bottom: 3px;
          inset-inline-start: 3px;
          width: calc(50% - 3px);
          border-radius: 8px;
          background: ${pillElev};
          border: 1px solid ${borderStrong};
          box-shadow: 0 2px 6px rgba(0, 0, 0, 0.18);
          pointer-events: none;
          transition: transform 200ms cubic-bezier(0.22, 1, 0.36, 1);
        }
        .rf-seg-btn {
          position: relative;
          z-index: 1;
          min-height: 44px;
          border: none;
          border-radius: 8px;
          background: transparent;
          color: ${muted};
          font: inherit;
          font-size: 12px;
          font-weight: 600;
          cursor: pointer;
          white-space: nowrap;
          transition: color 120ms ease, transform 80ms ease;
        }
        .rf-seg-btn.active { color: ${ink}; font-weight: 700; }
        .rf-seg-btn:disabled { opacity: 0.45; cursor: not-allowed; }
        .rf-seg-btn:active:not(:disabled) { transform: scale(0.97); }
        .rf-pills {
          display: flex;
          flex-wrap: wrap;
          gap: 6px;
        }
        .rf-pills-overflow {
          padding-top: 2px;
        }
        .rf-pill {
          min-height: 46px;
          min-width: 58px;
          flex: 1 1 58px;
          padding: 5px 4px;
          border-radius: 10px;
          border: 1px solid ${borderStrong};
          background: ${fieldBg};
          color: ${muted};
          font: inherit;
          font-size: 12px;
          font-weight: 600;
          font-variant-numeric: tabular-nums;
          display: inline-flex;
          flex-direction: column;
          align-items: center;
          justify-content: center;
          gap: 2px;
          cursor: pointer;
          white-space: nowrap;
          transition: border-color 100ms ease, background 100ms ease, color 100ms ease, transform 80ms ease;
        }
        .rf-pill:hover:not(:disabled) {
          border-color: #FF812D;
          color: ${ink};
        }
        .rf-pill.active {
          border-color: #FF812D;
          background: ${accentSoft};
          color: ${accentText};
          font-weight: 700;
        }
        .rf-pill:active:not(:disabled) { transform: scale(0.97); }
        .rf-pill-more {
          flex: 0 0 44px;
          min-width: 44px;
          padding: 0;
        }
        .rf-pill-top {
          font-size: 12px;
          line-height: 1.15;
        }
        .rf-pill-size {
          font-size: 10px;
          font-weight: 500;
          line-height: 1.1;
          color: ${muted};
          direction: ltr;
          font-variant-numeric: tabular-nums;
        }
        .rf-pill.active .rf-pill-size { color: ${accentText}; }
        .rf-size-shimmer {
          display: inline-block;
          width: 34px;
          height: 8px;
          border-radius: 999px;
          background: linear-gradient(90deg, ${shimmerBase} 25%, ${shimmerHi} 50%, ${shimmerBase} 75%);
          background-size: 200% 100%;
          animation: rfShimmer 1.4s linear infinite;
        }
        .rf-folder-row {
          display: flex;
          align-items: center;
          gap: 6px;
        }
        select {
          flex: 1 1 auto;
          min-width: 0;
          height: 44px;
          min-height: 44px;
          padding: 0 10px;
          border-radius: 10px;
          border: 1px solid ${borderStrong};
          background: ${fieldBg};
          color: ${ink};
          font: inherit;
          font-size: 12.5px;
        }
        .rf-actions {
          display: grid;
          grid-template-columns: 1fr auto;
          gap: 8px;
        }
        .rf-cta {
          height: 44px;
          min-height: 44px;
          padding: 0 14px;
          border: 1px solid #DC5E10;
          border-radius: 11px;
          background: linear-gradient(180deg, #FF9644 0%, #FF812D 55%, #F07120 100%);
          color: #151515;
          font: inherit;
          font-size: 13px;
          font-weight: 700;
          cursor: pointer;
          box-shadow: inset 0 1px 0 rgba(255,255,255,0.42), inset 0 -2px 0 rgba(120,42,0,0.34), 0 2px 4px rgba(0,0,0,0.28), 0 6px 14px rgba(255,129,45,0.24);
          transition: transform 80ms ease;
          white-space: nowrap;
        }
        .rf-cta:active:not(:disabled) { transform: scale(0.97); box-shadow: inset 0 2px 4px rgba(0,0,0,0.35); }
        .rf-cta:disabled, .rf-sec:disabled { opacity: 0.5; cursor: not-allowed; }
        .rf-sec {
          height: 44px;
          min-height: 44px;
          padding: 0 12px;
          border: 1px solid ${borderStrong};
          border-radius: 10px;
          background: ${subSurface};
          color: ${ink};
          font: inherit;
          font-size: 12px;
          font-weight: 600;
          cursor: pointer;
          white-space: nowrap;
        }
        .rf-sec:hover:not(:disabled) { background: ${pillHover}; }
        .rf-outcome {
          display: flex;
          align-items: center;
          justify-content: space-between;
          gap: 8px;
          font-size: 12px;
          font-weight: 600;
          padding: 6px 10px;
          border-radius: 10px;
          border: 1px solid ${border};
        }
        .rf-outcome-text {
          min-width: 0;
          flex: 1;
          word-break: break-word;
        }
        .rf-queue-link {
          min-height: 44px;
          padding: 0 10px;
          border-radius: 8px;
          border: 1px solid ${borderStrong};
          background: ${pillElev};
          color: ${accentText};
          font: inherit;
          font-size: 11.5px;
          font-weight: 700;
          cursor: pointer;
          white-space: nowrap;
          flex-shrink: 0;
        }
        .rf-queue-link:hover { border-color: #FF812D; }
        .rf-ok { background: rgba(46,158,104,0.16); border-color: rgba(46,158,104,0.48); }
        .rf-warn { background: rgba(212,155,53,0.16); border-color: rgba(212,155,53,0.48); }
        .rf-err { background: rgba(199,54,54,0.16); border-color: rgba(199,54,54,0.48); }
      </style>
      <div class="rf-wrap" data-rf-theme="${dark ? "dark" : "light"}" data-rf-dir="${rtl ? "rtl" : "ltr"}" data-rf-video-id="${escapeAttr(currentVideoId)}">
        <button type="button" class="rf-anchor-btn" id="rf-btn-toggle" aria-expanded="${String(popoverOpen)}" title="${escapeAttr(dict.btnTitle)}">
          ${finchSvg(19)}
          <span>${escapeHtml(dict.btnLabel)}</span>
        </button>
        <div class="rf-pop" id="rf-popover" popover="manual" role="dialog" aria-label="ReelFinch">
          <div class="rf-head">
            <span class="rf-head-mark">${finchSvg(22)}</span>
            <div class="rf-head-meta">
              <span class="rf-title" title="${escapeAttr(videoTitle)}">${escapeHtml(videoTitle)}</span>
              <span class="rf-sub">ReelFinch</span>
            </div>
            <button type="button" class="rf-icon-btn rf-more-btn" id="rf-btn-more" aria-expanded="${String(optionsMenuOpen)}" aria-controls="rf-more-menu" aria-label="${escapeAttr(dict.moreOptions)}" title="${escapeAttr(dict.moreOptions)}">
              ${moreSvg()}
            </button>
          </div>
          ${optionsMenuHtml}
          ${recoveryHtml}
          <div class="rf-field">
            <span class="rf-label">${escapeHtml(dict.mode)}</span>
            <div class="rf-seg" role="radiogroup" aria-label="${escapeAttr(dict.mode)}">
              <span class="rf-seg-thumb" style="transform: translateX(${modeThumbShift}%);" aria-hidden="true"></span>
              <button type="button" class="rf-seg-btn${!isAudio ? " active" : ""}" role="radio" aria-checked="${String(!isAudio)}" id="rf-mode-video"${audioOnlyLock ? " disabled" : ""}>${escapeHtml(dict.videoMp4)}</button>
              <button type="button" class="rf-seg-btn${isAudio ? " active" : ""}" role="radio" aria-checked="${String(isAudio)}" id="rf-mode-audio">${escapeHtml(dict.audioMp3)}</button>
            </div>
          </div>
          ${scopeHtml}
          ${renderQualityMarkup(dict, isAudio, isPlaylist)}
          <div class="rf-field">
            <label class="rf-label" for="rf-sel-folder">${escapeHtml(dict.folder)}</label>
            <div class="rf-folder-row">
              <select id="rf-sel-folder"${pickerBusy ? " disabled" : ""}>${folderOptionsArr.join("")}</select>
              <button type="button" class="rf-icon-btn" id="rf-btn-browse-folder" aria-label="${escapeAttr(dict.browseFolder)}" title="${escapeAttr(dict.browseFolder)}"${pickerBusy || blocked ? " disabled" : ""}>
                ${folderSvg()}
              </button>
            </div>
          </div>
          ${outcomeHtml}
          <div class="rf-actions">
            <button type="button" class="rf-cta" id="rf-btn-download"${sending || blocked ? " disabled" : ""}>${escapeHtml(dict.download)}</button>
            <button type="button" class="rf-sec" id="rf-btn-preview"${sending || blocked ? " disabled" : ""}>${escapeHtml(dict.preview)}</button>
          </div>
        </div>
      </div>
    `;
    if (popoverOpen) placePopover();

    shadowRoot.getElementById("rf-btn-toggle")?.addEventListener("click", async (e) => {
      e.stopPropagation();
      popoverOpen = !popoverOpen;
      if (!popoverOpen) {
        optionsMenuOpen = false;
        qualityOverflowOpen = false;
        probeGen += 1;
        renderUI("rf-btn-toggle");
        return;
      }
      renderUI("rf-btn-toggle");
      await refreshPanelState();
      void startPanelProbe();
    });

    shadowRoot.getElementById("rf-btn-more")?.addEventListener("click", (e) => {
      e.stopPropagation();
      optionsMenuOpen = !optionsMenuOpen;
      renderUI("rf-btn-more");
    });

    shadowRoot.getElementById("rf-mode-video")?.addEventListener("click", () => {
      if (audioOnlyLock) return;
      selectedMode = "video";
      persistChoices();
      renderUI("rf-mode-video");
    });

    shadowRoot.getElementById("rf-mode-audio")?.addEventListener("click", () => {
      selectedMode = "audio";
      persistChoices();
      renderUI("rf-mode-audio");
    });

    shadowRoot.getElementById("rf-scope-single")?.addEventListener("click", () => {
      selectedScope = "single";
      renderUI("rf-scope-single");
      if (popoverOpen) void startPanelProbe();
    });

    shadowRoot.getElementById("rf-scope-playlist")?.addEventListener("click", () => {
      selectedScope = "playlist";
      renderUI("rf-scope-playlist");
      if (popoverOpen) void startPanelProbe();
    });

    for (const pill of shadowRoot.querySelectorAll("[data-rf-quality]")) {
      pill.addEventListener("click", () => {
        if (pill.disabled) return;
        const val = pill.getAttribute("data-rf-quality") || "1080";
        if (val === "mp3") return;
        userDeliberateQuality = true;
        selectedQuality = val;
        persistChoices();
        renderUI(pill.id);
      });
    }

    shadowRoot.getElementById("rf-btn-more-qualities")?.addEventListener("click", () => {
      qualityOverflowOpen = !qualityOverflowOpen;
      renderUI("rf-btn-more-qualities");
    });

    shadowRoot.getElementById("rf-sel-folder")?.addEventListener("change", (e) => {
      selectedFolderId = e.target.value || "";
      persistChoices();
    });

    shadowRoot.getElementById("rf-btn-browse-folder")?.addEventListener("click", () => {
      void handlePickFolder();
    });

    shadowRoot.getElementById("rf-btn-download")?.addEventListener("click", () => {
      const usePlaylist = currentKind === "watch" && Boolean(currentListId) && selectedScope === "playlist";
      void sendAction({
        url: usePlaylist ? currentPlaylistUrl : currentVideoUrl,
        mode: audioOnlyLock ? "audio" : selectedMode,
        quality: audioOnlyLock || selectedMode === "audio" ? "mp3" : selectedQuality,
        folderId: selectedFolderId,
        scope: usePlaylist ? "playlist" : "single",
      });
    });

    shadowRoot.getElementById("rf-btn-preview")?.addEventListener("click", () => {
      const usePlaylist = currentKind === "watch" && Boolean(currentListId) && selectedScope === "playlist";
      void sendAction({
        url: usePlaylist ? currentPlaylistUrl : currentVideoUrl,
        mode: "preview",
        quality: selectedQuality,
        folderId: "",
        scope: usePlaylist ? "playlist" : "single",
      });
    });

    shadowRoot.getElementById("rf-btn-open-queue")?.addEventListener("click", () => {
      void handleOpenQueue();
    });

    shadowRoot.getElementById("rf-btn-hide")?.addEventListener("click", () => {
      pageHidden = true;
      removeHost();
    });

    shadowRoot.getElementById("rf-btn-snooze")?.addEventListener("click", () => {
      try {
        sessionStorage.setItem(SNOOZE_KEY, "1");
      } catch {
        // Ignore storage restrictions.
      }
      removeHost();
    });

    shadowRoot.getElementById("rf-btn-disable")?.addEventListener("click", () => {
      globallyDisabled = true;
      if (typeof chrome !== "undefined" && chrome?.storage?.local) {
        void chrome.storage.local.set({ ytButtonEnabled: false });
      }
      removeHost();
    });

    if (restoreFocusId) {
      shadowRoot.getElementById(restoreFocusId)?.focus();
    }
  }

  function escapeHtml(s) {
    return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }

  function escapeAttr(s) {
    return escapeHtml(s).replace(/'/g, "&#39;");
  }

  async function startPanelProbe() {
    if (!popoverOpen || typeof chrome === "undefined" || !chrome?.runtime?.sendMessage) return;
    const usePlaylist = currentKind === "watch" && Boolean(currentListId) && selectedScope === "playlist";
    const targetUrl = usePlaylist ? currentPlaylistUrl : currentVideoUrl;
    const scope = usePlaylist ? "playlist" : "single";
    if (!targetUrl) return;

    const myGen = ++probeGen;
    const myVid = currentVideoId;
    const myList = currentListId;
    const reqId = `yt_${myGen}_${Date.now().toString(36)}`;

    probeState = "loading";
    probeResult = null;
    audioOnlyLock = false;
    qualityOverflowOpen = false;
    renderUI();

    const res = await new Promise((resolve) => {
      let done = false;
      const timer = setTimeout(() => {
        if (!done) {
          done = true;
          resolve({ ok: false, requestId: reqId, errorCode: "probe_timeout" });
        }
      }, PROBE_DEADLINE_MS);
      try {
        chrome.runtime.sendMessage(
          { type: "RF_PROBE", url: targetUrl, scope, requestId: reqId },
          (reply) => {
            if (done) return;
            done = true;
            clearTimeout(timer);
            if (chrome.runtime.lastError || !reply) {
              resolve({ ok: false, requestId: reqId, errorCode: "probe_unavailable" });
              return;
            }
            resolve(reply);
          }
        );
      } catch {
        if (!done) {
          done = true;
          clearTimeout(timer);
          resolve({ ok: false, requestId: reqId, errorCode: "probe_unavailable" });
        }
      }
    });

    if (
      myGen !== probeGen ||
      !popoverOpen ||
      currentVideoId !== myVid ||
      currentListId !== myList ||
      (selectedScope === "playlist" ? "playlist" : "single") !== scope
    ) {
      return;
    }

    if (res && res.ok) {
      probeResult = res;
      probeState = "settled";
      audioOnlyLock = Boolean(res.isAudioOnly);
      if (audioOnlyLock) selectedMode = "audio";
      const videos = Array.isArray(res.availableQualities)
        ? res.availableQualities.filter((q) => q.height !== null)
        : [];
      if (!audioOnlyLock && videos.length > 0 && !userDeliberateQuality) {
        selectedQuality = pickQuality(videos, selectedQuality);
      } else if (!audioOnlyLock && videos.length > 0 && userDeliberateQuality && selectedQuality !== "best") {
        if (!videos.some((q) => q.id === selectedQuality)) {
          selectedQuality = pickQuality(videos, selectedQuality);
        }
      }
      renderUI();
      return;
    }

    probeState = "fallback";
    probeResult = null;
    if (res?.errorCode === "extension_disabled") hostBlockState = "disabled";
    else if (res?.errorCode === "policy_blocked" || res?.errorCode === "host_missing") {
      hostBlockState = res.errorCode;
    }
    renderUI();
  }

  async function refreshPanelState() {
    if (typeof chrome === "undefined" || !chrome?.runtime?.sendMessage) return;
    try {
      const [statusRes, folderRes] = await Promise.all([
        chrome.runtime.sendMessage({ type: "RF_STATUS" }).catch(() => null),
        chrome.runtime.sendMessage({ type: "RF_GET_FOLDERS" }).catch(() => null),
      ]);
      if (statusRes?.ok) {
        hostBlockState = statusRes.status === "disabled" ? "disabled" : "";
        hostBlockDetail = "";
        if (Array.isArray(statusRes.folders) && statusRes.folders.length > 0) {
          foldersCache = statusRes.folders
            .filter((f) => f && typeof f.folder_id === "string" && typeof f.label === "string")
            .map((f) => ({ folder_id: f.folder_id, label: f.label, kind: f.kind || "recent" }));
        }
      } else if (statusRes) {
        hostBlockState = statusRes.status || "";
        hostBlockDetail = statusRes.detail || "";
      }
      if (folderRes?.ok && Array.isArray(folderRes.folders) && folderRes.folders.length > 0) {
        foldersCache = folderRes.folders
          .filter((f) => f && typeof f.folder_id === "string" && typeof f.label === "string")
          .map((f) => ({ folder_id: f.folder_id, label: f.label, kind: f.kind || "recent" }));
      }
      renderUI();
    } catch {
      // keep cached state on transient failure
    }
  }

  async function handleOpenQueue() {
    const dict = I18N[currentLang] || I18N.en;
    if (typeof chrome === "undefined" || !chrome?.runtime?.sendMessage) {
      lastOutcome = { kind: "err", text: dict.openQueueFailed, showQueue: false };
      renderUI();
      return;
    }
    try {
      const res = await chrome.runtime.sendMessage({ type: "RF_OPEN_APP", tab: "queue" });
      if (!res?.ok) {
        lastOutcome = { kind: "err", text: res?.detail || dict.openQueueFailed, showQueue: false };
        renderUI();
      }
    } catch {
      lastOutcome = { kind: "err", text: dict.openQueueFailed, showQueue: false };
      renderUI();
    }
  }

  async function handlePickFolder() {
    const dict = I18N[currentLang] || I18N.en;
    if (typeof chrome === "undefined" || !chrome?.runtime?.sendMessage) {
      lastOutcome = { kind: "err", text: dict.error, showQueue: false };
      renderUI();
      return;
    }
    const prev = selectedFolderId || "default";
    pickerBusy = true;
    renderUI();
    try {
      const res = await chrome.runtime.sendMessage({ type: "RF_PICK_FOLDER" });
      if (res?.ok && !res.cancelled && res.folder?.folder_id) {
        const clean = {
          folder_id: String(res.folder.folder_id),
          label: String(res.folder.label || dict.defaultFolder),
          kind: String(res.folder.kind || "recent"),
        };
        if (!foldersCache.some((f) => f.folder_id === clean.folder_id)) {
          foldersCache = [
            ...foldersCache.filter((f) => f.kind === "default"),
            clean,
            ...foldersCache.filter((f) => f.kind !== "default"),
          ];
        }
        selectedFolderId = clean.folder_id;
        persistChoices();
        lastOutcome = { kind: "ok", text: `${dict.folderSaved} ${clean.label}`, showQueue: false };
      } else if (res?.ok && res.cancelled) {
        selectedFolderId = prev;
      } else {
        selectedFolderId = prev;
        const text = res?.code === "picker_busy" ? dict.pickerBusy : res?.detail || dict.error;
        lastOutcome = { kind: "err", text, showQueue: false };
      }
    } catch {
      selectedFolderId = prev;
      lastOutcome = { kind: "err", text: dict.error, showQueue: false };
    } finally {
      pickerBusy = false;
      renderUI("rf-btn-browse-folder");
    }
  }

  async function sendAction({ url, mode, quality, folderId, scope }) {
    const dict = I18N[currentLang] || I18N.en;
    if (typeof chrome === "undefined" || !chrome?.runtime?.sendMessage) {
      lastOutcome = { kind: "err", text: dict.error, showQueue: false };
      renderUI();
      return;
    }
    sending = true;
    renderUI();
    try {
      const res = await chrome.runtime.sendMessage({
        type: "RF_YT_ACTION",
        url,
        title: extractVideoTitle(),
        mode,
        quality,
        folderId,
        scope,
      });
      if (res?.outcome === "confirmed") {
        lastOutcome = {
          kind: "ok",
          text: `${dict.confirmed}${res.taskId ? ` (#${res.taskId})` : ""}`,
          showQueue: true,
        };
      } else if (res?.outcome === "opened_preview") {
        lastOutcome = { kind: "ok", text: dict.openedPreview, showQueue: false };
      } else if (res?.outcome === "duplicate" || res?.outcome === "duplicate_suppressed") {
        lastOutcome = {
          kind: "warn",
          text: `${dict.duplicate}${res.existingTaskId ? ` (#${res.existingTaskId})` : ""}`,
          showQueue: true,
        };
      } else if (res?.outcome === "extension_disabled") {
        hostBlockState = "disabled";
        lastOutcome = { kind: "err", text: dict.disabled, showQueue: false };
      } else if (res?.outcome === "folder_unavailable") {
        lastOutcome = { kind: "err", text: dict.folderUnavailable, showQueue: false };
      } else if (res?.outcome === "policy_blocked") {
        hostBlockState = "policy_blocked";
        lastOutcome = { kind: "err", text: dict.policyBlocked, showQueue: false };
      } else if (res?.outcome === "host_missing") {
        hostBlockState = "host_missing";
        lastOutcome = { kind: "err", text: dict.hostMissing, showQueue: false };
      } else {
        lastOutcome = { kind: "err", text: res?.detail || dict.error, showQueue: false };
      }
    } catch {
      lastOutcome = { kind: "err", text: dict.error, showQueue: false };
    } finally {
      sending = false;
      renderUI();
    }
  }

  function syncMount() {
    if (globallyDisabled || pageHidden || isFullscreen()) {
      removeHost();
      return;
    }
    try {
      if (sessionStorage.getItem(SNOOZE_KEY) === "1") {
        removeHost();
        return;
      }
    } catch {
      // ignore
    }

    const info = extractYouTubeInfo(location.href);
    if (!info) {
      currentVideoId = "";
      currentListId = "";
      currentVideoUrl = "";
      currentPlaylistUrl = "";
      removeHost();
      return;
    }

    if (info.id !== currentVideoId || info.listId !== currentListId) {
      const videoChanged = info.id !== currentVideoId;
      currentKind = info.kind;
      currentVideoId = info.id;
      currentListId = info.listId;
      currentVideoUrl = info.url;
      currentPlaylistUrl = info.playlistUrl;
      if (videoChanged) {
        probeGen += 1;
        probeState = "idle";
        probeResult = null;
        audioOnlyLock = false;
        userDeliberateQuality = false;
        selectedScope = "single";
        lastOutcome = null;
        popoverOpen = false;
        optionsMenuOpen = false;
        qualityOverflowOpen = false;
      }
    }

    const anchor = findSafeAnchor(info.kind);
    if (!anchor) {
      removeHost();
      return;
    }

    const existing = document.querySelectorAll(`#${HOST_ID}`);
    if (existing.length > 1) {
      for (let i = 1; i < existing.length; i += 1) {
        existing[i].remove();
      }
    }

    if (!shadowHost || shadowHost.parentNode !== anchor) {
      removeHost();
      shadowHost = document.createElement("div");
      shadowHost.id = HOST_ID;
      shadowHost.setAttribute("data-rf-video-id", currentVideoId);
      shadowRoot = shadowHost.attachShadow({ mode: "closed" });
      anchor.appendChild(shadowHost);
      renderUI();
    } else {
      shadowHost.setAttribute("data-rf-video-id", currentVideoId);
    }
  }

  async function loadPrefs() {
    if (typeof chrome !== "undefined" && chrome?.storage?.local) {
      try {
        const stored = await chrome.storage.local.get({
          ytButtonEnabled: true,
          uiLang: document.documentElement.lang?.startsWith("ar") ? "ar" : "en",
          ytPrefQuality: "1080",
          ytPrefMode: "video",
          ytPrefFolderId: "",
        });
        globallyDisabled = stored.ytButtonEnabled === false;
        currentLang = stored.uiLang === "ar" ? "ar" : "en";
        selectedQuality = normalizeQuality(stored.ytPrefQuality) || "1080";
        selectedMode = stored.ytPrefMode === "audio" ? "audio" : "video";
        selectedFolderId = String(stored.ytPrefFolderId || "");
      } catch {
        // default enabled
      }
      chrome.storage.onChanged?.addListener((changes, area) => {
        if (area !== "local") return;
        if (changes.ytButtonEnabled) {
          globallyDisabled = changes.ytButtonEnabled.newValue === false;
          syncMount();
        }
        if (changes.uiLang) {
          currentLang = changes.uiLang.newValue === "ar" ? "ar" : "en";
          renderUI();
        }
        if (changes.ytPrefQuality?.newValue) {
          selectedQuality = normalizeQuality(changes.ytPrefQuality.newValue) || "1080";
        }
        if (changes.ytPrefMode?.newValue) {
          selectedMode = changes.ytPrefMode.newValue === "audio" ? "audio" : "video";
        }
        if (changes.ytPrefFolderId && changes.ytPrefFolderId.newValue !== undefined) {
          selectedFolderId = String(changes.ytPrefFolderId.newValue || "");
        }
      });
    } else if (document.documentElement.dir === "rtl" || document.documentElement.lang?.startsWith("ar")) {
      currentLang = "ar";
    }
  }

  window.addEventListener("scroll", followButton, { passive: true });
  window.addEventListener("resize", followButton, { passive: true });
  document.addEventListener("fullscreenchange", () => syncMount());
  document.addEventListener("yt-navigate-finish", () => {
    pageHidden = false;
    syncMount();
  });
  document.addEventListener("click", (e) => {
    if (popoverOpen && shadowHost && !shadowHost.contains(e.target)) {
      popoverOpen = false;
      optionsMenuOpen = false;
      qualityOverflowOpen = false;
      probeGen += 1;
      renderUI();
    }
  });
  document.addEventListener("keydown", (e) => {
    if (popoverOpen && e.key === "Escape") {
      if (optionsMenuOpen) {
        optionsMenuOpen = false;
        renderUI("rf-btn-more");
      } else {
        popoverOpen = false;
        qualityOverflowOpen = false;
        probeGen += 1;
        renderUI("rf-btn-toggle");
      }
    }
  });

  observer = new MutationObserver(() => {
    if (location.href !== lastHref) {
      lastHref = location.href;
      pageHidden = false;
    }
    syncMount();
  });

  void (async () => {
    await loadPrefs();
    syncMount();
    observer.observe(document.documentElement, { childList: true, subtree: true });
  })();
})();
