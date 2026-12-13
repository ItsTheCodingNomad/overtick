#![cfg_attr(not(target_arch = "wasm32"), forbid(unsafe_code))]

pub mod ctx;
#[cfg(feature = "native")]
pub mod native;
pub mod wasm_abi;

pub use ctx::{GameCtx, HostBackend};
#[cfg(feature = "native")]
pub use native::{NativeBackend, NativeBotAdapter};
pub use overtick_pathfinder::{
    self as pathfinder, CostMatrix, Goal, RoomDecision, SearchOpts, SearchResult, TerrainProvider,
    WorldPos,
};
pub use overtick_types::{self as types, *};

/// Dual-target bot trait: write once, run zero-copy on Native `SimRunner` or inside Wasmtime.
pub trait SdkBot {
    fn tick(&mut self, ctx: &mut GameCtx<'_>);
}
