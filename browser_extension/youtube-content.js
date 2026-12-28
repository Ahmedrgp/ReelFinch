// ReelFinch YouTube Companion Content Script (SPEC-RF09-2)
// Strictly scoped to https://www.youtube.com/*, mounted inside a closed Shadow DOM.
// ZERO bridge tokens or secrets ever enter this script or the page DOM.

(() => {
  const HOST_ID = "reelfinch-yt-anchor-host";
  const SNOOZE_KEY = "rf_yt_snoozed_session";

  let shadowHost = null;
  let shadowRoot = null;
  let currentVideoUrl = "";
  let currentVideoId = "";
  let popoverOpen = false;
  let pageHidden = false;
  let globallyDisabled = false;
  let foldersCache = [];
  let currentLang = "en";
  let lastOutcome = null;
  let observer = null;
  let lastHref = location.href;

  const I18N = {
    en: {
      btnLabel: "ReelFinch",
      btnTitle: "Send to ReelFinch",
      quality: "Quality",
      mode: "Mode",
      videoMp4: "Video MP4",
      audioMp3: "Audio MP3",
      folder: "Folder",
      defaultFolder: "Default folder",
      download: "Download",
      preview: "Preview in app",
      hidePage: "Hide on this page",
      snoozeSession: "Snooze session",
      disableBtn: "Disable button",
      confirmed: "Queued in ReelFinch",
      duplicate: "Already in queue",
      openedPreview: "Opened in preview",
      unpaired: "Not paired. Open extension popup to pair.",
      launchRequested: "Launch requested (app not confirmed yet).",
      error: "Could not send to ReelFinch.",
      best: "Best",
    },
    ar: {
      btnLabel: "ReelFinch",
      btnTitle: "إرسال إلى ReelFinch",
      quality: "الجودة",
      mode: "الوضع",
      videoMp4: "فيديو MP4",
      audioMp3: "صوت MP3",
      folder: "المجلد",
      defaultFolder: "المجلد الافتراضي",
      download: "تنزيل",
      preview: "معاينة في التطبيق",
      hidePage: "إخفاء في هذه الصفحة",
      snoozeSession: "إخفاء لهذه الجلسة",
      disableBtn: "تعطيل الزر",
      confirmed: "تمت الإضافة إلى الطابور",
      duplicate: "موجود بالفعل في الطابور",
      openedPreview: "تم الفتح في المعاينة",
      unpaired: "غير مقترن. افتح الإضافة لإتمام الاقتران.",
      launchRequested: "تم طلب التشغيل (لم يؤكد الاستلام بعد).",
      error: "تعذر الإرسال إلى ReelFinch.",
      best: "الأفضل",
    },
  };

  function extractYouTubeInfo(href) {
    try {
      const u = new URL(href);
      const path = u.pathname || "";
      if (path.startsWith("/watch")) {
        const v = u.searchParams.get("v");
        if (v && /^[A-Za-z0-9_-]{6,20}$/.test(v)) {
          return { kind: "watch", id: v, url: `https://www.youtube.com/watch?v=${v}` };
        }
      }
      const m = path.match(/^\/shorts\/([A-Za-z0-9_-]{6,20})/);
      if (m) {
        return { kind: "shorts", id: m[1], url: `https://www.youtube.com/shorts/${m[1]}` };
      }
    } catch {
      return null;
    }
    return null;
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
      // Strictly OUTSIDE .html5-video-player! Target action bar next to Share button.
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
      // Quiet off-player action rail on Shorts if present.
      const shortsRail = document.querySelector("ytd-reel-video-renderer[is-active] #actions, #actions.ytd-reel-player-overlay-renderer");
      if (shortsRail && !shortsRail.closest(".html5-video-player")) {
        return shortsRail;
      }
      return null;
    }
    return null;
  }

  function removeHost() {
    if (shadowHost && shadowHost.parentNode) {
      shadowHost.parentNode.removeChild(shadowHost);
    }
    shadowHost = null;
    shadowRoot = null;
    popoverOpen = false;
  }

  function finchSvg() {
    return `<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true" fill="none">
      <path d="M4 17.5L11.5 4.5L14.5 9.5L20 7.5L14.5 14L17 19L11 16L4 17.5Z" fill="#FF812D" stroke="#FF812D" stroke-width="0.9" stroke-linejoin="round"/>
      <path d="M11.5 4.5L12.7 11.2L14.5 9.5" fill="#151515" opacity="0.35"/>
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

  function renderUI() {
    if (!shadowRoot) return;
    const dict = I18N[currentLang] || I18N.en;
    const dark = detectYouTubeDark();
    const rtl = detectRtl();

    const surface = dark ? "rgba(33, 33, 33, 0.94)" : "rgba(255, 246, 235, 0.96)";
    const pillBg = dark ? "rgba(255, 255, 255, 0.1)" : "rgba(21, 21, 21, 0.07)";
    const pillHover = dark ? "rgba(255, 255, 255, 0.16)" : "rgba(21, 21, 21, 0.13)";
    const ink = dark ? "#F3F0EC" : "#151515";
    const muted = dark ? "rgba(243, 240, 236, 0.72)" : "rgba(21, 21, 21, 0.68)";
    const border = dark ? "rgba(255, 255, 255, 0.14)" : "rgba(21, 21, 21, 0.14)";
    const fieldBg = dark ? "rgba(21, 21, 21, 0.75)" : "#FFFFFF";

    const outcomeHtml = lastOutcome
      ? `<div class="rf-outcome rf-${lastOutcome.kind}" role="status" aria-live="polite">${escapeHtml(lastOutcome.text)}</div>`
      : "";

    const folderOptions = [
      `<option value="">${escapeHtml(dict.defaultFolder)}</option>`,
      ...foldersCache
        .filter((f) => !f.is_default)
        .map((f) => `<option value="${escapeAttr(f.path)}">${escapeHtml(f.label)}</option>`),
    ].join("");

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
          transition: background 150ms ease, transform 90ms ease;
        }
        .rf-anchor-btn:hover { background: ${pillHover}; }
        .rf-anchor-btn:active { transform: scale(0.97); }
        .rf-anchor-btn:focus-visible, .rf-pop button:focus-visible, .rf-pop select:focus-visible {
          outline: 2px solid #FF812D;
          outline-offset: 2px;
        }
        .rf-pop {
          position: absolute;
          top: calc(100% + 6px);
          ${rtl ? "left: 0;" : "right: 0;"}
          width: 288px;
          max-width: calc(100vw - 32px);
          background: ${surface};
          color: ${ink};
          border: 1px solid ${border};
          border-radius: 14px;
          padding: 11px 12px;
          box-shadow: 0 16px 38px rgba(0,0,0,0.35);
          backdrop-filter: blur(14px);
          display: ${popoverOpen ? "flex" : "none"};
          flex-direction: column;
          gap: 7px;
          animation: rfPopIn 180ms ease-out;
        }
        @keyframes rfPopIn {
          from { opacity: 0; transform: translateY(-4px) scale(0.98); }
          to { opacity: 1; transform: translateY(0) scale(1); }
        }
        @media (prefers-reduced-motion: reduce) {
          .rf-anchor-btn, .rf-pop { transition: none !important; animation: none !important; }
        }
        .rf-head {
          display: flex;
          align-items: center;
          justify-content: space-between;
          gap: 8px;
        }
        .rf-brand {
          display: inline-flex;
          align-items: center;
          gap: 6px;
          font-weight: 700;
          font-size: 13px;
        }
        .rf-vid {
          font-size: 11px;
          color: ${muted};
          font-variant-numeric: tabular-nums;
          direction: ltr;
        }
        .rf-grid {
          display: grid;
          grid-template-columns: 1fr 1fr;
          gap: 8px;
        }
        label {
          display: flex;
          flex-direction: column;
          gap: 4px;
          font-size: 11px;
          color: ${muted};
        }
        select {
          min-height: 36px;
          padding: 0 10px;
          border-radius: 10px;
          border: 1px solid ${border};
          background: ${fieldBg};
          color: ${ink};
          font: inherit;
          font-size: 12px;
        }
        .rf-actions {
          display: flex;
          flex-direction: column;
          gap: 5px;
        }
        .rf-cta {
          min-height: 40px;
          border: none;
          border-radius: 10px;
          background: linear-gradient(180deg, #FF9448 0%, #FF812D 100%);
          color: #151515;
          font: inherit;
          font-size: 13px;
          font-weight: 700;
          cursor: pointer;
          box-shadow: inset 0 1px 0 rgba(255,255,255,0.45), inset 0 -1px 0 rgba(0,0,0,0.18), 0 4px 12px rgba(255,129,45,0.28);
          transition: transform 90ms ease;
        }
        .rf-cta:active { transform: scale(0.97); }
        .rf-sec {
          min-height: 36px;
          border: 1px solid ${border};
          border-radius: 10px;
          background: transparent;
          color: ${ink};
          font: inherit;
          font-size: 12px;
          font-weight: 600;
          cursor: pointer;
        }
        .rf-sec:hover { background: ${pillHover}; }
        .rf-quick {
          display: flex;
          flex-wrap: wrap;
          justify-content: space-between;
          gap: 4px;
          border-top: 1px solid ${border};
          padding-top: 6px;
        }
        .rf-link {
          border: none;
          background: transparent;
          color: ${muted};
          font: inherit;
          font-size: 11px;
          cursor: pointer;
          padding: 3px 4px;
          min-height: 26px;
          text-decoration: underline;
        }
        .rf-link:hover { color: ${ink}; }
        .rf-outcome {
          font-size: 12px;
          padding: 8px 10px;
          border-radius: 9px;
          border: 1px solid ${border};
        }
        .rf-ok { background: rgba(46,158,104,0.16); border-color: rgba(46,158,104,0.45); }
        .rf-warn { background: rgba(212,155,53,0.16); border-color: rgba(212,155,53,0.45); }
        .rf-err { background: rgba(199,54,54,0.16); border-color: rgba(199,54,54,0.45); }
      </style>
      <div class="rf-wrap" data-rf-theme="${dark ? "dark" : "light"}" data-rf-dir="${rtl ? "rtl" : "ltr"}" data-rf-video-id="${escapeAttr(currentVideoId)}">
        <button type="button" class="rf-anchor-btn" id="rf-btn-toggle" aria-expanded="${String(popoverOpen)}" title="${escapeAttr(dict.btnTitle)}">
          ${finchSvg()}
          <span>${escapeHtml(dict.btnLabel)}</span>
        </button>
        <div class="rf-pop" id="rf-popover" role="dialog" aria-label="ReelFinch">
          <div class="rf-head">
            <span class="rf-brand">${finchSvg()} ReelFinch</span>
            <span class="rf-vid">${escapeHtml(currentVideoId)}</span>
          </div>
          <div class="rf-grid">
            <label>${escapeHtml(dict.quality)}
              <select id="rf-sel-quality">
                <option value="best">${escapeHtml(dict.best)}</option>
                <option value="1080" selected>1080p</option>
                <option value="720">720p</option>
                <option value="480">480p</option>
              </select>
            </label>
            <label>${escapeHtml(dict.mode)}
              <select id="rf-sel-mode">
                <option value="video">${escapeHtml(dict.videoMp4)}</option>
                <option value="audio">${escapeHtml(dict.audioMp3)}</option>
              </select>
            </label>
          </div>
          <label>${escapeHtml(dict.folder)}
            <select id="rf-sel-folder">${folderOptions}</select>
          </label>
          ${outcomeHtml}
          <div class="rf-actions">
            <button type="button" class="rf-cta" id="rf-btn-download">${escapeHtml(dict.download)}</button>
            <button type="button" class="rf-sec" id="rf-btn-preview">${escapeHtml(dict.preview)}</button>
          </div>
          <div class="rf-quick">
            <button type="button" class="rf-link" id="rf-btn-hide">${escapeHtml(dict.hidePage)}</button>
            <button type="button" class="rf-link" id="rf-btn-snooze">${escapeHtml(dict.snoozeSession)}</button>
            <button type="button" class="rf-link" id="rf-btn-disable">${escapeHtml(dict.disableBtn)}</button>
          </div>
        </div>
      </div>
    `;

    const toggleBtn = shadowRoot.getElementById("rf-btn-toggle");
    toggleBtn?.addEventListener("click", async (e) => {
      e.stopPropagation();
      popoverOpen = !popoverOpen;
      if (popoverOpen) {
        await refreshFolders();
      }
      renderUI();
    });

    shadowRoot.getElementById("rf-btn-download")?.addEventListener("click", () => {
      const quality = shadowRoot.getElementById("rf-sel-quality")?.value || "1080";
      const mode = shadowRoot.getElementById("rf-sel-mode")?.value || "video";
      const destDir = shadowRoot.getElementById("rf-sel-folder")?.value || "";
      void sendAction({ mode, quality, destDir });
    });

    shadowRoot.getElementById("rf-btn-preview")?.addEventListener("click", () => {
      const quality = shadowRoot.getElementById("rf-sel-quality")?.value || "1080";
      void sendAction({ mode: "preview", quality, destDir: "" });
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
  }

  function escapeHtml(s) {
    return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }

  function escapeAttr(s) {
    return escapeHtml(s).replace(/'/g, "&#39;");
  }

  async function refreshFolders() {
    if (typeof chrome === "undefined" || !chrome?.runtime?.sendMessage) return;
    try {
      const res = await chrome.runtime.sendMessage({ type: "RF_GET_FOLDERS" });
      if (res?.ok && Array.isArray(res.folders)) {
        foldersCache = res.folders;
      }
    } catch {
      foldersCache = [];
    }
  }

  async function sendAction({ mode, quality, destDir }) {
    const dict = I18N[currentLang] || I18N.en;
    if (typeof chrome === "undefined" || !chrome?.runtime?.sendMessage) {
      lastOutcome = { kind: "err", text: dict.error };
      renderUI();
      return;
    }
    try {
      const res = await chrome.runtime.sendMessage({
        type: "RF_YT_ACTION",
        url: currentVideoUrl,
        title: document.title.replace(/ - YouTube$/i, "").trim(),
        mode,
        quality,
        destDir,
      });
      if (res?.outcome === "confirmed") {
        lastOutcome = { kind: "ok", text: `${dict.confirmed}${res.taskId ? ` (#${res.taskId})` : ""}` };
      } else if (res?.outcome === "opened_preview") {
        lastOutcome = { kind: "ok", text: dict.openedPreview };
      } else if (res?.outcome === "duplicate" || res?.outcome === "duplicate_suppressed") {
        lastOutcome = { kind: "warn", text: `${dict.duplicate}${res.existingTaskId ? ` (#${res.existingTaskId})` : ""}` };
      } else if (res?.outcome === "unpaired") {
        lastOutcome = { kind: "err", text: dict.unpaired };
      } else if (res?.outcome === "launch_requested") {
        lastOutcome = { kind: "warn", text: dict.launchRequested };
      } else {
        lastOutcome = { kind: "err", text: res?.detail || dict.error };
      }
    } catch {
      lastOutcome = { kind: "err", text: dict.error };
    }
    renderUI();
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
      currentVideoUrl = "";
      removeHost();
      return;
    }

    if (info.id !== currentVideoId) {
      currentVideoId = info.id;
      currentVideoUrl = info.url;
      lastOutcome = null;
      popoverOpen = false;
    }

    const anchor = findSafeAnchor(info.kind);
    if (!anchor) {
      removeHost();
      return;
    }

    // Never duplicate buttons across SPA transitions or DOM rebuilds.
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
        });
        globallyDisabled = stored.ytButtonEnabled === false;
        currentLang = stored.uiLang === "ar" ? "ar" : "en";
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
      });
    } else if (document.documentElement.dir === "rtl" || document.documentElement.lang?.startsWith("ar")) {
      currentLang = "ar";
    }
  }

  document.addEventListener("fullscreenchange", () => syncMount());
  document.addEventListener("yt-navigate-finish", () => {
    pageHidden = false;
    syncMount();
  });
  document.addEventListener("click", (e) => {
    if (popoverOpen && shadowHost && !shadowHost.contains(e.target)) {
      popoverOpen = false;
      renderUI();
    }
  });
  document.addEventListener("keydown", (e) => {
    if (popoverOpen && e.key === "Escape") {
      popoverOpen = false;
      renderUI();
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
