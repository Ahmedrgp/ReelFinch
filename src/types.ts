export type Language = "ar" | "en";

export type DownloadFormat = "mp4" | "mp3";

export type TaskStatus =
  | "extracting"
  | "downloading"
  | "processing"
  | "verifying"
  | "finished"
  | "paused"
  | "cancelled"
  | "error";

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
}

export interface QueueSnapshot {
  tasks: TaskRecord[];
  overall_percent: number;
  active_count: number;
  verified_finished_count: number;
  error_count: number;
  notification_banner: NotificationBanner | null;
}

export interface NotificationBanner {
  kind: "success" | "error" | "info";
  code: string;
  detail: string;
}

export interface AppSettings {
  version: number;
  language: Language;
  default_dir: string;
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

export interface AppErrorPayload {
  code: string;
  message: string;
}
