/// Shared Wasm ABI symbol names used by both `overtick-sdk` (guest) and `overtick-runtime-wasm` (host).
pub const ABI_MODULE: &str = "overtick";
pub const FN_SUBMIT_INTENT: &str = "submit_intent";
pub const FN_SUBMIT_GLOBAL_INTENT: &str = "submit_global_intent";
pub const FN_GET_TERRAIN: &str = "get_terrain";
pub const FN_RAW_MEMORY_LEN: &str = "raw_memory_len";
pub const FN_READ_RAW_MEMORY: &str = "read_raw_memory";
pub const FN_WRITE_RAW_MEMORY: &str = "write_raw_memory";
pub const FN_CPU_USED: &str = "cpu_used";
pub const FN_LOG: &str = "log";

pub const EXPORT_MEMORY: &str = "memory";
pub const EXPORT_ALLOC: &str = "overtick_alloc";
pub const EXPORT_TICK: &str = "overtick_tick";

/// Return codes from `overtick_tick`.
pub const TICK_OK: i32 = 0;
pub const TICK_ERR_DECODE: i32 = -1;
pub const TICK_ERR_INVALID_PTR: i32 = -2;

#[cfg(target_arch = "wasm32")]
#[allow(unsafe_code)]
mod guest {
    use std::{borrow::Cow, cell::RefCell, collections::BTreeMap};

    use overtick_types::{
        ErrorCode, Flag, GlobalIntent, Intent, IntentEnvelope, MarketOrder, RoomName, RoomState,
        TERRAIN_BYTES, Terrain, TickSnapshot, UserId, UserState,
    };

    use super::{TICK_ERR_DECODE, TICK_ERR_INVALID_PTR, TICK_OK};
    use crate::{GameCtx, HostBackend, SdkBot};

    #[link(wasm_import_module = "overtick")]
    unsafe extern "C" {
        fn submit_intent(ptr: i32, len: i32) -> i32;
        fn submit_global_intent(ptr: i32, len: i32) -> i32;
        fn get_terrain(wx: i32, wy: i32, out_ptr: i32) -> i32;
        fn raw_memory_len() -> i32;
        fn read_raw_memory(out_ptr: i32, out_len: i32) -> i32;
        fn write_raw_memory(ptr: i32, len: i32) -> i32;
        fn cpu_used() -> f64;
        fn log(ptr: i32, len: i32);
    }

    thread_local! {
        static INBOUND_BUF: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        static TERRAIN_CACHE: RefCell<BTreeMap<RoomName, Option<Terrain>>> =
            const { RefCell::new(BTreeMap::new()) };
    }

    /// Reserves a guest buffer for the host to copy the serialized `TickSnapshot` into.
    pub fn wasm_alloc(len: i32) -> i32 {
        let Ok(byte_len) = usize::try_from(len) else {
            return 0;
        };
        INBOUND_BUF.with(|cell| {
            let mut buf = cell.borrow_mut();
            buf.clear();
            buf.resize(byte_len, 0);
            buf.as_mut_ptr() as usize as i32
        })
    }

    struct WasmBackend {
        snapshot: TickSnapshot,
    }

    impl HostBackend for WasmBackend {
        fn time(&self) -> u32 {
            self.snapshot.time
        }

        fn user_id(&self) -> UserId {
            self.snapshot.user
        }

        fn user(&self) -> Option<&UserState> {
            self.snapshot.user_state.as_ref()
        }

        fn room_names(&self) -> Vec<RoomName> {
            self.snapshot.rooms.keys().copied().collect()
        }

        fn room(&self, name: RoomName) -> Option<&RoomState> {
            self.snapshot.rooms.get(&name)
        }

        fn terrain(&self, room: RoomName) -> Option<Cow<'_, Terrain>> {
            if let Some(visible) = self.snapshot.rooms.get(&room) {
                return Some(Cow::Borrowed(&visible.terrain));
            }
            TERRAIN_CACHE.with(|cell| {
                let mut cache = cell.borrow_mut();
                if let Some(cached) = cache.get(&room) {
                    return cached.clone().map(Cow::Owned);
                }
                let mut raw = [0u8; TERRAIN_BYTES];
                let found = unsafe {
                    get_terrain(
                        i32::from(room.wx),
                        i32::from(room.wy),
                        raw.as_mut_ptr() as usize as i32,
                    )
                };
                let fetched = (found != 0).then(|| Terrain::from_bytes(raw));
                cache.insert(room, fetched.clone());
                fetched.map(Cow::Owned)
            })
        }

        fn market_orders(&self) -> Vec<MarketOrder> {
            self.snapshot.orders.clone()
        }

        fn flags(&self) -> Vec<Flag> {
            self.snapshot.flags.clone()
        }

        fn power_creeps(&self) -> Vec<overtick_types::PowerCreepAccount> {
            self.snapshot.power_creeps.clone()
        }

        fn transactions(&self) -> Vec<overtick_types::MarketTransaction> {
            self.snapshot.transactions.clone()
        }

        fn room_status(&self, room: RoomName) -> Option<overtick_types::RoomStatusInfo> {
            self.snapshot.room_status.get(&room).copied()
        }

        fn my_construction_sites(&self) -> Vec<(RoomName, overtick_types::ConstructionSite)> {
            self.snapshot.my_construction_sites.clone()
        }

        fn market_history(&self) -> Vec<overtick_types::MarketHistoryEntry> {
            self.snapshot.market_history.clone()
        }

        fn username(&self, user: UserId) -> Option<smol_str::SmolStr> {
            self.snapshot.usernames.get(&user).cloned()
        }

        fn season12_score(&self) -> u64 {
            self.snapshot.season12_score
        }

        fn has_terminal_connection(&self, from: RoomName, to: RoomName) -> bool {
            self.snapshot.terminal_network.as_ref().is_none_or(|net| net.is_connected(from, to))
        }

        fn submit_intent(&mut self, room: RoomName, intent: Intent) -> Result<(), ErrorCode> {
            let envelope = IntentEnvelope { room, intent };
            let Ok(encoded) = postcard::to_allocvec(&envelope) else {
                return Err(ErrorCode::InvalidArgs);
            };
            let Ok(len) = i32::try_from(encoded.len()) else {
                return Err(ErrorCode::InvalidArgs);
            };
            let code = unsafe { submit_intent(encoded.as_ptr() as usize as i32, len) };
            ErrorCode::from_ffi_code(code)
        }

        fn submit_global(&mut self, intent: GlobalIntent) -> Result<(), ErrorCode> {
            let Ok(encoded) = postcard::to_allocvec(&intent) else {
                return Err(ErrorCode::InvalidArgs);
            };
            let Ok(len) = i32::try_from(encoded.len()) else {
                return Err(ErrorCode::InvalidArgs);
            };
            let code = unsafe { submit_global_intent(encoded.as_ptr() as usize as i32, len) };
            ErrorCode::from_ffi_code(code)
        }

        fn raw_memory(&self) -> Cow<'_, [u8]> {
            let len = unsafe { raw_memory_len() };
            let Ok(byte_len) = usize::try_from(len) else {
                return Cow::Borrowed(&[]);
            };
            if byte_len == 0 {
                return Cow::Borrowed(&[]);
            }
            let mut buf = vec![0u8; byte_len];
            let copied = unsafe { read_raw_memory(buf.as_mut_ptr() as usize as i32, len) };
            let copied_len = usize::try_from(copied).unwrap_or(0).min(byte_len);
            buf.truncate(copied_len);
            Cow::Owned(buf)
        }

        fn set_raw_memory(&mut self, bytes: &[u8]) -> Result<(), ErrorCode> {
            let Ok(len) = i32::try_from(bytes.len()) else {
                return Err(ErrorCode::InvalidArgs);
            };
            let code = unsafe { write_raw_memory(bytes.as_ptr() as usize as i32, len) };
            ErrorCode::from_ffi_code(code)
        }

        fn cpu_used(&self) -> f64 {
            unsafe { cpu_used() }
        }

        fn log(&mut self, message: &str) {
            if let Ok(len) = i32::try_from(message.len()) {
                unsafe { log(message.as_ptr() as usize as i32, len) };
            }
        }
    }

    /// Decodes the snapshot written into guest memory and invokes `bot.tick`.
    pub fn wasm_run_tick<B: SdkBot>(bot: &mut B, ptr: i32, len: i32) -> i32 {
        let (Ok(addr), Ok(byte_len)) = (usize::try_from(ptr), usize::try_from(len)) else {
            return TICK_ERR_INVALID_PTR;
        };
        if addr == 0 && byte_len > 0 {
            return TICK_ERR_INVALID_PTR;
        }
        let slice = unsafe { std::slice::from_raw_parts(addr as *const u8, byte_len) };
        let Ok(snapshot) = postcard::from_bytes::<TickSnapshot>(slice) else {
            return TICK_ERR_DECODE;
        };
        let mut backend = WasmBackend { snapshot };
        let mut ctx = GameCtx::new(&mut backend);
        bot.tick(&mut ctx);
        TICK_OK
    }
}

#[cfg(target_arch = "wasm32")]
pub use guest::{wasm_alloc, wasm_run_tick};

/// Exports a `SdkBot + Default` as a Wasmtime-compatible overtick guest module on `wasm32`,
/// while expanding to a no-op on native targets so the same crate builds for both.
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
