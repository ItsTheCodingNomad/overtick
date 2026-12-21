#![cfg_attr(not(target_arch = "wasm32"), forbid(unsafe_code))]

pub mod blackbox;
#[cfg(feature = "native")]
pub mod native;
pub mod out;
pub mod view;
pub mod wasm_abi;

pub use blackbox::BlackboxConfig;
#[cfg(feature = "native")]
pub use native::{NativeBotAdapter, NativeReadBackend, NativeWriteBackend};
pub use out::{CreepCmd, MarketCmd, RoomCmd, SpawnCmd, TickOut, TowerCmd, WriteBackend};
pub use overtick_pathfinder::{
    self as pathfinder, CostMatrix, Goal, PathFinder, RoomDecision, SearchOpts, SearchResult,
    TerrainProvider, WorldPos,
};
#[cfg(feature = "local-validate")]
pub use overtick_rules as rules;
pub use overtick_types::{self as types, *};
pub use overtick_wire as wire;
pub use view::{CreepView, ReadBackend, RoomView, WorldView};

/// Tri-target Rust bot trait: write once, run zero-copy on Native `SimRunner`,
/// inside `overtick-server` (Wasmtime), or on Official Screeps (`overtick-bridge-js`).
pub trait ScreepsBot {
    fn tick(&mut self, world: &WorldView<'_>, out: &mut TickOut<'_>);
}
