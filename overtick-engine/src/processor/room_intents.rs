use overtick_types::{
    ConstructionSite, ObjId, Pos, ResourceType, StructureData, StructureType, UserId,
};
use smol_str::SmolStr;

use crate::{
    processor::{
        harvest::create_dropped_resource,
        structures::{clear_newbie_walls, destroy_structure},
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

pub(crate) use overtick_rules::{can_place_construction_site, tile_accepts_site};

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
    if matches!(s.data, StructureData::ConstructedWall { decay_time: Some(_), .. })
        && s.owner.is_none()
    {
        return;
    }
    let is_player_newbie_wall =
        matches!(s.data, StructureData::ConstructedWall { decay_time: Some(_), .. })
            && s.owner.is_some();
    if room.controller().and_then(|c| c.owner) != Some(user) {
        return;
    }
    if room.creeps.iter().any(|c| c.owner != user)
        || room.power_creeps.iter().any(|pc| pc.owner != user)
    {
        return;
    }
    destroy_structure(room, id_gen, structure_id, time, false);
    if is_player_newbie_wall {
        clear_newbie_walls(room);
    }
}
