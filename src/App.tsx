import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { LOCALES, isRtl, statusLabel } from "./i18n";
import type {
  AppErrorPayload,
  AppSettings,
  DownloadFormat,
  EngineStatus,
  HistoryEntry,
  Language,
  NotificationBanner,
  QueueSnapshot,
  TaskRecord,
} from "./types";

function formatBytes(bytes: number | null, fallback: string): string {
  if (bytes === null || !Number.isFinite(bytes) || bytes <= 0) {
    return fallback;
  }
  if (bytes >= 1024 ** 3) return `${(bytes / 1024 ** 3).toFixed(2)} GB`;
  if (bytes >= 1024 ** 2) return `${(bytes / 1024 ** 2).toFixed(2)} MB`;
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${Math.round(bytes)} B`;
}

function formatEta(secs: number | null, fallback: string): string {
  if (secs === null || !Number.isFinite(secs) || secs < 0) {
    return fallback;
  }
  const total = Math.round(secs);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  if (h > 0) return `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

function extractErrorMessage(err: unknown): string {
  if (typeof err === "string") return err;
  if (err && typeof err === "object" && "message" in err) {
    return String((err as AppErrorPayload).message);
  }
  return String(err);
}

function notificationText(banner: NotificationBanner, lang: Language): string {
  const s = LOCALES[lang];
  switch (banner.code) {
    case "task_finished":
      return banner.detail ? `${s.notifFinished} (${banner.detail})` : s.notifFinished;
    case "task_error":
      return banner.detail ? `${s.notifError} ${banner.detail}` : s.notifError;
    case "task_cancelled":
      return s.notifCancelled;
    case "task_paused":
      return s.notifPaused;
    case "history_opened":
      return s.notifOpened;
    default:
      return banner.detail;
  }
}

export default function App() {
  const [lang, setLang] = useState<Language>("ar");
  const [urlInput, setUrlInput] = useState("");
  const [format, setFormat] = useState<DownloadFormat>("mp4");
  const [destDir, setDestDir] = useState("");
  const [queue, setQueue] = useState<QueueSnapshot>({
    tasks: [],
    overall_percent: 0,
    active_count: 0,
    verified_finished_count: 0,
    error_count: 0,
    notification_banner: null,
  });
  const [history, setHistory] = useState<HistoryEntry[]>([]);
  const [engine, setEngine] = useState<EngineStatus | null>(null);
  const [uiError, setUiError] = useState<string | null>(null);
  const [localBanner, setLocalBanner] = useState<NotificationBanner | null>(null);
  const [busy, setBusy] = useState(false);

  const s = LOCALES[lang];

  useEffect(() => {
    document.documentElement.lang = lang;
    document.documentElement.dir = isRtl(lang) ? "rtl" : "ltr";
  }, [lang]);

  const refreshAll = useCallback(async () => {
    try {
      const [settings, qSnap, hist] = await Promise.all([
        invoke<AppSettings>("get_settings"),
        invoke<QueueSnapshot>("get_queue_snapshot"),
        invoke<HistoryEntry[]>("get_history"),
      ]);
      setLang(settings.language);
      setDestDir((prev) => prev || settings.default_dir);
      setQueue(qSnap);
      setHistory(hist);
    } catch (err) {
      setUiError(extractErrorMessage(err));
    }
    try {
      const eng = await invoke<EngineStatus>("get_engine_status");
      setEngine(eng);
    } catch (err) {
      setUiError(extractErrorMessage(err));
    }
  }, []);

  useEffect(() => {
    void refreshAll();
    let unlistenQueue: (() => void) | null = null;
    let unlistenHistory: (() => void) | null = null;

    void listen<QueueSnapshot>("rf-queue-updated", (event) => {
      setQueue(event.payload);
    }).then((fn) => {
      unlistenQueue = fn;
    });

    void listen<HistoryEntry[]>("rf-history-updated", (event) => {
      setHistory(event.payload);
    }).then((fn) => {
      unlistenHistory = fn;
    });

    return () => {
      if (unlistenQueue) unlistenQueue();
      if (unlistenHistory) unlistenHistory();
    };
  }, [refreshAll]);

  const handleLanguageChange = async (nextLang: Language) => {
    setUiError(null);
    try {
      const updated = await invoke<AppSettings>("set_language", { language: nextLang });
      setLang(updated.language);
    } catch (err) {
      setUiError(extractErrorMessage(err));
    }
  };

  const handlePickFolder = async () => {
    setUiError(null);
    try {
      const selected = await invoke<string | null>("pick_destination_folder", {
        initialDir: destDir || null,
      });
      if (selected) {
        setDestDir(selected);
        await invoke<AppSettings>("set_default_dir", { dir: selected });
      }
    } catch (err) {
      setUiError(extractErrorMessage(err));
    }
  };

  const handleEnqueue = async (event: React.FormEvent) => {
    event.preventDefault();
    setUiError(null);
    setLocalBanner(null);
    setBusy(true);
    try {
      await invoke<TaskRecord>("enqueue_download", {
        url: urlInput.trim(),
        format,
        destDir: destDir.trim(),
      });
      setUrlInput("");
    } catch (err) {
      setUiError(extractErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const handlePause = async (taskId: number) => {
    setUiError(null);
    try {
      await invoke<TaskRecord>("pause_task", { taskId });
    } catch (err) {
      setUiError(extractErrorMessage(err));
    }
  };

  const handleResume = async (taskId: number) => {
    setUiError(null);
    try {
      await invoke<TaskRecord>("resume_task", { taskId });
    } catch (err) {
      setUiError(extractErrorMessage(err));
    }
  };

  const handleCancel = async (taskId: number) => {
    setUiError(null);
    try {
      await invoke<TaskRecord>("cancel_task", { taskId });
    } catch (err) {
      setUiError(extractErrorMessage(err));
    }
  };

  const handleOpenHistory = async (entryId: string) => {
    setUiError(null);
    setLocalBanner(null);
    try {
      await invoke("open_history_file", { entryId });
      setLocalBanner({ kind: "info", code: "history_opened", detail: "" });
    } catch (err) {
      setUiError(extractErrorMessage(err));
    }
  };

  const activeBanner = uiError
    ? { kind: "error" as const, text: `${s.errorPrefix}: ${uiError}` }
    : localBanner
      ? { kind: localBanner.kind, text: notificationText(localBanner, lang) }
      : queue.notification_banner
        ? {
            kind: queue.notification_banner.kind,
            text: notificationText(queue.notification_banner, lang),
          }
        : null;

  return (
    <main className="app-shell">
      <header className="app-header">
        <div className="brand-group">
          <h1>{s.appName}</h1>
          <p>{s.subtitle}</p>
        </div>
        <div className="lang-switch" role="group" aria-label={s.langToggleLabel}>
          <span className="lang-switch-label">{s.langToggleLabel}</span>
          <button
            type="button"
            id="btn-lang-ar"
            className={lang === "ar" ? "active-pill" : ""}
            aria-pressed={lang === "ar"}
            onClick={() => void handleLanguageChange("ar")}
          >
            {s.langArabic}
          </button>
          <button
            type="button"
            id="btn-lang-en"
            className={lang === "en" ? "active-pill" : ""}
            aria-pressed={lang === "en"}
            onClick={() => void handleLanguageChange("en")}
          >
            {s.langEnglish}
          </button>
        </div>
      </header>

      {activeBanner && (
        <div
          id="status-banner"
          className={`banner ${activeBanner.kind}`}
          role="status"
          aria-live="polite"
          aria-label={s.ariaStatusRegion}
        >
          {activeBanner.text}
        </div>
      )}

      <section className="card" aria-labelledby="download-heading">
        <div className="card-header">
          <h2 id="download-heading" className="card-title">
            {s.sectionDownload}
          </h2>
        </div>
        <form onSubmit={(e) => void handleEnqueue(e)} className="list">
          <div className="form-grid">
            <div className="field">
              <label htmlFor="url-input">{s.urlLabel}</label>
              <input
                id="url-input"
                type="url"
                className="mono"
                value={urlInput}
                onChange={(e) => setUrlInput(e.target.value)}
                placeholder={s.urlPlaceholder}
                required
              />
            </div>
            <div className="field">
              <label htmlFor="format-select">{s.formatLabel}</label>
              <select
                id="format-select"
                value={format}
                onChange={(e) => setFormat(e.target.value as DownloadFormat)}
              >
                <option value="mp4">{s.formatMp4}</option>
                <option value="mp3">{s.formatMp3}</option>
              </select>
            </div>
          </div>

          <div className="field">
            <label htmlFor="dest-input">{s.destLabel}</label>
            <div className="row-inline">
              <input
                id="dest-input"
                type="text"
                className="mono"
                value={destDir}
                onChange={(e) => setDestDir(e.target.value)}
                placeholder={s.destPlaceholder}
                required
              />
              <button type="button" id="btn-browse" onClick={() => void handlePickFolder()}>
                {s.btnBrowse}
              </button>
              <button type="submit" id="btn-start" className="primary" disabled={busy}>
                {s.btnStart}
              </button>
            </div>
          </div>
        </form>
      </section>

      <section className="card" aria-labelledby="queue-heading">
        <div className="card-header">
          <h2 id="queue-heading" className="card-title">
            {s.sectionQueue}
          </h2>
          <div className="overall-bar-wrap">
            <span>{s.overallProgress}</span>
            <div className="progress-track" aria-hidden="true">
              <div
                className={`progress-fill ${queue.verified_finished_count > 0 && queue.active_count === 0 && queue.error_count === 0 ? "finished" : ""}`}
                style={{ width: `${Math.min(100, Math.max(0, queue.overall_percent))}%` }}
              />
            </div>
            <span className="mono">{Math.round(queue.overall_percent)}%</span>
          </div>
        </div>

        {queue.tasks.length === 0 ? (
          <div className="empty-state">{s.queueEmpty}</div>
        ) : (
          <div className="list">
            {queue.tasks.map((task) => {
              const canPause =
                task.status === "extracting" ||
                task.status === "downloading" ||
                task.status === "processing";
              const canResume = task.status === "paused";
              const canCancel =
                task.status === "extracting" ||
                task.status === "downloading" ||
                task.status === "processing" ||
                task.status === "verifying" ||
                task.status === "paused";
              return (
                <article className="task-row" key={task.task_id} data-task-id={task.task_id}>
                  <div className="task-top">
                    <div className="task-title" dir="auto">
                      {task.title}
                    </div>
                    <span className={`badge ${task.status}`}>{statusLabel(s, task.status)}</span>
                  </div>
                  <div className="progress-track" aria-hidden="true">
                    <div
                      className={`progress-fill ${task.status}`}
                      style={{ width: `${Math.min(100, Math.max(0, task.percent))}%` }}
                    />
                  </div>
                  <div className="meta-row">
                    <span className="mono">{Math.round(task.percent)}%</span>
                    <span className="mono">{task.format.toUpperCase()}</span>
                    <span>
                      {s.speedLabel}:{" "}
                      <span className="mono">
                        {task.speed_bps !== null
                          ? `${formatBytes(task.speed_bps, s.unitUnknown)}${s.bytesPerSec}`
                          : s.unitUnknown}
                      </span>
                    </span>
                    <span>
                      {s.etaLabel}:{" "}
                      <span className="mono">{formatEta(task.eta_secs, s.unitUnknown)}</span>
                    </span>
                    <span>
                      {s.sizeLabel}:{" "}
                      <span className="mono">
                        {formatBytes(task.file_size_bytes ?? task.total_bytes, s.unitUnknown)}
                      </span>
                    </span>
                  </div>
                  {task.error_detail && <div className="error-text">{task.error_detail}</div>}
                  <div className="task-actions">
                    {canPause && (
                      <button
                        type="button"
                        className="btn-pause"
                        onClick={() => void handlePause(task.task_id)}
                      >
                        {s.btnPause}
                      </button>
                    )}
                    {canResume && (
                      <button
                        type="button"
                        className="btn-resume primary"
                        onClick={() => void handleResume(task.task_id)}
                      >
                        {s.btnResume}
                      </button>
                    )}
                    {canCancel && (
                      <button
                        type="button"
                        className="btn-cancel danger"
                        onClick={() => void handleCancel(task.task_id)}
                      >
                        {s.btnCancel}
                      </button>
                    )}
                  </div>
                </article>
              );
            })}
          </div>
        )}
      </section>

      <section className="card" aria-labelledby="history-heading">
        <div className="card-header">
          <h2 id="history-heading" className="card-title">
            {s.sectionHistory}
          </h2>
          <span className="mono">{history.length}</span>
        </div>
        {history.length === 0 ? (
          <div className="empty-state">{s.historyEmpty}</div>
        ) : (
          <div className="list">
            {history.map((entry) => (
              <article className="history-row" key={entry.entry_id} data-entry-id={entry.entry_id}>
                <div className="history-info">
                  <div className="task-title" dir="auto">
                    {entry.title}
                  </div>
                  <div className="meta-row">
                    <span className="mono">{entry.format.toUpperCase()}</span>
                    <span className="mono">{formatBytes(entry.file_size_bytes, s.unitUnknown)}</span>
                    <span className="mono">{entry.completed_at}</span>
                  </div>
                  <div className="history-path mono">{entry.filepath}</div>
                </div>
                <button
                  type="button"
                  className="btn-open-history"
                  onClick={() => void handleOpenHistory(entry.entry_id)}
                >
                  {s.btnOpenFile}
                </button>
              </article>
            ))}
          </div>
        )}
      </section>

      {engine && (
        <section className="card" aria-labelledby="engine-heading">
          <div className="card-header">
            <h2 id="engine-heading" className="card-title">
              {s.sectionEngine}
            </h2>
          </div>
          <div className="engine-grid">
            <div className="engine-item">
              <span className="engine-label">{s.dataDirLabel}</span>
              <span className="engine-value">{engine.data_dir}</span>
            </div>
            <div className="engine-item">
              <span className="engine-label">{s.webview2Label}</span>
              <span className={`engine-value ${engine.webview2_version ? "ok-text" : "bad-text"}`}>
                {engine.webview2_version ?? s.toolMissing}
              </span>
            </div>
            <div className="engine-item">
              <span className="engine-label">yt-dlp</span>
              <span className={`engine-value ${engine.yt_dlp.present ? "ok-text" : "bad-text"}`}>
                {engine.yt_dlp.present ? engine.yt_dlp.version ?? s.toolAvailable : s.toolMissing}
              </span>
            </div>
            <div className="engine-item">
              <span className="engine-label">ffmpeg</span>
              <span className={`engine-value ${engine.ffmpeg.present ? "ok-text" : "bad-text"}`}>
                {engine.ffmpeg.present ? engine.ffmpeg.version ?? s.toolAvailable : s.toolMissing}
              </span>
            </div>
            <div className="engine-item">
              <span className="engine-label">ffprobe</span>
              <span className={`engine-value ${engine.ffprobe.present ? "ok-text" : "bad-text"}`}>
                {engine.ffprobe.present ? engine.ffprobe.version ?? s.toolAvailable : s.toolMissing}
              </span>
            </div>
            <div className="engine-item">
              <span className="engine-label">{s.quickjsCheckLabel}</span>
              <span className={`engine-value ${engine.quickjs_recognized ? "ok-text" : "bad-text"}`}>
                {engine.quickjs_recognized ? s.quickjsOk : s.quickjsFail}
              </span>
            </div>
          </div>
        </section>
      )}
    </main>
  );
}
