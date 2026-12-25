#![cfg_attr(not(target_arch = "wasm32"), forbid(unsafe_code))]

pub mod blackbox;
#[cfg(target_arch = "wasm32")]
pub mod host;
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

    /// `wasm32` only: called from the panic hook, before the instance traps and loses its heap.
    ///
    /// What the tick already flushed stands; what it only queued is gone. `out` starts empty,
    /// skips local validation and is flushed on return. The bot itself is still borrowed by the
    /// tick that panicked, so anything to save has to be in a `static`. A hook the bot sets
    /// replaces this one.
    fn on_panic(info: &std::panic::PanicHookInfo<'_>, out: &mut TickOut<'_>)
    where
        Self: Sized,
    {
        out.log(&info.to_string());
    }

    /// `wasm32` only: called when the host has handed over the frame and nothing is decoded yet,
    /// to tell the host's share of [`host::cpu_used`] from the decode's.
    fn before_decode()
    where
        Self: Sized,
    {
    }
}
