use overtick_types::{
    BodyPartType, Creep, CreepAction, ErrorCode, Intent, ResourceType, SpawnAction, Structure,
    StructureData, StructureType, UserId,
    constants::{MAX_CREEP_SIZE, body_cost},
};

use crate::state::RoomState;

/// Per-tick validation context tracking names already claimed by earlier
/// `spawnCreep` intents in the same tick.
#[derive(Debug, Default)]
pub struct IntentValidationCtx {
    created_names: Vec<(UserId, String)>,
}

impl IntentValidationCtx {
    pub fn record_spawn_name(&mut self, user: UserId, name: &str) {
        self.created_names.push((user, name.to_owned()));
    }

    #[must_use]
    pub fn is_name_taken(&self, room: &RoomState, user: UserId, name: &str) -> bool {
        room.creeps.iter().any(|c| c.owner == user && c.name == name)
            || self.created_names.iter().any(|(u, n)| *u == user && n == name)
    }
}

/// Single source of truth for synchronous intent validation across Native, Wasmtime, and V8.
pub fn validate_intent(
    room: &RoomState,
    time: u32,
    user: UserId,
    intent: &Intent,
    ctx: &IntentValidationCtx,
) -> Result<(), ErrorCode> {
    match intent {
        Intent::Creep { actor, action } => {
            let creep = room.creep(*actor).ok_or(ErrorCode::NotFound)?;
            validate_creep_action(room, time, user, creep, action)
        }
        Intent::Spawn { actor, action } => {
            let spawn = room.structure(*actor).ok_or(ErrorCode::NotFound)?;
            validate_spawn_action(room, user, spawn, action, ctx)
        }
        Intent::SetPublic { actor, .. } => {
            let structure = room.structure(*actor).ok_or(ErrorCode::NotFound)?;
            if structure.owner != Some(user) {
                return Err(ErrorCode::NotOwner);
            }
            if structure.structure_type() != StructureType::Rampart {
                return Err(ErrorCode::InvalidTarget);
            }
            Ok(())
        }
        Intent::Tower { actor, .. } => {
            let tower = room.structure(*actor).ok_or(ErrorCode::NotFound)?;
            if tower.owner != Some(user) {
                return Err(ErrorCode::NotOwner);
            }
            if tower.structure_type() != StructureType::Tower {
                return Err(ErrorCode::InvalidTarget);
            }
            Ok(())
        }
    }
}

fn check_creep_ready(user: UserId, creep: &Creep) -> Result<(), ErrorCode> {
    if creep.owner != user {
        return Err(ErrorCode::NotOwner);
    }
    if creep.spawning {
        return Err(ErrorCode::Busy);
    }
    Ok(())
}

fn check_safe_mode_blocked(room: &RoomState, time: u32, user: UserId) -> Result<(), ErrorCode> {
    if room.safe_mode_owner(time).is_some_and(|owner| owner != user) {
        // Official `@screeps/engine` returns ERR_NO_BODYPART when attacking/healing under enemy safeMode.
        return Err(ErrorCode::NoBodypart);
    }
    Ok(())
}

fn validate_creep_action(
    room: &RoomState,
    time: u32,
    user: UserId,
    creep: &Creep,
    action: &CreepAction,
) -> Result<(), ErrorCode> {
    check_creep_ready(user, creep)?;
    match action {
        CreepAction::Move(_) => validate_move(creep),
        CreepAction::Harvest(target_id) => validate_harvest(room, user, creep, *target_id),
        CreepAction::Attack(target_id) => {
            validate_attack(room, time, user, creep, *target_id, BodyPartType::Attack, 1)
        }
        CreepAction::RangedAttack(target_id) => {
            validate_attack(room, time, user, creep, *target_id, BodyPartType::RangedAttack, 3)
        }
        CreepAction::RangedMassAttack => {
            if creep.active_parts(BodyPartType::RangedAttack) == 0 {
                return Err(ErrorCode::NoBodypart);
            }
            check_safe_mode_blocked(room, time, user)
        }
        CreepAction::Heal(target_id) => validate_heal(room, time, user, creep, *target_id, 1),
        CreepAction::RangedHeal(target_id) => validate_heal(room, time, user, creep, *target_id, 3),
        CreepAction::Drop { resource, amount } => validate_drop(creep, *resource, *amount),
        CreepAction::Suicide | CreepAction::Say { .. } => Ok(()),
        CreepAction::Pickup(_) | CreepAction::Transfer { .. } | CreepAction::Withdraw { .. } => {
            Err(ErrorCode::InvalidArgs)
        }
    }
}

fn validate_move(creep: &Creep) -> Result<(), ErrorCode> {
    if creep.fatigue > 0 {
        return Err(ErrorCode::Tired);
    }
    if creep.active_parts(BodyPartType::Move) == 0 {
        return Err(ErrorCode::NoBodypart);
    }
    Ok(())
}

fn validate_harvest(
    room: &RoomState,
    user: UserId,
    creep: &Creep,
    target_id: overtick_types::ObjId,
) -> Result<(), ErrorCode> {
    if creep.active_parts(BodyPartType::Work) == 0 {
        return Err(ErrorCode::NoBodypart);
    }
    let source = room.source(target_id).ok_or(ErrorCode::InvalidTarget)?;
    if source.energy == 0 {
        return Err(ErrorCode::NotEnough);
    }
    if !creep.pos.is_near_to(source.pos) {
        return Err(ErrorCode::NotInRange);
    }
    if let Some(ctrl) = room.controller() {
        let hostile_owner = ctrl.owner.is_some_and(|o| o != user);
        let hostile_res = matches!(
            ctrl.data,
            StructureData::Controller { reservation: Some(ref r), .. } if r.user != user
        );
        if hostile_owner || hostile_res {
            return Err(ErrorCode::NotOwner);
        }
    }
    Ok(())
}

fn validate_attack(
    room: &RoomState,
    time: u32,
    user: UserId,
    creep: &Creep,
    target_id: overtick_types::ObjId,
    part: BodyPartType,
    range: u8,
) -> Result<(), ErrorCode> {
    if creep.active_parts(part) == 0 {
        return Err(ErrorCode::NoBodypart);
    }
    check_safe_mode_blocked(room, time, user)?;
    let target_pos = if let Some(target_creep) = room.creep(target_id) {
        target_creep.pos
    } else if let Some(target_struct) = room.structure(target_id) {
        target_struct.pos
    } else {
        return Err(ErrorCode::InvalidTarget);
    };
    if !creep.pos.in_range_to(target_pos, range) {
        return Err(ErrorCode::NotInRange);
    }
    Ok(())
}

fn validate_heal(
    room: &RoomState,
    time: u32,
    user: UserId,
    creep: &Creep,
    target_id: overtick_types::ObjId,
    range: u8,
) -> Result<(), ErrorCode> {
    if creep.active_parts(BodyPartType::Heal) == 0 {
        return Err(ErrorCode::NoBodypart);
    }
    let target = room.creep(target_id).ok_or(ErrorCode::InvalidTarget)?;
    // Official engine checks range before safeMode for melee heal, and safeMode before range for rangedHeal.
    if range == 1 {
        if !creep.pos.is_near_to(target.pos) {
            return Err(ErrorCode::NotInRange);
        }
        check_safe_mode_blocked(room, time, user)?;
    } else {
        check_safe_mode_blocked(room, time, user)?;
        if !creep.pos.in_range_to(target.pos, range) {
            return Err(ErrorCode::NotInRange);
        }
    }
    Ok(())
}

fn validate_drop(
    creep: &Creep,
    resource: ResourceType,
    amount: Option<u32>,
) -> Result<(), ErrorCode> {
    let held = creep.store.amount(resource);
    if held == 0 {
        return Err(ErrorCode::NotEnough);
    }
    if let Some(req) = amount
        && req > held
    {
        return Err(ErrorCode::NotEnough);
    }
    Ok(())
}

fn validate_spawn_action(
    room: &RoomState,
    user: UserId,
    spawn: &Structure,
    action: &SpawnAction,
    ctx: &IntentValidationCtx,
) -> Result<(), ErrorCode> {
    let StructureData::Spawn { spawning, .. } = &spawn.data else {
        return Err(ErrorCode::InvalidTarget);
    };
    match action {
        SpawnAction::CancelSpawning => {
            if spawn.owner != Some(user) {
                return Err(ErrorCode::NotOwner);
            }
            if spawning.is_none() {
                return Err(ErrorCode::InvalidTarget);
            }
            Ok(())
        }
        SpawnAction::SpawnCreep { name, body, energy_structures, .. } => validate_spawn_creep(
            room,
            user,
            spawn,
            spawning.is_some(),
            name,
            body,
            energy_structures,
            ctx,
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn validate_spawn_creep(
    room: &RoomState,
    user: UserId,
    spawn: &Structure,
    is_busy: bool,
    name: &str,
    body: &[BodyPartType],
    energy_structures: &[overtick_types::ObjId],
    ctx: &IntentValidationCtx,
) -> Result<(), ErrorCode> {
    if name.is_empty() || name.len() > 100 {
        return Err(ErrorCode::InvalidArgs);
    }
    if ctx.is_name_taken(room, user, name) {
        return Err(ErrorCode::NameExists);
    }
    if spawn.owner != Some(user) {
        return Err(ErrorCode::NotOwner);
    }
    if is_busy {
        return Err(ErrorCode::Busy);
    }
    if spawn.off {
        return Err(ErrorCode::RclNotEnough);
    }
    if body.is_empty() || body.len() > MAX_CREEP_SIZE {
        return Err(ErrorCode::InvalidArgs);
    }
    let available = if energy_structures.is_empty() {
        room.energy_available(user)
    } else {
        energy_structures_available(room, user, energy_structures)
    };
    if available < body_cost(body) {
        return Err(ErrorCode::NotEnough);
    }
    Ok(())
}

fn energy_structures_available(
    room: &RoomState,
    user: UserId,
    ids: &[overtick_types::ObjId],
) -> u32 {
    let mut seen = Vec::with_capacity(ids.len());
    let mut total = 0u32;
    for &id in ids {
        if seen.contains(&id) {
            continue;
        }
        seen.push(id);
        if let Some(s) = room.structure(id)
            && !s.off
            && s.owner == Some(user)
            && matches!(s.structure_type(), StructureType::Spawn | StructureType::Extension)
        {
            total += s.store.amount(ResourceType::Energy);
        }
    }
    total
}
