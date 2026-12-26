use crate::error::AppError;
use crate::models::{AppSettings, HistoryEntry, Language, TaskRecord, TaskStatus};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_HISTORY_ENTRIES: usize = 500;
const SETTINGS_VERSION: u32 = 1;
const QUEUE_VERSION: u32 = 1;
const HISTORY_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedQueue {
    version: u32,
    next_task_id: u64,
    tasks: Vec<TaskRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedHistory {
    version: u32,
    entries: Vec<HistoryEntry>,
}

pub struct AppStore {
    data_dir: PathBuf,
    settings_path: PathBuf,
    queue_path: PathBuf,
    history_path: PathBuf,
    io_lock: Mutex<()>,
}

impl AppStore {
    pub fn open_default() -> Result<Self, AppError> {
        let dir = resolve_data_dir()?;
        Self::open_at(dir)
    }

    pub fn open_at(dir: PathBuf) -> Result<Self, AppError> {
        fs::create_dir_all(&dir).map_err(|e| AppError::io(format!("create data dir failed: {e}")))?;
        Ok(Self {
            settings_path: dir.join("settings.json"),
            queue_path: dir.join("queue.json"),
            history_path: dir.join("history.json"),
            data_dir: dir,
            io_lock: Mutex::new(()),
        })
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn load_settings(&self) -> Result<AppSettings, AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        let fallback = default_settings();
        if !self.settings_path.is_file() {
            return Ok(fallback);
        }
        let raw = fs::read_to_string(&self.settings_path)
            .map_err(|e| AppError::io(format!("read settings failed: {e}")))?;
        match serde_json::from_str::<AppSettings>(&raw) {
            Ok(mut parsed) => {
                parsed.version = SETTINGS_VERSION;
                if parsed.default_dir.trim().is_empty() {
                    parsed.default_dir = fallback.default_dir;
                }
                Ok(parsed)
            }
            Err(_) => {
                backup_corrupt(&self.settings_path);
                Ok(fallback)
            }
        }
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<(), AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        let json = serde_json::to_string_pretty(settings)
            .map_err(|e| AppError::internal(format!("serialize settings failed: {e}")))?;
        atomic_write(&self.settings_path, json.as_bytes())
    }

    pub fn load_queue(&self) -> Result<(u64, Vec<TaskRecord>), AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        if !self.queue_path.is_file() {
            return Ok((1, Vec::new()));
        }
        let raw = fs::read_to_string(&self.queue_path)
            .map_err(|e| AppError::io(format!("read queue failed: {e}")))?;
        match serde_json::from_str::<PersistedQueue>(&raw) {
            Ok(mut pq) => {
                let mut max_id = pq.next_task_id.max(1);
                for task in &mut pq.tasks {
                    max_id = max_id.max(task.task_id.saturating_add(1));
                    if task.status.is_active() {
                        task.status = TaskStatus::Paused;
                        task.speed_bps = None;
                        task.eta_secs = None;
                    }
                }
                Ok((max_id, pq.tasks))
            }
            Err(_) => {
                backup_corrupt(&self.queue_path);
                Ok((1, Vec::new()))
            }
        }
    }

    pub fn save_queue(&self, next_task_id: u64, tasks: &[TaskRecord]) -> Result<(), AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        let payload = PersistedQueue {
            version: QUEUE_VERSION,
            next_task_id,
            tasks: tasks.to_vec(),
        };
        let json = serde_json::to_string_pretty(&payload)
            .map_err(|e| AppError::internal(format!("serialize queue failed: {e}")))?;
        atomic_write(&self.queue_path, json.as_bytes())
    }

    pub fn load_history(&self) -> Result<Vec<HistoryEntry>, AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        if !self.history_path.is_file() {
            return Ok(Vec::new());
        }
        let raw = fs::read_to_string(&self.history_path)
            .map_err(|e| AppError::io(format!("read history failed: {e}")))?;
        match serde_json::from_str::<PersistedHistory>(&raw) {
            Ok(ph) => Ok(ph.entries),
            Err(_) => {
                backup_corrupt(&self.history_path);
                Ok(Vec::new())
            }
        }
    }

    pub fn add_history_entry(&self, entry: HistoryEntry) -> Result<Vec<HistoryEntry>, AppError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AppError::internal("store lock poisoned"))?;
        let mut entries = if self.history_path.is_file() {
            let raw = fs::read_to_string(&self.history_path)
                .map_err(|e| AppError::io(format!("read history failed: {e}")))?;
            serde_json::from_str::<PersistedHistory>(&raw)
                .map(|p| p.entries)
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        entries.insert(0, entry);
        entries.truncate(MAX_HISTORY_ENTRIES);
        let payload = PersistedHistory {
            version: HISTORY_VERSION,
            entries: entries.clone(),
        };
        let json = serde_json::to_string_pretty(&payload)
            .map_err(|e| AppError::internal(format!("serialize history failed: {e}")))?;
        atomic_write(&self.history_path, json.as_bytes())?;
        Ok(entries)
    }
}

pub fn resolve_data_dir() -> Result<PathBuf, AppError> {
    if let Ok(override_dir) = std::env::var("REELFINCH_DATA_DIR") {
        let trimmed = override_dir.trim();
        if !trimmed.is_empty() {
            return Ok(PathBuf::from(trimmed));
        }
    }
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        let trimmed = local_app_data.trim();
        if !trimmed.is_empty() {
            return Ok(PathBuf::from(trimmed).join("ReelFinch"));
        }
    }
    Err(AppError::io(
        "could not resolve LOCALAPPDATA or REELFINCH_DATA_DIR",
    ))
}

fn default_settings() -> AppSettings {
    let default_dir = std::env::var("USERPROFILE")
        .ok()
        .map(|p| PathBuf::from(p).join("Downloads"))
        .filter(|p| p.is_dir())
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    AppSettings {
        version: SETTINGS_VERSION,
        language: Language::Ar,
        default_dir,
    }
}

fn backup_corrupt(path: &Path) {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let mut name = path.as_os_str().to_os_string();
    name.push(format!(".corrupt.{ts}.bak"));
    let _ = fs::copy(path, PathBuf::from(name));
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), AppError> {
    let parent = path
        .parent()
        .ok_or_else(|| AppError::io("target path has no parent directory"))?;
    fs::create_dir_all(parent).map_err(|e| AppError::io(format!("create parent failed: {e}")))?;
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("data.json");
    let unique = uuid::Uuid::new_v4().simple();
    let tmp_path = parent.join(format!(".{file_name}.{unique}.tmp"));

    let mut file = File::create(&tmp_path)
        .map_err(|e| AppError::io(format!("create temp file failed: {e}")))?;
    if let Err(e) = file.write_all(bytes).and_then(|_| file.sync_all()) {
        let _ = fs::remove_file(&tmp_path);
        return Err(AppError::io(format!("write temp file failed: {e}")));
    }
    drop(file);

    for attempt in 0..6 {
        match fs::rename(&tmp_path, path) {
            Ok(()) => return Ok(()),
            Err(e) if attempt < 5 && e.kind() == std::io::ErrorKind::PermissionDenied => {
                thread::sleep(Duration::from_millis(15 * (attempt + 1)));
            }
            Err(e) => {
                let _ = fs::remove_file(&tmp_path);
                return Err(AppError::io(format!("atomic replace failed: {e}")));
            }
        }
    }
    Ok(())
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
