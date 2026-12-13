use overtick_types::{
    BodyPartType, Creep, Deposit, Effect, EffectId, Pos, ROOM_SIZE, ResourceType, RoomName, Store,
    Structure, StructureData, StructureType, TileTerrain, UserId,
    constants::{
        DEPOSIT_DECAY_TIME, INVADER_CORE_HITS, POWER_BANK_CAPACITY_MAX, POWER_BANK_CAPACITY_MIN,
        POWER_BANK_DECAY, POWER_BANK_HITS, RAMPART_DECAY_TIME, RAMPART_HITS_MAX,
        STRONGHOLD_DECAY_TICKS, TOWER_CAPACITY, TOWER_HITS,
    },
};
use smallvec::SmallVec;

use crate::{
    meter::RuleMod,
    state::World,
    worldgen::{RoomKind, classify_room, mix64},
};

/// Configuration for the deterministic world ecosystem spawner (`WorldDirectorMod`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirectorConfig {
    pub seed: u64,
    pub power_bank_interval: u32,
    pub deposit_interval: u32,
    pub stronghold_interval: u32,
    pub invader_interval: u32,
}

impl Default for DirectorConfig {
    fn default() -> Self {
        Self {
            seed: 0x00D1_EC70_0000_0001,
            power_bank_interval: 500,
            deposit_interval: 1000,
            stronghold_interval: 5000,
            invader_interval: 2000,
        }
    }
}

/// Deterministic `RuleMod` that periodically populates Highway `PowerBank`s and `Deposit`s,
/// Source-Keeper `InvaderCore` strongholds, and Normal-room `Invader` raid squads.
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
        if self.config.invader_interval > 0 && t.is_multiple_of(self.config.invader_interval) {
            spawn_normal_invader_raid(world, self.config.seed, t);
        }
    }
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
    let deposit_type = match (rname.wx >= 0, rname.wy >= 0) {
        (true, false) => ResourceType::Metal,
        (false, false) => ResourceType::Silicon,
        (true, true) => ResourceType::Biomass,
        (false, true) => ResourceType::Mist,
    };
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
    let Some(pos) =
        world.rooms.get(&rname).and_then(|r| find_open_interior_tile(r, seed ^ 0x3334, time))
    else {
        return;
    };
    let level = 1 + (mix64(seed ^ u64::from(time)) % 3) as u8;
    let collapse_end = time + STRONGHOLD_DECAY_TICKS;
    let core_id = world.alloc_global_id(time);
    let tower_id = world.alloc_global_id(time);
    let rampart_id = world.alloc_global_id(time);
    let tower_pos = Pos::new((pos.x() + 1).min(45), pos.y()).unwrap_or(pos);

    if let Some(room) = world.rooms.get_mut(&rname) {
        let collapse = Effect { id: EffectId::COLLAPSE_TIMER, level, end_time: collapse_end };
        room.structures.push(Structure {
            id: core_id,
            pos,
            owner: Some(UserId::INVADER),
            hits: INVADER_CORE_HITS,
            hits_max: INVADER_CORE_HITS,
            store: Store::default(),
            off: false,
            data: StructureData::InvaderCore { level, deploy_time: None },
        });
        room.effects.insert(core_id, SmallVec::from_slice(&[collapse]));

        let mut tstore = Store::with_resource_capacity(ResourceType::Energy, TOWER_CAPACITY);
        tstore.add(ResourceType::Energy, TOWER_CAPACITY);
        room.structures.push(Structure {
            id: tower_id,
            pos: tower_pos,
            owner: Some(UserId::INVADER),
            hits: TOWER_HITS,
            hits_max: TOWER_HITS,
            store: tstore,
            off: false,
            data: StructureData::Tower,
        });
        room.effects.insert(tower_id, SmallVec::from_slice(&[collapse]));

        room.structures.push(Structure {
            id: rampart_id,
            pos,
            owner: Some(UserId::INVADER),
            hits: 100_000 * u32::from(level),
            hits_max: RAMPART_HITS_MAX[8],
            store: Store::default(),
            off: false,
            data: StructureData::Rampart {
                is_public: false,
                next_decay_time: time + RAMPART_DECAY_TIME,
            },
        });
        room.effects.insert(rampart_id, SmallVec::from_slice(&[collapse]));
        world.active_rooms.insert(rname);
    }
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
    let Some(pos) = world.rooms.get(&rname).and_then(find_open_exit_tile) else {
        return;
    };
    let id = world.alloc_global_id(time);
    if let Some(room) = world.rooms.get_mut(&rname) {
        let body = [
            BodyPartType::Tough,
            BodyPartType::Move,
            BodyPartType::Move,
            BodyPartType::Attack,
            BodyPartType::Attack,
            BodyPartType::Heal,
        ];
        room.creeps.push(Creep::new(id, format!("invader_{time}"), UserId::INVADER, pos, &body));
        world.active_rooms.insert(rname);
    }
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

fn find_open_exit_tile(room: &overtick_types::RoomState) -> Option<Pos> {
    for i in 1..(ROOM_SIZE - 1) {
        for (x, y) in [(i, 1), (i, ROOM_SIZE - 2), (1, i), (ROOM_SIZE - 2, i)] {
            if let Some(pos) = Pos::new(x, y)
                && room.terrain.get(pos) != TileTerrain::Wall
                && !room.creeps.iter().any(|c| c.pos == pos)
            {
                return Some(pos);
            }
        }
    }
    None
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
        });

        let empty = BTreeMap::new();
        world.step_with_global_and_mod(&empty, &[], &director);
        // After step from time 1 -> time 2, post_global_tick runs at time == 2 (multiple of 2)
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
}
