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
    room_subs: BTreeMap<RoomName, Vec<(u64, ClientTx)>>,
    map2_subs: BTreeMap<RoomName, Vec<(u64, ClientTx)>>,
    console_subs: BTreeMap<UserId, Vec<(u64, ClientTx)>>,
}

impl SubscriptionHub {
    pub fn alloc_client_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    pub fn subscribe_room(&mut self, client_id: u64, room: RoomName, tx: ClientTx) {
        let list = self.room_subs.entry(room).or_default();
        if !list.iter().any(|(id, _)| *id == client_id) {
            list.push((client_id, tx));
        }
    }

    /// Returns `true` if the room now has zero observers and its diff baseline can be evicted.
    pub fn unsubscribe_room(&mut self, client_id: u64, room: RoomName) -> bool {
        if let Some(list) = self.room_subs.get_mut(&room) {
            list.retain(|(id, _)| *id != client_id);
            if list.is_empty() {
                self.room_subs.remove(&room);
                return true;
            }
        }
        false
    }

    pub fn subscribe_console(&mut self, client_id: u64, user: UserId, tx: ClientTx) {
        let list = self.console_subs.entry(user).or_default();
        if !list.iter().any(|(id, _)| *id == client_id) {
            list.push((client_id, tx));
        }
    }

    pub fn subscribe_map2(&mut self, client_id: u64, room: RoomName, tx: ClientTx) {
        let list = self.map2_subs.entry(room).or_default();
        if !list.iter().any(|(id, _)| *id == client_id) {
            list.push((client_id, tx));
        }
    }

    pub fn unsubscribe_map2(&mut self, client_id: u64, room: RoomName) {
        if let Some(list) = self.map2_subs.get_mut(&room) {
            list.retain(|(id, _)| *id != client_id);
            if list.is_empty() {
                self.map2_subs.remove(&room);
            }
        }
    }

    /// Removes a disconnected client from all channels and returns rooms that became unobserved.
    pub fn remove_client(&mut self, client_id: u64) -> Vec<RoomName> {
        let mut emptied = Vec::new();
        for (&room, list) in &mut self.room_subs {
            list.retain(|(id, _)| *id != client_id);
            if list.is_empty() {
                emptied.push(room);
            }
        }
        for &room in &emptied {
            self.room_subs.remove(&room);
        }
        self.map2_subs.retain(|_, list| {
            list.retain(|(id, _)| *id != client_id);
            !list.is_empty()
        });
        self.console_subs.retain(|_, list| {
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
        let channel = format!("roomMap2:{room}");
        let msg = json!([channel, frame]).encode();
        if let Some(list) = self.map2_subs.get_mut(&room) {
            list.retain(|(_, tx)| tx.unbounded_send(msg.clone()).is_ok());
            if list.is_empty() {
                self.map2_subs.remove(&room);
            }
        }
    }

    /// Publishes a room diff frame and returns `true` if all observers disconnected.
    pub fn publish_room(&mut self, room: RoomName, frame: &Value) -> bool {
        let channel = format!("room:{room}");
        let msg = json!([channel, frame]).encode();
        let Some(list) = self.room_subs.get_mut(&room) else {
            return true;
        };
        list.retain(|(_, tx)| tx.unbounded_send(msg.clone()).is_ok());
        if list.is_empty() {
            self.room_subs.remove(&room);
            return true;
        }
        false
    }

    pub fn publish_console(&mut self, user: UserId, logs: &[String]) {
        if logs.is_empty() {
            return;
        }
        let channel = format!("user:{}/console", format_user_id(user));
        let msg = json!([channel, { "messages": { "log": logs } }]).encode();
        if let Some(list) = self.console_subs.get_mut(&user) {
            list.retain(|(_, tx)| tx.unbounded_send(msg.clone()).is_ok());
            if list.is_empty() {
                self.console_subs.remove(&user);
            }
        }
    }
}
