import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { LOCALES } from "../i18n";
import type {
  AppSettings,
  ClipboardPromptEvent,
  IntakeReceipt,
  Language,
  ThemeState,
} from "../types";

export function ClipboardPrompt() {
  const [offer, setOffer] = useState<ClipboardPromptEvent | null>(null);
  const [lang, setLang] = useState<Language>("ar");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let active = true;

    const syncThemeAndLang = async () => {
      try {
        const [st, ts] = await Promise.all([
          invoke<AppSettings>("get_settings"),
          invoke<ThemeState>("get_theme_state"),
        ]);
        if (!active) return;
        setLang(st.language);
        document.documentElement.lang = st.language;
        document.documentElement.dir = st.language === "ar" ? "rtl" : "ltr";
        const isDark = ts.resolved_dark;
        document.documentElement.setAttribute("data-theme", isDark ? "dark" : "light");
        const isPure = (isDark && st.dark_true_black) || (!isDark && st.light_pure_white);
        document.documentElement.setAttribute("data-variant", isPure ? "pure" : "standard");
      } catch {
        // Retain current theme attributes if IPC is momentarily unavailable.
      }
    };

    void syncThemeAndLang();

    void invoke<ClipboardPromptEvent | null>("get_pending_clipboard_offer")
      .then((res) => {
        if (active && res) setOffer(res);
      })
      .catch(() => {});

    const unlistenPromise = listen<ClipboardPromptEvent>("rf-clipboard-offer", (evt) => {
      if (!active) return;
      setOffer(evt.payload);
      void syncThemeAndLang();
    });
    return () => {
      active = false;
      void unlistenPromise.then((fn) => fn());
    };
  }, []);

  const s = LOCALES[lang];
  const videoLabel = offer ? `youtube.com/watch?v=${offer.video_id}` : "";

  const handleDownload = async () => {
    if (!offer || busy) return;
    setBusy(true);
    try {
      await invoke<IntakeReceipt>("submit_intake", {
        req: {
          url: offer.canonical_url,
          source: "clipboard",
          open_preview_only: false,
        },
      });
    } finally {
      setBusy(false);
      await invoke("dismiss_clipboard_prompt", { videoId: offer.video_id });
    }
  };

  const handleOptions = async () => {
    if (!offer || busy) return;
    setBusy(true);
    try {
      await invoke<IntakeReceipt>("submit_intake", {
        req: {
          url: offer.canonical_url,
          source: "clipboard",
          open_preview_only: true,
        },
      });
    } finally {
      setBusy(false);
      await invoke("dismiss_clipboard_prompt", { videoId: offer.video_id });
    }
  };

  const handleDismiss = async () => {
    await invoke("dismiss_clipboard_prompt", { videoId: offer?.video_id ?? null });
  };

  return (
    <div
      id="rf-clipboard-prompt"
      dir={lang === "ar" ? "rtl" : "ltr"}
      style={{
        width: "100%",
        height: "100vh",
        maxWidth: 380,
        margin: "0 auto",
        padding: 14,
        background: "var(--surface)",
        color: "var(--text-primary)",
        border: "1px solid var(--border-strong)",
        borderRadius: 12,
        display: "flex",
        flexDirection: "column",
        justifyContent: "space-between",
        gap: 10,
        boxSizing: "border-box",
      }}
    >
      <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
        <svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true" fill="none">
          <path
            d="M4 17.5L11.5 4.5L14.5 9.5L20 7.5L14.5 14L17 19L11 16L4 17.5Z"
            fill="#FF812D"
            stroke="#FF812D"
            strokeWidth="0.9"
            strokeLinejoin="round"
          />
          <path d="M11.5 4.5L12.7 11.2L14.5 9.5" fill="#151515" opacity="0.35" />
        </svg>
        <strong style={{ fontSize: 13, color: "var(--text-primary)" }}>{s.rf09ClipPromptTitle}</strong>
      </div>
      <div
        className="mono"
        style={{
          fontSize: 12,
          color: "var(--text-secondary)",
          overflow: "hidden",
          textOverflow: "ellipsis",
          whiteSpace: "nowrap",
          direction: "ltr",
        }}
      >
        {videoLabel || "..."}
      </div>
      <div style={{ display: "flex", gap: 8 }}>
        <button
          type="button"
          id="btn-clip-download"
          className="btn btn-cta"
          style={{ flex: 1, minHeight: 44 }}
          disabled={busy || !offer}
          onClick={() => void handleDownload()}
        >
          {s.rf09ClipDownload}
        </button>
        <button
          type="button"
          id="btn-clip-options"
          className="btn"
          style={{ flex: 1, minHeight: 44 }}
          disabled={busy || !offer}
          onClick={() => void handleOptions()}
        >
          {s.rf09ClipOptions}
        </button>
        <button
          type="button"
          id="btn-clip-dismiss"
          className="btn"
          style={{ minHeight: 44 }}
          onClick={() => void handleDismiss()}
        >
          {s.rf09ClipDismiss}
        </button>
      </div>
    </div>
  );
}
