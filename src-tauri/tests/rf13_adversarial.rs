use reelfinch_lib::job::{spawn_in_job, JobHandle};
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, Instant};

const ROUNDS: usize = 40;

fn ping() -> (PathBuf, Vec<String>) {
    let root = std::env::var("SystemRoot").unwrap();
    let exe = PathBuf::from(root).join("System32").join("ping.exe");
    let args = ["-n", "30", "127.0.0.1"].iter().map(|s| s.to_string()).collect();
    (exe, args)
}

/// Two children are started at the same instant. The sibling stays alive, the other is cancelled,
/// and its pipes must reach end of file right away instead of waiting for the sibling.
#[test]
fn rf13_cancelled_child_pipes_close_while_a_sibling_keeps_running() {
    let mut slowest = Duration::ZERO;
    for round in 0..ROUNDS {
        let start = Arc::new(Barrier::new(2));
        let sibling_start = Arc::clone(&start);
        let sibling = thread::spawn(move || {
            let (exe, args) = ping();
            let job = JobHandle::new().unwrap();
            sibling_start.wait();
            let child = spawn_in_job(&job, &exe, &args, &[], None).unwrap();
            (job, child)
        });

        let (exe, args) = ping();
        let job = JobHandle::new().unwrap();
        start.wait();
        let mut cancelled = spawn_in_job(&job, &exe, &args, &[], None).unwrap();
        let (sibling_job, sibling_child) = sibling.join().unwrap();

        let (tx, rx) = std::sync::mpsc::channel();
        let cancelled_at = Instant::now();
        job.terminate().unwrap();
        thread::spawn(move || {
            let mut sink = Vec::new();
            let _ = cancelled.stdout.read_to_end(&mut sink);
            let _ = cancelled.stderr.read_to_end(&mut sink);
            let _ = cancelled.wait();
            let _ = tx.send(());
        });
        let closed = rx.recv_timeout(Duration::from_secs(2));
        let elapsed = cancelled_at.elapsed();
        let sibling_running = sibling_child
            .wait_timeout(Duration::ZERO)
            .unwrap()
            .is_none();
        let _ = sibling_job.terminate();

        assert!(sibling_running, "round {round}: the sibling must outlive the cancelled child");
        assert!(
            closed.is_ok(),
            "round {round}: cancelled child's pipes were still open after {elapsed:?}"
        );
        slowest = slowest.max(elapsed);
    }
    println!("rounds={ROUNDS} slowest_cancel_ms={}", slowest.as_millis());
}
