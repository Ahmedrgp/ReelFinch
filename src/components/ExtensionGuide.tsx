import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { IconCheck, IconCopy, IconFolder, IconGlobe } from "./Icons";
import type { LocaleStrings } from "../i18n";
import type {
  DetectedBrowserInfo,
  ExtensionConnectionStatus,
  OpenBrowserExtResult,
} from "../types";

interface ExtensionGuideProps {
  s: LocaleStrings;
  rtl: boolean;
  extStatus: ExtensionConnectionStatus | null;
  onCopySuccess: (label: string) => void;
  onError: (msg: string) => void;
}

export function ExtensionGuide({
  s,
  rtl,
  extStatus,
  onCopySuccess,
  onError,
}: ExtensionGuideProps) {
  const [browsers, setBrowsers] = useState<DetectedBrowserInfo[]>([]);
  const [selectedBrowserId, setSelectedBrowserId] = useState<string>("chrome");
  const [extFolderPath, setExtFolderPath] = useState<string>("");
  const [copiedWhich, setCopiedWhich] = useState<"url" | "folder" | null>(null);
  const [openedNote, setOpenedNote] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    void invoke<DetectedBrowserInfo[]>("detect_installed_browsers")
      .then((list) => {
        if (!active) return;
        setBrowsers(list);
        if (list.length > 0 && !list.some((b) => b.id === selectedBrowserId)) {
          setSelectedBrowserId(list[0].id);
        }
      })
      .catch(() => {});
    void invoke<string>("get_extension_folder_path")
      .then((p) => {
        if (active) setExtFolderPath(p);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, []);

  const selectedBrowser =
    browsers.find((b) => b.id === selectedBrowserId) ?? browsers[0] ?? null;

  const markCopied = (which: "url" | "folder", label: string) => {
    setCopiedWhich(which);
    onCopySuccess(label);
    window.setTimeout(() => {
      setCopiedWhich((prev) => (prev === which ? null : prev));
    }, 2000);
  };

  const handleOpenBrowserExtensions = async () => {
    const targetUrl = selectedBrowser?.extensions_url ?? "chrome://extensions";
    try {
      await navigator.clipboard.writeText(targetUrl);
      markCopied("url", s.extUrlCopied);
    } catch {
      // Clipboard may fail in restricted contexts; still attempt browser launch.
    }
    if (!selectedBrowser) {
      setOpenedNote(s.extOpenFallbackHint.replace("{url}", targetUrl));
      return;
    }
    try {
      const res = await invoke<OpenBrowserExtResult>("open_browser_extensions_page", {
        browserId: selectedBrowser.id,
      });
      setOpenedNote(
        res.opened
          ? s.extOpenedBrowserHint
              .replace("{browser}", res.browser_name)
              .replace("{url}", res.url)
          : s.extOpenFallbackHint.replace("{url}", res.url),
      );
    } catch {
      setOpenedNote(s.extOpenFallbackHint.replace("{url}", targetUrl));
    }
  };

  const handleCopyFolderPath = async () => {
    let pathToCopy = extFolderPath;
    if (!pathToCopy) {
      try {
        pathToCopy = await invoke<string>("get_extension_folder_path");
        setExtFolderPath(pathToCopy);
      } catch {
        onError(s.extFolderFailed);
        return;
      }
    }
    try {
      await navigator.clipboard.writeText(pathToCopy);
      markCopied("folder", s.extFolderCopied);
    } catch {
      onError(s.copyFailed);
    }
  };

  const handleOpenFolder = () => {
    void invoke("open_extension_folder").catch(() => onError(s.extFolderFailed));
  };

  const connectedBrowser = extStatus?.browser?.trim() || "";
  const connectedLabel = connectedBrowser
    ? s.extConnectedBrowser.replace("{browser}", connectedBrowser)
    : s.extConnectedGeneric;

  const stepsContent = (
    <ol className="rf-ext-steps" id="extension-guide-steps" dir={rtl ? "rtl" : "ltr"}>
      <li className="rf-ext-step">
        <span className="rf-ext-step-num mono num" aria-hidden="true">1</span>
        <div className="rf-ext-step-body">
          <div className="rf-ext-step-title">{s.extGuideStep1Title}</div>
          <p className="settings-hint" style={{ margin: 0 }}>{s.extGuideStep1Body}</p>
          {browsers.length > 0 && (
            <div className="rf-browser-chips" role="radiogroup" aria-label={s.extPickBrowserLabel}>
              {browsers.map((b) => {
                const active = b.id === (selectedBrowser?.id ?? "");
                return (
                  <button
                    key={b.id}
                    type="button"
                    role="radio"
                    aria-checked={active}
                    id={`btn-ext-browser-${b.id}`}
                    className={`rf-browser-chip ${active ? "active" : ""}`}
                    onClick={() => {
                      setSelectedBrowserId(b.id);
                      setOpenedNote(null);
                    }}
                  >
                    <IconGlobe size={15} />
                    <span>{b.name}</span>
                  </button>
                );
              })}
            </div>
          )}
          <div className="actions-row">
            <button
              type="button"
              id="btn-open-browser-ext-page"
              className="btn btn-cta"
              onClick={() => void handleOpenBrowserExtensions()}
            >
              {copiedWhich === "url" ? <IconCheck size={15} /> : <IconGlobe size={15} />}
              <span>
                {selectedBrowser
                  ? s.extOpenExtensionsBtn.replace("{browser}", selectedBrowser.name)
                  : s.btnCopyExtUrl}
              </span>
            </button>
          </div>
          {openedNote && (
            <p className="settings-hint" id="ext-open-browser-note" role="status" style={{ margin: 0 }}>
              {openedNote}
            </p>
          )}
        </div>
      </li>

      <li className="rf-ext-step">
        <span className="rf-ext-step-num mono num" aria-hidden="true">2</span>
        <div className="rf-ext-step-body">
          <div className="rf-ext-step-title">{s.extGuideStep2Title}</div>
          <p className="settings-hint" style={{ margin: 0 }}>{s.extGuideStep2Body}</p>
          <div className="rf-devmode-diagram" aria-hidden="true">
            <span className="rf-devmode-label">{s.extDevModeLabel}</span>
            <svg viewBox="0 0 44 24" width="44" height="24" role="presentation" style={{ flexShrink: 0 }}>
              <rect x="0" y="0" width="44" height="24" rx="12" fill="#FF812D" />
              <circle cx={rtl ? 12 : 32} cy="12" r="9" fill="#151515" />
            </svg>
          </div>
        </div>
      </li>

      <li className="rf-ext-step">
        <span className="rf-ext-step-num mono num" aria-hidden="true">3</span>
        <div className="rf-ext-step-body">
          <div className="rf-ext-step-title">{s.extGuideStep3Title}</div>
          <p className="settings-hint" style={{ margin: 0 }}>{s.extGuideStep3Body}</p>
          <div className="actions-row">
            <button
              type="button"
              id="btn-copy-ext-folder"
              className="btn"
              onClick={() => void handleCopyFolderPath()}
            >
              {copiedWhich === "folder" ? <IconCheck size={15} /> : <IconCopy size={15} />}
              <span>{copiedWhich === "folder" ? s.extFolderCopied : s.btnCopyExtFolder}</span>
            </button>
            <button
              type="button"
              id="btn-open-ext-folder"
              className="btn"
              onClick={handleOpenFolder}
            >
              <IconFolder size={15} />
              <span>{s.btnOpenExtFolder}</span>
            </button>
          </div>
        </div>
      </li>
    </ol>
  );

  if (extStatus?.connected) {
    return (
      <div className="stack-sm" id="extension-guide-connected">
        <div className="notice ok" role="status">
          <IconCheck />
          <span>{connectedLabel}</span>
        </div>
        <details className="disclosure" id="extension-guide-reopen">
          <summary>{s.extShowGuideAgain}</summary>
          <div style={{ marginTop: 10 }}>{stepsContent}</div>
        </details>
      </div>
    );
  }

  return (
    <div className="rf-ext-guide" id="extension-guide">
      {stepsContent}
    </div>
  );
}
