use overtick_types::{
    ConstructionSite, ObjId, Pos, ROOM_SIZE, ResourceType, StructureData, StructureType,
    TileTerrain, UserId, constants::controller_structures,
};
use smol_str::SmolStr;

use crate::{
    processor::{
        harvest::create_dropped_resource, structures::destroy_structure,
        work::road_terrain_multiplier,
    },
    state::{RoomIdGen, RoomState},
};

pub(crate) fn exec_create_construction_site(
    room: &mut RoomState,
    id_gen: &mut RoomIdGen,
    user: UserId,
    pos: Pos,
    stype: StructureType,
    name: Option<SmolStr>,
) {
    if !can_place_construction_site(room, user, pos, stype) {
        return;
    }
    let mut progress_total = stype.construction_cost();
    if stype == StructureType::Road {
        progress_total *= road_terrain_multiplier(room, pos);
    }
    room.sites.push(ConstructionSite {
        id: id_gen.alloc(),
        pos,
        owner: user,
        structure_type: stype,
        progress: 0,
        progress_total,
        name: if stype == StructureType::Spawn { name } else { None },
    });
}

pub(crate) fn can_place_construction_site(
    room: &RoomState,
    user: UserId,
    pos: Pos,
    stype: StructureType,
) -> bool {
    if pos.x() == 0 || pos.x() >= ROOM_SIZE - 1 || pos.y() == 0 || pos.y() >= ROOM_SIZE - 1 {
        return false;
    }
    if !stype.is_constructible() {
        return false;
    }
    if !controller_allows_site(room, user, stype) {
        return false;
    }
    tile_accepts_site(room, pos, stype)
}

fn controller_allows_site(room: &RoomState, user: UserId, stype: StructureType) -> bool {
    if let Some(ctrl) = room.controller() {
        let hostile_owner = ctrl.owner.is_some_and(|o| o != user);
        let hostile_res = matches!(
            ctrl.data,
            StructureData::Controller { reservation: Some(ref r), .. } if r.user != user
        );
        if hostile_owner || hostile_res {
            return false;
        }
        let rcl = match ctrl.data {
            StructureData::Controller { level, .. } if ctrl.owner == Some(user) => level,
            _ => 0,
        };
        let cap = controller_structures(stype, rcl);
        if cap == 0 {
            return false;
        }
        if cap != u8::MAX {
            let existing = room.structures.iter().filter(|s| s.structure_type() == stype).count()
                + room.sites.iter().filter(|s| s.structure_type == stype).count();
            if existing >= usize::from(cap) {
                return false;
            }
        }
    }
    true
}

fn tile_accepts_site(room: &RoomState, pos: Pos, stype: StructureType) -> bool {
    if stype == StructureType::Extractor {
        return room.minerals.iter().any(|m| m.pos == pos) && !has_same_type_at(room, pos, stype);
    }
    if stype != StructureType::Road && room.terrain.get(pos) == TileTerrain::Wall {
        return false;
    }
    !has_same_type_at(room, pos, stype) && (!stype.is_obstacle() || !has_obstacle_at(room, pos))
}

fn has_same_type_at(room: &RoomState, pos: Pos, stype: StructureType) -> bool {
    room.structures.iter().any(|s| s.pos == pos && s.structure_type() == stype)
        || room.sites.iter().any(|s| s.pos == pos && s.structure_type == stype)
}

fn has_obstacle_at(room: &RoomState, pos: Pos) -> bool {
    room.structures.iter().any(|s| s.pos == pos && s.structure_type().is_obstacle())
        || room.sites.iter().any(|s| s.pos == pos && s.structure_type.is_obstacle())
}

pub(crate) fn exec_remove_construction_site(
    room: &mut RoomState,
    id_gen: &mut RoomIdGen,
    user: UserId,
    site_id: ObjId,
) {
    let Some(idx) = room.sites.iter().position(|s| s.id == site_id) else {
        return;
    };
    let room_owner = room.controller().and_then(|c| c.owner);
    if room.sites[idx].owner != user && room_owner != Some(user) {
        return;
    }
    let site = room.sites.remove(idx);
    if site.progress > 1 {
        create_dropped_resource(room, id_gen, site.pos, ResourceType::Energy, site.progress / 2);
    }
}

pub(crate) fn exec_destroy_structure(
    room: &mut RoomState,
    id_gen: &mut RoomIdGen,
    time: u32,
    user: UserId,
    structure_id: ObjId,
) {
    let Some(s) = room.structure(structure_id) else {
        return;
    };
    if !s.structure_type().is_constructible() {
        return;
    }
    if room.controller().and_then(|c| c.owner) != Some(user) {
        return;
    }
    if room.creeps.iter().any(|c| c.owner != user) {
        return;
    }
    destroy_structure(room, id_gen, structure_id, time, false);
}
