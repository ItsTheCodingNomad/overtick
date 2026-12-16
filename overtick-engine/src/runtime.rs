use std::collections::BTreeMap;

use overtick_pathfinder::{
    Goal, RoomDecision, SearchOpts, SearchResult, TerrainProvider, WorldPos,
};
use overtick_types::{
    CpuInfo, Creep, ErrorCode, ForeignSegment, GlobalIntent, Intent, MarketOrder, RoomName,
    ServerRules, Structure, StructureType, Terrain, TickSnapshot, UserId,
    constants::{
        MEMORY_SEGMENT_COUNT, MEMORY_SEGMENT_MAX_LENGTH, MEMORY_SEGMENTS_PER_TICK,
        RAW_MEMORY_MAX_BYTES, gcl_level,
    },
};

use crate::{
    meter::{CpuMeter, NoopMod, RuleMod, UnlimitedMeter},
    state::{RoomState, TickReport, UserState, World},
    validate::{
        GlobalValidationCtx, IntentValidationCtx, validate_global_intent, validate_visible_intent,
        validation_ctx_for_world,
    },
};

pub type RoomIntentsMap = BTreeMap<RoomName, Vec<(UserId, Intent)>>;

fn sanitize_room_for_user(room: &RoomState, user: UserId) -> RoomState {
    let mut r = room.clone();
    r.npc_move.clear();
    for c in &mut r.creeps {
        if c.owner != user && c.say.as_ref().is_some_and(|s| !s.is_public) {
            c.say = None;
        }
    }
    for pc in &mut r.power_creeps {
        if pc.owner != user && pc.say.as_ref().is_some_and(|s| !s.is_public) {
            pc.say = None;
        }
    }
    r
}

static EMPTY_SEGMENTS: BTreeMap<u8, String> = BTreeMap::new();
static DEFAULT_RULES: ServerRules =
    ServerRules { controller_structures: BTreeMap::new(), world_size: 0, is_season12: false };

/// Zero-copy read-only world snapshot scoped strictly to one user's visible rooms.
#[derive(Debug)]
pub struct WorldSnapshot<'a> {
    world: &'a World,
    user: UserId,
    visible_rooms: BTreeMap<RoomName, &'a RoomState>,
    raw_memory: &'a [u8],
    segments: &'a BTreeMap<u8, String>,
    foreign_segment: Option<&'a ForeignSegment>,
    cpu_info: CpuInfo,
    rules: &'a ServerRules,
}

impl<'a> WorldSnapshot<'a> {
    #[must_use]
    pub fn for_user(world: &'a World, user: UserId) -> Self {
        Self::for_user_with_memory(world, user, &[])
    }

    #[must_use]
    pub fn for_user_with_memory(world: &'a World, user: UserId, raw_memory: &'a [u8]) -> Self {
        let mut visible_rooms = BTreeMap::new();
        for (&name, room) in &world.rooms {
            if world.has_vision(user, name) {
                visible_rooms.insert(name, room);
            }
        }
        let bucket =
            world.users.get(&user).map_or(overtick_types::constants::CPU_BUCKET_SIZE, |u| {
                u.cpu_bucket_milli as f64 / 1000.0
            });
        let cpu_info = CpuInfo {
            limit: 20.0,
            tick_limit: overtick_types::constants::cpu_tick_limit(bucket, 20.0),
            bucket,
        };
        Self {
            world,
            user,
            visible_rooms,
            raw_memory,
            segments: &EMPTY_SEGMENTS,
            foreign_segment: None,
            cpu_info,
            rules: &DEFAULT_RULES,
        }
    }

    #[must_use]
    pub const fn with_segments(mut self, segments: &'a BTreeMap<u8, String>) -> Self {
        self.segments = segments;
        self
    }

    #[must_use]
    pub const fn with_foreign_segment(mut self, foreign: Option<&'a ForeignSegment>) -> Self {
        self.foreign_segment = foreign;
        self
    }

    #[must_use]
    pub const fn with_cpu(mut self, cpu_info: CpuInfo) -> Self {
        self.cpu_info = cpu_info;
        self
    }

    #[must_use]
    pub const fn with_rules(mut self, rules: &'a ServerRules) -> Self {
        self.rules = rules;
        self
    }

    #[must_use]
    pub const fn raw_memory(&self) -> &'a [u8] {
        self.raw_memory
    }

    #[must_use]
    pub const fn segments(&self) -> &'a BTreeMap<u8, String> {
        self.segments
    }

    #[must_use]
    pub fn segment(&self, id: u8) -> Option<&'a str> {
        self.segments.get(&id).map(String::as_str)
    }

    #[must_use]
    pub const fn foreign_segment(&self) -> Option<&'a ForeignSegment> {
        self.foreign_segment
    }

    #[must_use]
    pub const fn cpu_info(&self) -> CpuInfo {
        self.cpu_info
    }

    #[must_use]
    pub const fn rules(&self) -> &'a ServerRules {
        self.rules
    }

    #[must_use]
    pub fn terrain_ref(&self, room: RoomName) -> Option<&'a Terrain> {
        self.world.rooms.get(&room).map(|r| &r.terrain)
    }

    #[must_use]
    pub fn terminal_network(&self) -> Option<&'a overtick_types::TerminalNetwork> {
        self.world.terminal_network.as_ref()
    }

    #[must_use]
    pub fn world(&self) -> &'a World {
        self.world
    }

    #[must_use]
    pub fn orders(&self) -> Vec<MarketOrder> {
        self.world
            .orders
            .values()
            .filter(|o| o.active || o.user == Some(self.user))
            .map(|o| {
                let mut cloned = o.clone();
                if cloned.user != Some(self.user) {
                    cloned.user = None;
                    cloned.total_amount = 0;
                }
                cloned
            })
            .collect()
    }

    #[must_use]
    pub fn has_terminal_connection(&self, from: RoomName, to: RoomName) -> bool {
        self.world.has_terminal_connection(from, to)
    }

    #[must_use]
    pub fn my_flags(&self) -> Vec<overtick_types::Flag> {
        self.world
            .flags
            .iter()
            .filter(|((owner, _), _)| *owner == self.user)
            .map(|(_, f)| f.clone())
            .collect()
    }

    #[must_use]
    pub fn my_power_creeps(&self) -> Vec<overtick_types::PowerCreepAccount> {
        self.world.power_creeps.values().filter(|pc| pc.owner == self.user).cloned().collect()
    }

    #[must_use]
    pub fn my_transactions(&self) -> Vec<overtick_types::MarketTransaction> {
        let mut out = Vec::new();
        let (mut inc, mut outg) = (0usize, 0usize);
        for tx in self.world.transactions.iter().rev() {
            let is_in = tx.recipient == Some(self.user);
            let is_out = tx.sender == Some(self.user);
            if (is_in && inc < 100) || (is_out && outg < 100) {
                inc += usize::from(is_in);
                outg += usize::from(is_out);
                out.push(tx.clone());
            }
            if inc >= 100 && outg >= 100 {
                break;
            }
        }
        out
    }

    #[must_use]
    pub fn room_status(&self, room: RoomName) -> Option<overtick_types::RoomStatusInfo> {
        self.world.room_status.get(&room).copied()
    }

    #[must_use]
    pub fn my_construction_sites(&self) -> Vec<(RoomName, overtick_types::ConstructionSite)> {
        self.world
            .rooms
            .iter()
            .flat_map(|(&rname, r)| {
                r.sites.iter().filter(|s| s.owner == self.user).map(move |s| (rname, s.clone()))
            })
            .collect()
    }

    #[must_use]
    pub fn market_history(&self) -> Vec<overtick_types::MarketHistoryEntry> {
        self.world.market_history.clone()
    }

    #[must_use]
    pub fn username(&self, uid: UserId) -> Option<smol_str::SmolStr> {
        if uid == UserId::INVADER {
            return Some("Invader".into());
        }
        if uid == UserId::SOURCE_KEEPER {
            return Some("Source Keeper".into());
        }
        self.world.users.get(&uid).map(|u| u.username.clone())
    }

    #[must_use]
    pub fn season12_score(&self) -> u64 {
        self.world.season12_scores.get(&self.user).copied().unwrap_or(0)
    }

    #[must_use]
    pub fn to_tick_snapshot(&self) -> TickSnapshot {
        let user = self.user;
        let rooms = self
            .visible_rooms
            .iter()
            .map(|(&name, &room)| (name, sanitize_room_for_user(room, user)))
            .collect();
        let power_creeps =
            self.world.power_creeps.values().filter(|pc| pc.owner == self.user).cloned().collect();
        let mut transactions: Vec<overtick_types::MarketTransaction> = Vec::new();
        let mut incoming_count = 0usize;
        let mut outgoing_count = 0usize;
        for tx in self.world.transactions.iter().rev() {
            let is_in = tx.recipient == Some(self.user);
            let is_out = tx.sender == Some(self.user);
            if (is_in && incoming_count < 100) || (is_out && outgoing_count < 100) {
                if is_in {
                    incoming_count += 1;
                }
                if is_out {
                    outgoing_count += 1;
                }
                transactions.push(tx.clone());
            }
            if incoming_count >= 100 && outgoing_count >= 100 {
                break;
            }
        }
        let mut usernames: BTreeMap<UserId, smol_str::SmolStr> = BTreeMap::new();
        usernames.insert(UserId::INVADER, "Invader".into());
        usernames.insert(UserId::SOURCE_KEEPER, "Source Keeper".into());
        for (&uid, u) in &self.world.users {
            usernames.insert(uid, u.username.clone());
        }
        let my_construction_sites: Vec<(RoomName, overtick_types::ConstructionSite)> = self
            .world
            .rooms
            .iter()
            .flat_map(|(&rname, r)| {
                r.sites.iter().filter(|s| s.owner == self.user).map(move |s| (rname, s.clone()))
            })
            .collect();
        let user_site_count = my_construction_sites.len();
        TickSnapshot {
            time: self.world.time,
            user: self.user,
            user_state: self.user().cloned(),
            rooms,
            orders: self.orders(),
            transactions,
            power_creeps,
            flags: self.my_flags(),
            terminal_network: self.world.terminal_network.clone(),
            room_status: self.world.room_status.clone(),
            season12_score: self.world.season12_scores.get(&self.user).copied().unwrap_or(0),
            usernames,
            user_site_count,
            my_construction_sites,
            market_history: self.world.market_history.clone(),
            segments: self.segments.clone(),
            foreign_segment: self.foreign_segment.cloned(),
            rules: self.rules.clone(),
            cpu_limit_milli: (self.cpu_info.limit.max(0.0) * 1000.0).round() as u32,
            cpu_tick_limit_milli: (self.cpu_info.tick_limit.max(0.0) * 1000.0).round() as u32,
        }
    }

    /// Returns static terrain for all rooms on the map (matches official `Game.map.getRoomTerrain`).
    #[must_use]
    pub fn all_terrains(&self) -> BTreeMap<RoomName, Terrain> {
        self.world.rooms.iter().map(|(&name, room)| (name, room.terrain.clone())).collect()
    }

    #[must_use]
    pub const fn time(&self) -> u32 {
        self.world.time
    }

    #[must_use]
    pub const fn user_id(&self) -> UserId {
        self.user
    }

    #[must_use]
    pub fn user(&self) -> Option<&'a UserState> {
        self.world.users.get(&self.user)
    }

    #[must_use]
    pub fn gcl_level(&self) -> u32 {
        self.user().map_or(1, |u| gcl_level(u.gcl))
    }

    #[must_use]
    pub fn rooms(&self) -> &BTreeMap<RoomName, &'a RoomState> {
        &self.visible_rooms
    }

    #[must_use]
    pub fn room(&self, name: RoomName) -> Option<&'a RoomState> {
        self.visible_rooms.get(&name).copied()
    }

    pub fn my_creeps(&self) -> impl Iterator<Item = (RoomName, &'a Creep)> + '_ {
        self.visible_rooms.iter().flat_map(|(&name, room)| {
            room.creeps.iter().filter(|c| c.owner == self.user).map(move |c| (name, c))
        })
    }

    pub fn my_spawns(&self) -> impl Iterator<Item = (RoomName, &'a Structure)> + '_ {
        self.visible_rooms.iter().flat_map(|(&name, room)| {
            room.structures
                .iter()
                .filter(|s| {
                    s.owner == Some(self.user) && s.structure_type() == StructureType::Spawn
                })
                .map(move |s| (name, s))
        })
    }

    /// Runs `overtick-pathfinder` directly against the world's static terrain data.
    pub fn pathfind<'m>(
        &self,
        origin: WorldPos,
        goals: &[Goal],
        opts: &SearchOpts,
        room_callback: impl FnMut(RoomName) -> RoomDecision<'m>,
    ) -> SearchResult {
        overtick_pathfinder::search(origin, goals, opts, self, room_callback)
    }
}

impl TerrainProvider for WorldSnapshot<'_> {
    fn terrain(&self, room: RoomName) -> Option<std::borrow::Cow<'_, Terrain>> {
        self.world.rooms.get(&room).map(|r| std::borrow::Cow::Borrowed(&r.terrain))
    }
}

/// Full per-tick output collected by [`IntentSink`].
#[derive(Debug, Default, Clone)]
pub struct SinkOutput {
    pub intents: RoomIntentsMap,
    pub globals: Vec<(UserId, GlobalIntent)>,
    pub updated_raw_memory: Option<Vec<u8>>,
    pub updated_segments: BTreeMap<u8, String>,
    pub active_segments: Option<Vec<u8>>,
    pub public_segments: Option<Vec<u8>>,
    pub default_public_segment: Option<Option<u8>>,
    pub active_foreign_segment: Option<(String, Option<u8>)>,
    pub visuals: BTreeMap<String, String>,
    pub map_visual: Option<String>,
    pub logs: Vec<String>,
}

/// Zero-copy intent sink for Native Rust bots: synchronously validates every
/// intent via single-source `validate_intent` and meters `0.2 CPU` per accepted intent.
pub struct IntentSink<'a> {
    snapshot: &'a WorldSnapshot<'a>,
    meter: &'a mut dyn CpuMeter,
    ctx: IntentValidationCtx,
    global_ctx: GlobalValidationCtx,
    output: SinkOutput,
}

impl std::fmt::Debug for IntentSink<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IntentSink")
            .field("user", &self.snapshot.user)
            .field("cpu_used", &self.meter.used())
            .field("queued_rooms", &self.output.intents.len())
            .finish()
    }
}

fn validate_segment_ids(ids: &[u8]) -> Result<(), ErrorCode> {
    if ids.len() > MEMORY_SEGMENTS_PER_TICK
        || ids.iter().any(|&id| usize::from(id) >= MEMORY_SEGMENT_COUNT)
    {
        return Err(ErrorCode::InvalidArgs);
    }
    Ok(())
}

impl<'a> IntentSink<'a> {
    pub fn new(snapshot: &'a WorldSnapshot<'a>, meter: &'a mut dyn CpuMeter) -> Self {
        Self {
            ctx: validation_ctx_for_world(snapshot.world),
            snapshot,
            meter,
            global_ctx: GlobalValidationCtx::default(),
            output: SinkOutput::default(),
        }
    }

    pub fn set_raw_memory(&mut self, bytes: Vec<u8>) -> Result<(), ErrorCode> {
        let len = std::str::from_utf8(&bytes).map_or(bytes.len(), |s| s.encode_utf16().count());
        if len > RAW_MEMORY_MAX_BYTES {
            return Err(ErrorCode::InvalidArgs);
        }
        self.output.updated_raw_memory = Some(bytes);
        Ok(())
    }

    pub fn take_raw_memory(&mut self) -> Option<Vec<u8>> {
        self.output.updated_raw_memory.take()
    }

    pub fn write_segment(&mut self, id: u8, data: String) -> Result<(), ErrorCode> {
        if usize::from(id) >= MEMORY_SEGMENT_COUNT
            || data.encode_utf16().count() > MEMORY_SEGMENT_MAX_LENGTH
        {
            return Err(ErrorCode::InvalidArgs);
        }
        if !self.output.updated_segments.contains_key(&id)
            && self.output.updated_segments.len() >= MEMORY_SEGMENTS_PER_TICK
        {
            return Err(ErrorCode::Full);
        }
        self.output.updated_segments.insert(id, data);
        Ok(())
    }

    pub fn set_active_segments(&mut self, ids: Vec<u8>) -> Result<(), ErrorCode> {
        validate_segment_ids(&ids)?;
        self.output.active_segments = Some(ids);
        Ok(())
    }

    pub fn set_public_segments(&mut self, ids: Vec<u8>) -> Result<(), ErrorCode> {
        if ids.iter().any(|&id| usize::from(id) >= MEMORY_SEGMENT_COUNT) {
            return Err(ErrorCode::InvalidArgs);
        }
        self.output.public_segments = Some(ids);
        Ok(())
    }

    pub fn set_default_public_segment(&mut self, id: Option<u8>) -> Result<(), ErrorCode> {
        if id.is_some_and(|i| usize::from(i) >= MEMORY_SEGMENT_COUNT) {
            return Err(ErrorCode::InvalidArgs);
        }
        self.output.default_public_segment = Some(id);
        Ok(())
    }

    pub fn set_active_foreign_segment(
        &mut self,
        username: Option<String>,
        id: Option<u8>,
    ) -> Result<(), ErrorCode> {
        if id.is_some_and(|i| usize::from(i) >= MEMORY_SEGMENT_COUNT) {
            return Err(ErrorCode::InvalidArgs);
        }
        self.output.active_foreign_segment = Some(match username {
            Some(u) => (u, id),
            None => (String::new(), None),
        });
        Ok(())
    }

    pub fn add_room_visual(&mut self, room: RoomName, data: &str) {
        if data.is_empty() {
            return;
        }
        let key = if room.is_sim() { "sim".to_owned() } else { room.to_string() };
        let entry = self.output.visuals.entry(key).or_default();
        if !entry.is_empty() && !entry.ends_with('\n') {
            entry.push('\n');
        }
        entry.push_str(data);
    }

    pub fn add_map_visual(&mut self, data: &str) {
        if data.is_empty() {
            return;
        }
        let entry = self.output.map_visual.get_or_insert_with(String::new);
        if !entry.is_empty() && !entry.ends_with('\n') {
            entry.push('\n');
        }
        entry.push_str(data);
    }

    pub fn log(&mut self, message: impl Into<String>) {
        self.output.logs.push(message.into());
    }

    /// Merges intents already validated by a sandbox runtime without re-validating them.
    pub fn accept_prevalidated(
        &mut self,
        room_intents: RoomIntentsMap,
        global_intents: Vec<(UserId, GlobalIntent)>,
    ) {
        for (room_name, list) in room_intents {
            self.output.intents.entry(room_name).or_default().extend(list);
        }
        self.output.globals.extend(global_intents);
    }

    pub fn submit(&mut self, room_name: RoomName, intent: Intent) -> Result<(), ErrorCode> {
        if self.meter.is_exhausted() {
            return Err(ErrorCode::Busy);
        }
        let user = self.snapshot.user_id();
        if let Some(room) = self.snapshot.room(room_name) {
            validate_visible_intent(
                room,
                &self.snapshot.visible_rooms,
                self.snapshot.time(),
                user,
                &intent,
                &self.ctx,
                self.snapshot.world.terminal_network.as_ref(),
            )?;
            self.ctx.record_accepted_intent(room, user, &intent);
            if matches!(
                intent,
                Intent::Controller {
                    action: overtick_types::ControllerAction::ActivateSafeMode,
                    ..
                }
            ) {
                self.strip_previous_safe_mode(user);
            }
        } else if !self.can_remove_blind_site(room_name, user, &intent) {
            return Err(ErrorCode::NotFound);
        }
        self.meter.charge_intent();
        self.output.intents.entry(room_name).or_default().push((user, intent));
        Ok(())
    }

    fn strip_previous_safe_mode(&mut self, user: UserId) {
        for list in self.output.intents.values_mut() {
            list.retain(|(u, prev)| {
                !(*u == user
                    && matches!(
                        prev,
                        Intent::Controller {
                            action: overtick_types::ControllerAction::ActivateSafeMode,
                            ..
                        }
                    ))
            });
        }
    }

    fn can_remove_blind_site(&self, room_name: RoomName, user: UserId, intent: &Intent) -> bool {
        let Intent::Room(overtick_types::RoomAction::RemoveConstructionSite(site_id)) = intent
        else {
            return false;
        };
        self.snapshot
            .world
            .rooms
            .get(&room_name)
            .is_some_and(|r| r.sites.iter().any(|s| s.id == *site_id && s.owner == user))
    }

    pub fn submit_global(&mut self, intent: GlobalIntent) -> Result<(), ErrorCode> {
        if self.meter.is_exhausted() {
            return Err(ErrorCode::Busy);
        }
        let user = self.snapshot.user_id();
        validate_global_intent(self.snapshot.world, user, &intent, &self.global_ctx)?;
        self.global_ctx.record(user, &intent);
        self.meter.charge_intent();
        self.output.globals.push((user, intent));
        Ok(())
    }

    #[must_use]
    pub fn cpu_used(&self) -> f64 {
        self.meter.used()
    }

    #[must_use]
    pub fn into_intents(self) -> RoomIntentsMap {
        self.output.intents
    }

    #[must_use]
    pub fn into_parts(self) -> (RoomIntentsMap, Vec<(UserId, GlobalIntent)>) {
        (self.output.intents, self.output.globals)
    }

    #[must_use]
    pub fn into_output(self) -> SinkOutput {
        self.output
    }
}

/// Native Rust bot interface running zero-copy directly against `&WorldSnapshot` + `IntentSink`.
pub trait Bot {
    fn tick(&mut self, snapshot: &WorldSnapshot<'_>, sink: &mut IntentSink<'_>);
}

#[derive(Debug, Clone)]
pub struct SimTickStats {
    pub time: u32,
    pub bot_cpu: BTreeMap<UserId, f64>,
    pub report: TickReport,
}

#[derive(Debug, Default)]
struct SimUserStorage {
    raw_memory: Vec<u8>,
    segments: BTreeMap<u8, String>,
    active_segments: Vec<u8>,
    public_segments: std::collections::BTreeSet<u8>,
    default_public_segment: Option<u8>,
    foreign_request: Option<(String, Option<u8>)>,
    last_visuals: BTreeMap<String, String>,
    last_map_visual: Option<String>,
}

/// Multi-user headless simulation runner driving seated native Rust bots at microsecond speed.
pub struct SimRunner {
    world: World,
    bots: BTreeMap<UserId, Box<dyn Bot>>,
    storage: BTreeMap<UserId, SimUserStorage>,
    rules: ServerRules,
    rule_mod: Box<dyn RuleMod>,
}

impl std::fmt::Debug for SimRunner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SimRunner")
            .field("time", &self.world.time)
            .field("rooms", &self.world.rooms.len())
            .field("bots", &self.bots.len())
            .finish()
    }
}

impl SimRunner {
    #[must_use]
    pub fn new(world: World) -> Self {
        Self {
            world,
            bots: BTreeMap::new(),
            storage: BTreeMap::new(),
            rules: ServerRules::default(),
            rule_mod: Box::new(NoopMod),
        }
    }

    #[must_use]
    pub fn with_rules(mut self, rules: ServerRules) -> Self {
        self.rules = rules;
        self
    }

    #[must_use]
    pub fn raw_memory(&self, user: UserId) -> &[u8] {
        self.storage.get(&user).map_or(&[], |s| s.raw_memory.as_slice())
    }

    pub fn set_raw_memory(&mut self, user: UserId, bytes: Vec<u8>) {
        self.storage.entry(user).or_default().raw_memory = bytes;
    }

    #[must_use]
    pub fn segment(&self, user: UserId, id: u8) -> Option<&str> {
        self.storage.get(&user)?.segments.get(&id).map(String::as_str)
    }

    pub fn set_segment(&mut self, user: UserId, id: u8, data: String) {
        self.storage.entry(user).or_default().segments.insert(id, data);
    }

    #[must_use]
    pub fn last_visuals(&self, user: UserId) -> Option<&BTreeMap<String, String>> {
        self.storage.get(&user).map(|s| &s.last_visuals)
    }

    pub fn with_rule_mod(mut self, rule_mod: Box<dyn RuleMod>) -> Self {
        self.rule_mod = rule_mod;
        self
    }

    pub fn seat_bot(
        &mut self,
        user: UserId,
        username: impl Into<smol_str::SmolStr>,
        bot: Box<dyn Bot>,
    ) {
        self.world.register_user(user, username);
        self.bots.insert(user, bot);
    }

    /// Replaces a bot's heap instance (simulating a global reset) while preserving Memory & segments.
    pub fn reset_bot(&mut self, user: UserId, bot: Box<dyn Bot>) {
        self.bots.insert(user, bot);
    }

    #[must_use]
    pub const fn world(&self) -> &World {
        &self.world
    }

    pub fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }

    fn active_segments_for(&self, user: UserId) -> BTreeMap<u8, String> {
        let Some(st) = self.storage.get(&user) else {
            return BTreeMap::new();
        };
        st.active_segments
            .iter()
            .filter_map(|&id| st.segments.get(&id).map(|v| (id, v.clone())))
            .collect()
    }

    fn resolve_foreign_for(&self, user: UserId) -> Option<ForeignSegment> {
        let (username, id_opt) = self.storage.get(&user)?.foreign_request.as_ref()?;
        if username.is_empty() {
            return None;
        }
        let owner = self.world.users.values().find(|u| u.username == username.as_str())?.id;
        let st = self.storage.get(&owner)?;
        let seg_id = (*id_opt)
            .or(st.default_public_segment)
            .or_else(|| st.public_segments.iter().next().copied())?;
        if !st.public_segments.contains(&seg_id) {
            return None;
        }
        let data = st.segments.get(&seg_id)?.clone();
        Some(ForeignSegment { username: username.as_str().into(), id: seg_id, data })
    }

    fn apply_sink_storage(&mut self, user: UserId, out: &mut SinkOutput) {
        let st = self.storage.entry(user).or_default();
        if let Some(mem) = out.updated_raw_memory.take() {
            st.raw_memory = mem;
        }
        for (id, data) in std::mem::take(&mut out.updated_segments) {
            st.segments.insert(id, data);
        }
        if let Some(active) = out.active_segments.take() {
            st.active_segments = active;
        }
        if let Some(pub_ids) = out.public_segments.take() {
            st.public_segments = pub_ids.into_iter().collect();
        }
        if let Some(def_id) = out.default_public_segment.take() {
            st.default_public_segment = def_id;
        }
        if let Some((u, id)) = out.active_foreign_segment.take() {
            st.foreign_request = (!u.is_empty()).then_some((u, id));
        }
        st.last_visuals = std::mem::take(&mut out.visuals);
        st.last_map_visual = out.map_visual.take();
    }

    pub fn step_tick(&mut self) -> SimTickStats {
        let time = self.world.time;
        let mut combined: BTreeMap<RoomName, Vec<(UserId, Intent)>> = BTreeMap::new();
        let mut combined_global: Vec<(UserId, GlobalIntent)> = Vec::new();
        let mut bot_cpu = BTreeMap::new();
        let users: Vec<UserId> = self.bots.keys().copied().collect();

        for user in users {
            let active_segs = self.active_segments_for(user);
            let foreign = self.resolve_foreign_for(user);
            let (used_cpu, mut out) = {
                let mem = self.storage.get(&user).map_or(&[][..], |s| s.raw_memory.as_slice());
                let snapshot = WorldSnapshot::for_user_with_memory(&self.world, user, mem)
                    .with_segments(&active_segs)
                    .with_foreign_segment(foreign.as_ref())
                    .with_rules(&self.rules);
                let mut meter = UnlimitedMeter::default();
                let mut sink = IntentSink::new(&snapshot, &mut meter);
                if let Some(bot) = self.bots.get_mut(&user) {
                    bot.tick(&snapshot, &mut sink);
                }
                (sink.cpu_used(), sink.into_output())
            };
            bot_cpu.insert(user, used_cpu);
            self.apply_sink_storage(user, &mut out);
            for (room_name, list) in out.intents {
                combined.entry(room_name).or_default().extend(list);
            }
            combined_global.extend(out.globals);
        }

        let report = self.world.step_with_global_and_mod(
            &combined,
            &combined_global,
            self.rule_mod.as_ref(),
        );
        SimTickStats { time, bot_cpu, report }
    }

    pub fn run_ticks(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.step_tick();
        }
    }
}
