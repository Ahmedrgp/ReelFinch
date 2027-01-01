import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  FinchMark,
  IconAlert,
  IconArchive,
  IconArrowDown,
  IconArrowUp,
  IconAudio,
  IconAutomation,
  IconBackup,
  IconChapters,
  IconCheck,
  IconChevron,
  IconClock,
  IconClose,
  IconDownload,
  IconExternal,
  IconFileImport,
  IconFolder,
  IconGlobe,
  IconInfo,
  IconLibrary,
  IconMonitor,
  IconMoon,
  IconPaste,
  IconPause,
  IconPin,
  IconPlay,
  IconPlug,
  IconPower,
  IconQueue,
  IconRefresh,
  IconRemoveList,
  IconSearch,
  IconSend,
  IconSettings,
  IconShield,
  IconSliders,
  IconSubtitles,
  IconStar,
  IconStop,
  IconSun,
  IconTrash,
  IconVideo,
} from "./components/Icons";
import { AutomationView, type AutomationTab } from "./components/AutomationView";
import { AudioLangSelect, SubtitleLangChips } from "./components/LanguagePickers";
import { MediaTools, parseHms, type MediaToolTab } from "./components/MediaTools";
import { PlaylistPickerModal } from "./components/PlaylistPickerModal";
import { PowerCountdownModal } from "./components/PowerCountdownModal";
import { UpdateDialog, type UpdateDialogViewMode } from "./components/UpdateDialog";
import { WhatsNewDialog } from "./components/WhatsNewDialog";
import { ExtensionGuide } from "./components/ExtensionGuide";
import { SearchView } from "./components/SearchView";
import { OptionRow, Segmented, SettingsTabs, type SettingsTab } from "./components/SettingsControls";
import {
  FinchError,
  FinchLibraryEmpty,
  FinchPreview,
  FinchQueueEmpty,
  FinchSaved,
  FinchSaving,
} from "./components/Illustrations";
import { LOCALES, formatSummaryInline, isRtl, statusLabel } from "./i18n";
import type {
  AboutInfo,
  AppErrorPayload,
  AppSettings,
  AppUpdateStatus,
  ArchiveInfo,
  BackupExportResult,
  BackupImportResult,
  BridgeStatus,
  ChannelSubscription,
  ChapterInfo,
  ConflictPolicy,
  DownloadFormat,
  DownloadOptions,
  EngineStatus,
  EngineUpdateState,
  ExtensionConnectionStatus,
  HotkeyStatus,
  InboundHandoffEvent,
  IntakeReceipt,
  Language,
  LibraryItem,
  MediaPreview,
  MissedScheduleItem,
  NativeHostStatus,
  NotificationBanner,
  PlaylistInfo,
  PostQueueAction,
  PowerCountdownState,
  QueueSnapshot,
  RuntimeModeInfo,
  ScheduledDownload,
  WhatsNewPayload,
  SponsorBlockMode,
  SubsMode,
  TaskRecord,
  ThemeMode,
  ThemeState,
  WindowsIntegrationStatus,
} from "./types";

type ActiveView = "download" | "search" | "automation" | "queue" | "library" | "settings";
type LibraryFilter = "all" | "video" | "audio" | "missing";

interface ToastItem {
  id: number;
  kind: "ok" | "warn" | "err" | "info";
  text: string;
}

const VIEW_ORDER: ActiveView[] = ["download", "search", "automation", "queue", "library", "settings"];
const PAGE_SIZE = 50;

function formatBytes(bytes: number | null, fallback: string): string {
  if (bytes === null || !Number.isFinite(bytes) || bytes <= 0) return fallback;
  if (bytes >= 1024 ** 3) return `${(bytes / 1024 ** 3).toFixed(2)} GB`;
  if (bytes >= 1024 ** 2) return `${(bytes / 1024 ** 2).toFixed(2)} MB`;
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${Math.round(bytes)} B`;
}

function formatCompactBytes(bytes: number | null): string | null {
  if (bytes === null || !Number.isFinite(bytes) || bytes <= 0) return null;
  if (bytes >= 1024 ** 3) return `${(bytes / 1024 ** 3).toFixed(2)} GB`;
  if (bytes >= 1024 ** 2) return `${(bytes / 1024 ** 2).toFixed(1)} MB`;
  if (bytes >= 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${Math.round(bytes)} B`;
}

function formatDuration(secs: number | null, fallback: string): string {
  if (secs === null || !Number.isFinite(secs) || secs <= 0) return fallback;
  const total = Math.round(secs);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  if (h > 0) return `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

function isValidSingleHttpUrl(raw: string): boolean {
  const trimmed = raw.trim();
  if (!trimmed || /\s/.test(trimmed)) return false;
  if (!/^https?:\/\//i.test(trimmed)) return false;
  try {
    const u = new URL(trimmed);
    if (u.protocol !== "http:" && u.protocol !== "https:") return false;
    const host = u.hostname;
    if (!host) return false;
    if (host !== "localhost" && !host.includes(".")) return false;
    if (host.endsWith(".")) return false;
    const lastLabel = host.split(".").pop() ?? "";
    if (host !== "localhost" && lastLabel.length < 2) return false;
    return true;
  } catch {
    return false;
  }
}

const POPULAR_HEIGHTS = new Set([1080, 720, 480]);

function isPopularQuality(q: MediaPreview["available_qualities"][number]): boolean {
  return q.is_audio_only || (q.height !== null && POPULAR_HEIGHTS.has(q.height));
}

function normalizePreviewUrl(raw: string): string {
  const trimmed = raw.trim();
  if (!trimmed) return "";
  try {
    const parsed = new URL(trimmed);
    parsed.hash = "";
    parsed.protocol = parsed.protocol.toLowerCase();
    parsed.hostname = parsed.hostname.toLowerCase();
    if (parsed.pathname === "/" && !parsed.search) {
      return `${parsed.protocol}//${parsed.host}/`;
    }
    return parsed.toString();
  } catch {
    return trimmed;
  }
}

function folderBaseName(p: string): string {
  const clean = p.replace(/[\\/]+$/, "");
  const idx = Math.max(clean.lastIndexOf("\\"), clean.lastIndexOf("/"));
  return idx >= 0 ? clean.slice(idx + 1) || clean : clean;
}

function extractError(err: unknown): string {
  if (typeof err === "string") return err;
  if (err && typeof err === "object" && "message" in err) {
    return String((err as AppErrorPayload).message);
  }
  return String(err);
}

function renderFilename(name: string) {
  const dot = name.lastIndexOf(".");
  if (dot <= 0 || dot === name.length - 1 || name.length - dot > 8) {
    return <bdi dir="auto">{name}</bdi>;
  }
  return (
    <span className="bidi-filename" dir="ltr">
      <bdi dir="auto">{name.slice(0, dot)}</bdi>
      <span className="file-ext" dir="ltr">{name.slice(dot)}</span>
    </span>
  );
}

/** Highest listed quality at or below the wanted one. If every listed quality is above it, the lowest. */
function pickQuality(preview: MediaPreview, wanted: string): string {
  const heights = preview.available_qualities.filter((q) => !q.is_audio_only && q.height !== null);
  if (heights.length === 0 || heights.some((q) => q.id === wanted)) return wanted;
  heights.sort((a, b) => (b.height ?? 0) - (a.height ?? 0));
  const limit = Number(wanted);
  if (!Number.isFinite(limit)) return heights[0].id;
  return (heights.find((q) => (q.height ?? 0) <= limit) ?? heights[heights.length - 1]).id;
}

/** Put version numbers into a translated sentence without breaking its text direction. */
function withVersions(template: string, versions: Record<string, string | null | undefined>, unknown: string) {
  return template.split(/(\{\w+\})/).map((part, i) =>
    /^\{\w+\}$/.test(part) ? (
      <bdi key={i} dir="ltr" className="num">{versions[part.slice(1, -1)] || unknown}</bdi>
    ) : (
      part
    )
  );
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
  const [view, setView] = useState<ActiveView>("download");
  const [settingsTab, setSettingsTab] = useState<SettingsTab>("general");
  const [systemPrefersDark, setSystemPrefersDark] = useState(true);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  // Read from the saved settings, so changing one option can never undo another.
  const lang: Language = settings?.language ?? "ar";
  const themeMode: ThemeMode = settings?.theme_mode ?? "dark";
  const trueBlack = settings?.dark_true_black ?? false;
  const pureWhite = settings?.light_pure_white ?? false;
  const reducedMotion = settings?.reduced_motion ?? false;

  // Download view state
  const [urlInput, setUrlInput] = useState("");
  const [destDir, setDestDir] = useState("");
  // What the user asked for. The format and quality that fit the current preview are worked out below.
  const [wantedFormat, setWantedFormat] = useState<DownloadFormat>("mp4");
  const [wantedQuality, setWantedQuality] = useState("1080");
  const [playlistScope, setPlaylistScope] = useState<"single" | "playlist">("single");
  const [preview, setPreview] = useState<MediaPreview | null>(null);
  const [previewBoundUrl, setPreviewBoundUrl] = useState("");
  const [probing, setProbing] = useState(false);
  const [probeElapsedSecs, setProbeElapsedSecs] = useState(0);
  const [probeError, setProbeError] = useState<string | null>(null);
  const probeGenRef = useRef(0);
  const probeBoundUrlRef = useRef("");
  const probeStartedAtRef = useRef<number | null>(null);
  const lastAutoProbedUrlRef = useRef("");
  const autoProbeTimerRef = useRef<number | null>(null);
  const handleInspectUrlRef = useRef<(explicitUrl?: string) => Promise<void>>(async () => {});
  const [showAllQualities, setShowAllQualities] = useState(false);
  const [toolTab, setToolTab] = useState<MediaToolTab>("none");
  const [conflictPolicy, setConflictPolicy] = useState<ConflictPolicy>("rename");
  const [useArchive, setUseArchive] = useState(false);
  const [filenameTemplate, setFilenameTemplate] = useState("{title}");
  const [postQueueAction, setPostQueueAction] = useState<PostQueueAction>("none");
  const [busyEnqueue, setBusyEnqueue] = useState(false);

  // RF04 Media Tool states (Trim, Chapters, Audio/Subs, SponsorBlock, Metadata, Duplicate Guard, Playlist Modal)
  const [trimStartText, setTrimStartText] = useState("");
  const [trimEndText, setTrimEndText] = useState("");
  const [selectedChapterIds, setSelectedChapterIds] = useState<number[]>([]);
  const [audioFormatId, setAudioFormatId] = useState("");
  const [subsMode, setSubsMode] = useState<SubsMode>("off");
  const [subsLangsText, setSubsLangsText] = useState("");
  const [subsAuto, setSubsAuto] = useState(false);
  const [sponsorMode, setSponsorMode] = useState<SponsorBlockMode>("off");
  const [sponsorCats, setSponsorCats] = useState<string[]>(["sponsor"]);
  const [embedMetadata, setEmbedMetadata] = useState(true);
  const [embedChapters, setEmbedChapters] = useState(true);
  const [embedThumbnail, setEmbedThumbnail] = useState(false);
  const [duplicatePrompt, setDuplicatePrompt] = useState<{ message: string; retryFn: () => Promise<void> } | null>(null);
  const [playlistModal, setPlaylistModal] = useState<PlaylistInfo | null>(null);
  const [loadingPlaylist, setLoadingPlaylist] = useState(false);

  // Settings form drafts, stored by their Save button
  const [defaultQualityDraft, setDefaultQualityDraft] = useState("1080");
  const [smartEnabledDraft, setSmartEnabledDraft] = useState(false);
  const [prefAudioLangDraft, setPrefAudioLangDraft] = useState("");
  const [prefSubLangsDraft, setPrefSubLangsDraft] = useState("");
  const [createSubfolderDraft, setCreateSubfolderDraft] = useState(true);
  const [numberFilesDraft, setNumberFilesDraft] = useState(true);

  // Queue state
  const [queue, setQueue] = useState<QueueSnapshot>({
    tasks: [],
    overall_percent: 0,
    summary: { total_leaf: 0, active: 0, queued: 0, paused: 0, succeeded: 0, skipped: 0, failed: 0, cancelled: 0 },
    active_count: 0,
    verified_finished_count: 0,
    error_count: 0,
    notification_banner: null,
    power_action_status: null,
    pending_conflicts: [],
  });
  const [queuePage, setQueuePage] = useState(0);
  const [expandedParents, setExpandedParents] = useState<Record<number, boolean>>({});
  const [applyConflictAll, setApplyConflictAll] = useState(false);

  // Library state
  const [libraryItems, setLibraryItems] = useState<LibraryItem[]>([]);
  const [libSearch, setLibSearch] = useState("");
  const [libFilter, setLibFilter] = useState<LibraryFilter>("all");
  const [libPage, setLibPage] = useState(0);
  const [deleteTarget, setDeleteTarget] = useState<LibraryItem | null>(null);

  // Settings / Data state
  const [concurrentDraft, setConcurrentDraft] = useState(1);
  const [rateLimitDraft, setRateLimitDraft] = useState(0);
  const [autoCleanDraft, setAutoCleanDraft] = useState(true);
  const [allowPowerFailDraft, setAllowPowerFailDraft] = useState(false);
  const [proxyDraft, setProxyDraft] = useState("");
  const [socketTimeoutDraft, setSocketTimeoutDraft] = useState(30);
  const [retriesDraft, setRetriesDraft] = useState(5);
  const [backupPath, setBackupPath] = useState("");
  const [archiveInfo, setArchiveInfo] = useState<ArchiveInfo>({ count: 0, entries: [] });
  const [errorLogTail, setErrorLogTail] = useState("");
  const [engine, setEngine] = useState<EngineStatus | null>(null);

  // RF05 Automation, Tray, Windows Integration, Bridge, Power Countdown & Engine Updater state
  const [autoTab, setAutoTab] = useState<AutomationTab>("channels");
  const [subscriptions, setSubscriptions] = useState<ChannelSubscription[]>([]);
  const [schedules, setSchedules] = useState<ScheduledDownload[]>([]);
  const [missedSchedules, setMissedSchedules] = useState<MissedScheduleItem[]>([]);
  const [winIntegration, setWinIntegration] = useState<WindowsIntegrationStatus | null>(null);
  const [bridgeStatus, setBridgeStatus] = useState<BridgeStatus | null>(null);
  const [extStatus, setExtStatus] = useState<ExtensionConnectionStatus | null>(null);
  const [engineUpdate, setEngineUpdate] = useState<EngineUpdateState | null>(null);
  const [engineUpdateBusy, setEngineUpdateBusy] = useState(false);
  const [powerCountdown, setPowerCountdown] = useState<PowerCountdownState | null>(null);
  const [runtimeMode, setRuntimeMode] = useState<RuntimeModeInfo | null>(null);
  const [appUpdate, setAppUpdate] = useState<AppUpdateStatus | null>(null);
  const [appUpdateBusy, setAppUpdateBusy] = useState(false);
  const appUpdateBusyRef = useRef(false);
  const appUpdateStatusRef = useRef<string | null>(null);
  appUpdateBusyRef.current = appUpdateBusy;
  appUpdateStatusRef.current = appUpdate?.status ?? null;
  const [updateDialogOpen, setUpdateDialogOpen] = useState(false);
  const [updateDialogMode, setUpdateDialogMode] = useState<UpdateDialogViewMode>("available");
  const [whatsNewPayload, setWhatsNewPayload] = useState<WhatsNewPayload | null>(null);
  const [whatsNewOpen, setWhatsNewOpen] = useState(false);
  const dismissedWhatsNewVerRef = useRef<string | null>(null);
  const autoPromptedUpdateVerRef = useRef<string | null>(null);
  const [queueSaveError, setQueueSaveError] = useState<string | null>(null);
  const [retryingQueueSave, setRetryingQueueSave] = useState(false);

  // RF09 Clipboard, Hotkey, Taskbar, Privacy, Jump List & Drag-Drop state
  const [hotkeyStatus, setHotkeyStatus] = useState<HotkeyStatus>({
    enabled: false,
    registered: false,
    chord: "Ctrl+Shift+Y",
    conflict_error: null,
  });
  const [hotkeyChordDraft, setHotkeyChordDraft] = useState("Ctrl+Shift+Y");
  const [hotkeyError, setHotkeyError] = useState<string | null>(null);
  const [hotkeyErrorCode, setHotkeyErrorCode] = useState<string | null>(null);
  const [dismissedBannerKey, setDismissedBannerKey] = useState<string>("");
  const [aboutInfo, setAboutInfo] = useState<AboutInfo | null>(null);
  const [isDragOver, setIsDragOver] = useState(false);

  const refreshExtensionStatus = useCallback(async () => {
    try {
      const es = await invoke<ExtensionConnectionStatus>("get_extension_connection_status");
      setExtStatus(es);
    } catch {
      // ignore if backend not ready
    }
  }, []);

  // Toasts (pause on hover/focus)
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const [toastPaused, setToastPaused] = useState(false);
  const toastSeq = useRef(1);
  const urlInputRef = useRef<HTMLTextAreaElement | null>(null);
  const lastFocusedRef = useRef<HTMLElement | null>(null);
  const modalRef = useRef<HTMLDivElement | null>(null);
  const libSearchRef = useRef(libSearch);
  const libFilterRef = useRef<LibraryFilter>(libFilter);
  const settingsRef = useRef<AppSettings | null>(null);
  libSearchRef.current = libSearch;
  libFilterRef.current = libFilter;
  const libraryFiltered = libFilter !== "all" || libSearch.trim() !== "";
  settingsRef.current = settings;

  const s = LOCALES[lang];
  const resolvedDark = themeMode === "dark" || (themeMode === "system" && systemPrefersDark);
  const resolvedThemeAttr = resolvedDark ? "dark" : "light";
  const resolvedVariantAttr = (resolvedDark && trueBlack) || (!resolvedDark && pureWhite) ? "pure" : "glass";

  const pushToast = useCallback((kind: ToastItem["kind"], text: string) => {
    const id = toastSeq.current++;
    setToasts((prev) => [...prev.slice(-2), { id, kind, text }]);
  }, []);

  useEffect(() => {
    if (toasts.length === 0 || toastPaused) return;
    const timer = window.setTimeout(() => {
      setToasts((prev) => prev.slice(1));
    }, 4200);
    return () => window.clearTimeout(timer);
  }, [toasts, toastPaused]);

  useEffect(() => {
    document.documentElement.lang = lang;
    document.documentElement.dir = isRtl(lang) ? "rtl" : "ltr";
  }, [lang]);

  useEffect(() => {
    document.documentElement.dataset.theme = resolvedThemeAttr;
    document.documentElement.dataset.variant = resolvedVariantAttr;
    document.documentElement.dataset.reducedMotion = reducedMotion ? "true" : "false";
    document.documentElement.style.removeProperty("background-color");
    document.documentElement.style.removeProperty("color-scheme");
    document.getElementById("rf-boot-bg")?.remove();
    void invoke("sync_window_theme", { dark: resolvedDark, variant: resolvedVariantAttr }).catch(() => {});
  }, [resolvedThemeAttr, resolvedVariantAttr, reducedMotion, resolvedDark]);

  const applyDefaultQuality = useCallback((saved: string) => {
    if (saved === "mp3") {
      setWantedFormat("mp3");
    } else {
      setWantedQuality(saved || "1080");
    }
  }, []);

  /** Start the next download from the saved defaults. */
  const applyDownloadDefaults = useCallback((st: AppSettings) => {
    applyDefaultQuality(st.default_quality);
    setConflictPolicy(st.conflict_policy);
    setUseArchive(st.use_download_archive);
    setSubsMode(st.preferred_subs_mode);
    setSubsLangsText(st.preferred_sub_langs);
    setSubsAuto(st.preferred_subs_auto);
    setSponsorMode(st.sponsorblock_mode);
    setSponsorCats(st.sponsorblock_categories);
    setEmbedMetadata(st.embed_metadata);
    setEmbedChapters(st.embed_chapters);
    setEmbedThumbnail(st.embed_thumbnail);
  }, [applyDefaultQuality]);

  /** Fill every form from the saved settings. Only for startup: it replaces unsaved drafts. */
  const applySettings = useCallback((st: AppSettings) => {
    setSettings(st);
    applyDownloadDefaults(st);
    setDestDir((prev) => prev || st.default_dir);
    setDefaultQualityDraft(st.default_quality || "1080");
    setFilenameTemplate(st.filename_template || "{title}");
    setPostQueueAction(st.post_queue_action);
    setConcurrentDraft(st.concurrent_downloads);
    setRateLimitDraft(st.rate_limit_kbps);
    setAutoCleanDraft(st.auto_clean_temp);
    setAllowPowerFailDraft(st.allow_power_action_on_failure);
    setSocketTimeoutDraft(st.socket_timeout);
    setRetriesDraft(st.retries_count);
    setSmartEnabledDraft(st.smart_download_enabled);
    setPrefAudioLangDraft(st.preferred_audio_lang);
    setPrefSubLangsDraft(st.preferred_sub_langs);
    setCreateSubfolderDraft(st.create_playlist_subfolder);
    setNumberFilesDraft(st.number_playlist_files);
  }, [applyDownloadDefaults]);

  const refreshAutomation = useCallback(async () => {
    try {
      const [subs, schs, missed] = await Promise.all([
        invoke<ChannelSubscription[]>("list_subscriptions"),
        invoke<ScheduledDownload[]>("list_schedules"),
        invoke<MissedScheduleItem[]>("list_missed_schedules"),
      ]);
      setSubscriptions(subs);
      setSchedules(schs);
      setMissedSchedules(missed);
    } catch (err) {
      pushToast("err", extractError(err));
    }
  }, [pushToast]);

  const refreshLibrary = useCallback(async (search: string, filter: LibraryFilter) => {
    try {
      const items = await invoke<LibraryItem[]>("query_library", { search, filter });
      setLibraryItems(items);
      setLibPage(0);
    } catch (err) {
      pushToast("err", extractError(err));
    }
  }, [pushToast]);

  const refreshDataPanel = useCallback(async () => {
    try {
      const [arc, logTxt, winInt, brStat, rtMode, appUpd] = await Promise.all([
        invoke<ArchiveInfo>("get_archive_info"),
        invoke<string>("get_error_log_tail", { maxLines: 120 }),
        invoke<WindowsIntegrationStatus>("get_windows_integration_status"),
        invoke<BridgeStatus>("get_bridge_status"),
        invoke<RuntimeModeInfo>("get_runtime_mode"),
        invoke<AppUpdateStatus>("get_app_update_status"),
      ]);
      setArchiveInfo(arc);
      setErrorLogTail(logTxt);
      setWinIntegration(winInt);
      setBridgeStatus(brStat);
      setRuntimeMode(rtMode);
      setAppUpdate(appUpd);
      void invoke<EngineUpdateState>("get_engine_update_state")
        .then((engUpd) => setEngineUpdate(engUpd))
        .catch(() => {});
      void refreshExtensionStatus();
    } catch (err) {
      pushToast("err", extractError(err));
    }
  }, [pushToast, refreshExtensionStatus]);

  useEffect(() => {
    let mounted = true;
    void (async () => {
      try {
        const [st, ts, qSnap, arc, subs, schs, missed, winInt, brStat, pwrCd, handoffs, rtMode, appUpd, qSaveErr, about] = await Promise.all([
          invoke<AppSettings>("get_settings"),
          invoke<ThemeState>("get_theme_state"),
          invoke<QueueSnapshot>("get_queue_snapshot"),
          invoke<ArchiveInfo>("get_archive_info"),
          invoke<ChannelSubscription[]>("list_subscriptions"),
          invoke<ScheduledDownload[]>("list_schedules"),
          invoke<MissedScheduleItem[]>("list_missed_schedules"),
          invoke<WindowsIntegrationStatus>("get_windows_integration_status"),
          invoke<BridgeStatus>("get_bridge_status"),
          invoke<PowerCountdownState | null>("get_power_countdown"),
          invoke<InboundHandoffEvent[]>("take_pending_handoffs"),
          invoke<RuntimeModeInfo>("get_runtime_mode"),
          invoke<AppUpdateStatus>("get_app_update_status"),
          invoke<string | null>("get_queue_save_error").catch(() => null),
          invoke<AboutInfo>("get_about_info").catch(() => null),
        ]);
        if (!mounted) return;
        applySettings(st);
        setSystemPrefersDark(ts.system_prefers_dark);
        setQueue(qSnap);
        setArchiveInfo(arc);
        setSubscriptions(subs);
        setSchedules(schs);
        setMissedSchedules(missed);
        setWinIntegration(winInt);
        setBridgeStatus(brStat);
        setRuntimeMode(rtMode);
        setAppUpdate(
          appUpd.whats_new_version && appUpd.whats_new_version === dismissedWhatsNewVerRef.current
            ? { ...appUpd, whats_new_version: null, whats_new_deferred: false }
            : appUpd
        );
        setQueueSaveError(qSaveErr);
        if (about) setAboutInfo(about);
        if (pwrCd && pwrCd.active) setPowerCountdown(pwrCd);
        // Reveal the hidden native window right after the themed frame paints (zero white flash).
        window.requestAnimationFrame(() => {
          window.requestAnimationFrame(() => {
            void invoke("reveal_main_window").catch(() => {});
          });
        });
        void invoke<string | null>("take_pending_main_action")
          .then((pendingAct) => {
            if (mounted && pendingAct) {
              dispatchMainActionRef.current(pendingAct);
            }
          })
          .catch(() => {});
        if (handoffs.length > 0) {
          const last = handoffs[handoffs.length - 1];
          if (last.kind === "batch_file" && last.urls.length > 0) {
            setUrlInput(last.urls.join("\n"));
            setView("download");
          } else if (last.url) {
            setUrlInput(last.url);
            if (last.mode === "audio" || last.mode === "mp3") setWantedFormat("mp3");
            if (last.quality) setWantedQuality(last.quality);
            setView("download");
            if (isValidSingleHttpUrl(last.url)) {
              lastAutoProbedUrlRef.current = normalizePreviewUrl(last.url);
              void handleInspectUrlRef.current(last.url);
            }
          }
        }
        await refreshLibrary("", "all");
      } catch (err) {
        if (mounted) pushToast("err", extractError(err));
        void invoke("reveal_main_window").catch(() => {});
      }
      try {
        const [eng, engUpd] = await Promise.all([
          invoke<EngineStatus>("get_engine_status"),
          invoke<EngineUpdateState>("get_engine_update_state"),
        ]);
        if (mounted) {
          setEngine(eng);
          setEngineUpdate(engUpd);
        }
      } catch (err) {
        if (mounted) pushToast("err", extractError(err));
        void invoke("reveal_main_window").catch(() => {});
      }
    })();

    const unsubs: (() => void)[] = [];
    void listen<QueueSnapshot>("rf-queue-updated", (ev) => setQueue(ev.payload)).then((fn) => unsubs.push(fn));
    void listen("rf-history-updated", () => {
      void refreshLibrary(libSearchRef.current, libFilterRef.current);
    }).then((fn) => unsubs.push(fn));
    void listen<ChannelSubscription[]>("rf-subscriptions-updated", (ev) => setSubscriptions(ev.payload)).then((fn) => unsubs.push(fn));
    void listen<ScheduledDownload[]>("rf-schedules-updated", (ev) => setSchedules(ev.payload)).then((fn) => unsubs.push(fn));
    void listen<MissedScheduleItem[]>("rf-missed-schedules-updated", (ev) => setMissedSchedules(ev.payload)).then((fn) => unsubs.push(fn));
    void listen<PowerCountdownState>("rf-power-countdown", (ev) => {
      setPowerCountdown(ev.payload.active ? ev.payload : null);
    }).then((fn) => unsubs.push(fn));
    void listen<EngineUpdateState>("rf-engine-update-changed", (ev) => {
      setEngineUpdate(ev.payload);
    }).then((fn) => unsubs.push(fn));
    void listen<AppUpdateStatus>("rf-app-update-changed", (ev) => {
      const next = ev.payload;
      if (next.whats_new_version && next.whats_new_version === dismissedWhatsNewVerRef.current) {
        setAppUpdate({ ...next, whats_new_version: null, whats_new_deferred: false });
      } else {
        setAppUpdate(next);
      }
    }).then((fn) => unsubs.push(fn));
    void listen<{ ok: boolean; detail: string | null }>("rf-queue-save-error", (ev) => {
      setQueueSaveError(ev.payload.ok ? null : (ev.payload.detail ?? "Queue save failed"));
    }).then((fn) => unsubs.push(fn));
    void listen<AboutInfo>("rf-about-updated", (ev) => {
      setAboutInfo(ev.payload);
    }).then((fn) => unsubs.push(fn));
    void listen("rf-extension-connected", () => {
      void refreshExtensionStatus();
    }).then((fn) => unsubs.push(fn));
    void listen("rf-legacy-extension-detected", () => {
      void refreshExtensionStatus();
    }).then((fn) => unsubs.push(fn));
    void listen<string>("rf-navigate-view", (ev) => {
      const target = ev.payload as ActiveView;
      if (VIEW_ORDER.includes(target)) setView(target);
    }).then((fn) => unsubs.push(fn));
    void listen<string>("rf://navigate-tab", (ev) => {
      const target = ev.payload;
      if (target === "queue" || target === "download") setView(target);
    }).then((fn) => unsubs.push(fn));
    void listen<string>("rf-main-action", (ev) => {
      if (ev.payload) {
        void invoke<string | null>("take_pending_main_action").catch(() => null);
        dispatchMainActionRef.current(ev.payload);
      }
    }).then((fn) => unsubs.push(fn));
    void listen<{ kind?: string; body?: string }>("rf-notification", (ev) => {
      const body = ev.payload?.body?.trim();
      if (body && ev.payload?.kind === "error") {
        pushToast("err", body);
      }
    }).then((fn) => unsubs.push(fn));
    void invoke<HotkeyStatus>("get_global_hotkey_status")
      .then((hs) => {
        setHotkeyStatus(hs);
        if (hs.chord) setHotkeyChordDraft(hs.chord);
      })
      .catch(() => {});
    void refreshExtensionStatus();
    void listen<InboundHandoffEvent>("rf-inbound-handoff", (ev) => {
      const p = ev.payload;
      if (autoProbeTimerRef.current !== null) {
        window.clearTimeout(autoProbeTimerRef.current);
        autoProbeTimerRef.current = null;
      }
      if (p.kind === "batch_file" && p.urls.length > 0) {
        probeGenRef.current += 1;
        probeBoundUrlRef.current = "";
        lastAutoProbedUrlRef.current = "";
        void invoke("cancel_media_probe").catch(() => {});
        setPreview(null);
        setPreviewBoundUrl("");
        setProbeError(null);
        setProbing(false);
        setShowAllQualities(false);
        setSelectedChapterIds([]);
        setTrimStartText("");
        setTrimEndText("");
        setAudioFormatId("");
        setPlaylistScope("single");
        setUrlInput(p.urls.join("\n"));
        setView("download");
      } else if (p.url) {
        const norm = normalizePreviewUrl(p.url);
        probeGenRef.current += 1;
        probeBoundUrlRef.current = norm;
        void invoke("cancel_media_probe").catch(() => {});
        setPreview(null);
        setPreviewBoundUrl("");
        setProbeError(null);
        setProbing(false);
        setShowAllQualities(false);
        setSelectedChapterIds([]);
        setTrimStartText("");
        setTrimEndText("");
        setAudioFormatId("");
        setPlaylistScope("single");
        setUrlInput(p.url);
        if (p.mode === "audio" || p.mode === "mp3") setWantedFormat("mp3");
        if (p.quality) setWantedQuality(p.quality);
        setView("download");
        if (isValidSingleHttpUrl(p.url)) {
          lastAutoProbedUrlRef.current = norm;
          void handleInspectUrlRef.current(p.url);
        }
      }
      pushToast("info", LOCALES[document.documentElement.lang === "en" ? "en" : "ar"].handoffReceivedToast);
    }).then((fn) => unsubs.push(fn));

    return () => {
      mounted = false;
      for (const u of unsubs) u();
    };
  }, [applySettings, pushToast, refreshLibrary, refreshExtensionStatus]);

  useEffect(() => {
    const applyDroppedUrls = (urls: string[]) => {
      if (urls.length === 0) return;
      if (autoProbeTimerRef.current !== null) {
        window.clearTimeout(autoProbeTimerRef.current);
        autoProbeTimerRef.current = null;
      }
      const singleUrl = urls.length === 1 ? urls[0].trim() : "";
      const norm = singleUrl ? normalizePreviewUrl(singleUrl) : "";
      probeGenRef.current += 1;
      probeBoundUrlRef.current = norm;
      void invoke("cancel_media_probe").catch(() => {});
      setPreview(null);
      setPreviewBoundUrl("");
      setProbeError(null);
      setProbing(false);
      setShowAllQualities(false);
      setSelectedChapterIds([]);
      setTrimStartText("");
      setTrimEndText("");
      setAudioFormatId("");
      setPlaylistScope("single");
      setUrlInput(urls.join("\n"));
      setView("download");
      if (singleUrl && isValidSingleHttpUrl(singleUrl)) {
        lastAutoProbedUrlRef.current = norm;
        void handleInspectUrlRef.current(singleUrl);
      } else {
        lastAutoProbedUrlRef.current = "";
      }
    };

    const isBatchFileName = (name: string) => /\.(txt|byload|ytdn)$/i.test(name.trim());

    const onDragOver = (e: DragEvent) => {
      e.preventDefault();
      setIsDragOver(true);
    };
    const onDragLeave = (e: DragEvent) => {
      if (e.relatedTarget === null) setIsDragOver(false);
    };
    const onDrop = (e: DragEvent) => {
      e.preventDefault();
      setIsDragOver(false);
      const dt = e.dataTransfer;
      if (!dt) return;
      if (dt.files && dt.files.length > 0) {
        const batchFile = Array.from(dt.files).find((f) => isBatchFileName(f.name));
        if (batchFile) {
          void batchFile
            .text()
            .then((txt) => {
              const urls = txt
                .split(/\r?\n/)
                .map((l) => l.trim())
                .filter((l) => l && !l.startsWith("#") && !l.startsWith(";") && !l.startsWith("//") && /^https?:\/\//i.test(l));
              if (urls.length > 0) {
                applyDroppedUrls(urls);
                pushToast("ok", `${LOCALES[document.documentElement.lang === "en" ? "en" : "ar"].batchImportedToast} (${urls.length})`);
              } else {
                pushToast("err", LOCALES[document.documentElement.lang === "en" ? "en" : "ar"].previewErrorTitle);
              }
            })
            .catch((err) => pushToast("err", extractError(err)));
          return;
        }
      }
      const uriText = dt.getData("text/uri-list") || dt.getData("text/plain") || "";
      const cleanUrl = uriText
        .split(/\r?\n/)
        .map((l) => l.trim())
        .find((l) => l.startsWith("http://") || l.startsWith("https://"));
      if (cleanUrl) {
        applyDroppedUrls([cleanUrl]);
        void invoke<IntakeReceipt>("submit_intake", {
          req: { url: cleanUrl, source: "drag_drop", open_preview_only: true },
        }).catch(() => {});
      }
    };
    window.addEventListener("dragover", onDragOver);
    window.addEventListener("dragleave", onDragLeave);
    window.addEventListener("drop", onDrop);

    let unlistenNativeDrop: (() => void) | null = null;
    try {
      void getCurrentWindow()
        .onDragDropEvent((ev) => {
          const payload = ev.payload;
          if (payload.type === "enter" || payload.type === "over") {
            setIsDragOver(true);
          } else if (payload.type === "leave") {
            setIsDragOver(false);
          } else if (payload.type === "drop") {
            setIsDragOver(false);
            const batchPath = payload.paths.find((p) => isBatchFileName(p));
            if (batchPath) {
              void invoke<string[]>("import_dropped_batch_file", { path: batchPath })
                .then((urls) => {
                  applyDroppedUrls(urls);
                  pushToast("ok", `${LOCALES[document.documentElement.lang === "en" ? "en" : "ar"].batchImportedToast} (${urls.length})`);
                })
                .catch((err) => pushToast("err", extractError(err)));
            }
          }
        })
        .then((fn) => {
          unlistenNativeDrop = fn;
        })
        .catch(() => {});
    } catch {
      // Non-Tauri browser preview ignores native drag-drop registration.
    }

    return () => {
      window.removeEventListener("dragover", onDragOver);
      window.removeEventListener("dragleave", onDragLeave);
      window.removeEventListener("drop", onDrop);
      if (unlistenNativeDrop) unlistenNativeDrop();
    };
  }, [pushToast]);

  useEffect(() => {
    if (view === "library") {
      void refreshLibrary(libSearch, libFilter);
    } else if (view === "settings") {
      void refreshDataPanel();
      void refreshExtensionStatus();
    } else if (view === "automation") {
      void refreshAutomation();
    }
  }, [libFilter, libSearch, refreshAutomation, refreshDataPanel, refreshLibrary, view]);

  // Modal focus trap & Escape close with focus return
  const otherModalOpen =
    queue.pending_conflicts.length > 0 ||
    deleteTarget !== null ||
    playlistModal !== null ||
    duplicatePrompt !== null ||
    Boolean(powerCountdown?.active);
  const hasModal = otherModalOpen || updateDialogOpen || whatsNewOpen;

  const handleSnoozeUpdate = useCallback(() => {
    setUpdateDialogOpen(false);
    void invoke<AppUpdateStatus>("defer_app_update")
      .then((res) => setAppUpdate(res))
      .catch((err) => pushToast("err", extractError(err)));
  }, [pushToast]);

  const handleCloseWhatsNew = useCallback(() => {
    const ver = whatsNewPayload?.version ?? appUpdate?.whats_new_version ?? "";
    if (ver) {
      dismissedWhatsNewVerRef.current = ver;
    }
    setWhatsNewOpen(false);
    setWhatsNewPayload(null);
    setAppUpdate((prev) =>
      prev ? { ...prev, whats_new_version: null, whats_new_deferred: false } : prev
    );
    if (ver) {
      void invoke("mark_whats_new_seen", { version: ver }).catch(() => {});
    }
  }, [appUpdate?.whats_new_version, whatsNewPayload?.version]);

  const handleStartUpdateDownload = useCallback(
    async (allowMetered: boolean) => {
      setAppUpdateBusy(true);
      setUpdateDialogMode("progress");
      setUpdateDialogOpen(true);
      try {
        const res = await invoke<AppUpdateStatus>("download_and_verify_app_update", {
          manifestUrl: null,
          pubkeyOverride: null,
          allowMetered,
        });
        setAppUpdate(res);
        if (res.active_work_deferred || queue.summary.active > 0) {
          setUpdateDialogMode("waiting_for_downloads");
          setUpdateDialogOpen(true);
          return;
        }
        // Single-click hand-over once downloaded & verified.
        const applied = await invoke<AppUpdateStatus>("apply_staged_app_update", {
          forceRestart: false,
        });
        setAppUpdate(applied);
        if (applied.active_work_deferred) {
          setUpdateDialogMode("waiting_for_downloads");
        }
      } catch (err) {
        const msg = extractError(err);
        if (msg.includes("metered_confirmation_required") || msg.toLowerCase().includes("metered")) {
          setUpdateDialogMode("metered_confirm");
          setUpdateDialogOpen(true);
        } else if (msg.toLowerCase().includes("cancel")) {
          setUpdateDialogOpen(false);
        } else {
          setUpdateDialogMode("error");
          setUpdateDialogOpen(true);
          pushToast("err", msg);
        }
      } finally {
        setAppUpdateBusy(false);
      }
    },
    [pushToast, queue.summary.active]
  );

  // Sync automatic dialogs (rollback notice, What's New, and respectful update prompt).
  useEffect(() => {
    if (!appUpdate) return;
    if (appUpdate.rollback_restored_version) {
      setUpdateDialogMode("rolled_back");
      setUpdateDialogOpen(true);
      return;
    }
    if (
      appUpdate.whats_new_version &&
      appUpdate.whats_new_version !== dismissedWhatsNewVerRef.current &&
      !appUpdate.whats_new_deferred &&
      !whatsNewOpen &&
      !otherModalOpen &&
      !updateDialogOpen
    ) {
      void invoke<WhatsNewPayload>("get_whats_new_notes")
        .then((payload) => {
          if (dismissedWhatsNewVerRef.current === payload.version) return;
          setWhatsNewPayload(payload);
          setWhatsNewOpen(true);
        })
        .catch(() => {});
      return;
    }
    if (
      appUpdate.should_auto_prompt &&
      appUpdate.update_available &&
      appUpdate.status === "available" &&
      !appUpdate.is_snoozed &&
      !appUpdateBusy &&
      !otherModalOpen &&
      !whatsNewOpen &&
      !updateDialogOpen
    ) {
      const targetVer = appUpdate.latest_version ?? "__unknown__";
      if (autoPromptedUpdateVerRef.current !== targetVer) {
        autoPromptedUpdateVerRef.current = targetVer;
        setUpdateDialogMode("available");
        setUpdateDialogOpen(true);
      }
    }
  }, [appUpdate, appUpdateBusy, otherModalOpen, updateDialogOpen, whatsNewOpen]);

  useEffect(() => {
    if (hasModal) {
      lastFocusedRef.current = document.activeElement as HTMLElement | null;
      window.setTimeout(() => {
        const autoEl = modalRef.current?.querySelector<HTMLElement>("[autofocus]");
        if (autoEl) {
          autoEl.focus();
        } else {
          modalRef.current?.focus();
        }
      }, 20);
      const onTrap = (e: KeyboardEvent) => {
        if (e.key === "Escape") {
          if (whatsNewOpen) {
            e.preventDefault();
            handleCloseWhatsNew();
            return;
          }
          if (updateDialogOpen) {
            e.preventDefault();
            if (updateDialogMode === "available" || updateDialogMode === "metered_confirm") {
              handleSnoozeUpdate();
            } else if (updateDialogMode === "rolled_back" || updateDialogMode === "error") {
              setUpdateDialogOpen(false);
              void invoke("dismiss_rollback_notice").catch(() => {});
            } else if (
              updateDialogMode === "waiting_for_downloads" ||
              (updateDialogMode === "progress" &&
                appUpdate?.update_stage !== "restarting" &&
                appUpdate?.status !== "applying")
            ) {
              setUpdateDialogOpen(false);
            }
            return;
          }
        }
        if (e.key !== "Tab" || !modalRef.current) return;
        const focusables = Array.from(
          modalRef.current.querySelectorAll<HTMLElement>(
            "button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), [tabindex='0']"
          )
        );
        if (focusables.length === 0) return;
        const first = focusables[0];
        const last = focusables[focusables.length - 1];
        if (e.shiftKey && document.activeElement === first) {
          e.preventDefault();
          last.focus();
        } else if (!e.shiftKey && document.activeElement === last) {
          e.preventDefault();
          first.focus();
        }
      };
      window.addEventListener("keydown", onTrap);
      return () => window.removeEventListener("keydown", onTrap);
    }
    if (lastFocusedRef.current) {
      lastFocusedRef.current.focus();
      lastFocusedRef.current = null;
    }
    return undefined;
  }, [handleCloseWhatsNew, handleSnoozeUpdate, hasModal, updateDialogMode, updateDialogOpen, whatsNewOpen]);

  const parsedUrls = useMemo(
    () =>
      urlInput
        .split(/\r?\n/)
        .map((l) => l.trim())
        .filter((l) => l.length > 0),
    [urlInput]
  );
  const isBatchInput = parsedUrls.length > 1;
  const normalizedActiveUrl = useMemo(
    () => (parsedUrls.length === 1 ? normalizePreviewUrl(parsedUrls[0]) : ""),
    [parsedUrls]
  );

  const clearAutoProbeTimer = useCallback(() => {
    if (autoProbeTimerRef.current !== null) {
      window.clearTimeout(autoProbeTimerRef.current);
      autoProbeTimerRef.current = null;
    }
  }, []);

  // Immediately invalidate and clear preview-bound media state whenever the normalized URL changes,
  // while preserving saved global preferences (destDir, conflictPolicy, theme, lang). When smart
  // defaults are enabled, reset per-video quality/subtitle overrides back to saved defaults.
  const resetPreviewBinding = useCallback((nextNormalizedUrl: string) => {
    probeGenRef.current += 1;
    probeBoundUrlRef.current = nextNormalizedUrl;
    probeStartedAtRef.current = null;
    void invoke("cancel_media_probe").catch(() => {});
    setPreview(null);
    setPreviewBoundUrl("");
    setProbeError(null);
    setProbing(false);
    setProbeElapsedSecs(0);
    setShowAllQualities(false);
    setSelectedChapterIds([]);
    setTrimStartText("");
    setTrimEndText("");
    setAudioFormatId("");
    setPlaylistScope("single");
    const saved = settingsRef.current;
    if (saved?.smart_download_enabled && nextNormalizedUrl) {
      applyDefaultQuality(saved.default_quality);
      setSubsMode(saved.preferred_subs_mode);
      setSubsLangsText(saved.preferred_sub_langs);
      setSubsAuto(saved.preferred_subs_auto);
    }
  }, [applyDefaultQuality]);

  const updateUrlInput = useCallback(
    (nextRaw: string) => {
      const lines = nextRaw
        .split(/\r?\n/)
        .map((l) => l.trim())
        .filter((l) => l.length > 0);
      const nextNorm = lines.length === 1 ? normalizePreviewUrl(lines[0]) : "";
      if (nextNorm !== probeBoundUrlRef.current) {
        resetPreviewBinding(nextNorm);
      }
      setUrlInput(nextRaw);
    },
    [resetPreviewBinding]
  );

  // Safety net: clear stale preview if urlInput changed from any indirect source.
  useEffect(() => {
    if (normalizedActiveUrl !== probeBoundUrlRef.current) {
      resetPreviewBinding(normalizedActiveUrl);
    }
  }, [normalizedActiveUrl, resetPreviewBinding]);

  // Live elapsed counter while probing
  useEffect(() => {
    if (!probing) return undefined;
    const t0 = probeStartedAtRef.current ?? Date.now();
    const timer = window.setInterval(() => {
      setProbeElapsedSecs(Math.max(0, (Date.now() - t0) / 1000));
    }, 250);
    return () => window.clearInterval(timer);
  }, [probing]);

  const handleCancelProbe = useCallback(() => {
    clearAutoProbeTimer();
    probeGenRef.current += 1;
    probeStartedAtRef.current = null;
    void invoke("cancel_media_probe").catch(() => {});
    setProbing(false);
    setProbeElapsedSecs(0);
  }, [clearAutoProbeTimer]);

  const handleInspectUrl = useCallback(
    async (explicitUrl?: string) => {
      const target = (explicitUrl ?? parsedUrls[0] ?? "").trim();
      if (!target || (!explicitUrl && isBatchInput)) return;
      clearAutoProbeTimer();
      const norm = normalizePreviewUrl(target);
      lastAutoProbedUrlRef.current = norm;
      resetPreviewBinding(norm);
      const myGen = probeGenRef.current;
      probeStartedAtRef.current = Date.now();
      setProbeElapsedSecs(0);
      setProbing(true);
      try {
        const saved = settingsRef.current;
        const prefQ = saved?.smart_download_enabled
          ? saved.default_quality || "1080"
          : wantedFormat === "mp3"
            ? "mp3"
            : wantedQuality;
        const prefSubs = saved?.smart_download_enabled
          ? saved.preferred_sub_langs
          : settings?.preferred_sub_langs ?? "";
        const res = await invoke<MediaPreview>("probe_media_url", {
          url: target,
          preferredQuality: prefQ,
          preferredAudioLang: settings?.preferred_audio_lang ?? "",
          preferredSubLangs: prefSubs,
        });
        // Discard stale/superseded responses unconditionally.
        if (myGen !== probeGenRef.current || norm !== probeBoundUrlRef.current) {
          return;
        }
        setPreview(res);
        setPreviewBoundUrl(norm);
        setSelectedChapterIds([]);
        setTrimStartText("");
        setTrimEndText("");
        setAudioFormatId("");
        setPlaylistScope(res.is_playlist ? "playlist" : "single");
        const wantAud = (settings?.preferred_audio_lang ?? "").trim().toLowerCase();
        if (wantAud) {
          const hit = res.audio_tracks.find((t) => {
            const tl = t.language.toLowerCase();
            return tl === wantAud || tl.startsWith(`${wantAud}-`);
          });
          if (hit) setAudioFormatId(hit.format_id);
        }
      } catch (err) {
        if (myGen !== probeGenRef.current || norm !== probeBoundUrlRef.current) {
          return;
        }
        const payload = err && typeof err === "object" ? (err as AppErrorPayload) : null;
        const msg = extractError(err);
        if (payload?.code === "probe_cancelled" || msg.toLowerCase().includes("superseded")) {
          return;
        }
        setProbeError(msg);
        setPreview(null);
        setPreviewBoundUrl("");
      } finally {
        if (myGen === probeGenRef.current) {
          probeStartedAtRef.current = null;
          setProbing(false);
        }
      }
    },
    [
      clearAutoProbeTimer,
      isBatchInput,
      parsedUrls,
      resetPreviewBinding,
      settings?.preferred_audio_lang,
      settings?.preferred_sub_langs,
      wantedFormat,
      wantedQuality,
    ]
  );

  handleInspectUrlRef.current = handleInspectUrl;

  // Debounced auto-preview (350ms) when typing or editing a single valid URL.
  // Instant 0ms probes (paste, button, drop, search, handoff) set lastAutoProbedUrlRef first so they never double-probe.
  useEffect(() => {
    clearAutoProbeTimer();
    if (isBatchInput || parsedUrls.length !== 1) {
      if (parsedUrls.length === 0) {
        lastAutoProbedUrlRef.current = "";
      }
      return;
    }
    const raw = parsedUrls[0];
    if (!isValidSingleHttpUrl(raw)) return;
    const norm = normalizePreviewUrl(raw);
    if (norm === lastAutoProbedUrlRef.current) return;
    autoProbeTimerRef.current = window.setTimeout(() => {
      autoProbeTimerRef.current = null;
      lastAutoProbedUrlRef.current = norm;
      void handleInspectUrl(raw);
    }, 350);
    return () => clearAutoProbeTimer();
  }, [clearAutoProbeTimer, handleInspectUrl, isBatchInput, parsedUrls]);

  const previewMatchesCurrent = Boolean(
    preview && normalizedActiveUrl && previewBoundUrl === normalizedActiveUrl
  );
  const activePreview = previewMatchesCurrent ? preview : null;
  const isIdleDownload = urlInput.trim() === "" && !probing && !activePreview && !probeError;
  const showDownloadControls = Boolean(activePreview || isBatchInput || probeError);
  const audioOnlyPreview = Boolean(activePreview?.is_audio_only);
  const format: DownloadFormat = audioOnlyPreview ? "mp3" : wantedFormat;
  const selectedQuality = activePreview ? pickQuality(activePreview, wantedQuality) : wantedQuality;

  const qualityDisplay = useMemo(() => {
    const all = activePreview?.available_qualities ?? [];
    if (all.length <= 4) {
      return { visible: all, hiddenCount: 0, needsExpander: false };
    }
    const popular = all.filter((q) => {
      const selected = (q.is_audio_only && format === "mp3") || (!q.is_audio_only && format === "mp4" && selectedQuality === q.id);
      return isPopularQuality(q) || selected;
    });
    const hiddenCount = all.length - popular.length;
    const needsExpander = hiddenCount > 0;
    return {
      visible: showAllQualities || !needsExpander ? all : popular,
      hiddenCount,
      needsExpander,
    };
  }, [activePreview?.available_qualities, format, selectedQuality, showAllQualities]);

  const handleCheckAppUpdate = useCallback(() => {
    const stNow = appUpdateStatusRef.current;
    if (appUpdateBusyRef.current || stNow === "downloading" || stNow === "applying") {
      return;
    }
    setAppUpdateBusy(true);
    void invoke<AppUpdateStatus>("check_app_update")
      .then((res) => {
        setAppUpdate(res);
        if (res.update_available) {
          setUpdateDialogMode("available");
          setUpdateDialogOpen(true);
        }
      })
      .catch((err) => {
        const msg = extractError(err);
        setAppUpdate((prev) => ({
          current_version: prev?.current_version ?? runtimeMode?.app_version ?? __APP_VERSION__,
          package_kind: prev?.package_kind ?? (runtimeMode?.is_portable ? "portable" : "installer"),
          status: "error",
          latest_version: prev?.latest_version ?? null,
          update_available: prev?.update_available ?? false,
          staged_path: prev?.staged_path ?? null,
          manifest_url: prev?.manifest_url ?? null,
          last_message: msg,
          error_code: "rejected",
        }));
      })
      .finally(() => setAppUpdateBusy(false));
  }, [runtimeMode?.app_version, runtimeMode?.is_portable]);

  const handlePasteUrlRef = useRef<() => Promise<void>>(async () => {});
  const handleCheckAppUpdateRef = useRef<() => void>(() => {});
  const dispatchMainActionRef = useRef<(action: string) => void>(() => {});

  const handlePasteUrl = useCallback(async () => {
    let text: string;
    try {
      text = (await navigator.clipboard.readText()).trim();
    } catch {
      pushToast("err", s.pasteFailed);
      return;
    }
    if (!text) {
      pushToast("warn", s.pasteEmpty);
      return;
    }
    clearAutoProbeTimer();
    updateUrlInput(text);
    if (!text.includes("\n") && isValidSingleHttpUrl(text)) {
      lastAutoProbedUrlRef.current = normalizePreviewUrl(text);
      void handleInspectUrl(text);
    } else {
      lastAutoProbedUrlRef.current = "";
    }
  }, [clearAutoProbeTimer, handleInspectUrl, pushToast, s.pasteEmpty, s.pasteFailed, updateUrlInput]);

  handlePasteUrlRef.current = handlePasteUrl;
  handleCheckAppUpdateRef.current = handleCheckAppUpdate;
  dispatchMainActionRef.current = (action: string) => {
    if (action === "paste_and_preview") {
      setView("download");
      const runPaste = () => {
        window.focus();
        if (document.hasFocus()) {
          void handlePasteUrlRef.current();
          return;
        }
        let ran = false;
        const finish = () => {
          if (ran) return;
          ran = true;
          window.removeEventListener("focus", onFocus);
          void handlePasteUrlRef.current();
        };
        const onFocus = () => {
          window.requestAnimationFrame(finish);
        };
        window.addEventListener("focus", onFocus, { once: true });
        window.setTimeout(finish, 180);
      };
      window.requestAnimationFrame(() => window.requestAnimationFrame(runPaste));
    } else if (action === "check_for_updates") {
      setView("settings");
      setSettingsTab("network");
      handleCheckAppUpdateRef.current();
    }
  };

  const buildCurrentOptions = useCallback((): DownloadOptions => {
    const startSecs = trimStartText.trim() ? parseHms(trimStartText) : null;
    const endSecs = trimEndText.trim() ? parseHms(trimEndText) : null;
    const parsedSubs = subsLangsText
      .split(",")
      .map((x) => x.trim().toLowerCase())
      .filter(Boolean);
    const safeAudioId = previewMatchesCurrent ? audioFormatId.trim() : "";
    const chosenAud = safeAudioId
      ? activePreview?.audio_tracks.find((t) => t.format_id === safeAudioId)
      : undefined;
    return {
      audio_format_id: safeAudioId || null,
      audio_lang: chosenAud?.language ?? (settings?.preferred_audio_lang || null),
      subs_mode: subsMode,
      subs_langs: parsedSubs,
      subs_auto: subsAuto,
      trim_start_secs: startSecs !== null && endSecs !== null ? startSecs : null,
      trim_end_secs: startSecs !== null && endSecs !== null ? endSecs : null,
      sponsorblock_mode: sponsorMode,
      sponsorblock_categories: sponsorCats,
      embed_metadata: embedMetadata,
      embed_chapters: embedChapters,
      embed_thumbnail: embedThumbnail,
      filename_template: filenameTemplate.trim() || null,
    };
  }, [
    activePreview?.audio_tracks,
    audioFormatId,
    embedChapters,
    embedMetadata,
    embedThumbnail,
    filenameTemplate,
    previewMatchesCurrent,
    settings?.preferred_audio_lang,
    sponsorCats,
    sponsorMode,
    subsAuto,
    subsLangsText,
    subsMode,
    trimEndText,
    trimStartText,
  ]);

  const handleOpenPlaylistPicker = useCallback(async (targetUrl: string) => {
    setLoadingPlaylist(true);
    try {
      const info = await invoke<PlaylistInfo>("expand_playlist_entries", { url: targetUrl });
      setPlaylistModal(info);
    } catch (err) {
      pushToast("err", extractError(err));
    } finally {
      setLoadingPlaylist(false);
    }
  }, [pushToast]);

  const handleImportBatchFile = useCallback(async () => {
    try {
      const picked = await invoke<string | null>("pick_batch_file");
      if (!picked) return;
      const urls = await invoke<string[]>("import_batch_file", { filePath: picked });
      clearAutoProbeTimer();
      lastAutoProbedUrlRef.current = "";
      updateUrlInput(urls.join("\n"));
      setView("download");
      pushToast("ok", `${s.batchImportedToast} (${urls.length})`);
    } catch (err) {
      pushToast("err", extractError(err));
    }
  }, [clearAutoProbeTimer, pushToast, s.batchImportedToast, updateUrlInput]);

  const handleEnqueue = useCallback(async (forceDuplicate = false) => {
    if (parsedUrls.length === 0) return;
    // Validate trim inputs before enqueueing single video
    if (parsedUrls.length === 1 && (trimStartText.trim() || trimEndText.trim())) {
      const st = parseHms(trimStartText);
      const en = parseHms(trimEndText);
      if (
        activePreview?.is_live ||
        st === null ||
        en === null ||
        st < 0 ||
        st >= en ||
        (activePreview?.duration_secs && en > activePreview.duration_secs + 0.5)
      ) {
        setToolTab("trim");
        pushToast("err", activePreview?.is_live ? s.trimLiveDisabled : s.trimInvalidRange);
        return;
      }
    }

    setBusyEnqueue(true);
    try {
      const effDir = destDir.trim();
      const qualOverride = format === "mp4" ? selectedQuality : null;
      const opts = buildCurrentOptions();
      if (parsedUrls.length === 1) {
        if (activePreview?.is_video_in_playlist && playlistScope === "playlist") {
          await handleOpenPlaylistPicker(parsedUrls[0]);
          setBusyEnqueue(false);
          return;
        }
        await invoke<TaskRecord>("enqueue_download", {
          url: parsedUrls[0],
          format,
          destDir: effDir,
          conflictPolicy,
          useArchive,
          qualityOverride: qualOverride,
          options: opts,
          allowDuplicate: forceDuplicate,
        });
      } else {
        await invoke<TaskRecord>("enqueue_batch_group", {
          title: `${s.batchGroupLabel} (${parsedUrls.length})`,
          urls: parsedUrls,
          format,
          destDir: effDir,
          conflictPolicy,
          useArchive,
          qualityOverride: qualOverride,
          options: opts,
        });
      }
      const updated = await invoke<AppSettings>("record_recent_folder", { dir: effDir });
      setSettings(updated);
      applyDownloadDefaults(updated);
      resetPreviewBinding("");
      setUrlInput("");
      setToolTab("none");
      setDuplicatePrompt(null);
      setView("queue");
    } catch (err) {
      const payload = err && typeof err === "object" ? (err as AppErrorPayload) : null;
      if (payload?.code === "duplicate_task") {
        setDuplicatePrompt({
          message: payload.message,
          retryFn: async () => {
            await handleEnqueue(true);
          },
        });
      } else {
        pushToast("err", extractError(err));
      }
    } finally {
      setBusyEnqueue(false);
    }
  }, [
    activePreview,
    applyDownloadDefaults,
    buildCurrentOptions,
    conflictPolicy,
    destDir,
    format,
    handleOpenPlaylistPicker,
    parsedUrls,
    playlistScope,
    pushToast,
    resetPreviewBinding,
    s.batchGroupLabel,
    s.trimInvalidRange,
    s.trimLiveDisabled,
    selectedQuality,
    trimEndText,
    trimStartText,
    useArchive,
  ]);

  const handleEnqueueChapters = useCallback(
    async (chosen: ChapterInfo[]) => {
      if (!activePreview || chosen.length === 0) return;
      if (normalizePreviewUrl(activePreview.url) !== normalizedActiveUrl) {
        pushToast("err", s.previewMismatchBlocked);
        return;
      }
      setBusyEnqueue(true);
      try {
        const effDir = destDir.trim();
        const opts = buildCurrentOptions();
        opts.trim_start_secs = null;
        opts.trim_end_secs = null;
        await invoke<TaskRecord>("enqueue_chapters", {
          url: parsedUrls[0],
          title: activePreview.title,
          format,
          destDir: effDir,
          chapters: chosen,
          totalChapters: activePreview.chapters.length,
          conflictPolicy,
          qualityOverride: format === "mp4" ? selectedQuality : null,
          options: opts,
        });
        const updated = await invoke<AppSettings>("record_recent_folder", { dir: effDir });
        setSettings(updated);
        applyDownloadDefaults(updated);
        resetPreviewBinding("");
        setUrlInput("");
        setView("queue");
      } catch (err) {
        pushToast("err", extractError(err));
      } finally {
        setBusyEnqueue(false);
      }
    },
    [
      activePreview,
      applyDownloadDefaults,
      buildCurrentOptions,
      conflictPolicy,
      destDir,
      format,
      normalizedActiveUrl,
      parsedUrls,
      pushToast,
      resetPreviewBinding,
      s.previewMismatchBlocked,
      selectedQuality,
    ]
  );

  // Global keyboard shortcuts (Ctrl+1..6, Ctrl+L, Ctrl+Enter, Escape)
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        if (powerCountdown?.active) {
          void invoke("cancel_power_countdown");
          setPowerCountdown(null);
          return;
        }
        if (deleteTarget) { setDeleteTarget(null); return; }
        if (playlistModal) { setPlaylistModal(null); return; }
        if (duplicatePrompt) { setDuplicatePrompt(null); return; }
      }
      if (e.ctrlKey && !e.shiftKey && !e.altKey) {
        if (e.key === "1") { e.preventDefault(); setView("download"); }
        else if (e.key === "2") { e.preventDefault(); setView("search"); }
        else if (e.key === "3") { e.preventDefault(); setView("automation"); }
        else if (e.key === "4") { e.preventDefault(); setView("queue"); }
        else if (e.key === "5") { e.preventDefault(); setView("library"); }
        else if (e.key === "6") { e.preventDefault(); setView("settings"); }
        else if (e.key.toLowerCase() === "l") {
          e.preventDefault();
          setView("download");
          window.setTimeout(() => urlInputRef.current?.focus(), 20);
        } else if (e.key === "Enter" && view === "download") {
          e.preventDefault();
          void handleEnqueue();
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [deleteTarget, duplicatePrompt, handleEnqueue, playlistModal, powerCountdown, view]);

  const handleLanguage = async (next: Language) => {
    try {
      const st = await invoke<AppSettings>("set_language", { language: next });
      setSettings(st);
    } catch (err) {
      pushToast("err", extractError(err));
    }
  };

  const handleTheme = async (mode: ThemeMode) => {
    try {
      const st = await invoke<AppSettings>("update_settings", { patch: { theme_mode: mode } });
      setSettings(st);
      const ts = await invoke<ThemeState>("get_theme_state");
      setSystemPrefersDark(ts.system_prefers_dark);
    } catch (err) {
      pushToast("err", extractError(err));
    }
  };

  const handleTogglePin = async () => {
    if (!destDir.trim()) return;
    try {
      const st = await invoke<AppSettings>("toggle_pin_folder", { dir: destDir.trim() });
      setSettings(st);
    } catch (err) {
      pushToast("err", extractError(err));
    }
  };

  const handleBrowseDest = async () => {
    try {
      const picked = await invoke<string | null>("pick_destination_folder", { initialDir: destDir || null });
      if (picked) {
        setDestDir(picked);
        const st = await invoke<AppSettings>("set_default_dir", { dir: picked });
        setSettings(st);
      }
    } catch (err) {
      pushToast("err", extractError(err));
    }
  };

  const handleSaveDownloads = async () => {
    try {
      const st = await invoke<AppSettings>("update_settings", {
        patch: {
          default_quality: defaultQualityDraft,
          conflict_policy: conflictPolicy,
          concurrent_downloads: concurrentDraft,
          rate_limit_kbps: rateLimitDraft,
          auto_clean_temp: autoCleanDraft,
          filename_template: filenameTemplate,
          use_download_archive: useArchive,
          post_queue_action: postQueueAction,
          allow_power_action_on_failure: allowPowerFailDraft,
          smart_download_enabled: smartEnabledDraft,
          preferred_audio_lang: prefAudioLangDraft,
          preferred_sub_langs: prefSubLangsDraft,
          preferred_subs_mode: subsMode,
          preferred_subs_auto: subsAuto,
          sponsorblock_mode: sponsorMode,
          sponsorblock_categories: sponsorCats,
          embed_metadata: embedMetadata,
          embed_chapters: embedChapters,
          embed_thumbnail: embedThumbnail,
          create_playlist_subfolder: createSubfolderDraft,
          number_playlist_files: numberFilesDraft,
        },
      });
      if (st.default_quality !== settings?.default_quality) applyDefaultQuality(st.default_quality);
      if (st.preferred_sub_langs !== settings?.preferred_sub_langs) setSubsLangsText(st.preferred_sub_langs);
      setSettings(st);
      setConcurrentDraft(st.concurrent_downloads);
      pushToast("ok", s.settingsSaved);
    } catch (err) {
      pushToast("err", extractError(err));
    }
  };

  const handleSaveNetwork = async () => {
    try {
      const patch: Record<string, unknown> = {
        socket_timeout: socketTimeoutDraft,
        retries_count: retriesDraft,
      };
      if (proxyDraft.trim()) patch.proxy_url = proxyDraft.trim();
      const st = await invoke<AppSettings>("update_settings", { patch });
      setSettings(st);
      setSocketTimeoutDraft(st.socket_timeout);
      setRetriesDraft(st.retries_count);
      setProxyDraft("");
      pushToast("ok", s.settingsSaved);
    } catch (err) {
      pushToast("err", extractError(err));
    }
  };

  const runAction = async (fn: () => Promise<unknown>) => {
    try {
      await fn();
    } catch (err) {
      pushToast("err", extractError(err));
    }
  };

  /** Store one option right away. Form drafts and the download view stay as they are. */
  const saveNow = (command: string, args: Record<string, unknown>) =>
    void runAction(async () => {
      setSettings(await invoke<AppSettings>(command, args));
    });
  const savePatch = (patch: Record<string, unknown>) => saveNow("update_settings", { patch });

  const handleQuickPostQueueAction = useCallback(
    (next: PostQueueAction) => {
      const prevAction = settingsRef.current?.post_queue_action ?? postQueueAction;
      setPostQueueAction(next);
      void invoke<AppSettings>("update_settings", { patch: { post_queue_action: next } })
        .then((st) => {
          setSettings(st);
          setPostQueueAction(st.post_queue_action);
        })
        .catch((err) => {
          setPostQueueAction(prevAction);
          pushToast("err", extractError(err));
        });
    },
    [postQueueAction, pushToast]
  );

  const applyHotkey = (enabled: boolean) => {
    setHotkeyError(null);
    setHotkeyErrorCode(null);
    void invoke<HotkeyStatus>("set_global_hotkey", { enabled, chord: hotkeyChordDraft })
      .then((hs) => {
        setHotkeyStatus(hs);
        if (enabled) pushToast("ok", `${s.rf09HotkeyRegistered}: ${hs.chord}`);
      })
      .catch((err: unknown) => {
        const code = err && typeof err === "object" ? (err as AppErrorPayload).code : "";
        const msg = extractError(err);
        setHotkeyErrorCode(code || (msg.toLowerCase().includes("already in use") ? "hotkey_conflict" : null));
        setHotkeyError(msg);
        setHotkeyStatus((prev) => ({ ...prev, enabled: false, registered: false, conflict_error: msg }));
      });
  };

  const downloadsDirty =
    settings !== null &&
    (defaultQualityDraft !== (settings.default_quality || "1080") ||
      concurrentDraft !== settings.concurrent_downloads ||
      rateLimitDraft !== settings.rate_limit_kbps ||
      prefAudioLangDraft !== settings.preferred_audio_lang ||
      prefSubLangsDraft !== settings.preferred_sub_langs ||
      smartEnabledDraft !== settings.smart_download_enabled ||
      createSubfolderDraft !== settings.create_playlist_subfolder ||
      numberFilesDraft !== settings.number_playlist_files ||
      autoCleanDraft !== settings.auto_clean_temp ||
      postQueueAction !== settings.post_queue_action ||
      allowPowerFailDraft !== settings.allow_power_action_on_failure);
  const networkDirty =
    settings !== null &&
    (proxyDraft.trim() !== "" ||
      socketTimeoutDraft !== settings.socket_timeout ||
      retriesDraft !== settings.retries_count);

  const pinnedList = settings?.pinned_folders ?? [];
  const recentList = (settings?.recent_folders ?? []).filter(
    (p) => !pinnedList.some((pin) => pin.toLowerCase() === p.toLowerCase())
  );
  const isCurrentPinned = pinnedList.some((p) => p.toLowerCase() === destDir.trim().toLowerCase());

  const sum = queue.summary;
  const hasAnyTask = queue.tasks.length > 0;
  const canPauseAll = sum.active + sum.queued > 0;
  const canResumeAll = sum.paused > 0;
  const canCancelAll = sum.active + sum.queued + sum.paused > 0;
  const canRetryFailed = sum.failed > 0;
  const canClearFinished = sum.succeeded + sum.skipped + sum.cancelled > 0;

  // Hide children when a parent row is explicitly collapsed
  const filteredQueueTasks = useMemo(() => {
    return queue.tasks.filter((t) => {
      if (t.parent_task_id === null) return true;
      return expandedParents[t.parent_task_id] !== false;
    });
  }, [expandedParents, queue.tasks]);

  const queueTotalPages = Math.max(1, Math.ceil(filteredQueueTasks.length / PAGE_SIZE));
  const safeQueuePage = Math.min(queuePage, queueTotalPages - 1);
  const visibleTasks = useMemo(
    () => filteredQueueTasks.slice(safeQueuePage * PAGE_SIZE, (safeQueuePage + 1) * PAGE_SIZE),
    [filteredQueueTasks, safeQueuePage]
  );

  const libTotalPages = Math.max(1, Math.ceil(libraryItems.length / PAGE_SIZE));
  const safeLibPage = Math.min(libPage, libTotalPages - 1);
  const visibleLib = useMemo(
    () => libraryItems.slice(safeLibPage * PAGE_SIZE, (safeLibPage + 1) * PAGE_SIZE),
    [libraryItems, safeLibPage]
  );

  const activeNavIdx = VIEW_ORDER.indexOf(view);
  const activeThemeIdx = ["system", "dark", "light"].indexOf(themeMode);
  const activeLangIdx = lang === "ar" ? 0 : 1;

  const activeConflict = queue.pending_conflicts[0] ?? null;

  const verifiedBanner =
    sum.total_leaf > 0 && sum.active === 0 && sum.queued === 0 && sum.paused === 0 && sum.succeeded > 0 && sum.failed === 0 && sum.cancelled === 0;
  const isActivelySaving = queue.tasks.some((t) => t.status === "processing" || t.status === "verifying");

  const audioSubsSummary = useMemo(() => {
    const chosenAud =
      previewMatchesCurrent && audioFormatId.trim()
        ? activePreview?.audio_tracks.find((t) => t.format_id === audioFormatId.trim())
        : undefined;
    const audioText = chosenAud
      ? `${chosenAud.label} [${chosenAud.language}]`
      : s.summaryAudioDefault;
    let subsModeLabel = s.summarySubsOff;
    let subsCodes = "";
    if (subsMode !== "off") {
      subsModeLabel = subsMode === "embed" ? s.summarySubsEmbed : s.summarySubsSrt;
      subsCodes = subsLangsText
        .split(",")
        .map((x) => x.trim().toLowerCase())
        .filter(Boolean)
        .join(", ");
    }
    return { audioText, audioIsTrack: Boolean(chosenAud), subsModeLabel, subsCodes };
  }, [
    activePreview?.audio_tracks,
    audioFormatId,
    previewMatchesCurrent,
    s.summaryAudioDefault,
    s.summarySubsEmbed,
    s.summarySubsOff,
    s.summarySubsSrt,
    subsLangsText,
    subsMode,
  ]);

  const effectiveFormatLabel =
    format === "mp3"
      ? s.formatMp3
      : `${s.formatMp4} (${selectedQuality === "best" ? s.qualityBestLabel : selectedQuality + "p"})`;

  const engineMessage =
    engineUpdate?.status === "up_to_date"
      ? s.engineMsgUpToDate
      : engineUpdate?.status === "available"
      ? s.engineMsgAvailable
      : engineUpdate?.status === "pending_apply"
      ? s.engineMsgPending
      : engineUpdate?.status === "applied"
      ? s.engineMsgApplied
      : engineUpdate?.status === "rolled_back"
      ? s.engineMsgRolledBack
      : engineUpdate?.status === "error"
      ? s.engineMsgError
      : s.engineMsgIdle;
  const canApplyEngineUpdate = engineUpdate?.status === "available" || engineUpdate?.status === "pending_apply";

  const appUpdateMessage =
    appUpdate?.status === "up_to_date"
      ? s.appUpdaterMsgUpToDate
      : appUpdate?.status === "available" || appUpdate?.status === "deferred"
      ? s.appUpdaterMsgAvailable
      : appUpdate?.status === "verified_staged"
      ? s.appUpdaterMsgStaged
      : appUpdate?.status === "unconfigured"
      ? s.appUpdaterMsgUnconfigured
      : appUpdate?.status === "error"
      ? s.appUpdaterMsgError
      : null;

  return (
    <div className="shell">
      <aside className="sidebar" aria-label={s.navLabel}>
        <div className="stack">
          <div className="brand">
            <FinchMark size={36} />
            <div className="brand-text">
              <span className="brand-name">{s.appName}</span>
              <span className="brand-tag">{s.tagline}</span>
            </div>
          </div>

          <nav className="nav-list" role="tablist" aria-label={s.navLabel}>
            <div
              className="nav-indicator"
              aria-hidden="true"
              style={{ transform: `translateY(${activeNavIdx * 48}px)` }}
            />
            {(
              [
                ["download", s.navDownload, <IconDownload key="d" />],
                ["search", s.navSearch, <IconSearch key="r" />],
                ["automation", s.navAutomation, <IconAutomation key="a" />],
                ["queue", s.navQueue, <IconQueue key="q" />],
                ["library", s.navLibrary, <IconLibrary key="l" />],
                ["settings", s.navSettings, <IconSettings key="s" />],
              ] as [ActiveView, string, React.ReactNode][]
            ).map(([key, label, icon]) => (
              <button
                key={key}
                type="button"
                id={`nav-${key}`}
                role="tab"
                aria-selected={view === key}
                aria-label={label}
                className={`nav-btn ${view === key ? "active" : ""}`}
                onClick={() => setView(key)}
              >
                <span className="nav-icon">{icon}</span>
                <span className="nav-label-text">{label}</span>
                {key === "automation" && missedSchedules.length > 0 && (
                  <span className="nav-badge" id="nav-missed-badge">{missedSchedules.length}</span>
                )}
                {key === "queue" && sum.active + sum.queued > 0 && (
                  <span className="nav-badge">{sum.active + sum.queued}</span>
                )}
                {key === "settings" && appUpdate?.update_available && !appUpdate?.is_snoozed && (
                  <span className="nav-badge" id="nav-update-badge" aria-label={s.appUpdaterStatusAvailable}>1</span>
                )}
              </button>
            ))}
          </nav>
        </div>

        <div className="sidebar-footer">
          {!updateDialogOpen &&
            appUpdate &&
            (appUpdate.status === "downloading" ||
              appUpdate.status === "verifying" ||
              appUpdate.status === "staging") && (
              <button
                type="button"
                id="btn-bg-update-chip"
                className="rf-bg-update-chip"
                onClick={() => {
                  setUpdateDialogMode("progress");
                  setUpdateDialogOpen(true);
                }}
              >
                <div className="rf-bg-update-row">
                  <span className="rf-bg-update-label">{s.appUpdaterBgChipLabel}</span>
                  <span className="mono num">{Math.round(appUpdate.progress?.percent ?? 0)}%</span>
                </div>
                <div className="rf-bg-update-track">
                  <div
                    className="rf-bg-update-fill"
                    style={{ width: `${Math.min(100, Math.max(4, appUpdate.progress?.percent ?? 0))}%` }}
                  />
                </div>
              </button>
            )}
          <div className="seg-control seg-theme" role="group" aria-label={s.themeLabel}>
            <div
              className="seg-pill"
              aria-hidden="true"
              style={{
                width: "calc((100% - 8px) / 3)",
                transform: `translateX(${(isRtl(lang) ? -activeThemeIdx : activeThemeIdx) * 100}%)`,
              }}
            />
            {(
              [
                ["system", s.themeSystem, <IconMonitor key="m" />],
                ["dark", s.themeDark, <IconMoon key="n" />],
                ["light", s.themeLight, <IconSun key="u" />],
              ] as [ThemeMode, string, React.ReactNode][]
            ).map(([mode, label, icon]) => (
              <button
                key={mode}
                type="button"
                id={`theme-${mode}`}
                aria-label={label}
                aria-pressed={themeMode === mode}
                className={`seg-btn ${themeMode === mode ? "active" : ""}`}
                onClick={() => void handleTheme(mode)}
              >
                {icon}
                <span className="seg-label-text">{label}</span>
              </button>
            ))}
          </div>

            <div className="seg-control seg-lang" role="group" aria-label={s.langLabel}>
            <div
              className="seg-pill"
              aria-hidden="true"
              style={{
                width: "calc((100% - 8px) / 2)",
                transform: `translateX(${(isRtl(lang) ? -activeLangIdx : activeLangIdx) * 100}%)`,
              }}
            />
            <button
              type="button"
              id="btn-lang-ar"
              aria-label={s.langArabic}
              aria-pressed={lang === "ar"}
              className={`seg-btn ${lang === "ar" ? "active" : ""}`}
              onClick={() => void handleLanguage("ar")}
            >
              <IconGlobe size={14} />
              <span className="seg-label-text">AR</span>
            </button>
            <button
              type="button"
              id="btn-lang-en"
              aria-label={s.langEnglish}
              aria-pressed={lang === "en"}
              className={`seg-btn ${lang === "en" ? "active" : ""}`}
              onClick={() => void handleLanguage("en")}
            >
              <span className="seg-label-text">EN</span>
            </button>
          </div>
        </div>
      </aside>

      <main className="main-area">
        {/* Persistent Queue Save Error Warning Banner (never swallow save failures) */}
        {queueSaveError && (
          <div className="notice err notice-split" id="queue-save-error-banner" role="alert">
            <span className="notice-body">
              <IconAlert />
              <span>
                <strong>{s.queueSaveErrorTitle}:</strong>{" "}
                <bdi dir="auto">{queueSaveError}</bdi>
              </span>
            </span>
            <button
              type="button"
              id="btn-retry-queue-save"
              className="btn"
              disabled={retryingQueueSave}
              onClick={() => {
                setRetryingQueueSave(true);
                void invoke("retry_save_queue")
                  .then(() => {
                    setQueueSaveError(null);
                    pushToast("ok", s.queueSaveRetriedOk);
                  })
                  .catch((err) => {
                    const msg = extractError(err);
                    setQueueSaveError(msg);
                    pushToast("err", msg);
                  })
                  .finally(() => setRetryingQueueSave(false));
              }}
            >
              <IconRefresh size={15} />
              <span>{s.queueSaveRetryBtn}</span>
            </button>
          </div>
        )}

        {/* Global Missed Schedules quick-jump banner when missed items exist after explicit Full Exit */}
        {missedSchedules.length > 0 && view !== "automation" && (
          <div className="notice notice-split" id="global-missed-banner">
            <span className="notice-body">
              <IconClock size={15} />
              <span>{s.missedBannerTitle} (<span className="num">{missedSchedules.length}</span>)</span>
            </span>
            <button
              type="button"
              id="btn-jump-missed-review"
              className="btn"
              onClick={() => {
                setAutoTab("schedules");
                setView("automation");
              }}
            >
              <span>{s.missedReviewJumpBtn}</span>
            </button>
          </div>
        )}

        {/* ================= DOWNLOAD VIEW ================= */}
        {view === "download" && (
          <div className={`download-stage ${isIdleDownload ? "is-idle" : "is-active"}`}>
            {aboutInfo?.show_community_prompt && sum.failed === 0 && !queueSaveError && (
              <section className="card card-subtle" id="community-support-banner" role="region" aria-label={s.supportPromptTitle} style={{ width: "100%" }}>
                <div className="settings-row-split">
                  <div style={{ display: "flex", alignItems: "center", gap: 12, minWidth: 0, flex: "1 1 260px" }}>
                    <FinchMark size={34} />
                    <div className="stack-sm" style={{ minWidth: 0 }}>
                      <strong style={{ fontSize: 14 }}>{s.supportPromptTitle}</strong>
                      <span className="settings-hint">{s.supportPromptBody}</span>
                    </div>
                  </div>
                  <div className="actions-row" style={{ gap: 8 }}>
                    {aboutInfo.repo_url && (
                      <button
                        type="button"
                        id="btn-support-star"
                        className="btn"
                        onClick={() => void runAction(() => invoke("open_external_url", { url: aboutInfo.repo_url }))}
                      >
                        <IconStar size={15} /><span>{s.supportStarBtn}</span>
                      </button>
                    )}
                    <button
                      type="button"
                      id="btn-support-telegram"
                      className="btn"
                      onClick={() => void runAction(() => invoke("open_external_url", { url: aboutInfo.telegram_url }))}
                    >
                      <IconSend size={15} /><span>{s.supportTelegramBtn}</span>
                    </button>
                    <button
                      type="button"
                      id="btn-support-dismiss"
                      className="btn"
                      onClick={() => void runAction(async () => {
                        const updated = await invoke<AboutInfo>("dismiss_community_prompt");
                        setAboutInfo(updated);
                      })}
                    >
                      <span>{s.supportDismissBtn}</span>
                    </button>
                  </div>
                </div>
              </section>
            )}

            {!isIdleDownload && (
              <header className="view-header">
                <div>
                  <h1 className="view-title">{s.downloadTitle}</h1>
                  <p className="view-lead">{s.downloadLead}</p>
                </div>
              </header>
            )}

            <section key="download-card" className={isIdleDownload ? "download-idle-hero" : "card stack"}>
              {isIdleDownload && (
                <>
                  <div className="download-idle-brand">
                    <FinchMark size={56} />
                  </div>
                  <div className="download-idle-copy">
                    <h1 className="download-idle-title">{s.homeIdleTitle}</h1>
                    <p className="download-idle-sub">{s.homeIdleSub}</p>
                  </div>
                </>
              )}

              <div className={isIdleDownload ? "field download-idle-bar" : "field"}>
                <label htmlFor="url-input" className={isIdleDownload ? "sr-only" : undefined}>{s.urlLabel}</label>
                <div className="input-row">
                  <textarea
                    id="url-input"
                    ref={urlInputRef}
                    rows={isBatchInput ? Math.min(5, Math.max(2, parsedUrls.length)) : 1}
                    className="mono url-input-single"
                    value={urlInput}
                    onChange={(e) => updateUrlInput(e.target.value)}
                    onPaste={(e) => {
                      const pasted = e.clipboardData.getData("text").trim();
                      if (!pasted || pasted.includes("\n") || !isValidSingleHttpUrl(pasted)) return;
                      const el = e.currentTarget;
                      const replacesAll = !el.value.trim() || (el.selectionStart === 0 && el.selectionEnd === el.value.length);
                      if (replacesAll) {
                        e.preventDefault();
                        clearAutoProbeTimer();
                        const norm = normalizePreviewUrl(pasted);
                        lastAutoProbedUrlRef.current = norm;
                        setUrlInput(pasted);
                        void handleInspectUrl(pasted);
                      }
                    }}
                    placeholder={s.urlPlaceholder}
                  />
                  <button
                    type="button"
                    id="btn-paste-url"
                    className={isIdleDownload ? "btn btn-cta" : "btn"}
                    onClick={() => void handlePasteUrl()}
                  >
                    <IconPaste />
                    <span>{s.btnPasteUrl}</span>
                  </button>
                  {!isBatchInput && parsedUrls.length === 1 && !probing && (
                    <button
                      type="button"
                      id="btn-refresh-probe"
                      className="btn btn-icon"
                      aria-label={s.btnRefreshPreview}
                      title={s.btnRefreshPreview}
                      onClick={() => void handleInspectUrl()}
                    >
                      <IconRefresh size={16} />
                    </button>
                  )}
                </div>
                {isBatchInput && (
                  <p className="settings-hint" id="batch-detected" style={{ margin: 0 }}>
                    {s.batchDetectedLabel}: <strong className="num">{parsedUrls.length}</strong>
                  </p>
                )}
              </div>

              {/* Real URL Preview Card or Skeleton Shimmer */}
              {probing ? (
                <div className="preview-card" id="preview-skeleton" aria-busy="true" aria-label={s.previewLoading}>
                  <div className="preview-thumb skeleton-block" />
                  <div className="preview-meta">
                    <div className="meta-row" style={{ justifyContent: "space-between", alignItems: "center" }}>
                      <span style={{ display: "inline-flex", alignItems: "center", gap: 8, fontSize: 13, fontWeight: 600 }}>
                        <span>{s.previewLoading}</span>
                        <span className="mono num" id="preview-elapsed" style={{ color: "var(--text-secondary)" }}>
                          {probeElapsedSecs.toFixed(1)}{s.previewElapsedSuffix}
                        </span>
                      </span>
                      <button
                        type="button"
                        id="btn-cancel-probe"
                        className="btn"
                        onClick={handleCancelProbe}
                      >
                        <IconStop size={14} />
                        <span>{s.previewCancelBtn}</span>
                      </button>
                    </div>
                    <div className="skeleton-block" style={{ height: 20, width: "75%" }} />
                    <div className="skeleton-block" style={{ height: 14, width: "45%" }} />
                    <div className="skeleton-block" style={{ height: 32, width: "60%" }} />
                  </div>
                </div>
              ) : probeError ? (
                <div className="preview-card" id="preview-error">
                  <div className="preview-thumb">
                    <FinchError size={120} />
                  </div>
                  <div className="preview-meta">
                    <div className="notice err" role="alert" style={{ flexDirection: "column", alignItems: "flex-start", gap: 6 }}>
                      <span className="notice-body" style={{ fontWeight: 700 }}>
                        <IconAlert />
                        <span>{s.previewErrorTitle}</span>
                      </span>
                      <span style={{ fontSize: 13 }}>{s.previewErrorHint}</span>
                      <span className="mono selectable" style={{ fontSize: 12, color: "var(--text-secondary)" }}><bdi dir="auto">{probeError}</bdi></span>
                    </div>
                    <div className="actions-row">
                      <button
                        type="button"
                        id="btn-retry-probe"
                        className="btn"
                        onClick={() => void handleInspectUrl()}
                      >
                        <IconRefresh size={15} />
                        <span>{s.previewRetryBtn}</span>
                      </button>
                    </div>
                  </div>
                </div>
              ) : activePreview ? (
                <div className="preview-card" id="preview-card">
                  <div className="preview-thumb">
                    {activePreview.thumbnail_url ? (
                      <img src={activePreview.thumbnail_url} alt={activePreview.title} />
                    ) : (
                      <FinchPreview size={128} />
                    )}
                  </div>
                  <div className="preview-meta">
                    <h2 className="preview-title">{renderFilename(activePreview.title)}</h2>
                    <div className="meta-row">
                      {activePreview.uploader && <span>{activePreview.uploader}</span>}
                      <span className="num">
                        <IconClock size={13} style={{ verticalAlign: "-2px", marginInlineEnd: 4 }} />
                        {formatDuration(activePreview.duration_secs, s.previewUnknownDuration)}
                      </span>
                      {activePreview.is_live && (
                        <span className="badge error">{s.previewLiveBadge}</span>
                      )}
                      {activePreview.is_playlist && activePreview.playlist_count !== null && (
                        <span className="badge queued num">{activePreview.playlist_count} {s.previewItemsLabel}</span>
                      )}
                      {settings?.smart_download_enabled && (
                        <span className="badge present">{s.smartPresetActiveLabel}</span>
                      )}
                    </div>
                    {(activePreview.is_playlist || activePreview.is_video_in_playlist) && (
                      <div className="actions-row">
                        <button
                          type="button"
                          id="btn-open-playlist-picker"
                          className="chip-btn"
                          disabled={loadingPlaylist}
                          onClick={() => void handleOpenPlaylistPicker(activePreview.url)}
                        >
                          <IconChapters size={14} />
                          <span>{s.btnOpenPlaylistPicker}</span>
                        </button>
                      </div>
                    )}
                    {activePreview.is_video_in_playlist && (
                      <div className="stack-sm">
                        <span className="hint" style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                          {s.previewPlaylistChoice}
                        </span>
                        <div className="actions-row">
                          <button
                            type="button"
                            id="scope-single"
                            className={`chip-btn ${playlistScope === "single" ? "active" : ""}`}
                            onClick={() => setPlaylistScope("single")}
                          >
                            {s.previewSingleVideo}
                          </button>
                          <button
                            type="button"
                            id="scope-playlist"
                            className={`chip-btn ${playlistScope === "playlist" ? "active" : ""}`}
                            onClick={() => setPlaylistScope("playlist")}
                          >
                            {s.previewFullPlaylist}
                          </button>
                        </div>
                      </div>
                    )}
                    <div className="qual-chips" role="group" aria-label={s.previewQualitiesLabel}>
                      {qualityDisplay.visible.map((q) => {
                        const isSelected = (q.is_audio_only && format === "mp3") || (!q.is_audio_only && format === "mp4" && selectedQuality === q.id);
                        const sizeText = formatCompactBytes(q.filesize_approx);
                        const isExpandedExtra = showAllQualities && !isPopularQuality(q) && !isSelected;
                        return (
                          <button
                            key={q.id}
                            type="button"
                            data-quality={q.id}
                            aria-pressed={isSelected}
                            className={`chip-btn qual-chip ${isSelected ? "active" : ""} ${isExpandedExtra ? "qual-chip-reveal" : ""}`}
                            onClick={() => {
                              if (q.is_audio_only) {
                                setWantedFormat("mp3");
                              } else {
                                setWantedFormat("mp4");
                                setWantedQuality(q.id);
                              }
                            }}
                          >
                            {q.is_audio_only ? <IconAudio size={13} /> : <IconVideo size={13} />}
                            <span className="num">{q.label}</span>
                            {sizeText && (
                              <>
                                <span className="chip-sep" aria-hidden="true">{"·"}</span>
                                <bdi dir="ltr" className="chip-size num">{sizeText}</bdi>
                              </>
                            )}
                          </button>
                        );
                      })}
                      {qualityDisplay.needsExpander && (
                        <button
                          type="button"
                          id="btn-more-qualities"
                          className={`chip-btn qual-chip qual-more-btn ${showAllQualities ? "expanded" : ""}`}
                          aria-expanded={showAllQualities}
                          aria-label={showAllQualities ? s.fewerQualitiesLabel : s.moreQualitiesLabel}
                          title={showAllQualities ? s.fewerQualitiesLabel : s.moreQualitiesLabel}
                          onClick={() => setShowAllQualities((prev) => !prev)}
                        >
                          {showAllQualities ? (
                            <>
                              <IconChevron size={14} className="qual-more-chevron" />
                              <span>{s.fewerQualitiesShort}</span>
                            </>
                          ) : (
                            <span className="qual-more-dots" aria-hidden="true">...</span>
                          )}
                        </button>
                      )}
                    </div>
                  </div>
                </div>
              ) : null}

              {/* Progressive disclosure: keep default options hidden until preview, batch URLs, or probe error */}
              {showDownloadControls && (
                <div className="download-controls-reveal stack" id="download-controls">
                  {/* Format & Destination */}
                  <div className="format-dest-grid">
                    <div className="field">
                      <label htmlFor="format-select">{s.summaryEffectiveFormat}</label>
                      <select
                        id="format-select"
                        value={format}
                        onChange={(e) => setWantedFormat(e.target.value as DownloadFormat)}
                      >
                        {!audioOnlyPreview && <option value="mp4">{s.formatMp4}</option>}
                        <option value="mp3">{s.formatMp3}</option>
                      </select>
                    </div>
                    <div className="field">
                      <label htmlFor="dest-input">{s.destLabel}</label>
                      <div className="input-row input-row-nowrap">
                        <input
                          id="dest-input"
                          type="text"
                          className="mono"
                          value={destDir}
                          onChange={(e) => setDestDir(e.target.value)}
                          placeholder={s.destPlaceholder}
                        />
                        <button type="button" id="btn-browse" className="btn" onClick={() => void handleBrowseDest()}>
                          <IconFolder />
                          <span>{s.btnBrowse}</span>
                        </button>
                        <button
                          type="button"
                          id="btn-pin-folder"
                          className="btn btn-icon"
                          aria-label={isCurrentPinned ? s.btnUnpinFolder : s.btnPinFolder}
                          aria-pressed={isCurrentPinned}
                          onClick={() => void handleTogglePin()}
                        >
                          <IconPin filled={isCurrentPinned} />
                        </button>
                      </div>
                    </div>
                  </div>

                  {(pinnedList.length > 0 || recentList.length > 0) && (
                    <div className="stack-sm">
                      <span style={{ fontSize: 12, color: "var(--text-secondary)", fontWeight: 600 }}>
                        {s.quickFoldersLabel}
                      </span>
                      <div className="folder-chips">
                        {pinnedList.map((fp) => (
                          <button
                            key={`pin-${fp}`}
                            type="button"
                            className={`chip-btn ${destDir.toLowerCase() === fp.toLowerCase() ? "active" : ""}`}
                            onClick={() => setDestDir(fp)}
                          >
                            <IconPin filled size={13} />
                            <span>{folderBaseName(fp)}</span>
                          </button>
                        ))}
                        {recentList.map((fp) => (
                          <button
                            key={`rec-${fp}`}
                            type="button"
                            className={`chip-btn ${destDir.toLowerCase() === fp.toLowerCase() ? "active" : ""}`}
                            onClick={() => setDestDir(fp)}
                          >
                            <IconFolder size={13} />
                            <span>{folderBaseName(fp)}</span>
                          </button>
                        ))}
                      </div>
                    </div>
                  )}

                  {/* Pre-Download Result Summary */}
                  <div className="pre-summary" id="pre-download-summary" aria-label={s.summaryBarTitle}>
                    <div className="pre-summary-item">
                      <span className="pre-summary-label">{s.summaryEffectiveFormat}</span>
                      <span className="pre-summary-value">{effectiveFormatLabel}</span>
                    </div>
                    <div className="pre-summary-item">
                      <span className="pre-summary-label">{s.summaryAudioSubs}</span>
                      <span className="pre-summary-value" id="pre-summary-audio-subs">
                        <bdi dir={audioSubsSummary.audioIsTrack ? "ltr" : "auto"}>{audioSubsSummary.audioText}</bdi>
                        {" · "}
                        <bdi>{audioSubsSummary.subsModeLabel}</bdi>
                        {audioSubsSummary.subsCodes && (
                          <>
                            {" "}
                            <bdi dir="ltr">({audioSubsSummary.subsCodes})</bdi>
                          </>
                        )}
                      </span>
                    </div>
                    <div className="pre-summary-item">
                      <span className="pre-summary-label">{s.summaryDestination}</span>
                      <span className="pre-summary-value mono selectable">{destDir || s.destPlaceholder}</span>
                    </div>
                  </div>

                  {/* Single Von Restorff focal tangerine CTA (demoted when chapter batch CTA takes focus) */}
                  <div className="actions-row" style={{ justifyContent: "flex-end" }}>
                    <button
                      type="button"
                      id="btn-start"
                      className={`btn ${toolTab === "chapters" && selectedChapterIds.length > 0 ? "" : "btn-cta"}`}
                      disabled={busyEnqueue || parsedUrls.length === 0 || !destDir.trim()}
                      onClick={() => void handleEnqueue(false)}
                    >
                      <IconDownload />
                      <span>{s.btnStartDownload}</span>
                    </button>
                  </div>

                  {/* RF04 Contextual Media Tools (Trim, Chapters, Audio/Subs, Advanced + SponsorBlock + Metadata) */}
                  <MediaTools
                    s={s}
                    preview={activePreview}
                    activeTab={toolTab}
                    onTabChange={setToolTab}
                    trimEnabled={Boolean(trimStartText.trim() && trimEndText.trim())}
                    trimStartText={trimStartText}
                    trimEndText={trimEndText}
                    onTrimStartChange={setTrimStartText}
                    onTrimEndChange={setTrimEndText}
                    onClearTrim={() => {
                      setTrimStartText("");
                      setTrimEndText("");
                    }}
                    selectedChapterIds={selectedChapterIds}
                    onToggleChapter={(idx) =>
                      setSelectedChapterIds((prev) =>
                        prev.includes(idx) ? prev.filter((x) => x !== idx) : [...prev, idx].sort((a, b) => a - b)
                      )
                    }
                    onSelectAllChapters={() =>
                      setSelectedChapterIds((activePreview?.chapters ?? []).map((c) => c.index))
                    }
                    onClearChapters={() => setSelectedChapterIds([])}
                    onEnqueueChapters={(chList) => void handleEnqueueChapters(chList)}
                    audioFormatId={audioFormatId}
                    onAudioFormatIdChange={setAudioFormatId}
                    subsMode={subsMode}
                    onSubsModeChange={setSubsMode}
                    subsLangsText={subsLangsText}
                    onSubsLangsTextChange={setSubsLangsText}
                    subsAuto={subsAuto}
                    onSubsAutoChange={setSubsAuto}
                    conflictPolicy={conflictPolicy}
                    onConflictPolicyChange={setConflictPolicy}
                    filenameTemplate={filenameTemplate}
                    onFilenameTemplateChange={setFilenameTemplate}
                    postQueueAction={postQueueAction}
                    onPostQueueActionChange={handleQuickPostQueueAction}
                    useArchive={useArchive}
                    onUseArchiveChange={setUseArchive}
                    sponsorMode={sponsorMode}
                    onSponsorModeChange={setSponsorMode}
                    sponsorCats={sponsorCats}
                    onToggleSponsorCat={(cat) =>
                      setSponsorCats((prev) =>
                        prev.includes(cat) ? prev.filter((c) => c !== cat) : [...prev, cat]
                      )
                    }
                    embedMetadata={embedMetadata}
                    onEmbedMetadataChange={setEmbedMetadata}
                    embedChapters={embedChapters}
                    onEmbedChaptersChange={setEmbedChapters}
                    embedThumbnail={embedThumbnail}
                    onEmbedThumbnailChange={setEmbedThumbnail}
                  />
                </div>
              )}
            </section>
          </div>
        )}

        {/* ================= SEARCH VIEW ================= */}
        {view === "search" && (
          <SearchView
            s={s}
            lang={lang}
            onPreviewResult={(u) => {
              clearAutoProbeTimer();
              const norm = normalizePreviewUrl(u);
              lastAutoProbedUrlRef.current = norm;
              resetPreviewBinding(norm);
              setUrlInput(u);
              setView("download");
              if (isValidSingleHttpUrl(u)) {
                void handleInspectUrl(u);
              }
            }}
            onQuickAdd={(u) => {
              void runAction(async () => {
                await invoke<TaskRecord>("enqueue_download", {
                  url: u,
                  format,
                  destDir: destDir.trim(),
                  conflictPolicy,
                  useArchive,
                  qualityOverride: format === "mp4" ? selectedQuality : null,
                  options: buildCurrentOptions(),
                });
                setView("queue");
              });
            }}
          />
        )}

        {/* ================= AUTOMATION VIEW ================= */}
        {view === "automation" && (
          <AutomationView
            s={s}
            lang={lang}
            activeTab={autoTab}
            onTabChange={setAutoTab}
            defaultDestDir={destDir || settings?.default_dir || ""}
            defaultQuality={settings?.default_quality || "1080"}
            subscriptions={subscriptions}
            schedules={schedules}
            missedSchedules={missedSchedules}
            onRefresh={refreshAutomation}
            onToast={pushToast}
          />
        )}

        {/* ================= QUEUE VIEW ================= */}
        {view === "queue" && (
          <>
            <header className="view-header">
              <div>
                <h1 className="view-title">{s.queueTitle}</h1>
              </div>
              {hasAnyTask && (
                <div className="progress-wrap">
                  <span style={{ fontSize: 13, color: "var(--text-secondary)" }}>{s.overallProgress}</span>
                  <div className="progress-track">
                    <div
                      className={`progress-fill ${sum.failed > 0 || sum.cancelled > 0 ? "partial_failure" : verifiedBanner ? "finished" : ""}`}
                      style={{ width: `${Math.min(100, Math.max(0, queue.overall_percent))}%` }}
                    />
                  </div>
                  <strong className="num">{Math.round(queue.overall_percent)}%</strong>
                </div>
              )}
            </header>

            {queue.notification_banner &&
              `${queue.notification_banner.code}:${queue.notification_banner.detail}` !== dismissedBannerKey && (
              <div
                id="status-banner"
                className={`notice ${queue.notification_banner.kind === "success" ? "ok" : queue.notification_banner.kind === "error" ? "err" : ""}`}
                role="status"
                aria-live="polite"
                style={{ justifyContent: "space-between", flexWrap: "wrap", gap: 10 }}
              >
                <div style={{ display: "flex", alignItems: "center", gap: 8, minWidth: 0 }}>
                  {queue.notification_banner.kind === "success" ? <IconCheck /> : queue.notification_banner.kind === "warning" || queue.notification_banner.kind === "error" ? <IconAlert /> : <IconInfo />}
                  <span>{bannerText(queue.notification_banner, lang)}</span>
                </div>
                <div className="actions-row" style={{ gap: 6 }}>
                  {queue.notification_banner.kind === "success" && (
                    <>
                      <button
                        type="button"
                        id="btn-banner-open-library"
                        className="btn"
                        onClick={() => setView("library")}
                      >
                        <IconLibrary size={14} /><span>{s.rf10OpenLibraryAction}</span>
                      </button>
                      <button
                        type="button"
                        id="btn-banner-show-folder"
                        className="btn"
                        onClick={() => void runAction(() => invoke("open_downloads_folder"))}
                      >
                        <IconFolder size={14} /><span>{s.rf10ShowFolderAction}</span>
                      </button>
                    </>
                  )}
                  <button
                    type="button"
                    id="btn-dismiss-queue-banner"
                    className="btn"
                    onClick={() =>
                      setDismissedBannerKey(
                        `${queue.notification_banner?.code ?? ""}:${queue.notification_banner?.detail ?? ""}`
                      )
                    }
                  >
                    <span>{s.rf10DismissBanner}</span>
                  </button>
                </div>
              </div>
            )}

            {queue.power_action_status && (
              <div
                id="power-status-banner"
                className="notice"
              >
                <IconShield />
                <span>
                  {queue.power_action_status.executed ? (
                    <>
                      {s.powerExecutedTitle} <span className="mono">{queue.power_action_status.detail}</span>
                    </>
                  ) : (
                    <>
                      {s.powerBlockedTitle} {s.powerBlockedReason} ({formatSummaryInline(s, sum)})
                    </>
                  )}
                </span>
              </div>
            )}

            {/* Verified Saved / Saving papercraft tray vignette (Micro-Interaction #6) */}
            {isActivelySaving && (
              <div className="tray-banner" id="tray-saving">
                <FinchSaving size={104} />
                <div className="tray-banner-text">
                  <strong>{s.traySavingTitle}</strong>
                  <span>{formatSummaryInline(s, sum)}</span>
                </div>
              </div>
            )}
            {verifiedBanner && !isActivelySaving && queue.notification_banner?.kind !== "success" && (
              <div className="tray-banner saved" id="tray-saved">
                <FinchSaved size={104} />
                <div className="tray-banner-text">
                  <strong>{sum.total_leaf > 1 ? s.traySavedBatchTitle : s.traySavedTitle}</strong>
                  <span>{formatSummaryInline(s, sum)}</span>
                </div>
              </div>
            )}

            {!hasAnyTask ? (
              <section className="card empty-state" id="queue-empty">
                <FinchQueueEmpty size={160} />
                <h3>{s.queueEmptyTitle}</h3>
                <p>{s.queueEmptyBody}</p>
                <button type="button" className="btn btn-cta" onClick={() => setView("download")}>
                  <IconDownload />
                  <span>{s.queueEmptyCta}</span>
                </button>
              </section>
            ) : (
              <>
                <div className="summary-strip" id="queue-summary">
                  <span className="summary-pill">{s.summaryTotal}: <strong>{sum.total_leaf}</strong></span>
                  <span className="summary-pill">{s.summaryActive}: <strong>{sum.active}</strong></span>
                  <span className="summary-pill">{s.summaryQueued}: <strong>{sum.queued}</strong></span>
                  <span className="summary-pill warn">{s.summaryPaused}: <strong>{sum.paused}</strong></span>
                  <span className="summary-pill ok">{s.summarySucceeded}: <strong>{sum.succeeded}</strong></span>
                  <span className="summary-pill ok">{s.summarySkipped}: <strong>{sum.skipped}</strong></span>
                  <span className="summary-pill err">{s.summaryFailed}: <strong>{sum.failed}</strong></span>
                  <span className="summary-pill">{s.summaryCancelled}: <strong>{sum.cancelled}</strong></span>
                </div>

                <div className="actions-row">
                  {canPauseAll && (
                    <button type="button" id="btn-pause-all" className="btn" onClick={() => void runAction(() => invoke("pause_all"))}>
                      <IconPause /><span>{s.btnPauseAll}</span>
                    </button>
                  )}
                  {canResumeAll && (
                    <button type="button" id="btn-resume-all" className="btn" onClick={() => void runAction(() => invoke("resume_all"))}>
                      <IconPlay /><span>{s.btnResumeAll}</span>
                    </button>
                  )}
                  {canCancelAll && (
                    <button type="button" id="btn-cancel-all" className="btn btn-danger" onClick={() => void runAction(() => invoke("cancel_all"))}>
                      <IconStop /><span>{s.btnCancelAll}</span>
                    </button>
                  )}
                  {canRetryFailed && (
                    <button type="button" id="btn-retry-failed-only" className="btn btn-cta" onClick={() => void runAction(() => invoke("retry_failed_only"))}>
                      <IconRefresh /><span>{s.btnRetryFailedOnly}</span>
                    </button>
                  )}
                  {canClearFinished && (
                    <button type="button" id="btn-clear-finished" className="btn" onClick={() => void runAction(() => invoke("clear_finished"))}>
                      <IconRemoveList /><span>{s.btnClearFinished}</span>
                    </button>
                  )}
                </div>

                <div className="stack">
                  {visibleTasks.map((task) => {
                    const isActive =
                      task.status === "queued" ||
                      task.status === "extracting" ||
                      task.status === "downloading" ||
                      task.status === "processing" ||
                      task.status === "verifying";
                    const canPause = !task.is_parent && isActive;
                    const canResume = !task.is_parent && task.status === "paused" && !queue.pending_conflicts.some((c) => c.task_id === task.task_id);
                    const canCancel = !task.is_parent && (isActive || task.status === "paused");
                    const canRetry = !task.is_parent && (task.status === "error" || task.status === "cancelled");
                    const canRemove = !task.is_parent && !isActive;
                    const isExpanded = expandedParents[task.task_id] !== false;

                    return (
                      <article
                        key={task.task_id}
                        data-task-id={task.task_id}
                        className={`task-card ${task.is_parent ? "parent-card" : task.parent_task_id !== null ? "child-card" : ""}`}
                      >
                        <div className="task-top">
                          <div className="task-title">{renderFilename(task.title)}</div>
                          <span className={`badge ${task.status}`}>{statusLabel(s, task.status)}</span>
                          {task.is_parent && (
                            <button
                              type="button"
                              className="btn btn-icon"
                              aria-expanded={isExpanded}
                              aria-label={task.title}
                              onClick={() =>
                                setExpandedParents((prev) => ({
                                  ...prev,
                                  [task.task_id]: !isExpanded,
                                }))
                              }
                            >
                              <span className={`accordion-chevron ${isExpanded ? "open" : ""}`}>
                                <IconChevron />
                              </span>
                            </button>
                          )}
                        </div>
                        <div className="progress-track">
                          <div
                            className={`progress-fill ${task.status}`}
                            style={{ width: `${Math.min(100, Math.max(0, task.percent))}%` }}
                          />
                        </div>
                        <div className="meta-row">
                          <span className="num">{Math.round(task.percent)}%</span>
                          <span className="mono">{task.format.toUpperCase()}</span>
                          {task.child_summary ? (
                            <span>{formatSummaryInline(s, task.child_summary)}</span>
                          ) : (
                            <>
                              <span className="num">
                                {s.speedLabel}: {task.speed_bps !== null ? `${formatBytes(task.speed_bps, s.unitUnknown)}${s.bytesPerSec}` : s.unitUnknown}
                              </span>
                              <span className="num">
                                {s.etaLabel}: {formatDuration(task.eta_secs, s.unitUnknown)}
                              </span>
                              <span className="num">
                                {s.sizeLabel}: {formatBytes(task.file_size_bytes ?? task.total_bytes, s.unitUnknown)}
                              </span>
                            </>
                          )}
                        </div>
                        {task.filepath && !task.is_parent && (
                          <div className="path-line mono selectable">{task.filepath}</div>
                        )}
                        {task.error_detail && (
                          <div className="notice err">
                            <IconAlert />
                            <span className="selectable">{task.error_detail}</span>
                          </div>
                        )}
                        {!task.is_parent && (
                          <div className="actions-row">
                            {canPause && (
                              <button type="button" className="btn btn-pause" onClick={() => void runAction(() => invoke("pause_task", { taskId: task.task_id }))}>
                                <IconPause /><span>{s.btnPause}</span>
                              </button>
                            )}
                            {canResume && (
                              <button type="button" className="btn btn-resume" onClick={() => void runAction(() => invoke("resume_task", { taskId: task.task_id }))}>
                                <IconPlay /><span>{s.btnResume}</span>
                              </button>
                            )}
                            {canCancel && (
                              <button type="button" className="btn btn-danger btn-cancel" onClick={() => void runAction(() => invoke("cancel_task", { taskId: task.task_id }))}>
                                <IconStop /><span>{s.btnCancel}</span>
                              </button>
                            )}
                            {canRetry && (
                              <button type="button" className="btn btn-retry" onClick={() => void runAction(() => invoke("retry_task", { taskId: task.task_id }))}>
                                <IconRefresh /><span>{s.btnRetry}</span>
                              </button>
                            )}
                            <button type="button" className="btn btn-icon" aria-label={s.btnMoveUp} onClick={() => void runAction(() => invoke("move_task", { taskId: task.task_id, delta: -1 }))}>
                              <IconArrowUp />
                            </button>
                            <button type="button" className="btn btn-icon" aria-label={s.btnMoveDown} onClick={() => void runAction(() => invoke("move_task", { taskId: task.task_id, delta: 1 }))}>
                              <IconArrowDown />
                            </button>
                            {!task.is_parent && (canPause || canResume) && (
                              <button
                                type="button"
                                className="btn btn-icon"
                                aria-label={
                                  settings?.pinned_taskbar_task_id === task.task_id
                                    ? s.rf09UnpinTaskbar
                                    : s.rf09PinTaskbar
                                }
                                aria-pressed={settings?.pinned_taskbar_task_id === task.task_id}
                                title={
                                  settings?.pinned_taskbar_task_id === task.task_id
                                    ? s.rf09UnpinTaskbar
                                    : s.rf09PinTaskbar
                                }
                                onClick={() =>
                                  void runAction(async () => {
                                    const nextId =
                                      settings?.pinned_taskbar_task_id === task.task_id
                                        ? null
                                        : task.task_id;
                                    const st = await invoke<AppSettings>("set_taskbar_pin", {
                                      taskId: nextId,
                                    });
                                    setSettings(st);
                                  })
                                }
                              >
                                <IconPin filled={settings?.pinned_taskbar_task_id === task.task_id} />
                              </button>
                            )}
                            {canRemove && (
                              <button type="button" className="btn" onClick={() => void runAction(() => invoke("remove_task", { taskId: task.task_id }))}>
                                <IconRemoveList /><span>{s.btnRemove}</span>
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
                    <button type="button" className="btn" disabled={safeQueuePage === 0} onClick={() => setQueuePage(safeQueuePage - 1)}>
                      {s.pagePrev}
                    </button>
                    <span className="num">{s.pageLabel} {safeQueuePage + 1} / {queueTotalPages}</span>
                    <button type="button" className="btn" disabled={safeQueuePage >= queueTotalPages - 1} onClick={() => setQueuePage(safeQueuePage + 1)}>
                      {s.pageNext}
                    </button>
                  </div>
                )}
              </>
            )}
          </>
        )}

        {/* ================= LIBRARY VIEW ================= */}
        {view === "library" && (
          <>
            <header className="view-header">
              <div>
                <h1 className="view-title">{s.libraryTitle}</h1>
              </div>
              <span className="badge num">{libraryItems.length}</span>
            </header>

            {aboutInfo?.show_community_prompt && sum.failed === 0 && !queueSaveError && (
              <section className="card card-subtle" id="community-support-banner-library" role="region" aria-label={s.supportPromptTitle}>
                <div className="settings-row-split">
                  <div style={{ display: "flex", alignItems: "center", gap: 12, minWidth: 0, flex: "1 1 260px" }}>
                    <FinchMark size={34} />
                    <div className="stack-sm" style={{ minWidth: 0 }}>
                      <strong style={{ fontSize: 14 }}>{s.supportPromptTitle}</strong>
                      <span className="settings-hint">{s.supportPromptBody}</span>
                    </div>
                  </div>
                  <div className="actions-row" style={{ gap: 8 }}>
                    {aboutInfo.repo_url && (
                      <button
                        type="button"
                        className="btn"
                        onClick={() => void runAction(() => invoke("open_external_url", { url: aboutInfo.repo_url }))}
                      >
                        <IconStar size={15} /><span>{s.supportStarBtn}</span>
                      </button>
                    )}
                    <button
                      type="button"
                      className="btn"
                      onClick={() => void runAction(() => invoke("open_external_url", { url: aboutInfo.telegram_url }))}
                    >
                      <IconSend size={15} /><span>{s.supportTelegramBtn}</span>
                    </button>
                    <button
                      type="button"
                      className="btn"
                      onClick={() => void runAction(async () => {
                        const updated = await invoke<AboutInfo>("dismiss_community_prompt");
                        setAboutInfo(updated);
                      })}
                    >
                      <span>{s.supportDismissBtn}</span>
                    </button>
                  </div>
                </div>
              </section>
            )}

            <div className="card stack">
              <div className="input-row">
                <div className="search-wrap">
                  <span className="search-icon"><IconSearch /></span>
                  <input
                    id="library-search"
                    type="text"
                    aria-label={s.librarySearchPlaceholder}
                    value={libSearch}
                    onChange={(e) => setLibSearch(e.target.value)}
                    placeholder={s.librarySearchPlaceholder}
                  />
                </div>
                <div className="actions-row" role="group" aria-label={s.libraryTitle}>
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
                      aria-pressed={libFilter === key}
                      className={`chip-btn ${libFilter === key ? "active" : ""}`}
                      onClick={() => setLibFilter(key)}
                    >
                      {label}
                    </button>
                  ))}
                </div>
              </div>

              {libraryItems.length === 0 ? (
                <div className="empty-state">
                  <FinchLibraryEmpty size={140} />
                  <h3>{libraryFiltered ? s.libraryNoMatchTitle : s.libraryEmptyTitle}</h3>
                  <p>{libraryFiltered ? s.libraryNoMatchBody : s.libraryEmptyBody}</p>
                </div>
              ) : (
                <div className="stack">
                  {visibleLib.map((item) => (
                    <article className="lib-card" key={item.entry_id} data-entry-id={item.entry_id}>
                      <div className="task-top">
                        <div className="task-title">{renderFilename(item.title)}</div>
                        <span className={`badge ${item.file_exists ? "present" : "missing"}`}>
                          {item.file_exists ? <IconCheck size={13} /> : <IconAlert size={13} />}
                          <span>{item.file_exists ? s.badgePresent : s.badgeMissing}</span>
                        </span>
                      </div>
                      <div className="meta-row">
                        <span className="badge">{item.format.toUpperCase()}</span>
                        <span className="num">{formatBytes(item.file_size_bytes, s.unitUnknown)}</span>
                        <span className="mono num">{item.completed_at}</span>
                      </div>
                      <div className="path-line mono selectable">{item.filepath}</div>
                      {item.sidecar_paths && item.sidecar_paths.length > 0 && (
                        <div className="meta-row">
                          <span className="badge">{s.sidecarsLabel}: {item.sidecar_paths.length}</span>
                        </div>
                      )}
                      <div className="lib-actions">
                        <div className="lib-actions-primary">
                          <button
                            type="button"
                            className="btn btn-open-file"
                            disabled={!item.file_exists}
                            onClick={() =>
                              void runAction(async () => {
                                await invoke("open_history_file", { entryId: item.entry_id });
                                pushToast("info", s.notifOpened);
                              })
                            }
                          >
                            <IconExternal /><span>{s.btnOpenFile}</span>
                          </button>
                          <button
                            type="button"
                            className="btn btn-open-folder"
                            onClick={() =>
                              void runAction(async () => {
                                const r = await invoke<string>("open_history_folder", { entryId: item.entry_id });
                                pushToast(r === "selected" ? "info" : "warn", r === "selected" ? s.notifFolderSelected : s.notifFolderOnly);
                              })
                            }
                          >
                            <IconFolder /><span>{s.btnOpenFolder}</span>
                          </button>
                          <button
                            type="button"
                            className="btn btn-redownload"
                            onClick={() =>
                              void runAction(async () => {
                                await invoke("redownload_history_entry", { entryId: item.entry_id });
                                setView("queue");
                              })
                            }
                          >
                            <IconRefresh /><span>{s.btnRedownload}</span>
                          </button>
                        </div>
                        <div className="lib-actions-danger">
                          <button
                            type="button"
                            className="btn btn-remove-record"
                            onClick={() =>
                              void runAction(async () => {
                                await invoke("remove_history_entry", { entryId: item.entry_id });
                                await refreshLibrary(libSearch, libFilter);
                              })
                            }
                          >
                            <IconRemoveList /><span>{s.btnRemoveRecord}</span>
                          </button>
                          <button
                            type="button"
                            className="btn btn-danger btn-delete-file"
                            onClick={() => setDeleteTarget(item)}
                          >
                            <IconTrash /><span>{s.btnDeleteFile}</span>
                          </button>
                        </div>
                      </div>
                    </article>
                  ))}
                </div>
              )}

              {libTotalPages > 1 && (
                <div className="pager">
                  <button type="button" className="btn" disabled={safeLibPage === 0} onClick={() => setLibPage(safeLibPage - 1)}>
                    {s.pagePrev}
                  </button>
                  <span className="num">{s.pageLabel} {safeLibPage + 1} / {libTotalPages}</span>
                  <button type="button" className="btn" disabled={safeLibPage >= libTotalPages - 1} onClick={() => setLibPage(safeLibPage + 1)}>
                    {s.pageNext}
                  </button>
                </div>
              )}
            </div>
          </>
        )}

        {/* ================= SETTINGS VIEW ================= */}
        {view === "settings" && (
          <>
            <header className="view-header settings-header">
              <h1 className="view-title">{s.settingsTitle}</h1>
              {settingsTab === "downloads" && (
                <div className="actions-row">
                  {downloadsDirty && <span className="unsaved-note" role="status">{s.unsavedChanges}</span>}
                  <button type="button" id="btn-save-settings" className="btn btn-cta" onClick={() => void handleSaveDownloads()}>
                    <IconCheck /><span>{s.btnSaveSettings}</span>
                  </button>
                </div>
              )}
            </header>

            <SettingsTabs
              label={s.settingsTabsLabel}
              rtl={isRtl(lang)}
              value={settingsTab}
              onChange={setSettingsTab}
              tabs={[
                { value: "general", label: s.settingsTabGeneral, icon: <IconSliders size={16} /> },
                { value: "downloads", label: s.settingsTabDownloads, icon: <IconDownload size={16} /> },
                { value: "system", label: s.settingsTabSystem, icon: <IconMonitor size={16} /> },
                { value: "network", label: s.settingsTabNetwork, icon: <IconRefresh size={16} /> },
              ]}
            />

            <div className="settings-panel" id="settings-panel" role="tabpanel" aria-labelledby={`settings-tab-${settingsTab}`}>
              {/* ---------- Tab 1: General & Appearance ---------- */}
              {settingsTab === "general" && (
                <>
                  <section className="card stack" id="settings-appearance">
                    <h2 className="card-title"><IconSun /><span>{s.groupTheme}</span></h2>
                    <Segmented<ThemeMode>
                      idPrefix="set-theme"
                      label={s.themeLabel}
                      rtl={isRtl(lang)}
                      value={themeMode}
                      onChange={(mode) => void handleTheme(mode)}
                      options={[
                        { value: "system", label: s.themeSystem, icon: <IconMonitor /> },
                        { value: "dark", label: s.themeDark, icon: <IconMoon /> },
                        { value: "light", label: s.themeLight, icon: <IconSun /> },
                      ]}
                    />
                    <div className="option-list">
                      {resolvedDark ? (
                        <OptionRow
                          id="chk-true-black"
                          label={s.trueBlackLabel}
                          hint={s.trueBlackHint}
                          checked={trueBlack}
                          onChange={(next) => savePatch({ dark_true_black: next })}
                        />
                      ) : (
                        <OptionRow
                          id="chk-pure-white"
                          label={s.pureWhiteLabel}
                          hint={s.pureWhiteHint}
                          checked={pureWhite}
                          onChange={(next) => savePatch({ light_pure_white: next })}
                        />
                      )}
                      <OptionRow
                        id="chk-reduced-motion"
                        label={s.reducedMotionLabel}
                        hint={s.reducedMotionHint}
                        checked={reducedMotion}
                        onChange={(next) => savePatch({ reduced_motion: next })}
                      />
                    </div>
                  </section>

                  <section className="card stack" id="settings-language">
                    <h2 className="card-title"><IconGlobe /><span>{s.langLabel}</span></h2>
                    <Segmented<Language>
                      idPrefix="set-lang"
                      label={s.langLabel}
                      rtl={isRtl(lang)}
                      value={lang}
                      onChange={(next) => void handleLanguage(next)}
                      options={[
                        { value: "ar", label: s.langArabic },
                        { value: "en", label: s.langEnglish },
                      ]}
                    />
                  </section>
                </>
              )}

              {/* ---------- Tab 2: Downloads & Defaults (saved by the button in the header) ---------- */}
              {settingsTab === "downloads" && (
                <>
                  <section className="card stack" id="settings-quality">
                    <h2 className="card-title"><IconDownload /><span>{s.groupQuality}</span></h2>
                    <div className="form-grid">
                      <div className="field">
                        <label htmlFor="set-quality">{s.defaultQualityLabel}</label>
                        <select id="set-quality" value={defaultQualityDraft} onChange={(e) => setDefaultQualityDraft(e.target.value)}>
                          <option value="best">{s.qualityBestLabel}</option>
                          <option value="2160">2160p</option>
                          <option value="1440">1440p</option>
                          <option value="1080">1080p</option>
                          <option value="720">720p</option>
                          <option value="480">480p</option>
                          <option value="360">360p</option>
                          <option value="mp3">MP3</option>
                        </select>
                      </div>
                      <div className="field">
                        <label htmlFor="concurrent-input">{s.concurrentLabel}</label>
                        <input id="concurrent-input" className="num" type="number" min={1} max={4} value={concurrentDraft} onChange={(e) => setConcurrentDraft(Number(e.target.value) || 1)} />
                      </div>
                      <div className="field">
                        <label htmlFor="ratelimit-input">{s.rateLimitLabel}</label>
                        <input id="ratelimit-input" className="num" type="number" min={0} value={rateLimitDraft} onChange={(e) => setRateLimitDraft(Math.max(0, Number(e.target.value) || 0))} />
                      </div>
                    </div>
                  </section>

                  <section className="card stack" id="settings-languages">
                    <h2 className="card-title"><IconSubtitles /><span>{s.groupLanguages}</span></h2>
                    <div className="field" style={{ maxWidth: 360 }}>
                      <label htmlFor="pref-audio-select">{s.prefAudioLangLabel}</label>
                      <AudioLangSelect s={s} inArabic={lang === "ar"} value={prefAudioLangDraft} onChange={setPrefAudioLangDraft} />
                    </div>
                    <div className="field">
                      <span className="field-label">{s.prefSubLangsLabel}</span>
                      <SubtitleLangChips id="pref-subs-chips" label={s.prefSubLangsLabel} value={prefSubLangsDraft} onChange={setPrefSubLangsDraft} />
                    </div>
                    <OptionRow
                      kind="checkbox"
                      id="chk-smart-download"
                      label={s.smartDownloadLabel}
                      hint={s.smartDownloadHint}
                      checked={smartEnabledDraft}
                      onChange={setSmartEnabledDraft}
                    />
                  </section>

                  <section className="card stack" id="settings-files">
                    <h2 className="card-title"><IconFolder /><span>{s.groupFiles}</span></h2>
                    <div className="option-list">
                      <OptionRow
                        kind="checkbox"
                        id="chk-pref-subfolder"
                        label={s.playlistSubfolderLabel}
                        hint={s.playlistSubfolderHint}
                        checked={createSubfolderDraft}
                        onChange={setCreateSubfolderDraft}
                      />
                      <OptionRow
                        kind="checkbox"
                        id="chk-pref-number"
                        label={s.playlistNumberFilesLabel}
                        hint={s.playlistNumberFilesHint}
                        checked={numberFilesDraft}
                        onChange={setNumberFilesDraft}
                      />
                      <OptionRow
                        kind="checkbox"
                        id="chk-auto-clean"
                        label={s.autoCleanLabel}
                        hint={s.autoCleanHint}
                        checked={autoCleanDraft}
                        onChange={setAutoCleanDraft}
                      />
                      <OptionRow
                        kind="checkbox"
                        id="allow-power-fail-chk"
                        label={s.allowPowerOnFailLabel}
                        hint={s.allowPowerOnFailHint}
                        checked={allowPowerFailDraft}
                        onChange={setAllowPowerFailDraft}
                      />
                    </div>
                    <div className="field" style={{ maxWidth: 360 }}>
                      <label htmlFor="power-action-select">{s.postQueueActionLabel}</label>
                      <select id="power-action-select" value={postQueueAction} onChange={(e) => setPostQueueAction(e.target.value as PostQueueAction)}>
                        <option value="none">{s.powerNone}</option>
                        <option value="exit">{s.powerExit}</option>
                        <option value="sleep">{s.powerSleep}</option>
                        <option value="shutdown">{s.powerShutdown}</option>
                      </select>
                    </div>
                  </section>
                </>
              )}

              {/* ---------- Tab 3: System & Browser (every switch applies right away) ---------- */}
              {settingsTab === "system" && (
                <>
                  <section className="card stack" id="settings-windows-tray">
                    <h2 className="card-title"><IconMonitor /><span>{s.groupWindowsTray}</span></h2>

                    {runtimeMode?.is_portable && (
                      <div className="stack-sm" id="portable-isolation-panel">
                        <p className="settings-hint">{s.portableModeNotice}</p>
                        <div className="engine-grid">
                          <div className="engine-tile">
                            <span>{s.portableDataPathLabel}</span>
                            <span className="mono selectable" id="portable-data-path">{runtimeMode.data_dir}</span>
                          </div>
                          {runtimeMode.webview2_dir && (
                            <div className="engine-tile">
                              <span>{s.portableWebview2PathLabel}</span>
                              <span className="mono selectable" id="portable-webview2-path">{runtimeMode.webview2_dir}</span>
                            </div>
                          )}
                        </div>
                      </div>
                    )}

                    <div className="option-list">
                      <OptionRow
                        id="chk-minimize-to-tray"
                        label={s.minimizeToTrayLabel}
                        hint={s.minimizeToTrayHint}
                        checked={Boolean(settings?.minimize_to_tray)}
                        onChange={(next) => savePatch({ minimize_to_tray: next })}
                      />
                      <OptionRow
                        id="chk-start-with-windows"
                        label={s.startWithWindowsLabel}
                        hint={s.startWithWindowsHint}
                        checked={Boolean(winIntegration?.startup_registry_present)}
                        onChange={(next) =>
                          void (async () => {
                            try {
                              setWinIntegration(
                                await invoke<WindowsIntegrationStatus>("set_start_with_windows", { enabled: next }),
                              );
                            } catch (err) {
                              pushToast("err", extractError(err));
                              try {
                                setWinIntegration(
                                  await invoke<WindowsIntegrationStatus>("get_windows_integration_status"),
                                );
                              } catch {
                                // leave current state untouched if status query fails
                              }
                            }
                          })()
                        }
                      />
                      <OptionRow
                        id="chk-rf09-jumplist"
                        label={s.rf09JumpListToggle}
                        hint={s.rf09JumpListHint}
                        checked={Boolean(settings?.jump_list_enabled)}
                        onChange={(next) => saveNow("set_jump_list_enabled", { enabled: next })}
                      />
                      <div className="option-row">
                        <div className="option-hit" style={{ cursor: "default" }}>
                          <span className="settings-hint">{s.fullExitHint}</span>
                        </div>
                        <button
                          type="button"
                          id="btn-full-exit"
                          className="btn btn-danger"
                          onClick={() => void runAction(() => invoke("full_exit_app"))}
                        >
                          <IconPower size={15} />
                          <span>{s.btnFullExit}</span>
                        </button>
                      </div>
                    </div>
                  </section>

                  <section className="card stack" id="settings-clipboard-hotkey">
                    <h2 className="card-title"><IconPaste /><span>{s.rf09WinSectionTitle}</span></h2>
                    <div className="option-list">
                      <OptionRow
                        id="chk-rf09-clipboard"
                        label={s.rf09ClipboardToggle}
                        hint={s.rf09ClipboardHint}
                        checked={Boolean(settings?.clipboard_watch_enabled)}
                        onChange={(next) => saveNow("set_clipboard_watch_enabled", { enabled: next })}
                      />
                      {settings?.clipboard_watch_enabled && (
                        <OptionRow
                          nested
                          id="chk-rf09-clip-quiet"
                          label={s.rf09ClipboardQuiet}
                          checked={Boolean(settings.clipboard_quiet_mode)}
                          onChange={(next) => saveNow("set_clipboard_quiet_mode", { quiet: next })}
                        />
                      )}
                      <OptionRow
                        id="chk-rf09-taskbar-overlay"
                        label={s.rf09TaskbarOverlayToggle}
                        hint={s.rf09TaskbarOverlayHint}
                        checked={settings?.taskbar_numeric_overlay_enabled !== false}
                        onChange={(next) => saveNow("set_taskbar_overlay_enabled", { enabled: next })}
                      />
                      <OptionRow
                        id="chk-rf09-notif-privacy"
                        label={s.rf09NotifPrivacyToggle}
                        hint={s.rf09NotifPrivacyHint}
                        checked={Boolean(settings?.notification_privacy_mode)}
                        onChange={(next) => saveNow("set_notification_privacy_mode", { privacyMode: next })}
                      />
                      <OptionRow
                        id="chk-rf09-hotkey"
                        label={s.rf09HotkeyToggle}
                        hint={s.rf09HotkeyHint}
                        checked={Boolean(hotkeyStatus.registered)}
                        onChange={(next) => applyHotkey(next)}
                        trailing={
                          <div className="input-row input-row-nowrap">
                            <input
                              id="input-rf09-hotkey-chord"
                              type="text"
                              className="mono"
                              dir="ltr"
                              aria-label={s.rf09HotkeyChordLabel}
                              value={hotkeyChordDraft}
                              onChange={(e) => setHotkeyChordDraft(e.target.value)}
                              placeholder="Ctrl+Shift+Y"
                              style={{ maxWidth: 160 }}
                            />
                            <button type="button" id="btn-rf09-apply-hotkey" className="btn" onClick={() => applyHotkey(true)}>
                              <span>{s.rf09HotkeyApply}</span>
                            </button>
                          </div>
                        }
                      />
                    </div>
                    {(hotkeyError || hotkeyStatus.conflict_error) && (
                      <div className="notice err notice-split" id="rf09-hotkey-error" role="alert">
                        <div className="notice-body">
                          <IconAlert />
                          <span>
                            {hotkeyErrorCode === "hotkey_conflict" || (hotkeyError || hotkeyStatus.conflict_error || "").toLowerCase().includes("already in use")
                              ? s.rf10HotkeyConflict.replace("{chord}", hotkeyChordDraft || hotkeyStatus.chord)
                              : (hotkeyError || hotkeyStatus.conflict_error)}
                          </span>
                        </div>
                        <button
                          type="button"
                          id="btn-rf10-change-hotkey"
                          className="btn"
                          onClick={() => {
                            const inp = document.getElementById("input-rf09-hotkey-chord");
                            inp?.focus();
                            if (inp instanceof HTMLInputElement) inp.select();
                          }}
                        >
                          <span>{s.rf10HotkeyChangeBtn}</span>
                        </button>
                      </div>
                    )}
                  </section>

                  <section className="card stack" id="settings-browser-bridge">
                    <h2 className="card-title"><IconPlug /><span>{s.groupBridge}</span></h2>

                    {bridgeStatus && !bridgeStatus.running && (
                      <div className="notice err" id="bridge-stopped-notice" role="alert">
                        <IconAlert />
                        <span>{s.bridgeStoppedBadge}</span>
                      </div>
                    )}

                    {extStatus?.legacy_detected && (
                      <div className="notice warn" id="rf19-legacy-extension-notice" role="alert">
                        <IconAlert />
                        <span>{s.extLegacyDetected}</span>
                      </div>
                    )}

                    <div className="option-list">
                      <OptionRow
                        id="chk-extension-enabled"
                        label={s.extAllowToggle}
                        hint={s.extAllowHint}
                        checked={settings?.extension_enabled !== false}
                        onChange={(next) => {
                          saveNow("set_extension_enabled", { enabled: next });
                          window.setTimeout(() => void refreshExtensionStatus(), 120);
                        }}
                      />
                    </div>

                    {(runtimeMode?.is_portable || extStatus?.is_portable) && (
                      <div className="rf-portable-connect-box" id="rf19-portable-browser-box">
                        <div className="stack-sm">
                          <strong style={{ fontSize: 13 }}>{s.extPortableConnectTitle}</strong>
                          <p className="settings-hint" style={{ margin: 0 }}>{s.extPortableConnectHint}</p>
                          {extStatus?.native_host.any_working_other && extStatus.native_host.other_mode === "installed" && (
                            <p className="settings-hint" style={{ margin: 0 }}>{s.extPortableOtherInstalledNote}</p>
                          )}
                          {extStatus?.native_host.connected_to_current && (
                            <p className="settings-hint ok-text" id="rf19-portable-connected-note" style={{ margin: 0 }}>
                              {s.extPortableConnectedNote}
                            </p>
                          )}
                        </div>
                        <div className="actions-row">
                          <button
                            type="button"
                            id="btn-portable-connect-browsers"
                            className="btn btn-cta"
                            onClick={() =>
                              void runAction(async () => {
                                await invoke<NativeHostStatus>("connect_portable_browsers");
                                await refreshExtensionStatus();
                              })
                            }
                          >
                            <IconPlug size={15} />
                            <span>{s.extBtnConnectBrowsers}</span>
                          </button>
                          <button
                            type="button"
                            id="btn-portable-disconnect-browsers"
                            className="btn"
                            onClick={() =>
                              void runAction(async () => {
                                await invoke<NativeHostStatus>("disconnect_portable_browsers");
                                await refreshExtensionStatus();
                              })
                            }
                          >
                            <span>{s.extBtnDisconnectBrowsers}</span>
                          </button>
                        </div>
                      </div>
                    )}

                    <ExtensionGuide
                      s={s}
                      rtl={isRtl(lang)}
                      extStatus={extStatus}
                      onCopySuccess={(label) => pushToast("ok", label)}
                      onError={(msg) => pushToast("err", msg)}
                    />
                  </section>
                </>
              )}

              {/* ---------- Tab 4: Network, Updates & Data ---------- */}
              {settingsTab === "network" && (
                <>
                  <section className="card stack" id="settings-network">
                    <div className="settings-row-split">
                      <h2 className="card-title"><IconGlobe /><span>{s.groupNetwork}</span></h2>
                      <div className="actions-row">
                        {networkDirty && <span className="unsaved-note" role="status">{s.unsavedChanges}</span>}
                        <button type="button" id="btn-save-network" className="btn" onClick={() => void handleSaveNetwork()}>
                          <IconCheck /><span>{s.btnSaveSettings}</span>
                        </button>
                      </div>
                    </div>
                    <div className="form-grid">
                      <div className="field">
                        <label htmlFor="proxy-input">
                          {settings?.proxy_configured ? `${s.proxyLabel} (${s.proxyConfigured})` : s.proxyLabel}
                        </label>
                        <div className="input-row">
                          <input id="proxy-input" type="password" className="mono" value={proxyDraft} onChange={(e) => setProxyDraft(e.target.value)} placeholder={s.proxyPlaceholder} />
                          {settings?.proxy_configured && (
                            <button type="button" id="btn-clear-proxy" className="btn" onClick={() => savePatch({ proxy_url: "" })}>
                              {s.btnClearProxy}
                            </button>
                          )}
                        </div>
                      </div>
                      <div className="field">
                        <label htmlFor="timeout-input">{s.socketTimeoutLabel}</label>
                        <input id="timeout-input" className="num" type="number" min={5} max={300} value={socketTimeoutDraft} onChange={(e) => setSocketTimeoutDraft(Number(e.target.value) || 30)} />
                      </div>
                      <div className="field">
                        <label htmlFor="retries-input">{s.retriesLabel}</label>
                        <input id="retries-input" className="num" type="number" min={0} max={20} value={retriesDraft} onChange={(e) => setRetriesDraft(Math.max(0, Number(e.target.value) || 0))} />
                      </div>
                    </div>
                    {settings?.proxy_warning && <div className="notice err"><IconAlert /><span>{settings.proxy_warning}</span></div>}
                  </section>

                  <section className="card stack" id="settings-updates">
                    <h2 className="card-title"><IconRefresh /><span>{s.groupUpdates}</span></h2>
                    <div className="card-section" id="engine-updater-card">
                      <h3 className="section-title">{s.engineUpdaterTitle}</h3>
                      <div className="settings-row-split">
                        <p className="settings-hint" id="engine-update-message" role="status">
                          {withVersions(
                            engineMessage,
                            {
                              current: engineUpdate?.current_version ?? engine?.yt_dlp.version,
                              latest: engineUpdate?.latest_version,
                              pending: engineUpdate?.pending_version,
                              failed: engineUpdate?.rolled_back_from,
                            },
                            s.unitUnknown
                          )}
                        </p>
                        <div className="actions-row">
                          <button
                            type="button"
                            id="btn-check-engine-update"
                            className="btn"
                            disabled={engineUpdateBusy}
                            onClick={() => void runAction(async () => {
                              setEngineUpdateBusy(true);
                              try {
                                const res = await invoke<EngineUpdateState>("check_ytdlp_update");
                                setEngineUpdate(res);
                              } finally {
                                setEngineUpdateBusy(false);
                              }
                            })}
                          >
                            <IconRefresh />
                            <span>{s.engineCheckUpdateBtn}</span>
                          </button>
                          {canApplyEngineUpdate && (
                            <button
                              type="button"
                              id="btn-apply-engine-update"
                              className="btn"
                              disabled={engineUpdateBusy}
                              onClick={() => void runAction(async () => {
                                setEngineUpdateBusy(true);
                                try {
                                  const res = await invoke<EngineUpdateState>("apply_ytdlp_update");
                                  setEngineUpdate(res);
                                  const eng = await invoke<EngineStatus>("get_engine_status");
                                  setEngine(eng);
                                } finally {
                                  setEngineUpdateBusy(false);
                                }
                              })}
                            >
                              <IconDownload size={15} />
                              <span>{s.engineApplyUpdateBtn}</span>
                            </button>
                          )}
                        </div>
                      </div>
                    </div>

                    <div className="card-section" id="app-updater-card">
                      <h3 className="section-title">{s.appUpdaterTitle}</h3>

                      <div className="rf-update-meta-line" id="app-update-version-mode">
                        <span className="mono num" id="app-update-version">
                          v{appUpdate?.current_version ?? runtimeMode?.app_version ?? "1.1.0"}
                        </span>
                        <span aria-hidden="true">·</span>
                        <span id="app-update-pkg-kind">
                          {runtimeMode?.is_portable ? s.portableModeBadge : s.installedModeBadge}
                        </span>
                        {appUpdate?.update_available && appUpdate.latest_version && (
                          <>
                            <span aria-hidden="true">·</span>
                            <span className="mono num" id="app-update-latest-version">
                              v{appUpdate.latest_version}
                            </span>
                          </>
                        )}
                        {appUpdate?.update_available && appUpdate.artifact_size_bytes && (
                          <>
                            <span aria-hidden="true">·</span>
                            <span className="mono num" id="app-update-artifact-size">
                              {formatBytes(appUpdate.artifact_size_bytes, "--")}
                            </span>
                          </>
                        )}
                      </div>

                      {appUpdate?.rollback_restored_version && (
                        <div className="notice err" id="app-update-rollback-banner" role="alert">
                          <IconAlert />
                          <span>
                            {s.appUpdaterDialogFailedRestored.replace("{version}", appUpdate.rollback_restored_version)}
                          </span>
                        </div>
                      )}

                      {appUpdate?.just_updated_to && !appUpdate?.rollback_restored_version && (
                        <div className="notice ok" id="app-update-post-restart-ok" role="status">
                          <IconCheck />
                          <span>
                            {s.appUpdaterUpdatedBanner} <strong className="mono num">v{appUpdate.just_updated_to}</strong>
                          </span>
                        </div>
                      )}

                      {appUpdateMessage && !appUpdate?.just_updated_to && !appUpdate?.rollback_restored_version && (
                        appUpdate?.status === "error" ? (
                          <div id="app-update-message" className="notice err" role="alert">
                            <IconAlert />
                            <span>
                              {withVersions(
                                appUpdateMessage,
                                { current: appUpdate?.current_version, latest: appUpdate?.latest_version },
                                s.unitUnknown
                              )}
                              {appUpdate.last_message && (
                                <bdi dir="ltr" className="mono selectable" style={{ display: "block", fontSize: 12, color: "var(--text-secondary)" }}>
                                  {appUpdate.last_message}
                                </bdi>
                              )}
                            </span>
                          </div>
                        ) : (
                          <p id="app-update-message" className="settings-hint" style={{ margin: 0 }}>
                            {withVersions(
                              appUpdateMessage,
                              { current: appUpdate?.current_version, latest: appUpdate?.latest_version },
                              s.unitUnknown
                            )}
                            {appUpdate?.is_snoozed ? ` ${s.appUpdaterSnoozedLine}` : ""}
                            {appUpdate?.metered_connection ? ` ${s.appUpdaterMeteredLine}` : ""}
                          </p>
                        )
                      )}

                      {(appUpdate?.notes_ar || appUpdate?.notes_en || appUpdate?.notes) && (
                        <div className="card-subtle stack-sm" id="app-update-notes">
                          <strong style={{ fontSize: 13 }}>{s.appUpdaterNotesLabel}</strong>
                          <p style={{ margin: 0, fontSize: 13, color: "var(--text-secondary)", whiteSpace: "pre-line" }}>
                            <bdi dir="auto">
                              {lang === "ar"
                                ? (appUpdate.notes_ar || appUpdate.notes || appUpdate.notes_en)
                                : (appUpdate.notes_en || appUpdate.notes || appUpdate.notes_ar)}
                            </bdi>
                          </p>
                        </div>
                      )}

                      {appUpdate?.status === "downloading" && appUpdate.progress && (
                        <div className="stack-sm" id="app-update-progress-wrap">
                          <div className="progress-track">
                            <div
                              className="progress-fill rf-update-progress-fill"
                              style={{ width: `${Math.min(100, Math.max(0, appUpdate.progress.percent))}%` }}
                            />
                          </div>
                          <div className="settings-row-split" style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                            <span className="mono num">
                              {formatBytes(appUpdate.progress.bytes_downloaded, "0 B")} /{" "}
                              {formatBytes(appUpdate.progress.total_bytes ?? appUpdate.artifact_size_bytes ?? null, "--")}
                            </span>
                            <strong className="mono num">{Math.round(appUpdate.progress.percent)}%</strong>
                          </div>
                        </div>
                      )}

                      {appUpdate?.status === "verified_staged" && (sum.active > 0 || appUpdate.active_work_deferred) && (
                        <p className="settings-hint" id="app-update-active-deferral" role="status" style={{ margin: 0 }}>
                          {s.appUpdaterActiveDeferral}
                        </p>
                      )}

                      <div className="actions-row" style={{ flexWrap: "wrap" }}>
                        <button
                          type="button"
                          id="btn-check-app-update"
                          className="btn"
                          disabled={appUpdateBusy || appUpdate?.status === "downloading" || appUpdate?.status === "applying"}
                          onClick={handleCheckAppUpdate}
                        >
                          <IconRefresh />
                          <span>{s.appUpdaterCheckBtn}</span>
                        </button>

                        {appUpdate?.update_available &&
                          (appUpdate.status === "available" || appUpdate.status === "deferred") && (
                            <>
                              <button
                                type="button"
                                id="btn-download-app-update"
                                className="btn btn-cta"
                                disabled={appUpdateBusy}
                                onClick={() => {
                                  if (
                                    (settings?.skip_update_download_on_metered ?? true) &&
                                    appUpdate.metered_connection
                                  ) {
                                    setUpdateDialogMode("metered_confirm");
                                    setUpdateDialogOpen(true);
                                    return;
                                  }
                                  void handleStartUpdateDownload(false);
                                }}
                              >
                                <IconDownload />
                                <span>{s.appUpdaterDialogUpdateNow}</span>
                              </button>
                              <button
                                type="button"
                                id="btn-defer-app-update"
                                className="btn"
                                onClick={handleSnoozeUpdate}
                              >
                                <IconClock />
                                <span>{s.appUpdaterDialogRemindLater}</span>
                              </button>
                            </>
                          )}

                        {appUpdate?.status === "downloading" && (
                          <button
                            type="button"
                            id="btn-cancel-app-update"
                            className="btn"
                            onClick={() => {
                              void invoke("cancel_app_update_download").catch(() => {});
                            }}
                          >
                            <IconStop />
                            <span>{s.appUpdaterCancelDownloadBtn}</span>
                          </button>
                        )}

                        {appUpdate?.status === "error" && appUpdate.update_available && (
                          <button
                            type="button"
                            id="btn-retry-app-update"
                            className="btn"
                            disabled={appUpdateBusy}
                            onClick={() => void handleStartUpdateDownload(true)}
                          >
                            <IconRefresh />
                            <span>{s.appUpdaterRetryBtn}</span>
                          </button>
                        )}

                        {appUpdate?.status === "verified_staged" && (
                          <button
                            type="button"
                            id="btn-apply-app-update"
                            className="btn btn-cta"
                            disabled={appUpdateBusy}
                            onClick={() => {
                              if (sum.active > 0) {
                                setUpdateDialogMode("waiting_for_downloads");
                                setUpdateDialogOpen(true);
                                return;
                              }
                              setAppUpdateBusy(true);
                              void invoke<AppUpdateStatus>("apply_staged_app_update", { forceRestart: false })
                                .then((res) => setAppUpdate(res))
                                .catch((err) => pushToast("err", extractError(err)))
                                .finally(() => setAppUpdateBusy(false));
                            }}
                          >
                            <IconCheck />
                            <span>{s.appUpdaterApplyRestartBtn}</span>
                          </button>
                        )}
                      </div>

                      <div className="option-list">
                        <OptionRow
                          id="chk-auto-app-update"
                          label={s.appUpdaterAutoCheckLabel}
                          checked={settings?.auto_check_app_updates ?? true}
                          onChange={(next) => savePatch({ auto_check_app_updates: next })}
                        />
                        <OptionRow
                          id="chk-skip-metered-update"
                          label={s.appUpdaterSkipMeteredLabel}
                          checked={settings?.skip_update_download_on_metered ?? true}
                          onChange={(next) => savePatch({ skip_update_download_on_metered: next })}
                        />
                      </div>
                    </div>
                  </section>

                  <section className="card stack" id="settings-data">
                    <h2 className="card-title"><IconBackup /><span>{s.groupData}</span></h2>
                    <div className="card-section">
                      <div className="field">
                        <label htmlFor="backup-path-input">{s.backupPathLabel}</label>
                        <div className="input-row">
                          <input id="backup-path-input" type="text" className="mono" value={backupPath} onChange={(e) => setBackupPath(e.target.value)} placeholder="reelfinch_backup.zip" />
                          <button type="button" id="btn-export-backup" className="btn" onClick={() => void runAction(async () => {
                            let target = backupPath.trim();
                            if (!target) {
                              const picked = await invoke<string | null>("pick_backup_file", { saveMode: true });
                              if (!picked) return;
                              target = picked;
                              setBackupPath(picked);
                            }
                            const res = await invoke<BackupExportResult>("export_backup_zip", { outPath: target });
                            pushToast("ok", `${s.backupExported} (${res.history_count}/${res.archive_count})`);
                          })}>
                            <IconBackup /><span>{s.btnExportBackup}</span>
                          </button>
                          <button type="button" id="btn-import-backup" className="btn" onClick={() => void runAction(async () => {
                            let target = backupPath.trim();
                            if (!target) {
                              const picked = await invoke<string | null>("pick_backup_file", { saveMode: false });
                              if (!picked) return;
                              target = picked;
                              setBackupPath(picked);
                            }
                            const res = await invoke<BackupImportResult>("import_backup_zip", { inPath: target });
                            const [freshSettings, freshTheme, freshQueue] = await Promise.all([
                              invoke<AppSettings>("get_settings"),
                              invoke<ThemeState>("get_theme_state"),
                              invoke<QueueSnapshot>("get_queue_snapshot"),
                            ]);
                            applySettings(freshSettings);
                            setDestDir(freshSettings.default_dir);
                            setSystemPrefersDark(freshTheme.system_prefers_dark);
                            setQueue(freshQueue);
                            await Promise.all([
                              refreshDataPanel(),
                              refreshLibrary(libSearch, libFilter),
                              refreshAutomation(),
                            ]);
                            pushToast("ok", `${s.backupImported} (${res.format})`);
                          })}>
                            <span>{s.btnImportBackup}</span>
                          </button>
                        </div>
                      </div>
                    </div>

                    <div className="card-section" id="settings-import-batch">
                      <div className="settings-row-split">
                        <div className="stack-sm">
                          <h3 className="section-title">{s.settingsImportBatchTitle}</h3>
                          <p className="settings-hint">{s.settingsImportBatchHint}</p>
                        </div>
                        <button
                          type="button"
                          id="btn-settings-import-batch"
                          className="btn"
                          onClick={() => void handleImportBatchFile()}
                        >
                          <IconFileImport />
                          <span>{s.btnImportBatchTxt}</span>
                        </button>
                      </div>
                    </div>

                    <div className="card-section" id="settings-archive">
                      <div className="settings-row-split">
                        <h3 className="card-title section-title">
                          <IconArchive /><span>{s.archiveTitle} (<span className="num">{archiveInfo.count}</span>)</span>
                        </h3>
                        {archiveInfo.count > 0 && (
                          <button type="button" id="btn-clear-archive" className="btn btn-danger" onClick={() => void runAction(async () => {
                            await invoke("clear_archive");
                            await refreshDataPanel();
                          })}>
                            <IconTrash /><span>{s.btnClearArchive}</span>
                          </button>
                        )}
                      </div>
                      {archiveInfo.entries.length === 0 ? (
                        <span style={{ fontSize: 12, color: "var(--text-secondary)" }}>{s.archiveEmpty}</span>
                      ) : (
                        <div className="archive-list">
                          {archiveInfo.entries.slice(0, 100).map((entry) => (
                            <div className="archive-item" key={entry}>
                              <span className="mono selectable">{entry}</span>
                              <button type="button" className="btn" style={{ minHeight: 44 }} onClick={() => void runAction(async () => {
                                await invoke("remove_archive_entry", { entry });
                                await refreshDataPanel();
                              })}>
                                {s.btnDeleteShort}
                              </button>
                            </div>
                          ))}
                        </div>
                      )}
                    </div>

                    <details className="card-section disclosure" id="settings-troubleshooting">
                      <summary>
                        <span className="accordion-chevron"><IconChevron /></span>
                        <span>{s.troubleshootingTitle}</span>
                      </summary>
                      <div className="stack">
                        <div className="settings-row-split">
                          <h3 className="section-title">{s.errorLogTitle}</h3>
                          <button type="button" id="btn-refresh-log" className="btn" onClick={() => void refreshDataPanel()}>
                            <IconRefresh /><span>{s.btnRefreshLog}</span>
                          </button>
                        </div>
                        {errorLogTail.trim() ? <pre className="log-box selectable">{errorLogTail}</pre> : <p className="settings-hint">{s.logEmpty}</p>}
                        {engine && (
                          <>
                            <h3 className="section-title">{s.engineTitle}</h3>
                            <div className="engine-grid">
                              <div className="engine-tile">
                                <span>{s.dataDirLabel}</span>
                                <span className="mono selectable">{engine.data_dir}</span>
                              </div>
                              <div className="engine-tile">
                                <span>{s.webview2Label}</span>
                                <span className={`mono ${engine.webview2_version ? "ok-text" : "err-text"}`}>{engine.webview2_version ?? s.toolMissing}</span>
                              </div>
                              <div className="engine-tile">
                                <span>yt-dlp</span>
                                <span className={`mono ${engine.yt_dlp.present ? "ok-text" : "err-text"}`}>{engine.yt_dlp.present ? engine.yt_dlp.version ?? s.toolAvailable : s.toolMissing}</span>
                              </div>
                              <div className="engine-tile">
                                <span>ffmpeg / ffprobe</span>
                                <span className={`mono ${engine.ffmpeg.present && engine.ffprobe.present ? "ok-text" : "err-text"}`}>{engine.ffmpeg.present && engine.ffprobe.present ? s.toolAvailable : s.toolMissing}</span>
                              </div>
                              <div className="engine-tile">
                                <span>{s.quickjsLabel}</span>
                                <span className={`mono ${engine.quickjs_recognized ? "ok-text" : "err-text"}`}>{engine.quickjs_recognized ? s.quickjsOk : s.quickjsFail}</span>
                              </div>
                            </div>
                          </>
                        )}
                        <h3 className="section-title">{s.groupBridge}</h3>
                        <div className="engine-grid" id="diag-bridge-stats">
                          <div className="engine-tile">
                            <span>{s.bridgeEndpointLabel}</span>
                            <span className="mono num selectable" id="bridge-endpoint-val">
                              {bridgeStatus?.running ? `http://${bridgeStatus.host}:${bridgeStatus.port}` : s.unitUnknown}
                            </span>
                          </div>
                          <div className="engine-tile">
                            <span>{s.bridgeRequestsLabel}</span>
                            <span className="mono num" id="bridge-requests-val">
                              {bridgeStatus ? `${bridgeStatus.requests_accepted} / ${bridgeStatus.requests_rejected}` : "0 / 0"}
                            </span>
                          </div>
                        </div>
                        <h3 className="section-title">{s.appUpdaterSecuritySectionTitle}</h3>
                        <p className="settings-hint" id="app-update-authenticode-note">
                          {s.appUpdaterMinisignHint} {s.appUpdaterAuthenticodeNote}
                        </p>
                      </div>
                    </details>

                    <div className="card-section" id="about-reelfinch-card" aria-label={s.aboutTitle}>
                      <div className="settings-row-split">
                        <div style={{ display: "flex", alignItems: "center", gap: 14 }}>
                          <FinchMark size={44} />
                          <div className="stack-sm">
                            <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                              <h2 className="card-title" style={{ margin: 0 }}>{s.aboutTitle}</h2>
                              <span className="badge num mono">v{aboutInfo?.version ?? "1.1.0"}</span>
                              <span className="badge ok mono">{aboutInfo?.license ?? "GPL-3.0-only"}</span>
                            </div>
                            <span className="settings-hint">{s.aboutCopyrightText}</span>
                          </div>
                        </div>
                        <div className="actions-row" style={{ gap: 8 }}>
                          <button
                            type="button"
                            id="btn-about-telegram"
                            className="btn"
                            onClick={() => void runAction(() => invoke("open_external_url", { url: aboutInfo?.telegram_url ?? "https://t.me/ApkBlitz" }))}
                          >
                            <IconSend size={15} /><span>{s.aboutTelegramBtn}</span><IconExternal size={13} />
                          </button>
                          {aboutInfo?.repo_url && (
                            <button
                              type="button"
                              id="btn-about-github"
                              className="btn"
                              onClick={() => void runAction(() => invoke("open_external_url", { url: aboutInfo.repo_url }))}
                            >
                              <IconStar size={15} /><span>{s.aboutGitHubBtn}</span><IconExternal size={13} />
                            </button>
                          )}
                        </div>
                      </div>
                      <p className="settings-hint" style={{ margin: 0 }}>{s.aboutAttributionNote}</p>
                      <div className="engine-grid">
                        <div className="engine-tile">
                          <span>{s.aboutVerifiedCountLabel}</span>
                          <span className="mono num">{aboutInfo?.completed_downloads_count ?? 0}</span>
                        </div>
                      </div>
                    </div>
                  </section>
                </>
              )}
            </div>
          </>
        )}
      </main>

      {/* Accessible Conflict Modal (Ask Policy) */}
      {activeConflict && (
        <div className="modal-backdrop" role="dialog" aria-modal="true" aria-labelledby="conflict-modal-title">
          <div className="modal-dialog" ref={modalRef} id="conflict-modal">
            <h2 id="conflict-modal-title">{s.conflictModalTitle}</h2>
            <p>{renderFilename(activeConflict.title)}</p>
            <div className="card-subtle stack-sm">
              <span style={{ fontSize: 12, color: "var(--text-secondary)" }}>{s.conflictExisting}</span>
              <span className="mono path-line selectable">{activeConflict.existing_path}</span>
              <span style={{ fontSize: 12, color: "var(--text-secondary)" }}>{s.conflictSuggested}</span>
              <span className="mono path-line selectable">{activeConflict.suggested_path}</span>
            </div>
            <label className="checkbox-hit">
              <input
                id="chk-conflict-all"
                type="checkbox"
                checked={applyConflictAll}
                onChange={(e) => setApplyConflictAll(e.target.checked)}
              />
              <span>{s.conflictApplyAll}</span>
            </label>
            <div className="actions-row" style={{ justifyContent: "flex-end" }}>
              <button
                type="button"
                id="btn-conflict-skip"
                className="btn"
                onClick={() => void runAction(async () => {
                  await invoke("resolve_conflict", { taskId: activeConflict.task_id, decision: "skip", applyToRemaining: applyConflictAll });
                  setApplyConflictAll(false);
                })}
              >
                {s.conflictBtnSkip}
              </button>
              <button
                type="button"
                id="btn-conflict-overwrite"
                className="btn btn-warning"
                onClick={() => void runAction(async () => {
                  await invoke("resolve_conflict", { taskId: activeConflict.task_id, decision: "overwrite", applyToRemaining: applyConflictAll });
                  setApplyConflictAll(false);
                })}
              >
                {s.conflictBtnOverwrite}
              </button>
              <button
                type="button"
                id="btn-conflict-rename"
                className="btn btn-cta"
                onClick={() => void runAction(async () => {
                  await invoke("resolve_conflict", { taskId: activeConflict.task_id, decision: "rename", applyToRemaining: applyConflictAll });
                  setApplyConflictAll(false);
                })}
              >
                {s.conflictBtnRename}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Accessible Delete File Confirmation Modal */}
      {deleteTarget && (
        <div className="modal-backdrop" role="dialog" aria-modal="true" aria-labelledby="delete-modal-title">
          <div className="modal-dialog" ref={modalRef} id="delete-modal">
            <h2 id="delete-modal-title">{s.deleteModalTitle}</h2>
            <p>{s.deleteModalBody}</p>
            <div className="card-subtle mono path-line selectable">{deleteTarget.filepath}</div>
            <div className="actions-row" style={{ justifyContent: "flex-end" }}>
              <button type="button" id="btn-delete-cancel" className="btn" onClick={() => setDeleteTarget(null)}>
                {s.deleteModalCancel}
              </button>
              <button
                type="button"
                id="btn-delete-confirm"
                className="btn btn-danger-solid"
                onClick={() => void runAction(async () => {
                  await invoke("delete_history_file_from_disk", { entryId: deleteTarget.entry_id, removeRecord: true });
                  setDeleteTarget(null);
                  await refreshLibrary(libSearch, libFilter);
                })}
              >
                <IconTrash /><span>{s.deleteModalConfirm}</span>
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Duplicate Task Guard Modal */}
      {duplicatePrompt && (
        <div className="modal-backdrop" role="dialog" aria-modal="true" aria-labelledby="dup-modal-title">
          <div className="modal-dialog" ref={modalRef} id="duplicate-modal">
            <h2 id="dup-modal-title">{s.duplicateWarningTitle}</h2>
            <p>{duplicatePrompt.message}</p>
            <div className="actions-row" style={{ justifyContent: "flex-end" }}>
              <button type="button" id="btn-dup-cancel" className="btn" onClick={() => setDuplicatePrompt(null)}>
                {s.duplicateCancel}
              </button>
              <button
                type="button"
                id="btn-dup-add-anyway"
                className="btn btn-cta"
                onClick={() => void duplicatePrompt.retryFn()}
              >
                {s.duplicateAddAnyway}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Playlist / Channel Picker Modal */}
      {playlistModal && (
        <PlaylistPickerModal
          s={s}
          playlist={playlistModal}
          createSubfolderDefault={createSubfolderDraft}
          numberFilesDefault={numberFilesDraft}
          modalRef={modalRef}
          onClose={() => setPlaylistModal(null)}
          onConfirm={({ selectedIndices, createSubfolder, numberFiles }) => {
            const chosen = playlistModal.entries.filter((e) => selectedIndices.includes(e.index));
            if (chosen.length === 0) return;
            void runAction(async () => {
              await invoke<TaskRecord>("enqueue_batch_group", {
                title: playlistModal.title,
                urls: chosen.map((e) => e.url),
                format,
                destDir: destDir.trim(),
                conflictPolicy,
                useArchive,
                qualityOverride: format === "mp4" ? selectedQuality : null,
                options: buildCurrentOptions(),
                subfolder: createSubfolder ? playlistModal.title : null,
                numberFiles,
                itemTitles: chosen.map((e) => e.title),
              });
              setPlaylistModal(null);
              setUrlInput("");
              setPreview(null);
              setView("queue");
            });
          }}
        />
      )}

      {isDragOver && (
        <div
          id="rf09-drop-overlay"
          style={{
            position: "fixed",
            inset: 16,
            zIndex: 9999,
            borderRadius: 16,
            border: "2px dashed #FF812D",
            background: "rgba(21,21,21,0.88)",
            display: "flex",
            flexDirection: "column",
            alignItems: "center",
            justifyContent: "center",
            gap: 8,
            pointerEvents: "none",
          }}
        >
          <strong style={{ fontSize: 18, color: "#FF812D" }}>{s.rf09DropOverlayTitle}</strong>
          <span style={{ fontSize: 13, color: "#F3F0EC", opacity: 0.85 }}>{s.rf09DropOverlayHint}</span>
        </div>
      )}

      {/* Power Action Countdown Modal */}
      {powerCountdown?.active && (
        <PowerCountdownModal
          s={s}
          countdown={powerCountdown}
          modalRef={modalRef}
          onCancel={() => {
            void invoke("cancel_power_countdown");
            setPowerCountdown(null);
          }}
          onExecuteNow={() => {
            void invoke("execute_power_countdown_now");
            setPowerCountdown(null);
          }}
        />
      )}

      {/* App Update Modal (available / metered confirm / progress / waiting / rollback notice) */}
      {updateDialogOpen && !otherModalOpen && appUpdate && (
        <UpdateDialog
          s={s}
          lang={lang}
          status={appUpdate}
          mode={updateDialogMode}
          activeDownloadsCount={sum.active}
          sizeLabel={formatBytes(appUpdate.artifact_size_bytes ?? null, "--")}
          downloadedLabel={formatBytes(appUpdate.progress?.bytes_downloaded ?? 0, "0 B")}
          totalLabel={formatBytes(appUpdate.progress?.total_bytes ?? appUpdate.artifact_size_bytes ?? null, "--")}
          modalRef={modalRef}
          onUpdateNow={() => {
            if ((settings?.skip_update_download_on_metered ?? true) && appUpdate.metered_connection) {
              setUpdateDialogMode("metered_confirm");
              return;
            }
            void handleStartUpdateDownload(false);
          }}
          onConfirmMetered={() => void handleStartUpdateDownload(true)}
          onRemindLater={handleSnoozeUpdate}
          onContinueInBackground={() => setUpdateDialogOpen(false)}
          onCancelProgress={() => {
            void invoke("cancel_app_update_download").catch(() => {});
            setUpdateDialogOpen(false);
          }}
          onRestartNow={() => {
            setAppUpdateBusy(true);
            void invoke<AppUpdateStatus>("apply_staged_app_update", { forceRestart: true })
              .then((res) => setAppUpdate(res))
              .catch((err) => {
                setUpdateDialogMode("error");
                pushToast("err", extractError(err));
              })
              .finally(() => setAppUpdateBusy(false));
          }}
          onWaitDownloads={() => setUpdateDialogOpen(false)}
          onDismissNotice={() => {
            setUpdateDialogOpen(false);
            void invoke("dismiss_rollback_notice").catch(() => {});
          }}
        />
      )}

      {/* Offline What's New Modal */}
      {whatsNewOpen && !otherModalOpen && !updateDialogOpen && whatsNewPayload && (
        <WhatsNewDialog
          s={s}
          lang={lang}
          payload={whatsNewPayload}
          modalRef={modalRef}
          onClose={handleCloseWhatsNew}
        />
      )}

      {/* Toast Stack (aria-live polite, pauses on hover/focus) */}
      {toasts.length > 0 && (
        <div
          className="toast-container"
          aria-live="polite"
          onMouseEnter={() => setToastPaused(true)}
          onMouseLeave={() => setToastPaused(false)}
          onFocusCapture={() => setToastPaused(true)}
          onBlurCapture={(e) => {
            if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
              setToastPaused(false);
            }
          }}
        >
          {toasts.map((t) => (
            <div key={t.id} className={`toast ${t.kind}`} role="status">
              {t.kind === "ok" ? <IconCheck /> : t.kind === "warn" || t.kind === "err" ? <IconAlert /> : <IconInfo />}
              <span className="toast-msg">{t.text}</span>
              <button
                type="button"
                className="btn btn-icon"
                aria-label={s.closeLabel}
                onClick={() => setToasts((prev) => prev.filter((x) => x.id !== t.id))}
              >
                <IconClose size={14} />
              </button>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
