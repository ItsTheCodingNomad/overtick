use overtick_types::{
    ConstructionSite, ErrorCode, ObjId, Pos, ROOM_SIZE, ResourceType, StructureData, StructureType,
    TileTerrain, UserId, constants::controller_structures,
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

pub(crate) fn can_place_construction_site(
    room: &RoomState,
    user: UserId,
    pos: Pos,
    stype: StructureType,
) -> bool {
    check_construction_site_placement(room, user, pos, stype).is_ok()
}

pub(crate) fn check_construction_site_placement(
    room: &RoomState,
    user: UserId,
    pos: Pos,
    stype: StructureType,
) -> Result<(), ErrorCode> {
    if !stype.is_constructible() {
        return Err(ErrorCode::InvalidArgs);
    }
    check_controller_allows_site(room, user, stype)?;
    if pos.x() == 0
        || pos.x() >= ROOM_SIZE - 1
        || pos.y() == 0
        || pos.y() >= ROOM_SIZE - 1
        || !tile_accepts_site(room, pos, stype)
    {
        return Err(ErrorCode::InvalidTarget);
    }
    Ok(())
}

fn check_controller_allows_site(
    room: &RoomState,
    user: UserId,
    stype: StructureType,
) -> Result<(), ErrorCode> {
    let rcl = if let Some(ctrl) = room.controller() {
        let hostile_owner = matches!(
            ctrl.data,
            StructureData::Controller { level, .. } if level > 0
        ) && ctrl.owner != Some(user);
        let hostile_res = matches!(
            ctrl.data,
            StructureData::Controller { reservation: Some(ref r), .. } if r.user != user
        );
        if hostile_owner || hostile_res {
            return Err(ErrorCode::NotOwner);
        }
        match ctrl.data {
            StructureData::Controller { level, .. } if ctrl.owner == Some(user) => level,
            _ => 0,
        }
    } else {
        0
    };
    let cap = controller_structures(stype, rcl);
    if cap == 0 {
        return Err(ErrorCode::RclNotEnough);
    }
    let existing = room.structures.iter().filter(|s| s.structure_type() == stype).count()
        + room.sites.iter().filter(|s| s.structure_type == stype).count();
    if existing >= usize::from(cap) { Err(ErrorCode::RclNotEnough) } else { Ok(()) }
}

pub(crate) fn tile_accepts_site(room: &RoomState, pos: Pos, stype: StructureType) -> bool {
    if pos.is_edge() {
        return false;
    }
    if !matches!(stype, StructureType::Road | StructureType::Container)
        && has_open_exit_border(room, pos)
    {
        return false;
    }
    if room.sites.iter().any(|s| s.pos == pos)
        || room.structures.iter().any(|s| s.pos == pos && s.structure_type() == stype)
    {
        return false;
    }
    if stype == StructureType::Extractor {
        return room.minerals.iter().any(|m| m.pos == pos);
    }
    if stype != StructureType::Road && room.terrain.get(pos) == TileTerrain::Wall {
        return false;
    }
    if matches!(stype, StructureType::Rampart | StructureType::Road) {
        return true;
    }
    !has_conflicting_structure(room, pos)
}

fn has_conflicting_structure(room: &RoomState, pos: Pos) -> bool {
    room.structures.iter().any(|s| {
        s.pos == pos
            && s.structure_type().is_constructible()
            && !matches!(s.structure_type(), StructureType::Rampart | StructureType::Road)
    })
}

fn has_open_exit_border(room: &RoomState, pos: Pos) -> bool {
    let (x, y) = (pos.x(), pos.y());
    let mut border: Option<[(u8, u8); 3]> = None;
    if x == 1 {
        border = Some([(0, y.saturating_sub(1)), (0, y), (0, (y + 1).min(49))]);
    }
    if x == 48 {
        border = Some([(49, y.saturating_sub(1)), (49, y), (49, (y + 1).min(49))]);
    }
    if y == 1 {
        border = Some([(x.saturating_sub(1), 0), (x, 0), ((x + 1).min(49), 0)]);
    }
    if y == 48 {
        border = Some([(x.saturating_sub(1), 49), (x, 49), ((x + 1).min(49), 49)]);
    }
    border.is_some_and(|tiles| {
        tiles
            .into_iter()
            .filter_map(|(bx, by)| Pos::new(bx, by))
            .any(|p| room.terrain.get(p) != TileTerrain::Wall)
    })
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
