use overtick_types::constants::INTENT_CPU_COST;

use crate::state::{RoomState, World};

/// Pluggable CPU accounting interface shared across Native, Wasmtime, and V8 runtimes.
pub trait CpuMeter {
    fn charge_intent(&mut self);
    fn used(&self) -> f64;
    fn limit(&self) -> f64;
    fn is_exhausted(&self) -> bool {
        self.used() >= self.limit()
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct UnlimitedMeter {
    intents: u32,
}

impl UnlimitedMeter {
    #[must_use]
    pub const fn intents(&self) -> u32 {
        self.intents
    }
}

impl CpuMeter for UnlimitedMeter {
    fn charge_intent(&mut self) {
        self.intents += 1;
    }

    fn used(&self) -> f64 {
        f64::from(self.intents) * INTENT_CPU_COST
    }

    fn limit(&self) -> f64 {
        f64::INFINITY
    }

    fn is_exhausted(&self) -> bool {
        false
    }
}

#[derive(Debug, Clone, Copy)]
pub struct IntentBudgetMeter {
    used: f64,
    limit: f64,
}

impl IntentBudgetMeter {
    #[must_use]
    pub const fn new(limit: f64) -> Self {
        Self { used: 0.0, limit }
    }

    pub fn charge_compute(&mut self, cpu: f64) {
        self.used += cpu.max(0.0);
    }
}

impl CpuMeter for IntentBudgetMeter {
    fn charge_intent(&mut self) {
        self.used += INTENT_CPU_COST;
    }

    fn used(&self) -> f64 {
        self.used
    }

    fn limit(&self) -> f64 {
        self.limit
    }
}

/// Lifecycle hook for Season rules and custom mods.
pub trait RuleMod: Send + Sync {
    fn pre_room_tick(&self, _room: &mut RoomState, _time: u32) {}
    fn post_room_tick(&self, _room: &mut RoomState, _time: u32) {}
    fn post_global_tick(&self, _world: &mut World) {}
}

#[derive(Debug, Default, Clone, Copy)]
pub struct NoopMod;

impl RuleMod for NoopMod {}
