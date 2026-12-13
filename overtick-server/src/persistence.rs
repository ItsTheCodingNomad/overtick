use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    path::Path,
};

use overtick_engine::World;
use overtick_types::{
    Flag, MarketOrder, MarketTransaction, ObjId, PowerCreepAccount, RoomName, RoomState, UserId,
    UserState,
};
use redb::{Database, Key, ReadableTable, TableDefinition, Value as RedbValue};
use serde::{Deserialize, Serialize};

const META_TABLE: TableDefinition<'_, &str, &[u8]> = TableDefinition::new("world_meta");
const ROOMS_TABLE: TableDefinition<'_, i32, &[u8]> = TableDefinition::new("world_rooms");
const WASM_TABLE: TableDefinition<'_, u64, &[u8]> = TableDefinition::new("user_wasm");
const JS_TABLE: TableDefinition<'_, u64, &[u8]> = TableDefinition::new("user_js");
const MEMORY_TABLE: TableDefinition<'_, u64, &[u8]> = TableDefinition::new("user_memory");
const TOKEN_TABLE: TableDefinition<'_, &str, u64> = TableDefinition::new("auth_tokens");

const META_KEY: &str = "latest";

pub type JsModuleBundle = BTreeMap<String, String>;

#[derive(Debug, Serialize, Deserialize)]
struct WorldMeta {
    time: u32,
    active_rooms: BTreeSet<RoomName>,
    users: BTreeMap<UserId, UserState>,
    observed_rooms: BTreeMap<UserId, BTreeSet<RoomName>>,
    orders: BTreeMap<ObjId, MarketOrder>,
    transactions: Vec<MarketTransaction>,
    #[serde(default)]
    power_creeps: BTreeMap<ObjId, PowerCreepAccount>,
    #[serde(default)]
    flags: Vec<Flag>,
    #[serde(default)]
    terminal_nodes_enabled: bool,
}

const fn pack_room_key(name: RoomName) -> i32 {
    ((name.wx as i32) << 16) | (name.wy as u16 as i32)
}

#[derive(Debug)]
pub enum StorageError {
    Db(String),
    Codec(String),
}

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Db(e) => write!(f, "redb storage error: {e}"),
            Self::Codec(e) => write!(f, "snapshot codec error: {e}"),
        }
    }
}

impl std::error::Error for StorageError {}

/// ACID embedded `redb` store persisting per-room `World` snapshots (only rewriting dirty rooms),
/// auth tokens, and user Wasm / JS bot bundles.
pub struct WorldStore {
    db: Database,
}

impl fmt::Debug for WorldStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WorldStore").finish_non_exhaustive()
    }
}

impl WorldStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StorageError> {
        let db = Database::create(path).map_err(|e| StorageError::Db(e.to_string()))?;
        let tx = db.begin_write().map_err(|e| StorageError::Db(e.to_string()))?;
        {
            let _ = tx.open_table(META_TABLE).map_err(|e| StorageError::Db(e.to_string()))?;
            let _ = tx.open_table(ROOMS_TABLE).map_err(|e| StorageError::Db(e.to_string()))?;
            let _ = tx.open_table(WASM_TABLE).map_err(|e| StorageError::Db(e.to_string()))?;
            let _ = tx.open_table(JS_TABLE).map_err(|e| StorageError::Db(e.to_string()))?;
            let _ = tx.open_table(MEMORY_TABLE).map_err(|e| StorageError::Db(e.to_string()))?;
            let _ = tx.open_table(TOKEN_TABLE).map_err(|e| StorageError::Db(e.to_string()))?;
        }
        tx.commit().map_err(|e| StorageError::Db(e.to_string()))?;
        Ok(Self { db })
    }

    /// Atomically persists world metadata plus only the specified `dirty_rooms`
    /// (or all rooms when `dirty_rooms` is `None`).
    pub fn save_world(
        &self,
        world: &World,
        dirty_rooms: Option<&BTreeSet<RoomName>>,
    ) -> Result<(), StorageError> {
        let meta = WorldMeta {
            time: world.time,
            active_rooms: world.active_rooms.clone(),
            users: world.users.clone(),
            observed_rooms: world.observed_rooms.clone(),
            orders: world.orders.clone(),
            transactions: world.transactions.clone(),
            power_creeps: world.power_creeps.clone(),
            flags: world.flags.values().cloned().collect(),
            terminal_nodes_enabled: world.terminal_nodes_enabled,
        };
        let meta_bytes =
            postcard::to_allocvec(&meta).map_err(|e| StorageError::Codec(e.to_string()))?;

        let rooms_to_write: Vec<(i32, Vec<u8>)> = match dirty_rooms {
            Some(dirty) => encode_selected_rooms(world, dirty.iter().copied())?,
            None => encode_selected_rooms(world, world.rooms.keys().copied())?,
        };

        let tx = self.db.begin_write().map_err(|e| StorageError::Db(e.to_string()))?;
        {
            let mut mtbl =
                tx.open_table(META_TABLE).map_err(|e| StorageError::Db(e.to_string()))?;
            mtbl.insert(META_KEY, meta_bytes.as_slice())
                .map_err(|e| StorageError::Db(e.to_string()))?;

            let mut rtbl =
                tx.open_table(ROOMS_TABLE).map_err(|e| StorageError::Db(e.to_string()))?;
            for (key, bytes) in &rooms_to_write {
                rtbl.insert(*key, bytes.as_slice()).map_err(|e| StorageError::Db(e.to_string()))?;
            }
        }
        tx.commit().map_err(|e| StorageError::Db(e.to_string()))
    }

    pub fn load_world(&self) -> Result<Option<World>, StorageError> {
        let tx = self.db.begin_read().map_err(|e| StorageError::Db(e.to_string()))?;
        let mtbl = tx.open_table(META_TABLE).map_err(|e| StorageError::Db(e.to_string()))?;
        let Some(guard) = mtbl.get(META_KEY).map_err(|e| StorageError::Db(e.to_string()))? else {
            return Ok(None);
        };
        let meta = postcard::from_bytes::<WorldMeta>(guard.value())
            .map_err(|e| StorageError::Codec(e.to_string()))?;

        let rtbl = tx.open_table(ROOMS_TABLE).map_err(|e| StorageError::Db(e.to_string()))?;
        let mut rooms = BTreeMap::new();
        for entry in rtbl.iter().map_err(|e| StorageError::Db(e.to_string()))? {
            let (_k, v) = entry.map_err(|e| StorageError::Db(e.to_string()))?;
            let room = postcard::from_bytes::<RoomState>(v.value())
                .map_err(|e| StorageError::Codec(e.to_string()))?;
            rooms.insert(room.name, room);
        }

        let mut world = World::new(meta.time);
        world.rooms = rooms;
        world.active_rooms = meta.active_rooms;
        world.users = meta.users;
        world.observed_rooms = meta.observed_rooms;
        world.orders = meta.orders;
        world.transactions = meta.transactions;
        world.power_creeps = meta.power_creeps;
        world.flags = meta.flags.into_iter().map(|f| ((f.owner, f.name.clone()), f)).collect();
        if meta.terminal_nodes_enabled {
            world.enable_terminal_nodes();
        } else {
            overtick_engine::processor::terminal_nodes::rebuild_terminal_network(&mut world);
        }
        Ok(Some(world))
    }

    fn put_entry<'k, 'v, K, V>(
        &self,
        def: TableDefinition<'_, K, V>,
        key: K::SelfType<'k>,
        val: V::SelfType<'v>,
    ) -> Result<(), StorageError>
    where
        K: Key + 'static,
        V: RedbValue + 'static,
    {
        let tx = self.db.begin_write().map_err(|e| StorageError::Db(e.to_string()))?;
        {
            let mut tbl = tx.open_table(def).map_err(|e| StorageError::Db(e.to_string()))?;
            tbl.insert(key, val).map_err(|e| StorageError::Db(e.to_string()))?;
        }
        tx.commit().map_err(|e| StorageError::Db(e.to_string()))
    }

    fn scan_entries<K, V, T>(
        &self,
        def: TableDefinition<'_, K, V>,
        mut map: impl FnMut(K::SelfType<'_>, V::SelfType<'_>) -> T,
    ) -> Result<Vec<T>, StorageError>
    where
        K: Key + 'static,
        V: RedbValue + 'static,
    {
        let tx = self.db.begin_read().map_err(|e| StorageError::Db(e.to_string()))?;
        let tbl = tx.open_table(def).map_err(|e| StorageError::Db(e.to_string()))?;
        let mut out = Vec::new();
        for entry in tbl.iter().map_err(|e| StorageError::Db(e.to_string()))? {
            let (k, v) = entry.map_err(|e| StorageError::Db(e.to_string()))?;
            out.push(map(k.value(), v.value()));
        }
        Ok(out)
    }

    pub fn save_user_wasm(&self, user: UserId, wasm_bytes: &[u8]) -> Result<(), StorageError> {
        let tx = self.db.begin_write().map_err(|e| StorageError::Db(e.to_string()))?;
        {
            let mut wtbl =
                tx.open_table(WASM_TABLE).map_err(|e| StorageError::Db(e.to_string()))?;
            wtbl.insert(user.0, wasm_bytes).map_err(|e| StorageError::Db(e.to_string()))?;
            let mut jtbl = tx.open_table(JS_TABLE).map_err(|e| StorageError::Db(e.to_string()))?;
            let _ = jtbl.remove(user.0).map_err(|e| StorageError::Db(e.to_string()))?;
        }
        tx.commit().map_err(|e| StorageError::Db(e.to_string()))
    }

    pub fn save_user_js(&self, user: UserId, modules: &JsModuleBundle) -> Result<(), StorageError> {
        let encoded =
            postcard::to_allocvec(modules).map_err(|e| StorageError::Codec(e.to_string()))?;
        let tx = self.db.begin_write().map_err(|e| StorageError::Db(e.to_string()))?;
        {
            let mut jtbl = tx.open_table(JS_TABLE).map_err(|e| StorageError::Db(e.to_string()))?;
            jtbl.insert(user.0, encoded.as_slice()).map_err(|e| StorageError::Db(e.to_string()))?;
            let mut wtbl =
                tx.open_table(WASM_TABLE).map_err(|e| StorageError::Db(e.to_string()))?;
            let _ = wtbl.remove(user.0).map_err(|e| StorageError::Db(e.to_string()))?;
        }
        tx.commit().map_err(|e| StorageError::Db(e.to_string()))
    }

    pub fn list_user_wasms(&self) -> Result<Vec<(UserId, Vec<u8>)>, StorageError> {
        self.scan_entries(WASM_TABLE, |k, v| (UserId(k), v.to_vec()))
    }

    pub fn list_user_js(&self) -> Result<Vec<(UserId, JsModuleBundle)>, StorageError> {
        let raw = self.scan_entries(JS_TABLE, |k, v| (UserId(k), v.to_vec()))?;
        let mut out = Vec::with_capacity(raw.len());
        for (uid, bytes) in raw {
            let mods = postcard::from_bytes::<BTreeMap<String, String>>(&bytes)
                .map_err(|e| StorageError::Codec(e.to_string()))?;
            out.push((uid, mods));
        }
        Ok(out)
    }

    pub fn save_user_memory(&self, user: UserId, bytes: &[u8]) -> Result<(), StorageError> {
        self.put_entry(MEMORY_TABLE, user.0, bytes)
    }

    pub fn list_user_memories(&self) -> Result<Vec<(UserId, Vec<u8>)>, StorageError> {
        self.scan_entries(MEMORY_TABLE, |k, v| (UserId(k), v.to_vec()))
    }

    pub fn save_token(&self, token: &str, user: UserId) -> Result<(), StorageError> {
        self.put_entry(TOKEN_TABLE, token, user.0)
    }

    pub fn load_tokens(&self) -> Result<Vec<(String, UserId)>, StorageError> {
        self.scan_entries(TOKEN_TABLE, |k, v| (k.to_owned(), UserId(v)))
    }
}

fn encode_selected_rooms(
    world: &World,
    names: impl Iterator<Item = RoomName>,
) -> Result<Vec<(i32, Vec<u8>)>, StorageError> {
    let mut out = Vec::new();
    for name in names {
        if let Some(room) = world.rooms.get(&name) {
            let bytes =
                postcard::to_allocvec(room).map_err(|e| StorageError::Codec(e.to_string()))?;
            out.push((pack_room_key(name), bytes));
        }
    }
    Ok(out)
}
