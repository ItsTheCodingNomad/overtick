#![forbid(unsafe_code)]

pub mod meter;
pub mod processor;
pub mod runtime;
pub mod state;
pub mod validate;

pub use meter::{CpuMeter, IntentBudgetMeter, NoopMod, RuleMod, UnlimitedMeter};
pub use runtime::{Bot, IntentSink, SimRunner, SimTickStats, WorldSnapshot};
pub use state::{CreepExit, Outbox, RoomState, TerminalTransfer, TickReport, UserState, World};
pub use validate::{IntentValidationCtx, validate_intent};
