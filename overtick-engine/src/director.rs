use overtick_types::{
    BodyPart, BodyPartType, Creep, Deposit, MarketOrder, ObjId, OrderType, Pos, ROOM_SIZE,
    ResourceType, RoomName, Store, Structure, StructureData, StructureType, TileTerrain, UserId,
    constants::{
        BODYPART_HITS, CARRY_CAPACITY, CREEP_LIFE_TIME, DEPOSIT_DECAY_TIME,
        POWER_BANK_CAPACITY_CRIT, POWER_BANK_CAPACITY_MAX, POWER_BANK_CAPACITY_MIN,
        POWER_BANK_DECAY, POWER_BANK_HITS,
    },
};

use crate::{
    meter::RuleMod,
    state::World,
    stronghold::{expand_strongholds, sector_deposit_type, spawn_stronghold},
    worldgen::{RoomKind, classify_room, mix64},
};

/// Configuration for the deterministic world ecosystem spawner (`WorldDirectorMod`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirectorConfig {
    pub seed: u64,
    pub power_bank_interval: u32,
    pub deposit_interval: u32,
    pub stronghold_interval: u32,
    /// Fallback interval-based raid check (`0` disables interval raids).
    pub invader_interval: u32,
    /// Official `source.invader_harvested` cumulative energy threshold per room (~100k; `0` disables).
    pub invader_harvest_threshold: u32,
    /// Enable `expandStrongholds` satellite level-0 `InvaderCore` spawning.
    pub expand_strongholds: bool,
    /// Official standard NPC market order restock interval in ticks (`0` disables).
    pub npc_market_interval: u32,
}

impl Default for DirectorConfig {
    fn default() -> Self {
        Self {
            seed: 0x00D1_EC70_0000_0001,
            power_bank_interval: 500,
            deposit_interval: 1000,
            stronghold_interval: 50_000,
            invader_interval: 0,
            invader_harvest_threshold: 100_000,
            expand_strongholds: true,
            npc_market_interval: 500,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvaderRole {
    Melee,
    Ranged,
    Healer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvaderSize {
    Small,
    Big,
}

/// Official Screeps Invader body templates (`small`/`big` × `melee`/`ranged`/`healer`,
/// optionally boosted for high-RCL / Source Keeper raids).
#[must_use]
pub fn invader_body(role: InvaderRole, size: InvaderSize, boosted: bool) -> Vec<BodyPart> {
    invader_body_tiered(role, size, if boosted { 2 } else { 0 })
}

fn invader_body_tiered(role: InvaderRole, size: InvaderSize, tier: u8) -> Vec<BodyPart> {
    let mut parts = Vec::new();
    let push =
        |v: &mut Vec<BodyPart>, kind: BodyPartType, n: usize, boost: Option<ResourceType>| {
            v.extend(std::iter::repeat_n(BodyPart { kind, hits: BODYPART_HITS, boost }, n));
        };
    let tough = match tier {
        0 => None,
        1 => Some(ResourceType::GhodiumOxide),
        2 => Some(ResourceType::GhodiumAlkalide),
        _ => Some(ResourceType::CatalyzedGhodiumAlkalide),
    };
    let atk = match tier {
        0 => None,
        1 => Some(ResourceType::UtriumHydride),
        2 => Some(ResourceType::UtriumAcid),
        _ => Some(ResourceType::CatalyzedUtriumAcid),
    };
    let work = match tier {
        0 => None,
        1 => Some(ResourceType::ZynthiumHydride),
        2 => Some(ResourceType::ZynthiumAcid),
        _ => Some(ResourceType::CatalyzedZynthiumAcid),
    };
    let rng = match tier {
        0 => None,
        1 => Some(ResourceType::KeaniumOxide),
        2 => Some(ResourceType::KeaniumAlkalide),
        _ => Some(ResourceType::CatalyzedKeaniumAlkalide),
    };
    let heal = match tier {
        0 => None,
        1 => Some(ResourceType::LemergiumOxide),
        2 => Some(ResourceType::LemergiumAlkalide),
        _ => Some(ResourceType::CatalyzedLemergiumAlkalide),
    };
    match (role, size) {
        (InvaderRole::Melee, InvaderSize::Small) => {
            push(&mut parts, BodyPartType::Tough, 2, tough);
            push(&mut parts, BodyPartType::Attack, 3, atk);
            push(&mut parts, BodyPartType::Move, 5, None);
        }
        (InvaderRole::Ranged, InvaderSize::Small) => {
            push(&mut parts, BodyPartType::Tough, 2, tough);
            push(&mut parts, BodyPartType::RangedAttack, 3, rng);
            push(&mut parts, BodyPartType::Move, 5, None);
        }
        (InvaderRole::Healer, InvaderSize::Small) => {
            push(&mut parts, BodyPartType::Heal, 5, heal);
            push(&mut parts, BodyPartType::Move, 5, None);
        }
        (InvaderRole::Melee, InvaderSize::Big) => {
            push(&mut parts, BodyPartType::Tough, 5, tough);
            push(&mut parts, BodyPartType::Work, 5, work);
            push(&mut parts, BodyPartType::Attack, 15, atk);
            push(&mut parts, BodyPartType::Move, 25, None);
        }
        (InvaderRole::Ranged, InvaderSize::Big) => {
            push(&mut parts, BodyPartType::Tough, 5, tough);
            push(&mut parts, BodyPartType::RangedAttack, 20, rng);
            push(&mut parts, BodyPartType::Move, 25, None);
        }
        (InvaderRole::Healer, InvaderSize::Big) => {
            push(&mut parts, BodyPartType::Heal, 25, heal);
            push(&mut parts, BodyPartType::Move, 25, None);
        }
    }
    parts
}

/// Plans a deterministic RCL-scaled Invader raid squad matching official `genInvaders` tiers.
#[must_use]
pub fn plan_invader_squad(rcl: u8, seed: u64) -> Vec<Vec<BodyPart>> {
    let h = mix64(seed);
    let primary = if h & 1 == 0 { InvaderRole::Melee } else { InvaderRole::Ranged };
    let secondary = if h & 1 == 0 { InvaderRole::Ranged } else { InvaderRole::Melee };
    match rcl {
        0..=3 => vec![invader_body_tiered(primary, InvaderSize::Small, 0)],
        4..=5 => vec![
            invader_body_tiered(primary, InvaderSize::Small, 0),
            invader_body_tiered(secondary, InvaderSize::Small, 0),
            invader_body_tiered(InvaderRole::Healer, InvaderSize::Small, 0),
        ],
        6 => vec![
            invader_body_tiered(primary, InvaderSize::Big, 0),
            invader_body_tiered(secondary, InvaderSize::Small, 0),
            invader_body_tiered(InvaderRole::Healer, InvaderSize::Big, 0),
        ],
        7 => vec![
            invader_body_tiered(InvaderRole::Melee, InvaderSize::Big, 2),
            invader_body_tiered(InvaderRole::Ranged, InvaderSize::Big, 2),
            invader_body_tiered(InvaderRole::Ranged, InvaderSize::Big, 2),
            invader_body_tiered(InvaderRole::Healer, InvaderSize::Big, 2),
        ],
        _ => vec![
            invader_body_tiered(InvaderRole::Melee, InvaderSize::Big, 3),
            invader_body_tiered(InvaderRole::Ranged, InvaderSize::Big, 3),
            invader_body_tiered(InvaderRole::Ranged, InvaderSize::Big, 3),
            invader_body_tiered(InvaderRole::Healer, InvaderSize::Big, 3),
        ],
    }
}

/// Plans an official Source Keeper room harvest-raid squad (3–5 big 50-part boosted invaders).
#[must_use]
pub fn plan_sk_invader_squad(seed: u64) -> Vec<Vec<BodyPart>> {
    let h = mix64(seed);
    let tier = if h & 1 == 0 { 2 } else { 3 };
    let mut squad = vec![
        invader_body_tiered(InvaderRole::Melee, InvaderSize::Big, tier),
        invader_body_tiered(InvaderRole::Ranged, InvaderSize::Big, tier),
        invader_body_tiered(InvaderRole::Healer, InvaderSize::Big, tier),
    ];
    if (h >> 2) % 3 >= 1 {
        squad.push(invader_body_tiered(InvaderRole::Ranged, InvaderSize::Big, tier));
    }
    if (h >> 4) % 3 == 2 {
        squad.push(invader_body_tiered(InvaderRole::Healer, InvaderSize::Big, tier));
    }
    squad
}

/// Spawns an Invader squad on adjacent open exit tiles in `room_name`.
pub fn spawn_invader_wave(
    world: &mut World,
    room_name: RoomName,
    bodies: &[Vec<BodyPart>],
    seed: u64,
) -> Vec<ObjId> {
    let time = world.time;
    let exits = match world.rooms.get(&room_name) {
        Some(room) => pick_exit_cluster(room, bodies.len(), seed ^ u64::from(time)),
        None => return Vec::new(),
    };
    let mut ids = Vec::with_capacity(exits.len());
    for (idx, (body, pos)) in bodies.iter().zip(exits).enumerate() {
        let id = world.alloc_global_id(time);
        let hits_max = (body.len() as u32) * u32::from(BODYPART_HITS);
        let carry_cap =
            (body.iter().filter(|p| p.kind == BodyPartType::Carry).count() as u32) * CARRY_CAPACITY;
        if let Some(room) = world.rooms.get_mut(&room_name) {
            room.creeps.push(Creep {
                id,
                name: format!("invader_{time}_{idx}").into(),
                owner: UserId::INVADER,
                pos,
                body: body.clone(),
                hits: hits_max,
                hits_max,
                fatigue: 0,
                age_time: Some(time + CREEP_LIFE_TIME),
                spawning: false,
                store: Store::with_general_capacity(carry_cap),
                say: None,
                stronghold_id: None,
            });
            ids.push(id);
        }
    }
    if !ids.is_empty() {
        world.active_rooms.insert(room_name);
    }
    ids
}

/// Deterministic `RuleMod` that populates Highway `PowerBank`s and `Deposit`s,
/// Source-Keeper `InvaderCore` strongholds + satellite expansion, and `invaderHarvested` /
/// interval-triggered Invader raid squads.
#[derive(Debug, Clone, Copy)]
pub struct WorldDirectorMod {
    pub config: DirectorConfig,
}

impl WorldDirectorMod {
    #[must_use]
    pub const fn new(config: DirectorConfig) -> Self {
        Self { config }
    }
}

impl Default for WorldDirectorMod {
    fn default() -> Self {
        Self::new(DirectorConfig::default())
    }
}

const fn is_due(time: u32, interval: u32) -> bool {
    interval > 0 && time.is_multiple_of(interval)
}

impl RuleMod for WorldDirectorMod {
    fn post_global_tick(&self, world: &mut World) {
        let t = world.time;
        if t == 0 {
            return;
        }
        let cfg = self.config;
        if is_due(t, cfg.power_bank_interval) {
            spawn_highway_power_bank(world, cfg.seed, t);
        }
        if is_due(t, cfg.deposit_interval) {
            spawn_highway_deposit(world, cfg.seed, t);
        }
        if is_due(t, cfg.stronghold_interval) {
            spawn_sk_stronghold(world, cfg.seed, t);
        }
        if cfg.expand_strongholds {
            let _ = expand_strongholds(world, cfg.seed ^ 0x5555);
        }
        if cfg.invader_harvest_threshold > 0 {
            trigger_harvest_invader_raids(world, cfg.invader_harvest_threshold, cfg.seed, t);
        }
        if is_due(t, cfg.invader_interval) {
            spawn_normal_invader_raid(world, cfg.seed, t);
        }
        if is_due(t, cfg.npc_market_interval) {
            let _ = restock_npc_market_orders(world, cfg.seed ^ 0x6666);
        }
    }
}

/// Official standard NPC market catalog: `(resource, base_price_milli, order_amount)`.
const NPC_SELL_CATALOG: &[(ResourceType, u64, u32)] = &[
    (ResourceType::Energy, 1_000, 50_000),
    (ResourceType::Hydrogen, 5_000, 10_000),
    (ResourceType::Oxygen, 5_000, 10_000),
    (ResourceType::Utrium, 6_000, 10_000),
    (ResourceType::Lemergium, 6_000, 10_000),
    (ResourceType::Keanium, 6_000, 10_000),
    (ResourceType::Zynthium, 6_000, 10_000),
    (ResourceType::Catalyst, 12_000, 10_000),
];

const NPC_BUY_CATALOG: &[(ResourceType, u64, u32)] = &[
    (ResourceType::Hydrogen, 4_000, 10_000),
    (ResourceType::Oxygen, 4_000, 10_000),
    (ResourceType::Utrium, 4_500, 10_000),
    (ResourceType::Lemergium, 4_500, 10_000),
    (ResourceType::Keanium, 4_500, 10_000),
    (ResourceType::Zynthium, 4_500, 10_000),
    (ResourceType::Catalyst, 9_000, 10_000),
    (ResourceType::UtriumBar, 25_000, 2_000),
    (ResourceType::LemergiumBar, 25_000, 2_000),
    (ResourceType::ZynthiumBar, 25_000, 2_000),
    (ResourceType::KeaniumBar, 25_000, 2_000),
    (ResourceType::Oxidant, 25_000, 2_000),
    (ResourceType::Reductant, 25_000, 2_000),
    (ResourceType::Purifier, 45_000, 2_000),
    (ResourceType::GhodiumMelt, 60_000, 2_000),
    (ResourceType::Battery, 10_000, 2_000),
];

const MAX_NPC_ORDERS_PER_SIDE: usize = 2;

/// Restocks deterministic NPC `Buy` and `Sell` orders on every room hosting an unowned
/// NPC `StructureTerminal` (typically highway crossroads). Cleans depleted NPC orders first.
pub fn restock_npc_market_orders(world: &mut World, seed: u64) -> usize {
    let time = world.time;
    world.orders.retain(|_, o| o.user.is_some() || o.remaining_amount > 0);

    let npc_rooms: Vec<RoomName> = world
        .rooms
        .iter()
        .filter(|(_, room)| {
            room.structures
                .iter()
                .any(|s| s.structure_type() == StructureType::Terminal && s.owner.is_none())
        })
        .map(|(&name, _)| name)
        .collect();

    let mut created = 0usize;
    for room_name in npc_rooms {
        let room_seed = mix64(
            seed ^ u64::from(time)
                ^ ((u64::from(room_name.wx.cast_unsigned()) << 32)
                    | u64::from(room_name.wy.cast_unsigned())),
        );
        created += restock_npc_side(world, room_name, OrderType::Sell, NPC_SELL_CATALOG, room_seed);
        created += restock_npc_side(
            world,
            room_name,
            OrderType::Buy,
            NPC_BUY_CATALOG,
            mix64(room_seed ^ 0xBEEF),
        );
    }
    created
}

fn restock_npc_side(
    world: &mut World,
    room_name: RoomName,
    order_type: OrderType,
    catalog: &[(ResourceType, u64, u32)],
    seed: u64,
) -> usize {
    let existing = world
        .orders
        .values()
        .filter(|o| {
            o.user.is_none() && o.room_name == Some(room_name) && o.order_type == order_type
        })
        .count();
    if existing >= MAX_NPC_ORDERS_PER_SIDE || catalog.is_empty() {
        return 0;
    }
    let time = world.time;
    let mut created = 0usize;
    let mut h = seed;
    for _ in existing..MAX_NPC_ORDERS_PER_SIDE {
        h = mix64(h);
        let (resource_type, base_price, amount) = catalog[(h as usize) % catalog.len()];
        let variance_bps = 850 + ((h >> 16) % 301); // 0.85x..=1.15x
        let price_milli = (base_price.saturating_mul(variance_bps) / 1000).max(1);
        let id = world.alloc_global_id(time);
        world.orders.insert(
            id,
            MarketOrder {
                id,
                user: None,
                order_type,
                resource_type,
                room_name: Some(room_name),
                price_milli,
                total_amount: amount,
                remaining_amount: amount,
                amount,
                active: true,
                created: time,
            },
        );
        created += 1;
    }
    created
}

fn trigger_harvest_invader_raids(world: &mut World, threshold: u32, seed: u64, time: u32) {
    let triggered: Vec<(RoomName, RoomKind, u8)> = world
        .rooms
        .iter()
        .filter_map(|(&rname, room)| {
            let kind = classify_room(rname);
            if kind == RoomKind::Highway
                || world.room_status_of(rname).status != overtick_types::RoomStatusKind::Normal
                || room.safe_mode_owner(time).is_some()
                || room.creeps.iter().any(|c| c.owner == UserId::INVADER)
            {
                return None;
            }
            let total: u32 = room.sources.iter().map(|s| s.invader_harvested).sum();
            if total < threshold {
                return None;
            }
            let rcl = room_controller_level(room);
            Some((rname, kind, rcl))
        })
        .collect();

    for (rname, kind, rcl) in triggered {
        if let Some(room) = world.rooms.get_mut(&rname) {
            for src in &mut room.sources {
                src.invader_harvested = 0;
            }
        }
        let bodies = if kind == RoomKind::SourceKeeper {
            plan_sk_invader_squad(seed ^ u64::from(time))
        } else {
            plan_invader_squad(rcl, seed ^ u64::from(time))
        };
        let _ = spawn_invader_wave(world, rname, &bodies, seed ^ 0x4445);
    }
}

fn room_controller_level(room: &overtick_types::RoomState) -> u8 {
    room.controller().map_or(0, |c| match c.data {
        StructureData::Controller { level, .. } => level,
        _ => 0,
    })
}

fn pick_candidate_room(
    world: &World,
    seed: u64,
    time: u32,
    pred: impl Fn(RoomName, &overtick_types::RoomState) -> bool,
) -> Option<RoomName> {
    let candidates: Vec<RoomName> = world
        .rooms
        .iter()
        .filter(|(name, room)| pred(**name, room))
        .map(|(&name, _)| name)
        .collect();
    pick_room(&candidates, seed, time)
}

fn spawn_highway_power_bank(world: &mut World, seed: u64, time: u32) {
    let Some(rname) = pick_candidate_room(world, seed ^ 0x1111, time, |name, room| {
        classify_room(name) == RoomKind::Highway
            && !room.structures.iter().any(|s| s.structure_type() == StructureType::PowerBank)
    }) else {
        return;
    };
    let Some(pos) =
        world.rooms.get(&rname).and_then(|r| find_open_interior_tile(r, seed ^ 0x1112, time))
    else {
        return;
    };
    let id = world.alloc_global_id(time);
    let span = u64::from(POWER_BANK_CAPACITY_MAX - POWER_BANK_CAPACITY_MIN + 1);
    let mut power_amt = POWER_BANK_CAPACITY_MIN + (mix64(seed ^ u64::from(time)) % span) as u32;
    let crit_roll = (mix64(seed ^ 0x1113 ^ u64::from(time)) as f64) / ((u64::MAX as f64) + 1.0);
    if crit_roll < POWER_BANK_CAPACITY_CRIT {
        power_amt = power_amt.saturating_add(POWER_BANK_CAPACITY_MAX);
    }
    let mut store = Store::with_general_capacity(0);
    store.add_unchecked(ResourceType::Power, power_amt);
    if let Some(room) = world.rooms.get_mut(&rname) {
        room.structures.push(Structure {
            id,
            pos,
            owner: None,
            hits: POWER_BANK_HITS,
            hits_max: POWER_BANK_HITS,
            store,
            off: false,
            data: StructureData::PowerBank { decay_time: time + POWER_BANK_DECAY },
        });
        world.active_rooms.insert(rname);
    }
}

fn spawn_highway_deposit(world: &mut World, seed: u64, time: u32) {
    let Some(rname) = pick_candidate_room(world, seed ^ 0x2222, time, |name, room| {
        classify_room(name) == RoomKind::Highway && room.deposits.is_empty()
    }) else {
        return;
    };
    let Some(pos) =
        world.rooms.get(&rname).and_then(|r| find_open_interior_tile(r, seed ^ 0x2223, time))
    else {
        return;
    };
    let id = world.alloc_global_id(time);
    let deposit_type = sector_deposit_type(rname);
    if let Some(room) = world.rooms.get_mut(&rname) {
        room.deposits.push(Deposit {
            id,
            pos,
            deposit_type,
            harvested: 0,
            cooldown_time: 0,
            decay_time: time + DEPOSIT_DECAY_TIME,
        });
        world.active_rooms.insert(rname);
    }
}

fn room_sector_key(room: RoomName) -> (i16, i16) {
    (room.wx.div_euclid(10), room.wy.div_euclid(10))
}

fn spawn_sk_stronghold(world: &mut World, seed: u64, time: u32) {
    let busy_sectors: std::collections::BTreeSet<(i16, i16)> = world
        .rooms
        .iter()
        .filter(|(_, r)| {
            r.structures.iter().any(|s| s.structure_type() == StructureType::InvaderCore)
        })
        .map(|(&name, _)| room_sector_key(name))
        .collect();
    let Some(rname) = pick_candidate_room(world, seed ^ 0x3333, time, |name, room| {
        classify_room(name) == RoomKind::SourceKeeper
            && !busy_sectors.contains(&room_sector_key(name))
            && !room.structures.iter().any(|s| s.structure_type() == StructureType::InvaderCore)
    }) else {
        return;
    };
    const STRONGHOLD_LEVEL_WEIGHTS: [u8; 10] = [1, 1, 1, 2, 2, 2, 3, 3, 4, 5];
    let level = STRONGHOLD_LEVEL_WEIGHTS[(mix64(seed ^ u64::from(time)) as usize) % 10];
    // Official `genStrongholds` spawns strongholds with a 5000-tick deploy countdown.
    let _ = spawn_stronghold(world, rname, level, Some(5_000), seed ^ 0x3334);
}

fn spawn_normal_invader_raid(world: &mut World, seed: u64, time: u32) {
    let Some(rname) = pick_candidate_room(world, seed ^ 0x4444, time, |name, room| {
        classify_room(name) == RoomKind::Normal
            && room.safe_mode_owner(time).is_none()
            && room
                .creeps
                .iter()
                .any(|c| !matches!(c.owner, UserId::INVADER | UserId::SOURCE_KEEPER))
            && !room.creeps.iter().any(|c| c.owner == UserId::INVADER)
    }) else {
        return;
    };
    let rcl = world.rooms.get(&rname).map_or(0, room_controller_level);
    let bodies = plan_invader_squad(rcl, seed ^ u64::from(time));
    let _ = spawn_invader_wave(world, rname, &bodies, seed ^ 0x4446);
}

fn pick_room(candidates: &[RoomName], seed: u64, time: u32) -> Option<RoomName> {
    if candidates.is_empty() {
        return None;
    }
    let idx = (mix64(seed ^ u64::from(time)) as usize) % candidates.len();
    Some(candidates[idx])
}

fn find_open_interior_tile(room: &overtick_types::RoomState, seed: u64, time: u32) -> Option<Pos> {
    let mut h = mix64(seed ^ u64::from(time));
    for _ in 0..64 {
        h = mix64(h);
        let x = 6 + (h % 38) as u8;
        let y = 6 + ((h >> 8) % 38) as u8;
        if let Some(pos) = Pos::new(x, y)
            && room.terrain.get(pos) != TileTerrain::Wall
            && !room.structures.iter().any(|s| s.pos == pos)
            && !room.sources.iter().any(|s| s.pos == pos)
            && !room.minerals.iter().any(|m| m.pos == pos)
            && !room.deposits.iter().any(|d| d.pos == pos)
            && !room.creeps.iter().any(|c| c.pos == pos)
            && !room.power_creeps.iter().any(|pc| pc.pos == pos)
        {
            return Some(pos);
        }
    }
    None
}

fn pick_exit_cluster(room: &overtick_types::RoomState, count: usize, seed: u64) -> Vec<Pos> {
    let mut exits = Vec::new();
    for i in 1..(ROOM_SIZE - 1) {
        for ((x, y), (bx, by)) in [
            ((i, 1), (i, 0)),
            ((i, ROOM_SIZE - 2), (i, ROOM_SIZE - 1)),
            ((1, i), (0, i)),
            ((ROOM_SIZE - 2, i), (ROOM_SIZE - 1, i)),
        ] {
            if let (Some(pos), Some(border)) = (Pos::new(x, y), Pos::new(bx, by))
                && room.terrain.get(border) != TileTerrain::Wall
                && is_invader_spawn_tile_free(room, pos)
                && !exits.contains(&pos)
            {
                exits.push(pos);
            }
        }
    }
    if exits.is_empty() || count == 0 {
        return Vec::new();
    }
    let start = (mix64(seed) as usize) % exits.len();
    let anchor = exits.remove(start);
    let mut chosen = vec![anchor];
    while chosen.len() < count && !exits.is_empty() {
        let last = chosen[chosen.len() - 1];
        if let Some((idx, _)) = exits.iter().enumerate().min_by_key(|(_, p)| p.range_to(last)) {
            chosen.push(exits.remove(idx));
        }
    }
    chosen
}

fn is_invader_spawn_tile_free(room: &overtick_types::RoomState, pos: Pos) -> bool {
    room.terrain.get(pos) != TileTerrain::Wall
        && !room.creeps.iter().any(|c| c.pos == pos)
        && !room.power_creeps.iter().any(|p| p.pos == pos)
        && !room.sources.iter().any(|s| s.pos == pos)
        && !room.minerals.iter().any(|m| m.pos == pos)
        && !room.deposits.iter().any(|d| d.pos == pos)
        && !room.structures.iter().any(|s| {
            s.pos == pos
                && (s.structure_type().is_obstacle()
                    || matches!(
                        s.data,
                        StructureData::Rampart { is_public: false, .. }
                            if s.owner != Some(UserId::INVADER)
                    ))
        })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use overtick_types::{BodyPartType, Creep, ObjId, Pos, StructureType, UserId};

    use super::*;
    use crate::worldgen::{SectorConfig, generate_sector_world};

    #[test]
    fn director_spawns_power_bank_deposit_stronghold_and_invader_deterministically() {
        let mut world = generate_sector_world(SectorConfig::default());
        let normal_room = *world
            .rooms
            .keys()
            .find(|&&r| classify_room(r) == RoomKind::Normal)
            .expect("normal room");
        world.rooms.get_mut(&normal_room).unwrap().creeps.push(Creep::new(
            ObjId::from_u64(999),
            "miner",
            UserId(10),
            Pos::new(25, 25).unwrap(),
            &[BodyPartType::Work],
        ));
        world.active_rooms.insert(normal_room);

        let director = WorldDirectorMod::new(DirectorConfig {
            seed: 12345,
            power_bank_interval: 2,
            deposit_interval: 2,
            stronghold_interval: 2,
            invader_interval: 2,
            invader_harvest_threshold: 0,
            expand_strongholds: false,
            npc_market_interval: 0,
        });

        let empty = BTreeMap::new();
        world.step_with_global_and_mod(&empty, &[], &director);
        let pb_count: usize = world
            .rooms
            .values()
            .flat_map(|r| &r.structures)
            .filter(|s| s.structure_type() == StructureType::PowerBank)
            .count();
        let dep_count: usize = world.rooms.values().map(|r| r.deposits.len()).sum();
        let core_count: usize = world
            .rooms
            .values()
            .flat_map(|r| &r.structures)
            .filter(|s| s.structure_type() == StructureType::InvaderCore)
            .count();
        let inv_count: usize = world
            .rooms
            .values()
            .flat_map(|r| &r.creeps)
            .filter(|c| c.owner == UserId::INVADER)
            .count();
        assert_eq!((pb_count, dep_count, core_count, inv_count), (1, 1, 1, 1));
    }

    #[test]
    fn invader_harvested_threshold_triggers_rcl_scaled_squad_and_resets_counter() {
        let mut world = generate_sector_world(SectorConfig::default());
        let normal_room = *world
            .rooms
            .keys()
            .find(|&&r| classify_room(r) == RoomKind::Normal)
            .expect("normal room");
        {
            let room = world.rooms.get_mut(&normal_room).unwrap();
            if let Some(ctrl) =
                room.structures.iter_mut().find(|s| s.structure_type() == StructureType::Controller)
            {
                ctrl.owner = Some(UserId(10));
                if let StructureData::Controller { level, .. } = &mut ctrl.data {
                    *level = 7;
                }
            }
            room.sources[0].invader_harvested = 100_000;
        }
        world.active_rooms.insert(normal_room);

        let director = WorldDirectorMod::new(DirectorConfig {
            seed: 99,
            power_bank_interval: 0,
            deposit_interval: 0,
            stronghold_interval: 0,
            invader_interval: 0,
            invader_harvest_threshold: 100_000,
            expand_strongholds: false,
            npc_market_interval: 0,
        });
        world.step_with_global_and_mod(&BTreeMap::new(), &[], &director);
        let room = &world.rooms[&normal_room];
        assert_eq!(room.sources[0].invader_harvested, 0);
        let raiders: Vec<&Creep> =
            room.creeps.iter().filter(|c| c.owner == UserId::INVADER).collect();
        assert_eq!(raiders.len(), 4, "RCL 7 spawns a 4-creep big boosted squad");
        assert!(raiders.iter().all(|c| c.body.len() == 50));
        assert!(raiders.iter().any(|c| c.body.iter().any(|p| p.boost.is_some())));
    }

    #[test]
    fn director_restocks_npc_market_orders_on_crossroads_terminals_and_supports_deals() {
        use overtick_types::{
            GlobalIntent, MarketAction,
            constants::{TERMINAL_CAPACITY, TERMINAL_HITS},
        };

        let mut world = generate_sector_world(SectorConfig::default());
        let u1 = UserId(10);
        world.register_user(u1, "trader");
        world.users.get_mut(&u1).unwrap().credits_milli = 100_000_000;

        let normal_room = *world
            .rooms
            .keys()
            .find(|&&r| classify_room(r) == RoomKind::Normal)
            .expect("normal room");
        {
            let room = world.rooms.get_mut(&normal_room).unwrap();
            if let Some(ctrl) =
                room.structures.iter_mut().find(|s| s.structure_type() == StructureType::Controller)
            {
                ctrl.owner = Some(u1);
                if let StructureData::Controller { level, .. } = &mut ctrl.data {
                    *level = 6;
                }
            }
            let mut store = Store::with_general_capacity(TERMINAL_CAPACITY);
            store.add(ResourceType::Energy, 100_000);
            room.structures.push(Structure {
                id: ObjId::from_u64(888),
                pos: Pos::new(25, 25).unwrap(),
                owner: Some(u1),
                hits: TERMINAL_HITS,
                hits_max: TERMINAL_HITS,
                store,
                off: false,
                data: StructureData::Terminal { cooldown_time: 0 },
            });
        }
        world.active_rooms.insert(normal_room);

        let director = WorldDirectorMod::new(DirectorConfig {
            seed: 777,
            power_bank_interval: 0,
            deposit_interval: 0,
            stronghold_interval: 0,
            invader_interval: 0,
            invader_harvest_threshold: 0,
            expand_strongholds: false,
            npc_market_interval: 2,
        });
        world.step_with_global_and_mod(&BTreeMap::new(), &[], &director);

        let sell_order = world
            .orders
            .values()
            .find(|o| o.user.is_none() && o.order_type == OrderType::Sell)
            .cloned()
            .expect("NPC sell order restocked at crossroads terminal");
        let buy_count = world
            .orders
            .values()
            .filter(|o| o.user.is_none() && o.order_type == OrderType::Buy)
            .count();
        assert_eq!(buy_count, 2);

        // Execute a real market deal against the Director's NPC sell order!
        let deal = GlobalIntent::Market(MarketAction::Deal {
            order_id: sell_order.id,
            amount: 100,
            target_room: Some(normal_room),
        });
        let report = world.step_with_global_and_mod(&BTreeMap::new(), &[(u1, deal)], &director);
        assert_eq!(report.global_codes, vec![overtick_types::ErrorCode::Ok]);
        assert_eq!(
            world.orders[&sell_order.id].remaining_amount,
            sell_order.remaining_amount - 100
        );
    }
}
