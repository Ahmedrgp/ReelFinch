//! One pause implementation for the queue view, the tray, the jump list, updates, and shutdown.
//!
//! A download counts as paused only once nothing can run for that attempt: either no worker ever
//! claimed it, or its worker has returned. Queue and control locks are held only to read or flip
//! state, never while a process is being stopped or waited on.

use crate::error::AppError;
use crate::models::{Language, TaskStatus};
use crate::queue::QueueIndex;
use crate::store::now_ms;
use crate::ytdlp::TaskControl;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long a pause may wait for the running processes to go away before reporting failure.
pub const PAUSE_CONFIRM_TIMEOUT: Duration = Duration::from_secs(5);
/// Closing the app waits less, because Windows ends the job's processes with the app.
pub const SHUTDOWN_CONFIRM_TIMEOUT: Duration = Duration::from_secs(3);
const RETRY_EVERY: Duration = Duration::from_millis(250);

pub type Controls = Mutex<HashMap<u64, Arc<TaskControl>>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PauseTarget {
    All,
    /// One download, or every download of a group when the id is a group.
    Task(u64),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PauseReport {
    /// Downloads that are paused now because of this request.
    pub paused: Vec<u64>,
    /// Downloads whose worker is still alive. They keep their real status.
    pub still_running: Vec<u64>,
    /// Last reason Windows gave for refusing to stop a process.
    pub stop_error: Option<String>,
}

struct Stopping {
    task_id: u64,
    attempt_id: String,
    control: Arc<TaskControl>,
}

/// Pause `target`, calling `on_acknowledged` after queued items are paused and before any wait.
pub fn pause_tasks(
    queue: &Mutex<QueueIndex>,
    controls: &Controls,
    target: PauseTarget,
    timeout: Duration,
    on_acknowledged: impl FnOnce(),
) -> Result<PauseReport, AppError> {
    let mut report = PauseReport::default();
    let mut stopping: Vec<Stopping> = Vec::new();
    {
        // Same lock order as the scheduler, so no queued item can be claimed between the two reads.
        let mut q = queue
            .lock()
            .map_err(|_| AppError::internal("queue lock poisoned"))?;
        let ctrls = controls
            .lock()
            .map_err(|_| AppError::internal("controls lock poisoned"))?;
        let wanted: Vec<(u64, TaskStatus, String)> = q
            .tasks()
            .iter()
            .filter(|t| !t.is_parent && t.status.is_queued_or_active())
            .filter(|t| match target {
                PauseTarget::All => true,
                PauseTarget::Task(id) => t.task_id == id || t.parent_task_id == Some(id),
            })
            .map(|t| (t.task_id, t.status, t.attempt_id.clone()))
            .collect();
        for (task_id, status, attempt_id) in wanted {
            match ctrls.get(&task_id) {
                Some(control) if status.is_active() => {
                    control.request_pause();
                    stopping.push(Stopping {
                        task_id,
                        attempt_id,
                        control: Arc::clone(control),
                    });
                }
                _ => {
                    set_paused(&mut q, task_id);
                    report.paused.push(task_id);
                }
            }
        }
    }
    on_acknowledged();
    if stopping.is_empty() {
        return Ok(report);
    }

    let deadline = Instant::now() + timeout;
    loop {
        let running: Vec<&Stopping> = stopping.iter().filter(|s| !s.control.is_finished()).collect();
        let Some(first) = running.first() else { break };
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        for s in &running {
            if let Err(e) = s.control.terminate_job() {
                report.stop_error = Some(e.message);
            }
        }
        first.control.wait_finished(left.min(RETRY_EVERY));
    }

    let q = queue
        .lock()
        .map_err(|_| AppError::internal("queue lock poisoned"))?;
    for s in &stopping {
        let finished = s.control.is_finished();
        if !finished {
            s.control.withdraw_pause();
        }
        // A removed, retried, finished, or cancelled download is no longer ours to report on.
        let Some(task) = q.get(s.task_id).filter(|t| t.attempt_id == s.attempt_id) else {
            continue;
        };
        if task.status == TaskStatus::Paused {
            report.paused.push(s.task_id);
        } else if !finished && task.status.is_active() {
            report.still_running.push(s.task_id);
        }
    }
    Ok(report)
}

fn set_paused(q: &mut QueueIndex, task_id: u64) {
    q.update_task(task_id, |t| {
        t.status = TaskStatus::Paused;
        t.speed_bps = None;
        t.eta_secs = None;
        t.updated_at_ms = now_ms();
    });
}

/// What to tell the person when a pause did not fully work. Names no file.
pub fn pause_problem_text(lang: Language, report: &PauseReport, saved: bool) -> Option<String> {
    let running = report.still_running.len();
    let paused = report.paused.len();
    let text = match (lang, running, paused) {
        (_, 0, _) if saved => return None,
        (Language::En, 0, _) => {
            "Downloads are paused, but the queue could not be saved. Open ReelFinch and choose Retry save.".to_string()
        }
        (Language::Ar, 0, _) => {
            "توقفت التنزيلات مؤقتًا، لكن تعذر حفظ الطابور. افتح ReelFinch واختر إعادة محاولة الحفظ.".to_string()
        }
        (Language::En, 1, 0) => {
            "This download could not be paused and is still running. Try again.".to_string()
        }
        (Language::Ar, 1, 0) => {
            "تعذر إيقاف التنزيل مؤقتًا، وما زال يعمل. أعد المحاولة.".to_string()
        }
        (Language::En, r, 0) => format!("{r} downloads could not be paused and are still running. Try again."),
        (Language::Ar, r, 0) => format!("تعذر الإيقاف المؤقت، وما زالت تنزيلات تعمل: {r}. أعد المحاولة."),
        (Language::En, r, p) => format!("Paused: {p}. Still running: {r}. Try again."),
        (Language::Ar, r, p) => format!("تم إيقافها مؤقتًا: {p}. ما زالت تعمل: {r}. أعد المحاولة."),
    };
    let save = match lang {
        _ if saved || running == 0 => "",
        Language::En => " The queue could not be saved either.",
        Language::Ar => " وتعذر حفظ الطابور أيضًا.",
    };
    Some(text + save)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::models::{ConflictPolicy, DownloadFormat, DownloadOptions, TaskRecord};
    use crate::store::AppStore;
    use crate::ytdlp::{run_ytdlp_attempt, AttemptEnd};
    use std::path::Path;
    use std::thread::{self, JoinHandle};
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};

    fn record(id: u64, parent: Option<u64>, status: TaskStatus) -> TaskRecord {
        TaskRecord {
            task_id: id,
            attempt_id: format!("a{id}"),
            title: format!("Item {id}"),
            url: "http://127.0.0.1/v.mp4".into(),
            format: DownloadFormat::Mp4,
            dest_dir: String::new(),
            status,
            percent: 10.0,
            downloaded_bytes: 0,
            total_bytes: None,
            speed_bps: Some(5.0),
            eta_secs: Some(5.0),
            filepath: None,
            file_size_bytes: None,
            error_detail: None,
            parent_task_id: parent,
            is_parent: false,
            child_summary: None,
            use_archive: false,
            conflict_policy: ConflictPolicy::Rename,
            quality_override: None,
            options: DownloadOptions::default(),
            duplicate_key: None,
            updated_at_ms: 0,
        }
    }

    struct Lab {
        queue: Arc<Mutex<QueueIndex>>,
        controls: Arc<Controls>,
    }

    /// One real attempt: the production runner, a real child process, and the same ending order
    /// the scheduler uses (decide, update the entry if still owned, release).
    struct Attempt {
        control: Arc<TaskControl>,
        pid: u32,
        worker: JoinHandle<()>,
    }

    impl Lab {
        fn new(tasks: Vec<TaskRecord>) -> Self {
            Self {
                queue: Arc::new(Mutex::new(QueueIndex::from_tasks(100, tasks))),
                controls: Arc::default(),
            }
        }
        fn status(&self, id: u64) -> TaskStatus {
            self.queue.lock().unwrap().get(id).unwrap().status
        }
        fn pause(&self, target: PauseTarget, ms: u64) -> PauseReport {
            pause_tasks(&self.queue, &self.controls, target, Duration::from_millis(ms), || {}).unwrap()
        }
        fn run(&self, id: u64, seconds: u32) -> Attempt {
            let control = Arc::new(TaskControl::new());
            self.controls.lock().unwrap().insert(id, Arc::clone(&control));
            let (queue, controls, c) =
                (Arc::clone(&self.queue), Arc::clone(&self.controls), Arc::clone(&control));
            let attempt_id = self.queue.lock().unwrap().get(id).unwrap().attempt_id.clone();
            let worker = thread::spawn(move || {
                let args = ["-n".to_string(), (seconds + 1).to_string(), "127.0.0.1".to_string()];
                let out =
                    run_ytdlp_attempt(Path::new("C:\\Windows\\System32\\PING.EXE"), &args, &c, |_| {})
                        .unwrap();
                let status = match c.conclude(Some(out.exit_code)) {
                    AttemptEnd::Completed => TaskStatus::Finished,
                    AttemptEnd::Paused => TaskStatus::Paused,
                    AttemptEnd::Cancelled => TaskStatus::Cancelled,
                };
                let mut q = queue.lock().unwrap();
                if q.get(id).is_some_and(|t| t.attempt_id == attempt_id) {
                    q.update_task(id, |t| t.status = status);
                }
                drop(q);
                controls.lock().unwrap().remove(&id);
                c.finish();
            });
            let start = Instant::now();
            let pid = loop {
                if let Some(pid) = control.active_pids().unwrap().first() {
                    break *pid;
                }
                assert!(start.elapsed() < Duration::from_secs(5), "child did not start");
                thread::sleep(Duration::from_millis(5));
            };
            Attempt { control, pid, worker }
        }
    }

    fn alive(pid: u32) -> bool {
        unsafe {
            let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if h.is_null() {
                return false;
            }
            let running = WaitForSingleObject(h, 0) == WAIT_TIMEOUT;
            CloseHandle(h);
            running
        }
    }

    #[test]
    fn running_download_is_paused_only_after_its_process_is_gone() {
        let lab = Lab::new(vec![record(1, None, TaskStatus::Downloading)]);
        let a = lab.run(1, 30);
        assert!(alive(a.pid));
        let report = lab.pause(PauseTarget::Task(1), 5000);
        assert_eq!(report, PauseReport { paused: vec![1], ..Default::default() });
        assert!(!alive(a.pid));
        assert_eq!(lab.status(1), TaskStatus::Paused);
        assert!(lab.controls.lock().unwrap().is_empty());
        a.worker.join().unwrap();
    }

    #[test]
    fn refused_termination_keeps_the_real_status_and_can_be_retried() {
        let lab = Lab::new(vec![record(1, None, TaskStatus::Downloading)]);
        let a = lab.run(1, 30);
        a.control.refuse_termination(true);
        let report = lab.pause(PauseTarget::Task(1), 700);
        assert_eq!((report.paused.len(), &report.still_running), (0, &vec![1]));
        assert!(report.stop_error.as_deref().unwrap().contains("win32 error 5"), "{report:?}");
        assert!(alive(a.pid));
        assert_eq!(lab.status(1), TaskStatus::Downloading);
        assert!(!a.control.pause_requested.load(std::sync::atomic::Ordering::Acquire));

        a.control.refuse_termination(false);
        let report = lab.pause(PauseTarget::Task(1), 5000);
        assert_eq!(report.paused, vec![1]);
        assert!(!alive(a.pid));
        assert_eq!(lab.status(1), TaskStatus::Paused);
        a.worker.join().unwrap();
    }

    #[test]
    fn a_finish_that_beats_a_refused_pause_is_kept() {
        let lab = Lab::new(vec![record(1, None, TaskStatus::Downloading)]);
        let a = lab.run(1, 1);
        a.control.refuse_termination(true);
        let report = lab.pause(PauseTarget::Task(1), 5000);
        assert!(report.paused.is_empty() && report.still_running.is_empty(), "{report:?}");
        assert_eq!(lab.status(1), TaskStatus::Finished);
        a.worker.join().unwrap();
    }

    #[test]
    fn partial_bulk_pause_counts_each_download_truthfully() {
        let mut done = record(5, None, TaskStatus::Finished);
        done.percent = 100.0;
        let lab = Lab::new(vec![
            record(1, None, TaskStatus::Downloading),
            record(2, None, TaskStatus::Downloading),
            record(3, None, TaskStatus::Queued),
            record(4, None, TaskStatus::Cancelled),
            done,
        ]);
        let (a, b) = (lab.run(1, 30), lab.run(2, 30));
        b.control.refuse_termination(true);
        let mut report = lab.pause(PauseTarget::All, 1200);
        report.paused.sort();
        assert_eq!((report.paused.as_slice(), report.still_running.as_slice()), (&[1, 3][..], &[2][..]));
        assert!(!alive(a.pid) && alive(b.pid));
        let states: Vec<_> = (1..=5).map(|i| lab.status(i)).collect();
        assert_eq!(
            states,
            [
                TaskStatus::Paused,
                TaskStatus::Downloading,
                TaskStatus::Paused,
                TaskStatus::Cancelled,
                TaskStatus::Finished
            ]
        );
        b.control.refuse_termination(false);
        assert_eq!(lab.pause(PauseTarget::All, 5000).paused, vec![2]);
        a.worker.join().unwrap();
        b.worker.join().unwrap();
    }

    #[test]
    fn launching_worker_is_not_called_paused_until_it_returns() {
        let lab = Lab::new(vec![record(1, None, TaskStatus::Extracting)]);
        let control = Arc::new(TaskControl::new());
        lab.controls.lock().unwrap().insert(1, Arc::clone(&control));
        // No process handle yet, and the worker does not answer in time.
        let report = lab.pause(PauseTarget::Task(1), 300);
        assert_eq!(report.still_running, vec![1]);
        assert_eq!(lab.status(1), TaskStatus::Extracting);
        // The request survives, so the worker still stops before it starts a process.
        assert_eq!(control.conclude_if_stopped(), Some(AttemptEnd::Paused));
    }

    #[test]
    fn queued_items_and_groups_are_acknowledged_without_waiting() {
        let mut group = record(10, None, TaskStatus::Queued);
        group.is_parent = true;
        let lab = Lab::new(vec![
            group,
            record(11, Some(10), TaskStatus::Queued),
            record(12, Some(10), TaskStatus::Finished),
            record(13, None, TaskStatus::Queued),
        ]);
        let t = Instant::now();
        let mut acknowledged = false;
        let report = pause_tasks(
            &lab.queue,
            &lab.controls,
            PauseTarget::Task(10),
            Duration::from_secs(5),
            || acknowledged = true,
        )
        .unwrap();
        assert!(acknowledged && t.elapsed() < Duration::from_millis(200));
        assert_eq!(report.paused, vec![11]);
        assert_eq!(lab.status(12), TaskStatus::Finished);
        assert_eq!(lab.status(13), TaskStatus::Queued);
        assert_eq!(lab.pause(PauseTarget::Task(999), 100), PauseReport::default());
    }

    #[test]
    fn a_retried_or_removed_entry_is_left_alone() {
        let lab = Lab::new(vec![
            record(1, None, TaskStatus::Downloading),
            record(2, None, TaskStatus::Downloading),
        ]);
        let (a, b) = (lab.run(1, 30), lab.run(2, 30));
        a.control.refuse_termination(true);
        b.control.refuse_termination(true);
        let (queue, controls) = (Arc::clone(&lab.queue), Arc::clone(&lab.controls));
        let pausing = thread::spawn(move || {
            pause_tasks(&queue, &controls, PauseTarget::All, Duration::from_millis(900), || {}).unwrap()
        });
        thread::sleep(Duration::from_millis(200));
        {
            let mut q = lab.queue.lock().unwrap();
            q.update_task(1, |t| {
                t.attempt_id = "newer".into();
                t.status = TaskStatus::Queued;
            });
            q.remove_task(2);
        }
        let report = pausing.join().unwrap();
        assert!(report.paused.is_empty() && report.still_running.is_empty(), "{report:?}");
        assert_eq!(lab.status(1), TaskStatus::Queued);
        for x in [a, b] {
            x.control.refuse_termination(false);
            x.control.terminate_job().unwrap();
            x.worker.join().unwrap();
        }
        assert_eq!(lab.status(1), TaskStatus::Queued, "a late worker must not touch the new attempt");
    }

    #[test]
    fn double_click_agrees_and_the_queue_stays_usable_while_waiting() {
        let lab = Lab::new(vec![record(1, None, TaskStatus::Downloading)]);
        let a = lab.run(1, 30);
        a.control.refuse_termination(true);
        let clicks: Vec<_> = (0..2)
            .map(|_| {
                let (queue, controls) = (Arc::clone(&lab.queue), Arc::clone(&lab.controls));
                thread::spawn(move || {
                    pause_tasks(&queue, &controls, PauseTarget::Task(1), Duration::from_secs(5), || {})
                        .unwrap()
                })
            })
            .collect();
        thread::sleep(Duration::from_millis(100));
        for _ in 0..40 {
            let t = Instant::now();
            drop(lab.queue.lock().unwrap());
            drop(lab.controls.lock().unwrap());
            assert!(t.elapsed() < Duration::from_millis(50), "{:?}", t.elapsed());
            thread::sleep(Duration::from_millis(5));
        }
        a.control.refuse_termination(false);
        for c in clicks {
            assert_eq!(c.join().unwrap().paused, vec![1]);
        }
        assert!(!alive(a.pid));
        a.worker.join().unwrap();
    }

    #[test]
    fn a_claim_racing_a_pause_never_leaves_a_paused_entry_with_a_worker() {
        for _ in 0..200 {
            let lab = Lab::new((1..=4).map(|i| record(i, None, TaskStatus::Queued)).collect());
            let (queue, controls) = (Arc::clone(&lab.queue), Arc::clone(&lab.controls));
            let scheduler = thread::spawn(move || {
                let mut workers = Vec::new();
                let mut q = queue.lock().unwrap();
                let mut c = controls.lock().unwrap();
                for id in q.next_queued_leaf_ids(4) {
                    let control = Arc::new(TaskControl::new());
                    c.insert(id, Arc::clone(&control));
                    q.update_task(id, |t| t.status = TaskStatus::Extracting);
                    let (queue, controls) = (Arc::clone(&queue), Arc::clone(&controls));
                    workers.push(thread::spawn(move || {
                        while control.conclude_if_stopped().is_none() {
                            thread::yield_now();
                        }
                        queue.lock().unwrap().update_task(id, |t| t.status = TaskStatus::Paused);
                        controls.lock().unwrap().remove(&id);
                        control.finish();
                    }));
                }
                drop((c, q));
                workers
            });
            let report = lab.pause(PauseTarget::All, 5000);
            let workers = scheduler.join().unwrap();
            assert_eq!(report.paused.len(), 4, "{report:?}");
            // Either the pause came first and nothing was claimed, or every worker has returned.
            assert!(lab.controls.lock().unwrap().is_empty());
            for w in workers {
                w.join().unwrap();
            }
        }
    }

    #[test]
    fn a_failed_save_keeps_the_paused_state_and_a_later_save_survives_restart() {
        let dir = std::env::temp_dir().join(format!("rf30_pause_{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let store = AppStore::open_at(dir.clone()).unwrap();
        let lab = Lab::new(vec![record(1, None, TaskStatus::Downloading)]);
        let a = lab.run(1, 30);
        let report = lab.pause(PauseTarget::All, 5000);
        a.worker.join().unwrap();

        let save = || {
            let q = lab.queue.lock().unwrap();
            store.save_queue(q.next_task_id(), q.tasks())
        };
        // A folder in the way of the queue file makes the real save fail.
        std::fs::create_dir_all(store.queue_path.join("blocked")).unwrap();
        assert!(save().is_err());
        assert_eq!(lab.status(1), TaskStatus::Paused);
        let text = pause_problem_text(Language::En, &report, false).unwrap();
        assert!(text.contains("could not be saved") && text.contains("Retry save"));

        std::fs::remove_dir_all(&store.queue_path).unwrap();
        save().unwrap();
        let (_, restored) = AppStore::open_at(dir.clone()).unwrap().load_queue().unwrap();
        assert_eq!(restored[0].status, TaskStatus::Paused);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn notices_exist_only_for_real_problems_in_both_languages() {
        let report = |paused: usize, running: usize| PauseReport {
            paused: vec![0; paused],
            still_running: vec![0; running],
            stop_error: Some("win32 error 5".into()),
        };
        for lang in [Language::En, Language::Ar] {
            assert_eq!(pause_problem_text(lang, &report(3, 0), true), None);
            for (r, saved) in [
                (report(1, 0), false),
                (report(0, 1), true),
                (report(0, 4), true),
                (report(2, 1), true),
                (report(2, 1), false),
            ] {
                let text = pause_problem_text(lang, &r, saved).unwrap();
                assert!(!text.contains("win32") && !text.contains(['\u{2013}', '\u{2014}']), "{text}");
            }
        }
        assert!(pause_problem_text(Language::En, &report(2, 1), true).unwrap().starts_with("Paused: 2. Still running: 1."));
    }
}
