use std::{collections::BTreeMap, io::Read};

use base64::{Engine, engine::general_purpose::STANDARD};
use flate2::read::DeflateDecoder;
use overtick_wire::record::{VisualChunk, decode_record_packet, parse_visual_line};

use crate::{
    BlackboxError,
    schema::{TickRow, TickSummary, extract_obs_fields},
};

const MAX_PENDING_TICKS: usize = 16;

#[derive(Debug, Default)]
struct PendingTick {
    parts: u16,
    chunks: BTreeMap<u16, String>,
}

#[derive(Debug, Default)]
pub struct Reassembler {
    pending: BTreeMap<u32, PendingTick>,
}

impl Reassembler {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn feed_visual_text(
        &mut self,
        text: &str,
        ts_ms: i64,
    ) -> Result<Vec<TickRow>, BlackboxError> {
        let mut ready = Vec::new();
        for line in text.lines() {
            let Some(chunk) = parse_visual_line(line) else {
                continue;
            };
            if let Some(joined) = self.insert_chunk(chunk) {
                ready.push(decode_tick_row(&joined, ts_ms)?);
            }
        }
        self.prune_old();
        Ok(ready)
    }

    fn insert_chunk(&mut self, chunk: VisualChunk) -> Option<String> {
        if chunk.parts == 0 || chunk.part >= chunk.parts {
            return None;
        }
        if chunk.parts == 1 {
            return Some(chunk.payload);
        }
        let entry = self
            .pending
            .entry(chunk.tick)
            .or_insert_with(|| PendingTick { parts: chunk.parts, chunks: BTreeMap::new() });
        entry.parts = chunk.parts;
        entry.chunks.insert(chunk.part, chunk.payload);
        if entry.chunks.len() < usize::from(entry.parts) {
            return None;
        }
        let done = self.pending.remove(&chunk.tick)?;
        let mut joined = String::new();
        for (_, part) in done.chunks {
            joined.push_str(&part);
        }
        Some(joined)
    }

    fn prune_old(&mut self) {
        while self.pending.len() > MAX_PENDING_TICKS {
            if let Some(&oldest) = self.pending.keys().next() {
                self.pending.remove(&oldest);
            }
        }
    }
}

pub fn decode_tick_row(b64: &str, ts_ms: i64) -> Result<TickRow, BlackboxError> {
    let compressed =
        STANDARD.decode(b64.as_bytes()).map_err(|e| BlackboxError::Msg(format!("base64: {e}")))?;
    let mut raw = Vec::new();
    let mut dec = DeflateDecoder::new(compressed.as_slice());
    dec.read_to_end(&mut raw)?;
    let pkt = decode_record_packet(&raw)?;
    let (cpu, bucket, fault_count, refusal_count) = if pkt.obs_json.is_empty() {
        (None, None, 0, 0)
    } else {
        extract_obs_fields(&pkt.obs_json)
    };
    let is_keyframe = pkt.is_keyframe();
    let is_cold_start = pkt.is_cold_start();
    let obs_json = (!pkt.obs_json.is_empty()).then_some(pkt.obs_json);
    Ok(TickRow {
        meta: TickSummary {
            tick: pkt.tick,
            ts_ms,
            is_keyframe,
            is_cold_start,
            cpu,
            bucket,
            fault_count,
            refusal_count,
            out_hash: pkt.out_hash,
            mem_hash: pkt.mem_hash,
            obs_json,
        },
        packet: raw,
    })
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use flate2::{Compression, write::DeflateEncoder};
    use overtick_wire::record::{
        RECORD_FLAG_KEYFRAME, RecordPacket, encode_record_packet, format_visual_lines,
    };

    use super::*;

    #[test]
    fn reassembles_and_decodes_visual_packet() {
        let pkt = RecordPacket {
            tick: 777,
            flags: RECORD_FLAG_KEYFRAME,
            tick_frame: vec![9, 8, 7],
            channels: Vec::new(),
            host_exts: Vec::new(),
            extra_segments: Vec::new(),
            out_hash: 11,
            mem_hash: 22,
            refusals: Vec::new(),
            obs_json: r#"{"cpu":5.5,"bucket":9999,"faults":[{}],"refusals":[]}"#.into(),
        };
        let mut raw = Vec::new();
        encode_record_packet(&pkt, &mut raw);
        let mut enc = DeflateEncoder::new(Vec::new(), Compression::fast());
        enc.write_all(&raw).unwrap();
        let b64 = STANDARD.encode(enc.finish().unwrap());
        let visual = format_visual_lines(pkt.tick, pkt.flags, &b64);

        let mut r = Reassembler::new();
        let rows = r.feed_visual_text(&visual, 123_456).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].meta.tick, 777);
        assert!(rows[0].meta.is_keyframe);
        assert_eq!(rows[0].meta.cpu, Some(5.5));
        assert_eq!(rows[0].meta.bucket, Some(9999));
        assert_eq!(rows[0].meta.fault_count, 1);
    }
}
