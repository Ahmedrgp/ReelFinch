use crate::error::{sanitize_sensitive_text, AppError};
use crate::models::{
    DownloadFormat, MissedScheduleItem, ScheduleRecurrence, ScheduledDownload,
};
use crate::store::{now_ms, AppStore};
use crate::verify::{validate_dest_dir, validate_media_url};
use chrono::{DateTime, TimeZone, Utc};
use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::{TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use url::Url;

pub const DAY_MS: u64 = 86_400_000;
pub const WEEK_MS: u64 = 604_800_000;
pub const MAX_RECORDED_SLOTS: usize = 120;
pub const WAKE_DRIFT_THRESHOLD_MS: i64 = 60_000;

/// Clock abstraction supporting deterministic testing via REELFINCH_TEST_CLOCK_MS and test offset.
pub struct SchedulerClock {
    offset_ms: AtomicI64,
}

impl Default for SchedulerClock {
    fn default() -> Self {
        Self::new()
    }
}

impl SchedulerClock {
    pub fn new() -> Self {
        let initial_offset = std::env::var("REELFINCH_TEST_CLOCK_MS")
            .ok()
            .and_then(|raw| raw.trim().parse::<i64>().ok())
            .map(|target_ms| target_ms.saturating_sub(now_ms() as i64))
            .unwrap_or(0);
        Self {
            offset_ms: AtomicI64::new(initial_offset),
        }
    }

    pub fn current_wall_ms(&self) -> u64 {
        let real = now_ms() as i128;
        let off = self.offset_ms.load(Ordering::Acquire) as i128;
        (real + off).max(0) as u64
    }

    pub fn advance_ms(&self, delta_ms: i64) -> u64 {
        self.offset_ms.fetch_add(delta_ms, Ordering::AcqRel);
        self.current_wall_ms()
    }

    pub fn set_wall_ms(&self, target_ms: u64) -> u64 {
        let real = now_ms() as i64;
        self.offset_ms
            .store((target_ms as i64).saturating_sub(real), Ordering::Release);
        self.current_wall_ms()
    }
}

/// Network readiness check supporting deterministic offline simulation in tests.
pub struct NetworkReadiness {
    test_offline_override: AtomicBool,
}

impl Default for NetworkReadiness {
    fn default() -> Self {
        Self::new()
    }
}

impl NetworkReadiness {
    pub fn new() -> Self {
        Self {
            test_offline_override: AtomicBool::new(false),
        }
    }

    pub fn set_test_offline(&self, offline: bool) {
        self.test_offline_override.store(offline, Ordering::Release);
    }

    pub fn is_online(&self) -> bool {
        if self.test_offline_override.load(Ordering::Acquire) {
            return false;
        }
        if let Ok(check_url) = std::env::var("REELFINCH_NET_CHECK_URL") {
            let trimmed = check_url.trim();
            if !trimmed.is_empty() {
                return probe_local_network_url(trimmed);
            }
        }
        // Lightweight zero-packet routing check on production hosts.
        UdpSocket::bind("0.0.0.0:0")
            .and_then(|sock| sock.connect("1.1.1.1:53"))
            .is_ok()
    }
}

fn probe_local_network_url(raw_url: &str) -> bool {
    let Ok(u) = Url::parse(raw_url) else {
        return false;
    };
    let host = u.host_str().unwrap_or("");
    if host != "127.0.0.1" && host != "localhost" {
        return false;
    }
    let port = u.port_or_known_default().unwrap_or(80);
    let addr = format!("{host}:{port}");
    let path_q = match u.query() {
        Some(q) => format!("{}?{q}", u.path()),
        None => u.path().to_string(),
    };
    let Ok(mut stream) = TcpStream::connect(&addr) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let req = format!("GET {path_q} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut buf = [0u8; 256];
    let Ok(n) = stream.read(&mut buf) else {
        return false;
    };
    let head = String::from_utf8_lossy(&buf[..n]);
    let status = head
        .lines()
        .next()
        .unwrap_or("")
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    (200..300).contains(&status)
}

pub fn parse_run_at_iso(raw: &str) -> Result<(String, u64), AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::invalid_input("Schedule date and time is required."));
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        let utc = dt.with_timezone(&Utc);
        let ms = utc.timestamp_millis();
        if ms <= 0 {
            return Err(AppError::invalid_input("Schedule timestamp must be positive."));
        }
        return Ok((utc.to_rfc3339(), ms as u64));
    }
    // Accept HTML datetime-local strings such as "2026-12-27T03:00" or "2026-12-27T03:00:00" in local timezone.
    for fmt in ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M:%S", "%Y-%m-%d %H:%M"] {
        if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(trimmed, fmt) {
            let local_dt = chrono::Local
                .from_local_datetime(&naive)
                .earliest()
                .ok_or_else(|| AppError::invalid_input("Ambiguous local schedule timestamp."))?;
            let utc = local_dt.with_timezone(&Utc);
            let ms = utc.timestamp_millis();
            if ms <= 0 {
                return Err(AppError::invalid_input("Schedule timestamp must be positive."));
            }
            return Ok((utc.to_rfc3339(), ms as u64));
        }
    }
    Err(AppError::invalid_input(format!(
        "Unsupported schedule time '{trimmed}'. Use ISO-8601 format."
    )))
}

pub fn format_utc_iso(ms: u64) -> String {
    DateTime::<Utc>::from_timestamp_millis(ms as i64)
        .map(|dt| dt.to_rfc3339())
        .unwrap_or_else(|| ms.to_string())
}

pub fn slot_key_for(schedule_id: &str, run_at_ms: u64) -> String {
    format!("{schedule_id}@{run_at_ms}")
}

fn advance_next_slot(current_ms: u64, now_wall_ms: u64, recurrence: ScheduleRecurrence) -> Option<u64> {
    let step = match recurrence {
        ScheduleRecurrence::Once => return None,
        ScheduleRecurrence::Daily => DAY_MS,
        ScheduleRecurrence::Weekly => WEEK_MS,
    };
    let mut next = current_ms.saturating_add(step);
    while next <= now_wall_ms {
        next = next.saturating_add(step);
    }
    Some(next)
}

#[derive(Debug, Clone)]
pub struct ScheduleEvalReport {
    pub enqueued_task_ids: Vec<u64>,
    pub waiting_network_ids: Vec<String>,
    pub skipped_already_executed: usize,
}

struct DriftState {
    last_wall_ms: u64,
    last_mono: Instant,
}

pub struct ScheduleCoordinator {
    pub clock: SchedulerClock,
    pub network: NetworkReadiness,
    eval_lock: Mutex<()>,
    drift: Mutex<DriftState>,
    wake_flag: AtomicBool,
}

impl Default for ScheduleCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

impl ScheduleCoordinator {
    pub fn new() -> Self {
        let clock = SchedulerClock::new();
        let initial_wall = clock.current_wall_ms();
        Self {
            clock,
            network: NetworkReadiness::new(),
            eval_lock: Mutex::new(()),
            drift: Mutex::new(DriftState {
                last_wall_ms: initial_wall,
                last_mono: Instant::now(),
            }),
            wake_flag: AtomicBool::new(false),
        }
    }

    pub fn notify_wake_signal(&self) {
        self.wake_flag.store(true, Ordering::Release);
    }

    pub fn check_wall_clock_drift(&self) -> bool {
        let now_wall = self.clock.current_wall_ms();
        let now_mono = Instant::now();
        let mut drifted = false;
        if let Ok(mut d) = self.drift.lock() {
            let wall_delta = now_wall as i64 - d.last_wall_ms as i64;
            let mono_delta = now_mono.duration_since(d.last_mono).as_millis() as i64;
            if (wall_delta - mono_delta) > WAKE_DRIFT_THRESHOLD_MS {
                drifted = true;
            }
            d.last_wall_ms = now_wall;
            d.last_mono = now_mono;
        }
        if drifted {
            self.wake_flag.store(true, Ordering::Release);
        }
        self.wake_flag.swap(false, Ordering::AcqRel) || drifted
    }

    /// Reconcile schedules on app startup: if the previous exit was an explicit Full Exit,
    /// surface missed occurrences in Missed Schedules Review instead of silently firing them.
    pub fn reconcile_on_startup(&self, store: &AppStore) -> Result<Vec<MissedScheduleItem>, AppError> {
        let _guard = self
            .eval_lock
            .lock()
            .map_err(|_| AppError::internal("scheduler lock poisoned"))?;
        let now = self.clock.current_wall_ms();
        let mut lifecycle = store.load_lifecycle()?;
        let mut schedules = store.load_schedules()?;
        let mut schedules_dirty = false;

        if lifecycle.clean_full_exit_at_ms.is_some() {
            let mut existing_slots: HashSet<String> = lifecycle
                .missed_review
                .iter()
                .map(|m| m.slot_key.clone())
                .collect();

            for sch in &mut schedules {
                if !sch.enabled || sch.cancelled {
                    continue;
                }
                if sch.next_run_at_ms <= now {
                    let sk = slot_key_for(&sch.id, sch.next_run_at_ms);
                    if !sch.executed_slots.contains(&sk)
                        && !sch.dismissed_slots.contains(&sk)
                        && existing_slots.insert(sk.clone())
                    {
                        lifecycle.missed_review.push(MissedScheduleItem {
                            schedule_id: sch.id.clone(),
                            title: sch.title.clone(),
                            url: sch.url.clone(),
                            slot_key: sk,
                            scheduled_for_ms: sch.next_run_at_ms,
                            scheduled_for_iso: format_utc_iso(sch.next_run_at_ms),
                            format: sch.format,
                            quality: sch.quality.clone(),
                            dest_dir: sch.dest_dir.clone(),
                        });
                        sch.last_run_status = Some("missed_pending_review".to_string());
                        if let Some(next_ms) = advance_next_slot(sch.next_run_at_ms, now, sch.recurrence) {
                            sch.next_run_at_ms = next_ms;
                            sch.run_at_iso = format_utc_iso(next_ms);
                        } else {
                            sch.enabled = false;
                        }
                        schedules_dirty = true;
                    }
                }
            }

            lifecycle.clean_full_exit_at_ms = None;
            lifecycle.last_seen_wall_ms = now;
            if schedules_dirty {
                store.save_schedules(&schedules)?;
            }
            store.save_lifecycle(&lifecycle)?;
        } else {
            lifecycle.last_seen_wall_ms = now;
            let _ = store.save_lifecycle(&lifecycle);
        }

        Ok(lifecycle.missed_review)
    }

    pub fn record_clean_full_exit(&self, store: &AppStore) -> Result<u64, AppError> {
        let _guard = self
            .eval_lock
            .lock()
            .map_err(|_| AppError::internal("scheduler lock poisoned"))?;
        let now = self.clock.current_wall_ms();
        let mut lifecycle = store.load_lifecycle()?;
        lifecycle.clean_full_exit_at_ms = Some(now);
        lifecycle.last_seen_wall_ms = now;
        store.save_lifecycle(&lifecycle)?;
        Ok(now)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_schedule(
        &self,
        store: &AppStore,
        url: &str,
        title: Option<String>,
        run_at_iso: &str,
        recurrence: ScheduleRecurrence,
        format: DownloadFormat,
        quality: &str,
        dest_dir: &str,
        enabled: bool,
    ) -> Result<ScheduledDownload, AppError> {
        let _guard = self
            .eval_lock
            .lock()
            .map_err(|_| AppError::internal("scheduler lock poisoned"))?;
        let valid_url = validate_media_url(url)?;
        let valid_dest = validate_dest_dir(dest_dir)?;
        let (canonical_iso, next_ms) = parse_run_at_iso(run_at_iso)?;
        let clean_quality = {
            let q = quality.trim();
            if q.is_empty() {
                "1080".to_string()
            } else {
                q.to_string()
            }
        };
        let display_title = title
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| derive_title_from_url(&valid_url));

        let item = ScheduledDownload {
            id: format!("sch_{}", &uuid::Uuid::new_v4().simple().to_string()[..10]),
            url: valid_url,
            title: display_title,
            run_at_iso: canonical_iso,
            next_run_at_ms: next_ms,
            recurrence,
            format,
            quality: clean_quality,
            dest_dir: valid_dest.to_string_lossy().to_string(),
            enabled,
            cancelled: false,
            last_executed_slot: None,
            executed_slots: Vec::new(),
            dismissed_slots: Vec::new(),
            last_run_at_ms: None,
            last_run_status: None,
            last_error: None,
            created_at_ms: self.clock.current_wall_ms(),
        };
        let mut all = store.load_schedules()?;
        all.push(item.clone());
        store.save_schedules(&all)?;
        Ok(item)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_schedule(
        &self,
        store: &AppStore,
        id: &str,
        url: Option<String>,
        title: Option<String>,
        run_at_iso: Option<String>,
        recurrence: Option<ScheduleRecurrence>,
        format: Option<DownloadFormat>,
        quality: Option<String>,
        dest_dir: Option<String>,
        enabled: Option<bool>,
    ) -> Result<ScheduledDownload, AppError> {
        let _guard = self
            .eval_lock
            .lock()
            .map_err(|_| AppError::internal("scheduler lock poisoned"))?;
        let mut all = store.load_schedules()?;
        let Some(sch) = all.iter_mut().find(|s| s.id == id) else {
            return Err(AppError::not_found("Schedule not found."));
        };
        if let Some(u) = url {
            sch.url = validate_media_url(&u)?;
        }
        if let Some(t) = title.map(|v| v.trim().to_string()).filter(|v| !v.is_empty()) {
            sch.title = t;
        }
        if let Some(iso) = run_at_iso {
            let (canon, ms) = parse_run_at_iso(&iso)?;
            sch.run_at_iso = canon;
            sch.next_run_at_ms = ms;
            sch.cancelled = false;
        }
        if let Some(rec) = recurrence {
            sch.recurrence = rec;
        }
        if let Some(f) = format {
            sch.format = f;
        }
        if let Some(q) = quality.map(|v| v.trim().to_string()).filter(|v| !v.is_empty()) {
            sch.quality = q;
        }
        if let Some(d) = dest_dir {
            sch.dest_dir = validate_dest_dir(&d)?.to_string_lossy().to_string();
        }
        if let Some(en) = enabled {
            sch.enabled = en;
            if en {
                sch.cancelled = false;
            }
        }
        let updated = sch.clone();
        store.save_schedules(&all)?;
        Ok(updated)
    }

    pub fn cancel_or_delete_schedule(
        &self,
        store: &AppStore,
        id: &str,
    ) -> Result<bool, AppError> {
        let _guard = self
            .eval_lock
            .lock()
            .map_err(|_| AppError::internal("scheduler lock poisoned"))?;
        let mut all = store.load_schedules()?;
        let before = all.len();
        all.retain(|s| s.id != id);
        let removed = all.len() != before;
        if removed {
            store.save_schedules(&all)?;
        }
        if let Ok(mut lc) = store.load_lifecycle() {
            let lc_before = lc.missed_review.len();
            lc.missed_review.retain(|m| m.schedule_id != id);
            if lc.missed_review.len() != lc_before {
                let _ = store.save_lifecycle(&lc);
            }
        }
        Ok(removed)
    }

    /// Evaluate due schedules atomically (safe under duplicate wake broadcasts & restarts).
    pub fn evaluate_due<F>(
        &self,
        store: &AppStore,
        is_wake: bool,
        mut enqueue_fn: F,
    ) -> Result<ScheduleEvalReport, AppError>
    where
        F: FnMut(&ScheduledDownload) -> Result<u64, AppError>,
    {
        let _guard = self
            .eval_lock
            .lock()
            .map_err(|_| AppError::internal("scheduler lock poisoned"))?;
        let now = self.clock.current_wall_ms();
        let mut schedules = store.load_schedules()?;
        let mut dirty = false;
        let mut enqueued_task_ids = Vec::new();
        let mut waiting_network_ids = Vec::new();
        let mut skipped_already_executed = 0usize;

        let due_indices: Vec<usize> = schedules
            .iter()
            .enumerate()
            .filter(|(_, s)| s.enabled && !s.cancelled && s.next_run_at_ms <= now)
            .map(|(i, _)| i)
            .collect();

        if due_indices.is_empty() {
            return Ok(ScheduleEvalReport {
                enqueued_task_ids,
                waiting_network_ids,
                skipped_already_executed,
            });
        }

        let online = self.network.is_online();
        for idx in due_indices {
            let sch = &mut schedules[idx];
            let sk = slot_key_for(&sch.id, sch.next_run_at_ms);

            if sch.executed_slots.contains(&sk) || sch.dismissed_slots.contains(&sk) {
                skipped_already_executed += 1;
                if let Some(next_ms) = advance_next_slot(sch.next_run_at_ms, now, sch.recurrence) {
                    sch.next_run_at_ms = next_ms;
                    sch.run_at_iso = format_utc_iso(next_ms);
                } else {
                    sch.enabled = false;
                }
                dirty = true;
                continue;
            }

            if !online {
                sch.last_run_status = Some("waiting_network".to_string());
                sch.last_error = Some(if is_wake {
                    "Waiting for network after device wake.".to_string()
                } else {
                    "Waiting for network connectivity.".to_string()
                });
                waiting_network_ids.push(sch.id.clone());
                dirty = true;
                continue;
            }

            let snapshot = sch.clone();
            match enqueue_fn(&snapshot) {
                Ok(task_id) => {
                    enqueued_task_ids.push(task_id);
                    sch.last_executed_slot = Some(sk.clone());
                    sch.executed_slots.push(sk);
                    if sch.executed_slots.len() > MAX_RECORDED_SLOTS {
                        let drop_n = sch.executed_slots.len() - MAX_RECORDED_SLOTS;
                        sch.executed_slots.drain(0..drop_n);
                    }
                    sch.last_run_at_ms = Some(now);
                    sch.last_run_status = Some(if is_wake {
                        "enqueued_wake_catchup".to_string()
                    } else {
                        "enqueued".to_string()
                    });
                    sch.last_error = None;
                    if let Some(next_ms) = advance_next_slot(sch.next_run_at_ms, now, sch.recurrence) {
                        sch.next_run_at_ms = next_ms;
                        sch.run_at_iso = format_utc_iso(next_ms);
                    } else {
                        sch.enabled = false;
                    }
                    dirty = true;
                }
                Err(e) => {
                    if e.code == "duplicate_task" {
                        sch.last_executed_slot = Some(sk.clone());
                        sch.executed_slots.push(sk);
                        sch.last_run_at_ms = Some(now);
                        sch.last_run_status = Some("enqueued".to_string());
                        sch.last_error = None;
                        if let Some(next_ms) = advance_next_slot(sch.next_run_at_ms, now, sch.recurrence) {
                            sch.next_run_at_ms = next_ms;
                            sch.run_at_iso = format_utc_iso(next_ms);
                        } else {
                            sch.enabled = false;
                        }
                    } else {
                        sch.last_run_status = Some("error".to_string());
                        sch.last_error = Some(sanitize_sensitive_text(&e.message));
                    }
                    dirty = true;
                }
            }
        }

        if dirty {
            store.save_schedules(&schedules)?;
        }

        Ok(ScheduleEvalReport {
            enqueued_task_ids,
            waiting_network_ids,
            skipped_already_executed,
        })
    }

    pub fn resolve_missed_schedules<F>(
        &self,
        store: &AppStore,
        action: &str,
        ids: &[String],
        mut enqueue_fn: F,
    ) -> Result<(Vec<u64>, Vec<MissedScheduleItem>), AppError>
    where
        F: FnMut(&MissedScheduleItem) -> Result<u64, AppError>,
    {
        let _guard = self
            .eval_lock
            .lock()
            .map_err(|_| AppError::internal("scheduler lock poisoned"))?;
        let norm_action = action.trim().to_ascii_lowercase();
        if norm_action != "run" && norm_action != "dismiss" {
            return Err(AppError::invalid_input(
                "Action must be 'run' or 'dismiss'.",
            ));
        }

        let target_set: HashSet<String> = ids.iter().cloned().collect();
        let select_all = target_set.is_empty();
        let now = self.clock.current_wall_ms();

        let mut lifecycle = store.load_lifecycle()?;
        let mut schedules = store.load_schedules()?;
        let mut enqueued = Vec::new();
        let mut remaining = Vec::new();

        for item in lifecycle.missed_review.drain(..) {
            let matches = select_all
                || target_set.contains(&item.schedule_id)
                || target_set.contains(&item.slot_key);
            if !matches {
                remaining.push(item);
                continue;
            }
            if norm_action == "run" {
                let already = schedules
                    .iter()
                    .find(|s| s.id == item.schedule_id)
                    .map(|s| s.executed_slots.contains(&item.slot_key))
                    .unwrap_or(false);
                if !already {
                    if let Ok(tid) = enqueue_fn(&item) {
                        enqueued.push(tid);
                    }
                }
                if let Some(sch) = schedules.iter_mut().find(|s| s.id == item.schedule_id) {
                    if !sch.executed_slots.contains(&item.slot_key) {
                        sch.executed_slots.push(item.slot_key.clone());
                    }
                    sch.last_executed_slot = Some(item.slot_key.clone());
                    sch.last_run_at_ms = Some(now);
                    sch.last_run_status = Some("enqueued_from_review".to_string());
                    sch.last_error = None;
                }
            } else if let Some(sch) = schedules.iter_mut().find(|s| s.id == item.schedule_id) {
                if !sch.dismissed_slots.contains(&item.slot_key) {
                    sch.dismissed_slots.push(item.slot_key.clone());
                }
                sch.last_run_status = Some("dismissed".to_string());
            }
        }

        lifecycle.missed_review = remaining.clone();
        store.save_schedules(&schedules)?;
        store.save_lifecycle(&lifecycle)?;
        Ok((enqueued, remaining))
    }

    pub fn has_enabled_schedules(&self, store: &AppStore) -> bool {
        store
            .load_schedules()
            .map(|list| list.iter().any(|s| s.enabled && !s.cancelled))
            .unwrap_or(false)
    }

    pub fn list_missed_schedules(&self, store: &AppStore) -> Result<Vec<MissedScheduleItem>, AppError> {
        Ok(store.load_lifecycle()?.missed_review)
    }
}

fn derive_title_from_url(url: &str) -> String {
    if let Ok(u) = Url::parse(url) {
        if let Some(last) = u.path_segments().and_then(|mut s| s.rfind(|p| !p.is_empty())) {
            return last.to_string();
        }
        if let Some(h) = u.host_str() {
            return h.to_string();
        }
    }
    url.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleep_wake_0300_to_0800_delayed_network_and_duplicate_resume_fires_once() {
        let tmp = std::env::temp_dir().join(format!("rf_sch_{}", uuid::Uuid::new_v4().simple()));
        let dl = tmp.join("dl");
        std::fs::create_dir_all(&dl).unwrap();
        let store = AppStore::open_at(tmp.join("store")).unwrap();

        let coord = ScheduleCoordinator::new();
        // Start at 2026-12-27T02:55:00Z
        let t_0255 = DateTime::parse_from_rfc3339("2026-12-27T02:55:00Z")
            .unwrap()
            .timestamp_millis() as u64;
        coord.clock.set_wall_ms(t_0255);

        let sch_active = coord
            .add_schedule(
                &store,
                "http://127.0.0.1/morning.mp4",
                Some("Morning Clip".to_string()),
                "2026-12-27T03:00:00Z",
                ScheduleRecurrence::Daily,
                DownloadFormat::Mp4,
                "1080",
                &dl.to_string_lossy(),
                true,
            )
            .unwrap();

        let sch_disabled = coord
            .add_schedule(
                &store,
                "http://127.0.0.1/cancelled.mp4",
                Some("Disabled Clip".to_string()),
                "2026-12-27T03:00:00Z",
                ScheduleRecurrence::Once,
                DownloadFormat::Mp4,
                "720",
                &dl.to_string_lossy(),
                false,
            )
            .unwrap();

        let sch_deleted = coord
            .add_schedule(
                &store,
                "http://127.0.0.1/deleted.mp4",
                Some("Deleted Clip".to_string()),
                "2026-12-27T03:00:00Z",
                ScheduleRecurrence::Once,
                DownloadFormat::Mp4,
                "720",
                &dl.to_string_lossy(),
                true,
            )
            .unwrap();
        assert!(coord.cancel_or_delete_schedule(&store, &sch_deleted.id).unwrap());

        // Simulate sleep until 08:00:00Z with network initially offline.
        coord.network.set_test_offline(true);
        let t_0800 = DateTime::parse_from_rfc3339("2026-12-27T08:00:00Z")
            .unwrap()
            .timestamp_millis() as u64;
        coord.clock.set_wall_ms(t_0800);

        let mut fired_ids = Vec::new();
        // First wake broadcast while network is offline -> waiting_network, 0 fired.
        let r1 = coord
            .evaluate_due(&store, true, |s| {
                fired_ids.push(s.id.clone());
                Ok(100)
            })
            .unwrap();
        assert!(r1.enqueued_task_ids.is_empty());
        assert_eq!(r1.waiting_network_ids, vec![sch_active.id.clone()]);

        // Network returns + two duplicate resume broadcasts fire back-to-back!
        coord.network.set_test_offline(false);
        let r2 = coord
            .evaluate_due(&store, true, |s| {
                fired_ids.push(s.id.clone());
                Ok(101)
            })
            .unwrap();
        let r3 = coord
            .evaluate_due(&store, true, |s| {
                fired_ids.push(s.id.clone());
                Ok(102)
            })
            .unwrap();

        assert_eq!(r2.enqueued_task_ids, vec![101]);
        assert!(r3.enqueued_task_ids.is_empty());
        assert_eq!(fired_ids, vec![sch_active.id.clone()]);
        assert!(!fired_ids.contains(&sch_disabled.id));
        assert!(!fired_ids.contains(&sch_deleted.id));

        // Simulate restart at 08:05Z -> still 0 duplicates, next run moved to tomorrow 03:00Z!
        let coord2 = ScheduleCoordinator::new();
        coord2.clock.set_wall_ms(t_0800 + 300_000);
        let r4 = coord2
            .evaluate_due(&store, false, |s| {
                fired_ids.push(s.id.clone());
                Ok(103)
            })
            .unwrap();
        assert!(r4.enqueued_task_ids.is_empty());
        assert_eq!(fired_ids.len(), 1);
        let saved = store.load_schedules().unwrap();
        let updated = saved.iter().find(|s| s.id == sch_active.id).unwrap();
        assert!(updated.run_at_iso.starts_with("2026-12-28T03:00:00"));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn full_exit_surfaces_missed_schedules_review_without_silent_autofire() {
        let tmp = std::env::temp_dir().join(format!("rf_full_exit_{}", uuid::Uuid::new_v4().simple()));
        let dl = tmp.join("dl");
        std::fs::create_dir_all(&dl).unwrap();
        let store = AppStore::open_at(tmp.join("store")).unwrap();

        let coord = ScheduleCoordinator::new();
        let t_0830 = DateTime::parse_from_rfc3339("2026-12-27T08:30:00Z")
            .unwrap()
            .timestamp_millis() as u64;
        coord.clock.set_wall_ms(t_0830);

        let sch = coord
            .add_schedule(
                &store,
                "http://127.0.0.1/missed.mp4",
                Some("Missed Item".to_string()),
                "2026-12-27T09:00:00Z",
                ScheduleRecurrence::Once,
                DownloadFormat::Mp4,
                "1080",
                &dl.to_string_lossy(),
                true,
            )
            .unwrap();

        // Explicit Full Exit at 08:30Z
        coord.record_clean_full_exit(&store).unwrap();

        // Reopen at 10:30Z -> must surface missed review and NEVER silently enqueue!
        let coord2 = ScheduleCoordinator::new();
        let t_1030 = DateTime::parse_from_rfc3339("2026-12-27T10:30:00Z")
            .unwrap()
            .timestamp_millis() as u64;
        coord2.clock.set_wall_ms(t_1030);
        let missed = coord2.reconcile_on_startup(&store).unwrap();
        assert_eq!(missed.len(), 1);
        assert_eq!(missed[0].schedule_id, sch.id);

        // Periodic evaluation right after startup MUST NOT auto-fire!
        let mut auto_fired = 0usize;
        let eval = coord2
            .evaluate_due(&store, false, |_| {
                auto_fired += 1;
                Ok(1)
            })
            .unwrap();
        assert_eq!(auto_fired, 0);
        assert!(eval.enqueued_task_ids.is_empty());

        // User explicitly clicks Run Now -> enqueues exactly once and clears missed review.
        let mut manual_fired = 0usize;
        let (enq, rem) = coord2
            .resolve_missed_schedules(&store, "run", &[sch.id.clone()], |_| {
                manual_fired += 1;
                Ok(77)
            })
            .unwrap();
        assert_eq!(manual_fired, 1);
        assert_eq!(enq, vec![77]);
        assert!(rem.is_empty());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
