use overtick_types::{EventKind, ObjId, Pos, ResourceType, RoomEvent, StructureType, UserId};

use crate::state::RoomState;

pub(crate) fn exec_transfer(
    room: &mut RoomState,
    creep_id: ObjId,
    target_id: ObjId,
    resource: ResourceType,
    requested: Option<u32>,
) {
    let Some(c_idx) = room.creeps.iter().position(|c| c.id == creep_id) else {
        return;
    };
    if room.creeps[c_idx].spawning {
        return;
    }
    let creep_pos = room.creeps[c_idx].pos;
    let held = room.creeps[c_idx].store.amount(resource);
    if held == 0 {
        return;
    }

    if target_id == creep_id {
        let free = room.creeps[c_idx].store.free_for(resource);
        let qty = requested.unwrap_or(held).min(held).min(free);
        if qty > 0 {
            room.events.push(RoomEvent {
                object_id: creep_id,
                kind: EventKind::Transfer { target_id, resource_type: resource, amount: qty },
            });
        }
        return;
    }

    let transferred = transfer_into_target(room, creep_pos, target_id, resource, held, requested);
    if transferred == 0 {
        return;
    }
    room.creeps[c_idx].store.remove(resource, transferred);
    room.events.push(RoomEvent {
        object_id: creep_id,
        kind: EventKind::Transfer { target_id, resource_type: resource, amount: transferred },
    });
}

fn transfer_into_target(
    room: &mut RoomState,
    creep_pos: Pos,
    target_id: ObjId,
    resource: ResourceType,
    held: u32,
    requested: Option<u32>,
) -> u32 {
    if let Some(t_idx) = room.creeps.iter().position(|c| c.id == target_id) {
        let target = &mut room.creeps[t_idx];
        if target.spawning || !creep_pos.is_near_to(target.pos) {
            return 0;
        }
        let qty = requested.unwrap_or(held).min(held).min(target.store.free_for(resource));
        return target.store.add(resource, qty);
    }
    if let Some(s_idx) = room.structures.iter().position(|s| s.id == target_id) {
        let target = &mut room.structures[s_idx];
        if !creep_pos.is_near_to(target.pos) {
            return 0;
        }
        let qty = requested.unwrap_or(held).min(held).min(target.store.free_for(resource));
        return target.store.add(resource, qty);
    }
    0
}

pub(crate) fn exec_withdraw(
    room: &mut RoomState,
    time: u32,
    creep_id: ObjId,
    target_id: ObjId,
    resource: ResourceType,
    requested: Option<u32>,
) {
    let Some(c_idx) = room.creeps.iter().position(|c| c.id == creep_id) else {
        return;
    };
    if room.creeps[c_idx].spawning {
        return;
    }
    let creep_pos = room.creeps[c_idx].pos;
    let creep_owner = room.creeps[c_idx].owner;
    if room.safe_mode_owner(time).is_some_and(|o| o != creep_owner) {
        return;
    }
    let empty = room.creeps[c_idx].store.free_for(resource);
    if empty == 0 {
        return;
    }
    let max_take = requested.map_or(empty, |r| r.min(empty));
    let taken = take_from_target(room, creep_pos, creep_owner, target_id, resource, max_take);
    if taken == 0 {
        return;
    }
    room.creeps[c_idx].store.add(resource, taken);
    room.events.push(RoomEvent {
        object_id: target_id,
        kind: EventKind::Transfer { target_id: creep_id, resource_type: resource, amount: taken },
    });
}

fn take_from_target(
    room: &mut RoomState,
    creep_pos: Pos,
    creep_owner: UserId,
    target_id: ObjId,
    resource: ResourceType,
    max_take: u32,
) -> u32 {
    if let Some(s_idx) = room.structures.iter().position(|s| s.id == target_id) {
        let s_pos = room.structures[s_idx].pos;
        let s_owner = room.structures[s_idx].owner;
        let s_type = room.structures[s_idx].structure_type();
        if !creep_pos.is_near_to(s_pos)
            || matches!(s_type, StructureType::Nuker | StructureType::PowerBank)
            || (s_owner.is_some_and(|o| o != creep_owner)
                && room.has_hostile_closed_rampart(s_pos, creep_owner))
        {
            return 0;
        }
        return room.structures[s_idx].store.remove(resource, max_take);
    }
    if let Some(t_idx) = room.tombstones.iter().position(|t| t.id == target_id) {
        if !creep_pos.is_near_to(room.tombstones[t_idx].pos) {
            return 0;
        }
        return room.tombstones[t_idx].store.remove(resource, max_take);
    }
    if let Some(r_idx) = room.ruins.iter().position(|r| r.id == target_id) {
        if !creep_pos.is_near_to(room.ruins[r_idx].pos) {
            return 0;
        }
        return room.ruins[r_idx].store.remove(resource, max_take);
    }
    0
}

pub(crate) fn exec_pickup(room: &mut RoomState, creep_id: ObjId, target_id: ObjId) {
    let Some(c_idx) = room.creeps.iter().position(|c| c.id == creep_id) else {
        return;
    };
    if room.creeps[c_idx].spawning {
        return;
    }
    let Some(r_idx) = room.resources.iter().position(|r| r.id == target_id) else {
        return;
    };
    let creep_pos = room.creeps[c_idx].pos;
    if !creep_pos.is_near_to(room.resources[r_idx].pos) {
        return;
    }
    let res_type = room.resources[r_idx].resource_type;
    let free = room.creeps[c_idx].store.free_for(res_type);
    let taken = free.min(room.resources[r_idx].amount);
    if taken == 0 {
        return;
    }
    room.creeps[c_idx].store.add(res_type, taken);
    room.resources[r_idx].amount -= taken;
    if room.resources[r_idx].amount == 0 {
        room.resources.remove(r_idx);
    }
}
