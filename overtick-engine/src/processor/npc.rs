use std::borrow::Cow;

use overtick_pathfinder::{
    CostMatrix, Goal, RoomDecision, SearchOpts, TerrainProvider, WorldPos, search,
};
use overtick_types::{
    BodyPartType, Creep, CreepAction, Direction, ObjId, Pos, RoomName, StructureData,
    StructureType, Terrain, UserId, constants::ENERGY_REGEN_TIME,
};

use crate::{
    processor::intents::RoomIntentTable,
    state::{RoomIdGen, RoomState},
};

struct SingleRoomTerrain<'a>(&'a RoomState);

impl TerrainProvider for SingleRoomTerrain<'_> {
    fn terrain(&self, room: RoomName) -> Option<Cow<'_, Terrain>> {
        (room == self.0.name).then_some(Cow::Borrowed(&self.0.terrain))
    }
}

#[derive(Clone, Copy)]
struct PathOpts {
    ignore_roads: bool,
    ignore_creeps: bool,
    ignore_fortifications: bool,
    ignore_destructible: bool,
    require_complete: bool,
}

fn is_npc_blocking_structure(s: &overtick_types::Structure, user: UserId, opts: PathOpts) -> bool {
    let stype = s.structure_type();
    if matches!(stype, StructureType::Road | StructureType::Container) {
        return false;
    }
    if opts.ignore_fortifications
        && matches!(stype, StructureType::Rampart | StructureType::ConstructedWall)
    {
        return false;
    }
    if opts.ignore_destructible && s.hits > 0 {
        return false;
    }
    !s.is_walkable_for(user)
}

fn npc_cost_matrix(room: &RoomState, user: UserId, opts: PathOpts) -> CostMatrix {
    let mut cm = CostMatrix::new();
    for s in &room.structures {
        if is_npc_blocking_structure(s, user, opts) {
            cm.set(s.pos, CostMatrix::IMPASSABLE);
        }
    }
    for pos in room
        .sources
        .iter()
        .map(|s| s.pos)
        .chain(room.minerals.iter().map(|m| m.pos))
        .chain(room.deposits.iter().map(|d| d.pos))
    {
        cm.set(pos, CostMatrix::IMPASSABLE);
    }
    if !opts.ignore_creeps {
        for c in &room.creeps {
            cm.set(c.pos, CostMatrix::IMPASSABLE);
        }
        for pc in &room.power_creeps {
            cm.set(pc.pos, CostMatrix::IMPASSABLE);
        }
    }
    if !opts.ignore_roads {
        for s in &room.structures {
            if s.structure_type() == StructureType::Road && cm.get(s.pos) < CostMatrix::IMPASSABLE {
                cm.set(s.pos, 1);
            }
        }
    }
    cm
}

fn step_toward(
    room: &RoomState,
    user: UserId,
    from: Pos,
    goals: &[Goal],
    opts: PathOpts,
) -> Option<(Direction, Pos)> {
    if goals.is_empty() {
        return None;
    }
    let cm = npc_cost_matrix(room, user, opts);
    let (plain_cost, swamp_cost) = if opts.ignore_roads { (1, 5) } else { (2, 10) };
    let search_opts = SearchOpts { plain_cost, swamp_cost, max_rooms: 1, ..SearchOpts::default() };
    let res = search(
        WorldPos::new(room.name, from),
        goals,
        &search_opts,
        &SingleRoomTerrain(room),
        |r| if r == room.name { RoomDecision::Matrix(cm.clone()) } else { RoomDecision::Blocked },
    );
    if opts.require_complete && res.incomplete {
        return None;
    }
    let first = res.path.first()?;
    let dir = from.direction_to(first.pos)?;
    Some((dir, first.pos))
}

fn flee_direction(
    room: &RoomState,
    user: UserId,
    from: Pos,
    threats: &[Pos],
    range: u32,
) -> Option<Direction> {
    let near: Vec<Goal> = threats
        .iter()
        .copied()
        .filter(|&p| u32::from(from.range_to(p)) < range)
        .map(|pos| Goal { pos: WorldPos::new(room.name, pos), range })
        .collect();
    if near.is_empty() {
        return None;
    }
    let cm = npc_cost_matrix(
        room,
        user,
        PathOpts {
            ignore_roads: false,
            ignore_creeps: false,
            ignore_fortifications: false,
            ignore_destructible: false,
            require_complete: false,
        },
    );
    let search_opts = SearchOpts {
        plain_cost: 2,
        swamp_cost: 10,
        flee: true,
        max_rooms: 1,
        ..SearchOpts::default()
    };
    let res = search(
        WorldPos::new(room.name, from),
        &near,
        &search_opts,
        &SingleRoomTerrain(room),
        |r| if r == room.name { RoomDecision::Matrix(cm.clone()) } else { RoomDecision::Blocked },
    );
    let first = res.path.first()?;
    from.direction_to(first.pos)
}

/// Generates official Source Keeper (`UserId::SOURCE_KEEPER`), Invader (`UserId::INVADER`),
/// and Stronghold intents before room intent execution.
pub(crate) fn run_npc_pretick(room: &RoomState, table: &mut RoomIntentTable) {
    let npc_ids: Vec<(ObjId, UserId)> = room
        .creeps
        .iter()
        .filter(|c| {
            !c.spawning
                && c.stronghold_id.is_none()
                && matches!(c.owner, UserId::INVADER | UserId::SOURCE_KEEPER)
        })
        .map(|c| (c.id, c.owner))
        .collect();

    for (id, owner) in npc_ids {
        let Some(creep) = room.creep(id) else {
            continue;
        };
        if owner == UserId::SOURCE_KEEPER {
            run_keeper(room, creep, table);
        } else {
            run_invader(room, creep, table);
        }
    }
    crate::stronghold::run_stronghold_ai(room, table);
}

fn run_keeper(room: &RoomState, creep: &Creep, table: &mut RoomIntentTable) {
    move_keeper_to_guard(room, creep, table);
    engage_keeper_hostiles(room, creep, table);
}

fn move_keeper_to_guard(room: &RoomState, creep: &Creep, table: &mut RoomIntentTable) {
    let Some(target_pos) = find_keeper_resource_pos(room, creep.pos) else {
        return;
    };
    if creep.pos.range_to(target_pos) <= 1 {
        return;
    }
    let goal = Goal { pos: WorldPos::new(room.name, target_pos), range: 1 };
    let opts = PathOpts {
        ignore_roads: false,
        ignore_creeps: false,
        ignore_fortifications: false,
        ignore_destructible: false,
        require_complete: false,
    };
    if let Some((dir, _)) = step_toward(room, creep.owner, creep.pos, &[goal], opts) {
        table.record_creep(creep.owner, creep.id, &CreepAction::Move(dir), false);
    }
}

fn engage_keeper_hostiles(room: &RoomState, creep: &Creep, table: &mut RoomIntentTable) {
    let hostiles: Vec<(ObjId, u32, u8)> = room
        .creeps
        .iter()
        .filter(|o| !matches!(o.owner, UserId::INVADER | UserId::SOURCE_KEEPER))
        .map(|o| (o.id, o.hits, creep.pos.range_to(o.pos)))
        .chain(
            room.power_creeps
                .iter()
                .filter(|o| !matches!(o.owner, UserId::INVADER | UserId::SOURCE_KEEPER))
                .map(|o| (o.id, o.hits, creep.pos.range_to(o.pos))),
        )
        .filter(|&(_, _, dist)| dist <= 3)
        .collect();

    if let Some(&(target, ..)) =
        hostiles.iter().filter(|&&(_, _, d)| d <= 1).min_by_key(|&&(_, h, _)| h)
    {
        table.record_creep(creep.owner, creep.id, &CreepAction::Attack(target), false);
    }
    if hostiles.is_empty() {
        return;
    }
    const MASS_BY_RANGE: [u32; 4] = [10, 10, 4, 1];
    let mass: u32 = hostiles.iter().map(|&(_, _, d)| MASS_BY_RANGE[usize::from(d)]).sum();
    if mass > 13 {
        table.record_creep(creep.owner, creep.id, &CreepAction::RangedMassAttack, false);
    } else if let Some(&(target, ..)) = hostiles.iter().min_by_key(|&&(_, h, _)| h) {
        table.record_creep(creep.owner, creep.id, &CreepAction::RangedAttack(target), false);
    }
}

fn find_keeper_resource_pos(room: &RoomState, from: Pos) -> Option<Pos> {
    room.sources
        .iter()
        .map(|s| s.pos)
        .chain(room.minerals.iter().map(|m| m.pos))
        .filter(|&p| from.range_to(p) <= 5)
        .min_by_key(|&p| from.range_to(p))
}

fn run_invader(room: &RoomState, creep: &Creep, table: &mut RoomIntentTable) {
    let has_heal_part = creep.body.iter().any(|p| p.kind == BodyPartType::Heal);
    if has_heal_part {
        run_invader_healer(room, creep, table);
    } else {
        run_invader_attacker(room, creep, table);
    }
    run_invader_shoot_at_will(room, creep, table);
}

fn invader_hostile_positions(room: &RoomState) -> Vec<Pos> {
    room.creeps
        .iter()
        .filter(|c| !c.spawning && !matches!(c.owner, UserId::INVADER | UserId::SOURCE_KEEPER))
        .map(|c| c.pos)
        .chain(
            room.power_creeps
                .iter()
                .filter(|c| !matches!(c.owner, UserId::INVADER | UserId::SOURCE_KEEPER))
                .map(|c| c.pos),
        )
        .collect()
}

fn run_invader_healer(room: &RoomState, creep: &Creep, table: &mut RoomIntentTable) {
    issue_invader_heal(room, creep, table);
    let hostiles = invader_hostile_positions(room);
    if creep.hits < creep.hits_max / 2 {
        retreat_invader_healer(room, creep, &hostiles, table);
        return;
    }
    advance_invader_healer(room, creep, &hostiles, table);
}

fn issue_invader_heal(room: &RoomState, creep: &Creep, table: &mut RoomIntentTable) {
    let best_heal = room
        .creeps
        .iter()
        .filter(|c| !c.spawning && c.owner == creep.owner && creep.pos.range_to(c.pos) <= 3)
        .max_by_key(|c| c.hits_max.saturating_sub(c.hits));
    if let Some(target) = best_heal {
        let action = if creep.pos.range_to(target.pos) <= 1 {
            CreepAction::Heal(target.id)
        } else {
            CreepAction::RangedHeal(target.id)
        };
        table.record_creep(creep.owner, creep.id, &action, false);
    }
}

fn retreat_invader_healer(
    room: &RoomState,
    creep: &Creep,
    hostiles: &[Pos],
    table: &mut RoomIntentTable,
) {
    if let Some(dir) = flee_direction(room, creep.owner, creep.pos, hostiles, 4) {
        table.record_creep(creep.owner, creep.id, &CreepAction::Move(dir), false);
        return;
    }
    let other_healers = invader_allies(room, creep, |c| c.active_parts(BodyPartType::Heal) > 0);
    move_healer_toward(room, creep, &other_healers, table);
}

fn advance_invader_healer(
    room: &RoomState,
    creep: &Creep,
    hostiles: &[Pos],
    table: &mut RoomIntentTable,
) {
    let injured: Vec<Pos> = room
        .creeps
        .iter()
        .filter(|c| !c.spawning && c.owner == creep.owner && c.hits < c.hits_max)
        .map(|c| c.pos)
        .collect();
    if !injured.is_empty() {
        move_healer_toward(room, creep, &injured, table);
        return;
    }
    if let Some(dir) = flee_direction(room, creep.owner, creep.pos, hostiles, 4) {
        table.record_creep(creep.owner, creep.id, &CreepAction::Move(dir), false);
        return;
    }
    let fighters = invader_allies(room, creep, |c| c.active_parts(BodyPartType::Heal) == 0);
    if fighters.is_empty() {
        table.record_creep(creep.owner, creep.id, &CreepAction::Suicide, false);
        return;
    }
    move_healer_toward(room, creep, &fighters, table);
}

fn invader_allies(room: &RoomState, self_creep: &Creep, pred: impl Fn(&Creep) -> bool) -> Vec<Pos> {
    room.creeps
        .iter()
        .filter(|c| !c.spawning && c.owner == self_creep.owner && c.id != self_creep.id && pred(c))
        .map(|c| c.pos)
        .collect()
}

fn move_healer_toward(
    room: &RoomState,
    creep: &Creep,
    targets: &[Pos],
    table: &mut RoomIntentTable,
) {
    // Official `invaders/healer.js`: at range 1, step into the target's tile so the healer
    // pulls/swaps past its fighter instead of blocking it in a corridor or along a room edge.
    if let Some(&adj) = targets.iter().find(|&&p| p != creep.pos && creep.pos.range_to(p) <= 1)
        && let Some(dir) = creep.pos.direction_to(adj)
    {
        table.record_creep(creep.owner, creep.id, &CreepAction::Move(dir), false);
        return;
    }
    let goals: Vec<Goal> = targets
        .iter()
        .copied()
        .map(|pos| Goal { pos: WorldPos::new(room.name, pos), range: 1 })
        .collect();
    let opts = PathOpts {
        ignore_roads: false,
        ignore_creeps: false,
        ignore_fortifications: false,
        ignore_destructible: false,
        require_complete: false,
    };
    if let Some((dir, _)) = step_toward(room, creep.owner, creep.pos, &goals, opts) {
        table.record_creep(creep.owner, creep.id, &CreepAction::Move(dir), false);
    }
}

fn run_invader_attacker(room: &RoomState, creep: &Creep, table: &mut RoomIntentTable) {
    let have_attack = creep.active_parts(BodyPartType::Attack) > 0;
    let have_ranged = creep.active_parts(BodyPartType::RangedAttack) > 0;
    let hostiles = invader_hostile_positions(room);

    if !have_attack
        && have_ranged
        && let Some(dir) = flee_direction(room, creep.owner, creep.pos, &hostiles, 3)
    {
        table.record_creep(creep.owner, creep.id, &CreepAction::Move(dir), false);
        return;
    }

    // Official `invaders/findAttack.js`: wounded ranged attackers retreat to nearby healers.
    if !have_attack && creep.hits < creep.hits_max / 2 {
        let healers = invader_allies(room, creep, |c| c.active_parts(BodyPartType::Heal) > 0);
        if !healers.is_empty() {
            let goals: Vec<Goal> = healers
                .iter()
                .copied()
                .map(|pos| Goal { pos: WorldPos::new(room.name, pos), range: 1 })
                .collect();
            let opts = PathOpts {
                ignore_roads: true,
                ignore_creeps: false,
                ignore_fortifications: false,
                ignore_destructible: false,
                require_complete: true,
            };
            if let Some((dir, _)) = step_toward(room, creep.owner, creep.pos, &goals, opts) {
                table.record_creep(creep.owner, creep.id, &CreepAction::Move(dir), false);
                return;
            }
        }
    }

    // Official `findAttack.js` line 101 issues `attack(target)` unconditionally even after the
    // Invader's ATTACK parts are destroyed, which still triggers defender melee hit-back.
    melee_nearest_hostile(room, creep, table);

    if hostiles.is_empty() {
        if room.controller().and_then(|c| c.owner).is_some() {
            table.record_creep(creep.owner, creep.id, &CreepAction::Suicide, false);
        }
        return;
    }
    pursue_invader_hostiles(room, creep, &hostiles, have_attack, table);
}

fn melee_nearest_hostile(room: &RoomState, creep: &Creep, table: &mut RoomIntentTable) {
    let near = room
        .creeps
        .iter()
        .filter(|c| {
            !c.spawning
                && !matches!(c.owner, UserId::INVADER | UserId::SOURCE_KEEPER)
                && creep.pos.range_to(c.pos) <= 1
        })
        .map(|c| c.id)
        .chain(
            room.power_creeps
                .iter()
                .filter(|c| {
                    !matches!(c.owner, UserId::INVADER | UserId::SOURCE_KEEPER)
                        && creep.pos.range_to(c.pos) <= 1
                })
                .map(|c| c.id),
        )
        .next();
    if let Some(id) = near {
        table.record_creep(creep.owner, creep.id, &CreepAction::Attack(id), false);
    }
}

fn pursue_invader_hostiles(
    room: &RoomState,
    creep: &Creep,
    hostiles: &[Pos],
    have_attack: bool,
    table: &mut RoomIntentTable,
) {
    let min_dist = hostiles.iter().map(|&p| creep.pos.range_to(p)).min().unwrap_or(u8::MAX);
    if min_dist <= 1 {
        return;
    }
    let goals: Vec<Goal> = hostiles
        .iter()
        .copied()
        .map(|pos| Goal { pos: WorldPos::new(room.name, pos), range: 1 })
        .collect();
    let passes = [
        PathOpts {
            ignore_roads: true,
            ignore_creeps: true,
            ignore_fortifications: false,
            ignore_destructible: false,
            require_complete: true,
        },
        PathOpts {
            ignore_roads: true,
            ignore_creeps: false,
            ignore_fortifications: true,
            ignore_destructible: false,
            require_complete: true,
        },
        PathOpts {
            ignore_roads: true,
            ignore_creeps: false,
            ignore_fortifications: false,
            ignore_destructible: true,
            require_complete: true,
        },
    ];
    for opts in passes {
        if let Some((dir, next_pos)) = step_toward(room, creep.owner, creep.pos, &goals, opts) {
            if have_attack || min_dist > 3 {
                table.record_creep(creep.owner, creep.id, &CreepAction::Move(dir), false);
            }
            attack_blocking_structure(room, creep, next_pos, table);
            return;
        }
    }
    let spawn_goals: Vec<Goal> = room
        .structures
        .iter()
        .filter(|s| s.structure_type() == StructureType::Spawn)
        .map(|s| Goal { pos: WorldPos::new(room.name, s.pos), range: 1 })
        .collect();
    let break_opts = PathOpts {
        ignore_roads: true,
        ignore_creeps: false,
        ignore_fortifications: false,
        ignore_destructible: true,
        require_complete: false,
    };
    if let Some((dir, next_pos)) =
        step_toward(room, creep.owner, creep.pos, &spawn_goals, break_opts)
    {
        table.record_creep(creep.owner, creep.id, &CreepAction::Move(dir), false);
        attack_blocking_structure(room, creep, next_pos, table);
    } else if spawn_goals.is_empty() && room.controller().and_then(|c| c.owner).is_some() {
        table.record_creep(creep.owner, creep.id, &CreepAction::Suicide, false);
    }
}

fn attack_blocking_structure(
    room: &RoomState,
    creep: &Creep,
    next_pos: Pos,
    table: &mut RoomIntentTable,
) {
    let Some(target) = room.structures.iter().find(|s| {
        s.pos == next_pos
            && s.structure_type().is_constructible()
            && s.structure_type() != StructureType::Spawn
    }) else {
        return;
    };
    if creep.active_parts(BodyPartType::RangedAttack) > 0 {
        table.record_creep(creep.owner, creep.id, &CreepAction::RangedAttack(target.id), false);
    }
    if creep.active_parts(BodyPartType::Work) > 0 {
        table.record_creep(creep.owner, creep.id, &CreepAction::Dismantle(target.id), false);
    } else if creep.active_parts(BodyPartType::Attack) > 0 {
        table.record_creep(creep.owner, creep.id, &CreepAction::Attack(target.id), false);
    }
}

fn run_invader_shoot_at_will(room: &RoomState, creep: &Creep, table: &mut RoomIntentTable) {
    if creep.active_parts(BodyPartType::RangedAttack) == 0 {
        return;
    }
    let target = room
        .creeps
        .iter()
        .filter(|c| {
            !c.spawning
                && !matches!(c.owner, UserId::INVADER | UserId::SOURCE_KEEPER)
                && creep.pos.range_to(c.pos) <= 3
        })
        .map(|c| (c.id, c.hits))
        .chain(
            room.power_creeps
                .iter()
                .filter(|c| {
                    !matches!(c.owner, UserId::INVADER | UserId::SOURCE_KEEPER)
                        && creep.pos.range_to(c.pos) <= 3
                })
                .map(|c| (c.id, c.hits)),
        )
        .min_by_key(|&(_, hits)| hits);
    if let Some((tid, _)) = target {
        table.record_creep(creep.owner, creep.id, &CreepAction::RangedAttack(tid), false);
    }
}

/// Official `keeper-lairs/tick.js`: schedules respawn (`+300`) when keeper is missing or damaged,
/// and spawns a fresh 50-part Source Keeper at `time >= next_spawn_time - 1`.
pub(crate) fn tick_keeper_lairs(
    room: &mut RoomState,
    id_gen: &mut RoomIdGen,
    pending_creeps: &mut Vec<Creep>,
    time: u32,
) {
    let lair_indices: Vec<usize> = room
        .structures
        .iter()
        .enumerate()
        .filter(|(_, s)| s.structure_type() == StructureType::KeeperLair)
        .map(|(i, _)| i)
        .collect();

    for idx in lair_indices {
        let lair_id = room.structures[idx].id;
        let lair_pos = room.structures[idx].pos;
        let keeper_name = format!("Keeper{lair_id}");
        let StructureData::KeeperLair { mut next_spawn_time } = room.structures[idx].data else {
            continue;
        };

        if next_spawn_time.is_none() {
            let healthy = room.creeps.iter().any(|c| {
                c.owner == UserId::SOURCE_KEEPER
                    && is_lair_keeper(&c.name, lair_id)
                    && c.hits >= 5000
            });
            if !healthy {
                next_spawn_time = Some(time + ENERGY_REGEN_TIME);
            }
        }

        if let Some(spawn_t) = next_spawn_time
            && time + 1 >= spawn_t
        {
            room.creeps.retain(|c| {
                !(c.owner == UserId::SOURCE_KEEPER && is_lair_keeper(&c.name, lair_id))
            });
            pending_creeps.push(make_source_keeper(id_gen.alloc(), keeper_name, lair_pos));
            next_spawn_time = None;
        }

        room.structures[idx].data = StructureData::KeeperLair { next_spawn_time };
    }
}

fn is_lair_keeper(name: &str, lair_id: ObjId) -> bool {
    name.strip_prefix("Keeper").and_then(|s| s.parse::<ObjId>().ok()) == Some(lair_id)
}

fn make_source_keeper(id: ObjId, name: String, pos: Pos) -> Creep {
    let mut parts = Vec::with_capacity(50);
    parts.extend(std::iter::repeat_n(BodyPartType::Tough, 17));
    parts.extend(std::iter::repeat_n(BodyPartType::Move, 13));
    for _ in 0..10 {
        parts.push(BodyPartType::Attack);
        parts.push(BodyPartType::RangedAttack);
    }
    Creep::new(id, name, UserId::SOURCE_KEEPER, pos, &parts)
}
