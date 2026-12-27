use serde::Serialize;
use std::fmt;

#[derive(Debug, Clone, Serialize)]
pub struct AppError {
    pub code: String,
    pub message: String,
}

impl AppError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: sanitize_sensitive_text(&message.into()),
        }
    }

    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self::new("invalid_input", message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new("not_found", message)
    }

    pub fn io(message: impl Into<String>) -> Self {
        Self::new("io_error", message)
    }

    pub fn process(message: impl Into<String>) -> Self {
        Self::new("process_error", message)
    }

    pub fn verification(message: impl Into<String>) -> Self {
        Self::new("verification_failed", message)
    }

    pub fn disk_space(message: impl Into<String>) -> Self {
        Self::new("insufficient_disk_space", message)
    }

    pub fn security(message: impl Into<String>) -> Self {
        Self::new("security_violation", message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new("internal_error", message)
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for AppError {}

/// Remove credentials, tokens, DPAPI blobs, cookies, and host profile paths before logging or display.
pub fn sanitize_sensitive_text(input: &str) -> String {
    let mut out = input.to_string();

    for key in ["USERPROFILE", "HOME"] {
        if let Ok(val) = std::env::var(key) {
            if !val.is_empty() {
                out = replace_case_insensitive(&out, &val, "<USER_HOME>");
                let slash = val.replace('\\', "/");
                out = replace_case_insensitive(&out, &slash, "<USER_HOME>");
            }
        }
    }
    if let Ok(user) = std::env::var("USERNAME") {
        if user.len() >= 2 {
            let win_seg = format!("\\Users\\{user}\\");
            let posix_seg = format!("/Users/{user}/");
            out = replace_case_insensitive(&out, &win_seg, "\\Users\\<USER>\\");
            out = replace_case_insensitive(&out, &posix_seg, "/Users/<USER>/");
        }
    }

    out = redact_url_credentials(&out);
    out = redact_dpapi_blobs(&out);

    for marker in [
        "X-REELFINCH-Token:",
        "X-BYLOAD-Token:",
        "X-YTDN-Token:",
        "Authorization:",
        "Proxy-Authorization:",
        "Cookie:",
        "Set-Cookie:",
    ] {
        out = redact_after_marker(&out, marker, " [REDACTED]");
    }
    for key in [
        "access_token=",
        "refresh_token=",
        "auth_token=",
        "password=",
        "passwd=",
        "pwd=",
        "secret=",
        "api_key=",
        "apikey=",
        "token=",
    ] {
        out = redact_query_secret(&out, key);
    }

    out = out.replace('\u{2014}', "-").replace('\u{2013}', "-");
    out
}

fn replace_case_insensitive(text: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return text.to_string();
    }
    let lower_text = text.to_lowercase();
    let lower_needle = needle.to_lowercase();
    if lower_text.len() != text.len() {
        return text.replace(needle, replacement);
    }
    let mut result = String::with_capacity(text.len());
    let mut cursor = 0;
    while let Some(pos) = lower_text[cursor..].find(&lower_needle) {
        let abs = cursor + pos;
        result.push_str(&text[cursor..abs]);
        result.push_str(replacement);
        cursor = abs + needle.len();
    }
    result.push_str(&text[cursor..]);
    result
}

fn redact_dpapi_blobs(text: &str) -> String {
    let lower = text.to_lowercase();
    if lower.len() != text.len() {
        return text.to_string();
    }
    let marker = "dpapi:";
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    while let Some(pos) = lower[cursor..].find(marker) {
        let abs = cursor + pos;
        out.push_str(&text[cursor..abs + marker.len()]);
        out.push_str("[REDACTED]");
        let rest = &text[abs + marker.len()..];
        let end_rel = rest
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '+' && c != '/' && c != '=')
            .unwrap_or(rest.len());
        cursor = abs + marker.len() + end_rel;
    }
    out.push_str(&text[cursor..]);
    out
}

fn redact_url_credentials(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut idx = 0;
    while let Some(scheme_sep) = text[idx..].find("://") {
        let sep_abs = idx + scheme_sep + 3;
        result.push_str(&text[idx..sep_abs]);
        let rest = &text[sep_abs..];
        let end = rest
            .find(|c: char| c == '/' || c == '?' || c == '#' || c.is_whitespace())
            .unwrap_or(rest.len());
        let authority = &rest[..end];
        if let Some(at_pos) = authority.rfind('@') {
            if authority[..at_pos].contains(':') {
                result.push_str("***:***");
                result.push_str(&authority[at_pos..]);
            } else {
                result.push_str(authority);
            }
        } else {
            result.push_str(authority);
        }
        idx = sep_abs + end;
    }
    result.push_str(&text[idx..]);
    result
}

fn redact_after_marker(text: &str, marker: &str, replacement: &str) -> String {
    let lower_text = text.to_lowercase();
    let lower_marker = marker.to_lowercase();
    if lower_text.len() != text.len() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    while let Some(pos) = lower_text[cursor..].find(&lower_marker) {
        let abs = cursor + pos;
        let val_start = abs + marker.len();
        out.push_str(&text[cursor..val_start]);
        out.push_str(replacement);
        let rest = &text[val_start..];
        let end_rel = rest
            .find(|c: char| c == '\r' || c == '\n' || c == ';')
            .unwrap_or(rest.len());
        cursor = val_start + end_rel;
    }
    out.push_str(&text[cursor..]);
    out
}

fn redact_query_secret(text: &str, key_eq: &str) -> String {
    let lower_text = text.to_lowercase();
    let lower_key = key_eq.to_lowercase();
    if lower_text.len() != text.len() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    while let Some(pos) = lower_text[cursor..].find(&lower_key) {
        let abs = cursor + pos;
        let val_start = abs + key_eq.len();
        out.push_str(&text[cursor..val_start]);
        out.push_str("[REDACTED]");
        let rest = &text[val_start..];
        let end_rel = rest
            .find(|c: char| c == '&' || c == '"' || c == '\'' || c.is_whitespace())
            .unwrap_or(rest.len());
        cursor = val_start + end_rel;
    }
    out.push_str(&text[cursor..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_proxy_tokens_and_dpapi() {
        let raw = "http://alice:supersecret@127.0.0.1:8080/video?token=abc123&x=1 dpapi:AQAAANCMnd8= Authorization: Bearer xyz789";
        let clean = sanitize_sensitive_text(raw);
        assert!(!clean.contains("supersecret"));
        assert!(!clean.contains("abc123"));
        assert!(!clean.contains("xyz789"));
        assert!(!clean.contains("AQAAANCMnd8="));
        assert!(clean.contains("***:***@127.0.0.1:8080"));
        assert!(clean.contains("token=[REDACTED]"));
        assert!(clean.contains("Authorization: [REDACTED]"));
        assert!(clean.contains("dpapi:[REDACTED]"));
    }
}
