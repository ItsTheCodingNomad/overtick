use std::{cmp::Reverse, collections::BinaryHeap};

use overtick_types::RoomName;
use rustc_hash::FxHashMap;

use crate::{
    coords::{TILE_COUNT, WALL, WPos, room_name_from_plane},
    cost_matrix::{RoomDecision, quads, tile_costs},
    jps::is_blocked_edge_step,
    search::{Goal, SearchOpts, TerrainProvider, WorldPos},
};

const DIRS: [(i32, i32); 8] =
    [(0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1)];
const UNREACHED: u32 = u32::MAX;
const NO_ROOM: u32 = u32::MAX;
// A seed square wider than every room a search may open reaches nothing more.
const MAX_SEED_RANGE: u32 = 64 * 50;

/// How a tile was entered, which on a border tile decides where it may go next: the native
/// search lets a border tile entered toward its exit only cross it, and one entered from the
/// next room only step back in. Interior tiles are always `In`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Entry {
    In = 0,
    Out = 1,
}

/// The axis whose border `p` is on (x first, as the native search checks), and its exit side.
fn border(p: WPos) -> Option<(bool, i32)> {
    let side = |v: u32| match v % 50 {
        0 => Some(-1),
        49 => Some(1),
        _ => None,
    };
    side(p.x).map(|e| (true, e)).or_else(|| side(p.y).map(|e| (false, e)))
}

/// `to - from` along `border`'s axis, then across it.
fn delta(from: WPos, to: WPos, x_axis: bool) -> (i64, i64) {
    let dx = i64::from(to.x) - i64::from(from.x);
    let dy = i64::from(to.y) - i64::from(from.y);
    if x_axis { (dx, dy) } else { (dy, dx) }
}

/// How `to` is entered from its neighbor `from`; `None` when it is not a move the search makes.
fn entry(from: WPos, to: WPos) -> Option<Entry> {
    let Some((x_axis, exit)) = border(to) else { return Some(Entry::In) };
    match delta(from, to, x_axis).0 * i64::from(exit) {
        1 => Some(Entry::Out),
        -1 => Some(Entry::In),
        _ => None,
    }
}

/// Whether the search steps from `from`, entered as `how`, to its neighbor `to`.
fn steps(from: WPos, how: Entry, to: WPos) -> bool {
    let Some((x_axis, exit)) = border(from) else { return !is_blocked_edge_step(from, to) };
    let (along, across) = delta(from, to, x_axis);
    match how {
        Entry::Out => along == i64::from(exit) && across == 0,
        Entry::In => along == -i64::from(exit),
    }
}

struct FieldRoom {
    base: (u32, u32),
    costs: [u8; TILE_COUNT],
    dist: Box<[[u32; 2]; TILE_COUNT]>,
}

/// The cost from every tile it reaches to the nearest of several goals, by
/// [`search`](crate::search)'s moves and tile costs: one flood answers a search from any
/// origin. The cost is the least such a path can have; the native search's jumps may settle
/// for a costlier one when tile costs vary, or miss the way off an origin on an exit.
pub struct DistanceField {
    rooms: Vec<FieldRoom>,
    // Lookup-only, so room order stays that of the flood.
    room_map: FxHashMap<(u32, u32), u32>,
    goals: Vec<(WPos, u32)>,
    max_cost: u32,
}

impl std::fmt::Debug for DistanceField {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DistanceField").field("rooms", &self.rooms.len()).finish_non_exhaustive()
    }
}

struct Flood<'a, 'm, T, F: FnMut(RoomName) -> RoomDecision<'m>> {
    field: DistanceField,
    quads: Vec<[u8; 4]>,
    max_rooms: usize,
    terrains: &'a T,
    room_callback: F,
    heap: BinaryHeap<Reverse<(u32, u32, u16, Entry)>>,
}

impl DistanceField {
    /// Floods out from `goals` under `opts`' tile costs, `max_rooms` and `max_cost`; `flee`,
    /// `max_ops` and `heuristic_weight` do not apply. Rooms with no terrain stay closed.
    pub fn new<'m, T, F>(goals: &[Goal], opts: &SearchOpts, terrains: &T, room_callback: F) -> Self
    where
        T: TerrainProvider,
        F: FnMut(RoomName) -> RoomDecision<'m>,
    {
        let opts = opts.clamped();
        let field = Self {
            rooms: Vec::new(),
            room_map: FxHashMap::default(),
            goals: goals.iter().map(|g| (WPos::from_world(g.pos), g.range)).collect(),
            max_cost: opts.max_cost,
        };
        let mut flood = Flood {
            field,
            quads: quads([opts.plain_cost, WALL, opts.swamp_cost, WALL]),
            max_rooms: opts.max_rooms,
            terrains,
            room_callback,
            heap: BinaryHeap::new(),
        };
        flood.seed();
        flood.run();
        flood.field
    }

    /// What a search from `from` would cost at least; `None` if no goal is within reach.
    #[must_use]
    pub fn cost(&self, from: WorldPos) -> Option<u32> {
        self.first_step(WPos::from_world(from)).map(|(cost, _)| cost)
    }

    /// The cheapest path from `from` to a goal, as a search gives it: `from` left out.
    #[must_use]
    pub fn path(&self, from: WorldPos) -> Option<Vec<WorldPos>> {
        let (_, first) = self.first_step(WPos::from_world(from))?;
        let mut path = Vec::new();
        let mut at = first;
        while let Some((p, how)) = at {
            path.push(p.to_world()?);
            let here = self.dist(p, how)?;
            at = (here != 0).then(|| self.next(p, how, here)).flatten();
            if here != 0 && at.is_none() {
                return None;
            }
        }
        Some(path)
    }

    /// The cost from `from` and its first step, `None` for a goal already in range. As for the
    /// search, a room the field could not open holds no origin.
    fn first_step(&self, from: WPos) -> Option<(u32, Option<(WPos, Entry)>)> {
        self.room(from)?;
        if self.goals.iter().any(|&(g, range)| from.range_to(g) <= range) {
            return Some((0, None));
        }
        DIRS.iter()
            .filter_map(|&(dx, dy)| {
                let to = from.add(dx, dy);
                let how = entry(from, to).filter(|_| !is_blocked_edge_step(from, to))?;
                let total = self.dist(to, how)?.checked_add(self.tile(to)?)?;
                Some((total, Some((to, how))))
            })
            .min_by_key(|&(total, _)| total)
            .filter(|&(total, _)| total <= self.max_cost)
    }

    fn next(&self, from: WPos, how: Entry, here: u32) -> Option<(WPos, Entry)> {
        DIRS.iter().map(|&(dx, dy)| from.add(dx, dy)).find_map(|to| {
            let to_how = entry(from, to).filter(|_| steps(from, how, to))?;
            let total = self.dist(to, to_how)?.checked_add(self.tile(to)?)?;
            (total == here).then_some((to, to_how))
        })
    }

    fn room(&self, p: WPos) -> Option<&FieldRoom> {
        let i = *self.room_map.get(&(p.x / 50, p.y / 50))?;
        self.rooms.get(i as usize)
    }

    /// The cost of entering `p`, `None` where it cannot be entered.
    fn tile(&self, p: WPos) -> Option<u32> {
        let c = self.room(p)?.costs[index(p)];
        (c != WALL).then_some(u32::from(c))
    }

    fn dist(&self, p: WPos, how: Entry) -> Option<u32> {
        let d = self.room(p)?.dist[index(p)][how as usize];
        (d != UNREACHED).then_some(d)
    }
}

fn index(p: WPos) -> usize {
    (p.y % 50 * 50 + p.x % 50) as usize
}

impl<'m, T: TerrainProvider, F: FnMut(RoomName) -> RoomDecision<'m>> Flood<'_, 'm, T, F> {
    fn open(&mut self, p: WPos) -> Option<u32> {
        let key = (p.x / 50, p.y / 50);
        if let Some(&i) = self.field.room_map.get(&key) {
            return (i != NO_ROOM).then_some(i);
        }
        let opened = self.open_new(key);
        self.field.room_map.insert(key, opened.unwrap_or(NO_ROOM));
        opened
    }

    #[cold]
    fn open_new(&mut self, (rx, ry): (u32, u32)) -> Option<u32> {
        if self.field.rooms.len() >= self.max_rooms {
            return None;
        }
        let name = room_name_from_plane(rx, ry)?;
        let terrain = self.terrains.terrain(name)?;
        let matrix = match (self.room_callback)(name) {
            RoomDecision::Blocked | RoomDecision::Abort => return None,
            RoomDecision::Default => None,
            RoomDecision::Matrix(m) => Some(m),
        };
        let costs = tile_costs(&terrain, matrix.as_deref(), &self.quads);
        let dist = Box::new([[UNREACHED; 2]; TILE_COUNT]);
        self.field.rooms.push(FieldRoom { base: (rx, ry), costs, dist });
        u32::try_from(self.field.rooms.len() - 1).ok()
    }

    fn seed(&mut self) {
        // Before `max_rooms` is spent on neighbors a goal's range reaches into.
        for (g, _) in self.field.goals.clone() {
            self.open(g);
        }
        for (g, range) in self.field.goals.clone() {
            let r = range.min(MAX_SEED_RANGE);
            let lo = WPos { x: g.x.saturating_sub(r), y: g.y.saturating_sub(r) };
            let hi = WPos { x: g.x.saturating_add(r), y: g.y.saturating_add(r) };
            for ry in lo.y / 50..=hi.y / 50 {
                for rx in lo.x / 50..=hi.x / 50 {
                    self.seed_room(rx, ry, lo, hi);
                }
            }
        }
    }

    /// Every tile of room `(rx, ry)` within the square from `lo` to `hi`.
    fn seed_room(&mut self, rx: u32, ry: u32, lo: WPos, hi: WPos) {
        let Some(room) = self.open(WPos { x: rx * 50, y: ry * 50 }) else { return };
        for y in (ry * 50).max(lo.y)..=(ry * 50 + 49).min(hi.y) {
            for x in (rx * 50).max(lo.x)..=(rx * 50 + 49).min(hi.x) {
                self.settle(room, WPos { x, y }, Entry::In, 0);
                self.settle(room, WPos { x, y }, Entry::Out, 0);
            }
        }
    }

    fn settle(&mut self, room: u32, p: WPos, how: Entry, d: u32) {
        let r = &mut self.field.rooms[room as usize];
        let i = index(p);
        if r.costs[i] == WALL || d >= r.dist[i][how as usize] || d > self.field.max_cost {
            return;
        }
        r.dist[i][how as usize] = d;
        self.heap.push(Reverse((d, room, i as u16, how)));
    }

    fn run(&mut self) {
        while let Some(Reverse((d, room, i, how))) = self.heap.pop() {
            let r = &self.field.rooms[room as usize];
            if r.dist[usize::from(i)][how as usize] != d {
                continue;
            }
            let to =
                WPos { x: r.base.0 * 50 + u32::from(i) % 50, y: r.base.1 * 50 + u32::from(i) / 50 };
            let through = d + u32::from(r.costs[usize::from(i)]);
            for (dx, dy) in DIRS {
                let from = to.add(-dx, -dy);
                if entry(from, to) != Some(how) {
                    continue;
                }
                let Some(from_room) = self.open(from) else { continue };
                for from_how in [Entry::In, Entry::Out] {
                    if (from_how == Entry::In || border(from).is_some())
                        && steps(from, from_how, to)
                    {
                        self.settle(from_room, from, from_how, through);
                    }
                }
            }
        }
    }
}
