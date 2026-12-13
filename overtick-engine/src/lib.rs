#![forbid(unsafe_code)]

pub mod director;
pub mod meter;
pub mod processor;
pub mod runtime;
pub mod state;
pub mod validate;
pub mod worldgen;

pub use director::{DirectorConfig, WorldDirectorMod};
pub use meter::{CpuMeter, IntentBudgetMeter, NoopMod, RuleMod, UnlimitedMeter};
pub use runtime::{Bot, IntentSink, SimRunner, SimTickStats, WorldSnapshot};
pub use state::{CreepExit, Outbox, RoomState, TerminalTransfer, TickReport, UserState, World};
pub use validate::{
    GlobalValidationCtx, IntentValidationCtx, validate_global_intent,
    validate_global_intent_snapshot, validate_intent, validate_intent_with_network,
};
pub use worldgen::{RoomKind, SectorConfig, classify_room, generate_sector_world};
