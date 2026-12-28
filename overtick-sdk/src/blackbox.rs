use overtick_types::RoomName;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlackboxConfig {
    pub sink_room: RoomName,
    pub keyframe_every: u32,
    pub obs_json: String,
    pub keyframe_segments: Vec<(u8, Vec<u8>)>,
}

#[cfg(all(feature = "blackbox", target_arch = "wasm32"))]
pub(crate) mod capture {
    use std::io::Write;

    use base64::{Engine, engine::general_purpose::STANDARD};
    use flate2::{Compression, write::DeflateEncoder};
    use overtick_types::constants::ROOM_VISUAL_MAX_LENGTH;
    use overtick_wire::{
        ChannelId,
        codec::Writer,
        record::{
            HostExtRecord, KeyframeFlags, RecordPacket, combine_hash, encode_record_packet,
            fnv1a64, format_visual_lines, hash_batch_decisions,
        },
    };

    use super::BlackboxConfig;

    #[derive(Debug, Default)]
    pub(crate) struct CaptureState {
        pub active: bool,
        pub last_written_memory: Option<Vec<u8>>,
    }

    #[derive(Debug, Default)]
    pub(crate) struct TickCapture {
        pub channels: Vec<(ChannelId, Vec<u8>)>,
        pub host_exts: Vec<HostExtRecord>,
        pub out_hash: u64,
        pub written_mem: Option<Vec<u8>>,
        pub refusals: Vec<Vec<u8>>,
    }

    impl TickCapture {
        pub(crate) fn record_flush(
            &mut self,
            batch: &overtick_wire::TickBatch,
            refusal_bytes: &[u8],
        ) {
            self.out_hash = combine_hash(self.out_hash, hash_batch_decisions(batch));
            self.refusals.push(refusal_bytes.to_vec());
        }
    }

    #[must_use]
    pub(crate) fn encode_control_payload(keyframe_every: u32, request_next_kf: bool) -> Vec<u8> {
        let mut out = Vec::with_capacity(16);
        let mut w = Writer::new(&mut out);
        w.u32(keyframe_every);
        w.u8(u8::from(request_next_kf));
        w.str("");
        w.str("");
        out
    }

    /// `None` for a record over what one room's visuals hold.
    #[must_use]
    pub(crate) fn encode_emit_payload(
        cfg: BlackboxConfig,
        tick: u32,
        kf_flags: KeyframeFlags,
        tick_frame: &[u8],
        mut cap: TickCapture,
        raw_mem: &[u8],
        prev_written: Option<&[u8]>,
    ) -> Option<(Vec<u8>, Option<Vec<u8>>)> {
        let mut mem_elided = false;
        if !kf_flags.keyframe
            && let Some(prev) = prev_written
        {
            let before = cap.channels.len();
            cap.channels
                .retain(|(ch, data)| !(*ch == ChannelId::RawMemory && data.as_slice() == prev));
            mem_elided = cap.channels.len() < before;
        }
        let flags = kf_flags.to_flags_byte(mem_elided);
        let mem_bytes = cap.written_mem.as_deref().unwrap_or(raw_mem);
        let mem_hash = fnv1a64(mem_bytes);
        let next_written = cap.written_mem.or_else(|| kf_flags.keyframe.then(|| raw_mem.to_vec()));
        let pkt = RecordPacket {
            tick,
            flags,
            tick_frame: tick_frame.to_vec(),
            channels: cap.channels,
            host_exts: cap.host_exts,
            extra_segments: if kf_flags.keyframe { cfg.keyframe_segments } else { Vec::new() },
            out_hash: cap.out_hash,
            mem_hash,
            refusals: cap.refusals,
            obs_json: cfg.obs_json,
        };
        let mut raw_pkt = Vec::with_capacity(tick_frame.len() + 256);
        encode_record_packet(&pkt, &mut raw_pkt);
        let compressed = deflate_fast(&raw_pkt);
        let b64 = STANDARD.encode(compressed);
        let visual = format_visual_lines(tick, flags, &b64);
        if visual.len() > ROOM_VISUAL_MAX_LENGTH {
            return None;
        }
        let mut out = Vec::with_capacity(visual.len() + 32);
        let mut w = Writer::new(&mut out);
        w.u32(cfg.keyframe_every);
        w.u8(0);
        w.str(&cfg.sink_room.to_string());
        w.str(&visual);
        Some((out, next_written))
    }

    fn deflate_fast(data: &[u8]) -> Vec<u8> {
        let mut enc = DeflateEncoder::new(Vec::with_capacity(data.len() / 2), Compression::fast());
        let _ = enc.write_all(data);
        enc.finish().unwrap_or_default()
    }
}
