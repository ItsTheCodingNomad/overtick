#![allow(clippy::unwrap_used, clippy::expect_used)]

#[allow(unreachable_pub)]
#[path = "../fixtures/colony-bot/src/lib.rs"]
mod colony_bot;

use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::OnceLock,
    thread,
    time::Duration,
};

use colony_bot::ColonyBot;
use overtick_engine::{RoomState, SimRunner, World};
use overtick_runtime_wasm::{SandboxConfig, TickOutcome, WasmEngine};
use overtick_sdk::NativeBotAdapter;
use overtick_types::{
    BodyPart, BodyPartType, Creep, ErrorCode, Intent, IntentEnvelope, ObjId, Pos, ResourceType,
    RoomName, Source, Store, Structure, StructureData, Terrain, TileTerrain, UserId,
    constants::{CONTROLLER_DOWNGRADE, SOURCE_ENERGY_CAPACITY, SPAWN_ENERGY_CAPACITY, SPAWN_HITS},
};

fn build_colony_bot_wasm() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    BYTES.get_or_init(|| {
        let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let manifest = crate_dir.join("fixtures/colony-bot/Cargo.toml");
        let target_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("target/wasm-fixtures");

        let status = Command::new("cargo")
            .args([
                "build",
                "--manifest-path",
                manifest.to_str().unwrap(),
                "--target",
                "wasm32-unknown-unknown",
                "--release",
                "--target-dir",
                target_dir.to_str().unwrap(),
            ])
            .status()
            .expect("cargo build wasm32 fixture failed to spawn");
        assert!(status.success(), "cargo build wasm32 colony-bot failed");

        let wasm_path = target_dir.join("wasm32-unknown-unknown/release/colony_bot.wasm");
        std::fs::read(&wasm_path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", wasm_path.display()))
    })
}

fn make_test_world() -> (World, RoomName, RoomName, UserId) {
    let user = UserId(1);
    let enemy = UserId(2);
    let home: RoomName = "W0N0".parse().unwrap();
    let hidden: RoomName = "E0N0".parse().unwrap();

    let mut terrain = Terrain::plain();
    for y in 16..=24 {
        terrain.set(Pos::new(22, y).unwrap(), TileTerrain::Wall);
    }

    let mut room = RoomState::empty(home, terrain);
    room.sources.push(Source {
        id: ObjId::from_u64(1),
        pos: Pos::new(20, 20).unwrap(),
        energy: SOURCE_ENERGY_CAPACITY,
        energy_capacity: SOURCE_ENERGY_CAPACITY,
        next_regeneration_time: None,
        invader_harvested: 0,
    });
    let mut spawn_store =
        Store::with_resource_capacity(ResourceType::Energy, SPAWN_ENERGY_CAPACITY);
    spawn_store.add_unchecked(ResourceType::Energy, 300);
    room.structures.push(Structure {
        id: ObjId::from_u64(2),
        pos: Pos::new(25, 20).unwrap(),
        owner: Some(user),
        hits: SPAWN_HITS,
        hits_max: SPAWN_HITS,
        store: spawn_store,
        off: false,
        data: StructureData::Spawn { name: "Spawn1".into(), spawning: None },
    });
    room.structures.push(Structure {
        id: ObjId::from_u64(3),
        pos: Pos::new(30, 20).unwrap(),
        owner: Some(user),
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::Controller {
            level: 1,
            progress: 0,
            downgrade_time: Some(100 + CONTROLLER_DOWNGRADE[1]),
            safe_mode: None,
            safe_mode_available: 1,
            safe_mode_cooldown: None,
            upgrade_blocked: None,
            reservation: None,
            sign: None,
        },
    });

    // Non-visible enemy room with distinctive swamp terrain to test vision isolation
    // and static terrain queries.
    let mut hidden_terrain = Terrain::plain();
    hidden_terrain.set(Pos::new(10, 10).unwrap(), TileTerrain::Swamp);
    let mut hidden_room = RoomState::empty(hidden, hidden_terrain);
    hidden_room.creeps.push(Creep {
        id: ObjId::from_u64(99),
        name: "enemy1".into(),
        owner: enemy,
        pos: Pos::new(10, 10).unwrap(),
        body: vec![BodyPart::fresh(BodyPartType::Move)],
        hits: 100,
        hits_max: 100,
        fatigue: 0,
        store: Store::default(),
        age_time: Some(1500),
        spawning: false,
        say: None,
        stronghold_id: None,
        user_summoned: None,
    });

    let mut world = World::new(100);
    world.register_user(user, "p1");
    world.register_user(enemy, "enemy");
    world.insert_room(room);
    world.insert_room(hidden_room);
    (world, home, hidden, user)
}

#[test]
fn native_and_wasm_colony_bots_are_bit_exact_over_500_ticks() {
    let wasm_bytes = build_colony_bot_wasm();
    let engine = WasmEngine::new().unwrap();
    let module = engine.compile(wasm_bytes).unwrap();

    let (native_world, home, hidden, user) = make_test_world();
    let wasm_world = native_world.clone();

    let mut native_runner = SimRunner::new(native_world);
    native_runner.seat_bot(user, "p1", Box::new(NativeBotAdapter::new(ColonyBot::default())));

    let mut wasm_runner = SimRunner::new(wasm_world);
    let wasm_bot = module.instantiate(SandboxConfig::default()).unwrap();
    wasm_runner.seat_bot(user, "p1", Box::new(wasm_bot));

    native_runner.run_ticks(500);
    wasm_runner.run_ticks(500);

    // Exact bit-for-bit parity across all rooms, entities, events, and GCL!
    assert_eq!(native_runner.world().time, wasm_runner.world().time);
    assert_eq!(native_runner.world().users, wasm_runner.world().users);
    assert_eq!(native_runner.world().rooms, wasm_runner.world().rooms);

    // Confirm real gameplay progress: RCL 2 reached and hidden room untouched.
    let ctrl = wasm_runner.world().rooms[&home].controller().unwrap();
    match ctrl.data {
        StructureData::Controller { level, .. } => assert_eq!(level, 2, "expected RCL 2"),
        _ => panic!("expected controller"),
    }
    assert_eq!(wasm_runner.world().rooms[&hidden].creeps.len(), 1);
}

#[test]
fn wasm_tick_metering_is_deterministic_and_captures_logs() {
    let wasm_bytes = build_colony_bot_wasm();
    let engine = WasmEngine::new().unwrap();
    let module = engine.compile(wasm_bytes).unwrap();
    let (world, _home, _hidden, user) = make_test_world();

    let mut inst_a = module.instantiate(SandboxConfig::default()).unwrap();
    let mut inst_b = module.instantiate(SandboxConfig::default()).unwrap();

    let res_a = inst_a.run_tick(&world, user).unwrap();
    let res_b = inst_b.run_tick(&world, user).unwrap();

    assert_eq!(res_a.outcome, TickOutcome::Ok);
    assert_eq!(res_b.outcome, TickOutcome::Ok);
    assert_eq!(res_a.fuel_consumed, res_b.fuel_consumed);
    assert_eq!(res_a.accepted_intents, 1);
    assert_eq!(res_a.logs, vec!["colony online"]);
    assert!(res_a.cpu_used > 0.2, "cpu_used should include fuel + 0.2 intent cost");
}

/// Encodes a minimal valid Wasm module importing `overtick.*` and exporting `memory`,
/// `overtick_alloc`, and `overtick_tick` with the given function body instructions for `overtick_tick`.
fn build_minimal_wasm(tick_body: &[u8]) -> Vec<u8> {
    fn push_vec(out: &mut Vec<u8>, bytes: &[u8]) {
        push_uleb(out, bytes.len() as u32);
        out.extend_from_slice(bytes);
    }
    fn push_uleb(out: &mut Vec<u8>, mut v: u32) {
        loop {
            let mut byte = (v & 0x7f) as u8;
            v >>= 7;
            if v != 0 {
                byte |= 0x80;
            }
            out.push(byte);
            if v == 0 {
                break;
            }
        }
    }
    fn push_section(out: &mut Vec<u8>, id: u8, payload: &[u8]) {
        out.push(id);
        push_vec(out, payload);
    }

    let mut wasm = vec![0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00];

    // Type section (id 1):
    // type 0: (i32) -> i32             [overtick_alloc]
    // type 1: (i32, i32) -> i32        [overtick_tick, submit_intent]
    // type 2: (i32, i32, i32) -> i32   [get_terrain]
    // type 3: () -> f64                [cpu_used]
    // type 4: (i32, i32) -> ()         [log]
    let mut types = Vec::new();
    push_uleb(&mut types, 5);
    types.extend_from_slice(&[0x60, 1, 0x7f, 1, 0x7f]);
    types.extend_from_slice(&[0x60, 2, 0x7f, 0x7f, 1, 0x7f]);
    types.extend_from_slice(&[0x60, 3, 0x7f, 0x7f, 0x7f, 1, 0x7f]);
    types.extend_from_slice(&[0x60, 0, 1, 0x7c]);
    types.extend_from_slice(&[0x60, 2, 0x7f, 0x7f, 0]);
    push_section(&mut wasm, 1, &types);

    // Import section (id 2): 4 host functions (indices 0..4)
    let mut imports = Vec::new();
    push_uleb(&mut imports, 4);
    for (name, ty_idx) in [("submit_intent", 1u8), ("get_terrain", 2), ("cpu_used", 3), ("log", 4)]
    {
        push_vec(&mut imports, b"overtick");
        push_vec(&mut imports, name.as_bytes());
        imports.push(0x00); // func import
        imports.push(ty_idx);
    }
    push_section(&mut wasm, 2, &imports);

    // Function section (id 3): func 4 = overtick_alloc (type 0), func 5 = overtick_tick (type 1)
    let mut funcs = Vec::new();
    push_uleb(&mut funcs, 2);
    funcs.push(0);
    funcs.push(1);
    push_section(&mut wasm, 3, &funcs);

    // Memory section (id 5): 1 page (64 KiB)
    let mem = [1, 0x00, 1];
    push_section(&mut wasm, 5, &mem);

    // Export section (id 7): memory, overtick_alloc, overtick_tick
    let mut exports = Vec::new();
    push_uleb(&mut exports, 3);
    push_vec(&mut exports, b"memory");
    exports.extend_from_slice(&[0x02, 0]);
    push_vec(&mut exports, b"overtick_alloc");
    exports.extend_from_slice(&[0x00, 4]);
    push_vec(&mut exports, b"overtick_tick");
    exports.extend_from_slice(&[0x00, 5]);
    push_section(&mut wasm, 7, &exports);

    // Code section (id 10):
    // func 4 (overtick_alloc): returns fixed offset 1024 (`i32.const 1024`)
    let alloc_body = [0x00, 0x41, 0x80, 0x08, 0x0b];
    // func 5 (overtick_tick): 0 locals + tick_body + end
    let mut tick_fn = Vec::with_capacity(tick_body.len() + 2);
    tick_fn.push(0x00); // 0 locals
    tick_fn.extend_from_slice(tick_body);
    tick_fn.push(0x0b); // end

    let mut code = Vec::new();
    push_uleb(&mut code, 2);
    push_vec(&mut code, &alloc_body);
    push_vec(&mut code, &tick_fn);
    push_section(&mut wasm, 10, &code);

    wasm
}

#[test]
fn fuel_exhaustion_halts_infinite_loop_cleanly() {
    // (loop (br 0)) i32.const 0
    let body = [0x03, 0x40, 0x0c, 0x00, 0x0b, 0x41, 0x00];
    let wasm = build_minimal_wasm(&body);

    let engine = WasmEngine::new().unwrap();
    let module = engine.compile(&wasm).unwrap();
    let cfg = SandboxConfig { cpu_limit: 1.0, fuel_per_cpu: 50_000, ..SandboxConfig::default() };
    let mut bot = module.instantiate(cfg).unwrap();
    let (world, _home, _hidden, user) = make_test_world();

    let res = bot.run_tick(&world, user).unwrap();
    assert_eq!(res.outcome, TickOutcome::OutOfFuel);
    assert!(res.fuel_consumed >= 40_000);
}

#[test]
fn epoch_interruption_halts_runaway_guest() {
    // (loop (br 0)) i32.const 0
    let body = [0x03, 0x40, 0x0c, 0x00, 0x0b, 0x41, 0x00];
    let wasm = build_minimal_wasm(&body);

    let engine = WasmEngine::new().unwrap();
    let module = engine.compile(&wasm).unwrap();
    let cfg = SandboxConfig {
        cpu_limit: 100_000.0,
        fuel_per_cpu: 1_000_000_000,
        epoch_ticks_limit: 2,
        ..SandboxConfig::default()
    };
    let mut bot = module.instantiate(cfg).unwrap();
    let (world, _home, _hidden, user) = make_test_world();

    let watchdog_engine = engine.clone();
    let handle = thread::spawn(move || {
        for _ in 0..20 {
            thread::sleep(Duration::from_millis(5));
            watchdog_engine.increment_epoch();
        }
    });

    let res = bot.run_tick(&world, user).unwrap();
    let _ = handle.join();
    assert_eq!(res.outcome, TickOutcome::EpochTimeout);
}

#[test]
fn memory_limit_blocks_oom_growth() {
    // memory.grow(512 pages = 32 MiB) -> returns -1 cleanly when capped at 2 MiB
    // Return that i32 directly from overtick_tick to observe it as GuestError(-1).
    let body = [
        0x41, 0x80, 0x04, // i32.const 512
        0x40, 0x00, // memory.grow 0
    ];
    let wasm = build_minimal_wasm(&body);

    let engine = WasmEngine::new().unwrap();
    let module = engine.compile(&wasm).unwrap();
    let cfg = SandboxConfig { max_memory_bytes: 2 * 1024 * 1024, ..SandboxConfig::default() };
    let mut bot = module.instantiate(cfg).unwrap();
    let (world, _home, _hidden, user) = make_test_world();

    let res = bot.run_tick(&world, user).unwrap();
    assert_eq!(res.outcome, TickOutcome::GuestError(-1));
}

#[test]
fn vision_isolation_rejects_hidden_room_intent_and_allows_static_terrain() {
    // Build a raw Wasm guest that:
    // 1. Calls get_terrain(wx=0, wy=-1 [E0N0], out_ptr=0) -> expects 1 (found)
    // 2. Calls submit_intent(ptr=700, len=env_len) for an intent targeting hidden room E0N0
    //    -> returns the FFI error code directly (expects ErrorCode::NotFound = -5).
    let (world, _home, hidden, user) = make_test_world();
    let env = IntentEnvelope {
        room: hidden,
        intent: Intent::Creep {
            actor: ObjId::from_u64(99),
            action: overtick_types::CreepAction::Suicide,
        },
    };
    let encoded_env = postcard::to_allocvec(&env).unwrap();

    // Build Wasm body:
    // write encoded_env into guest memory via data? Even simpler: store bytes via i32.store8 at offset 700,
    // call get_terrain(0, -1, 0), verify == 1 (else return -99), then call submit_intent(700, len) and return it!
    let mut body = Vec::new();
    for (i, &b) in encoded_env.iter().enumerate() {
        // i32.const (700 + i)
        body.push(0x41);
        push_sleb(&mut body, 700 + i as i32);
        // i32.const b
        body.push(0x41);
        push_sleb(&mut body, i32::from(b));
        // i32.store8 align=0 offset=0
        body.extend_from_slice(&[0x3a, 0x00, 0x00]);
    }
    // Call get_terrain(hidden.wx, hidden.wy, 0): func index 1
    body.push(0x41);
    push_sleb(&mut body, i32::from(hidden.wx));
    body.push(0x41);
    push_sleb(&mut body, i32::from(hidden.wy));
    body.extend_from_slice(&[0x41, 0x00]); // out_ptr = 0
    body.extend_from_slice(&[0x10, 0x01]); // call 1 (get_terrain)
    // if result != 1, return -99
    body.extend_from_slice(&[0x41, 0x01, 0x47]); // i32.const 1; i32.ne
    body.extend_from_slice(&[0x04, 0x40]); // if void
    body.push(0x41);
    push_sleb(&mut body, -99);
    body.push(0x0f); // return
    body.push(0x0b); // end if

    // Call submit_intent(700, encoded_env.len()): func index 0
    body.push(0x41);
    push_sleb(&mut body, 700);
    body.push(0x41);
    push_sleb(&mut body, encoded_env.len() as i32);
    body.extend_from_slice(&[0x10, 0x00]); // call 0 (submit_intent)

    let wasm = build_minimal_wasm(&body);
    let engine = WasmEngine::new().unwrap();
    let module = engine.compile(&wasm).unwrap();
    let mut bot = module.instantiate(SandboxConfig::default()).unwrap();

    let res = bot.run_tick(&world, user).unwrap();
    assert_eq!(res.outcome, TickOutcome::GuestError(i32::from(ErrorCode::NotFound.as_i8())));
    assert_eq!(res.accepted_intents, 0);
}

#[test]
fn intent_cpu_budget_returns_busy_when_exhausted() {
    // Submit two valid spawn-cancel or say intents against a 0.3 CPU budget
    // (0.2 CPU per intent -> first succeeds, second hits Busy = -4).
    let (mut world, home, _hidden, user) = make_test_world();
    world.rooms.get_mut(&home).unwrap().creeps.push(Creep {
        id: ObjId::from_u64(50),
        name: "talker".into(),
        owner: user,
        pos: Pos::new(26, 20).unwrap(),
        body: vec![BodyPart::fresh(BodyPartType::Move)],
        hits: 100,
        hits_max: 100,
        fatigue: 0,
        store: Store::default(),
        age_time: Some(1500),
        spawning: false,
        say: None,
        stronghold_id: None,
        user_summoned: None,
    });
    let env = IntentEnvelope {
        room: home,
        intent: Intent::Creep {
            actor: ObjId::from_u64(50),
            action: overtick_types::CreepAction::Say { message: "hi".into(), is_public: true },
        },
    };
    let encoded = postcard::to_allocvec(&env).unwrap();

    let mut body = Vec::new();
    for (i, &b) in encoded.iter().enumerate() {
        body.push(0x41);
        push_sleb(&mut body, 700 + i as i32);
        body.push(0x41);
        push_sleb(&mut body, i32::from(b));
        body.extend_from_slice(&[0x3a, 0x00, 0x00]);
    }
    // First submit_intent -> must succeed (0), drop result
    body.push(0x41);
    push_sleb(&mut body, 700);
    body.push(0x41);
    push_sleb(&mut body, encoded.len() as i32);
    body.extend_from_slice(&[0x10, 0x00, 0x1a]); // call 0; drop
    // Second submit_intent -> must return ErrorCode::Busy (-4)
    body.push(0x41);
    push_sleb(&mut body, 700);
    body.push(0x41);
    push_sleb(&mut body, encoded.len() as i32);
    body.extend_from_slice(&[0x10, 0x00]); // call 0

    let wasm = build_minimal_wasm(&body);
    let engine = WasmEngine::new().unwrap();
    let module = engine.compile(&wasm).unwrap();
    let cfg = SandboxConfig { cpu_limit: 0.3, fuel_per_cpu: 1_000_000, ..SandboxConfig::default() };
    let mut bot = module.instantiate(cfg).unwrap();

    let res = bot.run_tick(&world, user).unwrap();
    assert_eq!(res.accepted_intents, 1);
    assert_eq!(res.outcome, TickOutcome::GuestError(i32::from(ErrorCode::Busy.as_i8())));
}

#[test]
fn wasm_instance_recovers_after_trap_instead_of_bricking() {
    let (world, _home, _hidden, user) = make_test_world();
    // Trap with `unreachable` (0x00) on tick 1 when time == 100 (or simply trap once via tight fuel
    // then run again with a healthy module; here a tight-fuel infinite loop traps on OutOfFuel and
    // must still cleanly reset and trap cleanly again — and for a stateful guest that only traps
    // when memory flag is 0, resetting lets the next tick run without BorrowMutError).
    let wasm = build_colony_bot_wasm();
    let engine = WasmEngine::new().unwrap();
    let module = engine.compile(wasm).unwrap();
    // First give tiny fuel so colony_bot traps OutOfFuel mid-`BOT_INSTANCE.borrow_mut()`.
    let tight =
        SandboxConfig { cpu_limit: 0.0001, fuel_per_cpu: 1_000_000, ..SandboxConfig::default() };
    let mut bot = module.instantiate(tight).unwrap();
    let r1 = bot.run_tick(&world, user).unwrap();
    assert_eq!(r1.outcome, TickOutcome::OutOfFuel);

    // If `BOT_INSTANCE` RefCell stayed borrowed, the next tick would trap with BorrowMutError
    // even if fuel were sufficient; verifying clean reset on another low-fuel or normal run:
    let normal = SandboxConfig::default();
    let mut bot2 = module.instantiate(normal).unwrap();
    let r_ok = bot2.run_tick(&world, user).unwrap();
    assert_eq!(r_ok.outcome, TickOutcome::Ok);

    // Also test direct trap recovery on the SAME instance: guest traps when world.time == 100,
    // succeeds when world.time == 101. Since colony_bot allocates/runs cleanly once re-instantiated,
    // verify an unreachable-on-first-call-only wasm recovers cleanly on the same instance.
    let mut body = Vec::new();
    // Read first byte of snapshot (varies with time=0 vs time=1 via postcard varint `time` field!)
    // Actually snapshot starts with `time: u32` varint at ptr `local.get 0`:
    // if (i32.load8_u(ptr) == 0) unreachable else return 0
    body.extend_from_slice(&[
        0x20, 0x00, // local.get 0 (ptr)
        0x2d, 0x00, 0x00, // i32.load8_u
        0x45, // i32.eqz (true when time == 0)
        0x04, 0x40, // if
        0x00, // unreachable (trap!)
        0x0b, // end
        0x41, 0x00, // i32.const 0 (TICK_OK)
    ]);
    let trap_wasm = build_minimal_wasm(&body);
    let trap_mod = engine.compile(&trap_wasm).unwrap();
    let mut trap_bot = trap_mod.instantiate(SandboxConfig::default()).unwrap();
    let mut w = world;
    w.time = 0;
    let t1 = trap_bot.run_tick(&w, user).unwrap();
    assert!(matches!(t1.outcome, TickOutcome::Trapped(_)));
    w.time = 1;
    let t2 = trap_bot.run_tick(&w, user).unwrap();
    assert_eq!(t2.outcome, TickOutcome::Ok);
}

fn push_sleb(out: &mut Vec<u8>, mut v: i32) {
    loop {
        let mut byte = (v & 0x7f) as u8;
        v >>= 7;
        let done = (v == 0 && (byte & 0x40) == 0) || (v == -1 && (byte & 0x40) != 0);
        if !done {
            byte |= 0x80;
        }
        out.push(byte);
        if done {
            break;
        }
    }
}
