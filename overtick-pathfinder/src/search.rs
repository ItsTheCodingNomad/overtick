use std::{
    borrow::Cow,
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap},
};

use overtick_types::{Direction, Pos, ROOM_SIZE, RoomName, Terrain, TileTerrain};
use rustc_hash::FxHashMap;

use crate::cost_matrix::{CostMatrix, RoomDecision};

const MAX_ROOMS_HARD_CAP: usize = 64;
const TILE_COUNT: usize = 2500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WorldPos {
    pub room: RoomName,
    pub pos: Pos,
}

impl WorldPos {
    #[must_use]
    pub const fn new(room: RoomName, pos: Pos) -> Self {
        Self { room, pos }
    }

    #[must_use]
    pub const fn global_x(self) -> i32 {
        (self.room.wx as i32) * (ROOM_SIZE as i32) + (self.pos.x() as i32)
    }

    #[must_use]
    pub const fn global_y(self) -> i32 {
        (self.room.wy as i32) * (ROOM_SIZE as i32) + (self.pos.y() as i32)
    }

    #[must_use]
    pub const fn chebyshev_distance(self, other: Self) -> u32 {
        let dx = self.global_x().abs_diff(other.global_x());
        let dy = self.global_y().abs_diff(other.global_y());
        if dx > dy { dx } else { dy }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Goal {
    pub pos: WorldPos,
    pub range: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SearchOpts {
    pub plain_cost: u8,
    pub swamp_cost: u8,
    pub flee: bool,
    pub max_ops: u32,
    pub max_rooms: usize,
    pub max_cost: u32,
    pub heuristic_weight: f64,
}

impl Default for SearchOpts {
    fn default() -> Self {
        Self {
            plain_cost: 1,
            swamp_cost: 5,
            flee: false,
            max_ops: 2000,
            max_rooms: 16,
            max_cost: u32::MAX,
            heuristic_weight: 1.2,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchResult {
    pub path: Vec<WorldPos>,
    pub ops: u32,
    pub cost: u32,
    pub incomplete: bool,
}

pub trait TerrainProvider {
    fn terrain(&self, room: RoomName) -> Option<Cow<'_, Terrain>>;
}

impl TerrainProvider for BTreeMap<RoomName, Terrain> {
    fn terrain(&self, room: RoomName) -> Option<Cow<'_, Terrain>> {
        self.get(&room).map(Cow::Borrowed)
    }
}

#[derive(Debug, Clone, Copy)]
struct NodeRecord {
    room_idx: u8,
    tile: Pos,
    parent: Option<u32>,
    g: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct OpenEntry {
    f: u32,
    h: u32,
    node_idx: u32,
}

struct RoomSlot<'a> {
    name: RoomName,
    terrain: Cow<'a, Terrain>,
    matrix: Option<CostMatrix>,
    best_g: Box<[u32; TILE_COUNT]>,
    closed: Box<[bool; TILE_COUNT]>,
}

impl<'a> RoomSlot<'a> {
    fn new(name: RoomName, terrain: Cow<'a, Terrain>, matrix: Option<CostMatrix>) -> Self {
        Self {
            name,
            terrain,
            matrix,
            best_g: Box::new([u32::MAX; TILE_COUNT]),
            closed: Box::new([false; TILE_COUNT]),
        }
    }

    fn tile_cost(&self, pos: Pos, plain_cost: u8, swamp_cost: u8) -> Option<u32> {
        if let Some(ref m) = self.matrix {
            let v = m.get(pos);
            if v == CostMatrix::IMPASSABLE {
                return None;
            }
            if v > 0 {
                return Some(u32::from(v));
            }
        }
        match self.terrain.get(pos) {
            TileTerrain::Plain => Some(u32::from(plain_cost.clamp(1, 254))),
            TileTerrain::Swamp => Some(u32::from(swamp_cost.clamp(1, 254))),
            TileTerrain::Wall => None,
        }
    }
}

struct SearchState<'a, T: TerrainProvider, F: FnMut(RoomName) -> RoomDecision> {
    goals: &'a [Goal],
    opts: SearchOpts,
    terrains: &'a T,
    room_callback: F,
    room_limit: usize,
    room_map: FxHashMap<RoomName, Option<u8>>,
    rooms: Vec<RoomSlot<'a>>,
    nodes: Vec<NodeRecord>,
    open: BinaryHeap<Reverse<OpenEntry>>,
    best_h: u32,
    best_node: u32,
    ops: u32,
}

impl<'a, T: TerrainProvider, F: FnMut(RoomName) -> RoomDecision> SearchState<'a, T, F> {
    fn load_room(&mut self, room: RoomName) -> Option<u8> {
        if let Some(&slot) = self.room_map.get(&room) {
            return slot;
        }
        if self.rooms.len() >= self.room_limit {
            self.room_map.insert(room, None);
            return None;
        }
        let Some(terrain) = self.terrains.terrain(room) else {
            self.room_map.insert(room, None);
            return None;
        };
        let decision = (self.room_callback)(room);
        let matrix = match decision {
            RoomDecision::Blocked => {
                self.room_map.insert(room, None);
                return None;
            }
            RoomDecision::Default => None,
            RoomDecision::Matrix(m) => Some(m),
        };
        let idx = self.rooms.len() as u8;
        self.rooms.push(RoomSlot::new(room, terrain, matrix));
        self.room_map.insert(room, Some(idx));
        Some(idx)
    }

    fn heuristic(&self, wp: WorldPos) -> u32 {
        if self.opts.flee {
            self.goals
                .iter()
                .map(|g| g.range.saturating_sub(wp.chebyshev_distance(g.pos)))
                .max()
                .unwrap_or(0)
        } else {
            self.goals
                .iter()
                .map(|g| wp.chebyshev_distance(g.pos).saturating_sub(g.range))
                .min()
                .unwrap_or(0)
        }
    }

    fn weighted_h(&self, h: u32) -> u32 {
        (f64::from(h) * self.opts.heuristic_weight).floor() as u32
    }

    fn push_node(&mut self, room_idx: u8, tile: Pos, parent: Option<u32>, g: u32) -> u32 {
        let wp = WorldPos::new(self.rooms[usize::from(room_idx)].name, tile);
        let h = self.heuristic(wp);
        let f = g.saturating_add(self.weighted_h(h));
        let node_idx = self.nodes.len() as u32;
        self.nodes.push(NodeRecord { room_idx, tile, parent, g });
        self.rooms[usize::from(room_idx)].best_g[tile.index()] = g;
        self.open.push(Reverse(OpenEntry { f, h, node_idx }));
        node_idx
    }

    fn expand_node(&mut self, node_idx: u32) {
        let rec = self.nodes[node_idx as usize];
        let room_name = self.rooms[usize::from(rec.room_idx)].name;

        if rec.tile.is_edge() {
            let arrived_from_same_room =
                rec.parent.is_some_and(|p| self.nodes[p as usize].room_idx == rec.room_idx);
            if arrived_from_same_room {
                // Stepping onto an exit tile teleports out of this room; disallow walking along
                // the exit edge or bouncing back into the same room.
                self.expand_exit_jump(node_idx, room_name, rec);
                return;
            }
            if rec.parent.is_none() {
                self.expand_exit_jump(node_idx, room_name, rec);
            }
            for dir in Direction::ALL {
                if let Some(next_tile) = rec.tile.step(dir)
                    && !next_tile.is_edge()
                {
                    self.relax_neighbor(node_idx, rec.room_idx, next_tile, rec.g);
                }
            }
            return;
        }

        for dir in Direction::ALL {
            let Some(next_tile) = rec.tile.step(dir) else {
                continue;
            };
            self.relax_neighbor(node_idx, rec.room_idx, next_tile, rec.g);
        }
    }

    fn expand_exit_jump(&mut self, parent_idx: u32, room_name: RoomName, rec: NodeRecord) {
        let Some((adj_room, adj_tile)) = room_name.exit_transition(rec.tile) else {
            return;
        };
        let Some(adj_idx) = self.load_room(adj_room) else {
            return;
        };
        let slot = &self.rooms[usize::from(adj_idx)];
        if slot.closed[adj_tile.index()] || rec.g >= slot.best_g[adj_tile.index()] {
            return;
        }
        if slot.tile_cost(adj_tile, self.opts.plain_cost, self.opts.swamp_cost).is_none() {
            return;
        }
        self.push_node(adj_idx, adj_tile, Some(parent_idx), rec.g);
    }

    fn relax_neighbor(&mut self, parent_idx: u32, room_idx: u8, tile: Pos, parent_g: u32) {
        let slot = &self.rooms[usize::from(room_idx)];
        if slot.closed[tile.index()] {
            return;
        }
        let Some(step_cost) = slot.tile_cost(tile, self.opts.plain_cost, self.opts.swamp_cost)
        else {
            return;
        };
        let next_g = parent_g.saturating_add(step_cost);
        if next_g > self.opts.max_cost || next_g >= slot.best_g[tile.index()] {
            return;
        }
        self.push_node(room_idx, tile, Some(parent_idx), next_g);
    }

    fn reconstruct(&self, end_idx: u32) -> (Vec<WorldPos>, u32) {
        let cost = self.nodes[end_idx as usize].g;
        let mut path = Vec::new();
        let mut cur = Some(end_idx);
        while let Some(idx) = cur {
            let rec = self.nodes[idx as usize];
            if rec.parent.is_some() {
                path.push(WorldPos::new(self.rooms[usize::from(rec.room_idx)].name, rec.tile));
            }
            cur = rec.parent;
        }
        path.reverse();
        (path, cost)
    }

    fn run(mut self, origin: WorldPos) -> SearchResult {
        if self.goals.is_empty() {
            return SearchResult { path: Vec::new(), ops: 0, cost: 0, incomplete: false };
        }
        let Some(start_room) = self.load_room(origin.room) else {
            return SearchResult { path: Vec::new(), ops: 0, cost: 0, incomplete: true };
        };
        let start_h = self.heuristic(origin);
        if start_h == 0 {
            return SearchResult { path: Vec::new(), ops: 0, cost: 0, incomplete: false };
        }
        self.best_h = start_h;
        self.push_node(start_room, origin.pos, None, 0);

        while let Some(Reverse(entry)) = self.open.pop() {
            let rec = self.nodes[entry.node_idx as usize];
            let slot = &mut self.rooms[usize::from(rec.room_idx)];
            if slot.closed[rec.tile.index()] {
                continue;
            }
            slot.closed[rec.tile.index()] = true;

            if entry.h == 0 {
                let (path, cost) = self.reconstruct(entry.node_idx);
                return SearchResult { path, ops: self.ops, cost, incomplete: false };
            }
            if entry.h < self.best_h {
                self.best_h = entry.h;
                self.best_node = entry.node_idx;
            }
            if self.ops >= self.opts.max_ops {
                break;
            }
            self.ops += 1;
            self.expand_node(entry.node_idx);
        }

        let (path, cost) = self.reconstruct(self.best_node);
        SearchResult { path, ops: self.ops, cost, incomplete: true }
    }
}

/// Runs Screeps-compatible weighted A* pathfinding across one or more rooms.
pub fn search<T, F>(
    origin: WorldPos,
    goals: &[Goal],
    opts: &SearchOpts,
    terrains: &T,
    room_callback: F,
) -> SearchResult
where
    T: TerrainProvider,
    F: FnMut(RoomName) -> RoomDecision,
{
    let room_limit = opts.max_rooms.clamp(1, MAX_ROOMS_HARD_CAP);
    let clamped_opts = SearchOpts {
        plain_cost: opts.plain_cost.clamp(1, 254),
        swamp_cost: opts.swamp_cost.clamp(1, 254),
        flee: opts.flee,
        max_ops: opts.max_ops.max(1),
        max_rooms: room_limit,
        max_cost: opts.max_cost,
        heuristic_weight: if opts.heuristic_weight.is_finite() {
            opts.heuristic_weight.clamp(1.0, 9.0)
        } else {
            1.2
        },
    };
    let state = SearchState {
        goals,
        opts: clamped_opts,
        terrains,
        room_callback,
        room_limit,
        room_map: FxHashMap::default(),
        rooms: Vec::with_capacity(room_limit.min(8)),
        nodes: Vec::with_capacity(256),
        open: BinaryHeap::with_capacity(256),
        best_h: u32::MAX,
        best_node: 0,
        ops: 0,
    };
    state.run(origin)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use overtick_types::{Pos, RoomName, Terrain, TileTerrain};

    use super::{Goal, SearchOpts, WorldPos, search};
    use crate::cost_matrix::{CostMatrix, RoomDecision};

    fn room(name: &str) -> RoomName {
        name.parse().unwrap()
    }

    fn pos(x: u8, y: u8) -> Pos {
        Pos::new(x, y).unwrap()
    }

    #[test]
    fn avoids_swamp_and_walls_and_prefers_road_over_wall() {
        let r = room("W1N1");
        let mut terrain = Terrain::plain();
        // Vertical wall at x=12, y=8..=12; road at (12, 10) overrides wall!
        for y in 8..=12 {
            terrain.set(pos(12, y), TileTerrain::Wall);
        }
        terrain.set(pos(11, 10), TileTerrain::Swamp);
        let mut terrains = BTreeMap::new();
        terrains.insert(r, terrain);

        let mut cm = CostMatrix::new();
        cm.set(pos(12, 10), 1);

        let res = search(
            WorldPos::new(r, pos(10, 10)),
            &[Goal { pos: WorldPos::new(r, pos(14, 10)), range: 0 }],
            &SearchOpts::default(),
            &terrains,
            |_| RoomDecision::Matrix(cm.clone()),
        );
        assert!(!res.incomplete);
        assert_eq!(res.path.last().copied(), Some(WorldPos::new(r, pos(14, 10))));
        assert!(res.path.contains(&WorldPos::new(r, pos(12, 10))));
        // Going around swamp (11,9) -> (12,10) -> (13,10) -> (14,10) costs 4 instead of 8 through swamp!
        assert_eq!(res.cost, 4);
    }

    #[test]
    fn crosses_room_boundaries_and_respects_blocked_rooms() {
        let w1n1 = room("W1N1");
        let w0n1 = room("W0N1");
        let mut terrains = BTreeMap::new();
        terrains.insert(w1n1, Terrain::plain());
        terrains.insert(w0n1, Terrain::plain());

        let origin = WorldPos::new(w1n1, pos(47, 25));
        let goal = Goal { pos: WorldPos::new(w0n1, pos(2, 25)), range: 0 };

        let ok =
            search(origin, &[goal], &SearchOpts::default(), &terrains, |_| RoomDecision::Default);
        assert!(!ok.incomplete);
        assert_eq!(ok.path.last().copied(), Some(goal.pos));
        assert_eq!(ok.cost, 4);
        let crossed = ok.path.windows(2).any(|w| {
            w[0].room == w1n1
                && w[0].pos.x() == 49
                && w[1].room == w0n1
                && w[1].pos.x() == 0
                && w[0].pos.y() == w[1].pos.y()
        });
        assert!(crossed, "expected room boundary crossing, got {:?}", ok.path);

        // With walls blocking all exits except y=25, path must cross exactly at (49,25) -> (0,25)
        let mut walled = Terrain::plain();
        for y in 0..50 {
            if y != 25 {
                walled.set(pos(49, y), TileTerrain::Wall);
            }
        }
        terrains.insert(w1n1, walled);
        let forced =
            search(origin, &[goal], &SearchOpts::default(), &terrains, |_| RoomDecision::Default);
        assert!(!forced.incomplete);
        assert!(forced.path.contains(&WorldPos::new(w1n1, pos(49, 25))));
        assert!(forced.path.contains(&WorldPos::new(w0n1, pos(0, 25))));

        let blocked = search(origin, &[goal], &SearchOpts::default(), &terrains, |rn| {
            if rn == w0n1 { RoomDecision::Blocked } else { RoomDecision::Default }
        });
        assert!(blocked.incomplete);
        assert!(blocked.path.iter().all(|wp| wp.room == w1n1));
    }

    #[test]
    fn flee_moves_outside_threat_range() {
        let r = room("W1N1");
        let mut terrains = BTreeMap::new();
        terrains.insert(r, Terrain::plain());

        let origin = WorldPos::new(r, pos(25, 25));
        let threat = WorldPos::new(r, pos(26, 25));
        let opts = SearchOpts { flee: true, ..SearchOpts::default() };

        let res = search(origin, &[Goal { pos: threat, range: 5 }], &opts, &terrains, |_| {
            RoomDecision::Default
        });
        assert!(!res.incomplete);
        let dest = res.path.last().copied().unwrap();
        assert!(dest.chebyshev_distance(threat) >= 5);
        assert_eq!(res.path.len(), 4);
    }

    #[test]
    fn max_ops_returns_best_incomplete_path() {
        let r = room("W1N1");
        let mut terrains = BTreeMap::new();
        terrains.insert(r, Terrain::plain());

        let opts = SearchOpts { max_ops: 5, ..SearchOpts::default() };
        let res = search(
            WorldPos::new(r, pos(5, 5)),
            &[Goal { pos: WorldPos::new(r, pos(45, 45)), range: 0 }],
            &opts,
            &terrains,
            |_| RoomDecision::Default,
        );
        assert!(res.incomplete);
        assert_eq!(res.ops, 5);
        assert!(!res.path.is_empty());
    }

    #[test]
    fn forbids_sliding_along_exit_edges_and_clamps_costs() {
        let r = room("W1N1");
        let mut terrain = Terrain::plain();
        // Wall at x=48 from y=20..=30 blocks interior passage; open exit edge at x=49 must NOT
        // let a creep walk along (49,25) -> (49,26) -> ... to bypass the wall!
        for y in 20..=30 {
            terrain.set(pos(48, y), TileTerrain::Wall);
        }
        let mut terrains = BTreeMap::new();
        terrains.insert(r, terrain);

        let res = search(
            WorldPos::new(r, pos(47, 24)),
            &[Goal { pos: WorldPos::new(r, pos(47, 27)), range: 0 }],
            &SearchOpts {
                plain_cost: 255,
                swamp_cost: 0,
                heuristic_weight: f64::NAN,
                max_rooms: 1,
                ..SearchOpts::default()
            },
            &terrains,
            |_| RoomDecision::Default,
        );
        assert!(!res.incomplete);
        assert!(res.path.iter().all(|wp| !wp.pos.is_edge()));
    }
}
