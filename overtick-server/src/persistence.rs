use std::{fmt, path::Path};

use overtick_engine::World;
use overtick_types::UserId;
use redb::{Database, Key, ReadableTable, TableDefinition, Value as RedbValue};

const WORLD_TABLE: TableDefinition<'_, &str, &[u8]> = TableDefinition::new("world_state");
const WASM_TABLE: TableDefinition<'_, u64, &[u8]> = TableDefinition::new("user_wasm");
const TOKEN_TABLE: TableDefinition<'_, &str, u64> = TableDefinition::new("auth_tokens");

const WORLD_LATEST_KEY: &str = "latest";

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

/// ACID embedded `redb` store persisting atomic `World` snapshots, auth tokens, and user Wasm modules.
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
            let _ = tx.open_table(WORLD_TABLE).map_err(|e| StorageError::Db(e.to_string()))?;
            let _ = tx.open_table(WASM_TABLE).map_err(|e| StorageError::Db(e.to_string()))?;
            let _ = tx.open_table(TOKEN_TABLE).map_err(|e| StorageError::Db(e.to_string()))?;
        }
        tx.commit().map_err(|e| StorageError::Db(e.to_string()))?;
        Ok(Self { db })
    }

    pub fn save_world(&self, world: &World) -> Result<(), StorageError> {
        let bytes = postcard::to_allocvec(world).map_err(|e| StorageError::Codec(e.to_string()))?;
        let tx = self.db.begin_write().map_err(|e| StorageError::Db(e.to_string()))?;
        {
            let mut tbl =
                tx.open_table(WORLD_TABLE).map_err(|e| StorageError::Db(e.to_string()))?;
            tbl.insert(WORLD_LATEST_KEY, bytes.as_slice())
                .map_err(|e| StorageError::Db(e.to_string()))?;
        }
        tx.commit().map_err(|e| StorageError::Db(e.to_string()))
    }

    pub fn load_world(&self) -> Result<Option<World>, StorageError> {
        let tx = self.db.begin_read().map_err(|e| StorageError::Db(e.to_string()))?;
        let tbl = tx.open_table(WORLD_TABLE).map_err(|e| StorageError::Db(e.to_string()))?;
        let Some(guard) = tbl.get(WORLD_LATEST_KEY).map_err(|e| StorageError::Db(e.to_string()))?
        else {
            return Ok(None);
        };
        let world = postcard::from_bytes::<World>(guard.value())
            .map_err(|e| StorageError::Codec(e.to_string()))?;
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
        self.put_entry(WASM_TABLE, user.0, wasm_bytes)
    }

    pub fn list_user_wasms(&self) -> Result<Vec<(UserId, Vec<u8>)>, StorageError> {
        self.scan_entries(WASM_TABLE, |k, v| (UserId(k), v.to_vec()))
    }

    pub fn save_token(&self, token: &str, user: UserId) -> Result<(), StorageError> {
        self.put_entry(TOKEN_TABLE, token, user.0)
    }

    pub fn load_tokens(&self) -> Result<Vec<(String, UserId)>, StorageError> {
        self.scan_entries(TOKEN_TABLE, |k, v| (k.to_owned(), UserId(v)))
    }
}
