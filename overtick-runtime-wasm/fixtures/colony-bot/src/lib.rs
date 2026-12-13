use std::collections::BTreeMap;

use overtick_sdk::{
    BodyPartType, ErrorCode, GameCtx, ObjId, Pos, ResourceType, RoomName, SdkBot, StructureData,
    StructureType,
};

#[derive(Debug, Default)]
pub struct ColonyBot {
    pub ticks_run: u32,
    pub spawn_seq: u32,
    working: BTreeMap<ObjId, bool>,
}

impl ColonyBot {
    fn run_spawn(&mut self, ctx: &mut GameCtx<'_>, room_name: RoomName) {
        let my_creeps = ctx.my_creeps().len();
        if my_creeps >= 2 {
            return;
        }
        let Some((spawn_id, is_spawning, energy)) = ctx.room(room_name).and_then(|room| {
            let spawn = room.structures.iter().find(|s| {
                s.owner == Some(ctx.user_id()) && s.structure_type() == StructureType::Spawn
            })?;
            let spawning = matches!(spawn.data, StructureData::Spawn { spawning: Some(_), .. });
            Some((spawn.id, spawning, room.energy_available(ctx.user_id())))
        }) else {
            return;
        };
        if is_spawning || energy < 200 {
            return;
        }
        self.spawn_seq += 1;
        let name = format!("w{}", self.spawn_seq);
        let body = vec![BodyPartType::Work, BodyPartType::Carry, BodyPartType::Move];
        let _ = ctx.spawn_creep(room_name, spawn_id, name, body);
    }

    fn run_creep(
        &mut self,
        ctx: &mut GameCtx<'_>,
        room_name: RoomName,
        creep_id: ObjId,
        creep_pos: Pos,
        carried: u32,
        free_cap: u32,
    ) {
        let working = self.working.entry(creep_id).or_insert(false);
        if *working && carried == 0 {
            *working = false;
        } else if !*working && free_cap == 0 {
            *working = true;
        }
        let is_working = *working;

        if !is_working {
            let Some((src_id, src_pos)) = ctx.sources(room_name).first().map(|s| (s.id, s.pos))
            else {
                return;
            };
            if ctx.creep_harvest(room_name, creep_id, src_id) == Err(ErrorCode::NotInRange) {
                let _ = ctx.move_towards(room_name, creep_id, creep_pos, src_pos, 1);
            }
            return;
        }

        Self::deliver_energy(ctx, room_name, creep_id, creep_pos);
    }

    fn deliver_energy(ctx: &mut GameCtx<'_>, room_name: RoomName, creep_id: ObjId, creep_pos: Pos) {
        let spawn_need = ctx.room(room_name).and_then(|room| {
            room.structures.iter().find_map(|s| {
                let needs = s.owner == Some(ctx.user_id())
                    && s.structure_type() == StructureType::Spawn
                    && s.store.free_for(ResourceType::Energy) > 0;
                needs.then_some((s.id, s.pos))
            })
        });
        if let Some((spawn_id, spawn_pos)) = spawn_need {
            if ctx.creep_transfer(room_name, creep_id, spawn_id, ResourceType::Energy, None)
                == Err(ErrorCode::NotInRange)
            {
                let _ = ctx.move_towards(room_name, creep_id, creep_pos, spawn_pos, 1);
            }
            return;
        }

        let Some((ctrl_id, ctrl_pos)) = ctx.controller(room_name).map(|c| (c.id, c.pos)) else {
            return;
        };
        if ctx.creep_upgrade_controller(room_name, creep_id, ctrl_id) == Err(ErrorCode::NotInRange)
        {
            let _ = ctx.move_towards(room_name, creep_id, creep_pos, ctrl_pos, 3);
        }
    }
}

impl SdkBot for ColonyBot {
    fn tick(&mut self, ctx: &mut GameCtx<'_>) {
        if self.ticks_run == 0 {
            let saved = ctx.raw_memory();
            if saved.len() == 4 {
                self.ticks_run = u32::from_le_bytes([saved[0], saved[1], saved[2], saved[3]]);
            }
        }
        self.ticks_run += 1;
        let _ = ctx.set_raw_memory(&self.ticks_run.to_le_bytes());

        let room_names = ctx.room_names();
        let Some(&home) = room_names.first() else {
            return;
        };

        if self.ticks_run == 1 {
            ctx.log("colony online");
        }

        self.run_spawn(ctx, home);

        let creeps: Vec<(ObjId, Pos, u32, u32)> = ctx.room(home).map_or_default(|room| {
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
        });

        for (id, pos, carried, free_cap) in creeps {
            self.run_creep(ctx, home, id, pos, carried, free_cap);
        }
    }
}

overtick_sdk::export_bot!(ColonyBot);
