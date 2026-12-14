use std::{
    collections::BTreeMap,
    sync::{Arc, Condvar, Mutex, Once, mpsc},
    thread,
    time::{Duration, Instant},
};

use overtick_engine::{Bot, IntentSink, World, WorldSnapshot};
use overtick_types::{RoomName, Terrain, TickSnapshot, UserId};

use crate::{
    callbacks::{ActiveV8Tick, V8HostSlot, install_host_callbacks},
    config::{ForeignSegment, JsModule, V8Error, V8SandboxConfig, V8TickOutcome, V8TickResult},
    constants_bridge::screeps_constants_json,
};

const LODASH_SOURCE: &str = include_str!("lodash-3.10.1.min.js");
const SHIM_SOURCE: &str = include_str!("shim.js");

/// Initializes the global V8 platform once per process.
pub fn init_v8_platform() {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        let platform = v8::new_default_platform(0, false).make_shared();
        v8::V8::initialize_platform(platform);
        v8::V8::initialize();
    });
}

struct V8IsolateState {
    // Drop `context` before `isolate` so all v8::Global handles release before Isolate teardown.
    context: v8::Global<v8::Context>,
    isolate: v8::OwnedIsolate,
}

/// Persistent V8 Isolate executing a legacy JavaScript Screeps bot with single-source
/// Rust intent validation, native `overtick-pathfinder`, and `TerminateExecution` watchdog.
pub struct V8BotInstance {
    state: Option<V8IsolateState>,
    modules: BTreeMap<String, JsModule>,
    config: V8SandboxConfig,
    cpu_bucket: f64,
    inter_shard_memory: Option<String>,
    segments: BTreeMap<u8, String>,
    active_segments: Vec<u8>,
    last_result: Option<V8TickResult>,
}

impl std::fmt::Debug for V8BotInstance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("V8BotInstance")
            .field("config", &self.config)
            .field("last_outcome", &self.last_result.as_ref().map(|r| &r.outcome))
            .finish()
    }
}

impl V8BotInstance {
    pub fn from_main_js(main_source: &str, config: V8SandboxConfig) -> Result<Self, V8Error> {
        let mut modules = BTreeMap::new();
        modules.insert("main".to_owned(), main_source.to_owned());
        Self::new(&modules, config)
    }

    pub fn new(
        modules: &BTreeMap<String, String>,
        config: V8SandboxConfig,
    ) -> Result<Self, V8Error> {
        let bundle: BTreeMap<String, JsModule> =
            modules.iter().map(|(k, v)| (k.clone(), JsModule::Text(v.clone()))).collect();
        Self::new_bundle(&bundle, config)
    }

    pub fn new_bundle(
        modules: &BTreeMap<String, JsModule>,
        config: V8SandboxConfig,
    ) -> Result<Self, V8Error> {
        let state = build_isolate_state(modules, config)?;
        Ok(Self {
            state: Some(state),
            modules: modules.clone(),
            config,
            cpu_bucket: 10_000.0,
            inter_shard_memory: None,
            segments: BTreeMap::new(),
            active_segments: Vec::new(),
            last_result: None,
        })
    }

    pub fn sync_segments(&mut self, segments: BTreeMap<u8, String>, active: Option<Vec<u8>>) {
        for (id, val) in segments {
            self.segments.insert(id, val);
        }
        if let Some(act) = active {
            self.active_segments = act;
        }
    }

    pub fn sync_segment_updates(
        &mut self,
        updates: BTreeMap<u8, Option<String>>,
        active: Option<Vec<u8>>,
    ) {
        for (id, val) in updates {
            match val {
                Some(s) => {
                    self.segments.insert(id, s);
                }
                None => {
                    self.segments.remove(&id);
                }
            }
        }
        if let Some(act) = active {
            self.active_segments = act;
        }
    }

    pub fn set_cpu_bucket(&mut self, bucket: f64) {
        self.cpu_bucket = bucket.clamp(0.0, 10_000.0);
    }

    #[must_use]
    pub fn cpu_bucket(&self) -> f64 {
        self.cpu_bucket
    }

    #[must_use]
    pub fn last_result(&self) -> Option<&V8TickResult> {
        self.last_result.as_ref()
    }

    pub fn run_tick(&mut self, world: &World, user: UserId) -> Result<V8TickResult, V8Error> {
        let snapshot = WorldSnapshot::for_user(world, user);
        self.run_snapshot(&snapshot)
    }

    pub fn run_snapshot(&mut self, snapshot: &WorldSnapshot<'_>) -> Result<V8TickResult, V8Error> {
        let tick_snapshot = snapshot.to_tick_snapshot();
        let terrains = snapshot.all_terrains();
        let raw_memory = snapshot.raw_memory().to_vec();
        self.run_owned_snapshot(tick_snapshot, terrains, raw_memory)
    }

    pub fn run_owned_snapshot(
        &mut self,
        tick_snapshot: TickSnapshot,
        terrains: BTreeMap<RoomName, Terrain>,
        raw_memory: Vec<u8>,
    ) -> Result<V8TickResult, V8Error> {
        self.run_owned_snapshot_with_console(tick_snapshot, terrains, raw_memory, &[])
    }

    pub fn run_owned_snapshot_with_console(
        &mut self,
        tick_snapshot: TickSnapshot,
        terrains: BTreeMap<RoomName, Terrain>,
        raw_memory: Vec<u8>,
        console_commands: &[String],
    ) -> Result<V8TickResult, V8Error> {
        self.run_owned_snapshot_full(tick_snapshot, terrains, raw_memory, console_commands, None)
    }

    pub fn run_owned_snapshot_full(
        &mut self,
        tick_snapshot: TickSnapshot,
        terrains: BTreeMap<RoomName, Terrain>,
        raw_memory: Vec<u8>,
        console_commands: &[String],
        foreign_segment: Option<ForeignSegment>,
    ) -> Result<V8TickResult, V8Error> {
        let snapshot_json = simd_json::to_string(&tick_snapshot)?;
        let console_json = simd_json::to_string(console_commands)?;

        let active_segs: BTreeMap<u8, String> = self
            .active_segments
            .iter()
            .filter_map(|id| self.segments.get(id).map(|v| (*id, v.clone())))
            .collect();

        let tick_limit = (self.config.cpu_limit + self.cpu_bucket).clamp(0.0, 500.0);
        let state = self
            .state
            .as_mut()
            .ok_or_else(|| V8Error::Runtime("v8 isolate unavailable".to_owned()))?;
        if let Some(slot) = state.isolate.get_slot_mut::<V8HostSlot>() {
            let validation_ctx =
                overtick_engine::IntentValidationCtx::from_snapshot(&tick_snapshot);
            slot.active = Some(ActiveV8Tick {
                snapshot: tick_snapshot,
                raw_memory,
                updated_raw_memory: None,
                inter_shard_memory: self.inter_shard_memory.clone(),
                updated_inter_shard_memory: None,
                segments: active_segs,
                updated_segments: BTreeMap::new(),
                active_segments: None,
                foreign_segment,
                public_segments: None,
                default_public_segment: None,
                active_foreign_segment: None,
                terrains: Arc::new(terrains),
                validation_ctx,
                global_ctx: Default::default(),
                accepted: BTreeMap::new(),
                global_accepted: Vec::new(),
                accepted_count: 0,
                cpu_limit: self.config.cpu_limit,
                cpu_bucket: self.cpu_bucket,
                tick_limit,
                halt_requested: false,
                cpu_limit_exceeded: false,
                logs: Vec::new(),
                console_results: Vec::new(),
                console_error: None,
                visuals: BTreeMap::new(),
                map_visual: None,
                start: Instant::now(),
            });
        }

        let effective_timeout_ms = self.config.timeout_ms.min((tick_limit.ceil() as u64).max(1));
        let watchdog = spawn_watchdog(state.isolate.thread_safe_handle(), effective_timeout_ms);
        let raw_outcome =
            invoke_js_tick(state, self.config.cpu_limit, &snapshot_json, &console_json);
        watchdog.cancel();
        let halt_active = state
            .isolate
            .get_slot::<V8HostSlot>()
            .and_then(|s| s.active.as_ref())
            .is_some_and(|a| a.halt_requested);
        if raw_outcome == V8TickOutcome::TimedOut {
            state.isolate.cancel_terminate_execution();
        }
        let outcome = if raw_outcome == V8TickOutcome::TimedOut && halt_active {
            V8TickOutcome::Ok
        } else {
            raw_outcome
        };

        let (mut result, halt_requested) = self.extract_tick_result(outcome);
        self.cpu_bucket =
            (self.cpu_bucket + self.config.cpu_limit - result.cpu_used).clamp(0.0, 10_000.0);
        result.cpu_bucket = self.cpu_bucket;
        if halt_requested {
            // Drop the old isolate BEFORE creating the new one (V8 enforces strict LIFO isolate exit).
            self.state = None;
            if let Ok(fresh) = build_isolate_state(&self.modules, self.config) {
                self.state = Some(fresh);
            }
        }
        self.last_result = Some(result.clone());
        Ok(result)
    }

    fn extract_tick_result(&mut self, outcome: V8TickOutcome) -> (V8TickResult, bool) {
        let Some(active) = self
            .state
            .as_mut()
            .and_then(|st| st.isolate.get_slot_mut::<V8HostSlot>())
            .and_then(|s| s.active.take())
        else {
            return (
                V8TickResult {
                    outcome,
                    cpu_used: 0.0,
                    cpu_bucket: self.cpu_bucket,
                    accepted_intents: 0,
                    intents: BTreeMap::new(),
                    global_intents: Vec::new(),
                    logs: Vec::new(),
                    console_results: Vec::new(),
                    console_error: None,
                    visuals: BTreeMap::new(),
                    map_visual: None,
                    updated_raw_memory: None,
                    updated_inter_shard_memory: None,
                    updated_segments: BTreeMap::new(),
                    active_segments: None,
                    public_segments: None,
                    default_public_segment: None,
                    active_foreign_segment: None,
                },
                false,
            );
        };
        let cpu_used = active.cpu_used();
        let halt = active.halt_requested;
        let exceeded = active.cpu_limit_exceeded || (!halt && cpu_used > active.tick_limit);
        let effective_outcome = if exceeded { V8TickOutcome::TimedOut } else { outcome };
        if effective_outcome == V8TickOutcome::TimedOut || halt {
            // `Game.cpu.halt()` discards tick intents, Memory, segments, and visuals,
            // while preserving `InterShardMemory.setLocal` across the isolate reset.
            let updated_ism = if halt {
                if let Some(ref next_ism) = active.updated_inter_shard_memory {
                    self.inter_shard_memory = next_ism.clone();
                }
                active.updated_inter_shard_memory
            } else {
                None
            };
            let res = V8TickResult {
                outcome: effective_outcome,
                cpu_used,
                cpu_bucket: self.cpu_bucket,
                accepted_intents: 0,
                intents: BTreeMap::new(),
                global_intents: Vec::new(),
                logs: active.logs,
                console_results: active.console_results,
                console_error: active.console_error,
                visuals: BTreeMap::new(),
                map_visual: None,
                updated_raw_memory: None,
                updated_inter_shard_memory: updated_ism,
                updated_segments: BTreeMap::new(),
                active_segments: None,
                public_segments: None,
                default_public_segment: None,
                active_foreign_segment: None,
            };
            return (res, halt);
        }
        for (&id, val) in &active.updated_segments {
            self.segments.insert(id, val.clone());
        }
        if let Some(ref next_active) = active.active_segments {
            self.active_segments = next_active.clone();
        }
        if let Some(ref next_ism) = active.updated_inter_shard_memory {
            self.inter_shard_memory = next_ism.clone();
        }
        let res = V8TickResult {
            outcome: effective_outcome,
            cpu_used: active.cpu_used(),
            cpu_bucket: self.cpu_bucket,
            accepted_intents: active.accepted_count,
            intents: active.accepted,
            global_intents: active.global_accepted,
            logs: active.logs,
            console_results: active.console_results,
            console_error: active.console_error,
            visuals: active.visuals,
            map_visual: active.map_visual,
            updated_raw_memory: active.updated_raw_memory,
            updated_inter_shard_memory: active.updated_inter_shard_memory,
            updated_segments: active.updated_segments,
            active_segments: active.active_segments,
            public_segments: active.public_segments,
            default_public_segment: active.default_public_segment,
            active_foreign_segment: active.active_foreign_segment,
        };
        (res, halt)
    }
}

fn build_isolate_state(
    modules: &BTreeMap<String, JsModule>,
    config: V8SandboxConfig,
) -> Result<V8IsolateState, V8Error> {
    init_v8_platform();
    let params = v8::CreateParams::default().heap_limits(0, config.max_heap_bytes);
    let mut isolate = v8::Isolate::new(params);
    isolate.set_slot(V8HostSlot { config, active: None });

    let context = {
        v8::scope!(let handle_scope, &mut isolate);
        let ctx = v8::Context::new(handle_scope, v8::ContextOptions::default());
        let mut scope = v8::ContextScope::new(handle_scope, ctx);
        let global = ctx.global(&scope);
        install_host_callbacks(&mut scope, global);
        eval_script(&mut scope, LODASH_SOURCE)?;
        eval_script(&mut scope, SHIM_SOURCE)?;
        init_js_constants(&mut scope, global, &screeps_constants_json())?;
        for (name, entry) in modules {
            match entry {
                JsModule::Text(src) => {
                    call_register_module(
                        &mut scope,
                        global,
                        "__overtick_register_module",
                        name,
                        src,
                    )?;
                }
                JsModule::Binary { binary } => {
                    call_register_binary_module(&mut scope, global, name, binary)?;
                }
            }
        }
        v8::Global::new(&scope, ctx)
    };
    Ok(V8IsolateState { context, isolate })
}

fn invoke_js_tick(
    state: &mut V8IsolateState,
    cpu_limit: f64,
    snapshot_json: &str,
    console_json: &str,
) -> V8TickOutcome {
    v8::scope!(let handle_scope, &mut state.isolate);
    let ctx = v8::Local::new(handle_scope, &state.context);
    let scope = &mut v8::ContextScope::new(handle_scope, ctx);
    v8::tc_scope!(let tc, scope);

    let global = ctx.global(tc);
    let Some(fn_key) = v8::String::new(tc, "__overtick_run_tick") else {
        return V8TickOutcome::Exception("failed to allocate fn key".to_owned());
    };
    let Some(run_fn) =
        global.get(tc, fn_key.into()).and_then(|v| v8::Local::<v8::Function>::try_from(v).ok())
    else {
        return V8TickOutcome::Exception("missing __overtick_run_tick".to_owned());
    };
    let Some(arg_json) = v8::String::new(tc, snapshot_json) else {
        return V8TickOutcome::Exception("failed to allocate snapshot string".to_owned());
    };
    let arg_limit = v8::Number::new(tc, cpu_limit);
    let Some(arg_console) = v8::String::new(tc, console_json) else {
        return V8TickOutcome::Exception("failed to allocate console string".to_owned());
    };
    let call_args: [v8::Local<'_, v8::Value>; 3] =
        [arg_json.into(), arg_limit.into(), arg_console.into()];
    let _ = run_fn.call(tc, global.into(), &call_args);

    if tc.is_execution_terminating() {
        return V8TickOutcome::TimedOut;
    }
    if tc.has_caught() {
        return V8TickOutcome::Exception(extract_tc_error(tc));
    }
    V8TickOutcome::Ok
}

impl Bot for V8BotInstance {
    fn tick(&mut self, snapshot: &WorldSnapshot<'_>, sink: &mut IntentSink<'_>) {
        let Ok(res) = self.run_snapshot(snapshot) else {
            return;
        };
        forward_v8_result(res, sink);
    }
}

fn forward_v8_result(res: V8TickResult, sink: &mut IntentSink<'_>) {
    if res.outcome == V8TickOutcome::TimedOut {
        return;
    }
    if let Some(mem) = res.updated_raw_memory {
        let _ = sink.set_raw_memory(mem);
    }
    for (room_name, list) in res.intents {
        for (_user, intent) in list {
            let _ = sink.submit(room_name, intent);
        }
    }
    for (_user, intent) in res.global_intents {
        let _ = sink.submit_global(intent);
    }
}

fn eval_script(
    scope: &mut v8::ContextScope<'_, '_, v8::HandleScope<'_>>,
    source: &str,
) -> Result<(), V8Error> {
    v8::tc_scope!(let tc, scope);
    let code =
        v8::String::new(tc, source).ok_or_else(|| V8Error::Compile("string alloc".to_owned()))?;
    let script = v8::Script::compile(tc, code, None)
        .ok_or_else(|| V8Error::Compile(extract_tc_error(tc)))?;
    let _ = script.run(tc).ok_or_else(|| V8Error::Runtime(extract_tc_error(tc)))?;
    Ok(())
}

fn init_js_constants(
    scope: &mut v8::ContextScope<'_, '_, v8::HandleScope<'_>>,
    global: v8::Local<'_, v8::Object>,
    constants_json: &str,
) -> Result<(), V8Error> {
    v8::tc_scope!(let tc, scope);
    let key = v8::String::new(tc, "__overtick_init_constants")
        .ok_or_else(|| V8Error::Init("alloc".to_owned()))?;
    let func = global
        .get(tc, key.into())
        .and_then(|v| v8::Local::<v8::Function>::try_from(v).ok())
        .ok_or_else(|| V8Error::Init("missing init_constants".to_owned()))?;
    let arg = v8::String::new(tc, constants_json)
        .ok_or_else(|| V8Error::Init("alloc constants".to_owned()))?;
    func.call(tc, global.into(), &[arg.into()])
        .ok_or_else(|| V8Error::Runtime(extract_tc_error(tc)))?;
    Ok(())
}

fn call_register_module(
    scope: &mut v8::ContextScope<'_, '_, v8::HandleScope<'_>>,
    global: v8::Local<'_, v8::Object>,
    fn_name: &str,
    name: &str,
    payload: &str,
) -> Result<(), V8Error> {
    v8::tc_scope!(let tc, scope);
    let key = v8::String::new(tc, fn_name).ok_or_else(|| V8Error::Init("alloc".to_owned()))?;
    let func = global
        .get(tc, key.into())
        .and_then(|v| v8::Local::<v8::Function>::try_from(v).ok())
        .ok_or_else(|| V8Error::Init(format!("missing {fn_name}")))?;
    let n = v8::String::new(tc, name).ok_or_else(|| V8Error::Init("alloc name".to_owned()))?;
    let s =
        v8::String::new(tc, payload).ok_or_else(|| V8Error::Init("alloc payload".to_owned()))?;
    let args: [v8::Local<'_, v8::Value>; 2] = [n.into(), s.into()];
    func.call(tc, global.into(), &args).ok_or_else(|| V8Error::Runtime(extract_tc_error(tc)))?;
    Ok(())
}

fn call_register_binary_module(
    scope: &mut v8::ContextScope<'_, '_, v8::HandleScope<'_>>,
    global: v8::Local<'_, v8::Object>,
    name: &str,
    b64: &str,
) -> Result<(), V8Error> {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let clean: String = b64.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    let bytes = STANDARD
        .decode(&clean)
        .map_err(|e| V8Error::Init(format!("invalid base64 in binary module `{name}`: {e}")))?;
    let len = bytes.len();
    v8::tc_scope!(let tc, scope);
    let key = v8::String::new(tc, "__overtick_register_binary_module")
        .ok_or_else(|| V8Error::Init("alloc".to_owned()))?;
    let func = global
        .get(tc, key.into())
        .and_then(|v| v8::Local::<v8::Function>::try_from(v).ok())
        .ok_or_else(|| V8Error::Init("missing __overtick_register_binary_module".to_owned()))?;
    let n = v8::String::new(tc, name).ok_or_else(|| V8Error::Init("alloc name".to_owned()))?;
    let store = v8::ArrayBuffer::new_backing_store_from_vec(bytes).make_shared();
    let ab = v8::ArrayBuffer::with_backing_store(tc, &store);
    let u8_arr = v8::Uint8Array::new(tc, ab, 0, len)
        .ok_or_else(|| V8Error::Init("alloc Uint8Array".to_owned()))?;
    let args: [v8::Local<'_, v8::Value>; 2] = [n.into(), u8_arr.into()];
    func.call(tc, global.into(), &args).ok_or_else(|| V8Error::Runtime(extract_tc_error(tc)))?;
    Ok(())
}

fn extract_tc_error(tc: &v8::PinnedRef<'_, v8::TryCatch<'_, '_, v8::HandleScope<'_>>>) -> String {
    if let Some(stack) = tc.stack_trace() {
        let s = stack.to_rust_string_lossy(tc);
        if !s.is_empty() {
            return s;
        }
    }
    tc.exception().map_or_else(|| "unknown v8 error".to_owned(), |e| e.to_rust_string_lossy(tc))
}

struct WatchdogGuard {
    state: Arc<(Mutex<bool>, Condvar)>,
    handle: Option<thread::JoinHandle<()>>,
}

impl WatchdogGuard {
    fn cancel(mut self) {
        let (lock, cvar) = &*self.state;
        if let Ok(mut done) = lock.lock() {
            *done = true;
            cvar.notify_one();
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn spawn_watchdog(isolate_handle: v8::IsolateHandle, timeout_ms: u64) -> WatchdogGuard {
    let state = Arc::new((Mutex::new(false), Condvar::new()));
    let worker_state = Arc::clone(&state);
    let timeout = Duration::from_millis(timeout_ms.max(1));
    let handle = thread::spawn(move || {
        let (lock, cvar) = &*worker_state;
        if let Ok(guard) = lock.lock()
            && !*guard
            && let Ok((done, _)) = cvar.wait_timeout(guard, timeout)
            && !*done
        {
            isolate_handle.terminate_execution();
        }
    });
    WatchdogGuard { state, handle: Some(handle) }
}

enum WorkerCmd {
    RunTick(Box<TickReq>),
    SyncSegments(BTreeMap<u8, String>, Option<Vec<u8>>),
    SyncSegmentUpdates(BTreeMap<u8, Option<String>>, Option<Vec<u8>>),
    SetCpuBucket(f64),
}

type TickReq = (
    TickSnapshot,
    BTreeMap<RoomName, Terrain>,
    Vec<u8>,
    Vec<String>,
    Option<ForeignSegment>,
    mpsc::SyncSender<Result<V8TickResult, V8Error>>,
);

/// Thread-safe (`Send`) handle owning a `V8BotInstance` pinned to its own OS thread,
/// avoiding cross-thread V8 isolate migration and keeping `#![forbid(unsafe_code)]`.
pub struct V8BotWorker {
    tx: Option<mpsc::SyncSender<WorkerCmd>>,
    thread: Option<thread::JoinHandle<()>>,
}

impl std::fmt::Debug for V8BotWorker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("V8BotWorker").finish_non_exhaustive()
    }
}

impl V8BotWorker {
    pub fn spawn(
        modules: BTreeMap<String, String>,
        config: V8SandboxConfig,
    ) -> Result<Self, V8Error> {
        let bundle: BTreeMap<String, JsModule> =
            modules.into_iter().map(|(k, v)| (k, JsModule::Text(v))).collect();
        Self::spawn_bundle(bundle, config)
    }

    pub fn spawn_bundle(
        modules: BTreeMap<String, JsModule>,
        config: V8SandboxConfig,
    ) -> Result<Self, V8Error> {
        let (init_tx, init_rx) = mpsc::sync_channel::<Result<(), V8Error>>(1);
        let (req_tx, req_rx) = mpsc::sync_channel::<WorkerCmd>(8);
        let handle = thread::spawn(move || {
            let mut inst = match V8BotInstance::new_bundle(&modules, config) {
                Ok(i) => {
                    let _ = init_tx.send(Ok(()));
                    i
                }
                Err(e) => {
                    let _ = init_tx.send(Err(e));
                    return;
                }
            };
            while let Ok(cmd) = req_rx.recv() {
                match cmd {
                    WorkerCmd::SyncSegments(segs, act) => inst.sync_segments(segs, act),
                    WorkerCmd::SyncSegmentUpdates(updates, act) => {
                        inst.sync_segment_updates(updates, act);
                    }
                    WorkerCmd::SetCpuBucket(bucket) => inst.set_cpu_bucket(bucket),
                    WorkerCmd::RunTick(req) => {
                        let (snap, terrains, raw_memory, console_cmds, foreign, reply) = *req;
                        let _ = reply.send(inst.run_owned_snapshot_full(
                            snap,
                            terrains,
                            raw_memory,
                            &console_cmds,
                            foreign,
                        ));
                    }
                }
            }
        });
        match init_rx.recv() {
            Ok(Ok(())) => Ok(Self { tx: Some(req_tx), thread: Some(handle) }),
            Ok(Err(e)) => {
                let _ = handle.join();
                Err(e)
            }
            Err(_) => {
                let _ = handle.join();
                Err(V8Error::Init("v8 worker exited during startup".to_owned()))
            }
        }
    }

    pub fn run_snapshot(&self, snapshot: &WorldSnapshot<'_>) -> Result<V8TickResult, V8Error> {
        self.run_snapshot_with_console(snapshot, Vec::new())
    }

    pub fn run_snapshot_with_console(
        &self,
        snapshot: &WorldSnapshot<'_>,
        console_cmds: Vec<String>,
    ) -> Result<V8TickResult, V8Error> {
        self.run_snapshot_full(snapshot, console_cmds, None)
    }

    pub fn sync_segments(&self, segments: BTreeMap<u8, String>, active: Option<Vec<u8>>) {
        if let Some(ref tx) = self.tx {
            let _ = tx.send(WorkerCmd::SyncSegments(segments, active));
        }
    }

    pub fn sync_segment_updates(
        &self,
        updates: BTreeMap<u8, Option<String>>,
        active: Option<Vec<u8>>,
    ) {
        if let Some(ref tx) = self.tx {
            let _ = tx.send(WorkerCmd::SyncSegmentUpdates(updates, active));
        }
    }

    pub fn set_cpu_bucket(&self, bucket: f64) {
        if let Some(ref tx) = self.tx {
            let _ = tx.send(WorkerCmd::SetCpuBucket(bucket));
        }
    }

    pub fn run_snapshot_full(
        &self,
        snapshot: &WorldSnapshot<'_>,
        console_cmds: Vec<String>,
        foreign_segment: Option<ForeignSegment>,
    ) -> Result<V8TickResult, V8Error> {
        self.run_owned_snapshot_full(
            snapshot.to_tick_snapshot(),
            snapshot.all_terrains(),
            snapshot.raw_memory().to_vec(),
            console_cmds,
            foreign_segment,
        )
    }

    pub fn run_owned_snapshot_full(
        &self,
        tick_snapshot: TickSnapshot,
        terrains: BTreeMap<RoomName, Terrain>,
        raw_memory: Vec<u8>,
        console_cmds: Vec<String>,
        foreign_segment: Option<ForeignSegment>,
    ) -> Result<V8TickResult, V8Error> {
        let Some(ref tx) = self.tx else {
            return Err(V8Error::Runtime("v8 worker closed".to_owned()));
        };
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        tx.send(WorkerCmd::RunTick(Box::new((
            tick_snapshot,
            terrains,
            raw_memory,
            console_cmds,
            foreign_segment,
            reply_tx,
        ))))
        .map_err(|_| V8Error::Runtime("v8 worker channel closed".to_owned()))?;
        reply_rx.recv().map_err(|_| V8Error::Runtime("v8 worker dropped response".to_owned()))?
    }
}

impl Drop for V8BotWorker {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
    }
}

impl Bot for V8BotWorker {
    fn tick(&mut self, snapshot: &WorldSnapshot<'_>, sink: &mut IntentSink<'_>) {
        let Ok(res) = self.run_snapshot(snapshot) else {
            return;
        };
        forward_v8_result(res, sink);
    }
}
