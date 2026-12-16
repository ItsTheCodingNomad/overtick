use std::collections::BTreeMap;

use overtick_engine::{
    Bot, GlobalValidationCtx, IntentSink, IntentValidationCtx, World, WorldSnapshot,
    validate_global_intent_snapshot, validate_visible_intent,
};
use overtick_sdk::wasm_abi::{
    ABI_MODULE, EXPORT_ALLOC, EXPORT_MEMORY, EXPORT_TICK, FN_CPU_USED, FN_GET_TERRAIN, FN_LOG,
    FN_RAW_MEMORY_LEN, FN_READ_RAW_MEMORY, FN_SUBMIT_GLOBAL_INTENT, FN_SUBMIT_INTENT,
    FN_WRITE_RAW_MEMORY, TICK_OK,
};
use overtick_types::{
    ErrorCode, GlobalIntent, Intent, IntentEnvelope, RoomName, TERRAIN_BYTES, Terrain,
    TickSnapshot, UserId, constants::RAW_MEMORY_MAX_BYTES,
};
use wasmtime::{
    Caller, Config, Engine, Instance, Linker, Memory, Module, Store, StoreLimits,
    StoreLimitsBuilder, Trap, TypedFunc,
};

use crate::config::{SandboxConfig, TickOutcome, WasmError, WasmTickResult};

/// Shared deterministic Wasmtime engine configured with fuel, epoch interruption,
/// and canonical NaNs for cross-CPU determinism.
#[derive(Clone)]
pub struct WasmEngine {
    engine: Engine,
}

impl std::fmt::Debug for WasmEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WasmEngine").finish_non_exhaustive()
    }
}

impl WasmEngine {
    pub fn new() -> Result<Self, WasmError> {
        let mut cfg = Config::new();
        cfg.consume_fuel(true);
        cfg.epoch_interruption(true);
        cfg.cranelift_nan_canonicalization(true);
        let engine = Engine::new(&cfg).map_err(|e| WasmError::EngineInit(e.to_string()))?;
        Ok(Self { engine })
    }

    pub fn compile(&self, wasm_bytes: &[u8]) -> Result<WasmModule, WasmError> {
        let module =
            Module::new(&self.engine, wasm_bytes).map_err(|e| WasmError::Compile(e.to_string()))?;
        Ok(WasmModule { engine: self.engine.clone(), module })
    }

    /// Advances the global epoch counter, interrupting any guest that exceeded `epoch_ticks_limit`.
    pub fn increment_epoch(&self) {
        self.engine.increment_epoch();
    }
}

/// Compiled Wasmtime bot module ready to instantiate per player.
#[derive(Clone)]
pub struct WasmModule {
    engine: Engine,
    module: Module,
}

impl std::fmt::Debug for WasmModule {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WasmModule").finish_non_exhaustive()
    }
}

impl WasmModule {
    pub fn instantiate(&self, config: SandboxConfig) -> Result<WasmBotInstance, WasmError> {
        WasmBotInstance::new(&self.engine, &self.module, config)
    }
}

struct ActiveTick {
    snapshot: TickSnapshot,
    raw_memory: Vec<u8>,
    updated_raw_memory: Option<Vec<u8>>,
    validation_ctx: IntentValidationCtx,
    global_ctx: GlobalValidationCtx,
    accepted: BTreeMap<RoomName, Vec<(UserId, Intent)>>,
    global_accepted: Vec<(UserId, GlobalIntent)>,
    accepted_count: u32,
    fuel_budget: u64,
    logs: Vec<String>,
}

struct HostState {
    config: SandboxConfig,
    limits: StoreLimits,
    terrains: BTreeMap<RoomName, Terrain>,
    active: Option<ActiveTick>,
}

/// Persistent sandboxed Wasmtime instance for a single player bot.
pub struct WasmBotInstance {
    engine: Engine,
    module: Module,
    store: Store<HostState>,
    memory: Memory,
    alloc_fn: TypedFunc<i32, i32>,
    tick_fn: TypedFunc<(i32, i32), i32>,
    last_result: Option<WasmTickResult>,
}

type InstantiatedGuest =
    (Store<HostState>, Memory, TypedFunc<i32, i32>, TypedFunc<(i32, i32), i32>);

impl std::fmt::Debug for WasmBotInstance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WasmBotInstance")
            .field("config", &self.store.data().config)
            .field("last_outcome", &self.last_result.as_ref().map(|r| &r.outcome))
            .finish()
    }
}

impl WasmBotInstance {
    fn instantiate_guest(
        engine: &Engine,
        module: &Module,
        config: SandboxConfig,
    ) -> Result<InstantiatedGuest, WasmError> {
        let limits = StoreLimitsBuilder::new().memory_size(config.max_memory_bytes).build();
        let state = HostState { config, limits, terrains: BTreeMap::new(), active: None };
        let mut store = Store::new(engine, state);
        store.limiter(|s| &mut s.limits);
        // Allow bounded fuel + epoch budget for Wasm start/init if any.
        let init_fuel = config.total_fuel_budget().max(1_000_000);
        store.set_fuel(init_fuel).map_err(|e| WasmError::Instantiate(e.to_string()))?;
        store.set_epoch_deadline(config.epoch_ticks_limit.max(1));

        let mut linker = Linker::<HostState>::new(engine);
        register_host_imports(&mut linker)?;

        let instance: Instance = linker
            .instantiate(&mut store, module)
            .map_err(|e| WasmError::Instantiate(e.to_string()))?;

        let memory = instance
            .get_memory(&mut store, EXPORT_MEMORY)
            .ok_or(WasmError::MissingExport(EXPORT_MEMORY))?;
        let alloc_fn = instance
            .get_typed_func::<i32, i32>(&mut store, EXPORT_ALLOC)
            .map_err(|_| WasmError::MissingExport(EXPORT_ALLOC))?;
        let tick_fn = instance
            .get_typed_func::<(i32, i32), i32>(&mut store, EXPORT_TICK)
            .map_err(|_| WasmError::MissingExport(EXPORT_TICK))?;

        Ok((store, memory, alloc_fn, tick_fn))
    }

    fn new(engine: &Engine, module: &Module, config: SandboxConfig) -> Result<Self, WasmError> {
        let (store, memory, alloc_fn, tick_fn) = Self::instantiate_guest(engine, module, config)?;
        Ok(Self {
            engine: engine.clone(),
            module: module.clone(),
            store,
            memory,
            alloc_fn,
            tick_fn,
            last_result: None,
        })
    }

    fn reset_after_trap(&mut self, config: SandboxConfig) -> Result<(), WasmError> {
        // Wasm traps bypass Rust Drop, leaving guest RefCells (BOT_INSTANCE/TERRAIN_CACHE) borrowed.
        let (store, memory, alloc_fn, tick_fn) =
            Self::instantiate_guest(&self.engine, &self.module, config)?;
        self.store = store;
        self.memory = memory;
        self.alloc_fn = alloc_fn;
        self.tick_fn = tick_fn;
        Ok(())
    }

    #[must_use]
    pub fn last_result(&self) -> Option<&WasmTickResult> {
        self.last_result.as_ref()
    }

    pub fn run_tick(&mut self, world: &World, user: UserId) -> Result<WasmTickResult, WasmError> {
        let snapshot = WorldSnapshot::for_user(world, user);
        self.run_snapshot(&snapshot)
    }

    pub fn run_snapshot(
        &mut self,
        snapshot: &WorldSnapshot<'_>,
    ) -> Result<WasmTickResult, WasmError> {
        let tick_snapshot = snapshot.to_tick_snapshot();
        let encoded =
            postcard::to_allocvec(&tick_snapshot).map_err(|e| WasmError::Encode(e.to_string()))?;
        let terrains = snapshot.all_terrains();
        let config = self.store.data().config;
        let fuel_budget = config.total_fuel_budget();

        let validation_ctx = IntentValidationCtx::from_snapshot(&tick_snapshot);
        self.store.data_mut().terrains = terrains;
        self.store.data_mut().active = Some(ActiveTick {
            snapshot: tick_snapshot,
            raw_memory: snapshot.raw_memory().to_vec(),
            updated_raw_memory: None,
            validation_ctx,
            global_ctx: GlobalValidationCtx::default(),
            accepted: BTreeMap::new(),
            global_accepted: Vec::new(),
            accepted_count: 0,
            fuel_budget,
            logs: Vec::new(),
        });

        let _ = self.store.set_fuel(fuel_budget);
        self.store.set_epoch_deadline(config.epoch_ticks_limit.max(1));

        let outcome = self.invoke_guest(&encoded);
        let remaining_fuel = self.store.get_fuel().unwrap_or(0);
        let fuel_consumed = fuel_budget.saturating_sub(remaining_fuel);
        let cpu_used = config.fuel_to_cpu(fuel_consumed);

        let discarded = !matches!(outcome, TickOutcome::Ok | TickOutcome::GuestError(_));
        let (intents, global_intents, accepted_intents, logs, updated_raw_memory) =
            match self.store.data_mut().active.take() {
                Some(active) if discarded => (BTreeMap::new(), Vec::new(), 0, active.logs, None),
                Some(active) => (
                    active.accepted,
                    active.global_accepted,
                    active.accepted_count,
                    active.logs,
                    active.updated_raw_memory,
                ),
                None => (BTreeMap::new(), Vec::new(), 0, Vec::new(), None),
            };
        if !matches!(outcome, TickOutcome::Ok | TickOutcome::GuestError(_)) {
            self.reset_after_trap(config)?;
        }

        let result = WasmTickResult {
            outcome,
            cpu_used,
            fuel_consumed,
            accepted_intents,
            intents,
            global_intents,
            logs,
            updated_raw_memory,
            updated_segments: BTreeMap::new(),
            active_segments: None,
            public_segments: None,
            default_public_segment: None,
            active_foreign_segment: None,
            visuals: BTreeMap::new(),
            map_visual: None,
        };
        self.last_result = Some(result.clone());
        Ok(result)
    }

    fn invoke_guest(&mut self, encoded: &[u8]) -> TickOutcome {
        let Ok(byte_len) = i32::try_from(encoded.len()) else {
            return TickOutcome::AllocFailed;
        };
        let ptr = match self.alloc_fn.call(&mut self.store, byte_len) {
            Ok(p) if p > 0 || encoded.is_empty() => p,
            Ok(_) => return TickOutcome::AllocFailed,
            Err(err) => return classify_wasm_error(&err),
        };
        let Ok(offset) = usize::try_from(ptr) else {
            return TickOutcome::AllocFailed;
        };
        if self.memory.write(&mut self.store, offset, encoded).is_err() {
            return TickOutcome::AllocFailed;
        }
        match self.tick_fn.call(&mut self.store, (ptr, byte_len)) {
            Ok(TICK_OK) => TickOutcome::Ok,
            Ok(code) => TickOutcome::GuestError(code),
            Err(err) => classify_wasm_error(&err),
        }
    }
}

impl Bot for WasmBotInstance {
    fn tick(&mut self, snapshot: &WorldSnapshot<'_>, sink: &mut IntentSink<'_>) {
        let Ok(res) = self.run_snapshot(snapshot) else {
            return;
        };
        if let Some(mem) = res.updated_raw_memory {
            let _ = sink.set_raw_memory(mem);
        }
        for (id, data) in res.updated_segments {
            let _ = sink.write_segment(id, data);
        }
        if let Some(ids) = res.active_segments {
            let _ = sink.set_active_segments(ids);
        }
        if let Some(ids) = res.public_segments {
            let _ = sink.set_public_segments(ids);
        }
        if let Some(id) = res.default_public_segment {
            let _ = sink.set_default_public_segment(id);
        }
        if let Some((u, id)) = res.active_foreign_segment {
            let _ = sink.set_active_foreign_segment((!u.is_empty()).then_some(u), id);
        }
        for (room, data) in res.visuals {
            if let Ok(rn) = room.parse() {
                sink.add_room_visual(rn, &data);
            }
        }
        if let Some(mv) = res.map_visual {
            sink.add_map_visual(&mv);
        }
        for msg in res.logs {
            sink.log(msg);
        }
        sink.accept_prevalidated(res.intents, res.global_intents);
    }
}

fn classify_wasm_error(err: &wasmtime::Error) -> TickOutcome {
    if let Some(trap) = err.downcast_ref::<Trap>() {
        return match trap {
            Trap::OutOfFuel => TickOutcome::OutOfFuel,
            Trap::Interrupt => TickOutcome::EpochTimeout,
            other => TickOutcome::Trapped(other.to_string()),
        };
    }
    TickOutcome::Trapped(err.to_string())
}

fn register_host_imports(linker: &mut Linker<HostState>) -> Result<(), WasmError> {
    linker
        .func_wrap(ABI_MODULE, FN_SUBMIT_INTENT, host_submit_intent)
        .map_err(|e| WasmError::Instantiate(e.to_string()))?;
    linker
        .func_wrap(ABI_MODULE, FN_SUBMIT_GLOBAL_INTENT, host_submit_global_intent)
        .map_err(|e| WasmError::Instantiate(e.to_string()))?;
    linker
        .func_wrap(ABI_MODULE, FN_GET_TERRAIN, host_get_terrain)
        .map_err(|e| WasmError::Instantiate(e.to_string()))?;
    linker
        .func_wrap(ABI_MODULE, FN_RAW_MEMORY_LEN, host_raw_memory_len)
        .map_err(|e| WasmError::Instantiate(e.to_string()))?;
    linker
        .func_wrap(ABI_MODULE, FN_READ_RAW_MEMORY, host_read_raw_memory)
        .map_err(|e| WasmError::Instantiate(e.to_string()))?;
    linker
        .func_wrap(ABI_MODULE, FN_WRITE_RAW_MEMORY, host_write_raw_memory)
        .map_err(|e| WasmError::Instantiate(e.to_string()))?;
    linker
        .func_wrap(ABI_MODULE, FN_CPU_USED, host_cpu_used)
        .map_err(|e| WasmError::Instantiate(e.to_string()))?;
    linker
        .func_wrap(ABI_MODULE, FN_LOG, host_log)
        .map_err(|e| WasmError::Instantiate(e.to_string()))?;
    Ok(())
}

fn read_guest_bytes(
    caller: &mut Caller<'_, HostState>,
    ptr: i32,
    len: i32,
    cap: usize,
) -> Option<Vec<u8>> {
    let offset = usize::try_from(ptr).ok()?;
    let byte_len = usize::try_from(len).ok()?;
    if byte_len > cap {
        return None;
    }
    let memory = caller.get_export(EXPORT_MEMORY)?.into_memory()?;
    let mut buf = vec![0u8; byte_len];
    memory.read(caller, offset, &mut buf).ok()?;
    Some(buf)
}

fn host_submit_intent(caller: Caller<'_, HostState>, ptr: i32, len: i32) -> i32 {
    host_submit_encoded(
        caller,
        ptr,
        len,
        |b| postcard::from_bytes::<IntentEnvelope>(b),
        validate_and_record_intent,
    )
}

fn host_submit_global_intent(caller: Caller<'_, HostState>, ptr: i32, len: i32) -> i32 {
    host_submit_encoded(
        caller,
        ptr,
        len,
        |b| postcard::from_bytes::<GlobalIntent>(b),
        validate_and_record_global_intent,
    )
}

fn host_submit_encoded<T>(
    mut caller: Caller<'_, HostState>,
    ptr: i32,
    len: i32,
    decode: impl FnOnce(&[u8]) -> Result<T, postcard::Error>,
    record: impl FnOnce(&mut HostState, T) -> Result<(), ErrorCode>,
) -> i32 {
    let config = caller.data().config;
    let intent_fuel = config.intent_fuel_cost();
    let remaining_fuel = caller.get_fuel().unwrap_or(0);
    if remaining_fuel < intent_fuel {
        return i32::from(ErrorCode::Busy.as_i8());
    }
    let Some(bytes) = read_guest_bytes(&mut caller, ptr, len, config.max_intent_bytes) else {
        return i32::from(ErrorCode::InvalidArgs.as_i8());
    };
    let Ok(payload) = decode(&bytes) else {
        return i32::from(ErrorCode::InvalidArgs.as_i8());
    };
    match record(caller.data_mut(), payload) {
        Ok(()) => {
            let _ = caller.set_fuel(remaining_fuel.saturating_sub(intent_fuel));
            0
        }
        Err(code) => i32::from(code.as_i8()),
    }
}

fn validate_and_record_global_intent(
    state: &mut HostState,
    intent: GlobalIntent,
) -> Result<(), ErrorCode> {
    let active = state.active.as_mut().ok_or(ErrorCode::Busy)?;
    validate_global_intent_snapshot(&active.snapshot, &intent, &active.global_ctx)?;
    let user = active.snapshot.user;
    active.global_ctx.record(user, &intent);
    active.accepted_count += 1;
    active.global_accepted.push((user, intent));
    Ok(())
}

fn validate_and_record_intent(
    state: &mut HostState,
    envelope: IntentEnvelope,
) -> Result<(), ErrorCode> {
    let active = state.active.as_mut().ok_or(ErrorCode::Busy)?;
    let user = active.snapshot.user;
    if let Some(room) = active.snapshot.rooms.get(&envelope.room) {
        validate_visible_intent(
            room,
            &active.snapshot.rooms,
            active.snapshot.time,
            user,
            &envelope.intent,
            &active.validation_ctx,
            active.snapshot.terminal_network.as_ref(),
        )?;
        active.validation_ctx.record_accepted_intent(room, user, &envelope.intent);
        if matches!(
            envelope.intent,
            Intent::Controller { action: overtick_types::ControllerAction::ActivateSafeMode, .. }
        ) {
            for list in active.accepted.values_mut() {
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
    } else if !matches!(
        envelope.intent,
        Intent::Room(overtick_types::RoomAction::RemoveConstructionSite(site_id))
            if active.snapshot.my_construction_sites.iter().any(|(r, s)| *r == envelope.room && s.id == site_id && s.owner == user)
    ) {
        return Err(ErrorCode::NotFound);
    }
    active.accepted_count += 1;
    active.accepted.entry(envelope.room).or_default().push((user, envelope.intent));
    Ok(())
}

fn host_get_terrain(mut caller: Caller<'_, HostState>, wx: i32, wy: i32, out_ptr: i32) -> i32 {
    let (Ok(rx), Ok(ry), Ok(offset)) =
        (i16::try_from(wx), i16::try_from(wy), usize::try_from(out_ptr))
    else {
        return 0;
    };
    let room = RoomName { wx: rx, wy: ry };
    let Some(bytes) = caller.data().terrains.get(&room).map(|t| *t.as_bytes()) else {
        return 0;
    };
    let Some(memory) = caller.get_export(EXPORT_MEMORY).and_then(wasmtime::Extern::into_memory)
    else {
        return 0;
    };
    debug_assert_eq!(bytes.len(), TERRAIN_BYTES);
    i32::from(memory.write(&mut caller, offset, &bytes).is_ok())
}

fn host_cpu_used(caller: Caller<'_, HostState>) -> f64 {
    let config = caller.data().config;
    let budget = caller.data().active.as_ref().map_or(0, |a| a.fuel_budget);
    let remaining = caller.get_fuel().unwrap_or(0);
    config.fuel_to_cpu(budget.saturating_sub(remaining))
}

fn host_raw_memory_len(caller: Caller<'_, HostState>) -> i32 {
    let len = caller
        .data()
        .active
        .as_ref()
        .map_or(0, |a| a.updated_raw_memory.as_ref().map_or(a.raw_memory.len(), Vec::len));
    i32::try_from(len).unwrap_or(0)
}

fn host_read_raw_memory(mut caller: Caller<'_, HostState>, out_ptr: i32, out_len: i32) -> i32 {
    let (Ok(offset), Ok(cap)) = (usize::try_from(out_ptr), usize::try_from(out_len)) else {
        return 0;
    };
    let bytes = caller.data().active.as_ref().map_or_else(Vec::new, |a| {
        let src = a.updated_raw_memory.as_deref().unwrap_or(&a.raw_memory);
        src[..src.len().min(cap)].to_vec()
    });
    let Some(memory) = caller.get_export(EXPORT_MEMORY).and_then(wasmtime::Extern::into_memory)
    else {
        return 0;
    };
    if memory.write(&mut caller, offset, &bytes).is_err() {
        return 0;
    }
    i32::try_from(bytes.len()).unwrap_or(0)
}

fn host_write_raw_memory(mut caller: Caller<'_, HostState>, ptr: i32, len: i32) -> i32 {
    let Some(bytes) = read_guest_bytes(&mut caller, ptr, len, RAW_MEMORY_MAX_BYTES) else {
        return i32::from(ErrorCode::InvalidArgs.as_i8());
    };
    if let Some(active) = caller.data_mut().active.as_mut() {
        active.updated_raw_memory = Some(bytes);
        0
    } else {
        i32::from(ErrorCode::Busy.as_i8())
    }
}

fn host_log(mut caller: Caller<'_, HostState>, ptr: i32, len: i32) {
    let config = caller.data().config;
    let under_cap =
        caller.data().active.as_ref().is_some_and(|a| a.logs.len() < config.max_logs_per_tick);
    if !under_cap {
        return;
    }
    let Some(bytes) = read_guest_bytes(&mut caller, ptr, len, config.max_log_bytes) else {
        return;
    };
    let msg = String::from_utf8_lossy(&bytes).into_owned();
    if let Some(active) = caller.data_mut().active.as_mut() {
        active.logs.push(msg);
    }
}
