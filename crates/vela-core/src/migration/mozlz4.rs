use thiserror::Error;

const MAGIC: &[u8; 8] = b"mozLz40\0";

#[derive(Debug, Error)]
pub enum MozLz4Error {
    #[error("invalid mozLz40 header")]
    InvalidHeader,
    #[error("truncated mozLz40 input")]
    Truncated,
    #[error("corrupt lz4 block: {0}")]
    Corrupt(String),
}

/// Pure-Rust decoder for Mozilla's `mozLz40\0` wrapped raw LZ4 block format
/// used by `recovery.jsonlz4` and `search.json.mozlz4`.
pub fn decompress_mozlz4(data: &[u8]) -> Result<Vec<u8>, MozLz4Error> {
    if data.len() < 12 || &data[..8] != MAGIC {
        return Err(MozLz4Error::InvalidHeader);
    }
    let expected_len = u32::from_le_bytes([data[8], data[9], data[10], data[11]]) as usize;
    let src = &data[12..];
    let mut dst = Vec::with_capacity(expected_len.min(64 * 1024 * 1024));
    let mut i = 0usize;

    while i < src.len() {
        let token = src[i];
        i += 1;

        // Literal length
        let mut lit_len = (token >> 4) as usize;
        if lit_len == 15 {
            loop {
                if i >= src.len() {
                    return Err(MozLz4Error::Truncated);
                }
                let b = src[i];
                i += 1;
                lit_len += b as usize;
                if b != 255 {
                    break;
                }
            }
        }
        if i + lit_len > src.len() {
            return Err(MozLz4Error::Truncated);
        }
        dst.extend_from_slice(&src[i..i + lit_len]);
        i += lit_len;

        if i >= src.len() {
            break; // End of block
        }

        // Match offset (little-endian u16)
        if i + 2 > src.len() {
            return Err(MozLz4Error::Truncated);
        }
        let offset = u16::from_le_bytes([src[i], src[i + 1]]) as usize;
        i += 2;
        if offset == 0 || offset > dst.len() {
            return Err(MozLz4Error::Corrupt(format!("invalid offset {offset}")));
        }

        // Match length (minimum 4)
        let mut match_len = (token & 0x0F) as usize + 4;
        if (token & 0x0F) == 15 {
            loop {
                if i >= src.len() {
                    return Err(MozLz4Error::Truncated);
                }
                let b = src[i];
                i += 1;
                match_len += b as usize;
                if b != 255 {
                    break;
                }
            }
        }

        let start = dst.len() - offset;
        for j in 0..match_len {
            let b = dst[start + j];
            dst.push(b);
        }
    }

    if dst.len() != expected_len && expected_len > 0 {
        return Err(MozLz4Error::Corrupt(format!(
            "length mismatch: got {}, expected {}",
            dst.len(),
            expected_len
        )));
    }
    Ok(dst)
}

/// Simple valid `mozLz40\0` encoder (literals-only block) used for tests and fixtures.
pub fn compress_mozlz4_literal(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + 16 + payload.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    let mut lit_len = payload.len();
    if lit_len < 15 {
        out.push((lit_len as u8) << 4);
    } else {
        out.push(0xF0);
        lit_len -= 15;
        while lit_len >= 255 {
            out.push(255);
            lit_len -= 255;
        }
        out.push(lit_len as u8);
    }
    out.extend_from_slice(payload);
    out
}
