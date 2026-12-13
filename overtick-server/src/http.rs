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
use overtick_types::{Pos, RoomName, StructureData, StructureType, UserId};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use simd_json::{OwnedValue as Value, json, owned::Object as Map, prelude::*};

use crate::{diff::format_user_id, runtime::ServerState};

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
        .route("/api/game/market/my-orders", get(api_market_my_orders))
        .route("/api/register/submit", post(api_auth_submit))
        .route("/api/auth/signin", post(api_auth_submit))
        .route("/api/auth/me", get(api_auth_me))
        .route("/api/user/world-status", get(api_world_status))
        .route("/api/user/world-start-room", get(api_world_start_room))
        .route("/api/user/respawn", post(api_user_respawn))
        .route("/api/user/branches", get(api_user_branches))
        .route("/api/user/memory", get(api_get_memory).post(api_set_memory))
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
    let (min_x, max_x, min_y, max_y) =
        world.rooms.keys().fold((0i32, 0i32, 0i32, 0i32), |(mnx, mxx, mny, mxy), r| {
            (
                mnx.min(i32::from(r.wx)),
                mxx.max(i32::from(r.wx)),
                mny.min(i32::from(r.wy)),
                mxy.max(i32::from(r.wy)),
            )
        });
    let width = (max_x - min_x + 1).max(1);
    let height = (max_y - min_y + 1).max(1);
    Json(json!({ "ok": 1, "width": width, "height": height }))
}

#[derive(Deserialize)]
struct RoomQuery {
    room: String,
}

async fn api_room_terrain(
    State(state): State<ServerState>,
    Query(q): Query<RoomQuery>,
) -> impl IntoResponse {
    let Ok(name) = q.room.parse::<RoomName>() else {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "invalid room" })));
    };
    match state.room_terrain_encoded(name) {
        Some(terrain) => (
            StatusCode::OK,
            Json(
                json!({ "ok": 1, "terrain": [{ "room": q.room, "terrain": terrain, "type": "terrain" }] }),
            ),
        ),
        None => (StatusCode::NOT_FOUND, Json(json!({ "error": "room not found" }))),
    }
}

async fn api_room_objects(
    State(state): State<ServerState>,
    Query(q): Query<RoomQuery>,
) -> impl IntoResponse {
    let Ok(name) = q.room.parse::<RoomName>() else {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "invalid room" })));
    };
    match state.room_objects_json(name) {
        Some(objects) => (StatusCode::OK, Json(json!({ "ok": 1, "objects": objects }))),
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
    modules: std::collections::BTreeMap<String, String>,
}

async fn api_get_user_code(
    State(state): State<ServerState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    (
        StatusCode::OK,
        Json(json!({ "ok": 1, "branch": "default", "modules": state.user_js_modules(uid) })),
    )
}

async fn api_user_branches(
    State(state): State<ServerState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if extract_auth_user(&state, &headers).is_none() {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    }
    (
        StatusCode::OK,
        Json(json!({ "ok": 1, "list": [{ "branch": "default", "activeWorld": true }] })),
    )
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
            .and_then(|req| state.upload_user_js(uid, &req.modules).map_err(|e| e.to_string()))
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
            let mut info = json!({ "status": "normal" });
            if let Some(ctrl) = room.controller()
                && let Some(uid) = ctrl.owner
            {
                let level = match ctrl.data {
                    StructureData::Controller { level, .. } => level,
                    _ => 0,
                };
                let _ = info.insert("own", json!({ "user": format_user_id(uid), "level": level }));
                if let Some(u) = world.users.get(&uid) {
                    users_out.insert(
                        format_user_id(uid),
                        json!({ "_id": format_user_id(uid), "username": u.username }),
                    );
                }
            }
            rooms_out.insert(rstr, info);
        }
    }
    Json(json!({ "ok": 1, "rooms": rooms_out, "users": users_out }))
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
    let has_spawn = world.rooms.values().any(|r| {
        r.structures
            .iter()
            .any(|s| s.owner == Some(uid) && s.structure_type() == StructureType::Spawn)
    });
    let status = if has_spawn { "normal" } else { "empty" };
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

async fn api_get_memory(State(state): State<ServerState>, headers: HeaderMap) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    let text = String::from_utf8_lossy(&state.raw_memory(uid)).into_owned();
    (StatusCode::OK, Json(json!({ "ok": 1, "data": text })))
}

#[derive(Deserialize)]
struct SetMemoryRequest {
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
    let encoded = match req.value {
        Value::String(s) => s,
        other => other.encode(),
    };
    match state.set_raw_memory(uid, encoded.into_bytes()) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": 1 }))),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))),
    }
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

fn format_outbound(msg: &str, sockjs: bool) -> String {
    if sockjs { format!("a[{}]", json!(msg).encode()) } else { msg.to_owned() }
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
    if sockjs && socket.send(Message::Text("o".into())).await.is_err() {
        return;
    }
    let client_id = state.alloc_client_id();
    let (tx, mut rx) = mpsc::unbounded::<String>();
    let mut authed_user: Option<UserId> = None;

    enum WsEvent {
        Outbound(Option<String>),
        Inbound(Option<Result<Message, axum::Error>>),
    }

    loop {
        let event = futures_util::select_biased! {
            outbound = rx.next().fuse() => WsEvent::Outbound(outbound),
            incoming = socket.recv().fuse() => WsEvent::Inbound(incoming),
        };
        match event {
            WsEvent::Outbound(Some(outbound)) => {
                let framed = format_outbound(&outbound, sockjs);
                if socket.send(Message::Text(framed.into())).await.is_err() {
                    break;
                }
            }
            WsEvent::Outbound(None) => break,
            WsEvent::Inbound(Some(Ok(Message::Text(text)))) => {
                for cmd in parse_inbound_commands(&text, sockjs) {
                    handle_ws_command(&state, client_id, &mut authed_user, &tx, &cmd);
                }
            }
            WsEvent::Inbound(Some(Ok(Message::Close(_))) | Some(Err(_)) | None) => break,
            WsEvent::Inbound(Some(Ok(_))) => {}
        }
    }
    state.disconnect_client(client_id);
}

fn handle_ws_command(
    state: &ServerState,
    client_id: u64,
    authed_user: &mut Option<UserId>,
    tx: &mpsc::UnboundedSender<String>,
    cmd: &str,
) {
    let trimmed = cmd.trim();
    if let Some(token) = trimmed.strip_prefix("auth ") {
        if let Some(uid) = state.authenticate(token.trim()) {
            *authed_user = Some(uid);
            let _ = tx.unbounded_send(format!("auth ok {token}"));
        } else {
            let _ = tx.unbounded_send("auth failed".to_owned());
        }
        return;
    }
    if let Some(channel) = trimmed.strip_prefix("subscribe ") {
        handle_subscribe(state, client_id, *authed_user, tx, channel.trim());
        return;
    }
    if let Some(channel) = trimmed.strip_prefix("unsubscribe ") {
        let ch = channel.trim();
        if let Some(room_str) = ch.strip_prefix("room:")
            && let Ok(room) = room_str.parse::<RoomName>()
        {
            state.unsubscribe_room(client_id, room);
        } else if let Some(room_str) = ch.strip_prefix("roomMap2:")
            && let Ok(room) = room_str.parse::<RoomName>()
        {
            state.unsubscribe_map2(client_id, room);
        }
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
        && let Ok(room) = room_str.parse::<RoomName>()
        && let Some(snapshot) = state.subscribe_room(client_id, room, tx.clone())
    {
        let _ = tx.unbounded_send(json!([channel, snapshot]).encode());
        return;
    }
    if let Some(room_str) = channel.strip_prefix("roomMap2:")
        && let Ok(room) = room_str.parse::<RoomName>()
        && let Some(map2) = state.subscribe_map2(client_id, room, tx.clone())
    {
        let _ = tx.unbounded_send(json!([channel, map2]).encode());
        return;
    }
    if channel.ends_with("/console")
        && let Some(uid) = authed_user
    {
        state.subscribe_console(client_id, uid, tx.clone());
    }
}
