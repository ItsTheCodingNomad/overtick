#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{collections::BTreeMap, path::Path, process::Command, sync::OnceLock, time::Instant};

use overtick_engine::{RoomState, SimRunner, World};
use overtick_runtime_v8::{V8BotInstance, V8SandboxConfig, V8TickOutcome};
use overtick_runtime_wasm::{SandboxConfig, WasmEngine};
use overtick_sdk::{
    BodyPartType, ErrorCode, GameCtx, NativeBotAdapter, ObjId, Pos, ResourceType, RoomName, SdkBot,
    StructureData,
};
use overtick_types::{
    Creep, MarketOrder, OrderType, Source, Store, Structure, Terrain, TileTerrain, UserId,
    constants::{
        CONTROLLER_DOWNGRADE, SOURCE_ENERGY_CAPACITY, SPAWN_ENERGY_CAPACITY, SPAWN_HITS,
        TERMINAL_CAPACITY, TERMINAL_HITS, TERMINAL_NODE_HITS,
    },
};

const JS_WORKER_MODULE: &str = r#"
module.exports.run = function(creep) {
  if (!Memory.creeps[creep.name]) Memory.creeps[creep.name] = { working: false };
  const mem = Memory.creeps[creep.name];
  if (mem.working && creep.store.getUsedCapacity(RESOURCE_ENERGY) === 0) mem.working = false;
  if (!mem.working && creep.store.getFreeCapacity(RESOURCE_ENERGY) === 0) mem.working = true;

  if (!mem.working) {
    const sources = creep.room.find(FIND_SOURCES);
    if (sources.length && creep.harvest(sources[0]) === ERR_NOT_IN_RANGE) {
      creep.moveTo(sources[0], { range: 1 });
    }
    return;
  }
  const spawns = creep.room.find(FIND_MY_SPAWNS).filter(s => s.store.getFreeCapacity(RESOURCE_ENERGY) > 0);
  if (spawns.length) {
    if (creep.transfer(spawns[0], RESOURCE_ENERGY) === ERR_NOT_IN_RANGE) {
      creep.moveTo(spawns[0], { range: 1 });
    }
    return;
  }
  const ctrl = creep.room.controller;
  if (ctrl && creep.upgradeController(ctrl) === ERR_NOT_IN_RANGE) {
    creep.moveTo(ctrl, { range: 3 });
  }
};
"#;

const JS_MAIN_MODULE: &str = r#"
const worker = require('worker');
module.exports.loop = function() {
  Memory.ticks = (Memory.ticks || 0) + 1;
  if (Memory.ticks === 1) {
    console.log('js colony online');
  }
  const spawns = Object.values(Game.spawns);
  const creeps = Object.values(Game.creeps);
  if (spawns.length && creeps.length < 2 && !spawns[0].spawning && spawns[0].room.energyAvailable >= 200) {
    Memory.seq = (Memory.seq || 0) + 1;
    spawns[0].spawnCreep([WORK, CARRY, MOVE], 'js' + Memory.seq);
  }
  for (const creep of creeps) {
    if (!creep.spawning) worker.run(creep);
  }
};
"#;

fn colony_wasm_bytes() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    BYTES.get_or_init(|| {
        let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let manifest = workspace_root.join("overtick-runtime-wasm/fixtures/colony-bot/Cargo.toml");
        let target_dir = workspace_root.join("target/wasm-fixtures");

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
            .expect("spawn cargo build for colony-bot");
        assert!(status.success(), "building colony-bot.wasm failed");
        std::fs::read(target_dir.join("wasm32-unknown-unknown/release/colony_bot.wasm")).unwrap()
    })
}

fn make_colony_room(name: RoomName, base_id: u64, owner: UserId) -> RoomState {
    let mut terrain = Terrain::plain();
    for y in 18..=22 {
        terrain.set(Pos::new(22, y).unwrap(), TileTerrain::Wall);
    }
    let mut room = RoomState::empty(name, terrain);
    room.sources.push(Source {
        id: ObjId::from_u64(base_id + 1),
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
        id: ObjId::from_u64(base_id + 2),
        pos: Pos::new(25, 20).unwrap(),
        owner: Some(owner),
        hits: SPAWN_HITS,
        hits_max: SPAWN_HITS,
        store: spawn_store,
        off: false,
        data: StructureData::Spawn { name: format!("Spawn{base_id}").into(), spawning: None },
    });
    room.structures.push(Structure {
        id: ObjId::from_u64(base_id + 3),
        pos: Pos::new(29, 20).unwrap(),
        owner: Some(owner),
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
    room
}

#[test]
fn js_colony_bot_levels_rcl2_and_persists_memory() {
    let user = UserId(1);
    let home: RoomName = "W0N0".parse().unwrap();
    let mut world = World::new(100);
    world.register_user(user, "js_player");
    world.insert_room(make_colony_room(home, 100, user));

    let mut modules = BTreeMap::new();
    modules.insert("main".to_owned(), JS_MAIN_MODULE.to_owned());
    modules.insert("worker".to_owned(), JS_WORKER_MODULE.to_owned());
    let mut bot = V8BotInstance::new(&modules, V8SandboxConfig::default()).unwrap();

    // First tick checks log capture & initial spawn intent
    let first = bot.run_tick(&world, user).unwrap();
    assert_eq!(first.outcome, V8TickOutcome::Ok);
    assert_eq!(first.logs, vec!["js colony online"]);
    assert_eq!(first.accepted_intents, 1);

    // Re-seat a fresh JS bot in SimRunner for 450 ticks -> must reach RCL 2!
    let bot2 = V8BotInstance::new(&modules, V8SandboxConfig::default()).unwrap();
    let mut runner = SimRunner::new(world);
    runner.seat_bot(user, "js_player", Box::new(bot2));
    runner.run_ticks(450);

    let ctrl = runner.world().rooms[&home].controller().unwrap();
    match ctrl.data {
        StructureData::Controller { level, .. } => {
            assert_eq!(level, 2, "JS bot should reach RCL 2")
        }
        _ => panic!("expected controller"),
    }
    assert!(runner.world().users[&user].gcl >= 200);
}

#[test]
fn js_infinite_loop_halted_by_terminate_execution_and_recovers() {
    let user = UserId(1);
    let home: RoomName = "W0N0".parse().unwrap();
    let mut world = World::new(100);
    world.register_user(user, "rogue");
    world.insert_room(make_colony_room(home, 100, user));

    let src = r#"
    module.exports.loop = function() {
      if (Game.time === 100) {
        while (true) {}
      }
      console.log('recovered at ' + Game.time);
    };
    "#;
    let cfg = V8SandboxConfig { timeout_ms: 40, ..V8SandboxConfig::default() };
    let mut bot = V8BotInstance::from_main_js(src, cfg).unwrap();

    let t0 = Instant::now();
    let r1 = bot.run_tick(&world, user).unwrap();
    assert_eq!(r1.outcome, V8TickOutcome::TimedOut);
    assert!(t0.elapsed().as_millis() < 1000, "watchdog should halt runaway JS promptly");

    // Advance time -> same V8 isolate recovers cleanly after cancel_terminate_execution!
    world.time = 101;
    let r2 = bot.run_tick(&world, user).unwrap();
    assert_eq!(r2.outcome, V8TickOutcome::Ok);
    assert_eq!(r2.logs, vec!["recovered at 101"]);
}

#[test]
fn js_vision_isolation_hides_enemy_room_and_rejects_blind_intent() {
    let user = UserId(1);
    let enemy = UserId(2);
    let home: RoomName = "W0N0".parse().unwrap();
    let hidden: RoomName = "E0N0".parse().unwrap();

    let mut world = World::new(100);
    world.register_user(user, "p1");
    world.register_user(enemy, "enemy");
    world.insert_room(make_colony_room(home, 100, user));
    let mut enemy_room = RoomState::empty(hidden, Terrain::plain());
    enemy_room.creeps.push(Creep::new(
        ObjId::from_u64(999),
        "secret",
        enemy,
        Pos::new(10, 10).unwrap(),
        &[BodyPartType::Move],
    ));
    world.insert_room(enemy_room);

    let src = r#"
    module.exports.loop = function() {
      const seen = Object.keys(Game.rooms).join(',');
      const code = __overtick_submit_intent('E0N0', JSON.stringify({
        Creep: { actor: '0000000000000000000003e7', action: 'Suicide' }
      }));
      console.log(seen + '|' + code);
    };
    "#;
    let mut bot = V8BotInstance::from_main_js(src, V8SandboxConfig::default()).unwrap();
    let res = bot.run_tick(&world, user).unwrap();
    assert_eq!(res.outcome, V8TickOutcome::Ok);
    assert_eq!(res.logs, vec!["W0N0|-5"]);
    assert_eq!(res.accepted_intents, 0);
}

#[derive(Default)]
struct SimpleNativeBot {
    seq: u32,
    working: BTreeMap<ObjId, bool>,
}

impl SdkBot for SimpleNativeBot {
    fn tick(&mut self, ctx: &mut GameCtx<'_>) {
        let Some(&home) = ctx.room_names().first() else {
            return;
        };
        if ctx.my_creeps().len() < 2
            && let Some((sid, _)) = ctx.my_spawns().first().map(|(_, s)| (s.id, s.pos))
        {
            self.seq += 1;
            let _ = ctx.spawn_creep(
                home,
                sid,
                format!("nat{}", self.seq),
                vec![BodyPartType::Work, BodyPartType::Carry, BodyPartType::Move],
            );
        }
        let creeps: Vec<_> = ctx.room(home).map_or_default(|r| {
            r.creeps
                .iter()
                .filter(|c| c.owner == ctx.user_id() && !c.spawning)
                .map(|c| {
                    (
                        c.id,
                        c.pos,
                        c.store.amount(ResourceType::Energy),
                        c.store.free_for(ResourceType::Energy),
                    )
                })
                .collect()
        });
        for (id, pos, energy, free) in creeps {
            let w = self.working.entry(id).or_insert(false);
            if *w && energy == 0 {
                *w = false;
            } else if !*w && free == 0 {
                *w = true;
            }
            if !*w {
                if let Some((sid, spos)) = ctx.sources(home).first().map(|s| (s.id, s.pos))
                    && ctx.creep_harvest(home, id, sid) == Err(ErrorCode::NotInRange)
                {
                    let _ = ctx.move_towards(home, id, pos, spos, 1);
                }
            } else if let Some((cid, cpos)) = ctx.controller(home).map(|c| (c.id, c.pos))
                && ctx.creep_upgrade_controller(home, id, cid) == Err(ErrorCode::NotInRange)
            {
                let _ = ctx.move_towards(home, id, pos, cpos, 3);
            }
        }
    }
}

#[test]
fn mixed_native_wasm_and_js_bots_coexist_in_one_world() {
    let u_native = UserId(10);
    let u_wasm = UserId(11);
    let u_js = UserId(12);
    let r_native: RoomName = "W0N0".parse().unwrap();
    let r_wasm: RoomName = "E0N0".parse().unwrap();
    let r_js: RoomName = "E1N0".parse().unwrap();

    let mut world = World::new(100);
    world.insert_room(make_colony_room(r_native, 100, u_native));
    world.insert_room(make_colony_room(r_wasm, 200, u_wasm));
    world.insert_room(make_colony_room(r_js, 300, u_js));

    let wasm_engine = WasmEngine::new().unwrap();
    let wasm_mod = wasm_engine.compile(colony_wasm_bytes()).unwrap();
    let wasm_bot = wasm_mod.instantiate(SandboxConfig::default()).unwrap();

    let mut js_mods = BTreeMap::new();
    js_mods.insert("main".to_owned(), JS_MAIN_MODULE.to_owned());
    js_mods.insert("worker".to_owned(), JS_WORKER_MODULE.to_owned());
    let js_bot = V8BotInstance::new(&js_mods, V8SandboxConfig::default()).unwrap();

    let mut runner = SimRunner::new(world);
    runner.seat_bot(
        u_native,
        "native_bot",
        Box::new(NativeBotAdapter::new(SimpleNativeBot::default())),
    );
    runner.seat_bot(u_wasm, "wasm_bot", Box::new(wasm_bot));
    runner.seat_bot(u_js, "js_bot", Box::new(js_bot));

    runner.run_ticks(450);

    for (label, room_name) in [("native", r_native), ("wasm", r_wasm), ("js", r_js)] {
        let ctrl = runner.world().rooms[&room_name].controller().unwrap();
        match ctrl.data {
            StructureData::Controller { level, .. } => {
                assert_eq!(level, 2, "{label} colony in {room_name} did not reach RCL 2");
            }
            _ => panic!("expected controller"),
        }
    }
}

#[test]
fn js_terminal_node_api_and_connectivity_filter() {
    let user = UserId(1);
    let r0: RoomName = "E0N0".parse().unwrap();
    let r1: RoomName = "E1N0".parse().unwrap();
    let r2: RoomName = "E2N0".parse().unwrap();
    let r3: RoomName = "E3N0".parse().unwrap();

    let mut world = World::new(100);
    world.register_user(user, "p1");
    world.enable_terminal_nodes();

    let mut room0 = RoomState::empty(r0, Terrain::plain());
    let mut store = Store::with_general_capacity(TERMINAL_CAPACITY);
    store.add(ResourceType::Energy, 20_000);
    room0.structures.push(Structure {
        id: ObjId::from_u64(10),
        pos: Pos::new(5, 5).unwrap(),
        owner: Some(user),
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::Controller {
            level: 6,
            progress: 0,
            downgrade_time: Some(50_000),
            safe_mode: None,
            safe_mode_available: 0,
            safe_mode_cooldown: None,
            reservation: None,
            upgrade_blocked: None,
            sign: None,
        },
    });
    room0.structures.push(Structure {
        id: ObjId::from_u64(11),
        pos: Pos::new(10, 10).unwrap(),
        owner: Some(user),
        hits: TERMINAL_HITS,
        hits_max: TERMINAL_HITS,
        store,
        off: false,
        data: StructureData::Terminal { cooldown_time: 0 },
    });
    room0.structures.push(Structure {
        id: ObjId::from_u64(12),
        pos: Pos::new(12, 12).unwrap(),
        owner: None,
        hits: 1000,
        hits_max: TERMINAL_NODE_HITS,
        store: Store::default(),
        off: false,
        data: StructureData::TerminalNode { active: false },
    });
    world.insert_room(room0);

    let mut room1 = RoomState::empty(r1, Terrain::plain());
    room1.structures.push(Structure {
        id: ObjId::from_u64(21),
        pos: Pos::new(12, 12).unwrap(),
        owner: None,
        hits: TERMINAL_NODE_HITS,
        hits_max: TERMINAL_NODE_HITS,
        store: Store::default(),
        off: false,
        data: StructureData::TerminalNode { active: true },
    });
    world.insert_room(room1);
    world.insert_room(RoomState::empty(r2, Terrain::plain()));
    world.insert_room(RoomState::empty(r3, Terrain::plain()));

    world.orders.insert(
        ObjId::from_u64(500),
        MarketOrder {
            id: ObjId::from_u64(500),
            user: Some(UserId(2)),
            created: 90,
            active: true,
            order_type: OrderType::Sell,
            resource_type: ResourceType::Energy,
            room_name: r2,
            price_milli: 1000,
            total_amount: 100,
            remaining_amount: 100,
            amount: 100,
        },
    );
    world.orders.insert(
        ObjId::from_u64(501),
        MarketOrder {
            id: ObjId::from_u64(501),
            user: Some(UserId(2)),
            created: 90,
            active: true,
            order_type: OrderType::Sell,
            resource_type: ResourceType::Energy,
            room_name: r3,
            price_milli: 1000,
            total_amount: 100,
            remaining_amount: 100,
            amount: 100,
        },
    );

    let src = r#"
    module.exports.loop = function() {
      const room = Game.rooms['E0N0'];
      const node = room.find(FIND_STRUCTURES).find(s => s.structureType === STRUCTURE_TERMINAL_NODE);
      const term = room.find(FIND_STRUCTURES).find(s => s.structureType === STRUCTURE_TERMINAL);
      const c2 = Game.map.hasTerminalConnection('E0N0', 'E2N0');
      const c3 = Game.map.hasTerminalConnection('E0N0', 'E3N0');
      const allOrders = Game.market.getAllOrders(null, 'E0N0').map(o => o.roomName).join(',');
      const sendErr = term.send(RESOURCE_ENERGY, 100, 'E3N0');
      console.log([
        TERMINAL_NODE_HITS,
        TERMINAL_NODE_REPAIR_PER_TICK,
        node.isActive(),
        c2,
        c3,
        allOrders,
        sendErr
      ].join('|'));
    };
    "#;
    let mut bot = V8BotInstance::from_main_js(src, V8SandboxConfig::default()).unwrap();
    let res = bot.run_tick(&world, user).unwrap();
    assert_eq!(res.outcome, V8TickOutcome::Ok);
    assert_eq!(res.logs, vec!["2000000|400|false|true|false|E2N0|-2"]);
}

#[test]
fn js_power_creep_flag_visual_look_and_map_apis_end_to_end() {
    let user = UserId(1);
    let r0 = RoomName::from_coords(1, -2); // E1N1 (Normal room with Controller)
    let r2 = RoomName::from_coords(3, -2); // E3N1
    let mut world = overtick_engine::generate_sector_world(overtick_engine::SectorConfig {
        seed: 42,
        origin_wx: 1,
        origin_wy: -2,
        width: 3,
        height: 1,
        enable_terminal_nodes: false,
        ..overtick_engine::SectorConfig::default()
    });
    world.register_user(user, "p1");
    world.users.get_mut(&user).unwrap().power = 4_000; // GPL 2
    let rm0 = world.rooms.get_mut(&r0).unwrap();
    if let Some(ctrl) = rm0
        .structures
        .iter_mut()
        .find(|s| s.structure_type() == overtick_types::StructureType::Controller)
    {
        ctrl.owner = Some(user);
        if let StructureData::Controller { ref mut level, .. } = ctrl.data {
            *level = 8;
        }
    }
    rm0.structures.push(Structure {
        id: ObjId::from_u64(900),
        pos: Pos::new(25, 25).unwrap(),
        owner: Some(user),
        hits: overtick_types::constants::POWER_SPAWN_HITS,
        hits_max: overtick_types::constants::POWER_SPAWN_HITS,
        store: Store::default(),
        off: false,
        data: StructureData::PowerSpawn,
    });

    let src = r#"
    module.exports.loop = function() {
      const r0 = Game.rooms['E1N1'];
      if (Game.time === 1) {
        const fRes = r0.createFlag(12, 12, 'Rally', COLOR_RED, COLOR_YELLOW);
        const pcRes = PowerCreep.create('Op1', POWER_CLASS.OPERATOR);
        r0.visual.circle(25, 25, { fill: '#fff' }).text('hi', 25, 24);
        const looked = r0.lookForAt(LOOK_STRUCTURES, 25, 25).length;
        const tVal = Game.map.getRoomTerrain('E1N1').get(25, 25);
        const exits = Object.keys(Game.map.describeExits('E1N1') || {}).join(',');
        const route = Game.map.findRoute('E1N1', 'E3N1');
        const dist = Game.map.getRoomLinearDistance('E1N1', 'E3N1');
        Memory.tick1Done = true;
        console.log([fRes, pcRes, r0.visual.getSize() > 0, looked, tVal, exits, route.length, dist, Game.gpl.level].join('|'));
      } else {
        const flag = Game.flags['Rally'];
        const pc = Game.powerCreeps['Op1'];
        const ps = r0.find(FIND_MY_STRUCTURES).find(s => s.structureType === 'powerSpawn');
        const spCode = pc ? pc.spawn(ps) : -99;
        console.log([!!flag, flag ? flag.color : 0, !!pc, spCode, !!Memory.tick1Done].join('|'));
      }
    };
    "#;

    let mut bot = V8BotInstance::from_main_js(src, V8SandboxConfig::default()).unwrap();
    let r_t1 = bot.run_tick(&world, user).unwrap();
    assert_eq!(r_t1.outcome, V8TickOutcome::Ok, "tick 1 logs: {:?}", r_t1.logs);
    assert_eq!(r_t1.logs, vec!["Rally|0|true|1|0|3|2|2|2"]);
    world.step_with_global(&r_t1.intents, &r_t1.global_intents);

    let r_t2 = bot.run_tick(&world, user).unwrap();
    assert_eq!(r_t2.outcome, V8TickOutcome::Ok, "tick 2 logs: {:?}", r_t2.logs);
    assert_eq!(r_t2.logs, vec!["true|1|true|0|true"]);
    world.step_with_global(&r_t2.intents, &r_t2.global_intents);

    assert!(world.flags.contains_key(&(user, "Rally".into())));
    assert_eq!(world.power_creeps.len(), 1);
    assert_eq!(world.rooms[&r0].power_creeps.len(), 1);
    assert_eq!(world.rooms[&r2].name, r2);
}

#[test]
fn js_prototypes_cost_matrix_lodash_constants_segments_and_console() {
    let user = UserId(1);
    let r0: RoomName = "W0N0".parse().unwrap();
    let mut world = World::new(100);
    world.register_user(user, "p1");
    let mut room = make_colony_room(r0, 100, user);
    room.creeps.push(Creep::new(
        ObjId::from_u64(500),
        "scout",
        user,
        Pos::new(10, 10).unwrap(),
        &[BodyPartType::Move],
    ));
    world.insert_room(room);

    let src = r#"
    Creep.prototype.tag = function() { return 'creep:' + this.name; };
    Room.prototype.summary = function() { return this.name + ':' + this.find(FIND_MY_SPAWNS).length; };

    module.exports.loop = function() {
      const r = Game.rooms['W0N0'];
      const c = Game.creeps['scout'];
      const sp = Game.spawns['Spawn100'];
      if (Game.time === 100) {
        // 1. Prototype & instanceof checks
        const protoOk = (c instanceof Creep) && (c instanceof RoomObject)
          && (sp instanceof StructureSpawn) && (sp instanceof OwnedStructure) && (sp instanceof Structure)
          && (r instanceof Room) && c.tag() === 'creep:scout' && r.summary() === 'W0N0:1';

        // 2. PathFinder.CostMatrix + roomCallback steering around blocked column x=12 (except y=15)
        const cm = new PathFinder.CostMatrix();
        for (let y = 1; y < 49; y++) {
          if (y !== 15) cm.set(12, y, 255);
        }
        const rt = PathFinder.CostMatrix.deserialize(cm.clone().serialize());
        const pathRes = PathFinder.search(
          new RoomPosition(10, 10, 'W0N0'),
          { pos: new RoomPosition(14, 10, 'W0N0'), range: 0 },
          { roomCallback: () => rt }
        );
        const crossedAt15 = pathRes.path.some(p => p.x === 12 && p.y === 15);
        const blocked = PathFinder.search(
          new RoomPosition(10, 10, 'W0N0'),
          { pos: new RoomPosition(14, 10, 'W0N0'), range: 0 },
          { roomCallback: () => false }
        ).incomplete;

        // 3. Single-source constants & global lodash `_`
        const constOk = BODYPART_COST.claim === 600
          && CONSTRUCTION_COST.spawn === 15000
          && CONTROLLER_STRUCTURES.tower[8] === 6
          && POWER_INFO[PWR_GENERATE_OPS].cooldown === 50
          && !!COMMODITIES[RESOURCE_BATTERY]
          && _.sum([10, 20, 30]) === 60
          && _.size(_.groupBy([{ k: 'a' }, { k: 'b' }, { k: 'a' }], 'k').a) === 2;

        // 4. RawMemory.segments
        RawMemory.setActiveSegments([5]);
        RawMemory.segments[5] = 'seg5-payload';
        console.log([protoOk, crossedAt15, blocked, constOk].join('|'));
      } else {
        console.log('seg5=' + RawMemory.segments[5]);
      }
    };
    "#;

    let mut bot = V8BotInstance::from_main_js(src, V8SandboxConfig::default()).unwrap();
    let snap1 = overtick_engine::WorldSnapshot::for_user(&world, user);
    let r1 = bot
        .run_owned_snapshot_with_console(
            snap1.to_tick_snapshot(),
            snap1.all_terrains(),
            vec![],
            &["'console:' + (Game.time + 1)".to_owned()],
        )
        .unwrap();
    assert_eq!(r1.outcome, V8TickOutcome::Ok);
    assert_eq!(r1.logs, vec!["true|true|true|true"]);
    assert_eq!(r1.console_results, vec!["console:101"]);

    world.time = 101;
    let r2 = bot.run_tick(&world, user).unwrap();
    assert_eq!(r2.outcome, V8TickOutcome::Ok);
    assert_eq!(r2.logs, vec!["seg5=seg5-payload"]);
}

#[test]
fn js_official_api_parity_body_store_memory_find_moveto_lodash_pathfinder() {
    let user = UserId(1);
    let enemy = UserId(2);
    let r0: RoomName = "W0N0".parse().unwrap();
    let mut world = World::new(100);
    world.register_user(user, "p1");
    world.register_user(enemy, "enemy");

    let mut room = make_colony_room(r0, 100, user);
    let mut c1 = Creep::new(
        ObjId::from_u64(601),
        "miner",
        user,
        Pos::new(10, 10).unwrap(),
        &[BodyPartType::Work, BodyPartType::Carry, BodyPartType::Move],
    );
    c1.body[0].boost = Some(ResourceType::UtriumOxide);
    c1.store.add(ResourceType::Energy, 10);
    room.creeps.push(c1);

    let mut spawning_creep = Creep::new(
        ObjId::from_u64(602),
        "newborn",
        user,
        Pos::new(25, 20).unwrap(),
        &[BodyPartType::Move],
    );
    spawning_creep.spawning = true;
    room.creeps.push(spawning_creep);

    // Neutral container + enemy extension + wall blocking direct path (10,10)->(12,10) + empty lab
    room.structures.push(Structure {
        id: ObjId::from_u64(610),
        pos: Pos::new(15, 15).unwrap(),
        owner: None,
        hits: 250_000,
        hits_max: 250_000,
        store: Store::with_general_capacity(2000),
        off: false,
        data: StructureData::Container { next_decay_time: 5000 },
    });
    room.structures.push(Structure {
        id: ObjId::from_u64(611),
        pos: Pos::new(16, 15).unwrap(),
        owner: Some(enemy),
        hits: 1000,
        hits_max: 1000,
        store: Store::with_resource_capacity(ResourceType::Energy, 50),
        off: false,
        data: StructureData::Extension,
    });
    room.structures.push(Structure {
        id: ObjId::from_u64(612),
        pos: Pos::new(11, 10).unwrap(),
        owner: None,
        hits: 1,
        hits_max: 300_000_000,
        store: Store::default(),
        off: false,
        data: StructureData::ConstructedWall,
    });
    room.structures.push(Structure {
        id: ObjId::from_u64(613),
        pos: Pos::new(17, 15).unwrap(),
        owner: Some(user),
        hits: 5000,
        hits_max: 5000,
        store: Store::with_resource_capacity(
            ResourceType::Energy,
            overtick_types::constants::LAB_ENERGY_CAPACITY,
        ),
        off: false,
        data: StructureData::Lab { cooldown_time: 0 },
    });
    room.deposits.push(overtick_types::Deposit {
        id: ObjId::from_u64(614),
        pos: Pos::new(18, 15).unwrap(),
        deposit_type: ResourceType::Mist,
        harvested: 1000,
        cooldown_time: 103,
        decay_time: 50_000,
    });
    world.insert_room(room);

    let src = r#"
    const lodash = require('lodash');
    module.exports.loop = function() {
      const r = Game.rooms['W0N0'];
      if (Game.time === 100) {
        const c = Game.creeps['miner'];
        const sp = Game.spawns['Spawn100'];
        const lab = Game.getObjectById('000000000000000000000265');
        const dep = r.find(FIND_DEPOSITS)[0];

        // 1. Creep.body + Store Proxy
        const bodyOk = c.body[0].type === WORK && c.body[0].boost === 'UO'
          && c.getActiveBodyparts(WORK) === 1;
        const storeOk = c.store[RESOURCE_ENERGY] === 10
          && c.store[RESOURCE_HYDROGEN] === 0
          && c.store.getUsedCapacity() === 10
          && c.store.getFreeCapacity(RESOURCE_ENERGY) === 40
          && sp.store.getUsedCapacity() === null
          && sp.store.getUsedCapacity(RESOURCE_ENERGY) === 300
          && lab.store.getFreeCapacity(RESOURCE_UTRIUM) === 3000;

        // 2. Live Memory accessors
        c.memory.role = 'miner';
        r.memory.tag = 'base';
        sp.memory.seq = 7;
        const memOk = Memory.creeps['miner'].role === 'miner'
          && Memory.rooms['W0N0'].tag === 'base'
          && Memory.spawns['Spawn100'].seq === 7;

        // 3. lodash callable chain + require('lodash')
        const lodashOk = lodash === _
          && _([{ k: 'a', v: 2 }, { k: 'b', v: 9 }, { k: 'a', v: 3 }])
              .filter({ k: 'a' }).map('v').sum().value() === 5;

        // 4. Room.find parity (exclude spawning creeps, exclude neutral from hostile structures, object filter)
        const findOk = r.find(FIND_CREEPS).length === 1
          && Object.keys(Game.creeps).length === 2
          && r.find(FIND_HOSTILE_STRUCTURES).length === 1
          && r.find(FIND_STRUCTURES, { filter: { structureType: STRUCTURE_CONTAINER } }).length === 1;

        // 5. moveTo(x, y) around obstacle + visualizePathStyle + reusePath + serializePath/deserializePath
        const moveCode = c.moveTo(12, 10, { range: 0, visualizePathStyle: { stroke: '#fff' }, reusePath: 5 });
        const path = r.findPath(new RoomPosition(10, 10, 'W0N0'), new RoomPosition(12, 10, 'W0N0'));
        const avoidsWall = path.length > 0 && !path.some(s => s.x === 11 && s.y === 10)
          && !!c.memory._move && typeof c.memory._move.path === 'string';
        const rtPath = Room.deserializePath(Room.serializePath(path));
        const serOk = rtPath.length === path.length && rtPath[0].direction === path[0].direction;

        // 6. 8-sector getDirectionTo + PathFinder clamping + REACTIONS/BOOSTS/EVENT_* + Spawn placeholder + Deposit + Market + GCL/CPU
        const p0 = new RoomPosition(10, 10, 'W0N0');
        const dirOk = p0.getDirectionTo(12, 11) === BOTTOM_RIGHT && p0.getDirectionTo(13, 11) === RIGHT;
        PathFinder.use(true);
        const pf = PathFinder.search(p0, { pos: new RoomPosition(12, 10, 'W0N0'), range: 0 }, {
          plainCost: 1.9, swampCost: 999, heuristicWeight: 15, maxOps: 100
        });
        const pfClamped = PathFinder.search(p0, { pos: new RoomPosition(12, 10, 'W0N0'), range: 0 }, {
          maxOps: 0
        });
        const spCode = sp.spawnCreep([MOVE], 'instant1', { memory: { tag: 'new' } });
        const placeholderOk = spCode === OK && !!Game.creeps['instant1'] && Game.creeps['instant1'].spawning === true && Game.creeps['instant1'].memory.tag === 'new';
        const evLog = r.getEventLog();
        const miscOk = !pf.incomplete
          && pfClamped.incomplete && pfClamped.ops <= 1
          && OBSTACLE_OBJECT_TYPES.includes('creep')
          && OBSTACLE_OBJECT_TYPES.includes('source')
          && REACTIONS.H.O === 'OH' && REACTIONS.O.H === 'OH' && REACTION_TIME.OH === 20
          && BOOSTS.work.UO.harvest === 3 && BOOSTS.tough.XGHO2.damage === 0.3
          && EVENT_HARVEST === 5 && Array.isArray(evLog)
          && placeholderOk
          && Game.market.calcTransactionCost(1000, 'W0N0', 'W1N0') === 33
          && dep.cooldown === 3 && dep.lastCooldown === 4
          && Game.gcl.level === 1 && Game.gcl.progressTotal === 1000000
          && Game.cpu.bucket === 10000 && Room.Terrain === RoomTerrain;

        console.log([bodyOk, storeOk, memOk, lodashOk, findOk, moveCode === OK, avoidsWall, serOk, dirOk, miscOk].join('|'));
      } else {
        console.log('ext=' + Memory.externalFlag);
      }
    };
    "#;

    let mut bot = V8BotInstance::from_main_js(src, V8SandboxConfig::default()).unwrap();
    let r1 = bot.run_tick(&world, user).unwrap();
    assert_eq!(r1.outcome, V8TickOutcome::Ok, "logs: {:?}", r1.logs);
    assert_eq!(r1.logs, vec!["true|true|true|true|true|true|true|true|true|true"]);
    assert_eq!(r1.accepted_intents, 2);
    assert!(
        r1.visuals.get("W0N0").is_some_and(|v| v.contains(r#""t":"p""#)),
        "expected RoomVisual poly from visualizePathStyle: {:?}",
        r1.visuals
    );

    // Simulate external POST /api/user/memory update between ticks
    world.time = 101;
    let snap2 = overtick_engine::WorldSnapshot::for_user_with_memory(
        &world,
        user,
        br#"{"creeps":{},"externalFlag":42}"#,
    );
    let r2 = bot.run_snapshot(&snap2).unwrap();
    assert_eq!(r2.outcome, V8TickOutcome::Ok, "logs: {:?}", r2.logs);
    assert_eq!(r2.logs, vec!["ext=42"]);
}

#[test]
fn js_bot_loads_binary_wasm_module_via_require() {
    use overtick_runtime_v8::JsModule;

    let user = UserId(1);
    let mut world = World::new(1);
    world.register_user(user, "wasm_js");
    world.insert_room(make_colony_room("W0N0".parse().unwrap(), 100, user));

    let mut bundle = BTreeMap::new();
    bundle.insert(
        "main".to_owned(),
        JsModule::Text(
            r#"
            const wasmBytes = require('adder');
            const mod = new WebAssembly.Module(wasmBytes);
            const inst = new WebAssembly.Instance(mod);
            module.exports.loop = function() {
              console.log('wasm=' + inst.exports.add(19, 23) + '|len=' + wasmBytes.byteLength);
            };
            "#
            .to_owned(),
        ),
    );
    bundle.insert(
        "adder".to_owned(),
        JsModule::Binary {
            binary: "AGFzbQEAAAABBwFgAn9/AX8DAgEABwcBA2FkZAAACgkBBwAgACABags=".to_owned(),
        },
    );

    let mut bot = V8BotInstance::new_bundle(&bundle, V8SandboxConfig::default()).unwrap();
    let res = bot.run_tick(&world, user).unwrap();
    assert_eq!(res.outcome, V8TickOutcome::Ok, "logs: {:?}", res.logs);
    assert_eq!(res.logs, vec!["wasm=42|len=41"]);
}
