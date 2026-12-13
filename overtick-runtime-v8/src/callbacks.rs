use std::{collections::BTreeMap, time::Instant};

use overtick_engine::{
    GlobalValidationCtx, IntentValidationCtx, validate_global_intent_snapshot,
    validate_intent_with_network,
};
use overtick_pathfinder::{CostMatrix, Goal, RoomDecision, SearchOpts, WorldPos, search};
use overtick_types::{
    ErrorCode, GlobalIntent, Intent, Pos, ROOM_SIZE, RoomName, Terrain, TickSnapshot, TileTerrain,
    UserId,
    constants::{INTENT_CPU_COST, RAW_MEMORY_MAX_BYTES},
};
use serde::{Deserialize, Serialize};

use crate::config::{ForeignSegment, V8SandboxConfig};

pub(crate) struct ActiveV8Tick {
    pub snapshot: TickSnapshot,
    pub raw_memory: Vec<u8>,
    pub updated_raw_memory: Option<Vec<u8>>,
    pub segments: BTreeMap<u8, String>,
    pub updated_segments: BTreeMap<u8, String>,
    pub active_segments: Option<Vec<u8>>,
    pub foreign_segment: Option<ForeignSegment>,
    pub public_segments: Option<Vec<u8>>,
    pub active_foreign_segment: Option<(String, Option<u8>)>,
    pub terrains: BTreeMap<RoomName, Terrain>,
    pub validation_ctx: IntentValidationCtx,
    pub global_ctx: GlobalValidationCtx,
    pub accepted: BTreeMap<RoomName, Vec<(UserId, Intent)>>,
    pub global_accepted: Vec<(UserId, GlobalIntent)>,
    pub accepted_count: u32,
    pub logs: Vec<String>,
    pub console_results: Vec<String>,
    pub visuals: BTreeMap<String, String>,
    pub map_visual: Option<String>,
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
    bind_fn(scope, global, "__overtick_room_exists", cb_room_exists);
    bind_fn(scope, global, "__overtick_world_size", cb_world_size);
    bind_fn(scope, global, "__overtick_describe_exits", cb_describe_exits);
    bind_fn(scope, global, "__overtick_pathfind", cb_pathfind);
    bind_fn(scope, global, "__overtick_get_raw_memory", cb_get_raw_memory);
    bind_fn(scope, global, "__overtick_set_raw_memory", cb_set_raw_memory);
    bind_fn(scope, global, "__overtick_get_segments", cb_get_segments);
    bind_fn(scope, global, "__overtick_set_active_segments", cb_set_active_segments);
    bind_fn(scope, global, "__overtick_save_segments", cb_save_segments);
    bind_fn(scope, global, "__overtick_get_foreign_segment", cb_get_foreign_segment);
    bind_fn(scope, global, "__overtick_set_public_segments", cb_set_public_segments);
    bind_fn(scope, global, "__overtick_set_active_foreign_segment", cb_set_active_foreign_segment);
    bind_fn(scope, global, "__overtick_cpu_used", cb_cpu_used);
    bind_fn(scope, global, "__overtick_log", cb_log);
    bind_fn(scope, global, "__overtick_console_result", cb_console_result);
    bind_fn(scope, global, "__overtick_save_visuals", cb_save_visuals);
    bind_fn(scope, global, "__overtick_save_map_visual", cb_save_map_visual);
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
    let mut intent_bytes = args.get(1).to_rust_string_lossy(scope).into_bytes();

    let code =
        match (room_str.parse::<RoomName>(), simd_json::from_slice::<Intent>(&mut intent_bytes)) {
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
    let active = slot.active.as_mut().ok_or(ErrorCode::Busy)?;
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
    active.validation_ctx.record_accepted_intent(room, user, &intent);
    active.accepted_count += 1;
    active.accepted.entry(room_name).or_default().push((user, intent));
    Ok(())
}

fn cb_submit_global_intent(
    scope: &mut v8::PinScope<'_, '_>,
    args: v8::FunctionCallbackArguments<'_>,
    mut rv: v8::ReturnValue<'_>,
) {
    let mut intent_bytes = args.get(0).to_rust_string_lossy(scope).into_bytes();
    let code = match simd_json::from_slice::<GlobalIntent>(&mut intent_bytes) {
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
    let active = slot.active.as_mut().ok_or(ErrorCode::Busy)?;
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
    range: f64,
}

#[derive(Deserialize, Default)]
struct JsSearchOpts {
    #[serde(rename = "plainCost")]
    plain_cost: Option<f64>,
    #[serde(rename = "swampCost")]
    swamp_cost: Option<f64>,
    flee: Option<bool>,
    #[serde(rename = "maxOps")]
    max_ops: Option<f64>,
    #[serde(rename = "maxRooms")]
    max_rooms: Option<f64>,
    #[serde(rename = "maxCost")]
    max_cost: Option<f64>,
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
    let mut req_bytes = args.get(0).to_rust_string_lossy(scope).into_bytes();
    let room_cb = v8::Local::<v8::Function>::try_from(args.get(1)).ok();
    let resp = run_pathfind_request(scope, &mut req_bytes, room_cb);
    let json = simd_json::to_string(&resp)
        .unwrap_or_else(|_| r#"{"path":[],"ops":0,"cost":0,"incomplete":true}"#.to_owned());
    if let Some(s) = v8::String::new(scope, &json) {
        rv.set(s.into());
    }
}

fn run_pathfind_request(
    scope: &mut v8::PinScope<'_, '_>,
    req_bytes: &mut [u8],
    room_cb: Option<v8::Local<'_, v8::Function>>,
) -> JsPathResp {
    let empty = JsPathResp { path: Vec::new(), ops: 0, cost: 0, incomplete: true };
    let Ok(req) = simd_json::from_slice::<JsPathReq>(req_bytes) else {
        return empty;
    };
    let Some(origin_pos) = Pos::new(req.origin.x, req.origin.y) else {
        return empty;
    };
    let goals: Vec<Goal> = req
        .goals
        .iter()
        .filter_map(|g| {
            let range = if g.range.is_finite() {
                g.range.clamp(0.0, f64::from(u32::MAX)) as u32
            } else {
                0
            };
            Pos::new(g.x, g.y).map(|pos| Goal { pos: WorldPos::new(g.room, pos), range })
        })
        .collect();
    let defaults = SearchOpts::default();
    let clamp_u8 = |v: Option<f64>, def: u8| -> u8 {
        v.filter(|x| x.is_finite()).map_or(def, |x| x.trunc().clamp(1.0, 254.0) as u8)
    };
    let clamp_u32 = |v: Option<f64>, min: f64, def: u32| -> u32 {
        v.filter(|x| x.is_finite())
            .map_or(def, |x| x.trunc().clamp(min, f64::from(u32::MAX)) as u32)
    };
    let opts = SearchOpts {
        plain_cost: clamp_u8(req.opts.plain_cost, defaults.plain_cost),
        swamp_cost: clamp_u8(req.opts.swamp_cost, defaults.swamp_cost),
        flee: req.opts.flee.unwrap_or(defaults.flee),
        max_ops: clamp_u32(req.opts.max_ops, 1.0, defaults.max_ops),
        max_rooms: req
            .opts
            .max_rooms
            .filter(|x| x.is_finite())
            .map_or(defaults.max_rooms, |x| x.trunc().clamp(1.0, 64.0) as usize),
        max_cost: clamp_u32(req.opts.max_cost, 0.0, defaults.max_cost),
        heuristic_weight: req
            .opts
            .heuristic_weight
            .filter(|x| x.is_finite())
            .map_or(defaults.heuristic_weight, |x| x.clamp(1.0, 9.0)),
    };
    let Some(terrains) = scope
        .get_slot_mut::<V8HostSlot>()
        .and_then(|s| s.active.as_mut())
        .map(|a| std::mem::take(&mut a.terrains))
    else {
        return empty;
    };
    let res =
        search(WorldPos::new(req.origin.room, origin_pos), &goals, &opts, &terrains, |room_name| {
            room_cb.map_or(RoomDecision::Default, |cb| invoke_js_room_cb(scope, cb, room_name))
        });
    if let Some(active) = scope.get_slot_mut::<V8HostSlot>().and_then(|s| s.active.as_mut()) {
        active.terrains = terrains;
    }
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

fn invoke_js_room_cb(
    scope: &v8::PinScope<'_, '_>,
    cb: v8::Local<'_, v8::Function>,
    room_name: RoomName,
) -> RoomDecision {
    let Some(arg) = v8::String::new(scope, &room_name.to_string()) else {
        return RoomDecision::Default;
    };
    let undef = v8::undefined(scope);
    let Some(ret) = cb.call(scope, undef.into(), &[arg.into()]) else {
        return RoomDecision::Default;
    };
    if ret.is_boolean() && !ret.boolean_value(scope) {
        return RoomDecision::Blocked;
    }
    let Ok(obj) = v8::Local::<v8::Object>::try_from(ret) else {
        return RoomDecision::Default;
    };
    let Some(bits_key) = v8::String::new(scope, "_bits") else {
        return RoomDecision::Default;
    };
    let Some(bits_val) = obj.get(scope, bits_key.into()) else {
        return RoomDecision::Default;
    };
    let Ok(arr) = v8::Local::<v8::Uint8Array>::try_from(bits_val) else {
        return RoomDecision::Default;
    };
    let mut raw = [0u8; 2500];
    if arr.byte_length() < 2500 || arr.copy_contents(&mut raw) < 2500 {
        return RoomDecision::Default;
    }
    // Official Screeps CostMatrix stores `_bits` column-major (`x * 50 + y`); transpose to row-major.
    let mut cm = CostMatrix::new();
    for x in 0..50u8 {
        for y in 0..50u8 {
            let cost = raw[usize::from(x) * 50 + usize::from(y)];
            if cost != 0
                && let Some(pos) = Pos::new(x, y)
            {
                cm.set(pos, cost);
            }
        }
    }
    RoomDecision::Matrix(cm)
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
        simd_json::to_string(&exits).ok()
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

fn cb_get_segments(
    scope: &mut v8::PinScope<'_, '_>,
    _args: v8::FunctionCallbackArguments<'_>,
    mut rv: v8::ReturnValue<'_>,
) {
    let json = scope
        .get_slot_mut::<V8HostSlot>()
        .and_then(|s| s.active.as_ref())
        .and_then(|a| simd_json::to_string(&a.segments).ok())
        .unwrap_or_else(|| "{}".to_owned());
    if let Some(s) = v8::String::new(scope, &json) {
        rv.set(s.into());
    }
}

fn cb_set_active_segments(
    scope: &mut v8::PinScope<'_, '_>,
    args: v8::FunctionCallbackArguments<'_>,
    _rv: v8::ReturnValue<'_>,
) {
    let mut raw = args.get(0).to_rust_string_lossy(scope).into_bytes();
    if let Ok(ids) = simd_json::from_slice::<Vec<u8>>(&mut raw)
        && ids.len() <= 10
        && ids.iter().all(|&id| id < 100)
        && let Some(active) = scope.get_slot_mut::<V8HostSlot>().and_then(|s| s.active.as_mut())
    {
        active.active_segments = Some(ids);
    }
}

fn cb_save_segments(
    scope: &mut v8::PinScope<'_, '_>,
    args: v8::FunctionCallbackArguments<'_>,
    _rv: v8::ReturnValue<'_>,
) {
    let mut raw = args.get(0).to_rust_string_lossy(scope).into_bytes();
    if let Ok(map) = simd_json::from_slice::<BTreeMap<u8, String>>(&mut raw)
        && let Some(active) = scope.get_slot_mut::<V8HostSlot>().and_then(|s| s.active.as_mut())
    {
        for (id, val) in map {
            if id < 100 && val.len() <= 100 * 1024 {
                active.updated_segments.insert(id, val);
            }
        }
    }
}

fn cb_get_foreign_segment(
    scope: &mut v8::PinScope<'_, '_>,
    _args: v8::FunctionCallbackArguments<'_>,
    mut rv: v8::ReturnValue<'_>,
) {
    let json = scope
        .get_slot_mut::<V8HostSlot>()
        .and_then(|s| s.active.as_ref())
        .and_then(|a| a.foreign_segment.as_ref())
        .and_then(|f| simd_json::to_string(f).ok())
        .unwrap_or_default();
    if let Some(s) = v8::String::new(scope, &json) {
        rv.set(s.into());
    }
}

fn cb_set_public_segments(
    scope: &mut v8::PinScope<'_, '_>,
    args: v8::FunctionCallbackArguments<'_>,
    _rv: v8::ReturnValue<'_>,
) {
    let mut raw = args.get(0).to_rust_string_lossy(scope).into_bytes();
    if let Ok(ids) = simd_json::from_slice::<Vec<u8>>(&mut raw)
        && ids.len() <= 10
        && ids.iter().all(|&id| id < 100)
        && let Some(active) = scope.get_slot_mut::<V8HostSlot>().and_then(|s| s.active.as_mut())
    {
        active.public_segments = Some(ids);
    }
}

fn cb_set_active_foreign_segment(
    scope: &mut v8::PinScope<'_, '_>,
    args: v8::FunctionCallbackArguments<'_>,
    _rv: v8::ReturnValue<'_>,
) {
    let username = args.get(0).to_rust_string_lossy(scope);
    let id_opt = args.get(1).uint32_value(scope).and_then(|n| (n < 100).then_some(n as u8));
    if let Some(active) = scope.get_slot_mut::<V8HostSlot>().and_then(|s| s.active.as_mut()) {
        active.active_foreign_segment = Some((username, id_opt));
    }
}

fn cb_log(
    scope: &mut v8::PinScope<'_, '_>,
    args: v8::FunctionCallbackArguments<'_>,
    _rv: v8::ReturnValue<'_>,
) {
    push_capped_message(scope, args.get(0).to_rust_string_lossy(scope), false);
}

fn cb_console_result(
    scope: &mut v8::PinScope<'_, '_>,
    args: v8::FunctionCallbackArguments<'_>,
    _rv: v8::ReturnValue<'_>,
) {
    push_capped_message(scope, args.get(0).to_rust_string_lossy(scope), true);
}

fn push_capped_message(scope: &mut v8::PinScope<'_, '_>, msg: String, is_result: bool) {
    let Some(slot) = scope.get_slot_mut::<V8HostSlot>() else {
        return;
    };
    let max_logs = slot.config.max_logs_per_tick;
    let max_bytes = slot.config.max_log_bytes;
    let Some(active) = slot.active.as_mut() else {
        return;
    };
    let dest = if is_result { &mut active.console_results } else { &mut active.logs };
    if dest.len() >= max_logs {
        return;
    }
    let truncated = if msg.len() > max_bytes { msg.chars().take(max_bytes).collect() } else { msg };
    dest.push(truncated);
}

fn cb_room_exists(
    scope: &mut v8::PinScope<'_, '_>,
    args: v8::FunctionCallbackArguments<'_>,
    mut rv: v8::ReturnValue<'_>,
) {
    let exists =
        args.get(0).to_rust_string_lossy(scope).parse::<RoomName>().ok().is_some_and(|rn| {
            scope
                .get_slot::<V8HostSlot>()
                .and_then(|s| s.active.as_ref())
                .is_some_and(|a| a.terrains.contains_key(&rn))
        });
    rv.set_bool(exists);
}

fn cb_world_size(
    scope: &mut v8::PinScope<'_, '_>,
    _args: v8::FunctionCallbackArguments<'_>,
    mut rv: v8::ReturnValue<'_>,
) {
    let size = scope
        .get_slot::<V8HostSlot>()
        .and_then(|s| s.active.as_ref())
        .map_or(0u32, |a| world_grid_size(&a.terrains));
    rv.set_uint32(size);
}

fn world_grid_size(terrains: &BTreeMap<RoomName, Terrain>) -> u32 {
    if terrains.is_empty() {
        return 0;
    }
    let (mut min_x, mut max_x) = (i16::MAX, i16::MIN);
    let (mut min_y, mut max_y) = (i16::MAX, i16::MIN);
    for r in terrains.keys() {
        min_x = min_x.min(r.wx);
        max_x = max_x.max(r.wx);
        min_y = min_y.min(r.wy);
        max_y = max_y.max(r.wy);
    }
    let w = i32::from(max_x) - i32::from(min_x) + 1;
    let h = i32::from(max_y) - i32::from(min_y) + 1;
    u32::try_from(w.max(h)).unwrap_or(0)
}

fn cb_save_visuals(
    scope: &mut v8::PinScope<'_, '_>,
    args: v8::FunctionCallbackArguments<'_>,
    _rv: v8::ReturnValue<'_>,
) {
    let mut raw = args.get(0).to_rust_string_lossy(scope).into_bytes();
    if let Ok(map) = simd_json::from_slice::<BTreeMap<String, String>>(&mut raw)
        && let Some(active) = scope.get_slot_mut::<V8HostSlot>().and_then(|s| s.active.as_mut())
    {
        for (room, payload) in map {
            if payload.len() <= 500 * 1024 {
                active.visuals.insert(room, payload);
            }
        }
    }
}

fn cb_save_map_visual(
    scope: &mut v8::PinScope<'_, '_>,
    args: v8::FunctionCallbackArguments<'_>,
    _rv: v8::ReturnValue<'_>,
) {
    let payload = args.get(0).to_rust_string_lossy(scope);
    if payload.len() <= 1000 * 1024
        && let Some(active) = scope.get_slot_mut::<V8HostSlot>().and_then(|s| s.active.as_mut())
    {
        active.map_visual = Some(payload);
    }
}
