use std::collections::BTreeMap;

use futures_channel::mpsc;
use overtick_types::{RoomName, UserId};
use simd_json::{OwnedValue as Value, json, prelude::*};

use crate::diff::format_user_id;

pub type ClientTx = mpsc::UnboundedSender<String>;
pub type ClientRx = mpsc::UnboundedReceiver<String>;

/// Subscription hub tracking connected WebSocket/SockJS observers per room and per user console.
#[derive(Debug, Default)]
pub struct SubscriptionHub {
    next_id: u64,
    room_subs: BTreeMap<RoomName, Vec<(u64, String, ClientTx)>>,
    map2_subs: BTreeMap<RoomName, Vec<(u64, String, ClientTx)>>,
    console_subs: BTreeMap<UserId, Vec<(u64, ClientTx)>>,
    cpu_subs: BTreeMap<UserId, Vec<(u64, ClientTx)>>,
}

impl SubscriptionHub {
    pub fn alloc_client_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    pub fn subscribe_room(
        &mut self,
        client_id: u64,
        room: RoomName,
        channel: String,
        tx: ClientTx,
    ) {
        let list = self.room_subs.entry(room).or_default();
        if !list.iter().any(|(id, ch, _)| *id == client_id && ch == &channel) {
            list.push((client_id, channel, tx));
        }
    }

    /// Returns `true` if the room now has zero observers and its diff baseline can be evicted.
    pub fn unsubscribe_room(&mut self, client_id: u64, room: RoomName) -> bool {
        if let Some(list) = self.room_subs.get_mut(&room) {
            list.retain(|(id, ..)| *id != client_id);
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
            list.retain(|(id, ..)| *id != client_id);
            if list.is_empty() {
                emptied.push(room);
            }
        }
        for &room in &emptied {
            self.room_subs.remove(&room);
        }
        self.map2_subs.retain(|_, list| {
            list.retain(|(id, ..)| *id != client_id);
            !list.is_empty()
        });
        self.console_subs.retain(|_, list| {
            list.retain(|(id, _)| *id != client_id);
            !list.is_empty()
        });
        self.cpu_subs.retain(|_, list| {
            list.retain(|(id, _)| *id != client_id);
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

    /// Publishes a room diff frame and returns `true` if all observers disconnected.
    pub fn publish_room(&mut self, room: RoomName, frame: &Value) -> bool {
        let Some(list) = self.room_subs.get_mut(&room) else {
            return true;
        };
        list.retain(|(_, channel, tx)| {
            let msg = json!([channel, frame]).encode();
            tx.unbounded_send(msg).is_ok()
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
