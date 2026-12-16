use overtick_types::{
    Mineral, ObjId, Pos, ROOM_SIZE, ResourceType, RoomName, Source, Store, Structure,
    StructureData, Terrain, TileTerrain,
    constants::{
        MINERAL_DENSITY, MINERAL_DENSITY_PROBABILITY, SOURCE_ENERGY_KEEPER_CAPACITY,
        SOURCE_ENERGY_NEUTRAL_CAPACITY, TERMINAL_CAPACITY, TERMINAL_HITS, TERMINAL_NODE_HITS,
    },
};

use crate::{
    processor::terminal_nodes::find_terminal_node_position,
    state::{RoomIdGen, RoomState, World},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomKind {
    Highway,
    Center,
    SourceKeeper,
    Normal,
}

/// Configuration for deterministic Screeps sector generation (single or `WxH` multi-sector).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SectorConfig {
    pub seed: u64,
    pub origin_wx: i16,
    pub origin_wy: i16,
    pub width: u16,
    pub height: u16,
    pub enable_terminal_nodes: bool,
    /// Link Center rooms (`x%10==5, y%10==5`) across sectors with bidirectional `Portal`s.
    pub enable_portals: bool,
    /// Spawn a `KeeperLair` on non-crossroads Highway rooms (Season 12 highway keepers).
    pub enable_highway_lairs: bool,
}

impl SectorConfig {
    /// Builds a `sectors_x × sectors_y` multi-sector world bounded on all 4 sides by highways
    /// (`(sectors_x * 10 + 1) × (sectors_y * 10 + 1)` rooms, e.g. `1×1 => 121`, `2×2 => 441`).
    #[must_use]
    pub fn multi_sector(sectors_x: u8, sectors_y: u8, seed: u64) -> Self {
        let sx = u16::from(sectors_x.max(1));
        let sy = u16::from(sectors_y.max(1));
        let width = sx * 10 + 1;
        let height = sy * 10 + 1;
        let origin_wx = 0;
        let origin_wy = -i16::try_from(height).unwrap_or(11);
        Self {
            seed,
            origin_wx,
            origin_wy,
            width,
            height,
            enable_terminal_nodes: false,
            enable_portals: true,
            enable_highway_lairs: false,
        }
    }
}

impl Default for SectorConfig {
    fn default() -> Self {
        Self {
            seed: 0x0000_5C8E_E950_0001,
            origin_wx: 0,
            origin_wy: -10,
            width: 10,
            height: 10,
            enable_terminal_nodes: false,
            enable_portals: true,
            enable_highway_lairs: false,
        }
    }
}

const fn room_axis_abs(coord: i16) -> u16 {
    if coord < 0 { -(coord as i32 + 1) as u16 } else { coord as u16 }
}

/// True for highway rooms excluding crossroads (`(x%10==0) != (y%10==0)`).
#[must_use]
pub const fn is_highway_corridor(room: RoomName) -> bool {
    let rx = room_axis_abs(room.wx);
    let ry = room_axis_abs(room.wy);
    rx.is_multiple_of(10) != ry.is_multiple_of(10)
}

/// True for highway crossroads rooms (`x%10==0 && y%10==0`), which host NPC market terminals.
#[must_use]
pub const fn is_highway_crossroads(room: RoomName) -> bool {
    let rx = room_axis_abs(room.wx);
    let ry = room_axis_abs(room.wy);
    rx.is_multiple_of(10) && ry.is_multiple_of(10)
}

/// Classifies a room by official Screeps 10×10 sector coordinate rules.
#[must_use]
pub const fn classify_room(room: RoomName) -> RoomKind {
    let rx = room_axis_abs(room.wx);
    let ry = room_axis_abs(room.wy);
    let mx = rx % 10;
    let my = ry % 10;
    if mx == 0 || my == 0 {
        RoomKind::Highway
    } else if mx == 5 && my == 5 {
        RoomKind::Center
    } else if mx >= 4 && mx <= 6 && my >= 4 && my <= 6 {
        RoomKind::SourceKeeper
    } else {
        RoomKind::Normal
    }
}

/// Generates a deterministic Screeps world covering `width × height` rooms starting at
/// `(origin_wx, origin_wy)`, with matching inter-room exits, natural terrain, Sources,
/// Minerals, Controllers, KeeperLairs, and optional active S12 `TerminalNode`s.
#[must_use]
pub fn generate_sector_world(cfg: SectorConfig) -> World {
    let mut world = World::new(1);
    let mut centers = Vec::new();
    for dy in 0..i32::from(cfg.height) {
        for dx in 0..i32::from(cfg.width) {
            let name = RoomName::from_coords(cfg.origin_wx + dx as i16, cfg.origin_wy + dy as i16);
            if classify_room(name) == RoomKind::Center {
                centers.push(name);
            }
            let room = generate_room(name, cfg);
            world.insert_room(room);
        }
    }
    if cfg.enable_portals && centers.len() >= 2 {
        wire_center_portals(&mut world, &centers, cfg.seed);
    }
    if cfg.enable_terminal_nodes {
        world.enable_terminal_nodes();
    }
    world
}

fn wire_center_portals(world: &mut World, centers: &[RoomName], seed: u64) {
    let mut order = centers.to_vec();
    let n = order.len();
    let mut h = mix64(seed ^ 0x9087_A100);
    for i in (1..n).rev() {
        h = mix64(h);
        let j = (h as usize) % (i + 1);
        order.swap(i, j);
    }
    for &[a, b] in order.as_chunks::<2>().0 {
        place_portal_cluster(world, a, b);
        place_portal_cluster(world, b, a);
    }
}

fn place_portal_cluster(world: &mut World, from: RoomName, to: RoomName) {
    let offsets: [(i8, i8); 5] = [(0, 0), (-1, 0), (1, 0), (0, -1), (0, 1)];
    for (dx, dy) in offsets {
        let Some(pos) = Pos::new((25 + dx) as u8, (25 + dy) as u8) else {
            continue;
        };
        let id = world.alloc_global_id(0);
        if let Some(room) = world.rooms.get_mut(&from) {
            room.terrain.set(pos, TileTerrain::Plain);
            room.structures.push(Structure {
                id,
                pos,
                owner: None,
                hits: 0,
                hits_max: 0,
                store: Store::default(),
                off: false,
                data: StructureData::Portal {
                    destination_room: to,
                    destination_pos: pos,
                    decay_time: None,
                    unstable_time: None,
                },
            });
        }
    }
}

fn generate_room(name: RoomName, cfg: SectorConfig) -> RoomState {
    let kind = classify_room(name);
    let mut rng = SplitMix64::new(room_seed(cfg.seed, name));
    let mut terrain = build_room_terrain(name, kind, cfg, &mut rng);
    let mut room = RoomState::empty(name, terrain.clone());
    let mut id_gen = RoomIdGen::new(name, 0);

    match kind {
        RoomKind::Highway => {
            if is_highway_crossroads(name) {
                populate_npc_terminal(&mut room, &mut terrain, &mut id_gen);
            } else if cfg.enable_highway_lairs && is_highway_corridor(name) {
                populate_highway_lair(&mut room, &mut terrain, &mut id_gen, &mut rng);
            }
        }
        RoomKind::Normal => populate_normal_room(&mut room, &terrain, &mut id_gen, &mut rng),
        RoomKind::SourceKeeper => populate_sk_room(&mut room, &terrain, &mut id_gen, &mut rng),
        RoomKind::Center => populate_center_room(&mut room, &terrain, &mut id_gen, &mut rng),
    }
    room.terrain = terrain;

    if cfg.enable_terminal_nodes
        && let Some(pos) = find_terminal_node_position(&room, 0)
    {
        room.structures.push(Structure {
            id: id_gen.alloc(),
            pos,
            owner: None,
            hits: TERMINAL_NODE_HITS,
            hits_max: TERMINAL_NODE_HITS,
            store: Store::default(),
            off: false,
            data: StructureData::TerminalNode { active: true },
        });
    }
    room
}

fn build_room_terrain(
    name: RoomName,
    kind: RoomKind,
    cfg: SectorConfig,
    rng: &mut SplitMix64,
) -> Terrain {
    let mut terrain = Terrain::plain();
    for i in 0..ROOM_SIZE {
        set_wall(&mut terrain, i, 0);
        set_wall(&mut terrain, i, ROOM_SIZE - 1);
        set_wall(&mut terrain, 0, i);
        set_wall(&mut terrain, ROOM_SIZE - 1, i);
    }

    carve_border_exits(&mut terrain, name, cfg);
    if kind != RoomKind::Highway {
        carve_interior_features(&mut terrain, rng);
    } else {
        carve_highway_islands(&mut terrain, rng);
    }
    for (cx, cy) in [(2, 2), (ROOM_SIZE - 3, 2), (2, ROOM_SIZE - 3), (ROOM_SIZE - 3, ROOM_SIZE - 3)]
    {
        set_wall(&mut terrain, cx, cy);
    }
    carve_cross_corridors(&mut terrain);
    terrain
}

fn carve_border_exits(terrain: &mut Terrain, name: RoomName, cfg: SectorConfig) {
    let in_bounds = |n: RoomName| {
        i32::from(n.wx) >= i32::from(cfg.origin_wx)
            && i32::from(n.wx) < i32::from(cfg.origin_wx) + i32::from(cfg.width)
            && i32::from(n.wy) >= i32::from(cfg.origin_wy)
            && i32::from(n.wy) < i32::from(cfg.origin_wy) + i32::from(cfg.height)
    };
    let north = RoomName::from_coords(name.wx, name.wy - 1);
    if in_bounds(north) {
        let (start, len) = edge_opening(cfg.seed, name, north);
        for x in start..(start + len) {
            set_plain(terrain, x, 0);
            set_plain(terrain, x, 1);
        }
    }
    let south = RoomName::from_coords(name.wx, name.wy + 1);
    if in_bounds(south) {
        let (start, len) = edge_opening(cfg.seed, name, south);
        for x in start..(start + len) {
            set_plain(terrain, x, ROOM_SIZE - 1);
            set_plain(terrain, x, ROOM_SIZE - 2);
        }
    }
    let west = RoomName::from_coords(name.wx - 1, name.wy);
    if in_bounds(west) {
        let (start, len) = edge_opening(cfg.seed, name, west);
        for y in start..(start + len) {
            set_plain(terrain, 0, y);
            set_plain(terrain, 1, y);
        }
    }
    let east = RoomName::from_coords(name.wx + 1, name.wy);
    if in_bounds(east) {
        let (start, len) = edge_opening(cfg.seed, name, east);
        for y in start..(start + len) {
            set_plain(terrain, ROOM_SIZE - 1, y);
            set_plain(terrain, ROOM_SIZE - 2, y);
        }
    }
}

fn edge_opening(seed: u64, a: RoomName, b: RoomName) -> (u8, u8) {
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    let h = mix64(
        seed ^ ((u64::from(lo.wx.cast_unsigned()) << 48)
            | (u64::from(lo.wy.cast_unsigned()) << 32)
            | (u64::from(hi.wx.cast_unsigned()) << 16)
            | u64::from(hi.wy.cast_unsigned())),
    );
    let len = 8 + (h % 9) as u8;
    let start = 10 + ((h >> 8) % 20) as u8;
    (start, len)
}

fn carve_interior_features(terrain: &mut Terrain, rng: &mut SplitMix64) {
    // 4-6 natural wall blobs + 3-5 swamp patches, preserving clean room navigation.
    let blobs = 4 + rng.next_u8(3);
    for _ in 0..blobs {
        let cx = 6 + rng.next_u8(38);
        let cy = 6 + rng.next_u8(38);
        let rx = 2 + rng.next_u8(4);
        let ry = 2 + rng.next_u8(4);
        paint_disc(terrain, cx, cy, rx, ry, TileTerrain::Wall);
    }
    let swamps = 3 + rng.next_u8(3);
    for _ in 0..swamps {
        let cx = 5 + rng.next_u8(40);
        let cy = 5 + rng.next_u8(40);
        let rx = 2 + rng.next_u8(4);
        let ry = 2 + rng.next_u8(4);
        paint_disc(terrain, cx, cy, rx, ry, TileTerrain::Swamp);
    }
}

fn carve_highway_islands(terrain: &mut Terrain, rng: &mut SplitMix64) {
    // Small wall islands so S12 TerminalNodes always have valid natural wall tiles in highways.
    for _ in 0..2 {
        let cx = 12 + rng.next_u8(26);
        let cy = 12 + rng.next_u8(26);
        paint_disc(terrain, cx, cy, 2, 2, TileTerrain::Wall);
    }
}

fn carve_cross_corridors(terrain: &mut Terrain) {
    // Guarantees full connectivity between all 4 exits and interior POIs.
    for i in 2..(ROOM_SIZE - 2) {
        set_plain(terrain, i, 24);
        set_plain(terrain, i, 25);
        set_plain(terrain, 24, i);
        set_plain(terrain, 25, i);
    }
    // One lane per exit gap keeps interior walls available for wall-mounted sources.
    for i in exit_gap_midpoints(terrain, |i| (i, 0)) {
        (1..=25).for_each(|y| set_plain(terrain, i, y));
    }
    for i in exit_gap_midpoints(terrain, |i| (i, ROOM_SIZE - 1)) {
        (24..=(ROOM_SIZE - 2)).for_each(|y| set_plain(terrain, i, y));
    }
    for i in exit_gap_midpoints(terrain, |i| (0, i)) {
        (1..=25).for_each(|x| set_plain(terrain, x, i));
    }
    for i in exit_gap_midpoints(terrain, |i| (ROOM_SIZE - 1, i)) {
        (24..=(ROOM_SIZE - 2)).for_each(|x| set_plain(terrain, x, i));
    }
}

fn exit_gap_midpoints(terrain: &Terrain, edge: impl Fn(u8) -> (u8, u8)) -> Vec<u8> {
    let mut mids = Vec::new();
    let mut run_start = None;
    for i in 0..=ROOM_SIZE {
        let open = i < ROOM_SIZE && {
            let (x, y) = edge(i);
            tile_at(terrain, x, y) == TileTerrain::Plain
        };
        match (open, run_start) {
            (true, None) => run_start = Some(i),
            (false, Some(start)) => {
                mids.push(start + (i - start) / 2);
                run_start = None;
            }
            _ => {}
        }
    }
    mids
}

fn paint_disc(terrain: &mut Terrain, cx: u8, cy: u8, rx: u8, ry: u8, tile: TileTerrain) {
    let x0 = cx.saturating_sub(rx).max(2);
    let x1 = cx.saturating_add(rx).min(ROOM_SIZE - 3);
    let y0 = cy.saturating_sub(ry).max(2);
    let y1 = cy.saturating_add(ry).min(ROOM_SIZE - 3);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let dx = i32::from(x) - i32::from(cx);
            let dy = i32::from(y) - i32::from(cy);
            let a = i32::from(rx.max(1));
            let b = i32::from(ry.max(1));
            if dx * dx * b * b + dy * dy * a * a <= a * a * b * b
                && let Some(p) = Pos::new(x, y)
            {
                terrain.set(p, tile);
            }
        }
    }
}

fn populate_npc_terminal(room: &mut RoomState, terrain: &mut Terrain, id_gen: &mut RoomIdGen) {
    if let Some(pos) = Pos::new(25, 25) {
        terrain.set(pos, TileTerrain::Plain);
        room.structures.push(npc_terminal(id_gen.alloc(), pos));
    }
}

pub(crate) fn npc_terminal(id: ObjId, pos: Pos) -> Structure {
    Structure {
        id,
        pos,
        owner: None,
        hits: TERMINAL_HITS,
        hits_max: TERMINAL_HITS,
        store: Store::with_general_capacity(TERMINAL_CAPACITY),
        off: false,
        data: StructureData::Terminal { cooldown_time: 0 },
    }
}

fn populate_highway_lair(
    room: &mut RoomState,
    terrain: &mut Terrain,
    id_gen: &mut RoomIdGen,
    rng: &mut SplitMix64,
) {
    let used = Vec::new();
    if let Some(pos) = pick_poi_pos(terrain, &used, rng) {
        room.structures.push(Structure {
            id: id_gen.alloc(),
            pos,
            owner: None,
            hits: 0,
            hits_max: 0,
            store: Store::default(),
            off: false,
            data: StructureData::KeeperLair { next_spawn_time: None },
        });
    }
}

fn populate_normal_room(
    room: &mut RoomState,
    terrain: &Terrain,
    id_gen: &mut RoomIdGen,
    rng: &mut SplitMix64,
) {
    let source_count = if rng.next_f64() > 0.5 { 1 } else { 2 };
    let mut placer = Placer::new(terrain);
    for _ in 0..source_count {
        if let Some(pos) = placer.place_source(rng, false) {
            room.sources.push(new_source(id_gen, pos, SOURCE_ENERGY_NEUTRAL_CAPACITY));
        }
    }
    if let Some(pos) = placer.place_controller(rng) {
        room.structures.push(Structure {
            id: id_gen.alloc(),
            pos,
            owner: None,
            hits: 0,
            hits_max: 0,
            store: Store::default(),
            off: false,
            data: StructureData::Controller {
                level: 0,
                progress: 0,
                downgrade_time: None,
                safe_mode: None,
                safe_mode_available: 0,
                safe_mode_cooldown: None,
                reservation: None,
                upgrade_blocked: None,
                sign: None,
            },
        });
    }
    spawn_room_mineral(room, &mut placer, id_gen, rng, false);
}

fn populate_sk_room(
    room: &mut RoomState,
    terrain: &Terrain,
    id_gen: &mut RoomIdGen,
    rng: &mut SplitMix64,
) {
    let mut placer = Placer::new(terrain);
    for _ in 0..3 {
        if let Some(pos) = placer.place_source(rng, true) {
            room.sources.push(new_source(id_gen, pos, SOURCE_ENERGY_KEEPER_CAPACITY));
        }
    }
    spawn_room_mineral(room, &mut placer, id_gen, rng, true);
    for &pos in &placer.lairs {
        room.structures.push(Structure {
            id: id_gen.alloc(),
            pos,
            owner: None,
            hits: 0,
            hits_max: 0,
            store: Store::default(),
            off: false,
            data: StructureData::KeeperLair { next_spawn_time: None },
        });
    }
}

fn populate_center_room(
    room: &mut RoomState,
    terrain: &Terrain,
    id_gen: &mut RoomIdGen,
    rng: &mut SplitMix64,
) {
    let mut placer = Placer::new(terrain);
    for _ in 0..3 {
        if let Some(pos) = placer.place_source(rng, false) {
            room.sources.push(new_source(id_gen, pos, SOURCE_ENERGY_KEEPER_CAPACITY));
        }
    }
    spawn_room_mineral(room, &mut placer, id_gen, rng, false);
}

fn new_source(id_gen: &mut RoomIdGen, pos: Pos, capacity: u32) -> Source {
    Source {
        id: id_gen.alloc(),
        pos,
        energy: capacity,
        energy_capacity: capacity,
        next_regeneration_time: None,
        invader_harvested: 0,
    }
}

/// Official `cli/map.js` mineral roll: H/O 6/25, Z/K/U/L 3/25, X 1/25.
const MINERAL_WEIGHTS: [(ResourceType, u8); 7] = [
    (ResourceType::Hydrogen, 6),
    (ResourceType::Oxygen, 6),
    (ResourceType::Zynthium, 3),
    (ResourceType::Keanium, 3),
    (ResourceType::Utrium, 3),
    (ResourceType::Lemergium, 3),
    (ResourceType::Catalyst, 1),
];

fn roll_mineral_type(rng: &mut SplitMix64) -> ResourceType {
    let mut roll = rng.below(25) as u8;
    for (mineral, weight) in MINERAL_WEIGHTS {
        if roll < weight {
            return mineral;
        }
        roll -= weight;
    }
    ResourceType::Catalyst
}

fn spawn_room_mineral(
    room: &mut RoomState,
    placer: &mut Placer<'_>,
    id_gen: &mut RoomIdGen,
    rng: &mut SplitMix64,
    keeper_lair: bool,
) {
    let mineral_type = roll_mineral_type(rng);
    let Some(pos) = placer.place_mineral(rng, keeper_lair) else {
        return;
    };
    let roll = rng.next_f64();
    let density =
        (1u8..=4).find(|&d| roll <= MINERAL_DENSITY_PROBABILITY[usize::from(d)]).unwrap_or(4);
    room.minerals.push(Mineral {
        id: id_gen.alloc(),
        pos,
        mineral_type,
        amount: MINERAL_DENSITY[usize::from(density)],
        density,
        next_regeneration_time: None,
    });
}

const PLACE_TRIES: u32 = 1000;

/// Places natural objects on wall tiles with a walkable neighbour like official `cli/map.js`.
struct Placer<'a> {
    terrain: &'a Terrain,
    /// Walkable tiles connected to the room centre: map.js regenerates disconnected terrain, the
    /// synthetic generator instead refuses spots whose only open neighbours are sealed pockets.
    reachable: Vec<bool>,
    sources: Vec<Pos>,
    lairs: Vec<Pos>,
    controller: Option<Pos>,
}

impl<'a> Placer<'a> {
    fn new(terrain: &'a Terrain) -> Self {
        Self {
            terrain,
            reachable: flood_reachable(terrain),
            sources: Vec::new(),
            lairs: Vec::new(),
            controller: None,
        }
    }

    fn is_open_spot(&self, pos: Pos) -> bool {
        self.terrain.get(pos) == TileTerrain::Wall
            && overtick_types::Direction::ALL
                .into_iter()
                .filter_map(|d| pos.step(d))
                .any(|n| self.reachable[n.index()])
    }

    fn taken(&self, pos: Pos) -> bool {
        self.sources.contains(&pos) || self.lairs.contains(&pos) || self.controller == Some(pos)
    }

    /// Rolls `lo + floor(rand * span)` per axis until `ok`, then falls back to a scan.
    fn pick(
        &self,
        rng: &mut SplitMix64,
        lo: u8,
        span: u8,
        ok: impl Fn(&Self, Pos) -> bool,
    ) -> Option<Pos> {
        for _ in 0..PLACE_TRIES {
            let x = lo + rng.below(u64::from(span)) as u8;
            let y = lo + rng.below(u64::from(span)) as u8;
            if let Some(pos) = Pos::new(x, y)
                && ok(self, pos)
            {
                return Some(pos);
            }
        }
        (lo..lo + span)
            .flat_map(|y| (lo..lo + span).filter_map(move |x| Pos::new(x, y)))
            .find(|&pos| ok(self, pos))
    }

    fn place_source(&mut self, rng: &mut SplitMix64, keeper_lair: bool) -> Option<Pos> {
        let ok = |p: &Self, pos: Pos| {
            p.is_open_spot(pos) && !p.taken(pos) && (!keeper_lair || !p.lair_spots(pos).is_empty())
        };
        let pos = self.pick(rng, 3, 44, ok)?;
        self.sources.push(pos);
        if keeper_lair {
            self.add_lair(pos, rng);
        }
        Some(pos)
    }

    fn place_controller(&mut self, rng: &mut SplitMix64) -> Option<Pos> {
        let pos = self.pick(rng, 5, 40, |p, pos| p.is_open_spot(pos) && !p.taken(pos))?;
        self.controller = Some(pos);
        Some(pos)
    }

    fn place_mineral(&mut self, rng: &mut SplitMix64, keeper_lair: bool) -> Option<Pos> {
        let ok = |p: &Self, pos: Pos, spacing: u8| {
            p.is_open_spot(pos)
                && !p.taken(pos)
                && !p.sources.iter().chain(&p.controller).any(|o| o.range_to(pos) < spacing)
                && (!keeper_lair || !p.lair_spots(pos).is_empty())
        };
        // Synthetic terrain has few walls; relax map.js's 5-tile spacing rather than regenerate.
        let pos = self
            .pick(rng, 4, 42, |p, pos| ok(p, pos, 5))
            .or_else(|| self.pick(rng, 4, 42, |p, pos| ok(p, pos, 1)))?;
        if keeper_lair {
            self.add_lair(pos, rng);
        }
        Some(pos)
    }

    fn add_lair(&mut self, anchor: Pos, rng: &mut SplitMix64) {
        let spots = self.lair_spots(anchor);
        if !spots.is_empty() {
            let lair = spots[rng.below(spots.len() as u64) as usize];
            self.lairs.push(lair);
        }
    }

    /// Official `map.js` lair search: a depth-first walk over walkable tiles from the anchor,
    /// collecting walls first reached at walk distance 3..=5.
    fn lair_spots(&self, anchor: Pos) -> Vec<Pos> {
        let mut visited = [u8::MAX; 2500];
        visited[anchor.index()] = 0;
        let mut stack = vec![anchor];
        let mut spots = Vec::new();
        while let Some(cur) = stack.pop() {
            let distance = visited[cur.index()] + 1;
            for next in neighbors_with_self(cur) {
                if visited[next.index()] != u8::MAX {
                    continue;
                }
                visited[next.index()] = distance;
                let wall = self.terrain.get(next) == TileTerrain::Wall;
                if wall && (3..=5).contains(&distance) && self.is_free_lair_spot(next) {
                    spots.push(next);
                }
                if !wall && distance < 5 {
                    stack.push(next);
                }
            }
        }
        spots
    }

    fn is_free_lair_spot(&self, pos: Pos) -> bool {
        !self.sources.contains(&pos) && !self.lairs.contains(&pos) && !pos.is_edge()
    }
}

/// `map.js` walks all 9 offsets, the tile itself included; the visited mark makes it a no-op.
fn neighbors_with_self(cur: Pos) -> impl Iterator<Item = Pos> {
    (-1i16..=1).flat_map(move |dx| {
        (-1i16..=1).filter_map(move |dy| {
            let x = u8::try_from(i16::from(cur.x()) + dx).ok()?;
            let y = u8::try_from(i16::from(cur.y()) + dy).ok()?;
            Pos::new(x, y)
        })
    })
}

fn flood_reachable(terrain: &Terrain) -> Vec<bool> {
    let mut seen = vec![false; 2500];
    let Some(start) = Pos::new(25, 25) else {
        return seen;
    };
    let mut stack = vec![start];
    seen[start.index()] = terrain.get(start) != TileTerrain::Wall;
    while let Some(cur) = stack.pop() {
        if !seen[cur.index()] {
            continue;
        }
        for next in overtick_types::Direction::ALL.into_iter().filter_map(|d| cur.step(d)) {
            if !seen[next.index()] && terrain.get(next) != TileTerrain::Wall {
                seen[next.index()] = true;
                stack.push(next);
            }
        }
    }
    seen
}

fn pick_poi_pos(terrain: &mut Terrain, used: &[Pos], rng: &mut SplitMix64) -> Option<Pos> {
    for _ in 0..64 {
        let x = 6 + rng.next_u8(38);
        let y = 6 + rng.next_u8(38);
        if let Some(pos) = Pos::new(x, y)
            && used.iter().all(|&u| u.range_to(pos) >= 8)
        {
            clear_neighborhood(terrain, pos);
            connect_to_center(terrain, pos);
            return Some(pos);
        }
    }
    for min_dist in [4u8, 2, 1] {
        for y in 6..44u8 {
            for x in 6..44u8 {
                if let Some(pos) = Pos::new(x, y)
                    && used.iter().all(|&u| u.range_to(pos) >= min_dist)
                {
                    clear_neighborhood(terrain, pos);
                    connect_to_center(terrain, pos);
                    return Some(pos);
                }
            }
        }
    }
    None
}

fn clear_neighborhood(terrain: &mut Terrain, center: Pos) {
    for dy in -1_i8..=1 {
        for dx in -1_i8..=1 {
            let x = (i16::from(center.x()) + i16::from(dx)) as u8;
            let y = (i16::from(center.y()) + i16::from(dy)) as u8;
            set_plain(terrain, x, y);
        }
    }
}

fn connect_to_center(terrain: &mut Terrain, pos: Pos) {
    let (mut x, mut y) = (pos.x(), pos.y());
    while x != 25 {
        set_plain(terrain, x, y);
        x = if x < 25 { x + 1 } else { x - 1 };
    }
    while y != 25 {
        set_plain(terrain, x, y);
        y = if y < 25 { y + 1 } else { y - 1 };
    }
}

fn tile_at(terrain: &Terrain, x: u8, y: u8) -> TileTerrain {
    Pos::new(x, y).map_or(TileTerrain::Wall, |p| terrain.get(p))
}

fn set_wall(terrain: &mut Terrain, x: u8, y: u8) {
    if let Some(p) = Pos::new(x, y) {
        terrain.set(p, TileTerrain::Wall);
    }
}

fn set_plain(terrain: &mut Terrain, x: u8, y: u8) {
    if let Some(p) = Pos::new(x, y) {
        terrain.set(p, TileTerrain::Plain);
    }
}

fn room_seed(seed: u64, name: RoomName) -> u64 {
    mix64(seed ^ ((u64::from(name.wx.cast_unsigned()) << 32) | u64::from(name.wy.cast_unsigned())))
}

pub(crate) const fn mix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// Seeded stand-in for official `Math.random()` calls.
pub(crate) struct SplitMix64(u64);

impl SplitMix64 {
    pub(crate) const fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub(crate) const fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        mix64(self.0)
    }

    /// Uniform in `[0, 1)` like `Math.random()`.
    pub(crate) fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// `Math.floor(Math.random() * n)`; `0` when `n == 0`.
    pub(crate) fn below(&mut self, n: u64) -> u64 {
        if n == 0 { 0 } else { self.next_u64() % n }
    }

    const fn next_u8(&mut self, bound: u8) -> u8 {
        (self.next_u64() % (bound as u64)) as u8
    }
}

#[cfg(test)]
mod tests {
    use overtick_types::StructureType;

    use super::*;

    #[test]
    fn generates_deterministic_10x10_sector_with_matching_exits_and_nodes() {
        let cfg = SectorConfig { enable_terminal_nodes: true, ..SectorConfig::default() };
        let w1 = generate_sector_world(cfg);
        let w2 = generate_sector_world(cfg);
        assert_eq!(w1, w2, "sector generation must be bit-exact deterministic");
        assert_eq!(w1.rooms.len(), 100);

        let mut highways = 0;
        let mut centers = 0;
        let mut sks = 0;
        let mut normals = 0;
        for (&name, room) in &w1.rooms {
            match classify_room(name) {
                RoomKind::Highway => {
                    highways += 1;
                    assert!(room.controller().is_none());
                    assert!(room.sources.is_empty());
                }
                RoomKind::Center => {
                    centers += 1;
                    assert_eq!(room.sources.len(), 3);
                    assert_eq!(room.minerals.len(), 1);
                }
                RoomKind::SourceKeeper => {
                    sks += 1;
                    assert_eq!(room.sources.len(), 3);
                    let lairs: Vec<_> = room
                        .structures
                        .iter()
                        .filter(|s| s.structure_type() == StructureType::KeeperLair)
                        .collect();
                    assert_eq!(lairs.len(), 4);
                    // cli/map.js omits nextSpawnTime; the first keeper comes ENERGY_REGEN_TIME later.
                    assert!(lairs.iter().all(|s| matches!(
                        s.data,
                        StructureData::KeeperLair { next_spawn_time: None }
                    )));
                }
                RoomKind::Normal => {
                    normals += 1;
                    assert!(room.controller().is_some());
                    assert!((1..=2).contains(&room.sources.len()));
                    assert_eq!(room.minerals.len(), 1);
                }
            }
            // Natural obstacles (Sources, Minerals, Controllers) sit on wall tiles with walkable neighbors.
            let has_walkable_neighbor = |pos: Pos| {
                overtick_types::Direction::ALL
                    .into_iter()
                    .filter_map(|d| pos.step(d))
                    .any(|n| room.terrain.get(n) != TileTerrain::Wall)
            };
            for s in &room.sources {
                assert_eq!(room.terrain.get(s.pos), TileTerrain::Wall);
                assert!(has_walkable_neighbor(s.pos), "source at {:?} in {name} walled off", s.pos);
            }
            for m in &room.minerals {
                assert_eq!(room.terrain.get(m.pos), TileTerrain::Wall);
                assert!(
                    has_walkable_neighbor(m.pos),
                    "mineral at {:?} in {name} walled off",
                    m.pos
                );
            }
            if let Some(ctrl) = room.controller() {
                assert_eq!(room.terrain.get(ctrl.pos), TileTerrain::Wall);
                assert!(
                    has_walkable_neighbor(ctrl.pos),
                    "controller at {:?} in {name} walled off",
                    ctrl.pos
                );
            }
            // Every room gets an active S12 TerminalNode on a valid wall tile
            assert!(
                room.structures
                    .iter()
                    .any(|s| matches!(s.data, StructureData::TerminalNode { active: true })),
                "room {name} missing active TerminalNode"
            );

            // Verify shared east/south exits match neighbor room borders symmetrically
            let east = RoomName::from_coords(name.wx + 1, name.wy);
            if let Some(er) = w1.rooms.get(&east) {
                for y in 0..ROOM_SIZE {
                    let a = tile_at(&room.terrain, ROOM_SIZE - 1, y);
                    let b = tile_at(&er.terrain, 0, y);
                    assert_eq!(a, b, "exit mismatch {name} <-> {east} at y={y}");
                }
            }
        }
        assert_eq!((highways, centers, sks, normals), (19, 1, 8, 72));
        // Across the 10×10 active-node sector, opposite corners are terminal-connected!
        assert!(
            w1.has_terminal_connection(RoomName::from_coords(0, -10), RoomName::from_coords(9, -1))
        );
    }

    #[test]
    fn multi_sector_generates_2x1_sectors_with_bidirectional_center_portals() {
        let cfg = SectorConfig::multi_sector(2, 1, 77);
        let world = generate_sector_world(cfg);
        assert_eq!(world.rooms.len(), 21 * 11);

        let centers: Vec<RoomName> =
            world.rooms.keys().copied().filter(|&r| classify_room(r) == RoomKind::Center).collect();
        assert_eq!(centers.len(), 2);
        let portals_a: Vec<RoomName> = world.rooms[&centers[0]]
            .structures
            .iter()
            .filter_map(|s| match s.data {
                StructureData::Portal { destination_room, .. } => Some(destination_room),
                _ => None,
            })
            .collect();
        let portals_b: Vec<RoomName> = world.rooms[&centers[1]]
            .structures
            .iter()
            .filter_map(|s| match s.data {
                StructureData::Portal { destination_room, .. } => Some(destination_room),
                _ => None,
            })
            .collect();
        assert_eq!(portals_a.len(), 5);
        assert!(portals_a.iter().all(|&d| d == centers[1]));
        assert_eq!(portals_b.len(), 5);
        assert!(portals_b.iter().all(|&d| d == centers[0]));
    }

    #[test]
    fn natural_objects_follow_map_js_odds_and_lair_rules() {
        let mut rng = SplitMix64::new(5);
        let mut counts = std::collections::BTreeMap::new();
        for _ in 0..25_000 {
            *counts.entry(format!("{:?}", roll_mineral_type(&mut rng))).or_insert(0u32) += 1;
        }
        let share = |name: &str| f64::from(counts[name]) / 25_000.0;
        assert!((share("Hydrogen") - 0.24).abs() < 0.02);
        assert!((share("Zynthium") - 0.12).abs() < 0.02);
        assert!((share("Catalyst") - 0.04).abs() < 0.01);

        let world = generate_sector_world(SectorConfig::multi_sector(2, 2, 11));
        let normals: Vec<&RoomState> = world
            .rooms
            .iter()
            .filter(|(n, _)| classify_room(**n) == RoomKind::Normal)
            .map(|(_, r)| r)
            .collect();
        let singles = normals.iter().filter(|r| r.sources.len() == 1).count();
        assert!((singles * 100 / normals.len()).abs_diff(50) <= 10, "{singles}/{}", normals.len());
        for (&name, room) in &world.rooms {
            if classify_room(name) != RoomKind::SourceKeeper {
                continue;
            }
            let anchors: Vec<Pos> = room
                .sources
                .iter()
                .map(|s| s.pos)
                .chain(room.minerals.iter().map(|m| m.pos))
                .collect();
            for lair in
                room.structures.iter().filter(|s| s.structure_type() == StructureType::KeeperLair)
            {
                assert_eq!(room.terrain.get(lair.pos), TileTerrain::Wall, "lair on wall in {name}");
                assert!(anchors.iter().any(|a| (1..=5).contains(&a.range_to(lair.pos))));
            }
        }
    }
}
