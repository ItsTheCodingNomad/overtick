use std::collections::BTreeMap;

use futures_channel::mpsc;
use overtick_types::{RoomName, UserId};
use simd_json::{OwnedValue as Value, json, prelude::*};

use crate::diff::format_user_id;

pub type ClientTx = mpsc::UnboundedSender<String>;
pub type ClientRx = mpsc::UnboundedReceiver<String>;

pub const MAX_ROOM_SUBS_PER_CLIENT: usize = 2;

#[derive(Debug)]
struct RoomSub {
    client_id: u64,
    user: Option<UserId>,
    channel: String,
    tx: ClientTx,
}

#[derive(Debug)]
struct MemorySub {
    client_id: u64,
    path: String,
    channel: String,
    tx: ClientTx,
}

/// Subscription hub tracking connected WebSocket/SockJS observers per room and per user channel.
#[derive(Debug, Default)]
pub struct SubscriptionHub {
    next_id: u64,
    room_subs: BTreeMap<RoomName, Vec<RoomSub>>,
    map2_subs: BTreeMap<RoomName, Vec<(u64, String, ClientTx)>>,
    map_visual_subs: BTreeMap<UserId, Vec<(u64, String, ClientTx)>>,
    console_subs: BTreeMap<UserId, Vec<(u64, ClientTx)>>,
    cpu_subs: BTreeMap<UserId, Vec<(u64, ClientTx)>>,
    code_subs: BTreeMap<UserId, Vec<(u64, ClientTx)>>,
    branch_subs: BTreeMap<UserId, Vec<(u64, ClientTx)>>,
    message_subs: BTreeMap<UserId, Vec<(u64, ClientTx)>>,
    money_subs: BTreeMap<UserId, Vec<(u64, ClientTx)>>,
    resource_subs: BTreeMap<UserId, Vec<(u64, ClientTx)>>,
    respondent_subs: BTreeMap<(UserId, UserId), Vec<(u64, ClientTx)>>,
    memory_subs: BTreeMap<UserId, Vec<MemorySub>>,
}

impl SubscriptionHub {
    pub fn alloc_client_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    #[must_use]
    pub fn client_room_sub_count(&self, client_id: u64) -> usize {
        self.room_subs.values().filter(|list| list.iter().any(|s| s.client_id == client_id)).count()
    }

    /// Subscribes `client_id` to `room`. Returns `false` if the per-connection 2-room limit is reached.
    pub fn subscribe_room(
        &mut self,
        client_id: u64,
        user: Option<UserId>,
        room: RoomName,
        channel: String,
        tx: ClientTx,
    ) -> bool {
        let already_in_room = self
            .room_subs
            .get(&room)
            .is_some_and(|list| list.iter().any(|s| s.client_id == client_id));
        if !already_in_room && self.client_room_sub_count(client_id) >= MAX_ROOM_SUBS_PER_CLIENT {
            return false;
        }
        let list = self.room_subs.entry(room).or_default();
        if let Some(existing) =
            list.iter_mut().find(|s| s.client_id == client_id && s.channel == channel)
        {
            existing.user = user;
            existing.tx = tx;
        } else {
            list.push(RoomSub { client_id, user, channel, tx });
        }
        true
    }

    /// Returns `true` if the room now has zero observers and its diff baseline can be evicted.
    pub fn unsubscribe_room(&mut self, client_id: u64, room: RoomName) -> bool {
        if let Some(list) = self.room_subs.get_mut(&room) {
            list.retain(|s| s.client_id != client_id);
            if list.is_empty() {
                self.room_subs.remove(&room);
                return true;
            }
        }
        false
    }

    pub fn subscribe_console(&mut self, client_id: u64, user: UserId, tx: ClientTx) {
        add_user_sub(&mut self.console_subs, client_id, user, tx);
    }

    pub fn unsubscribe_console(&mut self, client_id: u64, user: UserId) {
        remove_user_sub(&mut self.console_subs, client_id, user);
    }

    pub fn subscribe_cpu(&mut self, client_id: u64, user: UserId, tx: ClientTx) {
        add_user_sub(&mut self.cpu_subs, client_id, user, tx);
    }

    pub fn unsubscribe_cpu(&mut self, client_id: u64, user: UserId) {
        remove_user_sub(&mut self.cpu_subs, client_id, user);
    }

    pub fn subscribe_code(&mut self, client_id: u64, user: UserId, tx: ClientTx) {
        add_user_sub(&mut self.code_subs, client_id, user, tx);
    }

    pub fn unsubscribe_code(&mut self, client_id: u64, user: UserId) {
        remove_user_sub(&mut self.code_subs, client_id, user);
    }

    pub fn subscribe_branch(&mut self, client_id: u64, user: UserId, tx: ClientTx) {
        add_user_sub(&mut self.branch_subs, client_id, user, tx);
    }

    pub fn unsubscribe_branch(&mut self, client_id: u64, user: UserId) {
        remove_user_sub(&mut self.branch_subs, client_id, user);
    }

    pub fn subscribe_new_message(&mut self, client_id: u64, user: UserId, tx: ClientTx) {
        add_user_sub(&mut self.message_subs, client_id, user, tx);
    }

    pub fn unsubscribe_new_message(&mut self, client_id: u64, user: UserId) {
        remove_user_sub(&mut self.message_subs, client_id, user);
    }

    pub fn subscribe_resources(&mut self, client_id: u64, user: UserId, tx: ClientTx) {
        add_user_sub(&mut self.resource_subs, client_id, user, tx);
    }

    pub fn unsubscribe_resources(&mut self, client_id: u64, user: UserId) {
        remove_user_sub(&mut self.resource_subs, client_id, user);
    }

    pub fn subscribe_respondent(
        &mut self,
        client_id: u64,
        user: UserId,
        respondent: UserId,
        tx: ClientTx,
    ) {
        add_user_sub(&mut self.respondent_subs, client_id, (user, respondent), tx);
    }

    pub fn unsubscribe_respondent(&mut self, client_id: u64, user: UserId, respondent: UserId) {
        remove_user_sub(&mut self.respondent_subs, client_id, (user, respondent));
    }

    pub fn subscribe_map_visual(
        &mut self,
        client_id: u64,
        user: UserId,
        channel: String,
        tx: ClientTx,
    ) {
        let list = self.map_visual_subs.entry(user).or_default();
        if !list.iter().any(|(id, ch, _)| *id == client_id && ch == &channel) {
            list.push((client_id, channel, tx));
        }
    }

    pub fn unsubscribe_map_visual(&mut self, client_id: u64, user: UserId) {
        if let Some(list) = self.map_visual_subs.get_mut(&user) {
            list.retain(|(id, ..)| *id != client_id);
            if list.is_empty() {
                self.map_visual_subs.remove(&user);
            }
        }
    }

    pub fn subscribe_memory(
        &mut self,
        client_id: u64,
        user: UserId,
        path: String,
        channel: String,
        tx: ClientTx,
    ) {
        let list = self.memory_subs.entry(user).or_default();
        if !list.iter().any(|s| s.client_id == client_id && s.channel == channel) {
            list.push(MemorySub { client_id, path, channel, tx });
        }
    }

    pub fn unsubscribe_memory(&mut self, client_id: u64, user: UserId, channel: &str) {
        if let Some(list) = self.memory_subs.get_mut(&user) {
            list.retain(|s| !(s.client_id == client_id && s.channel == channel));
            if list.is_empty() {
                self.memory_subs.remove(&user);
            }
        }
    }

    pub fn subscribe_map2(
        &mut self,
        client_id: u64,
        room: RoomName,
        channel: String,
        tx: ClientTx,
    ) {
        let list = self.map2_subs.entry(room).or_default();
        if !list.iter().any(|(id, ch, _)| *id == client_id && ch == &channel) {
            list.push((client_id, channel, tx));
        }
    }

    pub fn unsubscribe_map2(&mut self, client_id: u64, room: RoomName) {
        if let Some(list) = self.map2_subs.get_mut(&room) {
            list.retain(|(id, ..)| *id != client_id);
            if list.is_empty() {
                self.map2_subs.remove(&room);
            }
        }
    }

    /// Updates the authenticated user on all active room subscriptions for `client_id`.
    pub fn set_client_user(&mut self, client_id: u64, user: Option<UserId>) {
        for list in self.room_subs.values_mut() {
            for sub in list {
                if sub.client_id == client_id {
                    sub.user = user;
                }
            }
        }
    }

    /// Removes a disconnected client from all channels and returns rooms that became unobserved.
    pub fn remove_client(&mut self, client_id: u64) -> Vec<RoomName> {
        let mut emptied = Vec::new();
        for (&room, list) in &mut self.room_subs {
            list.retain(|s| s.client_id != client_id);
            if list.is_empty() {
                emptied.push(room);
            }
        }
        for &room in &emptied {
            self.room_subs.remove(&room);
        }
        retain_non_empty_tuple(&mut self.map2_subs, client_id);
        retain_non_empty_tuple(&mut self.map_visual_subs, client_id);
        retain_non_empty_pair(&mut self.console_subs, client_id);
        retain_non_empty_pair(&mut self.cpu_subs, client_id);
        retain_non_empty_pair(&mut self.code_subs, client_id);
        retain_non_empty_pair(&mut self.branch_subs, client_id);
        retain_non_empty_pair(&mut self.message_subs, client_id);
        retain_non_empty_pair(&mut self.money_subs, client_id);
        retain_non_empty_pair(&mut self.resource_subs, client_id);
        retain_non_empty_pair(&mut self.respondent_subs, client_id);
        self.memory_subs.retain(|_, list| {
            list.retain(|s| s.client_id != client_id);
            !list.is_empty()
        });
        emptied
    }

    #[must_use]
    pub fn observed_rooms(&self) -> Vec<RoomName> {
        self.room_subs.keys().copied().collect()
    }

    #[must_use]
    pub fn observed_map2_rooms(&self) -> Vec<RoomName> {
        self.map2_subs.keys().copied().collect()
    }

    #[must_use]
    pub fn observed_map_visual_users(&self) -> Vec<UserId> {
        self.map_visual_subs.keys().copied().collect()
    }

    pub fn publish_map2(&mut self, room: RoomName, frame: &Value) {
        if let Some(list) = self.map2_subs.get_mut(&room) {
            list.retain(|(_, channel, tx)| {
                let msg = json!([channel, frame]).encode();
                tx.unbounded_send(msg).is_ok()
            });
            if list.is_empty() {
                self.map2_subs.remove(&room);
            }
        }
    }

    pub fn publish_map_visual(&mut self, user: UserId, visual: &str) {
        if let Some(list) = self.map_visual_subs.get_mut(&user) {
            list.retain(|(_, channel, tx)| {
                let msg = json!([channel, visual]).encode();
                tx.unbounded_send(msg).is_ok()
            });
            if list.is_empty() {
                self.map_visual_subs.remove(&user);
            }
        }
    }
}

/// Per-user room overlay fields delivered privately to a single subscriber.
#[derive(Debug, Default, Clone)]
pub struct UserRoomOverlay {
    pub visual: Option<String>,
    pub flags: Option<String>,
    pub private_says: BTreeMap<String, Value>,
}

impl UserRoomOverlay {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.visual.is_none() && self.flags.is_none() && self.private_says.is_empty()
    }
}

fn apply_private_says(frame: &mut Value, private_says: &BTreeMap<String, Value>) {
    if private_says.is_empty() {
        return;
    }
    let Some(objs) = frame.get_mut("objects").and_then(Value::as_object_mut) else {
        return;
    };
    for (id, say_val) in private_says {
        let entry = objs.entry(id.clone()).or_insert_with(Value::object);
        if entry.is_null() {
            continue;
        }
        // If the public diff already cleared the entire `actionLog` to `null`, keep it `null`.
        if say_val.is_null() && entry.get("actionLog").is_some_and(Value::is_null) {
            continue;
        }
        // Do not clobber a public `say` emitted on this tick when clearing a prior private `say`.
        if say_val.is_null()
            && entry
                .get("actionLog")
                .and_then(|l| l.get("say"))
                .is_some_and(|existing| !existing.is_null())
        {
            continue;
        }
        let was_cleared = entry.get("actionLog").is_some_and(Value::is_null);
        if !entry.get("actionLog").is_some_and(Value::is_object) {
            let log = if was_cleared { cleared_action_log_object() } else { Value::object() };
            let _ = entry.insert("actionLog", log);
        }
        if let Some(log) = entry.get_mut("actionLog") {
            let _ = log.insert("say", say_val.clone());
        }
    }
}

fn cleared_action_log_object() -> Value {
    // Public diff cleared `actionLog` to `null` (stopping prior beams like `harvest`);
    // emit explicit `null` clears alongside private `say` so 2-level merge clears them.
    let mut log = Value::object();
    for key in [
        "attack",
        "attacked",
        "healed",
        "heal",
        "rangedAttack",
        "rangedMassAttack",
        "rangedHeal",
        "harvest",
        "repair",
        "build",
        "upgradeController",
        "reserveController",
        "power",
    ] {
        let _ = log.insert(key, Value::Static(simd_json::StaticNode::Null));
    }
    log
}

impl SubscriptionHub {
    /// Publishes a room diff frame with per-subscriber visual, flag, and private `say` isolation.
    /// Returns `true` if all observers disconnected.
    pub fn publish_room_with_overlays(
        &mut self,
        room: RoomName,
        base_frame: Option<&Value>,
        time: u32,
        mut overlay_for_client: impl FnMut(u64, UserId) -> UserRoomOverlay,
    ) -> bool {
        let Some(list) = self.room_subs.get_mut(&room) else {
            return true;
        };
        list.retain(|sub| {
            let overlay = sub.user.map_or_default(|uid| overlay_for_client(sub.client_id, uid));
            let mut frame = base_frame.cloned().unwrap_or_else(
                || json!({ "objects": {}, "gameTime": time, "info": { "mode": "world" } }),
            );
            if let Some(vis) = overlay.visual {
                let _ = frame.insert("visual", vis);
            }
            if let Some(flags) = overlay.flags {
                let _ = frame.insert("flags", flags);
            }
            apply_private_says(&mut frame, &overlay.private_says);
            let msg = json!([&sub.channel, frame]).encode();
            sub.tx.unbounded_send(msg).is_ok()
        });
        if list.is_empty() {
            self.room_subs.remove(&room);
            return true;
        }
        false
    }
}

impl SubscriptionHub {
    /// Publishes a room diff frame with per-subscriber visual isolation.
    /// Returns `true` if all observers disconnected.
    pub fn publish_room_with_visuals(
        &mut self,
        room: RoomName,
        base_frame: Option<&Value>,
        time: u32,
        mut visual_for_user: impl FnMut(UserId) -> Option<String>,
    ) -> bool {
        self.publish_room_with_overlays(room, base_frame, time, |_cid, uid| UserRoomOverlay {
            visual: visual_for_user(uid),
            flags: None,
            private_says: BTreeMap::new(),
        })
    }

    pub fn publish_console(
        &mut self,
        user: UserId,
        logs: &[String],
        results: &[String],
        errors: &[String],
    ) {
        if logs.is_empty() && results.is_empty() && errors.is_empty() {
            return;
        }
        let mut payload =
            json!({ "messages": { "log": logs, "results": results }, "shard": "shard0" });
        if !errors.is_empty() {
            let _ = payload.insert("error", errors.join("\n"));
        }
        let channel = format!("user:{}/console", format_user_id(user));
        let msg = json!([channel, payload]).encode();
        broadcast_user_sub(&mut self.console_subs, user, &msg);
    }

    /// `cpu == None` reports official `cpu: 'error'` (CPU limit reached).
    pub fn publish_cpu(&mut self, user: UserId, cpu: Option<f64>, memory: usize) {
        if !self.cpu_subs.contains_key(&user) {
            return;
        }
        let channel = format!("user:{}/cpu", format_user_id(user));
        let cpu_val = cpu.map_or_else(|| Value::from("error"), |c| Value::from(c.ceil() as u64));
        let msg = json!([channel, { "cpu": cpu_val, "memory": memory }]).encode();
        broadcast_user_sub(&mut self.cpu_subs, user, &msg);
    }

    pub fn subscribe_money(&mut self, client_id: u64, user: UserId, tx: ClientTx) {
        add_user_sub(&mut self.money_subs, client_id, user, tx);
    }

    pub fn unsubscribe_money(&mut self, client_id: u64, user: UserId) {
        remove_user_sub(&mut self.money_subs, client_id, user);
    }

    #[must_use]
    pub fn observed_resource_users(&self) -> Vec<UserId> {
        self.resource_subs.keys().copied().collect()
    }

    pub fn publish_resources(&mut self, user: UserId, resources: &Value) {
        let channel = format!("user:{}/resources", format_user_id(user));
        let msg = json!([channel, resources]).encode();
        broadcast_user_sub(&mut self.resource_subs, user, &msg);
    }

    pub fn publish_respondent_message(
        &mut self,
        user: UserId,
        respondent: UserId,
        payload: &Value,
    ) {
        let channel =
            format!("user:{}/message:{}", format_user_id(user), format_user_id(respondent));
        let msg = json!([channel, payload]).encode();
        broadcast_user_sub(&mut self.respondent_subs, (user, respondent), &msg);
    }

    pub fn publish_money(&mut self, user: UserId, credits: f64) {
        if !self.money_subs.contains_key(&user) {
            return;
        }
        let channel = format!("user:{}/money", format_user_id(user));
        let msg = json!([channel, credits]).encode();
        broadcast_user_sub(&mut self.money_subs, user, &msg);
    }

    pub fn publish_code(&mut self, user: UserId, payload: &Value) {
        if !self.code_subs.contains_key(&user) {
            return;
        }
        let channel = format!("user:{}/code", format_user_id(user));
        let msg = json!([channel, payload]).encode();
        broadcast_user_sub(&mut self.code_subs, user, &msg);
    }

    pub fn publish_active_branch(&mut self, user: UserId, branch: &str, active_name: &str) {
        if !self.branch_subs.contains_key(&user) {
            return;
        }
        let channel = format!("user:{}/set-active-branch", format_user_id(user));
        let msg = json!([channel, { "activeName": active_name, "branch": branch }]).encode();
        broadcast_user_sub(&mut self.branch_subs, user, &msg);
    }

    pub fn publish_new_message(&mut self, user: UserId, payload: &Value) {
        if !self.message_subs.contains_key(&user) {
            return;
        }
        let channel = format!("user:{}/newMessage", format_user_id(user));
        let msg = json!([channel, payload]).encode();
        broadcast_user_sub(&mut self.message_subs, user, &msg);
    }

    pub fn unsubscribe_user_channels(&mut self, client_id: u64) {
        self.set_client_user(client_id, None);
        retain_non_empty_tuple(&mut self.map_visual_subs, client_id);
        retain_non_empty_pair(&mut self.console_subs, client_id);
        retain_non_empty_pair(&mut self.cpu_subs, client_id);
        retain_non_empty_pair(&mut self.code_subs, client_id);
        retain_non_empty_pair(&mut self.branch_subs, client_id);
        retain_non_empty_pair(&mut self.message_subs, client_id);
        retain_non_empty_pair(&mut self.money_subs, client_id);
        retain_non_empty_pair(&mut self.resource_subs, client_id);
        retain_non_empty_pair(&mut self.respondent_subs, client_id);
        self.memory_subs.retain(|_, list| {
            list.retain(|s| s.client_id != client_id);
            !list.is_empty()
        });
    }

    #[must_use]
    pub fn observed_memory_users(&self) -> Vec<UserId> {
        self.memory_subs.keys().copied().collect()
    }

    /// Official watch semantics: every tick, up to 50 paths per user receive `""+value`.
    pub fn publish_memory(&mut self, user: UserId, raw_memory: &[u8]) {
        let Some(list) = self.memory_subs.get_mut(&user) else {
            return;
        };
        let mut buf = raw_memory.to_vec();
        let Ok(root) = simd_json::to_owned_value(&mut buf) else {
            return;
        };
        let mut paths: Vec<String> = Vec::new();
        for sub in list.iter() {
            if !paths.contains(&sub.path) {
                paths.push(sub.path.clone());
            }
        }
        paths.truncate(MAX_MEMORY_WATCH_PATHS);
        list.retain(|sub| {
            if !paths.contains(&sub.path) {
                return true;
            }
            let text = lookup_memory_path(&root, &sub.path)
                .map_or_else(|()| "Incorrect memory path".to_owned(), js_display);
            sub.tx.unbounded_send(json!([&sub.channel, text]).encode()).is_ok()
        });
        if list.is_empty() {
            self.memory_subs.remove(&user);
        }
    }
}

const MAX_MEMORY_WATCH_PATHS: usize = 50;

/// Official `Memory` path walk (`path.split('.')`): `Ok(None)` is JS `undefined`, `Err` is the
/// `TypeError` from reading a property of `undefined`/`null`.
pub(crate) fn lookup_memory_path<'a>(root: &'a Value, path: &str) -> Result<Option<&'a Value>, ()> {
    let mut cur = Some(root);
    for seg in path.split('.') {
        let v = cur.filter(|v| !v.is_null()).ok_or(())?;
        cur = match v.as_array() {
            Some(arr) => seg.parse::<usize>().ok().and_then(|i| arr.get(i)),
            None => v.get(seg),
        };
    }
    Ok(cur)
}

/// JS `""+value` for a parsed JSON value (`undefined` for a missing leaf).
#[must_use]
pub(crate) fn js_display(value: Option<&Value>) -> String {
    match value {
        None => "undefined".to_owned(),
        Some(Value::String(s)) => s.to_string(),
        Some(Value::Array(items)) => items
            .iter()
            .map(|v| if v.is_null() { String::new() } else { js_display(Some(v)) })
            .collect::<Vec<_>>()
            .join(","),
        Some(Value::Object(_)) => "[object Object]".to_owned(),
        Some(other) => other.encode(),
    }
}

fn retain_non_empty_pair<K: Ord>(map: &mut BTreeMap<K, Vec<(u64, ClientTx)>>, client_id: u64) {
    map.retain(|_, list| {
        list.retain(|(id, _)| *id != client_id);
        !list.is_empty()
    });
}

fn retain_non_empty_tuple<K: Ord>(
    map: &mut BTreeMap<K, Vec<(u64, String, ClientTx)>>,
    client_id: u64,
) {
    map.retain(|_, list| {
        list.retain(|(id, ..)| *id != client_id);
        !list.is_empty()
    });
}

fn add_user_sub<K: Ord>(
    map: &mut BTreeMap<K, Vec<(u64, ClientTx)>>,
    client_id: u64,
    user: K,
    tx: ClientTx,
) {
    let list = map.entry(user).or_default();
    if !list.iter().any(|(id, _)| *id == client_id) {
        list.push((client_id, tx));
    }
}

fn remove_user_sub<K: Ord>(map: &mut BTreeMap<K, Vec<(u64, ClientTx)>>, client_id: u64, user: K) {
    if let Some(list) = map.get_mut(&user) {
        list.retain(|(id, _)| *id != client_id);
        if list.is_empty() {
            map.remove(&user);
        }
    }
}

fn broadcast_user_sub<K: Ord>(map: &mut BTreeMap<K, Vec<(u64, ClientTx)>>, user: K, msg: &str) {
    if let Some(list) = map.get_mut(&user) {
        list.retain(|(_, tx)| tx.unbounded_send(msg.to_owned()).is_ok());
        if list.is_empty() {
            map.remove(&user);
        }
    }
}
