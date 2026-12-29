// ReelFinch YouTube Companion Content Script (RF19 + RF20)
// Scoped to https://www.youtube.com/* and https://m.youtube.com/* inside a closed Shadow DOM.
// Zero tokens, zero loopback HTTP addresses, and zero raw filesystem paths ever enter this script.

(() => {
  const HOST_ID = "reelfinch-yt-anchor-host";
  const SNOOZE_KEY = "rf_yt_snoozed_session";
  const PICK_SENTINEL = "__pick__";

  let shadowHost = null;
  let shadowRoot = null;
  let currentVideoUrl = "";
  let currentVideoId = "";
  let popoverOpen = false;
  let pageHidden = false;
  let globallyDisabled = false;
  let foldersCache = [];
  let currentLang = "en";
  let selectedQuality = "1080";
  let selectedMode = "video";
  let selectedFolderId = "";
  let lastOutcome = null;
  let pickerBusy = false;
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
      chooseFolder: "Choose another folder...",
      download: "Download",
      preview: "Preview in app",
      hidePage: "Hide here",
      snoozeSession: "Hide session",
      disableBtn: "Turn off",
      confirmed: "Added to queue",
      duplicate: "Already in queue",
      openedPreview: "Opened in preview",
      disabled: "Turn on browser extension in ReelFinch Settings.",
      folderUnavailable: "Selected folder is missing or disconnected.",
      pickerBusy: "A folder dialog is already open.",
      policyBlocked: "Browser policy blocked ReelFinch.",
      hostMissing: "Open ReelFinch Settings and connect browsers.",
      error: "Could not send to ReelFinch.",
      folderSaved: "Folder selected:",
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
      chooseFolder: "اختيار مجلد آخر...",
      download: "تنزيل",
      preview: "معاينة في التطبيق",
      hidePage: "إخفاء هنا",
      snoozeSession: "إخفاء الجلسة",
      disableBtn: "إيقاف الزر",
      confirmed: "تمت الإضافة إلى الطابور",
      duplicate: "موجود بالفعل في الطابور",
      openedPreview: "تم الفتح في المعاينة",
      disabled: "فعّل الإضافة من إعدادات ReelFinch.",
      folderUnavailable: "المجلد المختار غير موجود أو تم فصله.",
      pickerBusy: "نافذة اختيار المجلد مفتوحة بالفعل.",
      policyBlocked: "منعت سياسة المتصفح الاتصال بـ ReelFinch.",
      hostMissing: "افتح إعدادات ReelFinch واضغط ربط المتصفحات.",
      error: "تعذر الإرسال إلى ReelFinch.",
      folderSaved: "تم اختيار المجلد:",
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
    if (shadowHost && shadowHost.parentNode) {
      shadowHost.parentNode.removeChild(shadowHost);
    }
    shadowHost = null;
    shadowRoot = null;
    popoverOpen = false;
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
        ytPrefFolderId: selectedFolderId === PICK_SENTINEL ? "" : selectedFolderId,
      });
    }
  }

  // YouTube's button row hides overflow, so the panel goes in the browser's top layer
  // and is placed next to the button by hand.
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
      renderUI();
      return;
    }
    placePopover();
  }

  function renderUI() {
    if (!shadowRoot) return;
    const dict = I18N[currentLang] || I18N.en;
    const dark = detectYouTubeDark();
    const rtl = detectRtl();

    const surface = dark ? "rgba(26, 26, 26, 0.96)" : "rgba(255, 246, 235, 0.98)";
    const pillBg = dark ? "rgba(255, 255, 255, 0.1)" : "rgba(21, 21, 21, 0.08)";
    const pillHover = dark ? "rgba(255, 255, 255, 0.16)" : "rgba(21, 21, 21, 0.14)";
    const ink = dark ? "#FFF6EB" : "#151515";
    const muted = dark ? "rgba(255, 246, 235, 0.74)" : "rgba(21, 21, 21, 0.72)";
    const border = dark ? "rgba(255, 246, 235, 0.15)" : "rgba(21, 21, 21, 0.16)";
    const fieldBg = dark ? "rgba(18, 18, 18, 0.92)" : "#FFFFFF";

    const outcomeHtml = lastOutcome
      ? `<div class="rf-outcome rf-${lastOutcome.kind}" role="status" aria-live="polite">${escapeHtml(lastOutcome.text)}</div>`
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
    folderOptionsArr.push(`<option value="${PICK_SENTINEL}">${escapeHtml(dict.chooseFolder)}</option>`);
    if (foldersCache.length > 0 && (!selectedFolderId || !seen.has(selectedFolderId))) {
      selectedFolderId = baseFolders[0].folder_id;
    }

    const qSel = (val) => (selectedQuality === val ? " selected" : "");
    const mSel = (val) => (selectedMode === val ? " selected" : "");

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
          position: fixed;
          inset: auto;
          margin: 0;
          width: 304px;
          max-width: calc(100vw - 24px);
          max-height: calc(100vh - 24px);
          overflow-y: auto;
          background: ${surface};
          color: ${ink};
          border: 1px solid ${border};
          border-radius: 14px;
          padding: 12px;
          box-shadow: 0 16px 38px rgba(0,0,0,0.38);
          backdrop-filter: blur(14px);
          display: ${popoverOpen ? "flex" : "none"};
          flex-direction: column;
          gap: 8px;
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
          gap: 7px;
          font-weight: 700;
          font-size: 13.5px;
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
          gap: 3px;
          font-size: 11px;
          font-weight: 600;
          color: ${muted};
        }
        select {
          height: 44px;
          min-height: 44px;
          width: 100%;
          padding: 0 10px;
          border-radius: 10px;
          border: 1px solid ${border};
          background: ${fieldBg};
          color: ${ink};
          font: inherit;
          font-size: 12.5px;
        }
        .rf-actions {
          display: flex;
          flex-direction: column;
          gap: 6px;
        }
        .rf-cta {
          height: 44px;
          min-height: 44px;
          border: 1px solid #DC5E10;
          border-radius: 11px;
          background: linear-gradient(180deg, #FF944C 0%, #FF812D 55%, #F07120 100%);
          color: #151515;
          font: inherit;
          font-size: 13px;
          font-weight: 700;
          cursor: pointer;
          box-shadow: inset 0 1px 0 rgba(255,255,255,0.42), inset 0 -2px 0 rgba(120,42,0,0.34), 0 2px 4px rgba(0,0,0,0.28), 0 6px 14px rgba(255,129,45,0.24);
          transition: transform 90ms ease;
        }
        .rf-cta:active { transform: scale(0.97); box-shadow: inset 0 2px 4px rgba(0,0,0,0.35); }
        .rf-sec {
          height: 44px;
          min-height: 44px;
          border: 1px solid ${border};
          border-radius: 10px;
          background: transparent;
          color: ${ink};
          font: inherit;
          font-size: 12.5px;
          font-weight: 600;
          cursor: pointer;
        }
        .rf-sec:hover { background: ${pillHover}; }
        .rf-quick {
          display: grid;
          grid-template-columns: repeat(3, 1fr);
          gap: 4px;
          border-top: 1px solid ${border};
          padding-top: 6px;
        }
        .rf-link {
          border: 1px solid transparent;
          border-radius: 8px;
          background: transparent;
          color: ${muted};
          font: inherit;
          font-size: 11px;
          font-weight: 600;
          cursor: pointer;
          padding: 4px 6px;
          height: 44px;
          min-height: 44px;
          display: inline-flex;
          align-items: center;
          justify-content: center;
          text-align: center;
        }
        .rf-link:hover { color: ${ink}; background: ${pillBg}; }
        .rf-outcome {
          font-size: 12px;
          padding: 8px 10px;
          border-radius: 9px;
          border: 1px solid ${border};
        }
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
            <span class="rf-brand">${finchSvg(20)} ReelFinch</span>
            <span class="rf-vid">${escapeHtml(currentVideoId)}</span>
          </div>
          <div class="rf-grid">
            <label>${escapeHtml(dict.quality)}
              <select id="rf-sel-quality">
                <option value="best"${qSel("best")}>${escapeHtml(dict.best)}</option>
                <option value="1080"${qSel("1080")}>1080p</option>
                <option value="720"${qSel("720")}>720p</option>
                <option value="480"${qSel("480")}>480p</option>
              </select>
            </label>
            <label>${escapeHtml(dict.mode)}
              <select id="rf-sel-mode">
                <option value="video"${mSel("video")}>${escapeHtml(dict.videoMp4)}</option>
                <option value="audio"${mSel("audio")}>${escapeHtml(dict.audioMp3)}</option>
              </select>
            </label>
          </div>
          <label>${escapeHtml(dict.folder)}
            <select id="rf-sel-folder"${pickerBusy ? " disabled" : ""}>${folderOptionsArr.join("")}</select>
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
    if (popoverOpen) placePopover();

    shadowRoot.getElementById("rf-btn-toggle")?.addEventListener("click", async (e) => {
      e.stopPropagation();
      popoverOpen = !popoverOpen;
      if (popoverOpen) {
        await refreshFolders();
      }
      renderUI();
    });

    shadowRoot.getElementById("rf-sel-quality")?.addEventListener("change", (e) => {
      selectedQuality = e.target.value || "1080";
      persistChoices();
    });

    shadowRoot.getElementById("rf-sel-mode")?.addEventListener("change", (e) => {
      selectedMode = e.target.value || "video";
      persistChoices();
    });

    shadowRoot.getElementById("rf-sel-folder")?.addEventListener("change", (e) => {
      const val = e.target.value || "";
      if (val === PICK_SENTINEL) {
        void handlePickFolder();
        return;
      }
      selectedFolderId = val;
      persistChoices();
    });

    shadowRoot.getElementById("rf-btn-download")?.addEventListener("click", () => {
      void sendAction({ mode: selectedMode, quality: selectedQuality, folderId: selectedFolderId });
    });

    shadowRoot.getElementById("rf-btn-preview")?.addEventListener("click", () => {
      void sendAction({ mode: "preview", quality: selectedQuality, folderId: "" });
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
        foldersCache = res.folders
          .filter((f) => f && typeof f.folder_id === "string" && typeof f.label === "string")
          .map((f) => ({ folder_id: f.folder_id, label: f.label, kind: f.kind || "recent" }));
      }
    } catch {
      // keep cached folders on transient failure
    }
  }

  async function handlePickFolder() {
    const dict = I18N[currentLang] || I18N.en;
    if (typeof chrome === "undefined" || !chrome?.runtime?.sendMessage) {
      lastOutcome = { kind: "err", text: dict.error };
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
        lastOutcome = { kind: "ok", text: `${dict.folderSaved} ${clean.label}` };
      } else if (res?.ok && res.cancelled) {
        selectedFolderId = prev;
      } else {
        selectedFolderId = prev;
        const text = res?.code === "picker_busy" ? dict.pickerBusy : res?.detail || dict.error;
        lastOutcome = { kind: "err", text };
      }
    } catch {
      selectedFolderId = prev;
      lastOutcome = { kind: "err", text: dict.error };
    } finally {
      pickerBusy = false;
      renderUI();
    }
  }

  async function sendAction({ mode, quality, folderId }) {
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
        folderId: folderId === PICK_SENTINEL ? "" : folderId,
      });
      if (res?.outcome === "confirmed") {
        lastOutcome = { kind: "ok", text: `${dict.confirmed}${res.taskId ? ` (#${res.taskId})` : ""}` };
      } else if (res?.outcome === "opened_preview") {
        lastOutcome = { kind: "ok", text: dict.openedPreview };
      } else if (res?.outcome === "duplicate" || res?.outcome === "duplicate_suppressed") {
        lastOutcome = { kind: "warn", text: `${dict.duplicate}${res.existingTaskId ? ` (#${res.existingTaskId})` : ""}` };
      } else if (res?.outcome === "extension_disabled") {
        lastOutcome = { kind: "err", text: dict.disabled };
      } else if (res?.outcome === "folder_unavailable") {
        lastOutcome = { kind: "err", text: dict.folderUnavailable };
      } else if (res?.outcome === "policy_blocked") {
        lastOutcome = { kind: "err", text: dict.policyBlocked };
      } else if (res?.outcome === "host_missing") {
        lastOutcome = { kind: "err", text: dict.hostMissing };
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
        selectedQuality = String(stored.ytPrefQuality || "1080");
        selectedMode = String(stored.ytPrefMode || "video");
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
          selectedQuality = String(changes.ytPrefQuality.newValue);
        }
        if (changes.ytPrefMode?.newValue) {
          selectedMode = String(changes.ytPrefMode.newValue);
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
