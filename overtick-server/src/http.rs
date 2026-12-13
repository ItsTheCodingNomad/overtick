use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::{
    Router,
    body::Bytes,
    extract::{FromRequest, Query, Request, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use cyper_axum::ws::{Message, WebSocket, WebSocketUpgrade};
use futures_channel::mpsc;
use futures_util::{FutureExt as _, StreamExt as _};
use overtick_types::{Pos, RoomName, RoomStatusKind, StructureData, StructureType, UserId};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use simd_json::{OwnedValue as Value, json, owned::Object as Map, prelude::*};

use crate::{
    diff::format_user_id,
    gzip::{decode_gz_base64, encode_gz_base64},
    runtime::ServerState,
};

struct Json<T>(T);

impl<T: Serialize> IntoResponse for Json<T> {
    fn into_response(self) -> Response {
        match simd_json::to_vec(&self.0) {
            Ok(bytes) => ([(header::CONTENT_TYPE, "application/json")], bytes).into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        }
    }
}

impl<S, T> FromRequest<S> for Json<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = (StatusCode, String);

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let mut bytes = Bytes::from_request(req, state)
            .await
            .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?
            .to_vec();
        simd_json::from_slice(&mut bytes)
            .map(Self)
            .map_err(|e| (StatusCode::BAD_REQUEST, format!("invalid JSON body: {e}")))
    }
}

/// Builds the official Screeps-compatible HTTP + WebSocket/SockJS `axum::Router`.
pub fn build_router(state: ServerState) -> Router {
    Router::new()
        .route("/api/version", get(api_version))
        .route("/api/game/time", get(api_game_time))
        .route("/api/game/world-size", get(api_world_size))
        .route("/api/game/room-terrain", get(api_room_terrain))
        .route("/api/game/room-objects", get(api_room_objects))
        .route("/api/game/room-status", get(api_room_status))
        .route("/api/game/room-overview", get(api_room_overview))
        .route("/api/game/map-stats", post(api_map_stats))
        .route("/api/game/place-spawn", post(api_place_spawn))
        .route("/api/game/market/orders", get(api_market_orders))
        .route("/api/game/market/orders-index", get(api_market_orders_index))
        .route("/api/game/market/my-orders", get(api_market_my_orders))
        .route("/api/register/submit", post(api_auth_submit))
        .route("/api/auth/signin", post(api_auth_submit))
        .route("/api/auth/me", get(api_auth_me))
        .route("/api/user/rooms", get(api_user_rooms))
        .route("/api/user/world-status", get(api_world_status))
        .route("/api/user/world-start-room", get(api_world_start_room))
        .route("/api/user/respawn", post(api_user_respawn))
        .route("/api/user/branches", get(api_user_branches))
        .route("/api/user/clone-branch", post(api_clone_branch))
        .route("/api/user/delete-branch", post(api_delete_branch))
        .route("/api/user/set-active-branch", post(api_set_active_branch))
        .route("/api/user/memory", get(api_get_memory).post(api_set_memory))
        .route("/api/user/memory-segment", get(api_get_memory_segment).post(api_set_memory_segment))
        .route("/api/user/code", get(api_get_user_code).post(api_user_code))
        .route("/api/user/console", get(api_user_console).post(api_post_console))
        .route("/api/season12/scoreboard", get(api_season12_scoreboard))
        .route("/socket/info", get(sockjs_info))
        .route("/socket/websocket", get(ws_raw))
        .route("/socket/{server_id}/{session_id}/websocket", get(ws_sockjs))
        .with_state(state)
}

async fn api_version(State(state): State<ServerState>) -> Json<Value> {
    Json(json!({
        "ok": 1,
        "protocol": 14,
        "useNativeAuth": false,
        "users": state.world_clone().users.len(),
        "serverData": {
            "welcomeText": state.config().welcome_text,
            "customObjectTypes": {},
            "historyChunkSize": 20,
            "socketUpdateThrottle": 200,
        }
    }))
}

async fn api_game_time(State(state): State<ServerState>) -> Json<Value> {
    Json(json!({ "ok": 1, "time": state.time() }))
}

async fn api_world_size(State(state): State<ServerState>) -> Json<Value> {
    let world = state.world_clone();
    let bounds = world.rooms.keys().fold(None, |acc: Option<(i32, i32, i32, i32)>, r| {
        let (x, y) = (i32::from(r.wx), i32::from(r.wy));
        Some(match acc {
            None => (x, x, y, y),
            Some((mnx, mxx, mny, mxy)) => (mnx.min(x), mxx.max(x), mny.min(y), mxy.max(y)),
        })
    });
    let (width, height) =
        bounds.map_or((0, 0), |(mnx, mxx, mny, mxy)| (mxx - mnx + 1, mxy - mny + 1));
    Json(json!({ "ok": 1, "width": width, "height": height }))
}

#[derive(Deserialize)]
struct RoomQuery {
    room: String,
}

#[derive(Deserialize)]
struct RoomTerrainQuery {
    room: String,
    encoded: Option<String>,
}

async fn api_room_terrain(
    State(state): State<ServerState>,
    Query(q): Query<RoomTerrainQuery>,
) -> impl IntoResponse {
    let Ok(name) = q.room.parse::<RoomName>() else {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "invalid room" })));
    };
    let Some(terrain) = state.room_terrain_encoded(name) else {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "room not found" })));
    };
    let want_encoded =
        q.encoded.as_deref().is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
    if want_encoded {
        return (
            StatusCode::OK,
            Json(
                json!({ "ok": 1, "terrain": [{ "room": q.room, "terrain": terrain, "type": "terrain" }] }),
            ),
        );
    }
    let decoded = decode_room_terrain(&q.room, &terrain);
    (StatusCode::OK, Json(json!({ "ok": 1, "terrain": decoded })))
}

fn decode_room_terrain(room: &str, encoded: &str) -> Vec<Value> {
    let mut out = Vec::new();
    for (idx, b) in encoded.bytes().enumerate() {
        let kind = match b {
            b'1' | b'3' => "wall",
            b'2' => "swamp",
            _ => continue,
        };
        out.push(json!({ "room": room, "x": idx % 50, "y": idx / 50, "type": kind }));
    }
    out
}

async fn api_room_objects(
    State(state): State<ServerState>,
    Query(q): Query<RoomQuery>,
) -> impl IntoResponse {
    let Ok(name) = q.room.parse::<RoomName>() else {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "invalid room" })));
    };
    match state.room_objects_and_users(name) {
        Some((objects, users)) => {
            (StatusCode::OK, Json(json!({ "ok": 1, "objects": objects, "users": users })))
        }
        None => (StatusCode::NOT_FOUND, Json(json!({ "error": "room not found" }))),
    }
}

#[derive(Deserialize)]
struct AuthRequest {
    username: Option<String>,
    email: Option<String>,
}

async fn api_auth_submit(
    State(state): State<ServerState>,
    Json(req): Json<AuthRequest>,
) -> impl IntoResponse {
    let name = req.username.or(req.email).unwrap_or_default();
    match state.register_or_signin(&name) {
        Ok((uid, token)) => {
            (StatusCode::OK, Json(json!({ "ok": 1, "_id": format_user_id(uid), "token": token })))
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))),
    }
}

fn extract_auth_user(state: &ServerState, headers: &HeaderMap) -> Option<UserId> {
    let token = headers.get("x-token").and_then(|v| v.to_str().ok())?;
    state.authenticate(token)
}

async fn api_auth_me(State(state): State<ServerState>, headers: HeaderMap) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    let world = state.world_clone();
    let Some(user) = world.users.get(&uid) else {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "user not found" })));
    };
    (
        StatusCode::OK,
        Json(json!({
            "ok": 1,
            "_id": format_user_id(uid),
            "username": user.username,
            "gcl": user.gcl,
            "power": user.power,
            "cpu": state.config().sandbox.cpu_limit,
        })),
    )
}

#[derive(Deserialize)]
struct JsCodeUpload {
    branch: Option<String>,
    modules: std::collections::BTreeMap<String, overtick_runtime_v8::JsModule>,
}

#[derive(Deserialize)]
struct CodeQuery {
    branch: Option<String>,
}

async fn api_get_user_code(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Query(q): Query<CodeQuery>,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    let (branch, modules) = state.user_js_branch_modules(uid, q.branch.as_deref());
    (StatusCode::OK, Json(json!({ "ok": 1, "branch": branch, "modules": modules })))
}

async fn api_user_branches(
    State(state): State<ServerState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    let (active, names) = state.user_branches_info(uid);
    let list: Vec<Value> = names
        .into_iter()
        .map(|b| json!({ "branch": b, "activeWorld": b == active, "activeSim": false }))
        .collect();
    (StatusCode::OK, Json(json!({ "ok": 1, "list": list })))
}

#[derive(Deserialize)]
struct CloneBranchRequest {
    branch: Option<String>,
    #[serde(rename = "newName")]
    new_name: String,
    #[serde(rename = "defaultModules")]
    default_modules: Option<std::collections::BTreeMap<String, overtick_runtime_v8::JsModule>>,
}

async fn api_clone_branch(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Json(req): Json<CloneBranchRequest>,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    match state.clone_user_branch(uid, req.branch.as_deref(), &req.new_name, req.default_modules) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": 1 }))),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))),
    }
}

#[derive(Deserialize)]
struct BranchNameRequest {
    branch: String,
}

async fn api_delete_branch(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Json(req): Json<BranchNameRequest>,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    match state.delete_user_branch(uid, &req.branch) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": 1 }))),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))),
    }
}

async fn api_set_active_branch(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Json(req): Json<BranchNameRequest>,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    match state.set_active_branch(uid, &req.branch) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": 1 }))),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))),
    }
}

async fn api_user_respawn(
    State(state): State<ServerState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    match state.respawn_user(uid) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": 1 }))),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))),
    }
}

async fn api_user_code(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    let result = if body.starts_with(b"\0asm") {
        state.upload_user_wasm(uid, &body).map_err(|e| e.to_string())
    } else {
        let mut raw = body.to_vec();
        simd_json::from_slice::<JsCodeUpload>(&mut raw)
            .map_err(|e| format!("expected raw .wasm or JSON {{ modules }}: {e}"))
            .and_then(|req| match req.branch.as_deref() {
                Some(b) => {
                    state.upload_user_js_branch(uid, b, &req.modules).map_err(|e| e.to_string())
                }
                None => state.upload_user_js_bundle(uid, &req.modules).map_err(|e| e.to_string()),
            })
    };
    match result {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": 1, "timestamp": state.time() }))),
        Err(msg) => (StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))),
    }
}

async fn api_user_console(
    State(state): State<ServerState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    (StatusCode::OK, Json(json!({ "ok": 1, "log": state.recent_logs(uid) })))
}

#[derive(Deserialize)]
struct ConsoleRequest {
    expression: String,
}

async fn api_post_console(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Json(req): Json<ConsoleRequest>,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    state.queue_console(uid, req.expression);
    (StatusCode::OK, Json(json!({ "ok": 1 })))
}

async fn api_room_status(
    State(state): State<ServerState>,
    Query(q): Query<RoomQuery>,
) -> impl IntoResponse {
    let Ok(name) = q.room.parse::<RoomName>() else {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "invalid room" })));
    };
    let world = state.world_clone();
    if !world.rooms.contains_key(&name) {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "room not found" })));
    }
    let info = world.room_status_of(name);
    let mut room_obj = json!({
        "_id": q.room,
        "status": info.status.screeps_name(),
    });
    if let Some(end) = info.end_time {
        let _ = room_obj.insert("timestamp", end);
    }
    (StatusCode::OK, Json(json!({ "ok": 1, "room": room_obj })))
}

async fn api_season12_scoreboard(State(state): State<ServerState>) -> Json<Value> {
    let world = state.world_clone();
    let mut rows: Vec<(u64, String, String)> = world
        .season12_scores
        .iter()
        .map(|(&uid, &score)| {
            let username =
                world.users.get(&uid).map_or_else(|| uid.0.to_string(), |u| u.username.to_string());
            (score, uid.0.to_string(), username)
        })
        .collect();
    rows.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let list: Vec<Value> = rows
        .into_iter()
        .map(
            |(score, user, username)| json!({ "user": user, "username": username, "score": score }),
        )
        .collect();
    Json(json!({ "ok": 1, "scoreboard": list }))
}

async fn api_room_overview(
    State(state): State<ServerState>,
    Query(q): Query<RoomQuery>,
) -> impl IntoResponse {
    let Ok(name) = q.room.parse::<RoomName>() else {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "invalid room" })));
    };
    let world = state.world_clone();
    let Some(room) = world.rooms.get(&name) else {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "room not found" })));
    };
    let owner = room.controller().and_then(|c| c.owner).and_then(|uid| {
        world.users.get(&uid).map(|u| json!({ "_id": format_user_id(uid), "username": u.username }))
    });
    (StatusCode::OK, Json(json!({ "ok": 1, "owner": owner, "stats": {} })))
}

#[derive(Deserialize)]
struct MapStatsRequest {
    rooms: Vec<String>,
}

async fn api_map_stats(
    State(state): State<ServerState>,
    Json(req): Json<MapStatsRequest>,
) -> Json<Value> {
    let world = state.world_clone();
    let mut rooms_out = Map::new();
    let mut users_out = Map::new();
    for rstr in req.rooms {
        if let Ok(rname) = rstr.parse::<RoomName>()
            && let Some(room) = world.rooms.get(&rname)
        {
            let info = build_map_stat_entry(&world, rname, room, &mut users_out);
            rooms_out.insert(rstr, info);
        }
    }
    Json(json!({ "ok": 1, "rooms": rooms_out, "users": users_out }))
}

fn build_map_stat_entry(
    world: &overtick_engine::World,
    rname: RoomName,
    room: &overtick_types::RoomState,
    users_out: &mut Map,
) -> Value {
    let status_info = world.room_status_of(rname);
    let mut info = json!({ "status": status_info.status.screeps_name() });
    if let Some(end) = status_info.end_time {
        match status_info.status {
            RoomStatusKind::Novice => {
                let _ = info.insert("novice", end);
            }
            RoomStatusKind::Respawn => {
                let _ = info.insert("respawn", end);
            }
            _ => {}
        }
    }
    if let Some(ctrl) = room.controller() {
        attach_map_stat_controller(&mut info, world, ctrl, users_out);
    }
    info
}

fn attach_map_stat_controller(
    info: &mut Value,
    world: &overtick_engine::World,
    ctrl: &overtick_types::Structure,
    users_out: &mut Map,
) {
    let StructureData::Controller { level, ref sign, .. } = ctrl.data else {
        return;
    };
    if let Some(uid) = ctrl.owner {
        let _ = info.insert("own", json!({ "user": format_user_id(uid), "level": level }));
        if let Some(u) = world.users.get(&uid) {
            let key = format_user_id(uid);
            users_out.insert(key.clone(), json!({ "_id": key, "username": u.username }));
        }
    }
    if let Some(sg) = sign {
        let _ = info.insert(
            "sign",
            json!({ "user": format_user_id(sg.user), "text": sg.text, "time": sg.time }),
        );
    }
}

#[derive(Deserialize)]
struct PlaceSpawnRequest {
    room: String,
    name: String,
    x: u8,
    y: u8,
}

async fn api_place_spawn(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Json(req): Json<PlaceSpawnRequest>,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    let (Ok(room), Some(pos)) = (req.room.parse::<RoomName>(), Pos::new(req.x, req.y)) else {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "invalid room or position" })));
    };
    match state.place_spawn(uid, room, pos, &req.name) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": 1 }))),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))),
    }
}

async fn api_world_status(
    State(state): State<ServerState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    let world = state.world_clone();
    let has_any_object = world.rooms.values().any(|r| {
        r.creeps.iter().any(|c| c.owner == uid)
            || r.power_creeps.iter().any(|p| p.owner == uid)
            || r.sites.iter().any(|s| s.owner == uid)
            || r.structures.iter().any(|s| s.owner == Some(uid))
    });
    let has_active_spawn = world.rooms.values().any(|r| {
        r.controller().is_some_and(|c| c.owner == Some(uid))
            && r.structures
                .iter()
                .any(|s| s.owner == Some(uid) && s.structure_type() == StructureType::Spawn)
    });
    let status = if !has_any_object {
        "empty"
    } else if has_active_spawn {
        "normal"
    } else {
        "lost"
    };
    (StatusCode::OK, Json(json!({ "ok": 1, "status": status })))
}

async fn api_world_start_room(
    State(state): State<ServerState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if extract_auth_user(&state, &headers).is_none() {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    }
    let world = state.world_clone();
    let room = world
        .rooms
        .values()
        .find(|r| r.controller().is_some_and(|c| c.owner.is_none()))
        .map(|r| r.name.to_string());
    match room {
        Some(name) => (StatusCode::OK, Json(json!({ "ok": 1, "room": [name] }))),
        None => (StatusCode::NOT_FOUND, Json(json!({ "error": "no claimable room available" }))),
    }
}

#[derive(Deserialize)]
struct MemoryQuery {
    path: Option<String>,
    raw: Option<String>,
}

async fn api_get_memory(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Query(q): Query<MemoryQuery>,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    let raw = state.raw_memory(uid);
    let payload: Vec<u8> = if let Some(path) = q.path.as_deref().filter(|p| !p.is_empty()) {
        let mut buf = raw;
        simd_json::to_owned_value(&mut buf)
            .ok()
            .and_then(|v| crate::hub::resolve_json_path(&v, path).cloned())
            .map_or_default(|v| v.encode().into_bytes())
    } else {
        raw
    };
    let data = if q.raw.as_deref() == Some("1") {
        String::from_utf8_lossy(&payload).into_owned()
    } else {
        encode_gz_base64(&payload)
    };
    (StatusCode::OK, Json(json!({ "ok": 1, "data": data })))
}

#[derive(Deserialize)]
struct SetMemoryRequest {
    path: Option<String>,
    value: Value,
}

async fn api_set_memory(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Json(req): Json<SetMemoryRequest>,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    let bytes = if let Some(path) = req.path.as_deref().filter(|p| !p.is_empty()) {
        let mut buf = state.raw_memory(uid);
        let mut root = simd_json::to_owned_value(&mut buf).unwrap_or_else(|_| Value::object());
        if !root.is_object() {
            root = Value::object();
        }
        set_json_path(&mut root, path, req.value);
        root.encode().into_bytes()
    } else {
        match req.value {
            Value::String(s) if s.starts_with("gz:") => match decode_gz_base64(&s) {
                Some(raw) => raw,
                None => {
                    return (
                        StatusCode::BAD_REQUEST,
                        Json(json!({ "error": "invalid gz payload" })),
                    );
                }
            },
            Value::String(s) => s.into_bytes(),
            other => other.encode().into_bytes(),
        }
    };
    match state.set_raw_memory(uid, bytes) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": 1 }))),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))),
    }
}

fn set_json_path(root: &mut Value, path: &str, val: Value) {
    let segs: Vec<&str> = path.split('.').filter(|s| !s.is_empty()).collect();
    if segs.is_empty() {
        return;
    }
    let mut cur = root;
    for &seg in &segs[..segs.len() - 1] {
        if !cur.get(seg).is_some_and(Value::is_object) {
            let _ = cur.insert(seg, Value::object());
        }
        let Some(next) = cur.get_mut(seg) else {
            return;
        };
        cur = next;
    }
    let _ = cur.insert(segs[segs.len() - 1], val);
}

#[derive(Deserialize)]
struct MarketQuery {
    #[serde(rename = "resourceType")]
    resource_type: Option<String>,
}

fn order_to_json(o: &overtick_types::MarketOrder) -> Value {
    json!({
        "_id": o.id.to_string(),
        "created": o.created,
        "active": o.active,
        "type": o.order_type,
        "resourceType": o.resource_type,
        "roomName": o.room_name.to_string(),
        "amount": o.amount,
        "remainingAmount": o.remaining_amount,
        "totalAmount": o.total_amount,
        "price": (o.price_milli as f64) / 1000.0,
    })
}

async fn api_market_orders(
    State(state): State<ServerState>,
    Query(q): Query<MarketQuery>,
) -> Json<Value> {
    let world = state.world_clone();
    let list: Vec<Value> = world
        .orders
        .values()
        .filter(|o| {
            o.active
                && q.resource_type.as_deref().is_none_or(|rt| {
                    simd_json::serde::to_owned_value(o.resource_type)
                        .ok()
                        .and_then(|v| v.as_str().map(str::to_owned))
                        .as_deref()
                        == Some(rt)
                })
        })
        .map(order_to_json)
        .collect();
    Json(json!({ "ok": 1, "list": list }))
}

#[derive(Deserialize)]
struct UserRoomsQuery {
    id: String,
}

async fn api_user_rooms(
    State(state): State<ServerState>,
    Query(q): Query<UserRoomsQuery>,
) -> Json<Value> {
    let world = state.world_clone();
    let uid = q.id.strip_prefix('u').and_then(|s| s.parse::<u64>().ok()).map(UserId);
    let mut owned = Vec::new();
    let mut reserved = Vec::new();
    if let Some(target_uid) = uid {
        for (&rname, room) in &world.rooms {
            let Some(ctrl) = room.controller() else {
                continue;
            };
            if ctrl.owner == Some(target_uid) {
                owned.push(rname.to_string());
            } else if let StructureData::Controller { reservation: Some(ref res), .. } = ctrl.data
                && res.user == target_uid
            {
                reserved.push(rname.to_string());
            }
        }
    }
    Json(json!({
        "ok": 1,
        "shards": { "shard0": owned },
        "reservations": { "shard0": reserved },
    }))
}

#[derive(Deserialize)]
struct SegmentQuery {
    segment: u8,
}

async fn api_get_memory_segment(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Query(q): Query<SegmentQuery>,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    if q.segment >= 100 {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "invalid segment" })));
    }
    let data = state.get_user_segment(uid, q.segment);
    (StatusCode::OK, Json(json!({ "ok": 1, "data": data })))
}

#[derive(Deserialize)]
struct SetSegmentRequest {
    segment: u8,
    data: String,
}

async fn api_set_memory_segment(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Json(req): Json<SetSegmentRequest>,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    match state.set_user_segment(uid, req.segment, req.data) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": 1 }))),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))),
    }
}

async fn api_market_orders_index(State(state): State<ServerState>) -> Json<Value> {
    let world = state.world_clone();
    let mut counts: std::collections::BTreeMap<String, (u32, u32)> =
        std::collections::BTreeMap::new();
    for o in world.orders.values().filter(|o| o.active) {
        let key = simd_json::serde::to_owned_value(o.resource_type)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default();
        let entry = counts.entry(key).or_default();
        if o.order_type == overtick_types::OrderType::Buy {
            entry.0 += 1;
        } else {
            entry.1 += 1;
        }
    }
    let list: Vec<Value> = counts
        .into_iter()
        .map(|(res, (buying, selling))| {
            json!({ "_id": res, "count": buying + selling, "buying": buying, "selling": selling })
        })
        .collect();
    Json(json!({ "ok": 1, "list": list }))
}

async fn api_market_my_orders(
    State(state): State<ServerState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    let world = state.world_clone();
    let list: Vec<Value> =
        world.orders.values().filter(|o| o.user == Some(uid)).map(order_to_json).collect();
    (StatusCode::OK, Json(json!({ "ok": 1, "list": list })))
}

async fn sockjs_info() -> Json<Value> {
    Json(json!({
        "websocket": true,
        "origins": ["*:*"],
        "cookie_needed": false,
        "entropy": 1_234_567_890u64,
    }))
}

async fn ws_raw(ws: WebSocketUpgrade, State(state): State<ServerState>) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state, false))
}

async fn ws_sockjs(ws: WebSocketUpgrade, State(state): State<ServerState>) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state, true))
}

fn format_outbound(msg: &str, sockjs: bool, gzip: bool) -> String {
    let payload = if gzip && msg.starts_with('[') {
        std::borrow::Cow::Owned(encode_gz_base64(msg.as_bytes()))
    } else {
        std::borrow::Cow::Borrowed(msg)
    };
    if sockjs { format!("a[{}]", json!(payload.as_ref()).encode()) } else { payload.into_owned() }
}

#[derive(Default)]
struct WsConnState {
    authed_user: Option<UserId>,
    gzip_enabled: bool,
}

fn parse_inbound_commands(raw: &str, sockjs: bool) -> Vec<String> {
    if !sockjs {
        return vec![raw.to_owned()];
    }
    let mut bytes = raw.as_bytes().to_vec();
    match simd_json::to_owned_value(&mut bytes) {
        Ok(Value::Array(items)) => {
            items.into_iter().filter_map(|v| v.as_str().map(str::to_owned)).collect()
        }
        Ok(Value::String(single)) => vec![single],
        _ => vec![raw.to_owned()],
    }
}

async fn handle_socket(mut socket: WebSocket, state: ServerState, sockjs: bool) {
    if sockjs && send_sockjs_handshake(&mut socket).await.is_err() {
        return;
    }
    let client_id = state.alloc_client_id();
    let (tx, mut rx) = mpsc::unbounded::<String>();
    let mut conn = WsConnState::default();

    enum WsEvent {
        Outbound(Option<String>),
        Inbound(Option<Result<Message, axum::Error>>),
        Heartbeat,
    }

    loop {
        let mut hb = Box::pin(compio::time::sleep(Duration::from_secs(25))).fuse();
        let event = futures_util::select_biased! {
            outbound = rx.next().fuse() => WsEvent::Outbound(outbound),
            incoming = socket.recv().fuse() => WsEvent::Inbound(incoming),
            () = hb => WsEvent::Heartbeat,
        };
        let keep_open = match event {
            WsEvent::Outbound(Some(outbound)) => {
                let framed = format_outbound(&outbound, sockjs, conn.gzip_enabled);
                socket.send(Message::Text(framed.into())).await.is_ok()
            }
            WsEvent::Outbound(None)
            | WsEvent::Inbound(Some(Ok(Message::Close(_))) | Some(Err(_)) | None) => false,
            WsEvent::Inbound(Some(Ok(Message::Text(text)))) => {
                for cmd in parse_inbound_commands(&text, sockjs) {
                    handle_ws_command(&state, client_id, &mut conn, &tx, &cmd);
                }
                true
            }
            WsEvent::Inbound(Some(Ok(_))) => true,
            WsEvent::Heartbeat => !sockjs || socket.send(Message::Text("h".into())).await.is_ok(),
        };
        if !keep_open {
            break;
        }
    }
    state.disconnect_client(client_id);
}

async fn send_sockjs_handshake(socket: &mut WebSocket) -> Result<(), axum::Error> {
    socket.send(Message::Text("o".into())).await?;
    let now_ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    for frame in [format!("time {now_ms}"), "protocol 14".to_owned(), "package 4.0.0".to_owned()] {
        socket.send(Message::Text(format_outbound(&frame, true, false).into())).await?;
    }
    Ok(())
}

fn parse_channel_room(channel_tail: &str) -> Option<RoomName> {
    let room_part = channel_tail.rsplit('/').next().unwrap_or(channel_tail);
    room_part.parse::<RoomName>().ok()
}

fn handle_ws_command(
    state: &ServerState,
    client_id: u64,
    conn: &mut WsConnState,
    tx: &mpsc::UnboundedSender<String>,
    cmd: &str,
) {
    let trimmed = cmd.trim();
    if trimmed == "gzip on" {
        conn.gzip_enabled = true;
        return;
    }
    if trimmed == "gzip off" {
        conn.gzip_enabled = false;
        return;
    }
    if let Some(token) = trimmed.strip_prefix("auth ") {
        if let Some(uid) = state.authenticate(token.trim()) {
            conn.authed_user = Some(uid);
            let _ = tx.unbounded_send(format!("auth ok {token}"));
        } else {
            let _ = tx.unbounded_send("auth failed".to_owned());
        }
        return;
    }
    if let Some(channel) = trimmed.strip_prefix("subscribe ") {
        handle_subscribe(state, client_id, conn.authed_user, tx, channel.trim());
        return;
    }
    if let Some(channel) = trimmed.strip_prefix("unsubscribe ") {
        handle_unsubscribe(state, client_id, conn.authed_user, channel.trim());
    }
}

fn parse_authed_user_channel(ch: &str, authed_user: Option<UserId>) -> Option<(UserId, &str)> {
    let uid = authed_user?;
    let rest = ch.strip_prefix("user:")?;
    let (id_part, topic) = rest.split_once('/')?;
    (id_part == crate::diff::format_user_id(uid)).then_some((uid, topic))
}

fn parse_authed_map_visual(ch: &str, authed_user: Option<UserId>) -> Option<UserId> {
    let uid = authed_user?;
    let id_part = ch.strip_prefix("mapVisual:")?;
    (id_part == crate::diff::format_user_id(uid)).then_some(uid)
}

fn handle_unsubscribe(state: &ServerState, client_id: u64, authed_user: Option<UserId>, ch: &str) {
    if let Some(room_str) = ch.strip_prefix("room:")
        && let Some(room) = parse_channel_room(room_str)
    {
        state.unsubscribe_room(client_id, room);
        return;
    }
    if let Some(room_str) = ch.strip_prefix("roomMap2:")
        && let Some(room) = parse_channel_room(room_str)
    {
        state.unsubscribe_map2(client_id, room);
        return;
    }
    if let Some(uid) = parse_authed_map_visual(ch, authed_user) {
        state.unsubscribe_map_visual(client_id, uid);
        return;
    }
    let Some((uid, topic)) = parse_authed_user_channel(ch, authed_user) else {
        return;
    };
    match topic {
        "console" => state.unsubscribe_console(client_id, uid),
        "cpu" => state.unsubscribe_cpu(client_id, uid),
        "code" => state.unsubscribe_code(client_id, uid),
        "set-active-branch" => state.unsubscribe_branch(client_id, uid),
        "newMessage" => state.unsubscribe_new_message(client_id, uid),
        t if t == "memory" || t.starts_with("memory/") => {
            state.unsubscribe_memory(client_id, uid, ch);
        }
        _ => {}
    }
}

fn handle_subscribe(
    state: &ServerState,
    client_id: u64,
    authed_user: Option<UserId>,
    tx: &mpsc::UnboundedSender<String>,
    channel: &str,
) {
    if let Some(room_str) = channel.strip_prefix("room:")
        && let Some(room) = parse_channel_room(room_str)
    {
        match state.subscribe_room_for_user(
            client_id,
            authed_user,
            room,
            channel.to_owned(),
            tx.clone(),
        ) {
            Ok(snapshot) => {
                let _ = tx.unbounded_send(json!([channel, snapshot]).encode());
            }
            Err("subscribe limit reached") => {
                let err_ch = format!("err@{channel}");
                let _ = tx.unbounded_send(json!([err_ch, "subscribe limit reached"]).encode());
            }
            Err(_) => {}
        }
        return;
    }
    if let Some(room_str) = channel.strip_prefix("roomMap2:")
        && let Some(room) = parse_channel_room(room_str)
        && let Some(map2) =
            state.subscribe_map2_channel(client_id, room, channel.to_owned(), tx.clone())
    {
        let _ = tx.unbounded_send(json!([channel, map2]).encode());
        return;
    }
    if let Some(uid) = parse_authed_map_visual(channel, authed_user) {
        if let Some(vis) =
            state.subscribe_map_visual(client_id, uid, channel.to_owned(), tx.clone())
        {
            let _ = tx.unbounded_send(json!([channel, vis]).encode());
        }
        return;
    }
    let Some((uid, topic)) = parse_authed_user_channel(channel, authed_user) else {
        return;
    };
    match topic {
        "console" => state.subscribe_console(client_id, uid, tx.clone()),
        "cpu" => state.subscribe_cpu(client_id, uid, tx.clone()),
        "code" => state.subscribe_code(client_id, uid, tx.clone()),
        "set-active-branch" => state.subscribe_branch(client_id, uid, tx.clone()),
        "newMessage" => state.subscribe_new_message(client_id, uid, tx.clone()),
        "memory" => {
            let val = state.subscribe_memory(
                client_id,
                uid,
                String::new(),
                channel.to_owned(),
                tx.clone(),
            );
            let _ = tx.unbounded_send(json!([channel, val]).encode());
        }
        t if t.starts_with("memory/") => {
            let path = t.strip_prefix("memory/").unwrap_or("").to_owned();
            let val = state.subscribe_memory(client_id, uid, path, channel.to_owned(), tx.clone());
            let _ = tx.unbounded_send(json!([channel, val]).encode());
        }
        _ => {}
    }
}
