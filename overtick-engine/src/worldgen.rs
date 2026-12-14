use overtick_types::{
    Mineral, Pos, ROOM_SIZE, ResourceType, RoomName, Source, Store, Structure, StructureData,
    Terrain, TileTerrain,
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
        let origin_wx = if sx >= 2 { -i16::try_from((sx / 2) * 10).unwrap_or(10) } else { 0 };
        let origin_wy = if sy >= 2 {
            -i16::try_from((sy / 2) * 10).unwrap_or(10)
        } else {
            -i16::try_from(height).unwrap_or(11)
        };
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
        RoomKind::Normal => populate_normal_room(&mut room, &mut terrain, &mut id_gen, &mut rng),
        RoomKind::SourceKeeper => populate_sk_room(&mut room, &mut terrain, &mut id_gen, &mut rng),
        RoomKind::Center => populate_center_room(&mut room, &mut terrain, &mut id_gen, &mut rng),
    }
    // Official Screeps mapgen places natural obstacles on wall tiles so PathFinder routes around them.
    for s in &room.sources {
        terrain.set(s.pos, TileTerrain::Wall);
    }
    for m in &room.minerals {
        terrain.set(m.pos, TileTerrain::Wall);
    }
    if let Some(ctrl) = room.controller() {
        terrain.set(ctrl.pos, TileTerrain::Wall);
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
    for i in 1..(ROOM_SIZE - 1) {
        carve_vertical_if_open(terrain, i, 0, 1..=25);
        carve_vertical_if_open(terrain, i, ROOM_SIZE - 1, 24..=(ROOM_SIZE - 2));
        carve_horizontal_if_open(terrain, 0, i, 1..=25);
        carve_horizontal_if_open(terrain, ROOM_SIZE - 1, i, 24..=(ROOM_SIZE - 2));
    }
}

fn carve_vertical_if_open(
    terrain: &mut Terrain,
    x: u8,
    edge_y: u8,
    ys: std::ops::RangeInclusive<u8>,
) {
    if tile_at(terrain, x, edge_y) == TileTerrain::Plain {
        for y in ys {
            set_plain(terrain, x, y);
        }
    }
}

fn carve_horizontal_if_open(
    terrain: &mut Terrain,
    edge_x: u8,
    y: u8,
    xs: std::ops::RangeInclusive<u8>,
) {
    if tile_at(terrain, edge_x, y) == TileTerrain::Plain {
        for x in xs {
            set_plain(terrain, x, y);
        }
    }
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
        room.structures.push(Structure {
            id: id_gen.alloc(),
            pos,
            owner: None,
            hits: TERMINAL_HITS,
            hits_max: TERMINAL_HITS,
            store: Store::with_general_capacity(TERMINAL_CAPACITY),
            off: false,
            data: StructureData::Terminal { cooldown_time: 0 },
        });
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
            data: StructureData::KeeperLair { next_spawn_time: Some(1) },
        });
    }
}

fn populate_normal_room(
    room: &mut RoomState,
    terrain: &mut Terrain,
    id_gen: &mut RoomIdGen,
    rng: &mut SplitMix64,
) {
    let source_count = if rng.next_u8(4) == 0 { 1 } else { 2 };
    let mut used = Vec::new();
    for _ in 0..source_count {
        if let Some(pos) = pick_poi_pos(terrain, &used, rng) {
            used.push(pos);
            room.sources.push(Source {
                id: id_gen.alloc(),
                pos,
                energy: SOURCE_ENERGY_NEUTRAL_CAPACITY,
                energy_capacity: SOURCE_ENERGY_NEUTRAL_CAPACITY,
                next_regeneration_time: None,
                invader_harvested: 0,
            });
        }
    }
    if let Some(ctrl_pos) = pick_poi_pos(terrain, &used, rng) {
        used.push(ctrl_pos);
        room.structures.push(Structure {
            id: id_gen.alloc(),
            pos: ctrl_pos,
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
    spawn_room_mineral(room, terrain, &mut used, id_gen, rng);
}

fn populate_sk_room(
    room: &mut RoomState,
    terrain: &mut Terrain,
    id_gen: &mut RoomIdGen,
    rng: &mut SplitMix64,
) {
    let mut used = Vec::new();
    for _ in 0..3 {
        if let Some(pos) = pick_poi_pos(terrain, &used, rng) {
            used.push(pos);
            room.sources.push(Source {
                id: id_gen.alloc(),
                pos,
                energy: SOURCE_ENERGY_KEEPER_CAPACITY,
                energy_capacity: SOURCE_ENERGY_KEEPER_CAPACITY,
                next_regeneration_time: None,
                invader_harvested: 0,
            });
            spawn_keeper_lair_near(room, terrain, pos, &mut used, id_gen);
        }
    }
    if let Some(min_pos) = spawn_room_mineral(room, terrain, &mut used, id_gen, rng) {
        spawn_keeper_lair_near(room, terrain, min_pos, &mut used, id_gen);
    }
}

fn populate_center_room(
    room: &mut RoomState,
    terrain: &mut Terrain,
    id_gen: &mut RoomIdGen,
    rng: &mut SplitMix64,
) {
    let mut used = Vec::new();
    if let Some(center) = Pos::new(25, 25) {
        used.push(center);
    }
    for _ in 0..3 {
        if let Some(pos) = pick_poi_pos(terrain, &used, rng) {
            used.push(pos);
            room.sources.push(Source {
                id: id_gen.alloc(),
                pos,
                energy: SOURCE_ENERGY_KEEPER_CAPACITY,
                energy_capacity: SOURCE_ENERGY_KEEPER_CAPACITY,
                next_regeneration_time: None,
                invader_harvested: 0,
            });
        }
    }
    spawn_room_mineral(room, terrain, &mut used, id_gen, rng);
}

fn spawn_room_mineral(
    room: &mut RoomState,
    terrain: &mut Terrain,
    used: &mut Vec<Pos>,
    id_gen: &mut RoomIdGen,
    rng: &mut SplitMix64,
) -> Option<Pos> {
    const MINERALS: [ResourceType; 7] = [
        ResourceType::Hydrogen,
        ResourceType::Oxygen,
        ResourceType::Utrium,
        ResourceType::Lemergium,
        ResourceType::Keanium,
        ResourceType::Zynthium,
        ResourceType::Catalyst,
    ];
    let pos = pick_poi_pos(terrain, used, rng)?;
    used.push(pos);
    let mtype = MINERALS[usize::from(rng.next_u8(7))];
    let roll = (rng.next_u64() as f64) / ((u64::MAX as f64) + 1.0);
    let density =
        (1u8..=4).find(|&d| roll < MINERAL_DENSITY_PROBABILITY[usize::from(d)]).unwrap_or(4);
    room.minerals.push(Mineral {
        id: id_gen.alloc(),
        pos,
        mineral_type: mtype,
        amount: MINERAL_DENSITY[usize::from(density)],
        density,
        next_regeneration_time: None,
    });
    Some(pos)
}

fn spawn_keeper_lair_near(
    room: &mut RoomState,
    terrain: &mut Terrain,
    anchor: Pos,
    used: &mut Vec<Pos>,
    id_gen: &mut RoomIdGen,
) {
    let lx = if anchor.x() > 25 { anchor.x() - 3 } else { anchor.x() + 3 };
    let ly = if anchor.y() > 25 { anchor.y() - 3 } else { anchor.y() + 3 };
    let pos = Pos::new(lx.clamp(5, 44), ly.clamp(5, 44)).unwrap_or(anchor);
    clear_neighborhood(terrain, pos);
    used.push(pos);
    room.structures.push(Structure {
        id: id_gen.alloc(),
        pos,
        owner: None,
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::KeeperLair { next_spawn_time: Some(1) },
    });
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

struct SplitMix64(u64);

impl SplitMix64 {
    const fn new(seed: u64) -> Self {
        Self(seed)
    }

    const fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        mix64(self.0)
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
                    let lairs = room
                        .structures
                        .iter()
                        .filter(|s| s.structure_type() == StructureType::KeeperLair)
                        .count();
                    assert_eq!(lairs, 4);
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
}
