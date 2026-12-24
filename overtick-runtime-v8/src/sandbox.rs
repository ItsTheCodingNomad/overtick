use std::{
    collections::BTreeMap,
    sync::{Arc, Condvar, Mutex, Once, mpsc},
    thread,
    time::{Duration, Instant},
};

use overtick_engine::{Bot, IntentSink, World, WorldSnapshot};
use overtick_types::{
    BotOutput, RoomName, Terrain, TickSnapshot, UserId,
    constants::{CPU_BUCKET_SIZE, cpu_bucket_after_run, cpu_bucket_after_skip, cpu_tick_limit},
};
use v8::script_compiler::{self, CompileOptions, NoCacheReason, Source};

use crate::{
    callbacks::{ActiveV8Tick, V8HostSlot, install_host_callbacks},
    config::{ForeignSegment, JsModule, V8Error, V8SandboxConfig, V8TickOutcome, V8TickResult},
    constants_bridge::screeps_constants_json,
    heap::{HeapGuard, near_heap_limit},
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
            cpu_bucket: CPU_BUCKET_SIZE,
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
        self.cpu_bucket = bucket.min(CPU_BUCKET_SIZE);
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
        if let Some(next) = cpu_bucket_after_skip(self.cpu_bucket, self.config.cpu_limit) {
            self.cpu_bucket = next;
            let mut result = empty_result(
                V8TickOutcome::Exception(
                    "Script execution has been terminated: CPU bucket is empty".to_owned(),
                ),
                self.cpu_bucket,
            );
            result.cpu_used = 0.0;
            self.last_result = Some(result.clone());
            return Ok(result);
        }
        let snapshot_json = simd_json::to_string(&tick_snapshot)?;
        let console_json = simd_json::to_string(console_commands)?;

        // Driver data.js loads every active segment, "" when never written.
        let active_segs: BTreeMap<u8, String> = self
            .active_segments
            .iter()
            .map(|id| (*id, self.segments.get(id).cloned().unwrap_or_default()))
            .collect();

        let tick_limit = cpu_tick_limit(self.cpu_bucket, self.config.cpu_limit);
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
                out: BotOutput::default(),
                inter_shard_memory: self.inter_shard_memory.clone(),
                updated_inter_shard_memory: None,
                segments: active_segs,
                foreign_segment,
                terrains: Arc::new(terrains),
                validation_ctx,
                global_ctx: Default::default(),
                accepted: BTreeMap::new(),
                global_accepted: Vec::new(),
                accepted_count: 0,
                intent_cpu: Default::default(),
                cpu_limit: self.config.cpu_limit,
                cpu_bucket: self.cpu_bucket.max(0.0),
                tick_limit,
                halt_requested: false,
                console_results: Vec::new(),
                console_error: None,
                start: Instant::now(),
            });
        }

        let heap = HeapGuard::enter(&state.isolate);
        let outcome =
            run_guarded(state, loop_timeout_ms(tick_limit, self.config.timeout_ms), |st| {
                invoke_js_tick(st, &snapshot_json, &console_json)
            });
        let halt = state
            .isolate
            .get_slot::<V8HostSlot>()
            .and_then(|s| s.active.as_ref())
            .is_some_and(|a| a.halt_requested);
        let mut finish = if halt || heap.exhausted() {
            V8TickOutcome::Ok
        } else {
            run_guarded(state, self.config.timeout_ms, invoke_js_finish)
        };
        let exhausted = heap.exhausted();
        drop(heap);
        if exhausted {
            finish = V8TickOutcome::Exception(V8Error::HeapExhausted.to_string());
        }

        let result = self.extract_tick_result(outcome, &finish, halt);
        if halt || exhausted {
            // Drop the old isolate BEFORE creating the new one (V8 enforces strict LIFO isolate exit).
            self.state = None;
            if let Ok(fresh) = build_isolate_state(&self.modules, self.config) {
                self.state = Some(fresh);
            }
        }
        self.last_result = Some(result.clone());
        Ok(result)
    }

    /// A halt or a throw after the loop (driver make.js rejects) leaves the bucket
    /// untouched and drops intents, Memory, and segments; `InterShardMemory`
    /// survives a halt. A loop error or timeout keeps everything.
    fn extract_tick_result(
        &mut self,
        outcome: V8TickOutcome,
        finish: &V8TickOutcome,
        halt: bool,
    ) -> V8TickResult {
        let Some(active) = self
            .state
            .as_mut()
            .and_then(|st| st.isolate.get_slot_mut::<V8HostSlot>())
            .and_then(|s| s.active.take())
        else {
            return empty_result(outcome, self.cpu_bucket);
        };
        let cpu_used = active.billed_cpu();
        if halt || *finish != V8TickOutcome::Ok {
            let mut res = empty_result(
                if halt { V8TickOutcome::Ok } else { finish.clone() },
                self.cpu_bucket,
            );
            if halt && let Some(ref next_ism) = active.updated_inter_shard_memory {
                self.inter_shard_memory = next_ism.clone();
                res.updated_inter_shard_memory = active.updated_inter_shard_memory;
            }
            res.cpu_used = cpu_used;
            res.output.logs = active.out.logs;
            res.console_results = active.console_results;
            res.console_error = active.console_error;
            return res;
        }
        self.cpu_bucket = cpu_bucket_after_run(self.cpu_bucket, active.cpu_limit, cpu_used);
        for (&id, val) in &active.out.segments {
            self.segments.insert(id, val.clone());
        }
        if let Some(ref next_active) = active.out.active_segments {
            self.active_segments = next_active.clone();
        }
        if let Some(ref next_ism) = active.updated_inter_shard_memory {
            self.inter_shard_memory = next_ism.clone();
        }
        V8TickResult {
            outcome,
            cpu_used,
            cpu_bucket: self.cpu_bucket,
            accepted_intents: active.accepted_count,
            intents: active.accepted,
            global_intents: active.global_accepted,
            output: active.out,
            console_results: active.console_results,
            console_error: active.console_error,
            updated_inter_shard_memory: active.updated_inter_shard_memory,
        }
    }
}

fn empty_result(outcome: V8TickOutcome, cpu_bucket: f64) -> V8TickResult {
    V8TickResult {
        outcome,
        cpu_used: 0.0,
        cpu_bucket,
        accepted_intents: 0,
        intents: BTreeMap::new(),
        global_intents: Vec::new(),
        output: BotOutput::default(),
        console_results: Vec::new(),
        console_error: None,
        updated_inter_shard_memory: None,
    }
}

/// Driver runtime-driver.js: the loop gets `tickLimit + 5` ms of wall clock, at least 30.
fn loop_timeout_ms(tick_limit: f64, hard_cap_ms: u64) -> u64 {
    ((tick_limit.ceil() as u64) + 5).max(30).min(hard_cap_ms)
}

/// Runs `f` under a watchdog and clears any pending termination before returning,
/// so a late watchdog fire cannot poison the next call.
fn run_guarded(
    state: &mut V8IsolateState,
    timeout_ms: u64,
    f: impl FnOnce(&mut V8IsolateState) -> V8TickOutcome,
) -> V8TickOutcome {
    let watchdog = spawn_watchdog(state.isolate.thread_safe_handle(), timeout_ms);
    let outcome = f(state);
    watchdog.cancel();
    state.isolate.cancel_terminate_execution();
    outcome
}

fn build_isolate_state(
    modules: &BTreeMap<String, JsModule>,
    config: V8SandboxConfig,
) -> Result<V8IsolateState, V8Error> {
    init_v8_platform();
    let params = v8::CreateParams::default().heap_limits(0, config.max_heap_bytes);
    let mut isolate = v8::Isolate::new(params);
    isolate.set_slot(V8HostSlot { config, active: None });
    isolate.add_near_heap_limit_callback(near_heap_limit, std::ptr::null_mut());

    let heap = HeapGuard::enter(&isolate);
    let context = load_context(&mut isolate, modules);
    if heap.exhausted() {
        return Err(V8Error::HeapExhausted);
    }
    Ok(V8IsolateState { context: context?, isolate })
}

fn load_context(
    isolate: &mut v8::OwnedIsolate,
    modules: &BTreeMap<String, JsModule>,
) -> Result<v8::Global<v8::Context>, V8Error> {
    v8::scope!(let handle_scope, isolate);
    let ctx = v8::Context::new(handle_scope, v8::ContextOptions::default());
    let mut scope = v8::ContextScope::new(handle_scope, ctx);
    let global = ctx.global(&scope);
    install_host_callbacks(&mut scope, global);
    eval_script(&mut scope, LODASH_SOURCE, CompileOptions::NoCompileOptions)?;
    eval_script(
        &mut scope,
        &format!("Object.assign(globalThis, {});", screeps_constants_json()),
        CompileOptions::NoCompileOptions,
    )?;
    // The first API call should not bill the bot for compiling the shim.
    eval_script(&mut scope, SHIM_SOURCE, CompileOptions::EagerCompile)?;
    for (name, entry) in modules {
        match entry {
            JsModule::Text(src) => {
                call_register_module(&mut scope, global, "__overtick_register_module", name, src)?;
            }
            JsModule::Binary { binary } => {
                call_register_binary_module(&mut scope, global, name, binary)?;
            }
        }
    }
    Ok(v8::Global::new(&scope, ctx))
}

fn invoke_js_tick(
    state: &mut V8IsolateState,
    snapshot_json: &str,
    console_json: &str,
) -> V8TickOutcome {
    invoke_global_fn(state, "__overtick_run_tick", &[snapshot_json, console_json])
}

fn invoke_js_finish(state: &mut V8IsolateState) -> V8TickOutcome {
    invoke_global_fn(state, "__overtick_finish_tick", &[])
}

fn invoke_global_fn(state: &mut V8IsolateState, name: &str, args: &[&str]) -> V8TickOutcome {
    v8::scope!(let handle_scope, &mut state.isolate);
    let ctx = v8::Local::new(handle_scope, &state.context);
    let scope = &mut v8::ContextScope::new(handle_scope, ctx);
    v8::tc_scope!(let tc, scope);

    let global = ctx.global(tc);
    let Some(func) = v8::String::new(tc, name)
        .and_then(|key| global.get(tc, key.into()))
        .and_then(|v| v8::Local::<v8::Function>::try_from(v).ok())
    else {
        return V8TickOutcome::Exception(format!("missing {name}"));
    };
    let mut call_args: Vec<v8::Local<'_, v8::Value>> = Vec::with_capacity(args.len());
    for arg in args {
        let Some(s) = v8::String::new(tc, arg) else {
            return V8TickOutcome::Exception("failed to allocate argument string".to_owned());
        };
        call_args.push(s.into());
    }
    let _ = func.call(tc, global.into(), &call_args);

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
    if let Some(mem) = res.output.raw_memory {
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
    options: CompileOptions,
) -> Result<(), V8Error> {
    v8::tc_scope!(let tc, scope);
    let code =
        v8::String::new(tc, source).ok_or_else(|| V8Error::Compile("string alloc".to_owned()))?;
    let mut source = Source::new(code, None);
    let script = script_compiler::compile(tc, &mut source, options, NoCacheReason::NoReason)
        .ok_or_else(|| V8Error::Compile(extract_tc_error(tc)))?;
    let _ = script.run(tc).ok_or_else(|| V8Error::Runtime(extract_tc_error(tc)))?;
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
        self.start_owned_snapshot(
            tick_snapshot,
            terrains,
            raw_memory,
            console_cmds,
            foreign_segment,
        )?
        .wait()
    }

    /// Starts the tick on the worker's thread, so that several bots can run at once.
    pub fn start_owned_snapshot(
        &self,
        tick_snapshot: TickSnapshot,
        terrains: BTreeMap<RoomName, Terrain>,
        raw_memory: Vec<u8>,
        console_cmds: Vec<String>,
        foreign_segment: Option<ForeignSegment>,
    ) -> Result<RunningTick, V8Error> {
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
        Ok(RunningTick(reply_rx))
    }
}

/// A tick started by [`V8BotWorker::start_owned_snapshot`].
#[derive(Debug)]
pub struct RunningTick(mpsc::Receiver<Result<V8TickResult, V8Error>>);

impl RunningTick {
    pub fn wait(self) -> Result<V8TickResult, V8Error> {
        self.0.recv().map_err(|_| V8Error::Runtime("v8 worker dropped response".to_owned()))?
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
