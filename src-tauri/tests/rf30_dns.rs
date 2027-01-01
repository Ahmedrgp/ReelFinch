//! RF30-02: blocking DNS resolution stays bounded for as long as the resolver call really runs.
//!
//! Every test drives the real HTTP route and the real URL validator. Only the resolver is
//! controlled, and live resolver calls are counted separately from HTTP waiters and extractions.

use reelfinch_lib::bridge::{
    BridgeEnqueueOutcome, BridgeEnqueuePayload, BridgeFolderItem, BridgeHandler, BridgePingInfo,
    BridgeProbeOutcome, LocalBridgeServer, PublicQualityOption,
};
use reelfinch_lib::error::AppError;
use reelfinch_lib::probe::ProbeController;
use reelfinch_lib::verify::validate_extension_probe_url_with_resolver;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

const MAX_LIVE_RESOLVERS: usize = 10;

/// The resolver limit is shared by the whole process, so these tests run one at a time.
static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|p| p.into_inner())
}

#[derive(Default)]
struct Gate {
    open: Mutex<bool>,
    cv: Condvar,
}

impl Gate {
    fn set(&self, open: bool) {
        *self.open.lock().unwrap() = open;
        self.cv.notify_all();
    }
    fn wait(&self) {
        let mut g = self.open.lock().unwrap();
        while !*g {
            g = self.cv.wait(g).unwrap();
        }
    }
}

struct LiveCall<'a>(&'a AtomicUsize);
impl Drop for LiveCall<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

#[derive(Default)]
struct Handler {
    dns_gate: Gate,
    dns_live: AtomicUsize,
    dns_peak: AtomicUsize,
    dns_total: AtomicUsize,
    dns_panics: AtomicBool,
    probe_gate: Gate,
    probe_live: AtomicUsize,
    probe_peak: AtomicUsize,
    probe_calls: AtomicUsize,
    probe_panics: AtomicBool,
    denied: AtomicBool,
    enqueued: AtomicUsize,
}

impl Handler {
    fn new(dns_open: bool, probe_open: bool) -> Arc<Self> {
        let h = Arc::new(Self::default());
        h.dns_gate.set(dns_open);
        h.probe_gate.set(probe_open);
        h
    }
}

impl BridgeHandler for Handler {
    fn on_ping(&self) -> BridgePingInfo {
        BridgePingInfo {
            active_count: 0,
            in_tray: false,
            theme: "dark".into(),
            default_quality: "1080".into(),
            active_tasks: Vec::new(),
        }
    }
    fn on_list_folders(&self) -> Vec<BridgeFolderItem> {
        Vec::new()
    }
    fn on_enqueue(&self, _p: BridgeEnqueuePayload) -> Result<BridgeEnqueueOutcome, AppError> {
        self.enqueued.fetch_add(1, Ordering::SeqCst);
        Ok(BridgeEnqueueOutcome {
            status: "accepted".into(),
            task_id: Some(1),
            existing_task_id: None,
            message: None,
        })
    }
    fn on_extension_allowed(&self) -> bool {
        !self.denied.load(Ordering::SeqCst)
    }
    fn on_validate_probe_url(&self, raw: &str) -> Result<String, AppError> {
        validate_extension_probe_url_with_resolver(raw, true, |_h, _p| {
            self.dns_total.fetch_add(1, Ordering::SeqCst);
            let live = self.dns_live.fetch_add(1, Ordering::SeqCst) + 1;
            let _live = LiveCall(&self.dns_live);
            self.dns_peak.fetch_max(live, Ordering::SeqCst);
            self.dns_gate.wait();
            if self.dns_panics.load(Ordering::SeqCst) {
                panic!("resolver worker failure fixture");
            }
            Ok(vec!["93.184.216.34:443".parse().unwrap()])
        })
    }
    fn on_probe(
        &self,
        _url: &str,
        _scope: &str,
        _c: &ProbeController,
    ) -> Result<BridgeProbeOutcome, AppError> {
        self.probe_calls.fetch_add(1, Ordering::SeqCst);
        let live = self.probe_live.fetch_add(1, Ordering::SeqCst) + 1;
        let _live = LiveCall(&self.probe_live);
        self.probe_peak.fetch_max(live, Ordering::SeqCst);
        self.probe_gate.wait();
        if self.probe_panics.load(Ordering::SeqCst) {
            panic!("extraction worker failure fixture");
        }
        Ok(BridgeProbeOutcome {
            is_live: false,
            is_playlist: false,
            is_audio_only: false,
            available_qualities: vec![PublicQualityOption {
                id: "1080".into(),
                height: Some(1080),
                filesize_approx: Some(1000),
            }],
        })
    }
}

struct Lab {
    dir: PathBuf,
    server: LocalBridgeServer,
}

impl Lab {
    fn start(h: &Arc<Handler>) -> Self {
        let dir = std::env::temp_dir().join(format!("rf30_dns_{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let handler: Arc<dyn BridgeHandler> = h.clone();
        let server = LocalBridgeServer::start(dir.join("bridge.json"), Some(0), handler).unwrap();
        Self { dir, server }
    }
    fn send(&self, method: &str, path: &str, body: &str) -> TcpStream {
        let port = self.server.port();
        let token = self.server.token();
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(14))).unwrap();
        write!(
            s,
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-REELFINCH-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        s
    }
    fn probe(&self, rid: &str, video: &str) -> TcpStream {
        self.send(
            "POST",
            "/v1/probe",
            &format!(r#"{{"request_id":"{rid}","scope":"single","url":"https://www.youtube.com/watch?v={video}"}}"#),
        )
    }
    fn call(&self, method: &str, path: &str, body: &str) -> (u16, String, Duration) {
        let t = Instant::now();
        let (c, b) = read(self.send(method, path, body));
        (c, b, t.elapsed())
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        self.server.stop();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn read(mut s: TcpStream) -> (u16, String) {
    let mut raw = String::new();
    let _ = s.read_to_string(&mut raw);
    let code = raw
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    (code, raw.split("\r\n\r\n").nth(1).unwrap_or("").to_string())
}

fn until(what: &str, limit: Duration, ok: impl Fn() -> bool) {
    let t = Instant::now();
    while !ok() {
        assert!(t.elapsed() < limit, "timed out waiting for: {what}");
        thread::sleep(Duration::from_millis(5));
    }
}

fn video(wave: usize, i: usize) -> String {
    format!("wave{wave:03}x{i:03}")
}

#[test]
fn live_resolver_calls_stay_bounded_after_their_callers_leave() {
    let _s = serial();
    let h = Handler::new(false, true);
    let lab = Lab::start(&h);

    for wave in 0..4 {
        let clients: Vec<TcpStream> = (0..MAX_LIVE_RESOLVERS)
            .map(|i| lab.probe(&format!("w{wave}-{i}"), &video(wave, i)))
            .collect();
        if wave == 0 {
            until("first wave resolving", Duration::from_secs(3), || {
                h.dns_live.load(Ordering::SeqCst) == MAX_LIVE_RESOLVERS
            });
        } else {
            for c in clients {
                let t = Instant::now();
                let (code, body) = read(c);
                assert_eq!(code, 429, "wave {wave}: {body}");
                assert!(body.contains("probe_busy"));
                assert!(t.elapsed() < Duration::from_secs(1));
            }
            continue;
        }
        drop(clients);
        // Let the HTTP workers notice the disconnect and return while DNS is still blocked.
        thread::sleep(Duration::from_millis(400));
        assert_eq!(h.dns_live.load(Ordering::SeqCst), MAX_LIVE_RESOLVERS);
    }
    println!(
        "resolver peak={} total={} live={}",
        h.dns_peak.load(Ordering::SeqCst),
        h.dns_total.load(Ordering::SeqCst),
        h.dns_live.load(Ordering::SeqCst)
    );
    assert_eq!(h.dns_peak.load(Ordering::SeqCst), MAX_LIVE_RESOLVERS);

    // Everything else on the bridge stays independent of the blocked resolvers.
    let (ping, _, t_ping) = lab.call("GET", "/v1/ping", "");
    let (folders, _, t_folders) = lab.call("GET", "/v1/folders", "");
    let (enq, _, t_enq) = lab.call(
        "POST",
        "/v1/enqueue",
        r#"{"url":"https://www.youtube.com/watch?v=independent","mode":"video","quality":"720","request_id":"e1"}"#,
    );
    println!("blocked latency ping={t_ping:?} folders={t_folders:?} enqueue={t_enq:?}");
    assert_eq!((ping, folders, enq), (200, 200, 200));
    for t in [t_ping, t_folders, t_enq] {
        assert!(t < Duration::from_secs(1), "{t:?}");
    }

    // Unblock: every permit comes back, no stale caller is extracted, and a fresh probe works.
    h.dns_gate.set(true);
    until("resolvers drained", Duration::from_secs(3), || {
        h.dns_live.load(Ordering::SeqCst) == 0
    });
    thread::sleep(Duration::from_millis(100));
    assert_eq!(h.probe_calls.load(Ordering::SeqCst), 0, "stale probe was extracted");
    let (code, body) = read(lab.probe("fresh", &video(0, 0)));
    assert_eq!(code, 200, "{body}");
    assert!(body.contains("\"fresh\""));
    assert_eq!(h.probe_calls.load(Ordering::SeqCst), 1);
}

#[test]
fn restart_and_generation_changes_share_one_resolver_limit() {
    let _s = serial();
    let h = Handler::new(false, true);
    let lab = Lab::start(&h);
    let held: Vec<TcpStream> = (0..MAX_LIVE_RESOLVERS)
        .map(|i| lab.probe(&format!("a{i}"), &video(50, i)))
        .collect();
    until("resolving", Duration::from_secs(3), || {
        h.dns_live.load(Ordering::SeqCst) == MAX_LIVE_RESOLVERS
    });

    // Disable while blocked: readers are answered promptly and the resolvers are still counted.
    h.denied.store(true, Ordering::SeqCst);
    let t = Instant::now();
    lab.server.invalidate_probe_cache();
    for s in held {
        let (code, body) = read(s);
        assert_eq!(code, 408, "{body}");
        assert!(body.contains("cancelled"));
    }
    let t_cancel = t.elapsed();
    assert!(t_cancel < Duration::from_secs(1), "{t_cancel:?}");
    let (code, _) = read(lab.probe("disabled", &video(51, 0)));
    assert_eq!(code, 403);

    // Enable again while blocked: the new generation cannot open a second set of resolvers.
    h.denied.store(false, Ordering::SeqCst);
    let (code, _) = read(lab.probe("gen2", &video(51, 1)));
    assert_eq!(code, 429);

    // Shutdown never joins a blocked resolver, and a replacement bridge shares the same limit.
    let t = Instant::now();
    lab.server.stop();
    let t_stop = t.elapsed();
    println!("blocked cancel={t_cancel:?} shutdown={t_stop:?}");
    assert!(t_stop < Duration::from_secs(1), "{t_stop:?}");
    let lab2 = Lab::start(&h);
    let (code, _) = read(lab2.probe("restart", &video(52, 0)));
    assert_eq!(code, 429);
    assert_eq!(h.dns_peak.load(Ordering::SeqCst), MAX_LIVE_RESOLVERS);

    h.dns_gate.set(true);
    until("resolvers drained", Duration::from_secs(3), || {
        h.dns_live.load(Ordering::SeqCst) == 0
    });
    assert_eq!(h.probe_calls.load(Ordering::SeqCst), 0);
    let (code, _) = read(lab2.probe("after", &video(52, 0)));
    assert_eq!(code, 200);
}

#[test]
fn late_resolution_after_disable_and_reenable_changes_nothing() {
    let _s = serial();
    let h = Handler::new(false, true);
    let lab = Lab::start(&h);
    let old = lab.probe("old", "latevideo01");
    until("resolving", Duration::from_secs(3), || h.dns_live.load(Ordering::SeqCst) == 1);
    h.denied.store(true, Ordering::SeqCst);
    lab.server.invalidate_probe_cache();
    h.denied.store(false, Ordering::SeqCst);
    h.dns_gate.set(true);
    let (code, body) = read(old);
    // 408 when the waiting worker notices first, 409 when the resolver answers first.
    assert!(matches!(code, 408 | 409), "{code} {body}");
    assert!(body.contains("cancelled"), "{body}");
    assert!(!body.contains("available_qualities"));
    assert_eq!(h.probe_calls.load(Ordering::SeqCst), 0);
    assert_eq!(h.enqueued.load(Ordering::SeqCst), 0);
    let (code, _) = read(lab.probe("new", "latevideo01"));
    assert_eq!(code, 200);
    assert_eq!(h.probe_calls.load(Ordering::SeqCst), 1, "old result must not fill the cache");
}

#[test]
fn held_extractions_stay_bounded_across_invalidation_and_recover() {
    let _s = serial();
    let h = Handler::new(true, false);
    let lab = Lab::start(&h);
    for round in 0..3 {
        let held: Vec<TcpStream> = (0..2)
            .map(|i| lab.probe(&format!("x{round}{i}"), &video(60 + round, i)))
            .collect();
        if round == 0 {
            until("extracting", Duration::from_secs(3), || {
                h.probe_live.load(Ordering::SeqCst) == 2
            });
            lab.server.invalidate_probe_cache();
        }
        for s in held {
            let (code, body) = read(s);
            assert!(matches!(code, 408 | 429), "{code} {body}");
        }
    }
    println!("extraction peak={}", h.probe_peak.load(Ordering::SeqCst));
    assert_eq!(h.probe_peak.load(Ordering::SeqCst), 2);
    h.probe_gate.set(true);
    until("extractions drained", Duration::from_secs(3), || {
        h.probe_live.load(Ordering::SeqCst) == 0
    });
    until("fresh probe", Duration::from_secs(3), || {
        read(lab.probe("fresh", &video(60, 0))).0 == 200
    });
}

#[test]
fn last_subscriber_leaving_lets_the_same_video_be_retried() {
    let _s = serial();
    let h = Handler::new(true, false);
    let lab = Lab::start(&h);
    let first = lab.probe("first", "samevideo01");
    until("extracting", Duration::from_secs(3), || h.probe_live.load(Ordering::SeqCst) == 1);
    drop(first);
    thread::sleep(Duration::from_millis(300));
    let again = lab.probe("again", "samevideo01");
    until("second extraction", Duration::from_secs(3), || {
        h.probe_calls.load(Ordering::SeqCst) == 2
    });
    h.probe_gate.set(true);
    let (code, body) = read(again);
    assert_eq!(code, 200, "{body}");
    assert!(body.contains("\"again\""));
}

#[test]
fn failed_workers_return_their_capacity() {
    let _s = serial();
    let h = Handler::new(true, true);
    let lab = Lab::start(&h);
    h.dns_panics.store(true, Ordering::SeqCst);
    for i in 0..(MAX_LIVE_RESOLVERS + 3) {
        let (code, body) = read(lab.probe(&format!("d{i}"), &video(70, i)));
        assert_eq!(code, 422, "{body}");
        assert!(body.contains("probe_unavailable"));
    }
    h.dns_panics.store(false, Ordering::SeqCst);
    h.probe_panics.store(true, Ordering::SeqCst);
    for i in 0..4 {
        let t = Instant::now();
        let (code, body) = read(lab.probe(&format!("p{i}"), &video(71, i)));
        assert_eq!(code, 422, "{body}");
        assert!(t.elapsed() < Duration::from_secs(2));
    }
    h.probe_panics.store(false, Ordering::SeqCst);
    let (code, _) = read(lab.probe("ok", &video(72, 0)));
    assert_eq!(code, 200);
}

#[test]
fn slow_resolution_is_cut_off_inside_the_total_budget() {
    let _s = serial();
    let h = Handler::new(false, true);
    let lab = Lab::start(&h);
    let t = Instant::now();
    let (code, body) = read(lab.probe("slow", "slowvideo01"));
    let took = t.elapsed();
    assert_eq!(code, 504, "{body}");
    println!("timeout after {took:?}");
    assert!(took >= Duration::from_secs(10) && took < Duration::from_secs(13), "{took:?}");
    assert_eq!(h.dns_live.load(Ordering::SeqCst), 1, "the resolver is still counted");
    h.dns_gate.set(true);
    until("resolver drained", Duration::from_secs(3), || h.dns_live.load(Ordering::SeqCst) == 0);
    assert_eq!(h.probe_calls.load(Ordering::SeqCst), 0);
}

#[test]
fn concurrent_callers_share_one_extraction_and_warm_hits_are_fast() {
    let _s = serial();
    let h = Handler::new(true, false);
    let lab = Lab::start(&h);
    let t = Instant::now();
    let many: Vec<TcpStream> = (0..8).map(|i| lab.probe(&format!("c{i}"), "sharedvid01")).collect();
    until("extracting", Duration::from_secs(3), || h.probe_live.load(Ordering::SeqCst) == 1);
    thread::sleep(Duration::from_millis(300));
    h.probe_gate.set(true);
    for (i, s) in many.into_iter().enumerate() {
        let (code, body) = read(s);
        assert_eq!(code, 200, "{body}");
        assert!(body.contains(&format!("\"c{i}\"")));
    }
    let concurrent = t.elapsed();
    assert_eq!(h.probe_calls.load(Ordering::SeqCst), 1);

    let mut warm: Vec<Duration> = (0..25)
        .map(|i| {
            let t = Instant::now();
            let (code, _) = read(lab.probe(&format!("h{i}"), "sharedvid01"));
            assert_eq!(code, 200);
            t.elapsed()
        })
        .collect();
    warm.sort();
    println!("concurrent(8)={concurrent:?} warm median={:?} max={:?}", warm[12], warm[24]);
    assert_eq!(h.probe_calls.load(Ordering::SeqCst), 1);
    assert!(warm[12] < Duration::from_millis(100), "{:?}", warm[12]);
}
