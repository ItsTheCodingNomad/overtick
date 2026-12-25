use std::{
    path::{Path, PathBuf},
    str::FromStr,
    sync::{Arc, Mutex, MutexGuard},
    time::{SystemTime, UNIX_EPOCH},
};

use bytes::Bytes;
use compio::{
    fs::{OpenOptions, create_dir_all, read, remove_file, rename, write},
    io::AsyncWriteAtExt,
};
use overtick_types::{RoomName, Terrain};
use overtick_wire::codec::{Reader, Writer};

use crate::{
    BlackboxError,
    schema::{
        ConsoleRow, QueryFilter, TickRow, TickSummary, encode_console_parquet,
        encode_ticks_parquet, find_keyframe_at_or_before, read_tick_rows, read_tick_summaries,
    },
};

const WAL_MAGIC: u32 = 0x4F54_574C;

#[derive(Debug, Clone)]
pub struct StoreConfig {
    pub dir: PathBuf,
    pub shard: String,
    pub flush_ticks: usize,
    pub max_days: u64,
    pub max_bytes: u64,
}

#[derive(Debug, Clone, Default)]
pub struct StoreStats {
    pub total_ticks: u64,
    pub buffered_ticks: usize,
    pub last_tick: Option<u32>,
    pub last_keyframe: Option<u32>,
    pub flushed_files: u64,
}

#[derive(Debug)]
struct StoreInner {
    cfg: StoreConfig,
    tick_buf: Vec<TickRow>,
    flushing_buf: Vec<TickRow>,
    console_buf: Vec<ConsoleRow>,
    wal_pos: u64,
    stats: StoreStats,
}

#[derive(Debug, Clone)]
pub struct Store {
    inner: Arc<Mutex<StoreInner>>,
}

impl Store {
    fn lock(&self) -> MutexGuard<'_, StoreInner> {
        self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub async fn open(cfg: StoreConfig) -> Result<Self, BlackboxError> {
        create_dir_all(cfg.dir.join("ticks")).await?;
        create_dir_all(cfg.dir.join("console")).await?;
        create_dir_all(cfg.dir.join("terrain").join(&cfg.shard)).await?;

        let wal_path = cfg.dir.join("ticks").join("active.wal");
        let recovered = recover_wal(&wal_path).await?;
        let has_recovered = !recovered.is_empty();
        let store = Self {
            inner: Arc::new(Mutex::new(StoreInner {
                cfg,
                tick_buf: recovered,
                flushing_buf: Vec::new(),
                console_buf: Vec::new(),
                wal_pos: 0,
                stats: StoreStats::default(),
            })),
        };
        if has_recovered {
            store.flush_ticks().await?;
        }
        store.open_fresh_wal().await?;
        Ok(store)
    }

    /// Read-only view safe to run alongside a live collector (never mutates `active.wal`).
    pub fn open_readonly(dir: PathBuf, shard: String) -> Result<Self, BlackboxError> {
        let wal_path = dir.join("ticks").join("active.wal");
        let wal_rows = if wal_path.exists() {
            decode_wal_bytes(&std::fs::read(&wal_path)?)
        } else {
            Vec::new()
        };
        Ok(Self {
            inner: Arc::new(Mutex::new(StoreInner {
                cfg: StoreConfig { dir, shard, flush_ticks: 1000, max_days: 0, max_bytes: 0 },
                tick_buf: wal_rows,
                flushing_buf: Vec::new(),
                console_buf: Vec::new(),
                wal_pos: 0,
                stats: StoreStats::default(),
            })),
        })
    }

    #[must_use]
    pub fn stats(&self) -> StoreStats {
        let s = self.lock();
        StoreStats { buffered_ticks: s.tick_buf.len() + s.flushing_buf.len(), ..s.stats.clone() }
    }

    pub async fn push_tick(&self, row: TickRow) -> Result<(), BlackboxError> {
        if self.lock().stats.last_tick.is_some_and(|prev| row.meta.tick <= prev) {
            return Ok(());
        }
        let wal_bytes = encode_wal_entry(&row);
        self.append_wal(wal_bytes).await?;
        let should_flush = {
            let mut st = self.lock();
            st.stats.total_ticks += 1;
            st.stats.last_tick = Some(row.meta.tick);
            if row.meta.is_keyframe {
                st.stats.last_keyframe = Some(row.meta.tick);
            }
            st.tick_buf.push(row);
            st.tick_buf.len() >= st.cfg.flush_ticks.max(1)
        };
        if should_flush {
            self.flush_ticks().await?;
        }
        Ok(())
    }

    pub async fn push_console(&self, row: ConsoleRow) -> Result<(), BlackboxError> {
        let should_flush = {
            let mut st = self.lock();
            st.console_buf.push(row);
            st.console_buf.len() >= 1000
        };
        if should_flush {
            self.flush_console().await?;
        }
        Ok(())
    }

    pub async fn flush_all(&self) -> Result<(), BlackboxError> {
        self.flush_ticks().await?;
        self.flush_console().await?;
        Ok(())
    }

    pub async fn flush_ticks(&self) -> Result<(), BlackboxError> {
        let (rows, dir, max_days, max_bytes) = {
            let mut st = self.lock();
            if st.tick_buf.is_empty() {
                return Ok(());
            }
            let rows = std::mem::take(&mut st.tick_buf);
            // Keep rows visible to concurrent `/index` and `/slice` reads until Parquet lands.
            st.flushing_buf = rows.clone();
            (rows, st.cfg.dir.clone(), st.cfg.max_days, st.cfg.max_bytes)
        };
        let first = rows.first().map_or(0, |r| r.meta.tick);
        let last = rows.last().map_or(0, |r| r.meta.tick);
        let day = utc_day_string(rows.first().map_or(0, |r| r.meta.ts_ms));
        let encoded = compio::runtime::spawn_blocking(move || encode_ticks_parquet(&rows))
            .await
            .map_err(|_| BlackboxError::Msg("parquet encode task panicked".into()))??;
        let out_dir = dir.join("ticks").join(&day);
        create_dir_all(&out_dir).await?;
        let final_path = out_dir.join(format!("t{first:09}-t{last:09}.parquet"));
        atomic_write(&final_path, encoded).await?;
        self.open_fresh_wal().await?;
        {
            let mut st = self.lock();
            st.flushing_buf.clear();
            st.stats.flushed_files += 1;
        }
        enforce_retention(&dir.join("ticks"), max_days, max_bytes).await?;
        Ok(())
    }

    pub async fn flush_console(&self) -> Result<(), BlackboxError> {
        let (rows, dir, max_days, max_bytes) = {
            let mut st = self.lock();
            if st.console_buf.is_empty() {
                return Ok(());
            }
            (
                std::mem::take(&mut st.console_buf),
                st.cfg.dir.clone(),
                st.cfg.max_days,
                st.cfg.max_bytes,
            )
        };
        let ts = rows.first().map_or(0, |r| r.ts_ms);
        let day = utc_day_string(ts);
        let encoded = compio::runtime::spawn_blocking(move || encode_console_parquet(&rows))
            .await
            .map_err(|_| BlackboxError::Msg("console parquet encode panicked".into()))??;
        let out_dir = dir.join("console").join(&day);
        create_dir_all(&out_dir).await?;
        let final_path = out_dir.join(format!("c{ts}.parquet"));
        atomic_write(&final_path, encoded).await?;
        enforce_retention(&dir.join("console"), max_days, max_bytes).await?;
        Ok(())
    }

    pub async fn has_terrain(&self, room: &str) -> bool {
        self.terrain_path(room).is_ok_and(|p| p.exists())
    }

    pub async fn save_terrain(&self, room: &str, encoded: &str) -> Result<(), BlackboxError> {
        let path = self.terrain_path(room)?;
        atomic_write(&path, encoded.as_bytes().to_vec()).await
    }

    pub fn load_terrain_sync(&self, room: &str) -> Result<Option<String>, BlackboxError> {
        let path = self.terrain_path(room)?;
        if !path.exists() {
            return Ok(None);
        }
        Ok(Some(std::fs::read_to_string(&path)?))
    }

    pub fn query_index_sync(
        &self,
        filter: &QueryFilter,
    ) -> Result<Vec<TickSummary>, BlackboxError> {
        let (dir, live_rows) = {
            let st = self.lock();
            let live: Vec<TickSummary> =
                st.flushing_buf.iter().chain(st.tick_buf.iter()).map(|r| r.meta.clone()).collect();
            (st.cfg.dir.join("ticks"), live)
        };
        let files = list_tick_parquet_files(&dir)?;
        let mut out = Vec::new();
        for (path, f_lo, f_hi) in files {
            if !file_overlaps(f_lo, f_hi, filter.from, filter.to) {
                continue;
            }
            let raw = std::fs::read(&path)?;
            out.extend(read_tick_summaries(Bytes::from(raw), filter)?);
            if filter.limit.is_some_and(|n| out.len() >= n) {
                out.truncate(filter.limit.unwrap_or(out.len()));
                return Ok(out);
            }
        }
        for s in live_rows {
            if filter.matches(&s) {
                out.push(s);
                if filter.limit.is_some_and(|n| out.len() >= n) {
                    break;
                }
            }
        }
        out.sort_by_key(|s| s.tick);
        out.dedup_by_key(|s| s.tick);
        if let Some(lim) = filter.limit {
            out.truncate(lim);
        }
        Ok(out)
    }

    pub fn slice_parquet_sync(&self, from: u32, to: u32) -> Result<Vec<u8>, BlackboxError> {
        let (dir, live_buf) = {
            let st = self.lock();
            let live: Vec<TickRow> =
                st.flushing_buf.iter().chain(st.tick_buf.iter()).cloned().collect();
            (st.cfg.dir.join("ticks"), live)
        };
        let files = list_tick_parquet_files(&dir)?;
        let start = resolve_slice_start(&files, &live_buf, from)?;
        let mut rows = Vec::new();
        for (path, f_lo, f_hi) in files {
            if !file_overlaps(f_lo, f_hi, Some(start), Some(to)) {
                continue;
            }
            let raw = std::fs::read(&path)?;
            rows.extend(read_tick_rows(Bytes::from(raw), start, to)?);
        }
        for row in live_buf {
            if row.meta.tick >= start && row.meta.tick <= to {
                rows.push(row);
            }
        }
        rows.sort_by_key(|r| r.meta.tick);
        rows.dedup_by_key(|r| r.meta.tick);
        encode_ticks_parquet(&rows)
    }

    pub async fn query_index(
        &self,
        filter: QueryFilter,
    ) -> Result<Vec<TickSummary>, BlackboxError> {
        let this = self.clone();
        compio::runtime::spawn_blocking(move || this.query_index_sync(&filter))
            .await
            .map_err(|_| BlackboxError::Msg("query task panicked".into()))?
    }

    pub async fn slice_parquet(&self, from: u32, to: u32) -> Result<Vec<u8>, BlackboxError> {
        let this = self.clone();
        compio::runtime::spawn_blocking(move || this.slice_parquet_sync(from, to))
            .await
            .map_err(|_| BlackboxError::Msg("slice task panicked".into()))?
    }

    pub async fn load_terrain(&self, room: String) -> Result<Option<String>, BlackboxError> {
        let this = self.clone();
        compio::runtime::spawn_blocking(move || this.load_terrain_sync(&room))
            .await
            .map_err(|_| BlackboxError::Msg("terrain task panicked".into()))?
    }

    fn terrain_path(&self, room: &str) -> Result<PathBuf, BlackboxError> {
        let parsed = RoomName::from_str(room)
            .map_err(|_| BlackboxError::Msg(format!("invalid room name: {room}")))?;
        let st = self.lock();
        Ok(st.cfg.dir.join("terrain").join(&st.cfg.shard).join(parsed.to_string()))
    }

    async fn open_fresh_wal(&self) -> Result<(), BlackboxError> {
        let wal_path = self.lock().cfg.dir.join("ticks").join("active.wal");
        let _ = OpenOptions::new().create(true).write(true).truncate(true).open(&wal_path).await?;
        self.lock().wal_pos = 0;
        Ok(())
    }

    async fn append_wal(&self, bytes: Vec<u8>) -> Result<(), BlackboxError> {
        let (wal_path, pos) = {
            let st = self.lock();
            (st.cfg.dir.join("ticks").join("active.wal"), st.wal_pos)
        };
        let mut file = OpenOptions::new().create(true).write(true).open(&wal_path).await?;
        let len = bytes.len() as u64;
        file.write_all_at(bytes, pos).await.0?;
        self.lock().wal_pos = pos + len;
        Ok(())
    }
}

pub fn resolve_slice_start(
    files: &[(PathBuf, u32, u32)],
    live_buf: &[TickRow],
    from: u32,
) -> Result<u32, BlackboxError> {
    let mut best: Option<u32> = None;
    for row in live_buf {
        if row.meta.tick <= from && row.meta.is_keyframe {
            best = Some(best.map_or(row.meta.tick, |b| b.max(row.meta.tick)));
        }
    }
    for (path, f_lo, _) in files.iter().rev() {
        if *f_lo > from {
            continue;
        }
        let raw = std::fs::read(path)?;
        if let Some(kf) = find_keyframe_at_or_before(Bytes::from(raw), from)? {
            best = Some(best.map_or(kf, |b| b.max(kf)));
            break;
        }
    }
    Ok(best.unwrap_or(from))
}

async fn atomic_write(path: &Path, data: Vec<u8>) -> Result<(), BlackboxError> {
    let tmp = path.with_extension("tmp");
    write(&tmp, data).await.0?;
    rename(&tmp, path).await?;
    Ok(())
}

fn encode_wal_entry(row: &TickRow) -> Vec<u8> {
    let mut body = Vec::with_capacity(row.packet.len() + 96);
    let mut w = Writer::new(&mut body);
    w.u32(row.meta.tick);
    w.i64(row.meta.ts_ms);
    w.bool(row.meta.is_keyframe);
    w.bool(row.meta.is_cold_start);
    w.opt(row.meta.cpu.as_ref(), |w, &c| w.u64(c.to_bits()));
    w.opt_i32(row.meta.bucket);
    w.u16(row.meta.fault_count);
    w.u16(row.meta.refusal_count);
    w.u64(row.meta.out_hash);
    w.u64(row.meta.mem_hash);
    w.opt_str(row.meta.obs_json.as_deref());
    w.bytes(&row.packet);

    let mut framed = Vec::with_capacity(body.len() + 8);
    let mut fw = Writer::new(&mut framed);
    fw.u32(WAL_MAGIC);
    fw.bytes(&body);
    framed
}

async fn recover_wal(path: &Path) -> Result<Vec<TickRow>, BlackboxError> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = read(path).await?;
    Ok(decode_wal_bytes(&raw))
}

fn decode_wal_bytes(raw: &[u8]) -> Vec<TickRow> {
    let mut r = Reader::new(raw);
    let mut out = Vec::new();
    while let Ok(magic) = r.u32() {
        if magic != WAL_MAGIC {
            break;
        }
        let Ok(slice) = r.bytes() else {
            break;
        };
        if let Ok(row) = decode_wal_body(slice) {
            out.push(row);
        }
    }
    out
}

fn decode_wal_body(slice: &[u8]) -> Result<TickRow, overtick_wire::WireError> {
    let mut r = Reader::new(slice);
    let tick = r.u32()?;
    let ts_ms = r.i64()?;
    let is_keyframe = r.bool()?;
    let is_cold_start = r.bool()?;
    let cpu = if r.u8()? != 0 { Some(f64::from_bits(r.u64()?)) } else { None };
    let bucket = if r.u8()? != 0 { Some(r.i32()?) } else { None };
    let fault_count = r.u16()?;
    let refusal_count = r.u16()?;
    let out_hash = r.u64()?;
    let mem_hash = r.u64()?;
    let obs_json = if r.u8()? != 0 { Some(r.str()?.to_owned()) } else { None };
    let packet = r.bytes()?.to_vec();
    Ok(TickRow {
        meta: TickSummary {
            tick,
            ts_ms,
            is_keyframe,
            is_cold_start,
            cpu,
            bucket,
            fault_count,
            refusal_count,
            out_hash,
            mem_hash,
            obs_json,
        },
        packet,
    })
}

pub fn load_tick_rows(
    path: &Path,
    from: Option<u32>,
    to: Option<u32>,
) -> Result<Vec<TickRow>, BlackboxError> {
    if !path.exists() {
        return Err(BlackboxError::Msg(format!("input path not found: {}", path.display())));
    }
    if let (Some(f), Some(t)) = (from, to)
        && f > t
    {
        return Err(BlackboxError::Msg(format!("invalid tick range: --from {f} > --to {t}")));
    }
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

/// A room's terrain as the collector and official `encoded` answers keep it: one file per room.
pub(crate) fn read_terrain(dir: &Path, room: RoomName) -> Option<Terrain> {
    let text = std::fs::read_to_string(dir.join(room.to_string())).ok()?;
    Terrain::from_screeps_str(text.trim()).ok()
}

pub fn list_tick_parquet_files(root: &Path) -> Result<Vec<(PathBuf, u32, u32)>, BlackboxError> {
    let mut files = Vec::new();
    collect_parquet_paths(root, &mut files)?;
    let mut parsed: Vec<_> = files
        .into_iter()
        .filter_map(|p| parse_tick_range(&p).map(|(lo, hi)| (p, lo, hi)))
        .collect();
    parsed.sort_by_key(|(_, lo, _)| *lo);
    Ok(parsed)
}

fn collect_parquet_paths(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), BlackboxError> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect_parquet_paths(&path, out)?;
        } else if path.extension().is_some_and(|e| e == "parquet") {
            out.push(path);
        }
    }
    Ok(())
}

fn parse_tick_range(path: &Path) -> Option<(u32, u32)> {
    let name = path.file_name()?.to_str()?;
    let stem = name.strip_suffix(".parquet")?;
    let (a, b) = stem.split_once('-')?;
    let lo = a.strip_prefix('t')?.parse().ok()?;
    let hi = b.strip_prefix('t')?.parse().ok()?;
    Some((lo, hi))
}

fn file_overlaps(f_lo: u32, f_hi: u32, from: Option<u32>, to: Option<u32>) -> bool {
    if from.is_some_and(|lo| f_hi < lo) {
        return false;
    }
    if to.is_some_and(|hi| f_lo > hi) {
        return false;
    }
    true
}

async fn enforce_retention(
    root: &Path,
    max_days: u64,
    max_bytes: u64,
) -> Result<(), BlackboxError> {
    let mut paths = Vec::new();
    collect_parquet_paths(root, &mut paths)?;
    paths.sort();
    let cutoff = now_secs().saturating_sub(max_days.saturating_mul(86_400));
    let mut kept = Vec::new();
    let mut total_bytes: u64 = 0;
    for path in paths {
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(u64::MAX, |d| d.as_secs());
        if max_days > 0 && mtime < cutoff {
            let _ = remove_file(&path).await;
        } else {
            total_bytes = total_bytes.saturating_add(meta.len());
            kept.push((path, meta.len()));
        }
    }
    if max_bytes > 0 {
        for (path, sz) in kept {
            if total_bytes <= max_bytes {
                break;
            }
            let _ = remove_file(&path).await;
            total_bytes = total_bytes.saturating_sub(sz);
        }
    }
    Ok(())
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[must_use]
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0))
}

/// Howard Hinnant's civil-from-days conversion (avoids a `chrono` runtime dependency).
#[must_use]
pub fn utc_day_string(ts_ms: i64) -> String {
    let days = ts_ms.div_euclid(86_400_000) + 719_468;
    let era = days.div_euclid(146_097);
    let doe = (days - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_row(tick: u32, kf: bool) -> TickRow {
        TickRow {
            meta: TickSummary {
                tick,
                ts_ms: 1_766_361_600_000 + i64::from(tick) * 3000,
                is_keyframe: kf,
                is_cold_start: kf,
                cpu: Some(8.5),
                bucket: Some(9800),
                fault_count: 0,
                refusal_count: 0,
                out_hash: u64::from(tick),
                mem_hash: u64::from(tick) * 2,
                obs_json: Some(r#"{"cpu":8.5}"#.into()),
            },
            packet: vec![tick as u8; 32],
        }
    }

    #[compio::test]
    async fn wal_recovery_readonly_and_parquet_slice() {
        let dir = std::env::temp_dir().join(format!("otbb-test-{}", now_ms()));
        let cfg = StoreConfig {
            dir: dir.clone(),
            shard: "shardSeason".into(),
            flush_ticks: 2,
            max_days: 7,
            max_bytes: 100_000_000,
        };
        let store = Store::open(cfg.clone()).await.unwrap();
        store.push_tick(mk_row(100, true)).await.unwrap();
        store.push_tick(mk_row(101, false)).await.unwrap();
        store.push_tick(mk_row(102, false)).await.unwrap();
        store.push_tick(mk_row(102, false)).await.unwrap();
        assert_eq!(store.stats().total_ticks, 3);
        assert_eq!(store.stats().buffered_ticks, 1);

        let wal_len_before = std::fs::metadata(dir.join("ticks/active.wal")).unwrap().len();
        let ro = Store::open_readonly(dir.clone(), "shardSeason".into()).unwrap();
        assert_eq!(ro.query_index_sync(&QueryFilter::default()).unwrap().len(), 3);
        assert_eq!(std::fs::metadata(dir.join("ticks/active.wal")).unwrap().len(), wal_len_before);
        assert!(ro.load_terrain_sync("../escape").is_err());

        let reopened = Store::open(cfg).await.unwrap();
        let slice = reopened.slice_parquet(101, 102).await.unwrap();
        let rows = read_tick_rows(Bytes::from(slice), 0, u32::MAX).unwrap();
        let ticks: Vec<u32> = rows.iter().map(|r| r.meta.tick).collect();
        assert_eq!(ticks, vec![100, 101, 102]);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
