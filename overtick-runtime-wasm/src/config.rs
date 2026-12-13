use std::{collections::BTreeMap, fmt};

use overtick_types::{GlobalIntent, Intent, RoomName, UserId, constants::INTENT_CPU_COST};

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WasmError {
    EngineInit(String),
    Compile(String),
    Instantiate(String),
    MissingExport(&'static str),
    Encode(String),
}

impl fmt::Display for WasmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EngineInit(e) => write!(f, "wasmtime engine init failed: {e}"),
            Self::Compile(e) => write!(f, "wasm module compile failed: {e}"),
            Self::Instantiate(e) => write!(f, "wasm module instantiate failed: {e}"),
            Self::MissingExport(name) => write!(f, "wasm module missing required export `{name}`"),
            Self::Encode(e) => write!(f, "snapshot encode failed: {e}"),
        }
    }
}

impl std::error::Error for WasmError {}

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
}
