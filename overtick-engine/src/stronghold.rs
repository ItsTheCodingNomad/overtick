use overtick_pathfinder::{
    CostMatrix, Goal, RoomDecision, SearchOpts, TerrainProvider, WorldPos, search,
};
use overtick_types::{
    BodyPart, BodyPartType, BoostAction, Creep, CreepAction, Effect, EffectId, EventKind, ObjId,
    Pos, PowerId, ResourceType, RoomEvent, RoomName, SpawningCreep, Store, Structure,
    StructureData, StructureType, Terrain, TileTerrain, TowerAction, UserId,
    constants::{
        ATTACK_POWER, BODYPART_HITS, CARRY_CAPACITY, CONTAINER_HITS, INVADER_CORE_CREEP_SPAWN_TIME,
        INVADER_CORE_EXPAND_TIME, INVADER_CORE_HITS, NUKE_DAMAGE_CENTER, NUKE_DAMAGE_SPLASH,
        RAMPART_HITS_MAX, RANGED_ATTACK_POWER, ROAD_HITS, STRONGHOLD_DECAY_TICKS,
        STRONGHOLD_RAMPART_HITS, TOWER_CAPACITY, TOWER_ENERGY_COST, TOWER_HITS, TOWER_POWER_ATTACK,
        tower_effectiveness,
    },
};
use smallvec::SmallVec;

use crate::{
    processor::{
        combat::CombatLedger,
        intents::RoomIntentTable,
        movement::MovementPlanner,
        spawn::try_born_orphaned_creep,
        structures::{destroy_structure, reset_controller_after_core},
    },
    state::{RoomIdGen, RoomState, World},
    worldgen::{RoomKind, classify_room, mix64},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StrongholdTile {
    pub structure_type: StructureType,
    pub dx: i8,
    pub dy: i8,
}

#[derive(Debug, Clone, Copy)]
pub struct StrongholdTemplate {
    pub name: &'static str,
    pub reward_level: u8,
    pub structures: &'static [StrongholdTile],
}

const fn tile(structure_type: StructureType, dx: i8, dy: i8) -> StrongholdTile {
    StrongholdTile { structure_type, dx, dy }
}

const BUNKER1_TILES: &[StrongholdTile] = &[
    tile(StructureType::InvaderCore, 0, 0),
    tile(StructureType::Rampart, 0, 0),
    tile(StructureType::Rampart, 1, 1),
    tile(StructureType::Tower, 1, 1),
    tile(StructureType::Road, 0, 1),
    tile(StructureType::Rampart, 0, 1),
    tile(StructureType::Container, 1, 0),
    tile(StructureType::Road, 1, 0),
    tile(StructureType::Rampart, 1, 0),
];

const BUNKER2_TILES: &[StrongholdTile] = &[
    tile(StructureType::InvaderCore, 0, 0),
    tile(StructureType::Rampart, 0, 0),
    tile(StructureType::Tower, 1, 1),
    tile(StructureType::Rampart, 1, 1),
    tile(StructureType::Tower, -1, -1),
    tile(StructureType::Rampart, -1, -1),
    tile(StructureType::Road, 0, -1),
    tile(StructureType::Rampart, 0, -1),
    tile(StructureType::Road, 1, -1),
    tile(StructureType::Rampart, 1, -1),
    tile(StructureType::Road, -1, 1),
    tile(StructureType::Rampart, -1, 1),
    tile(StructureType::Road, 0, 1),
    tile(StructureType::Rampart, 0, 1),
    tile(StructureType::Container, 1, 0),
    tile(StructureType::Road, 1, 0),
    tile(StructureType::Rampart, 1, 0),
    tile(StructureType::Container, -1, 0),
    tile(StructureType::Road, -1, 0),
    tile(StructureType::Rampart, -1, 0),
];

const BUNKER3_TILES: &[StrongholdTile] = &[
    tile(StructureType::InvaderCore, 0, 0),
    tile(StructureType::Rampart, 0, 0),
    tile(StructureType::Tower, 1, 1),
    tile(StructureType::Rampart, 1, 1),
    tile(StructureType::Tower, -1, -1),
    tile(StructureType::Rampart, -1, -1),
    tile(StructureType::Tower, -1, 1),
    tile(StructureType::Rampart, -1, 1),
    tile(StructureType::Road, -2, -1),
    tile(StructureType::Rampart, -2, -1),
    tile(StructureType::Road, 0, -1),
    tile(StructureType::Rampart, 0, -1),
    tile(StructureType::Road, -1, 0),
    tile(StructureType::Rampart, -1, 0),
    tile(StructureType::Road, 1, 0),
    tile(StructureType::Rampart, 1, 0),
    tile(StructureType::Road, -2, 1),
    tile(StructureType::Rampart, -2, 1),
    tile(StructureType::Road, 0, 1),
    tile(StructureType::Rampart, 0, 1),
    tile(StructureType::Road, -2, 2),
    tile(StructureType::Rampart, -2, 2),
    tile(StructureType::Road, -1, 2),
    tile(StructureType::Rampart, -1, 2),
    tile(StructureType::Road, 1, 2),
    tile(StructureType::Rampart, 1, 2),
    tile(StructureType::Container, 1, -1),
    tile(StructureType::Road, 1, -1),
    tile(StructureType::Rampart, 1, -1),
    tile(StructureType::Container, -2, 0),
    tile(StructureType::Road, -2, 0),
    tile(StructureType::Rampart, -2, 0),
    tile(StructureType::Container, 0, 2),
    tile(StructureType::Road, 0, 2),
    tile(StructureType::Rampart, 0, 2),
];

const BUNKER4_TILES: &[StrongholdTile] = &[
    tile(StructureType::InvaderCore, 0, 0),
    tile(StructureType::Rampart, 0, 0),
    tile(StructureType::Tower, 1, 1),
    tile(StructureType::Rampart, 1, 1),
    tile(StructureType::Tower, -1, -1),
    tile(StructureType::Rampart, -1, -1),
    tile(StructureType::Tower, -1, 1),
    tile(StructureType::Rampart, -1, 1),
    tile(StructureType::Tower, 1, -1),
    tile(StructureType::Rampart, 1, -1),
    tile(StructureType::Road, -2, -2),
    tile(StructureType::Rampart, -2, -2),
    tile(StructureType::Road, -1, -2),
    tile(StructureType::Rampart, -1, -2),
    tile(StructureType::Road, 1, -2),
    tile(StructureType::Rampart, 1, -2),
    tile(StructureType::Road, 2, -2),
    tile(StructureType::Rampart, 2, -2),
    tile(StructureType::Road, -2, -1),
    tile(StructureType::Rampart, -2, -1),
    tile(StructureType::Road, 0, -1),
    tile(StructureType::Rampart, 0, -1),
    tile(StructureType::Road, 2, -1),
    tile(StructureType::Rampart, 2, -1),
    tile(StructureType::Road, -1, 0),
    tile(StructureType::Rampart, -1, 0),
    tile(StructureType::Road, 1, 0),
    tile(StructureType::Rampart, 1, 0),
    tile(StructureType::Road, -2, 1),
    tile(StructureType::Rampart, -2, 1),
    tile(StructureType::Road, 0, 1),
    tile(StructureType::Rampart, 0, 1),
    tile(StructureType::Road, 2, 1),
    tile(StructureType::Rampart, 2, 1),
    tile(StructureType::Road, -2, 2),
    tile(StructureType::Rampart, -2, 2),
    tile(StructureType::Road, -1, 2),
    tile(StructureType::Rampart, -1, 2),
    tile(StructureType::Road, 1, 2),
    tile(StructureType::Rampart, 1, 2),
    tile(StructureType::Road, 2, 2),
    tile(StructureType::Rampart, 2, 2),
    tile(StructureType::Container, 2, 0),
    tile(StructureType::Road, 2, 0),
    tile(StructureType::Rampart, 2, 0),
    tile(StructureType::Container, -2, 0),
    tile(StructureType::Road, -2, 0),
    tile(StructureType::Rampart, -2, 0),
    tile(StructureType::Container, 0, 2),
    tile(StructureType::Road, 0, 2),
    tile(StructureType::Rampart, 0, 2),
    tile(StructureType::Container, 0, -2),
    tile(StructureType::Road, 0, -2),
    tile(StructureType::Rampart, 0, -2),
];

const BUNKER5_TILES: &[StrongholdTile] = &[
    tile(StructureType::InvaderCore, 0, 0),
    tile(StructureType::Rampart, 0, 0),
    tile(StructureType::Tower, 1, 1),
    tile(StructureType::Rampart, 1, 1),
    tile(StructureType::Tower, -1, -1),
    tile(StructureType::Rampart, -1, -1),
    tile(StructureType::Tower, -1, 1),
    tile(StructureType::Rampart, -1, 1),
    tile(StructureType::Tower, 1, -1),
    tile(StructureType::Rampart, 1, -1),
    tile(StructureType::Tower, 0, -2),
    tile(StructureType::Rampart, 0, -2),
    tile(StructureType::Tower, 0, 2),
    tile(StructureType::Rampart, 0, 2),
    tile(StructureType::Road, -2, -3),
    tile(StructureType::Rampart, -2, -3),
    tile(StructureType::Road, -1, -3),
    tile(StructureType::Rampart, -1, -3),
    tile(StructureType::Road, 0, -3),
    tile(StructureType::Rampart, 0, -3),
    tile(StructureType::Road, 1, -3),
    tile(StructureType::Rampart, 1, -3),
    tile(StructureType::Road, 2, -3),
    tile(StructureType::Rampart, 2, -3),
    tile(StructureType::Road, -3, -2),
    tile(StructureType::Rampart, -3, -2),
    tile(StructureType::Road, -1, -2),
    tile(StructureType::Rampart, -1, -2),
    tile(StructureType::Road, 1, -2),
    tile(StructureType::Rampart, 1, -2),
    tile(StructureType::Road, 3, -2),
    tile(StructureType::Rampart, 3, -2),
    tile(StructureType::Road, -3, -1),
    tile(StructureType::Rampart, -3, -1),
    tile(StructureType::Road, -2, -1),
    tile(StructureType::Rampart, -2, -1),
    tile(StructureType::Road, 0, -1),
    tile(StructureType::Rampart, 0, -1),
    tile(StructureType::Road, 2, -1),
    tile(StructureType::Rampart, 2, -1),
    tile(StructureType::Road, 3, -1),
    tile(StructureType::Rampart, 3, -1),
    tile(StructureType::Road, -3, 0),
    tile(StructureType::Rampart, -3, 0),
    tile(StructureType::Road, -2, 0),
    tile(StructureType::Rampart, -2, 0),
    tile(StructureType::Road, -1, 0),
    tile(StructureType::Rampart, -1, 0),
    tile(StructureType::Road, 1, 0),
    tile(StructureType::Rampart, 1, 0),
    tile(StructureType::Road, 2, 0),
    tile(StructureType::Rampart, 2, 0),
    tile(StructureType::Road, 3, 0),
    tile(StructureType::Rampart, 3, 0),
    tile(StructureType::Road, -3, 1),
    tile(StructureType::Rampart, -3, 1),
    tile(StructureType::Road, -2, 1),
    tile(StructureType::Rampart, -2, 1),
    tile(StructureType::Road, 0, 1),
    tile(StructureType::Rampart, 0, 1),
    tile(StructureType::Road, 2, 1),
    tile(StructureType::Rampart, 2, 1),
    tile(StructureType::Road, 3, 1),
    tile(StructureType::Rampart, 3, 1),
    tile(StructureType::Road, -3, 2),
    tile(StructureType::Rampart, -3, 2),
    tile(StructureType::Road, -1, 2),
    tile(StructureType::Rampart, -1, 2),
    tile(StructureType::Road, 1, 2),
    tile(StructureType::Rampart, 1, 2),
    tile(StructureType::Road, 3, 2),
    tile(StructureType::Rampart, 3, 2),
    tile(StructureType::Road, -2, 3),
    tile(StructureType::Rampart, -2, 3),
    tile(StructureType::Road, -1, 3),
    tile(StructureType::Rampart, -1, 3),
    tile(StructureType::Road, 0, 3),
    tile(StructureType::Rampart, 0, 3),
    tile(StructureType::Road, 1, 3),
    tile(StructureType::Rampart, 1, 3),
    tile(StructureType::Road, 2, 3),
    tile(StructureType::Rampart, 2, 3),
    tile(StructureType::Container, 2, 2),
    tile(StructureType::Road, 2, 2),
    tile(StructureType::Rampart, 2, 2),
    tile(StructureType::Container, -2, -2),
    tile(StructureType::Road, -2, -2),
    tile(StructureType::Rampart, -2, -2),
    tile(StructureType::Container, 2, -2),
    tile(StructureType::Road, 2, -2),
    tile(StructureType::Rampart, 2, -2),
    tile(StructureType::Container, -2, 2),
    tile(StructureType::Road, -2, 2),
    tile(StructureType::Rampart, -2, 2),
];

pub const STRONGHOLD_TEMPLATES: [StrongholdTemplate; 5] = [
    StrongholdTemplate { name: "bunker1", reward_level: 1, structures: BUNKER1_TILES },
    StrongholdTemplate { name: "bunker2", reward_level: 2, structures: BUNKER2_TILES },
    StrongholdTemplate { name: "bunker3", reward_level: 3, structures: BUNKER3_TILES },
    StrongholdTemplate { name: "bunker4", reward_level: 4, structures: BUNKER4_TILES },
    StrongholdTemplate { name: "bunker5", reward_level: 5, structures: BUNKER5_TILES },
];

const CORE_AMOUNTS: [u32; 6] = [0, 1_000, 16_000, 60_000, 400_000, 3_000_000];
const CORE_DENSITIES: [u32; 6] = [10, 220, 1_400, 5_100, 14_000, 31_500];
const CONTAINER_AMOUNTS: [u32; 6] = [0, 500, 4_000, 10_000, 50_000, 360_000];

const CONTAINER_REWARDS: &[(ResourceType, u32)] = &[
    (ResourceType::UtriumBar, 5),
    (ResourceType::LemergiumBar, 5),
    (ResourceType::ZynthiumBar, 5),
    (ResourceType::KeaniumBar, 5),
    (ResourceType::Oxidant, 5),
    (ResourceType::Reductant, 5),
    (ResourceType::Purifier, 5),
    (ResourceType::GhodiumMelt, 20),
    (ResourceType::Battery, 10),
    (ResourceType::Composite, 10),
    (ResourceType::Crystal, 15),
    (ResourceType::Liquid, 30),
];

#[must_use]
pub fn stronghold_template(name: &str) -> Option<&'static StrongholdTemplate> {
    STRONGHOLD_TEMPLATES.iter().find(|t| t.name == name)
}

#[must_use]
pub fn stronghold_template_for_level(level: u8) -> Option<&'static StrongholdTemplate> {
    let idx = usize::from(level).checked_sub(1)?;
    STRONGHOLD_TEMPLATES.get(idx)
}

#[must_use]
pub fn sector_deposit_type(room: RoomName) -> ResourceType {
    match (room.wx >= 0, room.wy >= 0) {
        (true, false) => ResourceType::Metal,
        (false, false) => ResourceType::Silicon,
        (true, true) => ResourceType::Biomass,
        (false, true) => ResourceType::Mist,
    }
}

/// Deterministic equivalent of `@screeps/engine/src/utils.js::calcReward`.
#[must_use]
pub fn calc_reward_store(
    rewards: &[(ResourceType, u32)],
    total_density: u32,
    max_picks: usize,
    mut seed: u64,
) -> Store {
    let mut store = Store::default();
    if rewards.is_empty() || total_density == 0 {
        return store;
    }
    let mut pool: Vec<(ResourceType, u32)> = rewards.to_vec();
    let mut remaining = total_density;
    let mut picks = 0usize;
    while !pool.is_empty() && remaining > 0 && picks < max_picks {
        seed = mix64(seed);
        let idx = (seed as usize) % pool.len();
        let (res, density) = pool.remove(idx);
        if density == 0 || density > remaining {
            continue;
        }
        let max_count = remaining / density;
        seed = mix64(seed);
        let count = if pool.is_empty() || picks + 1 == max_picks {
            max_count
        } else {
            1 + ((seed as u32) % max_count)
        };
        store.add_unchecked(res, count);
        remaining = remaining.saturating_sub(count.saturating_mul(density));
        picks += 1;
    }
    store
}

#[must_use]
pub fn core_reward_store(deposit_type: ResourceType, level: u8, seed: u64) -> Store {
    let lvl = usize::from(level.min(5));
    if lvl == 0 {
        return Store::default();
    }
    let chain = match deposit_type {
        ResourceType::Silicon => [
            ResourceType::Wire,
            ResourceType::Switch,
            ResourceType::Transistor,
            ResourceType::Microchip,
            ResourceType::Circuit,
            ResourceType::Device,
        ],
        ResourceType::Metal => [
            ResourceType::Alloy,
            ResourceType::Tube,
            ResourceType::Fixtures,
            ResourceType::Frame,
            ResourceType::Hydraulics,
            ResourceType::Machine,
        ],
        ResourceType::Biomass => [
            ResourceType::Cell,
            ResourceType::Phlegm,
            ResourceType::Tissue,
            ResourceType::Muscle,
            ResourceType::Organoid,
            ResourceType::Organism,
        ],
        _ => [
            ResourceType::Condensate,
            ResourceType::Concentrate,
            ResourceType::Extract,
            ResourceType::Spirit,
            ResourceType::Emanation,
            ResourceType::Essence,
        ],
    };
    let pairs: Vec<(ResourceType, u32)> =
        chain.iter().take(lvl + 1).copied().zip(CORE_DENSITIES.iter().copied()).collect();
    calc_reward_store(&pairs, CORE_AMOUNTS[lvl], pairs.len(), seed)
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StrongholdError {
    #[error("stronghold level must be 1..=5, got {0}")]
    InvalidLevel(u8),
    #[error("room {0} not found")]
    RoomNotFound(RoomName),
    #[error("no valid footprint for {template} in {room}")]
    NoValidFootprint { template: &'static str, room: RoomName },
}

/// Spawns a Stronghold (`bunker1..5`) in `room` at a valid open footprint.
/// If `deploy_delay` is `Some(d)` with `d > 0`, places a deploying `InvaderCore` with
/// `EFFECT_INVULNERABILITY` until `world.time + d`; otherwise deploys all bunker structures immediately.
pub fn spawn_stronghold(
    world: &mut World,
    room_name: RoomName,
    level: u8,
    deploy_delay: Option<u32>,
    seed: u64,
) -> Result<ObjId, StrongholdError> {
    let tpl = stronghold_template_for_level(level).ok_or(StrongholdError::InvalidLevel(level))?;
    let time = world.time;
    let center = {
        let room = world.rooms.get(&room_name).ok_or(StrongholdError::RoomNotFound(room_name))?;
        find_stronghold_center(room, tpl, seed ^ u64::from(time))
            .ok_or(StrongholdError::NoValidFootprint { template: tpl.name, room: room_name })?
    };

    let core_id = world.alloc_global_id(time);
    let deposit_type = sector_deposit_type(room_name);
    let deploy_time = deploy_delay.filter(|&d| d > 0).map(|d| time + d);

    let Some(room) = world.rooms.get_mut(&room_name) else {
        return Err(StrongholdError::RoomNotFound(room_name));
    };
    let initial_hits = if deploy_time.is_some() { 0 } else { INVADER_CORE_HITS };
    room.structures.push(Structure {
        id: core_id,
        pos: center,
        owner: Some(UserId::INVADER),
        hits: initial_hits,
        hits_max: initial_hits,
        store: Store::default(),
        off: false,
        data: StructureData::InvaderCore {
            level,
            deploy_time,
            template_name: Some(tpl.name.into()),
            deposit_type: Some(deposit_type),
            spawning: None,
        },
    });
    if let Some(dt) = deploy_time {
        room.effects.insert(
            core_id,
            SmallVec::from_slice(&[Effect {
                id: EffectId::INVULNERABILITY,
                level: 0,
                end_time: dt,
            }]),
        );
    } else {
        let mut id_gen = RoomIdGen::new(room_name, time);
        deploy_stronghold_structures(room, &mut id_gen, core_id, center, tpl, time, seed);
    }
    world.active_rooms.insert(room_name);
    Ok(core_id)
}

fn find_stronghold_center(room: &RoomState, tpl: &StrongholdTemplate, seed: u64) -> Option<Pos> {
    let mut h = mix64(seed);
    for _ in 0..128 {
        h = mix64(h);
        let x = 7 + (h % 36) as u8;
        let y = 7 + ((h >> 8) % 36) as u8;
        if let Some(pos) = Pos::new(x, y)
            && footprint_clear(room, pos, tpl)
        {
            return Some(pos);
        }
    }
    for y in 7..43 {
        for x in 7..43 {
            if let Some(pos) = Pos::new(x, y)
                && footprint_clear(room, pos, tpl)
            {
                return Some(pos);
            }
        }
    }
    None
}

fn footprint_clear(room: &RoomState, center: Pos, tpl: &StrongholdTemplate) -> bool {
    for tile in tpl.structures {
        let Some(pos) = offset_pos(center, tile.dx, tile.dy) else {
            return false;
        };
        if room.terrain.get(pos) == TileTerrain::Wall {
            return false;
        }
        if room.sources.iter().any(|s| s.pos.range_to(pos) <= 1)
            || room.minerals.iter().any(|m| m.pos.range_to(pos) <= 1)
        {
            return false;
        }
        if room.structures.iter().any(|s| {
            s.pos == pos
                && matches!(
                    s.structure_type(),
                    StructureType::Controller
                        | StructureType::KeeperLair
                        | StructureType::Portal
                        | StructureType::InvaderCore
                )
        }) {
            return false;
        }
    }
    true
}

fn offset_pos(center: Pos, dx: i8, dy: i8) -> Option<Pos> {
    let x = i16::from(center.x()) + i16::from(dx);
    let y = i16::from(center.y()) + i16::from(dy);
    if !(1..=48).contains(&x) || !(1..=48).contains(&y) {
        return None;
    }
    Pos::new(x as u8, y as u8)
}

/// Called when an `InvaderCore` has `deploy_time <= time + 1`; returns the deployed core's ID.
pub(crate) fn maybe_deploy_core(
    room: &mut RoomState,
    id_gen: &mut RoomIdGen,
    time: u32,
) -> Option<ObjId> {
    let due = room.structures.iter().find_map(|s| match &s.data {
        StructureData::InvaderCore { level, deploy_time: Some(dt), template_name, .. }
            if *dt <= time + 1 =>
        {
            let tpl = template_name
                .as_deref()
                .and_then(stronghold_template)
                .or_else(|| stronghold_template_for_level(*level));
            Some((s.id, s.pos, tpl))
        }
        _ => None,
    });
    let (core_id, center, Some(tpl)) = due? else {
        return None;
    };
    let seed = mix64(core_id.raw() as u64 ^ u64::from(time));
    if let Some(core) = room.structure_mut(core_id)
        && let StructureData::InvaderCore { deploy_time, .. } = &mut core.data
    {
        *deploy_time = None;
        core.hits = INVADER_CORE_HITS;
        core.hits_max = INVADER_CORE_HITS;
    }
    deploy_stronghold_structures(room, id_gen, core_id, center, tpl, time, seed);
    Some(core_id)
}

fn deploy_stronghold_structures(
    room: &mut RoomState,
    id_gen: &mut RoomIdGen,
    core_id: ObjId,
    center: Pos,
    tpl: &StrongholdTemplate,
    time: u32,
    seed: u64,
) {
    let decay_time = time + STRONGHOLD_DECAY_TICKS;
    // Official `stronghold.js:30-35` appends `EFFECT_COLLAPSE_TIMER` (no level) while leaving
    // `EFFECT_INVULNERABILITY` intact until it expires naturally after the deploy tick.
    let collapse = Effect { id: EffectId::COLLAPSE_TIMER, level: 0, end_time: decay_time };
    room.effects.entry(core_id).or_default().push(collapse);

    // Official deployStronghold removes Invader's own ramparts and clears objects on template tiles
    // without touching player ramparts elsewhere in the room.
    room.structures.retain(|s| {
        !(s.structure_type() == StructureType::Rampart && s.owner == Some(UserId::INVADER))
    });
    for tile in tpl.structures {
        if let Some(pos) = offset_pos(center, tile.dx, tile.dy) {
            clear_tile_for_stronghold(room, id_gen, pos, time);
        }
    }
    for (idx, tile) in tpl.structures.iter().enumerate() {
        if tile.structure_type == StructureType::InvaderCore {
            continue;
        }
        let Some(pos) = offset_pos(center, tile.dx, tile.dy) else {
            continue;
        };
        let sid = id_gen.alloc();
        let tile_seed = mix64(seed ^ (idx as u64));
        if let Some(s) = build_template_structure(
            sid,
            pos,
            tile.structure_type,
            tpl.reward_level,
            decay_time,
            tile_seed,
        ) {
            room.structures.push(s);
            room.effects.insert(sid, SmallVec::from_slice(&[collapse]));
        }
    }
}

fn clear_tile_for_stronghold(room: &mut RoomState, id_gen: &mut RoomIdGen, pos: Pos, time: u32) {
    let mut i = 0;
    while i < room.creeps.len() {
        if room.creeps[i].pos == pos && room.creeps[i].stronghold_id.is_none() {
            let creep = room.creeps.remove(i);
            let ttl = creep.age_time.map_or(0, |a| a.saturating_sub(time));
            crate::processor::combat::kill_creep(room, id_gen, creep, ttl, time);
        } else {
            i += 1;
        }
    }
    for pc in &mut room.power_creeps {
        if pc.pos == pos {
            pc.hits = 0;
        }
    }
    let mut s_idx = 0;
    while s_idx < room.sites.len() {
        if room.sites[s_idx].pos == pos {
            let site = room.sites.remove(s_idx);
            if site.progress > 1 {
                crate::processor::harvest::create_dropped_resource(
                    room,
                    id_gen,
                    pos,
                    ResourceType::Energy,
                    site.progress / 2,
                );
            }
        } else {
            s_idx += 1;
        }
    }
    let to_destroy: Vec<ObjId> = room
        .structures
        .iter()
        .filter(|s| {
            s.pos == pos
                && s.owner != Some(UserId::INVADER)
                && s.structure_type().is_constructible()
        })
        .map(|s| s.id)
        .collect();
    for id in to_destroy {
        destroy_structure(room, id_gen, id, time, false);
    }
}

fn build_template_structure(
    id: ObjId,
    pos: Pos,
    stype: StructureType,
    level: u8,
    decay_time: u32,
    seed: u64,
) -> Option<Structure> {
    let lvl = usize::from(level.min(5));
    match stype {
        StructureType::Rampart => Some(Structure {
            id,
            pos,
            owner: Some(UserId::INVADER),
            hits: STRONGHOLD_RAMPART_HITS[lvl],
            hits_max: RAMPART_HITS_MAX[8],
            store: Store::default(),
            off: false,
            data: StructureData::Rampart { is_public: false, next_decay_time: decay_time },
        }),
        StructureType::Tower => {
            let mut store = Store::with_resource_capacity(ResourceType::Energy, TOWER_CAPACITY);
            store.add(ResourceType::Energy, TOWER_CAPACITY);
            Some(Structure {
                id,
                pos,
                owner: Some(UserId::INVADER),
                hits: TOWER_HITS,
                hits_max: TOWER_HITS,
                store,
                off: false,
                data: StructureData::Tower,
            })
        }
        StructureType::Container => Some(Structure {
            id,
            pos,
            owner: None,
            hits: CONTAINER_HITS,
            hits_max: CONTAINER_HITS,
            store: calc_reward_store(CONTAINER_REWARDS, CONTAINER_AMOUNTS[lvl], 3, seed),
            off: false,
            data: StructureData::Container { next_decay_time: decay_time },
        }),
        StructureType::Road => Some(Structure {
            id,
            pos,
            owner: None,
            hits: ROAD_HITS,
            hits_max: ROAD_HITS,
            store: Store::default(),
            off: false,
            data: StructureData::Road { next_decay_time: decay_time },
        }),
        _ => None,
    }
}

/// Official `invader-core/tick.js`: finishes spawning Stronghold defenders using the shared
/// `_born-creep` placement logic (`try_born_orphaned_creep`).
pub(crate) fn tick_stronghold_birth(
    room: &mut RoomState,
    id_gen: &mut RoomIdGen,
    planner: &MovementPlanner,
    ledger: &CombatLedger,
    time: u32,
) {
    let ready = room.structures.iter().find_map(|s| match &s.data {
        StructureData::InvaderCore { deploy_time: None, spawning: Some(sp), .. }
            if time + 1 >= sp.spawn_time =>
        {
            Some((s.id, s.pos, s.owner, sp.name.clone()))
        }
        _ => None,
    });
    let Some((core_id, core_pos, core_owner, name)) = ready else {
        return;
    };
    let born_ok =
        try_born_orphaned_creep(room, id_gen, planner, ledger, core_pos, core_owner, &name, time);
    if let Some(core) = room.structure_mut(core_id)
        && let StructureData::InvaderCore { spawning, .. } = &mut core.data
    {
        if born_ok {
            *spawning = None;
        } else if let Some(sp) = spawning.as_mut() {
            sp.spawn_time = time + 1;
        }
    }
}

/// Official `invader-core/create-creep.js`: starts spawning the next missing Stronghold defender
/// during the intent phase (inserting into `pending_creeps` to match `bulk.insert`).
pub(crate) fn maybe_start_defender_spawn(
    room: &mut RoomState,
    id_gen: &mut RoomIdGen,
    pending_creeps: &mut Vec<Creep>,
    time: u32,
) {
    let Some((c_idx, core_id, core_pos, level)) =
        room.structures.iter().enumerate().find_map(|(i, s)| match s.data {
            StructureData::InvaderCore { level, deploy_time: None, spawning: None, .. }
                if level >= 2 =>
            {
                Some((i, s.id, s.pos, level))
            }
            _ => None,
        })
    else {
        return;
    };
    start_next_defender_spawn(room, id_gen, pending_creeps, c_idx, core_id, core_pos, level, time);
}

#[derive(Clone, Copy)]
enum DefenderKind {
    WeakMelee,
    FullMelee,
    BoostedMelee,
    BoostedRanger,
    FullBoostedMelee,
    FullBoostedRanger,
    Fortifier,
}

fn population_for_level(level: u8, core_id: ObjId) -> Vec<DefenderKind> {
    match level {
        2 => vec![DefenderKind::WeakMelee],
        3 => vec![DefenderKind::FullMelee, DefenderKind::FullMelee],
        4 => {
            let mut deck = vec![
                DefenderKind::Fortifier,
                DefenderKind::BoostedMelee,
                DefenderKind::BoostedMelee,
                DefenderKind::BoostedMelee,
                DefenderKind::BoostedMelee,
                DefenderKind::BoostedRanger,
                DefenderKind::BoostedRanger,
                DefenderKind::BoostedRanger,
            ];
            seeded_shuffle(&mut deck, core_id.raw() as u64 ^ 0xB4);
            deck.truncate(4);
            deck
        }
        5 => {
            let mut deck = vec![
                DefenderKind::Fortifier,
                DefenderKind::FullBoostedMelee,
                DefenderKind::FullBoostedMelee,
                DefenderKind::FullBoostedMelee,
                DefenderKind::FullBoostedMelee,
                DefenderKind::FullBoostedMelee,
                DefenderKind::FullBoostedMelee,
                DefenderKind::FullBoostedMelee,
                DefenderKind::FullBoostedRanger,
                DefenderKind::FullBoostedRanger,
                DefenderKind::FullBoostedRanger,
                DefenderKind::FullBoostedRanger,
                DefenderKind::FullBoostedRanger,
                DefenderKind::FullBoostedRanger,
                DefenderKind::FullBoostedRanger,
                DefenderKind::FullBoostedRanger,
                DefenderKind::FullBoostedRanger,
            ];
            seeded_shuffle(&mut deck, core_id.raw() as u64 ^ 0xB5);
            let mut pop = Vec::with_capacity(9);
            pop.push(DefenderKind::Fortifier);
            pop.extend_from_slice(&deck[..8]);
            pop
        }
        _ => Vec::new(),
    }
}

fn seeded_shuffle<T>(slice: &mut [T], mut state: u64) {
    for i in (1..slice.len()).rev() {
        state = mix64(state.wrapping_add(i as u64));
        let j = (state as usize) % (i + 1);
        slice.swap(i, j);
    }
}

fn defender_body(kind: DefenderKind) -> Vec<BodyPart> {
    let push =
        |v: &mut Vec<BodyPart>, p: BodyPartType, count: usize, boost: Option<ResourceType>| {
            v.extend(std::iter::repeat_n(BodyPart { kind: p, hits: BODYPART_HITS, boost }, count));
        };
    let mut body = Vec::new();
    match kind {
        DefenderKind::Fortifier => {
            push(&mut body, BodyPartType::Work, 15, Some(ResourceType::CatalyzedLemergiumAcid));
            push(&mut body, BodyPartType::Carry, 15, None);
            push(&mut body, BodyPartType::Move, 15, None);
        }
        DefenderKind::WeakMelee => {
            push(&mut body, BodyPartType::Attack, 15, None);
            push(&mut body, BodyPartType::Move, 15, None);
        }
        DefenderKind::FullMelee => {
            push(&mut body, BodyPartType::Attack, 25, None);
            push(&mut body, BodyPartType::Move, 25, None);
        }
        DefenderKind::BoostedMelee => {
            push(&mut body, BodyPartType::Attack, 25, Some(ResourceType::UtriumAcid));
            push(&mut body, BodyPartType::Move, 25, None);
        }
        DefenderKind::BoostedRanger => {
            push(&mut body, BodyPartType::RangedAttack, 25, Some(ResourceType::KeaniumAlkalide));
            push(&mut body, BodyPartType::Move, 25, None);
        }
        DefenderKind::FullBoostedMelee => {
            push(&mut body, BodyPartType::Attack, 44, Some(ResourceType::CatalyzedUtriumAcid));
            push(&mut body, BodyPartType::Move, 6, Some(ResourceType::CatalyzedZynthiumAlkalide));
        }
        DefenderKind::FullBoostedRanger => {
            push(
                &mut body,
                BodyPartType::RangedAttack,
                44,
                Some(ResourceType::CatalyzedKeaniumAlkalide),
            );
            push(&mut body, BodyPartType::Move, 6, Some(ResourceType::CatalyzedZynthiumAlkalide));
        }
    }
    body
}

#[allow(clippy::too_many_arguments)]
fn start_next_defender_spawn(
    room: &mut RoomState,
    id_gen: &mut RoomIdGen,
    pending_creeps: &mut Vec<Creep>,
    c_idx: usize,
    core_id: ObjId,
    core_pos: Pos,
    level: u8,
    time: u32,
) {
    let pop = population_for_level(level, core_id);
    let missing = pop.iter().enumerate().find(|(i, _)| {
        let name = format!("defender{i}");
        !room.creeps.iter().any(|c| c.stronghold_id == Some(core_id) && c.name == name)
    });
    let Some((slot, &kind)) = missing else {
        return;
    };
    let spawn_per_part = INVADER_CORE_CREEP_SPAWN_TIME[usize::from(level.min(5))];
    if spawn_per_part == 0 {
        return;
    }
    let body = defender_body(kind);
    let need_time = spawn_per_part * (body.len() as u32);
    let hits_max = (body.len() as u32) * u32::from(BODYPART_HITS);
    let carry_cap =
        (body.iter().filter(|p| p.kind == BodyPartType::Carry).count() as u32) * CARRY_CAPACITY;
    let name = format!("defender{slot}");
    let decay_end = room
        .effects
        .get(&core_id)
        .and_then(|l| l.iter().find(|e| e.id == EffectId::COLLAPSE_TIMER))
        .map(|e| e.end_time);

    pending_creeps.push(Creep {
        id: id_gen.alloc(),
        name: name.clone().into(),
        owner: UserId::INVADER,
        pos: core_pos,
        body,
        hits: hits_max,
        hits_max,
        fatigue: 0,
        age_time: decay_end,
        spawning: true,
        store: Store::with_general_capacity(carry_cap),
        say: None,
        stronghold_id: Some(core_id),
    });
    if let StructureData::InvaderCore { spawning, .. } = &mut room.structures[c_idx].data {
        *spawning = Some(SpawningCreep {
            name: name.into(),
            need_time,
            spawn_time: time + need_time,
            directions: SmallVec::new(),
        });
    }
}

/// Refills undercharged Stronghold towers & fortifier creeps (official `invader-core/transfer.js`
/// which creates energy directly from the core and emits `EventKind::Transfer`).
pub(crate) fn tick_stronghold_refills(room: &mut RoomState, time: u32) {
    let Some((core_id, level)) = room.structures.iter().find_map(|s| match s.data {
        StructureData::InvaderCore { level, deploy_time: None, .. } if level >= 1 => {
            Some((s.id, level))
        }
        _ => None,
    }) else {
        return;
    };
    if refill_stronghold_tower(room, core_id, level, time) {
        return;
    }
    refill_stronghold_creep(room, core_id);
}

fn refill_stronghold_tower(room: &mut RoomState, core_id: ObjId, level: u8, time: u32) -> bool {
    let refill_mod = match level {
        1 => 100,
        2 => 10,
        3 => 3,
        _ => 1,
    };
    if !time.is_multiple_of(refill_mod) {
        return false;
    }
    let rampart_positions: Vec<Pos> = room
        .structures
        .iter()
        .filter(|s| {
            s.structure_type() == StructureType::Rampart && s.owner == Some(UserId::INVADER)
        })
        .map(|s| s.pos)
        .collect();
    let Some(t_idx) = room
        .structures
        .iter()
        .enumerate()
        .filter(|(_, s)| {
            s.structure_type() == StructureType::Tower
                && s.owner == Some(UserId::INVADER)
                && s.store.amount(ResourceType::Energy) <= 2 * TOWER_ENERGY_COST
                && rampart_positions.contains(&s.pos)
        })
        .min_by_key(|(_, s)| s.store.amount(ResourceType::Energy))
        .map(|(i, _)| i)
    else {
        return false;
    };
    let target_id = room.structures[t_idx].id;
    let missing =
        TOWER_CAPACITY.saturating_sub(room.structures[t_idx].store.amount(ResourceType::Energy));
    if missing > 0 {
        room.structures[t_idx].store.add(ResourceType::Energy, missing);
        emit_core_transfer(room, core_id, target_id, missing);
    }
    true
}

fn refill_stronghold_creep(room: &mut RoomState, core_id: ObjId) {
    let Some(c_idx) = room
        .creeps
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            c.stronghold_id.is_some()
                && !c.spawning
                && c.carry_capacity() > 0
                && 2 * c.store.amount(ResourceType::Energy) <= c.carry_capacity()
        })
        .min_by_key(|(_, c)| c.store.amount(ResourceType::Energy))
        .map(|(i, _)| i)
    else {
        return;
    };
    let target_id = room.creeps[c_idx].id;
    let missing = room.creeps[c_idx]
        .carry_capacity()
        .saturating_sub(room.creeps[c_idx].store.amount(ResourceType::Energy));
    if missing > 0 {
        room.creeps[c_idx].store.add(ResourceType::Energy, missing);
        emit_core_transfer(room, core_id, target_id, missing);
    }
}

fn emit_core_transfer(room: &mut RoomState, core_id: ObjId, target_id: ObjId, amount: u32) {
    room.events.push(RoomEvent {
        object_id: core_id,
        kind: EventKind::Transfer { target_id, resource_type: ResourceType::Energy, amount },
    });
}

/// Official Stronghold tower + defender combat & fortifier AI.
pub(crate) fn run_stronghold_ai(room: &RoomState, time: u32, table: &mut RoomIntentTable) {
    let Some((core_id, core_pos, level, core_spawning)) =
        room.structures.iter().find_map(|s| match &s.data {
            StructureData::InvaderCore { level, deploy_time: None, spawning, .. }
                if *level >= 1 =>
            {
                Some((s.id, s.pos, *level, spawning.is_some()))
            }
            _ => None,
        })
    else {
        return;
    };
    let hostiles: Vec<(ObjId, Pos)> = room
        .creeps
        .iter()
        .filter(|c| !c.spawning && !matches!(c.owner, UserId::INVADER | UserId::SOURCE_KEEPER))
        .map(|c| (c.id, c.pos))
        .chain(
            room.power_creeps
                .iter()
                .filter(|pc| !matches!(pc.owner, UserId::INVADER | UserId::SOURCE_KEEPER))
                .map(|pc| (pc.id, pc.pos)),
        )
        .collect();
    let defenders: Vec<&Creep> =
        room.creeps.iter().filter(|c| !c.spawning && c.stronghold_id == Some(core_id)).collect();
    let ramparts: Vec<&Structure> = room
        .structures
        .iter()
        .filter(|s| {
            s.structure_type() == StructureType::Rampart && s.owner == Some(UserId::INVADER)
        })
        .collect();

    let has_hostiles = !hostiles.is_empty();
    run_fortifiers(room, level, &defenders, &ramparts, has_hostiles, table);
    let busy_tower =
        if level >= 4 { run_towers_maintenance(room, &defenders, &ramparts, table) } else { None };
    if hostiles.is_empty() {
        if level >= 4 && core_spawning {
            clear_spawning_core_exit(room, core_pos, &defenders, &ramparts, false, table);
        }
        return;
    }

    let target = if level >= 4 {
        pick_focus_max_target(room, time, &hostiles, &defenders, busy_tower)
    } else {
        hostiles.iter().copied().min_by_key(|&(_, pos)| pos.range_to(core_pos))
    };
    let Some((target_id, target_pos)) = target else {
        return;
    };
    run_stronghold_towers_on_target(room, target_id, busy_tower, table);
    run_stronghold_defenders(
        room,
        core_pos,
        level >= 4 && core_spawning,
        &defenders,
        &ramparts,
        &hostiles,
        target_id,
        target_pos,
        table,
    );
}

/// Official `bunker4`/`bunker5` `towersMaintenance`: dedicates one tower to heal a damaged
/// defender under a rampart, or else repair a damaged road under a rampart.
fn run_towers_maintenance(
    room: &RoomState,
    defenders: &[&Creep],
    ramparts: &[&Structure],
    table: &mut RoomIntentTable,
) -> Option<ObjId> {
    let tower_id = room
        .structures
        .iter()
        .find(|s| {
            s.structure_type() == StructureType::Tower
                && s.owner == Some(UserId::INVADER)
                && s.store.amount(ResourceType::Energy) >= TOWER_ENERGY_COST
        })
        .map(|s| s.id)?;
    if let Some(def) = defenders
        .iter()
        .copied()
        .find(|d| d.hits < d.hits_max && ramparts.iter().any(|r| r.pos == d.pos))
    {
        table.record_tower(UserId::INVADER, tower_id, &TowerAction::Heal(def.id));
        return Some(tower_id);
    }
    if let Some(road) = room.structures.iter().find(|s| {
        s.structure_type() == StructureType::Road
            && s.hits < s.hits_max
            && ramparts.iter().any(|r| r.pos == s.pos)
    }) {
        table.record_tower(UserId::INVADER, tower_id, &TowerAction::Repair(road.id));
        return Some(tower_id);
    }
    None
}

fn pick_focus_max_target(
    room: &RoomState,
    time: u32,
    hostiles: &[(ObjId, Pos)],
    defenders: &[&Creep],
    busy_tower: Option<ObjId>,
) -> Option<(ObjId, Pos)> {
    let towers: Vec<(ObjId, Pos)> = room
        .structures
        .iter()
        .filter(|s| {
            Some(s.id) != busy_tower
                && s.structure_type() == StructureType::Tower
                && s.owner == Some(UserId::INVADER)
                && s.store.amount(ResourceType::Energy) >= TOWER_ENERGY_COST
        })
        .map(|s| (s.id, s.pos))
        .collect();
    // Official `_.max` keeps the first element on equal-damage ties (unlike Rust `max_by_key`).
    let mut best: Option<((ObjId, Pos), u32)> = None;
    for &(hid, hpos) in hostiles {
        let total = hostile_potential_damage(room, &towers, defenders, hpos, time);
        if best.is_none_or(|(_, cur)| total > cur) {
            best = Some(((hid, hpos), total));
        }
    }
    best.map(|(entry, _)| entry)
}

fn hostile_potential_damage(
    room: &RoomState,
    towers: &[(ObjId, Pos)],
    defenders: &[&Creep],
    hpos: Pos,
    time: u32,
) -> u32 {
    let tower_dmg: u32 = towers
        .iter()
        .map(|&(tid, tp)| {
            let mut amt = f64::from(tower_effectiveness(TOWER_POWER_ATTACK, tp.range_to(hpos)));
            if let Some(effects) = room.effects.get(&tid) {
                for power in [PowerId::OperateTower, PowerId::DisruptTower] {
                    if let Some(eff) =
                        effects.iter().find(|e| e.id == power.effect_id() && e.end_time > time)
                    {
                        amt *= power.info().effect_for(eff.level);
                    }
                }
            }
            amt.floor() as u32
        })
        .sum();
    let def_dmg: u32 = defenders
        .iter()
        .map(|d| {
            let dist = d.pos.range_to(hpos);
            let mut dmg = 0u32;
            if dist <= 3 {
                dmg += d.part_effectiveness(
                    BodyPartType::RangedAttack,
                    BoostAction::RangedAttack,
                    RANGED_ATTACK_POWER,
                    false,
                );
            }
            if dist <= 1 {
                dmg += d.part_effectiveness(
                    BodyPartType::Attack,
                    BoostAction::Attack,
                    ATTACK_POWER,
                    false,
                );
            }
            dmg
        })
        .sum();
    tower_dmg + def_dmg
}

fn run_stronghold_towers_on_target(
    room: &RoomState,
    target_id: ObjId,
    skip_tower: Option<ObjId>,
    table: &mut RoomIntentTable,
) {
    for tower in &room.structures {
        if Some(tower.id) != skip_tower
            && tower.structure_type() == StructureType::Tower
            && tower.owner == Some(UserId::INVADER)
            && tower.store.amount(ResourceType::Energy) >= TOWER_ENERGY_COST
        {
            table.record_tower(UserId::INVADER, tower.id, &TowerAction::Attack(target_id));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_stronghold_defenders(
    room: &RoomState,
    core_pos: Pos,
    core_spawning: bool,
    defenders: &[&Creep],
    ramparts: &[&Structure],
    hostiles: &[(ObjId, Pos)],
    target_id: ObjId,
    target_pos: Pos,
    table: &mut RoomIntentTable,
) {
    let safe_cm = build_safe_rampart_matrix(room, ramparts);
    for &def in defenders {
        run_single_stronghold_defender(
            room,
            core_pos,
            core_spawning,
            def,
            hostiles,
            target_id,
            target_pos,
            &safe_cm,
            table,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn run_single_stronghold_defender(
    room: &RoomState,
    core_pos: Pos,
    core_spawning: bool,
    def: &Creep,
    hostiles: &[(ObjId, Pos)],
    target_id: ObjId,
    target_pos: Pos,
    safe_cm: &CostMatrix,
    table: &mut RoomIntentTable,
) {
    let has_melee = def.active_parts(BodyPartType::Attack) > 0;
    let has_ranged = def.active_parts(BodyPartType::RangedAttack) > 0;
    if !has_melee && !has_ranged {
        return;
    }
    let dist = def.pos.range_to(target_pos);
    let melee_target = if has_melee && dist > 1 {
        hostiles.iter().copied().find(|&(_, hp)| def.pos.range_to(hp) <= 1).map(|(id, _)| id)
    } else {
        None
    };
    record_defender_attacks(
        def.id,
        melee_target.unwrap_or(target_id),
        dist,
        melee_target.is_some(),
        has_melee,
        has_ranged,
        table,
    );
    let desired_range = if has_melee { 1 } else { 3 };
    let move_dir = if dist > desired_range {
        step_inside_ramparts(room, def.pos, target_pos, u32::from(desired_range), safe_cm)
    } else if core_spawning && hostiles.is_empty() && def.pos.range_to(core_pos) == 1 {
        step_away_from_core(room, def.pos, core_pos, safe_cm)
    } else {
        None
    };
    if let Some(dir) = move_dir {
        table.record_creep(UserId::INVADER, def.id, &CreepAction::Move(dir), false);
    }
}

fn record_defender_attacks(
    def_id: ObjId,
    target_id: ObjId,
    dist: u8,
    has_adjacent_override: bool,
    has_melee: bool,
    has_ranged: bool,
    table: &mut RoomIntentTable,
) {
    if has_melee && (dist <= 1 || has_adjacent_override) {
        table.record_creep(UserId::INVADER, def_id, &CreepAction::Attack(target_id), false);
    }
    if has_ranged && dist <= 3 {
        let act = if dist <= 1 {
            CreepAction::RangedMassAttack
        } else {
            CreepAction::RangedAttack(target_id)
        };
        table.record_creep(UserId::INVADER, def_id, &act, false);
    }
}

fn clear_spawning_core_exit(
    room: &RoomState,
    core_pos: Pos,
    defenders: &[&Creep],
    ramparts: &[&Structure],
    has_hostiles: bool,
    table: &mut RoomIntentTable,
) {
    let safe_cm = build_defender_matrix(room, ramparts, has_hostiles);
    for &def in defenders {
        if def.pos.range_to(core_pos) == 1
            && let Some(dir) = step_away_from_core(room, def.pos, core_pos, &safe_cm)
        {
            table.record_creep(UserId::INVADER, def.id, &CreepAction::Move(dir), false);
            return;
        }
    }
}

fn step_away_from_core(
    room: &RoomState,
    from: Pos,
    core_pos: Pos,
    cm: &CostMatrix,
) -> Option<overtick_types::Direction> {
    let goal = Goal { pos: WorldPos::new(room.name, core_pos), range: 2 };
    let opts = SearchOpts { flee: true, max_rooms: 1, ..SearchOpts::default() };
    let res = search(WorldPos::new(room.name, from), &[goal], &opts, &SingleTerrain(room), |r| {
        if r == room.name { RoomDecision::Matrix(cm.clone()) } else { RoomDecision::Blocked }
    });
    let first = res.path.first()?;
    from.direction_to(first.pos)
}

fn rampart_hits_goal(room: &RoomState, level: u8, pos: Pos) -> u32 {
    let mut goal = STRONGHOLD_RAMPART_HITS[usize::from(level.min(5))];
    if level < 5 {
        return goal;
    }
    // Official `stronghold.js:343` skips container ramparts in `antinuke`.
    if room
        .structures
        .iter()
        .any(|s| s.pos == pos && s.structure_type() == StructureType::Container)
    {
        return goal;
    }
    for nuke in &room.nukes {
        let d = pos.range_to(nuke.pos);
        if d == 0 {
            goal = goal.saturating_add(NUKE_DAMAGE_CENTER);
        } else if d <= 2 {
            goal = goal.saturating_add(NUKE_DAMAGE_SPLASH);
        }
    }
    goal
}

fn run_fortifiers(
    room: &RoomState,
    level: u8,
    defenders: &[&Creep],
    ramparts: &[&Structure],
    has_hostiles: bool,
    table: &mut RoomIntentTable,
) {
    let repair_ramparts: Vec<&Structure> = ramparts
        .iter()
        .copied()
        .filter(|r| r.hits < rampart_hits_goal(room, level, r.pos))
        .collect();
    let Some(&repair_target) = repair_ramparts.first() else {
        return;
    };
    let safe_cm = build_defender_matrix(room, ramparts, has_hostiles);
    for &def in defenders {
        if def.active_parts(BodyPartType::Work) == 0 || def.store.amount(ResourceType::Energy) == 0
        {
            continue;
        }
        if def.pos.range_to(repair_target.pos) <= 3 {
            table.record_creep(
                UserId::INVADER,
                def.id,
                &CreepAction::Repair(repair_target.id),
                false,
            );
            continue;
        }
        if let Some(dir) = step_inside_ramparts(room, def.pos, repair_target.pos, 3, &safe_cm) {
            table.record_creep(UserId::INVADER, def.id, &CreepAction::Move(dir), false);
        }
        // Official `stronghold/creeps.js:89-92` repairs any damaged rampart in range while walking.
        if let Some(&near) = repair_ramparts.iter().find(|r| def.pos.range_to(r.pos) <= 3) {
            table.record_creep(UserId::INVADER, def.id, &CreepAction::Repair(near.id), false);
        }
    }
}

struct SingleTerrain<'a>(&'a RoomState);

impl TerrainProvider for SingleTerrain<'_> {
    fn terrain(&self, room: RoomName) -> Option<std::borrow::Cow<'_, Terrain>> {
        (room == self.0.name).then_some(std::borrow::Cow::Borrowed(&self.0.terrain))
    }
}

fn fill_impassable_outside_ramparts(cm: &mut CostMatrix, ramparts: &[&Structure]) {
    for y in 0..50u8 {
        for x in 0..50u8 {
            if let Some(p) = Pos::new(x, y) {
                cm.set(p, CostMatrix::IMPASSABLE);
            }
        }
    }
    for r in ramparts {
        cm.set(r.pos, 1);
    }
}

fn build_defender_matrix(
    room: &RoomState,
    ramparts: &[&Structure],
    restrict_to_ramparts: bool,
) -> CostMatrix {
    let mut cm = CostMatrix::new();
    if restrict_to_ramparts {
        fill_impassable_outside_ramparts(&mut cm, ramparts);
    }
    for s in &room.structures {
        if s.structure_type().is_obstacle() {
            cm.set(s.pos, CostMatrix::IMPASSABLE);
        }
    }
    for pos in room
        .power_creeps
        .iter()
        .map(|pc| pc.pos)
        .chain(room.sources.iter().map(|s| s.pos))
        .chain(room.minerals.iter().map(|m| m.pos))
        .chain(room.deposits.iter().map(|d| d.pos))
    {
        cm.set(pos, CostMatrix::IMPASSABLE);
    }
    cm
}

fn build_safe_rampart_matrix(room: &RoomState, ramparts: &[&Structure]) -> CostMatrix {
    build_defender_matrix(room, ramparts, true)
}

fn step_inside_ramparts(
    room: &RoomState,
    from: Pos,
    goal_pos: Pos,
    range: u32,
    cm: &CostMatrix,
) -> Option<overtick_types::Direction> {
    let goal = Goal { pos: WorldPos::new(room.name, goal_pos), range };
    let opts = SearchOpts { max_rooms: 1, ..SearchOpts::default() };
    let res = search(WorldPos::new(room.name, from), &[goal], &opts, &SingleTerrain(room), |r| {
        if r == room.name { RoomDecision::Matrix(cm.clone()) } else { RoomDecision::Blocked }
    });
    let first = res.path.first()?;
    from.direction_to(first.pos)
}

/// Spawns a level-0 satellite `InvaderCore` near a Normal room's controller.
pub fn spawn_satellite_core(world: &mut World, room_name: RoomName, seed: u64) -> Option<ObjId> {
    let time = world.time;
    let pos = {
        let room = world.rooms.get(&room_name)?;
        if room.structures.iter().any(|s| s.structure_type() == StructureType::InvaderCore) {
            return None;
        }
        let ctrl_pos = room.controller()?.pos;
        find_satellite_core_pos(room, ctrl_pos, seed ^ u64::from(time))?
    };
    let id = world.alloc_global_id(time);
    let room = world.rooms.get_mut(&room_name)?;
    room.structures.push(Structure {
        id,
        pos,
        owner: Some(UserId::INVADER),
        hits: INVADER_CORE_HITS,
        hits_max: INVADER_CORE_HITS,
        store: Store::default(),
        off: false,
        data: StructureData::InvaderCore {
            level: 0,
            deploy_time: None,
            template_name: None,
            deposit_type: None,
            spawning: None,
        },
    });
    room.effects.insert(
        id,
        SmallVec::from_slice(&[Effect {
            id: EffectId::COLLAPSE_TIMER,
            level: 0,
            end_time: time + STRONGHOLD_DECAY_TICKS,
        }]),
    );
    world.active_rooms.insert(room_name);
    Some(id)
}

/// Official `expandStrongholds`: deployed level 1..=5 Strongholds periodically spawn a
/// level-0 satellite `InvaderCore` in a neighboring Normal room within the same 10×10 sector.
pub fn expand_strongholds(world: &mut World, seed: u64) -> Vec<(RoomName, ObjId)> {
    let time = world.time;
    if time == 0 {
        return Vec::new();
    }
    let active_strongholds: Vec<(RoomName, u8)> = world
        .rooms
        .iter()
        .filter_map(|(&rname, room)| {
            room.structures.iter().find_map(|s| match s.data {
                StructureData::InvaderCore { level, deploy_time: None, .. }
                    if (1..=5).contains(&level)
                        && time.is_multiple_of(INVADER_CORE_EXPAND_TIME[usize::from(level)]) =>
                {
                    Some((rname, level))
                }
                _ => None,
            })
        })
        .collect();

    let mut spawned = Vec::new();
    for (sh_room, level) in active_strongholds {
        let sector = sector_key(sh_room);
        let candidates: Vec<RoomName> = world
            .rooms
            .iter()
            .filter(|(rname, room)| {
                sector_key(**rname) == sector
                    && classify_room(**rname) == RoomKind::Normal
                    && world.room_status_of(**rname).status
                        == overtick_types::RoomStatusKind::Normal
                    && room.controller().is_none_or(|c| c.owner.is_none())
                    && room.safe_mode_owner(time).is_none()
                    && !room
                        .structures
                        .iter()
                        .any(|s| s.structure_type() == StructureType::InvaderCore)
            })
            .map(|(&rname, _)| rname)
            .collect();
        if candidates.is_empty() {
            continue;
        }
        let h = mix64(seed ^ u64::from(time) ^ u64::from(level));
        let target = candidates[(h as usize) % candidates.len()];
        if let Some(id) = spawn_satellite_core(world, target, h) {
            spawned.push((target, id));
        }
    }
    spawned
}

const fn sector_key(room: RoomName) -> (i16, i16) {
    (room.wx.div_euclid(10), room.wy.div_euclid(10))
}

fn find_satellite_core_pos(room: &RoomState, ctrl_pos: Pos, seed: u64) -> Option<Pos> {
    let x_lo = ctrl_pos.x().saturating_sub(5).max(2);
    let x_hi = (ctrl_pos.x() + 5).min(47);
    let y_lo = ctrl_pos.y().saturating_sub(5).max(2);
    let y_hi = (ctrl_pos.y() + 5).min(47);
    let mut candidates = Vec::new();
    for y in y_lo..=y_hi {
        for x in x_lo..=x_hi {
            if let Some(pos) = Pos::new(x, y)
                && pos != ctrl_pos
                && room.terrain.get(pos) != TileTerrain::Wall
                && !room.structures.iter().any(|s| s.pos == pos && s.structure_type().is_obstacle())
            {
                candidates.push(pos);
            }
        }
    }
    if candidates.is_empty() {
        return None;
    }
    let idx = (mix64(seed) as usize) % candidates.len();
    Some(candidates[idx])
}

/// Helper used by `structures::destroy_structure` when an `InvaderCore` is destroyed.
pub(crate) fn on_core_destroyed(room: &mut RoomState, core: &Structure, time: u32) -> Store {
    reset_controller_after_core(room);
    if let StructureData::InvaderCore {
        deploy_time: None,
        template_name: Some(ref tpl_name),
        deposit_type: Some(dep),
        ..
    } = core.data
        && let Some(tpl) = stronghold_template(tpl_name)
    {
        let seed = mix64(core.id.raw() as u64 ^ u64::from(time));
        return core_reward_store(dep, tpl.reward_level, seed);
    }
    core.store.clone()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use overtick_types::{BodyPartType, Creep, ObjId, Pos, RoomName, StructureType, UserId};

    use super::*;
    use crate::worldgen::{RoomKind, SectorConfig, classify_room, generate_sector_world};

    #[test]
    fn stronghold_bunker2_deploys_on_timer_spawns_defender_and_drops_core_rewards() {
        let mut world = generate_sector_world(SectorConfig::default());
        let sk_room = *world
            .rooms
            .keys()
            .find(|&&r| classify_room(r) == RoomKind::SourceKeeper)
            .expect("sk room");
        // Clear keeper lairs so test stays focused on the stronghold
        world.rooms.get_mut(&sk_room).unwrap().structures.clear();
        world.rooms.get_mut(&sk_room).unwrap().creeps.clear();

        let core_id = spawn_stronghold(&mut world, sk_room, 2, Some(2), 42).expect("spawn");
        assert_eq!(world.rooms[&sk_room].structures.len(), 1);
        assert!(world.rooms[&sk_room].effects.contains_key(&core_id));

        let empty = BTreeMap::new();
        // Tick 1 -> 2 -> 3: deploy_time == 3 triggers at time 2 (time + 1 >= 3)
        world.step(&empty);
        world.step(&empty);
        let room = &world.rooms[&sk_room];
        let towers =
            room.structures.iter().filter(|s| s.structure_type() == StructureType::Tower).count();
        let containers = room
            .structures
            .iter()
            .filter(|s| s.structure_type() == StructureType::Container)
            .count();
        assert_eq!(towers, 2, "bunker2 has 2 towers");
        assert_eq!(containers, 2, "bunker2 has 2 reward containers");
        assert!(
            room.structures
                .iter()
                .filter(|s| s.structure_type() == StructureType::Container)
                .any(|c| !c.store.is_empty()),
            "stronghold containers hold rewards"
        );

        // Next tick starts spawning defender0 (weakDefender: 30 parts * 6 = 180 ticks)
        world.step(&empty);
        let defender = world.rooms[&sk_room]
            .creeps
            .iter()
            .find(|c| c.stronghold_id == Some(core_id))
            .expect("bunker2 starts spawning defender0");
        assert_eq!(defender.name.as_str(), "defender0");
        assert!(defender.spawning);

        // Destroying the core creates a ruin with core reward commodities
        let core_pos = world.rooms[&sk_room].structure(core_id).unwrap().pos;
        let killer_id = ObjId::from_u64(777);
        let killer_pos = Pos::new(core_pos.x().saturating_sub(1), core_pos.y()).unwrap();
        world.rooms.get_mut(&sk_room).unwrap().creeps.push(Creep::new(
            killer_id,
            "killer",
            UserId(10),
            killer_pos,
            &[BodyPartType::Attack],
        ));
        crate::processor::structures::destroy_structure(
            world.rooms.get_mut(&sk_room).unwrap(),
            &mut RoomIdGen::new(sk_room, world.time),
            core_id,
            world.time,
            true,
        );
        let ruin = world.rooms[&sk_room]
            .ruins
            .iter()
            .find(|r| r.structure_id == core_id)
            .expect("core ruin");
        assert!(!ruin.store.is_empty(), "destroyed stronghold core drops commodity rewards");
        assert_eq!(
            STRONGHOLD_TEMPLATES.iter().map(|t| t.reward_level).collect::<Vec<_>>(),
            vec![1, 2, 3, 4, 5]
        );
        assert_eq!(sector_deposit_type("E5N5".parse::<RoomName>().unwrap()), ResourceType::Metal);
    }
}
