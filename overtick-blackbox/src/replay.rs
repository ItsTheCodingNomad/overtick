use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use bytes::Bytes;
use overtick_types::{RoomName, Terrain};
use overtick_wire::{
    ABI_MODULE, ChannelId, EXPORT_ALLOC, EXPORT_MEMORY, EXPORT_TICK, FN_CPU_USED, FN_FETCH_CHANNEL,
    FN_FLUSH_BATCH, FN_GET_TERRAIN, FN_HAS_TERMINAL_CONN, FN_HOST_EXT, FN_LOG,
    HOST_EXT_KEYFRAME_FLAG, HOST_EXT_RECORD_EMIT, HOST_EXT_TERMINAL_CONN,
    codec::Writer,
    frame::decode_segments,
    record::{
        KeyframeFlags, RecordPacket, combine_hash, decode_record_packet, fnv1a64,
        hash_batch_decisions,
    },
};
use wasmtime::{Caller, Engine, Linker, Module, Store as WasmStore, TypedFunc};

use crate::{
    BlackboxError,
    schema::{TickRow, find_keyframe_at_or_before, read_tick_rows},
    store::{list_tick_parquet_files, resolve_slice_start},
};

#[derive(Debug)]
pub struct ReplayReport {
    pub ticks: usize,
    pub mismatches: Vec<TickMismatch>,
}

#[derive(Debug)]
pub struct TickMismatch {
    pub tick: u32,
    pub expected_out: u64,
    pub actual_out: u64,
    pub expected_mem: u64,
    pub actual_mem: u64,
}

struct ReplayHost {
    channels: BTreeMap<ChannelId, Vec<u8>>,
    host_exts: BTreeMap<(i32, Vec<u8>), Vec<u8>>,
    terrains: BTreeMap<RoomName, Terrain>,
    terrain_dir: Option<PathBuf>,
    keyframe_flags: KeyframeFlags,
    last_written_mem: Vec<u8>,
    out_hash: u64,
    written_mem: Option<Vec<u8>>,
    refusals: Vec<Vec<u8>>,
    flush_idx: usize,
    logs: Vec<String>,
}

impl ReplayHost {
    fn reset_tick(&mut self, pkt: &RecordPacket) {
        self.channels.clear();
        for (ch, data) in &pkt.channels {
            self.channels.insert(*ch, data.clone());
        }
        if pkt.is_mem_elided() {
            self.channels.insert(ChannelId::RawMemory, self.last_written_mem.clone());
        }
        if pkt.is_keyframe() && !pkt.extra_segments.is_empty() {
            let mut merged = self
                .channels
                .get(&ChannelId::Segments)
                .and_then(|b| decode_segments(b).ok())
                .unwrap_or_default();
            for (id, data) in &pkt.extra_segments {
                if let Ok(text) = std::str::from_utf8(data) {
                    merged.insert(*id, text.to_owned());
                }
            }
            let mut seg_bytes = Vec::new();
            let mut w = Writer::new(&mut seg_bytes);
            w.u32(merged.len() as u32);
            for (id, text) in merged {
                w.u8(id);
                w.str(&text);
            }
            self.channels.insert(ChannelId::Segments, seg_bytes);
        }
        self.host_exts.clear();
        for (tag, inp, resp) in &pkt.host_exts {
            self.host_exts.insert((*tag, inp.clone()), resp.clone());
        }
        self.keyframe_flags =
            KeyframeFlags { keyframe: pkt.is_keyframe(), cold_start: pkt.is_cold_start() };
        self.out_hash = 0;
        self.written_mem = None;
        self.refusals = pkt.refusals.clone();
        self.flush_idx = 0;
        self.logs.clear();
    }

    fn load_terrain(&mut self, room: RoomName) -> Option<&Terrain> {
        if self.terrains.contains_key(&room) {
            return self.terrains.get(&room);
        }
        let dir = self.terrain_dir.as_ref()?;
        let path = dir.join(room.to_string());
        let text = std::fs::read_to_string(path).ok()?;
        let terrain = Terrain::from_screeps_str(text.trim()).ok()?;
        self.terrains.insert(room, terrain);
        self.terrains.get(&room)
    }
}

pub fn replay_parquet(
    wasm_path: &Path,
    input_path: &Path,
    terrain_dir: Option<&Path>,
    from: Option<u32>,
    to: Option<u32>,
) -> Result<ReplayReport, BlackboxError> {
    let rows = load_rows(input_path, from, to)?;
    let engine = Engine::default();
    let module = Module::from_file(&engine, wasm_path)
        .map_err(|e| BlackboxError::Msg(format!("wasm load: {e}")))?;

    let mut store = WasmStore::new(
        &engine,
        ReplayHost {
            channels: BTreeMap::new(),
            host_exts: BTreeMap::new(),
            terrains: BTreeMap::new(),
            terrain_dir: terrain_dir.map(Path::to_path_buf),
            keyframe_flags: KeyframeFlags::default(),
            last_written_mem: Vec::new(),
            out_hash: 0,
            written_mem: None,
            refusals: Vec::new(),
            flush_idx: 0,
            logs: Vec::new(),
        },
    );
    let linker = build_linker(&engine)?;
    let instance = linker
        .instantiate(&mut store, &module)
        .map_err(|e| BlackboxError::Msg(format!("wasm instantiate: {e}")))?;
    let mem = instance
        .get_memory(&mut store, EXPORT_MEMORY)
        .ok_or_else(|| BlackboxError::Msg("missing wasm memory export".into()))?;
    let alloc: TypedFunc<i32, i32> = instance
        .get_typed_func(&mut store, EXPORT_ALLOC)
        .map_err(|e| BlackboxError::Msg(format!("missing {EXPORT_ALLOC}: {e}")))?;
    let tick_fn: TypedFunc<(i32, i32), i32> = instance
        .get_typed_func(&mut store, EXPORT_TICK)
        .map_err(|e| BlackboxError::Msg(format!("missing {EXPORT_TICK}: {e}")))?;

    let mut report = ReplayReport { ticks: 0, mismatches: Vec::new() };
    for row in &rows {
        let pkt = decode_record_packet(&row.packet)?;
        store.data_mut().reset_tick(&pkt);
        let ptr = alloc
            .call(&mut store, pkt.tick_frame.len() as i32)
            .map_err(|e| BlackboxError::Msg(format!("alloc: {e}")))?;
        mem.write(&mut store, ptr as usize, &pkt.tick_frame)
            .map_err(|e| BlackboxError::Msg(format!("mem write: {e}")))?;
        let rc = tick_fn
            .call(&mut store, (ptr, pkt.tick_frame.len() as i32))
            .map_err(|e| BlackboxError::Msg(format!("tick {}: {e}", pkt.tick)))?;
        if rc != 0 {
            return Err(BlackboxError::Msg(format!("tick {} returned rc={rc}", pkt.tick)));
        }
        let host = store.data_mut();
        let mem_bytes = host
            .written_mem
            .as_deref()
            .or_else(|| host.channels.get(&ChannelId::RawMemory).map(Vec::as_slice))
            .unwrap_or(&[]);
        let actual_mem = fnv1a64(mem_bytes);
        if let Some(m) = host.written_mem.take() {
            host.last_written_mem = m;
        } else if pkt.is_keyframe()
            && let Some(m) = host.channels.get(&ChannelId::RawMemory)
        {
            host.last_written_mem = m.clone();
        }
        report.ticks += 1;
        if host.out_hash != pkt.out_hash || actual_mem != pkt.mem_hash {
            report.mismatches.push(TickMismatch {
                tick: pkt.tick,
                expected_out: pkt.out_hash,
                actual_out: host.out_hash,
                expected_mem: pkt.mem_hash,
                actual_mem,
            });
        }
    }
    Ok(report)
}

fn load_rows(
    path: &Path,
    from: Option<u32>,
    to: Option<u32>,
) -> Result<Vec<TickRow>, BlackboxError> {
    let hi = to.unwrap_or(u32::MAX);
    if path.is_file() {
        let raw = Bytes::from(std::fs::read(path)?);
        let lo = match from {
            Some(f) => find_keyframe_at_or_before(raw.clone(), f)?.unwrap_or(f),
            None => 0,
        };
        return read_tick_rows(raw, lo, hi);
    }
    let files = list_tick_parquet_files(path)?;
    let lo = match from {
        Some(f) => resolve_slice_start(&files, &[], f)?,
        None => 0,
    };
    let mut rows = Vec::new();
    for (p, f_lo, f_hi) in files {
        if f_hi < lo || f_lo > hi {
            continue;
        }
        let raw = std::fs::read(&p)?;
        rows.extend(read_tick_rows(Bytes::from(raw), lo, hi)?);
    }
    rows.sort_by_key(|r| r.meta.tick);
    rows.dedup_by_key(|r| r.meta.tick);
    Ok(rows)
}

fn build_linker(engine: &Engine) -> Result<Linker<ReplayHost>, BlackboxError> {
    let mut linker = Linker::new(engine);
    linker
        .func_wrap(ABI_MODULE, FN_GET_TERRAIN, host_get_terrain)
        .map_err(|e| BlackboxError::Msg(e.to_string()))?;
    linker
        .func_wrap(ABI_MODULE, FN_FETCH_CHANNEL, host_fetch_channel)
        .map_err(|e| BlackboxError::Msg(e.to_string()))?;
    linker
        .func_wrap(ABI_MODULE, FN_FLUSH_BATCH, host_flush_batch)
        .map_err(|e| BlackboxError::Msg(e.to_string()))?;
    linker
        .func_wrap(ABI_MODULE, FN_CPU_USED, |_: Caller<'_, ReplayHost>| 0.0_f64)
        .map_err(|e| BlackboxError::Msg(e.to_string()))?;
    linker
        .func_wrap(ABI_MODULE, FN_LOG, host_log)
        .map_err(|e| BlackboxError::Msg(e.to_string()))?;
    linker
        .func_wrap(ABI_MODULE, FN_HAS_TERMINAL_CONN, host_has_terminal_conn)
        .map_err(|e| BlackboxError::Msg(e.to_string()))?;
    linker
        .func_wrap(ABI_MODULE, FN_HOST_EXT, host_ext_call)
        .map_err(|e| BlackboxError::Msg(e.to_string()))?;
    Ok(linker)
}

fn host_has_terminal_conn(
    caller: Caller<'_, ReplayHost>,
    fx: i32,
    fy: i32,
    tx: i32,
    ty: i32,
) -> i32 {
    let mut inp = [0u8; 8];
    inp[0..2].copy_from_slice(&(fx as i16).to_le_bytes());
    inp[2..4].copy_from_slice(&(fy as i16).to_le_bytes());
    inp[4..6].copy_from_slice(&(tx as i16).to_le_bytes());
    inp[6..8].copy_from_slice(&(ty as i16).to_le_bytes());
    caller
        .data()
        .host_exts
        .get(&(HOST_EXT_TERMINAL_CONN, inp.to_vec()))
        .and_then(|b| b.first().copied())
        .map_or(1, i32::from)
}

fn host_get_terrain(mut caller: Caller<'_, ReplayHost>, wx: i32, wy: i32, out_ptr: i32) -> i32 {
    let room = RoomName { wx: wx as i16, wy: wy as i16 };
    let Some(bytes) = caller.data_mut().load_terrain(room).map(|t| *t.as_bytes()) else {
        return 0;
    };
    let Some(mem) = caller.get_export(EXPORT_MEMORY).and_then(wasmtime::Extern::into_memory) else {
        return 0;
    };
    i32::from(mem.write(&mut caller, out_ptr as usize, &bytes).is_ok())
}

fn host_fetch_channel(
    mut caller: Caller<'_, ReplayHost>,
    ch_id: i32,
    out_ptr: i32,
    out_cap: i32,
) -> i32 {
    let Some(ch) = ChannelId::from_i32(ch_id) else {
        return 0;
    };
    let bytes = caller.data().channels.get(&ch).cloned().unwrap_or_default();
    if bytes.len() > out_cap.max(0) as usize {
        return -(bytes.len() as i32);
    }
    let Some(mem) = caller.get_export(EXPORT_MEMORY).and_then(wasmtime::Extern::into_memory) else {
        return 0;
    };
    if mem.write(&mut caller, out_ptr as usize, &bytes).is_ok() { bytes.len() as i32 } else { 0 }
}

fn host_flush_batch(
    mut caller: Caller<'_, ReplayHost>,
    in_ptr: i32,
    in_len: i32,
    out_ptr: i32,
    out_cap: i32,
) -> i32 {
    let Some(mem) = caller.get_export(EXPORT_MEMORY).and_then(wasmtime::Extern::into_memory) else {
        return -1;
    };
    let mut batch_bytes = vec![0u8; in_len.max(0) as usize];
    if mem.read(&caller, in_ptr as usize, &mut batch_bytes).is_err() {
        return -1;
    }
    let data = caller.data_mut();
    if let Ok(batch) = overtick_wire::intent::decode_tick_batch(&batch_bytes) {
        data.out_hash = combine_hash(data.out_hash, hash_batch_decisions(&batch));
        if let Some(raw_mem) = batch.updated_raw_memory {
            data.written_mem = Some(raw_mem);
        }
    }
    let idx = data.flush_idx;
    data.flush_idx += 1;
    let refusals = data
        .refusals
        .get(idx)
        .filter(|r| !r.is_empty())
        .cloned()
        .unwrap_or_else(|| vec![0, 0, 0, 0]);
    if refusals.len() > out_cap.max(0) as usize {
        return -2;
    }
    if mem.write(&mut caller, out_ptr as usize, &refusals).is_ok() {
        refusals.len() as i32
    } else {
        -1
    }
}

fn host_log(mut caller: Caller<'_, ReplayHost>, ptr: i32, len: i32) {
    let Some(mem) = caller.get_export(EXPORT_MEMORY).and_then(wasmtime::Extern::into_memory) else {
        return;
    };
    let mut buf = vec![0u8; len.max(0) as usize];
    if mem.read(&caller, ptr as usize, &mut buf).is_ok()
        && let Ok(s) = String::from_utf8(buf)
    {
        caller.data_mut().logs.push(s);
    }
}

fn host_ext_call(
    mut caller: Caller<'_, ReplayHost>,
    tag: i32,
    ptr: i32,
    len: i32,
    out_ptr: i32,
    out_cap: i32,
) -> i32 {
    if tag == HOST_EXT_RECORD_EMIT {
        return 0;
    }
    let Some(mem) = caller.get_export(EXPORT_MEMORY).and_then(wasmtime::Extern::into_memory) else {
        return -1;
    };
    if tag == HOST_EXT_KEYFRAME_FLAG && out_cap >= 2 {
        let kf = caller.data().keyframe_flags;
        let _ = mem.write(
            &mut caller,
            out_ptr as usize,
            &[u8::from(kf.keyframe), u8::from(kf.cold_start)],
        );
        return 2;
    }
    let mut inp = vec![0u8; len.max(0) as usize];
    if len > 0 && mem.read(&caller, ptr as usize, &mut inp).is_err() {
        return -1;
    }
    let Some(bytes) = caller.data().host_exts.get(&(tag, inp)).cloned() else {
        return -1;
    };
    if bytes.len() > out_cap.max(0) as usize {
        return -(bytes.len() as i32);
    }
    if mem.write(&mut caller, out_ptr as usize, &bytes).is_ok() { bytes.len() as i32 } else { -1 }
}
