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

interface LaunchFeedback {
  url: string;
  browserName: string;
  clipboardOk: boolean;
  browserOpened: boolean;
  browserFocusConfirmed: boolean;
  browserLaunchRequested: boolean;
  explorerLaunchRequested: boolean;
  explorerError: string | null;
  browserError: string | null;
}

export function ExtensionGuide({
  s,
  rtl,
  extStatus,
  onCopySuccess,
  onError,
}: ExtensionGuideProps) {
  const [browsers, setBrowsers] = useState<DetectedBrowserInfo[]>([]);
  const [activeBrowserId, setActiveBrowserId] = useState<string>("");
  const [extFolderPath, setExtFolderPath] = useState<string>("");
  const [copiedWhich, setCopiedWhich] = useState<"url" | "folder" | null>(null);
  const [launchingId, setLaunchingId] = useState<string | null>(null);
  const [feedback, setFeedback] = useState<LaunchFeedback | null>(null);

  useEffect(() => {
    let active = true;
    void invoke<DetectedBrowserInfo[]>("detect_installed_browsers")
      .then((list) => {
        if (!active) return;
        setBrowsers(list);
        if (list.length > 0) {
          setActiveBrowserId((prev) => (list.some((b) => b.id === prev) ? prev : list[0].id));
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

  const activeBrowser =
    browsers.find((b) => b.id === activeBrowserId) ?? browsers[0] ?? null;
  const currentExtUrl = feedback?.url ?? activeBrowser?.extensions_url ?? "chrome://extensions";

  const markCopied = (which: "url" | "folder", label: string) => {
    setCopiedWhich(which);
    onCopySuccess(label);
    window.setTimeout(() => {
      setCopiedWhich((prev) => (prev === which ? null : prev));
    }, 2000);
  };

  // Single-click flow: copy extensions URL synchronously inside the user gesture,
  // then independently open File Explorer highlighting browser_extension and focus/launch the browser.
  const handleBrowserOneClick = (browser: DetectedBrowserInfo) => {
    const exactUrl = browser.extensions_url;
    setActiveBrowserId(browser.id);
    setLaunchingId(browser.id);

    const clipPromise: Promise<boolean> = navigator.clipboard?.writeText
      ? navigator.clipboard
          .writeText(exactUrl)
          .then(() => true)
          .catch(() => false)
      : Promise.resolve(false);

    const launchPromise = invoke<OpenBrowserExtResult>("open_browser_extensions_page", {
      browserId: browser.id,
    });

    void Promise.all([clipPromise, launchPromise.catch((err) => ({ err }))]).then(
      ([clipboardOk, launchRes]) => {
        setLaunchingId(null);
        if (clipboardOk) {
          markCopied("url", s.extUrlCopied);
        }
        if ("err" in launchRes) {
          setFeedback({
            url: exactUrl,
            browserName: browser.name,
            clipboardOk,
            browserOpened: false,
            browserFocusConfirmed: false,
            browserLaunchRequested: false,
            explorerLaunchRequested: false,
            browserError: "browser_launch_failed",
            explorerError: "explorer_launch_failed",
          });
          return;
        }
        if (launchRes.folder_path) {
          setExtFolderPath(launchRes.folder_path);
        }
        setFeedback({
          url: launchRes.url || exactUrl,
          browserName: launchRes.browser_name || browser.name,
          clipboardOk,
          browserOpened: launchRes.browser_opened,
          browserFocusConfirmed: launchRes.browser_focus_confirmed,
          browserLaunchRequested: launchRes.browser_launch_requested,
          explorerLaunchRequested: launchRes.explorer_launch_requested,
          browserError: launchRes.browser_error,
          explorerError: launchRes.explorer_error,
        });
      }
    );
  };

  const handleCopyExactUrl = async (urlToCopy: string) => {
    try {
      await navigator.clipboard.writeText(urlToCopy);
      markCopied("url", s.extUrlCopied);
      setFeedback((prev) => (prev ? { ...prev, clipboardOk: true } : prev));
    } catch {
      onError(s.copyFailed);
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

  const renderFeedback = () => {
    if (!feedback) return null;
    const allConfirmed =
      feedback.clipboardOk && feedback.browserFocusConfirmed && feedback.explorerLaunchRequested;
    if (allConfirmed) {
      return (
        <p className="settings-hint" id="ext-open-browser-note" role="status" style={{ margin: 0 }}>
          {s.extSetupAllReadyHint
            .replace("{browser}", feedback.browserName)
            .replace("{url}", feedback.url)}
        </p>
      );
    }

    const parts: string[] = [];
    if (feedback.clipboardOk) {
      parts.push(
        s.extSetupCopiedPart
          .replace("{browser}", feedback.browserName)
          .replace("{url}", feedback.url)
      );
    } else {
      parts.push(s.extSetupClipboardFailedPart);
    }
    if (feedback.explorerLaunchRequested) {
      parts.push(s.extSetupExplorerOkPart);
    } else {
      parts.push(s.extSetupExplorerFailedPart);
    }
    if (feedback.browserFocusConfirmed) {
      parts.push(s.extSetupBrowserOkPart.replace("{browser}", feedback.browserName));
    } else if (feedback.browserLaunchRequested) {
      parts.push(s.extSetupBrowserLaunchRequestedPart.replace("{browser}", feedback.browserName));
    } else {
      parts.push(s.extSetupBrowserFailedPart.replace("{browser}", feedback.browserName));
    }

    return (
      <div className="stack-xs" id="ext-open-browser-note" role="alert">
        <p className="settings-hint" style={{ margin: 0 }}>
          {parts.join(" ")}
        </p>
        {!feedback.clipboardOk && (
          <div className="actions-row">
            <input
              type="text"
              readOnly
              dir="ltr"
              className="mono"
              value={feedback.url}
              aria-label={s.btnCopyExtUrl}
              onFocus={(e) => e.currentTarget.select()}
              style={{ maxWidth: 240, minHeight: 44 }}
            />
            <button
              type="button"
              id="btn-retry-copy-ext-url"
              className="btn"
              onClick={() => void handleCopyExactUrl(feedback.url)}
            >
              <IconCopy size={15} />
              <span>{s.btnCopyExtUrl}</span>
            </button>
          </div>
        )}
      </div>
    );
  };

  const stepsContent = (
    <ol className="rf-ext-steps" id="extension-guide-steps" dir={rtl ? "rtl" : "ltr"}>
      <li className="rf-ext-step">
        <span className="rf-ext-step-num mono num" aria-hidden="true">1</span>
        <div className="rf-ext-step-body">
          <div className="rf-ext-step-title">{s.extGuideStep1Title}</div>
          <p className="settings-hint" style={{ margin: 0 }}>{s.extGuideStep1Body}</p>
          {browsers.length > 0 ? (
            <div className="rf-browser-chips" role="group" aria-label={s.extPickBrowserLabel}>
              {browsers.map((b, idx) => {
                const isPrimary = idx === 0;
                const busy = launchingId === b.id;
                return (
                  <button
                    key={b.id}
                    type="button"
                    id={`btn-ext-browser-${b.id}`}
                    className={isPrimary ? "btn btn-cta" : "btn"}
                    disabled={launchingId !== null}
                    onClick={() => handleBrowserOneClick(b)}
                  >
                    {copiedWhich === "url" && activeBrowserId === b.id ? (
                      <IconCheck size={15} />
                    ) : (
                      <IconGlobe size={15} />
                    )}
                    <span>{busy ? b.name : b.name}</span>
                  </button>
                );
              })}
            </div>
          ) : (
            <div className="actions-row">
              <input
                type="text"
                readOnly
                dir="ltr"
                className="mono"
                value="chrome://extensions"
                aria-label={s.btnCopyExtUrl}
                onFocus={(e) => e.currentTarget.select()}
                style={{ maxWidth: 230, minHeight: 44 }}
              />
              <button
                type="button"
                id="btn-copy-ext-url-fallback"
                className="btn btn-cta"
                onClick={() => void handleCopyExactUrl("chrome://extensions")}
              >
                {copiedWhich === "url" ? <IconCheck size={15} /> : <IconCopy size={15} />}
                <span>{s.btnCopyExtUrl}</span>
              </button>
            </div>
          )}
          {renderFeedback()}
        </div>
      </li>

      <li className="rf-ext-step">
        <span className="rf-ext-step-num mono num" aria-hidden="true">2</span>
        <div className="rf-ext-step-body">
          <div className="rf-ext-step-title">{s.extGuideStep2Title}</div>
          <p className="settings-hint" style={{ margin: 0 }}>
            {rtl ? (
              <>
                في المتصفح، اضغط على <bdi dir="ltr" className="mono">Ctrl+L</bdi> ثم{" "}
                <bdi dir="ltr" className="mono">Ctrl+V</bdi> ثم{" "}
                <bdi dir="ltr" className="mono">Enter</bdi> لفتح{" "}
                <bdi dir="ltr" className="mono">{currentExtUrl}</bdi>. فعّل وضع المطوّر.
              </>
            ) : (
              <>
                In the browser, press <bdi dir="ltr" className="mono">Ctrl+L</bdi>,{" "}
                <bdi dir="ltr" className="mono">Ctrl+V</bdi>, then{" "}
                <bdi dir="ltr" className="mono">Enter</bdi> to open{" "}
                <bdi dir="ltr" className="mono">{currentExtUrl}</bdi>. Turn on Developer mode.
              </>
            )}
          </p>
        </div>
      </li>

      <li className="rf-ext-step">
        <span className="rf-ext-step-num mono num" aria-hidden="true">3</span>
        <div className="rf-ext-step-body">
          <div className="rf-ext-step-title">{s.extGuideStep3Title}</div>
          <p className="settings-hint" style={{ margin: 0 }}>
            {rtl ? (
              <>
                اسحب مجلد <bdi dir="ltr" className="mono">browser_extension</bdi> من مستكشف الملفات. إذا تعذّر السحب، اختر «تحميل إضافة غير مضغوطة» (<bdi dir="ltr">Load unpacked</bdi>) وحدّد المجلد.
              </>
            ) : (
              <>
                Drag <bdi dir="ltr" className="mono">browser_extension</bdi> from File Explorer. If dragging is unavailable, choose Load unpacked and select the folder.
              </>
            )}
          </p>
          <div className="actions-row">
            <button
              type="button"
              id="btn-open-ext-folder"
              className="btn"
              onClick={handleOpenFolder}
            >
              <IconFolder size={15} />
              <span>{s.btnOpenExtFolder}</span>
            </button>
            <button
              type="button"
              id="btn-copy-ext-folder"
              className="btn"
              onClick={() => void handleCopyFolderPath()}
            >
              {copiedWhich === "folder" ? <IconCheck size={15} /> : <IconCopy size={15} />}
              <span>{copiedWhich === "folder" ? s.extFolderCopied : s.btnCopyExtFolder}</span>
            </button>
          </div>
        </div>
      </li>
    </ol>
  );

  if (extStatus?.connected) {
    return (
      <div className="stack-sm" id="extension-guide-connected">
        <p className="settings-hint" role="status" style={{ margin: 0, color: "var(--ok)", fontWeight: 600 }}>
          {connectedLabel}
        </p>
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
