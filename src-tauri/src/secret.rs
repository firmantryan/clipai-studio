//! Encrypting API keys.
//! New keys use Windows DPAPI (tied to the Windows user) and are stored as "rs1:<base64>".
//! Keys saved by ClipAI 1.x (Electron safeStorage) are still read: those use AES-GCM with a
//! key kept in the "Local State" file, itself protected by DPAPI.
use anyhow::{anyhow, Result};
use base64::Engine;

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

pub fn encrypt(plain: &str) -> Result<String> {
    #[cfg(windows)]
    {
        let blob = dpapi::protect(plain.as_bytes())?;
        Ok(format!("rs1:{}", B64.encode(blob)))
    }
    #[cfg(not(windows))]
    {
        // development builds on Linux/macOS: no OS keystore wired up, store obfuscated only
        Ok(format!("plain:{}", B64.encode(plain.as_bytes())))
    }
}

pub fn decrypt(stored: &str) -> String {
    if stored.is_empty() {
        return String::new();
    }
    decrypt_inner(stored).unwrap_or_default()
}

fn decrypt_inner(stored: &str) -> Result<String> {
    if let Some(b) = stored.strip_prefix("plain:") {
        return Ok(String::from_utf8(B64.decode(b)?)?);
    }
    #[cfg(windows)]
    {
        if let Some(b) = stored.strip_prefix("rs1:") {
            return Ok(String::from_utf8(dpapi::unprotect(&B64.decode(b)?)?)?);
        }
        // ClipAI 1.x (Electron safeStorage)
        let raw = B64.decode(stored)?;
        return electron::decrypt(&raw);
    }
    #[allow(unreachable_code)]
    Err(anyhow!("unsupported key format"))
}

#[cfg(windows)]
mod dpapi {
    use anyhow::{anyhow, Result};
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN};

    fn take(blob: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        let v = unsafe { std::slice::from_raw_parts(blob.pbData, blob.cbData as usize).to_vec() };
        unsafe {
            let _ = LocalFree(HLOCAL(blob.pbData as _));
        }
        v
    }
    pub fn protect(data: &[u8]) -> Result<Vec<u8>> {
        let inp = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB::default();
        unsafe { CryptProtectData(&inp, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) }.map_err(|e| anyhow!("{e}"))?;
        Ok(take(out))
    }
    pub fn unprotect(data: &[u8]) -> Result<Vec<u8>> {
        let inp = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB::default();
        unsafe { CryptUnprotectData(&inp, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) }.map_err(|e| anyhow!("{e}"))?;
        Ok(take(out))
    }
}

#[cfg(windows)]
mod electron {
    use super::{dpapi, B64};
    use aes_gcm::aead::{Aead, KeyInit};
    use aes_gcm::{Aes256Gcm, Nonce};
    use anyhow::{anyhow, Result};
    use base64::Engine;

    pub fn decrypt(raw: &[u8]) -> Result<String> {
        if raw.len() > 3 + 12 + 16 && &raw[..3] == b"v10" {
            let state = std::fs::read_to_string(crate::util::data_dir().join("Local State"))?;
            let v: serde_json::Value = serde_json::from_str(&state)?;
            let enc = v["os_crypt"]["encrypted_key"].as_str().ok_or_else(|| anyhow!("no key"))?;
            let enc = B64.decode(enc)?;
            let key = dpapi::unprotect(enc.strip_prefix(b"DPAPI").unwrap_or(&enc))?;
            let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| anyhow!("{e}"))?;
            let plain = cipher.decrypt(Nonce::from_slice(&raw[3..15]), &raw[15..]).map_err(|e| anyhow!("{e}"))?;
            return Ok(String::from_utf8(plain)?);
        }
        // very old format: DPAPI only
        Ok(String::from_utf8(dpapi::unprotect(raw)?)?)
    }
}
