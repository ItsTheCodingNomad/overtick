use std::collections::BTreeMap;

use overtick_sdk::{
    BodyPartType, CreepView, ErrorCode, ObjId, ResourceType, RoomView, ScreepsBot, StructureData,
    TickOut, WorldView,
};

/// Built-in multi-room colony bot used by `overtick sim` and `overtick bench`.
#[derive(Debug, Default)]
pub(crate) struct MultiRoomBot {
    spawn_seq: u32,
    delivering: BTreeMap<ObjId, bool>,
}

impl MultiRoomBot {
    fn maybe_spawn(&mut self, room: RoomView<'_>, out: &mut TickOut<'_>) {
        let Some(spawn) = room
            .my_spawns()
            .find(|s| !matches!(s.data, StructureData::Spawn { spawning: Some(_), .. }))
        else {
            return;
        };
        if room.my_creeps().count() < 2 && room.energy_available() >= 200 {
            self.spawn_seq += 1;
            let name = format!("r{}_{}", room.name.wx, self.spawn_seq);
            let _ = out.spawn(room.name, spawn.id).spawn_creep(
                name,
                vec![BodyPartType::Work, BodyPartType::Carry, BodyPartType::Move],
            );
        }
    }

    fn step_worker(
        &mut self,
        world: &WorldView<'_>,
        room: RoomView<'_>,
        creep: CreepView<'_>,
        out: &mut TickOut<'_>,
    ) {
        let energy = creep.creep.store.amount(ResourceType::Energy);
        let free = creep.creep.store.free_for(ResourceType::Energy);
        let mode = self.delivering.entry(creep.id()).or_insert(false);
        if *mode && energy == 0 {
            *mode = false;
        } else if !*mode && free == 0 {
            *mode = true;
        }
        if !*mode {
            harvest_first_source(world, room, creep, out);
        } else {
            deliver_to_spawn_or_controller(world, room, creep, out);
        }
    }
}

impl ScreepsBot for MultiRoomBot {
    fn tick(&mut self, world: &WorldView<'_>, out: &mut TickOut<'_>) {
        for room in world.rooms() {
            self.maybe_spawn(room, out);
            for creep in room.my_creeps().filter(|c| !c.creep.spawning) {
                self.step_worker(world, room, creep, out);
            }
        }
    }
}

fn harvest_first_source(
    world: &WorldView<'_>,
    room: RoomView<'_>,
    creep: CreepView<'_>,
    out: &mut TickOut<'_>,
) {
    let Some(src) = room.sources().first() else {
        return;
    };
    let mut cmd = out.creep(creep);
    if cmd.harvest(src.id) == Err(ErrorCode::NotInRange) {
        let _ = cmd.move_towards(world, room.name, src.pos, 1);
    }
}

fn deliver_to_spawn_or_controller(
    world: &WorldView<'_>,
    room: RoomView<'_>,
    creep: CreepView<'_>,
    out: &mut TickOut<'_>,
) {
    let mut cmd = out.creep(creep);
    if let Some(spawn) = room.my_spawns().find(|s| s.store.free_for(ResourceType::Energy) > 0) {
        if cmd.transfer(spawn.id, ResourceType::Energy, None) == Err(ErrorCode::NotInRange) {
            let _ = cmd.move_towards(world, room.name, spawn.pos, 1);
        }
        return;
    }
    if let Some(ctrl) = room.controller()
        && cmd.upgrade_controller(ctrl.id) == Err(ErrorCode::NotInRange)
    {
        let _ = cmd.move_towards(world, room.name, ctrl.pos, 3);
    }
}
