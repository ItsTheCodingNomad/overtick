use overtick_engine::{RoomState, World};
use overtick_types::{
    ObjId, Pos, ResourceType, RoomName, Source, Store, Structure, StructureData, Terrain,
    TileTerrain, UserId,
    constants::{CONTROLLER_DOWNGRADE, SOURCE_ENERGY_CAPACITY, SPAWN_ENERGY_CAPACITY, SPAWN_HITS},
};

/// Builds a deterministic multi-room colony world (`rooms` owned rooms along `W0N0..`).
#[must_use]
pub(crate) fn build_colony_world(room_count: usize, user: UserId) -> World {
    let mut world = World::new(1);
    world.register_user(user, "bench");

    for idx in 0..room_count.max(1) {
        let name = RoomName { wx: idx as i16, wy: 0 };
        let base_id = (idx as u64 + 1) * 100;
        let room = build_single_colony_room(name, base_id, user);
        world.insert_room(room);
    }
    world
}

fn build_single_colony_room(name: RoomName, base_id: u64, user: UserId) -> RoomState {
    let mut terrain = Terrain::plain();
    for y in 18..=22 {
        if let Some(p) = Pos::new(22, y) {
            terrain.set(p, TileTerrain::Wall);
        }
    }
    let mut room = RoomState::empty(name, terrain);
    if let Some(pos) = Pos::new(20, 20) {
        room.sources.push(Source {
            id: ObjId::from_u64(base_id + 1),
            pos,
            energy: SOURCE_ENERGY_CAPACITY,
            energy_capacity: SOURCE_ENERGY_CAPACITY,
            next_regeneration_time: None,
            invader_harvested: 0,
        });
    }
    let mut spawn_store =
        Store::with_resource_capacity(ResourceType::Energy, SPAWN_ENERGY_CAPACITY);
    spawn_store.add_unchecked(ResourceType::Energy, SPAWN_ENERGY_CAPACITY);
    if let Some(pos) = Pos::new(25, 20) {
        room.structures.push(Structure {
            id: ObjId::from_u64(base_id + 2),
            pos,
            owner: Some(user),
            hits: SPAWN_HITS,
            hits_max: SPAWN_HITS,
            store: spawn_store,
            off: false,
            data: StructureData::Spawn { name: format!("Spawn{base_id}").into(), spawning: None },
        });
    }
    if let Some(pos) = Pos::new(29, 20) {
        room.structures.push(Structure {
            id: ObjId::from_u64(base_id + 3),
            pos,
            owner: Some(user),
            hits: 0,
            hits_max: 0,
            store: Store::default(),
            off: false,
            data: StructureData::Controller {
                level: 1,
                progress: 0,
                downgrade_time: Some(1 + CONTROLLER_DOWNGRADE[1]),
                safe_mode: None,
                safe_mode_available: 1,
                safe_mode_cooldown: None,
                upgrade_blocked: None,
                reservation: None,
                sign: None,
            },
        });
    }
    room
}
