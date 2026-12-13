#![forbid(unsafe_code)]

mod cost_matrix;
mod search;

pub use cost_matrix::{CostMatrix, RoomDecision};
pub use search::{Goal, SearchOpts, SearchResult, TerrainProvider, WorldPos, search};
