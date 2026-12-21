use overtick_types::{
    ControllerAction, CreepAction, ErrorCode, FlagAction, GlobalIntent, Intent, IntentRefusal,
    LabAction, MarketAction, PowerCreepAction, PowerCreepGlobalAction, RoomAction, SpawnAction,
    TowerAction,
};
use smallvec::SmallVec;

use crate::{
    TickBatch, WireError,
    codec::{Reader, Writer},
};

pub fn encode_batch_decisions(w: &mut Writer<'_>, batch: &TickBatch) {
    encode_intents_only(w, batch);
    encode_segment_controls(w, batch);
}

fn encode_intents_only(w: &mut Writer<'_>, batch: &TickBatch) {
    w.u32(batch.intents.len() as u32);
    w.u32(batch.global_intents.len() as u32);
    for (room, intent) in &batch.intents {
        w.room_name(*room);
        encode_intent(w, intent);
    }
    for g in &batch.global_intents {
        encode_global_intent(w, g);
    }
}

fn encode_segment_controls(w: &mut Writer<'_>, batch: &TickBatch) {
    w.opt(batch.active_segments.as_ref(), |w, ids| w.bytes(ids));
    w.opt(batch.public_segments.as_ref(), |w, ids| w.bytes(ids));
    w.opt(batch.default_public_segment.as_ref(), |w, &id| {
        w.opt(id.as_ref(), |w, &v| w.u8(v));
    });
    w.opt(batch.active_foreign_segment.as_ref(), |w, (u, id)| {
        w.str(u);
        w.opt(id.as_ref(), |w, &v| w.u8(v));
    });
}

/// Both intent counts lead, so a host can size the refusal buffer before applying any intent.
pub fn encode_tick_batch(w: &mut Writer<'_>, batch: &TickBatch) {
    encode_intents_only(w, batch);
    w.opt(batch.updated_raw_memory.as_ref(), |w, b| w.bytes(b));
    w.u32(batch.updated_segments.len() as u32);
    for (id, data) in &batch.updated_segments {
        w.u8(*id);
        w.str(data);
    }
    encode_segment_controls(w, batch);
    w.u32(batch.visuals.len() as u32);
    for (room, data) in &batch.visuals {
        w.str(room);
        w.str(data);
    }
    w.opt_str(batch.map_visual.as_deref());
    w.u32(batch.logs.len() as u32);
    for msg in &batch.logs {
        w.str(msg);
    }
}

pub fn decode_tick_batch(bytes: &[u8]) -> Result<TickBatch, WireError> {
    let mut r = Reader::new(bytes);
    let room_count = r.u32()? as usize;
    let global_count = r.u32()? as usize;
    let intents = r.vec_of(room_count, |r| Ok((r.room_name()?, decode_intent(r)?)))?;
    let global_intents = r.vec_of(global_count, decode_global_intent)?;
    let updated_raw_memory = r.opt(|r| Ok(r.bytes()?.to_vec()))?;
    let updated_segments = r.vec(|r| Ok((r.u8()?, r.string()?)))?;
    let active_segments = r.opt(|r| Ok(r.bytes()?.to_vec()))?;
    let public_segments = r.opt(|r| Ok(r.bytes()?.to_vec()))?;
    let default_public_segment = r.opt(|r| r.opt(Reader::u8))?;
    let active_foreign_segment = r.opt(|r| Ok((r.string()?, r.opt(Reader::u8)?)))?;
    let visuals = r.vec(|r| Ok((r.string()?, r.string()?)))?;
    let map_visual = r.opt(Reader::string)?;
    let logs = r.vec(Reader::string)?;
    Ok(TickBatch {
        intents,
        global_intents,
        updated_raw_memory,
        updated_segments,
        active_segments,
        public_segments,
        default_public_segment,
        active_foreign_segment,
        visuals,
        map_visual,
        logs,
    })
}

pub fn encode_refusals(w: &mut Writer<'_>, refusals: &[IntentRefusal]) {
    w.u32(refusals.len() as u32);
    for r in refusals {
        w.u32(r.index);
        w.i8(r.code.as_i8());
    }
}

pub fn decode_refusals(bytes: &[u8]) -> Result<Vec<IntentRefusal>, WireError> {
    let mut r = Reader::new(bytes);
    r.vec(|r| {
        let index = r.u32()?;
        let raw = r.i8()?;
        let Some(code) = ErrorCode::from_i8(raw).filter(|&c| c != ErrorCode::Ok) else {
            return Err(WireError::InvalidTag("refusal_error_code", u32::from(raw as u8)));
        };
        Ok(IntentRefusal { index, code })
    })
}

pub fn encode_intent(w: &mut Writer<'_>, intent: &Intent) {
    match intent {
        Intent::Creep { actor, action } => {
            w.u8(0);
            w.obj_id(*actor);
            encode_creep_action(w, action);
        }
        Intent::Spawn { actor, action } => {
            w.u8(1);
            w.obj_id(*actor);
            encode_spawn_action(w, action);
        }
        Intent::Tower { actor, action } => {
            w.u8(2);
            w.obj_id(*actor);
            encode_tower_action(w, action);
        }
        Intent::Lab { actor, action } => {
            w.u8(3);
            w.obj_id(*actor);
            encode_lab_action(w, action);
        }
        Intent::Controller { actor, action } => {
            w.u8(4);
            w.obj_id(*actor);
            w.u8(u8::from(matches!(action, ControllerAction::ActivateSafeMode)));
        }
        Intent::LinkTransfer { actor, target, amount } => {
            w.u8(5);
            w.obj_id(*actor);
            w.obj_id(*target);
            w.opt_u32(*amount);
        }
        _ => encode_intent_extra(w, intent),
    }
}

fn encode_intent_extra(w: &mut Writer<'_>, intent: &Intent) {
    match intent {
        Intent::TerminalSend { actor, resource, amount, target_room, description } => {
            w.u8(6);
            w.obj_id(*actor);
            w.resource(*resource);
            w.u32(*amount);
            w.room_name(*target_room);
            w.opt_str(description.as_deref());
        }
        Intent::ObserveRoom { actor, target_room } => {
            w.u8(7);
            w.obj_id(*actor);
            w.room_name(*target_room);
        }
        Intent::ProcessPower { actor } => {
            w.u8(8);
            w.obj_id(*actor);
        }
        Intent::LaunchNuke { actor, target_room, target_pos } => {
            w.u8(9);
            w.obj_id(*actor);
            w.room_name(*target_room);
            w.pos(*target_pos);
        }
        Intent::FactoryProduce { actor, resource } => {
            w.u8(10);
            w.obj_id(*actor);
            w.resource(*resource);
        }
        Intent::SetPublic { actor, is_public } => {
            w.u8(11);
            w.obj_id(*actor);
            w.bool(*is_public);
        }
        Intent::PowerCreep { actor, action } => {
            w.u8(12);
            w.obj_id(*actor);
            encode_pc_action(w, action);
        }
        Intent::Room(action) => {
            w.u8(13);
            encode_room_action(w, action);
        }
        Intent::Creep { .. }
        | Intent::Spawn { .. }
        | Intent::Tower { .. }
        | Intent::Lab { .. }
        | Intent::Controller { .. }
        | Intent::LinkTransfer { .. } => {}
    }
}

pub fn decode_intent(r: &mut Reader<'_>) -> Result<Intent, WireError> {
    let tag = r.u8()?;
    if tag <= 6 { decode_intent_low(r, tag) } else { decode_intent_high(r, tag) }
}

fn decode_intent_low(r: &mut Reader<'_>, tag: u8) -> Result<Intent, WireError> {
    Ok(match tag {
        0 => Intent::Creep { actor: r.obj_id()?, action: decode_creep_action(r)? },
        1 => Intent::Spawn { actor: r.obj_id()?, action: decode_spawn_action(r)? },
        2 => Intent::Tower { actor: r.obj_id()?, action: decode_tower_action(r)? },
        3 => Intent::Lab { actor: r.obj_id()?, action: decode_lab_action(r)? },
        4 => {
            let actor = r.obj_id()?;
            let action = match r.u8()? {
                0 => ControllerAction::Unclaim,
                1 => ControllerAction::ActivateSafeMode,
                v => return Err(WireError::InvalidTag("controller_action", u32::from(v))),
            };
            Intent::Controller { actor, action }
        }
        5 => Intent::LinkTransfer { actor: r.obj_id()?, target: r.obj_id()?, amount: r.opt_u32()? },
        6 => Intent::TerminalSend {
            actor: r.obj_id()?,
            resource: r.resource()?,
            amount: r.u32()?,
            target_room: r.room_name()?,
            description: r.opt_smol_str()?,
        },
        _ => return Err(WireError::InvalidTag("intent", u32::from(tag))),
    })
}

fn decode_intent_high(r: &mut Reader<'_>, tag: u8) -> Result<Intent, WireError> {
    Ok(match tag {
        7 => Intent::ObserveRoom { actor: r.obj_id()?, target_room: r.room_name()? },
        8 => Intent::ProcessPower { actor: r.obj_id()? },
        9 => Intent::LaunchNuke {
            actor: r.obj_id()?,
            target_room: r.room_name()?,
            target_pos: r.pos()?,
        },
        10 => Intent::FactoryProduce { actor: r.obj_id()?, resource: r.resource()? },
        11 => Intent::SetPublic { actor: r.obj_id()?, is_public: r.bool()? },
        12 => Intent::PowerCreep { actor: r.obj_id()?, action: decode_pc_action(r)? },
        13 => Intent::Room(decode_room_action(r)?),
        _ => return Err(WireError::InvalidTag("intent", u32::from(tag))),
    })
}

fn encode_creep_action(w: &mut Writer<'_>, act: &CreepAction) {
    match act {
        CreepAction::Move(d) => {
            w.u8(0);
            w.u8(d.as_u8());
        }
        CreepAction::MoveToCreep(t) => encode_id_act(w, 1, *t),
        CreepAction::Pull(t) => encode_id_act(w, 2, *t),
        CreepAction::Harvest(t) => encode_id_act(w, 3, *t),
        CreepAction::Attack(t) => encode_id_act(w, 4, *t),
        CreepAction::RangedAttack(t) => encode_id_act(w, 5, *t),
        CreepAction::RangedMassAttack => w.u8(6),
        CreepAction::Heal(t) => encode_id_act(w, 7, *t),
        CreepAction::RangedHeal(t) => encode_id_act(w, 8, *t),
        CreepAction::Build(t) => encode_id_act(w, 9, *t),
        _ => encode_creep_action_mid(w, act),
    }
}

fn encode_creep_action_mid(w: &mut Writer<'_>, act: &CreepAction) {
    match act {
        CreepAction::Repair(t) => encode_id_act(w, 10, *t),
        CreepAction::Dismantle(t) => encode_id_act(w, 11, *t),
        CreepAction::UpgradeController(t) => encode_id_act(w, 12, *t),
        CreepAction::ClaimController(t) => encode_id_act(w, 13, *t),
        CreepAction::ReserveController(t) => encode_id_act(w, 14, *t),
        CreepAction::AttackController(t) => encode_id_act(w, 15, *t),
        CreepAction::GenerateSafeMode(t) => encode_id_act(w, 16, *t),
        CreepAction::SignController { target, text } => {
            w.u8(17);
            w.obj_id(*target);
            w.str(text);
        }
        CreepAction::Drop { resource, amount } => {
            w.u8(18);
            w.resource(*resource);
            w.opt_u32(*amount);
        }
        _ => encode_creep_action_tail(w, act),
    }
}

fn encode_creep_action_tail(w: &mut Writer<'_>, act: &CreepAction) {
    match act {
        CreepAction::Pickup(t) => encode_id_act(w, 19, *t),
        CreepAction::Transfer { target, resource, amount } => {
            w.u8(20);
            w.obj_id(*target);
            w.resource(*resource);
            w.opt_u32(*amount);
        }
        CreepAction::Withdraw { target, resource, amount } => {
            w.u8(21);
            w.obj_id(*target);
            w.resource(*resource);
            w.opt_u32(*amount);
        }
        CreepAction::Say { message, is_public } => {
            w.u8(22);
            w.str(message);
            w.bool(*is_public);
        }
        CreepAction::Suicide => w.u8(23),
        CreepAction::Move(_)
        | CreepAction::MoveToCreep(_)
        | CreepAction::Harvest(_)
        | CreepAction::Build(_)
        | CreepAction::Repair(_)
        | CreepAction::Dismantle(_)
        | CreepAction::Attack(_)
        | CreepAction::RangedAttack(_)
        | CreepAction::RangedMassAttack
        | CreepAction::Heal(_)
        | CreepAction::RangedHeal(_)
        | CreepAction::UpgradeController(_)
        | CreepAction::ClaimController(_)
        | CreepAction::ReserveController(_)
        | CreepAction::AttackController(_)
        | CreepAction::SignController { .. }
        | CreepAction::GenerateSafeMode(_)
        | CreepAction::Pull(_)
        | CreepAction::Drop { .. } => {}
    }
}

fn encode_id_act(w: &mut Writer<'_>, tag: u8, id: overtick_types::ObjId) {
    w.u8(tag);
    w.obj_id(id);
}

fn decode_creep_action(r: &mut Reader<'_>) -> Result<CreepAction, WireError> {
    let tag = r.u8()?;
    if tag < 10 {
        decode_creep_action_low(r, tag)
    } else if tag < 19 {
        decode_creep_action_mid(r, tag)
    } else {
        decode_creep_action_tail(r, tag)
    }
}

fn decode_creep_action_low(r: &mut Reader<'_>, tag: u8) -> Result<CreepAction, WireError> {
    Ok(match tag {
        0 => CreepAction::Move(r.direction()?),
        1 => CreepAction::MoveToCreep(r.obj_id()?),
        2 => CreepAction::Pull(r.obj_id()?),
        3 => CreepAction::Harvest(r.obj_id()?),
        4 => CreepAction::Attack(r.obj_id()?),
        5 => CreepAction::RangedAttack(r.obj_id()?),
        6 => CreepAction::RangedMassAttack,
        7 => CreepAction::Heal(r.obj_id()?),
        8 => CreepAction::RangedHeal(r.obj_id()?),
        9 => CreepAction::Build(r.obj_id()?),
        _ => return Err(WireError::InvalidTag("creep_action", u32::from(tag))),
    })
}

fn decode_creep_action_mid(r: &mut Reader<'_>, tag: u8) -> Result<CreepAction, WireError> {
    Ok(match tag {
        10 => CreepAction::Repair(r.obj_id()?),
        11 => CreepAction::Dismantle(r.obj_id()?),
        12 => CreepAction::UpgradeController(r.obj_id()?),
        13 => CreepAction::ClaimController(r.obj_id()?),
        14 => CreepAction::ReserveController(r.obj_id()?),
        15 => CreepAction::AttackController(r.obj_id()?),
        16 => CreepAction::GenerateSafeMode(r.obj_id()?),
        17 => CreepAction::SignController { target: r.obj_id()?, text: r.smol_str()? },
        18 => CreepAction::Drop { resource: r.resource()?, amount: r.opt_u32()? },
        _ => return Err(WireError::InvalidTag("creep_action", u32::from(tag))),
    })
}

fn decode_creep_action_tail(r: &mut Reader<'_>, tag: u8) -> Result<CreepAction, WireError> {
    Ok(match tag {
        19 => CreepAction::Pickup(r.obj_id()?),
        20 => CreepAction::Transfer {
            target: r.obj_id()?,
            resource: r.resource()?,
            amount: r.opt_u32()?,
        },
        21 => CreepAction::Withdraw {
            target: r.obj_id()?,
            resource: r.resource()?,
            amount: r.opt_u32()?,
        },
        22 => CreepAction::Say { message: r.smol_str()?, is_public: r.bool()? },
        23 => CreepAction::Suicide,
        _ => return Err(WireError::InvalidTag("creep_action", u32::from(tag))),
    })
}

fn encode_spawn_action(w: &mut Writer<'_>, act: &SpawnAction) {
    match act {
        SpawnAction::SpawnCreep { name, body, directions, energy_structures } => {
            w.u8(0);
            w.str(name);
            w.u32(body.len() as u32);
            for &p in body {
                w.u8(p.as_u8());
            }
            w.opt(directions.as_ref(), |w, ds| {
                w.u8(ds.len() as u8);
                for &d in ds {
                    w.u8(d.as_u8());
                }
            });
            w.opt(energy_structures.as_ref(), |w, es| {
                w.u32(es.len() as u32);
                for &id in es {
                    w.obj_id(id);
                }
            });
        }
        SpawnAction::RenewCreep(t) => encode_id_act(w, 1, *t),
        SpawnAction::RecycleCreep(t) => encode_id_act(w, 2, *t),
        SpawnAction::CancelSpawning => w.u8(3),
        SpawnAction::SetDirections(ds) => {
            w.u8(4);
            w.u8(ds.len() as u8);
            for &d in ds {
                w.u8(d.as_u8());
            }
        }
    }
}

fn decode_spawn_action(r: &mut Reader<'_>) -> Result<SpawnAction, WireError> {
    Ok(match r.u8()? {
        0 => {
            let name = r.smol_str()?;
            let body = r.vec(Reader::body_part)?;
            let directions = r.opt(decode_dirs)?;
            let energy_structures = r.opt(|r| r.vec(Reader::obj_id))?;
            SpawnAction::SpawnCreep { name, body, directions, energy_structures }
        }
        1 => SpawnAction::RenewCreep(r.obj_id()?),
        2 => SpawnAction::RecycleCreep(r.obj_id()?),
        3 => SpawnAction::CancelSpawning,
        4 => SpawnAction::SetDirections(decode_dirs(r)?),
        v => return Err(WireError::InvalidTag("spawn_action", u32::from(v))),
    })
}

fn decode_dirs(r: &mut Reader<'_>) -> Result<SmallVec<[overtick_types::Direction; 8]>, WireError> {
    let n = r.u8()? as usize;
    let mut out = SmallVec::with_capacity(n.min(8));
    for _ in 0..n {
        out.push(r.direction()?);
    }
    Ok(out)
}

fn encode_tower_action(w: &mut Writer<'_>, act: &TowerAction) {
    match *act {
        TowerAction::Attack(t) => encode_id_act(w, 0, t),
        TowerAction::Heal(t) => encode_id_act(w, 1, t),
        TowerAction::Repair(t) => encode_id_act(w, 2, t),
    }
}

fn decode_tower_action(r: &mut Reader<'_>) -> Result<TowerAction, WireError> {
    Ok(match r.u8()? {
        0 => TowerAction::Attack(r.obj_id()?),
        1 => TowerAction::Heal(r.obj_id()?),
        2 => TowerAction::Repair(r.obj_id()?),
        v => return Err(WireError::InvalidTag("tower_action", u32::from(v))),
    })
}

fn encode_lab_action(w: &mut Writer<'_>, act: &LabAction) {
    match *act {
        LabAction::RunReaction { lab1, lab2 } => {
            w.u8(0);
            w.obj_id(lab1);
            w.obj_id(lab2);
        }
        LabAction::ReverseReaction { lab1, lab2 } => {
            w.u8(1);
            w.obj_id(lab1);
            w.obj_id(lab2);
        }
        LabAction::BoostCreep { target, body_parts_count } => {
            w.u8(2);
            w.obj_id(target);
            w.opt(body_parts_count.as_ref(), |w, &c| w.i8(c));
        }
        LabAction::UnboostCreep(t) => encode_id_act(w, 3, t),
    }
}

fn decode_lab_action(r: &mut Reader<'_>) -> Result<LabAction, WireError> {
    Ok(match r.u8()? {
        0 => LabAction::RunReaction { lab1: r.obj_id()?, lab2: r.obj_id()? },
        1 => LabAction::ReverseReaction { lab1: r.obj_id()?, lab2: r.obj_id()? },
        2 => LabAction::BoostCreep { target: r.obj_id()?, body_parts_count: r.opt(Reader::i8)? },
        3 => LabAction::UnboostCreep(r.obj_id()?),
        v => return Err(WireError::InvalidTag("lab_action", u32::from(v))),
    })
}

fn encode_room_action(w: &mut Writer<'_>, act: &RoomAction) {
    match act {
        RoomAction::CreateConstructionSite { pos, structure_type, name } => {
            w.u8(0);
            w.pos(*pos);
            w.u8(structure_type.as_u8());
            w.opt_str(name.as_deref());
        }
        RoomAction::RemoveConstructionSite(id) => encode_id_act(w, 1, *id),
        RoomAction::DestroyStructure(id) => encode_id_act(w, 2, *id),
    }
}

fn decode_room_action(r: &mut Reader<'_>) -> Result<RoomAction, WireError> {
    Ok(match r.u8()? {
        0 => RoomAction::CreateConstructionSite {
            pos: r.pos()?,
            structure_type: r.structure_type()?,
            name: r.opt_smol_str()?,
        },
        1 => RoomAction::RemoveConstructionSite(r.obj_id()?),
        2 => RoomAction::DestroyStructure(r.obj_id()?),
        v => return Err(WireError::InvalidTag("room_action", u32::from(v))),
    })
}

fn encode_pc_action(w: &mut Writer<'_>, act: &PowerCreepAction) {
    match act {
        PowerCreepAction::Move(d) => {
            w.u8(0);
            w.u8(d.as_u8());
        }
        PowerCreepAction::MoveToCreep(t) => encode_id_act(w, 1, *t),
        PowerCreepAction::UsePower { power, target } => {
            w.u8(2);
            w.u16(*power as u16);
            w.opt_obj_id(*target);
        }
        PowerCreepAction::EnableRoom(t) => encode_id_act(w, 3, *t),
        PowerCreepAction::Renew(t) => encode_id_act(w, 4, *t),
        PowerCreepAction::Transfer { target, resource, amount } => {
            w.u8(5);
            w.obj_id(*target);
            w.resource(*resource);
            w.opt_u32(*amount);
        }
        PowerCreepAction::Withdraw { target, resource, amount } => {
            w.u8(6);
            w.obj_id(*target);
            w.resource(*resource);
            w.opt_u32(*amount);
        }
        PowerCreepAction::Pickup(t) => encode_id_act(w, 7, *t),
        PowerCreepAction::Drop { resource, amount } => {
            w.u8(8);
            w.resource(*resource);
            w.opt_u32(*amount);
        }
        PowerCreepAction::Say { message, is_public } => {
            w.u8(9);
            w.str(message);
            w.bool(*is_public);
        }
    }
}

fn decode_pc_action(r: &mut Reader<'_>) -> Result<PowerCreepAction, WireError> {
    Ok(match r.u8()? {
        0 => PowerCreepAction::Move(r.direction()?),
        1 => PowerCreepAction::MoveToCreep(r.obj_id()?),
        2 => PowerCreepAction::UsePower { power: r.power_id()?, target: r.opt_obj_id()? },
        3 => PowerCreepAction::EnableRoom(r.obj_id()?),
        4 => PowerCreepAction::Renew(r.obj_id()?),
        5 => PowerCreepAction::Transfer {
            target: r.obj_id()?,
            resource: r.resource()?,
            amount: r.opt_u32()?,
        },
        6 => PowerCreepAction::Withdraw {
            target: r.obj_id()?,
            resource: r.resource()?,
            amount: r.opt_u32()?,
        },
        7 => PowerCreepAction::Pickup(r.obj_id()?),
        8 => PowerCreepAction::Drop { resource: r.resource()?, amount: r.opt_u32()? },
        9 => PowerCreepAction::Say { message: r.smol_str()?, is_public: r.bool()? },
        v => return Err(WireError::InvalidTag("pc_action", u32::from(v))),
    })
}

pub fn encode_global_intent(w: &mut Writer<'_>, intent: &GlobalIntent) {
    match intent {
        GlobalIntent::Market(a) => {
            w.u8(0);
            encode_market_action(w, a);
        }
        GlobalIntent::PowerCreep(a) => {
            w.u8(1);
            encode_pc_global_action(w, a);
        }
        GlobalIntent::Flag(a) => {
            w.u8(2);
            encode_flag_action(w, a);
        }
    }
}

pub fn decode_global_intent(r: &mut Reader<'_>) -> Result<GlobalIntent, WireError> {
    Ok(match r.u8()? {
        0 => GlobalIntent::Market(decode_market_action(r)?),
        1 => GlobalIntent::PowerCreep(decode_pc_global_action(r)?),
        2 => GlobalIntent::Flag(decode_flag_action(r)?),
        v => return Err(WireError::InvalidTag("global_intent", u32::from(v))),
    })
}

fn encode_market_action(w: &mut Writer<'_>, act: &MarketAction) {
    match *act {
        MarketAction::CreateOrder {
            order_type,
            resource_type,
            price_milli,
            total_amount,
            room_name,
        } => {
            w.u8(0);
            w.order_type(order_type);
            w.resource(resource_type);
            w.u64(price_milli);
            w.u32(total_amount);
            w.opt_room(room_name);
        }
        MarketAction::CancelOrder(id) => encode_id_act(w, 1, id),
        MarketAction::ChangeOrderPrice { order_id, new_price_milli } => {
            w.u8(2);
            w.obj_id(order_id);
            w.u64(new_price_milli);
        }
        MarketAction::ExtendOrder { order_id, add_amount } => {
            w.u8(3);
            w.obj_id(order_id);
            w.u32(add_amount);
        }
        MarketAction::Deal { order_id, amount, target_room } => {
            w.u8(4);
            w.obj_id(order_id);
            w.u32(amount);
            w.opt_room(target_room);
        }
    }
}

fn decode_market_action(r: &mut Reader<'_>) -> Result<MarketAction, WireError> {
    Ok(match r.u8()? {
        0 => MarketAction::CreateOrder {
            order_type: r.order_type()?,
            resource_type: r.resource()?,
            price_milli: r.u64()?,
            total_amount: r.u32()?,
            room_name: r.opt_room()?,
        },
        1 => MarketAction::CancelOrder(r.obj_id()?),
        2 => MarketAction::ChangeOrderPrice { order_id: r.obj_id()?, new_price_milli: r.u64()? },
        3 => MarketAction::ExtendOrder { order_id: r.obj_id()?, add_amount: r.u32()? },
        4 => MarketAction::Deal {
            order_id: r.obj_id()?,
            amount: r.u32()?,
            target_room: r.opt_room()?,
        },
        v => return Err(WireError::InvalidTag("market_action", u32::from(v))),
    })
}

fn encode_pc_global_action(w: &mut Writer<'_>, act: &PowerCreepGlobalAction) {
    match act {
        PowerCreepGlobalAction::Create { name, .. } => {
            w.u8(0);
            w.str(name);
            w.u8(0);
        }
        PowerCreepGlobalAction::Upgrade { id, power } => {
            w.u8(1);
            w.obj_id(*id);
            w.u16(*power as u16);
        }
        PowerCreepGlobalAction::Spawn { name, power_spawn_id, room } => {
            w.u8(2);
            w.str(name);
            w.obj_id(*power_spawn_id);
            w.room_name(*room);
        }
        PowerCreepGlobalAction::Suicide(id) => encode_id_act(w, 3, *id),
        PowerCreepGlobalAction::Delete { id } => encode_id_act(w, 4, *id),
        PowerCreepGlobalAction::CancelDelete { id } => encode_id_act(w, 5, *id),
        PowerCreepGlobalAction::Rename { id, name } => {
            w.u8(6);
            w.obj_id(*id);
            w.str(name);
        }
    }
}

fn decode_pc_global_action(r: &mut Reader<'_>) -> Result<PowerCreepGlobalAction, WireError> {
    Ok(match r.u8()? {
        0 => PowerCreepGlobalAction::Create { name: r.smol_str()?, class: r.power_class()? },
        1 => PowerCreepGlobalAction::Upgrade { id: r.obj_id()?, power: r.power_id()? },
        2 => PowerCreepGlobalAction::Spawn {
            name: r.smol_str()?,
            power_spawn_id: r.obj_id()?,
            room: r.room_name()?,
        },
        3 => PowerCreepGlobalAction::Suicide(r.obj_id()?),
        4 => PowerCreepGlobalAction::Delete { id: r.obj_id()? },
        5 => PowerCreepGlobalAction::CancelDelete { id: r.obj_id()? },
        6 => PowerCreepGlobalAction::Rename { id: r.obj_id()?, name: r.smol_str()? },
        v => return Err(WireError::InvalidTag("pc_global_action", u32::from(v))),
    })
}

fn encode_flag_action(w: &mut Writer<'_>, act: &FlagAction) {
    match act {
        FlagAction::Create { room, pos, name, color, secondary_color } => {
            w.u8(0);
            w.room_name(*room);
            w.pos(*pos);
            w.opt_str(name.as_deref());
            w.u8(color.as_u8());
            w.u8(secondary_color.as_u8());
        }
        FlagAction::Remove { name } => {
            w.u8(1);
            w.str(name);
        }
        FlagAction::SetPosition { name, room, pos } => {
            w.u8(2);
            w.str(name);
            w.room_name(*room);
            w.pos(*pos);
        }
        FlagAction::SetColor { name, color, secondary_color } => {
            w.u8(3);
            w.str(name);
            w.u8(color.as_u8());
            w.u8(secondary_color.as_u8());
        }
    }
}

fn decode_flag_action(r: &mut Reader<'_>) -> Result<FlagAction, WireError> {
    Ok(match r.u8()? {
        0 => FlagAction::Create {
            room: r.room_name()?,
            pos: r.pos()?,
            name: r.opt_smol_str()?,
            color: r.color()?,
            secondary_color: r.color()?,
        },
        1 => FlagAction::Remove { name: r.smol_str()? },
        2 => FlagAction::SetPosition { name: r.smol_str()?, room: r.room_name()?, pos: r.pos()? },
        3 => FlagAction::SetColor {
            name: r.smol_str()?,
            color: r.color()?,
            secondary_color: r.color()?,
        },
        v => return Err(WireError::InvalidTag("flag_action", u32::from(v))),
    })
}
