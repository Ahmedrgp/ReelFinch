use crate::dpapi::{protect_secret, unprotect_secret};
use crate::error::AppError;
use crate::models::{BridgeStatus, PairedClientInfo, PairingChallengeInfo};
use crate::probe::ProbeController;
use crate::store::{atomic_write, now_ms};
use crate::verify::{validate_extension_probe_url, validate_media_url};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;

pub const DEFAULT_BRIDGE_PORT: u16 = 48921;
pub const MAX_BRIDGE_BODY_BYTES: usize = 8192;
pub const MAX_BRIDGE_HEADER_BYTES: usize = 8192;
pub const PAIRING_TTL_MS: u64 = 120_000;
const MAX_REQUEST_ID_CACHE: usize = 256;
pub const MAX_PROBE_CACHE_ENTRIES: usize = 128;
pub const PROBE_CACHE_TTL_SECS: u64 = 300;
const MAX_CONCURRENT_PROBES: usize = 2;
const MAX_PROBE_WAITERS: usize = 8;
const MAX_PROBE_ADMISSION: usize = 10;
const MAX_LIVE_RESOLVERS: usize = 10;
const MAX_PROBE_QUALITIES: usize = 64;
const PROBE_WAIT_TIMEOUT: Duration = Duration::from_secs(11);

struct AdmissionGuard {
    counter: Arc<AtomicUsize>,
}

impl AdmissionGuard {
    fn try_acquire(counter: &Arc<AtomicUsize>, limit: usize) -> Option<Self> {
        let mut cur = counter.load(Ordering::Acquire);
        loop {
            if cur >= limit {
                return None;
            }
            match counter.compare_exchange_weak(cur, cur + 1, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => {
                    return Some(Self {
                        counter: Arc::clone(counter),
                    });
                }
                Err(next) => cur = next,
            }
        }
    }
}

impl Drop for AdmissionGuard {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::AcqRel);
    }
}

/// A system DNS call cannot be cancelled, so its permit outlives the HTTP request, the cache
/// generation, and even the bridge that started it. The count is therefore kept per process.
fn try_acquire_resolver() -> Option<AdmissionGuard> {
    static LIVE: OnceLock<Arc<AtomicUsize>> = OnceLock::new();
    AdmissionGuard::try_acquire(LIVE.get_or_init(Default::default), MAX_LIVE_RESOLVERS)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BridgeProbeRequest {
    pub request_id: String,
    pub url: String,
    pub scope: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PublicQualityOption {
    pub id: String,
    pub height: Option<u32>,
    pub filesize_approx: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BridgeProbeOutcome {
    pub is_live: bool,
    pub is_playlist: bool,
    pub is_audio_only: bool,
    pub available_qualities: Vec<PublicQualityOption>,
}

pub fn sanitize_probe_outcome(raw: BridgeProbeOutcome) -> Result<BridgeProbeOutcome, AppError> {
    const MAX_SAFE_JS_INT: u64 = 9_007_199_254_740_991;
    let mut seen_heights: HashSet<u32> = HashSet::new();
    let mut videos: Vec<PublicQualityOption> = Vec::new();
    let mut mp3_opt: Option<PublicQualityOption> = None;

    for q in raw.available_qualities {
        let safe_size = q
            .filesize_approx
            .filter(|&b| b > 0 && b <= MAX_SAFE_JS_INT);
        if q.id == "mp3" && q.height.is_none() {
            if mp3_opt.is_none() {
                mp3_opt = Some(PublicQualityOption {
                    id: "mp3".to_string(),
                    height: None,
                    filesize_approx: if raw.is_live || raw.is_playlist {
                        None
                    } else {
                        safe_size
                    },
                });
            }
            continue;
        }
        if let Some(h) = q.height {
            if h >= 144 && h <= 8640 && q.id == h.to_string() && seen_heights.insert(h) {
                videos.push(PublicQualityOption {
                    id: h.to_string(),
                    height: Some(h),
                    filesize_approx: if raw.is_live || raw.is_playlist {
                        None
                    } else {
                        safe_size
                    },
                });
            }
        }
    }

    videos.sort_by(|a, b| b.height.cmp(&a.height));
    videos.truncate(MAX_PROBE_QUALITIES);

    let mut out = if raw.is_audio_only {
        Vec::new()
    } else {
        videos
    };
    if let Some(mp3) = mp3_opt {
        out.push(mp3);
    }

    let has_video = out.iter().any(|q| q.height.is_some());
    let has_audio = raw.is_audio_only && out.iter().any(|q| q.id == "mp3");
    if !has_video && !has_audio && !raw.is_playlist {
        return Err(AppError::new(
            "no_media",
            "No playable video or audio found at this link.",
        ));
    }

    Ok(BridgeProbeOutcome {
        is_live: raw.is_live,
        is_playlist: raw.is_playlist,
        is_audio_only: raw.is_audio_only && !has_video,
        available_qualities: out,
    })
}

pub fn build_probe_cache_key(raw_url: &str, scope: &str) -> String {
    let clean_scope = if scope == "playlist" {
        "playlist"
    } else {
        "single"
    };
    let Ok(mut parsed) = url::Url::parse(raw_url.trim()) else {
        return format!("{clean_scope}:{}", raw_url.trim());
    };
    parsed.set_fragment(None);
    let host_low = parsed
        .host_str()
        .map(|h| h.to_ascii_lowercase())
        .unwrap_or_default();
    let is_yt = matches!(
        host_low.as_str(),
        "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com" | "youtu.be"
    );
    let mut kept: Vec<(String, String)> = parsed
        .query_pairs()
        .filter(|(k, _)| {
            let kl = k.to_ascii_lowercase();
            if kl.starts_with("utm_")
                || matches!(
                    kl.as_str(),
                    "si" | "pp" | "feature" | "fbclid" | "gclid" | "igsh" | "ref" | "t" | "time_continue"
                )
            {
                return false;
            }
            if is_yt && clean_scope == "single" && parsed.path() == "/watch" && (kl == "list" || kl == "index") {
                return false;
            }
            true
        })
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    kept.sort();
    parsed.set_query(None);
    if !kept.is_empty() {
        let mut pairs = parsed.query_pairs_mut();
        for (k, v) in kept {
            pairs.append_pair(&k, &v);
        }
    }
    format!("{clean_scope}:{}", parsed.as_str())
}

struct CachedProbeEntry {
    outcome: BridgeProbeOutcome,
    inserted_secs: u64,
    generation: u64,
}

struct InFlightProbe {
    generation: u64,
    controller: Arc<ProbeController>,
    subscribers: AtomicUsize,
    done: Mutex<Option<Result<BridgeProbeOutcome, AppError>>>,
    cvar: Condvar,
}

struct ProbeCoordinatorInner {
    generation: u64,
    cache_order: VecDeque<String>,
    cache_map: HashMap<String, CachedProbeEntry>,
    in_flight: HashMap<String, Arc<InFlightProbe>>,
    total_waiters: usize,
    shutting_down: bool,
}

pub struct BridgeProbeCoordinator {
    inner: Mutex<ProbeCoordinatorInner>,
    clock_secs: Arc<dyn Fn() -> u64 + Send + Sync>,
    ttl_secs: u64,
    max_entries: usize,
    admission: Arc<AtomicUsize>,
    /// Extractions whose worker has not returned yet, including cancelled ones.
    extracting: Arc<AtomicUsize>,
    #[cfg(test)]
    fail_spawn: Mutex<Option<&'static str>>,
}

impl BridgeProbeCoordinator {
    pub fn new() -> Self {
        let epoch = Instant::now();
        Self::with_clock(
            Arc::new(move || epoch.elapsed().as_secs()),
            PROBE_CACHE_TTL_SECS,
            MAX_PROBE_CACHE_ENTRIES,
        )
    }

    pub fn with_clock(
        clock_secs: Arc<dyn Fn() -> u64 + Send + Sync>,
        ttl_secs: u64,
        max_entries: usize,
    ) -> Self {
        Self {
            inner: Mutex::new(ProbeCoordinatorInner {
                generation: 1,
                cache_order: VecDeque::new(),
                cache_map: HashMap::new(),
                in_flight: HashMap::new(),
                total_waiters: 0,
                shutting_down: false,
            }),
            clock_secs,
            ttl_secs,
            max_entries: max_entries.max(1),
            admission: Arc::new(AtomicUsize::new(0)),
            extracting: Arc::new(AtomicUsize::new(0)),
            #[cfg(test)]
            fail_spawn: Mutex::new(None),
        }
    }

    fn spawn(&self, name: &'static str, work: impl FnOnce() + Send + 'static) -> std::io::Result<()> {
        #[cfg(test)]
        if *self.fail_spawn.lock().unwrap() == Some(name) {
            return Err(std::io::Error::other("spawn refused"));
        }
        thread::Builder::new().name(name.to_string()).spawn(work).map(drop)
    }

    fn try_acquire_admission(&self) -> Option<AdmissionGuard> {
        AdmissionGuard::try_acquire(&self.admission, MAX_PROBE_ADMISSION)
    }

    #[cfg(test)]
    pub fn active_admission_count(&self) -> usize {
        self.admission.load(Ordering::Acquire)
    }

    pub fn current_generation(&self) -> u64 {
        self.inner.lock().ok().map(|g| g.generation).unwrap_or(0)
    }

    pub fn invalidate_cache(&self) {
        self.invalidate_and_cancel_all();
    }

    pub fn invalidate_and_cancel_all(&self) {
        let active: Vec<Arc<InFlightProbe>> = if let Ok(mut g) = self.inner.lock() {
            g.generation = g.generation.saturating_add(1);
            g.cache_map.clear();
            g.cache_order.clear();
            g.in_flight.drain().map(|(_, v)| v).collect()
        } else {
            Vec::new()
        };
        for job in active {
            job.controller.cancel_active();
            if let Ok(mut d) = job.done.lock() {
                if d.is_none() {
                    *d = Some(Err(AppError::new("cancelled", "Probe invalidated.")));
                    job.cvar.notify_all();
                }
            }
        }
    }

    pub fn shutdown_and_cancel_all(&self) {
        let active: Vec<Arc<InFlightProbe>> = if let Ok(mut g) = self.inner.lock() {
            g.shutting_down = true;
            g.generation = g.generation.saturating_add(1);
            g.cache_map.clear();
            g.cache_order.clear();
            g.in_flight.drain().map(|(_, v)| v).collect()
        } else {
            Vec::new()
        };
        for job in active {
            job.controller.cancel_active();
            if let Ok(mut d) = job.done.lock() {
                if d.is_none() {
                    *d = Some(Err(AppError::new("cancelled", "Bridge shutting down.")));
                    job.cvar.notify_all();
                }
            }
        }
    }

    pub fn execute_or_join(
        self: &Arc<Self>,
        url: &str,
        scope: &str,
        handler: Arc<dyn BridgeHandler>,
        wait_timeout: Duration,
    ) -> Result<BridgeProbeOutcome, AppError> {
        self.execute_or_join_with_abort(url, scope, handler, self.current_generation(), wait_timeout, || false)
    }

    /// `authorized_gen` is the generation the request was authorized in. Work authorized before an
    /// invalidation never starts or joins an extraction in a later generation.
    pub fn execute_or_join_with_abort<F>(
        self: &Arc<Self>,
        url: &str,
        scope: &str,
        handler: Arc<dyn BridgeHandler>,
        authorized_gen: u64,
        wait_timeout: Duration,
        abort_check: F,
    ) -> Result<BridgeProbeOutcome, AppError>
    where
        F: Fn() -> bool,
    {
        let key = build_probe_cache_key(url, scope);
        let now_s = (self.clock_secs)();

        let (job, slot) = {
            let mut g = self
                .inner
                .lock()
                .map_err(|_| AppError::new("probe_unavailable", "Probe state unavailable."))?;
            if g.shutting_down {
                return Err(AppError::new("cancelled", "Bridge is shutting down."));
            }
            if !handler.on_extension_allowed() {
                return Err(AppError::new("extension_disabled", "Browser extension access is disabled."));
            }
            if g.generation != authorized_gen {
                return Err(AppError::new("cancelled", "Probe invalidated."));
            }
            if let Some(entry) = g.cache_map.get(&key) {
                if entry.generation == authorized_gen
                    && now_s.saturating_sub(entry.inserted_secs) < self.ttl_secs
                {
                    return Ok(entry.outcome.clone());
                }
                g.cache_map.remove(&key);
                g.cache_order.retain(|k| k != &key);
            }
            if g.total_waiters >= MAX_PROBE_WAITERS {
                return Err(AppError::new("probe_busy", "Too many concurrent probes."));
            }
            let existing = g
                .in_flight
                .get(&key)
                .filter(|job| job.generation == authorized_gen)
                .cloned();
            let joined = if let Some(job) = existing {
                job.subscribers.fetch_add(1, Ordering::AcqRel);
                (job, None)
            } else {
                let Some(slot) = AdmissionGuard::try_acquire(&self.extracting, MAX_CONCURRENT_PROBES)
                else {
                    return Err(AppError::new("probe_busy", "Probe worker busy."));
                };
                let job = Arc::new(InFlightProbe {
                    generation: authorized_gen,
                    controller: Arc::new(ProbeController::new()),
                    subscribers: AtomicUsize::new(1),
                    done: Mutex::new(None),
                    cvar: Condvar::new(),
                });
                g.in_flight.insert(key.clone(), Arc::clone(&job));
                (job, Some(slot))
            };
            g.total_waiters += 1;
            joined
        };

        if let Some(slot) = slot {
            let coord_c = Arc::clone(self);
            let job_c = Arc::clone(&job);
            let key_c = key.clone();
            let url_c = url.to_string();
            let scope_c = scope.to_string();
            let handler_c = Arc::clone(&handler);
            let spawned = self.spawn("rf-bridge-probe", move || {
                let (result, allowed) = catch_unwind(AssertUnwindSafe(|| {
                    let raw = handler_c.on_probe(&url_c, &scope_c, &job_c.controller);
                    (raw.and_then(sanitize_probe_outcome), handler_c.on_extension_allowed())
                }))
                .unwrap_or_else(|_| {
                    (Err(AppError::new("probe_unavailable", "Probe worker failed.")), true)
                });
                drop(slot);
                coord_c.complete(&key_c, &job_c, result, allowed);
            });
            if spawned.is_err() {
                let failed = AppError::new("probe_unavailable", "Probe worker unavailable.");
                self.complete(&key, &job, Err(failed), true);
            }
        }

        let result = Self::wait_for_result(&job, wait_timeout, abort_check);
        self.leave(&key, &job)?;
        if !handler.on_extension_allowed() {
            return Err(AppError::new("extension_disabled", "Browser extension access is disabled."));
        }
        result
    }

    fn complete(
        &self,
        key: &str,
        job: &Arc<InFlightProbe>,
        result: Result<BridgeProbeOutcome, AppError>,
        allowed: bool,
    ) {
        let final_res = if let Ok(mut g) = self.inner.lock() {
            Self::forget_in_flight(&mut g, key, job);
            if !allowed {
                Err(AppError::new("extension_disabled", "Browser extension access is disabled."))
            } else if g.shutting_down || g.generation != job.generation {
                Err(AppError::new("cancelled", "Probe invalidated."))
            } else {
                if let Some(ok_out) = result.as_ref().ok().filter(|out| !out.is_live) {
                    g.cache_order.retain(|k| k != key);
                    g.cache_map.insert(
                        key.to_string(),
                        CachedProbeEntry {
                            outcome: ok_out.clone(),
                            inserted_secs: (self.clock_secs)(),
                            generation: job.generation,
                        },
                    );
                    g.cache_order.push_back(key.to_string());
                    while g.cache_order.len() > self.max_entries {
                        if let Some(evict) = g.cache_order.pop_front() {
                            g.cache_map.remove(&evict);
                        }
                    }
                }
                result
            }
        } else {
            Err(AppError::new("probe_unavailable", "Probe state unavailable."))
        };
        if let Ok(mut d) = job.done.lock() {
            if d.is_none() {
                *d = Some(final_res);
                job.cvar.notify_all();
            }
        }
    }

    fn forget_in_flight(g: &mut ProbeCoordinatorInner, key: &str, job: &Arc<InFlightProbe>) {
        if g.in_flight.get(key).is_some_and(|cur| Arc::ptr_eq(cur, job)) {
            g.in_flight.remove(key);
        }
    }

    fn wait_for_result(
        job: &InFlightProbe,
        wait_timeout: Duration,
        abort_check: impl Fn() -> bool,
    ) -> Result<BridgeProbeOutcome, AppError> {
        let deadline = Instant::now() + wait_timeout;
        let mut guard = job
            .done
            .lock()
            .map_err(|_| AppError::new("probe_unavailable", "Probe lock failed."))?;
        loop {
            if let Some(ref res) = *guard {
                return res.clone();
            }
            if abort_check() {
                return Err(AppError::new("cancelled", "Client disconnected."));
            }
            let rem = deadline.saturating_duration_since(Instant::now());
            if rem.is_zero() {
                return Err(AppError::new("probe_timeout", "Media probe timed out."));
            }
            let step = rem.min(Duration::from_millis(80));
            guard = job
                .cvar
                .wait_timeout(guard, step)
                .map_err(|_| AppError::new("probe_unavailable", "Probe wait failed."))?
                .0;
        }
    }

    /// Stop waiting for `job`. The last caller to leave unfinished work also cancels it and frees
    /// its key, so the same link can be asked for again. Fails when the work was invalidated.
    fn leave(&self, key: &str, job: &Arc<InFlightProbe>) -> Result<(), AppError> {
        let (valid, abandoned) = {
            let mut g = self
                .inner
                .lock()
                .map_err(|_| AppError::new("probe_unavailable", "Probe state unavailable."))?;
            g.total_waiters = g.total_waiters.saturating_sub(1);
            let last = job.subscribers.fetch_sub(1, Ordering::AcqRel) == 1;
            let abandoned = last && job.done.lock().is_ok_and(|d| d.is_none());
            if abandoned {
                Self::forget_in_flight(&mut g, key, job);
            }
            (!g.shutting_down && g.generation == job.generation, abandoned)
        };
        if abandoned {
            job.controller.cancel_active();
        }
        if valid {
            Ok(())
        } else {
            Err(AppError::new("cancelled", "Probe invalidated."))
        }
    }
}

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
    #[serde(default)]
    pub folder_id: Option<String>,
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub browser: Option<String>,
    #[serde(default)]
    pub open_preview_only: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BridgeEnqueueOutcome {
    pub status: String,
    pub task_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub existing_task_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PublicActiveTask {
    pub id: u64,
    pub title: String,
    pub status: String,
    pub percent: f32,
    pub speed_bps: Option<u64>,
    pub eta_secs: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BridgePingInfo {
    pub active_count: usize,
    pub in_tray: bool,
    pub theme: String,
    pub default_quality: String,
    pub active_tasks: Vec<PublicActiveTask>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BridgeFolderItem {
    pub id: String,
    pub label: String,
    pub path: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PublicFolderItem {
    pub folder_id: String,
    pub label: String,
    pub kind: String,
}

/// Stable opaque folder identifier derived from case-folded normalized absolute path.
/// `"default"` is reserved for the user's default download folder.
pub fn compute_folder_id(abs_path: &str) -> String {
    let norm = normalize_folder_key(abs_path);
    let digest = Sha256::digest(norm.as_bytes());
    let mut hex = String::with_capacity(16);
    hex.push_str("fld_");
    for b in &digest[..6] {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

pub fn normalize_folder_key(raw: &str) -> String {
    let trimmed = raw.trim().replace('/', "\\");
    let stripped = trimmed.strip_prefix(r"\\?\").unwrap_or(&trimmed);
    let no_trail = stripped.trim_end_matches('\\');
    if no_trail.len() == 2 && no_trail.as_bytes()[1] == b':' {
        format!("{no_trail}\\").to_ascii_lowercase()
    } else {
        no_trail.to_ascii_lowercase()
    }
}

fn folder_leaf_and_parent(abs_path: &str) -> (String, Option<String>) {
    let p = Path::new(abs_path);
    let leaf = p
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            let trimmed = abs_path.trim().trim_end_matches(['\\', '/']);
            if trimmed.is_empty() {
                "Folder".to_string()
            } else {
                trimmed.to_string()
            }
        });
    let parent = p
        .parent()
        .and_then(|par| par.file_name())
        .and_then(|n| n.to_str())
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .or_else(|| {
            p.parent().map(|par| {
                let s = par.to_string_lossy().trim_end_matches(['\\', '/']).to_string();
                s
            }).filter(|s| !s.is_empty())
        });
    (leaf, parent)
}

/// Build deduplicated ordered folder entries for the browser extension:
/// default -> last used by extension -> pinned (up to 6) -> recent (up to 6).
/// Duplicate leaf names are disambiguated with parent folder name (`Videos (Work)`).
pub fn build_extension_folders(
    default_dir: &str,
    last_ext_dir: Option<&str>,
    pinned: &[String],
    recent: &[String],
) -> Vec<(PublicFolderItem, String)> {
    let mut entries: Vec<(String, String, String)> = Vec::new();
    let mut seen_keys = std::collections::HashSet::new();

    let mut push_unique = |raw: &str, kind: &str, force_default_id: bool| {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return;
        }
        let key = normalize_folder_key(trimmed);
        if !seen_keys.insert(key) {
            return;
        }
        let fid = if force_default_id {
            "default".to_string()
        } else {
            compute_folder_id(trimmed)
        };
        entries.push((fid, trimmed.to_string(), kind.to_string()));
    };

    push_unique(default_dir, "default", true);
    if let Some(last) = last_ext_dir {
        push_unique(last, "last", false);
    }
    for pf in pinned.iter().take(6) {
        push_unique(pf, "pinned", false);
    }
    for rf in recent.iter().take(6) {
        push_unique(rf, "recent", false);
    }

    let mut leaf_counts: HashMap<String, usize> = HashMap::new();
    for (_fid, path, _kind) in &entries {
        let (leaf, _) = folder_leaf_and_parent(path);
        *leaf_counts.entry(leaf.to_ascii_lowercase()).or_insert(0) += 1;
    }

    entries
        .into_iter()
        .map(|(fid, path, kind)| {
            let (leaf, parent) = folder_leaf_and_parent(&path);
            let label = if leaf_counts.get(&leaf.to_ascii_lowercase()).copied().unwrap_or(0) > 1 {
                match parent {
                    Some(par) if !par.is_empty() => format!("{leaf} ({par})"),
                    _ => leaf,
                }
            } else {
                leaf
            };
            (
                PublicFolderItem {
                    folder_id: fid,
                    label,
                    kind,
                },
                path,
            )
        })
        .collect()
}

pub fn is_allowed_host_header(host_header: Option<&str>, port: u16) -> bool {
    let Some(raw) = host_header.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    let low = raw.to_ascii_lowercase();
    let p_str = port.to_string();
    low == "127.0.0.1"
        || low == "localhost"
        || low == format!("127.0.0.1:{p_str}")
        || low == format!("localhost:{p_str}")
}

pub trait BridgeHandler: Send + Sync {
    fn on_ping(&self) -> BridgePingInfo;
    fn on_enqueue(&self, payload: BridgeEnqueuePayload) -> Result<BridgeEnqueueOutcome, AppError>;
    fn on_focus(&self, _tab: Option<&str>) {}
    fn on_list_folders(&self) -> Vec<BridgeFolderItem> {
        Vec::new()
    }
    fn on_list_public_folders(&self) -> Vec<PublicFolderItem> {
        self.on_list_folders()
            .into_iter()
            .map(|f| PublicFolderItem {
                folder_id: if f.is_default {
                    "default".to_string()
                } else if f.id.starts_with("fld_") {
                    f.id
                } else {
                    compute_folder_id(&f.path)
                },
                label: f.label,
                kind: if f.is_default {
                    "default".to_string()
                } else {
                    "pinned".to_string()
                },
            })
            .collect()
    }
    fn on_register_folder(&self, _path: &str) -> Result<PublicFolderItem, AppError> {
        Err(AppError::internal("Folder registration not supported by handler."))
    }
    fn on_extension_allowed(&self) -> bool {
        true
    }
    fn on_app_lang(&self) -> &'static str {
        "ar"
    }
    fn on_extension_contact(&self, _browser: Option<&str>) {}
    fn on_legacy_extension_detected(&self) {}
    fn on_pairing_requested(&self, _challenge: PairingChallengeInfo) {}
    fn on_probe(
        &self,
        _url: &str,
        _scope: &str,
        _controller: &ProbeController,
    ) -> Result<BridgeProbeOutcome, AppError> {
        Err(AppError::new(
            "probe_unavailable",
            "Probe handler is not configured.",
        ))
    }
    fn on_validate_probe_url_syntax(&self, raw_url: &str) -> Result<String, AppError> {
        validate_extension_probe_url(raw_url, false)
    }
    fn on_validate_probe_url(&self, raw_url: &str) -> Result<String, AppError> {
        validate_extension_probe_url(raw_url, true)
    }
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

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredPairedClient {
    client_id: String,
    browser_label: String,
    token_dpapi: String,
    paired_at_ms: u64,
    #[serde(default)]
    last_seen_ms: Option<u64>,
}

#[derive(Debug, Clone)]
struct PendingChallenge {
    challenge_id: String,
    browser_label: String,
    code: String,
    expires_at_ms: u64,
    approved: bool,
    denied: bool,
    consumed: bool,
    issued_token: Option<String>,
    issued_client_id: Option<String>,
}

#[derive(Default)]
struct PairingState {
    clients: Vec<StoredPairedClient>,
    challenges: Vec<PendingChallenge>,
    request_timestamps_ms: VecDeque<u64>,
}

impl PairingState {
    fn load(path: &Path) -> Self {
        let mut st = Self::default();
        if let Ok(raw) = std::fs::read_to_string(path) {
            if let Ok(clients) = serde_json::from_str::<Vec<StoredPairedClient>>(&raw) {
                st.clients = clients;
            }
        }
        st
    }

    fn persist(&self, path: &Path) {
        if let Ok(bytes) = serde_json::to_vec_pretty(&self.clients) {
            let _ = atomic_write(path, &bytes);
        }
    }

    fn prune_expired(&mut self, now: u64) {
        self.challenges
            .retain(|c| !c.consumed && !c.denied && c.expires_at_ms > now);
        while let Some(&front) = self.request_timestamps_ms.front() {
            if now.saturating_sub(front) > 60_000 {
                self.request_timestamps_ms.pop_front();
            } else {
                break;
            }
        }
    }

    fn authenticate_client_token(&mut self, provided: &str, now: u64) -> Option<String> {
        if provided.trim().is_empty() {
            return None;
        }
        for c in &mut self.clients {
            if let Ok(plain) = unprotect_secret(&c.token_dpapi) {
                if constant_time_token_eq(&plain, provided) {
                    c.last_seen_ms = Some(now);
                    return Some(c.client_id.clone());
                }
            }
        }
        None
    }

    fn list_client_info(&self) -> Vec<PairedClientInfo> {
        self.clients
            .iter()
            .map(|c| PairedClientInfo {
                client_id: c.client_id.clone(),
                browser_label: c.browser_label.clone(),
                paired_at_ms: c.paired_at_ms,
                last_seen_ms: c.last_seen_ms,
            })
            .collect()
    }

    fn list_pending_info(&mut self, now: u64) -> Vec<PairingChallengeInfo> {
        self.prune_expired(now);
        self.challenges
            .iter()
            .map(|c| PairingChallengeInfo {
                challenge_id: c.challenge_id.clone(),
                browser_label: c.browser_label.clone(),
                code: c.code.clone(),
                expires_at_ms: c.expires_at_ms,
                approved: c.approved,
            })
            .collect()
    }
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
    paired_file: PathBuf,
    pairing: Arc<Mutex<PairingState>>,
    probe_coord: Arc<BridgeProbeCoordinator>,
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
        let paired_file = state_file
            .parent()
            .map(|p| p.join("paired_clients.json"))
            .unwrap_or_else(|| PathBuf::from("paired_clients.json"));
        Self::start_with_paired_file(state_file, paired_file, preferred_port, handler)
    }

    pub fn start_with_paired_file(
        state_file: PathBuf,
        paired_file: PathBuf,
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

        let pairing = Arc::new(Mutex::new(PairingState::load(&paired_file)));
        let probe_coord = Arc::new(BridgeProbeCoordinator::new());
        let shutdown = Arc::new(AtomicBool::new(false));
        let accepted = Arc::new(AtomicU64::new(0));
        let rejected = Arc::new(AtomicU64::new(0));
        let dedup = Arc::new(Mutex::new(DedupCache::new()));

        let shutdown_c = Arc::clone(&shutdown);
        let accepted_c = Arc::clone(&accepted);
        let rejected_c = Arc::clone(&rejected);
        let token_c = token.clone();
        let pairing_c = Arc::clone(&pairing);
        let probe_coord_c = Arc::clone(&probe_coord);
        let paired_file_c = paired_file.clone();

        let handle = thread::spawn(move || {
            while !shutdown_c.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, _addr)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
                        let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
                        let ok = handle_http_request(
                            stream,
                            actual_port,
                            &token_c,
                            Arc::clone(&handler),
                            &dedup,
                            &pairing_c,
                            &paired_file_c,
                            Arc::clone(&probe_coord_c),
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
            paired_file,
            pairing,
            probe_coord,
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

    pub fn list_paired_clients(&self) -> Vec<PairedClientInfo> {
        self.pairing
            .lock()
            .map(|p| p.list_client_info())
            .unwrap_or_default()
    }

    pub fn list_pending_challenges(&self) -> Vec<PairingChallengeInfo> {
        self.pairing
            .lock()
            .map(|mut p| p.list_pending_info(now_ms()))
            .unwrap_or_default()
    }

    /// Explicitly approve a pending short-lived pairing challenge so the next `/v1/pair/complete`
    /// call receives a scoped per-client token (single-use).
    pub fn approve_challenge(&self, challenge_id: &str) -> Result<PairedClientInfo, AppError> {
        let now = now_ms();
        let mut p = self
            .pairing
            .lock()
            .map_err(|_| AppError::internal("pairing lock poisoned"))?;
        p.prune_expired(now);
        let Some(pos) = p.challenges.iter().position(|c| c.challenge_id == challenge_id) else {
            return Err(AppError::invalid_input("Pairing challenge expired or not found."));
        };
        let label = p.challenges[pos].browser_label.clone();
        let client_id = format!("client_{}", &uuid::Uuid::new_v4().simple().to_string()[..12]);
        let plain_token = generate_csprng_hex_32();
        let token_dpapi = protect_secret(&plain_token)?;

        p.challenges[pos].approved = true;
        p.challenges[pos].issued_token = Some(plain_token);
        p.challenges[pos].issued_client_id = Some(client_id.clone());

        let record = StoredPairedClient {
            client_id: client_id.clone(),
            browser_label: label.clone(),
            token_dpapi,
            paired_at_ms: now,
            last_seen_ms: None,
        };
        p.clients.push(record);
        p.persist(&self.paired_file);

        Ok(PairedClientInfo {
            client_id,
            browser_label: label,
            paired_at_ms: now,
            last_seen_ms: None,
        })
    }

    pub fn deny_challenge(&self, challenge_id: &str) -> bool {
        if let Ok(mut p) = self.pairing.lock() {
            if let Some(ch) = p.challenges.iter_mut().find(|c| c.challenge_id == challenge_id) {
                ch.denied = true;
                ch.issued_token = None;
                return true;
            }
        }
        false
    }

    pub fn revoke_client(&self, client_id: &str) -> bool {
        if let Ok(mut p) = self.pairing.lock() {
            let before = p.clients.len();
            p.clients.retain(|c| c.client_id != client_id);
            if p.clients.len() != before {
                p.persist(&self.paired_file);
                return true;
            }
        }
        false
    }

    pub fn revoke_all_clients(&self) -> usize {
        if let Ok(mut p) = self.pairing.lock() {
            let removed = p.clients.len();
            p.clients.clear();
            p.challenges.clear();
            p.persist(&self.paired_file);
            return removed;
        }
        0
    }

    pub fn invalidate_probe_cache(&self) {
        self.probe_coord.invalidate_cache();
    }

    pub fn stop(&self) {
        self.shutdown.store(true, Ordering::Release);
        self.probe_coord.shutdown_and_cancel_all();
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

fn sanitize_browser_label(raw: &str) -> String {
    let clean: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
        .take(32)
        .collect();
    if clean.trim().is_empty() {
        "Browser".to_string()
    } else {
        clean.trim().to_string()
    }
}

fn is_valid_probe_request_id(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    (1..=64).contains(&bytes.len())
        && bytes
            .iter()
            .all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn is_json_content_type(ct: Option<&str>) -> bool {
    let Some(raw) = ct.map(str::trim) else {
        return false;
    };
    let mime = raw.split(';').next().unwrap_or("").trim();
    mime.eq_ignore_ascii_case("application/json")
}

fn allowlisted_probe_error_code(code: &str) -> (&'static str, u16, &'static str) {
    match code {
        "invalid_url" => ("invalid_url", 400, "Bad Request"),
        "extension_disabled" => ("extension_disabled", 403, "Forbidden"),
        "no_media" => ("no_media", 422, "Unprocessable Entity"),
        "probe_busy" => ("probe_busy", 429, "Too Many Requests"),
        "probe_timeout" => ("probe_timeout", 504, "Gateway Timeout"),
        "cancelled" | "probe_cancelled" => ("cancelled", 408, "Request Timeout"),
        _ => ("probe_unavailable", 422, "Unprocessable Entity"),
    }
}

fn is_tcp_peer_disconnected(stream: &TcpStream) -> bool {
    let _ = stream.set_nonblocking(true);
    let mut b = [0u8; 1];
    let disconnected = match stream.peek(&mut b) {
        Ok(0) => true,
        Ok(_) => false,
        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => false,
        Err(_) => true,
    };
    let _ = stream.set_nonblocking(false);
    disconnected
}

fn handle_http_request(
    mut stream: TcpStream,
    listen_port: u16,
    session_token: &str,
    handler: Arc<dyn BridgeHandler>,
    dedup: &Arc<Mutex<DedupCache>>,
    pairing: &Arc<Mutex<PairingState>>,
    paired_file: &Path,
    probe_coord: Arc<BridgeProbeCoordinator>,
) -> bool {
    let mut raw = Vec::with_capacity(2048);
    let mut chunk = [0u8; 1024];
    let header_end;

    loop {
        match stream.read(&mut chunk) {
            Ok(0) => return false,
            Ok(n) => {
                raw.extend_from_slice(&chunk[..n]);
                if let Some(pos) = find_header_end(&raw) {
                    header_end = pos;
                    break;
                }
                if raw.len() > MAX_BRIDGE_HEADER_BYTES {
                    send_json(&mut stream, 413, "Payload Too Large", None, &json!({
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

    let host_header = headers.get("host").map(String::as_str);
    if !is_allowed_host_header(host_header, listen_port) {
        send_json(&mut stream, 403, "Forbidden", None, &json!({
            "ok": false,
            "error": "forbidden_host",
            "message": "Host header is not allowed."
        }));
        return false;
    }

    let origin_header = headers.get("origin").map(String::as_str);
    if !is_allowed_origin(origin_header) {
        send_json(&mut stream, 403, "Forbidden", None, &json!({
            "ok": false,
            "error": "forbidden_origin",
            "message": "Origin is not allowed to call ReelFinch local bridge."
        }));
        return false;
    }

    let cors_origin = origin_header;
    if method.eq_ignore_ascii_case("OPTIONS") {
        send_cors_preflight(&mut stream, cors_origin);
        return true;
    }

    // Read body up to MAX_BRIDGE_BODY_BYTES before routing.
    let content_length: usize = match headers.get("content-length") {
        Some(raw_len) => match raw_len.parse::<usize>() {
            Ok(v) if v <= MAX_BRIDGE_BODY_BYTES => v,
            Ok(_) => {
                send_json(&mut stream, 413, "Payload Too Large", cors_origin, &json!({
                    "ok": false,
                    "error": "payload_too_large",
                    "message": "Request body exceeds 8192 byte limit."
                }));
                return false;
            }
            Err(_) => {
                send_json(&mut stream, 400, "Bad Request", cors_origin, &json!({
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
        send_json(&mut stream, 413, "Payload Too Large", cors_origin, &json!({
            "ok": false,
            "error": "payload_too_large"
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
                    send_json(&mut stream, 413, "Payload Too Large", cors_origin, &json!({
                        "ok": false,
                        "error": "payload_too_large"
                    }));
                    return false;
                }
            }
            Err(_) => break,
        }
    }

    // Legacy pairing endpoint: notify UI and tell old unpacked extensions to reload the new extension folder.
    // Already-paired tokens remain accepted on /v1/ping, /v1/folders, and /v1/enqueue for compatibility.
    if method == "POST" && target_path == "/v1/pair/request" {
        handler.on_legacy_extension_detected();
        send_json(&mut stream, 410, "Gone", cors_origin, &json!({
            "ok": false,
            "error": "update_extension_required",
            "message": "Update the ReelFinch browser extension from Settings. Pairing codes are no longer used."
        }));
        return false;
    }

    if method == "POST" && target_path == "/v1/pair/complete" {
        let challenge_id = serde_json::from_slice::<serde_json::Value>(&body)
            .ok()
            .and_then(|v| v.get("challenge_id").and_then(|s| s.as_str()).map(str::to_string))
            .unwrap_or_default();
        if challenge_id.is_empty() {
            send_json(&mut stream, 400, "Bad Request", cors_origin, &json!({
                "ok": false,
                "error": "missing_challenge_id"
            }));
            return false;
        }
        let now = now_ms();
        let Ok(mut p) = pairing.lock() else {
            send_json(&mut stream, 500, "Internal Server Error", cors_origin, &json!({"ok": false}));
            return false;
        };
        let Some(pos) = p.challenges.iter().position(|c| c.challenge_id == challenge_id) else {
            send_json(&mut stream, 404, "Not Found", cors_origin, &json!({
                "ok": false,
                "error": "challenge_not_found",
                "message": "Pairing challenge not found or expired."
            }));
            return false;
        };
        let ch = &mut p.challenges[pos];
        if ch.expires_at_ms <= now {
            ch.consumed = true;
            ch.issued_token = None;
            send_json(&mut stream, 410, "Gone", cors_origin, &json!({
                "ok": false,
                "error": "challenge_expired",
                "message": "Pairing code expired. Request a new code."
            }));
            return false;
        }
        if ch.denied {
            ch.consumed = true;
            send_json(&mut stream, 403, "Forbidden", cors_origin, &json!({
                "ok": false,
                "error": "pairing_denied",
                "message": "Pairing was denied in ReelFinch."
            }));
            return false;
        }
        if ch.consumed {
            send_json(&mut stream, 409, "Conflict", cors_origin, &json!({
                "ok": false,
                "error": "challenge_used",
                "message": "Pairing challenge was already used."
            }));
            return false;
        }
        if !ch.approved {
            send_json(&mut stream, 202, "Accepted", cors_origin, &json!({
                "ok": true,
                "status": "pending_approval",
                "message": "Waiting for explicit approval in ReelFinch."
            }));
            return true;
        }
        let token_opt = ch.issued_token.take();
        let client_id_opt = ch.issued_client_id.take();
        ch.consumed = true;
        match (token_opt, client_id_opt) {
            (Some(tok), Some(cid)) => {
                send_json(&mut stream, 200, "OK", cors_origin, &json!({
                    "ok": true,
                    "status": "paired",
                    "client_id": cid,
                    "token": tok
                }));
                return true;
            }
            _ => {
                send_json(&mut stream, 409, "Conflict", cors_origin, &json!({
                    "ok": false,
                    "error": "challenge_used"
                }));
                return false;
            }
        }
    }

    // Authenticated endpoints: accept active paired client tokens OR session bridge token.
    // Supports X-REELFINCH-Token + legacy X-BYLOAD-Token & X-YTDN-Token.
    let provided_token = headers
        .get("x-reelfinch-token")
        .or_else(|| headers.get("x-byload-token"))
        .or_else(|| headers.get("x-ytdn-token"))
        .map(String::as_str)
        .unwrap_or("");

    let paired_client_id = pairing
        .lock()
        .ok()
        .and_then(|mut p| p.authenticate_client_token(provided_token, now_ms()));
    let session_ok = constant_time_token_eq(session_token, provided_token);

    if paired_client_id.is_none() && !session_ok {
        send_json(&mut stream, 401, "Unauthorized", cors_origin, &json!({
            "ok": false,
            "error": "unauthorized",
            "message": "Missing, invalid, or revoked bridge pairing token."
        }));
        return false;
    }

    let browser_hdr = headers.get("x-reelfinch-browser").map(|s| sanitize_browser_label(s));
    handler.on_extension_contact(browser_hdr.as_deref());

    if target_path == "/v1/probe" && method != "POST" {
        send_json(&mut stream, 405, "Method Not Allowed", cors_origin, &json!({
            "ok": false,
            "error": "method_not_allowed"
        }));
        return false;
    }

    match (method, target_path) {
        ("POST", "/v1/probe") => {
            if !session_ok {
                send_json(&mut stream, 403, "Forbidden", cors_origin, &json!({
                    "ok": false,
                    "error": "session_token_required"
                }));
                return false;
            }
            // Read before the permission check, so turning access off and on again in between is
            // always noticed.
            let authorized_gen = probe_coord.current_generation();
            if !handler.on_extension_allowed() {
                send_json(&mut stream, 403, "Forbidden", cors_origin, &json!({
                    "ok": false,
                    "error": "extension_disabled"
                }));
                return false;
            }
            if !is_json_content_type(headers.get("content-type").map(String::as_str)) {
                send_json(&mut stream, 415, "Unsupported Media Type", cors_origin, &json!({
                    "ok": false,
                    "error": "unsupported_media_type"
                }));
                return false;
            }
            let payload: BridgeProbeRequest = match serde_json::from_slice(&body) {
                Ok(p) => p,
                Err(_) => {
                    send_json(&mut stream, 400, "Bad Request", cors_origin, &json!({
                        "ok": false,
                        "error": "invalid_url"
                    }));
                    return false;
                }
            };
            if !is_valid_probe_request_id(&payload.request_id)
                || !matches!(payload.scope.as_str(), "single" | "playlist")
                || payload.url.trim().is_empty()
                || payload.url.len() > 4096
            {
                send_json(&mut stream, 400, "Bad Request", cors_origin, &json!({
                    "ok": false,
                    "error": "invalid_url"
                }));
                return false;
            }
            let syntax_url = match handler.on_validate_probe_url_syntax(&payload.url) {
                Ok(u) => u,
                Err(e) => {
                    let (code, status, reason) = allowlisted_probe_error_code(&e.code);
                    send_json(&mut stream, status, reason, cors_origin, &json!({
                        "ok": false,
                        "request_id": payload.request_id,
                        "error": code
                    }));
                    return false;
                }
            };
            let permits = probe_coord
                .try_acquire_admission()
                .and_then(|admission| Some((admission, try_acquire_resolver()?)));
            let Some((admission_guard, resolver_permit)) = permits else {
                send_json(&mut stream, 429, "Too Many Requests", cors_origin, &json!({
                    "ok": false,
                    "request_id": payload.request_id,
                    "error": "probe_busy"
                }));
                return false;
            };
            let cors_owned = cors_origin.map(str::to_string);
            let req_id = payload.request_id;
            let scope = payload.scope;
            let unavailable = json!({
                "ok": false,
                "request_id": req_id,
                "error": "probe_unavailable"
            });
            let Ok(mut reply_if_not_started) = stream.try_clone() else {
                send_json(&mut stream, 422, "Unprocessable Entity", cors_origin, &unavailable);
                return false;
            };
            let spawner = Arc::clone(&probe_coord);
            let spawn_res = spawner.spawn("rf-probe-http", move || {
                    let _guard = admission_guard;
                    let worker_start = Instant::now();
                    // Run potentially blocking DNS validation inside the worker thread, NEVER on the accept loop.
                    let dns_res = {
                        let (tx, rx) = std::sync::mpsc::channel();
                        let h_dns = Arc::clone(&handler);
                        let u_dns = syntax_url.clone();
                        let started = probe_coord.spawn("rf-probe-dns", move || {
                            let permit = resolver_permit;
                            let checked = h_dns.on_validate_probe_url(&u_dns);
                            drop(permit);
                            let _ = tx.send(checked);
                        });
                        if started.is_err() {
                            Err(AppError::new("probe_unavailable", "DNS worker unavailable."))
                        } else {
                            let deadline = worker_start + PROBE_WAIT_TIMEOUT;
                            loop {
                                if is_tcp_peer_disconnected(&stream) {
                                    break Err(AppError::new("cancelled", "Client disconnected."));
                                }
                                if probe_coord.current_generation() != authorized_gen {
                                    break Err(AppError::new("cancelled", "Probe invalidated."));
                                }
                                let rem = deadline.saturating_duration_since(Instant::now());
                                if rem.is_zero() {
                                    break Err(AppError::new("probe_timeout", "DNS validation timed out."));
                                }
                                match rx.recv_timeout(rem.min(Duration::from_millis(80))) {
                                    Ok(r) => break r,
                                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                                        break Err(AppError::new("probe_unavailable", "DNS validation failed."));
                                    }
                                }
                            }
                        }
                    };
                    let valid_url = match dns_res {
                        Ok(u) => u,
                        Err(e) => {
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
                            let (code, status, reason) = allowlisted_probe_error_code(&e.code);
                            send_json(
                                &mut stream,
                                status,
                                reason,
                                cors_owned.as_deref(),
                                &json!({
                                    "ok": false,
                                    "request_id": req_id,
                                    "error": code
                                }),
                            );
                            return;
                        }
                    };
                    if probe_coord.current_generation() != authorized_gen {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
                        send_json(
                            &mut stream,
                            409,
                            "Conflict",
                            cors_owned.as_deref(),
                            &json!({
                                "ok": false,
                                "request_id": req_id,
                                "error": "cancelled"
                            }),
                        );
                        return;
                    }
                    let rem_timeout = PROBE_WAIT_TIMEOUT.saturating_sub(worker_start.elapsed());
                    let outcome = if rem_timeout.is_zero() {
                        Err(AppError::new("probe_timeout", "Media probe timed out."))
                    } else if !handler.on_extension_allowed() {
                        Err(AppError::new("extension_disabled", "Browser extension access is disabled."))
                    } else {
                        probe_coord.execute_or_join_with_abort(
                            &valid_url,
                            &scope,
                            handler,
                            authorized_gen,
                            rem_timeout,
                            || is_tcp_peer_disconnected(&stream),
                        )
                    };
                    let _ = stream.set_nonblocking(false);
                    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
                    match outcome {
                        Ok(out) => {
                            send_json(
                                &mut stream,
                                200,
                                "OK",
                                cors_owned.as_deref(),
                                &json!({
                                    "ok": true,
                                    "request_id": req_id,
                                    "is_live": out.is_live,
                                    "is_playlist": out.is_playlist,
                                    "is_audio_only": out.is_audio_only,
                                    "available_qualities": out.available_qualities
                                }),
                            );
                        }
                        Err(e) => {
                            let (code, status, reason) = allowlisted_probe_error_code(&e.code);
                            send_json(
                                &mut stream,
                                status,
                                reason,
                                cors_owned.as_deref(),
                                &json!({
                                    "ok": false,
                                    "request_id": req_id,
                                    "error": code
                                }),
                            );
                        }
                    }
                });
            if spawn_res.is_err() {
                send_json(&mut reply_if_not_started, 422, "Unprocessable Entity", cors_origin, &unavailable);
                return false;
            }
            true
        }
        ("GET", "/v1/ping") => {
            let info = handler.on_ping();
            let theme = if info.theme.eq_ignore_ascii_case("light") {
                "light"
            } else {
                "dark"
            };
            let active_tasks: Vec<&PublicActiveTask> = info.active_tasks.iter().take(3).collect();
            send_json(&mut stream, 200, "OK", cors_origin, &json!({
                "ok": true,
                "app": "ReelFinch",
                "version": env!("CARGO_PKG_VERSION"),
                "pid": std::process::id(),
                "active_count": info.active_count,
                "in_tray": info.in_tray,
                "theme": theme,
                "default_quality": info.default_quality,
                "active_tasks": active_tasks,
                "extension_allowed": handler.on_extension_allowed(),
                "app_lang": handler.on_app_lang(),
                "paired": paired_client_id.is_some()
            }));
            true
        }
        ("POST", "/v1/focus") => {
            let tab: Option<String> = if body.iter().all(|b| b.is_ascii_whitespace()) {
                None
            } else {
                match serde_json::from_slice::<serde_json::Value>(&body) {
                    Ok(v) => match v.get("tab") {
                        None | Some(serde_json::Value::Null) => None,
                        Some(serde_json::Value::String(s)) => {
                            let low = s.trim().to_ascii_lowercase();
                            if low.is_empty() {
                                None
                            } else if low == "queue" || low == "download" {
                                Some(low)
                            } else {
                                send_json(&mut stream, 400, "Bad Request", cors_origin, &json!({
                                    "ok": false,
                                    "error": "invalid_tab",
                                    "message": "Tab must be 'queue' or 'download'."
                                }));
                                return false;
                            }
                        }
                        Some(_) => {
                            send_json(&mut stream, 400, "Bad Request", cors_origin, &json!({
                                "ok": false,
                                "error": "invalid_tab",
                                "message": "Tab must be a string."
                            }));
                            return false;
                        }
                    },
                    Err(e) => {
                        send_json(&mut stream, 400, "Bad Request", cors_origin, &json!({
                            "ok": false,
                            "error": "invalid_json",
                            "message": format!("Invalid JSON body: {e}")
                        }));
                        return false;
                    }
                }
            };
            handler.on_focus(tab.as_deref());
            send_json(&mut stream, 200, "OK", cors_origin, &json!({
                "ok": true,
                "focused": true,
                "tab": tab
            }));
            true
        }
        ("GET", "/v1/folders") => {
            if !handler.on_extension_allowed() {
                send_json(&mut stream, 403, "Forbidden", cors_origin, &json!({
                    "ok": false,
                    "error": "extension_disabled",
                    "message": "Browser extension access is turned off in ReelFinch Settings."
                }));
                return false;
            }
            let folders = handler.on_list_public_folders();
            send_json(&mut stream, 200, "OK", cors_origin, &json!({
                "ok": true,
                "folders": folders
            }));
            true
        }
        ("POST", "/v1/folders/register") => {
            if !session_ok {
                send_json(&mut stream, 403, "Forbidden", cors_origin, &json!({
                    "ok": false,
                    "error": "session_token_required",
                    "message": "Folder registration requires the local native host session."
                }));
                return false;
            }
            if !handler.on_extension_allowed() {
                send_json(&mut stream, 403, "Forbidden", cors_origin, &json!({
                    "ok": false,
                    "error": "extension_disabled",
                    "message": "Browser extension access is turned off in ReelFinch Settings."
                }));
                return false;
            }
            let raw_path = serde_json::from_slice::<serde_json::Value>(&body)
                .ok()
                .and_then(|v| v.get("path").and_then(|p| p.as_str()).map(str::to_string))
                .unwrap_or_default();
            if raw_path.trim().is_empty() {
                send_json(&mut stream, 400, "Bad Request", cors_origin, &json!({
                    "ok": false,
                    "error": "invalid_input",
                    "message": "Folder path is required."
                }));
                return false;
            }
            match handler.on_register_folder(&raw_path) {
                Ok(item) => {
                    send_json(&mut stream, 200, "OK", cors_origin, &json!({
                        "ok": true,
                        "folder_id": item.folder_id,
                        "label": item.label,
                        "kind": item.kind
                    }));
                    true
                }
                Err(e) => {
                    let status = if e.code == "invalid_input" { 400 } else { 500 };
                    let reason = if status == 400 { "Bad Request" } else { "Internal Server Error" };
                    send_json(&mut stream, status, reason, cors_origin, &json!({
                        "ok": false,
                        "error": e.code,
                        "message": e.message
                    }));
                    false
                }
            }
        }
        ("POST", "/v1/pair/unpair") => {
            if let Some(cid) = paired_client_id {
                if let Ok(mut p) = pairing.lock() {
                    p.clients.retain(|c| c.client_id != cid);
                    p.persist(paired_file);
                }
            }
            send_json(&mut stream, 200, "OK", cors_origin, &json!({
                "ok": true,
                "status": "unpaired"
            }));
            true
        }
        ("POST", "/v1/enqueue") => {
            let payload: BridgeEnqueuePayload = match serde_json::from_slice(&body) {
                Ok(p) => p,
                Err(e) => {
                    send_json(&mut stream, 400, "Bad Request", cors_origin, &json!({
                        "ok": false,
                        "error": "invalid_json",
                        "message": format!("Invalid JSON body: {e}")
                    }));
                    return false;
                }
            };
            if let Err(e) = validate_media_url(&payload.url) {
                send_json(&mut stream, 400, "Bad Request", cors_origin, &json!({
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
                            send_json(&mut stream, 200, "OK", cors_origin, &json!({
                                "ok": true,
                                "status": "duplicate",
                                "task_id": existing_tid,
                                "existing_task_id": existing_tid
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
                            cache.insert(rid, out.task_id.or(out.existing_task_id));
                        }
                    }
                    send_json(&mut stream, 200, "OK", cors_origin, &json!({
                        "ok": true,
                        "status": out.status,
                        "task_id": out.task_id,
                        "existing_task_id": out.existing_task_id,
                        "message": out.message
                    }));
                    true
                }
                Err(e) => {
                    let status = if e.code == "extension_disabled" {
                        403
                    } else if matches!(
                        e.code.as_str(),
                        "invalid_input" | "unknown_folder_id" | "unknown_folder_path" | "folder_unavailable"
                    ) {
                        400
                    } else {
                        500
                    };
                    let reason = match status {
                        403 => "Forbidden",
                        400 => "Bad Request",
                        _ => "Internal Server Error",
                    };
                    send_json(&mut stream, status, reason, cors_origin, &json!({
                        "ok": false,
                        "error": e.code,
                        "message": e.message
                    }));
                    false
                }
            }
        }
        _ => {
            send_json(&mut stream, 404, "Not Found", cors_origin, &json!({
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
        focused_tabs: Mutex<Vec<Option<String>>>,
        ping_tasks: Vec<PublicActiveTask>,
    }

    impl BridgeHandler for TestBridgeHandler {
        fn on_ping(&self) -> BridgePingInfo {
            BridgePingInfo {
                active_count: self.ping_tasks.len().max(1),
                in_tray: false,
                theme: "light".to_string(),
                default_quality: "720".to_string(),
                active_tasks: self.ping_tasks.clone(),
            }
        }
        fn on_focus(&self, tab: Option<&str>) {
            if let Ok(mut g) = self.focused_tabs.lock() {
                g.push(tab.map(str::to_string));
            }
        }
        fn on_enqueue(&self, _payload: BridgeEnqueuePayload) -> Result<BridgeEnqueueOutcome, AppError> {
            let tid = self.seq.fetch_add(1, Ordering::SeqCst) + 1;
            Ok(BridgeEnqueueOutcome {
                status: "enqueued".to_string(),
                task_id: Some(tid),
                existing_task_id: None,
                message: None,
            })
        }
        fn on_list_folders(&self) -> Vec<BridgeFolderItem> {
            vec![BridgeFolderItem {
                id: "default".to_string(),
                label: "Default".to_string(),
                path: r"D:\Downloads".to_string(),
                is_default: true,
            }]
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
        let handler = Arc::new(TestBridgeHandler {
            seq: AtomicU64::new(0),
            focused_tabs: Mutex::new(Vec::new()),
            ping_tasks: Vec::new(),
        });
        let server = LocalBridgeServer::start(state_file.clone(), Some(0), handler).unwrap();
        let port = server.port();
        let token = server.token().to_string();
        assert_eq!(token.len(), 64);

        let (c1, _) = raw_http(port, "GET /v1/ping HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
        assert_eq!(c1, 401);
        let (c2, _) = raw_http(port, "GET /v1/ping HTTP/1.1\r\nHost: 127.0.0.1\r\nX-REELFINCH-Token: deadbeef\r\nConnection: close\r\n\r\n");
        assert_eq!(c2, 401);

        let (c3, _) = raw_http(
            port,
            &format!("GET /v1/ping HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: https://evil.example\r\nX-REELFINCH-Token: {token}\r\nConnection: close\r\n\r\n"),
        );
        assert_eq!(c3, 403);

        for hdr in ["X-REELFINCH-Token", "X-BYLOAD-Token", "X-YTDN-Token"] {
            let (code, body) = raw_http(
                port,
                &format!("GET /v1/ping HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: chrome-extension://abcdefghijklmnop\r\n{hdr}: {token}\r\nConnection: close\r\n\r\n"),
            );
            assert_eq!(code, 200);
            assert!(body.contains("\"ReelFinch\""));
        }

        let huge = "a".repeat(9000);
        let (c4, _) = raw_http(
            port,
            &format!("POST /v1/enqueue HTTP/1.1\r\nHost: 127.0.0.1\r\nX-REELFINCH-Token: {token}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{huge}", huge.len()),
        );
        assert_eq!(c4, 413);

        for bad_url in ["javascript:alert(1)", "file:///C:/Windows/win.ini"] {
            let payload = format!(r#"{{"url":"{bad_url}"}}"#);
            let (code, _) = raw_http(
                port,
                &format!("POST /v1/enqueue HTTP/1.1\r\nHost: 127.0.0.1\r\nX-REELFINCH-Token: {token}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}", payload.len()),
            );
            assert_eq!(code, 400);
        }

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

    #[test]
    fn pairing_requires_approval_is_single_use_and_revokes_immediately() {
        let tmp = std::env::temp_dir().join(format!("rf_pair_{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&tmp).unwrap();
        let state_file = tmp.join("bridge_state.json");
        let handler = Arc::new(TestBridgeHandler {
            seq: AtomicU64::new(0),
            focused_tabs: Mutex::new(Vec::new()),
            ping_tasks: Vec::new(),
        });
        let server = LocalBridgeServer::start(state_file, Some(0), handler).unwrap();
        let port = server.port();

        // Request pairing returns update_extension_required (legacy flow retired).
        let body = r#"{"browser":"Chrome"}"#;
        let (c1, b1) = raw_http(
            port,
            &format!("POST /v1/pair/request HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: chrome-extension://abcdef\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()),
        );
        assert_eq!(c1, 410);
        assert!(b1.contains("update_extension_required"));

        // Host header DNS-rebinding guard rejects non-loopback Host.
        let (chost, _) = raw_http(
            port,
            "GET /v1/ping HTTP/1.1\r\nHost: evil.attacker\r\nOrigin: chrome-extension://abcdef\r\nConnection: close\r\n\r\n",
        );
        assert_eq!(chost, 403);

        server.stop();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn focus_enforces_token_and_host_and_ping_sanitizes_active_tasks() {
        let tmp = std::env::temp_dir().join(format!("rf_focus_{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&tmp).unwrap();
        let state_file = tmp.join("bridge_state.json");
        let tasks = (1..=5u64)
            .map(|id| PublicActiveTask {
                id,
                title: format!("Video {id}"),
                status: if id == 1 { "downloading" } else { "queued" }.to_string(),
                percent: (id as f32) * 15.0,
                speed_bps: if id == 1 { Some(2_500_000) } else { None },
                eta_secs: if id == 1 { Some(42) } else { None },
            })
            .collect();
        let handler = Arc::new(TestBridgeHandler {
            seq: AtomicU64::new(0),
            focused_tabs: Mutex::new(Vec::new()),
            ping_tasks: tasks,
        });
        let handler_ref = Arc::clone(&handler);
        let server = LocalBridgeServer::start(state_file, Some(0), handler).unwrap();
        let port = server.port();
        let token = server.token().to_string();

        // /v1/focus rejects missing token (401) and invalid token (401).
        let (c_no_tok, _) = raw_http(
            port,
            "POST /v1/focus HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
        assert_eq!(c_no_tok, 401);
        let (c_bad_tok, _) = raw_http(
            port,
            "POST /v1/focus HTTP/1.1\r\nHost: 127.0.0.1\r\nX-REELFINCH-Token: bad\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
        assert_eq!(c_bad_tok, 401);

        // /v1/focus rejects disallowed Host header (403) and disallowed Origin (403).
        let (c_bad_host, _) = raw_http(
            port,
            &format!("POST /v1/focus HTTP/1.1\r\nHost: evil.attacker\r\nX-REELFINCH-Token: {token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
        );
        assert_eq!(c_bad_host, 403);
        let (c_bad_origin, _) = raw_http(
            port,
            &format!("POST /v1/focus HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: https://evil.example\r\nX-REELFINCH-Token: {token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
        );
        assert_eq!(c_bad_origin, 403);

        // /v1/focus rejects invalid tab values (400).
        let bad_tab = r#"{"tab":"settings"}"#;
        let (c_bad_tab, _) = raw_http(
            port,
            &format!("POST /v1/focus HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-REELFINCH-Token: {token}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{bad_tab}", bad_tab.len()),
        );
        assert_eq!(c_bad_tab, 400);

        // /v1/focus succeeds with empty body and with explicit tab: "queue" / "download".
        let (c_empty, b_empty) = raw_http(
            port,
            &format!("POST /v1/focus HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-REELFINCH-Token: {token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
        );
        assert_eq!(c_empty, 200);
        assert!(b_empty.contains("\"focused\":true"));

        let q_body = r#"{"tab":"queue"}"#;
        let (c_q, b_q) = raw_http(
            port,
            &format!("POST /v1/focus HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-REELFINCH-Token: {token}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{q_body}", q_body.len()),
        );
        assert_eq!(c_q, 200);
        assert!(b_q.contains("\"tab\":\"queue\""));

        let d_body = r#"{"tab":"download"}"#;
        let (c_d, _) = raw_http(
            port,
            &format!("POST /v1/focus HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-REELFINCH-Token: {token}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{d_body}", d_body.len()),
        );
        assert_eq!(c_d, 200);

        let recorded = handler_ref.focused_tabs.lock().unwrap().clone();
        assert_eq!(recorded, vec![None, Some("queue".to_string()), Some("download".to_string())]);

        // /v1/ping returns theme, default_quality, and <= 3 sanitized active_tasks with zero path fields.
        let (c_ping, b_ping) = raw_http(
            port,
            &format!("GET /v1/ping HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-REELFINCH-Token: {token}\r\nConnection: close\r\n\r\n"),
        );
        assert_eq!(c_ping, 200);
        let parsed: serde_json::Value = serde_json::from_str(&b_ping).unwrap();
        assert_eq!(parsed["theme"], "light");
        assert_eq!(parsed["default_quality"], "720");
        let arr = parsed["active_tasks"].as_array().unwrap();
        assert_eq!(arr.len(), 3);
        for item in arr {
            let obj = item.as_object().unwrap();
            assert!(!obj.contains_key("filepath"));
            assert!(!obj.contains_key("dest_dir"));
            assert!(!obj.contains_key("path"));
            assert!(obj.contains_key("id"));
            assert!(obj.contains_key("title"));
            assert!(obj.contains_key("status"));
            assert!(obj.contains_key("percent"));
        }

        server.stop();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    struct ProbeTestHandler {
        allowed: AtomicBool,
        probe_calls: AtomicU64,
        gate: Arc<(Mutex<bool>, Condvar)>,
        started_tx: Mutex<Option<std::sync::mpsc::Sender<()>>>,
        live_mode: AtomicBool,
        fail_mode: AtomicBool,
        last_cancelled: AtomicBool,
    }

    impl ProbeTestHandler {
        fn new(blocked: bool) -> Self {
            Self {
                allowed: AtomicBool::new(true),
                probe_calls: AtomicU64::new(0),
                gate: Arc::new((Mutex::new(!blocked), Condvar::new())),
                started_tx: Mutex::new(None),
                live_mode: AtomicBool::new(false),
                fail_mode: AtomicBool::new(false),
                last_cancelled: AtomicBool::new(false),
            }
        }

        fn release_gate(&self) {
            let (lock, cv) = &*self.gate;
            if let Ok(mut open) = lock.lock() {
                *open = true;
                cv.notify_all();
            }
        }
    }

    impl BridgeHandler for ProbeTestHandler {
        fn on_ping(&self) -> BridgePingInfo {
            BridgePingInfo {
                active_count: 0,
                in_tray: false,
                theme: "dark".to_string(),
                default_quality: "1080".to_string(),
                active_tasks: Vec::new(),
            }
        }
        fn on_enqueue(&self, _payload: BridgeEnqueuePayload) -> Result<BridgeEnqueueOutcome, AppError> {
            Ok(BridgeEnqueueOutcome {
                status: "enqueued".to_string(),
                task_id: Some(77),
                existing_task_id: None,
                message: None,
            })
        }
        fn on_extension_allowed(&self) -> bool {
            self.allowed.load(Ordering::Acquire)
        }
        fn on_validate_probe_url(&self, raw_url: &str) -> Result<String, AppError> {
            validate_extension_probe_url(raw_url, false)
        }
        fn on_probe(
            &self,
            _url: &str,
            scope: &str,
            controller: &ProbeController,
        ) -> Result<BridgeProbeOutcome, AppError> {
            self.probe_calls.fetch_add(1, Ordering::SeqCst);
            let dummy_job = Arc::new(crate::job::JobHandle::new().unwrap());
            let req_seq = controller.begin_probe(dummy_job);
            if let Ok(mut tx_g) = self.started_tx.lock() {
                if let Some(tx) = tx_g.take() {
                    let _ = tx.send(());
                }
            }
            let (lock, cv) = &*self.gate;
            let mut open = lock.lock().unwrap();
            while !*open {
                if !controller.is_latest(req_seq) {
                    self.last_cancelled.store(true, Ordering::Release);
                    return Err(AppError::new("cancelled", r"C:\Users\Public\stderr_leak.txt"));
                }
                let (next, _) = cv.wait_timeout(open, Duration::from_millis(20)).unwrap();
                open = next;
            }
            if !controller.is_latest(req_seq) {
                self.last_cancelled.store(true, Ordering::Release);
                return Err(AppError::new("cancelled", "cancelled"));
            }
            if self.fail_mode.load(Ordering::Acquire) {
                return Err(AppError::process(r"stderr C:\Users\Public\yt-dlp.exe failed"));
            }
            let is_live = self.live_mode.load(Ordering::Acquire);
            Ok(BridgeProbeOutcome {
                is_live,
                is_playlist: scope == "playlist",
                is_audio_only: false,
                available_qualities: vec![
                    PublicQualityOption {
                        id: "2160".to_string(),
                        height: Some(2160),
                        filesize_approx: Some(120_000_000),
                    },
                    PublicQualityOption {
                        id: "1080".to_string(),
                        height: Some(1080),
                        filesize_approx: Some(44_040_192),
                    },
                    PublicQualityOption {
                        id: "360".to_string(),
                        height: Some(360),
                        filesize_approx: Some(11_000_000),
                    },
                    PublicQualityOption {
                        id: "mp3".to_string(),
                        height: None,
                        filesize_approx: Some(5_033_165),
                    },
                ],
            })
        }
    }

    #[test]
    fn rf29_probe_enforces_auth_disabled_validation_and_zero_leak() {
        let tmp = std::env::temp_dir().join(format!("rf29_probe_auth_{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&tmp).unwrap();
        let handler = Arc::new(ProbeTestHandler::new(false));
        let server = LocalBridgeServer::start(tmp.join("bridge.json"), Some(0), handler.clone()).unwrap();
        let port = server.port();
        let token = server.token().to_string();

        // Wrong HTTP method -> 405
        let (c_meth, _) = raw_http(
            port,
            &format!("GET /v1/probe HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-REELFINCH-Token: {token}\r\nConnection: close\r\n\r\n"),
        );
        assert_eq!(c_meth, 405);

        // Wrong Content-Type -> 415
        let body = r#"{"request_id":"p1","scope":"single","url":"https://www.youtube.com/watch?v=abcdefghijk"}"#;
        let (c_ct, _) = raw_http(
            port,
            &format!("POST /v1/probe HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-REELFINCH-Token: {token}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()),
        );
        assert_eq!(c_ct, 415);

        // Unknown field rejected by deny_unknown_fields -> 400
        let bad_field = r#"{"request_id":"p1","scope":"single","url":"https://www.youtube.com/watch?v=abcdefghijk","extra":1}"#;
        let (c_extra, _) = raw_http(
            port,
            &format!("POST /v1/probe HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-REELFINCH-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{bad_field}", bad_field.len()),
        );
        assert_eq!(c_extra, 400);

        // Valid request populates cache and preserves exact numeric heights (2160, 1080, 360, mp3)
        let (c_ok, b_ok) = raw_http(
            port,
            &format!("POST /v1/probe HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-REELFINCH-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()),
        );
        assert_eq!(c_ok, 200);
        let parsed: serde_json::Value = serde_json::from_str(&b_ok).unwrap();
        assert_eq!(parsed["ok"], true);
        assert_eq!(parsed["request_id"], "p1");
        let obj = parsed.as_object().unwrap();
        assert_eq!(obj.len(), 6);
        assert!(b_ok.contains("\"2160\""));
        assert!(b_ok.contains("\"360\""));
        assert!(!b_ok.contains("title"));
        assert!(!b_ok.contains("C:\\"));

        // Second request with different request_id hits cache (still 1 call) and preserves new request_id
        let body2 = r#"{"request_id":"p2","scope":"single","url":"https://www.youtube.com/watch?v=abcdefghijk&si=tracking"}"#;
        let (c_hit, b_hit) = raw_http(
            port,
            &format!("POST /v1/probe HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-REELFINCH-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body2}", body2.len()),
        );
        assert_eq!(c_hit, 200);
        let parsed2: serde_json::Value = serde_json::from_str(&b_hit).unwrap();
        assert_eq!(parsed2["request_id"], "p2");
        assert_eq!(handler.probe_calls.load(Ordering::SeqCst), 1);

        // Disabling extension blocks EVEN cached URL before cache hit
        handler.allowed.store(false, Ordering::Release);
        let (c_dis, b_dis) = raw_http(
            port,
            &format!("POST /v1/probe HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-REELFINCH-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body2}", body2.len()),
        );
        assert_eq!(c_dis, 403);
        assert!(b_dis.contains("extension_disabled"));
        handler.allowed.store(true, Ordering::Release);

        // Failure never leaks raw paths or stderr and is never negatively cached
        server.invalidate_probe_cache();
        handler.fail_mode.store(true, Ordering::Release);
        let (c_err, b_err) = raw_http(
            port,
            &format!("POST /v1/probe HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-REELFINCH-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()),
        );
        assert_eq!(c_err, 422);
        assert!(b_err.contains("probe_unavailable"));
        assert!(!b_err.contains("Users"));
        assert!(!b_err.contains("stderr"));
        handler.fail_mode.store(false, Ordering::Release);
        let (c_rec, _) = raw_http(
            port,
            &format!("POST /v1/probe HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-REELFINCH-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()),
        );
        assert_eq!(c_rec, 200);

        server.stop();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn rf29_probe_nonblocking_coalescing_disconnect_and_ttl_eviction() {
        let tmp = std::env::temp_dir().join(format!("rf29_probe_conc_{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&tmp).unwrap();
        let handler = Arc::new(ProbeTestHandler::new(true));
        let (tx, rx) = std::sync::mpsc::channel();
        *handler.started_tx.lock().unwrap() = Some(tx);
        let server = LocalBridgeServer::start(tmp.join("bridge.json"), Some(0), handler.clone()).unwrap();
        let port = server.port();
        let token = server.token().to_string();

        let mk_probe = |rid: &str| {
            let b = format!(r#"{{"request_id":"{rid}","scope":"single","url":"https://www.youtube.com/watch?v=coalesce123"}}"#);
            format!("POST /v1/probe HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-REELFINCH-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{b}", b.len())
        };

        // Hold two coalesced probes open simultaneously
        let req_a = mk_probe("subA");
        let req_b = mk_probe("subB");
        let t1 = thread::spawn(move || raw_http(port, &req_a));
        rx.recv_timeout(Duration::from_secs(3)).expect("probe A started");
        let t2 = thread::spawn(move || raw_http(port, &req_b));
        thread::sleep(Duration::from_millis(60));

        // While probe is held open, /v1/ping, /v1/folders, and /v1/enqueue must respond immediately!
        let t_ping = Instant::now();
        let (c_ping, _) = raw_http(
            port,
            &format!("GET /v1/ping HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-REELFINCH-Token: {token}\r\nConnection: close\r\n\r\n"),
        );
        let (c_fld, _) = raw_http(
            port,
            &format!("GET /v1/folders HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-REELFINCH-Token: {token}\r\nConnection: close\r\n\r\n"),
        );
        let enq = r#"{"url":"https://www.youtube.com/watch?v=other123456","mode":"video","quality":"2160","request_id":"enq1"}"#;
        let (c_enq, _) = raw_http(
            port,
            &format!("POST /v1/enqueue HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-REELFINCH-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{enq}", enq.len()),
        );
        assert_eq!(c_ping, 200);
        assert_eq!(c_fld, 200);
        assert_eq!(c_enq, 200);
        assert!(t_ping.elapsed() < Duration::from_secs(2));

        // Release gate -> BOTH subscribers get 200 with their own request_id from ONE extraction!
        handler.release_gate();
        let (ca, ba) = t1.join().unwrap();
        let (cb, bb) = t2.join().unwrap();
        assert_eq!(ca, 200);
        assert_eq!(cb, 200);
        assert!(ba.contains("\"subA\""));
        assert!(bb.contains("\"subB\""));
        assert_eq!(handler.probe_calls.load(Ordering::SeqCst), 1);
        server.stop();

        // Direct coordinator tests: fake clock TTL expiry, 128-entry cap, live skip, subscriber cancel
        let clock = Arc::new(AtomicU64::new(1000));
        let clock_c = Arc::clone(&clock);
        let coord = Arc::new(BridgeProbeCoordinator::with_clock(
            Arc::new(move || clock_c.load(Ordering::Acquire)),
            300,
            3,
        ));
        let h2 = Arc::new(ProbeTestHandler::new(false));
        let r1 = coord
            .execute_or_join("https://www.youtube.com/watch?v=ttl00000001", "single", h2.clone(), Duration::from_secs(2))
            .unwrap();
        assert!(!r1.is_live);
        assert_eq!(h2.probe_calls.load(Ordering::SeqCst), 1);

        // Within 300s -> cache hit
        clock.store(1299, Ordering::Release);
        let _ = coord
            .execute_or_join("https://www.youtube.com/watch?v=ttl00000001", "single", h2.clone(), Duration::from_secs(2))
            .unwrap();
        assert_eq!(h2.probe_calls.load(Ordering::SeqCst), 1);

        // At 300s -> expired -> re-probes
        clock.store(1300, Ordering::Release);
        let _ = coord
            .execute_or_join("https://www.youtube.com/watch?v=ttl00000001", "single", h2.clone(), Duration::from_secs(2))
            .unwrap();
        assert_eq!(h2.probe_calls.load(Ordering::SeqCst), 2);

        // Live streams skip caching
        h2.live_mode.store(true, Ordering::Release);
        let _ = coord
            .execute_or_join("https://www.youtube.com/watch?v=live0000001", "single", h2.clone(), Duration::from_secs(2))
            .unwrap();
        let _ = coord
            .execute_or_join("https://www.youtube.com/watch?v=live0000001", "single", h2.clone(), Duration::from_secs(2))
            .unwrap();
        assert_eq!(h2.probe_calls.load(Ordering::SeqCst), 4);
        h2.live_mode.store(false, Ordering::Release);

        // Bounded eviction (cap=3): adding 4 distinct URLs evicts oldest
        for i in 1..=4 {
            let u = format!("https://www.youtube.com/watch?v=cap0000000{i}");
            let _ = coord.execute_or_join(&u, "single", h2.clone(), Duration::from_secs(2)).unwrap();
        }
        let calls_before = h2.probe_calls.load(Ordering::SeqCst);
        let _ = coord
            .execute_or_join("https://www.youtube.com/watch?v=cap00000001", "single", h2.clone(), Duration::from_secs(2))
            .unwrap();
        assert_eq!(h2.probe_calls.load(Ordering::SeqCst), calls_before + 1);

        // One of two subscribers cancels -> shared job continues for subscriber 2
        let h3 = Arc::new(ProbeTestHandler::new(true));
        let (tx3, rx3) = std::sync::mpsc::channel();
        *h3.started_tx.lock().unwrap() = Some(tx3);
        let coord_c1 = Arc::clone(&coord);
        let h3_c1 = Arc::clone(&h3);
        let abort1 = Arc::new(AtomicBool::new(false));
        let abort1_c = Arc::clone(&abort1);
        let j1 = thread::spawn(move || {
            coord_c1.execute_or_join_with_abort(
                "https://www.youtube.com/watch?v=shared00001",
                "single",
                h3_c1,
                1,
                Duration::from_secs(3),
                move || abort1_c.load(Ordering::Acquire),
            )
        });
        rx3.recv_timeout(Duration::from_secs(2)).unwrap();
        let coord_c2 = Arc::clone(&coord);
        let h3_c2 = Arc::clone(&h3);
        let j2 = thread::spawn(move || {
            coord_c2.execute_or_join(
                "https://www.youtube.com/watch?v=shared00001",
                "single",
                h3_c2,
                Duration::from_secs(3),
            )
        });
        thread::sleep(Duration::from_millis(40));
        abort1.store(true, Ordering::Release);
        assert!(j1.join().unwrap().is_err());
        assert!(!h3.last_cancelled.load(Ordering::Acquire));
        h3.release_gate();
        assert!(j2.join().unwrap().is_ok());

        // Lone subscriber cancels -> controller IS cancelled
        let h4 = Arc::new(ProbeTestHandler::new(true));
        let (tx4, rx4) = std::sync::mpsc::channel();
        *h4.started_tx.lock().unwrap() = Some(tx4);
        let abort_lone = Arc::new(AtomicBool::new(false));
        let abort_lone_c = Arc::clone(&abort_lone);
        let coord_c4 = Arc::clone(&coord);
        let h4_c = Arc::clone(&h4);
        let j4 = thread::spawn(move || {
            coord_c4.execute_or_join_with_abort(
                "https://www.youtube.com/watch?v=lonecancel1",
                "single",
                h4_c,
                1,
                Duration::from_secs(3),
                move || abort_lone_c.load(Ordering::Acquire),
            )
        });
        rx4.recv_timeout(Duration::from_secs(2)).unwrap();
        abort_lone.store(true, Ordering::Release);
        assert!(j4.join().unwrap().is_err());
        thread::sleep(Duration::from_millis(60));
        assert!(h4.last_cancelled.load(Ordering::Acquire));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn rf29_r1_slow_dns_never_blocks_accept_loop_and_admission_is_bounded() {
        struct SlowDnsHandler {
            inner: ProbeTestHandler,
            dns_gate: Arc<(Mutex<bool>, Condvar)>,
            dns_started: Mutex<Option<std::sync::mpsc::Sender<()>>>,
        }
        impl BridgeHandler for SlowDnsHandler {
            fn on_ping(&self) -> BridgePingInfo { self.inner.on_ping() }
            fn on_list_folders(&self) -> Vec<BridgeFolderItem> { self.inner.on_list_folders() }
            fn on_enqueue(&self, p: BridgeEnqueuePayload) -> Result<BridgeEnqueueOutcome, AppError> {
                self.inner.on_enqueue(p)
            }
            fn on_extension_allowed(&self) -> bool { self.inner.on_extension_allowed() }
            fn on_validate_probe_url_syntax(&self, raw_url: &str) -> Result<String, AppError> {
                validate_extension_probe_url(raw_url, false)
            }
            fn on_validate_probe_url(&self, raw_url: &str) -> Result<String, AppError> {
                if let Ok(mut tx) = self.dns_started.lock() {
                    if let Some(s) = tx.take() {
                        let _ = s.send(());
                    }
                }
                let (lock, cv) = &*self.dns_gate;
                let mut open = lock.lock().unwrap();
                while !*open {
                    let (n, _) = cv.wait_timeout(open, Duration::from_millis(20)).unwrap();
                    open = n;
                }
                crate::verify::validate_extension_probe_url_with_resolver(raw_url, true, |_h, _p| {
                    Ok(vec!["93.184.216.34:443".parse().unwrap()])
                })
            }
            fn on_probe(
                &self,
                url: &str,
                scope: &str,
                ctrl: &ProbeController,
            ) -> Result<BridgeProbeOutcome, AppError> {
                self.inner.on_probe(url, scope, ctrl)
            }
        }

        let tmp = std::env::temp_dir().join(format!("rf29_r1_dns_{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&tmp).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let handler = Arc::new(SlowDnsHandler {
            inner: ProbeTestHandler::new(false),
            dns_gate: Arc::clone(&gate),
            dns_started: Mutex::new(Some(tx)),
        });
        let server = LocalBridgeServer::start(tmp.join("bridge.json"), Some(0), handler.clone()).unwrap();
        let port = server.port();
        let token = server.token().to_string();

        let body = r#"{"request_id":"dns1","scope":"single","url":"https://www.youtube.com/watch?v=slowdns0001"}"#;
        let req = format!(
            "POST /v1/probe HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-REELFINCH-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let t_probe = thread::spawn(move || raw_http(port, &req));
        rx.recv_timeout(Duration::from_secs(2)).expect("dns started");

        // While DNS validation is blocked, /v1/ping and /v1/enqueue must finish immediately!
        let start = Instant::now();
        let (c_ping, _) = raw_http(
            port,
            &format!("GET /v1/ping HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-REELFINCH-Token: {token}\r\nConnection: close\r\n\r\n"),
        );
        let enq = r#"{"url":"https://www.youtube.com/watch?v=fastenq0001","mode":"video","quality":"720","request_id":"enq_dns"}"#;
        let (c_enq, _) = raw_http(
            port,
            &format!("POST /v1/enqueue HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-REELFINCH-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{enq}", enq.len()),
        );
        assert_eq!(c_ping, 200);
        assert_eq!(c_enq, 200);
        assert!(start.elapsed() < Duration::from_secs(2));

        // Release DNS -> probe finishes 200 and releases admission slot
        {
            let (lock, cv) = &*gate;
            *lock.lock().unwrap() = true;
            cv.notify_all();
        }
        let (c_probe, _) = t_probe.join().unwrap();
        assert_eq!(c_probe, 200);

        // Admission guard strictly caps at MAX_PROBE_ADMISSION and releases on drop
        let coord = BridgeProbeCoordinator::new();
        let mut guards = Vec::new();
        for _ in 0..MAX_PROBE_ADMISSION {
            guards.push(coord.try_acquire_admission().expect("slot available"));
        }
        assert!(coord.try_acquire_admission().is_none());
        drop(guards.pop());
        assert!(coord.try_acquire_admission().is_some());

        server.stop();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn rf30_a_worker_that_cannot_start_answers_and_returns_its_capacity() {
        let tmp = std::env::temp_dir().join(format!("rf30_spawn_{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&tmp).unwrap();
        let handler = Arc::new(ProbeTestHandler::new(false));
        let server = LocalBridgeServer::start(tmp.join("bridge.json"), Some(0), handler.clone()).unwrap();
        let (port, token) = (server.port(), server.token().to_string());
        let ask = |video: &str| {
            let body = format!(
                r#"{{"request_id":"r","scope":"single","url":"https://www.youtube.com/watch?v={video}"}}"#
            );
            raw_http(port, &format!(
                "POST /v1/probe HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-REELFINCH-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            ))
        };
        for stage in ["rf-probe-http", "rf-probe-dns", "rf-bridge-probe"] {
            *server.probe_coord.fail_spawn.lock().unwrap() = Some(stage);
            // More attempts than any limit, so one lost permit would turn into probe_busy.
            for i in 0..12 {
                let (code, body) = ask(&format!("{i:011}"));
                assert_eq!(code, 422, "{stage}: {body}");
                assert!(body.contains("probe_unavailable"), "{stage}: {body}");
            }
        }
        *server.probe_coord.fail_spawn.lock().unwrap() = None;
        let (code, body) = ask("recovered01");
        assert_eq!(code, 200, "{body}");
        server.stop();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn rf29_r1_inflight_probe_invalidated_across_disable_and_reenable() {
        let coord = Arc::new(BridgeProbeCoordinator::new());
        let handler = Arc::new(ProbeTestHandler::new(true));
        let (tx, rx) = std::sync::mpsc::channel();
        *handler.started_tx.lock().unwrap() = Some(tx);

        let coord_c = Arc::clone(&coord);
        let h_c = Arc::clone(&handler);
        let j = thread::spawn(move || {
            coord_c.execute_or_join(
                "https://www.youtube.com/watch?v=disable0001",
                "single",
                h_c,
                Duration::from_secs(3),
            )
        });
        rx.recv_timeout(Duration::from_secs(2)).expect("probe started");

        // Disable extension -> invalidate & cancel all -> complete old probe -> re-enable
        handler.allowed.store(false, Ordering::Release);
        coord.invalidate_and_cancel_all();
        handler.release_gate();
        let res = j.join().unwrap();
        assert!(res.is_err(), "Pre-disable in-flight probe must not succeed");

        // Re-enable -> cache MUST still be empty (old probe must NOT have poisoned cache)
        handler.allowed.store(true, Ordering::Release);
        let h2 = Arc::new(ProbeTestHandler::new(false));
        let r2 = coord
            .execute_or_join(
                "https://www.youtube.com/watch?v=disable0001",
                "single",
                h2.clone(),
                Duration::from_secs(2),
            )
            .expect("fresh probe succeeds");
        assert!(!r2.is_live);
        assert_eq!(h2.probe_calls.load(Ordering::SeqCst), 1);
    }
}
