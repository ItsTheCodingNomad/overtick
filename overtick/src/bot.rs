use std::collections::BTreeMap;

use overtick_sdk::{
    BodyPartType, ErrorCode, GameCtx, ObjId, Pos, ResourceType, RoomName, SdkBot, StructureData,
    StructureType,
};

/// Built-in multi-room colony bot used by `overtick sim` and `overtick bench`.
#[derive(Debug, Default)]
pub(crate) struct MultiRoomBot {
    spawn_seq: u32,
    delivering: BTreeMap<ObjId, bool>,
}

impl MultiRoomBot {
    fn manage_room(&mut self, ctx: &mut GameCtx<'_>, room_name: RoomName) {
        self.maybe_spawn(ctx, room_name);
        let roster = collect_active_workers(ctx, room_name);
        for (id, pos, energy, free) in roster {
            self.step_worker(ctx, room_name, id, pos, energy, free);
        }
    }

    fn maybe_spawn(&mut self, ctx: &mut GameCtx<'_>, room_name: RoomName) {
        let Some((spawn_id, creep_count, busy, energy)) = ctx.room(room_name).and_then(|room| {
            let count = room.creeps.iter().filter(|c| c.owner == ctx.user_id()).count();
            let spawn = room.structures.iter().find(|s| {
                s.owner == Some(ctx.user_id()) && s.structure_type() == StructureType::Spawn
            })?;
            let busy = matches!(spawn.data, StructureData::Spawn { spawning: Some(_), .. });
            Some((spawn.id, count, busy, room.energy_available(ctx.user_id())))
        }) else {
            return;
        };
        if creep_count >= 2 || busy || energy < 200 {
            return;
        }
        self.spawn_seq += 1;
        let name = format!("r{}_{}", room_name.wx, self.spawn_seq);
        let body = vec![BodyPartType::Work, BodyPartType::Carry, BodyPartType::Move];
        let _ = ctx.spawn_creep(room_name, spawn_id, name, body);
    }

    fn step_worker(
        &mut self,
        ctx: &mut GameCtx<'_>,
        room_name: RoomName,
        id: ObjId,
        pos: Pos,
        energy: u32,
        free: u32,
    ) {
        let mode = self.delivering.entry(id).or_insert(false);
        if *mode && energy == 0 {
            *mode = false;
        } else if !*mode && free == 0 {
            *mode = true;
        }
        if !*mode {
            harvest_first_source(ctx, room_name, id, pos);
        } else {
            deliver_to_spawn_or_controller(ctx, room_name, id, pos);
        }
    }
}

impl SdkBot for MultiRoomBot {
    fn tick(&mut self, ctx: &mut GameCtx<'_>) {
        for room_name in ctx.room_names() {
            self.manage_room(ctx, room_name);
        }
    }
}

fn collect_active_workers(ctx: &GameCtx<'_>, room_name: RoomName) -> Vec<(ObjId, Pos, u32, u32)> {
    ctx.room(room_name).map_or_default(|room| {
        room.creeps
            .iter()
            .filter(|c| c.owner == ctx.user_id() && !c.spawning)
            .map(|c| {
                (
                    c.id,
                    c.pos,
                    c.store.amount(ResourceType::Energy),
                    c.store.free_for(ResourceType::Energy),
                )
            })
            .collect()
    })
}

fn harvest_first_source(ctx: &mut GameCtx<'_>, room: RoomName, id: ObjId, pos: Pos) {
    let Some((src_id, src_pos)) = ctx.sources(room).first().map(|s| (s.id, s.pos)) else {
        return;
    };
    if ctx.creep_harvest(room, id, src_id) == Err(ErrorCode::NotInRange) {
        let _ = ctx.move_towards(room, id, pos, src_pos, 1);
    }
}

fn deliver_to_spawn_or_controller(ctx: &mut GameCtx<'_>, room: RoomName, id: ObjId, pos: Pos) {
    if try_refill_spawn(ctx, room, id, pos) {
        return;
    }
    if let Some((cid, cpos)) = ctx.controller(room).map(|c| (c.id, c.pos))
        && ctx.creep_upgrade_controller(room, id, cid) == Err(ErrorCode::NotInRange)
    {
        let _ = ctx.move_towards(room, id, pos, cpos, 3);
    }
}

fn try_refill_spawn(ctx: &mut GameCtx<'_>, room: RoomName, id: ObjId, pos: Pos) -> bool {
    let target = ctx.room(room).and_then(|r| {
        r.structures
            .iter()
            .find(|s| {
                s.owner == Some(ctx.user_id())
                    && s.structure_type() == StructureType::Spawn
                    && s.store.free_for(ResourceType::Energy) > 0
            })
            .map(|s| (s.id, s.pos))
    });
    let Some((sid, spos)) = target else {
        return false;
    };
    if ctx.creep_transfer(room, id, sid, ResourceType::Energy, None) == Err(ErrorCode::NotInRange) {
        let _ = ctx.move_towards(room, id, pos, spos, 1);
    }
    true
}
