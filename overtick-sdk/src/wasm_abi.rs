pub use overtick_wire::{
    ABI_MODULE, EXPORT_ALLOC, EXPORT_MEMORY, EXPORT_TICK, FN_CPU_USED, FN_FETCH_CHANNEL,
    FN_FLUSH_BATCH, FN_GET_TERRAIN, FN_HAS_TERMINAL_CONN, FN_HOST_EXT, FN_LOG, TICK_ERR_DECODE,
    TICK_ERR_INVALID_PTR, TICK_OK,
};

#[cfg(target_arch = "wasm32")]
#[allow(unsafe_code)]
mod guest {
    use std::{
        borrow::Cow,
        cell::{OnceCell, RefCell},
        collections::BTreeMap,
    };

    #[cfg(feature = "local-validate")]
    use overtick_rules::{
        GlobalValidationCtx, IntentValidationCtx, validate_global_intent_view,
        validate_visible_intent,
    };
    #[cfg(feature = "local-validate")]
    use overtick_types::constants::gcl_level;
    use overtick_types::{
        ConstructionSite, CpuInfo, ErrorCode, Flag, ForeignSegment, GlobalIntent, Intent,
        IntentRefusal, MarketHistoryEntry, MarketOrder, MarketTransaction, PowerCreepAccount,
        RoomName, RoomState, RoomStatusInfo, RoomStatusKind, ServerRules, TERRAIN_BYTES,
        TerminalNetwork, Terrain, UserId, UserState,
        constants::{
            MEMORY_SEGMENT_COUNT, MEMORY_SEGMENT_MAX_LENGTH, MEMORY_SEGMENTS_PER_TICK,
            RAW_MEMORY_MAX_BYTES,
        },
    };
    use overtick_wire::{
        CHANNEL_COUNT, ChannelId, TickBatch, TickFrame,
        codec::Writer,
        frame::{
            decode_flags, decode_market_history, decode_market_orders, decode_my_sites,
            decode_power_creeps, decode_room_status, decode_rules, decode_terminal_network,
            decode_tick_frame, decode_transactions, decode_usernames,
        },
        intent::{decode_refusals, encode_tick_batch},
    };
    use smol_str::SmolStr;

    use super::{TICK_ERR_DECODE, TICK_ERR_INVALID_PTR, TICK_OK};
    use crate::{
        ScreepsBot, TickOut, WorldView,
        out::WriteBackend,
        view::{ReadBackend, VisibleRoomsRef},
    };

    #[link(wasm_import_module = "overtick")]
    unsafe extern "C" {
        fn get_terrain(wx: i32, wy: i32, out_ptr: i32) -> i32;
        fn fetch_channel(channel_id: i32, out_ptr: i32, out_cap: i32) -> i32;
        fn flush_batch(in_ptr: i32, in_len: i32, out_ptr: i32, out_cap: i32) -> i32;
        fn cpu_used() -> f64;
        fn log(ptr: i32, len: i32);
        fn has_terminal_connection(fx: i32, fy: i32, tx: i32, ty: i32) -> i32;
        fn host_ext(tag: i32, ptr: i32, len: i32, out_ptr: i32, out_cap: i32) -> i32;
    }

    #[derive(Default)]
    struct ChannelCache {
        revs: [u64; CHANNEL_COUNT],
        raw_memory: Option<Vec<u8>>,
        orders: Option<Vec<MarketOrder>>,
        market_history: Option<Vec<MarketHistoryEntry>>,
        transactions: Option<Vec<MarketTransaction>>,
        flags: Option<Vec<Flag>>,
        power_creeps: Option<Vec<PowerCreepAccount>>,
        room_status: Option<BTreeMap<RoomName, RoomStatusInfo>>,
        usernames: Option<BTreeMap<UserId, SmolStr>>,
        my_sites: Option<Vec<(RoomName, ConstructionSite)>>,
        terminal_network: Option<Option<TerminalNetwork>>,
        rules: Option<ServerRules>,
    }

    #[derive(Default)]
    struct GuestState {
        inbound_buf: Vec<u8>,
        room_pool: Vec<RoomState>,
        terrains: BTreeMap<RoomName, Option<Terrain>>,
        channels: ChannelCache,
        out_buf: Vec<u8>,
        refusal_buf: Vec<u8>,
    }

    thread_local! {
        static GUEST: RefCell<GuestState> = RefCell::new(GuestState::default());
    }

    pub fn wasm_alloc(len: i32) -> i32 {
        let Ok(byte_len) = usize::try_from(len) else {
            return 0;
        };
        GUEST.with(|cell| {
            let mut st = cell.borrow_mut();
            st.inbound_buf.clear();
            st.inbound_buf.resize(byte_len, 0);
            st.inbound_buf.as_mut_ptr() as usize as i32
        })
    }

    fn fetch_channel_bytes(ch: ChannelId) -> Vec<u8> {
        let mut buf = vec![0u8; 4096];
        let n = unsafe {
            fetch_channel(ch.as_i32(), buf.as_mut_ptr() as usize as i32, buf.len() as i32)
        };
        if n >= 0 {
            buf.truncate(n as usize);
            return buf;
        }
        let need = (-n) as usize;
        buf.resize(need, 0);
        let n2 = unsafe {
            fetch_channel(ch.as_i32(), buf.as_mut_ptr() as usize as i32, buf.len() as i32)
        };
        buf.truncate(usize::try_from(n2).unwrap_or(0));
        buf
    }

    fn fetch_terrain_raw(room: RoomName) -> Option<Terrain> {
        let mut raw = [0u8; TERRAIN_BYTES];
        let found = unsafe {
            get_terrain(i32::from(room.wx), i32::from(room.wy), raw.as_mut_ptr() as usize as i32)
        };
        (found != 0).then(|| Terrain::from_bytes(raw))
    }

    fn seed_cell<T>(slot: &mut Option<T>, prev_rev: u64, cur_rev: u64) -> OnceCell<T> {
        let cell = OnceCell::new();
        if prev_rev != 0
            && prev_rev == cur_rev
            && let Some(val) = slot.take()
        {
            let _ = cell.set(val);
        } else {
            *slot = None;
        }
        cell
    }

    const HOST_EXT_ROOM_STATUS: i32 = 0x4F54_0001;

    fn query_room_status_ext(room: RoomName) -> Option<RoomStatusInfo> {
        let mut inp = [0u8; 4];
        inp[0..2].copy_from_slice(&room.wx.to_le_bytes());
        inp[2..4].copy_from_slice(&room.wy.to_le_bytes());
        let mut out = [0u8; 6];
        let n = unsafe {
            host_ext(
                HOST_EXT_ROOM_STATUS,
                inp.as_ptr() as usize as i32,
                4,
                out.as_mut_ptr() as usize as i32,
                6,
            )
        };
        if n < 1 {
            return None;
        }
        let status = match out[0] {
            0 => RoomStatusKind::Normal,
            1 => RoomStatusKind::Closed,
            2 => RoomStatusKind::Novice,
            3 => RoomStatusKind::Respawn,
            _ => return None,
        };
        let end_time = if n >= 6 && out[1] != 0 {
            Some(u32::from_le_bytes([out[2], out[3], out[4], out[5]]))
        } else {
            None
        };
        Some(RoomStatusInfo { status, end_time })
    }

    struct WasmReadBackend {
        frame: TickFrame,
        terrains: RefCell<BTreeMap<RoomName, Option<Terrain>>>,
        queried_status: RefCell<BTreeMap<RoomName, Option<RoomStatusInfo>>>,
        raw_memory: OnceCell<Vec<u8>>,
        orders: OnceCell<Vec<MarketOrder>>,
        market_history: OnceCell<Vec<MarketHistoryEntry>>,
        transactions: OnceCell<Vec<MarketTransaction>>,
        flags: OnceCell<Vec<Flag>>,
        power_creeps: OnceCell<Vec<PowerCreepAccount>>,
        room_status: OnceCell<BTreeMap<RoomName, RoomStatusInfo>>,
        usernames: OnceCell<BTreeMap<UserId, SmolStr>>,
        my_sites: OnceCell<Vec<(RoomName, ConstructionSite)>>,
        terminal_network: OnceCell<Option<TerminalNetwork>>,
        rules: OnceCell<ServerRules>,
    }

    impl WasmReadBackend {
        fn new(
            frame: TickFrame,
            terrains: BTreeMap<RoomName, Option<Terrain>>,
            cache: &mut ChannelCache,
        ) -> Self {
            let revs = frame.header.channel_revs;
            let r = |ch: ChannelId| (cache.revs[ch.index()], revs[ch.index()]);
            let (pr, cr) = r(ChannelId::RawMemory);
            let raw_memory = seed_cell(&mut cache.raw_memory, pr, cr);
            let (pr, cr) = r(ChannelId::MarketOrders);
            let orders = seed_cell(&mut cache.orders, pr, cr);
            let (pr, cr) = r(ChannelId::MarketHistory);
            let market_history = seed_cell(&mut cache.market_history, pr, cr);
            let (pr, cr) = r(ChannelId::Transactions);
            let transactions = seed_cell(&mut cache.transactions, pr, cr);
            let (pr, cr) = r(ChannelId::Flags);
            let flags = seed_cell(&mut cache.flags, pr, cr);
            let (pr, cr) = r(ChannelId::PowerCreeps);
            let power_creeps = seed_cell(&mut cache.power_creeps, pr, cr);
            let (pr, cr) = r(ChannelId::RoomStatus);
            let room_status = seed_cell(&mut cache.room_status, pr, cr);
            let (pr, cr) = r(ChannelId::Usernames);
            let usernames = seed_cell(&mut cache.usernames, pr, cr);
            let (pr, cr) = r(ChannelId::MySites);
            let my_sites = seed_cell(&mut cache.my_sites, pr, cr);
            let (pr, cr) = r(ChannelId::TerminalNetwork);
            let terminal_network = seed_cell(&mut cache.terminal_network, pr, cr);
            let (pr, cr) = r(ChannelId::Rules);
            let rules = seed_cell(&mut cache.rules, pr, cr);
            Self {
                frame,
                terrains: RefCell::new(terrains),
                queried_status: RefCell::new(BTreeMap::new()),
                raw_memory,
                orders,
                market_history,
                transactions,
                flags,
                power_creeps,
                room_status,
                usernames,
                my_sites,
                terminal_network,
                rules,
            }
        }

        fn save_back(self, st: &mut GuestState) {
            let revs = self.frame.header.channel_revs;
            st.channels.revs = revs;
            st.channels.raw_memory = self.raw_memory.into_inner();
            st.channels.orders = self.orders.into_inner();
            st.channels.market_history = self.market_history.into_inner();
            st.channels.transactions = self.transactions.into_inner();
            st.channels.flags = self.flags.into_inner();
            st.channels.power_creeps = self.power_creeps.into_inner();
            st.channels.room_status = self.room_status.into_inner();
            st.channels.usernames = self.usernames.into_inner();
            st.channels.my_sites = self.my_sites.into_inner();
            st.channels.terminal_network = self.terminal_network.into_inner();
            st.channels.rules = self.rules.into_inner();
            st.terrains = self.terrains.into_inner();
            for (_, room) in self.frame.rooms {
                st.room_pool.push(room);
            }
        }
    }

    impl ReadBackend for WasmReadBackend {
        fn time(&self) -> u32 {
            self.frame.header.time
        }

        fn user_id(&self) -> UserId {
            self.frame.header.user
        }

        fn user(&self) -> Option<&UserState> {
            self.frame.header.user_state.as_ref()
        }

        fn cpu(&self) -> CpuInfo {
            self.frame.header.cpu
        }

        fn cpu_used(&self) -> f64 {
            unsafe { cpu_used() }
        }

        fn rules(&self) -> &ServerRules {
            self.rules.get_or_init(|| {
                decode_rules(&fetch_channel_bytes(ChannelId::Rules)).unwrap_or_default()
            })
        }

        fn season12_score(&self) -> u64 {
            self.frame.header.season12_score
        }

        fn user_site_count(&self) -> usize {
            self.frame.header.user_site_count as usize
        }

        fn visible_rooms(&self) -> VisibleRoomsRef<'_> {
            VisibleRoomsRef::Owned(&self.frame.rooms)
        }

        fn terrain(&self, room: RoomName) -> Option<Cow<'_, Terrain>> {
            if let Some(vis) = self.frame.rooms.get(&room) {
                return Some(Cow::Borrowed(&vis.terrain));
            }
            let mut cache = self.terrains.borrow_mut();
            if let Some(cached) = cache.get(&room) {
                return cached.clone().map(Cow::Owned);
            }
            let fetched = fetch_terrain_raw(room);
            cache.insert(room, fetched.clone());
            fetched.map(Cow::Owned)
        }

        fn has_terminal_connection(&self, from: RoomName, to: RoomName) -> bool {
            unsafe {
                has_terminal_connection(
                    i32::from(from.wx),
                    i32::from(from.wy),
                    i32::from(to.wx),
                    i32::from(to.wy),
                ) != 0
            }
        }

        fn terminal_network(&self) -> Option<&TerminalNetwork> {
            self.terminal_network
                .get_or_init(|| {
                    decode_terminal_network(&fetch_channel_bytes(ChannelId::TerminalNetwork))
                        .unwrap_or(None)
                })
                .as_ref()
        }

        fn orders(&self) -> &[MarketOrder] {
            self.orders.get_or_init(|| {
                decode_market_orders(&fetch_channel_bytes(ChannelId::MarketOrders))
                    .unwrap_or_default()
            })
        }

        fn market_history(&self) -> &[MarketHistoryEntry] {
            self.market_history.get_or_init(|| {
                decode_market_history(&fetch_channel_bytes(ChannelId::MarketHistory))
                    .unwrap_or_default()
            })
        }

        fn transactions(&self) -> &[MarketTransaction] {
            self.transactions.get_or_init(|| {
                decode_transactions(&fetch_channel_bytes(ChannelId::Transactions))
                    .unwrap_or_default()
            })
        }

        fn flags(&self) -> &[Flag] {
            self.flags.get_or_init(|| {
                decode_flags(&fetch_channel_bytes(ChannelId::Flags)).unwrap_or_default()
            })
        }

        fn power_creeps(&self) -> &[PowerCreepAccount] {
            self.power_creeps.get_or_init(|| {
                decode_power_creeps(&fetch_channel_bytes(ChannelId::PowerCreeps))
                    .unwrap_or_default()
            })
        }

        fn my_construction_sites(&self) -> &[(RoomName, ConstructionSite)] {
            self.my_sites.get_or_init(|| {
                decode_my_sites(&fetch_channel_bytes(ChannelId::MySites)).unwrap_or_default()
            })
        }

        fn room_status(&self, room: RoomName) -> Option<RoomStatusInfo> {
            if let Some(&info) = self.room_statuses().get(&room) {
                return Some(info);
            }
            let mut cache = self.queried_status.borrow_mut();
            if let Some(&cached) = cache.get(&room) {
                return cached;
            }
            let queried = query_room_status_ext(room);
            cache.insert(room, queried);
            queried
        }

        fn room_statuses(&self) -> &BTreeMap<RoomName, RoomStatusInfo> {
            self.room_status.get_or_init(|| {
                decode_room_status(&fetch_channel_bytes(ChannelId::RoomStatus)).unwrap_or_default()
            })
        }

        fn username(&self, user: UserId) -> Option<&str> {
            self.usernames
                .get_or_init(|| {
                    decode_usernames(&fetch_channel_bytes(ChannelId::Usernames)).unwrap_or_default()
                })
                .get(&user)
                .map(SmolStr::as_str)
        }

        fn raw_memory(&self) -> &[u8] {
            self.raw_memory.get_or_init(|| fetch_channel_bytes(ChannelId::RawMemory))
        }

        fn segments(&self) -> &BTreeMap<u8, String> {
            &self.frame.segments
        }

        fn foreign_segment(&self) -> Option<&ForeignSegment> {
            self.frame.foreign_segment.as_ref()
        }

        fn host_ext_query(&self, tag: i32, input: &[u8]) -> Option<Vec<u8>> {
            let mut out = vec![0u8; 4096];
            let mut n = unsafe {
                host_ext(
                    tag,
                    input.as_ptr() as usize as i32,
                    input.len() as i32,
                    out.as_mut_ptr() as usize as i32,
                    out.len() as i32,
                )
            };
            if n < -1 {
                let need = (-n) as usize;
                out.resize(need, 0);
                n = unsafe {
                    host_ext(
                        tag,
                        input.as_ptr() as usize as i32,
                        input.len() as i32,
                        out.as_mut_ptr() as usize as i32,
                        out.len() as i32,
                    )
                };
            }
            if n < 0 {
                return None;
            }
            out.truncate(n as usize);
            Some(out)
        }
    }

    struct WasmWriteBackend<'a> {
        #[cfg(feature = "local-validate")]
        read: &'a WasmReadBackend,
        #[cfg(not(feature = "local-validate"))]
        _read: &'a WasmReadBackend,
        batch: TickBatch,
        #[cfg(feature = "local-validate")]
        val_ctx: Option<IntentValidationCtx>,
        #[cfg(feature = "local-validate")]
        global_ctx: GlobalValidationCtx,
        out_buf: Vec<u8>,
        refusal_buf: Vec<u8>,
    }

    impl<'a> WasmWriteBackend<'a> {
        fn new(read: &'a WasmReadBackend, out_buf: Vec<u8>, refusal_buf: Vec<u8>) -> Self {
            Self {
                #[cfg(feature = "local-validate")]
                read,
                #[cfg(not(feature = "local-validate"))]
                _read: read,
                batch: TickBatch::default(),
                #[cfg(feature = "local-validate")]
                val_ctx: None,
                #[cfg(feature = "local-validate")]
                global_ctx: GlobalValidationCtx::default(),
                out_buf,
                refusal_buf,
            }
        }

        #[cfg(feature = "local-validate")]
        fn init_validation_ctx(&mut self) -> &mut IntentValidationCtx {
            self.val_ctx.get_or_insert_with(|| {
                let mut ctx = IntentValidationCtx::default()
                    .with_room_status(self.read.room_statuses().clone());
                let user = self.read.user_id();
                let time = self.read.time();
                let mut visible_sites = 0usize;
                for room in self.read.frame.rooms.values() {
                    if let Some(owner) = room.safe_mode_owner(time) {
                        ctx.mark_safe_mode_active(owner);
                    }
                    ctx.seed_room_entities(room);
                    visible_sites += room.sites.iter().filter(|s| s.owner == user).count();
                }
                for (_, site) in self.read.my_construction_sites() {
                    if site.structure_type == overtick_types::StructureType::Spawn
                        && let Some(ref name) = site.name
                    {
                        ctx.record_spawn_site_name(site.owner, name);
                    }
                }
                let gcl = self.read.user().map_or(0, |u| u.gcl);
                let claimed = self
                    .read
                    .frame
                    .rooms
                    .values()
                    .filter(|r| r.controller().and_then(|c| c.owner) == Some(user))
                    .count() as u32;
                let mut slots = BTreeMap::new();
                slots.insert(user, gcl_level(gcl).saturating_sub(claimed));
                let mut sites = BTreeMap::new();
                sites.insert(user, self.read.user_site_count().max(visible_sites));
                ctx = ctx.with_gcl_slots(slots);
                // Seed user site count via sites map is internal; record extra via public API.
                let _ = sites;
                ctx
            })
        }

        fn flush_now(&mut self) -> Vec<IntentRefusal> {
            if self.batch.is_empty() {
                return Vec::new();
            }
            self.out_buf.clear();
            encode_tick_batch(&mut Writer::new(&mut self.out_buf), &self.batch);
            if self.refusal_buf.len() < 4096 {
                self.refusal_buf.resize(4096, 0);
            }
            let n = unsafe {
                flush_batch(
                    self.out_buf.as_ptr() as usize as i32,
                    self.out_buf.len() as i32,
                    self.refusal_buf.as_mut_ptr() as usize as i32,
                    self.refusal_buf.len() as i32,
                )
            };
            self.batch.clear();
            if n <= 0 {
                return Vec::new();
            }
            decode_refusals(&self.refusal_buf[..n as usize]).unwrap_or_default()
        }
    }

    impl WriteBackend for WasmWriteBackend<'_> {
        fn push_intent(&mut self, room: RoomName, intent: Intent) {
            self.batch.intents.push((room, intent));
        }

        fn push_global(&mut self, intent: GlobalIntent) {
            self.batch.global_intents.push(intent);
        }

        fn try_submit(&mut self, room_name: RoomName, intent: Intent) -> Result<(), ErrorCode> {
            #[cfg(feature = "local-validate")]
            {
                let user = self.read.user_id();
                let time = self.read.time();
                let rooms = &self.read.frame.rooms;
                if let Some(room) = rooms.get(&room_name) {
                    let net = self.read.terminal_network();
                    let ctx = self.init_validation_ctx();
                    validate_visible_intent(room, rooms, time, user, &intent, ctx, net)?;
                    ctx.record_accepted_intent(room, user, &intent);
                } else if !matches!(
                    intent,
                    Intent::Room(overtick_types::RoomAction::RemoveConstructionSite(site_id))
                        if self.read.my_construction_sites().iter().any(|(r, s)| *r == room_name && s.id == site_id && s.owner == user)
                ) {
                    return Err(ErrorCode::NotFound);
                }
            }
            self.batch.intents.push((room_name, intent));
            Ok(())
        }

        fn try_submit_global(&mut self, intent: GlobalIntent) -> Result<(), ErrorCode> {
            #[cfg(feature = "local-validate")]
            {
                let orders: Vec<&MarketOrder> = self.read.orders().iter().collect();
                let pcs: Vec<&PowerCreepAccount> = self.read.power_creeps().iter().collect();
                let flags: Vec<&Flag> = self.read.flags().iter().collect();
                let (credits, power, user_resources) = self
                    .read
                    .user()
                    .map_or((0, 0, None), |u| (u.credits_milli, u.power, Some(&u.resources)));
                validate_global_intent_view(
                    self.read.time(),
                    self.read.user_id(),
                    credits,
                    power,
                    user_resources,
                    |rn| self.read.frame.rooms.get(&rn),
                    &orders,
                    &pcs,
                    &flags,
                    self.read.terminal_network(),
                    &intent,
                    &self.global_ctx,
                )?;
                self.global_ctx.record(self.read.user_id(), &intent);
            }
            self.batch.global_intents.push(intent);
            Ok(())
        }

        fn flush(&mut self) -> Vec<IntentRefusal> {
            self.flush_now()
        }

        fn set_raw_memory(&mut self, bytes: &[u8]) -> Result<(), ErrorCode> {
            let len = std::str::from_utf8(bytes).map_or(bytes.len(), |s| s.encode_utf16().count());
            if len > RAW_MEMORY_MAX_BYTES {
                return Err(ErrorCode::InvalidArgs);
            }
            self.batch.updated_raw_memory = Some(bytes.to_vec());
            Ok(())
        }

        fn write_segment(&mut self, id: u8, data: &str) -> Result<(), ErrorCode> {
            if usize::from(id) >= MEMORY_SEGMENT_COUNT
                || data.encode_utf16().count() > MEMORY_SEGMENT_MAX_LENGTH
            {
                return Err(ErrorCode::InvalidArgs);
            }
            if let Some(slot) = self.batch.updated_segments.iter_mut().find(|(i, _)| *i == id) {
                slot.1 = data.to_owned();
            } else {
                if self.batch.updated_segments.len() >= MEMORY_SEGMENTS_PER_TICK {
                    return Err(ErrorCode::Full);
                }
                self.batch.updated_segments.push((id, data.to_owned()));
            }
            Ok(())
        }

        fn set_active_segments(&mut self, ids: &[u8]) -> Result<(), ErrorCode> {
            if ids.len() > MEMORY_SEGMENTS_PER_TICK
                || ids.iter().any(|&i| usize::from(i) >= MEMORY_SEGMENT_COUNT)
            {
                return Err(ErrorCode::InvalidArgs);
            }
            self.batch.active_segments = Some(ids.to_vec());
            Ok(())
        }

        fn set_public_segments(&mut self, ids: &[u8]) -> Result<(), ErrorCode> {
            if ids.iter().any(|&i| usize::from(i) >= MEMORY_SEGMENT_COUNT) {
                return Err(ErrorCode::InvalidArgs);
            }
            self.batch.public_segments = Some(ids.to_vec());
            Ok(())
        }

        fn set_default_public_segment(&mut self, id: Option<u8>) -> Result<(), ErrorCode> {
            if id.is_some_and(|i| usize::from(i) >= MEMORY_SEGMENT_COUNT) {
                return Err(ErrorCode::InvalidArgs);
            }
            self.batch.default_public_segment = Some(id);
            Ok(())
        }

        fn set_active_foreign_segment(
            &mut self,
            username: Option<&str>,
            id: Option<u8>,
        ) -> Result<(), ErrorCode> {
            if id.is_some_and(|i| usize::from(i) >= MEMORY_SEGMENT_COUNT) {
                return Err(ErrorCode::InvalidArgs);
            }
            self.batch.active_foreign_segment = Some(match username {
                Some(u) => (u.to_owned(), id),
                None => (String::new(), None),
            });
            Ok(())
        }

        fn add_room_visual(&mut self, room: RoomName, data: &str) {
            if data.is_empty() {
                return;
            }
            let key = if room.is_sim() { "sim".to_owned() } else { room.to_string() };
            self.batch.visuals.push((key, data.to_owned()));
        }

        fn add_map_visual(&mut self, data: &str) {
            if data.is_empty() {
                return;
            }
            let entry = self.batch.map_visual.get_or_insert_with(String::new);
            if !entry.is_empty() && !entry.ends_with('\n') {
                entry.push('\n');
            }
            entry.push_str(data);
        }

        fn log(&mut self, message: &str) {
            if let Ok(len) = i32::try_from(message.len()) {
                unsafe { log(message.as_ptr() as usize as i32, len) };
            }
        }

        fn host_ext_notify(&mut self, tag: i32, payload: &[u8]) {
            unsafe {
                let _ = host_ext(tag, payload.as_ptr() as usize as i32, payload.len() as i32, 0, 0);
            }
        }
    }

    /// Decodes the `overtick-wire` frame from guest memory, runs `bot.tick`, and flushes outputs.
    pub fn wasm_run_tick<B: ScreepsBot>(bot: &mut B, ptr: i32, len: i32) -> i32 {
        let (Ok(addr), Ok(byte_len)) = (usize::try_from(ptr), usize::try_from(len)) else {
            return TICK_ERR_INVALID_PTR;
        };
        if addr == 0 && byte_len > 0 {
            return TICK_ERR_INVALID_PTR;
        }
        let (mut frame, missing_terrain, mut terrains, mut channels, out_buf, refusal_buf) = GUEST
            .with(|cell| {
                let mut st = cell.borrow_mut();
                let slice = unsafe { std::slice::from_raw_parts(addr as *const u8, byte_len) };
                let decoded = decode_tick_frame(slice, &mut st.room_pool);
                let terrains = std::mem::take(&mut st.terrains);
                let channels = std::mem::take(&mut st.channels);
                let out_buf = std::mem::take(&mut st.out_buf);
                let refusal_buf = std::mem::take(&mut st.refusal_buf);
                match decoded {
                    Ok((f, m)) => (Some(f), m, terrains, channels, out_buf, refusal_buf),
                    Err(_) => (None, Vec::new(), terrains, channels, out_buf, refusal_buf),
                }
            });
        let Some(mut frame) = frame.take() else {
            return TICK_ERR_DECODE;
        };
        for rn in missing_terrain {
            let terrain = terrains
                .entry(rn)
                .or_insert_with(|| fetch_terrain_raw(rn))
                .clone()
                .unwrap_or_default();
            if let Some(r) = frame.rooms.get_mut(&rn) {
                r.terrain = terrain;
            }
        }
        for (&rn, r) in &frame.rooms {
            terrains.entry(rn).or_insert_with(|| Some(r.terrain.clone()));
        }

        let read_be = WasmReadBackend::new(frame, terrains, &mut channels);
        let (out_buf, refusal_buf) = {
            let mut write_be = WasmWriteBackend::new(&read_be, out_buf, refusal_buf);
            {
                let world = WorldView::new(&read_be);
                let mut out = TickOut::new(&mut write_be);
                bot.tick(&world, &mut out);
            }
            let _ = write_be.flush_now();
            (write_be.out_buf, write_be.refusal_buf)
        };
        GUEST.with(|cell| {
            let mut st = cell.borrow_mut();
            st.channels = channels;
            read_be.save_back(&mut st);
            st.out_buf = out_buf;
            st.refusal_buf = refusal_buf;
        });
        TICK_OK
    }
}

#[cfg(target_arch = "wasm32")]
pub use guest::{wasm_alloc, wasm_run_tick};

/// Exports a `ScreepsBot + Default` as a unified `overtick-wire` guest module on `wasm32`,
/// runnable natively in `overtick-server` (Wasmtime) AND on Official Screeps via `overtick-bridge-js`.
#[macro_export]
macro_rules! export_bot {
    ($bot_ty:ty) => {
        #[cfg(target_arch = "wasm32")]
        #[allow(unsafe_code)]
        mod __overtick_wasm_export {
            use std::cell::RefCell;

            use super::*;

            thread_local! {
                static BOT_INSTANCE: RefCell<Option<$bot_ty>> = const { RefCell::new(None) };
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn overtick_alloc(len: i32) -> i32 {
                $crate::wasm_abi::wasm_alloc(len)
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn overtick_tick(ptr: i32, len: i32) -> i32 {
                BOT_INSTANCE.with(|cell| {
                    let mut slot = cell.borrow_mut();
                    let bot = slot.get_or_insert_with(<$bot_ty as Default>::default);
                    $crate::wasm_abi::wasm_run_tick(bot, ptr, len)
                })
            }
        }
    };
}
