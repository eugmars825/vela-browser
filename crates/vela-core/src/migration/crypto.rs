use aes::Aes128;
use aes::Aes256;
use aes_gcm::{
    Aes256Gcm, Key, Nonce,
    aead::{Aead, KeyInit},
};
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use cbc::cipher::{BlockDecryptMut, KeyIvInit, block_padding::Pkcs7};
use pbkdf2::pbkdf2_hmac;
use sha1::Sha1;
use sha2::Sha256;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecryptOutcome {
    Plain(String),
    AppBoundV20,
    Unavailable,
}

/// Loads the Chromium Local State `os_crypt.encrypted_key` on Windows (via DPAPI)
/// or returns a derived key on macOS/Linux (`peanuts` fallback for unkeychained Linux profiles).
pub fn load_chromium_master_key(user_data_root: &Path, _browser_name: &str) -> Option<Vec<u8>> {
    #[cfg(target_os = "windows")]
    {
        let local_state = user_data_root.join("Local State");
        let text = std::fs::read_to_string(local_state).ok()?;
        let val: serde_json::Value = serde_json::from_str(&text).ok()?;
        let enc_b64 = val.pointer("/os_crypt/encrypted_key")?.as_str()?;
        let raw = B64.decode(enc_b64).ok()?;
        let dpapi_blob = raw.strip_prefix(b"DPAPI")?;
        dpapi_unprotect(dpapi_blob)
    }

    #[cfg(target_os = "macos")]
    {
        let _ = user_data_root;
        // Standard Chromium macOS Keychain key derivation (only succeeds if user approves Keychain prompt)
        let service = format!("{} Safe Storage", _browser_name);
        let output = std::process::Command::new("security")
            .args(["find-generic-password", "-w", "-s", &service])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let secret = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let mut key = [0u8; 16];
        pbkdf2_hmac::<Sha1>(secret.as_bytes(), b"saltysalt", 1003, &mut key);
        Some(key.to_vec())
    }

    #[cfg(target_os = "linux")]
    {
        let _ = user_data_root;
        // Standard Chromium Linux `peanuts` fallback key (v10)
        let mut key = [0u8; 16];
        pbkdf2_hmac::<Sha1>(b"peanuts", b"saltysalt", 1, &mut key);
        Some(key.to_vec())
    }
}

/// Decrypts a Chromium `encrypted_value` or `password_value` blob.
/// Honestly flags Windows `v20` App-Bound encrypted blobs without attempting any OS bypass.
pub fn decrypt_chromium_value(blob: &[u8], master_key: Option<&[u8]>) -> DecryptOutcome {
    if blob.is_empty() {
        return DecryptOutcome::Plain(String::new());
    }
    if blob.starts_with(b"v20") {
        return DecryptOutcome::AppBoundV20;
    }
    if blob.starts_with(b"v10") || blob.starts_with(b"v11") {
        let payload = &blob[3..];
        let Some(key) = master_key else {
            return DecryptOutcome::Unavailable;
        };
        if key.len() == 32 && payload.len() >= 12 + 16 {
            // Windows AES-256-GCM (v10/v11)
            let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key));
            let nonce = Nonce::from_slice(&payload[..12]);
            if let Ok(pt) = cipher.decrypt(nonce, &payload[12..]) {
                // Chromium cookie values sometimes carry a 32-byte SHA256 domain hash prefix
                if let Ok(s) = String::from_utf8(pt.clone()) {
                    return DecryptOutcome::Plain(s);
                }
                if pt.len() > 32
                    && let Ok(s) = String::from_utf8(pt[32..].to_vec())
                {
                    return DecryptOutcome::Plain(s);
                }
            }
            return DecryptOutcome::Unavailable;
        }
        if key.len() == 16 && !payload.is_empty() {
            // macOS/Linux AES-128-CBC with space IV
            let iv = [b' '; 16];
            if let Some(pt) = decrypt_aes128_cbc(payload, key, &iv)
                && let Ok(s) = String::from_utf8(pt)
            {
                return DecryptOutcome::Plain(s);
            }
            return DecryptOutcome::Unavailable;
        }
        return DecryptOutcome::Unavailable;
    }
    // Windows legacy DPAPI-only blob
    #[cfg(target_os = "windows")]
    if let Some(pt) = dpapi_unprotect(blob)
        && let Ok(s) = String::from_utf8(pt)
    {
        return DecryptOutcome::Plain(s);
    }
    if let Ok(s) = std::str::from_utf8(blob)
        && s.chars().all(|c| !c.is_control())
    {
        return DecryptOutcome::Plain(s.to_string());
    }
    DecryptOutcome::Unavailable
}

pub fn decrypt_aes128_cbc(ciphertext: &[u8], key: &[u8], iv: &[u8]) -> Option<Vec<u8>> {
    if key.len() != 16 || iv.len() != 16 || ciphertext.is_empty() || !ciphertext.len().is_multiple_of(16) {
        return None;
    }
    type Aes128CbcDec = cbc::Decryptor<Aes128>;
    let mut buf = ciphertext.to_vec();
    let dec = Aes128CbcDec::new_from_slices(key, iv).ok()?;
    let pt = dec.decrypt_padded_mut::<Pkcs7>(&mut buf).ok()?;
    Some(pt.to_vec())
}

pub fn decrypt_aes256_cbc(ciphertext: &[u8], key: &[u8], iv: &[u8]) -> Option<Vec<u8>> {
    if key.len() != 32 || iv.len() != 16 || ciphertext.is_empty() || !ciphertext.len().is_multiple_of(16) {
        return None;
    }
    type Aes256CbcDec = cbc::Decryptor<Aes256>;
    let mut buf = ciphertext.to_vec();
    let dec = Aes256CbcDec::new_from_slices(key, iv).ok()?;
    let pt = dec.decrypt_padded_mut::<Pkcs7>(&mut buf).ok()?;
    Some(pt.to_vec())
}

/// Minimal DER/ASN.1 TLV parser for Firefox `key4.db` / `logins.json` NSS envelopes.
#[derive(Debug, Clone)]
pub struct DerNode<'a> {
    pub tag: u8,
    pub data: &'a [u8],
}

pub fn parse_der_node(input: &[u8]) -> Option<(DerNode<'_>, &[u8])> {
    if input.len() < 2 {
        return None;
    }
    let tag = input[0];
    let first = input[1] as usize;
    let (len, header_len) = if first < 0x80 {
        (first, 2usize)
    } else {
        let num_bytes = first & 0x7F;
        if num_bytes == 0 || num_bytes > 4 || input.len() < 2 + num_bytes {
            return None;
        }
        let mut len = 0usize;
        for &b in &input[2..2 + num_bytes] {
            len = (len << 8) | (b as usize);
        }
        (len, 2 + num_bytes)
    };
    if input.len() < header_len + len {
        return None;
    }
    Some((
        DerNode {
            tag,
            data: &input[header_len..header_len + len],
        },
        &input[header_len + len..],
    ))
}

pub fn parse_der_children(mut input: &[u8]) -> Vec<DerNode<'_>> {
    let mut out = Vec::new();
    while !input.is_empty() {
        let Some((node, rest)) = parse_der_node(input) else {
            break;
        };
        out.push(node);
        input = rest;
    }
    out
}

/// Decrypts a Firefox `key4.db` PBES2 (PBKDF2-SHA256 + AES-256-CBC) item using empty master password.
pub fn decrypt_nss_pbes2(der: &[u8], global_salt: &[u8], master_password: &[u8]) -> Option<Vec<u8>> {
    let (outer, _) = parse_der_node(der)?;
    if outer.tag != 0x30 {
        return None;
    }
    let top = parse_der_children(outer.data);
    if top.len() < 2 || top[0].tag != 0x30 || top[1].tag != 0x04 {
        return None;
    }
    let alg_seq = parse_der_children(top[0].data);
    if alg_seq.len() < 2 || alg_seq[1].tag != 0x30 {
        return None;
    }
    let pbes2_params = parse_der_children(alg_seq[1].data);
    if pbes2_params.len() < 2 {
        return None;
    }
    // KDF params
    let kdf_seq = parse_der_children(pbes2_params[0].data);
    let kdf_params = parse_der_children(kdf_seq.get(1)?.data);
    let entry_salt = kdf_params.first()?.data;
    let iter_bytes = kdf_params.get(1)?.data;
    let mut iterations = 0u32;
    for &b in iter_bytes {
        iterations = (iterations << 8) | (b as u32);
    }
    let iterations = iterations.max(1);
    let key_len = kdf_params
        .get(2)
        .and_then(|n| if n.tag == 0x02 && !n.data.is_empty() { Some(n.data[n.data.len() - 1] as usize) } else { None })
        .unwrap_or(32);

    // Cipher IV
    let enc_seq = parse_der_children(pbes2_params[1].data);
    let iv_node = enc_seq.get(1)?;
    let mut iv = iv_node.data.to_vec();
    if iv.len() == 14 {
        // Mozilla sometimes omits the leading 0x04 0x0E ASN.1 octet string wrapper inside PBES2
        let mut full = vec![0x04u8, 0x0Eu8];
        full.extend_from_slice(&iv);
        iv = full;
    }
    if iv.len() != 16 {
        return None;
    }

    let mut hp = Sha1::new();
    use sha2::Digest as _;
    hp.update(global_salt);
    hp.update(master_password);
    let k = hp.finalize();

    let mut derived = vec![0u8; key_len];
    pbkdf2_hmac::<Sha256>(&k, entry_salt, iterations, &mut derived);
    decrypt_aes256_cbc(top[1].data, &derived, &iv)
}

/// Decrypts a Firefox `logins.json` base64 field using the extracted 24-byte 3DES key.
pub fn decrypt_firefox_login_field(b64_val: &str, key24: &[u8]) -> Option<String> {
    let der = B64.decode(b64_val).ok()?;
    let (seq, _) = parse_der_node(&der)?;
    if seq.tag != 0x30 {
        return None;
    }
    let parts = parse_der_children(seq.data);
    if parts.len() < 3 {
        return None;
    }
    let alg = parse_der_children(parts[1].data);
    let iv = alg.get(1)?.data;
    let ct = parts[2].data;
    if key24.len() >= 24 && iv.len() == 8 && !ct.is_empty() && ct.len().is_multiple_of(8) {
        type TdesCbcDec = cbc::Decryptor<des::TdesEde3>;
        let mut buf = ct.to_vec();
        let dec = TdesCbcDec::new_from_slices(&key24[..24], iv).ok()?;
        let pt = dec.decrypt_padded_mut::<Pkcs7>(&mut buf).ok()?;
        return String::from_utf8(pt.to_vec()).ok();
    }
    if key24.len() >= 32 && iv.len() == 16 {
        let pt = decrypt_aes256_cbc(ct, &key24[..32], iv)?;
        return String::from_utf8(pt).ok();
    }
    None
}

/// Extract Firefox global master key bytes from `key4.db` (if no primary password is set).
pub fn extract_firefox_nss_key(key4_db_path: &Path) -> Option<Vec<u8>> {
    let conn = rusqlite::Connection::open_with_flags(
        key4_db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .ok()?;
    let (global_salt, item2): (Vec<u8>, Vec<u8>) = conn
        .query_row(
            "SELECT item1, item2 FROM metadata WHERE id='password' LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok()?;
    let check = decrypt_nss_pbes2(&item2, &global_salt, b"")?;
    if !check.starts_with(b"password-check") {
        return None; // Primary password is set
    }
    let a11: Vec<u8> = conn
        .query_row(
            "SELECT a11 FROM nssPrivate WHERE a11 IS NOT NULL LIMIT 1",
            [],
            |r| r.get(0),
        )
        .ok()?;
    let key = decrypt_nss_pbes2(&a11, &global_salt, b"")?;
    if key.len() >= 24 {
        Some(key[..24].to_vec())
    } else {
        None
    }
}

#[cfg(target_os = "windows")]
pub fn dpapi_protect(raw: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData,
    };
    unsafe {
        let input = CRYPT_INTEGER_BLOB {
            cbData: raw.len() as u32,
            pbData: raw.as_ptr() as *mut u8,
        };
        let mut output = CRYPT_INTEGER_BLOB::default();
        if CryptProtectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output).is_err() {
            return None;
        }
        let out = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(output.pbData as *mut _)));
        Some(out)
    }
}

#[cfg(target_os = "windows")]
pub fn dpapi_unprotect(blob: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
    };
    unsafe {
        let input = CRYPT_INTEGER_BLOB {
            cbData: blob.len() as u32,
            pbData: blob.as_ptr() as *mut u8,
        };
        let mut output = CRYPT_INTEGER_BLOB::default();
        if CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output).is_err() {
            return None;
        }
        let out = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(output.pbData as *mut _)));
        Some(out)
    }
}

#[cfg(not(target_os = "windows"))]
pub fn dpapi_unprotect(_blob: &[u8]) -> Option<Vec<u8>> {
    None
}
