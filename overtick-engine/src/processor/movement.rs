use overtick_types::{
    BodyPartType, Creep, Direction, ObjId, Pos, ResourceType, StructureData, StructureType,
    TileTerrain, UserId,
    constants::{CARRY_CAPACITY, ROAD_FATIGUE_MULTIPLIER},
};
use rustc_hash::FxHashMap;

use crate::{
    processor::harvest::create_dropped_resource,
    state::{RoomIdGen, RoomState},
};

#[derive(Debug, Default)]
pub(crate) struct MovementPlanner {
    /// Tile index -> candidate creep IDs wishing to move onto that tile.
    candidates: FxHashMap<Pos, Vec<ObjId>>,
    affected_cnt: FxHashMap<Pos, u32>,
    old_fatigue: FxHashMap<ObjId, u32>,
    /// Final resolved destination tile per creep ID.
    pub resolved: FxHashMap<ObjId, Pos>,
    /// Final resolved winner per destination tile.
    occupied_dest: FxHashMap<Pos, ObjId>,
}

impl MovementPlanner {
    pub(crate) fn record_move(&mut self, room: &RoomState, creep_id: ObjId, dir: Direction) {
        let Some(creep) = room.creep(creep_id) else {
            return;
        };
        if creep.spawning {
            return;
        }
        self.old_fatigue.insert(creep_id, creep.fatigue);
        let Some(dest) = creep.pos.step(dir) else {
            return;
        };
        if has_static_blocker(room, dest, creep.owner) {
            return;
        }
        self.candidates.entry(dest).or_default().push(creep_id);
        *self.affected_cnt.entry(dest).or_default() += 1;
    }

    pub(crate) fn resolve(&mut self, room: &RoomState, safe_mode_owner: Option<UserId>) {
        // Deterministic ordering by destination Pos.
        let mut tiles: Vec<Pos> = self.candidates.keys().copied().collect();
        tiles.sort_unstable();

        let mut winners: FxHashMap<Pos, ObjId> = FxHashMap::default();
        for dest in tiles {
            let Some(list) = self.candidates.get(&dest) else {
                continue;
            };
            let winner = if list.len() == 1 {
                list[0]
            } else {
                pick_winner(room, dest, list, &self.candidates, &self.affected_cnt)
            };
            winners.insert(dest, winner);
            self.resolved.insert(winner, dest);
        }

        // Remove blocked moves and cascade back to creeps moving into vacated tiles.
        let mut check_tiles: Vec<Pos> = winners.keys().copied().collect();
        check_tiles.sort_unstable();

        for dest in check_tiles {
            let Some(&creep_id) = winners.get(&dest) else {
                continue;
            };
            let Some(creep) = room.creep(creep_id) else {
                continue;
            };
            let old_f = self.old_fatigue.get(&creep_id).copied().unwrap_or(creep.fatigue);
            let can_move = old_f == 0 && creep.active_parts(BodyPartType::Move) > 0;
            if !can_move || is_blocked_at(room, dest, creep.owner, safe_mode_owner, &self.resolved)
            {
                cascade_remove(room, dest, &mut winners, &mut self.resolved);
            }
        }

        self.occupied_dest = winners;
    }

    #[must_use]
    pub(crate) fn is_tile_busy(&self, pos: Pos) -> bool {
        self.occupied_dest.contains_key(&pos)
    }
}

fn pick_winner(
    room: &RoomState,
    dest: Pos,
    list: &[ObjId],
    candidates: &FxHashMap<Pos, Vec<ObjId>>,
    affected_cnt: &FxHashMap<Pos, u32>,
) -> ObjId {
    let mut best_id = list[0];
    let mut best_key = (0u32, 0.0_f64);
    for (idx, &cid) in list.iter().enumerate() {
        let Some(c) = room.creep(cid) else {
            continue;
        };
        let is_swap = candidates.get(&c.pos).is_some_and(|back| {
            back.iter().any(|&other| room.creep(other).is_some_and(|o| o.pos == dest))
        });
        let rate1 = if is_swap { 100 } else { affected_cnt.get(&c.pos).copied().unwrap_or(0) };
        let moves = f64::from(c.active_parts(BodyPartType::Move));
        let weight = f64::from(calc_movement_weight(c).max(1));
        let rate4 = moves / weight;
        if idx == 0 || rate1 > best_key.0 || (rate1 == best_key.0 && rate4 > best_key.1) {
            best_id = cid;
            best_key = (rate1, rate4);
        }
    }
    best_id
}

fn cascade_remove(
    room: &RoomState,
    tile: Pos,
    winners: &mut FxHashMap<Pos, ObjId>,
    resolved: &mut FxHashMap<ObjId, Pos>,
) {
    let Some(creep_id) = winners.remove(&tile) else {
        return;
    };
    resolved.remove(&creep_id);
    if let Some(creep) = room.creep(creep_id)
        && winners.contains_key(&creep.pos)
    {
        cascade_remove(room, creep.pos, winners, resolved);
    }
}

fn has_static_blocker(room: &RoomState, pos: Pos, user: UserId) -> bool {
    room.structures.iter().any(|s| s.pos == pos && !s.is_walkable_for(user))
}

fn is_blocked_at(
    room: &RoomState,
    pos: Pos,
    mover_owner: UserId,
    safe_mode_owner: Option<UserId>,
    resolved: &FxHashMap<ObjId, Pos>,
) -> bool {
    if has_static_blocker(room, pos, mover_owner) {
        return true;
    }
    let has_blocking_site = room.sites.iter().any(|site| {
        site.pos == pos && site.owner == mover_owner && !site.structure_type.is_always_walkable()
    });
    if has_blocking_site {
        return true;
    }
    let has_blocking_creep = room.creeps.iter().any(|other| {
        if other.pos != pos || resolved.contains_key(&other.id) {
            return false;
        }
        // In safeMode, owner's creeps can walk through hostile creeps.
        !matches!(safe_mode_owner, Some(sm) if sm == mover_owner && other.owner != mover_owner)
    });
    if has_blocking_creep {
        return true;
    }
    room.terrain.get(pos) == TileTerrain::Wall && !room.has_road_at(pos)
}

/// Official `calcResourcesWeight` (iterates live CARRY parts back-to-front) + non-MOVE/non-CARRY parts.
pub(crate) fn calc_movement_weight(creep: &Creep) -> u32 {
    let body_weight = creep
        .body
        .iter()
        .filter(|p| !matches!(p.kind, BodyPartType::Move | BodyPartType::Carry))
        .count() as u32;
    let mut remaining = creep.store.used();
    let mut carry_weight = 0u32;
    for part in creep.body.iter().rev() {
        if remaining == 0 {
            break;
        }
        if part.kind != BodyPartType::Carry || part.hits == 0 {
            continue;
        }
        remaining = remaining.saturating_sub(CARRY_CAPACITY);
        carry_weight += 1;
    }
    body_weight + carry_weight
}

pub(crate) fn execute_creep_move(
    room: &mut RoomState,
    id_gen: &mut RoomIdGen,
    planner: &MovementPlanner,
    time: u32,
    creep_idx: usize,
) {
    let creep_id = room.creeps[creep_idx].id;
    let Some(&dest) = planner.resolved.get(&creep_id) else {
        return;
    };
    let old_pos = room.creeps[creep_idx].pos;
    let creep_owner = room.creeps[creep_idx].owner;
    let has_road = room.has_road_at(dest);
    let fatigue_rate = if has_road {
        ROAD_FATIGUE_MULTIPLIER
    } else {
        room.terrain.get(dest).fatigue_multiplier()
    };

    if has_road {
        let body_len = room.creeps[creep_idx].body.len() as u32;
        if let Some(road) = room
            .structures
            .iter_mut()
            .find(|s| s.pos == dest && s.structure_type() == StructureType::Road)
            && let StructureData::Road { next_decay_time } = &mut road.data
        {
            *next_decay_time = next_decay_time.saturating_sub(body_len);
        }
    }

    trample_hostile_site(room, id_gen, dest, creep_owner, time);

    let add_fatigue = if dest.is_edge() && !old_pos.is_edge() {
        0
    } else {
        calc_movement_weight(&room.creeps[creep_idx]) * fatigue_rate
    };

    room.creeps[creep_idx].pos = dest;
    if dest.is_edge() && !old_pos.is_edge() {
        room.creeps[creep_idx].fatigue = 0;
    } else {
        room.creeps[creep_idx].fatigue = room.creeps[creep_idx].fatigue.saturating_add(add_fatigue);
    }
}

fn trample_hostile_site(
    room: &mut RoomState,
    id_gen: &mut RoomIdGen,
    dest: Pos,
    mover_owner: UserId,
    time: u32,
) {
    if room.safe_mode_owner(time).is_some_and(|sm| sm != mover_owner) {
        return;
    }
    if let Some(s_idx) = room.sites.iter().position(|s| s.pos == dest && s.owner != mover_owner) {
        let site = room.sites.remove(s_idx);
        if site.progress > 1 {
            create_dropped_resource(room, id_gen, dest, ResourceType::Energy, site.progress / 2);
        }
    }
}
