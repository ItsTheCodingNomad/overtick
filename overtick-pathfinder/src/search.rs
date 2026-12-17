use std::{borrow::Cow, cmp::Ordering, collections::BTreeMap};

use overtick_types::{Pos, ROOM_SIZE, RoomName, Terrain};
use rustc_hash::FxHashMap;

use crate::{
    coords::{
        MAX_ROOMS_HARD_CAP, OBSTACLE, TILE_COUNT, WALL, WPos, is_border_pos, room_name_from_plane,
        tile_cost,
    },
    cost_matrix::{CostMatrix, RoomDecision},
    heap::{Heap, OpenClosed},
    jps::{
        ALL_OBSTACLE, JumpGoal, JumpRoom, border_neighbors, heuristic, is_blocked_edge_step,
        jump_in_room,
    },
};

const BLOCKED_ROOM: u8 = u8::MAX;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchAbort {
    CallbackAborted,
    MissingTerrain(RoomName),
}

impl SearchAbort {
    /// What official `PathFinder.search` throws, as `Error`, for [`Self::MissingTerrain`].
    pub const MISSING_TERRAIN: &str = "Could not load terrain data";
}

pub trait TerrainProvider {
    fn terrain(&self, room: RoomName) -> Option<Cow<'_, Terrain>>;
}

impl TerrainProvider for BTreeMap<RoomName, Terrain> {
    fn terrain(&self, room: RoomName) -> Option<Cow<'_, Terrain>> {
        self.get(&room).map(Cow::Borrowed)
    }
}

/// A search's memory, kept between searches so a later one allocates nothing it has had before.
#[derive(Default)]
struct Buffers {
    // Lookup-only map (never iterated) so room allocation order remains strictly deterministic.
    room_map: FxHashMap<(u32, u32), u8>,
    rooms: Vec<RoomBase>,
    costs: Vec<[u8; TILE_COUNT]>,
    parents: Vec<u32>,
    open_closed: OpenClosed,
    heap: Heap,
    /// Each terrain byte's four tile costs under the `look_table` they were made for.
    quads: ([u8; 4], Vec<[u8; 4]>),
}

/// `search` and `search_checked` with their memory kept: one per thread that searches often.
#[derive(Default)]
pub struct PathFinder(Buffers);

impl std::fmt::Debug for PathFinder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PathFinder")
    }
}

impl PathFinder {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Like [`search`], reusing this finder's memory.
    pub fn search<'m, T, F>(
        &mut self,
        origin: WorldPos,
        goals: &[Goal],
        opts: &SearchOpts,
        terrains: &T,
        room_callback: F,
    ) -> SearchResult
    where
        T: TerrainProvider,
        F: FnMut(RoomName) -> RoomDecision<'m>,
    {
        run_search(&mut self.0, origin, goals, opts, terrains, room_callback, false).unwrap_or_else(
            |_| SearchResult { path: Vec::new(), ops: 0, cost: 0, incomplete: true },
        )
    }

    /// Like [`search_checked`], reusing this finder's memory.
    pub fn search_checked<'m, T, F>(
        &mut self,
        origin: WorldPos,
        goals: &[Goal],
        opts: &SearchOpts,
        terrains: &T,
        room_callback: F,
    ) -> Result<SearchResult, SearchAbort>
    where
        T: TerrainProvider,
        F: FnMut(RoomName) -> RoomDecision<'m>,
    {
        run_search(&mut self.0, origin, goals, opts, terrains, room_callback, true)
    }
}

#[derive(Clone, Copy)]
struct RoomBase {
    base_x: u32,
    base_y: u32,
}

struct StepCtx {
    around: Option<[[u32; 3]; 3]>,
    pos: WPos,
    index: u32,
    g_cost: u32,
    cost: u32,
}

struct SearchState<'a, 'm, T: TerrainProvider, F: FnMut(RoomName) -> RoomDecision<'m>> {
    goals: Vec<JumpGoal>,
    opts: SearchOpts,
    look_table: [u8; 4],
    terrains: &'a T,
    room_callback: F,
    hot: (u32, u32, usize),
    buf: &'a mut Buffers,
    abort_on_missing_terrain: bool,
    abort: Option<SearchAbort>,
}

impl<'m, T: TerrainProvider, F: FnMut(RoomName) -> RoomDecision<'m>> SearchState<'_, 'm, T, F> {
    fn prepare_origin(&mut self, origin: WPos) -> Result<Option<u32>, SearchAbort> {
        if self.room_index(origin) == 0 {
            if let Some(err) = self.abort {
                return Err(err);
            }
            return Ok(None);
        }
        Ok(self.index_from_pos(origin))
    }

    fn run(mut self, origin: WorldPos) -> Result<SearchResult, SearchAbort> {
        if self.goals.is_empty() {
            return Ok(SearchResult { path: Vec::new(), ops: 0, cost: 0, incomplete: false });
        }
        let origin = WPos::from_world(origin);
        if heuristic(&self.goals, self.opts.flee, origin) == 0 {
            return Ok(SearchResult { path: Vec::new(), ops: 0, cost: 0, incomplete: false });
        }
        let Some(origin_idx) = self.prepare_origin(origin)? else {
            return Ok(SearchResult { path: Vec::new(), ops: 0, cost: 0, incomplete: true });
        };

        let mut ops_remaining = self.opts.max_ops;
        let mut min_node = origin_idx;
        let mut min_node_h = u32::MAX;
        let mut min_node_g = u32::MAX;

        // Official `pf.cc` leaves `origin` unclosed before `astar`.
        self.astar(origin_idx, origin, 0);
        if let Some(err) = self.abort {
            return Err(err);
        }

        while ops_remaining > 0
            && let Some((index, f_cost)) = self.buf.heap.pop()
        {
            self.buf.open_closed.close(index as usize);
            let pos = self.pos_from_index(index);
            let h_cost = heuristic(&self.goals, self.opts.flee, pos);
            let g_cost = f_cost.wrapping_sub(self.weighted(h_cost));

            if h_cost == 0 || h_cost < min_node_h {
                min_node = index;
                min_node_h = h_cost;
                min_node_g = g_cost;
                if h_cost == 0 {
                    break;
                }
            }
            if g_cost.saturating_add(h_cost) > self.opts.max_cost {
                break;
            }

            self.jps(index, pos, g_cost);
            if let Some(err) = self.abort {
                return Err(err);
            }
            ops_remaining -= 1;
        }

        let path = self.reconstruct(origin, min_node);
        Ok(SearchResult {
            path,
            ops: self.opts.max_ops - ops_remaining,
            cost: min_node_g,
            incomplete: min_node_h != 0,
        })
    }

    #[inline]
    fn weighted(&self, h: u32) -> u32 {
        (f64::from(h) * self.opts.heuristic_weight) as i64 as u32
    }

    #[inline]
    fn tile(&mut self, p: WPos) -> (usize, usize) {
        let x = p.x.wrapping_sub(self.hot.0);
        let y = p.y.wrapping_sub(self.hot.1);
        if x < 50 && y < 50 {
            return (self.hot.2, (x * 50 + y) as usize);
        }
        (self.room_index(p), ((p.x % 50) * 50 + (p.y % 50)) as usize)
    }

    fn room_index(&mut self, p: WPos) -> usize {
        let (rx, ry) = (p.x / 50, p.y / 50);
        let room = match self.buf.room_map.get(&(rx, ry)).copied() {
            Some(BLOCKED_ROOM) => 0,
            Some(v) => usize::from(v),
            None => self.alloc_room(rx, ry),
        };
        if room != 0 {
            self.hot = (rx * 50, ry * 50, room);
        }
        room
    }

    #[cold]
    fn alloc_room(&mut self, rx: u32, ry: u32) -> usize {
        if self.abort.is_some() || self.buf.rooms.len() >= self.opts.max_rooms {
            return 0;
        }
        let Some(name) = room_name_from_plane(rx, ry) else {
            self.buf.room_map.insert((rx, ry), BLOCKED_ROOM);
            return 0;
        };
        let Some(terrain) = self.terrains.terrain(name) else {
            if self.abort_on_missing_terrain {
                self.abort = Some(SearchAbort::MissingTerrain(name));
            }
            self.buf.room_map.insert((rx, ry), BLOCKED_ROOM);
            return 0;
        };
        let matrix = match (self.room_callback)(name) {
            RoomDecision::Blocked => {
                self.buf.room_map.insert((rx, ry), BLOCKED_ROOM);
                return 0;
            }
            RoomDecision::Abort => {
                self.abort = Some(SearchAbort::CallbackAborted);
                self.buf.room_map.insert((rx, ry), BLOCKED_ROOM);
                return 0;
            }
            RoomDecision::Default => None,
            RoomDecision::Matrix(m) => Some(m),
        };

        let idx = self.buf.rooms.len();
        if self.buf.costs.len() == idx {
            self.buf.costs.push([0u8; TILE_COUNT]);
        }
        self.fill_room_costs(idx, &terrain, matrix.as_deref());
        self.buf.rooms.push(RoomBase { base_x: rx * 50, base_y: ry * 50 });
        if self.buf.parents.len() < (idx + 1) * TILE_COUNT {
            self.buf.parents.resize((idx + 1) * TILE_COUNT, 0);
        }
        self.buf.open_closed.room(idx);
        self.buf.heap.room(idx);

        let room_id = self.buf.rooms.len();
        self.buf.room_map.insert((rx, ry), room_id as u8);
        room_id
    }

    fn fill_room_costs(&mut self, idx: usize, terrain: &Terrain, matrix: Option<&CostMatrix>) {
        if self.buf.quads.0 != self.look_table {
            let table = self.look_table;
            self.buf.quads.0 = table;
            self.buf.quads.1 =
                (0..256).map(|b| std::array::from_fn(|k| table[(b >> (k * 2)) & 0b11])).collect();
        }
        let mut rows = [0u8; TILE_COUNT];
        for (four, &byte) in rows.as_chunks_mut::<4>().0.iter_mut().zip(terrain.as_bytes()) {
            *four = self.buf.quads.1[usize::from(byte)];
        }
        if let Some(m) = matrix {
            for (r, &c) in rows.iter_mut().zip(m.raw()) {
                *r = if c != 0 { c } else { *r };
            }
        }
        // `costs` is column-major: x outermost writes it in order.
        for (x, column) in self.buf.costs[idx].as_chunks_mut::<50>().0.iter_mut().enumerate() {
            for (y, c) in column.iter_mut().enumerate() {
                *c = rows[y * 50 + x];
            }
        }
    }

    #[inline]
    fn index_from_pos(&mut self, p: WPos) -> Option<u32> {
        let (room, i) = self.tile(p);
        if room == 0 {
            return None;
        }
        Some(((room - 1) * TILE_COUNT + i) as u32)
    }

    #[inline]
    fn pos_from_index(&self, index: u32) -> WPos {
        let room = self.buf.rooms[(index as usize) / TILE_COUNT];
        let coord = index % (TILE_COUNT as u32);
        WPos { x: coord / 50 + room.base_x, y: coord % 50 + room.base_y }
    }

    #[inline]
    fn look(&mut self, p: WPos) -> u32 {
        let (room, i) = self.tile(p);
        if room == 0 {
            return OBSTACLE;
        }
        tile_cost(self.buf.costs[room - 1][i])
    }

    fn push_node(&mut self, parent_index: u32, node: WPos, g_cost: u32) {
        if let Some(index) = self.index_from_pos(node) {
            self.push_index(parent_index, index, node, g_cost);
        }
    }

    #[inline]
    fn push_index(&mut self, parent_index: u32, index: u32, node: WPos, g_cost: u32) {
        if self.buf.open_closed.is_closed(index as usize) {
            return;
        }
        let h_cost = self.weighted(heuristic(&self.goals, self.opts.flee, node));
        let f_cost = h_cost.wrapping_add(g_cost);

        if self.buf.open_closed.is_open(index as usize) {
            if self.buf.heap.priority(index) > f_cost {
                self.buf.heap.update(index, f_cost);
                self.buf.parents[index as usize] = parent_index;
            }
        } else {
            self.buf.heap.insert(index, f_cost);
            self.buf.open_closed.open(index as usize);
            self.buf.parents[index as usize] = parent_index;
        }
    }

    // Official `pf.cc` plain 8-direction expansion used solely for the origin tile.
    fn astar(&mut self, index: u32, pos: WPos, g_cost: u32) {
        const DIRS: [(i32, i32); 8] =
            [(0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1)];
        for (dx, dy) in DIRS {
            let n = pos.add(dx, dy);
            if is_blocked_edge_step(pos, n) {
                continue;
            }
            let n_cost = self.look(n);
            if n_cost != OBSTACLE {
                self.push_node(index, n, g_cost.wrapping_add(n_cost));
            }
        }
    }

    fn costs_around(&self, index: u32) -> Option<[[u32; 3]; 3]> {
        let i = (index as usize) % TILE_COUNT;
        if !(1..49).contains(&(i / 50)) || !(1..49).contains(&(i % 50)) {
            return None;
        }
        let room = &self.buf.costs[(index as usize) / TILE_COUNT];
        let mut out = [[0; 3]; 3];
        for (x, col) in out.iter_mut().enumerate() {
            for (y, c) in col.iter_mut().enumerate() {
                *c = tile_cost(room[i + x * 50 + y - 51]);
            }
        }
        Some(out)
    }

    fn jps(&mut self, index: u32, pos: WPos, g_cost: u32) {
        let parent = self.pos_from_index(self.buf.parents[index as usize]);
        let dx = sign_diff(pos.x, parent.x);
        let dy = sign_diff(pos.y, parent.y);

        if let Some((neighbors, count)) = border_neighbors(pos, dx, dy).filter(|(_, c)| *c != 0) {
            for &n in &neighbors[..count] {
                let n_cost = self.look(n);
                if n_cost != OBSTACLE {
                    self.push_node(index, n, g_cost.wrapping_add(n_cost));
                }
            }
            return;
        }

        let around = self.costs_around(index);
        let border_dx = border_delta(pos.x);
        let border_dy = border_delta(pos.y);
        let cost = self.near(&around, pos, 0, 0);
        let ctx = StepCtx { around, pos, index, g_cost, cost };

        if dx != 0 {
            self.expand_axis(&ctx, dx, 0, border_dy);
        }
        if dy != 0 {
            self.expand_axis(&ctx, 0, dy, border_dx);
        }
        self.expand_forced(&ctx, dx, dy, border_dx, border_dy);
    }

    fn expand_axis(&mut self, ctx: &StepCtx, dx: i32, dy: i32, perp_border: i32) {
        let n_cost = self.near(&ctx.around, ctx.pos, dx, dy);
        if n_cost == OBSTACLE {
            return;
        }
        let next = ctx.pos.add(dx, dy);
        if perp_border == 0 {
            self.jump_neighbor(ctx, next, n_cost);
        } else {
            self.push_node(ctx.index, next, ctx.g_cost.wrapping_add(n_cost));
        }
    }

    fn expand_forced(&mut self, ctx: &StepCtx, dx: i32, dy: i32, border_dx: i32, border_dy: i32) {
        if dx != 0 && dy != 0 {
            self.expand_forced_diag(ctx, dx, dy);
        } else if dx != 0 {
            self.expand_forced_horizontal(ctx, dx, border_dy);
        } else {
            self.expand_forced_vertical(ctx, dy, border_dx);
        }
    }

    fn expand_forced_diag(&mut self, ctx: &StepCtx, dx: i32, dy: i32) {
        let n_cost = self.near(&ctx.around, ctx.pos, dx, dy);
        if n_cost != OBSTACLE {
            self.jump_neighbor(ctx, ctx.pos.add(dx, dy), n_cost);
        }
        if self.near(&ctx.around, ctx.pos, -dx, 0) != ctx.cost {
            self.forced(ctx, -dx, dy);
        }
        if self.near(&ctx.around, ctx.pos, 0, -dy) != ctx.cost {
            self.forced(ctx, dx, -dy);
        }
    }

    fn expand_forced_horizontal(&mut self, ctx: &StepCtx, dx: i32, border_dy: i32) {
        if border_dy == 1 || self.near(&ctx.around, ctx.pos, 0, 1) != ctx.cost {
            self.forced(ctx, dx, 1);
        }
        if border_dy == -1 || self.near(&ctx.around, ctx.pos, 0, -1) != ctx.cost {
            self.forced(ctx, dx, -1);
        }
    }

    fn expand_forced_vertical(&mut self, ctx: &StepCtx, dy: i32, border_dx: i32) {
        if border_dx == 1 || self.near(&ctx.around, ctx.pos, 1, 0) != ctx.cost {
            self.forced(ctx, 1, dy);
        }
        if border_dx == -1 || self.near(&ctx.around, ctx.pos, -1, 0) != ctx.cost {
            self.forced(ctx, -1, dy);
        }
    }

    #[inline]
    fn near(&mut self, around: &Option<[[u32; 3]; 3]>, pos: WPos, dx: i32, dy: i32) -> u32 {
        match around {
            Some(a) => a[(dx + 1) as usize][(dy + 1) as usize],
            None => self.look(pos.add(dx, dy)),
        }
    }

    #[inline]
    fn forced(&mut self, ctx: &StepCtx, dx: i32, dy: i32) {
        let n_cost = self.near(&ctx.around, ctx.pos, dx, dy);
        self.jump_neighbor(ctx, ctx.pos.add(dx, dy), n_cost);
    }

    fn jump_neighbor(&mut self, ctx: &StepCtx, neighbor: WPos, n_cost: u32) {
        if n_cost != ctx.cost || is_border_pos(neighbor.x) || is_border_pos(neighbor.y) {
            if n_cost != OBSTACLE {
                self.push_node(ctx.index, neighbor, ctx.g_cost.wrapping_add(n_cost));
            }
            return;
        }
        let dx = neighbor.x.wrapping_sub(ctx.pos.x) as i32;
        let dy = neighbor.y.wrapping_sub(ctx.pos.y) as i32;
        let Some((end, end_index, end_cost)) = self.jump(n_cost, neighbor, dx, dy) else {
            return;
        };
        let skipped = n_cost.wrapping_mul(ctx.pos.range_to(end).wrapping_sub(1));
        let next_g = ctx.g_cost.wrapping_add(skipped.wrapping_add(end_cost));
        self.push_index(ctx.index, end_index, end, next_g);
    }

    fn jump(&mut self, cost: u32, pos: WPos, dx: i32, dy: i32) -> Option<(WPos, u32, u32)> {
        let cost_byte = if cost == OBSTACLE { WALL } else { cost as u8 };
        let room = self.tile(pos).0;
        let r = if room == 0 {
            JumpRoom { costs: &ALL_OBSTACLE, base_x: (pos.x / 50) * 50, base_y: (pos.y / 50) * 50 }
        } else {
            let base = self.buf.rooms[room - 1];
            JumpRoom { costs: &self.buf.costs[room - 1], base_x: base.base_x, base_y: base.base_y }
        };
        let end = jump_in_room(&r, &self.goals, self.opts.flee, cost_byte, pos, dx, dy);
        if end.is_null() || room == 0 {
            return None;
        }
        let i = r.index(end);
        Some((end, ((room - 1) * TILE_COUNT + i) as u32, tile_cost(r.costs[i])))
    }

    fn reconstruct(&self, origin: WPos, end_node: u32) -> Vec<WorldPos> {
        let mut path = Vec::new();
        let mut index = end_node;
        let mut pos = self.pos_from_index(index);
        while pos != origin {
            if let Some(wp) = pos.to_world() {
                path.push(wp);
            }
            index = self.buf.parents[index as usize];
            let next = self.pos_from_index(index);
            if next.range_to(pos) > 1 {
                push_interpolated(&mut path, pos, next);
            }
            pos = next;
        }
        path.reverse();
        path
    }
}

fn push_interpolated(path: &mut Vec<WorldPos>, mut pos: WPos, next: WPos) {
    let dx = (i64::from(next.x) - i64::from(pos.x)).signum() as i32;
    let dy = (i64::from(next.y) - i64::from(pos.y)).signum() as i32;
    loop {
        pos = pos.add(dx, dy);
        if let Some(wp) = pos.to_world() {
            path.push(wp);
        }
        if pos.range_to(next) <= 1 {
            break;
        }
    }
}

#[inline]
fn sign_diff(a: u32, b: u32) -> i32 {
    match a.cmp(&b) {
        Ordering::Greater => 1,
        Ordering::Less => -1,
        Ordering::Equal => 0,
    }
}

#[inline]
fn border_delta(v: u32) -> i32 {
    match v % 50 {
        1 => -1,
        48 => 1,
        _ => 0,
    }
}

fn run_search<'m, T, F>(
    buf: &mut Buffers,
    origin: WorldPos,
    goals: &[Goal],
    opts: &SearchOpts,
    terrains: &T,
    room_callback: F,
    abort_on_missing_terrain: bool,
) -> Result<SearchResult, SearchAbort>
where
    T: TerrainProvider,
    F: FnMut(RoomName) -> RoomDecision<'m>,
{
    let room_limit = opts.max_rooms.clamp(1, MAX_ROOMS_HARD_CAP);
    let plain_cost = opts.plain_cost.clamp(1, 254);
    let swamp_cost = opts.swamp_cost.clamp(1, 254);
    let heuristic_weight =
        if opts.heuristic_weight.is_nan() { 1.2 } else { opts.heuristic_weight.clamp(1.0, 9.0) };
    let clamped_opts = SearchOpts {
        plain_cost,
        swamp_cost,
        flee: opts.flee,
        max_ops: opts.max_ops.max(1),
        max_rooms: room_limit,
        max_cost: opts.max_cost.max(1),
        heuristic_weight,
    };
    let jump_goals =
        goals.iter().map(|g| JumpGoal { pos: WPos::from_world(g.pos), range: g.range }).collect();
    buf.room_map.clear();
    buf.rooms.clear();
    buf.heap.clear();
    let state = SearchState {
        goals: jump_goals,
        opts: clamped_opts,
        look_table: [plain_cost, WALL, swamp_cost, WALL],
        terrains,
        room_callback,
        hot: (0, 0, 0),
        buf,
        abort_on_missing_terrain,
        abort: None,
    };
    state.run(origin)
}

/// Runs official Screeps JPS (`PathFinder.search`) across one or more rooms.
pub fn search<'m, T, F>(
    origin: WorldPos,
    goals: &[Goal],
    opts: &SearchOpts,
    terrains: &T,
    room_callback: F,
) -> SearchResult
where
    T: TerrainProvider,
    F: FnMut(RoomName) -> RoomDecision<'m>,
{
    PathFinder::new().search(origin, goals, opts, terrains, room_callback)
}

/// Strict variant matching `@screeps/driver` `pf.cc`: aborts on callback errors or missing terrain.
pub fn search_checked<'m, T, F>(
    origin: WorldPos,
    goals: &[Goal],
    opts: &SearchOpts,
    terrains: &T,
    room_callback: F,
) -> Result<SearchResult, SearchAbort>
where
    T: TerrainProvider,
    F: FnMut(RoomName) -> RoomDecision<'m>,
{
    PathFinder::new().search_checked(origin, goals, opts, terrains, room_callback)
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

    fn three_walled_rooms() -> BTreeMap<RoomName, Terrain> {
        let names = [room("E0S0"), room("E1S0"), room("E2S0")];
        let mut terrains = BTreeMap::new();
        for (i, r) in names.into_iter().enumerate() {
            let mut t = Terrain::plain();
            for k in 0..50u8 {
                t.set(pos(k, 0), TileTerrain::Wall);
                t.set(pos(k, 49), TileTerrain::Wall);
                if i == 0 {
                    t.set(pos(0, k), TileTerrain::Wall);
                }
                if i == 2 {
                    t.set(pos(49, k), TileTerrain::Wall);
                }
            }
            terrains.insert(r, t);
        }
        terrains
    }

    #[test]
    fn avoids_swamp_and_walls_and_prefers_road_over_wall() {
        let r = room("W1N1");
        let mut terrain = Terrain::plain();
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
            |_| RoomDecision::Matrix(std::borrow::Cow::Borrowed(&cm)),
        );
        assert!(!res.incomplete);
        assert_eq!(res.path.last().copied(), Some(WorldPos::new(r, pos(14, 10))));
        assert!(res.path.contains(&WorldPos::new(r, pos(12, 10))));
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
        // Official `pf.cc` charges the destination exit tile cost when stepping across a border.
        assert_eq!(ok.cost, 5);
        let crossed = ok.path.windows(2).any(|w| {
            w[0].room == w1n1
                && w[0].pos.x() == 49
                && w[1].room == w0n1
                && w[1].pos.x() == 0
                && w[0].pos.y() == w[1].pos.y()
        });
        assert!(crossed, "expected room boundary crossing, got {:?}", ok.path);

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
        let mut terrain = Terrain::plain();
        // Alternating wall baffles prevent JPS from jumping straight to the goal within 5 ops.
        for (i, x) in [10u8, 16, 22, 28, 34, 40].into_iter().enumerate() {
            let gap = if i % 2 == 0 { 44 } else { 6 };
            for y in 1..49 {
                if y != gap {
                    terrain.set(pos(x, y), TileTerrain::Wall);
                }
            }
        }
        let mut terrains = BTreeMap::new();
        terrains.insert(r, terrain);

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

    // Golden ops/cost/length recorded from the official Screeps native PathFinder addon (v11).
    #[test]
    fn official_three_rooms_golden_ops_and_cost() {
        let terrains = three_walled_rooms();
        let origin = WorldPos::new(room("E0S0"), pos(10, 25));
        let goal = Goal { pos: WorldPos::new(room("E2S0"), pos(40, 25)), range: 0 };

        for (weight, expected_ops) in [(1.2, 30u32), (1.0, 138), (2.0, 66), (3.0, 94), (9.0, 96)] {
            let opts =
                SearchOpts { max_rooms: 3, heuristic_weight: weight, ..SearchOpts::default() };
            let res = search(origin, &[goal], &opts, &terrains, |_| RoomDecision::Default);
            assert_eq!(
                (res.ops, res.cost, res.path.len(), res.incomplete),
                (expected_ops, 130, 130, false),
                "heuristic_weight={weight}"
            );
        }
    }

    // Golden ops/cost/length recorded from the official Screeps native PathFinder addon (v11).
    #[test]
    fn official_walled_corridor_golden_ops_and_cost() {
        let terrains = three_walled_rooms();
        let e0s0 = room("E0S0");
        let mut wall_cm = CostMatrix::new();
        for y in 1..49 {
            if y != 2 {
                wall_cm.set(pos(30, y), CostMatrix::IMPASSABLE);
            }
        }
        let res = search(
            WorldPos::new(e0s0, pos(49, 25)),
            &[Goal { pos: WorldPos::new(e0s0, pos(5, 25)), range: 0 }],
            &SearchOpts::default(),
            &terrains,
            |rn| {
                if rn == e0s0 {
                    RoomDecision::Matrix(std::borrow::Cow::Borrowed(&wall_cm))
                } else {
                    RoomDecision::Default
                }
            },
        );
        assert_eq!((res.ops, res.cost, res.path.len(), res.incomplete), (63, 48, 48, false));
    }

    #[test]
    fn official_sixty_four_rooms_in_a_line() {
        let mut corridor = Terrain::plain();
        for x in 0..50 {
            corridor.set(pos(x, 0), TileTerrain::Wall);
            corridor.set(pos(x, 49), TileTerrain::Wall);
        }
        let mut terrains = BTreeMap::new();
        for wx in -65..=65i16 {
            terrains.insert(RoomName::from_coords(wx, 0), corridor.clone());
        }
        let opts = SearchOpts { max_rooms: 64, max_ops: 1_000_000, ..SearchOpts::default() };

        for dir in [1i16, -1] {
            let origin = WorldPos::new(RoomName::from_coords(0, 0), pos(25, 25));
            let goal = Goal {
                pos: WorldPos::new(RoomName::from_coords(100 * dir, 0), pos(25, 25)),
                range: 0,
            };
            let mut entered = 0usize;
            let res = search(origin, &[goal], &opts, &terrains, |rn| {
                if rn.wx * dir < 0 {
                    return RoomDecision::Blocked;
                }
                entered += 1;
                RoomDecision::Default
            });
            assert_eq!(entered, 64);
            assert!(res.incomplete);
            assert_eq!(res.path.last().map(|wp| (wp.room.wx, wp.room.wy)), Some((63 * dir, 0)));
        }
    }

    #[test]
    fn official_corridor_jump_and_boxed_origin() {
        let r = room("E0S0");
        let mut corridor = Terrain::plain();
        for x in 1..49 {
            corridor.set(pos(x, 24), TileTerrain::Wall);
            corridor.set(pos(x, 26), TileTerrain::Wall);
        }
        let mut terrains = BTreeMap::new();
        terrains.insert(r, corridor);

        let straight = search(
            WorldPos::new(r, pos(5, 25)),
            &[Goal { pos: WorldPos::new(r, pos(45, 25)), range: 0 }],
            &SearchOpts::default(),
            &terrains,
            |_| RoomDecision::Default,
        );
        assert_eq!(
            (straight.ops, straight.cost, straight.path.len(), straight.incomplete),
            (1, 40, 40, false)
        );

        let mut boxed = Terrain::plain();
        for dx in -1i8..=1 {
            for dy in -1i8..=1 {
                if dx != 0 || dy != 0 {
                    boxed.set(pos((25 + dx) as u8, (25 + dy) as u8), TileTerrain::Wall);
                }
            }
        }
        terrains.insert(r, boxed);
        let trapped = search(
            WorldPos::new(r, pos(25, 25)),
            &[Goal { pos: WorldPos::new(r, pos(30, 25)), range: 0 }],
            &SearchOpts::default(),
            &terrains,
            |_| RoomDecision::Default,
        );
        assert!(trapped.path.is_empty());
        assert_eq!((trapped.ops, trapped.cost, trapped.incomplete), (0, u32::MAX, true));
    }

    #[test]
    fn max_cost_cutoff_and_jps_cost_transition() {
        let r = room("E0S0");
        let mut terrains = BTreeMap::new();
        terrains.insert(r, Terrain::plain());

        // Official `pf.cc` updates `min_node` before checking `g_cost + h_cost > max_cost`.
        let capped = search(
            WorldPos::new(r, pos(10, 25)),
            &[Goal { pos: WorldPos::new(r, pos(20, 25)), range: 0 }],
            &SearchOpts { max_cost: 5, ..SearchOpts::default() },
            &terrains,
            |_| RoomDecision::Default,
        );
        assert!(capped.incomplete);
        assert_eq!(capped.path.len(), 1);
        assert_eq!(capped.path[0].pos.x(), 11);
        assert_eq!(capped.cost, 1);

        // Reaching goal with `g_cost > max_cost` still returns complete path (`h_cost == 0` first).
        let reached = search(
            WorldPos::new(r, pos(10, 25)),
            &[Goal { pos: WorldPos::new(r, pos(11, 25)), range: 0 }],
            &SearchOpts { plain_cost: 10, max_cost: 5, ..SearchOpts::default() },
            &terrains,
            |_| RoomDecision::Default,
        );
        assert!(!reached.incomplete);
        assert_eq!(reached.path, vec![WorldPos::new(r, pos(11, 25))]);
        assert_eq!(reached.cost, 10);

        // `search_checked` aborts immediately on `RoomDecision::Abort` or missing terrain.
        let aborted = super::search_checked(
            WorldPos::new(r, pos(10, 25)),
            &[Goal { pos: WorldPos::new(r, pos(20, 25)), range: 0 }],
            &SearchOpts::default(),
            &terrains,
            |_| RoomDecision::Abort,
        );
        assert_eq!(aborted, Err(super::SearchAbort::CallbackAborted));

        let missing_room = room("E9S9");
        let missing = super::search_checked(
            WorldPos::new(missing_room, pos(10, 25)),
            &[Goal { pos: WorldPos::new(missing_room, pos(20, 25)), range: 0 }],
            &SearchOpts::default(),
            &terrains,
            |_| RoomDecision::Default,
        );
        assert_eq!(missing, Err(super::SearchAbort::MissingTerrain(missing_room)));

        // Diagonal jump across a cost-transition stripe must notice the cheaper corridor
        let mut cm = CostMatrix::new();
        for x in 15..=30 {
            for y in 15..=30 {
                cm.set(pos(x, y), 10);
            }
        }
        // Carve a cheap cost-1 road through (20, 20) -> (25, 20)
        for x in 15..=30 {
            cm.set(pos(x, 20), 1);
        }
        let res = search(
            WorldPos::new(r, pos(15, 22)),
            &[Goal { pos: WorldPos::new(r, pos(30, 22)), range: 0 }],
            &SearchOpts { plain_cost: 10, swamp_cost: 10, ..SearchOpts::default() },
            &terrains,
            |_| RoomDecision::Matrix(std::borrow::Cow::Borrowed(&cm)),
        );
        assert!(!res.incomplete);
        assert!(res.cost < 150, "must route through the cheap road, got cost={}", res.cost);
    }

    fn assert_native(res: &super::SearchResult, ops: u32, cost: u32, len: usize, last: (u8, u8)) {
        assert_eq!((res.ops, res.cost, res.incomplete, res.path.len()), (ops, cost, false, len));
        assert_eq!(res.path.last().map(|wp| (wp.pos.x(), wp.pos.y())), Some(last));
    }

    // Expected values are from driver native pf.cc.
    #[test]
    fn border_tile_with_zero_border_neighbors_falls_through_to_jps() {
        let r = room("E0N0");
        let mut terrains = BTreeMap::new();
        terrains.insert(r, Terrain::plain());
        terrains.insert(room("E0N1"), Terrain::plain());
        let one_room = SearchOpts { max_rooms: 1, ..SearchOpts::default() };
        let run = |goals: &[(u8, u8)], from: (u8, u8), opts: &SearchOpts| {
            let goals: Vec<_> = goals
                .iter()
                .map(|&(x, y)| Goal { pos: WorldPos::new(r, pos(x, y)), range: 0 })
                .collect();
            search(WorldPos::new(r, pos(from.0, from.1)), &goals, opts, &terrains, |_| {
                RoomDecision::Default
            })
        };

        let res = run(&[(10, 0)], (0, 0), &one_room);
        assert_native(&res, 20, 10, 10, (10, 0));
        assert!(res.path[..9].iter().all(|wp| wp.pos.y() == 1));

        let res = run(&[(13, 33), (34, 38)], (0, 0), &SearchOpts { plain_cost: 246, ..one_room });
        assert_native(&res, 156, 8118, 33, (13, 33));

        let res = run(&[(20, 30)], (49, 49), &SearchOpts { plain_cost: 3, ..one_room });
        assert_native(&res, 100, 87, 29, (20, 30));
    }

    #[test]
    fn missing_terrain_aborts_before_room_callback() {
        let r = room("E0N0");
        let mut terrains = BTreeMap::new();
        terrains.insert(r, Terrain::plain());
        let mut calls = Vec::new();
        let res = super::search_checked(
            WorldPos::new(r, pos(48, 25)),
            &[Goal { pos: WorldPos::new(room("E1N0"), pos(2, 25)), range: 0 }],
            &SearchOpts::default(),
            &terrains,
            |rn| {
                calls.push(rn);
                if rn == r { RoomDecision::Default } else { RoomDecision::Blocked }
            },
        );
        assert_eq!(res, Err(super::SearchAbort::MissingTerrain(room("E1N0"))));
        assert_eq!(calls, [r]);
    }
}
