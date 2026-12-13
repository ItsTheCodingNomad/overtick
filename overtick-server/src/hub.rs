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

    /// Publishes a room diff frame with per-subscriber visual isolation.
    /// Returns `true` if all observers disconnected.
    pub fn publish_room_with_visuals(
        &mut self,
        room: RoomName,
        base_frame: Option<&Value>,
        time: u32,
        mut visual_for_user: impl FnMut(UserId) -> Option<String>,
    ) -> bool {
        let Some(list) = self.room_subs.get_mut(&room) else {
            return true;
        };
        let mut user_vis_cache: BTreeMap<UserId, Option<String>> = BTreeMap::new();
        list.retain(|sub| {
            let user_vis = sub.user.and_then(|uid| {
                user_vis_cache.entry(uid).or_insert_with(|| visual_for_user(uid)).clone()
            });
            if base_frame.is_none() && user_vis.is_none() {
                return true;
            }
            let mut frame = base_frame.cloned().unwrap_or_else(
                || json!({ "objects": {}, "gameTime": time, "info": { "mode": "world" } }),
            );
            if let Some(vis) = user_vis {
                let _ = frame.insert("visual", vis);
            }
            let msg = json!([&sub.channel, frame]).encode();
            sub.tx.unbounded_send(msg).is_ok()
        });
        if list.is_empty() {
            self.room_subs.remove(&room);
            return true;
        }
        false
    }

    pub fn publish_console(&mut self, user: UserId, logs: &[String], results: &[String]) {
        if logs.is_empty() && results.is_empty() {
            return;
        }
        let mut normal_logs = Vec::new();
        let mut errors = Vec::new();
        for line in logs {
            if let Some(err) = line.strip_prefix("RuntimeError: ") {
                errors.push(err);
            } else {
                normal_logs.push(line.as_str());
            }
        }
        let mut payload = json!({ "messages": { "log": normal_logs, "results": results } });
        if !errors.is_empty() {
            let _ = payload.insert("error", errors.join("\n"));
        }
        let channel = format!("user:{}/console", format_user_id(user));
        let msg = json!([channel, payload]).encode();
        broadcast_user_sub(&mut self.console_subs, user, &msg);
    }

    pub fn publish_cpu(&mut self, user: UserId, cpu: f64, memory: usize) {
        if !self.cpu_subs.contains_key(&user) {
            return;
        }
        let channel = format!("user:{}/cpu", format_user_id(user));
        let msg = json!([channel, { "cpu": cpu.round() as u64, "memory": memory }]).encode();
        broadcast_user_sub(&mut self.cpu_subs, user, &msg);
    }

    pub fn publish_code(&mut self, user: UserId, timestamp: u32) {
        if !self.code_subs.contains_key(&user) {
            return;
        }
        let channel = format!("user:{}/code", format_user_id(user));
        let msg = json!([channel, { "timestamp": timestamp }]).encode();
        broadcast_user_sub(&mut self.code_subs, user, &msg);
    }

    pub fn publish_active_branch(&mut self, user: UserId, branch: &str) {
        if !self.branch_subs.contains_key(&user) {
            return;
        }
        let channel = format!("user:{}/set-active-branch", format_user_id(user));
        let msg = json!([channel, { "branch": branch, "activeName": "activeWorld" }]).encode();
        broadcast_user_sub(&mut self.branch_subs, user, &msg);
    }

    pub fn publish_memory(&mut self, user: UserId, raw_memory: &[u8]) {
        let Some(list) = self.memory_subs.get_mut(&user) else {
            return;
        };
        let mut buf = raw_memory.to_vec();
        let root = simd_json::to_owned_value(&mut buf).unwrap_or_else(|_| Value::object());
        list.retain(|sub| {
            let val = if sub.path.is_empty() {
                root.clone()
            } else {
                resolve_json_path(&root, &sub.path)
                    .cloned()
                    .unwrap_or(Value::Static(simd_json::StaticNode::Null))
            };
            let msg = json!([&sub.channel, val]).encode();
            sub.tx.unbounded_send(msg).is_ok()
        });
        if list.is_empty() {
            self.memory_subs.remove(&user);
        }
    }
}

#[must_use]
pub fn resolve_json_path<'a>(root: &'a Value, path: &str) -> Option<&'a Value> {
    let mut cur = root;
    for seg in path.split('.').filter(|s| !s.is_empty()) {
        cur = cur.get(seg)?;
    }
    Some(cur)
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

fn add_user_sub(
    map: &mut BTreeMap<UserId, Vec<(u64, ClientTx)>>,
    client_id: u64,
    user: UserId,
    tx: ClientTx,
) {
    let list = map.entry(user).or_default();
    if !list.iter().any(|(id, _)| *id == client_id) {
        list.push((client_id, tx));
    }
}

fn remove_user_sub(map: &mut BTreeMap<UserId, Vec<(u64, ClientTx)>>, client_id: u64, user: UserId) {
    if let Some(list) = map.get_mut(&user) {
        list.retain(|(id, _)| *id != client_id);
        if list.is_empty() {
            map.remove(&user);
        }
    }
}

fn broadcast_user_sub(map: &mut BTreeMap<UserId, Vec<(u64, ClientTx)>>, user: UserId, msg: &str) {
    if let Some(list) = map.get_mut(&user) {
        list.retain(|(_, tx)| tx.unbounded_send(msg.to_owned()).is_ok());
        if list.is_empty() {
            map.remove(&user);
        }
    }
}
