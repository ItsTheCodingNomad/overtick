use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Instant,
};

use overtick_engine::{
    ChainedMod, IntentSink, IntentValidationCtx, RuleMod, Season12Mod, UnlimitedMeter, World,
    WorldDirectorMod, WorldSnapshot, validate_intent,
};
use overtick_runtime_v8::{ForeignSegment, JsModule, V8BotWorker, V8SandboxConfig};
use overtick_runtime_wasm::{SandboxConfig, WasmBotInstance, WasmEngine};
use overtick_types::{
    GlobalIntent, Intent, Pos, ResourceType, RoomName, RoomStatusKind, Store, Structure,
    StructureData, StructureType, TileTerrain, UserId,
    constants::{
        CONTROLLER_DOWNGRADE, RAW_MEMORY_MAX_BYTES, SAFE_MODE_DURATION, SPAWN_ENERGY_CAPACITY,
        SPAWN_HITS,
    },
    power::POWER_CREEP_SPAWN_COOLDOWN_TICKS,
};
use simd_json::{OwnedValue as Value, ValueBuilder, owned::Object as Map};
use thiserror::Error;

use crate::{
    auth,
    diff::{
        ObjectMap, RoomDiffTracker, collect_room_users, compute_object_diff, private_says_for_user,
        serialize_room_flags_for_user, serialize_room_map2, serialize_room_objects,
        serialize_room_objects_for_viewer, serialize_room_objects_public,
    },
    hub::{ClientTx, SubscriptionHub, UserRoomOverlay},
    persistence::{PersistedUserSegments, StorageError, UserCodeBranches, WorldStore},
};

#[derive(Debug, Error)]
pub enum ServerError {
    #[error("storage error: {0}")]
    Storage(#[from] StorageError),
    #[error("wasm runtime error: {0}")]
    Wasm(#[from] overtick_runtime_wasm::WasmError),
    #[error("v8 runtime error: {0}")]
    V8(#[from] overtick_runtime_v8::V8Error),
    #[error("server I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("failed to bind {addr}: {source}")]
    Bind {
        addr: std::net::SocketAddr,
        #[source]
        source: std::io::Error,
    },
    #[error("JS modules bundle must contain a `main` module")]
    MissingMainModule,
    #[error("invalid branch name")]
    InvalidBranchName,
    #[error("branch not found")]
    BranchNotFound,
    #[error("cannot delete active branch")]
    CannotDeleteActiveBranch,
    #[error("username must be 1..=32 characters")]
    InvalidUsername,
    #[error("user already exists")]
    UserAlreadyExists,
    #[error("invalid username or password")]
    InvalidCredentials,
    #[error("password must not be empty")]
    WeakPassword,
    #[error("memory exceeds 2 MB limit")]
    MemoryTooLarge,
    #[error("spawn name must be 1..=32 characters")]
    InvalidSpawnName,
    #[error("spawn position must be inside 2..=47")]
    InvalidSpawnPosition,
    #[error("invalid intent: {0:?}")]
    InvalidIntent(overtick_types::ErrorCode),
    #[error("user already has a spawn")]
    SpawnAlreadyExists,
    #[error("room not found")]
    RoomNotFound,
    #[error("cannot place spawn on wall")]
    SpawnOnWall,
    #[error("cannot place spawn on occupied tile")]
    SpawnPositionOccupied,
    #[error("cannot place spawn in closed room")]
    RoomClosed,
    #[error("room has no claimable controller")]
    NoClaimableController,
    #[error("invalid flag name")]
    InvalidFlagName,
    #[error("flag limit reached")]
    FlagLimitReached,
    #[error("world lock poisoned")]
    LockPoisoned,
}

#[derive(Debug, Clone)]
pub struct UserMessage {
    pub id: String,
    pub sender: UserId,
    pub recipient: UserId,
    pub date_ms: u64,
    pub text: String,
    pub unread: bool,
}

#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub sandbox: SandboxConfig,
    pub v8_sandbox: V8SandboxConfig,
    /// Save an atomic `redb` world snapshot every `snapshot_interval` ticks (`0` disables periodic saves).
    pub snapshot_interval: u32,
    /// Enable the deterministic ecosystem spawner (`PowerBank`, `Deposit`, `InvaderCore`, `Invader`).
    pub enable_director: bool,
    /// Enable optional Season 12 rules (`no_portals`, `npc_market_only`, `own_terminals_only`, `highway_keepers`).
    pub enable_season12: bool,
    pub welcome_text: String,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            sandbox: SandboxConfig::default(),
            v8_sandbox: V8SandboxConfig::default(),
            snapshot_interval: 20,
            enable_director: false,
            enable_season12: false,
            welcome_text: "Welcome to overtick Screeps server".to_owned(),
        }
    }
}

pub enum SeatedBot {
    Wasm(Box<WasmBotInstance>),
    V8(V8BotWorker),
    Native(Box<dyn overtick_engine::Bot + Send>),
}

impl std::fmt::Debug for SeatedBot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Wasm(_) => f.write_str("SeatedBot::Wasm"),
            Self::V8(_) => f.write_str("SeatedBot::V8"),
            Self::Native(_) => f.write_str("SeatedBot::Native"),
        }
    }
}

/// Thread-safe shared server kernel bridging the deterministic engine, Wasmtime sandboxes,
/// on-demand JSON room diffs, HTTP/WebSocket handlers, and `redb` persistence.
#[derive(Clone)]
pub struct ServerState {
    inner: Arc<ServerInner>,
}

impl std::fmt::Debug for ServerState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServerState").field("time", &self.time()).finish()
    }
}

#[derive(Default)]
struct UserTickLogs {
    logs: Vec<String>,
    results: Vec<String>,
    errors: Vec<String>,
}

type RoomIntentsMap = BTreeMap<RoomName, Vec<(UserId, Intent)>>;
type GlobalIntentsVec = Vec<(UserId, GlobalIntent)>;

#[derive(Default)]
struct RoomHistoryChunk {
    last_snapshot: ObjectMap,
    ticks: BTreeMap<u32, Value>,
}
#[derive(Default)]
struct BotTickBatch {
    room_intents: RoomIntentsMap,
    global_intents: GlobalIntentsVec,
    logs_by_user: BTreeMap<UserId, UserTickLogs>,
    cpu_by_user: BTreeMap<UserId, (f64, usize)>,
    bucket_by_user: BTreeMap<UserId, f64>,
    visuals: BTreeMap<UserId, BTreeMap<String, String>>,
    map_visuals: BTreeMap<UserId, String>,
    updated_memories: BTreeMap<UserId, Vec<u8>>,
    updated_segments: BTreeMap<UserId, BTreeMap<u8, String>>,
    updated_active_segments: BTreeMap<UserId, Vec<u8>>,
    updated_public_segments: BTreeMap<UserId, Vec<u8>>,
    updated_default_public_segments: BTreeMap<UserId, Option<u8>>,
    updated_foreign_requests: BTreeMap<UserId, (String, Option<u8>)>,
}

struct ServerInner {
    config: ServerConfig,
    wasm_engine: WasmEngine,
    world: RwLock<World>,
    bots: Mutex<BTreeMap<UserId, SeatedBot>>,
    user_branches: RwLock<BTreeMap<UserId, UserCodeBranches>>,
    user_memories: RwLock<BTreeMap<UserId, Vec<u8>>>,
    user_segments: RwLock<BTreeMap<UserId, BTreeMap<u8, String>>>,
    user_active_segments: RwLock<BTreeMap<UserId, Vec<u8>>>,
    user_public_segments: RwLock<BTreeMap<UserId, BTreeSet<u8>>>,
    user_default_public_segment: RwLock<BTreeMap<UserId, u8>>,
    user_foreign_requests: RwLock<BTreeMap<UserId, (String, Option<u8>)>>,
    room_visuals: RwLock<BTreeMap<UserId, BTreeMap<String, String>>>,
    map_visuals: RwLock<BTreeMap<UserId, String>>,
    last_client_room_visuals: Mutex<BTreeMap<(u64, RoomName), String>>,
    last_client_room_flags: Mutex<BTreeMap<(u64, RoomName), String>>,
    last_client_private_says: Mutex<BTreeMap<(u64, RoomName), BTreeMap<String, Value>>>,
    last_user_map_visuals: Mutex<BTreeMap<UserId, String>>,
    tokens: RwLock<BTreeMap<String, UserId>>,
    passwords: RwLock<BTreeMap<UserId, [u8; 48]>>,
    emails: RwLock<BTreeMap<String, UserId>>,
    user_badges: RwLock<BTreeMap<UserId, Value>>,
    user_notify_prefs: RwLock<BTreeMap<UserId, Value>>,
    branch_timestamps: RwLock<BTreeMap<(UserId, String), u64>>,
    messages: Mutex<Vec<UserMessage>>,
    next_message_seq: AtomicU64,
    room_history: Mutex<BTreeMap<(u32, RoomName), RoomHistoryChunk>>,
    hub: Mutex<SubscriptionHub>,
    diffs: Mutex<RoomDiffTracker>,
    recent_logs: Mutex<BTreeMap<UserId, Vec<String>>>,
    pending_console: Mutex<BTreeMap<UserId, Vec<String>>>,
    pending_ui_intents: Mutex<RoomIntentsMap>,
    dirty_rooms: Mutex<BTreeSet<RoomName>>,
    dirty_memories: Mutex<BTreeSet<UserId>>,
    dirty_segments: Mutex<BTreeSet<UserId>>,
    last_tick_ms: AtomicU64,
    last_tick_at: Mutex<Option<Instant>>,
    persisted_once: AtomicBool,
    store: Option<Mutex<WorldStore>>,
}

impl ServerState {
    pub fn new(
        initial_world: World,
        store: Option<WorldStore>,
        config: ServerConfig,
    ) -> Result<Self, ServerError> {
        let wasm_engine = WasmEngine::new()?;
        let mut world = initial_world;
        let mut tokens = BTreeMap::new();
        let mut passwords = BTreeMap::new();
        let mut emails = BTreeMap::new();
        let mut bots = BTreeMap::new();
        let mut user_branches = BTreeMap::new();
        let mut user_memories = BTreeMap::new();
        let mut user_segments = BTreeMap::new();
        let mut user_active_segments = BTreeMap::new();
        let mut user_public_segments = BTreeMap::new();
        let mut user_default_public_segment = BTreeMap::new();
        let mut user_foreign_requests = BTreeMap::new();

        let mut loaded_from_db = false;
        if let Some(ref db) = store {
            if let Some(saved) = db.load_world()? {
                world = saved;
                loaded_from_db = true;
            }
            for (tok, uid) in db.load_tokens()? {
                tokens.insert(tok, uid);
            }
            for (uid, rec) in db.list_passwords()? {
                passwords.insert(uid, rec);
            }
            for (email, uid) in db.list_emails()? {
                emails.insert(email, uid);
            }
            for (uid, mem) in db.list_user_memories()? {
                user_memories.insert(uid, mem);
            }
            load_persisted_segments(
                db,
                &mut user_segments,
                &mut user_active_segments,
                &mut user_public_segments,
                &mut user_default_public_segment,
                &mut user_foreign_requests,
            )?;
            reload_persisted_bots(
                db,
                &wasm_engine,
                &config,
                &world,
                &mut bots,
                &mut user_branches,
            )?;
            seed_all_v8_segments(&bots, &user_segments, &user_active_segments);
        }

        Ok(Self {
            inner: Arc::new(ServerInner {
                config,
                wasm_engine,
                world: RwLock::new(world),
                bots: Mutex::new(bots),
                user_branches: RwLock::new(user_branches),
                user_memories: RwLock::new(user_memories),
                user_segments: RwLock::new(user_segments),
                user_active_segments: RwLock::new(user_active_segments),
                user_public_segments: RwLock::new(user_public_segments),
                user_default_public_segment: RwLock::new(user_default_public_segment),
                user_foreign_requests: RwLock::new(user_foreign_requests),
                room_visuals: RwLock::new(BTreeMap::new()),
                map_visuals: RwLock::new(BTreeMap::new()),
                last_client_room_visuals: Mutex::new(BTreeMap::new()),
                last_client_room_flags: Mutex::new(BTreeMap::new()),
                last_client_private_says: Mutex::new(BTreeMap::new()),
                last_user_map_visuals: Mutex::new(BTreeMap::new()),
                tokens: RwLock::new(tokens),
                passwords: RwLock::new(passwords),
                emails: RwLock::new(emails),
                user_badges: RwLock::new(BTreeMap::new()),
                user_notify_prefs: RwLock::new(BTreeMap::new()),
                branch_timestamps: RwLock::new(BTreeMap::new()),
                messages: Mutex::new(Vec::new()),
                next_message_seq: AtomicU64::new(1),
                room_history: Mutex::new(BTreeMap::new()),
                hub: Mutex::new(SubscriptionHub::default()),
                diffs: Mutex::new(RoomDiffTracker::default()),
                recent_logs: Mutex::new(BTreeMap::new()),
                pending_console: Mutex::new(BTreeMap::new()),
                pending_ui_intents: Mutex::new(BTreeMap::new()),
                dirty_rooms: Mutex::new(BTreeSet::new()),
                dirty_memories: Mutex::new(BTreeSet::new()),
                dirty_segments: Mutex::new(BTreeSet::new()),
                last_tick_ms: AtomicU64::new(200),
                last_tick_at: Mutex::new(None),
                persisted_once: AtomicBool::new(loaded_from_db),
                store: store.map(Mutex::new),
            }),
        })
    }

    #[must_use]
    pub fn config(&self) -> &ServerConfig {
        &self.inner.config
    }

    #[must_use]
    pub fn time(&self) -> u32 {
        self.inner.world.read().map_or(0, |w| w.time)
    }

    #[must_use]
    pub fn last_tick_duration_ms(&self) -> u64 {
        self.inner.last_tick_ms.load(Ordering::Relaxed)
    }

    pub fn with_world<T>(&self, f: impl FnOnce(&World) -> T) -> Option<T> {
        self.inner.world.read().ok().map(|w| f(&w))
    }

    #[must_use]
    pub fn world_clone(&self) -> World {
        self.inner.world.read().map_or_default(|w| w.clone())
    }

    /// Replaces the server's live world state from an external simulator driver
    /// (e.g. a native `--watch` soak loop) and pushes incremental diffs to subscribed clients.
    pub fn sync_world_snapshot(&self, snapshot: World) {
        let time = snapshot.time;
        if let Ok(mut world) = self.inner.world.write() {
            let mut touched: BTreeSet<RoomName> = world.rooms.keys().copied().collect();
            touched.extend(snapshot.rooms.keys().copied());
            *world = snapshot;
            if let Ok(mut dirty) = self.inner.dirty_rooms.lock() {
                dirty.extend(touched);
            }
        }
        self.publish_observed_room_diffs(time);
    }

    pub fn seat_native_bot(
        &self,
        user: UserId,
        username: &str,
        bot: Box<dyn overtick_engine::Bot + Send>,
    ) {
        if let Ok(mut world) = self.inner.world.write() {
            world.register_user(user, username);
        }
        if let Ok(mut bots) = self.inner.bots.lock() {
            bots.insert(user, SeatedBot::Native(bot));
        }
    }

    pub fn upload_user_wasm(&self, user: UserId, wasm_bytes: &[u8]) -> Result<(), ServerError> {
        let module = self.inner.wasm_engine.compile(wasm_bytes)?;
        let inst = module.instantiate(self.inner.config.sandbox)?;
        if let Ok(mut bots) = self.inner.bots.lock() {
            bots.insert(user, SeatedBot::Wasm(Box::new(inst)));
        }
        if let Ok(mut map) = self.inner.user_branches.write() {
            map.remove(&user);
        }
        if let Some(ref db_lock) = self.inner.store
            && let Ok(db) = db_lock.lock()
        {
            db.save_user_wasm(user, wasm_bytes)?;
        }
        if let Ok(mut hub) = self.inner.hub.lock() {
            let ts_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0u64, |d| d.as_millis() as u64);
            hub.publish_code(user, ts_ms);
        }
        Ok(())
    }

    pub fn upload_user_js(
        &self,
        user: UserId,
        modules: &BTreeMap<String, String>,
    ) -> Result<(), ServerError> {
        let bundle: BTreeMap<String, JsModule> =
            modules.iter().map(|(k, v)| (k.clone(), JsModule::Text(v.clone()))).collect();
        self.upload_user_js_bundle(user, &bundle)
    }

    pub fn upload_user_js_bundle(
        &self,
        user: UserId,
        modules: &BTreeMap<String, JsModule>,
    ) -> Result<(), ServerError> {
        let active = self.active_branch_name(user);
        self.upload_user_js_branch(user, &active, modules)
    }

    pub fn upload_user_js_branch(
        &self,
        user: UserId,
        branch: &str,
        modules: &BTreeMap<String, JsModule>,
    ) -> Result<(), ServerError> {
        let patch: BTreeMap<String, Option<JsModule>> =
            modules.iter().map(|(k, v)| (k.clone(), Some(v.clone()))).collect();
        self.upload_user_js_branch_patch(user, branch, &patch)
    }

    pub fn upload_user_js_branch_patch(
        &self,
        user: UserId,
        branch: &str,
        patch: &BTreeMap<String, Option<JsModule>>,
    ) -> Result<(), ServerError> {
        let bname = validate_branch_name(branch)?;
        let (is_active, merged, snapshot) = {
            let mut map =
                self.inner.user_branches.write().map_err(|_| ServerError::LockPoisoned)?;
            let entry = map.entry(user).or_insert_with(|| UserCodeBranches {
                active_branch: bname.to_owned(),
                branches: BTreeMap::new(),
            });
            if entry.active_branch.is_empty() {
                entry.active_branch = bname.to_owned();
            }
            let mut next = BTreeMap::new();
            for (k, v) in patch {
                if let Some(m) = v {
                    next.insert(k.clone(), m.clone());
                }
            }
            entry.branches.insert(bname.to_owned(), next.clone());
            (entry.active_branch == bname, next, entry.clone())
        };
        let ts_ms = now_epoch_ms();
        if let Ok(mut ts) = self.inner.branch_timestamps.write() {
            ts.insert((user, bname.to_owned()), ts_ms);
        }
        if is_active {
            self.seat_active_js_branch(user, &merged)?;
        }
        self.persist_and_notify_js_branch(user, is_active, &merged, &snapshot, ts_ms)?;
        Ok(())
    }

    fn seat_active_js_branch(
        &self,
        user: UserId,
        merged: &BTreeMap<String, JsModule>,
    ) -> Result<(), ServerError> {
        if matches!(merged.get("main"), Some(JsModule::Text(_))) {
            let inst = V8BotWorker::spawn_bundle(merged.clone(), self.inner.config.v8_sandbox)?;
            self.seed_worker_state(user, &inst);
            if let Ok(mut bots) = self.inner.bots.lock() {
                bots.insert(user, SeatedBot::V8(inst));
            }
        } else if let Ok(mut bots) = self.inner.bots.lock() {
            bots.remove(&user);
        }
        Ok(())
    }

    fn persist_and_notify_js_branch(
        &self,
        user: UserId,
        is_active: bool,
        merged: &BTreeMap<String, JsModule>,
        snapshot: &UserCodeBranches,
        ts_ms: u64,
    ) -> Result<(), ServerError> {
        if let Some(ref db_lock) = self.inner.store
            && let Ok(db) = db_lock.lock()
        {
            db.save_user_branches(user, snapshot)?;
            if is_active {
                db.save_user_js(user, merged)?;
            }
        }
        if let Ok(mut hub) = self.inner.hub.lock() {
            hub.publish_code(user, ts_ms);
        }
        Ok(())
    }

    #[must_use]
    pub fn branch_timestamp(&self, user: UserId, branch: &str) -> u64 {
        self.inner
            .branch_timestamps
            .read()
            .ok()
            .and_then(|m| m.get(&(user, branch.to_owned())).copied())
            .unwrap_or(0)
    }

    #[must_use]
    pub fn active_branch_name(&self, user: UserId) -> String {
        self.inner
            .user_branches
            .read()
            .ok()
            .and_then(|m| m.get(&user).map(|b| b.active_branch.clone()))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "default".to_owned())
    }

    #[must_use]
    pub fn user_branches_info(&self, user: UserId) -> (String, Vec<String>) {
        let Ok(map) = self.inner.user_branches.read() else {
            return ("default".to_owned(), vec!["default".to_owned()]);
        };
        match map.get(&user) {
            Some(entry) if !entry.branches.is_empty() => {
                (entry.active_branch.clone(), entry.branches.keys().cloned().collect())
            }
            _ => ("default".to_owned(), vec!["default".to_owned()]),
        }
    }

    #[must_use]
    pub fn user_js_branch_modules(
        &self,
        user: UserId,
        branch: Option<&str>,
    ) -> (String, BTreeMap<String, JsModule>) {
        let Ok(map) = self.inner.user_branches.read() else {
            return ("default".to_owned(), BTreeMap::new());
        };
        let Some(entry) = map.get(&user) else {
            return (branch.unwrap_or("default").to_owned(), BTreeMap::new());
        };
        let target = branch.unwrap_or(&entry.active_branch);
        let mods = entry.branches.get(target).cloned().unwrap_or_default();
        (target.to_owned(), mods)
    }

    pub fn clone_user_branch(
        &self,
        user: UserId,
        src_branch: Option<&str>,
        new_name: &str,
        default_modules: Option<BTreeMap<String, JsModule>>,
    ) -> Result<(), ServerError> {
        let dst = validate_branch_name(new_name)?.to_owned();
        let snapshot = {
            let mut map =
                self.inner.user_branches.write().map_err(|_| ServerError::LockPoisoned)?;
            let entry = map.entry(user).or_insert_with(|| UserCodeBranches {
                active_branch: "default".to_owned(),
                branches: BTreeMap::new(),
            });
            let mods = if let Some(src) = src_branch.filter(|s| !s.is_empty()) {
                entry.branches.get(src).cloned().ok_or(ServerError::BranchNotFound)?
            } else {
                default_modules.unwrap_or_else(|| {
                    let mut m = BTreeMap::new();
                    m.insert(
                        "main".to_owned(),
                        JsModule::Text("module.exports.loop = function() {};".to_owned()),
                    );
                    m
                })
            };
            entry.branches.insert(dst.clone(), mods);
            entry.clone()
        };
        if let Ok(mut ts) = self.inner.branch_timestamps.write() {
            ts.insert((user, dst), now_epoch_ms());
        }
        if let Some(ref db_lock) = self.inner.store
            && let Ok(db) = db_lock.lock()
        {
            db.save_user_branches(user, &snapshot)?;
        }
        Ok(())
    }

    pub fn delete_user_branch(&self, user: UserId, branch: &str) -> Result<(), ServerError> {
        let snapshot = {
            let mut map =
                self.inner.user_branches.write().map_err(|_| ServerError::LockPoisoned)?;
            let entry = map.get_mut(&user).ok_or(ServerError::BranchNotFound)?;
            if entry.active_branch == branch {
                return Err(ServerError::CannotDeleteActiveBranch);
            }
            if entry.branches.remove(branch).is_none() {
                return Err(ServerError::BranchNotFound);
            }
            entry.clone()
        };
        if let Some(ref db_lock) = self.inner.store
            && let Ok(db) = db_lock.lock()
        {
            db.save_user_branches(user, &snapshot)?;
        }
        Ok(())
    }

    pub fn set_active_branch(&self, user: UserId, branch: &str) -> Result<(), ServerError> {
        let (modules, snapshot) = {
            let mut map =
                self.inner.user_branches.write().map_err(|_| ServerError::LockPoisoned)?;
            let entry = map.get_mut(&user).ok_or(ServerError::BranchNotFound)?;
            let mods = entry.branches.get(branch).cloned().ok_or(ServerError::BranchNotFound)?;
            entry.active_branch = branch.to_owned();
            (mods, entry.clone())
        };
        let inst = V8BotWorker::spawn_bundle(modules.clone(), self.inner.config.v8_sandbox)?;
        self.seed_worker_state(user, &inst);
        if let Ok(mut bots) = self.inner.bots.lock() {
            bots.insert(user, SeatedBot::V8(inst));
        }
        if let Some(ref db_lock) = self.inner.store
            && let Ok(db) = db_lock.lock()
        {
            db.save_user_branches(user, &snapshot)?;
            db.save_user_js(user, &modules)?;
        }
        if let Ok(mut hub) = self.inner.hub.lock() {
            hub.publish_active_branch(user, branch);
        }
        Ok(())
    }

    fn seed_worker_state(&self, user: UserId, worker: &V8BotWorker) {
        let segs = self
            .inner
            .user_segments
            .read()
            .ok()
            .and_then(|m| m.get(&user).cloned())
            .unwrap_or_default();
        let active =
            self.inner.user_active_segments.read().ok().and_then(|m| m.get(&user).cloned());
        if !segs.is_empty() || active.is_some() {
            worker.sync_segments(segs, active);
        }
        if let Ok(world) = self.inner.world.read()
            && let Some(u) = world.users.get(&user)
        {
            worker.set_cpu_bucket(f64::from(u.cpu_bucket_milli) / 1000.0);
        }
    }

    fn issue_token(&self, user_id: UserId) -> Result<String, ServerError> {
        let token = auth::generate_token();
        if let Ok(mut tokens) = self.inner.tokens.write() {
            tokens.insert(token.clone(), user_id);
        }
        if let Some(ref db_lock) = self.inner.store
            && let Ok(db) = db_lock.lock()
        {
            db.save_token(&token, user_id)?;
        }
        Ok(token)
    }

    /// Registers a new user with a salted PBKDF2 password hash and returns `(UserId, token)`.
    pub fn register_user_with_password(
        &self,
        username: &str,
        password: &str,
    ) -> Result<(UserId, String), ServerError> {
        self.register_user_with_password_and_email(username, None, password)
    }

    /// Registers a new user with optional email + salted PBKDF2 password hash, committing
    /// `META_TABLE`, password, email, and auth token atomically in a single `redb` transaction.
    pub fn register_user_with_password_and_email(
        &self,
        username: &str,
        email: Option<&str>,
        password: &str,
    ) -> Result<(UserId, String), ServerError> {
        let trimmed = username.trim();
        if trimmed.is_empty() || trimmed.len() > 32 {
            return Err(ServerError::InvalidUsername);
        }
        if password.is_empty() {
            return Err(ServerError::WeakPassword);
        }
        let email_norm =
            email.map(str::trim).filter(|e| !e.is_empty()).map(str::to_ascii_lowercase);
        if let Some(ref em) = email_norm
            && self.inner.emails.read().is_ok_and(|m| m.contains_key(em))
        {
            return Err(ServerError::UserAlreadyExists);
        }
        let (user_id, world_snap) = {
            let mut world = self.inner.world.write().map_err(|_| ServerError::LockPoisoned)?;
            if world.users.values().any(|u| u.username.eq_ignore_ascii_case(trimmed)) {
                return Err(ServerError::UserAlreadyExists);
            }
            let next_id = world.users.keys().map(|u| u.0).max().unwrap_or(9).max(9) + 1;
            let uid = UserId(next_id);
            world.register_user(uid, trimmed);
            (uid, world.clone())
        };
        let record = auth::hash_password(password);
        let token = auth::generate_token();
        self.persist_new_user_atomic(
            &world_snap,
            user_id,
            Some(&record),
            email_norm.as_deref(),
            &token,
        )?;
        self.store_registered_credentials(user_id, record, email_norm, token.clone());
        Ok((user_id, token))
    }

    fn persist_new_user_atomic(
        &self,
        world_snap: &World,
        user_id: UserId,
        password_record: Option<&[u8; 48]>,
        email_lower: Option<&str>,
        token: &str,
    ) -> Result<(), ServerError> {
        let Some(ref db_lock) = self.inner.store else {
            return Ok(());
        };
        let Ok(db) = db_lock.lock() else {
            return Err(ServerError::LockPoisoned);
        };
        let already_persisted = self.inner.persisted_once.load(Ordering::Acquire);
        let dirty = if already_persisted {
            Some(take_set(&self.inner.dirty_rooms))
        } else {
            if let Ok(mut d) = self.inner.dirty_rooms.lock() {
                d.clear();
            }
            None
        };
        if let Err(err) = db.save_new_user_atomic(
            world_snap,
            dirty.as_ref(),
            user_id,
            password_record,
            email_lower,
            token,
        ) {
            if let Some(d) = dirty {
                extend_set(&self.inner.dirty_rooms, d);
            }
            return Err(err.into());
        }
        self.inner.persisted_once.store(true, Ordering::Release);
        Ok(())
    }

    fn store_registered_credentials(
        &self,
        user_id: UserId,
        record: [u8; 48],
        email_norm: Option<String>,
        token: String,
    ) {
        if let Ok(mut pws) = self.inner.passwords.write() {
            pws.insert(user_id, record);
        }
        if let Some(em) = email_norm
            && let Ok(mut ems) = self.inner.emails.write()
        {
            ems.insert(em, user_id);
        }
        if let Ok(mut tokens) = self.inner.tokens.write() {
            tokens.insert(token, user_id);
        }
    }

    /// Authenticates an existing user against their stored password hash and returns `(UserId, token)`.
    pub fn signin_with_password(
        &self,
        username: &str,
        password: &str,
    ) -> Result<(UserId, String), ServerError> {
        let uid =
            self.authenticate_basic(username, password).ok_or(ServerError::InvalidCredentials)?;
        let token = self.issue_token(uid)?;
        Ok((uid, token))
    }

    /// Verifies HTTP Basic Auth (`username` or `email`, `password`) against stored password hashes.
    #[must_use]
    pub fn authenticate_basic(&self, username: &str, password: &str) -> Option<UserId> {
        let trimmed = username.trim();
        let uid = {
            let world = self.inner.world.read().ok()?;
            world.users.values().find(|u| u.username.eq_ignore_ascii_case(trimmed)).map(|u| u.id)
        }
        .or_else(|| {
            let lower = trimmed.to_ascii_lowercase();
            self.inner.emails.read().ok()?.get(&lower).copied()
        })?;
        let record = self.inner.passwords.read().ok()?.get(&uid).copied()?;
        auth::verify_password(password, &record).then_some(uid)
    }

    #[must_use]
    pub fn email_exists(&self, email: &str) -> bool {
        let lower = email.trim().to_ascii_lowercase();
        self.inner.emails.read().is_ok_and(|m| m.contains_key(&lower))
    }

    /// Sets or updates a user's password hash (useful when seeding pre-registered accounts).
    pub fn set_user_password(&self, user: UserId, password: &str) -> Result<(), ServerError> {
        if password.is_empty() {
            return Err(ServerError::WeakPassword);
        }
        let record = auth::hash_password(password);
        if let Ok(mut pws) = self.inner.passwords.write() {
            pws.insert(user, record);
        }
        if let Some(ref db_lock) = self.inner.store
            && let Ok(db) = db_lock.lock()
        {
            db.save_password(user, &record)?;
        }
        Ok(())
    }

    /// Registers a new user (or signs in an existing username in Rust harness/test code)
    /// and returns `(UserId, random_token)`.
    pub fn register_or_signin(&self, username: &str) -> Result<(UserId, String), ServerError> {
        self.register_or_signin_inner(username, false)
    }

    /// Signs in or creates a passwordless Steam-mapped account, refusing to bypass password auth
    /// on any account that already has a password set.
    pub fn signin_steam_user(&self, username: &str) -> Result<(UserId, String), ServerError> {
        self.register_or_signin_inner(username, true)
    }

    fn register_or_signin_inner(
        &self,
        username: &str,
        reject_password_account: bool,
    ) -> Result<(UserId, String), ServerError> {
        let trimmed = username.trim();
        if trimmed.is_empty() || trimmed.len() > 32 {
            return Err(ServerError::InvalidUsername);
        }
        let (user_id, created_snap) = {
            let mut world = self.inner.world.write().map_err(|_| ServerError::LockPoisoned)?;
            if let Some(existing) =
                world.users.values().find(|u| u.username.eq_ignore_ascii_case(trimmed))
            {
                (existing.id, None)
            } else {
                let next_id = world.users.keys().map(|u| u.0).max().unwrap_or(9).max(9) + 1;
                let uid = UserId(next_id);
                world.register_user(uid, trimmed);
                (uid, Some(world.clone()))
            }
        };
        if reject_password_account
            && created_snap.is_none()
            && self.inner.passwords.read().is_ok_and(|pws| pws.contains_key(&user_id))
        {
            return Err(ServerError::InvalidCredentials);
        }
        if let Some(world_snap) = created_snap {
            let token = auth::generate_token();
            self.persist_new_user_atomic(&world_snap, user_id, None, None, &token)?;
            if let Ok(mut tokens) = self.inner.tokens.write() {
                tokens.insert(token.clone(), user_id);
            }
            return Ok((user_id, token));
        }
        let token = self.issue_token(user_id)?;
        Ok((user_id, token))
    }

    #[must_use]
    pub fn authenticate(&self, token: &str) -> Option<UserId> {
        self.inner.tokens.read().ok()?.get(token).copied()
    }

    /// Authenticates strictly by `X-Token` (matching official `@screeps/backend` `passport-token`,
    /// where clients frequently send `X-Username: <token>` or an email/user id).
    #[must_use]
    pub fn authenticate_with_username(
        &self,
        token: &str,
        _expected_username: Option<&str>,
    ) -> Option<UserId> {
        self.authenticate(token)
    }

    #[must_use]
    pub fn room_terrain_encoded(&self, room: RoomName) -> Option<String> {
        let world = self.inner.world.read().ok()?;
        world.rooms.get(&room).map(|r| r.terrain.to_screeps_str())
    }

    #[must_use]
    pub fn room_objects_json(&self, room: RoomName) -> Option<Vec<Value>> {
        let world = self.inner.world.read().ok()?;
        let state = world.rooms.get(&room)?;
        Some(serialize_room_objects(state).into_values().collect())
    }

    #[must_use]
    pub fn room_objects_and_users(&self, room: RoomName) -> Option<(Vec<Value>, Map)> {
        self.room_objects_and_users_for_viewer(room, None)
    }

    #[must_use]
    pub fn room_objects_and_users_for_viewer(
        &self,
        room: RoomName,
        viewer: Option<UserId>,
    ) -> Option<(Vec<Value>, Map)> {
        let world = self.inner.world.read().ok()?;
        let state = world.rooms.get(&room)?;
        let objects = serialize_room_objects_for_viewer(state, viewer).into_values().collect();
        let users = collect_room_users(&world, state);
        Some((objects, users))
    }

    #[must_use]
    pub fn recent_logs(&self, user: UserId) -> Vec<String> {
        self.inner.recent_logs.lock().ok().and_then(|m| m.get(&user).cloned()).unwrap_or_default()
    }

    pub fn queue_console(&self, user: UserId, expression: String) {
        if let Ok(mut q) = self.inner.pending_console.lock() {
            let entry = q.entry(user).or_default();
            if entry.len() < 32 {
                entry.push(expression);
            }
        }
    }

    fn take_console_queue(&self, user: UserId) -> Vec<String> {
        self.inner.pending_console.lock().ok().and_then(|mut q| q.remove(&user)).unwrap_or_default()
    }

    #[must_use]
    pub fn raw_memory(&self, user: UserId) -> Vec<u8> {
        self.inner.user_memories.read().ok().and_then(|m| m.get(&user).cloned()).unwrap_or_default()
    }

    pub fn set_raw_memory(&self, user: UserId, bytes: Vec<u8>) -> Result<(), ServerError> {
        if bytes.len() > RAW_MEMORY_MAX_BYTES {
            return Err(ServerError::MemoryTooLarge);
        }
        let mut updates = BTreeMap::new();
        updates.insert(user, bytes);
        self.apply_updated_memories(updates);
        Ok(())
    }

    #[must_use]
    pub fn get_user_segment(&self, user: UserId, segment: u8) -> Option<String> {
        self.inner.user_segments.read().ok()?.get(&user)?.get(&segment).cloned()
    }

    pub fn set_user_segment(
        &self,
        user: UserId,
        segment: u8,
        data: Option<String>,
    ) -> Result<(), ServerError> {
        if segment >= 100 || data.as_ref().is_some_and(|d| d.encode_utf16().count() > 100 * 1024) {
            return Err(ServerError::MemoryTooLarge);
        }
        if let Ok(bots) = self.inner.bots.lock()
            && let Some(SeatedBot::V8(worker)) = bots.get(&user)
        {
            worker.sync_segment_updates(BTreeMap::from([(segment, data.clone())]), None);
        }
        if let Some(val) = data {
            let mut per_user = BTreeMap::new();
            per_user.insert(segment, val);
            let mut updates = BTreeMap::new();
            updates.insert(user, per_user);
            self.apply_segment_updates(
                updates,
                BTreeMap::new(),
                BTreeMap::new(),
                BTreeMap::new(),
                BTreeMap::new(),
            );
        } else {
            if let Ok(mut segs) = self.inner.user_segments.write()
                && let Some(map) = segs.get_mut(&user)
            {
                map.remove(&segment);
            }
            if let Ok(mut dirty) = self.inner.dirty_segments.lock() {
                dirty.insert(user);
            }
        }
        Ok(())
    }

    pub fn set_client_user(&self, client_id: u64, user: Option<UserId>) {
        if let Ok(mut hub) = self.inner.hub.lock() {
            hub.set_client_user(client_id, user);
        }
        self.clear_client_room_caches(client_id);
    }

    pub fn clear_client_user_subs(&self, client_id: u64) {
        if let Ok(mut hub) = self.inner.hub.lock() {
            hub.unsubscribe_user_channels(client_id);
        }
        self.clear_client_room_caches(client_id);
    }

    fn clear_client_room_caches(&self, client_id: u64) {
        if let Ok(mut last) = self.inner.last_client_room_visuals.lock() {
            last.retain(|&(cid, _), _| cid != client_id);
        }
        if let Ok(mut lf) = self.inner.last_client_room_flags.lock() {
            lf.retain(|&(cid, _), _| cid != client_id);
        }
        if let Ok(mut ls) = self.inner.last_client_private_says.lock() {
            ls.retain(|&(cid, _), _| cid != client_id);
        }
    }

    /// Validates and queues a client UI room intent (used by `POST /api/game/add-object-intent`).
    pub fn queue_ui_intent(
        &self,
        user: UserId,
        room_name: RoomName,
        intent: Intent,
    ) -> Result<(), ServerError> {
        {
            let world = self.inner.world.read().map_err(|_| ServerError::LockPoisoned)?;
            let room = world.rooms.get(&room_name).ok_or(ServerError::RoomNotFound)?;
            let ctx = IntentValidationCtx::from_world(&world);
            validate_intent(room, world.time, user, &intent, &ctx)
                .map_err(ServerError::InvalidIntent)?;
        }
        if let Ok(mut q) = self.inner.pending_ui_intents.lock() {
            q.entry(room_name).or_default().push((user, intent));
        }
        Ok(())
    }

    pub fn create_flag_direct(
        &self,
        user: UserId,
        room: RoomName,
        pos: Pos,
        name: &str,
        color: overtick_types::Color,
        secondary_color: overtick_types::Color,
    ) -> Result<String, ServerError> {
        let mut world = self.inner.world.write().map_err(|_| ServerError::LockPoisoned)?;
        if !world.rooms.contains_key(&room) {
            return Err(ServerError::RoomNotFound);
        }
        let user_flag_count = world.flags.keys().filter(|(u, _)| *u == user).count();
        let trimmed = name.trim();
        let flag_name = if trimmed.is_empty() {
            let mut n = 1u32;
            while world.flags.contains_key(&(user, format!("Flag{n}").into())) {
                n += 1;
            }
            format!("Flag{n}")
        } else {
            if trimmed.len() > 60 || trimmed.chars().any(|c| matches!(c, '|' | '~' | ',' | ';')) {
                return Err(ServerError::InvalidFlagName);
            }
            trimmed.to_owned()
        };
        let key = (user, flag_name.clone().into());
        if !world.flags.contains_key(&key) && user_flag_count >= 10_000 {
            return Err(ServerError::FlagLimitReached);
        }
        world.flags.insert(
            key,
            overtick_types::Flag {
                name: flag_name.clone().into(),
                owner: user,
                room,
                pos,
                color,
                secondary_color,
            },
        );
        Ok(flag_name)
    }

    pub fn remove_flag_direct(&self, user: UserId, name: &str) -> Result<(), ServerError> {
        let mut world = self.inner.world.write().map_err(|_| ServerError::LockPoisoned)?;
        world.flags.remove(&(user, name.into()));
        Ok(())
    }

    pub fn change_flag_color_direct(
        &self,
        user: UserId,
        name: &str,
        color: overtick_types::Color,
        secondary_color: overtick_types::Color,
    ) -> Result<(), ServerError> {
        let mut world = self.inner.world.write().map_err(|_| ServerError::LockPoisoned)?;
        if let Some(f) = world.flags.get_mut(&(user, name.into())) {
            f.color = color;
            f.secondary_color = secondary_color;
        }
        Ok(())
    }

    pub fn place_spawn(
        &self,
        user: UserId,
        room_name: RoomName,
        pos: Pos,
        spawn_name: &str,
    ) -> Result<(), ServerError> {
        let trimmed = validate_spawn_args(pos, spawn_name)?;
        let mut world = self.inner.world.write().map_err(|_| ServerError::LockPoisoned)?;
        validate_spawn_world(&world, user, room_name, pos)?;
        let time = world.time;
        let spawn_id = world.alloc_global_id(time);
        let room = world.rooms.get_mut(&room_name).ok_or(ServerError::RoomNotFound)?;
        validate_room_ready_for_spawn(room, pos)?;
        let evicted_pcs: Vec<overtick_types::ObjId> =
            room.power_creeps.iter().map(|pc| pc.id).collect();
        clear_room_for_new_spawn(room);
        let ctrl_idx = room
            .structures
            .iter()
            .position(|s| s.structure_type() == StructureType::Controller)
            .ok_or(ServerError::NoClaimableController)?;
        room.structures[ctrl_idx].owner = Some(user);
        room.structures[ctrl_idx].data = StructureData::Controller {
            level: 1,
            progress: 0,
            downgrade_time: Some(time + CONTROLLER_DOWNGRADE[1]),
            safe_mode: Some(time + SAFE_MODE_DURATION),
            safe_mode_available: 0,
            safe_mode_cooldown: None,
            reservation: None,
            upgrade_blocked: None,
            sign: None,
        };
        let mut store = Store::with_resource_capacity(ResourceType::Energy, SPAWN_ENERGY_CAPACITY);
        store.add(ResourceType::Energy, SPAWN_ENERGY_CAPACITY);
        room.structures.push(Structure {
            id: spawn_id,
            pos,
            owner: Some(user),
            hits: SPAWN_HITS,
            hits_max: SPAWN_HITS,
            store,
            off: false,
            data: StructureData::Spawn { name: trimmed.into(), spawning: None },
        });
        for pc_id in evicted_pcs {
            if let Some(acc) = world.power_creeps.get_mut(&pc_id) {
                acc.room = None;
                acc.spawn_cooldown_time =
                    Some(time.saturating_add(POWER_CREEP_SPAWN_COOLDOWN_TICKS));
            }
        }
        world.active_rooms.insert(room_name);
        if let Ok(mut dirty) = self.inner.dirty_rooms.lock() {
            dirty.insert(room_name);
        }
        Ok(())
    }

    #[must_use]
    pub fn tracked_diff_rooms(&self) -> usize {
        self.inner.diffs.lock().map_or(0, |d| d.tracked_rooms())
    }

    pub fn alloc_client_id(&self) -> u64 {
        self.inner.hub.lock().map_or(0, |mut h| h.alloc_client_id())
    }

    pub fn subscribe_room(&self, client_id: u64, room: RoomName, tx: ClientTx) -> Option<Value> {
        self.subscribe_room_channel(client_id, room, format!("room:{room}"), tx)
    }

    pub fn subscribe_room_channel(
        &self,
        client_id: u64,
        room: RoomName,
        channel: String,
        tx: ClientTx,
    ) -> Option<Value> {
        self.subscribe_room_for_user(client_id, None, room, channel, tx).ok()
    }

    pub fn subscribe_room_for_user(
        &self,
        client_id: u64,
        authed_user: Option<UserId>,
        room: RoomName,
        channel: String,
        tx: ClientTx,
    ) -> Result<Value, &'static str> {
        let world = self.inner.world.read().map_err(|_| "server unavailable")?;
        if !world.rooms.contains_key(&room) {
            return Err("room not found");
        }
        let subscribed = self
            .inner
            .hub
            .lock()
            .is_ok_and(|mut h| h.subscribe_room(client_id, authed_user, room, channel, tx));
        if !subscribed {
            return Err("subscribe limit reached");
        }
        let vis = authed_user.map_or_default(|u| self.merged_visual_for(u, room));
        if let Some(u) = authed_user {
            if !vis.is_empty()
                && let Ok(mut last) = self.inner.last_client_room_visuals.lock()
            {
                last.insert((client_id, room), vis.clone());
            }
            let cur_flags = serialize_room_flags_for_user(&world, room, Some(u));
            if let Ok(mut lf) = self.inner.last_client_room_flags.lock() {
                lf.insert((client_id, room), cur_flags);
            }
            if let Some(rstate) = world.rooms.get(&room)
                && let Ok(mut ls) = self.inner.last_client_private_says.lock()
            {
                let says = private_says_for_user(rstate, u);
                if !says.is_empty() {
                    ls.insert((client_id, room), says);
                }
            }
        }
        let mut diffs = self.inner.diffs.lock().map_err(|_| "server unavailable")?;
        diffs.snapshot_for_viewer(&world, room, authed_user, &vis).ok_or("room not found")
    }

    pub fn unsubscribe_room(&self, client_id: u64, room: RoomName) {
        if let Ok(mut last) = self.inner.last_client_room_visuals.lock() {
            last.remove(&(client_id, room));
        }
        if let Ok(mut lf) = self.inner.last_client_room_flags.lock() {
            lf.remove(&(client_id, room));
        }
        if let Ok(mut ls) = self.inner.last_client_private_says.lock() {
            ls.remove(&(client_id, room));
        }
        let emptied = self.inner.hub.lock().is_ok_and(|mut h| h.unsubscribe_room(client_id, room));
        if emptied {
            self.evict_room_caches(&[room]);
        }
    }

    #[must_use]
    pub fn user_js_modules(&self, user: UserId) -> BTreeMap<String, JsModule> {
        self.user_js_branch_modules(user, None).1
    }

    pub fn respawn_user(&self, user: UserId) -> Result<(), ServerError> {
        let mut world = self.inner.world.write().map_err(|_| ServerError::LockPoisoned)?;
        let mut touched = Vec::new();
        for (&rname, room) in &mut world.rooms {
            if clear_user_from_room(room, user) {
                touched.push(rname);
            }
        }
        world.flags.retain(|(u, _), _| *u != user);
        world.orders.retain(|_, o| o.user != Some(user));
        world.observed_rooms.remove(&user);
        for pc in world.power_creeps.values_mut() {
            if pc.owner == user {
                pc.room = None;
                if pc.spawn_cooldown_time.is_none() {
                    pc.spawn_cooldown_time = Some(0);
                }
            }
        }
        for rname in &touched {
            world.active_rooms.insert(*rname);
        }
        if let Ok(mut dirty) = self.inner.dirty_rooms.lock() {
            dirty.extend(touched);
        }
        Ok(())
    }

    pub fn subscribe_map2(&self, client_id: u64, room: RoomName, tx: ClientTx) -> Option<Value> {
        self.subscribe_map2_channel(client_id, room, format!("roomMap2:{room}"), tx)
    }

    pub fn subscribe_map2_channel(
        &self,
        client_id: u64,
        room: RoomName,
        channel: String,
        tx: ClientTx,
    ) -> Option<Value> {
        if let Ok(mut hub) = self.inner.hub.lock() {
            hub.subscribe_map2(client_id, room, channel, tx);
        }
        let world = self.inner.world.read().ok()?;
        let state = world.rooms.get(&room)?;
        Some(serialize_room_map2(state))
    }

    pub fn unsubscribe_map2(&self, client_id: u64, room: RoomName) {
        if let Ok(mut hub) = self.inner.hub.lock() {
            hub.unsubscribe_map2(client_id, room);
        }
    }

    pub fn subscribe_console(&self, client_id: u64, user: UserId, tx: ClientTx) {
        if let Ok(mut hub) = self.inner.hub.lock() {
            hub.subscribe_console(client_id, user, tx);
        }
    }

    pub fn unsubscribe_console(&self, client_id: u64, user: UserId) {
        if let Ok(mut hub) = self.inner.hub.lock() {
            hub.unsubscribe_console(client_id, user);
        }
    }

    pub fn subscribe_cpu(&self, client_id: u64, user: UserId, tx: ClientTx) {
        if let Ok(mut hub) = self.inner.hub.lock() {
            hub.subscribe_cpu(client_id, user, tx);
        }
    }

    pub fn unsubscribe_cpu(&self, client_id: u64, user: UserId) {
        if let Ok(mut hub) = self.inner.hub.lock() {
            hub.unsubscribe_cpu(client_id, user);
        }
    }

    pub fn subscribe_code(&self, client_id: u64, user: UserId, tx: ClientTx) {
        if let Ok(mut hub) = self.inner.hub.lock() {
            hub.subscribe_code(client_id, user, tx);
        }
    }

    pub fn unsubscribe_code(&self, client_id: u64, user: UserId) {
        if let Ok(mut hub) = self.inner.hub.lock() {
            hub.unsubscribe_code(client_id, user);
        }
    }

    pub fn subscribe_branch(&self, client_id: u64, user: UserId, tx: ClientTx) {
        if let Ok(mut hub) = self.inner.hub.lock() {
            hub.subscribe_branch(client_id, user, tx);
        }
    }

    pub fn unsubscribe_branch(&self, client_id: u64, user: UserId) {
        if let Ok(mut hub) = self.inner.hub.lock() {
            hub.unsubscribe_branch(client_id, user);
        }
    }

    pub fn subscribe_new_message(&self, client_id: u64, user: UserId, tx: ClientTx) {
        if let Ok(mut hub) = self.inner.hub.lock() {
            hub.subscribe_new_message(client_id, user, tx);
        }
    }

    pub fn unsubscribe_new_message(&self, client_id: u64, user: UserId) {
        if let Ok(mut hub) = self.inner.hub.lock() {
            hub.unsubscribe_new_message(client_id, user);
        }
    }

    pub fn subscribe_map_visual(
        &self,
        client_id: u64,
        user: UserId,
        channel: String,
        tx: ClientTx,
    ) -> Option<String> {
        if let Ok(mut hub) = self.inner.hub.lock() {
            hub.subscribe_map_visual(client_id, user, channel, tx);
        }
        let cur = self.inner.map_visuals.read().ok().and_then(|m| m.get(&user).cloned())?;
        if cur.is_empty() {
            return None;
        }
        if let Ok(mut last) = self.inner.last_user_map_visuals.lock() {
            last.insert(user, cur.clone());
        }
        Some(cur)
    }

    pub fn unsubscribe_map_visual(&self, client_id: u64, user: UserId) {
        let still_observed = self.inner.hub.lock().is_ok_and(|mut hub| {
            hub.unsubscribe_map_visual(client_id, user);
            hub.observed_map_visual_users().contains(&user)
        });
        if !still_observed && let Ok(mut last) = self.inner.last_user_map_visuals.lock() {
            last.remove(&user);
        }
    }

    pub fn subscribe_memory(
        &self,
        client_id: u64,
        user: UserId,
        path: String,
        channel: String,
        tx: ClientTx,
    ) -> Value {
        if let Ok(mut hub) = self.inner.hub.lock() {
            hub.subscribe_memory(client_id, user, path.clone(), channel, tx);
        }
        let mut buf = self.raw_memory(user);
        let root = simd_json::to_owned_value(&mut buf).unwrap_or_else(|_| Value::object());
        if path.is_empty() {
            root
        } else {
            crate::hub::resolve_json_path(&root, &path)
                .cloned()
                .unwrap_or_else(|| Value::from("Incorrect memory path"))
        }
    }

    pub fn unsubscribe_memory(&self, client_id: u64, user: UserId, channel: &str) {
        if let Ok(mut hub) = self.inner.hub.lock() {
            hub.unsubscribe_memory(client_id, user, channel);
        }
    }

    pub fn disconnect_client(&self, client_id: u64) {
        self.clear_client_room_caches(client_id);
        let (emptied, active_mv_users) = self.inner.hub.lock().map_or_else(
            |_| (Vec::new(), Vec::new()),
            |mut h| {
                let e = h.remove_client(client_id);
                (e, h.observed_map_visual_users())
            },
        );
        if !emptied.is_empty() {
            self.evict_room_caches(&emptied);
        }
        if let Ok(mut last_mv) = self.inner.last_user_map_visuals.lock() {
            last_mv.retain(|u, _| active_mv_users.contains(u));
        }
    }

    fn evict_room_caches(&self, rooms: &[RoomName]) {
        if let Ok(mut diffs) = self.inner.diffs.lock() {
            for &room in rooms {
                diffs.evict(room);
            }
        }
        if let Ok(mut last) = self.inner.last_client_room_visuals.lock() {
            last.retain(|&(_, r), _| !rooms.contains(&r));
        }
        if let Ok(mut lf) = self.inner.last_client_room_flags.lock() {
            lf.retain(|&(_, r), _| !rooms.contains(&r));
        }
        if let Ok(mut ls) = self.inner.last_client_private_says.lock() {
            ls.retain(|&(_, r), _| !rooms.contains(&r));
        }
    }

    pub fn flush_snapshot(&self) -> Result<(), StorageError> {
        let Some(ref db_lock) = self.inner.store else {
            return Ok(());
        };
        let db = db_lock.lock().map_err(|_| StorageError::LockPoisoned)?;
        let already_persisted = self.inner.persisted_once.load(Ordering::Relaxed);
        // Snapshot world + take dirty sets atomically under `world.read()` so concurrent
        // HTTP writes cannot slip between cloning `world` and clearing dirty markers.
        let (world, taken_dirty_rooms, taken_dirty_mems, taken_dirty_segs, mem_map, seg_map) = {
            let world_guard = self.inner.world.read().map_err(|_| StorageError::LockPoisoned)?;
            let taken_rooms = take_set(&self.inner.dirty_rooms);
            let taken_mems = take_set(&self.inner.dirty_memories);
            let taken_segs = take_set(&self.inner.dirty_segments);
            let mems_to_write = self.collect_memories_to_write(already_persisted, &taken_mems);
            let seg_users = if already_persisted {
                taken_segs.clone()
            } else {
                self.collect_all_segment_users()
            };
            let segs_to_write: BTreeMap<UserId, PersistedUserSegments> =
                seg_users.iter().map(|&uid| (uid, self.snapshot_user_segments(uid))).collect();
            (world_guard.clone(), taken_rooms, taken_mems, taken_segs, mems_to_write, segs_to_write)
        };

        let dirty_arg = already_persisted.then_some(&taken_dirty_rooms);
        if let Err(e) = db.save_world_atomic(&world, dirty_arg, &mem_map, &seg_map) {
            self.restore_dirty_sets(taken_dirty_rooms, taken_dirty_mems, taken_dirty_segs);
            return Err(e);
        }
        if !already_persisted {
            self.inner.persisted_once.store(true, Ordering::Relaxed);
        }
        Ok(())
    }

    fn collect_memories_to_write(
        &self,
        already_persisted: bool,
        dirty: &BTreeSet<UserId>,
    ) -> BTreeMap<UserId, Vec<u8>> {
        self.inner.user_memories.read().map_or_default(|m| {
            if already_persisted {
                dirty.iter().filter_map(|uid| m.get(uid).map(|v| (*uid, v.clone()))).collect()
            } else {
                m.clone()
            }
        })
    }

    fn collect_all_segment_users(&self) -> BTreeSet<UserId> {
        let mut all = BTreeSet::new();
        extend_keys(&self.inner.user_segments, &mut all);
        extend_keys(&self.inner.user_active_segments, &mut all);
        extend_keys(&self.inner.user_public_segments, &mut all);
        extend_keys(&self.inner.user_default_public_segment, &mut all);
        extend_keys(&self.inner.user_foreign_requests, &mut all);
        all
    }

    fn restore_dirty_sets(
        &self,
        rooms: BTreeSet<RoomName>,
        mems: BTreeSet<UserId>,
        segs: BTreeSet<UserId>,
    ) {
        extend_set(&self.inner.dirty_rooms, rooms);
        extend_set(&self.inner.dirty_memories, mems);
        extend_set(&self.inner.dirty_segments, segs);
    }

    fn snapshot_user_segments(&self, uid: UserId) -> PersistedUserSegments {
        PersistedUserSegments {
            segments: self
                .inner
                .user_segments
                .read()
                .ok()
                .and_then(|m| m.get(&uid).cloned())
                .unwrap_or_default(),
            active_segments: self
                .inner
                .user_active_segments
                .read()
                .ok()
                .and_then(|m| m.get(&uid).cloned())
                .unwrap_or_default(),
            public_segments: self
                .inner
                .user_public_segments
                .read()
                .ok()
                .and_then(|m| m.get(&uid).cloned())
                .unwrap_or_default(),
            default_public_segment: self
                .inner
                .user_default_public_segment
                .read()
                .ok()
                .and_then(|m| m.get(&uid).copied()),
            foreign_request: self
                .inner
                .user_foreign_requests
                .read()
                .ok()
                .and_then(|m| m.get(&uid).cloned()),
        }
    }

    /// Advances the simulation by one tick, runs all seated bots, pushes diffs ONLY for
    /// observed rooms, and persists periodic snapshots. Returns the new `world.time`.
    pub fn step_once(&self) -> u32 {
        self.record_tick_interval();

        let mut batch = self.run_all_bots();
        if let Ok(mut ui_q) = self.inner.pending_ui_intents.lock() {
            for (rname, list) in std::mem::take(&mut *ui_q) {
                batch.room_intents.entry(rname).or_default().extend(list);
            }
        }
        self.apply_updated_memories(batch.updated_memories);
        self.apply_segment_updates(
            batch.updated_segments,
            batch.updated_active_segments,
            batch.updated_public_segments,
            batch.updated_default_public_segments,
            batch.updated_foreign_requests,
        );
        let Some((new_time, stepped_rooms)) = self.advance_world_tick(
            &batch.bucket_by_user,
            &batch.room_intents,
            &batch.global_intents,
        ) else {
            return 0;
        };
        self.record_room_history(new_time, &stepped_rooms);
        extend_set(&self.inner.dirty_rooms, stepped_rooms);

        if let Ok(mut vis) = self.inner.room_visuals.write() {
            *vis = batch.visuals;
        }
        if let Ok(mut mvis) = self.inner.map_visuals.write() {
            *mvis = batch.map_visuals;
        }
        self.publish_logs(batch.logs_by_user);
        self.publish_cpu_stats(batch.cpu_by_user);
        self.publish_observed_room_diffs(new_time);
        self.publish_observed_map_visuals();

        let interval = self.inner.config.snapshot_interval;
        if interval > 0 && new_time.is_multiple_of(interval) {
            let _ = self.flush_snapshot();
        }
        new_time
    }

    fn record_tick_interval(&self) {
        let now_inst = Instant::now();
        let Ok(mut prev) = self.inner.last_tick_at.lock() else {
            return;
        };
        if let Some(p) = *prev {
            let elapsed = now_inst.saturating_duration_since(p).as_millis() as u64;
            if elapsed > 0 {
                self.inner.last_tick_ms.store(elapsed, Ordering::Relaxed);
            }
        }
        *prev = Some(now_inst);
    }

    fn advance_world_tick(
        &self,
        bucket_by_user: &BTreeMap<UserId, f64>,
        room_intents: &RoomIntentsMap,
        global_intents: &GlobalIntentsVec,
    ) -> Option<(u32, BTreeSet<RoomName>)> {
        let mut world = self.inner.world.write().ok()?;
        for (uid, bucket) in bucket_by_user {
            if let Some(u) = world.users.get_mut(uid) {
                u.cpu_bucket_milli = (bucket.clamp(0.0, 10_000.0) * 1000.0).round() as u32;
            }
        }
        let old_time = world.time;
        let mut touched: BTreeSet<RoomName> = world.active_rooms.clone();
        touched.extend(room_intents.keys().copied());
        touched.extend(
            world
                .scheduled_wakes
                .iter()
                .filter(|&(_, &wake_at)| wake_at <= old_time)
                .map(|(&r, _)| r),
        );
        let track_all_changes = self.inner.config.enable_director
            || self.inner.config.enable_season12
            || !global_intents.is_empty();
        if !global_intents.is_empty() {
            collect_global_intent_rooms(&world, global_intents, &mut touched);
        }
        let before_sigs = track_all_changes.then(|| snapshot_room_sigs(&world));
        step_world_with_configured_mods(
            &mut world,
            self.inner.config.enable_director,
            self.inner.config.enable_season12,
            room_intents,
            global_intents,
        );
        touched.extend(world.active_rooms.iter().copied());
        if let Some(before) = before_sigs {
            let after = snapshot_room_sigs(&world);
            touched.extend(
                after.into_iter().filter(|(rn, sig)| before.get(rn) != Some(sig)).map(|(rn, _)| rn),
            );
        }
        Some((world.time, touched))
    }

    fn apply_updated_memories(&self, updates: BTreeMap<UserId, Vec<u8>>) {
        if updates.is_empty() {
            return;
        }
        if let Ok(mut mems) = self.inner.user_memories.write() {
            for (uid, bytes) in &updates {
                mems.insert(*uid, bytes.clone());
            }
        }
        if let Ok(mut dirty) = self.inner.dirty_memories.lock() {
            dirty.extend(updates.keys().copied());
        }
        if let Ok(mut hub) = self.inner.hub.lock() {
            for (uid, bytes) in &updates {
                hub.publish_memory(*uid, bytes);
            }
        }
    }

    fn apply_segment_updates(
        &self,
        segments: BTreeMap<UserId, BTreeMap<u8, String>>,
        active_ids: BTreeMap<UserId, Vec<u8>>,
        public_ids: BTreeMap<UserId, Vec<u8>>,
        default_public: BTreeMap<UserId, Option<u8>>,
        foreign_reqs: BTreeMap<UserId, (String, Option<u8>)>,
    ) {
        let mut touched_users = BTreeSet::new();
        apply_map_updates(&self.inner.user_segments, segments, &mut touched_users, |m, u, v| {
            m.entry(u).or_default().extend(v);
        });
        apply_map_updates(
            &self.inner.user_active_segments,
            active_ids,
            &mut touched_users,
            |m, u, v| {
                m.insert(u, v);
            },
        );
        apply_map_updates(
            &self.inner.user_public_segments,
            public_ids,
            &mut touched_users,
            |m, u, v| {
                m.insert(u, v.into_iter().collect());
            },
        );
        apply_map_updates(
            &self.inner.user_default_public_segment,
            default_public,
            &mut touched_users,
            |m, u, id_opt| {
                if let Some(id) = id_opt {
                    m.insert(u, id);
                } else {
                    m.remove(&u);
                }
            },
        );
        apply_map_updates(
            &self.inner.user_foreign_requests,
            foreign_reqs,
            &mut touched_users,
            |m, u, req| {
                if req.0.is_empty() {
                    m.remove(&u);
                } else {
                    m.insert(u, req);
                }
            },
        );
        if !touched_users.is_empty()
            && let Ok(mut dirty) = self.inner.dirty_segments.lock()
        {
            dirty.extend(touched_users);
        }
    }

    fn resolve_foreign_segment(&self, world: &World, requester: UserId) -> Option<ForeignSegment> {
        let (username, id_opt) =
            self.inner.user_foreign_requests.read().ok()?.get(&requester)?.clone();
        let owner = world.users.values().find(|u| u.username == username)?.id;
        let pub_ids = self.inner.user_public_segments.read().ok()?.get(&owner)?.clone();
        let default_id = self.inner.user_default_public_segment.read().ok()?.get(&owner).copied();
        let seg_id = id_opt.or(default_id).or_else(|| pub_ids.iter().next().copied())?;
        if !pub_ids.contains(&seg_id) {
            return None;
        }
        let data = self.inner.user_segments.read().ok()?.get(&owner)?.get(&seg_id)?.clone();
        Some(ForeignSegment { username, id: seg_id, data })
    }

    fn run_all_bots(&self) -> BotTickBatch {
        let mut batch = BotTickBatch::default();
        let Ok(mut bots) = self.inner.bots.lock() else {
            return batch;
        };

        // Snapshot owned inputs for V8 bots under a brief `world.read()` so HTTP writers
        // are NOT blocked while JavaScript bots run.
        let v8_inputs = self.collect_bot_inputs(&mut bots, &mut batch);

        // Execute V8 workers without holding `world` lock.
        for input in v8_inputs {
            if let Some(SeatedBot::V8(worker)) = bots.get(&input.user) {
                let mem_len_before = input.mem.len();
                let outcome = run_v8_worker(
                    worker,
                    input.tick_snap,
                    input.terrains,
                    input.mem,
                    input.cmds,
                    input.foreign,
                );
                let mem_len = outcome.updated_memory.as_ref().map_or(mem_len_before, Vec::len);
                batch.cpu_by_user.insert(input.user, (outcome.cpu_used, mem_len));
                if let Some(bucket) = outcome.cpu_bucket {
                    batch.bucket_by_user.insert(input.user, bucket);
                }
                record_bot_outcome(&mut batch, input.user, outcome);
            }
        }

        self.drain_unseated_console(&bots, &mut batch);
        batch
    }

    fn collect_bot_inputs(
        &self,
        bots: &mut BTreeMap<UserId, SeatedBot>,
        batch: &mut BotTickBatch,
    ) -> Vec<V8TickInput> {
        let mut v8_inputs = Vec::new();
        let Ok(world) = self.inner.world.read() else {
            return v8_inputs;
        };
        for (&user, seated) in bots.iter_mut() {
            let mem = self.raw_memory(user);
            let cmds = self.take_console_queue(user);
            let foreign = self.resolve_foreign_segment(&world, user);
            if matches!(seated, SeatedBot::V8(_)) {
                let snapshot = WorldSnapshot::for_user_with_memory(&world, user, &mem);
                v8_inputs.push(V8TickInput {
                    user,
                    tick_snap: snapshot.to_tick_snapshot(),
                    terrains: snapshot.all_terrains(),
                    mem,
                    cmds,
                    foreign,
                });
            } else {
                let mut outcome = run_non_v8_bot(&world, user, &mem, seated);
                if !cmds.is_empty() {
                    outcome
                        .console_results
                        .push("Console evaluation is only available for JS/V8 bots".to_owned());
                }
                let mem_len = outcome.updated_memory.as_ref().map_or(mem.len(), Vec::len);
                batch.cpu_by_user.insert(user, (outcome.cpu_used, mem_len));
                record_bot_outcome(batch, user, outcome);
            }
        }
        v8_inputs
    }

    fn drain_unseated_console(&self, bots: &BTreeMap<UserId, SeatedBot>, batch: &mut BotTickBatch) {
        let unseated: Vec<(UserId, Vec<String>)> = {
            let Ok(mut pending) = self.inner.pending_console.lock() else {
                return;
            };
            let keys: Vec<UserId> =
                pending.keys().copied().filter(|u| !bots.contains_key(u)).collect();
            keys.into_iter().filter_map(|u| pending.remove(&u).map(|c| (u, c))).collect()
        };
        for (user, cmds) in unseated {
            if cmds.is_empty() {
                continue;
            }
            self.eval_unseated_console(user, cmds, batch);
        }
    }

    fn eval_unseated_console(&self, user: UserId, cmds: Vec<String>, batch: &mut BotTickBatch) {
        let Ok(world) = self.inner.world.read() else {
            return;
        };
        let mem = self.raw_memory(user);
        let snapshot = WorldSnapshot::for_user_with_memory(&world, user, &mem);
        let tick_snap = snapshot.to_tick_snapshot();
        let terrains = snapshot.all_terrains();
        let foreign = self.resolve_foreign_segment(&world, user);
        drop(world);
        let Ok(mut inst) = overtick_runtime_v8::V8BotInstance::from_main_js(
            "module.exports.loop = function() {};",
            self.inner.config.v8_sandbox,
        ) else {
            return;
        };
        if let Ok(res) = inst.run_owned_snapshot_full(tick_snap, terrains, mem, &cmds, foreign) {
            let mut errors = Vec::new();
            if let Some(cerr) = res.console_error {
                errors.push(cerr);
            }
            let outcome = BotRunOutcome {
                intents: res.intents,
                globals: res.global_intents,
                logs: res.logs,
                console_results: res.console_results,
                errors,
                cpu_used: res.cpu_used,
                updated_memory: res.updated_raw_memory,
                ..BotRunOutcome::default()
            };
            record_bot_outcome(batch, user, outcome);
        }
    }

    #[must_use]
    pub fn user_email(&self, user: UserId) -> Option<String> {
        self.inner
            .emails
            .read()
            .ok()?
            .iter()
            .find_map(|(email, &uid)| (uid == user).then(|| email.clone()))
    }

    #[must_use]
    pub fn user_has_password(&self, user: UserId) -> bool {
        self.inner.passwords.read().is_ok_and(|pws| pws.contains_key(&user))
    }

    #[must_use]
    pub fn user_badge(&self, user: UserId) -> Value {
        self.inner
            .user_badges
            .read()
            .ok()
            .and_then(|m| m.get(&user).cloned())
            .unwrap_or_else(|| crate::diff::default_user_badge(user))
    }

    pub fn set_user_badge(&self, user: UserId, badge: Value) {
        if let Ok(mut map) = self.inner.user_badges.write() {
            map.insert(user, badge);
        }
    }

    #[must_use]
    pub fn user_notify_prefs(&self, user: UserId) -> Value {
        self.inner
            .user_notify_prefs
            .read()
            .ok()
            .and_then(|m| m.get(&user).cloned())
            .unwrap_or_else(|| simd_json::json!({ "sendOnline": false, "errorsInterval": 0 }))
    }

    pub fn set_user_notify_prefs(&self, user: UserId, prefs: Value) {
        if let Ok(mut map) = self.inner.user_notify_prefs.write() {
            map.insert(user, prefs);
        }
    }

    pub fn rename_user(&self, user: UserId, new_name: &str) -> Result<(), ServerError> {
        let trimmed = new_name.trim();
        if trimmed.len() < 3 || trimmed.len() > 32 {
            return Err(ServerError::InvalidUsername);
        }
        let mut world = self.inner.world.write().map_err(|_| ServerError::LockPoisoned)?;
        if world.users.values().any(|u| u.id != user && u.username.eq_ignore_ascii_case(trimmed)) {
            return Err(ServerError::UserAlreadyExists);
        }
        let u = world.users.get_mut(&user).ok_or(ServerError::InvalidCredentials)?;
        u.username = trimmed.into();
        Ok(())
    }

    pub fn send_user_message(&self, sender: UserId, recipient: UserId, text: &str) -> String {
        let seq = self.inner.next_message_seq.fetch_add(1, Ordering::Relaxed);
        let id = format!("msg_{seq}");
        let msg = UserMessage {
            id: id.clone(),
            sender,
            recipient,
            date_ms: now_epoch_ms(),
            text: text.to_owned(),
            unread: true,
        };
        if let Ok(mut list) = self.inner.messages.lock() {
            list.push(msg.clone());
            if list.len() > 10_000 {
                let excess = list.len() - 10_000;
                list.drain(..excess);
            }
        }
        if let Ok(mut hub) = self.inner.hub.lock() {
            hub.publish_new_message(
                recipient,
                &simd_json::json!({
                    "message": {
                        "_id": msg.id,
                        "user": crate::diff::format_user_id(recipient),
                        "respondent": crate::diff::format_user_id(sender),
                        "date": msg.date_ms,
                        "type": "in",
                        "text": msg.text,
                        "unread": true,
                    }
                }),
            );
        }
        id
    }

    #[must_use]
    pub fn unread_message_count(&self, user: UserId) -> usize {
        self.inner
            .messages
            .lock()
            .map_or(0, |list| list.iter().filter(|m| m.recipient == user && m.unread).count())
    }

    #[must_use]
    pub fn list_user_messages(&self, user: UserId, respondent: UserId) -> Vec<UserMessage> {
        self.inner.messages.lock().map_or_default(|list| {
            list.iter()
                .filter(|m| {
                    (m.sender == user && m.recipient == respondent)
                        || (m.sender == respondent && m.recipient == user)
                })
                .cloned()
                .collect()
        })
    }

    #[must_use]
    pub fn user_messages_index(&self, user: UserId) -> BTreeMap<UserId, UserMessage> {
        let mut latest = BTreeMap::new();
        if let Ok(list) = self.inner.messages.lock() {
            for m in list.iter() {
                if m.sender == user {
                    latest.insert(m.recipient, m.clone());
                } else if m.recipient == user {
                    latest.insert(m.sender, m.clone());
                }
            }
        }
        latest
    }

    pub fn mark_message_read(&self, user: UserId, id: &str) {
        if let Ok(mut list) = self.inner.messages.lock() {
            for m in list.iter_mut() {
                if m.recipient == user && m.id == id {
                    m.unread = false;
                }
            }
        }
    }

    fn record_room_history(&self, time: u32, rooms: &BTreeSet<RoomName>) {
        if rooms.is_empty() {
            return;
        }
        let Ok(world) = self.inner.world.read() else {
            return;
        };
        let Ok(mut hist) = self.inner.room_history.lock() else {
            return;
        };
        let base = (time / 20) * 20;
        for &rn in rooms {
            let Some(room) = world.rooms.get(&rn) else {
                continue;
            };
            let objs = serialize_room_objects_public(room);
            let chunk = hist.entry((base, rn)).or_default();
            let entry_val = if chunk.ticks.is_empty() {
                let mut map = Map::new();
                for (k, v) in &objs {
                    map.insert(k.clone(), v.clone());
                }
                Value::from(map)
            } else {
                Value::from(compute_object_diff(&chunk.last_snapshot, &objs))
            };
            chunk.last_snapshot = objs;
            chunk.ticks.insert(time, entry_val);
        }
        while hist.len() > 256 {
            let _ = hist.pop_first();
        }
    }

    #[must_use]
    pub fn room_history_chunk(&self, room: RoomName, base_tick: u32) -> Option<Value> {
        let base = (base_tick / 20) * 20;
        let ticks = self.inner.room_history.lock().ok()?.get(&(base, room))?.ticks.clone();
        let mut ticks_obj = Map::new();
        for (t, objs) in ticks {
            ticks_obj.insert(t.to_string(), objs);
        }
        Some(simd_json::json!({
            "timestamp": now_epoch_ms(),
            "room": room.to_string(),
            "base": base,
            "ticks": ticks_obj,
        }))
    }

    fn publish_cpu_stats(&self, cpu_by_user: BTreeMap<UserId, (f64, usize)>) {
        if let Ok(mut hub) = self.inner.hub.lock() {
            for (user, (cpu, memory)) in cpu_by_user {
                hub.publish_cpu(user, cpu, memory);
            }
        }
    }

    fn merged_visual_for(&self, user: UserId, room: RoomName) -> String {
        let Ok(by_user) = self.inner.room_visuals.read() else {
            return String::new();
        };
        let Some(vis) = by_user.get(&user) else {
            return String::new();
        };
        let mut parts = Vec::new();
        if let Some(g) = vis.get("")
            && !g.is_empty()
        {
            parts.push(g.as_str());
        }
        if let Some(r) = vis.get(&room.to_string())
            && !r.is_empty()
        {
            parts.push(r.as_str());
        }
        parts.join("\n")
    }

    fn take_client_room_visual_update(
        &self,
        client_id: u64,
        user: UserId,
        room: RoomName,
    ) -> Option<String> {
        let cur = self.merged_visual_for(user, room);
        let Ok(mut last) = self.inner.last_client_room_visuals.lock() else {
            return (!cur.is_empty()).then_some(cur);
        };
        let prev_non_empty = last.get(&(client_id, room)).is_some_and(|s| !s.is_empty());
        if cur.is_empty() && !prev_non_empty {
            return None;
        }
        if cur.is_empty() {
            last.remove(&(client_id, room));
        } else {
            last.insert((client_id, room), cur.clone());
        }
        Some(cur)
    }

    fn publish_observed_map_visuals(&self) {
        let users =
            self.inner.hub.lock().map_or_else(|_| Vec::new(), |h| h.observed_map_visual_users());
        if users.is_empty() {
            return;
        }
        let Ok(mvis) = self.inner.map_visuals.read() else {
            return;
        };
        for uid in users {
            let cur = mvis.get(&uid).map_or("", String::as_str);
            let should_emit =
                self.inner.last_user_map_visuals.lock().map_or(!cur.is_empty(), |mut last| {
                    let prev_non_empty = last.get(&uid).is_some_and(|s| !s.is_empty());
                    if cur.is_empty() && !prev_non_empty {
                        return false;
                    }
                    if cur.is_empty() {
                        last.remove(&uid);
                    } else {
                        last.insert(uid, cur.to_owned());
                    }
                    true
                });
            if should_emit && let Ok(mut hub) = self.inner.hub.lock() {
                hub.publish_map_visual(uid, cur);
            }
        }
    }

    fn publish_logs(&self, logs_by_user: BTreeMap<UserId, UserTickLogs>) {
        for (user, batch) in logs_by_user {
            if let Ok(mut recent) = self.inner.recent_logs.lock() {
                let entry = recent.entry(user).or_default();
                entry.extend(batch.logs.iter().cloned());
                entry.extend(batch.results.iter().cloned());
                for err in &batch.errors {
                    entry.push(format!("RuntimeError: {err}"));
                }
                if entry.len() > 200 {
                    let drain = entry.len() - 200;
                    entry.drain(..drain);
                }
            }
            if let Ok(mut hub) = self.inner.hub.lock() {
                hub.publish_console(user, &batch.logs, &batch.results, &batch.errors);
            }
        }
    }

    fn take_client_room_flags_update(
        &self,
        world: &World,
        client_id: u64,
        user: UserId,
        room: RoomName,
    ) -> Option<String> {
        let cur = serialize_room_flags_for_user(world, room, Some(user));
        let Ok(mut last) = self.inner.last_client_room_flags.lock() else {
            return (!cur.is_empty()).then_some(cur);
        };
        let changed = last.get(&(client_id, room)).is_none_or(|prev| prev != &cur);
        if !changed {
            return None;
        }
        last.insert((client_id, room), cur.clone());
        Some(cur)
    }

    fn take_client_private_says_update(
        &self,
        world: &World,
        client_id: u64,
        user: UserId,
        room: RoomName,
    ) -> BTreeMap<String, Value> {
        let cur = world.rooms.get(&room).map_or_default(|r| private_says_for_user(r, user));
        let Ok(mut last) = self.inner.last_client_private_says.lock() else {
            return cur;
        };
        let prev = last.get(&(client_id, room)).cloned().unwrap_or_default();
        let mut patch = BTreeMap::new();
        for (id, val) in &cur {
            if prev.get(id) != Some(val) {
                patch.insert(id.clone(), val.clone());
            }
        }
        for id in prev.keys() {
            if !cur.contains_key(id) {
                patch.insert(id.clone(), Value::Static(simd_json::StaticNode::Null));
            }
        }
        if cur.is_empty() {
            last.remove(&(client_id, room));
        } else {
            last.insert((client_id, room), cur);
        }
        patch
    }

    fn publish_observed_room_diffs(&self, time: u32) {
        let (observed, observed_map2) = self.inner.hub.lock().map_or_else(
            |_| (Vec::new(), Vec::new()),
            |h| (h.observed_rooms(), h.observed_map2_rooms()),
        );
        if observed.is_empty() && observed_map2.is_empty() {
            return;
        }
        let Ok(world) = self.inner.world.read() else {
            return;
        };
        let mut emptied = Vec::new();
        for room_name in observed {
            let delta = self
                .inner
                .diffs
                .lock()
                .ok()
                .and_then(|mut d| d.diff_and_advance_world_public(&world, room_name));
            let room_emptied = self.inner.hub.lock().is_ok_and(|mut h| {
                h.publish_room_with_overlays(room_name, delta.as_ref(), time, |cid, uid| {
                    UserRoomOverlay {
                        visual: self.take_client_room_visual_update(cid, uid, room_name),
                        flags: self.take_client_room_flags_update(&world, cid, uid, room_name),
                        private_says: self
                            .take_client_private_says_update(&world, cid, uid, room_name),
                    }
                })
            });
            if room_emptied {
                emptied.push(room_name);
            }
        }
        for room_name in observed_map2 {
            if let Some(room) = world.rooms.get(&room_name)
                && let Ok(mut hub) = self.inner.hub.lock()
            {
                hub.publish_map2(room_name, &serialize_room_map2(room));
            }
        }
        if !emptied.is_empty() {
            self.evict_room_caches(&emptied);
        }
    }
}

fn apply_map_updates<M, V>(
    lock: &RwLock<M>,
    updates: BTreeMap<UserId, V>,
    touched: &mut BTreeSet<UserId>,
    mut apply: impl FnMut(&mut M, UserId, V),
) {
    if !updates.is_empty()
        && let Ok(mut guard) = lock.write()
    {
        for (uid, val) in updates {
            touched.insert(uid);
            apply(&mut guard, uid, val);
        }
    }
}

fn clear_user_from_room(room: &mut overtick_types::RoomState, user: UserId) -> bool {
    let owned_room = room.controller().and_then(|c| c.owner) == Some(user);
    let before =
        room.creeps.len() + room.power_creeps.len() + room.sites.len() + room.structures.len();
    room.creeps.retain(|c| c.owner != user);
    room.power_creeps.retain(|p| p.owner != user);
    room.sites.retain(|s| s.owner != user);
    room.structures.retain(|s| {
        if is_preserved_on_room_clear(s) {
            return true;
        }
        if s.owner == Some(user) {
            return false;
        }
        !(owned_room && s.owner.is_none())
    });
    let mut changed =
        room.creeps.len() + room.power_creeps.len() + room.sites.len() + room.structures.len()
            != before;
    for s in &mut room.structures {
        if s.structure_type() != StructureType::Controller {
            continue;
        }
        if s.owner == Some(user) {
            s.owner = None;
            s.data = StructureData::Controller {
                level: 0,
                progress: 0,
                downgrade_time: None,
                safe_mode: None,
                safe_mode_available: 0,
                safe_mode_cooldown: None,
                reservation: None,
                upgrade_blocked: None,
                sign: None,
            };
            room.power_enabled = false;
            changed = true;
        } else if let StructureData::Controller { ref mut reservation, .. } = s.data
            && reservation.as_ref().is_some_and(|r| r.user == user)
        {
            *reservation = None;
            changed = true;
        }
    }
    if changed {
        prune_orphaned_effects(room);
    }
    changed
}

fn prune_orphaned_effects(room: &mut overtick_types::RoomState) {
    if room.effects.is_empty() {
        return;
    }
    let live: BTreeSet<overtick_types::ObjId> = room
        .structures
        .iter()
        .map(|s| s.id)
        .chain(room.sources.iter().map(|s| s.id))
        .chain(room.minerals.iter().map(|m| m.id))
        .chain(room.deposits.iter().map(|d| d.id))
        .chain(room.creeps.iter().map(|c| c.id))
        .chain(room.power_creeps.iter().map(|p| p.id))
        .collect();
    room.effects.retain(|id, _| live.contains(id));
}

fn validate_spawn_args(pos: Pos, spawn_name: &str) -> Result<&str, ServerError> {
    let trimmed = spawn_name.trim();
    if trimmed.is_empty() || trimmed.len() > 32 {
        return Err(ServerError::InvalidSpawnName);
    }
    if pos.x() <= 1 || pos.y() <= 1 || pos.x() >= 48 || pos.y() >= 48 {
        return Err(ServerError::InvalidSpawnPosition);
    }
    Ok(trimmed)
}

fn validate_spawn_world(
    world: &World,
    user: UserId,
    room_name: RoomName,
    pos: Pos,
) -> Result<(), ServerError> {
    let has_owned = world.rooms.values().any(|r| {
        r.creeps.iter().any(|c| c.owner == user)
            || r.power_creeps.iter().any(|p| p.owner == user)
            || r.sites.iter().any(|s| s.owner == user)
            || r.structures.iter().any(|s| s.owner == Some(user))
    });
    if has_owned {
        return Err(ServerError::SpawnAlreadyExists);
    }
    if world.room_status_of(room_name).status == RoomStatusKind::Closed {
        return Err(ServerError::RoomClosed);
    }
    let room = world.rooms.get(&room_name).ok_or(ServerError::RoomNotFound)?;
    if room.terrain.get(pos) == TileTerrain::Wall {
        return Err(ServerError::SpawnOnWall);
    }
    Ok(())
}

fn is_preserved_on_room_clear(s: &Structure) -> bool {
    s.structure_type() == StructureType::Controller
        || !s.structure_type().is_constructible()
        || matches!(s.data, StructureData::ConstructedWall { newbie_wall: true, .. })
}

fn validate_room_ready_for_spawn(
    room: &overtick_types::RoomState,
    pos: Pos,
) -> Result<(), ServerError> {
    let has_claimable = room.structures.iter().any(|s| {
        s.structure_type() == StructureType::Controller
            && s.owner.is_none()
            && matches!(s.data, StructureData::Controller { reservation: None, .. })
    });
    if !has_claimable {
        return Err(ServerError::NoClaimableController);
    }
    let blocked_by_preserved =
        room.structures.iter().any(|s| s.pos == pos && is_preserved_on_room_clear(s));
    let blocked_by_natural = room.sources.iter().any(|s| s.pos == pos)
        || room.minerals.iter().any(|m| m.pos == pos)
        || room.deposits.iter().any(|d| d.pos == pos);
    if blocked_by_preserved || blocked_by_natural {
        return Err(ServerError::SpawnPositionOccupied);
    }
    Ok(())
}

fn clear_room_for_new_spawn(room: &mut overtick_types::RoomState) {
    room.creeps.clear();
    room.power_creeps.clear();
    room.sites.clear();
    room.resources.clear();
    room.tombstones.clear();
    room.ruins.clear();
    room.effects.clear();
    room.power_enabled = false;
    room.structures.retain(is_preserved_on_room_clear);
}

fn load_persisted_segments(
    db: &WorldStore,
    user_segments: &mut BTreeMap<UserId, BTreeMap<u8, String>>,
    user_active_segments: &mut BTreeMap<UserId, Vec<u8>>,
    user_public_segments: &mut BTreeMap<UserId, BTreeSet<u8>>,
    user_default_public_segment: &mut BTreeMap<UserId, u8>,
    user_foreign_requests: &mut BTreeMap<UserId, (String, Option<u8>)>,
) -> Result<(), ServerError> {
    for (uid, segs) in db.list_user_segments()? {
        if !segs.segments.is_empty() {
            user_segments.insert(uid, segs.segments);
        }
        if !segs.active_segments.is_empty() {
            user_active_segments.insert(uid, segs.active_segments);
        }
        if !segs.public_segments.is_empty() {
            user_public_segments.insert(uid, segs.public_segments);
        }
        if let Some(def_id) = segs.default_public_segment {
            user_default_public_segment.insert(uid, def_id);
        }
        if let Some(req) = segs.foreign_request {
            user_foreign_requests.insert(uid, req);
        }
    }
    Ok(())
}

fn seed_all_v8_segments(
    bots: &BTreeMap<UserId, SeatedBot>,
    user_segments: &BTreeMap<UserId, BTreeMap<u8, String>>,
    user_active_segments: &BTreeMap<UserId, Vec<u8>>,
) {
    for (&uid, bot) in bots {
        if let SeatedBot::V8(worker) = bot {
            let segs = user_segments.get(&uid).cloned().unwrap_or_default();
            let active = user_active_segments.get(&uid).cloned();
            if !segs.is_empty() || active.is_some() {
                worker.sync_segments(segs, active);
            }
        }
    }
}

fn validate_branch_name(name: &str) -> Result<&str, ServerError> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err(ServerError::InvalidBranchName);
    }
    Ok(trimmed)
}

fn reload_persisted_bots(
    db: &WorldStore,
    wasm_engine: &WasmEngine,
    config: &ServerConfig,
    world: &World,
    bots: &mut BTreeMap<UserId, SeatedBot>,
    user_branches: &mut BTreeMap<UserId, UserCodeBranches>,
) -> Result<(), ServerError> {
    let seed_bucket = |uid: UserId, worker: &V8BotWorker| {
        if let Some(u) = world.users.get(&uid) {
            worker.set_cpu_bucket(f64::from(u.cpu_bucket_milli) / 1000.0);
        }
    };
    for (uid, wasm) in db.list_user_wasms()? {
        if let Ok(module) = wasm_engine.compile(&wasm)
            && let Ok(inst) = module.instantiate(config.sandbox)
        {
            bots.insert(uid, SeatedBot::Wasm(Box::new(inst)));
        }
    }
    for (uid, branch_state) in db.list_user_branches()? {
        if let Some(active_mods) = branch_state.branches.get(&branch_state.active_branch)
            && let Ok(inst) = V8BotWorker::spawn_bundle(active_mods.clone(), config.v8_sandbox)
        {
            seed_bucket(uid, &inst);
            bots.insert(uid, SeatedBot::V8(inst));
        }
        user_branches.insert(uid, branch_state);
    }
    for (uid, modules) in db.list_user_js()? {
        if user_branches.contains_key(&uid) {
            continue;
        }
        let mut branches = BTreeMap::new();
        branches.insert("default".to_owned(), modules.clone());
        user_branches
            .insert(uid, UserCodeBranches { active_branch: "default".to_owned(), branches });
        if let Ok(inst) = V8BotWorker::spawn_bundle(modules, config.v8_sandbox) {
            seed_bucket(uid, &inst);
            bots.insert(uid, SeatedBot::V8(inst));
        }
    }
    Ok(())
}

#[derive(Default)]
struct BotRunOutcome {
    intents: RoomIntentsMap,
    globals: GlobalIntentsVec,
    logs: Vec<String>,
    console_results: Vec<String>,
    errors: Vec<String>,
    cpu_used: f64,
    cpu_bucket: Option<f64>,
    visuals: BTreeMap<String, String>,
    map_visual: Option<String>,
    updated_memory: Option<Vec<u8>>,
    updated_segments: BTreeMap<u8, String>,
    active_segments: Option<Vec<u8>>,
    public_segments: Option<Vec<u8>>,
    default_public_segment: Option<Option<u8>>,
    foreign_request: Option<(String, Option<u8>)>,
}

fn merge_visuals(dest: &mut BTreeMap<String, String>, incoming: BTreeMap<String, String>) {
    for (k, v) in incoming {
        if v.is_empty() {
            continue;
        }
        dest.entry(k)
            .and_modify(|cur| {
                cur.push('\n');
                cur.push_str(&v);
            })
            .or_insert(v);
    }
}

struct V8TickInput {
    user: UserId,
    tick_snap: overtick_types::TickSnapshot,
    terrains: BTreeMap<RoomName, overtick_types::Terrain>,
    mem: Vec<u8>,
    cmds: Vec<String>,
    foreign: Option<ForeignSegment>,
}

type RoomSig = (usize, usize, usize, usize, usize, usize, u64);

fn take_set<T: Ord>(lock: &Mutex<BTreeSet<T>>) -> BTreeSet<T> {
    lock.lock().map_or_else(|_| BTreeSet::new(), |mut d| std::mem::take(&mut *d))
}

fn extend_set<T: Ord>(lock: &Mutex<BTreeSet<T>>, items: BTreeSet<T>) {
    if let Ok(mut d) = lock.lock() {
        d.extend(items);
    }
}

fn extend_keys<V>(lock: &RwLock<BTreeMap<UserId, V>>, out: &mut BTreeSet<UserId>) {
    if let Ok(m) = lock.read() {
        out.extend(m.keys().copied());
    }
}

fn collect_global_intent_rooms(
    world: &World,
    global_intents: &GlobalIntentsVec,
    touched: &mut BTreeSet<RoomName>,
) {
    for (_, gi) in global_intents {
        match gi {
            GlobalIntent::Market(overtick_types::MarketAction::Deal {
                order_id,
                target_room,
                ..
            }) => {
                if let Some(rn) = target_room {
                    touched.insert(*rn);
                }
                if let Some(rn) = world.orders.get(order_id).and_then(|o| o.room_name) {
                    touched.insert(rn);
                }
            }
            GlobalIntent::PowerCreep(overtick_types::PowerCreepGlobalAction::Spawn {
                room,
                ..
            }) => {
                touched.insert(*room);
            }
            GlobalIntent::PowerCreep(
                overtick_types::PowerCreepGlobalAction::Suicide(id)
                | overtick_types::PowerCreepGlobalAction::Upgrade { id, .. },
            ) => {
                if let Some(rn) = world.power_creeps.get(id).and_then(|pc| pc.room) {
                    touched.insert(rn);
                }
            }
            _ => {}
        }
    }
}

fn room_content_hash(r: &overtick_engine::RoomState) -> u64 {
    use std::hash::{Hash, Hasher};

    struct Fnv(u64);
    impl Hasher for Fnv {
        fn finish(&self) -> u64 {
            self.0
        }

        fn write(&mut self, bytes: &[u8]) {
            for &b in bytes {
                self.0 ^= u64::from(b);
                self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
            }
        }
    }

    let mut h = Fnv(0xcbf2_9ce4_8422_2325);
    for s in &r.structures {
        s.id.raw().hash(&mut h);
        s.hits.hash(&mut h);
        if let StructureData::Terminal { cooldown_time } = s.data {
            cooldown_time.hash(&mut h);
        }
        for (res, amt) in s.store.iter() {
            res.hash(&mut h);
            amt.hash(&mut h);
        }
    }
    for pc in &r.power_creeps {
        pc.id.raw().hash(&mut h);
        pc.level.hash(&mut h);
        pc.hits.hash(&mut h);
    }
    h.finish()
}

fn snapshot_room_sigs(world: &World) -> BTreeMap<RoomName, RoomSig> {
    world
        .rooms
        .iter()
        .map(|(&rn, r)| {
            (
                rn,
                (
                    r.structures.len(),
                    r.creeps.len(),
                    r.power_creeps.len(),
                    r.deposits.len(),
                    r.resources.len(),
                    r.sites.len(),
                    room_content_hash(r),
                ),
            )
        })
        .collect()
}

fn step_world_with_configured_mods(
    world: &mut World,
    enable_director: bool,
    enable_season12: bool,
    room_intents: &RoomIntentsMap,
    global_intents: &GlobalIntentsVec,
) {
    let director = WorldDirectorMod::default();
    let s12 = Season12Mod::default();
    let mut mods: Vec<&dyn RuleMod> = Vec::new();
    if enable_director {
        mods.push(&director);
    }
    if enable_season12 {
        mods.push(&s12);
    }
    if mods.is_empty() {
        world.step_with_global(room_intents, global_intents);
    } else {
        world.step_with_global_and_mod(room_intents, global_intents, &ChainedMod(&mods));
    }
}

fn record_bot_segments(batch: &mut BotTickBatch, user: UserId, outcome: &mut BotRunOutcome) {
    if !outcome.updated_segments.is_empty() {
        batch.updated_segments.insert(user, std::mem::take(&mut outcome.updated_segments));
    }
    if let Some(act_ids) = outcome.active_segments.take() {
        batch.updated_active_segments.insert(user, act_ids);
    }
    if let Some(pub_ids) = outcome.public_segments.take() {
        batch.updated_public_segments.insert(user, pub_ids);
    }
    if let Some(def_pub) = outcome.default_public_segment.take() {
        batch.updated_default_public_segments.insert(user, def_pub);
    }
    if let Some(req) = outcome.foreign_request.take() {
        batch.updated_foreign_requests.insert(user, req);
    }
}

fn record_bot_outcome(batch: &mut BotTickBatch, user: UserId, mut outcome: BotRunOutcome) {
    if !outcome.visuals.is_empty() {
        merge_visuals(batch.visuals.entry(user).or_default(), std::mem::take(&mut outcome.visuals));
    }
    if let Some(mv) = outcome.map_visual.take()
        && !mv.is_empty()
    {
        batch.map_visuals.insert(user, mv);
    }
    if !outcome.logs.is_empty() || !outcome.console_results.is_empty() || !outcome.errors.is_empty()
    {
        batch.logs_by_user.insert(
            user,
            UserTickLogs {
                logs: std::mem::take(&mut outcome.logs),
                results: std::mem::take(&mut outcome.console_results),
                errors: std::mem::take(&mut outcome.errors),
            },
        );
    }
    if let Some(bytes) = outcome.updated_memory.take() {
        batch.updated_memories.insert(user, bytes);
    }
    record_bot_segments(batch, user, &mut outcome);
    for (room_name, list) in outcome.intents {
        batch.room_intents.entry(room_name).or_default().extend(list);
    }
    batch.global_intents.extend(outcome.globals);
}

fn run_non_v8_bot(
    world: &World,
    user: UserId,
    raw_memory: &[u8],
    seated: &mut SeatedBot,
) -> BotRunOutcome {
    let snapshot = WorldSnapshot::for_user_with_memory(world, user, raw_memory);
    match seated {
        SeatedBot::Wasm(inst) => match inst.run_snapshot(&snapshot) {
            Ok(res) => {
                let mut errors = Vec::new();
                match res.outcome {
                    overtick_runtime_wasm::TickOutcome::Ok => {}
                    overtick_runtime_wasm::TickOutcome::OutOfFuel => {
                        errors.push("CPU/fuel limit exceeded".to_owned());
                    }
                    overtick_runtime_wasm::TickOutcome::EpochTimeout => {
                        errors.push("Script execution timed out".to_owned());
                    }
                    overtick_runtime_wasm::TickOutcome::Trapped(msg) => errors.push(msg),
                    overtick_runtime_wasm::TickOutcome::AllocFailed => {
                        errors.push("WASM allocation failed".to_owned());
                    }
                    overtick_runtime_wasm::TickOutcome::GuestError(code) => {
                        errors.push(format!("guest error {code}"));
                    }
                }
                BotRunOutcome {
                    intents: res.intents,
                    globals: res.global_intents,
                    logs: res.logs,
                    errors,
                    cpu_used: res.cpu_used,
                    updated_memory: res.updated_raw_memory,
                    ..BotRunOutcome::default()
                }
            }
            Err(e) => BotRunOutcome { errors: vec![e.to_string()], ..BotRunOutcome::default() },
        },
        SeatedBot::Native(bot) => {
            let mut meter = UnlimitedMeter::default();
            let mut sink = IntentSink::new(&snapshot, &mut meter);
            bot.tick(&snapshot, &mut sink);
            let updated_memory = sink.take_raw_memory();
            let (intents, globals) = sink.into_parts();
            BotRunOutcome { intents, globals, updated_memory, ..BotRunOutcome::default() }
        }
        SeatedBot::V8(_) => BotRunOutcome::default(),
    }
}

fn now_epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0u64, |d| d.as_millis() as u64)
}

fn run_v8_worker(
    worker: &V8BotWorker,
    tick_snap: overtick_types::TickSnapshot,
    terrains: BTreeMap<RoomName, overtick_types::Terrain>,
    raw_memory: Vec<u8>,
    console_cmds: Vec<String>,
    foreign: Option<ForeignSegment>,
) -> BotRunOutcome {
    match worker.run_owned_snapshot_full(tick_snap, terrains, raw_memory, console_cmds, foreign) {
        Ok(res) => {
            let mut errors = Vec::new();
            match res.outcome {
                overtick_runtime_v8::V8TickOutcome::Ok => {}
                overtick_runtime_v8::V8TickOutcome::TimedOut => {
                    errors.push("Script execution timed out".to_owned());
                }
                overtick_runtime_v8::V8TickOutcome::Exception(msg) => errors.push(msg),
            }
            if let Some(cerr) = res.console_error {
                errors.push(cerr);
            }
            BotRunOutcome {
                intents: res.intents,
                globals: res.global_intents,
                logs: res.logs,
                console_results: res.console_results,
                errors,
                cpu_used: res.cpu_used,
                cpu_bucket: Some(res.cpu_bucket),
                visuals: res.visuals,
                map_visual: res.map_visual,
                updated_memory: res.updated_raw_memory,
                updated_segments: res.updated_segments,
                active_segments: res.active_segments,
                public_segments: res.public_segments,
                default_public_segment: res.default_public_segment,
                foreign_request: res.active_foreign_segment,
            }
        }
        Err(e) => BotRunOutcome { errors: vec![e.to_string()], ..BotRunOutcome::default() },
    }
}
