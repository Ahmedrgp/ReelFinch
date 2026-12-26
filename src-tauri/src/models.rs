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
pub struct MediaPreview {
    pub request_id: u64,
    pub url: String,
    pub title: String,
    pub uploader: Option<String>,
    pub duration_secs: Option<f64>,
    pub thumbnail_url: Option<String>,
    pub is_playlist: bool,
    pub is_video_in_playlist: bool,
    pub playlist_count: Option<usize>,
    pub playlist_title: Option<String>,
    pub available_qualities: Vec<MediaQualityOption>,
    pub preferred_quality_available: bool,
    pub effective_quality: String,
    pub fallback_notice: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeState {
    pub system_prefers_dark: bool,
    pub resolved_dark: bool,
}
