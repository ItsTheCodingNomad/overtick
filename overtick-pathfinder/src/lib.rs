#![forbid(unsafe_code)]

mod coords;
mod cost_matrix;
mod driver;
mod heap;
mod jps;
mod search;

pub use cost_matrix::{CostMatrix, RoomDecision};
pub use driver::{DriverOpts, goal_range};
pub use search::{
    Goal, PathFinder, SearchAbort, SearchOpts, SearchResult, TerrainProvider, WorldPos, search,
    search_checked,
};
