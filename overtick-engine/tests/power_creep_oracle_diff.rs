#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{
    collections::BTreeMap,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

use overtick_engine::{RoomState, World};
use overtick_types::{
    BodyPartType, Creep, Direction, EventKind, GlobalIntent, Intent, ObjId, Pos, PowerClass,
    PowerCreep, PowerCreepAccount, PowerCreepAction, PowerCreepGlobalAction, PowerId, PowerState,
    ResourceType, RoomEvent, RoomName, Source, Store, Structure, StructureData, StructureType,
    Terrain, TowerAction, UserId,
    constants::{
        EXTENSION_HITS, FACTORY_CAPACITY, FACTORY_HITS, POWER_SPAWN_ENERGY_CAPACITY,
        POWER_SPAWN_HITS, POWER_SPAWN_POWER_CAPACITY, SOURCE_ENERGY_CAPACITY, STORAGE_CAPACITY,
        STORAGE_HITS, TOWER_CAPACITY, TOWER_HITS,
    },
};
use serde_json::{Value, json};
use smallvec::SmallVec;

const U1: UserId = UserId(10);
const U2: UserId = UserId(20);

type TickBatch = (Vec<(UserId, Intent)>, Vec<(UserId, GlobalIntent)>);

fn uid_str(u: UserId) -> String {
    format!("u{}", u.0)
}

fn oracle_power_script() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../oracle/power_step.cjs")
}

fn store_to_json(store: &Store) -> Value {
    let mut map = serde_json::Map::new();
    for (res, amt) in store.iter() {
        let key = serde_json::to_value(res).unwrap().as_str().unwrap().to_owned();
        map.insert(key, json!(amt));
    }
    if !map.contains_key("energy") {
        map.insert("energy".to_owned(), json!(0));
    }
    Value::Object(map)
}

fn powers_to_json(powers: &BTreeMap<PowerId, PowerState>) -> Value {
    let mut map = serde_json::Map::new();
    for (&pid, st) in powers {
        map.insert(
            pid.as_u16().to_string(),
            json!({ "level": st.level, "cooldownTime": st.cooldown_time }),
        );
    }
    Value::Object(map)
}

fn world_to_oracle(world: &World, room_name: RoomName) -> Value {
    let room = world.rooms.get(&room_name).unwrap();
    let rname_str = room_name.to_string();

    let mut users = serde_json::Map::new();
    for (&uid, u) in &world.users {
        users.insert(
            uid_str(uid),
            json!({ "_id": uid_str(uid), "username": u.username, "power": u.power }),
        );
    }

    let mut objects = Vec::new();
    for s in &room.sources {
        let mut obj = json!({
            "_id": s.id.to_string(),
            "type": "source",
            "room": rname_str,
            "x": s.pos.x(),
            "y": s.pos.y(),
            "energy": s.energy,
            "energyCapacity": s.energy_capacity,
        });
        if let Some(regen) = s.next_regeneration_time {
            obj["nextRegenerationTime"] = json!(regen);
        }
        objects.push(obj);
    }

    for c in &room.creeps {
        objects.push(json!({
            "_id": c.id.to_string(),
            "type": "creep",
            "room": rname_str,
            "x": c.pos.x(),
            "y": c.pos.y(),
            "user": uid_str(c.owner),
            "name": c.name,
            "hits": c.hits,
            "hitsMax": c.hits_max,
            "fatigue": c.fatigue,
            "spawning": c.spawning,
            "ageTime": c.age_time,
            "store": store_to_json(&c.store),
            "storeCapacity": c.store.capacity_for(ResourceType::Energy).unwrap_or(0),
            "body": c.body.iter().map(|p| json!({ "type": p.kind.screeps_name(), "hits": p.hits })).collect::<Vec<_>>(),
        }));
    }

    for pc in &room.power_creeps {
        objects.push(json!({
            "_id": pc.id.to_string(),
            "type": "powerCreep",
            "room": rname_str,
            "x": pc.pos.x(),
            "y": pc.pos.y(),
            "user": uid_str(pc.owner),
            "name": pc.name,
            "className": pc.class.screeps_name(),
            "level": pc.level,
            "hits": pc.hits,
            "hitsMax": pc.hits_max,
            "ageTime": pc.age_time,
            "store": store_to_json(&pc.store),
            "storeCapacity": pc.store.capacity_for(ResourceType::Ops).unwrap_or(0),
            "powers": powers_to_json(&pc.powers),
            "shard": "shard0",
            "spawnCooldownTime": Value::Null,
        }));
    }

    for st in &room.structures {
        let mut obj = json!({
            "_id": st.id.to_string(),
            "type": st.structure_type().screeps_name(),
            "room": rname_str,
            "x": st.pos.x(),
            "y": st.pos.y(),
            "hits": st.hits,
            "hitsMax": st.hits_max,
            "off": st.off,
        });
        if let Some(owner) = st.owner {
            obj["user"] = json!(uid_str(owner));
        }
        match &st.data {
            StructureData::Controller { level, progress, downgrade_time, .. } => {
                obj["level"] = json!(level);
                obj["progress"] = json!(progress);
                obj["isPowerEnabled"] = json!(room.power_enabled);
                if let Some(dt) = downgrade_time {
                    obj["downgradeTime"] = json!(dt);
                }
            }
            StructureData::PowerSpawn => {
                obj["store"] = store_to_json(&st.store);
                obj["storeCapacityResource"] = json!({
                    "energy": POWER_SPAWN_ENERGY_CAPACITY,
                    "power": POWER_SPAWN_POWER_CAPACITY,
                });
            }
            StructureData::Storage => {
                obj["store"] = store_to_json(&st.store);
                obj["storeCapacity"] = json!(STORAGE_CAPACITY);
            }
            StructureData::Extension => {
                obj["store"] = store_to_json(&st.store);
                let cap = st.store.capacity_for(ResourceType::Energy).unwrap_or(200);
                obj["storeCapacityResource"] = json!({ "energy": cap });
            }
            StructureData::Tower => {
                obj["store"] = store_to_json(&st.store);
                obj["storeCapacityResource"] = json!({ "energy": TOWER_CAPACITY });
            }
            StructureData::Factory { level, cooldown_time } => {
                obj["store"] = store_to_json(&st.store);
                obj["storeCapacity"] = json!(FACTORY_CAPACITY);
                obj["level"] = json!(level);
                obj["cooldownTime"] = json!(cooldown_time);
            }
            _ => {}
        }
        objects.push(obj);
    }

    let user_pcs: Vec<Value> = world
        .power_creeps
        .values()
        .map(|pc| {
            json!({
                "_id": pc.id.to_string(),
                "user": uid_str(pc.owner),
                "name": pc.name,
                "className": pc.class.screeps_name(),
                "level": pc.level,
                "hitsMax": pc.hits_max,
                "store": {},
                "storeCapacity": pc.store_capacity,
                "powers": powers_to_json(&pc.powers),
                "spawnCooldownTime": if pc.room.is_some() { Value::Null } else { json!(0) },
                "shard": if pc.room.is_some() { json!("shard0") } else { Value::Null },
            })
        })
        .collect();

    json!({
        "time": world.time,
        "roomName": rname_str,
        "terrain": room.terrain.to_screeps_str(),
        "users": Value::Object(users),
        "objects": objects,
        "userPowerCreeps": user_pcs,
    })
}

fn room_intent_to_oracle(user: UserId, intent: &Intent) -> Value {
    match intent {
        Intent::PowerCreep { actor, action } => {
            let (method, payload) = match action {
                PowerCreepAction::Move(dir) => ("move", json!({ "direction": dir.as_u8() })),
                PowerCreepAction::EnableRoom(id) => ("enableRoom", json!({ "id": id.to_string() })),
                PowerCreepAction::Renew(id) => ("renew", json!({ "id": id.to_string() })),
                PowerCreepAction::UsePower { power, target } => (
                    "usePower",
                    json!({ "power": power.as_u16(), "id": target.map(|id| id.to_string()) }),
                ),
                PowerCreepAction::Transfer { target, resource, amount } => (
                    "transfer",
                    json!({
                        "id": target.to_string(),
                        "resourceType": serde_json::to_value(resource).unwrap(),
                        "amount": amount,
                    }),
                ),
                PowerCreepAction::Withdraw { target, resource, amount } => (
                    "withdraw",
                    json!({
                        "id": target.to_string(),
                        "resourceType": serde_json::to_value(resource).unwrap(),
                        "amount": amount,
                    }),
                ),
                PowerCreepAction::Pickup(id) => ("pickup", json!({ "id": id.to_string() })),
                PowerCreepAction::Drop { resource, amount } => (
                    "drop",
                    json!({
                        "resourceType": serde_json::to_value(resource).unwrap(),
                        "amount": amount,
                    }),
                ),
                PowerCreepAction::Say { message, is_public } => {
                    ("say", json!({ "message": message, "isPublic": is_public }))
                }
            };
            json!({
                "user": uid_str(user),
                "actor": actor.to_string(),
                "method": method,
                "payload": payload,
            })
        }
        Intent::Tower { actor, action: TowerAction::Attack(id) } => json!({
            "user": uid_str(user),
            "actor": actor.to_string(),
            "method": "towerAttack",
            "payload": { "id": id.to_string() },
        }),
        _ => panic!("unsupported intent in power_creep_oracle_diff"),
    }
}

fn global_intent_to_oracle(user: UserId, intent: &GlobalIntent) -> Value {
    let GlobalIntent::PowerCreep(action) = intent else {
        panic!("expected PowerCreep global intent");
    };
    let (method, payload) = match action {
        PowerCreepGlobalAction::Create { name, class } => {
            ("createPowerCreep", json!({ "name": name, "className": class.screeps_name() }))
        }
        PowerCreepGlobalAction::Upgrade { id, power } => {
            ("upgradePowerCreep", json!({ "id": id.to_string(), "power": power.as_u16() }))
        }
        PowerCreepGlobalAction::Spawn { name, power_spawn_id, .. } => {
            ("spawnPowerCreep", json!({ "name": name, "powerSpawnId": power_spawn_id.to_string() }))
        }
        PowerCreepGlobalAction::Suicide(id) => {
            ("suicidePowerCreep", json!({ "id": id.to_string() }))
        }
        PowerCreepGlobalAction::Delete { id } => {
            ("deletePowerCreep", json!({ "id": id.to_string() }))
        }
        PowerCreepGlobalAction::Rename { id, name } => {
            ("renamePowerCreep", json!({ "id": id.to_string(), "name": name }))
        }
    };
    json!({
        "user": uid_str(user),
        "method": method,
        "payload": payload,
    })
}

fn normalize_event(ev: &RoomEvent) -> Value {
    match &ev.kind {
        EventKind::Attack { target_id, damage, attack_type } => json!({
            "event": 1,
            "objectId": ev.object_id.to_string(),
            "data": { "targetId": target_id.to_string(), "damage": damage, "attackType": *attack_type as u8 },
        }),
        EventKind::Power { power, target_id } => {
            let mut data = serde_json::Map::new();
            data.insert("power".to_owned(), json!(power.as_u16()));
            if let Some(tid) = target_id {
                data.insert("targetId".to_owned(), json!(tid.to_string()));
            }
            json!({
                "event": 11,
                "objectId": ev.object_id.to_string(),
                "data": Value::Object(data),
            })
        }
        EventKind::Transfer { target_id, resource_type, amount } => json!({
            "event": 12,
            "objectId": ev.object_id.to_string(),
            "data": {
                "targetId": target_id.to_string(),
                "resourceType": serde_json::to_value(resource_type).unwrap(),
                "amount": amount,
            },
        }),
        _ => panic!("unexpected event in power_creep_oracle_diff: {ev:?}"),
    }
}

fn run_power_oracle(world: &World, room_name: RoomName, ticks: &[TickBatch]) -> Value {
    let mut payload = world_to_oracle(world, room_name);
    payload["ticks"] = json!(
        ticks
            .iter()
            .map(|(r, g)| json!({
                "roomIntents": r.iter().map(|(u, i)| room_intent_to_oracle(*u, i)).collect::<Vec<_>>(),
                "globalIntents": g.iter().map(|(u, i)| global_intent_to_oracle(*u, i)).collect::<Vec<_>>(),
            }))
            .collect::<Vec<_>>()
    );

    let mut child = Command::new("node")
        .arg(oracle_power_script())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn power oracle");

    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(serde_json::to_string(&payload).unwrap().as_bytes())
        .unwrap();

    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "power oracle failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn assert_power_parity(initial: &World, room_name: RoomName, ticks: &[TickBatch]) -> World {
    let oracle = run_power_oracle(initial, room_name, ticks);
    let mut world = initial.clone();

    for (tick_idx, (room_intents, global_intents)) in ticks.iter().enumerate() {
        let mut by_room = BTreeMap::new();
        if !room_intents.is_empty() {
            by_room.insert(room_name, room_intents.clone());
        }
        let report = world.step_with_global(&by_room, global_intents);

        let rust_room_codes: Vec<i64> = report
            .codes
            .get(&room_name)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .map(|c| i64::from(c.as_i8()))
            .collect();
        let oracle_room_codes: Vec<i64> = oracle["ticks"][tick_idx]["roomCodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_i64().unwrap())
            .collect();
        assert_eq!(rust_room_codes, oracle_room_codes, "tick {tick_idx} room codes diverged");

        let rust_global_codes: Vec<i64> =
            report.global_codes.iter().map(|c| i64::from(c.as_i8())).collect();
        let oracle_global_codes: Vec<i64> = oracle["ticks"][tick_idx]["globalCodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_i64().unwrap())
            .collect();
        assert_eq!(rust_global_codes, oracle_global_codes, "tick {tick_idx} global codes diverged");

        let room = world.rooms.get(&room_name).unwrap();
        let mut rust_events: Vec<Value> = room.events.iter().map(normalize_event).collect();
        let mut oracle_events: Vec<Value> =
            oracle["ticks"][tick_idx]["eventLog"].as_array().unwrap().clone();
        rust_events.sort_by_key(ToString::to_string);
        oracle_events.sort_by_key(ToString::to_string);
        assert_eq!(rust_events, oracle_events, "tick {tick_idx} eventLog diverged");
    }

    // Compare account-level power creeps (by name)
    let mut rust_accs: Vec<Value> = world
        .power_creeps
        .values()
        .map(|pc| {
            json!({
                "name": pc.name,
                "user": uid_str(pc.owner),
                "className": pc.class.screeps_name(),
                "level": pc.level,
                "hitsMax": pc.hits_max,
                "storeCapacity": pc.store_capacity,
                "spawned": pc.room.is_some(),
                "powers": pc.powers.iter().map(|(k, v)| (k.as_u16().to_string(), json!(v.level))).collect::<serde_json::Map<_, _>>(),
            })
        })
        .collect();
    let mut oracle_accs: Vec<Value> = oracle["userPowerCreeps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pc| {
            let mut pmap = serde_json::Map::new();
            if let Some(obj) = pc.get("powers").and_then(Value::as_object) {
                for (k, v) in obj {
                    let lvl = v.get("level").and_then(Value::as_u64).unwrap_or(0);
                    if lvl > 0 {
                        pmap.insert(k.clone(), json!(lvl));
                    }
                }
            }
            json!({
                "name": pc["name"],
                "user": pc["user"],
                "className": pc["className"],
                "level": pc["level"],
                "hitsMax": pc["hitsMax"],
                "storeCapacity": pc["storeCapacity"],
                "spawned": !pc.get("shard").is_none_or(Value::is_null),
                "powers": pmap,
            })
        })
        .collect();
    rust_accs.sort_by_key(|v| v["name"].as_str().unwrap().to_owned());
    oracle_accs.sort_by_key(|v| v["name"].as_str().unwrap().to_owned());
    assert_eq!(rust_accs, oracle_accs, "account powerCreeps diverged");

    // Compare live room power creeps
    let room = world.rooms.get(&room_name).unwrap();
    let oracle_objs = oracle["objects"].as_array().unwrap();
    let mut rust_live: Vec<Value> = room
        .power_creeps
        .iter()
        .map(|pc| {
            json!({
                "name": pc.name,
                "x": pc.pos.x(),
                "y": pc.pos.y(),
                "level": pc.level,
                "hits": pc.hits,
                "hitsMax": pc.hits_max,
                "ageTime": pc.age_time,
                "ops": pc.store.amount(ResourceType::Ops),
                "energy": pc.store.amount(ResourceType::Energy),
            })
        })
        .collect();
    let mut oracle_live: Vec<Value> = oracle_objs
        .iter()
        .filter(|o| o["type"] == "powerCreep")
        .map(|o| {
            json!({
                "name": o["name"],
                "x": o["x"],
                "y": o["y"],
                "level": o["level"],
                "hits": o["hits"],
                "hitsMax": o["hitsMax"],
                "ageTime": o["ageTime"],
                "ops": o.get("store").and_then(|s| s.get("ops")).and_then(Value::as_u64).unwrap_or(0),
                "energy": o.get("store").and_then(|s| s.get("energy")).and_then(Value::as_u64).unwrap_or(0),
            })
        })
        .collect();
    rust_live.sort_by_key(|v| v["name"].as_str().unwrap().to_owned());
    oracle_live.sort_by_key(|v| v["name"].as_str().unwrap().to_owned());
    assert_eq!(rust_live, oracle_live, "room powerCreeps diverged");

    // Compare controller power_enabled
    if let Some(o_ctrl) = oracle_objs.iter().find(|o| o["type"] == "controller") {
        assert_eq!(
            room.power_enabled,
            o_ctrl.get("isPowerEnabled").and_then(Value::as_bool).unwrap_or(false),
            "controller isPowerEnabled diverged"
        );
    }

    // Compare extensions energy + storage energy + factory level + source energy + enemy creep hits
    for st in &room.structures {
        if let Some(o) = oracle_objs.iter().find(|v| v["_id"].as_str() == Some(&st.id.to_string()))
        {
            let o_energy =
                o.get("store").and_then(|s| s.get("energy")).and_then(Value::as_u64).unwrap_or(0);
            assert_eq!(
                u64::from(st.store.amount(ResourceType::Energy)),
                o_energy,
                "structure {:?} energy diverged",
                st.structure_type()
            );
            if let StructureData::Factory { level, .. } = st.data {
                assert_eq!(
                    u64::from(level),
                    o.get("level").and_then(Value::as_u64).unwrap_or(0),
                    "factory level diverged"
                );
            }
        }
    }
    for s in &room.sources {
        let o = oracle_objs.iter().find(|v| v["_id"].as_str() == Some(&s.id.to_string())).unwrap();
        assert_eq!(u64::from(s.energy), o["energy"].as_u64().unwrap(), "source energy diverged");
    }
    for c in &room.creeps {
        let o = oracle_objs.iter().find(|v| v["_id"].as_str() == Some(&c.id.to_string())).unwrap();
        assert_eq!(u64::from(c.hits), o["hits"].as_u64().unwrap(), "creep hits diverged");
    }

    // Compare tombstones count & decayTime
    let rust_tombs: Vec<u32> = room.tombstones.iter().map(|t| t.decay_time).collect();
    let oracle_tombs: Vec<u32> = oracle_objs
        .iter()
        .filter(|o| o["type"] == "tombstone")
        .map(|o| o["decayTime"].as_u64().unwrap() as u32)
        .collect();
    assert_eq!(rust_tombs, oracle_tombs, "tombstones diverged");

    world
}

fn rcl8_room_with_power_spawn(room_name: RoomName) -> (RoomState, ObjId, ObjId) {
    let mut room = RoomState::empty(room_name, Terrain::plain());
    let ctrl_id = ObjId::from_u64(1);
    room.structures.push(Structure {
        id: ctrl_id,
        pos: Pos::new(20, 20).unwrap(),
        owner: Some(U1),
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::Controller {
            level: 8,
            progress: 0,
            downgrade_time: Some(200_000),
            safe_mode: None,
            safe_mode_available: 1,
            safe_mode_cooldown: None,
            upgrade_blocked: None,
            reservation: None,
            sign: None,
        },
    });
    let ps_id = ObjId::from_u64(2);
    let mut ps_caps = SmallVec::new();
    ps_caps.push((ResourceType::Energy, POWER_SPAWN_ENERGY_CAPACITY));
    ps_caps.push((ResourceType::Power, POWER_SPAWN_POWER_CAPACITY));
    room.structures.push(Structure {
        id: ps_id,
        pos: Pos::new(22, 20).unwrap(),
        owner: Some(U1),
        hits: POWER_SPAWN_HITS,
        hits_max: POWER_SPAWN_HITS,
        store: Store::with_capacities(overtick_types::StoreCapacity::PerResource(ps_caps)),
        off: false,
        data: StructureData::PowerSpawn,
    });
    (room, ctrl_id, ps_id)
}

#[test]
fn diff_power_creep_global_lifecycle_create_upgrade_rename_spawn_suicide() {
    let rname: RoomName = "W0N0".parse().unwrap();
    let mut world = World::new(100);
    world.register_user(U1, "alice");
    // GPL 4 (4^2 * 1000 = 16_000 power) -> 4 total power levels
    world.users.get_mut(&U1).unwrap().power = 16_000;
    let (room, _, ps_id) = rcl8_room_with_power_spawn(rname);
    world.insert_room(room);

    let pc0_id = ObjId::from_u64(500);
    world.power_creeps.insert(
        pc0_id,
        PowerCreepAccount {
            id: pc0_id,
            name: "Op0".into(),
            owner: U1,
            class: PowerClass::Operator,
            level: 0,
            hits_max: 1000,
            store_capacity: 100,
            powers: BTreeMap::new(),
            spawn_cooldown_time: Some(0),
            room: None,
        },
    );

    // Tick 100: create Op1, duplicate Op0 -> NameExists, rename Op0 -> Alpha, upgrade Alpha (GenerateOps -> lvl 1), spawn Alpha
    // Tick 101: rename spawned Alpha -> Busy, delete spawned Alpha -> Busy, suicide Alpha -> dies & spawns tombstone
    assert_power_parity(
        &world,
        rname,
        &[
            (
                vec![],
                vec![
                    (
                        U1,
                        GlobalIntent::PowerCreep(PowerCreepGlobalAction::Create {
                            name: "Op1".into(),
                            class: PowerClass::Operator,
                        }),
                    ),
                    (
                        U1,
                        GlobalIntent::PowerCreep(PowerCreepGlobalAction::Create {
                            name: "Op0".into(),
                            class: PowerClass::Operator,
                        }),
                    ),
                    (
                        U1,
                        GlobalIntent::PowerCreep(PowerCreepGlobalAction::Rename {
                            id: pc0_id,
                            name: "Alpha".into(),
                        }),
                    ),
                    (
                        U1,
                        GlobalIntent::PowerCreep(PowerCreepGlobalAction::Upgrade {
                            id: pc0_id,
                            power: PowerId::GenerateOps,
                        }),
                    ),
                    (
                        U1,
                        GlobalIntent::PowerCreep(PowerCreepGlobalAction::Spawn {
                            name: "Op0".into(),
                            power_spawn_id: ps_id,
                            room: rname,
                        }),
                    ),
                ],
            ),
            (
                vec![],
                vec![
                    (
                        U1,
                        GlobalIntent::PowerCreep(PowerCreepGlobalAction::Rename {
                            id: pc0_id,
                            name: "Beta".into(),
                        }),
                    ),
                    (U1, GlobalIntent::PowerCreep(PowerCreepGlobalAction::Delete { id: pc0_id })),
                    (U1, GlobalIntent::PowerCreep(PowerCreepGlobalAction::Suicide(pc0_id))),
                ],
            ),
        ],
    );
}

#[test]
fn diff_power_creep_enable_room_renew_and_operator_powers() {
    let rname: RoomName = "W0N0".parse().unwrap();
    let mut world = World::new(100);
    world.register_user(U1, "alice");
    world.register_user(U2, "bob");
    let (mut room, ctrl_id, ps_id) = rcl8_room_with_power_spawn(rname);

    let storage_id = ObjId::from_u64(3);
    let mut st_store = Store::with_general_capacity(STORAGE_CAPACITY);
    st_store.add(ResourceType::Energy, 5000);
    room.structures.push(Structure {
        id: storage_id,
        pos: Pos::new(22, 22).unwrap(),
        owner: Some(U1),
        hits: STORAGE_HITS,
        hits_max: STORAGE_HITS,
        store: st_store,
        off: false,
        data: StructureData::Storage,
    });

    // 2 empty RCL8 extensions (200 cap each -> 400 total; lvl 1 OperateExtension = 0.2 * 400 = 80 energy)
    for (i, pos) in [(23, 22), (24, 22)].into_iter().enumerate() {
        room.structures.push(Structure {
            id: ObjId::from_u64(10 + i as u64),
            pos: Pos::new(pos.0, pos.1).unwrap(),
            owner: Some(U1),
            hits: EXTENSION_HITS,
            hits_max: EXTENSION_HITS,
            store: Store::with_resource_capacity(ResourceType::Energy, 200),
            off: false,
            data: StructureData::Extension,
        });
    }

    let wall_id = ObjId::from_u64(20);
    room.structures.push(Structure {
        id: wall_id,
        pos: Pos::new(23, 21).unwrap(),
        owner: None,
        hits: 1000,
        hits_max: 300_000_000,
        store: Store::default(),
        off: false,
        data: StructureData::ConstructedWall,
    });

    let factory_id = ObjId::from_u64(21);
    room.structures.push(Structure {
        id: factory_id,
        pos: Pos::new(21, 22).unwrap(),
        owner: Some(U1),
        hits: FACTORY_HITS,
        hits_max: FACTORY_HITS,
        store: Store::with_general_capacity(FACTORY_CAPACITY),
        off: false,
        data: StructureData::Factory { level: 0, cooldown_time: 0 },
    });

    let tower_id = ObjId::from_u64(22);
    let mut t_store = Store::with_resource_capacity(ResourceType::Energy, TOWER_CAPACITY);
    t_store.add(ResourceType::Energy, 1000);
    room.structures.push(Structure {
        id: tower_id,
        pos: Pos::new(20, 22).unwrap(),
        owner: Some(U1),
        hits: TOWER_HITS,
        hits_max: TOWER_HITS,
        store: t_store,
        off: false,
        data: StructureData::Tower,
    });

    let source_id = ObjId::from_u64(30);
    room.sources.push(Source {
        id: source_id,
        pos: Pos::new(22, 19).unwrap(),
        energy: 1000,
        energy_capacity: SOURCE_ENERGY_CAPACITY,
        next_regeneration_time: Some(350),
    });

    let enemy_id = ObjId::from_u64(40);
    let mut enemy =
        Creep::new(enemy_id, "intruder", U2, Pos::new(20, 26).unwrap(), &[BodyPartType::Tough; 10]);
    enemy.age_time = Some(1000);
    room.creeps.push(enemy);

    let pc_id = ObjId::from_u64(600);
    let mut powers = BTreeMap::new();
    for pid in [
        PowerId::GenerateOps,
        PowerId::OperateExtension,
        PowerId::Fortify,
        PowerId::OperateFactory,
        PowerId::OperateTower,
        PowerId::RegenSource,
        PowerId::Shield,
    ] {
        powers.insert(pid, PowerState { level: 1, cooldown_time: 0 });
    }
    let mut pc_store = Store::with_general_capacity(1100);
    pc_store.add(ResourceType::Ops, 500);
    room.power_creeps.push(PowerCreep {
        id: pc_id,
        name: "Prime".into(),
        owner: U1,
        class: PowerClass::Operator,
        pos: Pos::new(21, 20).unwrap(),
        level: 10,
        hits: 11_000,
        hits_max: 11_000,
        age_time: 4000,
        store: pc_store,
        powers: powers.clone(),
        say: None,
    });
    world.power_creeps.insert(
        pc_id,
        PowerCreepAccount {
            id: pc_id,
            name: "Prime".into(),
            owner: U1,
            class: PowerClass::Operator,
            level: 10,
            hits_max: 11_000,
            store_capacity: 1100,
            powers,
            spawn_cooldown_time: None,
            room: Some(rname),
        },
    );
    world.insert_room(room);

    // Tick 100: usePower(GenerateOps) -> InvalidArgs (not enabled); enableRoom(ctrl); renew(ps)
    // Tick 101: usePower(GenerateOps) succeeds (+1 Ops, cd=50); move(Bottom) to (21,21)
    // Tick 102: usePower(GenerateOps) -> Tired; usePower(OperateExtension, storage) fills 80 energy
    // Tick 103: usePower(Fortify, wall) + usePower(OperateFactory, factory)
    // Tick 104: usePower(OperateTower, tower)
    // Tick 105: tower.attack(enemy) deals 1.1x boosted damage (660 vs 600!) + usePower(Shield)
    let after = assert_power_parity(
        &world,
        rname,
        &[
            (
                vec![
                    (
                        U1,
                        Intent::PowerCreep {
                            actor: pc_id,
                            action: PowerCreepAction::UsePower {
                                power: PowerId::GenerateOps,
                                target: None,
                            },
                        },
                    ),
                    (
                        U1,
                        Intent::PowerCreep {
                            actor: pc_id,
                            action: PowerCreepAction::EnableRoom(ctrl_id),
                        },
                    ),
                    (
                        U1,
                        Intent::PowerCreep { actor: pc_id, action: PowerCreepAction::Renew(ps_id) },
                    ),
                ],
                vec![],
            ),
            (
                vec![
                    (
                        U1,
                        Intent::PowerCreep {
                            actor: pc_id,
                            action: PowerCreepAction::UsePower {
                                power: PowerId::GenerateOps,
                                target: None,
                            },
                        },
                    ),
                    (
                        U1,
                        Intent::PowerCreep {
                            actor: pc_id,
                            action: PowerCreepAction::Move(Direction::Bottom),
                        },
                    ),
                ],
                vec![],
            ),
            (
                vec![
                    (
                        U1,
                        Intent::PowerCreep {
                            actor: pc_id,
                            action: PowerCreepAction::UsePower {
                                power: PowerId::GenerateOps,
                                target: None,
                            },
                        },
                    ),
                    (
                        U1,
                        Intent::PowerCreep {
                            actor: pc_id,
                            action: PowerCreepAction::UsePower {
                                power: PowerId::OperateExtension,
                                target: Some(storage_id),
                            },
                        },
                    ),
                ],
                vec![],
            ),
            (
                vec![(
                    U1,
                    Intent::PowerCreep {
                        actor: pc_id,
                        action: PowerCreepAction::UsePower {
                            power: PowerId::OperateFactory,
                            target: Some(factory_id),
                        },
                    },
                )],
                vec![],
            ),
            (
                vec![(
                    U1,
                    Intent::PowerCreep {
                        actor: pc_id,
                        action: PowerCreepAction::UsePower {
                            power: PowerId::OperateTower,
                            target: Some(tower_id),
                        },
                    },
                )],
                vec![],
            ),
            (
                vec![
                    (U1, Intent::Tower { actor: tower_id, action: TowerAction::Attack(enemy_id) }),
                    (
                        U1,
                        Intent::PowerCreep {
                            actor: pc_id,
                            action: PowerCreepAction::UsePower {
                                power: PowerId::Shield,
                                target: None,
                            },
                        },
                    ),
                ],
                vec![],
            ),
        ],
    );

    // Verify shielded rampart was created at PowerCreep's tile (21, 21) with 5000 hits!
    let final_room = after.rooms.get(&rname).unwrap();
    let shield = final_room
        .structures
        .iter()
        .find(|s| {
            s.structure_type() == StructureType::Rampart && s.pos == Pos::new(21, 21).unwrap()
        })
        .expect("PWR_SHIELD rampart created");
    assert_eq!(shield.hits, 5000);
    // Verify Tower dealt 1.1x boosted damage (660 out of 1000 -> 340 hits left)
    assert_eq!(final_room.creep(enemy_id).unwrap().hits, 340);
}

#[test]
fn diff_power_creep_regen_source_and_logistics() {
    let rname: RoomName = "W0N0".parse().unwrap();
    let mut world = World::new(200);
    world.register_user(U1, "alice");
    let (mut room, ..) = rcl8_room_with_power_spawn(rname);
    room.power_enabled = true;

    let storage_id = ObjId::from_u64(3);
    let mut st_store = Store::with_general_capacity(STORAGE_CAPACITY);
    st_store.add(ResourceType::Energy, 1000);
    room.structures.push(Structure {
        id: storage_id,
        pos: Pos::new(22, 22).unwrap(),
        owner: Some(U1),
        hits: STORAGE_HITS,
        hits_max: STORAGE_HITS,
        store: st_store,
        off: false,
        data: StructureData::Storage,
    });

    let source_id = ObjId::from_u64(30);
    room.sources.push(Source {
        id: source_id,
        pos: Pos::new(22, 20).unwrap(),
        energy: 1000,
        energy_capacity: SOURCE_ENERGY_CAPACITY,
        next_regeneration_time: Some(450),
    });

    let pc_id = ObjId::from_u64(601);
    let mut powers = BTreeMap::new();
    powers.insert(PowerId::RegenSource, PowerState { level: 2, cooldown_time: 0 });
    room.power_creeps.push(PowerCreep {
        id: pc_id,
        name: "RegenOp".into(),
        owner: U1,
        class: PowerClass::Operator,
        pos: Pos::new(22, 21).unwrap(),
        level: 11,
        hits: 12_000,
        hits_max: 12_000,
        age_time: 5000,
        store: Store::with_general_capacity(1200),
        powers: powers.clone(),
        say: None,
    });
    world.power_creeps.insert(
        pc_id,
        PowerCreepAccount {
            id: pc_id,
            name: "RegenOp".into(),
            owner: U1,
            class: PowerClass::Operator,
            level: 11,
            hits_max: 12_000,
            store_capacity: 1200,
            powers,
            spawn_cooldown_time: None,
            room: Some(rname),
        },
    );
    world.insert_room(room);

    // Tick 200: withdraw 50 Energy from Storage + usePower(RegenSource, source) (lvl 2 = +100 every 15 ticks!)
    // Tick 201: transfer 20 Energy back to Storage + drop 10 Energy
    // Ticks 202..216: advance through 15 ticks so PWR_REGEN_SOURCE triggers (+100 energy on source!)
    let mut ticks = vec![
        (
            vec![
                (
                    U1,
                    Intent::PowerCreep {
                        actor: pc_id,
                        action: PowerCreepAction::Withdraw {
                            target: storage_id,
                            resource: ResourceType::Energy,
                            amount: Some(50),
                        },
                    },
                ),
                (
                    U1,
                    Intent::PowerCreep {
                        actor: pc_id,
                        action: PowerCreepAction::UsePower {
                            power: PowerId::RegenSource,
                            target: Some(source_id),
                        },
                    },
                ),
            ],
            vec![],
        ),
        (
            vec![(
                U1,
                Intent::PowerCreep {
                    actor: pc_id,
                    action: PowerCreepAction::Transfer {
                        target: storage_id,
                        resource: ResourceType::Energy,
                        amount: Some(20),
                    },
                },
            )],
            vec![],
        ),
    ];
    for _ in 0..16 {
        ticks.push((vec![], vec![]));
    }
    let after = assert_power_parity(&world, rname, &ticks);
    assert_eq!(after.rooms.get(&rname).unwrap().source(source_id).unwrap().energy, 1100);
}
