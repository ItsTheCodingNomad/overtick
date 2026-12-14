use std::collections::BTreeMap;

use overtick_types::{GlobalIntent, Intent, RoomName, UserId};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Source entry in a Screeps JS module bundle (`string` JS source or `{ binary: base64 }`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum JsModule {
    Text(String),
    Binary { binary: String },
}

/// Foreign memory segment payload delivered into `RawMemory.foreignSegment`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForeignSegment {
    pub username: String,
    pub id: u8,
    pub data: String,
}

/// Resource limits and CPU metering configuration for a V8 JS bot isolate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct V8SandboxConfig {
    /// `Game.cpu.limit`, refilling the bucket each tick.
    pub cpu_limit: f64,
    /// Hard wall-clock cap in milliseconds on top of the official `tickLimit + 5` loop
    /// timeout; also bounds end-of-tick Memory/segment work.
    pub timeout_ms: u64,
    /// Maximum V8 old-space heap size in bytes.
    pub max_heap_bytes: usize,
    /// Maximum `console.log` lines captured per tick.
    pub max_logs_per_tick: usize,
    /// Maximum UTF-8 byte length of a single log entry.
    pub max_log_bytes: usize,
}

impl Default for V8SandboxConfig {
    fn default() -> Self {
        Self {
            cpu_limit: 20.0,
            timeout_ms: 5_000,
            max_heap_bytes: 64 * 1024 * 1024,
            max_logs_per_tick: 64,
            max_log_bytes: 1024,
        }
    }
}

#[derive(Debug, Error)]
pub enum V8Error {
    #[error("v8 init error: {0}")]
    Init(String),
    #[error("v8 script compile error: {0}")]
    Compile(String),
    #[error("v8 runtime error: {0}")]
    Runtime(String),
    #[error("v8 snapshot encode error: {0}")]
    Encode(#[from] simd_json::Error),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum V8TickOutcome {
    Ok,
    TimedOut,
    Exception(String),
}

#[derive(Debug, Clone)]
pub struct V8TickResult {
    pub outcome: V8TickOutcome,
    pub cpu_used: f64,
    pub cpu_bucket: f64,
    pub accepted_intents: u32,
    pub intents: BTreeMap<RoomName, Vec<(UserId, Intent)>>,
    pub global_intents: Vec<(UserId, GlobalIntent)>,
    pub logs: Vec<String>,
    pub console_results: Vec<String>,
    pub console_error: Option<String>,
    pub visuals: BTreeMap<String, String>,
    pub map_visual: Option<String>,
    pub updated_raw_memory: Option<Vec<u8>>,
    pub updated_inter_shard_memory: Option<Option<String>>,
    pub updated_segments: BTreeMap<u8, String>,
    pub active_segments: Option<Vec<u8>>,
    pub public_segments: Option<Vec<u8>>,
    pub default_public_segment: Option<Option<u8>>,
    pub active_foreign_segment: Option<(String, Option<u8>)>,
}
