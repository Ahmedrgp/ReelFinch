import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { LOCALES, formatSummaryInline, isRtl, statusLabel } from "./i18n";
import type {
  AppErrorPayload,
  AppSettings,
  ArchiveInfo,
  BackupExportResult,
  BackupImportResult,
  ConflictPolicy,
  DownloadFormat,
  EngineStatus,
  Language,
  LegacyDetection,
  LegacyMigrationPreview,
  LegacyMigrationResult,
  LibraryItem,
  MigrationRollbackResult,
  NotificationBanner,
  PostQueueAction,
  QueueSnapshot,
  TaskRecord,
} from "./types";

type ActiveTab = "queue" | "library" | "data";
type LibraryFilter = "all" | "video" | "audio" | "missing";

const PAGE_SIZE = 50;

function formatBytes(bytes: number | null, fallback: string): string {
  if (bytes === null || !Number.isFinite(bytes) || bytes <= 0) return fallback;
  if (bytes >= 1024 ** 3) return `${(bytes / 1024 ** 3).toFixed(2)} GB`;
  if (bytes >= 1024 ** 2) return `${(bytes / 1024 ** 2).toFixed(2)} MB`;
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${Math.round(bytes)} B`;
}

function renderFilename(name: string) {
  const dot = name.lastIndexOf(".");
  if (dot <= 0 || dot === name.length - 1 || name.length - dot > 8) {
    return <bdi dir="auto">{name}</bdi>;
  }
  const stem = name.slice(0, dot);
  const ext = name.slice(dot);
  return (
    <bdi dir="auto">
      {stem}
      <bdi dir="ltr">{ext}</bdi>
    </bdi>
  );
}

function formatEta(secs: number | null, fallback: string): string {
  if (secs === null || !Number.isFinite(secs) || secs < 0) return fallback;
  const total = Math.round(secs);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  if (h > 0) return `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

function extractError(err: unknown): string {
  if (typeof err === "string") return err;
  if (err && typeof err === "object" && "message" in err) {
    return String((err as AppErrorPayload).message);
  }
  return String(err);
}

function bannerText(banner: NotificationBanner, lang: Language): string {
  const s = LOCALES[lang];
  const sumStr = banner.summary ? ` (${formatSummaryInline(s, banner.summary)})` : "";
  switch (banner.code) {
    case "task_finished":
      return banner.detail ? `${s.notifFinished} (${banner.detail})` : s.notifFinished;
    case "task_error":
      return banner.detail ? `${s.notifError} ${banner.detail}` : s.notifError;
    case "task_cancelled":
      return s.notifCancelled;
    case "task_paused":
      return s.notifPaused;
    case "task_skipped":
      return banner.detail ? `${s.notifSkipped} (${banner.detail})` : s.notifSkipped;
    case "task_skipped_archive":
      return s.notifSkippedArchive;
    case "queue_completed":
      return `${s.notifQueueCompleted}${sumStr}`;
    case "queue_partial_failure":
      return `${s.notifQueuePartial}${sumStr}`;
    case "queue_failed":
      return `${s.notifQueueFailed}${sumStr}`;
    case "queue_cancelled":
      return `${s.notifQueueCancelled}${sumStr}`;
    case "conflict_required":
      return banner.detail ? `${s.notifConflictRequired} (${banner.detail})` : s.notifConflictRequired;
    default:
      return banner.detail;
  }
}

export default function App() {
  const [tab, setTab] = useState<ActiveTab>("queue");
  const [lang, setLang] = useState<Language>("ar");
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [urlInput, setUrlInput] = useState("");
  const [format, setFormat] = useState<DownloadFormat>("mp4");
  const [conflictPolicy, setConflictPolicy] = useState<ConflictPolicy>("rename");
  const [useArchive, setUseArchive] = useState(false);
  const [destDir, setDestDir] = useState("");
  const [queue, setQueue] = useState<QueueSnapshot>({
    tasks: [],
    overall_percent: 0,
    summary: {
      total_leaf: 0,
      active: 0,
      queued: 0,
      paused: 0,
      succeeded: 0,
      skipped: 0,
      failed: 0,
      cancelled: 0,
    },
    active_count: 0,
    verified_finished_count: 0,
    error_count: 0,
    notification_banner: null,
    power_action_status: null,
    pending_conflicts: [],
  });
  const [queuePage, setQueuePage] = useState(0);

  // Library state
  const [libraryItems, setLibraryItems] = useState<LibraryItem[]>([]);
  const [libSearch, setLibSearch] = useState("");
  const [libFilter, setLibFilter] = useState<LibraryFilter>("all");
  const [libPage, setLibPage] = useState(0);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);

  // Data, Settings, Archive, Backup & Migration state
  const [archiveInfo, setArchiveInfo] = useState<ArchiveInfo>({ count: 0, entries: [] });
  const [backupPath, setBackupPath] = useState("");
  const [proxyDraft, setProxyDraft] = useState("");
  const [concurrentDraft, setConcurrentDraft] = useState(1);
  const [rateLimitDraft, setRateLimitDraft] = useState(0);
  const [powerActionDraft, setPowerActionDraft] = useState<PostQueueAction>("none");
  const [allowPowerFailDraft, setAllowPowerFailDraft] = useState(false);
  const [legacyDir, setLegacyDir] = useState("");
  const [legacyDetection, setLegacyDetection] = useState<LegacyDetection | null>(null);
  const [legacyPreview, setLegacyPreview] = useState<LegacyMigrationPreview | null>(null);
  const [rollbackAvailable, setRollbackAvailable] = useState(false);
  const [errorLogTail, setErrorLogTail] = useState("");
  const [engine, setEngine] = useState<EngineStatus | null>(null);

  const [uiError, setUiError] = useState<string | null>(null);
  const [localMsg, setLocalMsg] = useState<{ kind: "info" | "success" | "warning" | "error"; text: string } | null>(null);
  const [busy, setBusy] = useState(false);

  const s = LOCALES[lang];

  useEffect(() => {
    document.documentElement.lang = lang;
    document.documentElement.dir = isRtl(lang) ? "rtl" : "ltr";
  }, [lang]);

  const applyLoadedSettings = useCallback((st: AppSettings) => {
    setSettings(st);
    setLang(st.language);
    setDestDir((prev) => prev || st.default_dir);
    setConflictPolicy(st.conflict_policy);
    setUseArchive(st.use_download_archive);
    setConcurrentDraft(st.concurrent_downloads);
    setRateLimitDraft(st.rate_limit_kbps);
    setPowerActionDraft(st.post_queue_action);
    setAllowPowerFailDraft(st.allow_power_action_on_failure);
  }, []);

  const refreshLibrary = useCallback(async (search: string, filter: LibraryFilter) => {
    try {
      const items = await invoke<LibraryItem[]>("query_library", { search, filter });
      setLibraryItems(items);
      setLibPage(0);
    } catch (err) {
      setUiError(extractError(err));
    }
  }, []);

  const refreshDataPanel = useCallback(async () => {
    try {
      const [arc, logTxt, canRb, st] = await Promise.all([
        invoke<ArchiveInfo>("get_archive_info"),
        invoke<string>("get_error_log_tail", { maxLines: 120 }),
        invoke<boolean>("has_migration_rollback"),
        invoke<AppSettings>("get_settings"),
      ]);
      setArchiveInfo(arc);
      setErrorLogTail(logTxt);
      setRollbackAvailable(canRb);
      applyLoadedSettings(st);
    } catch (err) {
      setUiError(extractError(err));
    }
  }, [applyLoadedSettings]);

  const refreshAll = useCallback(async () => {
    try {
      const [st, qSnap, arc, canRb] = await Promise.all([
        invoke<AppSettings>("get_settings"),
        invoke<QueueSnapshot>("get_queue_snapshot"),
        invoke<ArchiveInfo>("get_archive_info"),
        invoke<boolean>("has_migration_rollback"),
      ]);
      applyLoadedSettings(st);
      setQueue(qSnap);
      setArchiveInfo(arc);
      setRollbackAvailable(canRb);
      await refreshLibrary(libSearch, libFilter);
    } catch (err) {
      setUiError(extractError(err));
    }
    try {
      const eng = await invoke<EngineStatus>("get_engine_status");
      setEngine(eng);
    } catch (err) {
      setUiError(extractError(err));
    }
  }, [applyLoadedSettings, libFilter, libSearch, refreshLibrary]);

  useEffect(() => {
    void refreshAll();
    let unQueue: (() => void) | null = null;
    let unHist: (() => void) | null = null;
    void listen<QueueSnapshot>("rf-queue-updated", (ev) => {
      setQueue(ev.payload);
    }).then((fn) => {
      unQueue = fn;
    });
    void listen("rf-history-updated", () => {
      void refreshLibrary(libSearch, libFilter);
    }).then((fn) => {
      unHist = fn;
    });
    return () => {
      if (unQueue) unQueue();
      if (unHist) unHist();
    };
  }, [libFilter, libSearch, refreshAll, refreshLibrary]);

  useEffect(() => {
    if (tab === "library") {
      void refreshLibrary(libSearch, libFilter);
    } else if (tab === "data") {
      void refreshDataPanel();
    }
  }, [libFilter, libSearch, refreshDataPanel, refreshLibrary, tab]);

  const handleLanguage = async (next: Language) => {
    setUiError(null);
    try {
      const st = await invoke<AppSettings>("set_language", { language: next });
      applyLoadedSettings(st);
    } catch (err) {
      setUiError(extractError(err));
    }
  };

  const handleBrowseDest = async () => {
    setUiError(null);
    try {
      const picked = await invoke<string | null>("pick_destination_folder", { initialDir: destDir || null });
      if (picked) {
        setDestDir(picked);
        await invoke("set_default_dir", { dir: picked });
      }
    } catch (err) {
      setUiError(extractError(err));
    }
  };

  const handleEnqueue = async (e: React.FormEvent) => {
    e.preventDefault();
    setUiError(null);
    setLocalMsg(null);
    const lines = urlInput
      .split(/\r?\n/)
      .map((l) => l.trim())
      .filter((l) => l.length > 0);
    if (lines.length === 0) return;

    setBusy(true);
    try {
      if (lines.length === 1) {
        await invoke<TaskRecord>("enqueue_download", {
          url: lines[0],
          format,
          destDir: destDir.trim(),
          conflictPolicy,
          useArchive,
        });
      } else {
        await invoke<TaskRecord>("enqueue_batch_group", {
          title: `${s.batchGroupLabel} (${lines.length})`,
          urls: lines,
          format,
          destDir: destDir.trim(),
          conflictPolicy,
          useArchive,
        });
      }
      setUrlInput("");
    } catch (err) {
      setUiError(extractError(err));
    } finally {
      setBusy(false);
    }
  };

  const runAction = async (fn: () => Promise<unknown>) => {
    setUiError(null);
    setLocalMsg(null);
    try {
      await fn();
    } catch (err) {
      setUiError(extractError(err));
    }
  };

  const handleSaveSettings = async () => {
    setUiError(null);
    try {
      const patch: Record<string, unknown> = {
        concurrent_downloads: concurrentDraft,
        rate_limit_kbps: rateLimitDraft,
        conflict_policy: conflictPolicy,
        use_download_archive: useArchive,
        post_queue_action: powerActionDraft,
        allow_power_action_on_failure: allowPowerFailDraft,
      };
      if (proxyDraft.trim().length > 0) {
        patch.proxy_url = proxyDraft.trim();
      }
      const st = await invoke<AppSettings>("update_settings", { patch });
      applyLoadedSettings(st);
      setProxyDraft("");
      setLocalMsg({ kind: "success", text: s.settingsSaved });
    } catch (err) {
      setUiError(extractError(err));
    }
  };

  const handleClearProxy = async () => {
    setUiError(null);
    try {
      const st = await invoke<AppSettings>("update_settings", { patch: { proxy_url: "" } });
      applyLoadedSettings(st);
      setProxyDraft("");
      setLocalMsg({ kind: "info", text: s.settingsSaved });
    } catch (err) {
      setUiError(extractError(err));
    }
  };

  const handleExportBackup = async () => {
    setUiError(null);
    try {
      let target = backupPath.trim();
      if (!target) {
        const picked = await invoke<string | null>("pick_backup_file", { saveMode: true });
        if (!picked) return;
        target = picked;
        setBackupPath(picked);
      }
      const res = await invoke<BackupExportResult>("export_backup_zip", { outPath: target });
      setLocalMsg({ kind: "success", text: `${s.backupExported} (${res.history_count} / ${res.archive_count})` });
    } catch (err) {
      setUiError(extractError(err));
    }
  };

  const handleImportBackup = async () => {
    setUiError(null);
    try {
      let target = backupPath.trim();
      if (!target) {
        const picked = await invoke<string | null>("pick_backup_file", { saveMode: false });
        if (!picked) return;
        target = picked;
        setBackupPath(picked);
      }
      const res = await invoke<BackupImportResult>("import_backup_zip", { inPath: target });
      await refreshDataPanel();
      await refreshLibrary(libSearch, libFilter);
      setLocalMsg({ kind: "success", text: `${s.backupImported} (${res.format})` });
    } catch (err) {
      setUiError(extractError(err));
    }
  };

  const handleDetectLegacy = async () => {
    setUiError(null);
    try {
      const det = await invoke<LegacyDetection>("detect_legacy_byload_data", {
        sourceDir: legacyDir.trim() || null,
      });
      setLegacyDetection(det);
      if (det.source_dir) setLegacyDir(det.source_dir);
      setLegacyPreview(null);
      setLocalMsg({
        kind: det.exists ? "info" : "warning",
        text: det.exists
          ? `${s.migrationDetected} (${det.queue_count} / ${det.history_count} / ${det.archive_count})`
          : s.migrationNoData,
      });
    } catch (err) {
      setUiError(extractError(err));
    }
  };

  const handlePreviewMigration = async () => {
    setUiError(null);
    try {
      const prev = await invoke<LegacyMigrationPreview>("preview_legacy_migration", {
        sourceDir: legacyDir.trim(),
      });
      setLegacyPreview(prev);
      setLocalMsg({ kind: "info", text: s.migrationPreviewReady });
    } catch (err) {
      setUiError(extractError(err));
    }
  };

  const handleRunMigration = async () => {
    setUiError(null);
    try {
      const res = await invoke<LegacyMigrationResult>("migrate_from_legacy_byload", {
        sourceDir: legacyDir.trim(),
      });
      setRollbackAvailable(res.rollback_available);
      await refreshDataPanel();
      await refreshLibrary(libSearch, libFilter);
      setLocalMsg({
        kind: "success",
        text: `${s.migrationDone} (Q:${res.queue_imported}, H:${res.history_imported}, A:${res.archive_imported})`,
      });
    } catch (err) {
      setUiError(extractError(err));
    }
  };

  const handleRollbackMigration = async () => {
    setUiError(null);
    try {
      const res = await invoke<MigrationRollbackResult>("rollback_legacy_migration");
      setRollbackAvailable(false);
      await refreshDataPanel();
      await refreshLibrary(libSearch, libFilter);
      setLocalMsg({ kind: "info", text: `${s.migrationRolledBack} (${res.restored_files})` });
    } catch (err) {
      setUiError(extractError(err));
    }
  };

  const sum = queue.summary;
  const hasAnyTask = queue.tasks.length > 0;
  const canPauseAll = sum.active + sum.queued > 0;
  const canResumeAll = sum.paused > 0;
  const canCancelAll = sum.active + sum.queued + sum.paused > 0;
  const canRetryFailed = sum.failed > 0;
  const canClearFinished = sum.succeeded + sum.skipped + sum.cancelled > 0;

  const queueTotalPages = Math.max(1, Math.ceil(queue.tasks.length / PAGE_SIZE));
  const safeQueuePage = Math.min(queuePage, queueTotalPages - 1);
  const visibleTasks = useMemo(
    () => queue.tasks.slice(safeQueuePage * PAGE_SIZE, (safeQueuePage + 1) * PAGE_SIZE),
    [queue.tasks, safeQueuePage]
  );

  const libTotalPages = Math.max(1, Math.ceil(libraryItems.length / PAGE_SIZE));
  const safeLibPage = Math.min(libPage, libTotalPages - 1);
  const visibleLib = useMemo(
    () => libraryItems.slice(safeLibPage * PAGE_SIZE, (safeLibPage + 1) * PAGE_SIZE),
    [libraryItems, safeLibPage]
  );

  const topBanner = uiError
    ? { kind: "error" as const, text: `${s.errorPrefix}: ${uiError}` }
    : localMsg
      ? localMsg
      : queue.notification_banner
        ? {
            kind: queue.notification_banner.kind,
            text: bannerText(queue.notification_banner, lang),
          }
        : null;

  return (
    <main className="app-shell">
      <header className="app-header">
        <div className="brand-group">
          <h1>{s.appName}</h1>
          <p>{s.subtitle}</p>
        </div>
        <div className="header-controls">
          <nav className="tabs" role="tablist">
            <button
              type="button"
              id="tab-queue"
              role="tab"
              aria-selected={tab === "queue"}
              className={tab === "queue" ? "active-pill" : ""}
              onClick={() => setTab("queue")}
            >
              {s.tabQueue}
            </button>
            <button
              type="button"
              id="tab-library"
              role="tab"
              aria-selected={tab === "library"}
              className={tab === "library" ? "active-pill" : ""}
              onClick={() => setTab("library")}
            >
              {s.tabLibrary}
            </button>
            <button
              type="button"
              id="tab-data"
              role="tab"
              aria-selected={tab === "data"}
              className={tab === "data" ? "active-pill" : ""}
              onClick={() => setTab("data")}
            >
              {s.tabData}
            </button>
          </nav>
          <div className="lang-switch" role="group" aria-label={s.langToggleLabel}>
            <span className="lang-switch-label">{s.langToggleLabel}</span>
            <button
              type="button"
              id="btn-lang-ar"
              className={lang === "ar" ? "active-pill" : ""}
              onClick={() => void handleLanguage("ar")}
            >
              {s.langArabic}
            </button>
            <button
              type="button"
              id="btn-lang-en"
              className={lang === "en" ? "active-pill" : ""}
              onClick={() => void handleLanguage("en")}
            >
              {s.langEnglish}
            </button>
          </div>
        </div>
      </header>

      {topBanner && (
        <div
          id="status-banner"
          className={`banner ${topBanner.kind}`}
          role="status"
          aria-live="polite"
          aria-label={s.ariaStatusRegion}
        >
          {topBanner.text}
        </div>
      )}

      {queue.power_action_status && (
        <div
          id="power-status-banner"
          className={`banner ${queue.power_action_status.executed ? "info" : "warning"}`}
        >
          {queue.power_action_status.executed ? (
            <>
              {s.powerExecutedTitle} <span className="mono">{queue.power_action_status.detail}</span>
            </>
          ) : (
            <>
              {s.powerBlockedTitle} {s.powerBlockedReason} ({formatSummaryInline(s, sum)})
            </>
          )}
        </div>
      )}

      {queue.pending_conflicts.length > 0 && (
        <section className="card" id="conflict-card">
          <div className="card-header">
            <h2 className="card-title">{s.conflictPromptTitle}</h2>
          </div>
          <div className="list">
            {queue.pending_conflicts.map((c) => (
              <div className="task-row" key={c.task_id}>
                <div className="task-title">
                  <bdi dir="ltr">{c.title}</bdi>
                </div>
                <div className="path-text">
                  {s.conflictExisting} <span className="mono">{c.existing_path}</span>
                </div>
                <div className="path-text">
                  {s.conflictSuggested} <span className="mono">{c.suggested_path}</span>
                </div>
                <div className="actions-row">
                  <button
                    type="button"
                    className="primary btn-conflict-rename"
                    onClick={() =>
                      void runAction(() =>
                        invoke("resolve_conflict", { taskId: c.task_id, decision: "rename" })
                      )
                    }
                  >
                    {s.conflictBtnRename}
                  </button>
                  <button
                    type="button"
                    className="warning btn-conflict-overwrite"
                    onClick={() =>
                      void runAction(() =>
                        invoke("resolve_conflict", { taskId: c.task_id, decision: "overwrite" })
                      )
                    }
                  >
                    {s.conflictBtnOverwrite}
                  </button>
                  <button
                    type="button"
                    className="btn-conflict-skip"
                    onClick={() =>
                      void runAction(() =>
                        invoke("resolve_conflict", { taskId: c.task_id, decision: "skip" })
                      )
                    }
                  >
                    {s.conflictBtnSkip}
                  </button>
                </div>
              </div>
            ))}
          </div>
        </section>
      )}

      {tab === "queue" && (
        <>
          <section className="card">
            <div className="card-header">
              <h2 className="card-title">{s.sectionDownload}</h2>
            </div>
            <form onSubmit={(e) => void handleEnqueue(e)} className="list">
              <div className="field">
                <label htmlFor="url-input">{s.urlLabel}</label>
                <textarea
                  id="url-input"
                  className="mono"
                  value={urlInput}
                  onChange={(e) => setUrlInput(e.target.value)}
                  placeholder={s.urlPlaceholder}
                  required
                />
                <span className="hint">{s.batchHint}</span>
              </div>
              <div className="form-grid">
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
                <div className="field">
                  <label htmlFor="conflict-select">{s.conflictLabel}</label>
                  <select
                    id="conflict-select"
                    value={conflictPolicy}
                    onChange={(e) => setConflictPolicy(e.target.value as ConflictPolicy)}
                  >
                    <option value="rename">{s.conflictRename}</option>
                    <option value="skip">{s.conflictSkip}</option>
                    <option value="overwrite">{s.conflictOverwrite}</option>
                    <option value="ask">{s.conflictAsk}</option>
                  </select>
                </div>
                <div className="field" style={{ justifyContent: "flex-end" }}>
                  <label className="checkbox-row">
                    <input
                      id="use-archive-chk"
                      type="checkbox"
                      checked={useArchive}
                      onChange={(e) => setUseArchive(e.target.checked)}
                    />
                    <span>{s.useArchiveLabel}</span>
                  </label>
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
                  <button type="button" id="btn-browse" onClick={() => void handleBrowseDest()}>
                    {s.btnBrowse}
                  </button>
                  <button type="submit" id="btn-start" className="primary" disabled={busy}>
                    {s.btnStart}
                  </button>
                </div>
              </div>
            </form>
          </section>

          <section className="card">
            <div className="card-header">
              <h2 className="card-title">{s.sectionQueue}</h2>
              <div className="overall-bar-wrap">
                <span>{s.overallProgress}</span>
                <div className="progress-track">
                  <div
                    className={`progress-fill ${sum.failed > 0 && sum.succeeded > 0 ? "partial_failure" : sum.succeeded > 0 && sum.active + sum.queued === 0 && sum.failed === 0 ? "finished" : ""}`}
                    style={{ width: `${Math.min(100, Math.max(0, queue.overall_percent))}%` }}
                  />
                </div>
                <span className="mono">{Math.round(queue.overall_percent)}%</span>
              </div>
            </div>

            {hasAnyTask && (
              <>
                <div className="summary-strip" id="queue-summary">
                  <span className="summary-chip">{s.summaryTotal}: <strong>{sum.total_leaf}</strong></span>
                  <span className="summary-chip">{s.summaryActive}: <strong>{sum.active}</strong></span>
                  <span className="summary-chip">{s.summaryQueued}: <strong>{sum.queued}</strong></span>
                  <span className="summary-chip warn">{s.summaryPaused}: <strong>{sum.paused}</strong></span>
                  <span className="summary-chip ok">{s.summarySucceeded}: <strong>{sum.succeeded}</strong></span>
                  <span className="summary-chip ok">{s.summarySkipped}: <strong>{sum.skipped}</strong></span>
                  <span className="summary-chip fail">{s.summaryFailed}: <strong>{sum.failed}</strong></span>
                  <span className="summary-chip">{s.summaryCancelled}: <strong>{sum.cancelled}</strong></span>
                </div>
                <div className="actions-row" style={{ marginBlockEnd: 10 }}>
                  {canPauseAll && (
                    <button type="button" id="btn-pause-all" onClick={() => void runAction(() => invoke("pause_all"))}>
                      {s.btnPauseAll}
                    </button>
                  )}
                  {canResumeAll && (
                    <button type="button" id="btn-resume-all" onClick={() => void runAction(() => invoke("resume_all"))}>
                      {s.btnResumeAll}
                    </button>
                  )}
                  {canCancelAll && (
                    <button type="button" id="btn-cancel-all" className="danger" onClick={() => void runAction(() => invoke("cancel_all"))}>
                      {s.btnCancelAll}
                    </button>
                  )}
                  {canRetryFailed && (
                    <button
                      type="button"
                      id="btn-retry-failed-only"
                      className="primary"
                      onClick={() => void runAction(() => invoke("retry_failed_only"))}
                    >
                      {s.btnRetryFailedOnly}
                    </button>
                  )}
                  {canClearFinished && (
                    <button
                      type="button"
                      id="btn-clear-finished"
                      onClick={() => void runAction(() => invoke("clear_finished"))}
                    >
                      {s.btnClearFinished}
                    </button>
                  )}
                </div>
              </>
            )}

            {!hasAnyTask ? (
              <div className="empty-state" id="queue-empty">{s.queueEmpty}</div>
            ) : (
              <>
                <div className="list">
                  {visibleTasks.map((task) => {
                    const isActive =
                      task.status === "queued" ||
                      task.status === "extracting" ||
                      task.status === "downloading" ||
                      task.status === "processing" ||
                      task.status === "verifying";
                    const canPause = !task.is_parent && isActive;
                    const canResume =
                      !task.is_parent &&
                      task.status === "paused" &&
                      !queue.pending_conflicts.some((c) => c.task_id === task.task_id);
                    const canCancel = !task.is_parent && (isActive || task.status === "paused");
                    const canRetry = !task.is_parent && (task.status === "error" || task.status === "cancelled");
                    const canRemove = !task.is_parent && !isActive;

                    return (
                      <article
                        key={task.task_id}
                        data-task-id={task.task_id}
                        className={`task-row ${task.is_parent ? "parent-row" : task.parent_task_id !== null ? "child-row" : ""}`}
                      >
                        <div className="task-top">
                          <div className="task-title">{renderFilename(task.title)}</div>
                          <span className={`badge ${task.status}`}>{statusLabel(s, task.status)}</span>
                        </div>
                        <div className="progress-track">
                          <div
                            className={`progress-fill ${task.status}`}
                            style={{ width: `${Math.min(100, Math.max(0, task.percent))}%` }}
                          />
                        </div>
                        <div className="meta-row">
                          <span className="mono">{Math.round(task.percent)}%</span>
                          <span className="mono">{task.format.toUpperCase()}</span>
                          {task.child_summary ? (
                            <span>{formatSummaryInline(s, task.child_summary)}</span>
                          ) : (
                            <>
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
                            </>
                          )}
                        </div>
                        {task.filepath && !task.is_parent && (
                          <div className="path-text mono">{task.filepath}</div>
                        )}
                        {task.error_detail && <div className="error-text">{task.error_detail}</div>}
                        {!task.is_parent && (
                          <div className="actions-row">
                            {canPause && (
                              <button type="button" className="btn-pause" onClick={() => void runAction(() => invoke("pause_task", { taskId: task.task_id }))}>
                                {s.btnPause}
                              </button>
                            )}
                            {canResume && (
                              <button type="button" className="btn-resume primary" onClick={() => void runAction(() => invoke("resume_task", { taskId: task.task_id }))}>
                                {s.btnResume}
                              </button>
                            )}
                            {canCancel && (
                              <button type="button" className="btn-cancel danger" onClick={() => void runAction(() => invoke("cancel_task", { taskId: task.task_id }))}>
                                {s.btnCancel}
                              </button>
                            )}
                            {canRetry && (
                              <button type="button" className="btn-retry primary" onClick={() => void runAction(() => invoke("retry_task", { taskId: task.task_id }))}>
                                {s.btnRetry}
                              </button>
                            )}
                            <button type="button" onClick={() => void runAction(() => invoke("move_task", { taskId: task.task_id, delta: -1 }))}>
                              {s.btnMoveUp}
                            </button>
                            <button type="button" onClick={() => void runAction(() => invoke("move_task", { taskId: task.task_id, delta: 1 }))}>
                              {s.btnMoveDown}
                            </button>
                            {canRemove && (
                              <button type="button" onClick={() => void runAction(() => invoke("remove_task", { taskId: task.task_id }))}>
                                {s.btnRemove}
                              </button>
                            )}
                          </div>
                        )}
                      </article>
                    );
                  })}
                </div>
                {queueTotalPages > 1 && (
                  <div className="pager">
                    <button type="button" disabled={safeQueuePage === 0} onClick={() => setQueuePage(safeQueuePage - 1)}>
                      {s.pagePrev}
                    </button>
                    <span>
                      {s.pageLabel} {safeQueuePage + 1} / {queueTotalPages}
                    </span>
                    <button type="button" disabled={safeQueuePage >= queueTotalPages - 1} onClick={() => setQueuePage(safeQueuePage + 1)}>
                      {s.pageNext}
                    </button>
                  </div>
                )}
              </>
            )}
          </section>
        </>
      )}

      {tab === "library" && (
        <section className="card">
          <div className="card-header">
            <h2 className="card-title">{s.sectionLibrary}</h2>
            <span className="mono">{libraryItems.length}</span>
          </div>
          <div className="row-inline" style={{ marginBlockEnd: 10 }}>
            <input
              id="library-search"
              type="text"
              value={libSearch}
              onChange={(e) => setLibSearch(e.target.value)}
              placeholder={s.librarySearchPlaceholder}
            />
            <div className="filter-pills">
              {(
                [
                  ["all", s.filterAll],
                  ["video", s.filterVideo],
                  ["audio", s.filterAudio],
                  ["missing", s.filterMissing],
                ] as [LibraryFilter, string][]
              ).map(([key, label]) => (
                <button
                  key={key}
                  type="button"
                  id={`filter-${key}`}
                  className={libFilter === key ? "active-pill" : ""}
                  onClick={() => setLibFilter(key)}
                >
                  {label}
                </button>
              ))}
            </div>
          </div>

          {libraryItems.length === 0 ? (
            <div className="empty-state">{s.libraryEmpty}</div>
          ) : (
            <>
              <div className="list">
                {visibleLib.map((item) => (
                  <article className="library-row" key={item.entry_id} data-entry-id={item.entry_id}>
                    <div className="task-top">
                      <div className="task-title">{renderFilename(item.title)}</div>
                      <span className={`badge ${item.file_exists ? "present" : "missing"}`}>
                        {item.file_exists ? s.badgePresent : s.badgeMissing}
                      </span>
                    </div>
                    <div className="meta-row">
                      <span className="mono">{item.format.toUpperCase()}</span>
                      <span className="mono">{formatBytes(item.file_size_bytes, s.unitUnknown)}</span>
                      <span className="mono">{item.completed_at}</span>
                    </div>
                    <div className="path-text mono">{item.filepath}</div>
                    <div className="actions-row">
                      <button
                        type="button"
                        className="btn-open-file"
                        onClick={() =>
                          void runAction(async () => {
                            await invoke("open_history_file", { entryId: item.entry_id });
                            setLocalMsg({ kind: "info", text: s.notifOpened });
                          })
                        }
                      >
                        {s.btnOpenFile}
                      </button>
                      <button
                        type="button"
                        className="btn-open-folder"
                        onClick={() =>
                          void runAction(async () => {
                            const r = await invoke<string>("open_history_folder", { entryId: item.entry_id });
                            setLocalMsg({
                              kind: r === "selected" ? "info" : "warning",
                              text: r === "selected" ? s.notifFolderSelected : s.notifFolderOnly,
                            });
                          })
                        }
                      >
                        {s.btnOpenFolder}
                      </button>
                      <button
                        type="button"
                        className="btn-redownload primary"
                        onClick={() =>
                          void runAction(async () => {
                            await invoke("redownload_history_entry", { entryId: item.entry_id });
                            setTab("queue");
                          })
                        }
                      >
                        {s.btnRedownload}
                      </button>
                      <button
                        type="button"
                        className="btn-remove-record"
                        onClick={() =>
                          void runAction(async () => {
                            await invoke("remove_history_entry", { entryId: item.entry_id });
                            await refreshLibrary(libSearch, libFilter);
                          })
                        }
                      >
                        {s.btnRemoveRecord}
                      </button>
                      {confirmDeleteId === item.entry_id ? (
                        <>
                          <button
                            type="button"
                            className="btn-confirm-delete danger-solid"
                            onClick={() =>
                              void runAction(async () => {
                                await invoke("delete_history_file_from_disk", {
                                  entryId: item.entry_id,
                                  removeRecord: true,
                                });
                                setConfirmDeleteId(null);
                                await refreshLibrary(libSearch, libFilter);
                              })
                            }
                          >
                            {s.btnConfirmDelete}
                          </button>
                          <button type="button" onClick={() => setConfirmDeleteId(null)}>
                            {s.btnKeepFile}
                          </button>
                        </>
                      ) : (
                        <button
                          type="button"
                          className="btn-delete-file danger"
                          onClick={() => setConfirmDeleteId(item.entry_id)}
                        >
                          {s.btnDeleteFile}
                        </button>
                      )}
                    </div>
                  </article>
                ))}
              </div>
              {libTotalPages > 1 && (
                <div className="pager">
                  <button type="button" disabled={safeLibPage === 0} onClick={() => setLibPage(safeLibPage - 1)}>
                    {s.pagePrev}
                  </button>
                  <span>
                    {s.pageLabel} {safeLibPage + 1} / {libTotalPages}
                  </span>
                  <button type="button" disabled={safeLibPage >= libTotalPages - 1} onClick={() => setLibPage(safeLibPage + 1)}>
                    {s.pageNext}
                  </button>
                </div>
              )}
            </>
          )}
        </section>
      )}

      {tab === "data" && (
        <div className="list">
          <section className="card">
            <div className="card-header">
              <h2 className="card-title">{s.sectionSettings}</h2>
            </div>
            <div className="form-grid">
              <div className="field">
                <label htmlFor="concurrent-input">{s.concurrentLabel}</label>
                <input
                  id="concurrent-input"
                  type="number"
                  min={1}
                  max={4}
                  value={concurrentDraft}
                  onChange={(e) => setConcurrentDraft(Number(e.target.value) || 1)}
                />
              </div>
              <div className="field">
                <label htmlFor="ratelimit-input">{s.rateLimitLabel}</label>
                <input
                  id="ratelimit-input"
                  type="number"
                  min={0}
                  value={rateLimitDraft}
                  onChange={(e) => setRateLimitDraft(Math.max(0, Number(e.target.value) || 0))}
                />
              </div>
              <div className="field">
                <label htmlFor="power-action-select">{s.postQueueActionLabel}</label>
                <select
                  id="power-action-select"
                  value={powerActionDraft}
                  onChange={(e) => setPowerActionDraft(e.target.value as PostQueueAction)}
                >
                  <option value="none">{s.powerNone}</option>
                  <option value="exit">{s.powerExit}</option>
                  <option value="sleep">{s.powerSleep}</option>
                  <option value="shutdown">{s.powerShutdown}</option>
                </select>
              </div>
              <div className="field">
                <label htmlFor="proxy-input">
                  {s.proxyLabel} ({settings?.proxy_configured ? s.proxyConfigured : s.proxyNotConfigured})
                </label>
                <input
                  id="proxy-input"
                  type="password"
                  className="mono"
                  value={proxyDraft}
                  onChange={(e) => setProxyDraft(e.target.value)}
                  placeholder={s.proxyPlaceholder}
                />
              </div>
            </div>
            {settings?.proxy_warning && <div className="error-text" style={{ marginBlockStart: 8 }}>{settings.proxy_warning}</div>}
            <label className="checkbox-row" style={{ marginBlock: 10 }}>
              <input
                id="allow-power-fail-chk"
                type="checkbox"
                checked={allowPowerFailDraft}
                onChange={(e) => setAllowPowerFailDraft(e.target.checked)}
              />
              <span>{s.allowPowerOnFailLabel}</span>
            </label>
            <div className="actions-row">
              <button type="button" id="btn-save-settings" className="primary" onClick={() => void handleSaveSettings()}>
                {s.btnSaveSettings}
              </button>
              {settings?.proxy_configured && (
                <button type="button" id="btn-clear-proxy" onClick={() => void handleClearProxy()}>
                  {s.btnClearProxy}
                </button>
              )}
            </div>
          </section>

          <section className="card">
            <div className="card-header">
              <h2 className="card-title">{s.sectionBackup}</h2>
            </div>
            <div className="field">
              <label htmlFor="backup-path-input">{s.backupPathLabel}</label>
              <div className="row-inline">
                <input
                  id="backup-path-input"
                  type="text"
                  className="mono"
                  value={backupPath}
                  onChange={(e) => setBackupPath(e.target.value)}
                  placeholder="D:\\backup\\reelfinch_backup.zip"
                />
                <button type="button" id="btn-export-backup" className="primary" onClick={() => void handleExportBackup()}>
                  {s.btnExportBackup}
                </button>
                <button type="button" id="btn-import-backup" onClick={() => void handleImportBackup()}>
                  {s.btnImportBackup}
                </button>
              </div>
            </div>
          </section>

          <section className="card">
            <div className="card-header">
              <h2 className="card-title">
                {s.sectionArchive} ({s.archiveCountLabel}: <span className="mono">{archiveInfo.count}</span>)
              </h2>
              {archiveInfo.count > 0 && (
                <button
                  type="button"
                  id="btn-clear-archive"
                  className="danger"
                  onClick={() =>
                    void runAction(async () => {
                      await invoke("clear_archive");
                      await refreshDataPanel();
                    })
                  }
                >
                  {s.btnClearArchive}
                </button>
              )}
            </div>
            {archiveInfo.entries.length === 0 ? (
              <div className="empty-state">{s.archiveEmpty}</div>
            ) : (
              <div className="archive-list">
                {archiveInfo.entries.slice(0, 100).map((entry) => (
                  <div className="archive-item" key={entry}>
                    <span className="mono">{entry}</span>
                    <button
                      type="button"
                      onClick={() =>
                        void runAction(async () => {
                          await invoke("remove_archive_entry", { entry });
                          await refreshDataPanel();
                        })
                      }
                    >
                      {s.btnRemoveArchiveEntry}
                    </button>
                  </div>
                ))}
              </div>
            )}
          </section>

          <section className="card">
            <div className="card-header">
              <h2 className="card-title">{s.sectionMigration}</h2>
            </div>
            <div className="field">
              <label htmlFor="legacy-dir-input">{s.migrationSourceLabel}</label>
              <div className="row-inline">
                <input
                  id="legacy-dir-input"
                  type="text"
                  className="mono"
                  value={legacyDir}
                  onChange={(e) => setLegacyDir(e.target.value)}
                  placeholder={s.migrationSourcePlaceholder}
                />
                <button type="button" id="btn-detect-legacy" onClick={() => void handleDetectLegacy()}>
                  {s.btnDetectLegacy}
                </button>
                <button type="button" id="btn-preview-migration" onClick={() => void handlePreviewMigration()} disabled={!legacyDir.trim()}>
                  {s.btnPreviewMigration}
                </button>
                <button type="button" id="btn-run-migration" className="primary" onClick={() => void handleRunMigration()} disabled={!legacyDir.trim()}>
                  {s.btnRunMigration}
                </button>
                {rollbackAvailable && (
                  <button type="button" id="btn-rollback-migration" className="warning" onClick={() => void handleRollbackMigration()}>
                    {s.btnRollbackMigration}
                  </button>
                )}
              </div>
            </div>
            {legacyDetection && (
              <div className="meta-row" style={{ marginBlockStart: 8 }}>
                <span>settings: {String(legacyDetection.has_settings)}</span>
                <span>queue: {legacyDetection.queue_count}</span>
                <span>history: {legacyDetection.history_count}</span>
                <span>archive: {legacyDetection.archive_count}</span>
              </div>
            )}
            {legacyPreview && (
              <div className="meta-row" style={{ marginBlockStart: 6 }}>
                <span>dpapi_proxy: {String(legacyPreview.dpapi_proxy_present)}/{String(legacyPreview.dpapi_proxy_decryptable)}</span>
                <span>paused_norm: {legacyPreview.queue_active_to_paused}</span>
                <span>orphans_cleared: {legacyPreview.queue_orphaned_parents_cleared}</span>
                <span>history: {legacyPreview.history_count}</span>
                <span>archive: {legacyPreview.archive_count}</span>
              </div>
            )}
          </section>

          <section className="card">
            <div className="card-header">
              <h2 className="card-title">{s.sectionErrorLog}</h2>
              <button
                type="button"
                id="btn-refresh-log"
                onClick={() => void refreshDataPanel()}
              >
                {s.btnRefreshLog}
              </button>
            </div>
            {errorLogTail.trim().length === 0 ? (
              <div className="empty-state">{s.logEmpty}</div>
            ) : (
              <pre className="log-box">{errorLogTail}</pre>
            )}
          </section>

          {engine && (
            <section className="card">
              <div className="card-header">
                <h2 className="card-title">{s.sectionEngine}</h2>
              </div>
              <div className="engine-grid">
                <div className="engine-item">
                  <span className="engine-label">{s.dataDirLabel}</span>
                  <span className="mono">{engine.data_dir}</span>
                </div>
                <div className="engine-item">
                  <span className="engine-label">{s.webview2Label}</span>
                  <span className={`mono ${engine.webview2_version ? "ok-text" : "bad-text"}`}>
                    {engine.webview2_version ?? s.toolMissing}
                  </span>
                </div>
                <div className="engine-item">
                  <span className="engine-label">yt-dlp</span>
                  <span className={`mono ${engine.yt_dlp.present ? "ok-text" : "bad-text"}`}>
                    {engine.yt_dlp.present ? engine.yt_dlp.version ?? s.toolAvailable : s.toolMissing}
                  </span>
                </div>
                <div className="engine-item">
                  <span className="engine-label">ffmpeg / ffprobe</span>
                  <span className={`mono ${engine.ffmpeg.present && engine.ffprobe.present ? "ok-text" : "bad-text"}`}>
                    {engine.ffmpeg.present && engine.ffprobe.present ? s.toolAvailable : s.toolMissing}
                  </span>
                </div>
                <div className="engine-item">
                  <span className="engine-label">{s.quickjsCheckLabel}</span>
                  <span className={`mono ${engine.quickjs_recognized ? "ok-text" : "bad-text"}`}>
                    {engine.quickjs_recognized ? s.quickjsOk : s.quickjsFail}
                  </span>
                </div>
              </div>
            </section>
          )}
        </div>
      )}
    </main>
  );
}
