use crate::error::AppError;
use crate::models::{AppSettings, DownloadFormat, DownloadOptions, SubsMode};
use crate::verify::validate_media_url;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use url::Url;

const MAX_BATCH_BYTES: u64 = 1024 * 1024;
const SENSITIVE_QUERY_KEYS: &[&str] = &[
    "token",
    "access_token",
    "auth",
    "authorization",
    "sig",
    "signature",
    "key",
    "apikey",
    "api_key",
    "password",
    "passwd",
    "secret",
    "session",
    "sessionid",
    "cookie",
    "x-amz-signature",
    "x-amz-credential",
    "x-amz-security-token",
    "x-reelfinch-token",
    "x-byload-token",
    "x-ytdn-token",
    "policy",
    "expires",
];

const TRACKING_QUERY_KEYS: &[&str] = &[
    "si",
    "feature",
    "pp",
    "fbclid",
    "gclid",
    "igshid",
    "mc_cid",
    "mc_eid",
    "ref",
    "ref_src",
    "ref_url",
    "ab_channel",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntakeSource {
    Desktop,
    ExtensionBridge,
    Protocol,
    BatchFile,
    Clipboard,
    DragDrop,
}

impl IntakeSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::ExtensionBridge => "extension_bridge",
            Self::Protocol => "protocol",
            Self::BatchFile => "batch_file",
            Self::Clipboard => "clipboard",
            Self::DragDrop => "drag_drop",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct IntakeRequest {
    pub url: String,
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub format: Option<String>,
    #[serde(default)]
    pub quality_override: Option<String>,
    #[serde(default)]
    pub audio_format_id: Option<String>,
    #[serde(default)]
    pub trim_start_secs: Option<f64>,
    #[serde(default)]
    pub trim_end_secs: Option<f64>,
    #[serde(default)]
    pub chapter_index: Option<u32>,
    #[serde(default)]
    pub subs_mode: Option<SubsMode>,
    #[serde(default)]
    pub subs_langs: Option<Vec<String>>,
    #[serde(default)]
    pub dest_dir: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    pub source: IntakeSource,
    #[serde(default)]
    pub force_duplicate: bool,
    #[serde(default)]
    pub open_preview_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NormalizedIntake {
    pub canonical_url: String,
    pub media_identity: String,
    pub effective_scope: String,
    pub is_video_in_playlist: bool,
    pub format: DownloadFormat,
    pub quality_override: Option<String>,
    pub options: DownloadOptions,
    pub duplicate_key: String,
    pub source: IntakeSource,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntakeReceipt {
    /// One of: "enqueued", "opened_preview", "duplicate", "rejected", "launch_requested"
    pub status: String,
    pub task_id: Option<u64>,
    pub existing_task_id: Option<u64>,
    pub canonical_url: String,
    pub effective_scope: String,
    pub duplicate_key: String,
    pub error_code: Option<String>,
    pub message: String,
    pub source: String,
}

impl IntakeReceipt {
    pub fn rejected(source: IntakeSource, code: &str, message: impl Into<String>) -> Self {
        Self {
            status: "rejected".to_string(),
            task_id: None,
            existing_task_id: None,
            canonical_url: String::new(),
            effective_scope: "video".to_string(),
            duplicate_key: String::new(),
            error_code: Some(code.to_string()),
            message: message.into(),
            source: source.as_str().to_string(),
        }
    }

    /// Honest protocol launch request receipt: NEVER fabricates a task_id or confirmation.
    pub fn protocol_launch_requested(safe_url: &str, effective_scope: &str) -> Self {
        Self {
            status: "launch_requested".to_string(),
            task_id: None,
            existing_task_id: None,
            canonical_url: redact_url_for_log(safe_url),
            effective_scope: effective_scope.to_string(),
            duplicate_key: String::new(),
            error_code: None,
            message: "App launch requested; delivery is not confirmed until ReelFinch responds."
                .to_string(),
            source: IntakeSource::Protocol.as_str().to_string(),
        }
    }
}

/// Extract a canonical YouTube video ID if the URL points to a single YouTube video.
pub fn extract_youtube_video_id(raw_url: &str) -> Option<String> {
    let parsed = Url::parse(raw_url.trim()).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let host = parsed.host_str()?.to_ascii_lowercase();
    let clean_host = host.strip_prefix("www.").unwrap_or(&host);
    let clean_host = clean_host.strip_prefix("m.").unwrap_or(clean_host);

    if clean_host == "youtu.be" {
        let seg = parsed.path_segments()?.next()?;
        let id = seg.trim();
        return valid_youtube_id(id).then(|| id.to_string());
    }

    if clean_host == "youtube.com" || clean_host == "music.youtube.com" || clean_host == "youtube-nocookie.com" {
        let path = parsed.path();
        if path.starts_with("/watch") {
            for (k, v) in parsed.query_pairs() {
                if k == "v" && valid_youtube_id(v.trim()) {
                    return Some(v.trim().to_string());
                }
            }
        }
        let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        if segs.len() >= 2 && matches!(segs[0], "shorts" | "embed" | "live" | "v") {
            if valid_youtube_id(segs[1]) {
                return Some(segs[1].to_string());
            }
        }
    }
    None
}

fn valid_youtube_id(id: &str) -> bool {
    let len = id.len();
    (6..=20).contains(&len)
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Strict local filter used by the opt-in Windows Clipboard listener.
/// Accepts ONLY a single-line supported YouTube video URL; rejects everything else locally.
pub fn parse_clipboard_youtube_url(raw: &str) -> Option<(String, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 {
        return None;
    }
    if trimmed.contains('\n') || trimmed.contains('\r') || trimmed.contains(char::is_whitespace) {
        return None;
    }
    let parsed = Url::parse(trimmed).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return None;
    }
    let vid = extract_youtube_video_id(trimmed)?;
    // Always produce a stripped canonical watch URL (no tracking params or list param).
    let canonical = format!("https://www.youtube.com/watch?v={vid}");
    Some((vid, canonical))
}

/// Detect whether a URL carries both a YouTube video ID and a playlist `list=` ID.
pub fn has_video_and_playlist(raw_url: &str) -> bool {
    let Some(_vid) = extract_youtube_video_id(raw_url) else {
        return false;
    };
    let Ok(parsed) = Url::parse(raw_url.trim()) else {
        return false;
    };
    parsed
        .query_pairs()
        .any(|(k, v)| k.eq_ignore_ascii_case("list") && !v.trim().is_empty())
}

/// Normalize a media URL for canonical identity and default single-video behavior.
/// When both video ID and playlist ID are present, defaults strictly to single video
/// unless `explicit_scope == Some("playlist")`.
pub fn normalize_intake_url(
    raw_url: &str,
    explicit_scope: Option<&str>,
) -> Result<(String, String, String, bool), AppError> {
    let validated = validate_media_url(raw_url)?;
    let mut parsed =
        Url::parse(&validated).map_err(|_| AppError::invalid_input("Invalid URL format."))?;

    let is_vip = has_video_and_playlist(&validated);
    let requested_playlist = explicit_scope
        .map(|s| s.trim().eq_ignore_ascii_case("playlist"))
        .unwrap_or(false);
    let effective_scope = if requested_playlist {
        "playlist".to_string()
    } else if is_vip {
        "video".to_string()
    } else if parsed.path().starts_with("/playlist")
        && parsed.query_pairs().any(|(k, _)| k.eq_ignore_ascii_case("list"))
    {
        "playlist".to_string()
    } else {
        "video".to_string()
    };

    if let Some(vid) = extract_youtube_video_id(&validated) {
        if effective_scope == "playlist" {
            let list_id = parsed
                .query_pairs()
                .find(|(k, _)| k.eq_ignore_ascii_case("list"))
                .map(|(_, v)| v.to_string())
                .unwrap_or_default();
            let canon = if !list_id.is_empty() {
                format!("https://www.youtube.com/playlist?list={list_id}")
            } else {
                format!("https://www.youtube.com/watch?v={vid}")
            };
            let ident = if !list_id.is_empty() {
                format!("ytlist:{list_id}")
            } else {
                format!("yt:{vid}")
            };
            return Ok((canon, ident, effective_scope, is_vip));
        }
        // Single-video default: strip list/index/tracking parameters cleanly.
        let canon = format!("https://www.youtube.com/watch?v={vid}");
        return Ok((canon, format!("yt:{vid}"), effective_scope, is_vip));
    }

    // Non-YouTube URL: normalize scheme/host casing, remove fragment, strip tracking params.
    let _ = parsed.set_fragment(None);
    let mut kept_pairs: Vec<(String, String)> = Vec::new();
    for (k, v) in parsed.query_pairs() {
        let low = k.to_ascii_lowercase();
        if low.starts_with("utm_") || TRACKING_QUERY_KEYS.contains(&low.as_str()) {
            continue;
        }
        kept_pairs.push((k.into_owned(), v.into_owned()));
    }
    kept_pairs.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    parsed.set_query(None);
    if !kept_pairs.is_empty() {
        let mut ser = url::form_urlencoded::Serializer::new(String::new());
        for (k, v) in kept_pairs {
            ser.append_pair(&k, &v);
        }
        parsed.set_query(Some(&ser.finish()));
    }
    let canon = parsed.to_string();
    Ok((canon.clone(), format!("url:{canon}"), effective_scope, is_vip))
}

/// Build a canonical deduplication key combining media identity AND actual download options.
/// Identical video + options collapse; distinct trim ranges, chapters, audio tracks,
/// subtitle sets, or MP4 vs MP3 produce distinct keys.
pub fn build_intake_duplicate_key(
    media_identity: &str,
    effective_scope: &str,
    format: DownloadFormat,
    quality_override: Option<&str>,
    opts: &DownloadOptions,
) -> String {
    let fmt_str = match format {
        DownloadFormat::Mp4 => "mp4",
        DownloadFormat::Mp3 => "mp3",
    };
    let q_str = quality_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| "default".to_string());
    let aud_str = opts
        .audio_format_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("default");
    let ts_str = opts
        .trim_start_secs
        .filter(|v| v.is_finite())
        .map(|v| format!("{v:.3}"))
        .unwrap_or_else(|| "none".to_string());
    let te_str = opts
        .trim_end_secs
        .filter(|v| v.is_finite())
        .map(|v| format!("{v:.3}"))
        .unwrap_or_else(|| "none".to_string());
    let ch_str = opts
        .chapter_index
        .map(|i| i.to_string())
        .unwrap_or_else(|| "none".to_string());
    let subs_mode_str = match opts.subs_mode {
        SubsMode::Off => "off",
        SubsMode::Embed => "embed",
        SubsMode::Srt => "srt",
    };
    let mut langs = BTreeSet::new();
    for l in &opts.subs_langs {
        let clean = l.trim().to_ascii_lowercase();
        if !clean.is_empty() {
            langs.insert(clean);
        }
    }
    let langs_str = if langs.is_empty() {
        "none".to_string()
    } else {
        langs.into_iter().collect::<Vec<_>>().join(",")
    };

    format!(
        "{media_identity}|scope={effective_scope}|fmt={fmt_str}|q={q_str}|aud={aud_str}|trim={ts_str}..{te_str}|ch={ch_str}|subs={subs_mode_str}:{langs_str}"
    )
}

/// When `smart_download_enabled` is true, populate default DownloadOptions fields from
/// saved user preferences without overriding explicit per-request values.
pub fn apply_smart_defaults(
    options: &mut DownloadOptions,
    settings: &AppSettings,
    explicit_subs_mode: bool,
    explicit_subs_langs: bool,
) {
    if !settings.smart_download_enabled {
        return;
    }
    if options
        .audio_lang
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .is_empty()
        && !settings.preferred_audio_lang.trim().is_empty()
    {
        options.audio_lang = Some(settings.preferred_audio_lang.trim().to_ascii_lowercase());
    }
    if !explicit_subs_mode && options.subs_mode == SubsMode::Off {
        options.subs_mode = settings.preferred_subs_mode;
    }
    if !explicit_subs_langs && options.subs_langs.is_empty() {
        options.subs_langs = settings
            .preferred_sub_langs
            .split(',')
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
    }
    if !explicit_subs_mode && !options.subs_auto {
        options.subs_auto = settings.preferred_subs_auto;
    }
    if settings.embed_metadata {
        options.embed_metadata = true;
    }
    if settings.embed_chapters {
        options.embed_chapters = true;
    }
    if settings.embed_thumbnail {
        options.embed_thumbnail = true;
    }
}

/// Validate and normalize any intake request through the single centralized pipeline.
pub fn validate_and_normalize_intake(req: &IntakeRequest) -> Result<NormalizedIntake, AppError> {
    let (canonical_url, media_identity, effective_scope, is_video_in_playlist) =
        normalize_intake_url(&req.url, req.scope.as_deref())?;

    let format = match req
        .format
        .as_deref()
        .unwrap_or("mp4")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "mp3" | "audio" => DownloadFormat::Mp3,
        _ => DownloadFormat::Mp4,
    };

    let quality_override = match req
        .quality_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        None => None,
        Some(raw_q) => {
            let low = raw_q.to_ascii_lowercase();
            if low == "best" || low == "mp3" {
                None
            } else if low.bytes().all(|b| b.is_ascii_digit()) {
                let h = low
                    .parse::<u32>()
                    .map_err(|_| AppError::invalid_input("Unsupported quality value."))?;
                if (144..=8640).contains(&h) {
                    Some(h.to_string())
                } else {
                    return Err(AppError::invalid_input(
                        "Quality height must be between 144 and 8640.",
                    ));
                }
            } else {
                return Err(AppError::invalid_input(
                    "Unsupported quality value. Use best, mp3, or a numeric height.",
                ));
            }
        }
    };

    if let (Some(ts), Some(te)) = (req.trim_start_secs, req.trim_end_secs) {
        if !ts.is_finite() || !te.is_finite() || ts < 0.0 || te <= ts {
            return Err(AppError::invalid_input("Invalid trim range bounds."));
        }
    }

    let options = DownloadOptions {
        audio_format_id: req
            .audio_format_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        trim_start_secs: req.trim_start_secs,
        trim_end_secs: req.trim_end_secs,
        chapter_index: req.chapter_index,
        subs_mode: req.subs_mode.unwrap_or(SubsMode::Off),
        subs_langs: req.subs_langs.clone().unwrap_or_default(),
        ..DownloadOptions::default()
    };

    let duplicate_key = build_intake_duplicate_key(
        &media_identity,
        &effective_scope,
        format,
        quality_override.as_deref(),
        &options,
    );

    Ok(NormalizedIntake {
        canonical_url,
        media_identity,
        effective_scope,
        is_video_in_playlist,
        format,
        quality_override,
        options,
        duplicate_key,
        source: req.source,
    })
}

/// Redact credentials, tokens, and sensitive query parameters before logging, notifications, or UI hints.
pub fn redact_url_for_log(raw: &str) -> String {
    let trimmed = raw.trim();
    let Ok(mut parsed) = Url::parse(trimmed) else {
        return "[invalid-url]".to_string();
    };
    if !parsed.username().is_empty() || parsed.password().is_some() {
        let _ = parsed.set_username("");
        let _ = parsed.set_password(None);
    }
    let pairs: Vec<(String, String)> = parsed
        .query_pairs()
        .map(|(k, v)| {
            let low = k.to_ascii_lowercase();
            if SENSITIVE_QUERY_KEYS.contains(&low.as_str())
                || low.contains("token")
                || low.contains("secret")
                || low.contains("signature")
            {
                (k.into_owned(), "REDACTED".to_string())
            } else {
                (k.into_owned(), v.into_owned())
            }
        })
        .collect();
    if !pairs.is_empty() {
        parsed.set_query(None);
        let mut ser = url::form_urlencoded::Serializer::new(String::new());
        for (k, v) in pairs {
            ser.append_pair(&k, &v);
        }
        parsed.set_query(Some(&ser.finish()));
    }
    parsed.to_string()
}

/// Parse URLs from a dropped or selected batch file (`.byload`, `.ytdn`, `.txt`).
pub fn parse_batch_file_urls(path: &Path) -> Result<Vec<String>, AppError> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "byload" | "ytdn" | "txt") {
        return Err(AppError::invalid_input(
            "Unsupported batch file extension. Use .byload, .ytdn, or .txt.",
        ));
    }
    let meta = fs::metadata(path)
        .map_err(|e| AppError::io(format!("Cannot inspect batch file: {e}")))?;
    if meta.len() > MAX_BATCH_BYTES {
        return Err(AppError::invalid_input("Batch file exceeds 1 MiB limit."));
    }
    let raw = fs::read_to_string(path)
        .map_err(|e| AppError::io(format!("Cannot read batch file: {e}")))?;

    let mut urls = Vec::new();
    // Support JSON array/object formats (legacy .byload / .ytdn) and newline-delimited text.
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
        collect_json_urls(&val, &mut urls);
    } else {
        for line in raw.lines() {
            let t = line.trim();
            if t.is_empty() || t.starts_with('#') || t.starts_with("//") {
                continue;
            }
            if let Ok(valid) = validate_media_url(t) {
                urls.push(valid);
            }
        }
    }
    if urls.is_empty() {
        return Err(AppError::invalid_input(
            "No valid http:// or https:// media URLs found in batch file.",
        ));
    }
    Ok(urls)
}

fn collect_json_urls(val: &serde_json::Value, out: &mut Vec<String>) {
    match val {
        serde_json::Value::String(s) => {
            if let Ok(v) = validate_media_url(s) {
                out.push(v);
            }
        }
        serde_json::Value::Array(items) => {
            for it in items {
                collect_json_urls(it, out);
            }
        }
        serde_json::Value::Object(map) => {
            for key in ["url", "urls", "items", "entries", "links"] {
                if let Some(v) = map.get(key) {
                    collect_json_urls(v, out);
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_in_playlist_defaults_to_single_video() {
        let raw = "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PL12345&index=3&si=tracking";
        let (canon, ident, scope, is_vip) = normalize_intake_url(raw, None).unwrap();
        assert!(is_vip);
        assert_eq!(scope, "video");
        assert_eq!(ident, "yt:dQw4w9WgXcQ");
        assert_eq!(canon, "https://www.youtube.com/watch?v=dQw4w9WgXcQ");

        let (p_canon, p_ident, p_scope, _) = normalize_intake_url(raw, Some("playlist")).unwrap();
        assert_eq!(p_scope, "playlist");
        assert_eq!(p_ident, "ytlist:PL12345");
        assert_eq!(p_canon, "https://www.youtube.com/playlist?list=PL12345");
    }

    #[test]
    fn dedup_collapses_exact_and_preserves_distinct_options() {
        let k1 = build_intake_duplicate_key(
            "yt:abc12345678",
            "video",
            DownloadFormat::Mp4,
            Some("1080"),
            &DownloadOptions::default(),
        );
        let k2 = build_intake_duplicate_key(
            "yt:abc12345678",
            "video",
            DownloadFormat::Mp4,
            Some("1080"),
            &DownloadOptions::default(),
        );
        assert_eq!(k1, k2);

        let k_mp3 = build_intake_duplicate_key(
            "yt:abc12345678",
            "video",
            DownloadFormat::Mp3,
            Some("1080"),
            &DownloadOptions::default(),
        );
        assert_ne!(k1, k_mp3);

        let trim_opts = DownloadOptions {
            trim_start_secs: Some(10.0),
            trim_end_secs: Some(25.0),
            ..DownloadOptions::default()
        };
        let k_trim = build_intake_duplicate_key(
            "yt:abc12345678",
            "video",
            DownloadFormat::Mp4,
            Some("1080"),
            &trim_opts,
        );
        assert_ne!(k1, k_trim);

        let ch_opts = DownloadOptions {
            chapter_index: Some(2),
            ..DownloadOptions::default()
        };
        let k_ch = build_intake_duplicate_key(
            "yt:abc12345678",
            "video",
            DownloadFormat::Mp4,
            Some("1080"),
            &ch_opts,
        );
        assert_ne!(k1, k_ch);
    }

    #[test]
    fn redacts_tokens_and_credentials_from_urls() {
        let dirty = format!(
            "https://{}:{}@example.com/v?id=1&token=SECRET123&sig=abc&X-Amz-Signature=xyz",
            "user", "pass"
        );
        let clean = redact_url_for_log(&dirty);
        assert!(!clean.contains("user:pass"));
        assert!(!clean.contains("SECRET123"));
        assert!(!clean.contains("=abc"));
        assert!(!clean.contains("=xyz"));
        assert!(clean.contains("REDACTED"));
    }

    #[test]
    fn clipboard_filter_only_accepts_single_youtube_urls() {
        assert!(parse_clipboard_youtube_url("my private bank note 12345").is_none());
        assert!(parse_clipboard_youtube_url("https://example.com/secret").is_none());
        assert!(parse_clipboard_youtube_url("https://youtu.be/dQw4w9WgXcQ\nsecond line").is_none());
        let (id, url) = parse_clipboard_youtube_url("https://youtu.be/dQw4w9WgXcQ?si=track").unwrap();
        assert_eq!(id, "dQw4w9WgXcQ");
        assert_eq!(url, "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
        let (id2, _) =
            parse_clipboard_youtube_url("https://www.youtube.com/shorts/AbCdEf12345").unwrap();
        assert_eq!(id2, "AbCdEf12345");
    }

    #[test]
    fn rf29_preserves_numeric_heights_and_rejects_arbitrary_quality_strings() {
        let base_req = |q: Option<&str>| IntakeRequest {
            url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string(),
            scope: Some("single".to_string()),
            format: Some("mp4".to_string()),
            quality_override: q.map(str::to_string),
            audio_format_id: None,
            trim_start_secs: None,
            trim_end_secs: None,
            chapter_index: None,
            subs_mode: None,
            subs_langs: None,
            dest_dir: None,
            title: None,
            source: IntakeSource::ExtensionBridge,
            force_duplicate: false,
            open_preview_only: false,
        };
        assert_eq!(
            validate_and_normalize_intake(&base_req(Some("2160")))
                .unwrap()
                .quality_override
                .as_deref(),
            Some("2160")
        );
        assert_eq!(
            validate_and_normalize_intake(&base_req(Some("360")))
                .unwrap()
                .quality_override
                .as_deref(),
            Some("360")
        );
        assert_eq!(
            validate_and_normalize_intake(&base_req(Some("best")))
                .unwrap()
                .quality_override,
            None
        );
        assert!(validate_and_normalize_intake(&base_req(Some("1080;evil"))).is_err());
        assert!(validate_and_normalize_intake(&base_req(Some("99999"))).is_err());
        assert!(validate_and_normalize_intake(&base_req(Some("4k"))).is_err());
    }
}
