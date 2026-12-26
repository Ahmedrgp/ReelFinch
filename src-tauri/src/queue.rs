use crate::models::{NotificationBanner, QueueSnapshot, TaskRecord, TaskStatus};
use std::collections::HashMap;

/// Maintains O(1) incremental aggregate progress across flat and parent/child tasks.
pub struct QueueIndex {
    tasks: Vec<TaskRecord>,
    id_to_pos: HashMap<u64, usize>,
    child_count: HashMap<u64, usize>,
    leaf_contrib: HashMap<u64, f64>,
    contrib_sum: f64,
    leaf_count: usize,
    active_count: usize,
    verified_finished_count: usize,
    error_count: usize,
    next_task_id: u64,
    last_banner: Option<NotificationBanner>,
}

impl QueueIndex {
    pub fn from_tasks(next_task_id: u64, tasks: Vec<TaskRecord>) -> Self {
        let mut idx = Self {
            tasks: Vec::with_capacity(tasks.len()),
            id_to_pos: HashMap::with_capacity(tasks.len()),
            child_count: HashMap::new(),
            leaf_contrib: HashMap::with_capacity(tasks.len()),
            contrib_sum: 0.0,
            leaf_count: 0,
            active_count: 0,
            verified_finished_count: 0,
            error_count: 0,
            next_task_id: next_task_id.max(1),
            last_banner: None,
        };
        for task in tasks {
            idx.insert_existing(task);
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

    fn task_contribution(task: &TaskRecord) -> f64 {
        match task.status {
            TaskStatus::Finished => 1.0,
            TaskStatus::Downloading
            | TaskStatus::Processing
            | TaskStatus::Verifying
            | TaskStatus::Paused => (task.percent / 100.0).clamp(0.0, 1.0),
            TaskStatus::Extracting | TaskStatus::Cancelled | TaskStatus::Error => 0.0,
        }
    }

    fn is_leaf(&self, task_id: u64) -> bool {
        self.child_count.get(&task_id).copied().unwrap_or(0) == 0
    }

    pub fn insert_existing(&mut self, task: TaskRecord) {
        let id = task.task_id;
        if self.id_to_pos.contains_key(&id) {
            return;
        }
        self.next_task_id = self.next_task_id.max(id.saturating_add(1));

        // If this task attaches under a parent, remove the parent's leaf contribution if it was previously a leaf.
        if let Some(pid) = task.parent_task_id {
            let prev_children = self.child_count.get(&pid).copied().unwrap_or(0);
            if prev_children == 0 {
                if let Some(prev_c) = self.leaf_contrib.remove(&pid) {
                    self.contrib_sum -= prev_c;
                    self.leaf_count = self.leaf_count.saturating_sub(1);
                }
            }
            self.child_count.insert(pid, prev_children + 1);
        }

        if task.status.is_active() {
            self.active_count += 1;
        } else if task.status == TaskStatus::Finished {
            self.verified_finished_count += 1;
        } else if task.status == TaskStatus::Error {
            self.error_count += 1;
        }

        let pos = self.tasks.len();
        if self.is_leaf(id) {
            let c = Self::task_contribution(&task);
            self.leaf_contrib.insert(id, c);
            self.contrib_sum += c;
            self.leaf_count += 1;
        }
        self.id_to_pos.insert(id, pos);
        self.tasks.push(task);
    }

    pub fn update_task<F>(&mut self, task_id: u64, mutator: F) -> Option<TaskRecord>
    where
        F: FnOnce(&mut TaskRecord),
    {
        let pos = *self.id_to_pos.get(&task_id)?;
        let old_status = self.tasks[pos].status;
        mutator(&mut self.tasks[pos]);
        let new_status = self.tasks[pos].status;

        if old_status != new_status {
            if old_status.is_active() {
                self.active_count = self.active_count.saturating_sub(1);
            } else if old_status == TaskStatus::Finished {
                self.verified_finished_count = self.verified_finished_count.saturating_sub(1);
            } else if old_status == TaskStatus::Error {
                self.error_count = self.error_count.saturating_sub(1);
            }

            if new_status.is_active() {
                self.active_count += 1;
            } else if new_status == TaskStatus::Finished {
                self.verified_finished_count += 1;
            } else if new_status == TaskStatus::Error {
                self.error_count += 1;
            }
        }

        if self.is_leaf(task_id) {
            let new_c = Self::task_contribution(&self.tasks[pos]);
            let old_c = self.leaf_contrib.insert(task_id, new_c).unwrap_or(0.0);
            self.contrib_sum += new_c - old_c;
        }

        Some(self.tasks[pos].clone())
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

    /// O(1) overall queue progress computation.
    pub fn overall_percent(&self) -> f64 {
        if self.leaf_count == 0 {
            return 0.0;
        }
        ((self.contrib_sum / self.leaf_count as f64) * 100.0).clamp(0.0, 100.0)
    }

    pub fn snapshot(&self) -> QueueSnapshot {
        QueueSnapshot {
            tasks: self.tasks.clone(),
            overall_percent: self.overall_percent(),
            active_count: self.active_count,
            verified_finished_count: self.verified_finished_count,
            error_count: self.error_count,
            notification_banner: self.last_banner.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::DownloadFormat;

    fn sample_task(id: u64, parent: Option<u64>, status: TaskStatus, pct: f64) -> TaskRecord {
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
            updated_at_ms: 0,
        }
    }

    #[test]
    fn computes_leaf_progress_excluding_parent_wrappers() {
        let mut q = QueueIndex::from_tasks(
            1,
            vec![
                sample_task(1, None, TaskStatus::Downloading, 0.0),
                sample_task(2, Some(1), TaskStatus::Finished, 100.0),
                sample_task(3, Some(1), TaskStatus::Downloading, 50.0),
            ],
        );
        assert!((q.overall_percent() - 75.0).abs() < 0.01);
        q.update_task(3, |t| {
            t.status = TaskStatus::Finished;
            t.percent = 100.0;
        });
        assert!((q.overall_percent() - 100.0).abs() < 0.01);
    }

    #[test]
    fn does_not_count_error_as_finished() {
        let q = QueueIndex::from_tasks(
            1,
            vec![
                sample_task(1, None, TaskStatus::Finished, 100.0),
                sample_task(2, None, TaskStatus::Error, 0.0),
            ],
        );
        assert!((q.overall_percent() - 50.0).abs() < 0.01);
        let snap = q.snapshot();
        assert_eq!(snap.verified_finished_count, 1);
        assert_eq!(snap.error_count, 1);
    }
}
