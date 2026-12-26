use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Ar,
    En,
}

impl Default for Language {
    fn default() -> Self {
        Self::Ar
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DownloadFormat {
    Mp4,
    Mp3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskStatus {
    Extracting,
    Downloading,
    Processing,
    Verifying,
    Finished,
    Paused,
    Cancelled,
    Error,
}

impl TaskStatus {
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Finished | Self::Cancelled | Self::Error)
    }

    pub fn is_active(self) -> bool {
        matches!(
            self,
            Self::Extracting | Self::Downloading | Self::Processing | Self::Verifying
        )
    }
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
pub struct NotificationBanner {
    pub kind: String,
    pub code: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueueSnapshot {
    pub tasks: Vec<TaskRecord>,
    pub overall_percent: f64,
    pub active_count: usize,
    pub verified_finished_count: usize,
    pub error_count: usize,
    pub notification_banner: Option<NotificationBanner>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub version: u32,
    pub language: Language,
    pub default_dir: String,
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
