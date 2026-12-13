use base64::{Engine as _, engine::general_purpose::STANDARD};
use overtick_types::constants::RAW_MEMORY_MAX_BYTES;

/// Compresses `input` into official Screeps `"gz:<base64(gzip)>"` wire format (RFC 1952).
#[must_use]
pub fn encode_gz_base64(input: &[u8]) -> String {
    let deflate = miniz_oxide::deflate::compress_to_vec(input, 6);
    let mut gz = Vec::with_capacity(18 + deflate.len());
    gz.extend_from_slice(&[0x1f, 0x8b, 0x08, 0, 0, 0, 0, 0, 0, 0xff]);
    gz.extend_from_slice(&deflate);
    gz.extend_from_slice(&crc32_ieee(input).to_le_bytes());
    gz.extend_from_slice(&(input.len() as u32).to_le_bytes());
    format!("gz:{}", STANDARD.encode(&gz))
}

/// Decodes official Screeps `"gz:<base64(gzip)>"` payload back to raw bytes, bounded by `RAW_MEMORY_MAX_BYTES`.
#[must_use]
pub fn decode_gz_base64(encoded: &str) -> Option<Vec<u8>> {
    let b64 = encoded.strip_prefix("gz:")?;
    let gz = STANDARD.decode(b64.trim()).ok()?;
    let body_start = gzip_header_end(&gz)?;
    if gz.len() < body_start + 8 {
        return None;
    }
    let trailer = &gz[gz.len() - 8..];
    let expected_crc = u32::from_le_bytes(trailer[0..4].try_into().ok()?);
    let expected_size = u32::from_le_bytes(trailer[4..8].try_into().ok()?);
    if (expected_size as usize) > RAW_MEMORY_MAX_BYTES {
        return None;
    }
    let inflated = miniz_oxide::inflate::decompress_to_vec_with_limit(
        &gz[body_start..gz.len() - 8],
        RAW_MEMORY_MAX_BYTES,
    )
    .ok()?;
    if crc32_ieee(&inflated) != expected_crc || (inflated.len() as u32) != expected_size {
        return None;
    }
    Some(inflated)
}

fn gzip_header_end(gz: &[u8]) -> Option<usize> {
    if gz.len() < 18 || gz[0] != 0x1f || gz[1] != 0x8b || gz[2] != 0x08 {
        return None;
    }
    let flg = gz[3];
    let mut pos = 10usize;
    if (flg & 0x04) != 0 {
        let xlen = usize::from(u16::from_le_bytes([*gz.get(pos)?, *gz.get(pos + 1)?]));
        pos = pos.checked_add(2 + xlen)?;
    }
    if (flg & 0x08) != 0 {
        pos = skip_cstr(gz, pos)?;
    }
    if (flg & 0x10) != 0 {
        pos = skip_cstr(gz, pos)?;
    }
    if (flg & 0x02) != 0 {
        pos = pos.checked_add(2)?;
    }
    (pos < gz.len()).then_some(pos)
}

fn skip_cstr(buf: &[u8], start: usize) -> Option<usize> {
    let rel = buf.get(start..)?.iter().position(|&b| b == 0)?;
    Some(start + rel + 1)
}

fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffff_u32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::{decode_gz_base64, encode_gz_base64};

    #[test]
    fn gzip_base64_round_trips_and_rejects_corrupt_crc() {
        let sample = br#"{"creeps":{"harvester1":{"role":"miner"}},"ticks":12345}"#;
        let encoded = encode_gz_base64(sample);
        assert!(encoded.starts_with("gz:"));
        assert_eq!(decode_gz_base64(&encoded).as_deref(), Some(sample.as_slice()));
        assert_eq!(decode_gz_base64("not-gz"), None);
    }
}
