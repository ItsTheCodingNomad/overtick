use std::{collections::BTreeMap, fmt};

use overtick_types::{GlobalIntent, Intent, RoomName, UserId};
use serde::{Deserialize, Serialize};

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
    /// Soft CPU limit reported in `Game.cpu.limit` and enforced on intent submission.
    pub cpu_limit: f64,
    /// Hard wall-clock timeout in milliseconds before `IsolateHandle::terminate_execution`.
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
            timeout_ms: 500,
            max_heap_bytes: 64 * 1024 * 1024,
            max_logs_per_tick: 64,
            max_log_bytes: 1024,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum V8Error {
    Init(String),
    Compile(String),
    Runtime(String),
    Encode(String),
}

impl fmt::Display for V8Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Init(e) => write!(f, "v8 init error: {e}"),
            Self::Compile(e) => write!(f, "v8 script compile error: {e}"),
            Self::Runtime(e) => write!(f, "v8 runtime error: {e}"),
            Self::Encode(e) => write!(f, "v8 snapshot encode error: {e}"),
        }
    }
}

impl std::error::Error for V8Error {}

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
    pub accepted_intents: u32,
    pub intents: BTreeMap<RoomName, Vec<(UserId, Intent)>>,
    pub global_intents: Vec<(UserId, GlobalIntent)>,
    pub logs: Vec<String>,
    pub updated_raw_memory: Option<Vec<u8>>,
    pub updated_segments: BTreeMap<u8, String>,
    pub active_segments: Option<Vec<u8>>,
    pub public_segments: Option<Vec<u8>>,
    pub active_foreign_segment: Option<(String, Option<u8>)>,
}
