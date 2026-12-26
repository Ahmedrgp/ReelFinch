use crate::error::AppError;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use minisign_verify::{PublicKey, Signature};

/// Decode a public key stored either in raw Minisign format or Tauri base64-wrapped format.
pub fn parse_minisign_pubkey(raw_pubkey: &str) -> Result<PublicKey, AppError> {
    let trimmed = raw_pubkey.trim();
    if trimmed.is_empty() {
        return Err(AppError::verification("updater public key is empty"));
    }
    if let Ok(pk) = PublicKey::from_base64(trimmed) {
        return Ok(pk);
    }
    let decoded = BASE64
        .decode(trimmed)
        .map_err(|e| AppError::verification(format!("invalid public key base64: {e}")))?;
    let text = String::from_utf8(decoded)
        .map_err(|e| AppError::verification(format!("invalid public key UTF-8: {e}")))?;
    PublicKey::decode(&text)
        .map_err(|e| AppError::verification(format!("invalid minisign public key: {e}")))
}

/// Decode a signature stored either in raw Minisign format or Tauri base64-wrapped format.
pub fn parse_minisign_signature(raw_sig: &str) -> Result<Signature, AppError> {
    let trimmed = raw_sig.trim();
    if trimmed.is_empty() {
        return Err(AppError::verification("update signature is missing"));
    }
    if let Ok(sig) = Signature::decode(trimmed) {
        return Ok(sig);
    }
    let decoded = BASE64
        .decode(trimmed)
        .map_err(|e| AppError::verification(format!("invalid signature base64: {e}")))?;
    let text = String::from_utf8(decoded)
        .map_err(|e| AppError::verification(format!("invalid signature UTF-8: {e}")))?;
    Signature::decode(&text)
        .map_err(|e| AppError::verification(format!("invalid minisign signature: {e}")))
}

/// Verify an update artifact payload against a trusted Minisign public key and detached signature.
pub fn verify_update_payload(
    trusted_pubkey_text: &str,
    signature_opt: Option<&str>,
    payload_bytes: &[u8],
) -> Result<(), AppError> {
    let Some(sig_text) = signature_opt.map(str::trim).filter(|s| !s.is_empty()) else {
        return Err(AppError::verification(
            "rejected: update manifest signature is missing",
        ));
    };
    let pubkey = parse_minisign_pubkey(trusted_pubkey_text)?;
    let signature = parse_minisign_signature(sig_text)?;
    pubkey
        .verify(payload_bytes, &signature, false)
        .map_err(|e| AppError::verification(format!("rejected: signature verification failed: {e}")))
}
