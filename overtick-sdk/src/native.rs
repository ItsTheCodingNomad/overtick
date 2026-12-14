use std::borrow::Cow;

use overtick_engine::runtime::{Bot, IntentSink, WorldSnapshot};
use overtick_pathfinder::TerrainProvider;
use overtick_types::{
    ConstructionSite, ErrorCode, Flag, GlobalIntent, Intent, MarketHistoryEntry, MarketOrder,
    MarketTransaction, PowerCreepAccount, RoomName, RoomState, RoomStatusInfo, Terrain, UserId,
    UserState,
};
use smol_str::SmolStr;

use crate::{GameCtx, HostBackend, SdkBot};

/// Zero-copy native backend wrapping `&WorldSnapshot` and `&mut IntentSink`.
pub struct NativeBackend<'a, 'b, 'c> {
    snapshot: &'a WorldSnapshot<'a>,
    sink: &'b mut IntentSink<'c>,
    logs: Vec<String>,
}

impl std::fmt::Debug for NativeBackend<'_, '_, '_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NativeBackend")
            .field("time", &self.snapshot.time())
            .field("user", &self.snapshot.user_id())
            .field("logs", &self.logs.len())
            .finish()
    }
}

impl<'a, 'b, 'c> NativeBackend<'a, 'b, 'c> {
    pub fn new(snapshot: &'a WorldSnapshot<'a>, sink: &'b mut IntentSink<'c>) -> Self {
        Self { snapshot, sink, logs: Vec::new() }
    }

    #[must_use]
    pub fn logs(&self) -> &[String] {
        &self.logs
    }
}

impl HostBackend for NativeBackend<'_, '_, '_> {
    fn time(&self) -> u32 {
        self.snapshot.time()
    }

    fn user_id(&self) -> UserId {
        self.snapshot.user_id()
    }

    fn user(&self) -> Option<&UserState> {
        self.snapshot.user()
    }

    fn room_names(&self) -> Vec<RoomName> {
        self.snapshot.rooms().keys().copied().collect()
    }

    fn room(&self, name: RoomName) -> Option<&RoomState> {
        self.snapshot.room(name)
    }

    fn terrain(&self, room: RoomName) -> Option<Cow<'_, Terrain>> {
        self.snapshot.terrain(room)
    }

    fn has_terminal_connection(&self, from: RoomName, to: RoomName) -> bool {
        self.snapshot.has_terminal_connection(from, to)
    }

    fn market_orders(&self) -> Vec<MarketOrder> {
        self.snapshot.orders()
    }

    fn flags(&self) -> Vec<Flag> {
        self.snapshot.my_flags()
    }

    fn power_creeps(&self) -> Vec<PowerCreepAccount> {
        self.snapshot.my_power_creeps()
    }

    fn transactions(&self) -> Vec<MarketTransaction> {
        self.snapshot.my_transactions()
    }

    fn room_status(&self, room: RoomName) -> Option<RoomStatusInfo> {
        self.snapshot.room_status(room)
    }

    fn my_construction_sites(&self) -> Vec<(RoomName, ConstructionSite)> {
        self.snapshot.my_construction_sites()
    }

    fn market_history(&self) -> Vec<MarketHistoryEntry> {
        self.snapshot.market_history()
    }

    fn username(&self, user: UserId) -> Option<SmolStr> {
        self.snapshot.username(user)
    }

    fn season12_score(&self) -> u64 {
        self.snapshot.season12_score()
    }

    fn submit_intent(&mut self, room: RoomName, intent: Intent) -> Result<(), ErrorCode> {
        self.sink.submit(room, intent)
    }

    fn submit_global(&mut self, intent: GlobalIntent) -> Result<(), ErrorCode> {
        self.sink.submit_global(intent)
    }

    fn raw_memory(&self) -> Cow<'_, [u8]> {
        Cow::Borrowed(self.snapshot.raw_memory())
    }

    fn set_raw_memory(&mut self, bytes: &[u8]) -> Result<(), ErrorCode> {
        self.sink.set_raw_memory(bytes.to_vec())
    }

    fn cpu_used(&self) -> f64 {
        self.sink.cpu_used()
    }

    fn log(&mut self, message: &str) {
        self.logs.push(message.to_owned());
    }
}

/// Adapts any `SdkBot` to plug directly into `overtick_engine::SimRunner`.
#[derive(Debug)]
pub struct NativeBotAdapter<B> {
    bot: B,
    last_logs: Vec<String>,
}

impl<B> NativeBotAdapter<B> {
    #[must_use]
    pub const fn new(bot: B) -> Self {
        Self { bot, last_logs: Vec::new() }
    }

    #[must_use]
    pub const fn inner(&self) -> &B {
        &self.bot
    }

    #[must_use]
    pub fn last_logs(&self) -> &[String] {
        &self.last_logs
    }
}

impl<B: SdkBot> Bot for NativeBotAdapter<B> {
    fn tick(&mut self, snapshot: &WorldSnapshot<'_>, sink: &mut IntentSink<'_>) {
        let mut backend = NativeBackend::new(snapshot, sink);
        {
            let mut ctx = GameCtx::new(&mut backend);
            self.bot.tick(&mut ctx);
        }
        self.last_logs = backend.logs;
    }
}
