use overtick_types::{
    BodyPart, BodyPartType, Creep, Deposit, ObjId, Pos, ROOM_SIZE, ResourceType, RoomName, Store,
    Structure, StructureData, StructureType, TileTerrain, UserId,
    constants::{
        BODYPART_HITS, CARRY_CAPACITY, CREEP_LIFE_TIME, DEPOSIT_DECAY_TIME,
        POWER_BANK_CAPACITY_MAX, POWER_BANK_CAPACITY_MIN, POWER_BANK_DECAY, POWER_BANK_HITS,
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
}

impl Default for DirectorConfig {
    fn default() -> Self {
        Self {
            seed: 0x00D1_EC70_0000_0001,
            power_bank_interval: 500,
            deposit_interval: 1000,
            stronghold_interval: 5000,
            invader_interval: 2000,
            invader_harvest_threshold: 100_000,
            expand_strongholds: true,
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
/// optionally boosted for high-RCL raids).
#[must_use]
pub fn invader_body(role: InvaderRole, size: InvaderSize, boosted: bool) -> Vec<BodyPart> {
    let mut parts = Vec::new();
    let push =
        |v: &mut Vec<BodyPart>, kind: BodyPartType, n: usize, boost: Option<ResourceType>| {
            v.extend(std::iter::repeat_n(BodyPart { kind, hits: BODYPART_HITS, boost }, n));
        };
    match (role, size) {
        (InvaderRole::Melee, InvaderSize::Small) => {
            push(&mut parts, BodyPartType::Tough, 2, boosted.then_some(ResourceType::GhodiumOxide));
            push(&mut parts, BodyPartType::Move, 5, None);
            push(
                &mut parts,
                BodyPartType::Attack,
                3,
                boosted.then_some(ResourceType::UtriumHydride),
            );
        }
        (InvaderRole::Ranged, InvaderSize::Small) => {
            push(&mut parts, BodyPartType::Tough, 2, boosted.then_some(ResourceType::GhodiumOxide));
            push(&mut parts, BodyPartType::Move, 5, None);
            push(
                &mut parts,
                BodyPartType::RangedAttack,
                3,
                boosted.then_some(ResourceType::KeaniumOxide),
            );
        }
        (InvaderRole::Healer, InvaderSize::Small) => {
            push(&mut parts, BodyPartType::Move, 5, None);
            push(
                &mut parts,
                BodyPartType::Heal,
                5,
                boosted.then_some(ResourceType::LemergiumOxide),
            );
        }
        (InvaderRole::Melee, InvaderSize::Big) => {
            push(
                &mut parts,
                BodyPartType::Tough,
                5,
                boosted.then_some(ResourceType::GhodiumAlkalide),
            );
            push(&mut parts, BodyPartType::Move, 25, None);
            push(&mut parts, BodyPartType::Work, 5, boosted.then_some(ResourceType::ZynthiumAcid));
            push(&mut parts, BodyPartType::Attack, 15, boosted.then_some(ResourceType::UtriumAcid));
        }
        (InvaderRole::Ranged, InvaderSize::Big) => {
            push(
                &mut parts,
                BodyPartType::Tough,
                5,
                boosted.then_some(ResourceType::GhodiumAlkalide),
            );
            push(&mut parts, BodyPartType::Move, 25, None);
            push(
                &mut parts,
                BodyPartType::RangedAttack,
                20,
                boosted.then_some(ResourceType::KeaniumAlkalide),
            );
        }
        (InvaderRole::Healer, InvaderSize::Big) => {
            push(&mut parts, BodyPartType::Move, 25, None);
            push(
                &mut parts,
                BodyPartType::Heal,
                25,
                boosted.then_some(ResourceType::LemergiumAlkalide),
            );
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
        0..=3 => vec![invader_body(primary, InvaderSize::Small, false)],
        4..=5 => vec![
            invader_body(primary, InvaderSize::Small, false),
            invader_body(secondary, InvaderSize::Small, false),
            invader_body(InvaderRole::Healer, InvaderSize::Small, false),
        ],
        6 => vec![
            invader_body(primary, InvaderSize::Big, false),
            invader_body(secondary, InvaderSize::Small, false),
            invader_body(InvaderRole::Healer, InvaderSize::Big, false),
        ],
        _ => {
            let boosted = rcl >= 7;
            vec![
                invader_body(InvaderRole::Melee, InvaderSize::Big, boosted),
                invader_body(InvaderRole::Ranged, InvaderSize::Big, boosted),
                invader_body(InvaderRole::Ranged, InvaderSize::Big, boosted),
                invader_body(InvaderRole::Healer, InvaderSize::Big, boosted),
            ]
        }
    }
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

impl RuleMod for WorldDirectorMod {
    fn post_global_tick(&self, world: &mut World) {
        let t = world.time;
        if t == 0 {
            return;
        }
        if self.config.power_bank_interval > 0 && t.is_multiple_of(self.config.power_bank_interval)
        {
            spawn_highway_power_bank(world, self.config.seed, t);
        }
        if self.config.deposit_interval > 0 && t.is_multiple_of(self.config.deposit_interval) {
            spawn_highway_deposit(world, self.config.seed, t);
        }
        if self.config.stronghold_interval > 0 && t.is_multiple_of(self.config.stronghold_interval)
        {
            spawn_sk_stronghold(world, self.config.seed, t);
        }
        if self.config.expand_strongholds {
            let _ = expand_strongholds(world, self.config.seed ^ 0x5555);
        }
        if self.config.invader_harvest_threshold > 0 {
            trigger_harvest_invader_raids(
                world,
                self.config.invader_harvest_threshold,
                self.config.seed,
                t,
            );
        }
        if self.config.invader_interval > 0 && t.is_multiple_of(self.config.invader_interval) {
            spawn_normal_invader_raid(world, self.config.seed, t);
        }
    }
}

fn trigger_harvest_invader_raids(world: &mut World, threshold: u32, seed: u64, time: u32) {
    let triggered: Vec<(RoomName, u8)> = world
        .rooms
        .iter()
        .filter_map(|(&rname, room)| {
            if classify_room(rname) == RoomKind::Highway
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
            Some((rname, rcl))
        })
        .collect();

    for (rname, rcl) in triggered {
        if let Some(room) = world.rooms.get_mut(&rname) {
            for src in &mut room.sources {
                src.invader_harvested = 0;
            }
        }
        let bodies = plan_invader_squad(rcl, seed ^ u64::from(time));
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
    let power_amt = POWER_BANK_CAPACITY_MIN + (mix64(seed ^ u64::from(time)) % span) as u32;
    let mut store = Store::with_resource_capacity(ResourceType::Power, power_amt);
    store.add(ResourceType::Power, power_amt);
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

fn spawn_sk_stronghold(world: &mut World, seed: u64, time: u32) {
    let Some(rname) = pick_candidate_room(world, seed ^ 0x3333, time, |name, room| {
        classify_room(name) == RoomKind::SourceKeeper
            && !room.structures.iter().any(|s| s.structure_type() == StructureType::InvaderCore)
    }) else {
        return;
    };
    let level = 1 + (mix64(seed ^ u64::from(time)) % 3) as u8;
    let _ = spawn_stronghold(world, rname, level, None, seed ^ 0x3334);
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
        {
            return Some(pos);
        }
    }
    None
}

fn pick_exit_cluster(room: &overtick_types::RoomState, count: usize, seed: u64) -> Vec<Pos> {
    let mut exits = Vec::new();
    for i in 1..(ROOM_SIZE - 1) {
        for (x, y) in [(i, 1), (i, ROOM_SIZE - 2), (1, i), (ROOM_SIZE - 2, i)] {
            if let Some(pos) = Pos::new(x, y)
                && room.terrain.get(pos) != TileTerrain::Wall
                && !room.creeps.iter().any(|c| c.pos == pos)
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
}
