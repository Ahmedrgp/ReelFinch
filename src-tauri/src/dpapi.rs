use crate::error::AppError;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;

pub const DPAPI_PREFIX: &str = "dpapi:";

/// Encrypt a secret string for the current Windows user with CRYPTPROTECT_UI_FORBIDDEN.
#[cfg(windows)]
pub fn protect_secret(plaintext: &str) -> Result<String, AppError> {
    use windows_sys::Win32::Foundation::{GetLastError, LocalFree};
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let trimmed = plaintext.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if trimmed.starts_with(DPAPI_PREFIX) {
        return Ok(trimmed.to_string());
    }

    let bytes = trimmed.as_bytes();
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let desc_w: Vec<u16> = "ReelFinch".encode_utf16().chain(std::iter::once(0)).collect();

    let ok = unsafe {
        CryptProtectData(
            &in_blob,
            desc_w.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if ok == 0 || out_blob.pbData.is_null() {
        let code = unsafe { GetLastError() };
        return Err(AppError::security(format!(
            "DPAPI encryption failed (win32 error {code})"
        )));
    }

    let encrypted = unsafe {
        let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
        let vec = slice.to_vec();
        let _ = LocalFree(out_blob.pbData as _);
        vec
    };

    Ok(format!("{DPAPI_PREFIX}{}", BASE64.encode(encrypted)))
}

/// Decrypt a Windows DPAPI-protected blob or pass legacy plaintext values through.
#[cfg(windows)]
pub fn unprotect_secret(stored: &str) -> Result<String, AppError> {
    use windows_sys::Win32::Foundation::{GetLastError, LocalFree};
    use windows_sys::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let trimmed = stored.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    let Some(b64) = trimmed.strip_prefix(DPAPI_PREFIX) else {
        return Ok(trimmed.to_string());
    };
    let cipher = BASE64
        .decode(b64.as_bytes())
        .map_err(|_| AppError::security("stored DPAPI proxy secret is not valid base64"))?;
    if cipher.is_empty() {
        return Err(AppError::security("stored DPAPI proxy secret is empty"));
    }

    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: cipher.len() as u32,
        pbData: cipher.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };

    let ok = unsafe {
        CryptUnprotectData(
            &in_blob,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if ok == 0 || out_blob.pbData.is_null() {
        let code = unsafe { GetLastError() };
        return Err(AppError::security(format!(
            "DPAPI decryption failed (win32 error {code})"
        )));
    }

    let plain_bytes = unsafe {
        let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
        let vec = slice.to_vec();
        let _ = LocalFree(out_blob.pbData as _);
        vec
    };

    let text = String::from_utf8(plain_bytes)
        .map_err(|_| AppError::security("decrypted DPAPI secret is not valid UTF-8"))?;
    Ok(text.trim().to_string())
}

#[cfg(not(windows))]
pub fn protect_secret(plaintext: &str) -> Result<String, AppError> {
    if plaintext.trim().is_empty() {
        Ok(String::new())
    } else {
        Err(AppError::security("DPAPI is only available on Windows"))
    }
}

#[cfg(not(windows))]
pub fn unprotect_secret(stored: &str) -> Result<String, AppError> {
    let trimmed = stored.trim();
    if trimmed.is_empty() {
        Ok(String::new())
    } else if trimmed.starts_with(DPAPI_PREFIX) {
        Err(AppError::security("DPAPI is only available on Windows"))
    } else {
        Ok(trimmed.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpapi_round_trip_and_corrupt_blob() {
        let sample = "http://user:pass@127.0.0.1:8080";
        let encrypted = protect_secret(sample).unwrap_or_default();
        assert!(encrypted.starts_with(DPAPI_PREFIX));
        assert!(!encrypted.contains("pass"));

        let idempotent = protect_secret(&encrypted).unwrap_or_default();
        assert_eq!(idempotent, encrypted);

        let decrypted = unprotect_secret(&encrypted).unwrap_or_default();
        assert_eq!(decrypted, sample);

        assert_eq!(protect_secret("").unwrap_or_default(), "");
        assert_eq!(unprotect_secret("").unwrap_or_default(), "");
        assert_eq!(
            unprotect_secret("http://legacy:plain@127.0.0.1:3128").unwrap_or_default(),
            "http://legacy:plain@127.0.0.1:3128"
        );
        assert!(unprotect_secret("dpapi:not-valid-base64!!!").is_err());
        assert!(unprotect_secret("dpapi:AQIDBA==").is_err());
    }
}
