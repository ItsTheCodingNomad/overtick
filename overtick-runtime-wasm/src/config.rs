use std::collections::BTreeMap;

use overtick_types::{GlobalIntent, Intent, RoomName, UserId, constants::INTENT_CPU_COST};
use thiserror::Error;

/// Per-instance resource and metering configuration for a Wasmtime bot sandbox.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SandboxConfig {
    /// Total CPU budget per tick (compute fuel + `0.2 CPU` per accepted intent).
    pub cpu_limit: f64,
    /// Calibrated deterministic fuel units representing `1.0 CPU` ms.
    pub fuel_per_cpu: u64,
    /// Hard linear-memory cap per bot instance in bytes.
    pub max_memory_bytes: usize,
    /// Maximum epoch ticks before interrupting execution via `WasmEngine::increment_epoch`.
    pub epoch_ticks_limit: u64,
    /// Maximum console log entries captured per tick.
    pub max_logs_per_tick: usize,
    /// Maximum UTF-8 byte length of a single log entry.
    pub max_log_bytes: usize,
    /// Maximum byte length of a serialized `IntentEnvelope`.
    pub max_intent_bytes: usize,
}

impl Default for SandboxConfig {
    fn default() -> Self {
        Self {
            cpu_limit: 20.0,
            fuel_per_cpu: 1_000_000,
            max_memory_bytes: 64 * 1024 * 1024,
            epoch_ticks_limit: 50,
            max_logs_per_tick: 64,
            max_log_bytes: 1024,
            max_intent_bytes: 64 * 1024,
        }
    }
}

impl SandboxConfig {
    #[must_use]
    pub fn total_fuel_budget(&self) -> u64 {
        let clamped_cpu = self.cpu_limit.max(0.0);
        let raw = clamped_cpu * (self.fuel_per_cpu as f64);
        if !raw.is_finite() || raw <= 0.0 {
            return 0;
        }
        raw.min(u64::MAX as f64) as u64
    }

    #[must_use]
    pub fn intent_fuel_cost(&self) -> u64 {
        ((INTENT_CPU_COST * (self.fuel_per_cpu as f64)).round().max(0.0)) as u64
    }

    #[must_use]
    pub fn fuel_to_cpu(&self, fuel: u64) -> f64 {
        if self.fuel_per_cpu == 0 {
            return 0.0;
        }
        (fuel as f64) / (self.fuel_per_cpu as f64)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum WasmError {
    #[error("wasmtime engine init failed: {0}")]
    EngineInit(String),
    #[error("wasm module compile failed: {0}")]
    Compile(String),
    #[error("wasm module instantiate failed: {0}")]
    Instantiate(String),
    #[error("wasm module missing required export `{0}`")]
    MissingExport(&'static str),
    #[error("snapshot encode failed: {0}")]
    Encode(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TickOutcome {
    Ok,
    OutOfFuel,
    EpochTimeout,
    AllocFailed,
    GuestError(i32),
    Trapped(String),
}

#[derive(Debug, Clone)]
pub struct WasmTickResult {
    pub outcome: TickOutcome,
    pub cpu_used: f64,
    pub fuel_consumed: u64,
    pub accepted_intents: u32,
    pub intents: BTreeMap<RoomName, Vec<(UserId, Intent)>>,
    pub global_intents: Vec<(UserId, GlobalIntent)>,
    pub logs: Vec<String>,
    pub updated_raw_memory: Option<Vec<u8>>,
    pub updated_segments: BTreeMap<u8, String>,
    pub active_segments: Option<Vec<u8>>,
    pub public_segments: Option<Vec<u8>>,
    pub default_public_segment: Option<Option<u8>>,
    pub active_foreign_segment: Option<(String, Option<u8>)>,
    pub visuals: BTreeMap<String, String>,
    pub map_visual: Option<String>,
}
