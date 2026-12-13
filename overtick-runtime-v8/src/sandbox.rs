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
    config::{V8Error, V8SandboxConfig, V8TickOutcome, V8TickResult},
};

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

/// Persistent V8 Isolate executing a legacy JavaScript Screeps bot with single-source
/// Rust intent validation, native `overtick-pathfinder`, and `TerminateExecution` watchdog.
pub struct V8BotInstance {
    isolate: v8::OwnedIsolate,
    context: v8::Global<v8::Context>,
    config: V8SandboxConfig,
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
        init_v8_platform();
        let params = v8::CreateParams::default().heap_limits(0, config.max_heap_bytes);
        let mut isolate = v8::Isolate::new(params);
        isolate.set_slot(V8HostSlot { config, active: None });

        let global_ctx = {
            v8::scope!(let handle_scope, &mut isolate);
            let ctx = v8::Context::new(handle_scope, v8::ContextOptions::default());
            let mut scope = v8::ContextScope::new(handle_scope, ctx);
            let global = ctx.global(&scope);
            install_host_callbacks(&mut scope, global);
            eval_script(&mut scope, SHIM_SOURCE)?;
            for (name, src) in modules {
                register_js_module(&mut scope, global, name, src)?;
            }
            v8::Global::new(&scope, ctx)
        };

        Ok(Self { isolate, context: global_ctx, config, last_result: None })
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
        let snapshot_json =
            serde_json::to_string(&tick_snapshot).map_err(|e| V8Error::Encode(e.to_string()))?;

        if let Some(slot) = self.isolate.get_slot_mut::<V8HostSlot>() {
            let validation_ctx =
                overtick_engine::IntentValidationCtx::from_snapshot(&tick_snapshot);
            slot.active = Some(ActiveV8Tick {
                snapshot: tick_snapshot,
                raw_memory,
                updated_raw_memory: None,
                terrains,
                validation_ctx,
                global_ctx: Default::default(),
                accepted: BTreeMap::new(),
                global_accepted: Vec::new(),
                accepted_count: 0,
                logs: Vec::new(),
                start: Instant::now(),
            });
        }

        let watchdog = spawn_watchdog(self.isolate.thread_safe_handle(), self.config.timeout_ms);
        let outcome = self.invoke_js_tick(&snapshot_json);
        watchdog.cancel();
        if outcome == V8TickOutcome::TimedOut {
            self.isolate.cancel_terminate_execution();
        }

        let (cpu_used, accepted_intents, intents, global_intents, logs, updated_raw_memory) =
            self.isolate.get_slot_mut::<V8HostSlot>().and_then(|s| s.active.take()).map_or_else(
                || (0.0, 0, BTreeMap::new(), Vec::new(), Vec::new(), None),
                |a| {
                    (
                        a.cpu_used(),
                        a.accepted_count,
                        a.accepted,
                        a.global_accepted,
                        a.logs,
                        a.updated_raw_memory,
                    )
                },
            );

        let result = V8TickResult {
            outcome,
            cpu_used,
            accepted_intents,
            intents,
            global_intents,
            logs,
            updated_raw_memory,
        };
        self.last_result = Some(result.clone());
        Ok(result)
    }

    fn invoke_js_tick(&mut self, snapshot_json: &str) -> V8TickOutcome {
        v8::scope!(let handle_scope, &mut self.isolate);
        let ctx = v8::Local::new(handle_scope, &self.context);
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
        let arg_limit = v8::Number::new(tc, self.config.cpu_limit);
        let call_args: [v8::Local<'_, v8::Value>; 2] = [arg_json.into(), arg_limit.into()];
        let _ = run_fn.call(tc, global.into(), &call_args);

        if tc.is_execution_terminating() {
            return V8TickOutcome::TimedOut;
        }
        if tc.has_caught() {
            let msg = tc
                .exception()
                .map_or_else(|| "js exception".to_owned(), |e| e.to_rust_string_lossy(tc));
            return V8TickOutcome::Exception(msg);
        }
        V8TickOutcome::Ok
    }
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

fn register_js_module(
    scope: &mut v8::ContextScope<'_, '_, v8::HandleScope<'_>>,
    global: v8::Local<'_, v8::Object>,
    name: &str,
    source: &str,
) -> Result<(), V8Error> {
    v8::tc_scope!(let tc, scope);
    let key = v8::String::new(tc, "__overtick_register_module")
        .ok_or_else(|| V8Error::Init("alloc".to_owned()))?;
    let func = global
        .get(tc, key.into())
        .and_then(|v| v8::Local::<v8::Function>::try_from(v).ok())
        .ok_or_else(|| V8Error::Init("missing register_module".to_owned()))?;
    let n = v8::String::new(tc, name).ok_or_else(|| V8Error::Init("alloc name".to_owned()))?;
    let s = v8::String::new(tc, source).ok_or_else(|| V8Error::Init("alloc src".to_owned()))?;
    let args: [v8::Local<'_, v8::Value>; 2] = [n.into(), s.into()];
    func.call(tc, global.into(), &args).ok_or_else(|| V8Error::Runtime(extract_tc_error(tc)))?;
    Ok(())
}

fn extract_tc_error(tc: &v8::PinnedRef<'_, v8::TryCatch<'_, '_, v8::HandleScope<'_>>>) -> String {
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

type TickReq = (
    TickSnapshot,
    BTreeMap<RoomName, Terrain>,
    Vec<u8>,
    mpsc::SyncSender<Result<V8TickResult, V8Error>>,
);

/// Thread-safe (`Send`) handle owning a `V8BotInstance` pinned to its own OS thread,
/// avoiding cross-thread V8 isolate migration and keeping `#![forbid(unsafe_code)]`.
pub struct V8BotWorker {
    tx: Option<mpsc::SyncSender<TickReq>>,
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
        let (init_tx, init_rx) = mpsc::sync_channel::<Result<(), V8Error>>(1);
        let (req_tx, req_rx) = mpsc::sync_channel::<TickReq>(1);
        let handle = thread::spawn(move || {
            let mut inst = match V8BotInstance::new(&modules, config) {
                Ok(i) => {
                    let _ = init_tx.send(Ok(()));
                    i
                }
                Err(e) => {
                    let _ = init_tx.send(Err(e));
                    return;
                }
            };
            while let Ok((snap, terrains, raw_memory, reply)) = req_rx.recv() {
                let _ = reply.send(inst.run_owned_snapshot(snap, terrains, raw_memory));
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
        let Some(ref tx) = self.tx else {
            return Err(V8Error::Runtime("v8 worker closed".to_owned()));
        };
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        tx.send((
            snapshot.to_tick_snapshot(),
            snapshot.all_terrains(),
            snapshot.raw_memory().to_vec(),
            reply_tx,
        ))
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
