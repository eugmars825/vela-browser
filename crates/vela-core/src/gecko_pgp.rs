use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use rsa::traits::PublicKeyParts;
use rsa::{BigUint, Pkcs1v15Sign, RsaPublicKey};
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha384, Sha512};

/// Mozilla Software Releases primary OpenPGP key fingerprint (v4, RSA-4096).
pub const MOZILLA_PINNED_FINGERPRINT: &str = "14F26682D0916CDD81E37B6D61B7B526D98F0353";

/// Exact RSA-4096 modulus `n` (big-endian, 512 bytes) extracted from
/// `https://releases.mozilla.org/pub/firefox/releases/162.0.2/KEY`.
pub const MOZILLA_PINNED_N: [u8; 512] = [
    0xbe, 0xf7, 0x05, 0x65, 0xc0, 0x62, 0xf2, 0xf0, 0x82, 0xc2, 0xc9, 0xb2, 0xde, 0xb2, 0xe0, 0x77,
    0x2a, 0x41, 0xc7, 0x2b, 0xe6, 0x2d, 0xd4, 0x5d, 0x4f, 0x25, 0xa2, 0x37, 0xd1, 0x7e, 0x38, 0xf2,
    0xdb, 0x46, 0xcf, 0x10, 0xb3, 0x3d, 0x0a, 0x47, 0xe8, 0x1a, 0x00, 0xef, 0x7b, 0xb3, 0x71, 0x34,
    0x5e, 0x56, 0x37, 0xc2, 0x14, 0x6b, 0xcc, 0xe2, 0x28, 0xfa, 0xa9, 0x55, 0x76, 0x48, 0xd6, 0x93,
    0xc6, 0x63, 0x41, 0xac, 0xbd, 0x6e, 0x55, 0xe1, 0x14, 0xb0, 0x2b, 0x86, 0x76, 0xe0, 0xd4, 0x40,
    0xc4, 0x18, 0x44, 0x6c, 0x51, 0xb5, 0x6a, 0xb9, 0xac, 0x21, 0xf8, 0xf0, 0xb9, 0xe5, 0xb4, 0xa3,
    0xda, 0x98, 0xf8, 0x84, 0x07, 0x3a, 0xe0, 0x14, 0xbd, 0xe2, 0xe5, 0xb6, 0x04, 0x50, 0x73, 0xbb,
    0x33, 0x49, 0x40, 0x4c, 0x49, 0x27, 0x1b, 0xb2, 0x1a, 0xcf, 0xaf, 0x7b, 0x2b, 0xfb, 0x2c, 0x1d,
    0x11, 0x19, 0x7e, 0xeb, 0x9c, 0x07, 0x81, 0x8d, 0xc5, 0x73, 0x20, 0xb3, 0x06, 0x7b, 0x19, 0x36,
    0x4e, 0xdd, 0x50, 0x43, 0x54, 0x4c, 0x39, 0x1b, 0x05, 0x37, 0xb1, 0x4b, 0xf0, 0xc3, 0xdd, 0xd3,
    0xc0, 0xc0, 0xb6, 0xf6, 0x52, 0x0f, 0x0a, 0xec, 0x78, 0xe3, 0x90, 0x31, 0x64, 0xf2, 0xab, 0xe6,
    0xc3, 0x95, 0x12, 0xc1, 0x27, 0x75, 0x40, 0x76, 0xa0, 0x33, 0x2c, 0x48, 0x0a, 0x12, 0xfd, 0xd6,
    0x5c, 0x97, 0xc1, 0x78, 0xa2, 0xda, 0x9f, 0x47, 0x5a, 0x57, 0x83, 0xad, 0x7c, 0x71, 0x4d, 0x3a,
    0xa2, 0x6b, 0xea, 0xe7, 0x28, 0x2e, 0x58, 0xb0, 0xd1, 0x57, 0x7d, 0xbb, 0x04, 0xb9, 0x9e, 0xcd,
    0x82, 0xb4, 0xa6, 0xb0, 0xf7, 0x3f, 0xee, 0xea, 0xc0, 0x4a, 0x7c, 0x31, 0x35, 0x66, 0xc6, 0x56,
    0xe4, 0xac, 0x29, 0x52, 0xe6, 0x3e, 0x69, 0x47, 0x8e, 0xc5, 0xac, 0x91, 0x9d, 0xca, 0xea, 0x4d,
    0x2a, 0xa2, 0xf3, 0x2b, 0xee, 0xe1, 0xa2, 0x4e, 0x64, 0x07, 0x18, 0x6c, 0x74, 0xcb, 0x1d, 0x4d,
    0x92, 0xdd, 0xe2, 0xd5, 0x51, 0x8d, 0x77, 0xf4, 0xe2, 0x2b, 0x15, 0x3b, 0x78, 0x85, 0x15, 0xff,
    0xc6, 0x2a, 0xec, 0x2c, 0x70, 0xe8, 0xb5, 0xf9, 0x96, 0x1e, 0x07, 0x79, 0x77, 0xb0, 0x0a, 0xa0,
    0x15, 0x45, 0xa7, 0x8d, 0xba, 0x5b, 0x1f, 0x17, 0xec, 0x95, 0x39, 0xa8, 0xec, 0x18, 0x2f, 0x9a,
    0x36, 0x6f, 0x00, 0x7e, 0x59, 0x6a, 0xc6, 0x9e, 0xc0, 0x5d, 0xf0, 0x03, 0x4e, 0x9b, 0x88, 0x20,
    0xc9, 0x75, 0xc4, 0xa4, 0x0b, 0xd1, 0xa6, 0x14, 0xf9, 0x8d, 0xe4, 0x34, 0xb9, 0xfc, 0x39, 0x23,
    0xc1, 0xf8, 0xfc, 0xf9, 0xd6, 0x40, 0xb6, 0xdb, 0x92, 0x29, 0xf9, 0x90, 0x42, 0x7c, 0xa9, 0x50,
    0xf6, 0x89, 0xda, 0xc0, 0x6e, 0x6e, 0x59, 0xc9, 0xe8, 0x83, 0x69, 0xbd, 0x88, 0x2c, 0x11, 0x98,
    0xd5, 0xe8, 0x21, 0x46, 0xd4, 0x48, 0x83, 0x24, 0x33, 0xee, 0xd9, 0x9c, 0x5a, 0xa7, 0xc7, 0xa9,
    0xd2, 0x24, 0x4c, 0x6c, 0x10, 0x59, 0x9e, 0x97, 0xd9, 0x4e, 0x7e, 0xd2, 0x28, 0x07, 0x2e, 0xac,
    0x32, 0x69, 0xb7, 0x18, 0xa7, 0x09, 0x17, 0x25, 0x4d, 0xc7, 0x4e, 0x76, 0x2d, 0x62, 0x49, 0x9d,
    0xf9, 0x2d, 0x95, 0xb4, 0x47, 0x61, 0x4a, 0x36, 0x71, 0x8b, 0xdf, 0x7b, 0xb5, 0x22, 0x1c, 0x54,
    0xf4, 0x74, 0x4b, 0xc3, 0x75, 0xee, 0x96, 0x35, 0xc2, 0x39, 0x9f, 0x38, 0x44, 0xb9, 0xfa, 0x33,
    0xe3, 0xc1, 0x73, 0x57, 0x99, 0xb2, 0xeb, 0xf5, 0x4c, 0x0f, 0x8c, 0x9f, 0x5d, 0x75, 0xc8, 0x3d,
    0xee, 0x0e, 0xff, 0xee, 0xfd, 0xe7, 0x59, 0xff, 0x17, 0x89, 0x71, 0xc1, 0x7a, 0x6d, 0x87, 0x0c,
    0xbd, 0x48, 0x11, 0x45, 0x98, 0x74, 0xb2, 0x06, 0x74, 0x65, 0x3e, 0x1b, 0xd1, 0x0e, 0x98, 0x71,
];

/// Exact RSA public exponent `e` (65537).
pub const MOZILLA_PINNED_E: [u8; 3] = [0x01, 0x00, 0x01];

#[derive(Debug, Clone)]
pub struct VerifiedPgpInfo {
    pub primary_fingerprint: String,
    pub signing_fingerprint: String,
    pub used_subkey: bool,
    pub hash_algo: u8,
    pub sig_created_unix: u64,
}

#[derive(Debug, Clone)]
struct ParsedPacket {
    tag: u8,
    body: Vec<u8>,
}

#[derive(Debug, Clone)]
struct ParsedKey {
    body: Vec<u8>,
    created_unix: u64,
    n_bytes: Vec<u8>,
    e_bytes: Vec<u8>,
    rsa: RsaPublicKey,
    fingerprint: [u8; 20],
    key_id: [u8; 8],
}

#[derive(Debug, Clone)]
struct ParsedSig<'a> {
    sig_type: u8,
    hash_algo: u8,
    sig_data_prefix: &'a [u8],
    sig_created_unix: Option<u64>,
    sig_expires_delta: u64,
    key_expires_delta: u64,
    key_flags: Option<u8>,
    issuer_key_id: Option<[u8; 8]>,
    issuer_fp: Option<[u8; 20]>,
    hash_left16: [u8; 2],
    sig_mpi: Vec<u8>,
}

fn crc24_openpgp(data: &[u8]) -> u32 {
    const INIT: u32 = 0x00B7_04CE;
    const POLY: u32 = 0x0186_4CFB;
    let mut crc = INIT;
    for &b in data {
        crc ^= (b as u32) << 16;
        for _ in 0..8 {
            crc <<= 1;
            if (crc & 0x0100_0000) != 0 {
                crc ^= POLY;
            }
        }
    }
    crc & 0x00FF_FFFF
}

/// Decodes an ASCII-armored OpenPGP block and validates its CRC24 checksum if present.
pub fn decode_ascii_armor(armor: &str, expected_label: &str) -> Result<Vec<u8>, String> {
    let begin_marker = format!("-----BEGIN PGP {expected_label}-----");
    let end_marker = format!("-----END PGP {expected_label}-----");
    let lines: Vec<&str> = armor.lines().map(|l| l.trim_end_matches('\r')).collect();
    let Some(begin_idx) = lines.iter().position(|l| l.trim() == begin_marker) else {
        return Err(format!("Missing PGP armor header: {begin_marker}"));
    };
    let mut idx = begin_idx + 1;
    // Skip RFC 4880 armor headers until the blank line.
    while idx < lines.len() && !lines[idx].trim().is_empty() {
        idx += 1;
    }
    if idx < lines.len() && lines[idx].trim().is_empty() {
        idx += 1;
    }
    let mut b64 = String::new();
    let mut crc_b64: Option<&str> = None;
    let mut found_end = false;
    while idx < lines.len() {
        let line = lines[idx].trim();
        idx += 1;
        if line == end_marker {
            found_end = true;
            break;
        }
        if let Some(crc_part) = line.strip_prefix('=') {
            crc_b64 = Some(crc_part);
            continue;
        }
        if !line.is_empty() {
            b64.push_str(line);
        }
    }
    if !found_end {
        return Err(format!("Missing PGP armor footer: {end_marker}"));
    }
    let decoded = B64
        .decode(b64.as_bytes())
        .map_err(|e| format!("Invalid base64 in PGP armor: {e}"))?;
    if let Some(crc_str) = crc_b64 {
        let crc_bytes = B64
            .decode(crc_str.as_bytes())
            .map_err(|e| format!("Invalid CRC24 base64 in PGP armor: {e}"))?;
        if crc_bytes.len() != 3 {
            return Err("Invalid CRC24 length in PGP armor".to_string());
        }
        let expected_crc =
            ((crc_bytes[0] as u32) << 16) | ((crc_bytes[1] as u32) << 8) | (crc_bytes[2] as u32);
        let actual_crc = crc24_openpgp(&decoded);
        if actual_crc != expected_crc {
            return Err("PGP armor CRC24 checksum mismatch".to_string());
        }
    }
    Ok(decoded)
}

fn read_new_body_len(buf: &[u8], pos: &mut usize) -> Result<(usize, bool), String> {
    let first = *buf.get(*pos).ok_or("Truncated PGP new-format packet length")?;
    *pos += 1;
    if first < 192 {
        Ok((first as usize, false))
    } else if first < 224 {
        let second = *buf.get(*pos).ok_or("Truncated PGP 2-octet packet length")?;
        *pos += 1;
        Ok(((((first as usize) - 192) << 8) + (second as usize) + 192, false))
    } else if first == 255 {
        let slice = buf
            .get(*pos..*pos + 4)
            .ok_or("Truncated PGP 5-octet packet length")?;
        *pos += 4;
        let len = u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]) as usize;
        Ok((len, false))
    } else {
        let shift = (first & 0x1f) as u32;
        if shift >= 31 {
            return Err("PGP partial body length overflow".to_string());
        }
        Ok((1usize << shift, true))
    }
}

fn parse_packets(data: &[u8]) -> Result<Vec<ParsedPacket>, String> {
    let mut pos = 0usize;
    let mut out = Vec::new();
    while pos < data.len() {
        let ptag = data[pos];
        pos += 1;
        if (ptag & 0x80) == 0 {
            return Err("Invalid PGP packet tag (bit 7 must be 1)".to_string());
        }
        let (tag, body) = if (ptag & 0x40) != 0 {
            let tag = ptag & 0x3f;
            let (mut chunk_len, mut partial) = read_new_body_len(data, &mut pos)?;
            let mut body = Vec::new();
            loop {
                let end = pos
                    .checked_add(chunk_len)
                    .ok_or("PGP packet length overflow")?;
                let slice = data.get(pos..end).ok_or("Truncated PGP packet body")?;
                body.extend_from_slice(slice);
                pos = end;
                if !partial {
                    break;
                }
                let next = read_new_body_len(data, &mut pos)?;
                chunk_len = next.0;
                partial = next.1;
            }
            (tag, body)
        } else {
            let tag = (ptag >> 2) & 0x0f;
            let len_type = ptag & 0x03;
            let plen = match len_type {
                0 => {
                    let v = *data.get(pos).ok_or("Truncated PGP old-format 1-byte length")?;
                    pos += 1;
                    v as usize
                }
                1 => {
                    let s = data
                        .get(pos..pos + 2)
                        .ok_or("Truncated PGP old-format 2-byte length")?;
                    pos += 2;
                    u16::from_be_bytes([s[0], s[1]]) as usize
                }
                2 => {
                    let s = data
                        .get(pos..pos + 4)
                        .ok_or("Truncated PGP old-format 4-byte length")?;
                    pos += 4;
                    u32::from_be_bytes([s[0], s[1], s[2], s[3]]) as usize
                }
                _ => data.len() - pos,
            };
            let end = pos.checked_add(plen).ok_or("PGP packet length overflow")?;
            let slice = data.get(pos..end).ok_or("Truncated PGP packet body")?;
            pos = end;
            (tag, slice.to_vec())
        };
        out.push(ParsedPacket { tag, body });
    }
    Ok(out)
}

fn read_mpi(buf: &[u8], pos: &mut usize) -> Result<Vec<u8>, String> {
    let hdr = buf.get(*pos..*pos + 2).ok_or("Truncated PGP MPI header")?;
    *pos += 2;
    let bits = u16::from_be_bytes([hdr[0], hdr[1]]) as usize;
    let nbytes = bits.div_ceil(8);
    let end = pos.checked_add(nbytes).ok_or("PGP MPI length overflow")?;
    let val = buf.get(*pos..end).ok_or("Truncated PGP MPI body")?;
    *pos = end;
    Ok(val.to_vec())
}

fn compute_v4_fingerprint(body: &[u8]) -> Result<[u8; 20], String> {
    if body.len() > u16::MAX as usize {
        return Err("PGP key packet exceeds u16 length".to_string());
    }
    let mut h = Sha1::new();
    h.update([0x99]);
    h.update((body.len() as u16).to_be_bytes());
    h.update(body);
    let digest = h.finalize();
    let mut fp = [0u8; 20];
    fp.copy_from_slice(&digest);
    Ok(fp)
}

fn parse_v4_rsa_key(body: &[u8]) -> Result<ParsedKey, String> {
    if body.len() < 8 {
        return Err("Truncated PGP public key packet".to_string());
    }
    let version = body[0];
    if version != 4 {
        return Err(format!("Unsupported PGP key version: {version}"));
    }
    let created_unix = u32::from_be_bytes([body[1], body[2], body[3], body[4]]) as u64;
    let algo = body[5];
    if !matches!(algo, 1 | 2 | 3) {
        return Err(format!("Unsupported PGP public key algorithm: {algo}"));
    }
    let mut pos = 6usize;
    let n_bytes = read_mpi(body, &mut pos)?;
    let e_bytes = read_mpi(body, &mut pos)?;
    let n = BigUint::from_bytes_be(&n_bytes);
    let e = BigUint::from_bytes_be(&e_bytes);
    let rsa = RsaPublicKey::new(n, e).map_err(|err| format!("Invalid RSA public key: {err}"))?;
    let fingerprint = compute_v4_fingerprint(body)?;
    let mut key_id = [0u8; 8];
    key_id.copy_from_slice(&fingerprint[12..20]);
    Ok(ParsedKey {
        body: body.to_vec(),
        created_unix,
        n_bytes,
        e_bytes,
        rsa,
        fingerprint,
        key_id,
    })
}

fn parse_subpackets(
    buf: &[u8],
    is_hashed: bool,
    sig_created: &mut Option<u64>,
    sig_expires_delta: &mut u64,
    key_expires_delta: &mut u64,
    key_flags: &mut Option<u8>,
    issuer_key_id: &mut Option<[u8; 8]>,
    issuer_fp: &mut Option<[u8; 20]>,
) -> Result<(), String> {
    let mut pos = 0usize;
    while pos < buf.len() {
        let l0 = buf[pos];
        pos += 1;
        let slen = if l0 < 192 {
            l0 as usize
        } else if l0 < 255 {
            let l1 = *buf.get(pos).ok_or("Truncated PGP subpacket length")?;
            pos += 1;
            (((l0 as usize) - 192) << 8) + (l1 as usize) + 192
        } else {
            let s = buf
                .get(pos..pos + 4)
                .ok_or("Truncated PGP 5-byte subpacket length")?;
            pos += 4;
            u32::from_be_bytes([s[0], s[1], s[2], s[3]]) as usize
        };
        if slen == 0 {
            return Err("Empty PGP signature subpacket".to_string());
        }
        let end = pos
            .checked_add(slen)
            .ok_or("PGP subpacket length overflow")?;
        let raw = buf.get(pos..end).ok_or("Truncated PGP subpacket body")?;
        pos = end;
        let stype = raw[0] & 0x7f;
        let sdata = &raw[1..];
        // Security-critical subpackets are honored ONLY from the hashed area.
        match stype {
            2 if is_hashed && sdata.len() == 4 => {
                *sig_created = Some(u32::from_be_bytes([sdata[0], sdata[1], sdata[2], sdata[3]]) as u64);
            }
            3 if is_hashed && sdata.len() == 4 => {
                *sig_expires_delta =
                    u32::from_be_bytes([sdata[0], sdata[1], sdata[2], sdata[3]]) as u64;
            }
            9 if is_hashed && sdata.len() == 4 => {
                *key_expires_delta =
                    u32::from_be_bytes([sdata[0], sdata[1], sdata[2], sdata[3]]) as u64;
            }
            27 if is_hashed && !sdata.is_empty() => {
                *key_flags = Some(sdata[0]);
            }
            16 if sdata.len() == 8 => {
                let mut id = [0u8; 8];
                id.copy_from_slice(sdata);
                *issuer_key_id = Some(id);
            }
            33 if sdata.len() == 21 && sdata[0] == 4 => {
                let mut fp = [0u8; 20];
                fp.copy_from_slice(&sdata[1..21]);
                *issuer_fp = Some(fp);
            }
            _ => {}
        }
    }
    Ok(())
}

fn parse_v4_sig(body: &[u8]) -> Result<ParsedSig<'_>, String> {
    if body.len() < 10 {
        return Err("Truncated PGP signature packet".to_string());
    }
    let version = body[0];
    if version != 4 {
        return Err(format!("Unsupported PGP signature version: {version}"));
    }
    let sig_type = body[1];
    let pub_algo = body[2];
    if !matches!(pub_algo, 1 | 3) {
        return Err(format!("Unsupported PGP signature algorithm: {pub_algo}"));
    }
    let hash_algo = body[3];
    if !matches!(hash_algo, 8 | 9 | 10) {
        return Err(format!(
            "Unsupported or weak PGP hash algorithm: {hash_algo}"
        ));
    }
    let hashed_len = u16::from_be_bytes([body[4], body[5]]) as usize;
    let hashed_end = 6usize
        .checked_add(hashed_len)
        .ok_or("PGP hashed subpacket length overflow")?;
    let hashed_sub = body
        .get(6..hashed_end)
        .ok_or("Truncated PGP hashed subpackets")?;
    let unhashed_hdr = body
        .get(hashed_end..hashed_end + 2)
        .ok_or("Truncated PGP unhashed subpacket length")?;
    let unhashed_len = u16::from_be_bytes([unhashed_hdr[0], unhashed_hdr[1]]) as usize;
    let unhashed_start = hashed_end + 2;
    let unhashed_end = unhashed_start
        .checked_add(unhashed_len)
        .ok_or("PGP unhashed subpacket length overflow")?;
    let unhashed_sub = body
        .get(unhashed_start..unhashed_end)
        .ok_or("Truncated PGP unhashed subpackets")?;
    let l16 = body
        .get(unhashed_end..unhashed_end + 2)
        .ok_or("Truncated PGP hash prefix")?;
    let mut pos = unhashed_end + 2;
    let sig_mpi = read_mpi(body, &mut pos)?;

    let mut sig_created_unix = None;
    let mut sig_expires_delta = 0u64;
    let mut key_expires_delta = 0u64;
    let mut key_flags = None;
    let mut issuer_key_id = None;
    let mut issuer_fp = None;
    parse_subpackets(
        hashed_sub,
        true,
        &mut sig_created_unix,
        &mut sig_expires_delta,
        &mut key_expires_delta,
        &mut key_flags,
        &mut issuer_key_id,
        &mut issuer_fp,
    )?;
    parse_subpackets(
        unhashed_sub,
        false,
        &mut sig_created_unix,
        &mut sig_expires_delta,
        &mut key_expires_delta,
        &mut key_flags,
        &mut issuer_key_id,
        &mut issuer_fp,
    )?;

    Ok(ParsedSig {
        sig_type,
        hash_algo,
        sig_data_prefix: &body[..hashed_end],
        sig_created_unix,
        sig_expires_delta,
        key_expires_delta,
        key_flags,
        issuer_key_id,
        issuer_fp,
        hash_left16: [l16[0], l16[1]],
        sig_mpi,
    })
}

fn canonicalize_text_for_sig(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() + 64);
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\r' {
            out.push(b'\r');
            out.push(b'\n');
            if bytes.get(i + 1) == Some(&b'\n') {
                i += 2;
            } else {
                i += 1;
            }
        } else if b == b'\n' {
            out.push(b'\r');
            out.push(b'\n');
            i += 1;
        } else {
            out.push(b);
            i += 1;
        }
    }
    out
}

fn compute_sig_digest(hash_algo: u8, chunks: &[&[u8]], sig_prefix: &[u8]) -> Result<Vec<u8>, String> {
    let prefix_len = (sig_prefix.len() as u32).to_be_bytes();
    let trailer = [0x04, 0xFF, prefix_len[0], prefix_len[1], prefix_len[2], prefix_len[3]];
    match hash_algo {
        8 => {
            let mut h = Sha256::new();
            for c in chunks {
                h.update(c);
            }
            h.update(sig_prefix);
            h.update(trailer);
            Ok(h.finalize().to_vec())
        }
        9 => {
            let mut h = Sha384::new();
            for c in chunks {
                h.update(c);
            }
            h.update(sig_prefix);
            h.update(trailer);
            Ok(h.finalize().to_vec())
        }
        10 => {
            let mut h = Sha512::new();
            for c in chunks {
                h.update(c);
            }
            h.update(sig_prefix);
            h.update(trailer);
            Ok(h.finalize().to_vec())
        }
        _ => Err(format!("Unsupported PGP hash algorithm: {hash_algo}")),
    }
}

fn verify_rsa_sig_over_chunks(
    key: &ParsedKey,
    sig: &ParsedSig<'_>,
    chunks: &[&[u8]],
) -> Result<(), String> {
    let digest = compute_sig_digest(sig.hash_algo, chunks, sig.sig_data_prefix)?;
    if digest.len() < 2 || digest[0] != sig.hash_left16[0] || digest[1] != sig.hash_left16[1] {
        return Err("PGP signature hash prefix mismatch".to_string());
    }
    let mod_len = key.rsa.size();
    if sig.sig_mpi.len() > mod_len {
        return Err("PGP signature MPI exceeds modulus size".to_string());
    }
    let mut padded = vec![0u8; mod_len];
    padded[mod_len - sig.sig_mpi.len()..].copy_from_slice(&sig.sig_mpi);
    let scheme = match sig.hash_algo {
        8 => Pkcs1v15Sign::new::<Sha256>(),
        9 => Pkcs1v15Sign::new::<Sha384>(),
        10 => Pkcs1v15Sign::new::<Sha512>(),
        _ => return Err(format!("Unsupported PGP hash algorithm: {}", sig.hash_algo)),
    };
    key.rsa
        .verify(scheme, &digest, &padded)
        .map_err(|_| "PGP RSA signature verification failed".to_string())
}

fn verify_primary_revocation_sig(primary: &ParsedKey, sig: &ParsedSig<'_>) -> bool {
    let len_be = (primary.body.len() as u16).to_be_bytes();
    let hdr = [0x99, len_be[0], len_be[1]];
    verify_rsa_sig_over_chunks(primary, sig, &[&hdr, &primary.body]).is_ok()
}

fn verify_subkey_sig(primary: &ParsedKey, subkey: &ParsedKey, sig: &ParsedSig<'_>) -> bool {
    let p_len = (primary.body.len() as u16).to_be_bytes();
    let p_hdr = [0x99, p_len[0], p_len[1]];
    let s_len = (subkey.body.len() as u16).to_be_bytes();
    let s_hdr = [0x99, s_len[0], s_len[1]];
    verify_rsa_sig_over_chunks(primary, sig, &[&p_hdr, &primary.body, &s_hdr, &subkey.body]).is_ok()
}

fn verify_primary_self_sig(primary: &ParsedKey, uid_body: &[u8], sig: &ParsedSig<'_>) -> bool {
    let p_len = (primary.body.len() as u16).to_be_bytes();
    let p_hdr = [0x99, p_len[0], p_len[1]];
    let u_len = (uid_body.len() as u32).to_be_bytes();
    let u_hdr = [0xB4, u_len[0], u_len[1], u_len[2], u_len[3]];
    verify_rsa_sig_over_chunks(primary, sig, &[&p_hdr, &primary.body, &u_hdr, uid_body]).is_ok()
}

fn hex_upper(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02X}"));
    }
    s
}

fn decode_fp_hex(fp_hex: &str) -> Result<[u8; 20], String> {
    let clean: String = fp_hex
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if clean.len() != 40 {
        return Err("Pinned PGP fingerprint must be 40 hex chars".to_string());
    }
    let mut out = [0u8; 20];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&clean[i * 2..i * 2 + 2], 16)
            .map_err(|_| "Invalid hex in pinned PGP fingerprint".to_string())?;
    }
    Ok(out)
}

fn is_expired(created: u64, delta: u64, now_unix: u64) -> bool {
    delta > 0 && now_unix >= created.saturating_add(delta)
}

fn trim_leading_zeros(b: &[u8]) -> &[u8] {
    let mut i = 0;
    while i < b.len() && b[i] == 0 {
        i += 1;
    }
    &b[i..]
}

/// Verifies `SHA256SUMS` against `SHA256SUMS.asc` and Mozilla's PGP `KEY`,
/// anchored to `MOZILLA_PINNED_FINGERPRINT` and the exact pinned RSA-4096 `(n, e)`.
pub fn verify_sha256sums_signature(
    key_armor: &str,
    sig_armor: &str,
    sums_bytes: &[u8],
    now_unix: u64,
) -> Result<VerifiedPgpInfo, String> {
    verify_sha256sums_signature_with_pin_and_ne(
        MOZILLA_PINNED_FINGERPRINT,
        Some((&MOZILLA_PINNED_N, &MOZILLA_PINNED_E)),
        key_armor,
        sig_armor,
        sums_bytes,
        now_unix,
    )
}

/// Verifies `SHA256SUMS` against `SHA256SUMS.asc` using a custom pinned primary fingerprint.
/// Exposed for unit testing rotated subkeys, expired subkeys, wrong primary keys, and tampering.
pub fn verify_sha256sums_signature_with_pin(
    pinned_fp: &str,
    key_armor: &str,
    sig_armor: &str,
    sums_bytes: &[u8],
    now_unix: u64,
) -> Result<VerifiedPgpInfo, String> {
    verify_sha256sums_signature_with_pin_and_ne(
        pinned_fp,
        None,
        key_armor,
        sig_armor,
        sums_bytes,
        now_unix,
    )
}

fn verify_sha256sums_signature_with_pin_and_ne(
    pinned_fp_hex: &str,
    pinned_ne: Option<(&[u8], &[u8])>,
    key_armor: &str,
    sig_armor: &str,
    sums_bytes: &[u8],
    now_unix: u64,
) -> Result<VerifiedPgpInfo, String> {
    let expected_fp = decode_fp_hex(pinned_fp_hex)?;
    let key_bytes = decode_ascii_armor(key_armor, "PUBLIC KEY BLOCK")?;
    let sig_bytes = decode_ascii_armor(sig_armor, "SIGNATURE")?;
    let key_pkts = parse_packets(&key_bytes)?;
    let sig_pkts = parse_packets(&sig_bytes)?;

    let primary_pkt = key_pkts
        .first()
        .filter(|p| p.tag == 6)
        .ok_or("PGP KEY block does not start with a primary key packet (tag 6)")?;
    let primary = parse_v4_rsa_key(&primary_pkt.body)?;

    if primary.fingerprint != expected_fp {
        return Err(format!(
            "PGP primary key fingerprint mismatch: got {}, expected {}",
            hex_upper(&primary.fingerprint),
            hex_upper(&expected_fp)
        ));
    }
    if let Some((pin_n, pin_e)) = pinned_ne {
        if trim_leading_zeros(&primary.n_bytes) != trim_leading_zeros(pin_n)
            || trim_leading_zeros(&primary.e_bytes) != trim_leading_zeros(pin_e)
        {
            return Err("PGP primary key RSA modulus/exponent does not match pinned Mozilla key".to_string());
        }
    }

    // Walk primary key packets (until first tag 14 subkey).
    let mut primary_revoked = false;
    let mut primary_can_sign = false;
    let mut primary_expired = false;
    let mut current_uid: Option<&[u8]> = None;
    let mut newest_primary_self_ts = 0u64;
    let mut first_subkey_idx = key_pkts.len();

    for (i, pkt) in key_pkts.iter().enumerate().skip(1) {
        if pkt.tag == 14 {
            first_subkey_idx = i;
            break;
        }
        if pkt.tag == 13 {
            current_uid = Some(&pkt.body);
            continue;
        }
        if pkt.tag == 2
            && let Ok(sig) = parse_v4_sig(&pkt.body)
        {
            if sig.sig_type == 0x20 && verify_primary_revocation_sig(&primary, &sig) {
                primary_revoked = true;
            } else if matches!(sig.sig_type, 0x10..=0x13)
                && let Some(uid) = current_uid
                && verify_primary_self_sig(&primary, uid, &sig)
                && let Some(created) = sig.sig_created_unix
                && created >= newest_primary_self_ts
            {
                newest_primary_self_ts = created;
                primary_expired = is_expired(primary.created_unix, sig.key_expires_delta, now_unix)
                    || is_expired(created, sig.sig_expires_delta, now_unix);
                primary_can_sign = sig.key_flags.is_some_and(|f| (f & 0x02) != 0);
            }
        }
    }
    if primary_revoked {
        return Err("PGP primary key is revoked (0x20)".to_string());
    }
    if primary_expired {
        return Err("PGP primary key has expired".to_string());
    }

    // Collect valid, unrevoked, unexpired signing subkeys signed by the pinned primary key.
    // Any newly rotated subkey validly signed by the pinned primary key is accepted.
    let mut valid_subkeys: Vec<ParsedKey> = Vec::new();
    let mut i = first_subkey_idx;
    while i < key_pkts.len() {
        if key_pkts[i].tag != 14 {
            i += 1;
            continue;
        }
        let sub_res = parse_v4_rsa_key(&key_pkts[i].body);
        i += 1;
        let mut sub_sigs = Vec::new();
        while i < key_pkts.len() && key_pkts[i].tag != 14 {
            if key_pkts[i].tag == 2 {
                sub_sigs.push(&key_pkts[i].body);
            }
            i += 1;
        }
        let Ok(subkey) = sub_res else {
            continue;
        };
        let mut revoked = false;
        let mut newest_binding: Option<(u64, u64, u64, Option<u8>)> = None;
        for sig_body in sub_sigs {
            let Ok(sig) = parse_v4_sig(sig_body) else {
                continue;
            };
            if sig.sig_type == 0x28 {
                if verify_subkey_sig(&primary, &subkey, &sig) {
                    revoked = true;
                    break;
                }
            } else if sig.sig_type == 0x18
                && verify_subkey_sig(&primary, &subkey, &sig)
                && let Some(created) = sig.sig_created_unix
            {
                let replace = newest_binding.is_none_or(|(prev_c, _, _, _)| created >= prev_c);
                if replace {
                    newest_binding = Some((
                        created,
                        sig.sig_expires_delta,
                        sig.key_expires_delta,
                        sig.key_flags,
                    ));
                }
            }
        }
        if revoked {
            continue;
        }
        if let Some((sig_created, sig_exp, key_exp, key_flags)) = newest_binding {
            let has_sign_flag = key_flags.is_some_and(|f| (f & 0x02) != 0);
            let expired = is_expired(subkey.created_unix, key_exp, now_unix)
                || is_expired(sig_created, sig_exp, now_unix);
            if has_sign_flag && !expired {
                valid_subkeys.push(subkey);
            }
        }
    }

    // Parse detached signature packet for SHA256SUMS.
    let detached_pkt = sig_pkts
        .iter()
        .find(|p| p.tag == 2)
        .ok_or("Detached PGP signature does not contain a signature packet (tag 2)")?;
    let detached = parse_v4_sig(&detached_pkt.body)?;
    if !matches!(detached.sig_type, 0x00 | 0x01) {
        return Err(format!(
            "Unsupported detached PGP signature type: 0x{:02x}",
            detached.sig_type
        ));
    }
    let sig_created = detached
        .sig_created_unix
        .ok_or("Detached PGP signature missing creation timestamp")?;
    if is_expired(sig_created, detached.sig_expires_delta, now_unix) {
        return Err("Detached PGP signature has expired".to_string());
    }

    let canon_text;
    let doc_slice: &[u8] = if detached.sig_type == 0x01 {
        canon_text = canonicalize_text_for_sig(sums_bytes);
        &canon_text
    } else {
        sums_bytes
    };

    let matches_issuer = |k: &ParsedKey| -> bool {
        if let Some(fp) = detached.issuer_fp {
            return k.fingerprint == fp;
        }
        if let Some(kid) = detached.issuer_key_id {
            return k.key_id == kid;
        }
        true
    };

    for sub in &valid_subkeys {
        if matches_issuer(sub) && verify_rsa_sig_over_chunks(sub, &detached, &[doc_slice]).is_ok() {
            return Ok(VerifiedPgpInfo {
                primary_fingerprint: hex_upper(&primary.fingerprint),
                signing_fingerprint: hex_upper(&sub.fingerprint),
                used_subkey: true,
                hash_algo: detached.hash_algo,
                sig_created_unix: sig_created,
            });
        }
    }

    if primary_can_sign
        && !primary_expired
        && matches_issuer(&primary)
        && verify_rsa_sig_over_chunks(&primary, &detached, &[doc_slice]).is_ok()
    {
        return Ok(VerifiedPgpInfo {
            primary_fingerprint: hex_upper(&primary.fingerprint),
            signing_fingerprint: hex_upper(&primary.fingerprint),
            used_subkey: false,
            hash_algo: detached.hash_algo,
            sig_created_unix: sig_created,
        });
    }

    Err("No valid, unexpired, unrevoked Mozilla signing key verified SHA256SUMS.asc".to_string())
}

/// Looks up `rel_path` in a Mozilla `SHA256SUMS` file and returns its expected lowercase SHA-256 hex.
pub fn parse_sha256sums_entry(sums_text: &str, rel_path: &str) -> Option<String> {
    let want = rel_path.trim().trim_start_matches("./").replace('\\', "/");
    if want.is_empty() {
        return None;
    }
    for line in sums_text.lines() {
        let trimmed = line.trim_end_matches('\r');
        if trimmed.len() < 66 {
            continue;
        }
        let (hex_part, rest) = if let Some((h, r)) = trimmed.split_once("  ") {
            (h, r)
        } else if let Some((h, r)) = trimmed.split_once(" *") {
            (h, r)
        } else {
            continue;
        };
        if hex_part.len() != 64 || !hex_part.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let entry_path = rest.trim_start_matches("./").replace('\\', "/");
        if entry_path == want {
            return Some(hex_part.to_ascii_lowercase());
        }
    }
    None
}
