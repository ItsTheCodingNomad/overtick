use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, SyncSender, sync_channel},
    },
    thread,
};

use overtick_engine::{Room, World};
use overtick_types::RoomName;
use simd_json::{OwnedValue as Value, owned::Object as Map, prelude::Writable};

use crate::{
    diff::{ObjectMap, compute_object_diff, serialize_room_objects_public},
    gzip::{gunzip, gzip},
};

/// Official `historyChunkSize`.
pub(crate) const HISTORY_CHUNK_SIZE: u32 = 20;
/// A chunk takes 1 to 5 KB, so this is an hour or two of a 4x4 map at a tick a second.
const MAX_PACKED_BYTES: usize = 64 * 1024 * 1024;

type ChunkKey = (u32, RoomName);
/// One entry a tick from the chunk's base; `None` where the room stayed as it was.
type Snapshots = Vec<Option<Room>>;

/// Room replays. A tick only copies the rooms that changed: a thread turns finished chunks into
/// JSON, which costs many times as much.
pub(crate) struct RoomHistory {
    chunks: Arc<Mutex<Chunks>>,
    finished: SyncSender<Vec<ChunkKey>>,
}

#[derive(Default)]
struct Chunks {
    recorded: BTreeMap<ChunkKey, Arc<Snapshots>>,
    packed: BTreeMap<ChunkKey, Vec<u8>>,
    packed_bytes: usize,
}

impl RoomHistory {
    pub(crate) fn start() -> io::Result<Self> {
        let chunks = Arc::new(Mutex::new(Chunks::default()));
        // Ticks faster than the packing wait for it instead of piling up snapshots.
        let (finished, inbox) = sync_channel(1);
        let shared = Arc::clone(&chunks);
        thread::Builder::new()
            .name("room-history".to_owned())
            .spawn(move || pack_finished(&shared, &inbox))?;
        Ok(Self { chunks, finished })
    }

    /// Official `history.upload` needs the full snapshot at the base and stops at the first
    /// missing tick, so a chunk only grows from its base without gaps.
    pub(crate) fn record(&self, world: &World, rooms: &BTreeSet<RoomName>) {
        let offset = world.time % HISTORY_CHUNK_SIZE;
        let base = world.time - offset;
        let finished = {
            let Ok(mut chunks) = self.chunks.lock() else {
                return;
            };
            for (&name, room) in rooms.iter().filter_map(|name| world.rooms.get_key_value(name)) {
                chunks.record_room((base, name), offset as usize, room);
            }
            if offset == 0 { chunks.recorded_before(base) } else { Vec::new() }
        };
        if !finished.is_empty() {
            let _ = self.finished.send(finished);
        }
    }

    /// The chunk's `ticks`, each keyed by its number.
    pub(crate) fn ticks(&self, room: RoomName, base: u32) -> Option<Value> {
        let key = (base, room);
        let (recorded, packed) = {
            let chunks = self.chunks.lock().ok()?;
            (chunks.recorded.get(&key).cloned(), chunks.packed.get(&key).cloned())
        };
        if let Some(snapshots) = recorded {
            return Some(render(base, &snapshots));
        }
        simd_json::to_owned_value(&mut gunzip(&packed?).ok()?).ok()
    }
}

impl Chunks {
    fn record_room(&mut self, key: ChunkKey, offset: usize, room: &Room) {
        if offset == 0 {
            self.recorded.insert(key, Arc::new(vec![Some(room.clone())]));
            return;
        }
        let Some(snapshots) = self.recorded.get_mut(&key).filter(|s| s.len() == offset) else {
            return;
        };
        let unchanged = snapshots.iter().rev().flatten().next() == Some(room);
        Arc::make_mut(snapshots).push((!unchanged).then(|| room.clone()));
    }

    fn recorded_before(&self, base: u32) -> Vec<ChunkKey> {
        self.recorded.keys().copied().take_while(|&(b, _)| b < base).collect()
    }

    fn pack(&mut self, key: ChunkKey, bytes: Vec<u8>) {
        self.recorded.remove(&key);
        self.packed_bytes += bytes.len();
        self.packed.insert(key, bytes);
        while self.packed_bytes > MAX_PACKED_BYTES
            && let Some((_, oldest)) = self.packed.pop_first()
        {
            self.packed_bytes -= oldest.len();
        }
    }
}

fn pack_finished(chunks: &Mutex<Chunks>, inbox: &Receiver<Vec<ChunkKey>>) {
    for key in inbox.iter().flatten() {
        let snapshots = chunks.lock().ok().and_then(|c| c.recorded.get(&key).cloned());
        let Some(snapshots) = snapshots else {
            continue;
        };
        let bytes = gzip(render(key.0, &snapshots).encode().as_bytes());
        if let Ok(mut chunks) = chunks.lock() {
            chunks.pack(key, bytes);
        }
    }
}

fn render(base: u32, snapshots: &Snapshots) -> Value {
    let mut before = ObjectMap::new();
    let mut ticks = Map::new();
    for (time, snapshot) in (base..).zip(snapshots) {
        let changes = snapshot.as_ref().map_or_else(Map::new, |room| {
            let objects = serialize_room_objects_public(room);
            let changes = compute_object_diff(&before, &objects);
            before = objects;
            changes
        });
        ticks.insert(time.to_string(), Value::from(changes));
    }
    Value::from(ticks)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::time::Duration;

    use overtick_types::{Creep, ObjId, Pos, RoomState, Terrain, UserId};
    use simd_json::prelude::*;

    use super::*;

    const ROOMS: i16 = 300;

    /// Every room's creep steps on odd ticks only.
    fn world_at(time: u32) -> World {
        let mut world = World::new(time);
        for x in 0..ROOMS {
            let mut room = RoomState::empty(RoomName::from_coords(x, 0), Terrain::plain());
            let id = ObjId::from_u64(u64::from(x.cast_unsigned()) + 1);
            let pos = Pos::new(5 + (time % 40).div_ceil(2) as u8, 5).unwrap();
            room.creeps.push(Creep::new(id, "c", UserId(1), pos, &[]));
            world.insert_room(room);
        }
        world
    }

    #[test]
    fn a_large_world_keeps_finished_chunks_of_every_room() {
        let history = RoomHistory::start().unwrap();
        let rooms: BTreeSet<RoomName> = (0..ROOMS).map(|x| RoomName::from_coords(x, 0)).collect();
        let (first, last) = (*rooms.first().unwrap(), *rooms.last().unwrap());
        history.record(&world_at(19), &rooms);
        for time in 20..=60 {
            history.record(&world_at(time), &rooms);
        }
        while history.chunks.lock().unwrap().packed.len() < 2 * rooms.len() {
            thread::sleep(Duration::from_millis(1));
        }

        assert!(history.ticks(first, 0).is_none(), "tick 0 is missing");
        for room in [first, last] {
            let ticks = history.ticks(room, 20).unwrap();
            let id = world_at(0).rooms[&room].creeps[0].id.to_string();
            assert_eq!(ticks.as_object().unwrap().len(), 20);
            assert_eq!(ticks["20"][id.as_str()]["x"], 15);
            assert_eq!(ticks["21"][id.as_str()], simd_json::json!({ "x": 16 }));
            assert_eq!(ticks["22"], Value::object());
            assert_eq!(history.ticks(room, 40).unwrap().as_object().unwrap().len(), 20);
            assert_eq!(history.ticks(room, 60).unwrap().as_object().unwrap().len(), 1);
        }
    }

    #[test]
    fn a_chunk_ends_at_the_first_missing_tick() {
        let history = RoomHistory::start().unwrap();
        let room = RoomName::from_coords(0, 0);
        let rooms = BTreeSet::from([room]);
        for time in [20, 21, 23, 24] {
            history.record(&world_at(time), &rooms);
        }
        assert_eq!(history.ticks(room, 20).unwrap().as_object().unwrap().len(), 2);
    }
}
