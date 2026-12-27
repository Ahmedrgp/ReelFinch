use crate::error::AppError;
use crate::models::BridgeStatus;
use crate::store::{atomic_write, now_ms};
use crate::verify::validate_media_url;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use subtle::ConstantTimeEq;

pub const DEFAULT_BRIDGE_PORT: u16 = 48921;
pub const MAX_BRIDGE_BODY_BYTES: usize = 8192;
pub const MAX_BRIDGE_HEADER_BYTES: usize = 8192;
const MAX_REQUEST_ID_CACHE: usize = 256;

#[derive(Debug, Clone, Deserialize)]
pub struct BridgeEnqueuePayload {
    pub url: String,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub quality: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub request_id: Option<String>,
    #[serde(default)]
    pub dest_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BridgeEnqueueOutcome {
    pub status: String,
    pub task_id: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BridgePingInfo {
    pub active_count: usize,
    pub in_tray: bool,
}

pub trait BridgeHandler: Send + Sync {
    fn on_ping(&self) -> BridgePingInfo;
    fn on_enqueue(&self, payload: BridgeEnqueuePayload) -> Result<BridgeEnqueueOutcome, AppError>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedBridgeState {
    host: String,
    port: u16,
    token: String,
    pid: u32,
    version: String,
    started_at_ms: u64,
}

struct DedupCache {
    order: VecDeque<String>,
    map: HashMap<String, Option<u64>>,
}

impl DedupCache {
    fn new() -> Self {
        Self {
            order: VecDeque::new(),
            map: HashMap::new(),
        }
    }

    fn get(&self, key: &str) -> Option<Option<u64>> {
        self.map.get(key).copied()
    }

    fn insert(&mut self, key: String, task_id: Option<u64>) {
        if self.map.contains_key(&key) {
            return;
        }
        self.map.insert(key.clone(), task_id);
        self.order.push_back(key);
        while self.order.len() > MAX_REQUEST_ID_CACHE {
            if let Some(old) = self.order.pop_front() {
                self.map.remove(&old);
            }
        }
    }
}

pub struct LocalBridgeServer {
    port: u16,
    token: String,
    state_file: PathBuf,
    shutdown: Arc<AtomicBool>,
    accepted: Arc<AtomicU64>,
    rejected: Arc<AtomicU64>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl LocalBridgeServer {
    pub fn start(
        state_file: PathBuf,
        preferred_port: Option<u16>,
        handler: Arc<dyn BridgeHandler>,
    ) -> Result<Self, AppError> {
        let env_port = std::env::var("REELFINCH_BRIDGE_PORT")
            .ok()
            .and_then(|v| v.trim().parse::<u16>().ok());
        let target_port = preferred_port.or(env_port).unwrap_or(DEFAULT_BRIDGE_PORT);

        let listener = TcpListener::bind(("127.0.0.1", target_port))
            .or_else(|_| TcpListener::bind(("127.0.0.1", 0)))
            .map_err(|e| AppError::io(format!("Failed binding local bridge on 127.0.0.1: {e}")))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| AppError::io(format!("Failed configuring non-blocking bridge: {e}")))?;

        let actual_port = listener
            .local_addr()
            .map_err(|e| AppError::io(format!("Failed querying bridge addr: {e}")))?
            .port();
        let token = generate_csprng_hex_32();

        let persisted = PersistedBridgeState {
            host: "127.0.0.1".to_string(),
            port: actual_port,
            token: token.clone(),
            pid: std::process::id(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            started_at_ms: now_ms(),
        };
        if let Ok(json_bytes) = serde_json::to_vec_pretty(&persisted) {
            let _ = atomic_write(&state_file, &json_bytes);
        }

        let shutdown = Arc::new(AtomicBool::new(false));
        let accepted = Arc::new(AtomicU64::new(0));
        let rejected = Arc::new(AtomicU64::new(0));
        let dedup = Arc::new(Mutex::new(DedupCache::new()));

        let shutdown_c = Arc::clone(&shutdown);
        let accepted_c = Arc::clone(&accepted);
        let rejected_c = Arc::clone(&rejected);
        let token_c = token.clone();

        let handle = thread::spawn(move || {
            while !shutdown_c.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut stream, _addr)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
                        let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
                        let ok = handle_http_request(
                            &mut stream,
                            &token_c,
                            handler.as_ref(),
                            &dedup,
                        );
                        if ok {
                            accepted_c.fetch_add(1, Ordering::Relaxed);
                        } else {
                            rejected_c.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(25));
                    }
                    Err(_) => {
                        thread::sleep(Duration::from_millis(50));
                    }
                }
            }
        });

        Ok(Self {
            port: actual_port,
            token,
            state_file,
            shutdown,
            accepted,
            rejected,
            worker: Mutex::new(Some(handle)),
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    pub fn status(&self) -> BridgeStatus {
        let running = !self.shutdown.load(Ordering::Acquire);
        let preview = if self.token.len() >= 10 {
            format!(
                "{}...{}",
                &self.token[..6],
                &self.token[self.token.len() - 4..]
            )
        } else {
            "[REDACTED]".to_string()
        };
        BridgeStatus {
            running,
            host: "127.0.0.1".to_string(),
            port: self.port,
            token_preview: preview,
            requests_accepted: self.accepted.load(Ordering::Relaxed),
            requests_rejected: self.rejected.load(Ordering::Relaxed),
        }
    }

    pub fn stop(&self) {
        self.shutdown.store(true, Ordering::Release);
        if let Ok(mut guard) = self.worker.lock() {
            if let Some(handle) = guard.take() {
                let _ = handle.join();
            }
        }
        cleanup_bridge_state_file(&self.state_file);
    }
}

impl Drop for LocalBridgeServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn cleanup_bridge_state_file(path: &Path) {
    let _ = std::fs::remove_file(path);
}

pub fn generate_csprng_hex_32() -> String {
    let mut bytes = [0u8; 32];
    if !fill_os_random(&mut bytes) {
        // Fallback mixing two v4 UUIDs (already OS-backed via getrandom).
        let u1 = uuid::Uuid::new_v4();
        let u2 = uuid::Uuid::new_v4();
        bytes[..16].copy_from_slice(u1.as_bytes());
        bytes[16..].copy_from_slice(u2.as_bytes());
    }
    let mut hex = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

#[cfg(windows)]
fn fill_os_random(buf: &mut [u8]) -> bool {
    use windows_sys::Win32::Security::Cryptography::{
        BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
    };
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            buf.as_mut_ptr(),
            buf.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    status == 0
}

#[cfg(not(windows))]
fn fill_os_random(_buf: &mut [u8]) -> bool {
    false
}

pub fn is_allowed_origin(origin_opt: Option<&str>) -> bool {
    let Some(origin) = origin_opt.map(str::trim).filter(|s| !s.is_empty()) else {
        return true;
    };
    let low = origin.to_ascii_lowercase();
    low.starts_with("chrome-extension://")
        || low.starts_with("moz-extension://")
        || low.starts_with("extension://")
}

pub fn constant_time_token_eq(expected: &str, provided: &str) -> bool {
    let a = expected.as_bytes();
    let b = provided.as_bytes();
    if a.len() != b.len() || a.is_empty() {
        return false;
    }
    bool::from(a.ct_eq(b))
}

fn handle_http_request(
    stream: &mut TcpStream,
    expected_token: &str,
    handler: &dyn BridgeHandler,
    dedup: &Arc<Mutex<DedupCache>>,
) -> bool {
    let mut raw = Vec::with_capacity(2048);
    let mut chunk = [0u8; 1024];
    let header_end;

    loop {
        match stream.read(&mut chunk) {
            Ok(0) => {
                return false;
            }
            Ok(n) => {
                raw.extend_from_slice(&chunk[..n]);
                if let Some(pos) = find_header_end(&raw) {
                    header_end = pos;
                    break;
                }
                if raw.len() > MAX_BRIDGE_HEADER_BYTES {
                    send_json(stream, 413, "Payload Too Large", None, &json!({
                        "ok": false,
                        "error": "headers_too_large"
                    }));
                    return false;
                }
            }
            Err(_) => return false,
        }
    }

    let head_str = String::from_utf8_lossy(&raw[..header_end]);
    let mut lines = head_str.lines();
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target_path = parts.next().unwrap_or("").split('?').next().unwrap_or("");

    let mut headers: HashMap<String, String> = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    let origin_header = headers.get("origin").map(String::as_str);
    if !is_allowed_origin(origin_header) {
        send_json(stream, 403, "Forbidden", None, &json!({
            "ok": false,
            "error": "forbidden_origin",
            "message": "Origin is not allowed to call ReelFinch local bridge."
        }));
        return false;
    }

    let cors_origin = origin_header;
    if method.eq_ignore_ascii_case("OPTIONS") {
        send_cors_preflight(stream, cors_origin);
        return true;
    }

    // Constant-time token verification accepting X-REELFINCH-Token + legacy X-BYLOAD-Token & X-YTDN-Token.
    let provided_token = headers
        .get("x-reelfinch-token")
        .or_else(|| headers.get("x-byload-token"))
        .or_else(|| headers.get("x-ytdn-token"))
        .map(String::as_str)
        .unwrap_or("");
    if !constant_time_token_eq(expected_token, provided_token) {
        send_json(stream, 401, "Unauthorized", cors_origin, &json!({
            "ok": false,
            "error": "unauthorized",
            "message": "Missing or invalid bridge authentication token."
        }));
        return false;
    }

    // Enforce strict 8192-byte body cap before allocating or reading full body.
    let content_length: usize = match headers.get("content-length") {
        Some(raw_len) => match raw_len.parse::<usize>() {
            Ok(v) if v <= MAX_BRIDGE_BODY_BYTES => v,
            Ok(_) => {
                send_json(stream, 413, "Payload Too Large", cors_origin, &json!({
                    "ok": false,
                    "error": "payload_too_large",
                    "message": "Request body exceeds 8192 byte limit."
                }));
                return false;
            }
            Err(_) => {
                send_json(stream, 400, "Bad Request", cors_origin, &json!({
                    "ok": false,
                    "error": "invalid_content_length"
                }));
                return false;
            }
        },
        None => 0,
    };

    let body_start = header_end + 4;
    let mut body = if raw.len() > body_start {
        raw[body_start..].to_vec()
    } else {
        Vec::new()
    };
    if body.len() > MAX_BRIDGE_BODY_BYTES {
        send_json(stream, 413, "Payload Too Large", cors_origin, &json!({
            "ok": false,
            "error": "payload_too_large",
            "message": "Request body exceeds 8192 byte limit."
        }));
        return false;
    }
    while body.len() < content_length {
        let remaining = content_length - body.len();
        let to_read = remaining.min(chunk.len());
        match stream.read(&mut chunk[..to_read]) {
            Ok(0) => break,
            Ok(n) => {
                body.extend_from_slice(&chunk[..n]);
                if body.len() > MAX_BRIDGE_BODY_BYTES {
                    send_json(stream, 413, "Payload Too Large", cors_origin, &json!({
                        "ok": false,
                        "error": "payload_too_large"
                    }));
                    return false;
                }
            }
            Err(_) => break,
        }
    }

    match (method, target_path) {
        ("GET", "/v1/ping") => {
            let info = handler.on_ping();
            send_json(stream, 200, "OK", cors_origin, &json!({
                "ok": true,
                "app": "ReelFinch",
                "version": env!("CARGO_PKG_VERSION"),
                "pid": std::process::id(),
                "active_count": info.active_count,
                "in_tray": info.in_tray
            }));
            true
        }
        ("POST", "/v1/enqueue") => {
            let payload: BridgeEnqueuePayload = match serde_json::from_slice(&body) {
                Ok(p) => p,
                Err(e) => {
                    send_json(stream, 400, "Bad Request", cors_origin, &json!({
                        "ok": false,
                        "error": "invalid_json",
                        "message": format!("Invalid JSON body: {e}")
                    }));
                    return false;
                }
            };
            if let Err(e) = validate_media_url(&payload.url) {
                send_json(stream, 400, "Bad Request", cors_origin, &json!({
                    "ok": false,
                    "error": "invalid_url",
                    "message": e.message
                }));
                return false;
            }
            if let Some(ref req_id) = payload.request_id {
                let clean_rid = req_id.trim();
                if !clean_rid.is_empty() {
                    if let Ok(cache) = dedup.lock() {
                        if let Some(existing_tid) = cache.get(clean_rid) {
                            send_json(stream, 200, "OK", cors_origin, &json!({
                                "ok": true,
                                "status": "duplicate",
                                "task_id": existing_tid
                            }));
                            return true;
                        }
                    }
                }
            }

            let req_id_opt = payload
                .request_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);

            match handler.on_enqueue(payload) {
                Ok(out) => {
                    if let Some(rid) = req_id_opt {
                        if let Ok(mut cache) = dedup.lock() {
                            cache.insert(rid, out.task_id);
                        }
                    }
                    send_json(stream, 200, "OK", cors_origin, &json!({
                        "ok": true,
                        "status": out.status,
                        "task_id": out.task_id
                    }));
                    true
                }
                Err(e) => {
                    let status = if e.code == "invalid_input" { 400 } else { 500 };
                    let reason = if status == 400 { "Bad Request" } else { "Internal Server Error" };
                    send_json(stream, status, reason, cors_origin, &json!({
                        "ok": false,
                        "error": e.code,
                        "message": e.message
                    }));
                    false
                }
            }
        }
        _ => {
            send_json(stream, 404, "Not Found", cors_origin, &json!({
                "ok": false,
                "error": "not_found"
            }));
            false
        }
    }
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn send_cors_preflight(stream: &mut TcpStream, cors_origin: Option<&str>) {
    let mut resp = String::from("HTTP/1.1 204 No Content\r\n");
    if let Some(origin) = cors_origin {
        resp.push_str(&format!("Access-Control-Allow-Origin: {origin}\r\n"));
        resp.push_str("Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n");
        resp.push_str("Access-Control-Allow-Headers: Content-Type, X-REELFINCH-Token, X-BYLOAD-Token, X-YTDN-Token\r\n");
        resp.push_str("Access-Control-Max-Age: 600\r\n");
    }
    resp.push_str("Content-Length: 0\r\nConnection: close\r\n\r\n");
    let _ = stream.write_all(resp.as_bytes());
}

fn send_json(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    cors_origin: Option<&str>,
    value: &serde_json::Value,
) {
    let body = serde_json::to_vec(value).unwrap_or_else(|_| b"{\"ok\":false}".to_vec());
    let mut head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\n",
        body.len()
    );
    if let Some(origin) = cors_origin {
        head.push_str(&format!("Access-Control-Allow-Origin: {origin}\r\n"));
        head.push_str("Access-Control-Allow-Headers: Content-Type, X-REELFINCH-Token, X-BYLOAD-Token, X-YTDN-Token\r\n");
    }
    head.push_str("Connection: close\r\n\r\n");
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&body);
    let _ = stream.flush();
    // Graceful half-close with short bounded drain prevents TCP RST on HTTP clients
    // (such as Node fetch/undici) when rejecting oversized 413 payloads early.
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(80)));
    let mut sink = [0u8; 2048];
    let mut drained = 0usize;
    while drained < 16_384 {
        match stream.read(&mut sink) {
            Ok(0) | Err(_) => break,
            Ok(n) => drained += n,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    struct TestBridgeHandler {
        seq: AtomicU64,
    }

    impl BridgeHandler for TestBridgeHandler {
        fn on_ping(&self) -> BridgePingInfo {
            BridgePingInfo {
                active_count: 1,
                in_tray: false,
            }
        }
        fn on_enqueue(&self, _payload: BridgeEnqueuePayload) -> Result<BridgeEnqueueOutcome, AppError> {
            let tid = self.seq.fetch_add(1, Ordering::SeqCst) + 1;
            Ok(BridgeEnqueueOutcome {
                status: "enqueued".to_string(),
                task_id: Some(tid),
            })
        }
    }

    fn raw_http(port: u16, request: &str) -> (u16, String) {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(request.as_bytes()).unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        let (head, body) = out.split_once("\r\n\r\n").unwrap_or((&out, ""));
        let code = head
            .lines()
            .next()
            .unwrap_or("")
            .split_whitespace()
            .nth(1)
            .and_then(|c| c.parse::<u16>().ok())
            .unwrap_or(0);
        (code, body.to_string())
    }

    #[test]
    fn bridge_enforces_tokens_origins_body_limit_url_scheme_and_dedup() {
        let tmp = std::env::temp_dir().join(format!("rf_bridge_{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&tmp).unwrap();
        let state_file = tmp.join("bridge_state.json");
        let handler = Arc::new(TestBridgeHandler { seq: AtomicU64::new(0) });
        let server = LocalBridgeServer::start(state_file.clone(), Some(0), handler).unwrap();
        let port = server.port();
        let token = server.token().to_string();
        assert_eq!(token.len(), 64);

        // 1. Missing / wrong token -> 401
        let (c1, _) = raw_http(port, "GET /v1/ping HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
        assert_eq!(c1, 401);
        let (c2, _) = raw_http(port, "GET /v1/ping HTTP/1.1\r\nHost: 127.0.0.1\r\nX-REELFINCH-Token: deadbeef\r\nConnection: close\r\n\r\n");
        assert_eq!(c2, 401);

        // 2. Foreign web origin -> 403
        let (c3, _) = raw_http(
            port,
            &format!("GET /v1/ping HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: https://evil.example\r\nX-REELFINCH-Token: {token}\r\nConnection: close\r\n\r\n"),
        );
        assert_eq!(c3, 403);

        // 3. Valid X-REELFINCH-Token, legacy X-BYLOAD-Token, and legacy X-YTDN-Token + chrome-extension Origin -> 200
        for hdr in ["X-REELFINCH-Token", "X-BYLOAD-Token", "X-YTDN-Token"] {
            let (code, body) = raw_http(
                port,
                &format!("GET /v1/ping HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: chrome-extension://abcdefghijklmnop\r\n{hdr}: {token}\r\nConnection: close\r\n\r\n"),
            );
            assert_eq!(code, 200);
            assert!(body.contains("\"ReelFinch\""));
        }

        // 4. Oversized body (> 8192 bytes) -> 413
        let huge = "a".repeat(9000);
        let (c4, _) = raw_http(
            port,
            &format!("POST /v1/enqueue HTTP/1.1\r\nHost: 127.0.0.1\r\nX-REELFINCH-Token: {token}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{huge}", huge.len()),
        );
        assert_eq!(c4, 413);

        // 5. Forbidden URL schemes -> 400
        for bad_url in ["javascript:alert(1)", "file:///C:/Windows/win.ini"] {
            let payload = format!(r#"{{"url":"{bad_url}"}}"#);
            let (code, _) = raw_http(
                port,
                &format!("POST /v1/enqueue HTTP/1.1\r\nHost: 127.0.0.1\r\nX-REELFINCH-Token: {token}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}", payload.len()),
            );
            assert_eq!(code, 400);
        }

        // 6. Enqueue + request_id deduplication
        let good = r#"{"url":"https://example.com/watch?v=123","mode":"video","quality":"1080","request_id":"req-abc"}"#;
        let req = format!(
            "POST /v1/enqueue HTTP/1.1\r\nHost: 127.0.0.1\r\nX-REELFINCH-Token: {token}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{good}",
            good.len()
        );
        let (c5, b5) = raw_http(port, &req);
        assert_eq!(c5, 200);
        assert!(b5.contains("\"enqueued\""));
        let (c6, b6) = raw_http(port, &req);
        assert_eq!(c6, 200);
        assert!(b6.contains("\"duplicate\""));

        server.stop();
        assert!(!state_file.exists());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
