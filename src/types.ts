export type Language = "ar" | "en";

export type ThemeMode = "system" | "dark" | "light";

export type DownloadFormat = "mp4" | "mp3";

export type ConflictPolicy = "rename" | "skip" | "overwrite" | "ask";

export type PostQueueAction = "none" | "exit" | "sleep" | "shutdown";

export type SubsMode = "off" | "embed" | "srt";

export type SponsorBlockMode = "off" | "mark" | "remove";

export interface DownloadOptions {
  audio_format_id?: string | null;
  audio_lang?: string | null;
  subs_mode: SubsMode;
  subs_langs: string[];
  subs_auto: boolean;
  trim_start_secs?: number | null;
  trim_end_secs?: number | null;
  chapter_index?: number | null;
  chapter_title?: string | null;
  output_prefix?: string | null;
  filename_template?: string | null;
  sponsorblock_mode: SponsorBlockMode;
  sponsorblock_categories: string[];
  embed_metadata: boolean;
  embed_chapters: boolean;
  embed_thumbnail: boolean;
}

export type TaskStatus =
  | "queued"
  | "extracting"
  | "downloading"
  | "processing"
  | "verifying"
  | "finished"
  | "partial_failure"
  | "skipped"
  | "skipped_archive"
  | "paused"
  | "cancelled"
  | "error";

export interface QueueSummary {
  total_leaf: number;
  active: number;
  queued: number;
  paused: number;
  succeeded: number;
  skipped: number;
  failed: number;
  cancelled: number;
}

export interface TaskRecord {
  task_id: number;
  attempt_id: string;
  title: string;
  url: string;
  format: DownloadFormat;
  dest_dir: string;
  status: TaskStatus;
  percent: number;
  downloaded_bytes: number;
  total_bytes: number | null;
  speed_bps: number | null;
  eta_secs: number | null;
  filepath: string | null;
  file_size_bytes: number | null;
  error_detail: string | null;
  parent_task_id: number | null;
  is_parent: boolean;
  child_summary: QueueSummary | null;
  use_archive: boolean;
  conflict_policy: ConflictPolicy;
  quality_override?: string | null;
  options?: DownloadOptions;
  duplicate_key?: string | null;
  updated_at_ms: number;
}

export interface HistoryEntry {
  entry_id: string;
  task_id: number;
  attempt_id: string;
  title: string;
  url: string;
  format: DownloadFormat;
  dest_dir: string;
  filepath: string;
  file_size_bytes: number;
  completed_at: string;
  sidecar_paths?: string[];
}

export interface LibraryItem extends HistoryEntry {
  file_exists: boolean;
}

export interface NotificationBanner {
  kind: "success" | "error" | "warning" | "info";
  code: string;
  detail: string;
  summary: QueueSummary | null;
}

export interface ConflictPrompt {
  task_id: number;
  title: string;
  existing_path: string;
  suggested_path: string;
}

export interface PowerActionStatus {
  action: PostQueueAction;
  executed: boolean;
  skipped_reason: string | null;
  detail: string;
}

export interface QueueSnapshot {
  tasks: TaskRecord[];
  overall_percent: number;
  summary: QueueSummary;
  active_count: number;
  verified_finished_count: number;
  error_count: number;
  notification_banner: NotificationBanner | null;
  power_action_status: PowerActionStatus | null;
  pending_conflicts: ConflictPrompt[];
}

export interface AppSettings {
  version: number;
  language: Language;
  default_dir: string;
  default_quality: string;
  conflict_policy: ConflictPolicy;
  concurrent_downloads: number;
  rate_limit_kbps: number;
  auto_clean_temp: boolean;
  proxy_configured: boolean;
  proxy_warning: string | null;
  socket_timeout: number;
  retries_count: number;
  filename_template: string;
  theme_mode: ThemeMode;
  dark_true_black: boolean;
  light_pure_white: boolean;
  reduced_motion: boolean;
  pinned_folders: string[];
  recent_folders: string[];
  use_download_archive: boolean;
  post_queue_action: PostQueueAction;
  allow_power_action_on_failure: boolean;
  smart_download_enabled: boolean;
  preferred_audio_lang: string;
  preferred_sub_langs: string;
  preferred_subs_mode: SubsMode;
  preferred_subs_auto: boolean;
  sponsorblock_mode: SponsorBlockMode;
  sponsorblock_categories: string[];
  embed_metadata: boolean;
  embed_chapters: boolean;
  embed_thumbnail: boolean;
  create_playlist_subfolder: boolean;
  number_playlist_files: boolean;
  minimize_to_tray: boolean;
  start_with_windows: boolean;
  auto_check_app_updates: boolean;
  skip_update_download_on_metered: boolean;
  clipboard_watch_enabled?: boolean;
  clipboard_quiet_mode?: boolean;
  taskbar_numeric_overlay_enabled?: boolean;
  notifications_enabled?: boolean;
  notification_privacy_mode?: boolean;
  global_hotkey_enabled?: boolean;
  global_hotkey_chord?: string;
  jump_list_enabled?: boolean;
  pinned_taskbar_task_id?: number | null;
  completed_downloads_count?: number;
  community_prompt_dismissed?: boolean;
  extension_enabled?: boolean;
  portable_native_host_connected?: boolean;
  last_extension_dir?: string | null;
}

export interface AboutInfo {
  app_name: string;
  version: string;
  license: string;
  copyright: string;
  telegram_url: string;
  repo_url: string | null;
  completed_downloads_count: number;
  community_prompt_dismissed: boolean;
  show_community_prompt: boolean;
  prompt_threshold: number;
}

export interface ThemeState {
  system_prefers_dark: boolean;
  resolved_dark: boolean;
}

export interface MediaQualityOption {
  id: string;
  label: string;
  height: number | null;
  ext: string;
  filesize_approx: number | null;
  is_audio_only: boolean;
}

export interface AudioTrackOption {
  format_id: string;
  language: string;
  label: string;
  abr: number | null;
  acodec: string | null;
  is_default: boolean;
}

export interface SubtitleTrackOption {
  language: string;
  label: string;
  is_auto: boolean;
}

export interface ChapterInfo {
  index: number;
  title: string;
  start_time: number;
  end_time: number;
}

export interface MediaPreview {
  request_id: number;
  url: string;
  title: string;
  uploader: string | null;
  duration_secs: number | null;
  thumbnail_url: string | null;
  is_live: boolean;
  is_playlist: boolean;
  is_video_in_playlist: boolean;
  playlist_count: number | null;
  playlist_title: string | null;
  is_audio_only: boolean;
  available_qualities: MediaQualityOption[];
  audio_tracks: AudioTrackOption[];
  subtitle_tracks: SubtitleTrackOption[];
  chapters: ChapterInfo[];
  preferred_quality_available: boolean;
  effective_quality: string;
  fallback_notice: string | null;
  preferred_audio_available: boolean;
  preferred_audio_fallback_notice: string | null;
  preferred_subs_missing: string[];
}

export interface SearchResultItem {
  id: string;
  title: string;
  url: string;
  channel: string | null;
  duration_secs: number | null;
  video_count: number | null;
  thumbnail_url: string | null;
  is_channel: boolean;
}

export interface SearchResponse {
  request_id: number;
  query: string;
  scope: "videos" | "channels";
  items: SearchResultItem[];
  provider_mode: string;
}

export interface PlaylistEntryItem {
  index: number;
  title: string;
  url: string;
  duration_secs: number | null;
}

export interface PlaylistInfo {
  title: string;
  is_channel: boolean;
  entries: PlaylistEntryItem[];
}

export interface DuplicateCheckResult {
  duplicate_key: string;
  is_duplicate: boolean;
  match_source: string | null;
  existing_title: string | null;
}

export interface EngineToolInfo {
  present: boolean;
  path: string | null;
  version: string | null;
}

export interface EngineStatus {
  data_dir: string;
  webview2_version: string | null;
  yt_dlp: EngineToolInfo;
  ffmpeg: EngineToolInfo;
  ffprobe: EngineToolInfo;
  quickjs: EngineToolInfo;
  quickjs_recognized: boolean;
}

export interface ArchiveInfo {
  count: number;
  entries: string[];
}

export interface BackupExportResult {
  path: string;
  format: string;
  history_count: number;
  archive_count: number;
  proxy_stripped: boolean;
}

export interface BackupImportResult {
  format: string;
  settings_restored: boolean;
  history_count: number;
  archive_count: number;
}

export interface AppErrorPayload {
  code: string;
  message: string;
}

// ---------- RF05 Automation, Tray, Bridge, Windows Integration & Engine Updater Types ----------

export interface ChannelSubscription {
  id: string;
  url: string;
  title: string;
  interval_mins: number;
  quality: string;
  format: DownloadFormat;
  dest_dir: string;
  enabled: boolean;
  seen_ids: string[];
  baseline_count: number;
  new_enqueued_total: number;
  created_at_ms: number;
  last_checked_at_ms: number | null;
  next_check_at_ms: number | null;
  last_error: string | null;
}

export interface ChannelCheckResult {
  subscription_id: string;
  checked_entries: number;
  new_enqueued: number;
  failed_entries?: number;
  skipped_existing: number;
  error: string | null;
}

export type ScheduleRecurrence = "once" | "daily" | "weekly";

export interface ScheduledDownload {
  id: string;
  url: string;
  title: string;
  run_at_iso: string;
  next_run_at_ms: number;
  recurrence: ScheduleRecurrence;
  format: DownloadFormat;
  quality: string;
  dest_dir: string;
  enabled: boolean;
  cancelled: boolean;
  last_executed_slot: string | null;
  executed_slots: string[];
  dismissed_slots: string[];
  last_run_at_ms: number | null;
  last_run_status: string | null;
  last_error: string | null;
  created_at_ms: number;
}

export interface MissedScheduleItem {
  schedule_id: string;
  title: string;
  url: string;
  slot_key: string;
  scheduled_for_ms: number;
  scheduled_for_iso: string;
  format: DownloadFormat;
  quality: string;
  dest_dir: string;
}

export interface TrayLifecycleStatus {
  in_tray: boolean;
  window_visible: boolean;
  has_active_downloads: boolean;
  has_enabled_subscriptions: boolean;
  has_enabled_schedules: boolean;
  minimize_to_tray: boolean;
  clean_full_exit_at_ms: number | null;
}

export interface BridgeStatus {
  running: boolean;
  host: string;
  port: number;
  token_preview: string;
  requests_accepted: number;
  requests_rejected: number;
}

export interface WindowsIntegrationStatus {
  start_with_windows: boolean;
  startup_registry_present: boolean;
  reelfinch_protocol_registered: boolean;
  byload_protocol_registered: boolean;
  registry_base_override: boolean;
}

export interface InboundHandoffEvent {
  kind: "url" | "batch_file";
  url: string | null;
  mode: string | null;
  quality: string | null;
  urls: string[];
  source: string;
}

export interface PowerCountdownState {
  active: boolean;
  action: PostQueueAction;
  seconds_remaining: number;
  total_seconds: number;
  summary: QueueSummary;
}

export interface EngineUpdateState {
  status: string;
  current_version: string | null;
  latest_version: string | null;
  active_ytdlp_path: string | null;
  bundled_ytdlp_path: string | null;
  pending_version: string | null;
  pending_staged_path: string | null;
  pending_sha256: string | null;
  last_checked_at_ms: number | null;
  last_message: string | null;
  rolled_back_from: string | null;
  download_url: string | null;
  checksums_url: string | null;
}

// ---------- RF06 Portable Mode & Signed App Updater Types ----------

export interface RuntimeModeInfo {
  is_portable: boolean;
  package_kind: "portable" | "installer";
  app_version: string;
  data_dir: string;
  webview2_dir: string | null;
  downloads_dir: string;
}

export interface AppUpdateProgress {
  bytes_downloaded: number;
  total_bytes: number | null;
  percent: number;
}

export interface WhatsNewPayload {
  version: string;
  notes_en: string[];
  notes_ar: string[];
}

export interface AppUpdateStatus {
  current_version: string;
  package_kind: "portable" | "installer";
  selected_package_kind?: "core" | "installer" | "portable" | string | null;
  fallback_reason?: string | null;
  update_stage?: string | null;
  arch?: string;
  status: string;
  latest_version: string | null;
  update_available: boolean;
  artifact_size_bytes?: number | null;
  notes?: string | null;
  notes_ar?: string | null;
  notes_en?: string | null;
  staged_path: string | null;
  staged_sha256?: string | null;
  staged_signature?: string | null;
  manifest_url: string | null;
  download_url?: string | null;
  progress?: AppUpdateProgress | null;
  last_checked_at_ms?: number | null;
  next_check_backoff_secs?: number | null;
  consecutive_failures?: number;
  metered_connection?: boolean;
  active_work_deferred?: boolean;
  deferred_version?: string | null;
  snoozed_until_ms?: number | null;
  is_snoozed?: boolean;
  should_auto_prompt?: boolean;
  rollback_restored_version?: string | null;
  whats_new_version?: string | null;
  whats_new_deferred?: boolean;
  just_updated_to?: string | null;
  test_overrides_active?: boolean;
  last_message: string | null;
  error_code: string | null;
}

// ---------- RF09 Companion Pairing, Clipboard Prompt, Hotkey & Taskbar Types ----------

export interface DetectedBrowserInfo {
  id: string;
  name: string;
  exe_path: string;
  extensions_url: string;
}

export interface OpenBrowserExtResult {
  opened: boolean;
  browser_opened: boolean;
  explorer_opened: boolean;
  explorer_launch_requested: boolean;
  browser_launch_requested: boolean;
  browser_focus_confirmed: boolean;
  url: string;
  browser_name: string;
  folder_path: string | null;
  browser_error: string | null;
  explorer_error: string | null;
}

export interface NativeHostBrowserReg {
  browser: string;
  registered: boolean;
  target_manifest: string | null;
  target_exists: boolean;
  target_is_portable: boolean;
  points_to_current: boolean;
}

export interface NativeHostStatus {
  host_name: string;
  manifest_path: string;
  manifest_exists: boolean;
  host_exe_exists: boolean;
  connected_to_current: boolean;
  any_working_other: boolean;
  other_mode: string | null;
  browsers: NativeHostBrowserReg[];
}

export interface ExtensionConnectionStatus {
  enabled: boolean;
  connected: boolean;
  last_contact_ms: number | null;
  browser: string | null;
  legacy_detected: boolean;
  is_portable: boolean;
  portable_connected_opt_in: boolean;
  native_host: NativeHostStatus;
  bridge_running: boolean;
  bridge_port: number;
}

export interface PairedClientInfo {
  client_id: string;
  browser_label: string;
  paired_at_ms: number;
  last_seen_ms: number | null;
}

export interface PairingChallengeInfo {
  challenge_id: string;
  browser_label: string;
  code: string;
  expires_at_ms: number;
  approved: boolean;
}

export interface PairingStatePayload {
  clients: PairedClientInfo[];
  pending: PairingChallengeInfo[];
}

export interface ClipboardPromptEvent {
  video_id: string;
  canonical_url: string;
  detected_at_ms: number;
}

export interface HotkeyStatus {
  enabled: boolean;
  registered: boolean;
  chord: string;
  conflict_error: string | null;
}

export interface IntakeReceipt {
  status: "enqueued" | "opened_preview" | "duplicate" | "rejected" | "launch_requested";
  task_id: number | null;
  existing_task_id: number | null;
  canonical_url: string;
  effective_scope: string;
  duplicate_key: string;
  error_code: string | null;
  message: string;
  source: string;
}

export interface TaskbarStatusPayload {
  state: {
    mode: string;
    percent: number | null;
    overlay_digit: number | null;
    title: string;
    description: string;
    tracked_task_id: number | null;
    active_count: number;
    is_pinned: boolean;
  } | null;
  rebind_count: number;
}

export interface TrayPopoverTask {
  task_id: number;
  display_title: string;
  status: "downloading" | "merging" | "extracting" | "queued" | "paused" | string;
  percent: number | null;
  can_pause: boolean;
  can_resume: boolean;
}

export interface TrayPopoverSnapshot {
  version: string;
  language: Language;
  resolved_dark: boolean;
  pure_variant: boolean;
  reduced_motion: boolean;
  tasks: TrayPopoverTask[];
  extra_tasks_count: number;
  can_pause_all: boolean;
  can_resume_all: boolean;
  has_enabled_channels: boolean;
  channels_checking: boolean;
}

export type TrayPopoverAction =
  | { kind: "paste_and_preview" }
  | { kind: "check_for_updates" }
  | { kind: "pause_all" }
  | { kind: "resume_all" }
  | { kind: "open_downloads_folder" }
  | { kind: "check_channels_now" }
  | { kind: "open_app" }
  | { kind: "full_exit" }
  | { kind: "pause_task"; task_id: number }
  | { kind: "resume_task"; task_id: number };
