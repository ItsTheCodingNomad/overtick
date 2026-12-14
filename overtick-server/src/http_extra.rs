use axum::{
    Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
    routing::{get, post},
};
use overtick_types::{
    Color, ControllerAction, CreepAction, Intent, ObjId, Pos, RoomAction, RoomName, SpawnAction,
    StructureData, StructureType, UserId,
};
use serde::Deserialize;
use simd_json::{OwnedValue as Value, json, owned::Object as Map, prelude::*};

use crate::{
    diff::{format_user_id, parse_user_id},
    http::{Json, build_room_status_doc, extract_auth_user, tick_to_epoch_ms},
    runtime::ServerState,
};

pub(crate) fn mount_extra_routes(router: Router<ServerState>) -> Router<ServerState> {
    router
        .route("/api/auth/query-token", get(api_auth_query_token))
        .route("/api/auth/steam-ticket", post(api_auth_steam_ticket))
        .route("/api/register/check-username", get(api_check_username))
        .route("/api/register/check-email", get(api_check_email))
        .route("/api/register/set-username", post(api_set_username))
        .route("/api/game/tick", get(api_game_tick))
        .route("/api/game/rooms-status", post(api_rooms_status))
        .route("/api/game/create-construction", post(api_create_construction))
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
        .route("/api/user/messages/index", get(api_messages_index))
        .route("/api/user/messages/list", get(api_messages_list))
        .route("/api/user/messages/send", post(api_messages_send))
        .route("/api/user/messages/mark-read", post(api_messages_mark_read))
        .route("/api/user/respawn-prohibited-rooms", get(api_respawn_prohibited))
        .route("/api/user/overview", get(api_user_overview))
        .route("/api/user/stats", get(api_user_stats))
        .route("/api/user/find", get(api_user_find))
        .route("/api/user/name", get(api_user_name))
        .route("/api/user/money-history", get(api_money_history))
        .route("/api/user/badge", post(api_set_badge))
        .route("/api/user/badge-svg", get(api_badge_svg))
        .route("/api/user/notify-prefs", post(api_set_notify_prefs))
        .route("/api/user/tutorial-done", post(api_ok_authed))
        .route("/room-history/{room}/{tick}", get(api_room_history))
        .route("/room-history/{shard}/{room}/{tick}", get(api_room_history_shard))
}

async fn api_auth_query_token(
    headers: HeaderMap,
    State(state): State<ServerState>,
) -> impl IntoResponse {
    let Some(token) = headers.get("x-token").and_then(|v| v.to_str().ok()) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    let Some(uid) = state.authenticate(token) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    (
        StatusCode::OK,
        Json(json!({
            "ok": 1,
            "token": {
                "_id": token,
                "user": format_user_id(uid),
                "token": token,
                "active": true,
            }
        })),
    )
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
    let uname = if let Some(sid) = req.steamid.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let suffix: String = sid.chars().filter(char::is_ascii_alphanumeric).take(24).collect();
        if suffix.is_empty() {
            return (StatusCode::OK, Json(json!({ "error": "invalid ticket" })));
        }
        format!("steam_{suffix}")
    } else if let Some(ticket) = req.ticket.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        format!("steam_{}", crate::auth::stable_ticket_fingerprint(ticket))
    } else {
        return (StatusCode::OK, Json(json!({ "error": "invalid ticket" })));
    };
    match state.signin_steam_user(&uname) {
        Ok((uid, token)) => {
            (StatusCode::OK, Json(json!({ "ok": 1, "_id": format_user_id(uid), "token": token })))
        }
        Err(e) => (StatusCode::OK, Json(json!({ "error": e.to_string() }))),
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
        .with_world(|w| {
            w.users.values().any(|u| u.username.eq_ignore_ascii_case(q.username.trim()))
        })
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
            for rstr in req.rooms.iter().take(500) {
                if let Ok(rn) = rstr.parse::<RoomName>()
                    && world.rooms.contains_key(&rn)
                {
                    let entry =
                        build_room_status_doc(world.room_status_of(rn), world.time, tick_ms);
                    out.insert(rstr.clone(), entry);
                }
            }
            out
        })
        .unwrap_or_default();
    Json(json!({ "ok": 1, "rooms": out }))
}

#[derive(Deserialize)]
struct CreateConstructionReq {
    room: String,
    x: u8,
    y: u8,
    #[serde(rename = "structureType")]
    structure_type: String,
    #[serde(default)]
    name: Option<String>,
}

async fn api_create_construction(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Json(req): Json<CreateConstructionReq>,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    let Ok(room) = req.room.parse::<RoomName>() else {
        return (StatusCode::OK, Json(json!({ "error": "invalid room" })));
    };
    let Some(pos) = Pos::new(req.x, req.y) else {
        return (StatusCode::OK, Json(json!({ "error": "invalid params" })));
    };
    let Ok(st) = simd_json::serde::from_owned_value::<StructureType>(json!(req.structure_type))
    else {
        return (StatusCode::OK, Json(json!({ "error": "invalid params" })));
    };
    let name = req.name.filter(|s| !s.is_empty()).map(Into::into);
    let intent = Intent::Room(RoomAction::CreateConstructionSite { pos, structure_type: st, name });
    match state.queue_ui_intent(uid, room, intent) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": 1 }))),
        Err(e) => (StatusCode::OK, Json(json!({ "error": e.to_string() }))),
    }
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

enum UiIntentAction {
    RoomIntent(Intent),
    CreateFlag { pos: Pos, name: String, color: Color, secondary_color: Color },
    RemoveFlag { name: String },
    Noop,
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
        return (StatusCode::OK, Json(json!({ "error": "invalid room" })));
    };
    let actions = parse_ui_object_intents(&req.object_id, &req.name, &req.intent);
    if actions.is_empty() {
        return (StatusCode::OK, Json(json!({ "error": "unsupported or invalid intent" })));
    }
    for action in actions {
        let res = match action {
            UiIntentAction::RoomIntent(intent) => state.queue_ui_intent(uid, room, intent),
            UiIntentAction::CreateFlag { pos, name, color, secondary_color } => {
                state.create_flag_direct(uid, room, pos, &name, color, secondary_color).map(|_| ())
            }
            UiIntentAction::RemoveFlag { name } => state.remove_flag_direct(uid, &name),
            UiIntentAction::Noop => Ok(()),
        };
        if let Err(e) = res {
            return (StatusCode::OK, Json(json!({ "error": e.to_string() })));
        }
    }
    (StatusCode::OK, Json(json!({ "ok": 1 })))
}

fn parse_ui_object_intents(object_id: &str, name: &str, data: &Value) -> Vec<UiIntentAction> {
    if object_id == "room" {
        return parse_ui_room_intents(name, data);
    }
    let Ok(id) = object_id.parse::<ObjId>() else {
        return Vec::new();
    };
    let action = match name {
        "destroy" | "destroyStructure" => {
            UiIntentAction::RoomIntent(Intent::Room(RoomAction::DestroyStructure(id)))
        }
        "remove" | "removeConstructionSite" => {
            UiIntentAction::RoomIntent(Intent::Room(RoomAction::RemoveConstructionSite(id)))
        }
        "cancelSpawning" => UiIntentAction::RoomIntent(Intent::Spawn {
            actor: id,
            action: SpawnAction::CancelSpawning,
        }),
        "suicide" => {
            UiIntentAction::RoomIntent(Intent::Creep { actor: id, action: CreepAction::Suicide })
        }
        "setPublic" => {
            let is_public = data.get("isPublic").and_then(Value::as_bool).unwrap_or(false);
            UiIntentAction::RoomIntent(Intent::SetPublic { actor: id, is_public })
        }
        "activateSafeMode" => UiIntentAction::RoomIntent(Intent::Controller {
            actor: id,
            action: ControllerAction::ActivateSafeMode,
        }),
        "unclaim" => UiIntentAction::RoomIntent(Intent::Controller {
            actor: id,
            action: ControllerAction::Unclaim,
        }),
        "notifyWhenAttacked" => UiIntentAction::Noop,
        _ => return Vec::new(),
    };
    vec![action]
}

fn parse_ui_room_intents(name: &str, data: &Value) -> Vec<UiIntentAction> {
    // Official client sends room intents as JSON arrays (`[{ id, ... }]`), while older callers may
    // send a single object (`{ id, ... }`).
    let items: Vec<&Value> = match data.as_array() {
        Some(arr) => arr.iter().collect(),
        None => vec![data],
    };
    let mut out = Vec::new();
    for item in items {
        if let Some(action) = parse_single_ui_room_intent(name, item) {
            out.push(action);
        }
    }
    out
}

fn parse_single_ui_room_intent(name: &str, data: &Value) -> Option<UiIntentAction> {
    match name {
        "createConstructionSite" => {
            let x = data.get("x").and_then(Value::as_u64).and_then(|v| u8::try_from(v).ok())?;
            let y = data.get("y").and_then(Value::as_u64).and_then(|v| u8::try_from(v).ok())?;
            let pos = Pos::new(x, y)?;
            let st_str = data.get("structureType").and_then(Value::as_str)?;
            let st: StructureType = simd_json::serde::from_owned_value(json!(st_str)).ok()?;
            let site_name =
                data.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).map(Into::into);
            Some(UiIntentAction::RoomIntent(Intent::Room(RoomAction::CreateConstructionSite {
                pos,
                structure_type: st,
                name: site_name,
            })))
        }
        "destroyStructure" => {
            let id = data.get("id").and_then(Value::as_str)?.parse::<ObjId>().ok()?;
            Some(UiIntentAction::RoomIntent(Intent::Room(RoomAction::DestroyStructure(id))))
        }
        "removeConstructionSite" => {
            let id = data.get("id").and_then(Value::as_str)?.parse::<ObjId>().ok()?;
            Some(UiIntentAction::RoomIntent(Intent::Room(RoomAction::RemoveConstructionSite(id))))
        }
        "createFlag" => {
            let x = data.get("x").and_then(Value::as_u64).and_then(|v| u8::try_from(v).ok())?;
            let y = data.get("y").and_then(Value::as_u64).and_then(|v| u8::try_from(v).ok())?;
            let pos = Pos::new(x, y)?;
            let fname = data.get("name").and_then(Value::as_str).unwrap_or("").to_owned();
            let c1 = data
                .get("color")
                .and_then(Value::as_u64)
                .and_then(|v| Color::from_u8(v as u8))
                .unwrap_or(Color::White);
            let c2 = data
                .get("secondaryColor")
                .and_then(Value::as_u64)
                .and_then(|v| Color::from_u8(v as u8))
                .unwrap_or(c1);
            Some(UiIntentAction::CreateFlag { pos, name: fname, color: c1, secondary_color: c2 })
        }
        "removeFlag" => {
            let fname = data.get("name").and_then(Value::as_str)?.to_owned();
            Some(UiIntentAction::RemoveFlag { name: fname })
        }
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
        return (StatusCode::OK, Json(json!({ "error": "invalid params" })));
    };
    match state.create_flag_direct(uid, room, pos, &req.name, c1, c2) {
        Ok(name) => (StatusCode::OK, Json(json!({ "ok": 1, "result": { "name": name } }))),
        Err(e) => (StatusCode::OK, Json(json!({ "error": e.to_string() }))),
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
        Err(e) => (StatusCode::OK, Json(json!({ "error": e.to_string() }))),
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
        return (StatusCode::OK, Json(json!({ "error": "invalid color" })));
    };
    match state.change_flag_color_direct(uid, &req.name, c1, c2) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": 1 }))),
        Err(e) => (StatusCode::OK, Json(json!({ "error": e.to_string() }))),
    }
}

#[derive(Deserialize)]
struct MarketStatsQuery {
    #[serde(rename = "resourceType")]
    resource_type: Option<String>,
}

async fn api_market_stats(
    State(state): State<ServerState>,
    Query(q): Query<MarketStatsQuery>,
) -> Json<Value> {
    let stats = state
        .with_world(|w| {
            w.market_history
                .iter()
                .filter(|h| {
                    q.resource_type.as_deref().is_none_or(|rt| {
                        simd_json::serde::to_owned_value(h.resource_type)
                            .ok()
                            .and_then(|v| v.as_str().map(str::to_owned))
                            .as_deref()
                            == Some(rt)
                    })
                })
                .map(|h| {
                    json!({
                        "_id": format!("{:?}_{}", h.resource_type, h.date),
                        "resourceType": h.resource_type,
                        "date": h.date,
                        "transactions": h.transactions,
                        "volume": h.volume,
                        "avgPrice": (h.avg_price_milli as f64) / 1000.0,
                        "stddevPrice": (h.stddev_price_milli as f64) / 1000.0,
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Json(json!({ "ok": 1, "stats": stats }))
}

async fn api_shards_info(State(state): State<ServerState>) -> Json<Value> {
    let tick_ms = state.last_tick_duration_ms();
    let (rooms, users) = state
        .with_world(|w| {
            let players = w
                .users
                .keys()
                .filter(|&&id| id != UserId::INVADER && id != UserId::SOURCE_KEEPER)
                .count();
            (w.rooms.len(), players)
        })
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
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    (StatusCode::OK, Json(json!({ "ok": 1, "count": state.unread_message_count(uid) })))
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
                    "badge": state.user_badge(u.id),
                }));
            }
            if uid == UserId::INVADER || uid == UserId::SOURCE_KEEPER {
                let name = if uid == UserId::INVADER { "Invader" } else { "Source Keeper" };
                return Some(json!({
                    "_id": format_user_id(uid),
                    "username": name,
                    "gcl": 0,
                    "power": 0,
                    "badge": state.user_badge(uid),
                }));
            }
            None
        })
        .flatten();
    match found {
        Some(user_json) => (StatusCode::OK, Json(json!({ "ok": 1, "user": user_json }))),
        None => (StatusCode::OK, Json(json!({ "error": "user not found" }))),
    }
}

async fn api_user_name(State(state): State<ServerState>, headers: HeaderMap) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    let world = state.world_clone();
    match world.users.get(&uid) {
        Some(u) => (StatusCode::OK, Json(json!({ "ok": 1, "username": u.username }))),
        None => (StatusCode::OK, Json(json!({ "error": "user not found" }))),
    }
}

#[derive(Deserialize)]
struct PageQuery {
    page: Option<usize>,
}

async fn api_money_history(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Query(q): Query<PageQuery>,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    let page = q.page.unwrap_or(0);
    let page_size = 20usize;
    let tick_ms = state.last_tick_duration_ms();
    let (list, has_more) = state
        .with_world(|w| {
            let mut matching: Vec<_> = w
                .transactions
                .iter()
                .filter(|t| t.sender == Some(uid) || t.recipient == Some(uid))
                .collect();
            matching.reverse();
            let start = page.saturating_mul(page_size);
            let slice = matching.get(start..).unwrap_or(&[]);
            let has_more = slice.len() > page_size;
            let items: Vec<Value> = slice
                .iter()
                .take(page_size)
                .map(|t| {
                    let price = t.order_price_milli.unwrap_or(0) as f64 / 1000.0;
                    let change = if t.sender == Some(uid) {
                        price * f64::from(t.amount)
                    } else {
                        -price * f64::from(t.amount)
                    };
                    json!({
                        "date": tick_to_epoch_ms(t.time, w.time, tick_ms),
                        "tick": t.time,
                        "type": if t.order_id.is_some() { "market.buy" } else { "market.transfer" },
                        "change": change,
                        "market": {
                            "resourceType": t.resource_type,
                            "amount": t.amount,
                            "price": price,
                        }
                    })
                })
                .collect();
            (items, has_more)
        })
        .unwrap_or_default();
    (StatusCode::OK, Json(json!({ "ok": 1, "page": page, "list": list, "hasMore": has_more })))
}

#[derive(Deserialize)]
struct SetUsernameReq {
    username: String,
}

async fn api_set_username(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Json(req): Json<SetUsernameReq>,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    match state.rename_user(uid, &req.username) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": 1 }))),
        Err(e) => (StatusCode::OK, Json(json!({ "error": e.to_string() }))),
    }
}

#[derive(Deserialize)]
struct SetBadgeReq {
    badge: Value,
}

async fn api_set_badge(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Json(req): Json<SetBadgeReq>,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    state.set_user_badge(uid, req.badge);
    (StatusCode::OK, Json(json!({ "ok": 1 })))
}

#[derive(Deserialize)]
struct BadgeSvgQuery {
    username: String,
}

async fn api_badge_svg(
    State(state): State<ServerState>,
    Query(q): Query<BadgeSvgQuery>,
) -> impl IntoResponse {
    let uid = state
        .with_world(|w| {
            w.users
                .values()
                .find(|u| u.username.eq_ignore_ascii_case(q.username.trim()))
                .map(|u| u.id)
        })
        .flatten();
    let hue = uid.map_or(0, |u| (u.0 * 47) % 360);
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><circle cx="50" cy="50" r="48" fill="hsl({hue},60%,40%)"/><polygon points="50,18 82,50 50,82 18,50" fill="hsl({},75%,65%)"/></svg>"#,
        (hue + 120) % 360
    );
    (StatusCode::OK, [(header::CONTENT_TYPE, "image/svg+xml")], svg)
}

async fn api_set_notify_prefs(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Json(req): Json<Value>,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    state.set_user_notify_prefs(uid, req);
    (StatusCode::OK, Json(json!({ "ok": 1 })))
}

async fn api_messages_index(
    State(state): State<ServerState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    let index = state.user_messages_index(uid);
    let mut users = Map::new();
    let messages: Vec<Value> = index
        .into_iter()
        .map(|(other, m)| {
            let oid = format_user_id(other);
            if !users.contains_key(&oid)
                && let Some(uname) = state
                    .with_world(|w| w.users.get(&other).map(|u| u.username.to_string()))
                    .flatten()
            {
                users.insert(
                    oid.clone(),
                    json!({ "_id": oid, "username": uname, "badge": state.user_badge(other) }),
                );
            }
            json!({
                "_id": oid,
                "message": {
                    "_id": m.id,
                    "user": format_user_id(uid),
                    "respondent": oid,
                    "date": m.date_ms,
                    "type": if m.sender == uid { "out" } else { "in" },
                    "text": m.text,
                    "unread": m.unread && m.recipient == uid,
                }
            })
        })
        .collect();
    (StatusCode::OK, Json(json!({ "ok": 1, "messages": messages, "users": users })))
}

#[derive(Deserialize)]
struct MessagesListQuery {
    respondent: String,
}

async fn api_messages_list(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Query(q): Query<MessagesListQuery>,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    let Some(resp_uid) = parse_user_id(&q.respondent) else {
        return (StatusCode::OK, Json(json!({ "error": "invalid respondent" })));
    };
    let list: Vec<Value> = state
        .list_user_messages(uid, resp_uid)
        .into_iter()
        .map(|m| {
            json!({
                "_id": m.id,
                "user": format_user_id(uid),
                "respondent": format_user_id(resp_uid),
                "date": m.date_ms,
                "type": if m.sender == uid { "out" } else { "in" },
                "text": m.text,
                "unread": m.unread && m.recipient == uid,
            })
        })
        .collect();
    (StatusCode::OK, Json(json!({ "ok": 1, "messages": list })))
}

#[derive(Deserialize)]
struct SendMessageReq {
    respondent: String,
    text: String,
}

async fn api_messages_send(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Json(req): Json<SendMessageReq>,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    let Some(resp_uid) = parse_user_id(&req.respondent) else {
        return (StatusCode::OK, Json(json!({ "error": "invalid respondent" })));
    };
    let text = req.text.trim();
    if text.is_empty() || text.len() > 100 * 1024 {
        return (StatusCode::OK, Json(json!({ "error": "invalid text" })));
    }
    let id = state.send_user_message(uid, resp_uid, text);
    (StatusCode::OK, Json(json!({ "ok": 1, "_id": id })))
}

#[derive(Deserialize)]
struct MarkReadReq {
    id: String,
}

async fn api_messages_mark_read(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Json(req): Json<MarkReadReq>,
) -> impl IntoResponse {
    let Some(uid) = extract_auth_user(&state, &headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    };
    state.mark_message_read(uid, &req.id);
    (StatusCode::OK, Json(json!({ "ok": 1 })))
}

async fn api_room_history(
    State(state): State<ServerState>,
    Path((room_str, tick_str)): Path<(String, String)>,
) -> impl IntoResponse {
    serve_room_history(&state, &room_str, &tick_str)
}

async fn api_room_history_shard(
    State(state): State<ServerState>,
    Path((_shard, room_str, tick_str)): Path<(String, String, String)>,
) -> impl IntoResponse {
    serve_room_history(&state, &room_str, &tick_str)
}

fn serve_room_history(
    state: &ServerState,
    room_str: &str,
    tick_str: &str,
) -> (StatusCode, Json<Value>) {
    let tick_clean = tick_str.strip_suffix(".json").unwrap_or(tick_str);
    let (Ok(room), Ok(tick)) = (room_str.parse::<RoomName>(), tick_clean.parse::<u32>()) else {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "not found" })));
    };
    match state.room_history_chunk(room, tick) {
        Some(chunk) => (StatusCode::OK, Json(chunk)),
        None => (StatusCode::NOT_FOUND, Json(json!({ "error": "not found" }))),
    }
}

async fn api_ok_authed(State(state): State<ServerState>, headers: HeaderMap) -> impl IntoResponse {
    if extract_auth_user(&state, &headers).is_none() {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
    }
    (StatusCode::OK, Json(json!({ "ok": 1 })))
}
