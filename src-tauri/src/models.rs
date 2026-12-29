use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Ar,
    En,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum DownloadFormat {
    #[default]
    Mp4,
    Mp3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ConflictPolicy {
    #[default]
    Rename,
    Skip,
    Overwrite,
    Ask,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PostQueueAction {
    #[default]
    None,
    Exit,
    Sleep,
    Shutdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Queued,
    Extracting,
    Downloading,
    Processing,
    Verifying,
    Finished,
    PartialFailure,
    Skipped,
    SkippedArchive,
    Paused,
    Cancelled,
    Error,
}

impl TaskStatus {
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Finished
                | Self::PartialFailure
                | Self::Skipped
                | Self::SkippedArchive
                | Self::Cancelled
                | Self::Error
        )
    }

    pub fn is_active(self) -> bool {
        matches!(
            self,
            Self::Extracting | Self::Downloading | Self::Processing | Self::Verifying
        )
    }

    pub fn is_queued_or_active(self) -> bool {
        matches!(
            self,
            Self::Queued
                | Self::Extracting
                | Self::Downloading
                | Self::Processing
                | Self::Verifying
        )
    }

    pub fn is_skipped(self) -> bool {
        matches!(self, Self::Skipped | Self::SkippedArchive)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct QueueSummary {
    pub total_leaf: usize,
    pub active: usize,
    pub queued: usize,
    pub paused: usize,
    pub succeeded: usize,
    pub skipped: usize,
    pub failed: usize,
    pub cancelled: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SubsMode {
    #[default]
    Off,
    Embed,
    Srt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SponsorBlockMode {
    #[default]
    Off,
    Mark,
    Remove,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct DownloadOptions {
    #[serde(default)]
    pub audio_format_id: Option<String>,
    #[serde(default)]
    pub audio_lang: Option<String>,
    #[serde(default)]
    pub subs_mode: SubsMode,
    #[serde(default)]
    pub subs_langs: Vec<String>,
    #[serde(default)]
    pub subs_auto: bool,
    #[serde(default)]
    pub trim_start_secs: Option<f64>,
    #[serde(default)]
    pub trim_end_secs: Option<f64>,
    #[serde(default)]
    pub chapter_index: Option<u32>,
    #[serde(default)]
    pub chapter_title: Option<String>,
    #[serde(default)]
    pub output_prefix: Option<String>,
    #[serde(default)]
    pub filename_template: Option<String>,
    #[serde(default)]
    pub sponsorblock_mode: SponsorBlockMode,
    #[serde(default)]
    pub sponsorblock_categories: Vec<String>,
    #[serde(default)]
    pub embed_metadata: bool,
    #[serde(default)]
    pub embed_chapters: bool,
    #[serde(default)]
    pub embed_thumbnail: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskRecord {
    pub task_id: u64,
    pub attempt_id: String,
    pub title: String,
    pub url: String,
    pub format: DownloadFormat,
    pub dest_dir: String,
    pub status: TaskStatus,
    pub percent: f64,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub speed_bps: Option<f64>,
    pub eta_secs: Option<f64>,
    pub filepath: Option<String>,
    pub file_size_bytes: Option<u64>,
    pub error_detail: Option<String>,
    pub parent_task_id: Option<u64>,
    #[serde(default)]
    pub is_parent: bool,
    #[serde(default)]
    pub child_summary: Option<QueueSummary>,
    #[serde(default)]
    pub use_archive: bool,
    #[serde(default)]
    pub conflict_policy: ConflictPolicy,
    #[serde(default)]
    pub quality_override: Option<String>,
    #[serde(default)]
    pub options: DownloadOptions,
    #[serde(default)]
    pub duplicate_key: Option<String>,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub entry_id: String,
    pub task_id: u64,
    pub attempt_id: String,
    pub title: String,
    pub url: String,
    pub format: DownloadFormat,
    pub dest_dir: String,
    pub filepath: String,
    pub file_size_bytes: u64,
    pub completed_at: String,
    #[serde(default)]
    pub sidecar_paths: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryItem {
    #[serde(flatten)]
    pub entry: HistoryEntry,
    pub file_exists: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationBanner {
    pub kind: String,
    pub code: String,
    pub detail: String,
    #[serde(default)]
    pub summary: Option<QueueSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConflictPrompt {
    pub task_id: u64,
    pub title: String,
    pub existing_path: String,
    pub suggested_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerActionStatus {
    pub action: PostQueueAction,
    pub executed: bool,
    pub skipped_reason: Option<String>,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueueSnapshot {
    pub tasks: Vec<TaskRecord>,
    pub overall_percent: f64,
    pub summary: QueueSummary,
    pub active_count: usize,
    pub verified_finished_count: usize,
    pub error_count: usize,
    pub notification_banner: Option<NotificationBanner>,
    pub power_action_status: Option<PowerActionStatus>,
    pub pending_conflicts: Vec<ConflictPrompt>,
}

/// On-disk settings schema (version 1). `proxy_url` is stored DPAPI-encrypted as `dpapi:<b64>`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedSettings {
    #[serde(default = "default_settings_version")]
    pub version: u32,
    #[serde(default)]
    pub language: Language,
    #[serde(default)]
    pub default_dir: String,
    #[serde(default = "default_quality")]
    pub default_quality: String,
    #[serde(default)]
    pub conflict_policy: ConflictPolicy,
    #[serde(default = "default_concurrent")]
    pub concurrent_downloads: usize,
    #[serde(default)]
    pub rate_limit_kbps: u32,
    #[serde(default = "default_true")]
    pub auto_clean_temp: bool,
    #[serde(default)]
    pub proxy_url: String,
    #[serde(default = "default_socket_timeout")]
    pub socket_timeout: u32,
    #[serde(default = "default_retries")]
    pub retries_count: u32,
    #[serde(default = "default_filename_template")]
    pub filename_template: String,
    #[serde(default = "default_theme_mode")]
    pub theme_mode: String,
    #[serde(default)]
    pub dark_true_black: bool,
    #[serde(default)]
    pub light_pure_white: bool,
    #[serde(default)]
    pub reduced_motion: bool,
    #[serde(default)]
    pub pinned_folders: Vec<String>,
    #[serde(default)]
    pub recent_folders: Vec<String>,
    #[serde(default)]
    pub use_download_archive: bool,
    #[serde(default)]
    pub post_queue_action: PostQueueAction,
    #[serde(default)]
    pub allow_power_action_on_failure: bool,
    #[serde(default)]
    pub smart_download_enabled: bool,
    #[serde(default)]
    pub preferred_audio_lang: String,
    #[serde(default)]
    pub preferred_sub_langs: String,
    #[serde(default)]
    pub preferred_subs_mode: SubsMode,
    #[serde(default)]
    pub preferred_subs_auto: bool,
    #[serde(default)]
    pub sponsorblock_mode: SponsorBlockMode,
    #[serde(default = "default_sponsorblock_cats")]
    pub sponsorblock_categories: Vec<String>,
    #[serde(default = "default_true")]
    pub embed_metadata: bool,
    #[serde(default = "default_true")]
    pub embed_chapters: bool,
    #[serde(default)]
    pub embed_thumbnail: bool,
    #[serde(default = "default_true")]
    pub create_playlist_subfolder: bool,
    #[serde(default = "default_true")]
    pub number_playlist_files: bool,
    #[serde(default)]
    pub minimize_to_tray: bool,
    #[serde(default)]
    pub start_with_windows: bool,
    #[serde(default = "default_true")]
    pub auto_check_app_updates: bool,
    #[serde(default = "default_true")]
    pub skip_update_download_on_metered: bool,
    #[serde(default)]
    pub clipboard_watch_enabled: bool,
    #[serde(default)]
    pub clipboard_quiet_mode: bool,
    #[serde(default = "default_true")]
    pub taskbar_numeric_overlay_enabled: bool,
    #[serde(default = "default_true")]
    pub notifications_enabled: bool,
    #[serde(default)]
    pub notification_privacy_mode: bool,
    #[serde(default)]
    pub global_hotkey_enabled: bool,
    #[serde(default = "default_hotkey_chord")]
    pub global_hotkey_chord: String,
    #[serde(default)]
    pub jump_list_enabled: bool,
    #[serde(default)]
    pub pinned_taskbar_task_id: Option<u64>,
    #[serde(default)]
    pub completed_downloads_count: u32,
    #[serde(default)]
    pub community_prompt_dismissed: bool,
    #[serde(default)]
    pub update_snoozed_until_ms: Option<u64>,
    #[serde(default)]
    pub last_seen_whats_new_version: Option<String>,
    #[serde(default = "default_true")]
    pub extension_enabled: bool,
    #[serde(default)]
    pub portable_native_host_connected: bool,
    #[serde(default)]
    pub last_extension_dir: Option<String>,
}

fn default_hotkey_chord() -> String {
    "Ctrl+Shift+Y".to_string()
}

fn default_sponsorblock_cats() -> Vec<String> {
    vec!["sponsor".to_string()]
}

/// UI-safe settings DTO; omits raw proxy credentials while reporting configuration and decryption status.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub version: u32,
    pub language: Language,
    pub default_dir: String,
    pub default_quality: String,
    pub conflict_policy: ConflictPolicy,
    pub concurrent_downloads: usize,
    pub rate_limit_kbps: u32,
    pub auto_clean_temp: bool,
    pub proxy_configured: bool,
    pub proxy_warning: Option<String>,
    pub socket_timeout: u32,
    pub retries_count: u32,
    pub filename_template: String,
    pub theme_mode: String,
    pub dark_true_black: bool,
    pub light_pure_white: bool,
    pub reduced_motion: bool,
    pub pinned_folders: Vec<String>,
    pub recent_folders: Vec<String>,
    pub use_download_archive: bool,
    pub post_queue_action: PostQueueAction,
    pub allow_power_action_on_failure: bool,
    pub smart_download_enabled: bool,
    pub preferred_audio_lang: String,
    pub preferred_sub_langs: String,
    pub preferred_subs_mode: SubsMode,
    pub preferred_subs_auto: bool,
    pub sponsorblock_mode: SponsorBlockMode,
    pub sponsorblock_categories: Vec<String>,
    pub embed_metadata: bool,
    pub embed_chapters: bool,
    pub embed_thumbnail: bool,
    pub create_playlist_subfolder: bool,
    pub number_playlist_files: bool,
    pub minimize_to_tray: bool,
    pub start_with_windows: bool,
    pub auto_check_app_updates: bool,
    pub skip_update_download_on_metered: bool,
    pub clipboard_watch_enabled: bool,
    pub clipboard_quiet_mode: bool,
    pub taskbar_numeric_overlay_enabled: bool,
    pub notifications_enabled: bool,
    pub notification_privacy_mode: bool,
    pub global_hotkey_enabled: bool,
    pub global_hotkey_chord: String,
    pub jump_list_enabled: bool,
    pub pinned_taskbar_task_id: Option<u64>,
    pub completed_downloads_count: u32,
    pub community_prompt_dismissed: bool,
    pub update_snoozed_until_ms: Option<u64>,
    pub last_seen_whats_new_version: Option<String>,
    pub extension_enabled: bool,
    pub portable_native_host_connected: bool,
    pub last_extension_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AboutInfo {
    pub app_name: String,
    pub version: String,
    pub license: String,
    pub copyright: String,
    pub telegram_url: String,
    pub repo_url: Option<String>,
    pub completed_downloads_count: u32,
    pub community_prompt_dismissed: bool,
    pub show_community_prompt: bool,
    pub prompt_threshold: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SettingsPatch {
    pub language: Option<Language>,
    pub default_dir: Option<String>,
    pub default_quality: Option<String>,
    pub conflict_policy: Option<ConflictPolicy>,
    pub concurrent_downloads: Option<usize>,
    pub rate_limit_kbps: Option<u32>,
    pub auto_clean_temp: Option<bool>,
    /// Provide `Some("")` to clear, or `Some("http://...")` to encrypt and store via DPAPI.
    pub proxy_url: Option<String>,
    pub socket_timeout: Option<u32>,
    pub retries_count: Option<u32>,
    pub filename_template: Option<String>,
    pub theme_mode: Option<String>,
    pub dark_true_black: Option<bool>,
    pub light_pure_white: Option<bool>,
    pub reduced_motion: Option<bool>,
    pub pinned_folders: Option<Vec<String>>,
    pub recent_folders: Option<Vec<String>>,
    pub use_download_archive: Option<bool>,
    pub post_queue_action: Option<PostQueueAction>,
    pub allow_power_action_on_failure: Option<bool>,
    pub smart_download_enabled: Option<bool>,
    pub preferred_audio_lang: Option<String>,
    pub preferred_sub_langs: Option<String>,
    pub preferred_subs_mode: Option<SubsMode>,
    pub preferred_subs_auto: Option<bool>,
    pub sponsorblock_mode: Option<SponsorBlockMode>,
    pub sponsorblock_categories: Option<Vec<String>>,
    pub embed_metadata: Option<bool>,
    pub embed_chapters: Option<bool>,
    pub embed_thumbnail: Option<bool>,
    pub create_playlist_subfolder: Option<bool>,
    pub number_playlist_files: Option<bool>,
    pub minimize_to_tray: Option<bool>,
    pub start_with_windows: Option<bool>,
    pub auto_check_app_updates: Option<bool>,
    pub skip_update_download_on_metered: Option<bool>,
    pub clipboard_watch_enabled: Option<bool>,
    pub clipboard_quiet_mode: Option<bool>,
    pub taskbar_numeric_overlay_enabled: Option<bool>,
    pub notifications_enabled: Option<bool>,
    pub notification_privacy_mode: Option<bool>,
    pub global_hotkey_enabled: Option<bool>,
    pub global_hotkey_chord: Option<String>,
    pub jump_list_enabled: Option<bool>,
    pub pinned_taskbar_task_id: Option<u64>,
    pub completed_downloads_count: Option<u32>,
    pub community_prompt_dismissed: Option<bool>,
    /// Provide `Some(0)` to clear snooze, or `Some(ms)` to persist snooze until epoch ms (clamped to 7 days).
    pub update_snoozed_until_ms: Option<u64>,
    /// Provide `Some("")` to clear, or `Some(version)` to record seen What's New version.
    pub last_seen_whats_new_version: Option<String>,
    pub extension_enabled: Option<bool>,
    pub portable_native_host_connected: Option<bool>,
    /// Provide `Some("")` to clear, or `Some(path)` to remember the last folder chosen from the extension.
    pub last_extension_dir: Option<String>,
}

fn default_settings_version() -> u32 {
    1
}
fn default_quality() -> String {
    "1080".to_string()
}
fn default_concurrent() -> usize {
    1
}
fn default_true() -> bool {
    true
}
fn default_socket_timeout() -> u32 {
    30
}
fn default_retries() -> u32 {
    5
}
fn default_filename_template() -> String {
    "{title}".to_string()
}
fn default_theme_mode() -> String {
    "system".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineToolInfo {
    pub present: bool,
    pub path: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineStatus {
    pub data_dir: String,
    pub webview2_version: Option<String>,
    pub yt_dlp: EngineToolInfo,
    pub ffmpeg: EngineToolInfo,
    pub ffprobe: EngineToolInfo,
    pub quickjs: EngineToolInfo,
    pub quickjs_recognized: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveInfo {
    pub count: usize,
    pub entries: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupExportResult {
    pub path: String,
    pub format: String,
    pub history_count: usize,
    pub archive_count: usize,
    pub proxy_stripped: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupImportResult {
    pub format: String,
    pub settings_restored: bool,
    pub history_count: usize,
    pub archive_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LegacyDetection {
    pub source_dir: String,
    pub exists: bool,
    pub has_settings: bool,
    pub has_queue: bool,
    pub has_history: bool,
    pub has_archive: bool,
    pub queue_count: usize,
    pub history_count: usize,
    pub archive_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LegacyMigrationPreview {
    pub source_dir: String,
    pub settings_present: bool,
    pub dpapi_proxy_present: bool,
    pub dpapi_proxy_decryptable: bool,
    pub queue_total: usize,
    pub queue_active_to_paused: usize,
    pub queue_orphaned_parents_cleared: usize,
    pub history_count: usize,
    pub archive_count: usize,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LegacyMigrationResult {
    pub source_dir: String,
    pub migrated_settings: bool,
    pub dpapi_proxy_migrated: bool,
    pub queue_imported: usize,
    pub queue_normalized_paused: usize,
    pub orphaned_parents_cleared: usize,
    pub history_imported: usize,
    pub archive_imported: usize,
    pub rollback_available: bool,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationRollbackResult {
    pub restored: bool,
    pub restored_files: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaQualityOption {
    pub id: String,
    pub label: String,
    pub height: Option<u32>,
    pub ext: String,
    pub filesize_approx: Option<u64>,
    pub is_audio_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioTrackOption {
    pub format_id: String,
    pub language: String,
    pub label: String,
    pub abr: Option<f64>,
    pub acodec: Option<String>,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubtitleTrackOption {
    pub language: String,
    pub label: String,
    pub is_auto: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChapterInfo {
    pub index: u32,
    pub title: String,
    pub start_time: f64,
    pub end_time: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaPreview {
    pub request_id: u64,
    pub url: String,
    pub title: String,
    pub uploader: Option<String>,
    pub duration_secs: Option<f64>,
    pub thumbnail_url: Option<String>,
    pub is_live: bool,
    pub is_playlist: bool,
    pub is_video_in_playlist: bool,
    pub playlist_count: Option<usize>,
    pub playlist_title: Option<String>,
    /// True only when the source reports no video at all. A direct file link with unknown codecs
    /// has no listed heights either, but it can still be saved as video.
    pub is_audio_only: bool,
    pub available_qualities: Vec<MediaQualityOption>,
    pub audio_tracks: Vec<AudioTrackOption>,
    pub subtitle_tracks: Vec<SubtitleTrackOption>,
    pub chapters: Vec<ChapterInfo>,
    pub preferred_quality_available: bool,
    pub effective_quality: String,
    pub fallback_notice: Option<String>,
    pub preferred_audio_available: bool,
    pub preferred_audio_fallback_notice: Option<String>,
    pub preferred_subs_missing: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResultItem {
    pub id: String,
    pub title: String,
    pub url: String,
    pub channel: Option<String>,
    pub duration_secs: Option<f64>,
    pub video_count: Option<usize>,
    pub thumbnail_url: Option<String>,
    pub is_channel: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResponse {
    pub request_id: u64,
    pub query: String,
    pub scope: String,
    pub items: Vec<SearchResultItem>,
    pub provider_mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistEntryItem {
    pub index: usize,
    pub title: String,
    pub url: String,
    pub duration_secs: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistInfo {
    pub title: String,
    pub is_channel: bool,
    pub entries: Vec<PlaylistEntryItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DuplicateCheckResult {
    pub duplicate_key: String,
    pub is_duplicate: bool,
    pub match_source: Option<String>,
    pub existing_title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeState {
    pub system_prefers_dark: bool,
    pub resolved_dark: bool,
}

// ---------- RF05 Automation, Tray, Bridge, Windows Integration & Engine Updater DTOs ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelSubscription {
    pub id: String,
    pub url: String,
    pub title: String,
    pub interval_mins: u32,
    pub quality: String,
    pub format: DownloadFormat,
    pub dest_dir: String,
    pub enabled: bool,
    #[serde(default)]
    pub seen_ids: Vec<String>,
    #[serde(default)]
    pub baseline_count: usize,
    #[serde(default)]
    pub new_enqueued_total: usize,
    pub created_at_ms: u64,
    #[serde(default)]
    pub last_checked_at_ms: Option<u64>,
    #[serde(default)]
    pub next_check_at_ms: Option<u64>,
    #[serde(default)]
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelCheckResult {
    pub subscription_id: String,
    pub checked_entries: usize,
    pub new_enqueued: usize,
    #[serde(default)]
    pub failed_entries: usize,
    pub skipped_existing: usize,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ScheduleRecurrence {
    #[default]
    Once,
    Daily,
    Weekly,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduledDownload {
    pub id: String,
    pub url: String,
    pub title: String,
    pub run_at_iso: String,
    pub next_run_at_ms: u64,
    pub recurrence: ScheduleRecurrence,
    pub format: DownloadFormat,
    pub quality: String,
    pub dest_dir: String,
    pub enabled: bool,
    #[serde(default)]
    pub cancelled: bool,
    #[serde(default)]
    pub last_executed_slot: Option<String>,
    #[serde(default)]
    pub executed_slots: Vec<String>,
    #[serde(default)]
    pub dismissed_slots: Vec<String>,
    #[serde(default)]
    pub last_run_at_ms: Option<u64>,
    #[serde(default)]
    pub last_run_status: Option<String>,
    #[serde(default)]
    pub last_error: Option<String>,
    pub created_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MissedScheduleItem {
    pub schedule_id: String,
    pub title: String,
    pub url: String,
    pub slot_key: String,
    pub scheduled_for_ms: u64,
    pub scheduled_for_iso: String,
    pub format: DownloadFormat,
    pub quality: String,
    pub dest_dir: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LifecycleState {
    #[serde(default)]
    pub clean_full_exit_at_ms: Option<u64>,
    #[serde(default)]
    pub last_seen_wall_ms: u64,
    #[serde(default)]
    pub missed_review: Vec<MissedScheduleItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrayLifecycleStatus {
    pub in_tray: bool,
    pub window_visible: bool,
    pub has_active_downloads: bool,
    pub has_enabled_subscriptions: bool,
    pub has_enabled_schedules: bool,
    pub minimize_to_tray: bool,
    pub clean_full_exit_at_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeStatus {
    pub running: bool,
    pub host: String,
    pub port: u16,
    pub token_preview: String,
    pub requests_accepted: u64,
    pub requests_rejected: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowsIntegrationStatus {
    pub start_with_windows: bool,
    pub startup_registry_present: bool,
    pub reelfinch_protocol_registered: bool,
    pub byload_protocol_registered: bool,
    pub registry_base_override: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InboundHandoffEvent {
    pub kind: String,
    pub url: Option<String>,
    pub mode: Option<String>,
    pub quality: Option<String>,
    pub urls: Vec<String>,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerCountdownState {
    pub active: bool,
    pub action: PostQueueAction,
    pub seconds_remaining: u32,
    pub total_seconds: u32,
    pub summary: QueueSummary,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EngineUpdateState {
    pub status: String,
    pub current_version: Option<String>,
    pub latest_version: Option<String>,
    pub active_ytdlp_path: Option<String>,
    pub bundled_ytdlp_path: Option<String>,
    pub pending_version: Option<String>,
    pub pending_staged_path: Option<String>,
    pub pending_sha256: Option<String>,
    pub last_checked_at_ms: Option<u64>,
    pub last_message: Option<String>,
    pub rolled_back_from: Option<String>,
    pub download_url: Option<String>,
    pub checksums_url: Option<String>,
}

// ---------- RF09 Companion Pairing, Clipboard Prompt & Windows Integration DTOs ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairedClientInfo {
    pub client_id: String,
    pub browser_label: String,
    pub paired_at_ms: u64,
    pub last_seen_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairingChallengeInfo {
    pub challenge_id: String,
    pub browser_label: String,
    pub code: String,
    pub expires_at_ms: u64,
    pub approved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipboardPromptEvent {
    pub video_id: String,
    pub canonical_url: String,
    pub detected_at_ms: u64,
}
