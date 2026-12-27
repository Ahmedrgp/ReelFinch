use reelfinch_lib::models::{ConflictPolicy, DownloadFormat, TaskRecord, TaskStatus};
use reelfinch_lib::queue::QueueIndex;
use serde::Serialize;
use std::hint::black_box;
use std::time::Instant;

#[derive(Serialize)]
struct Stats {
    iterations: usize,
    min_ms: f64,
    median_ms: f64,
    p95_ms: f64,
    max_ms: f64,
}

#[derive(Serialize)]
struct DatasetBench {
    dataset_size: usize,
    progress_calc: Stats,
    command_latency: Stats,
    last_overall_percent: f64,
}

#[derive(Serialize)]
struct BenchReport {
    engine: String,
    mode: String,
    warmup_iterations: usize,
    measured_iterations: usize,
    results: Vec<DatasetBench>,
}

fn build_dataset(count: usize) -> Vec<TaskRecord> {
    let mut tasks = Vec::with_capacity(count);
    let mut parent_id: Option<u64> = None;
    for i in 1..=(count as u64) {
        let is_parent = i % 25 == 1 && i + 20 <= count as u64;
        let p = if is_parent {
            parent_id = Some(i);
            None
        } else if (i % 25) <= 15 {
            parent_id
        } else {
            None
        };
        let status = match i % 5 {
            0 => TaskStatus::Finished,
            1 => TaskStatus::Downloading,
            2 => TaskStatus::Paused,
            3 => TaskStatus::Error,
            _ => TaskStatus::Queued,
        };
        let pct = match status {
            TaskStatus::Finished => 100.0,
            TaskStatus::Downloading => ((i * 7) % 95) as f64,
            TaskStatus::Paused => ((i * 3) % 80) as f64,
            _ => 0.0,
        };
        tasks.push(TaskRecord {
            task_id: i,
            attempt_id: format!("att{i}"),
            title: format!("Synthetic Item {i}"),
            url: format!("http://127.0.0.1/video_{i}.mp4"),
            format: if i % 4 == 0 {
                DownloadFormat::Mp3
            } else {
                DownloadFormat::Mp4
            },
            dest_dir: "D:\\bench".to_string(),
            status,
            percent: pct,
            downloaded_bytes: (i * 1024) % 50_000_000,
            total_bytes: Some(50_000_000),
            speed_bps: Some(1_500_000.0),
            eta_secs: Some(30.0),
            filepath: None,
            file_size_bytes: None,
            error_detail: None,
            parent_task_id: p,
            is_parent,
            child_summary: None,
            use_archive: false,
            conflict_policy: ConflictPolicy::Rename,
            quality_override: None,
            options: reelfinch_lib::models::DownloadOptions::default(),
            duplicate_key: None,
            updated_at_ms: i,
        });
    }
    tasks
}

fn summarize(mut samples_ms: Vec<f64>) -> Stats {
    samples_ms.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = samples_ms.len();
    let min_ms = samples_ms.first().copied().unwrap_or(0.0);
    let max_ms = samples_ms.last().copied().unwrap_or(0.0);
    let median_ms = samples_ms[n / 2];
    let p95_idx = ((n as f64) * 0.95).ceil() as usize;
    let p95_ms = samples_ms[p95_idx.saturating_sub(1).min(n - 1)];
    Stats {
        iterations: n,
        min_ms,
        median_ms,
        p95_ms,
        max_ms,
    }
}

fn main() {
    let warmup = 20usize;
    let iters = 100usize;
    let sizes = [100usize, 1000usize, 2000usize];
    let mut results = Vec::new();

    for size in sizes {
        let mut q = QueueIndex::from_tasks(1, build_dataset(size));
        for w in 0..warmup {
            let tid = ((w % size) + 1) as u64;
            black_box(q.overall_percent());
            q.update_task(tid, |t| {
                t.percent = ((w * 13) % 100) as f64;
            });
            let _ = q.move_task(tid, if w % 2 == 0 { 1 } else { -1 });
        }

        let mut prog_samples = Vec::with_capacity(iters);
        let mut last_pct = 0.0;
        for i in 0..iters {
            let tid = ((i * 7) % size + 1) as u64;
            q.update_task(tid, |t| {
                t.percent = ((i * 11) % 99) as f64;
            });
            let start = Instant::now();
            last_pct = black_box(q.overall_percent());
            prog_samples.push(start.elapsed().as_secs_f64() * 1000.0);
        }

        let mut cmd_samples = Vec::with_capacity(iters);
        for i in 0..iters {
            let tid = ((i * 13) % size + 1) as u64;
            let start = Instant::now();
            q.update_task(tid, |t| {
                if !t.is_parent {
                    t.status = if t.status == TaskStatus::Paused {
                        TaskStatus::Downloading
                    } else {
                        TaskStatus::Paused
                    };
                }
            });
            let _ = q.move_task(tid, if i % 2 == 0 { 1 } else { -1 });
            let _ = black_box(q.get(tid).map(|t| t.status));
            let _ = black_box(q.overall_percent());
            cmd_samples.push(start.elapsed().as_secs_f64() * 1000.0);
        }

        results.push(DatasetBench {
            dataset_size: size,
            progress_calc: summarize(prog_samples),
            command_latency: summarize(cmd_samples),
            last_overall_percent: last_pct,
        });
    }

    let report = BenchReport {
        engine: "ReelFinch RF02 Rust QueueIndex (O(1) incremental parent/child summary)".to_string(),
        mode: if cfg!(debug_assertions) {
            "debug".to_string()
        } else {
            "release".to_string()
        },
        warmup_iterations: warmup,
        measured_iterations: iters,
        results,
    };

    if let Ok(json) = serde_json::to_string_pretty(&report) {
        println!("{json}");
    }
}
