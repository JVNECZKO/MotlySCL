//! Per-user encryption helpers for sensitive credentials persisted in `config.json`.
//!
//! Credentials never touch `config.json` in plaintext. Each platform stores the
//! secret in the OS credential store and keeps only an opaque slot reference in
//! the JSON file:
//!
//! * Windows: DPAPI (`CryptProtectData` / `CryptUnprotectData` with
//!   `CRYPTPROTECT_UI_FORBIDDEN`) bound to the current account, encoded as
//!   `dpapi:v1:<base64>`.
//! * Linux: Secret Service / libsecret keyring, encoded as
//!   `secret-service:v1:<slot>`.
//! * macOS: a ChaCha20-Poly1305 envelope (`local:v1:<base64>`) whose random key
//!   lives in `secrets.key` (mode `0600`) next to `config.json`.
//!
//! The login Keychain is intentionally *not* used on macOS: every read and write
//! of a Keychain item owned by an ad-hoc/unsigned build raises a system
//! authorization dialog, and the app re-saves credentials on every config write,
//! so the Keychain produced an endless stream of prompts. The local keystore
//! keeps secrets out of `config.json` without any user interaction.

pub const DPAPI_PREFIX: &str = "dpapi:v1:";
const SECRET_SERVICE_PREFIX: &str = "secret-service:v1:";
/// macOS: ChaCha20-Poly1305 envelope whose key lives in a `0600` file inside the
/// app's config directory. Deliberately *not* the login Keychain — see the module
/// docs in `platform/secrets.rs`.
const LOCAL_PREFIX: &str = "local:v1:";

/// Returns `true` when `value` already carries a platform credential-store prefix.
pub fn is_protected_secret(value: &str) -> bool {
    value.starts_with(DPAPI_PREFIX)
        || value.starts_with(SECRET_SERVICE_PREFIX)
        || value.starts_with(LOCAL_PREFIX)
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    if input.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;

        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn decode_base64(encoded: &str) -> Result<Vec<u8>, String> {
    if encoded.is_empty() {
        return Ok(Vec::new());
    }
    let bytes = encoded.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return Err("Invalid base64 length".to_string());
    }
    let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
    let (quads, _) = bytes.as_chunks::<4>();
    let num_quads = quads.len();
    for (idx, quad) in quads.iter().enumerate() {
        let is_last = idx + 1 == num_quads;
        let c0 = decode_b64_char(quad[0])?;
        let c1 = decode_b64_char(quad[1])?;
        let pad2 = quad[2] == b'=';
        let pad3 = quad[3] == b'=';

        if !is_last && (pad2 || pad3) {
            return Err("Unexpected base64 padding".to_string());
        }
        if pad2 && !pad3 {
            return Err("Malformed base64 padding".to_string());
        }

        let c2 = if pad2 { 0 } else { decode_b64_char(quad[2])? };
        let c3 = if pad3 { 0 } else { decode_b64_char(quad[3])? };
        let triple = ((c0 as u32) << 18) | ((c1 as u32) << 12) | ((c2 as u32) << 6) | (c3 as u32);

        out.push(((triple >> 16) & 0xff) as u8);
        if !pad2 {
            out.push(((triple >> 8) & 0xff) as u8);
        }
        if !pad3 {
            out.push((triple & 0xff) as u8);
        }
    }
    Ok(out)
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn decode_b64_char(b: u8) -> Result<u8, String> {
    match b {
        b'A'..=b'Z' => Ok(b - b'A'),
        b'a'..=b'z' => Ok(b - b'a' + 26),
        b'0'..=b'9' => Ok(b - b'0' + 52),
        b'+' => Ok(62),
        b'/' => Ok(63),
        _ => Err(format!("Invalid base64 byte: 0x{b:02x}")),
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use windows_sys::Win32::Foundation::{LocalFree, HLOCAL};
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    use super::{decode_base64, encode_base64, is_protected_secret, DPAPI_PREFIX};

    fn zeroize_and_free(ptr: *mut u8, len: usize) {
        if ptr.is_null() {
            return;
        }
        if len > 0 {
            // Volatile writes prevent dead-store elimination of plaintext before LocalFree.
            unsafe {
                let slice = std::slice::from_raw_parts_mut(ptr, len);
                for byte in slice {
                    std::ptr::write_volatile(byte, 0);
                }
            }
        }
        unsafe {
            LocalFree(ptr as HLOCAL);
        }
    }

    pub fn protect_secret(_slot: &str, plaintext: &str) -> Result<String, String> {
        if plaintext.is_empty() || is_protected_secret(plaintext) {
            return Ok(plaintext.to_string());
        }
        let cb_data = u32::try_from(plaintext.len())
            .map_err(|_| "Secret exceeds DPAPI maximum length".to_string())?;
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: cb_data,
            pbData: plaintext.as_ptr() as *mut u8,
        };
        let mut out_blob = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        };

        let ok = unsafe {
            CryptProtectData(
                &in_blob,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 {
            if !out_blob.pbData.is_null() {
                unsafe {
                    LocalFree(out_blob.pbData as HLOCAL);
                }
            }
            return Err("Windows DPAPI CryptProtectData failed".to_string());
        }

        let cipher = if !out_blob.pbData.is_null() && out_blob.cbData > 0 {
            let bytes =
                unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) }
                    .to_vec();
            unsafe {
                LocalFree(out_blob.pbData as HLOCAL);
            }
            bytes
        } else {
            if !out_blob.pbData.is_null() {
                unsafe {
                    LocalFree(out_blob.pbData as HLOCAL);
                }
            }
            return Err("Windows DPAPI returned empty ciphertext".to_string());
        };

        Ok(format!("{DPAPI_PREFIX}{}", encode_base64(&cipher)))
    }

    pub fn unprotect_secret(stored: &str) -> Result<String, String> {
        if let Some(b64) = stored.strip_prefix(DPAPI_PREFIX) {
            return unprotect_dpapi(b64);
        }
        if stored.starts_with(super::SECRET_SERVICE_PREFIX) {
            return Err("Linux Secret Service secret cannot be decrypted on Windows".to_string());
        }
        Ok(stored.to_string())
    }

    fn unprotect_dpapi(b64: &str) -> Result<String, String> {
        let mut cipher = decode_base64(b64)?;
        if cipher.is_empty() {
            return Err("Encrypted secret payload is empty".to_string());
        }
        let cb_data = u32::try_from(cipher.len())
            .map_err(|_| "Ciphertext exceeds DPAPI maximum length".to_string())?;
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: cb_data,
            pbData: cipher.as_mut_ptr(),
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
        if ok == 0 {
            if !out_blob.pbData.is_null() {
                unsafe {
                    LocalFree(out_blob.pbData as HLOCAL);
                }
            }
            return Err("Windows DPAPI CryptUnprotectData failed".to_string());
        }

        let plain_bytes = if !out_blob.pbData.is_null() && out_blob.cbData > 0 {
            let len = out_blob.cbData as usize;
            let bytes = unsafe { std::slice::from_raw_parts(out_blob.pbData, len) }.to_vec();
            zeroize_and_free(out_blob.pbData, len);
            bytes
        } else {
            zeroize_and_free(out_blob.pbData, 0);
            Vec::new()
        };

        String::from_utf8(plain_bytes)
            .map_err(|e| format!("Decrypted DPAPI secret is not valid UTF-8: {e}"))
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::SECRET_SERVICE_PREFIX;
    #[cfg(test)]
    use keyring as _;
    #[cfg(not(test))]
    use keyring::Entry;
    #[cfg(test)]
    use std::collections::HashMap;
    #[cfg(test)]
    use std::sync::Mutex;
    #[cfg(test)]
    static TEST_STORE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, String>>,
    > = std::sync::OnceLock::new();

    #[cfg(test)]
    fn store(name: &str, value: &str) -> Result<(), String> {
        if value == "2-secret-service-fail" {
            return Err("simulated Secret Service outage".to_string());
        }
        TEST_STORE
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(name.to_string(), value.to_string());
        Ok(())
    }

    #[cfg(not(test))]
    fn store(name: &str, value: &str) -> Result<(), String> {
        Entry::new("org.motlysuana.MotlySCL", name)
            .map_err(|e| format!("Secret Service unavailable: {e}"))?
            .set_password(value)
            .map_err(|e| format!("Could not save credential to Secret Service: {e}"))
    }

    #[cfg(test)]
    fn load(name: &str) -> Result<String, String> {
        TEST_STORE
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(name)
            .cloned()
            .ok_or_else(|| "Credential not found in test Secret Service".to_string())
    }

    #[cfg(not(test))]
    fn load(name: &str) -> Result<String, String> {
        Entry::new("org.motlysuana.MotlySCL", name)
            .map_err(|e| format!("Secret Service unavailable: {e}"))?
            .get_password()
            .map_err(|e| format!("Could not read credential from Secret Service: {e}"))
    }

    pub fn protect_secret(slot: &str, plaintext: &str) -> Result<String, String> {
        store(slot, plaintext)?;
        Ok(format!("{SECRET_SERVICE_PREFIX}{slot}"))
    }

    pub fn unprotect_secret(stored: &str) -> Result<String, String> {
        if let Some(name) = stored.strip_prefix(SECRET_SERVICE_PREFIX) {
            return load(name);
        }
        if stored.starts_with(super::DPAPI_PREFIX) {
            return Err("Windows DPAPI secret cannot be decrypted on Linux".to_string());
        }
        Ok(stored.to_string())
    }

    pub fn delete_secret(slot: &str) {
        #[cfg(test)]
        {
            TEST_STORE
                .get_or_init(|| Mutex::new(HashMap::new()))
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(slot);
        }
        #[cfg(not(test))]
        {
            if let Ok(entry) = Entry::new("org.motlysuana.MotlySCL", slot) {
                let _ = entry.delete_password();
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::fs;
    use std::io::Write;
    use std::path::{Path, PathBuf};

    use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, CHACHA20_POLY1305, NONCE_LEN};
    use ring::rand::{SecureRandom, SystemRandom};

    use super::{decode_base64, encode_base64, DPAPI_PREFIX, LOCAL_PREFIX, SECRET_SERVICE_PREFIX};

    const KEY_LEN: usize = 32;

    /// `secrets.key` next to `config.json`; `MOTLY_SECRETS_KEY_PATH` overrides it
    /// (used by tests and by portable installs that relocate the config directory).
    fn key_path() -> PathBuf {
        if let Some(custom) = std::env::var_os("MOTLY_SECRETS_KEY_PATH") {
            return PathBuf::from(custom);
        }
        crate::config::secret_key_path()
    }

    fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
        use std::os::unix::fs::OpenOptionsExt;

        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create secrets directory: {e}"))?;
            }
        }
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true).mode(0o600);
        let mut file = opts
            .open(path)
            .map_err(|e| format!("Failed to create {}: {e}", path.display()))?;
        file.write_all(bytes)
            .map_err(|e| format!("Failed to write {}: {e}", path.display()))?;
        file.sync_all()
            .map_err(|e| format!("Failed to flush {}: {e}", path.display()))
    }

    fn load_key() -> Result<[u8; KEY_LEN], String> {
        let path = key_path();
        let bytes = fs::read(&path)
            .map_err(|e| format!("Credential key {} is unavailable: {e}", path.display()))?;
        if bytes.len() != KEY_LEN {
            return Err(format!(
                "Credential key {} is corrupt ({} bytes)",
                path.display(),
                bytes.len()
            ));
        }
        let mut key = [0u8; KEY_LEN];
        key.copy_from_slice(&bytes);
        Ok(key)
    }

    fn load_or_create_key() -> Result<[u8; KEY_LEN], String> {
        match load_key() {
            Ok(key) => Ok(key),
            Err(_) => {
                let mut key = [0u8; KEY_LEN];
                SystemRandom::new()
                    .fill(&mut key)
                    .map_err(|_| "System RNG is unavailable".to_string())?;
                write_private(&key_path(), &key)?;
                Ok(key)
            }
        }
    }

    fn sealing_key(key: &[u8]) -> Result<LessSafeKey, String> {
        let unbound = UnboundKey::new(&CHACHA20_POLY1305, key)
            .map_err(|_| "Invalid credential key length".to_string())?;
        Ok(LessSafeKey::new(unbound))
    }

    /// Produces `nonce || ciphertext || tag`.
    fn seal(key: &[u8], plaintext: &[u8]) -> Result<Vec<u8>, String> {
        let mut nonce_bytes = [0u8; NONCE_LEN];
        SystemRandom::new()
            .fill(&mut nonce_bytes)
            .map_err(|_| "System RNG is unavailable".to_string())?;
        let mut out = plaintext.to_vec();
        sealing_key(key)?
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce_bytes),
                Aad::empty(),
                &mut out,
            )
            .map_err(|_| "Could not encrypt credential".to_string())?;
        let mut blob = Vec::with_capacity(NONCE_LEN + out.len());
        blob.extend_from_slice(&nonce_bytes);
        blob.extend_from_slice(&out);
        Ok(blob)
    }

    fn open(key: &[u8], blob: &[u8]) -> Result<Vec<u8>, String> {
        if blob.len() <= NONCE_LEN {
            return Err("Encrypted credential is truncated".to_string());
        }
        let (nonce_bytes, ciphertext) = blob.split_at(NONCE_LEN);
        let mut nonce = [0u8; NONCE_LEN];
        nonce.copy_from_slice(nonce_bytes);
        let mut buf = ciphertext.to_vec();
        let plain = sealing_key(key)?
            .open_in_place(Nonce::assume_unique_for_key(nonce), Aad::empty(), &mut buf)
            .map_err(|_| "Could not decrypt credential (wrong key or tampered data)".to_string())?;
        Ok(plain.to_vec())
    }

    pub fn protect_secret(_slot: &str, plaintext: &str) -> Result<String, String> {
        if plaintext.is_empty() || super::is_protected_secret(plaintext) {
            return Ok(plaintext.to_string());
        }
        let key = load_or_create_key()?;
        let blob = seal(&key, plaintext.as_bytes())?;
        Ok(format!("{LOCAL_PREFIX}{}", encode_base64(&blob)))
    }

    pub fn unprotect_secret(stored: &str) -> Result<String, String> {
        if let Some(b64) = stored.strip_prefix(LOCAL_PREFIX) {
            let blob = decode_base64(b64)?;
            let key = load_key()?;
            let plain = open(&key, &blob)?;
            return String::from_utf8(plain)
                .map_err(|e| format!("Decrypted credential is not valid UTF-8: {e}"));
        }
        if stored.starts_with(DPAPI_PREFIX) {
            return Err("Windows DPAPI secret cannot be decrypted on macOS".to_string());
        }
        if stored.starts_with(SECRET_SERVICE_PREFIX) {
            return Err("Linux Secret Service secret cannot be decrypted on macOS".to_string());
        }
        Ok(stored.to_string())
    }

    /// Nothing to purge outside `config.json`; the envelope disappears when the
    /// config is rewritten without it.
    pub fn delete_secret(_slot: &str) {}
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
mod imp {
    use super::is_protected_secret;

    pub fn protect_secret(_slot: &str, plaintext: &str) -> Result<String, String> {
        Ok(plaintext.to_string())
    }

    pub fn unprotect_secret(stored: &str) -> Result<String, String> {
        if is_protected_secret(stored) {
            return Err(
                "Windows DPAPI secret cannot be decrypted on non-Windows platform".to_string(),
            );
        }
        Ok(stored.to_string())
    }

    pub fn delete_secret(_slot: &str) {}
}

/// Deletes any stored credential slot on the platform credential store
/// (no-op on DPAPI-only targets, where the ciphertext lives in the config file).
#[allow(dead_code)]
pub fn delete_secret(slot: &str) {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    imp::delete_secret(slot);
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let _ = slot;
}

/// Encrypts `plaintext` for local persistence (`dpapi:v1:<base64>` on Windows,
/// `secret-service:v1:<slot>` on Linux, `local:v1:<base64>` on macOS).
pub fn protect_secret(slot: &str, plaintext: &str) -> Result<String, String> {
    imp::protect_secret(slot, plaintext)
}

/// Decrypts a persisted secret or returns legacy plaintext as-is.
pub fn unprotect_secret(stored: &str) -> Result<String, String> {
    imp::unprotect_secret(stored)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_roundtrip_covers_padding_and_utf8() {
        let cases: &[&[u8]] = &[
            b"",
            b"a",
            b"ab",
            b"abc",
            b"2-298612-123456-AbCdEfGh",
            "xin chào motly".as_bytes(),
        ];
        for &raw in cases {
            let enc = encode_base64(raw);
            let dec = decode_base64(&enc).expect("valid base64 must decode");
            assert_eq!(dec, raw);
        }
    }

    #[test]
    fn decode_base64_rejects_malformed_inputs() {
        assert!(decode_base64("abc").is_err());
        assert!(decode_base64("ab=c").is_err());
        assert!(decode_base64("a=cd").is_err());
        assert!(decode_base64("ab!d").is_err());
    }

    #[test]
    fn detects_dpapi_prefix_and_handles_legacy_plaintext() {
        assert!(is_protected_secret("dpapi:v1:AAAA"));
        assert!(is_protected_secret("secret-service:v1:oauth_token"));
        assert!(is_protected_secret("local:v1:AAAAAAAAAAAAAAAAAAAAAA=="));
        assert!(!is_protected_secret("2-raw-token"));
        assert_eq!(
            unprotect_secret("2-legacy-token").as_deref(),
            Ok("2-legacy-token")
        );
        assert!(unprotect_secret("dpapi:v1:not-valid-cipher!!!").is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_local_keystore_roundtrip_without_os_prompts() {
        let dir = std::env::temp_dir().join(format!("motly_key_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: single-threaded test process for this variable.
        unsafe { std::env::set_var("MOTLY_SECRETS_KEY_PATH", dir.join("secrets.key")) };

        let envelope = protect_secret("oauth_token", "2-secret-token").unwrap();
        assert!(envelope.starts_with("local:v1:"));
        assert!(!envelope.contains("2-secret-token"));
        assert_eq!(unprotect_secret(&envelope).unwrap(), "2-secret-token");

        // The key file must exist and be private.
        let key_path = dir.join("secrets.key");
        let meta = std::fs::metadata(&key_path).expect("key file must exist");
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(meta.permissions().mode() & 0o777, 0o600);

        // A second envelope must use a fresh nonce, but still decrypt.
        let again = protect_secret("oauth_token", "2-secret-token").unwrap();
        assert_ne!(envelope, again);
        assert_eq!(unprotect_secret(&again).unwrap(), "2-secret-token");

        // Tampering must be rejected by the AEAD tag.
        let mut bytes = envelope.into_bytes();
        let last = bytes.len() - 2;
        bytes[last] = if bytes[last] == b'A' { b'B' } else { b'A' };
        assert!(unprotect_secret(&String::from_utf8(bytes).unwrap()).is_err());

        let _ = std::fs::remove_dir_all(&dir);
        unsafe { std::env::remove_var("MOTLY_SECRETS_KEY_PATH") };
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_rejects_foreign_platform_envelopes() {
        assert!(unprotect_secret("secret-service:v1:oauth_token").is_err());
        assert!(unprotect_secret("dpapi:v1:AAAA").is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn delete_secret_clears_stored_credential() {
        let token_ref = protect_secret("test_logout_slot", "secret-val").unwrap();
        assert_eq!(unprotect_secret(&token_ref).unwrap(), "secret-val");
        delete_secret("test_logout_slot");
        assert!(unprotect_secret(&token_ref).is_err());
    }
}
