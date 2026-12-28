use std::io::{Read as _, Write as _};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use flate2::{
    Compression,
    read::{MultiGzDecoder, ZlibDecoder},
    write::{GzEncoder, ZlibEncoder},
};
use overtick_types::constants::RAW_MEMORY_MAX_BYTES;

/// Compresses `input` into official Screeps HTTP `"gz:<base64(gzip)>"` format (RFC 1952).
#[must_use]
pub fn encode_gz_base64(input: &[u8]) -> String {
    format!("gz:{}", STANDARD.encode(gzip(input)))
}

pub(crate) fn gzip(input: &[u8]) -> Vec<u8> {
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    let _ = enc.write_all(input);
    enc.finish().unwrap_or_default()
}

pub(crate) fn gunzip(input: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut out = Vec::new();
    MultiGzDecoder::new(input).read_to_end(&mut out)?;
    Ok(out)
}

/// Compresses `input` into official Screeps SockJS `"gz:<base64(zlib)>"` format (RFC 1950).
#[must_use]
pub fn encode_zlib_base64(input: &[u8]) -> String {
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    let _ = enc.write_all(input);
    let zl = enc.finish().unwrap_or_default();
    format!("gz:{}", STANDARD.encode(&zl))
}

/// Decodes official Screeps `"gz:<base64>"` payload (RFC 1952 gzip or RFC 1950 zlib), bounded by `RAW_MEMORY_MAX_BYTES`.
#[must_use]
pub fn decode_gz_base64(encoded: &str) -> Option<Vec<u8>> {
    let b64 = encoded.strip_prefix("gz:")?;
    let raw = STANDARD.decode(b64.trim()).ok()?;
    let limit = (RAW_MEMORY_MAX_BYTES as u64).saturating_add(1);
    let mut out = Vec::new();
    if MultiGzDecoder::new(raw.as_slice()).take(limit).read_to_end(&mut out).is_ok()
        && out.len() <= RAW_MEMORY_MAX_BYTES
    {
        return Some(out);
    }
    out.clear();
    ZlibDecoder::new(raw.as_slice()).take(limit).read_to_end(&mut out).ok()?;
    (out.len() <= RAW_MEMORY_MAX_BYTES).then_some(out)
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

        // Corrupt last byte (trailer CRC/ISIZE) -> must reject
        let mut raw = base64::Engine::decode(
            &base64::engine::general_purpose::STANDARD,
            encoded.strip_prefix("gz:").unwrap(),
        )
        .unwrap();
        let last = raw.len() - 1;
        raw[last] ^= 0xff;
        let bad = format!(
            "gz:{}",
            base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &raw)
        );
        assert_eq!(decode_gz_base64(&bad), None);
    }
}
