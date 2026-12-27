use crate::error::AppError;
use crate::models::{DownloadFormat, DownloadOptions};
use crate::verify::{clean_display_path, path_looks_outside_dir, sanitize_filename_segment, validate_media_url};
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use url::Url;

pub const MAX_BATCH_FILE_BYTES: u64 = 512 * 1024;
pub const ALLOWED_SPONSORBLOCK_CATS: &[&str] = &[
    "sponsor",
    "intro",
    "outro",
    "selfpromo",
    "interaction",
];

/// Parse a 1-based range expression such as "1-3, 5, 7-9" into sorted unique indices.
/// Rejects 0, reversed ranges (e.g. "5-2"), out-of-bounds values, and non-numeric tokens.
pub fn parse_range_expression(raw: &str, max_len: usize) -> Result<Vec<usize>, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    if max_len == 0 {
        return Err(AppError::invalid_input("No items available to select."));
    }
    let mut selected = BTreeSet::new();
    for part in trimmed.split(',') {
        let token = part.trim();
        if token.is_empty() {
            continue;
        }
        if let Some((a_raw, b_raw)) = token.split_once('-') {
            if b_raw.contains('-') {
                return Err(AppError::invalid_input(format!("Invalid range token '{token}'.")));
            }
            let start: usize = a_raw
                .trim()
                .parse()
                .map_err(|_| AppError::invalid_input(format!("Invalid range start in '{token}'.")))?;
            let end: usize = b_raw
                .trim()
                .parse()
                .map_err(|_| AppError::invalid_input(format!("Invalid range end in '{token}'.")))?;
            if start == 0 || end == 0 {
                return Err(AppError::invalid_input("Range indices must start at 1."));
            }
            if start > end {
                return Err(AppError::invalid_input(format!(
                    "Reversed range '{token}' is not allowed."
                )));
            }
            if end > max_len {
                return Err(AppError::invalid_input(format!(
                    "Range end {end} exceeds available item count ({max_len})."
                )));
            }
            for i in start..=end {
                selected.insert(i);
            }
        } else {
            let idx: usize = token
                .parse()
                .map_err(|_| AppError::invalid_input(format!("Invalid index '{token}'.")))?;
            if idx == 0 || idx > max_len {
                return Err(AppError::invalid_input(format!(
                    "Index {idx} is out of range (1..{max_len})."
                )));
            }
            selected.insert(idx);
        }
    }
    Ok(selected.into_iter().collect())
}

/// Parse HH:MM:SS(.mmm), MM:SS(.mmm), or raw seconds into non-negative f64 seconds.
pub fn parse_timestamp_hms(raw: &str) -> Result<f64, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::invalid_input("Timestamp is required."));
    }
    if trimmed.starts_with('-') {
        return Err(AppError::invalid_input("Timestamp cannot be negative."));
    }
    let parts: Vec<&str> = trimmed.split(':').collect();
    let secs = match parts.as_slice() {
        [s] => s
            .parse::<f64>()
            .map_err(|_| AppError::invalid_input(format!("Invalid timestamp '{trimmed}'.")))?,
        [m, s] => {
            let mv = m
                .parse::<u64>()
                .map_err(|_| AppError::invalid_input(format!("Invalid minutes in '{trimmed}'.")))?;
            let sv = s
                .parse::<f64>()
                .map_err(|_| AppError::invalid_input(format!("Invalid seconds in '{trimmed}'.")))?;
            if sv >= 60.0 || sv < 0.0 {
                return Err(AppError::invalid_input(format!("Seconds out of range in '{trimmed}'.")));
            }
            mv as f64 * 60.0 + sv
        }
        [h, m, s] => {
            let hv = h
                .parse::<u64>()
                .map_err(|_| AppError::invalid_input(format!("Invalid hours in '{trimmed}'.")))?;
            let mv = m
                .parse::<u64>()
                .map_err(|_| AppError::invalid_input(format!("Invalid minutes in '{trimmed}'.")))?;
            let sv = s
                .parse::<f64>()
                .map_err(|_| AppError::invalid_input(format!("Invalid seconds in '{trimmed}'.")))?;
            if mv >= 60 || sv >= 60.0 || sv < 0.0 {
                return Err(AppError::invalid_input(format!(
                    "Minutes/seconds out of range in '{trimmed}'."
                )));
            }
            hv as f64 * 3600.0 + mv as f64 * 60.0 + sv
        }
        _ => {
            return Err(AppError::invalid_input(format!(
                "Unsupported timestamp format '{trimmed}'. Use HH:MM:SS or MM:SS."
            )));
        }
    };
    if !secs.is_finite() || secs < 0.0 {
        return Err(AppError::invalid_input("Timestamp must be finite and non-negative."));
    }
    Ok(secs)
}

/// Validate a trim/chapter time window before enqueueing.
pub fn validate_trim_range(
    start: f64,
    end: f64,
    duration: Option<f64>,
    is_live: bool,
) -> Result<(), AppError> {
    if is_live {
        return Err(AppError::invalid_input(
            "Timeline trim is not available for live streams.",
        ));
    }
    if !start.is_finite() || !end.is_finite() {
        return Err(AppError::invalid_input("Trim bounds must be valid numbers."));
    }
    if start < 0.0 {
        return Err(AppError::invalid_input("Trim start cannot be negative."));
    }
    if start >= end {
        return Err(AppError::invalid_input(
            "Trim start must be strictly earlier than trim end.",
        ));
    }
    if let Some(dur) = duration.filter(|d| d.is_finite() && *d > 0.0) {
        if end > dur + 0.5 {
            return Err(AppError::invalid_input(format!(
                "Trim end ({end:.1}s) exceeds media duration ({dur:.1}s)."
            )));
        }
    }
    Ok(())
}

/// Sanitize SponsorBlock categories against the supported allowlist.
pub fn filter_sponsorblock_categories(cats: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for c in cats {
        let low = c.trim().to_ascii_lowercase();
        if ALLOWED_SPONSORBLOCK_CATS.contains(&low.as_str()) && !out.contains(&low) {
            out.push(low);
        }
    }
    out
}

/// Build a canonical duplicate-detection fingerprint covering URL, format, trim/chapter, and tracks.
pub fn build_canonical_duplicate_key(
    raw_url: &str,
    format: DownloadFormat,
    options: &DownloadOptions,
) -> String {
    let norm_url = canonicalize_url_for_dedup(raw_url);
    let fmt = match format {
        DownloadFormat::Mp4 => "mp4",
        DownloadFormat::Mp3 => "mp3",
    };
    let ch = options
        .chapter_index
        .map(|i| format!("ch{i}"))
        .unwrap_or_default();
    let trim = match (options.trim_start_secs, options.trim_end_secs) {
        (Some(s), Some(e)) => format!("t{:.1}-{:.1}", s, e),
        _ => String::new(),
    };
    let aud = options
        .audio_format_id
        .as_deref()
        .or(options.audio_lang.as_deref())
        .unwrap_or("")
        .to_ascii_lowercase();
    let sub = format!("{:?}:{}", options.subs_mode, options.subs_langs.join(",")).to_ascii_lowercase();
    format!("{norm_url}|{fmt}|{ch}|{trim}|{aud}|{sub}")
}

fn canonicalize_url_for_dedup(raw_url: &str) -> String {
    let Ok(mut parsed) = Url::parse(raw_url.trim()) else {
        return raw_url.trim().to_ascii_lowercase();
    };
    let _ = parsed.set_fragment(None);
    let filtered_pairs: Vec<(String, String)> = parsed
        .query_pairs()
        .filter(|(k, _)| {
            let low = k.to_ascii_lowercase();
            !matches!(
                low.as_str(),
                "si" | "feature" | "pp" | "utm_source" | "utm_medium" | "utm_campaign" | "t"
            )
        })
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    if filtered_pairs.is_empty() {
        parsed.set_query(None);
    } else {
        let mut sorted = filtered_pairs;
        sorted.sort();
        let mut q = parsed.query_pairs_mut();
        q.clear();
        for (k, v) in sorted {
            q.append_pair(&k, &v);
        }
    }
    parsed.to_string()
}

/// Produce a deterministic collision-free stem such as "02 - Highlight" even for identical titles.
pub fn format_numbered_stem(index: usize, total: usize, raw_title: &str) -> String {
    let width = if total >= 1000 {
        4
    } else if total >= 100 {
        3
    } else {
        2
    };
    let clean_title = sanitize_filename_segment(raw_title, "item", 100);
    format!("{index:0width$} - {clean_title}")
}

/// Compute a safe subfolder inside dest_dir for playlists/channels (blocks traversal & reserved names).
pub fn safe_playlist_subfolder(dest_dir: &Path, title: &str) -> Result<PathBuf, AppError> {
    let safe_name = sanitize_filename_segment(title, "Playlist", 80);
    let target = clean_display_path(&dest_dir.join(&safe_name));
    if path_looks_outside_dir(dest_dir, &target) {
        return Err(AppError::security("Playlist subfolder escapes destination directory."));
    }
    fs::create_dir_all(&target)
        .map_err(|e| AppError::io(format!("Cannot create playlist subfolder: {e}")))?;
    Ok(target)
}

/// Load and sanitize URLs from .byload, .ytdn, or .txt batch files (max 512 KiB).
pub fn parse_batch_links_file(path: &Path) -> Result<Vec<String>, AppError> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "byload" | "ytdn" | "txt") {
        return Err(AppError::invalid_input(
            "Only .byload, .ytdn, and .txt batch link files are supported.",
        ));
    }
    let meta = fs::metadata(path)
        .map_err(|e| AppError::io(format!("Cannot access batch file: {e}")))?;
    if !meta.is_file() {
        return Err(AppError::invalid_input("Batch path is not a regular file."));
    }
    if meta.len() > MAX_BATCH_FILE_BYTES {
        return Err(AppError::invalid_input(
            "Batch file exceeds 512 KiB limit.",
        ));
    }
    let raw = fs::read_to_string(path)
        .map_err(|e| AppError::io(format!("Cannot read batch file as UTF-8 text: {e}")))?;

    let mut urls = Vec::new();
    let trimmed = raw.trim();
    if trimmed.starts_with('[') || trimmed.starts_with('{') {
        if let Ok(json) = serde_json::from_str::<Value>(trimmed) {
            extract_urls_from_json(&json, &mut urls);
        }
    }
    if urls.is_empty() {
        for line in raw.lines() {
            let l = line.trim();
            if l.is_empty() || l.starts_with('#') || l.starts_with(';') || l.starts_with("//") {
                continue;
            }
            if let Ok(valid) = validate_media_url(l) {
                if !urls.contains(&valid) {
                    urls.push(valid);
                }
            }
        }
    }
    if urls.is_empty() {
        return Err(AppError::invalid_input(
            "No valid http:// or https:// URLs found in batch file.",
        ));
    }
    Ok(urls)
}

fn extract_urls_from_json(val: &Value, out: &mut Vec<String>) {
    match val {
        Value::Array(arr) => {
            for item in arr {
                extract_urls_from_json(item, out);
            }
        }
        Value::Object(map) => {
            if let Some(u) = map.get("url").and_then(Value::as_str) {
                if let Ok(valid) = validate_media_url(u) {
                    if !out.contains(&valid) {
                        out.push(valid);
                    }
                }
            } else {
                for key in ["urls", "items", "entries", "links"] {
                    if let Some(sub) = map.get(key) {
                        extract_urls_from_json(sub, out);
                    }
                }
            }
        }
        Value::String(s) => {
            if let Ok(valid) = validate_media_url(s) {
                if !out.contains(&valid) {
                    out.push(valid);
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
    fn range_parser_accepts_valid_and_rejects_bad_ranges() {
        assert_eq!(parse_range_expression("1-3, 5, 2", 10).ok(), Some(vec![1, 2, 3, 5]));
        assert_eq!(parse_range_expression("", 10).ok(), Some(vec![]));
        assert!(parse_range_expression("0", 10).is_err());
        assert!(parse_range_expression("5-2", 10).is_err());
        assert!(parse_range_expression("1-12", 10).is_err());
        assert!(parse_range_expression("abc", 10).is_err());
        assert!(parse_range_expression("1-2-3", 10).is_err());
    }

    #[test]
    fn trim_timestamp_and_live_validation() {
        assert_eq!(parse_timestamp_hms("01:02:03.5").ok(), Some(3723.5));
        assert_eq!(parse_timestamp_hms("04:09").ok(), Some(249.0));
        assert_eq!(parse_timestamp_hms("12").ok(), Some(12.0));
        assert!(parse_timestamp_hms("-5").is_err());
        assert!(parse_timestamp_hms("01:75").is_err());
        assert!(parse_timestamp_hms("bad").is_err());

        assert!(validate_trim_range(4.0, 9.0, Some(24.0), false).is_ok());
        assert!(validate_trim_range(9.0, 4.0, Some(24.0), false).is_err());
        assert!(validate_trim_range(-1.0, 4.0, Some(24.0), false).is_err());
        assert!(validate_trim_range(0.0, 30.0, Some(24.0), false).is_err());
        assert!(validate_trim_range(0.0, 5.0, Some(24.0), true).is_err());
    }

    #[test]
    fn numbered_chapter_stems_disambiguate_identical_titles() {
        let s2 = format_numbered_stem(2, 5, "Highlight");
        let s5 = format_numbered_stem(5, 5, "Highlight");
        assert_eq!(s2, "02 - Highlight");
        assert_eq!(s5, "05 - Highlight");
        assert_ne!(s2, s5);
        assert_eq!(format_numbered_stem(12, 120, "CON:Clip*"), "012 - CONClip");
    }

    #[test]
    fn duplicate_key_normalizes_tracking_and_separates_chapters() {
        let o1 = DownloadOptions::default();
        let k1 = build_canonical_duplicate_key("https://example.com/watch?v=abc&si=123", DownloadFormat::Mp4, &o1);
        let k2 = build_canonical_duplicate_key("https://example.com/watch?v=abc&utm_source=x", DownloadFormat::Mp4, &o1);
        assert_eq!(k1, k2);

        let mut c2 = DownloadOptions::default();
        c2.chapter_index = Some(2);
        let mut c5 = DownloadOptions::default();
        c5.chapter_index = Some(5);
        assert_ne!(
            build_canonical_duplicate_key("http://127.0.0.1/c.mp4", DownloadFormat::Mp4, &c2),
            build_canonical_duplicate_key("http://127.0.0.1/c.mp4", DownloadFormat::Mp4, &c5)
        );
    }

    #[test]
    fn batch_file_import_handles_txt_and_byload_json() {
        let tmp = std::env::temp_dir().join(format!("rf_batch_{}", uuid::Uuid::new_v4().simple()));
        let _ = fs::create_dir_all(&tmp);
        let txt = tmp.join("links.txt");
        let _ = fs::write(&txt, "# comment\nhttp://127.0.0.1/a.mp4\n\njavascript:alert(1)\nhttps://example.com/b\n");
        let parsed = parse_batch_links_file(&txt).ok();
        assert_eq!(parsed.as_ref().map(Vec::len), Some(2));

        let by = tmp.join("list.byload");
        let _ = fs::write(&by, r#"{"items":[{"url":"http://127.0.0.1/c.mp4"},{"url":"file:///x"}]}"#);
        assert_eq!(parse_batch_links_file(&by).ok().as_ref().map(Vec::len), Some(1));

        let bad_ext = tmp.join("links.exe");
        let _ = fs::write(&bad_ext, "http://127.0.0.1/a.mp4");
        assert!(parse_batch_links_file(&bad_ext).is_err());
        let _ = fs::remove_dir_all(&tmp);
    }
}
