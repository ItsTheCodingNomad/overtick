use overtick_types::{
    BodyPartType, BoostAction, Creep, Direction, ObjId, Pos, ResourceType, StructureData,
    StructureType, TileTerrain, UserId,
    boosts::boost_multiplier,
    constants::{CARRY_CAPACITY, ROAD_FATIGUE_MULTIPLIER},
};
use rustc_hash::FxHashMap;

use crate::{
    processor::harvest::create_dropped_resource,
    state::{RoomIdGen, RoomState},
};

#[derive(Debug, Default)]
pub(crate) struct MovementPlanner {
    candidates: FxHashMap<Pos, Vec<ObjId>>,
    affected_cnt: FxHashMap<Pos, u32>,
    old_fatigue: FxHashMap<ObjId, u32>,
    pull: FxHashMap<ObjId, ObjId>,
    pulled_by: FxHashMap<ObjId, ObjId>,
    pub resolved: FxHashMap<ObjId, Pos>,
    occupied_dest: FxHashMap<Pos, ObjId>,
}

impl MovementPlanner {
    pub(crate) fn record_pull(&mut self, room: &RoomState, puller_id: ObjId, target_id: ObjId) {
        let (Some(puller), Some(target)) = (room.creep(puller_id), room.creep(target_id)) else {
            return;
        };
        if puller.spawning || target.spawning || !puller.pos.is_near_to(target.pos) {
            return;
        }
        if self.has_pull_cycle(puller_id, target_id) {
            return;
        }
        self.pull.insert(puller_id, target_id);
        self.pulled_by.insert(target_id, puller_id);
    }

    fn has_pull_cycle(&self, origin: ObjId, mut cur: ObjId) -> bool {
        loop {
            if cur == origin {
                return true;
            }
            let Some(&next) = self.pull.get(&cur) else {
                return false;
            };
            cur = next;
        }
    }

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
        self.enqueue_move(room, creep_id, creep.owner, dest);
    }

    pub(crate) fn record_move_to_creep(
        &mut self,
        room: &RoomState,
        creep_id: ObjId,
        target_id: ObjId,
    ) {
        let (Some(creep), Some(target)) = (room.creep(creep_id), room.creep(target_id)) else {
            return;
        };
        if creep.spawning || creep.pos.range_to(target.pos) != 1 {
            return;
        }
        self.old_fatigue.insert(creep_id, creep.fatigue);
        self.enqueue_move(room, creep_id, creep.owner, target.pos);
    }

    fn enqueue_move(&mut self, room: &RoomState, creep_id: ObjId, owner: UserId, dest: Pos) {
        if has_static_blocker(room, dest, owner) {
            return;
        }
        self.candidates.entry(dest).or_default().push(creep_id);
        *self.affected_cnt.entry(dest).or_default() += 1;
    }

    pub(crate) fn resolve(&mut self, room: &RoomState, safe_mode_owner: Option<UserId>) {
        let mut tiles: Vec<Pos> = self.candidates.keys().copied().collect();
        tiles.sort_unstable();

        let mut winners: FxHashMap<Pos, ObjId> = FxHashMap::default();
        for dest in tiles {
            let Some(list) = self.candidates.get(&dest) else {
                continue;
            };
            let winner = if list.len() == 1 { list[0] } else { self.pick_winner(room, dest, list) };
            winners.insert(dest, winner);
            self.resolved.insert(winner, dest);
        }

        let mut check_tiles: Vec<Pos> = winners.keys().copied().collect();
        check_tiles.sort_unstable();
        for dest in check_tiles {
            let Some(&creep_id) = winners.get(&dest) else {
                continue;
            };
            self.verify_pull_link(room, creep_id, dest);
            let Some(creep) = room.creep(creep_id) else {
                continue;
            };
            if !self.can_move(creep)
                || is_blocked_at(room, dest, creep.owner, safe_mode_owner, &self.resolved)
            {
                cascade_remove(room, dest, &mut winners, &mut self.resolved);
            }
        }

        self.occupied_dest = winners;
    }

    fn verify_pull_link(&mut self, room: &RoomState, creep_id: ObjId, dest: Pos) {
        let Some(&puller_id) = self.pulled_by.get(&creep_id) else {
            return;
        };
        let valid = self.pull.get(&puller_id).copied() == Some(creep_id)
            && room.creep(puller_id).is_some_and(|p| p.pos == dest);
        if !valid {
            self.pull.remove(&puller_id);
            self.pulled_by.remove(&creep_id);
        }
    }

    fn can_move(&self, creep: &Creep) -> bool {
        if self.pulled_by.contains_key(&creep.id) {
            return true;
        }
        let old_f = self.old_fatigue.get(&creep.id).copied().unwrap_or(creep.fatigue);
        old_f == 0 && creep.active_parts(BodyPartType::Move) > 0
    }

    fn pick_winner(&self, room: &RoomState, dest: Pos, list: &[ObjId]) -> ObjId {
        let mut best_id = list[0];
        let mut best_key = (0u32, 0u8, 0u8, 0.0_f64);
        for (idx, &cid) in list.iter().enumerate() {
            let Some(c) = room.creep(cid) else {
                continue;
            };
            let is_swap = self.candidates.get(&c.pos).is_some_and(|back| {
                back.iter().any(|&other| room.creep(other).is_some_and(|o| o.pos == dest))
            });
            let r1 =
                if is_swap { 100 } else { self.affected_cnt.get(&c.pos).copied().unwrap_or(0) };
            let r2 = u8::from(self.pulled_by.contains_key(&cid));
            let r3 = u8::from(self.pull.contains_key(&cid));
            let r4 =
                f64::from(c.part_effectiveness(BodyPartType::Move, BoostAction::Fatigue, 1, false))
                    / f64::from(calc_movement_weight(c).max(1));
            let key = (r1, r2, r3, r4);
            if idx == 0 || key > best_key {
                best_id = cid;
                best_key = key;
            }
        }
        best_id
    }

    #[must_use]
    pub(crate) fn is_tile_busy(&self, pos: Pos) -> bool {
        self.occupied_dest.contains_key(&pos)
    }

    #[must_use]
    pub(crate) fn pull_chain_root(&self, mut creep_id: ObjId) -> ObjId {
        while let Some(&puller) = self.pulled_by.get(&creep_id) {
            creep_id = puller;
        }
        creep_id
    }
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
        || room.sources.iter().any(|s| s.pos == pos)
        || room.minerals.iter().any(|m| m.pos == pos)
        || room.deposits.iter().any(|d| d.pos == pos)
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
        let cap = (f64::from(CARRY_CAPACITY)
            * boost_multiplier(BodyPartType::Carry, part.boost, BoostAction::Capacity))
            as u32;
        remaining = remaining.saturating_sub(cap);
        carry_weight += 1;
    }
    body_weight + carry_weight
}

/// Official `_add-fatigue.js` signed fatigue ledger supporting pull-chain transfer.
#[derive(Debug, Default)]
pub(crate) struct FatigueLedger {
    pending: FxHashMap<ObjId, i32>,
}

impl FatigueLedger {
    pub(crate) fn init(&mut self, room: &RoomState) {
        for c in &room.creeps {
            self.pending.insert(c.id, c.fatigue as i32);
        }
    }

    pub(crate) fn set_zero(&mut self, id: ObjId) {
        self.pending.insert(id, 0);
    }

    pub(crate) fn add_fatigue(&mut self, planner: &MovementPlanner, id: ObjId, mut delta: i32) {
        let cur = self.pending.entry(id).or_default();
        if *cur > 0 && delta < 0 {
            let resting = (*cur).min(-delta);
            *cur -= resting;
            delta += resting;
            if delta == 0 {
                return;
            }
        }
        let target = planner.pull_chain_root(id);
        *self.pending.entry(target).or_default() += delta;
    }

    pub(crate) fn commit(self, room: &mut RoomState) {
        for creep in &mut room.creeps {
            if let Some(&val) = self.pending.get(&creep.id) {
                creep.fatigue = val.max(0) as u32;
            }
        }
    }
}

pub(crate) fn execute_creep_move(
    room: &mut RoomState,
    id_gen: &mut RoomIdGen,
    planner: &MovementPlanner,
    fatigue: &mut FatigueLedger,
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

    let add_fatigue = calc_movement_weight(&room.creeps[creep_idx]) * fatigue_rate;
    room.creeps[creep_idx].pos = dest;
    if dest.is_edge() && !old_pos.is_edge() {
        fatigue.set_zero(creep_id);
        room.creeps[creep_idx].fatigue = 0;
    } else {
        fatigue.add_fatigue(planner, creep_id, add_fatigue as i32);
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
