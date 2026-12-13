use std::{collections::BTreeMap, time::Instant};

use overtick_engine::{
    GlobalValidationCtx, IntentValidationCtx, validate_global_intent_snapshot,
    validate_intent_with_network,
};
use overtick_pathfinder::{Goal, RoomDecision, SearchOpts, WorldPos, search};
use overtick_types::{
    ErrorCode, GlobalIntent, Intent, Pos, ROOM_SIZE, RoomName, SpawnAction, Terrain, TickSnapshot,
    TileTerrain, UserId,
    constants::{INTENT_CPU_COST, RAW_MEMORY_MAX_BYTES},
};
use serde::{Deserialize, Serialize};

use crate::config::V8SandboxConfig;

pub(crate) struct ActiveV8Tick {
    pub snapshot: TickSnapshot,
    pub raw_memory: Vec<u8>,
    pub updated_raw_memory: Option<Vec<u8>>,
    pub terrains: BTreeMap<RoomName, Terrain>,
    pub validation_ctx: IntentValidationCtx,
    pub global_ctx: GlobalValidationCtx,
    pub accepted: BTreeMap<RoomName, Vec<(UserId, Intent)>>,
    pub global_accepted: Vec<(UserId, GlobalIntent)>,
    pub accepted_count: u32,
    pub logs: Vec<String>,
    pub start: Instant,
}

impl ActiveV8Tick {
    pub(crate) fn cpu_used(&self) -> f64 {
        let compute_ms = self.start.elapsed().as_secs_f64() * 1000.0;
        compute_ms + f64::from(self.accepted_count) * INTENT_CPU_COST
    }
}

pub(crate) struct V8HostSlot {
    pub config: V8SandboxConfig,
    pub active: Option<ActiveV8Tick>,
}

pub(crate) fn install_host_callbacks(
    scope: &mut v8::ContextScope<'_, '_, v8::HandleScope<'_>>,
    global: v8::Local<'_, v8::Object>,
) {
    bind_fn(scope, global, "__overtick_submit_intent", cb_submit_intent);
    bind_fn(scope, global, "__overtick_submit_global_intent", cb_submit_global_intent);
    bind_fn(scope, global, "__overtick_has_terminal_connection", cb_has_terminal_connection);
    bind_fn(scope, global, "__overtick_get_room_terrain", cb_get_room_terrain);
    bind_fn(scope, global, "__overtick_describe_exits", cb_describe_exits);
    bind_fn(scope, global, "__overtick_pathfind", cb_pathfind);
    bind_fn(scope, global, "__overtick_get_raw_memory", cb_get_raw_memory);
    bind_fn(scope, global, "__overtick_set_raw_memory", cb_set_raw_memory);
    bind_fn(scope, global, "__overtick_cpu_used", cb_cpu_used);
    bind_fn(scope, global, "__overtick_log", cb_log);
}

fn bind_fn(
    scope: &mut v8::ContextScope<'_, '_, v8::HandleScope<'_>>,
    global: v8::Local<'_, v8::Object>,
    name: &str,
    callback: impl v8::MapFnTo<v8::FunctionCallback>,
) {
    let Some(key) = v8::String::new(scope, name) else {
        return;
    };
    if let Some(func) = v8::Function::new(scope, callback) {
        let _ = global.set(scope, key.into(), func.into());
    }
}

fn cb_submit_intent(
    scope: &mut v8::PinScope<'_, '_>,
    args: v8::FunctionCallbackArguments<'_>,
    mut rv: v8::ReturnValue<'_>,
) {
    let room_str = args.get(0).to_rust_string_lossy(scope);
    let intent_str = args.get(1).to_rust_string_lossy(scope);

    let code = match (room_str.parse::<RoomName>(), serde_json::from_str::<Intent>(&intent_str)) {
        (Ok(room_name), Ok(intent)) => submit_validated_intent(scope, room_name, intent),
        _ => Err(ErrorCode::InvalidArgs),
    };
    let ret = match code {
        Ok(()) => 0,
        Err(err) => i32::from(err.as_i8()),
    };
    rv.set_int32(ret);
}

fn submit_validated_intent(
    scope: &mut v8::PinScope<'_, '_>,
    room_name: RoomName,
    intent: Intent,
) -> Result<(), ErrorCode> {
    let slot = scope.get_slot_mut::<V8HostSlot>().ok_or(ErrorCode::Busy)?;
    let limit = slot.config.cpu_limit;
    let active = slot.active.as_mut().ok_or(ErrorCode::Busy)?;
    if active.cpu_used() + INTENT_CPU_COST > limit {
        return Err(ErrorCode::Busy);
    }
    let room = active.snapshot.rooms.get(&room_name).ok_or(ErrorCode::NotFound)?;
    let user = active.snapshot.user;
    validate_intent_with_network(
        room,
        active.snapshot.time,
        user,
        &intent,
        &active.validation_ctx,
        active.snapshot.terminal_network.as_ref(),
    )?;
    if let Intent::Spawn { action: SpawnAction::SpawnCreep { ref name, .. }, .. } = intent {
        active.validation_ctx.record_spawn_name(user, name);
    }
    active.accepted_count += 1;
    active.accepted.entry(room_name).or_default().push((user, intent));
    Ok(())
}

fn cb_submit_global_intent(
    scope: &mut v8::PinScope<'_, '_>,
    args: v8::FunctionCallbackArguments<'_>,
    mut rv: v8::ReturnValue<'_>,
) {
    let intent_str = args.get(0).to_rust_string_lossy(scope);
    let code = match serde_json::from_str::<GlobalIntent>(&intent_str) {
        Ok(intent) => submit_validated_global_intent(scope, intent),
        Err(_) => Err(ErrorCode::InvalidArgs),
    };
    let ret = match code {
        Ok(()) => 0,
        Err(err) => i32::from(err.as_i8()),
    };
    rv.set_int32(ret);
}

fn submit_validated_global_intent(
    scope: &mut v8::PinScope<'_, '_>,
    intent: GlobalIntent,
) -> Result<(), ErrorCode> {
    let slot = scope.get_slot_mut::<V8HostSlot>().ok_or(ErrorCode::Busy)?;
    let limit = slot.config.cpu_limit;
    let active = slot.active.as_mut().ok_or(ErrorCode::Busy)?;
    if active.cpu_used() + INTENT_CPU_COST > limit {
        return Err(ErrorCode::Busy);
    }
    validate_global_intent_snapshot(&active.snapshot, &intent, &active.global_ctx)?;
    let user = active.snapshot.user;
    active.global_ctx.record(user, &intent);
    active.accepted_count += 1;
    active.global_accepted.push((user, intent));
    Ok(())
}

fn cb_has_terminal_connection(
    scope: &mut v8::PinScope<'_, '_>,
    args: v8::FunctionCallbackArguments<'_>,
    mut rv: v8::ReturnValue<'_>,
) {
    let r1 = args.get(0).to_rust_string_lossy(scope).parse::<RoomName>();
    let r2 = args.get(1).to_rust_string_lossy(scope).parse::<RoomName>();
    let connected = match (r1, r2, scope.get_slot::<V8HostSlot>().and_then(|s| s.active.as_ref())) {
        (Ok(a), Ok(b), Some(active)) => {
            active.snapshot.terminal_network.as_ref().is_none_or(|net| net.is_connected(a, b))
        }
        _ => false,
    };
    rv.set_bool(connected);
}

#[derive(Deserialize)]
struct JsPos {
    room: RoomName,
    x: u8,
    y: u8,
}

#[derive(Deserialize)]
struct JsGoal {
    room: RoomName,
    x: u8,
    y: u8,
    #[serde(default)]
    range: u32,
}

#[derive(Deserialize, Default)]
struct JsSearchOpts {
    #[serde(rename = "plainCost")]
    plain_cost: Option<u8>,
    #[serde(rename = "swampCost")]
    swamp_cost: Option<u8>,
    flee: Option<bool>,
    #[serde(rename = "maxOps")]
    max_ops: Option<u32>,
    #[serde(rename = "maxRooms")]
    max_rooms: Option<usize>,
    #[serde(rename = "maxCost")]
    max_cost: Option<u32>,
    #[serde(rename = "heuristicWeight")]
    heuristic_weight: Option<f64>,
}

#[derive(Deserialize)]
struct JsPathReq {
    origin: JsPos,
    goals: Vec<JsGoal>,
    #[serde(default)]
    opts: JsSearchOpts,
}

#[derive(Serialize)]
struct JsPathStep {
    room: RoomName,
    x: u8,
    y: u8,
}

#[derive(Serialize)]
struct JsPathResp {
    path: Vec<JsPathStep>,
    ops: u32,
    cost: u32,
    incomplete: bool,
}

fn cb_pathfind(
    scope: &mut v8::PinScope<'_, '_>,
    args: v8::FunctionCallbackArguments<'_>,
    mut rv: v8::ReturnValue<'_>,
) {
    let req_str = args.get(0).to_rust_string_lossy(scope);
    let resp = run_pathfind_request(scope, &req_str);
    let json = serde_json::to_string(&resp)
        .unwrap_or_else(|_| r#"{"path":[],"ops":0,"cost":0,"incomplete":true}"#.to_owned());
    if let Some(s) = v8::String::new(scope, &json) {
        rv.set(s.into());
    }
}

fn run_pathfind_request(scope: &mut v8::PinScope<'_, '_>, req_str: &str) -> JsPathResp {
    let empty = JsPathResp { path: Vec::new(), ops: 0, cost: 0, incomplete: true };
    let Ok(req) = serde_json::from_str::<JsPathReq>(req_str) else {
        return empty;
    };
    let Some(origin_pos) = Pos::new(req.origin.x, req.origin.y) else {
        return empty;
    };
    let goals: Vec<Goal> = req
        .goals
        .iter()
        .filter_map(|g| {
            Pos::new(g.x, g.y).map(|pos| Goal { pos: WorldPos::new(g.room, pos), range: g.range })
        })
        .collect();
    let defaults = SearchOpts::default();
    let opts = SearchOpts {
        plain_cost: req.opts.plain_cost.unwrap_or(defaults.plain_cost),
        swamp_cost: req.opts.swamp_cost.unwrap_or(defaults.swamp_cost),
        flee: req.opts.flee.unwrap_or(defaults.flee),
        max_ops: req.opts.max_ops.unwrap_or(defaults.max_ops),
        max_rooms: req.opts.max_rooms.unwrap_or(defaults.max_rooms),
        max_cost: req.opts.max_cost.unwrap_or(defaults.max_cost),
        heuristic_weight: req.opts.heuristic_weight.unwrap_or(defaults.heuristic_weight),
    };
    let Some(slot) = scope.get_slot_mut::<V8HostSlot>() else {
        return empty;
    };
    let Some(active) = slot.active.as_ref() else {
        return empty;
    };
    let res =
        search(WorldPos::new(req.origin.room, origin_pos), &goals, &opts, &active.terrains, |_| {
            RoomDecision::Default
        });
    JsPathResp {
        path: res
            .path
            .into_iter()
            .map(|wp| JsPathStep { room: wp.room, x: wp.pos.x(), y: wp.pos.y() })
            .collect(),
        ops: res.ops,
        cost: res.cost,
        incomplete: res.incomplete,
    }
}

fn cb_cpu_used(
    scope: &mut v8::PinScope<'_, '_>,
    _args: v8::FunctionCallbackArguments<'_>,
    mut rv: v8::ReturnValue<'_>,
) {
    let used = scope
        .get_slot_mut::<V8HostSlot>()
        .and_then(|s| s.active.as_ref())
        .map_or(0.0, ActiveV8Tick::cpu_used);
    rv.set_double(used);
}

fn cb_get_raw_memory(
    scope: &mut v8::PinScope<'_, '_>,
    _args: v8::FunctionCallbackArguments<'_>,
    mut rv: v8::ReturnValue<'_>,
) {
    let text = scope.get_slot_mut::<V8HostSlot>().and_then(|s| s.active.as_ref()).map_or_else(
        String::new,
        |a| {
            let src = a.updated_raw_memory.as_deref().unwrap_or(&a.raw_memory);
            String::from_utf8_lossy(src).into_owned()
        },
    );
    if let Some(s) = v8::String::new(scope, &text) {
        rv.set(s.into());
    }
}

fn cb_set_raw_memory(
    scope: &mut v8::PinScope<'_, '_>,
    args: v8::FunctionCallbackArguments<'_>,
    mut rv: v8::ReturnValue<'_>,
) {
    let text = args.get(0).to_rust_string_lossy(scope);
    if text.len() > RAW_MEMORY_MAX_BYTES {
        rv.set_int32(i32::from(ErrorCode::InvalidArgs.as_i8()));
        return;
    }
    let code =
        if let Some(active) = scope.get_slot_mut::<V8HostSlot>().and_then(|s| s.active.as_mut()) {
            active.updated_raw_memory = Some(text.into_bytes());
            0
        } else {
            i32::from(ErrorCode::Busy.as_i8())
        };
    rv.set_int32(code);
}

fn cb_get_room_terrain(
    scope: &mut v8::PinScope<'_, '_>,
    args: v8::FunctionCallbackArguments<'_>,
    mut rv: v8::ReturnValue<'_>,
) {
    let room_str = args.get(0).to_rust_string_lossy(scope);
    let encoded = room_str.parse::<RoomName>().ok().and_then(|rname| {
        let slot = scope.get_slot_mut::<V8HostSlot>()?;
        let active = slot.active.as_ref()?;
        let terrain = active.terrains.get(&rname)?;
        Some(terrain.to_screeps_str())
    });
    match encoded.and_then(|s| v8::String::new(scope, &s)) {
        Some(val) => rv.set(val.into()),
        None => rv.set_null(),
    }
}

fn cb_describe_exits(
    scope: &mut v8::PinScope<'_, '_>,
    args: v8::FunctionCallbackArguments<'_>,
    mut rv: v8::ReturnValue<'_>,
) {
    let room_str = args.get(0).to_rust_string_lossy(scope);
    let exits_json = room_str.parse::<RoomName>().ok().and_then(|rname| {
        let slot = scope.get_slot_mut::<V8HostSlot>()?;
        let active = slot.active.as_ref()?;
        let terrain = active.terrains.get(&rname)?;
        let exits = compute_room_exits(rname, terrain, &active.terrains);
        serde_json::to_string(&exits).ok()
    });
    match exits_json.and_then(|s| v8::String::new(scope, &s)) {
        Some(val) => rv.set(val.into()),
        None => rv.set_null(),
    }
}

fn compute_room_exits(
    room: RoomName,
    terrain: &Terrain,
    all: &BTreeMap<RoomName, Terrain>,
) -> BTreeMap<&'static str, String> {
    let mut out = BTreeMap::new();
    let has_open_edge = |fixed: u8, horizontal: bool| {
        (0..ROOM_SIZE).any(|i| {
            let pos = if horizontal { Pos::new(i, fixed) } else { Pos::new(fixed, i) };
            pos.is_some_and(|p| terrain.get(p) != TileTerrain::Wall)
        })
    };
    let candidates = [
        ("1", RoomName::from_coords(room.wx, room.wy - 1), 0, true),
        ("3", RoomName::from_coords(room.wx + 1, room.wy), ROOM_SIZE - 1, false),
        ("5", RoomName::from_coords(room.wx, room.wy + 1), ROOM_SIZE - 1, true),
        ("7", RoomName::from_coords(room.wx - 1, room.wy), 0, false),
    ];
    for (dir_key, neighbor, fixed, horiz) in candidates {
        if all.contains_key(&neighbor) && has_open_edge(fixed, horiz) {
            out.insert(dir_key, neighbor.to_string());
        }
    }
    out
}

fn cb_log(
    scope: &mut v8::PinScope<'_, '_>,
    args: v8::FunctionCallbackArguments<'_>,
    _rv: v8::ReturnValue<'_>,
) {
    let msg = args.get(0).to_rust_string_lossy(scope);
    let Some(slot) = scope.get_slot_mut::<V8HostSlot>() else {
        return;
    };
    let max_logs = slot.config.max_logs_per_tick;
    let max_bytes = slot.config.max_log_bytes;
    let Some(active) = slot.active.as_mut() else {
        return;
    };
    if active.logs.len() >= max_logs {
        return;
    }
    let truncated = if msg.len() > max_bytes { msg.chars().take(max_bytes).collect() } else { msg };
    active.logs.push(truncated);
}
