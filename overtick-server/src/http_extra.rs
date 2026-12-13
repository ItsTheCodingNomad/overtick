use axum::{
    Router,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{get, post},
};
use overtick_types::{Color, Pos, RoomName, StructureData};
use serde::Deserialize;
use simd_json::{OwnedValue as Value, json, owned::Object as Map};

use crate::{
    diff::{default_user_badge, format_user_id},
    http::{Json, extract_auth_user},
    runtime::ServerState,
};

pub(crate) fn mount_extra_routes(router: Router<ServerState>) -> Router<ServerState> {
    router
        .route("/api/auth/query-token", get(api_auth_query_token))
        .route("/api/register/check-username", get(api_check_username))
        .route("/api/register/check-email", get(api_check_email))
        .route("/api/game/tick", get(api_game_tick))
        .route("/api/game/rooms-status", post(api_rooms_status))
        .route("/api/game/check-unique-object-name", post(api_check_unique_object_name))
        .route("/api/game/gen-unique-object-name", post(api_gen_unique_object_name))
        .route("/api/game/create-flag", post(api_create_flag))
        .route("/api/game/remove-flag", post(api_remove_flag))
        .route("/api/game/change-flag-color", post(api_change_flag_color))
        .route("/api/game/market/stats", get(api_market_stats))
        .route("/api/game/shards/info", get(api_shards_info))
        .route("/api/game/shards/tick", get(api_game_tick))
        .route("/api/user/messages/unread-count", get(api_unread_count))
        .route("/api/user/respawn-prohibited-rooms", get(api_respawn_prohibited))
        .route("/api/user/overview", get(api_user_overview))
        .route("/api/user/stats", get(api_user_stats))
        .route("/api/user/find", get(api_user_find))
        .route("/api/user/name", get(api_user_name))
        .route("/api/user/money-history", get(api_money_history))
        .route("/api/user/badge", post(api_ok_authed))
        .route("/api/user/notify-prefs", post(api_ok_authed))
        .route("/api/user/tutorial-done", post(api_ok_authed))
}

async fn api_auth_query_token(
    headers: HeaderMap,
    State(state): State<ServerState>,
) -> impl IntoResponse {
    let Some(token) = headers.get("x-token").and_then(|v| v.to_str().ok()) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    if state.authenticate(token).is_none() {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    }
    (StatusCode::OK, Json(json!({ "ok": 1, "token": token })))
}

#[derive(Deserialize)]
struct UsernameQuery {
    username: String,
}

async fn api_check_username(
    State(state): State<ServerState>,
    Query(q): Query<UsernameQuery>,
) -> impl IntoResponse {
    let world = state.world_clone();
    let exists = world.users.values().any(|u| u.username.eq_ignore_ascii_case(q.username.trim()));
    if exists {
        (StatusCode::OK, Json(json!({ "error": "exists" })))
    } else {
        (StatusCode::OK, Json(json!({ "ok": 1 })))
    }
}

async fn api_check_email() -> Json<Value> {
    Json(json!({ "ok": 1 }))
}

async fn api_game_tick() -> Json<Value> {
    Json(json!({ "ok": 1, "tick": 200 }))
}

#[derive(Deserialize)]
struct RoomsStatusReq {
    rooms: Vec<String>,
}

async fn api_rooms_status(
    State(state): State<ServerState>,
    Json(req): Json<RoomsStatusReq>,
) -> Json<Value> {
    let world = state.world_clone();
    let mut out = Map::new();
    for rstr in req.rooms {
        if let Ok(rn) = rstr.parse::<RoomName>()
            && world.rooms.contains_key(&rn)
        {
            let info = world.room_status_of(rn);
            out.insert(rstr, json!({ "status": info.status.screeps_name() }));
        }
    }
    Json(json!({ "ok": 1, "rooms": out }))
}

#[derive(Deserialize)]
struct UniqueNameReq {
    #[serde(rename = "type")]
    kind: String,
    name: String,
}

async fn api_check_unique_object_name(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Json(req): Json<UniqueNameReq>,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    let world = state.world_clone();
    let exists = match req.kind.as_str() {
        "flag" => world.flags.contains_key(&(uid, req.name.into())),
        "spawn" => world.rooms.values().any(|r| {
            r.structures.iter().any(|s| {
                s.owner == Some(uid)
                    && matches!(&s.data, StructureData::Spawn { name, .. } if name == &req.name)
            })
        }),
        _ => false,
    };
    if exists {
        (StatusCode::OK, Json(json!({ "error": "exists" })))
    } else {
        (StatusCode::OK, Json(json!({ "ok": 1 })))
    }
}

#[derive(Deserialize)]
struct GenNameReq {
    #[serde(rename = "type")]
    kind: String,
}

async fn api_gen_unique_object_name(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Json(req): Json<GenNameReq>,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    let prefix = if req.kind == "flag" { "Flag" } else { "Spawn" };
    let world = state.world_clone();
    let mut n = 1u32;
    loop {
        let candidate = format!("{prefix}{n}");
        let taken = if req.kind == "flag" {
            world.flags.contains_key(&(uid, candidate.as_str().into()))
        } else {
            world.rooms.values().any(|r| {
                r.structures.iter().any(|s| {
                    s.owner == Some(uid)
                        && matches!(&s.data, StructureData::Spawn { name, .. } if name == &candidate)
                })
            })
        };
        if !taken {
            return (StatusCode::OK, Json(json!({ "ok": 1, "name": candidate })));
        }
        n += 1;
    }
}

#[derive(Deserialize)]
struct CreateFlagReq {
    room: String,
    x: u8,
    y: u8,
    #[serde(default)]
    name: String,
    #[serde(default = "default_white")]
    color: u8,
    #[serde(rename = "secondaryColor")]
    secondary_color: Option<u8>,
}

const fn default_white() -> u8 {
    10
}

async fn api_create_flag(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Json(req): Json<CreateFlagReq>,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    let (Ok(room), Some(pos), Some(c1), Some(c2)) = (
        req.room.parse::<RoomName>(),
        Pos::new(req.x, req.y),
        Color::from_u8(req.color),
        Color::from_u8(req.secondary_color.unwrap_or(req.color)),
    ) else {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "invalid params" })));
    };
    match state.create_flag_direct(uid, room, pos, &req.name, c1, c2) {
        Ok(name) => (StatusCode::OK, Json(json!({ "ok": 1, "result": { "name": name } }))),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))),
    }
}

#[derive(Deserialize)]
struct RemoveFlagReq {
    name: String,
}

async fn api_remove_flag(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Json(req): Json<RemoveFlagReq>,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    match state.remove_flag_direct(uid, &req.name) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": 1 }))),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))),
    }
}

#[derive(Deserialize)]
struct ChangeFlagColorReq {
    name: String,
    color: u8,
    #[serde(rename = "secondaryColor")]
    secondary_color: Option<u8>,
}

async fn api_change_flag_color(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Json(req): Json<ChangeFlagColorReq>,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    let (Some(c1), Some(c2)) =
        (Color::from_u8(req.color), Color::from_u8(req.secondary_color.unwrap_or(req.color)))
    else {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "invalid color" })));
    };
    match state.change_flag_color_direct(uid, &req.name, c1, c2) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": 1 }))),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))),
    }
}

async fn api_market_stats() -> Json<Value> {
    Json(json!({ "ok": 1, "stats": [] }))
}

async fn api_shards_info(State(state): State<ServerState>) -> Json<Value> {
    let world = state.world_clone();
    Json(json!({
        "ok": 1,
        "shards": [{
            "name": "shard0",
            "lastTicks": [200],
            "cpuLimit": state.config().v8_sandbox.cpu_limit,
            "rooms": world.rooms.len(),
            "users": world.users.len(),
            "tick": 200,
        }]
    }))
}

async fn api_unread_count(
    State(state): State<ServerState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if extract_auth_user(&state, &headers).is_none() {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    }
    (StatusCode::OK, Json(json!({ "ok": 1, "count": 0 })))
}

async fn api_respawn_prohibited(
    State(state): State<ServerState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if extract_auth_user(&state, &headers).is_none() {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    }
    (StatusCode::OK, Json(json!({ "ok": 1, "rooms": [] })))
}

async fn api_user_overview(
    State(state): State<ServerState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    let world = state.world_clone();
    let rooms: Vec<String> = world
        .rooms
        .values()
        .filter(|r| r.controller().is_some_and(|c| c.owner == Some(uid)))
        .map(|r| r.name.to_string())
        .collect();
    (StatusCode::OK, Json(json!({ "ok": 1, "rooms": rooms, "stats": {}, "totals": {} })))
}

async fn api_user_stats() -> Json<Value> {
    Json(json!({ "ok": 1, "stats": {} }))
}

#[derive(Deserialize)]
struct FindUserQuery {
    id: Option<String>,
    username: Option<String>,
}

async fn api_user_find(
    State(state): State<ServerState>,
    Query(q): Query<FindUserQuery>,
) -> impl IntoResponse {
    let world = state.world_clone();
    let found = if let Some(id_str) = q.id.as_deref() {
        id_str
            .strip_prefix('u')
            .and_then(|s| s.parse::<u64>().ok())
            .and_then(|n| world.users.get(&overtick_types::UserId(n)))
    } else if let Some(uname) = q.username.as_deref() {
        world.users.values().find(|u| u.username.eq_ignore_ascii_case(uname.trim()))
    } else {
        None
    };
    match found {
        Some(u) => (
            StatusCode::OK,
            Json(json!({
                "ok": 1,
                "user": {
                    "_id": format_user_id(u.id),
                    "username": u.username,
                    "gcl": u.gcl,
                    "power": u.power,
                    "badge": default_user_badge(u.id),
                }
            })),
        ),
        None => (StatusCode::NOT_FOUND, Json(json!({ "error": "user not found" }))),
    }
}

async fn api_user_name(State(state): State<ServerState>, headers: HeaderMap) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    let world = state.world_clone();
    match world.users.get(&uid) {
        Some(u) => (StatusCode::OK, Json(json!({ "ok": 1, "username": u.username }))),
        None => (StatusCode::NOT_FOUND, Json(json!({ "error": "user not found" }))),
    }
}

async fn api_money_history(
    State(state): State<ServerState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if extract_auth_user(&state, &headers).is_none() {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    }
    (StatusCode::OK, Json(json!({ "ok": 1, "page": 0, "list": [], "hasMore": false })))
}

async fn api_ok_authed(State(state): State<ServerState>, headers: HeaderMap) -> impl IntoResponse {
    if extract_auth_user(&state, &headers).is_none() {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    }
    (StatusCode::OK, Json(json!({ "ok": 1 })))
}
