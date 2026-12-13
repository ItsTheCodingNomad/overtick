use overtick_types::{Intent, UserId, constants::INTENT_CPU_COST};

use crate::state::{RoomState, TerminalTransfer, World};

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
    /// Optional extra room-level intents injected by a mod (e.g. Season 12 Highway Keepers).
    fn extra_room_intents(&self, _room: &RoomState, _time: u32, _out: &mut Vec<(UserId, Intent)>) {}
    fn post_room_tick(&self, _room: &mut RoomState, _time: u32) {}
    /// Optional cross-room terminal send filter (e.g. Season 12 `ownTerminalsOnly`).
    fn allow_terminal_send(&self, _world: &World, _send: &TerminalTransfer) -> bool {
        true
    }
    fn post_global_tick(&self, _world: &mut World) {}
}

#[derive(Debug, Default, Clone, Copy)]
pub struct NoopMod;

impl RuleMod for NoopMod {}

/// Composes an ordered slice of `RuleMod`s into a single `RuleMod`.
pub struct ChainedMod<'a>(pub &'a [&'a dyn RuleMod]);

impl std::fmt::Debug for ChainedMod<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("ChainedMod").field(&self.0.len()).finish()
    }
}

impl RuleMod for ChainedMod<'_> {
    fn pre_room_tick(&self, room: &mut RoomState, time: u32) {
        for m in self.0 {
            m.pre_room_tick(room, time);
        }
    }

    fn extra_room_intents(&self, room: &RoomState, time: u32, out: &mut Vec<(UserId, Intent)>) {
        for m in self.0 {
            m.extra_room_intents(room, time, out);
        }
    }

    fn post_room_tick(&self, room: &mut RoomState, time: u32) {
        for m in self.0 {
            m.post_room_tick(room, time);
        }
    }

    fn allow_terminal_send(&self, world: &World, send: &TerminalTransfer) -> bool {
        self.0.iter().all(|m| m.allow_terminal_send(world, send))
    }

    fn post_global_tick(&self, world: &mut World) {
        for m in self.0 {
            m.post_global_tick(world);
        }
    }
}
