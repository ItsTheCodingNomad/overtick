#![forbid(unsafe_code)]

mod coords;
mod cost_matrix;
mod heap;
mod jps;
mod search;

pub use cost_matrix::{CostMatrix, RoomDecision};
pub use search::{
    Goal, PathFinder, SearchAbort, SearchOpts, SearchResult, TerrainProvider, WorldPos, search,
    search_checked,
};
