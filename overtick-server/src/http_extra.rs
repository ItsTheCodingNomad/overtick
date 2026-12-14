use axum::{
    Router,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{get, post},
};
use overtick_types::{
    Color, ControllerAction, CreepAction, Intent, ObjId, Pos, RoomAction, RoomName, StructureData,
    StructureType, UserId,
};
use serde::Deserialize;
use simd_json::{OwnedValue as Value, json, owned::Object as Map, prelude::*};

use crate::{
    diff::{default_user_badge, format_user_id, parse_user_id},
    http::{Json, extract_auth_user, tick_to_epoch_ms},
    runtime::ServerState,
};

pub(crate) fn mount_extra_routes(router: Router<ServerState>) -> Router<ServerState> {
    router
        .route("/api/auth/query-token", get(api_auth_query_token))
        .route("/api/auth/steam-ticket", post(api_auth_steam_ticket))
        .route("/api/register/check-username", get(api_check_username))
        .route("/api/register/check-email", get(api_check_email))
        .route("/api/game/tick", get(api_game_tick))
        .route("/api/game/rooms-status", post(api_rooms_status))
        .route("/api/game/add-object-intent", post(api_add_object_intent))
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
struct SteamTicketReq {
    ticket: Option<String>,
    steamid: Option<String>,
}

async fn api_auth_steam_ticket(
    State(state): State<ServerState>,
    Json(req): Json<SteamTicketReq>,
) -> impl IntoResponse {
    let raw = req.steamid.or(req.ticket).unwrap_or_default();
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "invalid ticket" })));
    }
    let suffix: String = trimmed.chars().filter(char::is_ascii_alphanumeric).take(24).collect();
    let uname = if suffix.is_empty() { "steam_player".to_owned() } else { format!("steam_{suffix}") };
    match state.register_or_signin(&uname) {
        Ok((uid, token)) => (
            StatusCode::OK,
            Json(json!({ "ok": 1, "_id": format_user_id(uid), "token": token })),
        ),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))),
    }
}

#[derive(Deserialize)]
struct UsernameQuery {
    username: String,
}

async fn api_check_username(
    State(state): State<ServerState>,
    Query(q): Query<UsernameQuery>,
) -> impl IntoResponse {
    let exists = state
        .with_world(|w| w.users.values().any(|u| u.username.eq_ignore_ascii_case(q.username.trim())))
        .unwrap_or(false);
    if exists {
        (StatusCode::OK, Json(json!({ "error": "exists" })))
    } else {
        (StatusCode::OK, Json(json!({ "ok": 1 })))
    }
}

#[derive(Deserialize)]
struct EmailQuery {
    email: Option<String>,
}

async fn api_check_email(
    State(state): State<ServerState>,
    Query(q): Query<EmailQuery>,
) -> Json<Value> {
    if q.email.as_deref().is_some_and(|e| state.email_exists(e)) {
        Json(json!({ "error": "exists" }))
    } else {
        Json(json!({ "ok": 1 }))
    }
}

async fn api_game_tick(State(state): State<ServerState>) -> Json<Value> {
    Json(json!({ "ok": 1, "tick": state.last_tick_duration_ms() }))
}

#[derive(Deserialize)]
struct RoomsStatusReq {
    rooms: Vec<String>,
}

async fn api_rooms_status(
    State(state): State<ServerState>,
    Json(req): Json<RoomsStatusReq>,
) -> Json<Value> {
    let tick_ms = state.last_tick_duration_ms();
    let out = state
        .with_world(|world| {
            let mut out = Map::new();
            for rstr in &req.rooms {
                if let Ok(rn) = rstr.parse::<RoomName>()
                    && world.rooms.contains_key(&rn)
                {
                    let info = world.room_status_of(rn);
                    let mut entry = json!({ "status": info.status.screeps_name() });
                    if let Some(end) = info.end_time {
                        let _ =
                            entry.insert("timestamp", tick_to_epoch_ms(end, world.time, tick_ms));
                    }
                    out.insert(rstr.clone(), entry);
                }
            }
            out
        })
        .unwrap_or_default();
    Json(json!({ "ok": 1, "rooms": out }))
}

#[derive(Deserialize)]
struct AddObjectIntentReq {
    room: String,
    #[serde(rename = "_id")]
    object_id: String,
    name: String,
    #[serde(default)]
    intent: Value,
}

async fn api_add_object_intent(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Json(req): Json<AddObjectIntentReq>,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    let Ok(room) = req.room.parse::<RoomName>() else {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "invalid room" })));
    };
    let Some(intent) = parse_ui_object_intent(&req.object_id, &req.name, &req.intent) else {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "unsupported or invalid intent" })));
    };
    match state.queue_ui_intent(uid, room, intent) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": 1 }))),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))),
    }
}

fn parse_ui_object_intent(object_id: &str, name: &str, data: &Value) -> Option<Intent> {
    if object_id == "room" && name == "createConstructionSite" {
        let x = data.get("x").and_then(Value::as_u64).and_then(|v| u8::try_from(v).ok())?;
        let y = data.get("y").and_then(Value::as_u64).and_then(|v| u8::try_from(v).ok())?;
        let pos = Pos::new(x, y)?;
        let st_str = data.get("structureType").and_then(Value::as_str)?;
        let st: StructureType = simd_json::serde::from_owned_value(json!(st_str)).ok()?;
        let site_name = data.get("name").and_then(Value::as_str).map(Into::into);
        return Some(Intent::Room(RoomAction::CreateConstructionSite {
            pos,
            structure_type: st,
            name: site_name,
        }));
    }
    let id = object_id.parse::<ObjId>().ok()?;
    match name {
        "destroy" | "destroyStructure" => Some(Intent::Room(RoomAction::DestroyStructure(id))),
        "remove" | "removeConstructionSite" => {
            Some(Intent::Room(RoomAction::RemoveConstructionSite(id)))
        }
        "suicide" => Some(Intent::Creep { actor: id, action: CreepAction::Suicide }),
        "setPublic" => {
            let is_public = data.get("isPublic").and_then(Value::as_bool).unwrap_or(false);
            Some(Intent::SetPublic { actor: id, is_public })
        }
        "activateSafeMode" => {
            Some(Intent::Controller { actor: id, action: ControllerAction::ActivateSafeMode })
        }
        "unclaim" => Some(Intent::Controller { actor: id, action: ControllerAction::Unclaim }),
        _ => None,
    }
}

fn user_spawn_name_taken(world: &overtick_engine::World, uid: UserId, target: &str) -> bool {
    world.rooms.values().any(|r| {
        r.structures.iter().any(|s| {
            s.owner == Some(uid)
                && matches!(&s.data, StructureData::Spawn { name, .. } if name == target)
        }) || r.sites.iter().any(|si| {
            si.owner == uid
                && si.structure_type == StructureType::Spawn
                && si.name.as_deref() == Some(target)
        })
    })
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
    let exists = state
        .with_world(|world| match req.kind.as_str() {
            "flag" => world.flags.contains_key(&(uid, req.name.as_str().into())),
            "spawn" => user_spawn_name_taken(world, uid, &req.name),
            _ => false,
        })
        .unwrap_or(false);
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
    let candidate = state
        .with_world(|world| {
            let mut n = 1u32;
            loop {
                let candidate = format!("{prefix}{n}");
                let taken = if req.kind == "flag" {
                    world.flags.contains_key(&(uid, candidate.as_str().into()))
                } else {
                    user_spawn_name_taken(world, uid, &candidate)
                };
                if !taken {
                    return candidate;
                }
                n += 1;
            }
        })
        .unwrap_or_else(|| format!("{prefix}1"));
    (StatusCode::OK, Json(json!({ "ok": 1, "name": candidate })))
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
    let tick_ms = state.last_tick_duration_ms();
    let (rooms, users) = state
        .with_world(|w| (w.rooms.len(), w.users.len()))
        .unwrap_or((0, 0));
    Json(json!({
        "ok": 1,
        "shards": [{
            "name": "shard0",
            "lastTicks": [tick_ms],
            "cpuLimit": state.config().v8_sandbox.cpu_limit,
            "rooms": rooms,
            "users": users,
            "tick": tick_ms,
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
    let found = state
        .with_world(|world| {
            let uid = if let Some(id_str) = q.id.as_deref() {
                parse_user_id(id_str)
            } else if let Some(uname) = q.username.as_deref() {
                let t = uname.trim();
                if t.eq_ignore_ascii_case("Invader") {
                    Some(UserId::INVADER)
                } else if t.eq_ignore_ascii_case("Source Keeper") {
                    Some(UserId::SOURCE_KEEPER)
                } else {
                    world.users.values().find(|u| u.username.eq_ignore_ascii_case(t)).map(|u| u.id)
                }
            } else {
                None
            }?;
            if let Some(u) = world.users.get(&uid) {
                return Some(json!({
                    "_id": format_user_id(u.id),
                    "username": u.username,
                    "gcl": u.gcl,
                    "power": u.power,
                    "badge": default_user_badge(u.id),
                }));
            }
            if uid == UserId::INVADER || uid == UserId::SOURCE_KEEPER {
                let name = if uid == UserId::INVADER { "Invader" } else { "Source Keeper" };
                return Some(json!({
                    "_id": format_user_id(uid),
                    "username": name,
                    "gcl": 0,
                    "power": 0,
                    "badge": default_user_badge(uid),
                }));
            }
            None
        })
        .flatten();
    match found {
        Some(user_json) => (StatusCode::OK, Json(json!({ "ok": 1, "user": user_json }))),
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
