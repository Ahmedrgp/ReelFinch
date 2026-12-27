use crate::error::AppError;
use crate::models::{
    ConflictPrompt, NotificationBanner, PostQueueAction, PowerActionStatus, QueueSnapshot,
    QueueSummary, TaskRecord, TaskStatus,
};
use std::collections::HashMap;

/// Injectable executor so automated tests never trigger real sleep/shutdown on the host.
pub trait PowerActionExecutor: Send + Sync {
    fn execute(&self, action: PostQueueAction) -> Result<String, AppError>;
}

pub struct SafeHostPowerExecutor;

impl PowerActionExecutor for SafeHostPowerExecutor {
    fn execute(&self, action: PostQueueAction) -> Result<String, AppError> {
        let dry_run = std::env::var("REELFINCH_POWER_ACTION_DRYRUN")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        if dry_run {
            return Ok(format!("dry_run:{action:?}"));
        }
        match action {
            PostQueueAction::None => Ok("none".to_string()),
            PostQueueAction::Exit => Ok("exit".to_string()),
            PostQueueAction::Sleep => Ok("sleep_requested_deferred_to_rf05".to_string()),
            PostQueueAction::Shutdown => Ok("shutdown_requested_deferred_to_rf05".to_string()),
        }
    }
}

/// Evaluate whether a post-queue power action is allowed under truthful queue summary rules.
pub fn evaluate_power_action(
    action: PostQueueAction,
    summary: &QueueSummary,
    allow_on_failure: bool,
    executor: &dyn PowerActionExecutor,
) -> Option<PowerActionStatus> {
    if action == PostQueueAction::None {
        return None;
    }
    if summary.total_leaf == 0 || summary.active > 0 || summary.queued > 0 || summary.paused > 0 {
        return None;
    }
    let has_failures = summary.failed > 0 || summary.cancelled > 0;
    if has_failures && !allow_on_failure {
        let reason = format!(
            "aborted_due_to_incomplete_items: failed={}, cancelled={}, succeeded={}, skipped={}",
            summary.failed, summary.cancelled, summary.succeeded, summary.skipped
        );
        return Some(PowerActionStatus {
            action,
            executed: false,
            skipped_reason: Some(reason.clone()),
            detail: reason,
        });
    }
    match executor.execute(action) {
        Ok(detail) => Some(PowerActionStatus {
            action,
            executed: true,
            skipped_reason: None,
            detail,
        }),
        Err(e) => Some(PowerActionStatus {
            action,
            executed: false,
            skipped_reason: Some("executor_error".to_string()),
            detail: e.message,
        }),
    }
}

#[derive(Debug, Clone, Default)]
struct LeafBucket {
    total: usize,
    active: usize,
    queued: usize,
    paused: usize,
    succeeded: usize,
    skipped: usize,
    failed: usize,
    cancelled: usize,
}

impl LeafBucket {
    fn add_status(&mut self, status: TaskStatus) {
        self.total += 1;
        match status {
            TaskStatus::Queued => self.queued += 1,
            TaskStatus::Extracting
            | TaskStatus::Downloading
            | TaskStatus::Processing
            | TaskStatus::Verifying => self.active += 1,
            TaskStatus::Paused => self.paused += 1,
            TaskStatus::Finished | TaskStatus::PartialFailure => self.succeeded += 1,
            TaskStatus::Skipped | TaskStatus::SkippedArchive => self.skipped += 1,
            TaskStatus::Error => self.failed += 1,
            TaskStatus::Cancelled => self.cancelled += 1,
        }
    }

    fn remove_status(&mut self, status: TaskStatus) {
        self.total = self.total.saturating_sub(1);
        match status {
            TaskStatus::Queued => self.queued = self.queued.saturating_sub(1),
            TaskStatus::Extracting
            | TaskStatus::Downloading
            | TaskStatus::Processing
            | TaskStatus::Verifying => self.active = self.active.saturating_sub(1),
            TaskStatus::Paused => self.paused = self.paused.saturating_sub(1),
            TaskStatus::Finished | TaskStatus::PartialFailure => {
                self.succeeded = self.succeeded.saturating_sub(1)
            }
            TaskStatus::Skipped | TaskStatus::SkippedArchive => {
                self.skipped = self.skipped.saturating_sub(1)
            }
            TaskStatus::Error => self.failed = self.failed.saturating_sub(1),
            TaskStatus::Cancelled => self.cancelled = self.cancelled.saturating_sub(1),
        }
    }

    fn to_summary(&self) -> QueueSummary {
        QueueSummary {
            total_leaf: self.total,
            active: self.active,
            queued: self.queued,
            paused: self.paused,
            succeeded: self.succeeded,
            skipped: self.skipped,
            failed: self.failed,
            cancelled: self.cancelled,
        }
    }

    fn derive_parent_status(&self) -> TaskStatus {
        if self.total == 0 {
            return TaskStatus::Queued;
        }
        if self.active > 0 || self.queued > 0 {
            return TaskStatus::Downloading;
        }
        if self.paused > 0 {
            return TaskStatus::Paused;
        }
        let ok_total = self.succeeded + self.skipped;
        if ok_total > 0 && self.failed == 0 && self.cancelled == 0 {
            TaskStatus::Finished
        } else if ok_total > 0 && (self.failed > 0 || self.cancelled > 0) {
            TaskStatus::PartialFailure
        } else if self.cancelled == self.total {
            TaskStatus::Cancelled
        } else if self.failed > 0 {
            TaskStatus::Error
        } else {
            TaskStatus::Cancelled
        }
    }
}

/// Maintains O(1) incremental leaf summaries, parent/child aggregate status, and progress percentage.
pub struct QueueIndex {
    tasks: Vec<TaskRecord>,
    id_to_pos: HashMap<u64, usize>,
    parent_buckets: HashMap<u64, LeafBucket>,
    global_leaves: LeafBucket,
    leaf_contrib: HashMap<u64, f64>,
    contrib_sum: f64,
    next_task_id: u64,
    last_banner: Option<NotificationBanner>,
    last_power_status: Option<PowerActionStatus>,
    pending_conflicts: Vec<ConflictPrompt>,
}

impl QueueIndex {
    pub fn from_tasks(next_task_id: u64, tasks: Vec<TaskRecord>) -> Self {
        let mut idx = Self {
            tasks: Vec::with_capacity(tasks.len()),
            id_to_pos: HashMap::with_capacity(tasks.len()),
            parent_buckets: HashMap::new(),
            global_leaves: LeafBucket::default(),
            leaf_contrib: HashMap::with_capacity(tasks.len()),
            contrib_sum: 0.0,
            next_task_id: next_task_id.max(1),
            last_banner: None,
            last_power_status: None,
            pending_conflicts: Vec::new(),
        };
        for task in tasks {
            idx.insert_existing(task);
        }
        // Recompute parent statuses once after bulk restore in case children arrived before parent.
        let parent_ids: Vec<u64> = idx.parent_buckets.keys().copied().collect();
        for pid in parent_ids {
            idx.sync_parent_record(pid);
        }
        idx
    }

    pub fn next_task_id(&self) -> u64 {
        self.next_task_id
    }

    pub fn allocate_task_id(&mut self) -> u64 {
        let id = self.next_task_id;
        self.next_task_id = self.next_task_id.saturating_add(1);
        id
    }

    pub fn tasks(&self) -> &[TaskRecord] {
        &self.tasks
    }

    pub fn get(&self, task_id: u64) -> Option<&TaskRecord> {
        self.id_to_pos.get(&task_id).and_then(|&pos| self.tasks.get(pos))
    }

    pub fn set_banner(&mut self, banner: Option<NotificationBanner>) {
        self.last_banner = banner;
    }

    pub fn set_power_status(&mut self, status: Option<PowerActionStatus>) {
        self.last_power_status = status;
    }

    pub fn set_pending_conflict(&mut self, prompt: ConflictPrompt) {
        self.pending_conflicts.retain(|c| c.task_id != prompt.task_id);
        self.pending_conflicts.push(prompt);
    }

    pub fn remove_pending_conflict(&mut self, task_id: u64) {
        self.pending_conflicts.retain(|c| c.task_id != task_id);
    }

    pub fn pending_conflicts(&self) -> &[ConflictPrompt] {
        &self.pending_conflicts
    }

    fn task_contribution(task: &TaskRecord) -> f64 {
        match task.status {
            TaskStatus::Finished | TaskStatus::Skipped | TaskStatus::SkippedArchive => 1.0,
            TaskStatus::Downloading
            | TaskStatus::Processing
            | TaskStatus::Verifying
            | TaskStatus::Paused => (task.percent / 100.0).clamp(0.0, 1.0),
            TaskStatus::Queued
            | TaskStatus::Extracting
            | TaskStatus::PartialFailure
            | TaskStatus::Cancelled
            | TaskStatus::Error => 0.0,
        }
    }

    pub fn is_parent_task(&self, task_id: u64) -> bool {
        if let Some(b) = self.parent_buckets.get(&task_id) {
            if b.total > 0 {
                return true;
            }
        }
        self.get(task_id).map(|t| t.is_parent).unwrap_or(false)
    }

    pub fn is_leaf(&self, task_id: u64) -> bool {
        !self.is_parent_task(task_id)
    }

    pub fn summary(&self) -> QueueSummary {
        self.global_leaves.to_summary()
    }

    pub fn insert_existing(&mut self, task: TaskRecord) {
        let id = task.task_id;
        if self.id_to_pos.contains_key(&id) {
            return;
        }
        self.next_task_id = self.next_task_id.max(id.saturating_add(1));

        // If attaching under a parent, ensure that parent stops counting as a leaf.
        if let Some(pid) = task.parent_task_id {
            let became_parent = self
                .parent_buckets
                .get(&pid)
                .map(|b| b.total == 0)
                .unwrap_or(true);
            if became_parent {
                if let Some(prev_c) = self.leaf_contrib.remove(&pid) {
                    self.contrib_sum -= prev_c;
                    if let Some(&ppos) = self.id_to_pos.get(&pid) {
                        self.global_leaves.remove_status(self.tasks[ppos].status);
                        self.tasks[ppos].is_parent = true;
                    }
                }
            }
            self.parent_buckets
                .entry(pid)
                .or_default()
                .add_status(task.status);
        }

        let pos = self.tasks.len();
        let treat_as_leaf = !task.is_parent
            && self
                .parent_buckets
                .get(&id)
                .map(|b| b.total == 0)
                .unwrap_or(true);
        if treat_as_leaf {
            let c = Self::task_contribution(&task);
            self.leaf_contrib.insert(id, c);
            self.contrib_sum += c;
            self.global_leaves.add_status(task.status);
        }
        let parent_opt = task.parent_task_id;
        self.id_to_pos.insert(id, pos);
        self.tasks.push(task);

        if let Some(pid) = parent_opt {
            self.sync_parent_record(pid);
        }
    }

    pub fn update_task<F>(&mut self, task_id: u64, mutator: F) -> Option<TaskRecord>
    where
        F: FnOnce(&mut TaskRecord),
    {
        let pos = *self.id_to_pos.get(&task_id)?;
        let old_status = self.tasks[pos].status;
        let parent_opt = self.tasks[pos].parent_task_id;
        let was_leaf = self.leaf_contrib.contains_key(&task_id);

        mutator(&mut self.tasks[pos]);
        let new_status = self.tasks[pos].status;

        if was_leaf {
            if old_status != new_status {
                self.global_leaves.remove_status(old_status);
                self.global_leaves.add_status(new_status);
                if let Some(pid) = parent_opt {
                    let bucket = self.parent_buckets.entry(pid).or_default();
                    bucket.remove_status(old_status);
                    bucket.add_status(new_status);
                }
            }
            let new_c = Self::task_contribution(&self.tasks[pos]);
            let old_c = self.leaf_contrib.insert(task_id, new_c).unwrap_or(0.0);
            self.contrib_sum += new_c - old_c;
        }

        if let Some(pid) = parent_opt {
            self.sync_parent_record(pid);
        }

        Some(self.tasks[pos].clone())
    }

    fn sync_parent_record(&mut self, parent_id: u64) {
        let Some(&ppos) = self.id_to_pos.get(&parent_id) else {
            return;
        };
        let Some(bucket) = self.parent_buckets.get(&parent_id) else {
            return;
        };
        let summary = bucket.to_summary();
        let derived_status = bucket.derive_parent_status();
        let pct = if summary.total_leaf == 0 {
            0.0
        } else {
            (((summary.succeeded + summary.skipped) as f64 / summary.total_leaf as f64) * 100.0)
                .clamp(0.0, 100.0)
        };
        let parent = &mut self.tasks[ppos];
        parent.is_parent = true;
        parent.status = derived_status;
        parent.percent = pct;
        parent.child_summary = Some(summary);
        if derived_status.is_terminal() || derived_status == TaskStatus::Paused {
            parent.speed_bps = None;
            parent.eta_secs = if derived_status == TaskStatus::Finished {
                Some(0.0)
            } else {
                None
            };
        }
    }

    pub fn move_task(&mut self, task_id: u64, delta: isize) -> bool {
        let Some(&pos) = self.id_to_pos.get(&task_id) else {
            return false;
        };
        let target = if delta < 0 {
            pos.saturating_sub(delta.unsigned_abs())
        } else {
            (pos + delta as usize).min(self.tasks.len().saturating_sub(1))
        };
        if target == pos {
            return false;
        }
        let item = self.tasks.remove(pos);
        self.tasks.insert(target, item);
        let lo = pos.min(target);
        let hi = pos.max(target);
        for i in lo..=hi {
            self.id_to_pos.insert(self.tasks[i].task_id, i);
        }
        true
    }

    pub fn remove_task(&mut self, task_id: u64) -> Option<TaskRecord> {
        let &pos = self.id_to_pos.get(&task_id)?;
        // Reject removing a parent while it still has children (or collect cleanly via caller).
        if self.parent_buckets.get(&task_id).map(|b| b.total > 0).unwrap_or(false) {
            return None;
        }
        let removed = self.tasks.remove(pos);
        self.id_to_pos.remove(&task_id);
        for i in pos..self.tasks.len() {
            self.id_to_pos.insert(self.tasks[i].task_id, i);
        }
        if let Some(prev_c) = self.leaf_contrib.remove(&task_id) {
            self.contrib_sum -= prev_c;
            self.global_leaves.remove_status(removed.status);
        }
        if let Some(pid) = removed.parent_task_id {
            if let Some(bucket) = self.parent_buckets.get_mut(&pid) {
                bucket.remove_status(removed.status);
            }
            self.sync_parent_record(pid);
        }
        self.remove_pending_conflict(task_id);
        Some(removed)
    }

    pub fn clear_finished(&mut self) -> usize {
        let removable: Vec<u64> = self
            .tasks
            .iter()
            .filter(|t| {
                !self.is_parent_task(t.task_id)
                    && matches!(
                        t.status,
                        TaskStatus::Finished
                            | TaskStatus::Skipped
                            | TaskStatus::SkippedArchive
                            | TaskStatus::Cancelled
                    )
            })
            .map(|t| t.task_id)
            .collect();
        let mut count = 0usize;
        for id in removable {
            if self.remove_task(id).is_some() {
                count += 1;
            }
        }
        // Remove empty parent wrappers whose children were all cleared.
        let empty_parents: Vec<u64> = self
            .tasks
            .iter()
            .filter(|t| {
                t.is_parent
                    && self
                        .parent_buckets
                        .get(&t.task_id)
                        .map(|b| b.total == 0)
                        .unwrap_or(true)
            })
            .map(|t| t.task_id)
            .collect();
        for pid in empty_parents {
            self.parent_buckets.remove(&pid);
            let _ = self.remove_task(pid);
        }
        count
    }

    pub fn next_queued_leaf_ids(&self, max_slots: usize) -> Vec<u64> {
        if max_slots == 0 {
            return Vec::new();
        }
        self.tasks
            .iter()
            .filter(|t| !self.is_parent_task(t.task_id) && t.status == TaskStatus::Queued)
            .take(max_slots)
            .map(|t| t.task_id)
            .collect()
    }

    pub fn active_leaf_count(&self) -> usize {
        self.global_leaves.active
    }

    pub fn retry_failed_only_ids(&self) -> Vec<u64> {
        self.tasks
            .iter()
            .filter(|t| !self.is_parent_task(t.task_id) && t.status == TaskStatus::Error)
            .map(|t| t.task_id)
            .collect()
    }

    pub fn overall_percent(&self) -> f64 {
        if self.global_leaves.total == 0 {
            return 0.0;
        }
        ((self.contrib_sum / self.global_leaves.total as f64) * 100.0).clamp(0.0, 100.0)
    }

    pub fn snapshot(&self) -> QueueSnapshot {
        let summary = self.summary();
        QueueSnapshot {
            tasks: self.tasks.clone(),
            overall_percent: self.overall_percent(),
            active_count: summary.active + summary.queued,
            verified_finished_count: summary.succeeded,
            error_count: summary.failed,
            summary,
            notification_banner: self.last_banner.clone(),
            power_action_status: self.last_power_status.clone(),
            pending_conflicts: self.pending_conflicts.clone(),
        }
    }
}

pub fn allocate_worker_rate_limit_bps(total_kbps: u32, active_workers: usize) -> Option<u64> {
    if total_kbps == 0 {
        return None;
    }
    let total_bps = (total_kbps as u64).saturating_mul(1024);
    let div = active_workers.max(1) as u64;
    Some((total_bps / div).max(1024))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ConflictPolicy, DownloadFormat};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    struct CountingExecutor(Arc<AtomicUsize>);
    impl PowerActionExecutor for CountingExecutor {
        fn execute(&self, action: PostQueueAction) -> Result<String, AppError> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(format!("mock:{action:?}"))
        }
    }

    fn make_task(id: u64, parent: Option<u64>, is_parent: bool, status: TaskStatus, pct: f64) -> TaskRecord {
        TaskRecord {
            task_id: id,
            attempt_id: format!("a{id}"),
            title: format!("Item {id}"),
            url: "http://127.0.0.1/v.mp4".to_string(),
            format: DownloadFormat::Mp4,
            dest_dir: "D:\\tmp".to_string(),
            status,
            percent: pct,
            downloaded_bytes: 0,
            total_bytes: None,
            speed_bps: None,
            eta_secs: None,
            filepath: None,
            file_size_bytes: None,
            error_detail: None,
            parent_task_id: parent,
            is_parent,
            child_summary: None,
            use_archive: false,
            conflict_policy: ConflictPolicy::Rename,
            quality_override: None,
            options: crate::models::DownloadOptions::default(),
            duplicate_key: None,
            updated_at_ms: 0,
        }
    }

    #[test]
    fn partial_failure_1_of_100_never_reports_finished_or_powers_off() {
        let mut tasks = vec![make_task(1, None, true, TaskStatus::Queued, 0.0)];
        tasks.push(make_task(2, Some(1), false, TaskStatus::Finished, 100.0));
        for i in 3..=101 {
            tasks.push(make_task(i, Some(1), false, TaskStatus::Error, 0.0));
        }
        let q = QueueIndex::from_tasks(1, tasks);
        let parent = q.get(1);
        assert_eq!(parent.map(|p| p.status), Some(TaskStatus::PartialFailure));
        let sum = q.summary();
        assert_eq!(sum.total_leaf, 100);
        assert_eq!(sum.succeeded, 1);
        assert_eq!(sum.failed, 99);
        assert!((q.overall_percent() - 1.0).abs() < 0.01);

        let calls = Arc::new(AtomicUsize::new(0));
        let exec = CountingExecutor(Arc::clone(&calls));
        let pa = evaluate_power_action(PostQueueAction::Shutdown, &sum, false, &exec);
        assert!(pa.as_ref().map(|p| !p.executed).unwrap_or(false));
        assert_eq!(calls.load(Ordering::SeqCst), 0);

        // Explicit opt-in executes power action
        let pa_opt = evaluate_power_action(PostQueueAction::Shutdown, &sum, true, &exec);
        assert!(pa_opt.as_ref().map(|p| p.executed).unwrap_or(false));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn all_failed_all_cancelled_and_retry_failed_only() {
        let mut q = QueueIndex::from_tasks(
            1,
            vec![
                make_task(1, None, true, TaskStatus::Queued, 0.0),
                make_task(2, Some(1), false, TaskStatus::Finished, 100.0),
                make_task(3, Some(1), false, TaskStatus::Error, 0.0),
                make_task(4, Some(1), false, TaskStatus::Error, 0.0),
            ],
        );
        assert_eq!(q.retry_failed_only_ids(), vec![3, 4]);
        assert_eq!(q.get(1).map(|p| p.status), Some(TaskStatus::PartialFailure));

        q.update_task(2, |t| t.status = TaskStatus::Error);
        assert_eq!(q.get(1).map(|p| p.status), Some(TaskStatus::Error));

        q.update_task(2, |t| t.status = TaskStatus::Cancelled);
        q.update_task(3, |t| t.status = TaskStatus::Cancelled);
        q.update_task(4, |t| t.status = TaskStatus::Cancelled);
        assert_eq!(q.get(1).map(|p| p.status), Some(TaskStatus::Cancelled));

        assert_eq!(allocate_worker_rate_limit_bps(1000, 4), Some(256_000));
        assert_eq!(allocate_worker_rate_limit_bps(0, 4), None);
    }
}
