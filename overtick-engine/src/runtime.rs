use std::collections::BTreeMap;

use overtick_pathfinder::{
    Goal, RoomDecision, SearchOpts, SearchResult, TerrainProvider, WorldPos,
};
use overtick_types::{
    Creep, ErrorCode, GlobalIntent, Intent, MarketOrder, RoomName, Structure, StructureType,
    Terrain, TickSnapshot, UserId,
    constants::{RAW_MEMORY_MAX_BYTES, gcl_level},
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

/// Zero-copy read-only world snapshot scoped strictly to one user's visible rooms.
#[derive(Debug)]
pub struct WorldSnapshot<'a> {
    world: &'a World,
    user: UserId,
    visible_rooms: BTreeMap<RoomName, &'a RoomState>,
    raw_memory: &'a [u8],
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
        Self { world, user, visible_rooms, raw_memory }
    }

    #[must_use]
    pub const fn raw_memory(&self) -> &'a [u8] {
        self.raw_memory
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
            segments: BTreeMap::new(),
            foreign_segment: None,
            rules: overtick_types::ServerRules::default(),
            cpu_limit_milli: 20_000,
            cpu_tick_limit_milli: 500_000,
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

/// Zero-copy intent sink for Native Rust bots: synchronously validates every
/// intent via single-source `validate_intent` and meters `0.2 CPU` per accepted intent.
pub struct IntentSink<'a> {
    snapshot: &'a WorldSnapshot<'a>,
    meter: &'a mut dyn CpuMeter,
    ctx: IntentValidationCtx,
    global_ctx: GlobalValidationCtx,
    accepted: BTreeMap<RoomName, Vec<(UserId, Intent)>>,
    global_accepted: Vec<(UserId, GlobalIntent)>,
    updated_raw_memory: Option<Vec<u8>>,
}

impl std::fmt::Debug for IntentSink<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IntentSink")
            .field("user", &self.snapshot.user)
            .field("cpu_used", &self.meter.used())
            .field("queued_rooms", &self.accepted.len())
            .finish()
    }
}

impl<'a> IntentSink<'a> {
    pub fn new(snapshot: &'a WorldSnapshot<'a>, meter: &'a mut dyn CpuMeter) -> Self {
        Self {
            ctx: validation_ctx_for_world(snapshot.world),
            snapshot,
            meter,
            global_ctx: GlobalValidationCtx::default(),
            accepted: BTreeMap::new(),
            global_accepted: Vec::new(),
            updated_raw_memory: None,
        }
    }

    pub fn set_raw_memory(&mut self, bytes: Vec<u8>) -> Result<(), ErrorCode> {
        let len = std::str::from_utf8(&bytes).map_or(bytes.len(), |s| s.encode_utf16().count());
        if len > RAW_MEMORY_MAX_BYTES {
            return Err(ErrorCode::InvalidArgs);
        }
        self.updated_raw_memory = Some(bytes);
        Ok(())
    }

    pub fn take_raw_memory(&mut self) -> Option<Vec<u8>> {
        self.updated_raw_memory.take()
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
                for list in self.accepted.values_mut() {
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
        } else if !self.can_remove_blind_site(room_name, user, &intent) {
            return Err(ErrorCode::NotFound);
        }
        self.meter.charge_intent();
        self.accepted.entry(room_name).or_default().push((user, intent));
        Ok(())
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
        self.global_accepted.push((user, intent));
        Ok(())
    }

    #[must_use]
    pub fn cpu_used(&self) -> f64 {
        self.meter.used()
    }

    #[must_use]
    pub fn into_intents(self) -> RoomIntentsMap {
        self.accepted
    }

    #[must_use]
    pub fn into_parts(self) -> (RoomIntentsMap, Vec<(UserId, GlobalIntent)>) {
        (self.accepted, self.global_accepted)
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

/// Multi-user headless simulation runner driving seated native Rust bots at microsecond speed.
pub struct SimRunner {
    world: World,
    bots: BTreeMap<UserId, Box<dyn Bot>>,
    raw_memories: BTreeMap<UserId, Vec<u8>>,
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
            raw_memories: BTreeMap::new(),
            rule_mod: Box::new(NoopMod),
        }
    }

    #[must_use]
    pub fn raw_memory(&self, user: UserId) -> &[u8] {
        self.raw_memories.get(&user).map_or(&[], Vec::as_slice)
    }

    pub fn set_raw_memory(&mut self, user: UserId, bytes: Vec<u8>) {
        self.raw_memories.insert(user, bytes);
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

    #[must_use]
    pub const fn world(&self) -> &World {
        &self.world
    }

    pub fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }

    pub fn step_tick(&mut self) -> SimTickStats {
        let time = self.world.time;
        let mut combined: BTreeMap<RoomName, Vec<(UserId, Intent)>> = BTreeMap::new();
        let mut combined_global: Vec<(UserId, GlobalIntent)> = Vec::new();
        let mut bot_cpu = BTreeMap::new();

        for (&user, bot) in &mut self.bots {
            let (used_cpu, updated_mem, (intents, globals)) = {
                let mem = self.raw_memories.get(&user).map_or(&[][..], Vec::as_slice);
                let snapshot = WorldSnapshot::for_user_with_memory(&self.world, user, mem);
                let mut meter = UnlimitedMeter::default();
                let mut sink = IntentSink::new(&snapshot, &mut meter);
                bot.tick(&snapshot, &mut sink);
                let used = sink.cpu_used();
                let updated = sink.take_raw_memory();
                (used, updated, sink.into_parts())
            };
            bot_cpu.insert(user, used_cpu);
            if let Some(updated) = updated_mem {
                self.raw_memories.insert(user, updated);
            }
            for (room_name, list) in intents {
                combined.entry(room_name).or_default().extend(list);
            }
            combined_global.extend(globals);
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
