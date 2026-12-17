//! `screeps::pathfinder`, searched inside wasm by `overtick-pathfinder`: swap the `use` and a
//! search gives the official result without leaving wasm, save for terrain once per room.

use std::{borrow::Cow, cell::RefCell};

pub use overtick_pathfinder::CostMatrix;
use overtick_pathfinder::{
    DriverOpts, Goal, RoomDecision, SearchAbort, TerrainProvider, goal_range,
};
use overtick_types::Terrain;
use rustc_hash::FxHashMap;
use screeps::{LocalCostMatrix, LocalRoomTerrain, Position, RoomName};

use crate::convert;

/// What a room callback gives the search for one room.
#[derive(Debug, Clone, Default)]
pub enum MultiRoomCostResult<'a> {
    CostMatrix(Cow<'a, CostMatrix>),
    Impassable,
    #[default]
    Default,
}

impl From<CostMatrix> for MultiRoomCostResult<'_> {
    fn from(m: CostMatrix) -> Self {
        Self::CostMatrix(Cow::Owned(m))
    }
}

impl<'a> From<&'a CostMatrix> for MultiRoomCostResult<'a> {
    fn from(m: &'a CostMatrix) -> Self {
        Self::CostMatrix(Cow::Borrowed(m))
    }
}

impl From<&LocalCostMatrix> for MultiRoomCostResult<'_> {
    fn from(m: &LocalCostMatrix) -> Self {
        convert::cost_matrix(m).into()
    }
}

impl From<&screeps::CostMatrix> for MultiRoomCostResult<'_> {
    fn from(m: &screeps::CostMatrix) -> Self {
        (&LocalCostMatrix::from(m)).into()
    }
}

#[derive(Debug, Clone)]
pub struct SearchOptions<F> {
    callback: F,
    opts: DriverOpts,
}

impl Default for SearchOptions<fn(RoomName) -> MultiRoomCostResult<'static>> {
    fn default() -> Self {
        Self::new(|_| MultiRoomCostResult::Default)
    }
}

impl<F> SearchOptions<F> {
    #[must_use]
    pub fn new(callback: F) -> Self {
        Self { callback, opts: DriverOpts::default() }
    }

    #[must_use]
    pub fn room_callback<F2>(self, callback: F2) -> SearchOptions<F2> {
        SearchOptions { callback, opts: self.opts }
    }

    #[must_use]
    pub fn plain_cost(mut self, cost: u8) -> Self {
        self.opts.plain_cost = Some(cost.into());
        self
    }

    #[must_use]
    pub fn swamp_cost(mut self, cost: u8) -> Self {
        self.opts.swamp_cost = Some(cost.into());
        self
    }

    #[must_use]
    pub fn flee(mut self, flee: bool) -> Self {
        self.opts.flee = Some(flee);
        self
    }

    #[must_use]
    pub fn max_ops(mut self, ops: u32) -> Self {
        self.opts.max_ops = Some(ops.into());
        self
    }

    #[must_use]
    pub fn max_rooms(mut self, rooms: u8) -> Self {
        self.opts.max_rooms = Some(rooms.into());
        self
    }

    #[must_use]
    pub fn max_cost(mut self, cost: f64) -> Self {
        self.opts.max_cost = Some(cost);
        self
    }

    #[must_use]
    pub fn heuristic_weight(mut self, weight: f64) -> Self {
        self.opts.heuristic_weight = Some(weight);
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchGoal {
    pos: Position,
    range: u32,
}

impl SearchGoal {
    #[must_use]
    pub fn new(pos: Position, range: u32) -> Self {
        Self { pos, range }
    }

    #[must_use]
    pub fn pos(&self) -> Position {
        self.pos
    }

    #[must_use]
    pub fn range(&self) -> u32 {
        self.range
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchResults {
    path: Vec<Position>,
    ops: u32,
    cost: u32,
    incomplete: bool,
}

impl SearchResults {
    #[must_use]
    pub fn path(&self) -> Vec<Position> {
        self.path.clone()
    }

    #[must_use]
    pub fn into_path(self) -> Vec<Position> {
        self.path
    }

    #[must_use]
    pub fn ops(&self) -> u32 {
        self.ops
    }

    #[must_use]
    pub fn cost(&self) -> u32 {
        self.cost
    }

    #[must_use]
    pub fn incomplete(&self) -> bool {
        self.incomplete
    }
}

/// The game's terrain, read from it once per room and kept for the life of the wasm instance.
#[derive(Debug, Clone, Copy, Default)]
pub struct GameTerrain;

thread_local! {
    // Lookup-only; leaked because terrain never changes and outlives every search.
    static TERRAIN: RefCell<FxHashMap<overtick_types::RoomName, &'static Terrain>> =
        RefCell::default();
}

impl TerrainProvider for GameTerrain {
    fn terrain(&self, room: overtick_types::RoomName) -> Option<Cow<'_, Terrain>> {
        if let Some(t) = TERRAIN.with_borrow(|m| m.get(&room).copied()) {
            return Some(Cow::Borrowed(t));
        }
        let raw = screeps::game::map::get_room_terrain(convert::screeps_room_name(room)?)?;
        let t: &'static Terrain =
            Box::leak(Box::new(convert::terrain(&LocalRoomTerrain::from(raw))));
        TERRAIN.with_borrow_mut(|m| m.insert(room, t));
        Some(Cow::Borrowed(t))
    }
}

/// A search's memory and terrain, kept between searches.
#[derive(Debug, Default)]
pub struct PathFinder<T = GameTerrain> {
    core: overtick_pathfinder::PathFinder,
    terrain: T,
}

impl<T: TerrainProvider> PathFinder<T> {
    #[must_use]
    pub fn with_terrain(terrain: T) -> Self {
        Self { core: overtick_pathfinder::PathFinder::new(), terrain }
    }

    pub fn search<'a, F>(
        &mut self,
        from: Position,
        to: Position,
        range: u32,
        options: Option<SearchOptions<F>>,
    ) -> SearchResults
    where
        F: FnMut(RoomName) -> MultiRoomCostResult<'a>,
    {
        self.search_many(from, [SearchGoal::new(to, range)], options)
    }

    /// Like `screeps::pathfinder::search_many`, a room without terrain throws its `Error`.
    pub fn search_many<'a, F>(
        &mut self,
        from: Position,
        to: impl IntoIterator<Item = SearchGoal>,
        options: Option<SearchOptions<F>>,
    ) -> SearchResults
    where
        F: FnMut(RoomName) -> MultiRoomCostResult<'a>,
    {
        thrown(self.checked(from, to, options))
    }

    fn checked<'a, F>(
        &mut self,
        from: Position,
        to: impl IntoIterator<Item = SearchGoal>,
        options: Option<SearchOptions<F>>,
    ) -> Result<SearchResults, SearchAbort>
    where
        F: FnMut(RoomName) -> MultiRoomCostResult<'a>,
    {
        let goals: Vec<Goal> = to
            .into_iter()
            .filter_map(|g| {
                let range = goal_range(g.range.into());
                convert::world_pos(g.pos).map(|pos| Goal { pos, range })
            })
            .collect();
        // `PathFinder.search` in `@screeps/engine` answers no goals before the driver sees them.
        let (Some(origin), false) = (convert::world_pos(from), goals.is_empty()) else {
            return Ok(SearchResults::default());
        };
        let (opts, mut callback) = match options {
            Some(o) => (o.opts.resolve(), Some(o.callback)),
            None => (DriverOpts::default().resolve(), None),
        };
        let res = self.core.search_checked(origin, &goals, &opts, &self.terrain, |room| {
            let decision = match (&mut callback, convert::screeps_room_name(room)) {
                (Some(cb), Some(name)) => cb(name),
                (None, Some(_)) => MultiRoomCostResult::Default,
                (_, None) => MultiRoomCostResult::Impassable,
            };
            match decision {
                MultiRoomCostResult::CostMatrix(m) => RoomDecision::Matrix(m),
                MultiRoomCostResult::Impassable => RoomDecision::Blocked,
                MultiRoomCostResult::Default => RoomDecision::Default,
            }
        })?;
        Ok(SearchResults {
            path: res.path.into_iter().filter_map(convert::position).collect(),
            ops: res.ops,
            cost: res.cost,
            incomplete: res.incomplete,
        })
    }
}

/// Throws only once every borrow is released: a JS exception unwinds no Rust frame.
fn thrown(res: Result<SearchResults, SearchAbort>) -> SearchResults {
    match res {
        Ok(res) => res,
        Err(SearchAbort::MissingTerrain(_)) => {
            wasm_bindgen::throw_str(SearchAbort::MISSING_TERRAIN)
        }
        // No callback here answers `RoomDecision::Abort`.
        Err(SearchAbort::CallbackAborted) => {
            SearchResults { incomplete: true, ..SearchResults::default() }
        }
    }
}

impl PathFinder {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

thread_local!(static FINDER: RefCell<PathFinder> = RefCell::default());

/// `screeps::pathfinder::search`.
pub fn search<'a, F>(
    from: Position,
    to: Position,
    range: u32,
    options: Option<SearchOptions<F>>,
) -> SearchResults
where
    F: FnMut(RoomName) -> MultiRoomCostResult<'a>,
{
    search_many(from, [SearchGoal::new(to, range)], options)
}

/// `screeps::pathfinder::search_many`.
pub fn search_many<'a, F>(
    from: Position,
    to: impl IntoIterator<Item = SearchGoal>,
    options: Option<SearchOptions<F>>,
) -> SearchResults
where
    F: FnMut(RoomName) -> MultiRoomCostResult<'a>,
{
    thrown(FINDER.with(|f| match f.try_borrow_mut() {
        Ok(mut finder) => finder.checked(from, to, options),
        // A search from inside a room callback gets memory of its own.
        Err(_) => PathFinder::new().checked(from, to, options),
    }))
}
