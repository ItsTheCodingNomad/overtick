use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    pin::pin,
    rc::Rc,
    time::{Duration, Instant},
};

use compio_ws::{connect_async, tungstenite::Message};
use cyper::Client;
use futures_util::{
    Stream, StreamExt,
    future::{Either, select},
};
use overtick_wire::{
    ChannelId,
    frame::{decode_room_status, decode_tick_frame_cached},
    record::{KEYFRAME_EXPRESSION, decode_record_packet},
};
use serde_json::Value;

use crate::{
    BlackboxError,
    reassemble::Reassembler,
    schema::ConsoleRow,
    store::{Pushed, Store, now_ms},
};

const KEYFRAME_TRIGGER_COOLDOWN: Duration = Duration::from_secs(300);
const WS_READ_TIMEOUT: Duration = Duration::from_secs(30);
const ROOM_RESUB_AFTER: Duration = Duration::from_secs(20);

#[derive(Debug, Clone)]
pub struct CollectorConfig {
    pub api_url: String,
    pub shard: String,
    pub sink_room: String,
    pub token: String,
    pub trigger_keyframe_on_connect: bool,
}

#[derive(Debug)]
struct SessionState {
    last_trigger: Option<Instant>,
    /// Nothing can be read from the recording until one comes.
    needs_keyframe: bool,
    in_flight_terrains: Rc<RefCell<BTreeSet<String>>>,
}

pub async fn run_collector(
    cfg: CollectorConfig,
    store: Store,
    stop: Rc<Cell<bool>>,
) -> Result<(), BlackboxError> {
    let client = Client::new()?;
    let mut backoff = Duration::from_secs(2);
    let mut session = SessionState {
        last_trigger: None,
        needs_keyframe: true,
        in_flight_terrains: Rc::new(RefCell::new(BTreeSet::new())),
    };

    while !stop.get() {
        let started = Instant::now();
        let res = run_once(&client, &cfg, &store, &mut session, &stop).await;
        if started.elapsed() >= WS_READ_TIMEOUT {
            backoff = Duration::from_secs(2);
        }
        match res {
            Ok(()) => {
                if !stop.get() {
                    eprintln!(
                        "blackbox: ws closed cleanly; reconnecting in {}s",
                        backoff.as_secs()
                    );
                    sleep_or_stop(backoff, &stop).await;
                    backoff = (backoff * 2).min(Duration::from_secs(60));
                }
            }
            Err(e) => {
                eprintln!(
                    "blackbox: ws session ended ({e}); reconnecting in {}s",
                    backoff.as_secs()
                );
                sleep_or_stop(backoff, &stop).await;
                backoff = (backoff * 2).min(Duration::from_secs(60));
            }
        }
    }
    store.flush_all().await
}

async fn run_once(
    client: &Client,
    cfg: &CollectorConfig,
    store: &Store,
    session: &mut SessionState,
    stop: &Rc<Cell<bool>>,
) -> Result<(), BlackboxError> {
    let ws_url = build_ws_url(&cfg.api_url);
    let connect = async {
        let user_id = fetch_user_id(client, cfg).await?;
        let (ws, _) = connect_async(&ws_url).await.map_err(|e| BlackboxError::Ws(e.to_string()))?;
        Ok::<_, BlackboxError>((user_id, ws))
    };
    let (user_id, mut ws) = compio::time::timeout(WS_READ_TIMEOUT, connect)
        .await
        .map_err(|_| BlackboxError::Ws("connect timeout".into()))??;

    ws.send(Message::Text(format!("auth {}", cfg.token).into()))
        .await
        .map_err(|e| BlackboxError::Ws(e.to_string()))?;
    wait_for_auth(&mut ws, stop).await?;

    let room_ch = format!("room:{}/{}", cfg.shard, cfg.sink_room);
    let console_ch = format!("user:{user_id}/console");
    ws.send(Message::Text(format!("subscribe {room_ch}").into()))
        .await
        .map_err(|e| BlackboxError::Ws(e.to_string()))?;
    ws.send(Message::Text(format!("subscribe {console_ch}").into()))
        .await
        .map_err(|e| BlackboxError::Ws(e.to_string()))?;

    eprintln!("blackbox: connected to {ws_url} ({room_ch})");
    session.needs_keyframe = true;
    maybe_trigger_keyframe(client, cfg, session).await;

    let mut reassembler = Reassembler::new();
    let mut last_visual = Instant::now();
    let mut last_resub = Instant::now();
    while !stop.get() {
        let Some(msg) = next_ws_msg(&mut ws, stop).await? else {
            break;
        };
        if let Message::Ping(payload) = msg {
            let _ = ws.send(Message::Pong(payload)).await;
            continue;
        }
        if handle_ws_msg(msg, client, cfg, store, &mut reassembler, session).await? {
            last_visual = Instant::now();
        } else if last_visual.elapsed() >= ROOM_RESUB_AFTER
            && last_resub.elapsed() >= ROOM_RESUB_AFTER
        {
            last_resub = Instant::now();
            eprintln!(
                "blackbox: no room visual for {}s; re-subscribing {room_ch}",
                last_visual.elapsed().as_secs()
            );
            ws.send(Message::Text(format!("unsubscribe {room_ch}").into()))
                .await
                .map_err(|e| BlackboxError::Ws(e.to_string()))?;
            ws.send(Message::Text(format!("subscribe {room_ch}").into()))
                .await
                .map_err(|e| BlackboxError::Ws(e.to_string()))?;
        }
    }
    Ok(())
}

async fn next_ws_msg(
    ws: &mut (impl Stream<Item = Result<Message, compio_ws::tungstenite::Error>> + Unpin),
    stop: &Rc<Cell<bool>>,
) -> Result<Option<Message>, BlackboxError> {
    let mut next = pin!(ws.next());
    let deadline = Instant::now() + WS_READ_TIMEOUT;
    while !stop.get() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(BlackboxError::Ws("read timeout".into()));
        }
        let timer = pin!(compio::time::sleep(remaining.min(Duration::from_secs(1))));
        match select(next.as_mut(), timer).await {
            Either::Left((Some(Ok(msg)), _)) => return Ok(Some(msg)),
            Either::Left((Some(Err(e)), _)) => return Err(BlackboxError::Ws(e.to_string())),
            Either::Left((None, _)) => return Ok(None),
            Either::Right(((), _)) => {}
        }
    }
    Ok(None)
}

async fn handle_ws_msg(
    msg: Message,
    client: &Client,
    cfg: &CollectorConfig,
    store: &Store,
    reassembler: &mut Reassembler,
    session: &mut SessionState,
) -> Result<bool, BlackboxError> {
    let Message::Text(text) = msg else {
        return Ok(false);
    };
    let Ok(Value::Array(pair)) = serde_json::from_str::<Value>(&text) else {
        return Ok(false);
    };
    if pair.len() < 2 {
        return Ok(false);
    }
    let channel = pair[0].as_str().unwrap_or("");
    let data = &pair[1];
    if channel.starts_with("room:") {
        return handle_room_event(data, client, cfg, store, reassembler, session).await;
    }
    if channel.ends_with("/console") {
        handle_console_event(data, &cfg.shard, store).await?;
    }
    Ok(false)
}

async fn handle_room_event(
    data: &Value,
    client: &Client,
    cfg: &CollectorConfig,
    store: &Store,
    reassembler: &mut Reassembler,
    session: &mut SessionState,
) -> Result<bool, BlackboxError> {
    let Some(visual) = data.get("visual").and_then(Value::as_str) else {
        return Ok(false);
    };
    if visual.is_empty() {
        return Ok(false);
    }
    let rows = match reassembler.feed_visual_text(visual, now_ms()) {
        Ok(rows) => rows,
        Err(e) => {
            eprintln!("blackbox: skipping malformed visual frame: {e}");
            return Ok(true);
        }
    };
    for row in rows {
        let is_keyframe = row.meta.is_keyframe;
        let rooms = if is_keyframe { extract_packet_rooms(&row.packet) } else { BTreeSet::new() };
        match store.push_tick(row).await? {
            Pushed::Repeat => continue,
            Pushed::Next => session.needs_keyframe &= !is_keyframe,
            Pushed::AfterGap => session.needs_keyframe = !is_keyframe,
        }
        maybe_trigger_keyframe(client, cfg, session).await;
        cache_missing_terrains(client, cfg, store, rooms, &session.in_flight_terrains).await;
    }
    Ok(true)
}

async fn handle_console_event(
    data: &Value,
    default_shard: &str,
    store: &Store,
) -> Result<(), BlackboxError> {
    let shard = data.get("shard").and_then(Value::as_str).unwrap_or(default_shard);
    let ts = now_ms();
    if let Some(err) = data.get("error").and_then(Value::as_str) {
        store
            .push_console(ConsoleRow {
                ts_ms: ts,
                shard: shard.to_owned(),
                kind: "error".into(),
                message: err.to_owned(),
            })
            .await?;
    }
    let Some(msgs) = data.get("messages") else {
        return Ok(());
    };
    push_console_list(msgs.get("log"), "log", shard, ts, store).await?;
    push_console_list(msgs.get("results"), "result", shard, ts, store).await?;
    Ok(())
}

async fn push_console_list(
    list: Option<&Value>,
    kind: &str,
    shard: &str,
    ts_ms: i64,
    store: &Store,
) -> Result<(), BlackboxError> {
    let Some(arr) = list.and_then(Value::as_array) else {
        return Ok(());
    };
    for item in arr {
        if let Some(msg) = item.as_str() {
            store
                .push_console(ConsoleRow {
                    ts_ms,
                    shard: shard.to_owned(),
                    kind: kind.to_owned(),
                    message: msg.to_owned(),
                })
                .await?;
        }
    }
    Ok(())
}

async fn cache_missing_terrains(
    client: &Client,
    cfg: &CollectorConfig,
    store: &Store,
    rooms: BTreeSet<String>,
    in_flight: &Rc<RefCell<BTreeSet<String>>>,
) {
    let mut missing = Vec::new();
    for name in rooms {
        if in_flight.borrow().contains(&name) || store.has_terrain(&name).await {
            continue;
        }
        in_flight.borrow_mut().insert(name.clone());
        missing.push(name);
    }
    if missing.is_empty() {
        return;
    }
    let (client, cfg, store, in_flight) =
        (client.clone(), cfg.clone(), store.clone(), Rc::clone(in_flight));
    compio::runtime::spawn(async move {
        for name in missing {
            if let Ok(Some(encoded)) = fetch_terrain(&client, &cfg, &name).await {
                let _ = store.save_terrain(&name, &encoded).await;
            }
            in_flight.borrow_mut().remove(&name);
        }
    })
    .detach();
}

fn extract_packet_rooms(raw_packet: &[u8]) -> BTreeSet<String> {
    let mut rooms = BTreeSet::new();
    let Ok(pkt) = decode_record_packet(raw_packet) else {
        return rooms;
    };
    let mut pool = Vec::new();
    if let Ok((frame, _)) = decode_tick_frame_cached(&pkt.tick_frame, &mut pool, None) {
        rooms.extend(frame.rooms.keys().map(ToString::to_string));
    }
    for (ch, bytes) in &pkt.channels {
        if *ch == ChannelId::RoomStatus
            && let Ok(statuses) = decode_room_status(bytes)
        {
            rooms.extend(statuses.keys().map(ToString::to_string));
        }
    }
    rooms
}

async fn wait_for_auth(
    ws: &mut (impl Stream<Item = Result<Message, compio_ws::tungstenite::Error>> + Unpin),
    stop: &Rc<Cell<bool>>,
) -> Result<(), BlackboxError> {
    while let Some(msg) = next_ws_msg(ws, stop).await? {
        if let Message::Text(text) = msg {
            if text.starts_with("auth ok") {
                return Ok(());
            }
            if text.starts_with("auth failed") {
                return Err(BlackboxError::Msg("Screeps WS auth failed".into()));
            }
        }
    }
    Err(BlackboxError::Msg("Screeps WS closed before auth".into()))
}

async fn fetch_user_id(client: &Client, cfg: &CollectorConfig) -> Result<String, BlackboxError> {
    let url = format!("{}/api/auth/me", cfg.api_url.trim_end_matches('/'));
    let resp = client.get(&url)?.header("X-Token", &cfg.token)?.send().await?;
    let v: Value = resp.json().await?;
    v.get("_id")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| BlackboxError::Msg(format!("missing _id from /api/auth/me: {v}")))
}

async fn fetch_terrain(
    client: &Client,
    cfg: &CollectorConfig,
    room: &str,
) -> Result<Option<String>, BlackboxError> {
    let base = cfg.api_url.trim_end_matches('/');
    let url = format!("{base}/api/game/room-terrain?room={room}&encoded=1&shard={}", cfg.shard);
    let resp = client.get(&url)?.header("X-Token", &cfg.token)?.send().await?;
    let v: Value = resp.json().await?;
    Ok(v.get("terrain")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(|x| x.get("terrain"))
        .and_then(Value::as_str)
        .map(str::to_owned))
}

async fn maybe_trigger_keyframe(
    client: &Client,
    cfg: &CollectorConfig,
    session: &mut SessionState,
) {
    let is_cooling = session.last_trigger.is_some_and(|t| t.elapsed() < KEYFRAME_TRIGGER_COOLDOWN);
    if !cfg.trigger_keyframe_on_connect || !session.needs_keyframe || is_cooling {
        return;
    }
    session.last_trigger = Some(Instant::now());
    let base = cfg.api_url.trim_end_matches('/');
    let url = format!("{base}/api/user/console");
    let body = serde_json::json!({
        "expression": KEYFRAME_EXPRESSION,
        "shard": cfg.shard,
    });
    if let Ok(req) = client.post(&url)
        && let Ok(req) = req.header("X-Token", &cfg.token)
        && let Ok(req) = req.json(&body)
    {
        let _ = req.send().await;
    }
}

fn build_ws_url(api_url: &str) -> String {
    let trimmed = api_url.trim_end_matches('/');
    let ws_base = if let Some(rest) = trimmed.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        trimmed.to_owned()
    };
    format!("{ws_base}/socket/websocket")
}

async fn sleep_or_stop(dur: Duration, stop: &Rc<Cell<bool>>) {
    let step = Duration::from_millis(250);
    let mut left = dur;
    while !stop.get() && !left.is_zero() {
        let d = left.min(step);
        compio::time::sleep(d).await;
        left = left.saturating_sub(d);
    }
}

#[cfg(test)]
mod tests {
    use overtick_types::{RoomName, RoomStatusInfo, RoomStatusKind};
    use overtick_wire::{
        ChannelId,
        codec::Writer,
        frame::encode_room_status,
        record::{RECORD_FLAG_KEYFRAME, RecordPacket, encode_record_packet},
    };

    use super::extract_packet_rooms;

    #[test]
    fn extract_packet_rooms_includes_room_status_channel() {
        let mut status_bytes = Vec::new();
        let mut statuses = std::collections::BTreeMap::new();
        let r1: RoomName = "E14N14".parse().unwrap();
        let r2: RoomName = "E12N25".parse().unwrap();
        statuses.insert(r1, RoomStatusInfo { status: RoomStatusKind::Normal, end_time: None });
        statuses.insert(r2, RoomStatusInfo { status: RoomStatusKind::Closed, end_time: None });
        encode_room_status(&mut Writer::new(&mut status_bytes), &statuses);
        let pkt = RecordPacket {
            tick: 100,
            flags: RECORD_FLAG_KEYFRAME,
            tick_frame: Vec::new(),
            channels: vec![(ChannelId::RoomStatus, status_bytes)],
            host_exts: Vec::new(),
            extra_segments: Vec::new(),
            out_hash: 0,
            mem_hash: 0,
            refusals: Vec::new(),
            obs_json: String::new(),
        };
        let mut raw = Vec::new();
        encode_record_packet(&pkt, &mut raw);
        let rooms = extract_packet_rooms(&raw);
        assert!(rooms.contains("E14N14"));
        assert!(rooms.contains("E12N25"));
    }
}
