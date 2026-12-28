use reelfinch_lib::updater::verify_update_payload;
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::thread;

#[derive(Deserialize)]
struct Manifest {
    version: String,
    url: String,
    #[serde(default)]
    signature: Option<String>,
}

#[derive(Serialize)]
struct CaseResult {
    case_name: String,
    expected: String,
    actual: String,
    passed: bool,
    detail: String,
    prior_version_intact: bool,
}

fn http_get(url: &str) -> Result<Vec<u8>, String> {
    let stripped = url
        .strip_prefix("http://")
        .ok_or_else(|| "only http:// local test URLs supported".to_string())?;
    let (host_port, path) = match stripped.split_once('/') {
        Some((hp, rest)) => (hp, format!("/{rest}")),
        None => (stripped, "/".to_string()),
    };
    let mut stream = TcpStream::connect(host_port).map_err(|e| format!("connect failed: {e}"))?;
    let req = format!("GET {path} HTTP/1.1\r\nHost: {host_port}\r\nConnection: close\r\n\r\n");
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("write failed: {e}"))?;
    let mut resp = Vec::new();
    stream
        .read_to_end(&mut resp)
        .map_err(|e| format!("read failed: {e}"))?;
    let sep = resp
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "malformed HTTP response".to_string())?;
    let header_str = String::from_utf8_lossy(&resp[..sep]);
    let status_line = header_str.lines().next().unwrap_or("");
    if !status_line.contains(" 200 ") {
        return Err(format!("HTTP error: {status_line}"));
    }
    Ok(resp[(sep + 4)..].to_vec())
}

fn serve_once_loop(listener: TcpListener, routes: Vec<(String, Vec<u8>)>, expected_reqs: usize) {
    for stream in listener.incoming().take(expected_reqs) {
        let Ok(mut sock) = stream else { break };
        let mut buf = [0u8; 2048];
        let n = sock.read(&mut buf).unwrap_or(0);
        let req = String::from_utf8_lossy(&buf[..n]);
        let path = req
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .unwrap_or("/");
        if let Some((_, body)) = routes.iter().find(|(p, _)| p == path) {
            let hdr = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = sock.write_all(hdr.as_bytes());
            let _ = sock.write_all(body);
        } else {
            let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        }
    }
}

fn parse_arg(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

fn main() {
    let args: Vec<String> = env::args().collect();

    // Standalone single-file cryptographic Minisign check (used by website pre-promotion verifier).
    if let (Some(vf), Some(sf), Some(pkf)) = (
        parse_arg(&args, "--verify-file"),
        parse_arg(&args, "--sig"),
        parse_arg(&args, "--pubkey"),
    ) {
        let pubkey = match fs::read_to_string(&pkf) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("Failed reading pubkey: {e}");
                std::process::exit(2);
            }
        };
        let payload = match fs::read(&vf) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("Failed reading file: {e}");
                std::process::exit(2);
            }
        };
        let sig = match fs::read_to_string(&sf) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("Failed reading sig: {e}");
                std::process::exit(2);
            }
        };
        match verify_update_payload(&pubkey, Some(sig.trim()), &payload) {
            Ok(()) => {
                println!("{{\"ok\":true,\"verified\":true}}");
                return;
            }
            Err(e) => {
                eprintln!(
                    "{{\"ok\":false,\"error\":\"{}\"}}",
                    e.message.replace('"', "'")
                );
                std::process::exit(1);
            }
        }
    }

    let Some(pubkey_path) = parse_arg(&args, "--pubkey") else {
        eprintln!("Usage: rf_verify_update --pubkey <file> --payload <file> --valid-sig <file> --untrusted-sig <file> --prior-file <file>");
        std::process::exit(2);
    };
    let payload_path = parse_arg(&args, "--payload").unwrap_or_default();
    let valid_sig_path = parse_arg(&args, "--valid-sig").unwrap_or_default();
    let untrusted_sig_path = parse_arg(&args, "--untrusted-sig").unwrap_or_default();
    let prior_path = parse_arg(&args, "--prior-file").unwrap_or_default();

    let pubkey = match fs::read_to_string(&pubkey_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed reading pubkey: {e}");
            std::process::exit(2);
        }
    };
    let payload = match fs::read(&payload_path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("Failed reading payload: {e}");
            std::process::exit(2);
        }
    };
    let valid_sig = match fs::read_to_string(&valid_sig_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed reading valid signature: {e}");
            std::process::exit(2);
        }
    };
    let untrusted_sig = match fs::read_to_string(&untrusted_sig_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed reading untrusted signature: {e}");
            std::process::exit(2);
        }
    };
    let prior_before = fs::read(&prior_path).unwrap_or_default();

    let mut tampered = payload.clone();
    if let Some(first) = tampered.first_mut() {
        *first ^= 0x01;
    }

    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(l) => l,
        Err(e) => {
            eprintln!("Bind failed: {e}");
            std::process::exit(2);
        }
    };
    let addr = match listener.local_addr() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("local_addr failed: {e}");
            std::process::exit(2);
        }
    };
    let base = format!("http://127.0.0.1:{}", addr.port());

    let m_valid = serde_json::to_vec(&serde_json::json!({
        "version": "0.1.1",
        "url": format!("{base}/payload-valid.bin"),
        "signature": valid_sig.trim(),
    }))
    .unwrap_or_default();
    let m_tampered = serde_json::to_vec(&serde_json::json!({
        "version": "0.1.1",
        "url": format!("{base}/payload-tampered.bin"),
        "signature": valid_sig.trim(),
    }))
    .unwrap_or_default();
    let m_missing = serde_json::to_vec(&serde_json::json!({
        "version": "0.1.1",
        "url": format!("{base}/payload-valid.bin"),
    }))
    .unwrap_or_default();
    let m_untrusted = serde_json::to_vec(&serde_json::json!({
        "version": "0.1.1",
        "url": format!("{base}/payload-valid.bin"),
        "signature": untrusted_sig.trim(),
    }))
    .unwrap_or_default();

    let routes = vec![
        ("/manifest-valid.json".to_string(), m_valid),
        ("/manifest-tampered.json".to_string(), m_tampered),
        ("/manifest-missing.json".to_string(), m_missing),
        ("/manifest-untrusted.json".to_string(), m_untrusted),
        ("/payload-valid.bin".to_string(), payload),
        ("/payload-tampered.bin".to_string(), tampered),
    ];

    let server = thread::spawn(move || serve_once_loop(listener, routes, 8));

    let cases = [
        ("valid_signed_package", "/manifest-valid.json", true),
        ("tampered_1_byte_package", "/manifest-tampered.json", false),
        ("missing_signature", "/manifest-missing.json", false),
        ("untrusted_keypair", "/manifest-untrusted.json", false),
    ];

    let mut results = Vec::new();
    let mut all_ok = true;
    for (name, manifest_route, expect_accept) in cases {
        let mut actual_accept = false;
        let detail = match http_get(&format!("{base}{manifest_route}")) {
            Ok(m_bytes) => match serde_json::from_slice::<Manifest>(&m_bytes) {
                Ok(m) => match http_get(&m.url) {
                    Ok(p_bytes) => {
                        match verify_update_payload(&pubkey, m.signature.as_deref(), &p_bytes) {
                            Ok(()) => {
                                actual_accept = true;
                                format!("accepted version {}", m.version)
                            }
                            Err(e) => e.message,
                        }
                    }
                    Err(e) => e,
                },
                Err(e) => format!("invalid manifest JSON: {e}"),
            },
            Err(e) => e,
        };
        let prior_after = fs::read(PathBuf::from(&prior_path)).unwrap_or_default();
        let prior_intact = prior_after == prior_before;
        let passed = (actual_accept == expect_accept) && prior_intact;
        if !passed {
            all_ok = false;
        }
        results.push(CaseResult {
            case_name: name.to_string(),
            expected: if expect_accept { "ACCEPTED" } else { "REJECTED" }.to_string(),
            actual: if actual_accept { "ACCEPTED" } else { "REJECTED" }.to_string(),
            passed,
            detail,
            prior_version_intact: prior_intact,
        });
    }

    let _ = server.join();
    if let Ok(out) = serde_json::to_string_pretty(&results) {
        println!("{out}");
    }
    if !all_ok {
        std::process::exit(1);
    }
}
