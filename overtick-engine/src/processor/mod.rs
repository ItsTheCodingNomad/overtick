pub(crate) mod combat;
pub(crate) mod harvest;
pub(crate) mod intents;
pub(crate) mod movement;
pub(crate) mod spawn;

use std::collections::BTreeMap;

use overtick_types::{
    BodyPartType, ErrorCode, EventKind, Intent, Pos, ROOM_SIZE, RoomEvent, RoomName, StructureType,
    UserId, constants::creep_life_time,
};
use rayon::prelude::*;

use crate::{
    meter::RuleMod,
    processor::{
        combat::{
            CombatLedger, exec_attack, exec_heal, exec_ranged_attack, exec_ranged_mass_attack,
            kill_creep, settle_creep_vitals, tick_tombstones,
        },
        harvest::{
            create_dropped_resource, exec_drop, exec_harvest, tick_dropped_resources, tick_sources,
        },
        intents::RoomIntentTable,
        movement::{MovementPlanner, execute_creep_move},
        spawn::{exec_spawn_cancel, exec_spawn_create, tick_spawns},
    },
    state::{CreepExit, Outbox, RoomIdGen, RoomState, TickReport, World},
    validate::{IntentValidationCtx, validate_intent},
};

pub(crate) fn step_world(
    world: &mut World,
    intents: &BTreeMap<RoomName, Vec<(UserId, Intent)>>,
    rule_mod: &dyn RuleMod,
) -> TickReport {
    let time = world.time;
    for &room_name in intents.keys() {
        if world.rooms.contains_key(&room_name) {
            world.active_rooms.insert(room_name);
        }
    }

    let active_names: Vec<RoomName> = world.active_rooms.iter().copied().collect();
    let mut work = Vec::with_capacity(active_names.len());
    for name in active_names {
        if let Some(room) = world.rooms.remove(&name) {
            let room_intents = intents.get(&name).cloned().unwrap_or_default();
            work.push((name, room, room_intents));
        }
    }

    // Room Phase: parallel across active rooms, deterministic per room.
    let results: Vec<(RoomName, RoomState, Vec<ErrorCode>, Outbox)> = work
        .into_par_iter()
        .map(|(name, mut room, room_intents)| {
            rule_mod.pre_room_tick(&mut room, time);
            let (codes, outbox) = process_room(&mut room, time, &room_intents);
            rule_mod.post_room_tick(&mut room, time);
            (name, room, codes, outbox)
        })
        .collect();

    // Global Phase: single-threaded sync point, sorted by RoomName for bit-exact determinism.
    let report = install_room_results(world, results);
    world.time = time + 1;
    rule_mod.post_global_tick(world);
    report
}

fn install_room_results(
    world: &mut World,
    results: Vec<(RoomName, RoomState, Vec<ErrorCode>, Outbox)>,
) -> TickReport {
    let mut report = TickReport::default();
    let mut outboxes: Vec<(RoomName, Outbox)> = Vec::with_capacity(results.len());
    for (name, room, codes, outbox) in results {
        world.rooms.insert(name, room);
        if !codes.is_empty() {
            report.codes.insert(name, codes);
        }
        if !outbox.exits.is_empty() {
            outboxes.push((name, outbox));
        }
    }

    outboxes.sort_by_key(|(name, _)| *name);
    for (_, outbox) in outboxes {
        for exit in outbox.exits {
            deliver_exit(world, exit);
        }
    }
    report
}

fn deliver_exit(world: &mut World, exit: CreepExit) {
    if let Some(dest_room) = world.rooms.get_mut(&exit.dest_room) {
        let mut creep = exit.creep;
        creep.pos = exit.dest_pos;
        dest_room.creeps.push(creep);
        world.active_rooms.insert(exit.dest_room);
    }
}

pub fn process_room(
    room: &mut RoomState,
    time: u32,
    intents: &[(UserId, Intent)],
) -> (Vec<ErrorCode>, Outbox) {
    room.events.clear();
    let mut id_gen = RoomIdGen::new(room.name, time);
    let mut ledger = CombatLedger::default();
    ledger.record_start_ttl(room, time);

    // 1. Validate intents against start-of-tick state and collect accepted intents.
    let (codes, table) = collect_intents(room, time, intents);

    // 2. Execute object intents (matches official processor.js order).
    let mut planner = MovementPlanner::default();
    let mut pending_creeps = Vec::new();
    execute_creep_intents(room, &mut id_gen, &mut ledger, &mut planner, time, &table);
    execute_spawn_intents(room, &mut id_gen, &mut pending_creeps, time, &table);

    // 3. Resolve movement graph.
    let safe_mode_owner = room.safe_mode_owner(time);
    planner.resolve(room, safe_mode_owner);

    let energy_available_snapshot: u32 = room
        .structures
        .iter()
        .filter(|s| {
            !s.off && matches!(s.structure_type(), StructureType::Spawn | StructureType::Extension)
        })
        .map(|s| s.store.amount(overtick_types::ResourceType::Energy))
        .sum();

    // 4. Object ticks: dropped energy, sources, creeps (move + cooldown + vitals), spawns, tombstones.
    tick_dropped_resources(room);
    tick_sources(room, time);
    let outbox = tick_creeps(room, &mut id_gen, &planner, &ledger, time);
    tick_spawns(room, &mut id_gen, &planner, &ledger, energy_available_snapshot, time);
    tick_tombstones(room, &mut id_gen, time);

    // 5. Commit newly inserted spawning creeps (matches official bulk.execute).
    room.creeps.extend(pending_creeps);

    (codes, outbox)
}

fn collect_intents(
    room: &RoomState,
    time: u32,
    intents: &[(UserId, Intent)],
) -> (Vec<ErrorCode>, RoomIntentTable) {
    let mut ctx = IntentValidationCtx::default();
    let mut table = RoomIntentTable::default();
    let mut codes = Vec::with_capacity(intents.len());

    for (user, intent) in intents {
        match validate_intent(room, time, *user, intent, &ctx) {
            Ok(()) => {
                codes.push(ErrorCode::Ok);
                match intent {
                    Intent::Creep { actor, action } => table.record_creep(*actor, action),
                    Intent::Spawn { actor, action } => {
                        if let overtick_types::SpawnAction::SpawnCreep { name, .. } = action {
                            ctx.record_spawn_name(*user, name);
                        }
                        table.record_spawn(*actor, action);
                    }
                    Intent::SetPublic { actor, is_public } => {
                        let _ = (actor, is_public);
                    }
                    Intent::Tower { .. } => {}
                }
            }
            Err(code) => codes.push(code),
        }
    }

    (codes, table)
}

fn execute_creep_intents(
    room: &mut RoomState,
    id_gen: &mut RoomIdGen,
    ledger: &mut CombatLedger,
    planner: &mut MovementPlanner,
    time: u32,
    table: &RoomIntentTable,
) {
    for &creep_id in &table.creep_order {
        if let Some(set) = table.creeps.get(&creep_id) {
            execute_single_creep_intents(room, id_gen, ledger, planner, time, creep_id, set);
        }
    }
}

fn execute_single_creep_intents(
    room: &mut RoomState,
    id_gen: &mut RoomIdGen,
    ledger: &mut CombatLedger,
    planner: &mut MovementPlanner,
    time: u32,
    creep_id: overtick_types::ObjId,
    set: &crate::processor::intents::CreepIntentSet,
) {
    if let Some((res, amt)) = set.drop {
        exec_drop(room, id_gen, creep_id, res, amt);
    }
    exec_creep_combat_and_work(room, id_gen, ledger, time, creep_id, set);
    if let Some(dir) = set.mv {
        planner.record_move(room, creep_id, dir);
    }
    exec_creep_misc(room, id_gen, ledger, time, creep_id, set);
}

fn exec_creep_combat_and_work(
    room: &mut RoomState,
    id_gen: &mut RoomIdGen,
    ledger: &mut CombatLedger,
    time: u32,
    creep_id: overtick_types::ObjId,
    set: &crate::processor::intents::CreepIntentSet,
) {
    if let Some(target) = set.heal {
        exec_heal(room, ledger, time, creep_id, target, false);
    }
    if set.allow_ranged_heal()
        && let Some(target) = set.ranged_heal
    {
        exec_heal(room, ledger, time, creep_id, target, true);
    }
    if set.allow_attack()
        && let Some(target) = set.attack
    {
        exec_attack(room, ledger, time, creep_id, target);
    }
    if set.allow_harvest()
        && let Some(target) = set.harvest
    {
        exec_harvest(room, id_gen, creep_id, target);
    }
    if set.allow_ranged_mass_attack() {
        exec_ranged_mass_attack(room, ledger, time, creep_id);
    }
    if set.allow_ranged_attack()
        && let Some(target) = set.ranged_attack
    {
        exec_ranged_attack(room, ledger, time, creep_id, target);
    }
}

fn exec_creep_misc(
    room: &mut RoomState,
    id_gen: &mut RoomIdGen,
    ledger: &CombatLedger,
    time: u32,
    creep_id: overtick_types::ObjId,
    set: &crate::processor::intents::CreepIntentSet,
) {
    if let Some((ref msg, is_public)) = set.say
        && let Some(creep) = room.creep_mut(creep_id)
    {
        creep.say = Some(overtick_types::Say { message: msg.clone(), is_public });
    }
    if set.suicide
        && let Some(idx) = room.creeps.iter().position(|c| c.id == creep_id)
    {
        let creep = room.creeps.remove(idx);
        let ttl = ledger.start_ttl.get(&creep.id).copied().unwrap_or(0);
        kill_creep(room, id_gen, creep, ttl, time);
    }
}

fn execute_spawn_intents(
    room: &mut RoomState,
    id_gen: &mut RoomIdGen,
    pending_creeps: &mut Vec<overtick_types::Creep>,
    time: u32,
    table: &RoomIntentTable,
) {
    for &spawn_id in &table.spawn_order {
        let Some(set) = table.spawns.get(&spawn_id) else {
            continue;
        };
        if let Some(ref action) = set.create_creep {
            exec_spawn_create(room, id_gen, pending_creeps, time, spawn_id, action);
        }
        if set.cancel_spawning {
            exec_spawn_cancel(room, spawn_id);
        }
    }
}

fn tick_creeps(
    room: &mut RoomState,
    id_gen: &mut RoomIdGen,
    planner: &MovementPlanner,
    ledger: &CombatLedger,
    time: u32,
) -> Outbox {
    let mut outbox = Outbox::default();
    let creep_ids: Vec<_> = room.creeps.iter().map(|c| c.id).collect();
    for creep_id in creep_ids {
        tick_single_creep(room, id_gen, planner, ledger, &mut outbox, time, creep_id);
    }
    outbox
}

fn tick_single_creep(
    room: &mut RoomState,
    id_gen: &mut RoomIdGen,
    planner: &MovementPlanner,
    ledger: &CombatLedger,
    outbox: &mut Outbox,
    time: u32,
    creep_id: overtick_types::ObjId,
) {
    let Some(idx) = room.creeps.iter().position(|c| c.id == creep_id) else {
        return;
    };
    if !room.creeps[idx].spawning
        && !tick_active_creep_motion(room, id_gen, planner, ledger, outbox, time, idx)
    {
        return;
    }

    let moves = room.creeps[idx].active_parts(BodyPartType::Move);
    if moves > 0 {
        room.creeps[idx].fatigue = room.creeps[idx].fatigue.saturating_sub(2 * moves);
    }

    let dmg = ledger.damage.get(&creep_id).copied().unwrap_or(0);
    let heal = ledger.heal.get(&creep_id).copied().unwrap_or(0);
    let pos = room.creeps[idx].pos;
    let (died, overflow) = settle_creep_vitals(&mut room.creeps[idx], dmg, heal);
    if died {
        let creep = room.creeps.remove(idx);
        let ttl = ledger.start_ttl.get(&creep.id).copied().unwrap_or(0);
        kill_creep(room, id_gen, creep, ttl, time);
    } else {
        for (res, amt) in overflow {
            create_dropped_resource(room, id_gen, pos, res, amt);
        }
    }
}

/// Returns `false` if the creep exited the room or expired from old age.
fn tick_active_creep_motion(
    room: &mut RoomState,
    id_gen: &mut RoomIdGen,
    planner: &MovementPlanner,
    ledger: &CombatLedger,
    outbox: &mut Outbox,
    time: u32,
    idx: usize,
) -> bool {
    execute_creep_move(room, planner, idx);

    let creep_id = room.creeps[idx].id;
    if let Some((dest_room, dest_pos)) = edge_exit_target(room.name, &room.creeps[idx]) {
        room.events.push(RoomEvent {
            object_id: creep_id,
            kind: EventKind::Exit { room: dest_room, pos: dest_pos },
        });
        let creep = room.creeps.remove(idx);
        outbox.exits.push(CreepExit { creep, dest_room, dest_pos });
        return false;
    }

    if room.creeps[idx].age_time.is_none() {
        let parts: Vec<_> = room.creeps[idx].body.iter().map(|p| p.kind).collect();
        room.creeps[idx].age_time = Some(time + creep_life_time(&parts));
    }
    if let Some(age) = room.creeps[idx].age_time
        && time >= age.saturating_sub(1)
    {
        let creep = room.creeps.remove(idx);
        let ttl = ledger.start_ttl.get(&creep.id).copied().unwrap_or(0);
        kill_creep(room, id_gen, creep, ttl, time);
        return false;
    }
    true
}

fn edge_exit_target(room_name: RoomName, creep: &overtick_types::Creep) -> Option<(RoomName, Pos)> {
    if creep.owner == UserId::INVADER || creep.owner == UserId::SOURCE_KEEPER {
        return None;
    }
    let (x, y) = (creep.pos.x(), creep.pos.y());
    if x == 0 {
        Some((room_name.offset(-1, 0)?, Pos::new(ROOM_SIZE - 1, y)?))
    } else if y == 0 {
        Some((room_name.offset(0, -1)?, Pos::new(x, ROOM_SIZE - 1)?))
    } else if x == ROOM_SIZE - 1 {
        Some((room_name.offset(1, 0)?, Pos::new(0, y)?))
    } else if y == ROOM_SIZE - 1 {
        Some((room_name.offset(0, 1)?, Pos::new(x, 0)?))
    } else {
        None
    }
}
