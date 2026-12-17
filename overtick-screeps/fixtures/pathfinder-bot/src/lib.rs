//! Each tick, the same searches through the runtime's `PathFinder` (`screeps::pathfinder`) and
//! through `overtick_screeps::pathfinder`, a `DistanceField` held to the runtime's searches, and
//! one room's `distance_transform` to brute force; the tally goes to `RawMemory` as JSON.

use std::{cell::RefCell, collections::BTreeMap, fmt::Write};

use overtick_screeps::pathfinder as ot;
use screeps::{
    LocalCostMatrix, LocalRoomTerrain, Position, RoomCoordinate, RoomName, RoomXY, Terrain,
    pathfinder as sc,
};
use wasm_bindgen::{JsCast, JsValue, prelude::wasm_bindgen};

const SCENARIOS: [&str; 10] = [
    "same room",
    "neighbour room",
    "2-5 rooms",
    "5-10 rooms, terrain only",
    "rooms blocked",
    "flee",
    "four goals",
    "no options",
    "max cost",
    "borrowed matrix, nested search",
];

struct Room {
    terrain: LocalRoomTerrain,
    local: LocalCostMatrix,
    js: screeps::CostMatrix,
    ot: ot::CostMatrix,
}

#[derive(Default)]
struct State {
    rooms: BTreeMap<RoomName, Room>,
    names: Vec<RoomName>,
    n: [u32; SCENARIOS.len()],
    mismatches: Vec<String>,
    nested: u32,
    /// Origins a field was held to a complete search from, and of those where it was cheaper.
    fields: u32,
    cheaper: u32,
    transforms: u32,
    rng: u64,
}

thread_local!(static S: RefCell<State> = RefCell::default());

impl State {
    fn rnd(&mut self) -> u64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng
    }

    fn int(&mut self, lo: i32, hi: i32) -> i32 {
        lo + (self.rnd() % (hi - lo + 1) as u64) as i32
    }

    fn pick(&mut self) -> RoomName {
        let i = self.rnd() % self.names.len() as u64;
        self.names[i as usize]
    }

    /// Every room in the world with a tile to stand on, with a bot-like matrix of its own.
    fn discover(&mut self) {
        for x in -20..20 {
            for y in -20..20 {
                let Some(name) = room_at(x, y) else { continue };
                let Some(raw) = screeps::game::map::get_room_terrain(name) else { continue };
                let terrain = LocalRoomTerrain::from(raw);
                if terrain.get_bits().iter().all(|&t| t & 1 == 1) {
                    continue;
                }
                let mut local = LocalCostMatrix::new();
                for i in 0..370 {
                    let (x, y) = ((self.rnd() % 50) as u8, (self.rnd() % 50) as u8);
                    local.set(RoomXY::checked_new(x, y).unwrap(), if i < 250 { 1 } else { 255 });
                }
                let js = screeps::CostMatrix::new_from_bits(&Vec::<u8>::from(&local));
                let ot = overtick_screeps::convert::cost_matrix(&local);
                self.rooms.insert(name, Room { terrain, local, js, ot });
                self.names.push(name);
            }
        }
    }

    fn walkable(&mut self, room: RoomName) -> Position {
        loop {
            let xy = RoomXY::checked_new(self.int(1, 48) as u8, self.int(1, 48) as u8).unwrap();
            if self.rooms[&room].terrain.get_xy(xy) != Terrain::Wall {
                return Position::new(xy.x, xy.y, room);
            }
        }
    }

    /// Two rooms at Chebyshev distance `lo..=hi`.
    fn apart(&mut self, lo: i32, hi: i32) -> (RoomName, RoomName) {
        loop {
            let a = self.pick();
            let Some(b) = room_at(a.x_coord() + self.int(-hi, hi), a.y_coord() + self.int(-hi, hi))
            else {
                continue;
            };
            let d = (a.x_coord() - b.x_coord()).abs().max((a.y_coord() - b.y_coord()).abs());
            if self.rooms.contains_key(&b) && (lo..=hi).contains(&d) {
                return (a, b);
            }
        }
    }

    fn case(&mut self, kind: usize) -> Case {
        let mut c = Case {
            kind,
            origin: Position::from_packed(0),
            goals: vec![],
            plain: 2,
            swamp: 10,
            flee: false,
            max_ops: 20_000,
            max_rooms: 16,
            max_cost: None,
        };
        let one = |s: &mut Self, (a, b): (RoomName, RoomName), c: &mut Case| {
            c.origin = s.walkable(a);
            c.goals = vec![(s.walkable(b), 1)];
        };
        match kind {
            0 => {
                let r = self.pick();
                one(self, (r, r), &mut c);
                c.max_rooms = 1;
            }
            1 => {
                let pair = self.apart(1, 1);
                one(self, pair, &mut c);
                c.max_rooms = 4;
            }
            3 => {
                let pair = self.apart(5, 10);
                one(self, pair, &mut c);
                (c.plain, c.swamp, c.max_ops, c.max_rooms) = (1, 5, 50_000, 32);
            }
            5 => {
                let r = self.pick();
                c.origin = self.walkable(r);
                for _ in 0..self.int(1, 3) {
                    let x = (i32::from(c.origin.x().u8()) + self.int(-3, 3)).clamp(0, 49) as u8;
                    let y = (i32::from(c.origin.y().u8()) + self.int(-3, 3)).clamp(0, 49) as u8;
                    let at = |v| RoomCoordinate::new(v).unwrap();
                    c.goals.push((Position::new(at(x), at(y), r), 5));
                }
                (c.flee, c.max_rooms) = (true, 2);
            }
            6 => {
                let (a, _) = self.apart(1, 1);
                c.origin = self.walkable(a);
                while c.goals.len() < 4 {
                    let b = room_at(a.x_coord() + self.int(-1, 1), a.y_coord() + self.int(-1, 1));
                    if let Some(b) = b.filter(|b| self.rooms.contains_key(b)) {
                        let g = self.walkable(b);
                        c.goals.push((g, 1));
                    }
                }
                c.max_rooms = 4;
            }
            _ => {
                let pair = self.apart(2, 5);
                one(self, pair, &mut c);
                if kind == 8 {
                    (c.max_cost, c.plain) = (Some(300.0), 3);
                }
            }
        }
        c
    }
}

fn room_at(x: i32, y: i32) -> Option<RoomName> {
    let ew = if x < 0 { format!("W{}", -x - 1) } else { format!("E{x}") };
    let ns = if y < 0 { format!("N{}", -y - 1) } else { format!("S{y}") };
    RoomName::new(&format!("{ew}{ns}")).ok()
}

struct Case {
    kind: usize,
    origin: Position,
    goals: Vec<(Position, u32)>,
    plain: u8,
    swamp: u8,
    flee: bool,
    max_ops: u32,
    max_rooms: u8,
    max_cost: Option<f64>,
}

fn blocked(r: RoomName) -> bool {
    u32::from(r.packed_repr()).wrapping_mul(2_654_435_761) % 5 == 0
}

fn official(s: &State, c: &Case) -> sc::SearchResults {
    let goals = c.goals.iter().map(|&(p, r)| sc::SearchGoal::new(p, r));
    if c.kind == 7 {
        type F = fn(RoomName) -> sc::MultiRoomCostResult;
        return sc::search_many(c.origin, goals, None::<sc::SearchOptions<F>>);
    }
    let cb = |r: RoomName| match s.rooms.get(&r) {
        None => sc::MultiRoomCostResult::Default,
        Some(_) if c.kind == 3 => sc::MultiRoomCostResult::Default,
        Some(_) if c.kind == 4 && blocked(r) => sc::MultiRoomCostResult::Impassable,
        // A new handle on the same JS matrix: `CostMatrix::clone` would copy it in JS.
        Some(room) => sc::MultiRoomCostResult::CostMatrix(
            room.js.unchecked_ref::<JsValue>().clone().unchecked_into(),
        ),
    };
    let mut o = sc::SearchOptions::new(cb)
        .plain_cost(c.plain)
        .swamp_cost(c.swamp)
        .flee(c.flee)
        .max_ops(c.max_ops)
        .max_rooms(c.max_rooms);
    if let Some(m) = c.max_cost {
        o = o.max_cost(m);
    }
    sc::search_many(c.origin, goals, Some(o))
}

fn overtick(s: &State, c: &Case, nested: &mut u32) -> ot::SearchResults {
    let goals = c.goals.iter().map(|&(p, r)| ot::SearchGoal::new(p, r));
    if c.kind == 7 {
        type F = fn(RoomName) -> ot::MultiRoomCostResult<'static>;
        return ot::search_many(c.origin, goals, None::<ot::SearchOptions<F>>);
    }
    let cb = |r: RoomName| {
        if c.kind == 9 && r == c.origin.room_name() {
            let o = ot::SearchOptions::default().max_rooms(1);
            *nested += u32::from(!ot::search(c.origin, c.origin, 3, Some(o)).incomplete());
        }
        match s.rooms.get(&r) {
            None => ot::MultiRoomCostResult::Default,
            Some(_) if c.kind == 3 => ot::MultiRoomCostResult::Default,
            Some(_) if c.kind == 4 && blocked(r) => ot::MultiRoomCostResult::Impassable,
            Some(room) if c.kind == 9 => (&room.ot).into(),
            Some(room) => (&room.local).into(),
        }
    };
    let mut o = ot::SearchOptions::new(cb)
        .plain_cost(c.plain)
        .swamp_cost(c.swamp)
        .flee(c.flee)
        .max_ops(c.max_ops)
        .max_rooms(c.max_rooms);
    if let Some(m) = c.max_cost {
        o = o.max_cost(m);
    }
    ot::search_many(c.origin, goals, Some(o))
}

fn matrix(s: &State, r: RoomName) -> sc::MultiRoomCostResult {
    match s.rooms.get(&r) {
        None => sc::MultiRoomCostResult::Default,
        Some(room) => sc::MultiRoomCostResult::CostMatrix(
            room.js.unchecked_ref::<JsValue>().clone().unchecked_into(),
        ),
    }
}

fn official_to(s: &State, from: Position, to: Position, range: u32) -> sc::SearchResults {
    let o = sc::SearchOptions::new(|r| matrix(s, r))
        .plain_cost(2)
        .swamp_cost(10)
        .max_rooms(16)
        .max_ops(1_000_000)
        .heuristic_weight(1.0);
    sc::search(from, to, range, Some(o))
}

/// What `path` costs from `from` if each tile is one step of the runtime's search.
fn walk(s: &State, from: Position, path: &[Position]) -> Option<u32> {
    let mut at = from;
    let mut cost = 0;
    for &step in path {
        let one = official_to(s, at, step, 0);
        if one.path() != [step] {
            return None;
        }
        cost += one.cost();
        at = step;
    }
    Some(cost)
}

/// A field toward one goal, against a complete search from each of a few origins: reached,
/// along single steps that cost what it says, and no dearer than the search's path.
fn field_check(s: &mut State) {
    let (a, b) = s.apart(1, 3);
    let goal = s.walkable(b);
    let origins: Vec<Position> = (0..3).map(|_| s.walkable(a)).collect();
    let options = ot::SearchOptions::new(|r| match s.rooms.get(&r) {
        None => ot::MultiRoomCostResult::Default,
        Some(room) => (&room.local).into(),
    })
    .plain_cost(2)
    .swamp_cost(10);
    let field = ot::DistanceField::new([ot::SearchGoal::new(goal, 1)], Some(options));
    let mut bad = vec![];
    let (mut fields, mut cheaper) = (0, 0);
    for from in origins {
        let theirs = official_to(s, from, goal, 1);
        let Some(theirs) = (!theirs.incomplete()).then(|| walk(s, from, &theirs.path())).flatten()
        else {
            continue;
        };
        fields += 1;
        let (cost, path) = (field.cost(from), field.path(from).unwrap_or_default());
        match cost {
            None => bad.push(format!("field: {from} to {goal} unreached, search {theirs}")),
            Some(c) if c > theirs => bad.push(format!("field: {from} to {goal} {c} > {theirs}")),
            Some(c) if walk(s, from, &path) != Some(c) => {
                bad.push(format!("field: {from} to {goal} path is no {c} of single steps"));
            }
            Some(c) => cheaper += u32::from(c < theirs),
        }
    }
    s.fields += fields;
    s.cheaper += cheaper;
    s.mismatches.extend(bad);
}

fn transform_check(s: &mut State) {
    let name = s.pick();
    let room = &s.rooms[&name];
    let blocked = |xy: RoomXY| {
        let m = room.local.get(xy);
        m == 255 || (m == 0 && room.terrain.get_xy(xy) == Terrain::Wall)
    };
    let xys = || (0..2500u16).map(|i| RoomXY::checked_new((i / 50) as u8, (i % 50) as u8).unwrap());
    let walls: Vec<RoomXY> = xys().filter(|&xy| blocked(xy)).collect();
    let got = ot::distance_transform(name, Some(&room.local)).unwrap();
    let wrong = xys().find(|&xy| {
        let (x, y) = (i32::from(xy.x.u8()), i32::from(xy.y.u8()));
        let edge = (x + 1).min(y + 1).min(50 - x).min(50 - y);
        let want = walls.iter().fold(edge, |d, w| {
            d.min((i32::from(w.x.u8()) - x).abs().max((i32::from(w.y.u8()) - y).abs()))
        });
        i32::from(got.get(xy)) != want
    });
    if let Some(xy) = wrong {
        s.mismatches.push(format!("transform: {name} {xy}"));
    }
    s.transforms += 1;
}

#[wasm_bindgen(js_name = loop)]
pub fn game_loop() {
    S.with_borrow_mut(|s| {
        if s.names.is_empty() {
            s.rng = 0x9e37_79b9_7f4a_7c15;
            s.discover();
        }
        for kind in 0..SCENARIOS.len() {
            let c = s.case(kind);
            let mut nested = 0;
            let (a, b) = (official(s, &c), overtick(s, &c, &mut nested));
            s.nested += nested;
            s.n[kind] += 1;
            let got = (b.path(), b.ops(), b.cost(), b.incomplete());
            if (a.path(), a.ops(), a.cost(), a.incomplete()) != got {
                s.mismatches.push(format!(
                    "{}: from {} to {:?}: official ops {} cost {} incomplete {} path {}, \
                     overtick ops {} cost {} incomplete {} path {}",
                    SCENARIOS[kind],
                    c.origin,
                    c.goals,
                    a.ops(),
                    a.cost(),
                    a.incomplete(),
                    a.path().len(),
                    b.ops(),
                    b.cost(),
                    b.incomplete(),
                    b.path().len(),
                ));
            }
        }
        field_check(s);
        transform_check(s);
        let mut out = format!(
            "{{\"rooms\":{},\"nested\":{},\"fields\":{},\"cheaper\":{},\"transforms\":{},\"n\":{{",
            s.names.len(),
            s.nested,
            s.fields,
            s.cheaper,
            s.transforms
        );
        for (k, name) in SCENARIOS.iter().enumerate() {
            let _ = write!(out, "{}\"{name}\":{}", if k > 0 { "," } else { "" }, s.n[k]);
        }
        let _ = write!(out, "}},\"mismatches\":{:?}}}", s.mismatches);
        screeps::raw_memory::set(&out.into());
    });
}

/// One search from the easternmost room east of `home`, toward the room past it that the world
/// leaves out: `side` 0 through the runtime's `PathFinder`, 1 through overtick. Returns its ops.
#[wasm_bindgen]
pub fn edge(side: u8, home: &str) -> u32 {
    let home = RoomName::new(home).unwrap();
    let mut x = home.x_coord();
    while room_at(x + 1, home.y_coord()).and_then(screeps::game::map::get_room_terrain).is_some() {
        x += 1;
    }
    let (room, past) =
        (room_at(x, home.y_coord()).unwrap(), room_at(x + 1, home.y_coord()).unwrap());
    let terrain = LocalRoomTerrain::from(screeps::game::map::get_room_terrain(room).unwrap());
    let xy = (0..2500)
        .map(|i| RoomXY::checked_new(48 - (i % 40) as u8, (i / 40 % 48 + 1) as u8).unwrap())
        .find(|&xy| terrain.get_xy(xy) != Terrain::Wall)
        .unwrap();
    let (from, to) = (Position::new(xy.x, xy.y, room), Position::new(xy.x, xy.y, past));
    if side == 0 {
        type F = fn(RoomName) -> sc::MultiRoomCostResult;
        sc::search(from, to, 1, None::<sc::SearchOptions<F>>).ops()
    } else {
        type F = fn(RoomName) -> ot::MultiRoomCostResult<'static>;
        ot::search(from, to, 1, None::<ot::SearchOptions<F>>).ops()
    }
}
