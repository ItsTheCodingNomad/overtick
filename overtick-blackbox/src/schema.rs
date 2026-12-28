use std::sync::Arc;

use arrow_array::{
    Array, BinaryArray, BooleanArray, Float64Array, Int32Array, Int64Array, RecordBatch,
    StringArray, UInt16Array, UInt32Array, UInt64Array,
    builder::{BinaryBuilder, Float64Builder, Int32Builder, StringBuilder},
};
use arrow_schema::{DataType, Field, Schema};
use bytes::Bytes;
use parquet::{
    arrow::{ArrowWriter, ProjectionMask, arrow_reader::ParquetRecordBatchReaderBuilder},
    basic::{Compression, ZstdLevel},
    file::properties::WriterProperties,
};
use serde::{Deserialize, Serialize};

use crate::BlackboxError;

const ROW_GROUP_SIZE: usize = 250;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TickSummary {
    pub tick: u32,
    pub ts_ms: i64,
    pub is_keyframe: bool,
    pub is_cold_start: bool,
    pub cpu: Option<f64>,
    pub bucket: Option<i32>,
    pub fault_count: u16,
    pub refusal_count: u16,
    pub out_hash: u64,
    pub mem_hash: u64,
    pub obs_json: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TickRow {
    pub meta: TickSummary,
    pub packet: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsoleRow {
    pub ts_ms: i64,
    pub shard: String,
    pub kind: String,
    pub message: String,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(default)]
pub struct QueryFilter {
    pub from: Option<u32>,
    pub to: Option<u32>,
    pub min_cpu: Option<f64>,
    pub faults_only: bool,
    pub keyframes_only: bool,
    pub limit: Option<usize>,
}

impl QueryFilter {
    #[must_use]
    pub fn matches(&self, row: &TickSummary) -> bool {
        if self.from.is_some_and(|lo| row.tick < lo) {
            return false;
        }
        if self.to.is_some_and(|hi| row.tick > hi) {
            return false;
        }
        if self.min_cpu.is_some_and(|mc| row.cpu.unwrap_or(0.0) < mc) {
            return false;
        }
        if self.faults_only && row.fault_count == 0 {
            return false;
        }
        if self.keyframes_only && !row.is_keyframe {
            return false;
        }
        true
    }
}

#[must_use]
pub fn tick_schema() -> Arc<Schema> {
    Arc::new(Schema::new(vec![
        Field::new("tick", DataType::UInt32, false),
        Field::new("ts_ms", DataType::Int64, false),
        Field::new("is_keyframe", DataType::Boolean, false),
        Field::new("is_cold_start", DataType::Boolean, false),
        Field::new("cpu", DataType::Float64, true),
        Field::new("bucket", DataType::Int32, true),
        Field::new("fault_count", DataType::UInt16, false),
        Field::new("refusal_count", DataType::UInt16, false),
        Field::new("out_hash", DataType::UInt64, false),
        Field::new("mem_hash", DataType::UInt64, false),
        Field::new("obs_json", DataType::Utf8, true),
        Field::new("packet", DataType::Binary, false),
    ]))
}

#[must_use]
pub fn console_schema() -> Arc<Schema> {
    Arc::new(Schema::new(vec![
        Field::new("ts_ms", DataType::Int64, false),
        Field::new("shard", DataType::Utf8, false),
        Field::new("kind", DataType::Utf8, false),
        Field::new("message", DataType::Utf8, false),
    ]))
}

fn writer_props() -> WriterProperties {
    WriterProperties::builder()
        .set_compression(Compression::ZSTD(ZstdLevel::default()))
        .set_max_row_group_row_count(Some(ROW_GROUP_SIZE))
        .build()
}

pub fn encode_ticks_parquet(rows: &[Arc<TickRow>]) -> Result<Vec<u8>, BlackboxError> {
    let schema = tick_schema();
    let batch = build_tick_batch(&schema, rows)?;
    write_parquet_batch(schema, &batch)
}

pub fn encode_console_parquet(rows: &[ConsoleRow]) -> Result<Vec<u8>, BlackboxError> {
    let schema = console_schema();
    let ts: Vec<i64> = rows.iter().map(|r| r.ts_ms).collect();
    let shards: Vec<&str> = rows.iter().map(|r| r.shard.as_str()).collect();
    let kinds: Vec<&str> = rows.iter().map(|r| r.kind.as_str()).collect();
    let msgs: Vec<&str> = rows.iter().map(|r| r.message.as_str()).collect();
    let batch = RecordBatch::try_new(
        Arc::clone(&schema),
        vec![
            Arc::new(Int64Array::from(ts)),
            Arc::new(StringArray::from(shards)),
            Arc::new(StringArray::from(kinds)),
            Arc::new(StringArray::from(msgs)),
        ],
    )?;
    write_parquet_batch(schema, &batch)
}

fn write_parquet_batch(schema: Arc<Schema>, batch: &RecordBatch) -> Result<Vec<u8>, BlackboxError> {
    let mut buf = Vec::new();
    let mut writer = ArrowWriter::try_new(&mut buf, schema, Some(writer_props()))?;
    writer.write(batch)?;
    writer.close()?;
    Ok(buf)
}

fn build_tick_batch(
    schema: &Arc<Schema>,
    rows: &[Arc<TickRow>],
) -> Result<RecordBatch, BlackboxError> {
    let mut cpu_b = Float64Builder::with_capacity(rows.len());
    let mut bucket_b = Int32Builder::with_capacity(rows.len());
    let mut obs_b = StringBuilder::with_capacity(rows.len(), rows.len() * 128);
    let mut pkt_b = BinaryBuilder::with_capacity(rows.len(), rows.len() * 1024);
    for r in rows {
        cpu_b.append_option(r.meta.cpu);
        bucket_b.append_option(r.meta.bucket);
        obs_b.append_option(r.meta.obs_json.as_deref());
        pkt_b.append_value(&r.packet);
    }
    let batch = RecordBatch::try_new(
        Arc::clone(schema),
        vec![
            Arc::new(UInt32Array::from_iter_values(rows.iter().map(|r| r.meta.tick))),
            Arc::new(Int64Array::from_iter_values(rows.iter().map(|r| r.meta.ts_ms))),
            Arc::new(BooleanArray::from_iter(rows.iter().map(|r| Some(r.meta.is_keyframe)))),
            Arc::new(BooleanArray::from_iter(rows.iter().map(|r| Some(r.meta.is_cold_start)))),
            Arc::new(cpu_b.finish()),
            Arc::new(bucket_b.finish()),
            Arc::new(UInt16Array::from_iter_values(rows.iter().map(|r| r.meta.fault_count))),
            Arc::new(UInt16Array::from_iter_values(rows.iter().map(|r| r.meta.refusal_count))),
            Arc::new(UInt64Array::from_iter_values(rows.iter().map(|r| r.meta.out_hash))),
            Arc::new(UInt64Array::from_iter_values(rows.iter().map(|r| r.meta.mem_hash))),
            Arc::new(obs_b.finish()),
            Arc::new(pkt_b.finish()),
        ],
    )?;
    Ok(batch)
}

/// Projects away column 11 (`packet`) so index scans skip binary tick payloads.
pub fn read_tick_summaries(
    bytes: Bytes,
    filter: &QueryFilter,
) -> Result<Vec<TickSummary>, BlackboxError> {
    let builder = ParquetRecordBatchReaderBuilder::try_new(bytes)?;
    let mask = ProjectionMask::roots(builder.parquet_schema(), 0..11);
    let reader = builder.with_projection(mask).build()?;
    let mut out = Vec::new();
    for batch_res in reader {
        let batch = batch_res?;
        collect_summaries(&batch, filter, &mut out)?;
        if filter.limit.is_some_and(|n| out.len() >= n) {
            break;
        }
    }
    Ok(out)
}

pub fn read_tick_rows(bytes: Bytes, from: u32, to: u32) -> Result<Vec<TickRow>, BlackboxError> {
    let builder = ParquetRecordBatchReaderBuilder::try_new(bytes)?;
    let reader = builder.build()?;
    let mut out = Vec::new();
    for batch_res in reader {
        let batch = batch_res?;
        collect_full_rows(&batch, from, to, &mut out)?;
    }
    Ok(out)
}

pub fn find_keyframe_at_or_before(bytes: Bytes, target: u32) -> Result<Option<u32>, BlackboxError> {
    let builder = ParquetRecordBatchReaderBuilder::try_new(bytes)?;
    let mask = ProjectionMask::roots(builder.parquet_schema(), [0, 2]);
    let reader = builder.with_projection(mask).build()?;
    let mut best: Option<u32> = None;
    for batch_res in reader {
        let batch = batch_res?;
        let ticks = downcast::<UInt32Array>(&batch, 0)?;
        let kfs = downcast::<BooleanArray>(&batch, 1)?;
        for i in 0..batch.num_rows() {
            let t = ticks.value(i);
            if t <= target && kfs.value(i) {
                best = Some(best.map_or(t, |b| b.max(t)));
            }
        }
    }
    Ok(best)
}

fn downcast<T: 'static>(batch: &RecordBatch, idx: usize) -> Result<&T, BlackboxError> {
    batch
        .column(idx)
        .as_any()
        .downcast_ref::<T>()
        .ok_or_else(|| BlackboxError::Msg(format!("parquet column {idx} type mismatch")))
}

fn summary_at(batch: &RecordBatch, i: usize) -> Result<TickSummary, BlackboxError> {
    let ticks = downcast::<UInt32Array>(batch, 0)?;
    let ts = downcast::<Int64Array>(batch, 1)?;
    let kfs = downcast::<BooleanArray>(batch, 2)?;
    let colds = downcast::<BooleanArray>(batch, 3)?;
    let cpus = downcast::<Float64Array>(batch, 4)?;
    let buckets = downcast::<Int32Array>(batch, 5)?;
    let faults = downcast::<UInt16Array>(batch, 6)?;
    let refusals = downcast::<UInt16Array>(batch, 7)?;
    let outs = downcast::<UInt64Array>(batch, 8)?;
    let mems = downcast::<UInt64Array>(batch, 9)?;
    let obs = downcast::<StringArray>(batch, 10)?;
    Ok(TickSummary {
        tick: ticks.value(i),
        ts_ms: ts.value(i),
        is_keyframe: kfs.value(i),
        is_cold_start: colds.value(i),
        cpu: (!cpus.is_null(i)).then(|| cpus.value(i)),
        bucket: (!buckets.is_null(i)).then(|| buckets.value(i)),
        fault_count: faults.value(i),
        refusal_count: refusals.value(i),
        out_hash: outs.value(i),
        mem_hash: mems.value(i),
        obs_json: (!obs.is_null(i)).then(|| obs.value(i).to_owned()),
    })
}

fn collect_summaries(
    batch: &RecordBatch,
    filter: &QueryFilter,
    out: &mut Vec<TickSummary>,
) -> Result<(), BlackboxError> {
    for i in 0..batch.num_rows() {
        let s = summary_at(batch, i)?;
        if filter.matches(&s) {
            out.push(s);
            if filter.limit.is_some_and(|n| out.len() >= n) {
                break;
            }
        }
    }
    Ok(())
}

fn collect_full_rows(
    batch: &RecordBatch,
    from: u32,
    to: u32,
    out: &mut Vec<TickRow>,
) -> Result<(), BlackboxError> {
    let pkts = downcast::<BinaryArray>(batch, 11)?;
    for i in 0..batch.num_rows() {
        let meta = summary_at(batch, i)?;
        if meta.tick < from || meta.tick > to {
            continue;
        }
        out.push(TickRow { meta, packet: pkts.value(i).to_vec() });
    }
    Ok(())
}

#[must_use]
pub fn extract_obs_fields(obs_json: &str) -> (Option<f64>, Option<i32>, u16, u16) {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(obs_json) else {
        return (None, None, 0, 0);
    };
    let cpu = v.get("cpu").and_then(serde_json::Value::as_f64);
    let bucket =
        v.get("bucket").and_then(serde_json::Value::as_i64).and_then(|n| i32::try_from(n).ok());
    let faults = v
        .get("faults")
        .and_then(serde_json::Value::as_array)
        .map_or(0, |a| u16::try_from(a.len()).unwrap_or(u16::MAX));
    let refusals = v
        .get("refusals")
        .and_then(serde_json::Value::as_array)
        .map_or(0, |a| u16::try_from(a.len()).unwrap_or(u16::MAX));
    (cpu, bucket, faults, refusals)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_row(tick: u32, kf: bool, cpu: f64, faults: u16) -> TickRow {
        TickRow {
            meta: TickSummary {
                tick,
                ts_ms: 1_700_000_000_000 + i64::from(tick) * 3000,
                is_keyframe: kf,
                is_cold_start: tick == 100,
                cpu: Some(cpu),
                bucket: Some(9500),
                fault_count: faults,
                refusal_count: 0,
                out_hash: u64::from(tick) * 17,
                mem_hash: u64::from(tick) * 31,
                obs_json: Some(format!(r#"{{"tick":{tick},"cpu":{cpu}}}"#)),
            },
            packet: vec![tick as u8; 64],
        }
    }

    #[test]
    fn parquet_roundtrip_and_projection() {
        let rows = [
            sample_row(100, true, 12.5, 0),
            sample_row(101, false, 4.2, 2),
            sample_row(102, false, 35.0, 0),
        ]
        .map(Arc::new);
        let buf = encode_ticks_parquet(&rows).unwrap();
        let bytes = Bytes::from(buf);

        let all = read_tick_rows(bytes.clone(), 100, 102).unwrap();
        assert!(all.iter().eq(rows.iter().map(|r| &**r)));

        let faults = read_tick_summaries(
            bytes.clone(),
            &QueryFilter { faults_only: true, ..Default::default() },
        )
        .unwrap();
        assert_eq!(faults.len(), 1);
        assert_eq!(faults[0].tick, 101);

        let kf = find_keyframe_at_or_before(bytes, 102).unwrap();
        assert_eq!(kf, Some(100));
    }
}
