use overtick_types::{
    BodyPartType, DroppedResource, EventKind, ObjId, Pos, ResourceType, RoomEvent, StructureData,
    StructureType,
    constants::{
        ENERGY_DECAY, ENERGY_REGEN_TIME, HARVEST_POWER, SOURCE_ENERGY_CAPACITY,
        SOURCE_ENERGY_KEEPER_CAPACITY, SOURCE_ENERGY_NEUTRAL_CAPACITY,
    },
};

use crate::state::{RoomIdGen, RoomState};

pub(crate) fn create_dropped_resource(
    room: &mut RoomState,
    id_gen: &mut RoomIdGen,
    pos: Pos,
    resource: ResourceType,
    mut amount: u32,
) {
    if amount == 0 {
        return;
    }
    if let Some(container) = room
        .structures
        .iter_mut()
        .find(|s| s.pos == pos && s.structure_type() == StructureType::Container && s.hits > 0)
    {
        let added = container.store.add(resource, amount);
        amount -= added;
    }
    if amount == 0 {
        return;
    }
    if let Some(pile) =
        room.resources.iter_mut().find(|r| r.pos == pos && r.resource_type == resource)
    {
        pile.amount = pile.amount.saturating_add(amount);
    } else {
        room.resources.push(DroppedResource {
            id: id_gen.alloc(),
            pos,
            resource_type: resource,
            amount,
        });
    }
}

pub(crate) fn exec_drop(
    room: &mut RoomState,
    id_gen: &mut RoomIdGen,
    creep_id: ObjId,
    resource: ResourceType,
    requested: Option<u32>,
) {
    let Some(idx) = room.creeps.iter().position(|c| c.id == creep_id) else {
        return;
    };
    if room.creeps[idx].spawning {
        return;
    }
    let held = room.creeps[idx].store.amount(resource);
    let amount = requested.unwrap_or(held);
    if amount == 0 || amount > held {
        return;
    }
    let pos = room.creeps[idx].pos;
    room.creeps[idx].store.remove(resource, amount);
    create_dropped_resource(room, id_gen, pos, resource, amount);
}

pub(crate) fn exec_harvest(
    room: &mut RoomState,
    id_gen: &mut RoomIdGen,
    creep_id: ObjId,
    target_id: ObjId,
) {
    let Some(c_idx) = room.creeps.iter().position(|c| c.id == creep_id) else {
        return;
    };
    if room.creeps[c_idx].spawning {
        return;
    }
    let Some(s_idx) = room.sources.iter().position(|s| s.id == target_id) else {
        return;
    };
    let creep_pos = room.creeps[c_idx].pos;
    let creep_owner = room.creeps[c_idx].owner;
    if !creep_pos.is_near_to(room.sources[s_idx].pos) || room.sources[s_idx].energy == 0 {
        return;
    }
    if let Some(ctrl) = room.controller() {
        let hostile_owner = ctrl.owner.is_some_and(|o| o != creep_owner);
        let hostile_res = matches!(
            ctrl.data,
            StructureData::Controller { reservation: Some(ref r), .. } if r.user != creep_owner
        );
        if hostile_owner || hostile_res {
            return;
        }
    }
    let power = room.creeps[c_idx].active_parts(BodyPartType::Work) * HARVEST_POWER;
    if power == 0 {
        return;
    }
    let amount = room.sources[s_idx].energy.min(power);
    room.sources[s_idx].energy -= amount;
    room.creeps[c_idx].store.add_unchecked(ResourceType::Energy, amount);

    let used = room.creeps[c_idx].store.used();
    let cap = room.creeps[c_idx].store.capacity_for(ResourceType::Energy).unwrap_or(0);
    if used > cap {
        let overflow = room.creeps[c_idx].store.amount(ResourceType::Energy).min(used - cap);
        room.creeps[c_idx].store.remove(ResourceType::Energy, overflow);
        create_dropped_resource(room, id_gen, creep_pos, ResourceType::Energy, overflow);
    }

    room.events
        .push(RoomEvent { object_id: creep_id, kind: EventKind::Harvest { target_id, amount } });
}

pub(crate) fn tick_sources(room: &mut RoomState, time: u32) {
    let target_cap = match room.controller() {
        None => SOURCE_ENERGY_KEEPER_CAPACITY,
        Some(ctrl) => {
            let claimed = ctrl.owner.is_some()
                || matches!(ctrl.data, StructureData::Controller { reservation: Some(_), .. });
            if claimed { SOURCE_ENERGY_CAPACITY } else { SOURCE_ENERGY_NEUTRAL_CAPACITY }
        }
    };

    for source in &mut room.sources {
        if source.energy < source.energy_capacity {
            let regen_time = *source.next_regeneration_time.get_or_insert(time + ENERGY_REGEN_TIME);
            if time >= regen_time.saturating_sub(1) {
                source.next_regeneration_time = None;
                source.energy = source.energy_capacity;
            }
        }
        if source.energy_capacity != target_cap {
            source.energy_capacity = target_cap;
            source.energy = source.energy.min(target_cap);
        }
    }
}

pub(crate) fn tick_dropped_resources(room: &mut RoomState) {
    room.resources.retain_mut(|res| {
        let decay = res.amount.div_ceil(ENERGY_DECAY);
        res.amount = res.amount.saturating_sub(decay);
        res.amount > 0
    });
}
