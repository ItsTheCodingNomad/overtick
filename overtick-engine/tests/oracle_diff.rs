#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{
    collections::BTreeMap,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

use overtick_engine::{RoomState, World, processor::process_room};
use overtick_types::{
    BodyPartType, ConstructionSite, ControllerAction, Creep, CreepAction, Deposit,
    DestroyedObjectType, Direction, DroppedResource, Effect, EffectId, ErrorCode, EventKind,
    Intent, LabAction, Mineral, Nuke, ObjId, Pos, Reservation, ResourceType, RoomAction, RoomEvent,
    RoomName, Ruin, Source, SpawnAction, Store, Structure, StructureData, StructureType, Terrain,
    TileTerrain, Tombstone, TowerAction, UserId,
    constants::{
        CONTAINER_CAPACITY, CONTAINER_HITS, EXTRACTOR_HITS, FACTORY_CAPACITY, FACTORY_HITS,
        LAB_ENERGY_CAPACITY, LAB_HITS, LAB_MINERAL_CAPACITY, LINK_CAPACITY, LINK_HITS,
        NUKER_ENERGY_CAPACITY, NUKER_GHODIUM_CAPACITY, NUKER_HITS, POWER_BANK_HITS,
        POWER_SPAWN_ENERGY_CAPACITY, POWER_SPAWN_HITS, POWER_SPAWN_POWER_CAPACITY,
        SPAWN_ENERGY_CAPACITY, SPAWN_HITS, STORAGE_CAPACITY, STORAGE_HITS, TOWER_CAPACITY,
        TOWER_HITS,
    },
};
use simd_json::{OwnedValue as Value, StaticNode, json, owned::Object as Map, prelude::*};
use smallvec::SmallVec;

const U1: UserId = UserId(10);
const U2: UserId = UserId(20);

fn uid_str(u: UserId) -> String {
    if u == UserId::INVADER {
        "2".to_owned()
    } else if u == UserId::SOURCE_KEEPER {
        "3".to_owned()
    } else {
        format!("u{}", u.0)
    }
}

fn oracle_script() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../oracle/step.cjs")
}

fn canonical_json(v: &Value) -> String {
    match v {
        Value::Object(map) => {
            let mut entries: Vec<_> = map.iter().collect();
            entries.sort_by_key(|(a, _)| *a);
            let inner = entries
                .into_iter()
                .map(|(k, val)| format!("{}:{}", json!(k).encode(), canonical_json(val)))
                .collect::<Vec<_>>()
                .join(",");
            format!("{{{inner}}}")
        }
        Value::Array(arr) => {
            let inner = arr.iter().map(canonical_json).collect::<Vec<_>>().join(",");
            format!("[{inner}]")
        }
        other => other.encode(),
    }
}

fn store_to_json(store: &Store) -> Value {
    let mut map = Map::new();
    for (res, amt) in store.iter() {
        let key = simd_json::serde::to_owned_value(res).unwrap().as_str().unwrap().to_owned();
        map.insert(key, json!(amt));
    }
    if !map.contains_key("energy") {
        map.insert("energy".to_owned(), json!(0));
    }
    Value::from(map)
}

fn room_to_oracle_objects(room: &RoomState) -> Vec<Value> {
    let room_name = room.name.to_string();
    let mut objs = Vec::new();

    for s in &room.sources {
        let mut obj = json!({
            "_id": s.id.to_string(),
            "type": "source",
            "room": room_name,
            "x": s.pos.x(),
            "y": s.pos.y(),
            "energy": s.energy,
            "energyCapacity": s.energy_capacity,
        });
        if let Some(regen) = s.next_regeneration_time {
            obj.insert("nextRegenerationTime", regen).unwrap();
        }
        if let Some(effects) = room.effects.get(&s.id) {
            obj.insert(
                "effects",
                json!(
                    effects
                        .iter()
                        .map(|e| json!({ "effect": e.id.0, "power": e.id.0, "level": e.level, "endTime": e.end_time }))
                        .collect::<Vec<_>>()
                ),
            )
            .unwrap();
        }
        objs.push(obj);
    }

    for m in &room.minerals {
        let mut obj = json!({
            "_id": m.id.to_string(),
            "type": "mineral",
            "room": room_name,
            "x": m.pos.x(),
            "y": m.pos.y(),
            "mineralType": simd_json::serde::to_owned_value(m.mineral_type).unwrap(),
            "mineralAmount": m.amount,
            "density": m.density,
        });
        if let Some(regen) = m.next_regeneration_time {
            obj.insert("nextRegenerationTime", regen).unwrap();
        }
        if let Some(effects) = room.effects.get(&m.id) {
            obj.insert(
                "effects",
                json!(
                    effects
                        .iter()
                        .map(|e| json!({ "effect": e.id.0, "power": e.id.0, "level": e.level, "endTime": e.end_time }))
                        .collect::<Vec<_>>()
                ),
            )
            .unwrap();
        }
        objs.push(obj);
    }

    for d in &room.deposits {
        let mut obj = json!({
            "_id": d.id.to_string(),
            "type": "deposit",
            "room": room_name,
            "x": d.pos.x(),
            "y": d.pos.y(),
            "depositType": simd_json::serde::to_owned_value(d.deposit_type).unwrap(),
            "harvested": d.harvested,
        });
        if d.cooldown_time > 0 {
            obj.insert("cooldownTime", d.cooldown_time).unwrap();
        }
        if d.decay_time > 0 {
            obj.insert("decayTime", d.decay_time).unwrap();
        }
        objs.push(obj);
    }

    for st in &room.structures {
        let mut obj = json!({
            "_id": st.id.to_string(),
            "type": st.structure_type().screeps_name(),
            "room": room_name,
            "x": st.pos.x(),
            "y": st.pos.y(),
            "hits": st.hits,
            "hitsMax": st.hits_max,
            "off": st.off,
        });
        if let Some(owner) = st.owner {
            obj.insert("user", uid_str(owner)).unwrap();
        }
        match &st.data {
            StructureData::Spawn { name, spawning } => {
                obj.insert("name", name.as_str()).unwrap();
                obj.insert("store", store_to_json(&st.store)).unwrap();
                obj.insert("storeCapacityResource", json!({ "energy": SPAWN_ENERGY_CAPACITY }))
                    .unwrap();
                if let Some(sp) = spawning {
                    let mut sp_val = json!({
                        "name": sp.name,
                        "needTime": sp.need_time,
                        "spawnTime": sp.spawn_time,
                    });
                    if !sp.directions.is_empty() {
                        sp_val
                            .insert(
                                "directions",
                                sp.directions.iter().map(|d| d.as_u8()).collect::<Vec<_>>(),
                            )
                            .unwrap();
                    }
                    obj.insert("spawning", sp_val).unwrap();
                }
            }
            StructureData::Extension => {
                obj.insert("store", store_to_json(&st.store)).unwrap();
                let cap = match st.store.capacity_mode() {
                    overtick_types::StoreCapacity::PerResource(caps) => caps
                        .iter()
                        .find(|&&(r, _)| r == ResourceType::Energy)
                        .map_or(50, |&(_, c)| c),
                    _ => st.store.capacity_for(ResourceType::Energy).unwrap_or(0),
                };
                obj.insert("storeCapacityResource", json!({ "energy": cap })).unwrap();
            }
            StructureData::Road { next_decay_time } => {
                obj.insert("nextDecayTime", *next_decay_time).unwrap();
            }
            StructureData::Container { next_decay_time } => {
                obj.insert("store", store_to_json(&st.store)).unwrap();
                let cap = match st.store.capacity_mode() {
                    overtick_types::StoreCapacity::General(c) => *c,
                    _ => CONTAINER_CAPACITY,
                };
                obj.insert("storeCapacity", cap).unwrap();
                obj.insert("nextDecayTime", *next_decay_time).unwrap();
            }
            StructureData::Storage => {
                obj.insert("store", store_to_json(&st.store)).unwrap();
                let cap = match st.store.capacity_mode() {
                    overtick_types::StoreCapacity::General(c) => *c,
                    _ => STORAGE_CAPACITY,
                };
                obj.insert("storeCapacity", cap).unwrap();
            }
            StructureData::Terminal { .. } => {
                obj.insert("store", store_to_json(&st.store)).unwrap();
                obj.insert(
                    "storeCapacity",
                    st.store.capacity_for(ResourceType::Energy).unwrap_or(0),
                )
                .unwrap();
            }
            StructureData::Tower => {
                obj.insert("store", store_to_json(&st.store)).unwrap();
                obj.insert("storeCapacityResource", json!({ "energy": TOWER_CAPACITY })).unwrap();
            }
            StructureData::Link { cooldown } => {
                obj.insert("store", store_to_json(&st.store)).unwrap();
                obj.insert("storeCapacityResource", json!({ "energy": LINK_CAPACITY })).unwrap();
                obj.insert("cooldown", *cooldown).unwrap();
            }
            StructureData::Extractor { cooldown } => {
                obj.insert("cooldown", *cooldown).unwrap();
            }
            StructureData::Lab { cooldown_time } => {
                obj.insert("store", store_to_json(&st.store)).unwrap();
                let mut cap_res = Map::new();
                cap_res.insert("energy".to_owned(), json!(LAB_ENERGY_CAPACITY));
                let mineral = st.store.iter().find(|&(r, a)| r != ResourceType::Energy && a > 0);
                if let Some((m, _)) = mineral {
                    let key =
                        simd_json::serde::to_owned_value(m).unwrap().as_str().unwrap().to_owned();
                    cap_res.insert(key, json!(LAB_MINERAL_CAPACITY));
                } else {
                    obj.insert("storeCapacity", LAB_ENERGY_CAPACITY + LAB_MINERAL_CAPACITY)
                        .unwrap();
                }
                obj.insert("storeCapacityResource", Value::from(cap_res)).unwrap();
                obj.insert("cooldownTime", *cooldown_time).unwrap();
            }
            StructureData::PowerSpawn => {
                obj.insert("store", store_to_json(&st.store)).unwrap();
                obj.insert(
                    "storeCapacityResource",
                    json!({
                        "energy": POWER_SPAWN_ENERGY_CAPACITY,
                        "power": POWER_SPAWN_POWER_CAPACITY,
                    }),
                )
                .unwrap();
            }
            StructureData::Nuker { cooldown_time } => {
                obj.insert("store", store_to_json(&st.store)).unwrap();
                obj.insert(
                    "storeCapacityResource",
                    json!({
                        "energy": NUKER_ENERGY_CAPACITY,
                        "G": NUKER_GHODIUM_CAPACITY,
                    }),
                )
                .unwrap();
                obj.insert("cooldownTime", *cooldown_time).unwrap();
            }
            StructureData::Factory { level, cooldown_time } => {
                obj.insert("store", store_to_json(&st.store)).unwrap();
                obj.insert("storeCapacity", FACTORY_CAPACITY).unwrap();
                obj.insert("level", *level).unwrap();
                obj.insert("cooldownTime", *cooldown_time).unwrap();
            }
            StructureData::KeeperLair { next_spawn_time: Some(t) } => {
                obj.insert("nextSpawnTime", *t).unwrap();
            }
            StructureData::PowerBank { decay_time } => {
                obj.insert("store", store_to_json(&st.store)).unwrap();
                obj.insert("decayTime", *decay_time).unwrap();
            }
            StructureData::ConstructedWall { decay_time, newbie_wall } => {
                if let Some(dt) = decay_time {
                    obj.insert("decayTime", *dt).unwrap();
                }
                if *newbie_wall {
                    obj.insert("newbieWall", true).unwrap();
                }
            }
            StructureData::Portal { destination_room, destination_pos, decay_time, .. } => {
                obj.insert(
                    "destination",
                    json!({
                        "room": destination_room.to_string(),
                        "x": destination_pos.x(),
                        "y": destination_pos.y(),
                    }),
                )
                .unwrap();
                if let Some(dt) = decay_time {
                    obj.insert("decayTime", *dt).unwrap();
                }
            }
            StructureData::Rampart { is_public, next_decay_time } => {
                obj.insert("isPublic", *is_public).unwrap();
                obj.insert("nextDecayTime", *next_decay_time).unwrap();
            }
            StructureData::Controller {
                level,
                progress,
                downgrade_time,
                safe_mode,
                safe_mode_available,
                safe_mode_cooldown,
                upgrade_blocked,
                reservation,
                sign,
            } => {
                obj.insert("level", *level).unwrap();
                obj.insert("progress", *progress).unwrap();
                obj.insert("safeModeAvailable", *safe_mode_available).unwrap();
                if let Some(dt) = downgrade_time {
                    obj.insert("downgradeTime", *dt).unwrap();
                }
                if let Some(sm) = safe_mode {
                    obj.insert("safeMode", *sm).unwrap();
                }
                if let Some(smc) = safe_mode_cooldown {
                    obj.insert("safeModeCooldown", *smc).unwrap();
                }
                if let Some(ub) = upgrade_blocked {
                    obj.insert("upgradeBlocked", *ub).unwrap();
                }
                if let Some(res) = reservation {
                    obj.insert(
                        "reservation",
                        json!({ "user": uid_str(res.user), "endTime": res.end_time }),
                    )
                    .unwrap();
                }
                if let Some(sg) = sign {
                    obj.insert(
                        "sign",
                        json!({ "user": uid_str(sg.user), "text": sg.text, "time": sg.time }),
                    )
                    .unwrap();
                }
            }
            _ => {}
        }
        if let Some(effects) = room.effects.get(&st.id) {
            obj.insert(
                "effects",
                json!(
                    effects
                        .iter()
                        .map(|e| {
                            if e.id.0 >= 1000 {
                                json!({ "effect": e.id.0, "level": e.level, "endTime": e.end_time })
                            } else {
                                json!({ "power": e.id.0, "level": e.level, "endTime": e.end_time })
                            }
                        })
                        .collect::<Vec<_>>()
                ),
            )
            .unwrap();
        }
        objs.push(obj);
    }

    for c in &room.creeps {
        let body: Vec<Value> = c
            .body
            .iter()
            .map(|p| match p.boost {
                Some(b) => json!({ "type": p.kind.screeps_name(), "hits": p.hits, "boost": simd_json::serde::to_owned_value(b).unwrap() }),
                None => json!({ "type": p.kind.screeps_name(), "hits": p.hits }),
            })
            .collect();
        let mut obj = json!({
            "_id": c.id.to_string(),
            "type": "creep",
            "room": room_name,
            "x": c.pos.x(),
            "y": c.pos.y(),
            "user": uid_str(c.owner),
            "name": c.name,
            "hits": c.hits,
            "hitsMax": c.hits_max,
            "fatigue": c.fatigue,
            "spawning": c.spawning,
            "store": store_to_json(&c.store),
            "storeCapacity": c.store.capacity_for(ResourceType::Energy).unwrap_or(0),
            "body": body,
        });
        if let Some(age) = c.age_time {
            obj.insert("ageTime", age).unwrap();
        }
        if let Some(u) = c.user_summoned {
            obj.insert("userSummoned", uid_str(u)).unwrap();
        }
        objs.push(obj);
    }

    for site in &room.sites {
        let mut obj = json!({
            "_id": site.id.to_string(),
            "type": "constructionSite",
            "room": room_name,
            "x": site.pos.x(),
            "y": site.pos.y(),
            "user": uid_str(site.owner),
            "structureType": site.structure_type.screeps_name(),
            "progress": site.progress,
            "progressTotal": site.progress_total,
        });
        if let Some(ref name) = site.name {
            obj.insert("name", name.as_str()).unwrap();
        }
        objs.push(obj);
    }

    for n in &room.nukes {
        objs.push(json!({
            "_id": n.id.to_string(),
            "type": "nuke",
            "room": room_name,
            "x": n.pos.x(),
            "y": n.pos.y(),
            "launchRoomName": n.launch_room.to_string(),
            "landTime": n.land_time,
        }));
    }

    for tomb in &room.tombstones {
        objs.push(json!({
            "_id": tomb.id.to_string(),
            "type": "tombstone",
            "room": room_name,
            "x": tomb.pos.x(),
            "y": tomb.pos.y(),
            "user": uid_str(tomb.creep_owner),
            "creepId": tomb.creep_id.to_string(),
            "creepName": tomb.creep_name,
            "creepBody": tomb.creep_body.iter().map(|p| p.screeps_name()).collect::<Vec<_>>(),
            "creepTicksToLive": tomb.creep_ticks_to_live,
            "deathTime": tomb.death_time,
            "decayTime": tomb.decay_time,
            "store": store_to_json(&tomb.store),
        }));
    }

    for ruin in &room.ruins {
        let mut s = json!({
            "id": ruin.structure_id.to_string(),
            "type": ruin.structure_type.screeps_name(),
            "hits": 0,
            "hitsMax": 0,
        });
        if let Some(owner) = ruin.structure_owner {
            s.insert("user", uid_str(owner)).unwrap();
        }
        let mut obj = json!({
            "_id": ruin.id.to_string(),
            "type": "ruin",
            "room": room_name,
            "x": ruin.pos.x(),
            "y": ruin.pos.y(),
            "structure": s,
            "destroyTime": ruin.destroy_time,
            "decayTime": ruin.decay_time,
            "store": store_to_json(&ruin.store),
        });
        if let Some(owner) = ruin.structure_owner {
            obj.insert("user", uid_str(owner)).unwrap();
        }
        objs.push(obj);
    }

    for r in &room.resources {
        let key =
            simd_json::serde::to_owned_value(r.resource_type).unwrap().as_str().unwrap().to_owned();
        let mut obj = json!({
            "_id": r.id.to_string(),
            "type": "energy",
            "room": room_name,
            "x": r.pos.x(),
            "y": r.pos.y(),
            "resourceType": key,
        });
        obj.insert(key, r.amount).unwrap();
        objs.push(obj);
    }

    objs
}

fn intent_to_oracle(user: UserId, intent: &Intent) -> Value {
    match intent {
        Intent::Creep { actor, action } => {
            let (method, payload) = match action {
                CreepAction::Move(dir) => ("move", json!({ "direction": dir.as_u8() })),
                CreepAction::MoveToCreep(id) => ("moveToCreep", json!({ "id": id.to_string() })),
                CreepAction::Pull(id) => ("pull", json!({ "id": id.to_string() })),
                CreepAction::Harvest(id) => ("harvest", json!({ "id": id.to_string() })),
                CreepAction::Attack(id) => ("attack", json!({ "id": id.to_string() })),
                CreepAction::RangedAttack(id) => ("rangedAttack", json!({ "id": id.to_string() })),
                CreepAction::RangedMassAttack => ("rangedMassAttack", json!({})),
                CreepAction::Heal(id) => ("heal", json!({ "id": id.to_string() })),
                CreepAction::RangedHeal(id) => ("rangedHeal", json!({ "id": id.to_string() })),
                CreepAction::Drop { resource, amount } => {
                    let key = simd_json::serde::to_owned_value(resource).unwrap();
                    ("drop", json!({ "resourceType": key, "amount": amount }))
                }
                CreepAction::Pickup(id) => ("pickup", json!({ "id": id.to_string() })),
                CreepAction::Transfer { target, resource, amount } => {
                    let key = simd_json::serde::to_owned_value(resource).unwrap();
                    (
                        "transfer",
                        json!({ "id": target.to_string(), "resourceType": key, "amount": amount }),
                    )
                }
                CreepAction::Withdraw { target, resource, amount } => {
                    let key = simd_json::serde::to_owned_value(resource).unwrap();
                    (
                        "withdraw",
                        json!({ "id": target.to_string(), "resourceType": key, "amount": amount }),
                    )
                }
                CreepAction::Build(id) => ("build", json!({ "id": id.to_string() })),
                CreepAction::Repair(id) => ("repair", json!({ "id": id.to_string() })),
                CreepAction::Dismantle(id) => ("dismantle", json!({ "id": id.to_string() })),
                CreepAction::ClaimController(id) => {
                    ("claimController", json!({ "id": id.to_string() }))
                }
                CreepAction::UpgradeController(id) => {
                    ("upgradeController", json!({ "id": id.to_string() }))
                }
                CreepAction::ReserveController(id) => {
                    ("reserveController", json!({ "id": id.to_string() }))
                }
                CreepAction::AttackController(id) => {
                    ("attackController", json!({ "id": id.to_string() }))
                }
                CreepAction::GenerateSafeMode(id) => {
                    ("generateSafeMode", json!({ "id": id.to_string() }))
                }
                CreepAction::SignController { target, text } => {
                    ("signController", json!({ "id": target.to_string(), "text": text }))
                }
                CreepAction::Suicide => ("suicide", json!({})),
                CreepAction::Say { message, is_public } => {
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
        Intent::Spawn { actor, action } => match action {
            SpawnAction::SpawnCreep { name, body, directions, energy_structures } => json!({
                "user": uid_str(user),
                "actor": actor.to_string(),
                "method": "spawnCreep",
                "payload": {
                    "name": name,
                    "body": body.iter().map(|p| p.screeps_name()).collect::<Vec<_>>(),
                    "directions": directions.as_ref().map(|v| v.iter().map(|d| d.as_u8()).collect::<Vec<_>>()),
                    "energyStructures": energy_structures.as_ref().map(|v| v.iter().map(ToString::to_string).collect::<Vec<_>>()),
                },
            }),
            SpawnAction::CancelSpawning => json!({
                "user": uid_str(user),
                "actor": actor.to_string(),
                "method": "cancelSpawning",
                "payload": {},
            }),
            SpawnAction::SetDirections(dirs) => json!({
                "user": uid_str(user),
                "actor": actor.to_string(),
                "method": "setDirections",
                "payload": { "directions": dirs.iter().map(|d| d.as_u8()).collect::<Vec<_>>() },
            }),
            SpawnAction::RenewCreep(id) => json!({
                "user": uid_str(user),
                "actor": actor.to_string(),
                "method": "renewCreep",
                "payload": { "id": id.to_string() },
            }),
            SpawnAction::RecycleCreep(id) => json!({
                "user": uid_str(user),
                "actor": actor.to_string(),
                "method": "recycleCreep",
                "payload": { "id": id.to_string() },
            }),
        },
        Intent::Tower { actor, action } => {
            let (method, id) = match *action {
                TowerAction::Attack(id) => ("towerAttack", id),
                TowerAction::Heal(id) => ("towerHeal", id),
                TowerAction::Repair(id) => ("towerRepair", id),
            };
            json!({
                "user": uid_str(user),
                "actor": actor.to_string(),
                "method": method,
                "payload": { "id": id.to_string() },
            })
        }
        Intent::LinkTransfer { actor, target, amount } => json!({
            "user": uid_str(user),
            "actor": actor.to_string(),
            "method": "linkTransfer",
            "payload": { "id": target.to_string(), "amount": amount },
        }),
        Intent::TerminalSend { actor, resource, amount, target_room, .. } => json!({
            "user": uid_str(user),
            "actor": actor.to_string(),
            "method": "terminalSend",
            "payload": {
                "resourceType": simd_json::serde::to_owned_value(resource).unwrap(),
                "amount": amount,
                "targetRoomName": target_room.to_string(),
            },
        }),
        Intent::ObserveRoom { actor, target_room } => json!({
            "user": uid_str(user),
            "actor": actor.to_string(),
            "method": "observeRoom",
            "payload": { "roomName": target_room.to_string() },
        }),
        Intent::ProcessPower { actor } => json!({
            "user": uid_str(user),
            "actor": actor.to_string(),
            "method": "processPower",
            "payload": {},
        }),
        Intent::LaunchNuke { actor, target_room, target_pos } => json!({
            "user": uid_str(user),
            "actor": actor.to_string(),
            "method": "launchNuke",
            "payload": {
                "roomName": target_room.to_string(),
                "x": target_pos.x(),
                "y": target_pos.y(),
            },
        }),
        Intent::FactoryProduce { actor, resource } => json!({
            "user": uid_str(user),
            "actor": actor.to_string(),
            "method": "produce",
            "payload": { "resourceType": simd_json::serde::to_owned_value(resource).unwrap() },
        }),
        Intent::SetPublic { actor, is_public } => json!({
            "user": uid_str(user),
            "actor": actor.to_string(),
            "method": "setPublic",
            "payload": { "isPublic": is_public },
        }),
        Intent::Lab { actor, action } => match *action {
            LabAction::RunReaction { lab1, lab2 } => json!({
                "user": uid_str(user),
                "actor": actor.to_string(),
                "method": "runReaction",
                "payload": { "lab1": lab1.to_string(), "lab2": lab2.to_string() },
            }),
            LabAction::ReverseReaction { lab1, lab2 } => json!({
                "user": uid_str(user),
                "actor": actor.to_string(),
                "method": "reverseReaction",
                "payload": { "lab1": lab1.to_string(), "lab2": lab2.to_string() },
            }),
            LabAction::BoostCreep { target, body_parts_count } => json!({
                "user": uid_str(user),
                "actor": actor.to_string(),
                "method": "boostCreep",
                "payload": { "id": target.to_string(), "bodyPartsCount": body_parts_count },
            }),
            LabAction::UnboostCreep(target) => json!({
                "user": uid_str(user),
                "actor": actor.to_string(),
                "method": "unboostCreep",
                "payload": { "id": target.to_string() },
            }),
        },
        Intent::Controller { actor, action } => {
            let method = match action {
                ControllerAction::Unclaim => "unclaim",
                ControllerAction::ActivateSafeMode => "activateSafeMode",
            };
            json!({
                "user": uid_str(user),
                "actor": actor.to_string(),
                "method": method,
                "payload": {},
            })
        }
        Intent::PowerCreep { .. } => {
            panic!("power creep intents are verified in power_creep_oracle_diff")
        }
        Intent::Room(action) => match action {
            RoomAction::CreateConstructionSite { pos, structure_type, name } => json!({
                "user": uid_str(user),
                "actor": "room",
                "method": "createConstructionSite",
                "payload": {
                    "x": pos.x(),
                    "y": pos.y(),
                    "structureType": structure_type.screeps_name(),
                    "name": name,
                },
            }),
            RoomAction::RemoveConstructionSite(id) => json!({
                "user": uid_str(user),
                "actor": "room",
                "method": "removeConstructionSite",
                "payload": { "id": id.to_string() },
            }),
            RoomAction::DestroyStructure(id) => json!({
                "user": uid_str(user),
                "actor": "room",
                "method": "destroyStructure",
                "payload": { "id": id.to_string() },
            }),
        },
    }
}

fn run_oracle(room: &RoomState, start_time: u32, tick_intents: &[Vec<(UserId, Intent)>]) -> Value {
    let mut users = Map::new();
    users.insert(
        uid_str(U1),
        json!({ "_id": uid_str(U1), "username": "alice", "gcl": 1_000_000, "rooms": [] }),
    );
    users.insert(
        uid_str(U2),
        json!({ "_id": uid_str(U2), "username": "bob", "gcl": 1_000_000, "rooms": [] }),
    );
    let payload = json!({
        "time": start_time,
        "roomName": room.name.to_string(),
        "terrain": room.terrain.to_screeps_str(),
        "users": Value::from(users),
        "objects": room_to_oracle_objects(room),
        "tickIntents": tick_intents
            .iter()
            .map(|batch| batch.iter().map(|(u, i)| intent_to_oracle(*u, i)).collect::<Vec<_>>())
            .collect::<Vec<_>>(),
    });

    let mut child = Command::new("node")
        .arg(oracle_script())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn node oracle");

    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(simd_json::to_string(&payload).unwrap().as_bytes())
        .unwrap();

    let mut output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "oracle failed: {}", String::from_utf8_lossy(&output.stderr));
    simd_json::to_owned_value(&mut output.stdout).unwrap_or_else(|e| {
        panic!("oracle JSON parse failed ({e}): {}", String::from_utf8_lossy(&output.stdout))
    })
}

fn normalize_event(ev: &RoomEvent) -> Value {
    match &ev.kind {
        EventKind::Attack { target_id, damage, attack_type } => json!({
            "event": 1,
            "objectId": ev.object_id.to_string(),
            "data": { "targetId": target_id.to_string(), "damage": damage, "attackType": *attack_type as u8 },
        }),
        EventKind::ObjectDestroyed { object_type } => {
            let t = match object_type {
                DestroyedObjectType::Creep => "creep",
                DestroyedObjectType::Structure(st) => st.screeps_name(),
            };
            json!({
                "event": 2,
                "objectId": ev.object_id.to_string(),
                "data": { "type": t },
            })
        }
        EventKind::AttackController => json!({
            "event": 3,
            "objectId": ev.object_id.to_string(),
        }),
        EventKind::Build { target_id, amount, structure_type, pos, incomplete } => json!({
            "event": 4,
            "objectId": ev.object_id.to_string(),
            "data": {
                "targetId": target_id.to_string(),
                "amount": amount,
                "structureType": structure_type.screeps_name(),
                "x": pos.x(),
                "y": pos.y(),
                "incomplete": incomplete,
            },
        }),
        EventKind::Harvest { target_id, amount } => json!({
            "event": 5,
            "objectId": ev.object_id.to_string(),
            "data": { "targetId": target_id.to_string(), "amount": amount },
        }),
        EventKind::Heal { target_id, amount, heal_type } => json!({
            "event": 6,
            "objectId": ev.object_id.to_string(),
            "data": { "targetId": target_id.to_string(), "amount": amount, "healType": *heal_type as u8 },
        }),
        EventKind::Repair { target_id, amount, energy_spent } => json!({
            "event": 7,
            "objectId": ev.object_id.to_string(),
            "data": { "targetId": target_id.to_string(), "amount": amount, "energySpent": energy_spent },
        }),
        EventKind::ReserveController { amount } => json!({
            "event": 8,
            "objectId": ev.object_id.to_string(),
            "data": { "amount": amount },
        }),
        EventKind::UpgradeController { amount, energy_spent } => json!({
            "event": 9,
            "objectId": ev.object_id.to_string(),
            "data": { "amount": amount, "energySpent": energy_spent },
        }),
        EventKind::Exit { room, pos } => json!({
            "event": 10,
            "objectId": ev.object_id.to_string(),
            "data": { "room": room.to_string(), "x": pos.x(), "y": pos.y() },
        }),
        EventKind::Power { power, target_id } => json!({
            "event": 11,
            "objectId": ev.object_id.to_string(),
            "data": { "power": power.as_u16(), "targetId": target_id.map(|id| id.to_string()) },
        }),
        EventKind::Transfer { target_id, resource_type, amount } => json!({
            "event": 12,
            "objectId": ev.object_id.to_string(),
            "data": {
                "targetId": target_id.to_string(),
                "resourceType": simd_json::serde::to_owned_value(resource_type).unwrap(),
                "amount": amount,
            },
        }),
    }
}

fn rust_store(store: &Store) -> Value {
    let mut map = Map::new();
    for (r, a) in store.iter().filter(|&(_, a)| a > 0) {
        let k = simd_json::serde::to_owned_value(r).unwrap().as_str().unwrap().to_owned();
        map.insert(k, json!(a));
    }
    Value::from(map)
}

fn oracle_store(obj: &Value) -> Value {
    let mut map = Map::new();
    for (k, val) in obj.get("store").and_then(Value::as_object).into_iter().flatten() {
        if val.as_u64().unwrap_or(0) > 0 {
            map.insert(k.clone(), val.clone());
        }
    }
    Value::from(map)
}

fn oracle_store_energy(obj: &Value) -> u64 {
    obj.get("store").and_then(|s| s.get("energy")).and_then(Value::as_u64).unwrap_or(0)
}

fn assert_parity(initial: &RoomState, start_time: u32, tick_intents: &[Vec<(UserId, Intent)>]) {
    let oracle = run_oracle(initial, start_time, tick_intents);
    let mut room = initial.clone();

    for (tick_idx, batch) in tick_intents.iter().enumerate() {
        let (codes, outbox) = process_room(&mut room, start_time + tick_idx as u32, batch);
        for (seq, launch) in outbox.nuke_launches.into_iter().enumerate() {
            if launch.target_room == room.name {
                room.nukes.push(Nuke {
                    id: ObjId::from_u64(0x9000_0000 + tick_idx as u64 * 100 + seq as u64),
                    pos: launch.target_pos,
                    launch_room: launch.launch_room,
                    land_time: launch.land_time,
                });
            }
        }

        let rust_codes: Vec<i64> = codes.iter().map(|c| i64::from(c.as_i8())).collect();
        let oracle_codes: Vec<i64> = oracle["ticks"][tick_idx]["codes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_i64().unwrap())
            .collect();
        assert_eq!(rust_codes, oracle_codes, "tick {tick_idx} sync error codes diverged");

        let mut rust_events: Vec<Value> = room.events.iter().map(normalize_event).collect();
        let mut oracle_events: Vec<Value> =
            oracle["ticks"][tick_idx]["eventLog"].as_array().unwrap().clone();
        rust_events.sort_by_key(canonical_json);
        oracle_events.sort_by_key(canonical_json);
        assert_eq!(rust_events, oracle_events, "tick {tick_idx} eventLog diverged");
    }

    let oracle_objs = oracle["objects"].as_array().unwrap();

    // 1. Compare creeps by name (covers newly spawned creeps whose generated _id differs)
    let mut rust_creeps: Vec<Value> = room
        .creeps
        .iter()
        .map(|c| {
            json!({
                "name": c.name,
                "user": uid_str(c.owner),
                "x": c.pos.x(),
                "y": c.pos.y(),
                "hits": c.hits,
                "hitsMax": c.hits_max,
                "fatigue": c.fatigue,
                "spawning": c.spawning,
                "ageTime": c.age_time,
                "energy": c.store.amount(ResourceType::Energy),
                "store": rust_store(&c.store),
                "body": c.body.iter().map(|p| match p.boost {
                    Some(b) => json!({"type": p.kind.screeps_name(), "hits": p.hits, "boost": simd_json::serde::to_owned_value(b).unwrap()}),
                    None => json!({"type": p.kind.screeps_name(), "hits": p.hits}),
                }).collect::<Vec<_>>(),
            })
        })
        .collect();
    let mut oracle_creeps: Vec<Value> = oracle_objs
        .iter()
        .filter(|o| o["type"] == "creep")
        .map(|o| {
            json!({
                "name": o["name"].clone(),
                "user": o["user"].clone(),
                "x": o["x"].clone(),
                "y": o["y"].clone(),
                "hits": o["hits"].clone(),
                "hitsMax": o["hitsMax"].clone(),
                "fatigue": o["fatigue"].clone(),
                "spawning": o["spawning"].clone(),
                "ageTime": o.get("ageTime").cloned().unwrap_or(Value::Static(StaticNode::Null)),
                "energy": oracle_store_energy(o),
                "store": oracle_store(o),
                "body": o["body"].clone(),
            })
        })
        .collect();
    rust_creeps.sort_by_key(|v| v["name"].as_str().unwrap().to_owned());
    oracle_creeps.sort_by_key(|v| v["name"].as_str().unwrap().to_owned());
    assert_eq!(rust_creeps, oracle_creeps, "creeps state diverged");

    // 2. Compare sources
    let mut rust_sources: Vec<Value> = room
        .sources
        .iter()
        .map(|s| {
            json!({
                "_id": s.id.to_string(),
                "energy": s.energy,
                "energyCapacity": s.energy_capacity,
                "nextRegenerationTime": s.next_regeneration_time,
            })
        })
        .collect();
    let mut oracle_sources: Vec<Value> = oracle_objs
        .iter()
        .filter(|o| o["type"] == "source")
        .map(|o| {
            json!({
                "_id": o["_id"].clone(),
                "energy": o["energy"].clone(),
                "energyCapacity": o["energyCapacity"].clone(),
                "nextRegenerationTime": o.get("nextRegenerationTime").cloned().unwrap_or(Value::Static(StaticNode::Null)),
            })
        })
        .collect();
    rust_sources.sort_by_key(|v| v["_id"].as_str().unwrap().to_owned());
    oracle_sources.sort_by_key(|v| v["_id"].as_str().unwrap().to_owned());
    assert_eq!(rust_sources, oracle_sources, "sources state diverged");

    // 3. Compare structures (keyed by (type, x, y) so newly built structures match too)
    let mut rust_structs: Vec<Value> = room
        .structures
        .iter()
        .map(|s| {
            let mut v = json!({
                "type": s.structure_type().screeps_name(),
                "x": s.pos.x(),
                "y": s.pos.y(),
                "hits": s.hits,
                "hitsMax": s.hits_max,
                "energy": s.store.amount(ResourceType::Energy),
                "off": s.off,
            });
            match &s.data {
                StructureData::Spawn { spawning, .. } => {
                    let spv = match spawning {
                        Some(sp) => json!({
                            "name": sp.name,
                            "needTime": sp.need_time,
                            "spawnTime": sp.spawn_time,
                            "directions": sp.directions.iter().map(|d| d.as_u8()).collect::<Vec<_>>(),
                        }),
                        None => Value::Static(StaticNode::Null),
                    };
                    v.insert("spawning", spv).unwrap();
                }
                StructureData::Road { next_decay_time } => {
                    v.insert("nextDecayTime", *next_decay_time).unwrap();
                }
                StructureData::Container { next_decay_time } => {
                    v.insert("nextDecayTime", *next_decay_time).unwrap();
                    v.insert("store", rust_store(&s.store)).unwrap();
                }
                StructureData::Storage | StructureData::Terminal { .. } => {
                    v.insert("store", rust_store(&s.store)).unwrap();
                }
                StructureData::Rampart { is_public, next_decay_time } => {
                    v.insert("nextDecayTime", *next_decay_time).unwrap();
                    v.insert("isPublic", *is_public).unwrap();
                }
                StructureData::Link { cooldown } | StructureData::Extractor { cooldown } => {
                    v.insert("cooldown", *cooldown).unwrap();
                }
                StructureData::Lab { cooldown_time } => {
                    v.insert("cooldownTime", *cooldown_time).unwrap();
                    let mut min_map = Map::new();
                    for (r, a) in s.store.iter() {
                        if r != ResourceType::Energy && a > 0 {
                            let k = simd_json::serde::to_owned_value(r).unwrap().as_str().unwrap().to_owned();
                            min_map.insert(k, json!(a));
                        }
                    }
                    v.insert("minerals", Value::from(min_map)).unwrap();
                }
                StructureData::PowerSpawn => {
                    v.insert("power", s.store.amount(ResourceType::Power)).unwrap();
                }
                StructureData::Nuker { cooldown_time } => {
                    v.insert("cooldownTime", *cooldown_time).unwrap();
                    v.insert("ghodium", s.store.amount(ResourceType::Ghodium)).unwrap();
                }
                StructureData::Factory { level, cooldown_time } => {
                    v.insert("level", *level).unwrap();
                    v.insert("cooldownTime", *cooldown_time).unwrap();
                    let mut non_energy = Map::new();
                    for (r, a) in s.store.iter() {
                        if r != ResourceType::Energy && a > 0 {
                            let k = simd_json::serde::to_owned_value(r).unwrap().as_str().unwrap().to_owned();
                            non_energy.insert(k, json!(a));
                        }
                    }
                    v.insert("nonEnergy", Value::from(non_energy)).unwrap();
                }
                StructureData::KeeperLair { next_spawn_time } => {
                    v.insert("nextSpawnTime", json!(next_spawn_time)).unwrap();
                }
                StructureData::PowerBank { decay_time } => {
                    v.insert("power", s.store.amount(ResourceType::Power)).unwrap();
                    v.insert("decayTime", *decay_time).unwrap();
                }
                StructureData::Portal { decay_time, .. } => {
                    v.insert("decayTime", json!(decay_time)).unwrap();
                }
                StructureData::Controller {
                    level,
                    progress,
                    downgrade_time,
                    safe_mode,
                    safe_mode_available,
                    upgrade_blocked,
                    reservation,
                    sign,
                    ..
                } => {
                    v.insert("level", *level).unwrap();
                    v.insert("progress", *progress).unwrap();
                    v.insert("downgradeTime", json!(downgrade_time)).unwrap();
                    v.insert("safeMode", json!(safe_mode)).unwrap();
                    v.insert("safeModeAvailable", *safe_mode_available).unwrap();
                    v.insert("upgradeBlocked", json!(upgrade_blocked)).unwrap();
                    let resv = match reservation {
                        Some(r) => json!({ "user": uid_str(r.user), "endTime": r.end_time }),
                        None => Value::Static(StaticNode::Null),
                    };
                    v.insert("reservation", resv).unwrap();
                    let sigv = match sign {
                        Some(sg) => json!(sg.text),
                        None => Value::Static(StaticNode::Null),
                    };
                    v.insert("signText", sigv).unwrap();
                }
                _ => {}
            }
            v
        })
        .collect();
    let mut oracle_structs: Vec<Value> = oracle_objs
        .iter()
        .filter(|o| {
            matches!(
                o["type"].as_str().unwrap_or(""),
                "spawn"
                    | "extension"
                    | "road"
                    | "rampart"
                    | "controller"
                    | "constructedWall"
                    | "container"
                    | "storage"
                    | "terminal"
                    | "observer"
                    | "tower"
                    | "link"
                    | "lab"
                    | "extractor"
                    | "powerSpawn"
                    | "nuker"
                    | "factory"
                    | "keeperLair"
                    | "powerBank"
                    | "portal"
            )
        })
        .map(|o| {
            let mut v = json!({
                "type": o["type"].clone(),
                "x": o["x"].clone(),
                "y": o["y"].clone(),
                "hits": o.get("hits").and_then(Value::as_u64).unwrap_or(0),
                "hitsMax": o.get("hitsMax").and_then(Value::as_u64).unwrap_or(0),
                "energy": oracle_store_energy(o),
                "off": o.get("off").and_then(Value::as_bool).unwrap_or(false),
            });
            match o["type"].as_str().unwrap_or("") {
                "spawn" => {
                    let spv = match o.get("spawning") {
                        Some(sp) if !sp.is_null() => json!({
                            "name": sp["name"].clone(),
                            "needTime": sp["needTime"].clone(),
                            "spawnTime": sp["spawnTime"].clone(),
                            "directions": sp.get("directions").and_then(Value::as_array).cloned().unwrap_or_default(),
                        }),
                        _ => Value::Static(StaticNode::Null),
                    };
                    v.insert("spawning", spv).unwrap();
                }
                "road" => {
                    v.insert("nextDecayTime", o["nextDecayTime"].clone()).unwrap();
                }
                "container" => {
                    v.insert("nextDecayTime", o["nextDecayTime"].clone()).unwrap();
                    v.insert("store", oracle_store(o)).unwrap();
                }
                "storage" | "terminal" => {
                    v.insert("store", oracle_store(o)).unwrap();
                }
                "rampart" => {
                    v.insert("nextDecayTime", o["nextDecayTime"].clone()).unwrap();
                    v.insert("isPublic", o.get("isPublic").and_then(Value::as_bool).unwrap_or(false))
                        .unwrap();
                }
                "link" | "extractor" => {
                    v.insert("cooldown", o.get("cooldown").and_then(Value::as_u64).unwrap_or(0))
                        .unwrap();
                }
                "lab" => {
                    v.insert(
                        "cooldownTime",
                        o.get("cooldownTime").and_then(Value::as_u64).unwrap_or(0),
                    )
                    .unwrap();
                    let mut min_map = Map::new();
                    if let Some(st) = o.get("store").and_then(Value::as_object) {
                        for (k, val) in st {
                            if k != "energy" && val.as_u64().unwrap_or(0) > 0 {
                                min_map.insert(k.clone(), val.clone());
                            }
                        }
                    }
                    v.insert("minerals", Value::from(min_map)).unwrap();
                }
                "powerSpawn" => {
                    v.insert(
                        "power",
                        o.get("store")
                            .and_then(|s| s.get("power"))
                            .and_then(Value::as_u64)
                            .unwrap_or(0),
                    )
                    .unwrap();
                }
                "nuker" => {
                    v.insert(
                        "cooldownTime",
                        o.get("cooldownTime").and_then(Value::as_u64).unwrap_or(0),
                    )
                    .unwrap();
                    v.insert(
                        "ghodium",
                        o.get("store")
                            .and_then(|s| s.get("G"))
                            .and_then(Value::as_u64)
                            .unwrap_or(0),
                    )
                    .unwrap();
                }
                "factory" => {
                    v.insert("level", o.get("level").and_then(Value::as_u64).unwrap_or(0))
                        .unwrap();
                    v.insert(
                        "cooldownTime",
                        o.get("cooldownTime").and_then(Value::as_u64).unwrap_or(0),
                    )
                    .unwrap();
                    let mut non_energy = Map::new();
                    if let Some(st) = o.get("store").and_then(Value::as_object) {
                        for (k, val) in st {
                            if k != "energy" && val.as_u64().unwrap_or(0) > 0 {
                                non_energy.insert(k.clone(), val.clone());
                            }
                        }
                    }
                    v.insert("nonEnergy", Value::from(non_energy)).unwrap();
                }
                "keeperLair" => {
                    v.insert(
                        "nextSpawnTime",
                        o.get("nextSpawnTime").cloned().unwrap_or(Value::Static(StaticNode::Null)),
                    )
                    .unwrap();
                }
                "powerBank" => {
                    v.insert(
                        "power",
                        o.get("store")
                            .and_then(|s| s.get("power"))
                            .and_then(Value::as_u64)
                            .unwrap_or(0),
                    )
                    .unwrap();
                    v.insert("decayTime", o["decayTime"].clone()).unwrap();
                }
                "portal" => {
                    v.insert(
                        "decayTime",
                        o.get("decayTime").cloned().unwrap_or(Value::Static(StaticNode::Null)),
                    )
                    .unwrap();
                }
                "controller" => {
                    v.insert("level", o["level"].clone()).unwrap();
                    v.insert("progress", o["progress"].clone()).unwrap();
                    v.insert(
                        "downgradeTime",
                        o.get("downgradeTime").cloned().unwrap_or(Value::Static(StaticNode::Null)),
                    )
                    .unwrap();
                    v.insert(
                        "safeMode",
                        o.get("safeMode").cloned().unwrap_or(Value::Static(StaticNode::Null)),
                    )
                    .unwrap();
                    v.insert(
                        "safeModeAvailable",
                        o.get("safeModeAvailable").and_then(Value::as_u64).unwrap_or(0),
                    )
                    .unwrap();
                    v.insert(
                        "upgradeBlocked",
                        o.get("upgradeBlocked").cloned().unwrap_or(Value::Static(StaticNode::Null)),
                    )
                    .unwrap();
                    v.insert(
                        "reservation",
                        o.get("reservation").cloned().unwrap_or(Value::Static(StaticNode::Null)),
                    )
                    .unwrap();
                    v.insert(
                        "signText",
                        o.get("sign")
                            .and_then(|sg| sg.get("text"))
                            .cloned()
                            .unwrap_or(Value::Static(StaticNode::Null)),
                    )
                    .unwrap();
                }
                _ => {}
            }
            v
        })
        .collect();
    rust_structs.sort_by_key(canonical_json);
    oracle_structs.sort_by_key(canonical_json);
    assert_eq!(rust_structs, oracle_structs, "structures state diverged");

    // 3b. Compare construction sites (keyed by (structureType, x, y) so newly created sites match)
    let mut rust_sites: Vec<Value> = room
        .sites
        .iter()
        .map(|s| {
            json!({
                "structureType": s.structure_type.screeps_name(),
                "x": s.pos.x(),
                "y": s.pos.y(),
                "progress": s.progress,
                "progressTotal": s.progress_total,
            })
        })
        .collect();
    let mut oracle_sites: Vec<Value> = oracle_objs
        .iter()
        .filter(|o| o["type"] == "constructionSite")
        .map(|o| {
            json!({
                "structureType": o["structureType"].clone(),
                "x": o["x"].clone(),
                "y": o["y"].clone(),
                "progress": o["progress"].clone(),
                "progressTotal": o["progressTotal"].clone(),
            })
        })
        .collect();
    rust_sites.sort_by_key(canonical_json);
    oracle_sites.sort_by_key(canonical_json);
    assert_eq!(rust_sites, oracle_sites, "construction sites diverged");

    // 3b2. Compare deposits
    let mut rust_deposits: Vec<Value> = room
        .deposits
        .iter()
        .map(|d| {
            json!({
                "_id": d.id.to_string(),
                "depositType": simd_json::serde::to_owned_value(d.deposit_type).unwrap(),
                "harvested": d.harvested,
                "cooldownTime": d.cooldown_time,
                "decayTime": d.decay_time,
            })
        })
        .collect();
    let mut oracle_deposits: Vec<Value> = oracle_objs
        .iter()
        .filter(|o| o["type"] == "deposit")
        .map(|o| {
            json!({
                "_id": o["_id"].clone(),
                "depositType": o["depositType"].clone(),
                "harvested": o.get("harvested").and_then(Value::as_u64).unwrap_or(0),
                "cooldownTime": o.get("cooldownTime").and_then(Value::as_u64).unwrap_or(0),
                "decayTime": o.get("decayTime").and_then(Value::as_u64).unwrap_or(0),
            })
        })
        .collect();
    rust_deposits.sort_by_key(|v| v["_id"].as_str().unwrap().to_owned());
    oracle_deposits.sort_by_key(|v| v["_id"].as_str().unwrap().to_owned());
    assert_eq!(rust_deposits, oracle_deposits, "deposits state diverged");

    // 3c. Compare nukes
    let mut rust_nukes: Vec<Value> = room
        .nukes
        .iter()
        .map(|n| {
            json!({
                "x": n.pos.x(),
                "y": n.pos.y(),
                "launchRoomName": n.launch_room.to_string(),
                "landTime": n.land_time,
            })
        })
        .collect();
    let mut oracle_nukes: Vec<Value> = oracle_objs
        .iter()
        .filter(|o| o["type"] == "nuke")
        .map(|o| {
            json!({
                "x": o["x"].clone(),
                "y": o["y"].clone(),
                "launchRoomName": o["launchRoomName"].clone(),
                "landTime": o["landTime"].clone(),
            })
        })
        .collect();
    rust_nukes.sort_by_key(canonical_json);
    oracle_nukes.sort_by_key(canonical_json);
    assert_eq!(rust_nukes, oracle_nukes, "nukes diverged");

    // 3b2. Compare minerals
    let mut rust_minerals: Vec<Value> = room
        .minerals
        .iter()
        .map(|m| {
            json!({
                "_id": m.id.to_string(),
                "mineralAmount": m.amount,
                "nextRegenerationTime": m.next_regeneration_time,
            })
        })
        .collect();
    let mut oracle_minerals: Vec<Value> = oracle_objs
        .iter()
        .filter(|o| o["type"] == "mineral")
        .map(|o| {
            json!({
                "_id": o["_id"].clone(),
                "mineralAmount": o["mineralAmount"].clone(),
                "nextRegenerationTime": o.get("nextRegenerationTime").cloned().unwrap_or(Value::Static(StaticNode::Null)),
            })
        })
        .collect();
    rust_minerals.sort_by_key(canonical_json);
    oracle_minerals.sort_by_key(canonical_json);
    assert_eq!(rust_minerals, oracle_minerals, "minerals state diverged");

    // 3c. Compare ruins
    let mut rust_ruins: Vec<Value> = room
        .ruins
        .iter()
        .map(|r| {
            json!({
                "x": r.pos.x(),
                "y": r.pos.y(),
                "structureId": r.structure_id.to_string(),
                "structureType": r.structure_type.screeps_name(),
                "destroyTime": r.destroy_time,
                "decayTime": r.decay_time,
                "store": rust_store(&r.store),
            })
        })
        .collect();
    let mut oracle_ruins: Vec<Value> = oracle_objs
        .iter()
        .filter(|o| o["type"] == "ruin")
        .map(|o| {
            json!({
                "x": o["x"].clone(),
                "y": o["y"].clone(),
                "structureId": o["structure"]["id"].clone(),
                "structureType": o["structure"]["type"].clone(),
                "destroyTime": o["destroyTime"].clone(),
                "decayTime": o["decayTime"].clone(),
                "store": oracle_store(o),
            })
        })
        .collect();
    rust_ruins.sort_by_key(canonical_json);
    oracle_ruins.sort_by_key(canonical_json);
    assert_eq!(rust_ruins, oracle_ruins, "ruins state diverged");

    // 4. Compare dropped resources
    let mut rust_drops: Vec<Value> = room
        .resources
        .iter()
        .map(|r| {
            json!({
                "x": r.pos.x(),
                "y": r.pos.y(),
                "resourceType": simd_json::serde::to_owned_value(r.resource_type).unwrap(),
                "amount": r.amount,
            })
        })
        .collect();
    let mut oracle_drops: Vec<Value> = oracle_objs
        .iter()
        .filter(|o| o["type"] == "energy")
        .map(|o| {
            let rt = o["resourceType"].as_str().unwrap_or("energy");
            json!({
                "x": o["x"].clone(),
                "y": o["y"].clone(),
                "resourceType": rt,
                "amount": o[rt].clone(),
            })
        })
        .collect();
    rust_drops.sort_by_key(canonical_json);
    oracle_drops.sort_by_key(canonical_json);
    assert_eq!(rust_drops, oracle_drops, "dropped resources diverged");

    // 5. Compare tombstones
    let mut rust_tombs: Vec<Value> = room
        .tombstones
        .iter()
        .map(|t| {
            json!({
                "x": t.pos.x(),
                "y": t.pos.y(),
                "creepId": t.creep_id.to_string(),
                "creepName": t.creep_name,
                "deathTime": t.death_time,
                "decayTime": t.decay_time,
                "store": rust_store(&t.store),
                "creepBody": t.creep_body.iter().map(|p| p.screeps_name()).collect::<Vec<_>>(),
            })
        })
        .collect();
    let mut oracle_tombs: Vec<Value> = oracle_objs
        .iter()
        .filter(|o| o["type"] == "tombstone")
        .map(|o| {
            json!({
                "x": o["x"].clone(),
                "y": o["y"].clone(),
                "creepId": o["creepId"].clone(),
                "creepName": o["creepName"].clone(),
                "deathTime": o["deathTime"].clone(),
                "decayTime": o["decayTime"].clone(),
                "store": oracle_store(o),
                "creepBody": o["creepBody"].clone(),
            })
        })
        .collect();
    rust_tombs.sort_by_key(|v| v["creepId"].as_str().unwrap().to_owned());
    oracle_tombs.sort_by_key(|v| v["creepId"].as_str().unwrap().to_owned());
    assert_eq!(rust_tombs, oracle_tombs, "tombstones state diverged");
}

fn make_controller(
    id: u64,
    pos: Pos,
    owner: Option<UserId>,
    level: u8,
    safe_mode: Option<u32>,
) -> Structure {
    Structure {
        id: ObjId::from_u64(id),
        pos,
        owner,
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::Controller {
            level,
            progress: 0,
            downgrade_time: None,
            safe_mode,
            safe_mode_available: 0,
            safe_mode_cooldown: None,
            upgrade_blocked: None,
            reservation: None,
            sign: None,
        },
    }
}

fn make_spawn(id: u64, pos: Pos, owner: UserId, name: &str, energy: u32, off: bool) -> Structure {
    let mut store = Store::with_resource_capacity(ResourceType::Energy, SPAWN_ENERGY_CAPACITY);
    store.add(ResourceType::Energy, energy);
    Structure {
        id: ObjId::from_u64(id),
        pos,
        owner: Some(owner),
        hits: SPAWN_HITS,
        hits_max: SPAWN_HITS,
        store,
        off,
        data: StructureData::Spawn { name: name.into(), spawning: None },
    }
}

fn make_extension(id: u64, pos: Pos, owner: UserId, energy: u32) -> Structure {
    let mut store = Store::with_resource_capacity(ResourceType::Energy, 50);
    store.add(ResourceType::Energy, energy);
    Structure {
        id: ObjId::from_u64(id),
        pos,
        owner: Some(owner),
        hits: 1000,
        hits_max: 1000,
        store,
        off: false,
        data: StructureData::Extension,
    }
}

#[test]
fn diff_movement_terrain_fatigue_road_wall_and_conflict() {
    let mut terrain = Terrain::plain();
    // Swamp at (11,10), Wall at (12,10), Wall with road at (10,12)
    terrain.set(Pos::new(11, 10).unwrap(), TileTerrain::Swamp);
    terrain.set(Pos::new(12, 10).unwrap(), TileTerrain::Wall);
    terrain.set(Pos::new(10, 12).unwrap(), TileTerrain::Wall);

    let mut room = RoomState::empty("W1N1".parse().unwrap(), terrain);
    room.structures.push(Structure {
        id: ObjId::from_u64(1),
        pos: Pos::new(10, 12).unwrap(),
        owner: None,
        hits: 5000,
        hits_max: 5000,
        store: Store::default(),
        off: false,
        data: StructureData::Road { next_decay_time: 1000 },
    });

    // c_swamp steps into swamp -> generates 10 fatigue, cools by 2 -> 8 fatigue
    let mut c_swamp = Creep::new(
        ObjId::from_u64(10),
        "swamp",
        U1,
        Pos::new(10, 10).unwrap(),
        &[BodyPartType::Work, BodyPartType::Move],
    );
    c_swamp.age_time = Some(1000);

    // c_road steps onto road-over-wall -> succeeds, 1 fatigue cooled to 0, wears road
    let mut c_road = Creep::new(
        ObjId::from_u64(11),
        "road",
        U1,
        Pos::new(10, 11).unwrap(),
        &[BodyPartType::Work, BodyPartType::Move],
    );
    c_road.age_time = Some(1000);

    // c_swap_a and c_swap_b swap tiles (20,20) <-> (21,20)
    let mut c_swap_a = Creep::new(
        ObjId::from_u64(12),
        "swapA",
        U1,
        Pos::new(20, 20).unwrap(),
        &[BodyPartType::Move],
    );
    c_swap_a.age_time = Some(1000);
    let mut c_swap_b = Creep::new(
        ObjId::from_u64(13),
        "swapB",
        U1,
        Pos::new(21, 20).unwrap(),
        &[BodyPartType::Move],
    );
    c_swap_b.age_time = Some(1000);

    // Conflict: c_fast (2 MOVE, 1 WORK) vs c_slow (1 MOVE, 2 WORK) both targeting (30,30)
    let mut c_slow = Creep::new(
        ObjId::from_u64(14),
        "slow",
        U1,
        Pos::new(29, 30).unwrap(),
        &[BodyPartType::Work, BodyPartType::Work, BodyPartType::Move],
    );
    c_slow.age_time = Some(1000);
    let mut c_fast = Creep::new(
        ObjId::from_u64(15),
        "fast",
        U1,
        Pos::new(31, 30).unwrap(),
        &[BodyPartType::Work, BodyPartType::Move, BodyPartType::Move],
    );
    c_fast.age_time = Some(1000);

    // Tired creep + zero-move creep for validation error codes
    let mut c_tired = Creep::new(
        ObjId::from_u64(16),
        "tired",
        U1,
        Pos::new(5, 5).unwrap(),
        &[BodyPartType::Move],
    );
    c_tired.fatigue = 4;
    c_tired.age_time = Some(1000);

    let mut c_nomove = Creep::new(
        ObjId::from_u64(17),
        "nomove",
        U1,
        Pos::new(6, 5).unwrap(),
        &[BodyPartType::Work],
    );
    c_nomove.age_time = Some(1000);

    room.creeps.extend([c_swamp, c_road, c_swap_a, c_swap_b, c_slow, c_fast, c_tired, c_nomove]);

    let tick1 = vec![
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(10),
                action: CreepAction::Move(Direction::Right),
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(11),
                action: CreepAction::Move(Direction::Bottom),
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(12),
                action: CreepAction::Move(Direction::Right),
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(13),
                action: CreepAction::Move(Direction::Left),
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(14),
                action: CreepAction::Move(Direction::Right),
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(15),
                action: CreepAction::Move(Direction::Left),
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(16),
                action: CreepAction::Move(Direction::Right),
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(17),
                action: CreepAction::Move(Direction::Right),
            },
        ),
        (
            U2,
            Intent::Creep {
                actor: ObjId::from_u64(10),
                action: CreepAction::Move(Direction::Left),
            },
        ),
    ];
    // Tick 2: c_swamp is still tired (fatigue 8 -> 6); c_swamp blocked by wall if tried; c_tired cooled to 2 still tired.
    let tick2 = vec![
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(10),
                action: CreepAction::Move(Direction::Right),
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(16),
                action: CreepAction::Move(Direction::Right),
            },
        ),
    ];

    assert_parity(&room, 100, &[tick1, tick2]);
}

#[test]
fn diff_harvest_overflow_drop_and_source_regen() {
    let mut room = RoomState::empty("W1N1".parse().unwrap(), Terrain::plain());
    room.structures.push(make_controller(1, Pos::new(5, 5).unwrap(), Some(U1), 2, None));
    room.sources.push(Source {
        id: ObjId::from_u64(2),
        pos: Pos::new(10, 10).unwrap(),
        energy: 3000,
        energy_capacity: 3000,
        next_regeneration_time: None,
        invader_harvested: 0,
    });
    // Nearly-empty source with regeneration right around the corner (tick 101 triggers regen at 102 -> 101 >= 102-1)
    room.sources.push(Source {
        id: ObjId::from_u64(3),
        pos: Pos::new(20, 20).unwrap(),
        energy: 3,
        energy_capacity: 3000,
        next_regeneration_time: Some(102),
        invader_harvested: 0,
    });

    // Harvester with 3 WORK (6 energy/tick) and 48/50 energy -> overflows 4 energy onto ground!
    let mut harv = Creep::new(
        ObjId::from_u64(10),
        "harv",
        U1,
        Pos::new(10, 11).unwrap(),
        &[
            BodyPartType::Work,
            BodyPartType::Work,
            BodyPartType::Work,
            BodyPartType::Carry,
            BodyPartType::Move,
        ],
    );
    harv.store.add(ResourceType::Energy, 48);
    harv.age_time = Some(1000);

    // Harvester adjacent to nearly-empty source
    let mut harv2 = Creep::new(
        ObjId::from_u64(11),
        "harv2",
        U1,
        Pos::new(20, 21).unwrap(),
        &[BodyPartType::Work, BodyPartType::Work, BodyPartType::Carry, BodyPartType::Move],
    );
    harv2.age_time = Some(1000);

    // Enemy creep trying to harvest in U1's room -> ERR_NOT_OWNER
    let mut enemy = Creep::new(
        ObjId::from_u64(12),
        "enemy",
        U2,
        Pos::new(11, 10).unwrap(),
        &[BodyPartType::Work, BodyPartType::Move],
    );
    enemy.age_time = Some(1000);

    room.creeps.extend([harv, harv2, enemy]);

    let tick1 = vec![
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(10),
                action: CreepAction::Harvest(ObjId::from_u64(2)),
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(11),
                action: CreepAction::Harvest(ObjId::from_u64(3)),
            },
        ),
        (
            U2,
            Intent::Creep {
                actor: ObjId::from_u64(12),
                action: CreepAction::Harvest(ObjId::from_u64(2)),
            },
        ),
    ];
    // Tick 2: source 3 regenerates to 3000; harv2 tries harvesting empty source before regen (ERR_NOT_ENOUGH_RESOURCES)
    let tick2 = vec![(
        U1,
        Intent::Creep {
            actor: ObjId::from_u64(11),
            action: CreepAction::Harvest(ObjId::from_u64(3)),
        },
    )];

    assert_parity(&room, 100, &[tick1, tick2]);
}

#[test]
fn diff_spawn_lifecycle_directions_energy_and_validation() {
    let mut room = RoomState::empty("W1N1".parse().unwrap(), Terrain::plain());
    room.structures.push(make_controller(1, Pos::new(5, 5).unwrap(), Some(U1), 2, None));
    room.structures.push(make_spawn(2, Pos::new(25, 25).unwrap(), U1, "Spawn1", 200, false));
    room.structures.push(make_extension(3, Pos::new(25, 27).unwrap(), U1, 50));
    room.structures.push(make_extension(4, Pos::new(25, 29).unwrap(), U1, 50));
    room.structures.push(make_spawn(5, Pos::new(30, 25).unwrap(), U1, "SpawnOff", 0, true));

    // Body cost = WORK(100) + CARRY(50) + MOVE(50) = 200; needTime = 3*3 = 9 ticks
    let body = vec![BodyPartType::Work, BodyPartType::Carry, BodyPartType::Move];
    let dirs = SmallVec::from_slice(&[Direction::BottomRight, Direction::Bottom]);

    let tick0 = vec![
        // Validation errors first: empty name, empty body, off spawn, not owner
        (
            U1,
            Intent::Spawn {
                actor: ObjId::from_u64(2),
                action: SpawnAction::SpawnCreep {
                    name: "".into(),
                    body: body.clone(),
                    directions: None,
                    energy_structures: None,
                },
            },
        ),
        (
            U1,
            Intent::Spawn {
                actor: ObjId::from_u64(5),
                action: SpawnAction::SpawnCreep {
                    name: "offCreep".into(),
                    body: body.clone(),
                    directions: None,
                    energy_structures: None,
                },
            },
        ),
        (
            U2,
            Intent::Spawn {
                actor: ObjId::from_u64(2),
                action: SpawnAction::SpawnCreep {
                    name: "stolen".into(),
                    body: body.clone(),
                    directions: None,
                    energy_structures: None,
                },
            },
        ),
        // Valid spawn using explicit energyStructures (extension 4 then spawn 2)
        (
            U1,
            Intent::Spawn {
                actor: ObjId::from_u64(2),
                action: SpawnAction::SpawnCreep {
                    name: "worker1".into(),
                    body: body.clone(),
                    directions: Some(dirs),
                    energy_structures: Some(vec![ObjId::from_u64(4), ObjId::from_u64(2)]),
                },
            },
        ),
        // Duplicate name in same tick -> ERR_NAME_EXISTS
        (
            U1,
            Intent::Spawn {
                actor: ObjId::from_u64(2),
                action: SpawnAction::SpawnCreep {
                    name: "worker1".into(),
                    body: vec![BodyPartType::Move],
                    directions: None,
                    energy_structures: None,
                },
            },
        ),
    ];

    // Step 10 ticks total so worker1 finishes spawning at tick 100 + 9 - 1 = 108 and emerges!
    let mut batches = vec![tick0];
    for _ in 0..9 {
        batches.push(Vec::new());
    }

    assert_parity(&room, 100, &batches);
}

#[test]
fn diff_combat_melee_hitback_heal_ranged_mass_rampart_and_tombstone() {
    let mut room = RoomState::empty("W1N1".parse().unwrap(), Terrain::plain());
    room.structures.push(make_controller(1, Pos::new(5, 5).unwrap(), Some(U1), 3, None));

    // Rampart at (22, 20) protecting U2's shielded creep
    room.structures.push(Structure {
        id: ObjId::from_u64(2),
        pos: Pos::new(22, 20).unwrap(),
        owner: Some(U2),
        hits: 500,
        hits_max: 1_000_000,
        store: Store::default(),
        off: false,
        data: StructureData::Rampart { is_public: false, next_decay_time: 1000 },
    });

    // U1 brawler: 2 ATTACK (60 dmg), 1 MOVE -> hits 300
    let mut brawler = Creep::new(
        ObjId::from_u64(10),
        "brawler",
        U1,
        Pos::new(20, 20).unwrap(),
        &[BodyPartType::Attack, BodyPartType::Attack, BodyPartType::Move],
    );
    brawler.age_time = Some(1200);

    // U2 victim: 1 ATTACK (30 hit-back dmg!), 1 CARRY (holding 20 energy), 1 MOVE; low hits = 50 -> dies from 60 dmg!
    let mut victim = Creep::new(
        ObjId::from_u64(11),
        "victim",
        U2,
        Pos::new(21, 20).unwrap(),
        &[BodyPartType::Carry, BodyPartType::Attack, BodyPartType::Move],
    );
    victim.hits = 50;
    victim.body[0].hits = 0;
    victim.body[1].hits = 0;
    victim.body[2].hits = 50;
    victim.store.add(ResourceType::Energy, 20);
    victim.age_time = Some(1100);

    // U2 shielded under rampart at (22, 20)
    let mut shielded = Creep::new(
        ObjId::from_u64(12),
        "shielded",
        U2,
        Pos::new(22, 20).unwrap(),
        &[BodyPartType::Move],
    );
    shielded.age_time = Some(1100);

    // U1 ranger at (20, 22): 2 RANGED_ATTACK + 1 HEAL; issues rangedMassAttack + rangedAttack (RMA wins!)
    let mut ranger = Creep::new(
        ObjId::from_u64(13),
        "ranger",
        U1,
        Pos::new(20, 22).unwrap(),
        &[
            BodyPartType::RangedAttack,
            BodyPartType::RangedAttack,
            BodyPartType::Heal,
            BodyPartType::Move,
        ],
    );
    ranger.age_time = Some(1200);

    // U1 medic at (19, 20): heals brawler (12) + tries attack (pruned by heal priority!)
    let mut medic = Creep::new(
        ObjId::from_u64(14),
        "medic",
        U1,
        Pos::new(19, 20).unwrap(),
        &[BodyPartType::Heal, BodyPartType::Attack, BodyPartType::Move],
    );
    medic.age_time = Some(1200);

    room.creeps.extend([brawler, victim, shielded, ranger, medic]);

    let tick1 = vec![
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(10),
                action: CreepAction::Attack(ObjId::from_u64(11)),
            },
        ),
        (U1, Intent::Creep { actor: ObjId::from_u64(13), action: CreepAction::RangedMassAttack }),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(13),
                action: CreepAction::RangedAttack(ObjId::from_u64(12)),
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(14),
                action: CreepAction::Heal(ObjId::from_u64(10)),
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(14),
                action: CreepAction::Attack(ObjId::from_u64(10)),
            },
        ),
    ];

    assert_parity(&room, 100, &[tick1]);
}

#[test]
fn diff_combat_safe_mode_and_heal_saves_from_lethal() {
    let mut room = RoomState::empty("W1N1".parse().unwrap(), Terrain::plain());
    // U1 has active safeMode until tick 200
    room.structures.push(make_controller(1, Pos::new(5, 5).unwrap(), Some(U1), 3, Some(200)));

    let mut defender = Creep::new(
        ObjId::from_u64(10),
        "def",
        U1,
        Pos::new(20, 20).unwrap(),
        &[BodyPartType::Attack, BodyPartType::Move],
    );
    defender.hits = 15;
    defender.body[0].hits = 0;
    defender.body[1].hits = 15;
    defender.age_time = Some(1000);

    let mut enemy = Creep::new(
        ObjId::from_u64(11),
        "foe",
        U2,
        Pos::new(21, 20).unwrap(),
        &[BodyPartType::Attack, BodyPartType::Heal, BodyPartType::Move],
    );
    enemy.age_time = Some(1000);

    room.creeps.extend([defender, enemy]);

    let tick1 = vec![
        // U2 attack and heal under U1 safeMode -> both return ERR_NO_BODYPART
        (
            U2,
            Intent::Creep {
                actor: ObjId::from_u64(11),
                action: CreepAction::Attack(ObjId::from_u64(10)),
            },
        ),
        (
            U2,
            Intent::Creep {
                actor: ObjId::from_u64(11),
                action: CreepAction::Heal(ObjId::from_u64(11)),
            },
        ),
        // U1 attacks U2 under U1 safeMode -> no hit-back damage!
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(10),
                action: CreepAction::Attack(ObjId::from_u64(11)),
            },
        ),
    ];

    assert_parity(&room, 100, &[tick1]);
}

#[test]
fn world_parallel_multi_room_edge_exit_determinism() {
    let w1n1: RoomName = "W1N1".parse().unwrap();
    let w0n1: RoomName = "W0N1".parse().unwrap();

    let mut world = World::new(50);
    let mut r_left = RoomState::empty(w1n1, Terrain::plain());
    let mut traveler = Creep::new(
        ObjId::from_u64(42),
        "scout",
        U1,
        Pos::new(48, 25).unwrap(),
        &[BodyPartType::Work, BodyPartType::Move],
    );
    traveler.age_time = Some(1500);
    r_left.creeps.push(traveler);

    world.insert_room(r_left);
    world.insert_room(RoomState::empty(w0n1, Terrain::plain()));

    let mut intents = BTreeMap::new();
    intents.insert(
        w1n1,
        vec![(
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(42),
                action: CreepAction::Move(Direction::Right),
            },
        )],
    );

    let report = world.step(&intents);
    assert_eq!(report.codes[&w1n1], vec![ErrorCode::Ok]);
    assert_eq!(world.time, 51);
    assert!(world.rooms[&w1n1].creeps.is_empty());
    assert_eq!(world.rooms[&w0n1].creeps.len(), 1);
    let arrived = &world.rooms[&w0n1].creeps[0];
    assert_eq!(arrived.pos, Pos::new(0, 25).unwrap());
    assert_eq!(arrived.fatigue, 0);
}

#[test]
fn diff_logistics_transfer_withdraw_pickup_rampart_and_ruin() {
    let mut room = RoomState::empty("W1N1".parse().unwrap(), Terrain::plain());
    room.structures.push(make_controller(1, Pos::new(10, 10).unwrap(), Some(U1), 2, None));

    // Container at (20,20) with 200 energy
    let mut cont_store = Store::with_general_capacity(CONTAINER_CAPACITY);
    cont_store.add(ResourceType::Energy, 200);
    room.structures.push(Structure {
        id: ObjId::from_u64(2),
        pos: Pos::new(20, 20).unwrap(),
        owner: None,
        hits: CONTAINER_HITS,
        hits_max: CONTAINER_HITS,
        store: cont_store,
        off: false,
        data: StructureData::Container { next_decay_time: 500 },
    });

    // Enemy storage at (25,20) under a closed U2 rampart -> U1 withdraw must fail with ERR_NOT_OWNER
    let mut enemy_store = Store::with_general_capacity(STORAGE_CAPACITY);
    enemy_store.add(ResourceType::Energy, 500);
    room.structures.push(Structure {
        id: ObjId::from_u64(3),
        pos: Pos::new(25, 20).unwrap(),
        owner: Some(U2),
        hits: STORAGE_HITS,
        hits_max: STORAGE_HITS,
        store: enemy_store,
        off: false,
        data: StructureData::Storage,
    });
    room.structures.push(Structure {
        id: ObjId::from_u64(4),
        pos: Pos::new(25, 20).unwrap(),
        owner: Some(U2),
        hits: 50_000,
        hits_max: 300_000,
        store: Store::default(),
        off: false,
        data: StructureData::Rampart { is_public: false, next_decay_time: 500 },
    });

    // Dropped pile at (22,20) with 80 energy (hauler has 50 cap -> leaves 30 which decays to 29!)
    room.resources.push(DroppedResource {
        id: ObjId::from_u64(5),
        pos: Pos::new(22, 20).unwrap(),
        resource_type: ResourceType::Energy,
        amount: 80,
    });

    // Tombstone at (20,22) and Ruin at (21,22)
    let mut tomb_store = Store::default();
    tomb_store.add_unchecked(ResourceType::Energy, 35);
    room.tombstones.push(Tombstone {
        id: ObjId::from_u64(6),
        pos: Pos::new(20, 22).unwrap(),
        creep_id: ObjId::from_u64(99),
        creep_name: "dead".into(),
        creep_owner: U1,
        creep_body: vec![BodyPartType::Move],
        creep_ticks_to_live: 100,
        creep_saying: None,
        power_creep: None,
        death_time: 95,
        decay_time: 200,
        store: tomb_store,
    });
    let mut ruin_store = Store::default();
    ruin_store.add_unchecked(ResourceType::Energy, 40);
    room.ruins.push(Ruin {
        id: ObjId::from_u64(7),
        pos: Pos::new(21, 22).unwrap(),
        structure_id: ObjId::from_u64(98),
        structure_type: StructureType::Extension,
        structure_owner: Some(U2),
        structure_hits_max: 0,
        destroy_time: 95,
        decay_time: 200,
        store: ruin_store,
    });

    let mut c_pickup = Creep::new(
        ObjId::from_u64(10),
        "pick",
        U1,
        Pos::new(21, 20).unwrap(),
        &[BodyPartType::Carry, BodyPartType::Move],
    );
    c_pickup.age_time = Some(1000);

    let mut c_withdraw = Creep::new(
        ObjId::from_u64(11),
        "wdr",
        U1,
        Pos::new(20, 21).unwrap(),
        &[BodyPartType::Carry, BodyPartType::Carry, BodyPartType::Move],
    );
    c_withdraw.age_time = Some(1000);

    let mut c_steal = Creep::new(
        ObjId::from_u64(12),
        "steal",
        U1,
        Pos::new(24, 20).unwrap(),
        &[BodyPartType::Carry, BodyPartType::Move],
    );
    c_steal.age_time = Some(1000);

    // Upgrader adjacent to controller: transfer(controller, Energy) delegates to upgradeController!
    let mut c_xfer_ctrl = Creep::new(
        ObjId::from_u64(13),
        "xferCtrl",
        U1,
        Pos::new(10, 11).unwrap(),
        &[BodyPartType::Work, BodyPartType::Work, BodyPartType::Carry, BodyPartType::Move],
    );
    c_xfer_ctrl.store.add(ResourceType::Energy, 50);
    c_xfer_ctrl.age_time = Some(1000);

    room.creeps.extend([c_pickup, c_withdraw, c_steal, c_xfer_ctrl]);

    let tick1 = vec![
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(10),
                action: CreepAction::Pickup(ObjId::from_u64(5)),
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(11),
                action: CreepAction::Withdraw {
                    target: ObjId::from_u64(6),
                    resource: ResourceType::Energy,
                    amount: Some(30),
                },
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(12),
                action: CreepAction::Withdraw {
                    target: ObjId::from_u64(3),
                    resource: ResourceType::Energy,
                    amount: Some(10),
                },
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(13),
                action: CreepAction::Transfer {
                    target: ObjId::from_u64(1),
                    resource: ResourceType::Energy,
                    amount: None,
                },
            },
        ),
    ];

    // Tick 2: c_pickup transfers 25 energy to container; c_withdraw pulls from ruin
    let tick2 = vec![
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(10),
                action: CreepAction::Transfer {
                    target: ObjId::from_u64(2),
                    resource: ResourceType::Energy,
                    amount: Some(25),
                },
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(11),
                action: CreepAction::Withdraw {
                    target: ObjId::from_u64(7),
                    resource: ResourceType::Energy,
                    amount: None,
                },
            },
        ),
    ];

    assert_parity(&room, 100, &[tick1, tick2]);
}

#[test]
fn diff_work_build_complete_repair_dismantle_and_trample() {
    let mut terrain = Terrain::plain();
    // Swamp at (20,20) so built road gets 5x hits (25,000)!
    terrain.set(Pos::new(20, 20).unwrap(), TileTerrain::Swamp);
    let mut room = RoomState::empty("W1N1".parse().unwrap(), terrain);
    room.structures.push(make_controller(1, Pos::new(5, 5).unwrap(), Some(U1), 3, None));

    // Nearly complete road construction site on swamp (progress 1495/1500)
    room.sites.push(ConstructionSite {
        id: ObjId::from_u64(2),
        pos: Pos::new(20, 20).unwrap(),
        owner: U1,
        structure_type: StructureType::Road,
        progress: 1495,
        progress_total: 1500,
        name: None,
    });

    // Site at (25,25) with progress 51 that U2 enemy will trample -> drops floor(51/2)=25 energy (decays to 24!)
    room.sites.push(ConstructionSite {
        id: ObjId::from_u64(3),
        pos: Pos::new(25, 25).unwrap(),
        owner: U1,
        structure_type: StructureType::Extension,
        progress: 51,
        progress_total: 3000,
        name: None,
    });

    // Damaged road at (21,21) for repair
    room.structures.push(Structure {
        id: ObjId::from_u64(4),
        pos: Pos::new(21, 21).unwrap(),
        owner: None,
        hits: 4750,
        hits_max: 5000,
        store: Store::default(),
        off: false,
        data: StructureData::Road { next_decay_time: 500 },
    });

    // Hostile extension at (30,30) with 40 hits and 50 energy -> dismantle destroys it & spawns Ruin with 50 energy!
    let mut ext_store = Store::with_resource_capacity(ResourceType::Energy, 50);
    ext_store.add(ResourceType::Energy, 50);
    room.structures.push(Structure {
        id: ObjId::from_u64(5),
        pos: Pos::new(30, 30).unwrap(),
        owner: Some(U2),
        hits: 40,
        hits_max: 1000,
        store: ext_store,
        off: false,
        data: StructureData::Extension,
    });

    let mut builder = Creep::new(
        ObjId::from_u64(10),
        "bld",
        U1,
        Pos::new(20, 21).unwrap(),
        &[BodyPartType::Work, BodyPartType::Work, BodyPartType::Carry, BodyPartType::Move],
    );
    builder.store.add(ResourceType::Energy, 50);
    builder.age_time = Some(1000);

    let mut repairer = Creep::new(
        ObjId::from_u64(11),
        "rep",
        U1,
        Pos::new(22, 21).unwrap(),
        &[BodyPartType::Work, BodyPartType::Work, BodyPartType::Carry, BodyPartType::Move],
    );
    repairer.store.add(ResourceType::Energy, 50);
    repairer.age_time = Some(1000);

    let mut dismantler = Creep::new(
        ObjId::from_u64(12),
        "dism",
        U1,
        Pos::new(30, 31).unwrap(),
        &[BodyPartType::Work, BodyPartType::Work, BodyPartType::Carry, BodyPartType::Move],
    );
    dismantler.age_time = Some(1000);

    let mut trampler = Creep::new(
        ObjId::from_u64(13),
        "tramp",
        U2,
        Pos::new(24, 25).unwrap(),
        &[BodyPartType::Move],
    );
    trampler.age_time = Some(1000);

    room.creeps.extend([builder, repairer, dismantler, trampler]);

    let tick1 = vec![
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(10),
                action: CreepAction::Build(ObjId::from_u64(2)),
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(11),
                action: CreepAction::Repair(ObjId::from_u64(4)),
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(12),
                action: CreepAction::Dismantle(ObjId::from_u64(5)),
            },
        ),
        (
            U2,
            Intent::Creep {
                actor: ObjId::from_u64(13),
                action: CreepAction::Move(Direction::Right),
            },
        ),
    ];

    assert_parity(&room, 100, &[tick1]);
}

#[test]
fn diff_controller_upgrade_levelup_reserve_attack_and_downgrade() {
    // Part A: RCL 1 -> RCL 2 level-up, then enemy attackController sets upgradeBlocked + cuts downgradeTime
    let mut room = RoomState::empty("W1N1".parse().unwrap(), Terrain::plain());
    room.structures.push(Structure {
        id: ObjId::from_u64(1),
        pos: Pos::new(20, 20).unwrap(),
        owner: Some(U1),
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::Controller {
            level: 1,
            progress: 198,
            downgrade_time: Some(20_100),
            safe_mode: None,
            safe_mode_available: 0,
            safe_mode_cooldown: None,
            upgrade_blocked: None,
            reservation: None,
            sign: None,
        },
    });

    let mut upgrader = Creep::new(
        ObjId::from_u64(10),
        "upg",
        U1,
        Pos::new(20, 22).unwrap(),
        &[
            BodyPartType::Work,
            BodyPartType::Work,
            BodyPartType::Work,
            BodyPartType::Work,
            BodyPartType::Work,
            BodyPartType::Carry,
            BodyPartType::Move,
        ],
    );
    upgrader.store.add(ResourceType::Energy, 50);
    upgrader.age_time = Some(1000);

    let mut attacker = Creep::new(
        ObjId::from_u64(11),
        "atk",
        U2,
        Pos::new(20, 19).unwrap(),
        &[BodyPartType::Claim, BodyPartType::Claim, BodyPartType::Move],
    );
    attacker.age_time = Some(600);

    room.creeps.extend([upgrader, attacker]);

    let tick1 = vec![(
        U1,
        Intent::Creep {
            actor: ObjId::from_u64(10),
            action: CreepAction::UpgradeController(ObjId::from_u64(1)),
        },
    )];
    // Tick 2: U2 attacks controller -> downgradeTime -= 600, upgradeBlocked = 101 + 1000 = 1101
    let tick2 = vec![(
        U2,
        Intent::Creep {
            actor: ObjId::from_u64(11),
            action: CreepAction::AttackController(ObjId::from_u64(1)),
        },
    )];
    // Tick 3: upgradeBlocked rejects upgrade (InvalidTarget) & second attack (Tired)
    let tick3 = vec![
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(10),
                action: CreepAction::UpgradeController(ObjId::from_u64(1)),
            },
        ),
        (
            U2,
            Intent::Creep {
                actor: ObjId::from_u64(11),
                action: CreepAction::AttackController(ObjId::from_u64(1)),
            },
        ),
    ];
    assert_parity(&room, 100, &[tick1, tick2, tick3]);

    // Part B: Neutral controller reserve + enemy attackController reducing reservation
    let mut neutral = RoomState::empty("W2N1".parse().unwrap(), Terrain::plain());
    neutral.structures.push(Structure {
        id: ObjId::from_u64(1),
        pos: Pos::new(20, 20).unwrap(),
        owner: None,
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::Controller {
            level: 0,
            progress: 0,
            downgrade_time: None,
            safe_mode: None,
            safe_mode_available: 0,
            safe_mode_cooldown: None,
            upgrade_blocked: None,
            reservation: Some(Reservation { user: U1, end_time: 150 }),
            sign: None,
        },
    });
    let mut reserver = Creep::new(
        ObjId::from_u64(10),
        "res",
        U1,
        Pos::new(20, 21).unwrap(),
        &[BodyPartType::Claim, BodyPartType::Claim, BodyPartType::Move],
    );
    reserver.age_time = Some(600);
    let mut unreserver = Creep::new(
        ObjId::from_u64(11),
        "unres",
        U2,
        Pos::new(20, 19).unwrap(),
        &[BodyPartType::Claim, BodyPartType::Move],
    );
    unreserver.age_time = Some(600);
    neutral.creeps.extend([reserver, unreserver]);

    let r_tick1 = vec![
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(10),
                action: CreepAction::ReserveController(ObjId::from_u64(1)),
            },
        ),
        (
            U2,
            Intent::Creep {
                actor: ObjId::from_u64(11),
                action: CreepAction::AttackController(ObjId::from_u64(1)),
            },
        ),
    ];
    assert_parity(&neutral, 100, &[r_tick1]);
}

fn make_tower(id: u64, pos: Pos, owner: UserId, energy: u32) -> Structure {
    let mut store = Store::with_resource_capacity(ResourceType::Energy, TOWER_CAPACITY);
    store.add(ResourceType::Energy, energy);
    Structure {
        id: ObjId::from_u64(id),
        pos,
        owner: Some(owner),
        hits: TOWER_HITS,
        hits_max: TOWER_HITS,
        store,
        off: false,
        data: StructureData::Tower,
    }
}

fn make_link(id: u64, pos: Pos, owner: UserId, energy: u32, cooldown: u16) -> Structure {
    let mut store = Store::with_resource_capacity(ResourceType::Energy, LINK_CAPACITY);
    store.add(ResourceType::Energy, energy);
    Structure {
        id: ObjId::from_u64(id),
        pos,
        owner: Some(owner),
        hits: LINK_HITS,
        hits_max: LINK_HITS,
        store,
        off: false,
        data: StructureData::Link { cooldown },
    }
}

#[test]
fn diff_tower_attack_heal_repair_falloff_and_priority() {
    let mut room = RoomState::empty("W1N1".parse().unwrap(), Terrain::plain());
    // RCL 5 allows 2 towers; a 3rd farther tower is inactive (RclNotEnough)
    room.structures.push(make_controller(1, Pos::new(5, 5).unwrap(), Some(U1), 5, None));
    room.structures.push(make_tower(2, Pos::new(10, 10).unwrap(), U1, 500));
    room.structures.push(make_tower(3, Pos::new(12, 10).unwrap(), U1, 500));
    room.structures.push(make_tower(4, Pos::new(40, 40).unwrap(), U1, 500));
    room.structures.push(Structure {
        id: ObjId::from_u64(5),
        pos: Pos::new(22, 10).unwrap(),
        owner: None,
        hits: 3000,
        hits_max: 5000,
        store: Store::default(),
        off: false,
        data: StructureData::Road { next_decay_time: 500 },
    });

    // Enemy at range 5 from tower 2 (full 600 dmg!)
    let mut foe_near = Creep::new(
        ObjId::from_u64(10),
        "foeNear",
        U2,
        Pos::new(15, 10).unwrap(),
        &[
            BodyPartType::Tough,
            BodyPartType::Tough,
            BodyPartType::Tough,
            BodyPartType::Tough,
            BodyPartType::Tough,
            BodyPartType::Tough,
            BodyPartType::Move,
        ],
    );
    foe_near.age_time = Some(1000);

    // Enemy at range 25 from tower 2 (clamped to 20 -> 150 dmg!)
    let mut foe_far = Creep::new(
        ObjId::from_u64(11),
        "foeFar",
        U2,
        Pos::new(35, 10).unwrap(),
        &[BodyPartType::Tough, BodyPartType::Move],
    );
    foe_far.age_time = Some(1000);

    // Damaged friendly creep at range 12 from tower 3 -> healed (priority beats attack!)
    let mut hurt_ally = Creep::new(
        ObjId::from_u64(12),
        "ally",
        U1,
        Pos::new(24, 10).unwrap(),
        &[BodyPartType::Tough, BodyPartType::Tough, BodyPartType::Tough, BodyPartType::Move],
    );
    hurt_ally.hits = 100;
    hurt_ally.body[0].hits = 0;
    hurt_ally.body[1].hits = 0;
    hurt_ally.body[2].hits = 0;
    hurt_ally.body[3].hits = 100;
    hurt_ally.age_time = Some(1000);

    room.creeps.extend([foe_near, foe_far, hurt_ally]);

    // Tick 1: tower 2 attacks near foe (600); tower 3 issues heal + attack (heal wins!); tower 4 is inactive (RclNotEnough)
    let tick1 = vec![
        (
            U1,
            Intent::Tower {
                actor: ObjId::from_u64(2),
                action: TowerAction::Attack(ObjId::from_u64(10)),
            },
        ),
        (
            U1,
            Intent::Tower {
                actor: ObjId::from_u64(3),
                action: TowerAction::Attack(ObjId::from_u64(11)),
            },
        ),
        (
            U1,
            Intent::Tower {
                actor: ObjId::from_u64(3),
                action: TowerAction::Heal(ObjId::from_u64(12)),
            },
        ),
        (
            U1,
            Intent::Tower {
                actor: ObjId::from_u64(4),
                action: TowerAction::Attack(ObjId::from_u64(11)),
            },
        ),
    ];
    // Tick 2: tower 2 attacks far foe (150); tower 3 repairs road at range 10
    let tick2 = vec![
        (
            U1,
            Intent::Tower {
                actor: ObjId::from_u64(2),
                action: TowerAction::Attack(ObjId::from_u64(11)),
            },
        ),
        (
            U1,
            Intent::Tower {
                actor: ObjId::from_u64(3),
                action: TowerAction::Repair(ObjId::from_u64(5)),
            },
        ),
    ];

    assert_parity(&room, 100, &[tick1, tick2]);
}

#[test]
fn diff_link_transfer_loss_cooldown_and_rampart_set_public() {
    let mut room = RoomState::empty("W1N1".parse().unwrap(), Terrain::plain());
    room.structures.push(make_controller(1, Pos::new(5, 5).unwrap(), Some(U1), 5, None));
    room.structures.push(make_link(2, Pos::new(10, 10).unwrap(), U1, 400, 0));
    room.structures.push(make_link(3, Pos::new(16, 10).unwrap(), U1, 100, 0));
    room.structures.push(Structure {
        id: ObjId::from_u64(4),
        pos: Pos::new(20, 20).unwrap(),
        owner: Some(U1),
        hits: 50_000,
        hits_max: 10_000_000,
        store: Store::default(),
        off: false,
        data: StructureData::Rampart { is_public: false, next_decay_time: 500 },
    });

    let mut enemy = Creep::new(
        ObjId::from_u64(10),
        "foe",
        U2,
        Pos::new(19, 20).unwrap(),
        &[BodyPartType::Move],
    );
    enemy.age_time = Some(1000);
    room.creeps.push(enemy);

    // Tick 1: link 2 -> link 3 (dist 6, amount 350 -> loss ceil(10.5)=11, cooldown = 6-1 = 5); rampart setPublic(true)
    let tick1 = vec![
        (
            U1,
            Intent::LinkTransfer {
                actor: ObjId::from_u64(2),
                target: ObjId::from_u64(3),
                amount: Some(350),
            },
        ),
        (U1, Intent::SetPublic { actor: ObjId::from_u64(4), is_public: true }),
    ];
    // Tick 2: link 2 transfer returns ERR_TIRED; enemy steps onto now-public rampart!
    let tick2 = vec![
        (
            U1,
            Intent::LinkTransfer {
                actor: ObjId::from_u64(2),
                target: ObjId::from_u64(3),
                amount: Some(10),
            },
        ),
        (
            U2,
            Intent::Creep {
                actor: ObjId::from_u64(10),
                action: CreepAction::Move(Direction::Right),
            },
        ),
    ];

    assert_parity(&room, 100, &[tick1, tick2]);
}

#[test]
fn diff_spawn_renew_recycle_and_creep_pull_chain() {
    let mut room = RoomState::empty("W1N1".parse().unwrap(), Terrain::plain());
    room.structures.push(make_controller(1, Pos::new(5, 5).unwrap(), Some(U1), 3, None));
    room.structures.push(make_spawn(2, Pos::new(25, 25).unwrap(), U1, "Spawn1", 250, false));
    room.structures.push(make_spawn(3, Pos::new(30, 25).unwrap(), U1, "Spawn2", 250, false));

    let mut c_renew = Creep::new(
        ObjId::from_u64(10),
        "renewMe",
        U1,
        Pos::new(25, 26).unwrap(),
        &[BodyPartType::Work, BodyPartType::Carry, BodyPartType::Move],
    );
    c_renew.age_time = Some(500);

    let mut c_recycle = Creep::new(
        ObjId::from_u64(11),
        "recMe",
        U1,
        Pos::new(30, 26).unwrap(),
        &[BodyPartType::Work, BodyPartType::Move],
    );
    c_recycle.age_time = Some(850);
    c_recycle.store.add(ResourceType::Energy, 0);

    // Puller (4 MOVE) pulls a 0-MOVE heavy creep (3 WORK) onto (11,10) while puller moves to (12,10)!
    let mut puller = Creep::new(
        ObjId::from_u64(12),
        "puller",
        U1,
        Pos::new(11, 10).unwrap(),
        &[BodyPartType::Move, BodyPartType::Move, BodyPartType::Move, BodyPartType::Move],
    );
    puller.age_time = Some(1000);

    let mut heavy = Creep::new(
        ObjId::from_u64(13),
        "heavy",
        U1,
        Pos::new(10, 10).unwrap(),
        &[BodyPartType::Work, BodyPartType::Work, BodyPartType::Work],
    );
    heavy.age_time = Some(1000);

    room.creeps.extend([c_renew, c_recycle, puller, heavy]);

    let tick1 = vec![
        (
            U1,
            Intent::Spawn {
                actor: ObjId::from_u64(2),
                action: SpawnAction::RenewCreep(ObjId::from_u64(10)),
            },
        ),
        (
            U1,
            Intent::Spawn {
                actor: ObjId::from_u64(3),
                action: SpawnAction::RecycleCreep(ObjId::from_u64(11)),
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(12),
                action: CreepAction::Pull(ObjId::from_u64(13)),
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(12),
                action: CreepAction::Move(Direction::Right),
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(13),
                action: CreepAction::MoveToCreep(ObjId::from_u64(12)),
            },
        ),
    ];

    assert_parity(&room, 100, &[tick1]);
}

fn make_lab(
    id: u64,
    pos: Pos,
    owner: UserId,
    energy: u32,
    mineral: Option<(ResourceType, u32)>,
) -> Structure {
    let mut store = Store::with_resource_capacity(ResourceType::Energy, LAB_ENERGY_CAPACITY);
    store.add(ResourceType::Energy, energy);
    if let Some((res, amt)) = mineral {
        store.set_resource_capacity(res, LAB_MINERAL_CAPACITY);
        store.add(res, amt);
    }
    Structure {
        id: ObjId::from_u64(id),
        pos,
        owner: Some(owner),
        hits: LAB_HITS,
        hits_max: LAB_HITS,
        store,
        off: false,
        data: StructureData::Lab { cooldown_time: 0 },
    }
}

#[test]
fn diff_lab_reactions_boost_unboost_and_boosted_combat() {
    let mut room = RoomState::empty("W1N1".parse().unwrap(), Terrain::plain());
    room.structures.push(make_controller(1, Pos::new(5, 5).unwrap(), Some(U1), 6, None));
    // 3 labs within range 2: lab 2 (U), lab 3 (H), lab 4 (empty output -> UH!)
    room.structures.push(make_lab(
        2,
        Pos::new(10, 10).unwrap(),
        U1,
        2000,
        Some((ResourceType::Utrium, 100)),
    ));
    room.structures.push(make_lab(
        3,
        Pos::new(12, 10).unwrap(),
        U1,
        2000,
        Some((ResourceType::Hydrogen, 100)),
    ));
    room.structures.push(make_lab(4, Pos::new(11, 11).unwrap(), U1, 2000, None));
    // Boost labs (need RCL 7 for 6 labs)
    if let Some(ctrl) = room.structure_mut(ObjId::from_u64(1))
        && let StructureData::Controller { ref mut level, .. } = ctrl.data
    {
        *level = 7;
    }
    room.structures.push(make_lab(
        5,
        Pos::new(15, 10).unwrap(),
        U1,
        2000,
        Some((ResourceType::CatalyzedUtriumAcid, 90)),
    ));
    room.structures.push(make_lab(
        6,
        Pos::new(18, 10).unwrap(),
        U1,
        2000,
        Some((ResourceType::CatalyzedGhodiumAlkalide, 90)),
    ));

    // U1 fighter adjacent to lab 5 (XUH2O boosts ATTACK 4x!)
    let mut fighter = Creep::new(
        ObjId::from_u64(10),
        "f",
        U1,
        Pos::new(16, 10).unwrap(),
        &[BodyPartType::Attack, BodyPartType::Attack, BodyPartType::Move],
    );
    fighter.age_time = Some(1000);

    // U2 tank adjacent to fighter (17, 10), pre-boosted with XGHO2 on 2 TOUGH parts (0.3x damage!)
    let mut tank = Creep::new(
        ObjId::from_u64(11),
        "tank",
        U2,
        Pos::new(17, 10).unwrap(),
        &[BodyPartType::Tough, BodyPartType::Tough, BodyPartType::Move, BodyPartType::Move],
    );
    tank.body[0].boost = Some(ResourceType::CatalyzedGhodiumAlkalide);
    tank.body[1].boost = Some(ResourceType::CatalyzedGhodiumAlkalide);
    tank.age_time = Some(1000);

    // U1 creep adjacent to lab 6 to boost 1 TOUGH part, then unboost next tick!
    let mut tester = Creep::new(
        ObjId::from_u64(12),
        "tst",
        U1,
        Pos::new(19, 10).unwrap(),
        &[BodyPartType::Tough, BodyPartType::Tough, BodyPartType::Move],
    );
    tester.age_time = Some(1000);

    room.creeps.extend([fighter, tank, tester]);

    // Tick 1: lab 4 runs U + H -> UH; lab 5 boosts fighter's 2 ATTACK parts; lab 6 boosts 1 TOUGH on tester
    let tick1 = vec![
        (
            U1,
            Intent::Lab {
                actor: ObjId::from_u64(4),
                action: LabAction::RunReaction {
                    lab1: ObjId::from_u64(2),
                    lab2: ObjId::from_u64(3),
                },
            },
        ),
        (
            U1,
            Intent::Lab {
                actor: ObjId::from_u64(5),
                action: LabAction::BoostCreep {
                    target: ObjId::from_u64(10),
                    body_parts_count: None,
                },
            },
        ),
        (
            U1,
            Intent::Lab {
                actor: ObjId::from_u64(6),
                action: LabAction::BoostCreep {
                    target: ObjId::from_u64(12),
                    body_parts_count: Some(1),
                },
            },
        ),
    ];

    // Tick 2: boosted fighter attacks XGHO2 tank (240 raw -> reduced by 0.3x tough!); lab 6 unboosts tester!
    let tick2 = vec![
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(10),
                action: CreepAction::Attack(ObjId::from_u64(11)),
            },
        ),
        (
            U1,
            Intent::Lab {
                actor: ObjId::from_u64(6),
                action: LabAction::UnboostCreep(ObjId::from_u64(12)),
            },
        ),
    ];

    assert_parity(&room, 100, &[tick1, tick2]);
}

#[test]
fn diff_mineral_extractor_harvest_and_boosted_work() {
    let mut terrain = Terrain::plain();
    terrain.set(Pos::new(21, 20).unwrap(), TileTerrain::Swamp);
    let mut room = RoomState::empty("W1N1".parse().unwrap(), terrain);
    room.structures.push(make_controller(1, Pos::new(5, 5).unwrap(), Some(U1), 6, None));
    room.minerals.push(Mineral {
        id: ObjId::from_u64(2),
        pos: Pos::new(15, 15).unwrap(),
        mineral_type: ResourceType::Hydrogen,
        amount: 5000,
        density: 2,
        next_regeneration_time: None,
    });
    room.structures.push(Structure {
        id: ObjId::from_u64(3),
        pos: Pos::new(15, 15).unwrap(),
        owner: Some(U1),
        hits: EXTRACTOR_HITS,
        hits_max: EXTRACTOR_HITS,
        store: Store::default(),
        off: false,
        data: StructureData::Extractor { cooldown: 0 },
    });

    // Mineral miner with UO-boosted WORK (3x) and ZO-boosted MOVE (2x fatigue cooldown)
    let mut miner = Creep::new(
        ObjId::from_u64(10),
        "min",
        U1,
        Pos::new(15, 16).unwrap(),
        &[BodyPartType::Work, BodyPartType::Carry, BodyPartType::Move],
    );
    miner.body[0].boost = Some(ResourceType::UtriumOxide);
    miner.body[2].boost = Some(ResourceType::ZynthiumOxide);
    miner.age_time = Some(1000);

    // Boosted swamp runner (1 WORK + 1 ZO-boosted MOVE -> 10 fatigue - 4 cooldown = 6 fatigue!)
    let mut runner = Creep::new(
        ObjId::from_u64(11),
        "run",
        U1,
        Pos::new(20, 20).unwrap(),
        &[BodyPartType::Work, BodyPartType::Move],
    );
    runner.body[1].boost = Some(ResourceType::ZynthiumOxide);
    runner.age_time = Some(1000);

    room.creeps.extend([miner, runner]);

    let tick1 = vec![
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(10),
                action: CreepAction::Harvest(ObjId::from_u64(2)),
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(11),
                action: CreepAction::Move(Direction::Right),
            },
        ),
    ];
    // Tick 2: extractor is on cooldown (5) -> harvest returns ERR_TIRED!
    let tick2 = vec![(
        U1,
        Intent::Creep {
            actor: ObjId::from_u64(10),
            action: CreepAction::Harvest(ObjId::from_u64(2)),
        },
    )];

    assert_parity(&room, 100, &[tick1, tick2]);
}

#[test]
fn diff_room_intents_sites_destroy_and_controller_safemode_unclaim_sign() {
    let mut terrain = Terrain::plain();
    terrain.set(Pos::new(15, 15).unwrap(), TileTerrain::Swamp);
    let mut room = RoomState::empty("W1N1".parse().unwrap(), terrain);
    room.structures.push(Structure {
        id: ObjId::from_u64(1),
        pos: Pos::new(10, 10).unwrap(),
        owner: Some(U1),
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::Controller {
            level: 3,
            progress: 0,
            downgrade_time: Some(20_100),
            safe_mode: None,
            safe_mode_available: 2,
            safe_mode_cooldown: None,
            upgrade_blocked: None,
            reservation: None,
            sign: None,
        },
    });
    room.structures.push(make_extension(2, Pos::new(20, 20).unwrap(), U1, 50));
    room.sites.push(ConstructionSite {
        id: ObjId::from_u64(3),
        pos: Pos::new(22, 22).unwrap(),
        owner: U1,
        structure_type: StructureType::Road,
        progress: 40,
        progress_total: 300,
        name: None,
    });

    let mut signer = Creep::new(
        ObjId::from_u64(10),
        "sig",
        U1,
        Pos::new(10, 11).unwrap(),
        &[BodyPartType::Move],
    );
    signer.age_time = Some(1000);
    room.creeps.push(signer);

    // Tick 1: create road site on swamp (1500), remove site 3 (drops 20 -> decays to 19),
    // destroy extension 2 (spawns Ruin with 50 energy), sign controller, activateSafeMode!
    let tick1 = vec![
        (
            U1,
            Intent::Room(RoomAction::CreateConstructionSite {
                pos: Pos::new(15, 15).unwrap(),
                structure_type: StructureType::Road,
                name: None,
            }),
        ),
        (U1, Intent::Room(RoomAction::RemoveConstructionSite(ObjId::from_u64(3)))),
        (U1, Intent::Room(RoomAction::DestroyStructure(ObjId::from_u64(2)))),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(10),
                action: CreepAction::SignController {
                    target: ObjId::from_u64(1),
                    text: "overtick".into(),
                },
            },
        ),
        (
            U1,
            Intent::Controller {
                actor: ObjId::from_u64(1),
                action: ControllerAction::ActivateSafeMode,
            },
        ),
    ];

    // Tick 2: unclaim controller -> resets level/owner/progress/safeMode
    let tick2 = vec![(
        U1,
        Intent::Controller { actor: ObjId::from_u64(1), action: ControllerAction::Unclaim },
    )];

    assert_parity(&room, 100, &[tick1, tick2]);
}

#[test]
fn diff_power_spawn_and_factory_production() {
    let mut room = RoomState::empty("W0N0".parse().unwrap(), Terrain::plain());
    room.structures.push(Structure {
        id: ObjId::from_u64(1),
        pos: Pos::new(10, 10).unwrap(),
        owner: Some(U1),
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::Controller {
            level: 8,
            progress: 0,
            downgrade_time: Some(200_100),
            safe_mode: None,
            safe_mode_available: 1,
            safe_mode_cooldown: None,
            upgrade_blocked: None,
            reservation: None,
            sign: None,
        },
    });

    let mut ps_store =
        Store::with_capacities(overtick_types::StoreCapacity::PerResource(smallvec::smallvec![
            (ResourceType::Energy, POWER_SPAWN_ENERGY_CAPACITY),
            (ResourceType::Power, POWER_SPAWN_POWER_CAPACITY),
        ]));
    ps_store.add_unchecked(ResourceType::Energy, 120);
    ps_store.add_unchecked(ResourceType::Power, 3);
    room.structures.push(Structure {
        id: ObjId::from_u64(2),
        pos: Pos::new(12, 10).unwrap(),
        owner: Some(U1),
        hits: POWER_SPAWN_HITS,
        hits_max: POWER_SPAWN_HITS,
        store: ps_store,
        off: false,
        data: StructureData::PowerSpawn,
    });

    let mut fac_store = Store::with_general_capacity(FACTORY_CAPACITY);
    fac_store.add_unchecked(ResourceType::Energy, 1000);
    fac_store.add_unchecked(ResourceType::Utrium, 500);
    room.structures.push(Structure {
        id: ObjId::from_u64(3),
        pos: Pos::new(14, 10).unwrap(),
        owner: Some(U1),
        hits: FACTORY_HITS,
        hits_max: FACTORY_HITS,
        store: fac_store,
        off: false,
        data: StructureData::Factory { level: 0, cooldown_time: 0 },
    });

    // Tick 1: processPower (120->70 energy, 3->2 power), factory invalid Power (InvalidArgs),
    // level-1 Composite on level-0 factory (InvalidTarget), and valid Battery (600 energy -> 50 battery, cd +10)
    let tick1 = vec![
        (U1, Intent::ProcessPower { actor: ObjId::from_u64(2) }),
        (U1, Intent::FactoryProduce { actor: ObjId::from_u64(3), resource: ResourceType::Power }),
        (
            U1,
            Intent::FactoryProduce { actor: ObjId::from_u64(3), resource: ResourceType::Composite },
        ),
        (U1, Intent::FactoryProduce { actor: ObjId::from_u64(3), resource: ResourceType::Battery }),
    ];
    // Tick 2: processPower again (70->20 energy, 2->1 power), factory on cooldown -> Tired
    let tick2 = vec![
        (U1, Intent::ProcessPower { actor: ObjId::from_u64(2) }),
        (
            U1,
            Intent::FactoryProduce { actor: ObjId::from_u64(3), resource: ResourceType::UtriumBar },
        ),
    ];
    // Tick 3: processPower fails NotEnough (only 20 energy left)
    let tick3 = vec![(U1, Intent::ProcessPower { actor: ObjId::from_u64(2) })];

    assert_parity(&room, 100, &[tick1, tick2, tick3]);
}

#[test]
fn diff_nuker_launch_and_nuke_detonation_impact() {
    let mut room = RoomState::empty("W0N0".parse().unwrap(), Terrain::plain());
    room.structures.push(Structure {
        id: ObjId::from_u64(1),
        pos: Pos::new(10, 10).unwrap(),
        owner: Some(U1),
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::Controller {
            level: 8,
            progress: 0,
            downgrade_time: Some(200_100),
            safe_mode: Some(5000),
            safe_mode_available: 1,
            safe_mode_cooldown: Some(10_000),
            upgrade_blocked: None,
            reservation: None,
            sign: None,
        },
    });
    let mut nuker_store =
        Store::with_capacities(overtick_types::StoreCapacity::PerResource(smallvec::smallvec![
            (ResourceType::Energy, NUKER_ENERGY_CAPACITY),
            (ResourceType::Ghodium, NUKER_GHODIUM_CAPACITY),
        ]));
    nuker_store.add_unchecked(ResourceType::Energy, NUKER_ENERGY_CAPACITY);
    nuker_store.add_unchecked(ResourceType::Ghodium, NUKER_GHODIUM_CAPACITY);
    room.structures.push(Structure {
        id: ObjId::from_u64(2),
        pos: Pos::new(12, 10).unwrap(),
        owner: Some(U1),
        hits: NUKER_HITS,
        hits_max: NUKER_HITS,
        store: nuker_store,
        off: false,
        data: StructureData::Nuker { cooldown_time: 0 },
    });

    // Spawn at (25, 25) protected by a 12M-HP Rampart (center takes 10M -> rampart survives at 2M, spawn unharmed)
    let mut spawn_store =
        Store::with_resource_capacity(ResourceType::Energy, SPAWN_ENERGY_CAPACITY);
    spawn_store.add_unchecked(ResourceType::Energy, 300);
    room.structures.push(Structure {
        id: ObjId::from_u64(3),
        pos: Pos::new(25, 25).unwrap(),
        owner: Some(U1),
        hits: SPAWN_HITS,
        hits_max: SPAWN_HITS,
        store: spawn_store,
        off: false,
        data: StructureData::Spawn { name: "S1".into(), spawning: None },
    });
    room.structures.push(Structure {
        id: ObjId::from_u64(4),
        pos: Pos::new(25, 25).unwrap(),
        owner: Some(U1),
        hits: 12_000_000,
        hits_max: 300_000_000,
        store: Store::default(),
        off: false,
        data: StructureData::Rampart { is_public: false, next_decay_time: 200 },
    });
    // Storage at (26, 25) (range 1 splash = 5M) under a 4,995,000-HP Rampart -> 5000 overflow damages storage (10k -> 5k)!
    room.structures.push(Structure {
        id: ObjId::from_u64(5),
        pos: Pos::new(26, 25).unwrap(),
        owner: Some(U1),
        hits: STORAGE_HITS,
        hits_max: STORAGE_HITS,
        store: Store::with_general_capacity(STORAGE_CAPACITY),
        off: false,
        data: StructureData::Storage,
    });
    room.structures.push(Structure {
        id: ObjId::from_u64(6),
        pos: Pos::new(26, 25).unwrap(),
        owner: Some(U1),
        hits: 4_995_000,
        hits_max: 300_000_000,
        store: Store::default(),
        off: false,
        data: StructureData::Rampart { is_public: false, next_decay_time: 200 },
    });
    // Unshielded Tower at (27, 27) (range 2 splash = 5M) -> destroyed with NO Ruin!
    room.structures.push(Structure {
        id: ObjId::from_u64(7),
        pos: Pos::new(27, 27).unwrap(),
        owner: Some(U1),
        hits: TOWER_HITS,
        hits_max: TOWER_HITS,
        store: Store::with_resource_capacity(ResourceType::Energy, TOWER_CAPACITY),
        off: false,
        data: StructureData::Tower,
    });
    // Creep far away at (40, 40) -> STILL killed by room-wide nuke impact with NO Tombstone!
    let mut victim =
        Creep::new(ObjId::from_u64(8), "far", U1, Pos::new(40, 40).unwrap(), &[BodyPartType::Move]);
    victim.age_time = Some(1000);
    room.creeps.push(victim);

    // Construction site + dropped resource -> wiped by nuke!
    room.sites.push(ConstructionSite {
        id: ObjId::from_u64(9),
        pos: Pos::new(35, 35).unwrap(),
        owner: U1,
        structure_type: StructureType::Road,
        progress: 0,
        progress_total: 300,
        name: None,
    });
    room.resources.push(DroppedResource {
        id: ObjId::from_u64(10),
        pos: Pos::new(36, 36).unwrap(),
        resource_type: ResourceType::Energy,
        amount: 200,
    });

    // Incoming nuke scheduled to detonate on tick 101 (land_time = 102 -> detonates at 101, removed at 102!)
    room.nukes.push(Nuke {
        id: ObjId::from_u64(11),
        pos: Pos::new(25, 25).unwrap(),
        launch_room: "W1N0".parse().unwrap(),
        land_time: 102,
    });

    // Tick 100: out-of-range launchNuke -> NotInRange; valid launchNuke into W0N0 -> Ok (creates nuke & 100k cd)
    let tick100 = vec![
        (
            U1,
            Intent::LaunchNuke {
                actor: ObjId::from_u64(2),
                target_room: "W20N0".parse().unwrap(),
                target_pos: Pos::new(10, 10).unwrap(),
            },
        ),
        (
            U1,
            Intent::LaunchNuke {
                actor: ObjId::from_u64(2),
                target_room: "W0N0".parse().unwrap(),
                target_pos: Pos::new(30, 30).unwrap(),
            },
        ),
    ];
    // Tick 101 (detonation tick!): spawnCreep accepted synchronously by Game API, then cancelled by nukes/pretick!
    let tick101 = vec![(
        U1,
        Intent::Spawn {
            actor: ObjId::from_u64(3),
            action: SpawnAction::SpawnCreep {
                name: "doomed".into(),
                body: vec![BodyPartType::Move],
                directions: None,
                energy_structures: None,
            },
        },
    )];
    // Tick 102 (land_time): nuke object removed cleanly
    let tick102 = vec![];

    assert_parity(&room, 100, &[tick100, tick101, tick102]);
}

#[test]
fn diff_randomized_multi_tick_fuzzing() {
    // Deterministic SplitMix64 PRNG driving multi-user chaotic arena ticks against official @screeps/engine.
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        }

        fn pick(&mut self, n: usize) -> usize {
            (self.next() as usize) % n
        }
    }

    for seed in 0x5eed_0001u64..=0x5eed_000a {
        let mut rng = Rng(seed);
        let mut terrain = Terrain::plain();
        terrain.set(Pos::new(24, 24).unwrap(), TileTerrain::Swamp);
        terrain.set(Pos::new(26, 26).unwrap(), TileTerrain::Wall);
        let mut room = RoomState::empty("W0N0".parse().unwrap(), terrain);

        room.sources.push(Source {
            id: ObjId::from_u64(1),
            pos: Pos::new(23, 25).unwrap(),
            energy: 3000,
            energy_capacity: 3000,
            next_regeneration_time: None,
            invader_harvested: 0,
        });
        room.structures.push(Structure {
            id: ObjId::from_u64(2),
            pos: Pos::new(25, 23).unwrap(),
            owner: Some(U1),
            hits: 0,
            hits_max: 0,
            store: Store::default(),
            off: false,
            data: StructureData::Controller {
                level: 2,
                progress: 0,
                downgrade_time: Some(10_100),
                safe_mode: None,
                safe_mode_available: 1,
                safe_mode_cooldown: None,
                upgrade_blocked: None,
                reservation: None,
                sign: None,
            },
        });
        let mut cont_store = Store::with_general_capacity(CONTAINER_CAPACITY);
        cont_store.add_unchecked(ResourceType::Energy, 400);
        room.structures.push(Structure {
            id: ObjId::from_u64(3),
            pos: Pos::new(25, 25).unwrap(),
            owner: None,
            hits: CONTAINER_HITS - 500,
            hits_max: CONTAINER_HITS,
            store: cont_store,
            off: false,
            data: StructureData::Container { next_decay_time: 150 },
        });
        room.sites.push(ConstructionSite {
            id: ObjId::from_u64(4),
            pos: Pos::new(24, 26).unwrap(),
            owner: U1,
            structure_type: StructureType::Road,
            progress: 0,
            progress_total: 300,
            name: None,
        });

        let creep_specs = [
            (ObjId::from_u64(10), "a1", U1, Pos::new(24, 25).unwrap()),
            (ObjId::from_u64(11), "a2", U1, Pos::new(25, 24).unwrap()),
            (ObjId::from_u64(12), "b1", U2, Pos::new(26, 25).unwrap()),
            (ObjId::from_u64(13), "b2", U2, Pos::new(25, 26).unwrap()),
        ];
        for (id, name, owner, pos) in creep_specs {
            let mut c = Creep::new(
                id,
                name,
                owner,
                pos,
                &[
                    BodyPartType::Work,
                    BodyPartType::Carry,
                    BodyPartType::Attack,
                    BodyPartType::RangedAttack,
                    BodyPartType::Heal,
                    BodyPartType::Move,
                    BodyPartType::Move,
                ],
            );
            c.store.add_unchecked(ResourceType::Energy, 25);
            c.age_time = Some(1000);
            room.creeps.push(c);
        }

        let targets = [
            ObjId::from_u64(1),
            ObjId::from_u64(2),
            ObjId::from_u64(3),
            ObjId::from_u64(4),
            ObjId::from_u64(10),
            ObjId::from_u64(11),
            ObjId::from_u64(12),
            ObjId::from_u64(13),
        ];

        let mut all_ticks = Vec::new();
        for _tick in 0..12 {
            let mut batch = Vec::new();
            for &(actor, _, owner, _) in &creep_specs {
                // Issue 1 move + 2 random actions per creep to stress conflict pruning & simultaneous resolution.
                let mv = if rng.pick(6) == 0 {
                    CreepAction::MoveToCreep(targets[4 + rng.pick(4)])
                } else {
                    CreepAction::Move(Direction::ALL[rng.pick(Direction::ALL.len())])
                };
                batch.push((owner, Intent::Creep { actor, action: mv }));
                for _ in 0..2 {
                    let target = targets[rng.pick(targets.len())];
                    let action = match rng.pick(14) {
                        0 => CreepAction::Harvest(target),
                        1 => CreepAction::Attack(target),
                        2 => CreepAction::RangedAttack(target),
                        3 => CreepAction::RangedMassAttack,
                        4 => CreepAction::Heal(target),
                        5 => CreepAction::RangedHeal(target),
                        6 => CreepAction::Build(target),
                        7 => CreepAction::Repair(target),
                        8 => CreepAction::UpgradeController(target),
                        9 => CreepAction::Transfer {
                            target,
                            resource: ResourceType::Energy,
                            amount: Some(10),
                        },
                        10 => CreepAction::Withdraw {
                            target,
                            resource: ResourceType::Energy,
                            amount: Some(10),
                        },
                        11 => CreepAction::Dismantle(target),
                        12 => CreepAction::Drop { resource: ResourceType::Energy, amount: Some(5) },
                        _ => CreepAction::Pull(target),
                    };
                    batch.push((owner, Intent::Creep { actor, action }));
                }
            }
            all_ticks.push(batch);
        }

        assert_parity(&room, 100, &all_ticks);
    }
}

#[test]
fn diff_keeper_lair_and_source_keeper_ai() {
    let mut room = RoomState::empty("W0N0".parse().unwrap(), Terrain::plain());
    room.sources.push(Source {
        id: ObjId::from_u64(1),
        pos: Pos::new(20, 20).unwrap(),
        energy: 4000,
        energy_capacity: 4000,
        next_regeneration_time: None,
        invader_harvested: 0,
    });
    // Lair with next_spawn_time = 102 -> spawns exact 50-part Source Keeper at tick 101!
    room.structures.push(Structure {
        id: ObjId::from_u64(2),
        pos: Pos::new(21, 20).unwrap(),
        owner: Some(UserId::SOURCE_KEEPER),
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::KeeperLair { next_spawn_time: Some(102) },
    });
    // Second lair with no keeper and no timer -> schedules next_spawn_time = 100 + 300 = 400 on tick 100!
    room.structures.push(Structure {
        id: ObjId::from_u64(3),
        pos: Pos::new(35, 35).unwrap(),
        owner: Some(UserId::SOURCE_KEEPER),
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::KeeperLair { next_spawn_time: None },
    });
    // Two player creeps next to the spawned keeper at (21, 20):
    // range 1 + range 1 -> massDamage = 10 + 10 = 20 > 13 -> keeper uses melee (lowest hits) + rangedMassAttack!
    let mut p1 = Creep::new(
        ObjId::from_u64(10),
        "p1",
        U1,
        Pos::new(22, 20).unwrap(),
        &[BodyPartType::Tough, BodyPartType::Tough, BodyPartType::Move, BodyPartType::Move],
    );
    p1.hits = 350;
    p1.age_time = Some(1000);
    let mut p2 = Creep::new(
        ObjId::from_u64(11),
        "p2",
        U1,
        Pos::new(21, 21).unwrap(),
        &[BodyPartType::Tough, BodyPartType::Tough, BodyPartType::Move, BodyPartType::Move],
    );
    p2.hits = 400;
    p2.age_time = Some(1000);
    room.creeps.push(p1);
    room.creeps.push(p2);

    // Tick 100: lair 3 schedules timer (+300); tick 101: lair 2 spawns exact 50-part Keeper!
    assert_parity(&room, 100, &[vec![], vec![]]);

    // Also verify Source Keeper combat AI (known ID so EventLog objectId matches exact ID):
    let mut combat_room = room;
    let mut parts = Vec::with_capacity(50);
    parts.extend(std::iter::repeat_n(BodyPartType::Tough, 17));
    parts.extend(std::iter::repeat_n(BodyPartType::Move, 13));
    for _ in 0..10 {
        parts.push(BodyPartType::Attack);
        parts.push(BodyPartType::RangedAttack);
    }
    let mut keeper = Creep::new(
        ObjId::from_u64(50),
        format!("Keeper{}", ObjId::from_u64(2)),
        UserId::SOURCE_KEEPER,
        Pos::new(21, 20).unwrap(),
        &parts,
    );
    keeper.age_time = Some(1500);
    combat_room.creeps.push(keeper);
    assert_parity(&combat_room, 100, &[vec![]]);
}

#[test]
fn diff_invader_attacker_and_healer_ai() {
    let mut room = RoomState::empty("W0N0".parse().unwrap(), Terrain::plain());
    room.structures.push(Structure {
        id: ObjId::from_u64(1),
        pos: Pos::new(10, 10).unwrap(),
        owner: Some(U1),
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::Controller {
            level: 3,
            progress: 0,
            downgrade_time: Some(20_100),
            safe_mode: None,
            safe_mode_available: 1,
            safe_mode_cooldown: None,
            upgrade_blocked: None,
            reservation: None,
            sign: None,
        },
    });

    // Injured melee+ranged Invader adjacent to player target + Invader Healer adjacent to Invader.
    let mut inv_atk = Creep::new(
        ObjId::from_u64(10),
        "invAtk",
        UserId::INVADER,
        Pos::new(25, 25).unwrap(),
        &[BodyPartType::Attack, BodyPartType::RangedAttack, BodyPartType::Move, BodyPartType::Move],
    );
    inv_atk.hits = 350;
    inv_atk.age_time = Some(1000);

    let mut inv_heal = Creep::new(
        ObjId::from_u64(11),
        "invHeal",
        UserId::INVADER,
        Pos::new(24, 25).unwrap(),
        &[BodyPartType::Heal, BodyPartType::Move],
    );
    inv_heal.age_time = Some(1000);

    let mut player_creep = Creep::new(
        ObjId::from_u64(20),
        "def",
        U1,
        Pos::new(26, 25).unwrap(),
        &[BodyPartType::Tough, BodyPartType::Tough, BodyPartType::Move],
    );
    player_creep.age_time = Some(1000);

    room.creeps.push(inv_atk);
    room.creeps.push(inv_heal);
    room.creeps.push(player_creep);

    // 2 ticks: Invader attacker hits + shoots player creep; Invader healer heals injured attacker!
    assert_parity(&room, 100, &[vec![], vec![]]);
}

#[test]
fn diff_claim_controller_and_generate_safe_mode() {
    let mut room = RoomState::empty("W0N0".parse().unwrap(), Terrain::plain());
    let ctrl_id = ObjId::from_u64(1);
    room.structures.push(Structure {
        id: ctrl_id,
        pos: Pos::new(20, 20).unwrap(),
        owner: None,
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::Controller {
            level: 0,
            progress: 0,
            downgrade_time: None,
            safe_mode: None,
            safe_mode_available: 0,
            safe_mode_cooldown: None,
            upgrade_blocked: None,
            reservation: None,
            sign: None,
        },
    });

    let claimer_id = ObjId::from_u64(10);
    let mut claimer = Creep::new(
        claimer_id,
        "claimer",
        U1,
        Pos::new(21, 20).unwrap(),
        &[BodyPartType::Claim, BodyPartType::Carry, BodyPartType::Move],
    );
    claimer.age_time = Some(600);

    let g_carrier_id = ObjId::from_u64(11);
    let mut g_carrier = Creep::new(
        g_carrier_id,
        "ghodium",
        U1,
        Pos::new(20, 21).unwrap(),
        &[BodyPartType::Carry; 20],
    );
    g_carrier.store.add(ResourceType::Ghodium, 1000);
    g_carrier.age_time = Some(1000);

    room.creeps.push(claimer);
    room.creeps.push(g_carrier);

    // Tick 0: claimController succeeds; generateSafeMode on neutral controller fails or succeeds?
    // Test claim on tick 0, then generateSafeMode on tick 1 (and not-enough-G on tick 2).
    assert_parity(
        &room,
        100,
        &[
            vec![(
                U1,
                Intent::Creep { actor: claimer_id, action: CreepAction::ClaimController(ctrl_id) },
            )],
            vec![
                (
                    U1,
                    Intent::Creep {
                        actor: claimer_id,
                        action: CreepAction::ClaimController(ctrl_id),
                    },
                ),
                (
                    U1,
                    Intent::Creep {
                        actor: g_carrier_id,
                        action: CreepAction::GenerateSafeMode(ctrl_id),
                    },
                ),
            ],
            vec![(
                U1,
                Intent::Creep {
                    actor: g_carrier_id,
                    action: CreepAction::GenerateSafeMode(ctrl_id),
                },
            )],
        ],
    );
}

#[test]
fn diff_lab_reverse_reaction_and_spawn_set_directions() {
    let mut room = RoomState::empty("W0N0".parse().unwrap(), Terrain::plain());
    room.structures.push(Structure {
        id: ObjId::from_u64(1),
        pos: Pos::new(10, 10).unwrap(),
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

    let lab_src = ObjId::from_u64(20);
    let lab_out1 = ObjId::from_u64(21);
    let lab_out2 = ObjId::from_u64(22);

    let mut src_store = Store::with_resource_capacity(ResourceType::Energy, LAB_ENERGY_CAPACITY);
    src_store.set_resource_capacity(ResourceType::Hydroxide, LAB_MINERAL_CAPACITY);
    src_store.add(ResourceType::Hydroxide, 20);

    room.structures.push(Structure {
        id: lab_src,
        pos: Pos::new(20, 20).unwrap(),
        owner: Some(U1),
        hits: LAB_HITS,
        hits_max: LAB_HITS,
        store: src_store,
        off: false,
        data: StructureData::Lab { cooldown_time: 0 },
    });
    room.structures.push(Structure {
        id: lab_out1,
        pos: Pos::new(21, 20).unwrap(),
        owner: Some(U1),
        hits: LAB_HITS,
        hits_max: LAB_HITS,
        store: Store::with_resource_capacity(ResourceType::Energy, LAB_ENERGY_CAPACITY),
        off: false,
        data: StructureData::Lab { cooldown_time: 0 },
    });
    room.structures.push(Structure {
        id: lab_out2,
        pos: Pos::new(20, 21).unwrap(),
        owner: Some(U1),
        hits: LAB_HITS,
        hits_max: LAB_HITS,
        store: Store::with_resource_capacity(ResourceType::Energy, LAB_ENERGY_CAPACITY),
        off: false,
        data: StructureData::Lab { cooldown_time: 0 },
    });
    // Add PWR_OPERATE_LAB level 1 (+2 reaction amount -> 7 per reverseReaction)
    room.effects.insert(
        lab_src,
        SmallVec::from_slice(&[Effect { id: EffectId::PWR_OPERATE_LAB, level: 1, end_time: 500 }]),
    );

    let spawn_id = ObjId::from_u64(30);
    let mut spawn_store =
        Store::with_resource_capacity(ResourceType::Energy, SPAWN_ENERGY_CAPACITY);
    spawn_store.add(ResourceType::Energy, SPAWN_ENERGY_CAPACITY);
    room.structures.push(Structure {
        id: spawn_id,
        pos: Pos::new(30, 30).unwrap(),
        owner: Some(U1),
        hits: SPAWN_HITS,
        hits_max: SPAWN_HITS,
        store: spawn_store,
        off: false,
        data: StructureData::Spawn { name: "S1".into(), spawning: None },
    });

    let mut dirs = SmallVec::new();
    dirs.push(Direction::BottomRight);
    dirs.push(Direction::Right);
    dirs.push(Direction::BottomRight);

    // Tick 0: reverseReaction splits 7 OH -> 7 O + 7 H (or H + O) and Spawn starts 1-part creep (3 ticks).
    // Tick 1: reverseReaction is on cooldown (Tired); Spawn calls setDirections([BottomRight, Right, BottomRight]).
    // Tick 2-3: Creep is born onto BottomRight (31, 31)!
    assert_parity(
        &room,
        100,
        &[
            vec![
                (
                    U1,
                    Intent::Lab {
                        actor: lab_src,
                        action: LabAction::ReverseReaction { lab1: lab_out1, lab2: lab_out2 },
                    },
                ),
                (
                    U1,
                    Intent::Spawn {
                        actor: spawn_id,
                        action: SpawnAction::SpawnCreep {
                            name: "Scout".into(),
                            body: vec![BodyPartType::Move],
                            directions: None,
                            energy_structures: None,
                        },
                    },
                ),
            ],
            vec![
                (
                    U1,
                    Intent::Lab {
                        actor: lab_src,
                        action: LabAction::ReverseReaction { lab1: lab_out1, lab2: lab_out2 },
                    },
                ),
                (U1, Intent::Spawn { actor: spawn_id, action: SpawnAction::SetDirections(dirs) }),
            ],
            vec![],
            vec![],
        ],
    );
}

#[test]
fn diff_deposit_harvest_power_bank_hitback_and_portal_decay() {
    let mut room = RoomState::empty("W0N0".parse().unwrap(), Terrain::plain());

    // 1. Active deposit (pre-harvested to 2000 so cooldown = ceil(0.001 * 2005^1.2) = 10 > 1)
    let dep_id = ObjId::from_u64(1);
    room.deposits.push(Deposit {
        id: dep_id,
        pos: Pos::new(10, 10).unwrap(),
        deposit_type: ResourceType::Silicon,
        harvested: 2000,
        cooldown_time: 0,
        decay_time: 50_000,
    });
    // 2. Expiring deposit
    room.deposits.push(Deposit {
        id: ObjId::from_u64(2),
        pos: Pos::new(12, 10).unwrap(),
        deposit_type: ResourceType::Metal,
        harvested: 10,
        cooldown_time: 0,
        decay_time: 101,
    });

    let harvester_id = ObjId::from_u64(10);
    let mut harvester = Creep::new(
        harvester_id,
        "harv",
        U1,
        Pos::new(11, 10).unwrap(),
        &[
            BodyPartType::Work,
            BodyPartType::Work,
            BodyPartType::Work,
            BodyPartType::Work,
            BodyPartType::Work,
            BodyPartType::Carry,
            BodyPartType::Move,
        ],
    );
    harvester.age_time = Some(1000);
    room.creeps.push(harvester);

    // 3. Low-HP PowerBank (will take melee hit + rangedMassAttack and break into a Ruin!)
    let pb_id = ObjId::from_u64(3);
    let mut pb_store = Store::default();
    pb_store.add_unchecked(ResourceType::Power, 5000);
    room.structures.push(Structure {
        id: pb_id,
        pos: Pos::new(25, 25).unwrap(),
        owner: None,
        hits: 80,
        hits_max: POWER_BANK_HITS,
        store: pb_store,
        off: false,
        data: StructureData::PowerBank { decay_time: 5000 },
    });
    // 4. Expiring PowerBank (decays cleanly without spawning a Ruin)
    room.structures.push(Structure {
        id: ObjId::from_u64(4),
        pos: Pos::new(28, 25).unwrap(),
        owner: None,
        hits: POWER_BANK_HITS,
        hits_max: POWER_BANK_HITS,
        store: Store::default(),
        off: false,
        data: StructureData::PowerBank { decay_time: 101 },
    });

    let melee_id = ObjId::from_u64(11);
    let mut melee = Creep::new(
        melee_id,
        "melee",
        U1,
        Pos::new(24, 25).unwrap(),
        &[BodyPartType::Attack, BodyPartType::Attack, BodyPartType::Move],
    );
    melee.age_time = Some(1000);
    room.creeps.push(melee);

    let ranger_id = ObjId::from_u64(12);
    let mut ranger = Creep::new(
        ranger_id,
        "ranger",
        U1,
        Pos::new(26, 25).unwrap(),
        &[BodyPartType::RangedAttack, BodyPartType::RangedAttack, BodyPartType::Move],
    );
    ranger.age_time = Some(1000);
    room.creeps.push(ranger);

    // 5. Expiring Portal + adjacent ConstructedWall at (x+1, y+1)
    room.structures.push(Structure {
        id: ObjId::from_u64(5),
        pos: Pos::new(35, 35).unwrap(),
        owner: None,
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::Portal {
            destination_room: "W1N0".parse().unwrap(),
            destination_pos: Pos::new(20, 20).unwrap(),
            decay_time: Some(100),
            unstable_time: None,
        },
    });
    room.structures.push(Structure {
        id: ObjId::from_u64(6),
        pos: Pos::new(36, 36).unwrap(),
        owner: None,
        hits: 1000,
        hits_max: 300_000_000,
        store: Store::default(),
        off: false,
        data: StructureData::wall(),
    });

    // Tick 100: harvest deposit (sets cooldown & decay), melee + rangedMassAttack break PowerBank,
    //           expiring deposit & powerBank vanish.
    // Tick 101: harvest deposit returns Tired; portal (decay_time 100 < 101) vanishes + removes (36,36) wall!
    assert_parity(
        &room,
        100,
        &[
            vec![
                (U1, Intent::Creep { actor: harvester_id, action: CreepAction::Harvest(dep_id) }),
                (U1, Intent::Creep { actor: melee_id, action: CreepAction::Attack(pb_id) }),
                (U1, Intent::Creep { actor: ranger_id, action: CreepAction::RangedMassAttack }),
            ],
            vec![(U1, Intent::Creep { actor: harvester_id, action: CreepAction::Harvest(dep_id) })],
        ],
    );
}

#[test]
fn diff_fortified_wall_immunity() {
    let mut room = RoomState::empty("W0N0".parse().unwrap(), Terrain::plain());
    let wall_id = ObjId::from_u64(1);
    let rampart_id = ObjId::from_u64(2);
    room.structures.push(Structure {
        id: wall_id,
        pos: Pos::new(20, 20).unwrap(),
        owner: None,
        hits: 10_000,
        hits_max: 300_000_000,
        store: Store::default(),
        off: false,
        data: StructureData::wall(),
    });
    room.structures.push(Structure {
        id: rampart_id,
        pos: Pos::new(22, 20).unwrap(),
        owner: Some(U2),
        hits: 10_000,
        hits_max: 1_000_000,
        store: Store::default(),
        off: false,
        data: StructureData::Rampart { is_public: false, next_decay_time: 500 },
    });
    // Wall is fortified until tick 101 (immune on tick 100, vulnerable on tick 101).
    room.effects.insert(
        wall_id,
        SmallVec::from_slice(&[Effect { id: EffectId::PWR_FORTIFY, level: 1, end_time: 101 }]),
    );
    // Rampart has INVULNERABILITY until tick 101.
    room.effects.insert(
        rampart_id,
        SmallVec::from_slice(&[Effect { id: EffectId::INVULNERABILITY, level: 1, end_time: 101 }]),
    );

    let atk_id = ObjId::from_u64(10);
    let mut atk = Creep::new(
        atk_id,
        "atk",
        U1,
        Pos::new(21, 20).unwrap(),
        &[
            BodyPartType::Attack,
            BodyPartType::RangedAttack,
            BodyPartType::Work,
            BodyPartType::Carry,
            BodyPartType::Move,
        ],
    );
    atk.age_time = Some(1000);
    room.creeps.push(atk);

    let dism_id = ObjId::from_u64(11);
    let mut dism = Creep::new(
        dism_id,
        "dism",
        U1,
        Pos::new(20, 21).unwrap(),
        &[BodyPartType::Work, BodyPartType::Work, BodyPartType::Carry, BodyPartType::Move],
    );
    dism.age_time = Some(1000);
    room.creeps.push(dism);

    // Tick 100: both wall & rampart are immune (no hits lost, no energy gained from dismantle, no attack events).
    // Tick 101: effects expired -> attacks & dismantle damage normally!
    assert_parity(
        &room,
        100,
        &[
            vec![
                (U1, Intent::Creep { actor: atk_id, action: CreepAction::Attack(rampart_id) }),
                (U1, Intent::Creep { actor: atk_id, action: CreepAction::RangedMassAttack }),
                (U1, Intent::Creep { actor: dism_id, action: CreepAction::Dismantle(wall_id) }),
            ],
            vec![
                (U1, Intent::Creep { actor: atk_id, action: CreepAction::Attack(rampart_id) }),
                (U1, Intent::Creep { actor: dism_id, action: CreepAction::Dismantle(wall_id) }),
            ],
        ],
    );
}

#[test]
fn diff_portal_teleport_and_world_delivery() {
    let dest_room: RoomName = "W1N0".parse().unwrap();
    let dest_pos = Pos::new(15, 15).unwrap();
    let mut room = RoomState::empty("W0N0".parse().unwrap(), Terrain::plain());
    room.structures.push(Structure {
        id: ObjId::from_u64(1),
        pos: Pos::new(21, 20).unwrap(),
        owner: None,
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::Portal {
            destination_room: dest_room,
            destination_pos: dest_pos,
            decay_time: None,
            unstable_time: None,
        },
    });
    let creep_id = ObjId::from_u64(10);
    let mut creep =
        Creep::new(creep_id, "traveler", U1, Pos::new(20, 20).unwrap(), &[BodyPartType::Move]);
    creep.age_time = Some(1000);
    room.creeps.push(creep);

    let tick0 =
        vec![(U1, Intent::Creep { actor: creep_id, action: CreepAction::Move(Direction::Right) })];

    // 1. Differential parity against official @screeps/engine
    let oracle = run_oracle(&room, 100, std::slice::from_ref(&tick0));
    let mut rust_room = room.clone();
    let (codes, outbox) = process_room(&mut rust_room, 100, &tick0);
    assert_eq!(codes, vec![ErrorCode::Ok]);
    assert!(rust_room.events.is_empty(), "portal teleport must not emit EVENT_EXIT");
    assert!(
        oracle["ticks"][0]["eventLog"].as_array().unwrap().is_empty(),
        "oracle portal teleport emitted unexpected event"
    );
    assert_eq!(outbox.exits.len(), 1);
    assert_eq!(outbox.exits[0].dest_room, dest_room);
    assert_eq!(outbox.exits[0].dest_pos, dest_pos);

    let oracle_creep =
        oracle["objects"].as_array().unwrap().iter().find(|o| o["type"] == "creep").unwrap();
    assert_eq!(oracle_creep["interRoom"]["room"], "W1N0");
    assert_eq!(oracle_creep["interRoom"]["x"], 15);
    assert_eq!(oracle_creep["interRoom"]["y"], 15);

    // 2. End-to-end multi-room World delivery
    let mut world = World::new(100);
    world.insert_room(room);
    world.insert_room(RoomState::empty(dest_room, Terrain::plain()));
    let mut intents = BTreeMap::new();
    intents.insert("W0N0".parse().unwrap(), tick0);
    world.step(&intents);

    assert!(world.rooms.get(&"W0N0".parse().unwrap()).unwrap().creeps.is_empty());
    let arrived = &world.rooms.get(&dest_room).unwrap().creeps;
    assert_eq!(arrived.len(), 1);
    assert_eq!(arrived[0].name, "traveler");
    assert_eq!(arrived[0].pos, dest_pos);
}

#[test]
fn diff_rcl8_boosted_upgrade_renew_overflow_rampart_site_and_exit_kill() {
    let rname: RoomName = "W0N0".parse().unwrap();
    let mut room = RoomState::empty(rname, Terrain::plain());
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
            safe_mode_available: 0,
            safe_mode_cooldown: None,
            reservation: None,
            upgrade_blocked: None,
            sign: None,
        },
    });
    // 1. RCL8 boosted upgrader with 20 XGH2O-boosted WORK parts -> must gain 15 + 15 = 30 (NOT 15 + 20 = 35)!
    let upgrader_id = ObjId::from_u64(10);
    let mut upgrader =
        Creep::new(upgrader_id, "up8", U1, Pos::new(21, 20).unwrap(), &[BodyPartType::Work; 20]);
    for p in &mut upgrader.body {
        p.boost = Some(ResourceType::CatalyzedGhodiumAcid);
    }
    upgrader.body.push(overtick_types::BodyPart::fresh(BodyPartType::Carry));
    upgrader.hits_max = (upgrader.body.len() as u32) * 100;
    upgrader.hits = upgrader.hits_max;
    upgrader.store = Store::with_general_capacity(50);
    upgrader.store.add(ResourceType::Energy, 50);
    upgrader.age_time = Some(1000);
    room.creeps.push(upgrader);

    // 2. Spawn renewing an XKH2O-boosted CARRY creep holding 180 energy -> strips boost, drops 130 energy!
    let spawn_id = ObjId::from_u64(2);
    let mut spawn_store =
        Store::with_resource_capacity(ResourceType::Energy, SPAWN_ENERGY_CAPACITY);
    spawn_store.add(ResourceType::Energy, 300);
    room.structures.push(Structure {
        id: spawn_id,
        pos: Pos::new(10, 10).unwrap(),
        owner: Some(U1),
        hits: SPAWN_HITS,
        hits_max: SPAWN_HITS,
        store: spawn_store,
        off: false,
        data: StructureData::Spawn { name: "Sp1".into(), spawning: None },
    });
    let hauler_id = ObjId::from_u64(11);
    let mut hauler = Creep::new(
        hauler_id,
        "hauler",
        U1,
        Pos::new(11, 10).unwrap(),
        &[BodyPartType::Carry, BodyPartType::Move],
    );
    hauler.body[0].boost = Some(ResourceType::CatalyzedKeaniumAcid);
    hauler.store = Store::with_general_capacity(200);
    hauler.store.add(ResourceType::Energy, 180);
    hauler.age_time = Some(200);
    room.creeps.push(hauler);

    // 3. Own Rampart construction site at (15, 15) must NOT block own creep moving onto it!
    room.sites.push(ConstructionSite {
        id: ObjId::from_u64(30),
        pos: Pos::new(15, 15).unwrap(),
        owner: U1,
        structure_type: StructureType::Rampart,
        progress: 0,
        progress_total: 1,
        name: None,
    });
    let walker_id = ObjId::from_u64(12);
    let mut walker =
        Creep::new(walker_id, "walker", U1, Pos::new(14, 15).unwrap(), &[BodyPartType::Move]);
    walker.age_time = Some(1000);
    room.creeps.push(walker);

    // 4. Container under U1's closed Rampart at (30, 30): U2 must NOT be able to withdraw!
    let cont_id = ObjId::from_u64(3);
    let mut cont_store = Store::with_general_capacity(CONTAINER_CAPACITY);
    cont_store.add(ResourceType::Energy, 500);
    room.structures.push(Structure {
        id: cont_id,
        pos: Pos::new(30, 30).unwrap(),
        owner: None,
        hits: CONTAINER_HITS,
        hits_max: CONTAINER_HITS,
        store: cont_store,
        off: false,
        data: StructureData::Container { next_decay_time: 500 },
    });
    room.structures.push(Structure {
        id: ObjId::from_u64(4),
        pos: Pos::new(30, 30).unwrap(),
        owner: Some(U1),
        hits: 10_000,
        hits_max: overtick_types::constants::RAMPART_HITS_MAX[8],
        store: Store::default(),
        off: false,
        data: StructureData::Rampart { is_public: false, next_decay_time: 500 },
    });
    let thief_id = ObjId::from_u64(13);
    let mut thief = Creep::new(
        thief_id,
        "thief",
        U2,
        Pos::new(31, 30).unwrap(),
        &[BodyPartType::Carry, BodyPartType::Move],
    );
    thief.age_time = Some(1000);
    room.creeps.push(thief);

    // 5. Exiting creep taking lethal damage on the exit tick dies in source room instead of escaping!
    let runner_id = ObjId::from_u64(14);
    let mut runner =
        Creep::new(runner_id, "runner", U1, Pos::new(1, 25).unwrap(), &[BodyPartType::Move]);
    runner.age_time = Some(1000);
    room.creeps.push(runner);
    let killer_id = ObjId::from_u64(15);
    let mut killer = Creep::new(
        killer_id,
        "killer",
        U2,
        Pos::new(2, 25).unwrap(),
        &[BodyPartType::Attack, BodyPartType::Attack, BodyPartType::Attack, BodyPartType::Attack],
    );
    killer.age_time = Some(1000);
    room.creeps.push(killer);

    let tick0 = vec![
        (U1, Intent::Creep { actor: upgrader_id, action: CreepAction::UpgradeController(ctrl_id) }),
        (U1, Intent::Spawn { actor: spawn_id, action: SpawnAction::RenewCreep(hauler_id) }),
        (U1, Intent::Creep { actor: walker_id, action: CreepAction::Move(Direction::Right) }),
        (
            U2,
            Intent::Creep {
                actor: thief_id,
                action: CreepAction::Withdraw {
                    target: cont_id,
                    resource: ResourceType::Energy,
                    amount: Some(50),
                },
            },
        ),
        (U1, Intent::Creep { actor: runner_id, action: CreepAction::Move(Direction::Left) }),
        (U2, Intent::Creep { actor: killer_id, action: CreepAction::Attack(runner_id) }),
    ];

    assert_parity(&room, 100, std::slice::from_ref(&tick0));
    let mut after = room;
    let (_codes, outbox) = process_room(&mut after, 100, &tick0);
    // Walker moved onto own Rampart construction site
    assert_eq!(after.creep(walker_id).unwrap().pos, Pos::new(15, 15).unwrap());
    // Thief blocked by hostile closed rampart over Container
    assert_eq!(after.creep(thief_id).unwrap().store.amount(ResourceType::Energy), 0);
    // Renewed hauler lost boost, dropped 130 overflow energy (decays by 1 to 129 same tick)
    assert_eq!(after.creep(hauler_id).unwrap().store.amount(ResourceType::Energy), 50);
    assert!(after.resources.iter().any(|r| r.pos == Pos::new(11, 10).unwrap() && r.amount == 129));
    // Runner died in source room despite stepping onto exit tile (no escape!)
    assert!(after.creep(runner_id).is_none());
    assert!(outbox.exits.is_empty());
    assert!(after.tombstones.iter().any(|t| t.creep_id == runner_id));
}

#[test]
fn gcl_claim_cap_structure_ticks_and_market_stage_order() {
    let r0: RoomName = "E0N0".parse().unwrap();
    let r1: RoomName = "E1N0".parse().unwrap();
    let mut world = World::new(100);
    world.register_user(U1, "alice");
    world.register_user(U2, "bob");
    world.users.get_mut(&U1).unwrap().credits_milli = 10_000_000;
    world.users.get_mut(&U2).unwrap().credits_milli = 10_000_000;

    // Room 0 already claimed by U1 at RCL 1 (GCL 1 cap = 1 room): Wall hitsMax->0, Terminal cap->0, Ext cap->50.
    let mut room0 = RoomState::empty(r0, Terrain::plain());
    room0.structures.push(Structure {
        id: ObjId::from_u64(1),
        pos: Pos::new(20, 20).unwrap(),
        owner: Some(U1),
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::Controller {
            level: 1,
            progress: 0,
            downgrade_time: Some(20_000),
            safe_mode: None,
            safe_mode_available: 0,
            safe_mode_cooldown: None,
            reservation: None,
            upgrade_blocked: None,
            sign: None,
        },
    });
    let wall_id = ObjId::from_u64(2);
    room0.structures.push(Structure {
        id: wall_id,
        pos: Pos::new(10, 10).unwrap(),
        owner: None,
        hits: 1000,
        hits_max: overtick_types::constants::WALL_HITS_MAX,
        store: Store::default(),
        off: false,
        data: StructureData::wall(),
    });
    let term_id = ObjId::from_u64(3);
    room0.structures.push(Structure {
        id: term_id,
        pos: Pos::new(11, 10).unwrap(),
        owner: Some(U1),
        hits: overtick_types::constants::TERMINAL_HITS,
        hits_max: overtick_types::constants::TERMINAL_HITS,
        store: Store::with_general_capacity(overtick_types::constants::TERMINAL_CAPACITY),
        off: false,
        data: StructureData::Terminal { cooldown_time: 0 },
    });
    world.insert_room(room0);

    // Room 1 unowned controller + U1 claimer -> must fail with GclNotEnough!
    let mut room1 = RoomState::empty(r1, Terrain::plain());
    let ctrl1_id = ObjId::from_u64(10);
    room1.structures.push(Structure {
        id: ctrl1_id,
        pos: Pos::new(20, 20).unwrap(),
        owner: None,
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::Controller {
            level: 0,
            progress: 0,
            downgrade_time: None,
            safe_mode: None,
            safe_mode_available: 0,
            safe_mode_cooldown: None,
            reservation: None,
            upgrade_blocked: None,
            sign: None,
        },
    });
    let claimer_id = ObjId::from_u64(11);
    room1.creeps.push(Creep::new(
        claimer_id,
        "claimer",
        U1,
        Pos::new(21, 20).unwrap(),
        &[BodyPartType::Claim, BodyPartType::Move],
    ));
    world.insert_room(room1);

    let mut intents = BTreeMap::new();
    intents.insert(
        r1,
        vec![(
            U1,
            Intent::Creep { actor: claimer_id, action: CreepAction::ClaimController(ctrl1_id) },
        )],
    );
    let rep = world.step(&intents);
    assert_eq!(rep.codes[&r1], vec![ErrorCode::GclNotEnough]);
    assert_eq!(world.rooms[&r1].structure(ctrl1_id).unwrap().owner, None);
    // Tick handlers zeroed ConstructedWall hits_max (RCL 1) and Terminal capacity (RCL < 6)
    assert_eq!(world.rooms[&r0].structure(wall_id).unwrap().hits_max, 0);
    assert_eq!(
        world.rooms[&r0].structure(term_id).unwrap().store.capacity_for(ResourceType::Energy),
        None
    );
}

#[test]
fn diff_validation_order_mass_attack_rampart_and_mineral_regen() {
    let mut room = RoomState::empty("W1N1".parse().unwrap(), Terrain::plain());
    let ctrl_id = ObjId::from_u64(1);
    room.structures.push(Structure {
        id: ctrl_id,
        pos: Pos::new(5, 5).unwrap(),
        owner: Some(U1),
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::Controller {
            level: 6,
            progress: 0,
            downgrade_time: Some(50_000),
            safe_mode: None,
            safe_mode_available: 1,
            safe_mode_cooldown: Some(100), // exact time == 100 -> allowed!
            reservation: None,
            upgrade_blocked: None,
            sign: None,
        },
    });
    // Deposit on cooldown at (30, 30); far creep at (20, 20) -> NotInRange before Tired!
    let dep_id = ObjId::from_u64(2);
    room.deposits.push(Deposit {
        id: dep_id,
        pos: Pos::new(30, 30).unwrap(),
        deposit_type: ResourceType::Mist,
        harvested: 100,
        cooldown_time: 120,
        decay_time: 50_000,
    });
    // Fortified rampart at (25, 25); far melee creep at (20, 20) -> InvalidTarget before NotInRange!
    let fort_rampart_id = ObjId::from_u64(3);
    room.structures.push(Structure {
        id: fort_rampart_id,
        pos: Pos::new(25, 25).unwrap(),
        owner: Some(U2),
        hits: 10_000,
        hits_max: 10_000,
        store: Store::default(),
        off: false,
        data: StructureData::Rampart { is_public: false, next_decay_time: 500 },
    });
    room.effects.entry(fort_rampart_id).or_default().push(Effect {
        id: EffectId::PWR_FORTIFY,
        level: 1,
        end_time: 150,
    });
    // Lab with PWR_OPERATE_LAB (+2) at (10, 10) + input labs with only 5 mineral (< 7 needed!)
    let out_lab = ObjId::from_u64(4);
    let in_lab1 = ObjId::from_u64(5);
    let in_lab2 = ObjId::from_u64(6);
    room.structures.push(make_lab(out_lab.raw() as u64, Pos::new(10, 10).unwrap(), U1, 2000, None));
    room.structures.push(make_lab(
        in_lab1.raw() as u64,
        Pos::new(11, 10).unwrap(),
        U1,
        2000,
        Some((ResourceType::Hydrogen, 5)),
    ));
    room.structures.push(make_lab(
        in_lab2.raw() as u64,
        Pos::new(10, 11).unwrap(),
        U1,
        2000,
        Some((ResourceType::Oxygen, 5)),
    ));
    room.effects.entry(out_lab).or_default().push(Effect {
        id: EffectId::PWR_OPERATE_LAB,
        level: 1,
        end_time: 150,
    });
    // Fragile 1-HP enemy rampart at (21, 20) shielding enemy creep; U1 ranged attacker at (20, 20)
    let weak_rampart = ObjId::from_u64(7);
    room.structures.push(Structure {
        id: weak_rampart,
        pos: Pos::new(21, 20).unwrap(),
        owner: Some(U2),
        hits: 1,
        hits_max: 10_000,
        store: Store::default(),
        off: false,
        data: StructureData::Rampart { is_public: false, next_decay_time: 500 },
    });
    let mut victim =
        Creep::new(ObjId::from_u64(8), "v1", U2, Pos::new(21, 20).unwrap(), &[BodyPartType::Move]);
    victim.age_time = Some(1000);
    room.creeps.push(victim);

    let mut actor = Creep::new(
        ObjId::from_u64(9),
        "a1",
        U1,
        Pos::new(20, 20).unwrap(),
        &[
            BodyPartType::Work,
            BodyPartType::Attack,
            BodyPartType::RangedAttack,
            BodyPartType::Carry,
        ],
    );
    actor.age_time = Some(1000);
    actor.store.add(ResourceType::Energy, 25);
    room.creeps.push(actor);

    // Depleted mineral regenerating at tick 100 with active PWR_REGEN_MINERAL
    let min_id = ObjId::from_u64(10);
    room.minerals.push(Mineral {
        id: min_id,
        pos: Pos::new(35, 35).unwrap(),
        mineral_type: ResourceType::Hydrogen,
        amount: 0,
        density: 2,
        next_regeneration_time: Some(101),
    });
    room.effects.entry(min_id).or_default().push(Effect {
        id: overtick_types::PowerId::RegenMineral.effect_id(),
        level: 1,
        end_time: 111, // (111 - 100 - 1) % 10 == 0 -> fires on regen tick 100!
    });

    let tick0 = vec![
        (U1, Intent::Creep { actor: ObjId::from_u64(9), action: CreepAction::Harvest(dep_id) }),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(9),
                action: CreepAction::Attack(fort_rampart_id),
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(9),
                action: CreepAction::SignController { target: weak_rampart, text: "x".into() },
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(9),
                action: CreepAction::Drop { resource: ResourceType::Energy, amount: Some(0) },
            },
        ),
        (U1, Intent::Creep { actor: ObjId::from_u64(9), action: CreepAction::RangedMassAttack }),
        (
            U1,
            Intent::Lab {
                actor: out_lab,
                action: LabAction::RunReaction { lab1: in_lab1, lab2: in_lab2 },
            },
        ),
        (U1, Intent::Controller { actor: ctrl_id, action: ControllerAction::ActivateSafeMode }),
    ];

    assert_parity(&room, 100, std::slice::from_ref(&tick0));
}

#[test]
fn diff_invader_fortification_breach_and_fresh_age_time() {
    // Verify:
    // 1. Invader walled off from a player creep falls through Pass 1 (incomplete) -> Pass 2
    //    (ignore_fortifications) and attacks/dismantles the blocking wall/rampart.
    // 2. Fresh Invader with `age_time: None` starts its TTL clock on tick 1 and drops full
    //    corpse resources if killed on tick 1, matching official `@screeps/engine`.
    let mut terrain = Terrain::plain();
    for x in 20..=26u8 {
        for y in 20..=26u8 {
            if (x == 20 || x == 26 || y == 20 || y == 26) && !(x == 20 && y == 23) {
                terrain.set(Pos::new(x, y).unwrap(), TileTerrain::Wall);
            }
        }
    }
    let mut room = RoomState::empty("W0N0".parse().unwrap(), terrain);
    // Gate at (20, 23) sealed by a player rampart
    room.structures.push(Structure {
        id: ObjId::from_u64(50),
        pos: Pos::new(20, 23).unwrap(),
        owner: Some(U1),
        hits: 1000,
        hits_max: 10000,
        store: Store::default(),
        off: false,
        data: StructureData::Rampart { is_public: false, next_decay_time: 500 },
    });
    // Player creep sealed inside the fortress at (23, 23)
    let mut target = Creep::new(
        ObjId::from_u64(60),
        "inside",
        U1,
        Pos::new(23, 23).unwrap(),
        &[BodyPartType::Move],
    );
    target.age_time = Some(1000);
    room.creeps.push(target);

    // Fresh Invader (age_time: None!) standing right outside the sealed rampart at (19, 23)
    let inv = Creep::new(
        ObjId::from_u64(70),
        "breacher",
        UserId::INVADER,
        Pos::new(19, 23).unwrap(),
        &[BodyPartType::Work, BodyPartType::Attack, BodyPartType::Move, BodyPartType::Move],
    );
    assert!(inv.age_time.is_none());
    room.creeps.push(inv);

    assert_parity(&room, 100, &[vec![], vec![]]);
}

#[test]
fn diff_spawn_birth_vacating_tile_and_actor_intent_order() {
    // 1. A creep vacating Direction::Top on a spawn's birth tick still blocks that tile in
    //    official `_born-creep.js`, so the newborn spawns at Direction::TopRight instead.
    // 2. When a user submits `spawn.spawnCreep` before `creep.transfer`, official `processor.js`
    //    executes the spawn drain before the transfer so transferred energy stays in the spawn.
    let mut room = RoomState::empty("W0N0".parse().unwrap(), Terrain::plain());
    room.structures.push(Structure {
        id: ObjId::from_u64(1),
        pos: Pos::new(10, 10).unwrap(),
        owner: Some(U1),
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::Controller {
            level: 3,
            progress: 0,
            downgrade_time: Some(20_100),
            safe_mode: None,
            safe_mode_available: 0,
            safe_mode_cooldown: None,
            upgrade_blocked: None,
            reservation: None,
            sign: None,
        },
    });
    let mut spawn_store = Store::with_resource_capacity(ResourceType::Energy, 300);
    spawn_store.add(ResourceType::Energy, 150);
    room.structures.push(Structure {
        id: ObjId::from_u64(2),
        pos: Pos::new(25, 10).unwrap(),
        owner: Some(U1),
        hits: SPAWN_HITS,
        hits_max: SPAWN_HITS,
        store: spawn_store,
        off: false,
        data: StructureData::Spawn {
            name: "Spawn1".into(),
            spawning: Some(overtick_types::SpawningCreep {
                name: "born1".into(),
                need_time: 3,
                spawn_time: 101,
                directions: Default::default(),
            }),
        },
    });
    let mut ext_store = Store::with_resource_capacity(ResourceType::Energy, 50);
    ext_store.add(ResourceType::Energy, 50);
    room.structures.push(Structure {
        id: ObjId::from_u64(3),
        pos: Pos::new(26, 11).unwrap(),
        owner: Some(U1),
        hits: overtick_types::constants::EXTENSION_HITS,
        hits_max: overtick_types::constants::EXTENSION_HITS,
        store: ext_store,
        off: false,
        data: StructureData::Extension,
    });

    let mut spawning_creep = Creep::new(
        ObjId::from_u64(10),
        "born1",
        U1,
        Pos::new(25, 10).unwrap(),
        &[BodyPartType::Move],
    );
    spawning_creep.spawning = true;
    spawning_creep.age_time = None;

    let mut mover = Creep::new(
        ObjId::from_u64(11),
        "mover",
        U1,
        Pos::new(25, 9).unwrap(),
        &[BodyPartType::Carry, BodyPartType::Move],
    );
    mover.age_time = Some(1000);
    mover.store.add(ResourceType::Energy, 50);

    let mut hauler = Creep::new(
        ObjId::from_u64(12),
        "hauler",
        U1,
        Pos::new(24, 10).unwrap(),
        &[BodyPartType::Carry, BodyPartType::Move],
    );
    hauler.age_time = Some(1000);
    hauler.store.add(ResourceType::Energy, 50);

    room.creeps.extend([spawning_creep, mover, hauler]);

    // Tick 100: mover vacates (25, 9) while Spawn1 finishes `born1` -> `born1` must land at (26, 9).
    let tick0 = vec![(
        U1,
        Intent::Creep {
            actor: ObjId::from_u64(11),
            action: CreepAction::Move(Direction::TopRight),
        },
    )];
    // Tick 101: Spawn1 issues SpawnCreep (cost 200) BEFORE hauler transfers 50 into Spawn1.
    // Spawn1 drains Spawn1 (150) + Ext (50), THEN hauler refills Spawn1 to 50 (+1 regen = 51).
    let tick1 = vec![
        (
            U1,
            Intent::Spawn {
                actor: ObjId::from_u64(2),
                action: SpawnAction::SpawnCreep {
                    name: "born2".into(),
                    body: vec![BodyPartType::Work, BodyPartType::Carry, BodyPartType::Move],
                    directions: None,
                    energy_structures: None,
                },
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(12),
                action: CreepAction::Transfer {
                    target: ObjId::from_u64(2),
                    resource: ResourceType::Energy,
                    amount: Some(50),
                },
            },
        ),
    ];

    assert_parity(&room, 100, &[tick0, tick1]);
}

#[test]
fn diff_disabled_invader_still_triggers_melee_hitback() {
    // Official `findAttack.js` line 101 sets an `attack` intent against its target even when
    // the Invader has 0 active ATTACK parts, triggering defender melee hit-back in `_damage.js`.
    let mut room = RoomState::empty("W0N0".parse().unwrap(), Terrain::plain());
    let mut defender = Creep::new(
        ObjId::from_u64(10),
        "def",
        U1,
        Pos::new(20, 20).unwrap(),
        &[BodyPartType::Attack, BodyPartType::Attack, BodyPartType::Attack, BodyPartType::Move],
    );
    defender.age_time = Some(1000);

    let mut inv = Creep::new(
        ObjId::from_u64(20),
        "inv",
        UserId::INVADER,
        Pos::new(21, 20).unwrap(),
        &[BodyPartType::Attack, BodyPartType::Move],
    );
    inv.hits = 80;
    inv.body[0].hits = 0;
    inv.body[1].hits = 80;
    inv.age_time = Some(1000);

    room.creeps.extend([defender, inv]);
    assert_parity(&room, 100, &[vec![]]);
}

#[test]
fn diff_keeper_lair_timer_and_road_wearout_tick_after_damage_and_move() {
    // 1. Damaging a full-HP Source Keeper on tick 100 does not arm its lair's respawn timer
    //    until tick 101 (`nextSpawnTime = 101 + 300 = 401`) because `keeperLair` ticks before
    //    `creep` vitals settle in official `roomObjects` order.
    // 2. Stepping onto a road whose `nextDecayTime` drops below `time + 1` via `ROAD_WEAROUT`
    //    does not decay the road until the following tick.
    let mut room = RoomState::empty("W0N0".parse().unwrap(), Terrain::plain());
    let lair_id = ObjId::from_u64(2);
    room.structures.push(Structure {
        id: lair_id,
        pos: Pos::new(20, 20).unwrap(),
        owner: Some(UserId::SOURCE_KEEPER),
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::KeeperLair { next_spawn_time: None },
    });
    room.structures.push(Structure {
        id: ObjId::from_u64(3),
        pos: Pos::new(11, 10).unwrap(),
        owner: None,
        hits: overtick_types::constants::ROAD_HITS,
        hits_max: overtick_types::constants::ROAD_HITS,
        store: Store::default(),
        off: false,
        data: StructureData::Road { next_decay_time: 103 },
    });

    let mut sk_body = Vec::with_capacity(50);
    sk_body.extend(std::iter::repeat_n(BodyPartType::Tough, 17));
    sk_body.extend(std::iter::repeat_n(BodyPartType::Move, 13));
    for _ in 0..10 {
        sk_body.push(BodyPartType::Attack);
        sk_body.push(BodyPartType::RangedAttack);
    }
    let sk = Creep::new(
        ObjId::from_u64(10),
        format!("Keeper{lair_id}"),
        UserId::SOURCE_KEEPER,
        Pos::new(20, 20).unwrap(),
        &sk_body,
    );
    let mut attacker = Creep::new(
        ObjId::from_u64(11),
        "atk",
        U1,
        Pos::new(21, 20).unwrap(),
        &[BodyPartType::Attack, BodyPartType::Move],
    );
    attacker.age_time = Some(1000);

    let mut walker = Creep::new(
        ObjId::from_u64(12),
        "walk",
        U1,
        Pos::new(10, 10).unwrap(),
        &[BodyPartType::Move, BodyPartType::Move, BodyPartType::Move, BodyPartType::Move],
    );
    walker.age_time = Some(1000);

    room.creeps.extend([sk, attacker, walker]);

    let tick0 = vec![
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(11),
                action: CreepAction::Attack(ObjId::from_u64(10)),
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(12),
                action: CreepAction::Move(Direction::Right),
            },
        ),
    ];
    assert_parity(&room, 100, &[tick0, vec![]]);
}

#[test]
fn diff_build_visibility_controller_downgrade_and_claim_attack() {
    // 1. Completing a wall site in intents immediately blocks a creep trying to step onto it
    //    on the same tick, and completing a spawn regens +1 energy on its completion tick.
    // 2. Controller downgrade 1->0 stops spawn regen on the same tick and switches container
    //    decay timer to unowned (100 ticks).
    let mut room = RoomState::empty("W1N1".parse().unwrap(), Terrain::plain());
    room.structures.push(Structure {
        id: ObjId::from_u64(1),
        pos: Pos::new(5, 5).unwrap(),
        owner: Some(U1),
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::Controller {
            level: 1,
            progress: 0,
            downgrade_time: Some(101),
            safe_mode: None,
            safe_mode_available: 0,
            safe_mode_cooldown: None,
            upgrade_blocked: None,
            reservation: None,
            sign: None,
        },
    });
    room.structures.push(make_spawn(2, Pos::new(10, 10).unwrap(), U1, "S1", 0, false));
    room.structures.push(Structure {
        id: ObjId::from_u64(3),
        pos: Pos::new(12, 10).unwrap(),
        owner: None,
        hits: CONTAINER_HITS,
        hits_max: CONTAINER_HITS,
        store: Store::with_general_capacity(CONTAINER_CAPACITY),
        off: false,
        data: StructureData::Container { next_decay_time: 101 },
    });
    room.sites.push(ConstructionSite {
        id: ObjId::from_u64(4),
        pos: Pos::new(20, 20).unwrap(),
        owner: U1,
        structure_type: StructureType::ConstructedWall,
        progress: 0,
        progress_total: 1,
        name: None,
    });

    let mut builder = Creep::new(
        ObjId::from_u64(10),
        "bld",
        U1,
        Pos::new(20, 21).unwrap(),
        &[BodyPartType::Work, BodyPartType::Carry, BodyPartType::Move],
    );
    builder.store.add(ResourceType::Energy, 10);
    builder.age_time = Some(1000);

    let mut walker = Creep::new(
        ObjId::from_u64(11),
        "wlk",
        U1,
        Pos::new(19, 20).unwrap(),
        &[BodyPartType::Move],
    );
    walker.age_time = Some(1000);

    room.creeps.extend([builder, walker]);

    let tick0 = vec![
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(10),
                action: CreepAction::Build(ObjId::from_u64(4)),
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(11),
                action: CreepAction::Move(Direction::Right),
            },
        ),
    ];
    assert_parity(&room, 100, &[tick0, vec![]]);

    // Same-tick claimController + attackController (downgradeTime unset -> immediate downgrade).
    let mut room2 = RoomState::empty("W1N1".parse().unwrap(), Terrain::plain());
    room2.structures.push(make_controller(1, Pos::new(10, 10).unwrap(), None, 0, None));
    let mut claimer = Creep::new(
        ObjId::from_u64(10),
        "clm",
        U1,
        Pos::new(10, 11).unwrap(),
        &[BodyPartType::Claim, BodyPartType::Move],
    );
    claimer.age_time = Some(1000);
    let mut attacker = Creep::new(
        ObjId::from_u64(11),
        "atk",
        U2,
        Pos::new(11, 10).unwrap(),
        &[BodyPartType::Claim, BodyPartType::Move],
    );
    attacker.age_time = Some(1000);
    room2.creeps.extend([claimer, attacker]);

    let claim_and_attack = vec![
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(10),
                action: CreepAction::ClaimController(ObjId::from_u64(1)),
            },
        ),
        (
            U2,
            Intent::Creep {
                actor: ObjId::from_u64(11),
                action: CreepAction::AttackController(ObjId::from_u64(1)),
            },
        ),
    ];
    assert_parity(&room2, 100, &[claim_and_attack, vec![]]);
}

#[test]
fn diff_spawnstomp_moving_hostile_dead_puller_and_room_intent_phases() {
    // 1. Spawnstomp kills a moving hostile at its pre-move tile (before `tick_creeps` moves it).
    // 2. Puller suiciding after `pull` still allows 0-MOVE pulled creep to move and keep fatigue.
    // 3. Room intents run `createConstructionSite` before `removeConstructionSite`.
    let mut room = RoomState::empty("W1N1".parse().unwrap(), Terrain::plain());
    room.structures.push(make_controller(1, Pos::new(5, 5).unwrap(), Some(U1), 2, Some(20_000)));
    let mut sp = make_spawn(2, Pos::new(10, 10).unwrap(), U1, "S1", 300, false);
    if let StructureData::Spawn { ref mut spawning, .. } = sp.data {
        *spawning = Some(overtick_types::SpawningCreep {
            name: "born".into(),
            need_time: 3,
            spawn_time: 101,
            directions: smallvec::smallvec![Direction::Right],
        });
    }
    room.structures.push(sp);
    // Wall off all other 7 directions around (10,10) so Right (11,10) must spawnstomp.
    let mut next_id = 30u64;
    for dir in Direction::ALL {
        if dir == Direction::Right {
            continue;
        }
        let pos = Pos::new(10, 10).unwrap().step(dir).unwrap();
        room.structures.push(Structure {
            id: ObjId::from_u64(next_id),
            pos,
            owner: None,
            hits: overtick_types::constants::WALL_HITS,
            hits_max: overtick_types::constants::WALL_HITS_MAX,
            store: Store::default(),
            off: false,
            data: StructureData::wall(),
        });
        next_id += 1;
    }

    let mut baby = Creep::new(
        ObjId::from_u64(10),
        "born",
        U1,
        Pos::new(10, 10).unwrap(),
        &[BodyPartType::Move],
    );
    baby.spawning = true;
    let mut hostile = Creep::new(
        ObjId::from_u64(11),
        "foe",
        U2,
        Pos::new(11, 10).unwrap(),
        &[BodyPartType::Move],
    );
    hostile.age_time = Some(1000);

    let mut puller = Creep::new(
        ObjId::from_u64(12),
        "puller",
        U1,
        Pos::new(25, 25).unwrap(),
        &[BodyPartType::Move],
    );
    puller.age_time = Some(1000);
    let mut pulled = Creep::new(
        ObjId::from_u64(13),
        "pulled",
        U1,
        Pos::new(24, 25).unwrap(),
        &[BodyPartType::Work],
    );
    pulled.age_time = Some(1000);

    room.creeps.extend([baby, hostile, puller, pulled]);
    room.sites.push(ConstructionSite {
        id: ObjId::from_u64(50),
        pos: Pos::new(30, 30).unwrap(),
        owner: U1,
        structure_type: StructureType::Road,
        progress: 0,
        progress_total: 300,
        name: None,
    });

    let tick0 = vec![
        (
            U2,
            Intent::Creep {
                actor: ObjId::from_u64(11),
                action: CreepAction::Move(Direction::Right),
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(12),
                action: CreepAction::Pull(ObjId::from_u64(13)),
            },
        ),
        (U1, Intent::Creep { actor: ObjId::from_u64(12), action: CreepAction::Suicide }),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(13),
                action: CreepAction::MoveToCreep(ObjId::from_u64(12)),
            },
        ),
        // Submit Remove before Create on same tile: official runs Create first (fails), then Remove.
        (U1, Intent::Room(RoomAction::RemoveConstructionSite(ObjId::from_u64(50)))),
        (
            U1,
            Intent::Room(RoomAction::CreateConstructionSite {
                pos: Pos::new(30, 30).unwrap(),
                structure_type: StructureType::Container,
                name: None,
            }),
        ),
    ];

    assert_parity(&room, 100, std::slice::from_ref(&tick0));
}

#[test]
fn diff_transfer_abort_own_tombstone_rampart_overflow_and_powerbank_half_hitback() {
    let mut room = RoomState::empty("W1N1".parse().unwrap(), Terrain::plain());
    room.structures.push(make_controller(1, Pos::new(5, 5).unwrap(), Some(U1), 3, Some(20_000)));
    room.structures.push(make_spawn(2, Pos::new(10, 10).unwrap(), U1, "S1", 0, false));
    // Enemy closed rampart over U1's own tombstone at (15, 15).
    room.structures.push(Structure {
        id: ObjId::from_u64(3),
        pos: Pos::new(15, 15).unwrap(),
        owner: Some(U2),
        hits: 5000,
        hits_max: 5000,
        store: Store::default(),
        off: false,
        data: StructureData::Rampart { is_public: false, next_decay_time: 500 },
    });
    let mut tomb_store = Store::default();
    tomb_store.add_unchecked(ResourceType::Energy, 40);
    room.tombstones.push(Tombstone {
        id: ObjId::from_u64(4),
        pos: Pos::new(15, 15).unwrap(),
        creep_id: ObjId::from_u64(99),
        creep_name: "fallen".into(),
        creep_owner: U1,
        creep_body: vec![BodyPartType::Move],
        creep_ticks_to_live: 100,
        creep_saying: None,
        power_creep: None,
        death_time: 99,
        decay_time: 150,
        store: tomb_store,
    });
    // PowerBank at range 3 from a 3-RANGED_ATTACK attacker (deals 3 dmg -> 1.5 hit-back).
    let mut pb_store = Store::default();
    pb_store.add_unchecked(ResourceType::Power, 500);
    room.structures.push(Structure {
        id: ObjId::from_u64(5),
        pos: Pos::new(30, 30).unwrap(),
        owner: None,
        hits: 10_000,
        hits_max: 10_000,
        store: pb_store,
        off: false,
        data: StructureData::PowerBank { decay_time: 5000 },
    });

    let mut dropper = Creep::new(
        ObjId::from_u64(10),
        "drp",
        U1,
        Pos::new(11, 10).unwrap(),
        &[BodyPartType::Carry, BodyPartType::Move],
    );
    dropper.store.add(ResourceType::Energy, 30);
    dropper.age_time = Some(1000);

    let mut scavenger = Creep::new(
        ObjId::from_u64(11),
        "scv",
        U1,
        Pos::new(15, 16).unwrap(),
        &[BodyPartType::Carry, BodyPartType::Move],
    );
    scavenger.age_time = Some(1000);

    // Creep holding K and L taking damage to lose 1 CARRY -> must drop K before L (RESOURCES_ALL).
    let mut mule = Creep::new(
        ObjId::from_u64(12),
        "mule",
        U1,
        Pos::new(20, 20).unwrap(),
        &[BodyPartType::Carry, BodyPartType::Carry, BodyPartType::Move],
    );
    mule.store.add(ResourceType::Lemergium, 50);
    mule.store.add(ResourceType::Keanium, 50);
    mule.age_time = Some(1000);

    let mut hitter = Creep::new(
        ObjId::from_u64(13),
        "hit",
        U2,
        Pos::new(21, 20).unwrap(),
        &[
            BodyPartType::Attack,
            BodyPartType::Attack,
            BodyPartType::Attack,
            BodyPartType::Attack,
            BodyPartType::Move,
        ],
    );
    hitter.age_time = Some(1000);

    let mut pb_ranger = Creep::new(
        ObjId::from_u64(14),
        "pbr",
        U1,
        Pos::new(33, 30).unwrap(),
        &[
            BodyPartType::RangedAttack,
            BodyPartType::RangedAttack,
            BodyPartType::RangedAttack,
            BodyPartType::Move,
        ],
    );
    pb_ranger.age_time = Some(1000);

    room.creeps.extend([dropper, scavenger, mule, hitter, pb_ranger]);

    let tick0 = vec![
        // Drop 20 leaving 10, then transfer 25 -> must abort (requested > held).
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(10),
                action: CreepAction::Drop { resource: ResourceType::Energy, amount: Some(20) },
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(10),
                action: CreepAction::Transfer {
                    target: ObjId::from_u64(2),
                    resource: ResourceType::Energy,
                    amount: Some(25),
                },
            },
        ),
        // Withdraw from own tombstone under enemy closed rampart -> succeeds!
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(11),
                action: CreepAction::Withdraw {
                    target: ObjId::from_u64(4),
                    resource: ResourceType::Energy,
                    amount: Some(20),
                },
            },
        ),
        (
            U2,
            Intent::Creep {
                actor: ObjId::from_u64(13),
                action: CreepAction::Attack(ObjId::from_u64(12)),
            },
        ),
        // Range-3 RMA with 3 RANGED_ATTACK parts -> 3 dmg on PowerBank -> 1.5 hit-back.
        (U1, Intent::Creep { actor: ObjId::from_u64(14), action: CreepAction::RangedMassAttack }),
    ];

    assert_parity(&room, 100, std::slice::from_ref(&tick0));
}

#[test]
fn diff_invader_adjacent_chase_and_ranged_wall_restraint() {
    // 1. Adjacent melee Invader steps into a retreating defender's vacated tile (`range: 0`).
    // 2. Pure ranged Invader surrounded by walls does NOT attack blocking walls.
    let mut room = RoomState::empty("W0N0".parse().unwrap(), Terrain::plain());
    let mut inv_melee = Creep::new(
        ObjId::from_u64(10),
        "inv_m",
        UserId::INVADER,
        Pos::new(10, 10).unwrap(),
        &[BodyPartType::Attack, BodyPartType::Move],
    );
    inv_melee.age_time = Some(1000);
    let mut defender = Creep::new(
        ObjId::from_u64(11),
        "def",
        U1,
        Pos::new(11, 10).unwrap(),
        &[BodyPartType::Move, BodyPartType::Move],
    );
    defender.age_time = Some(1000);

    // Box in a pure ranged Invader at (30, 30) with constructedWalls.
    let mut inv_ranged = Creep::new(
        ObjId::from_u64(12),
        "inv_r",
        UserId::INVADER,
        Pos::new(30, 30).unwrap(),
        &[BodyPartType::RangedAttack, BodyPartType::Move],
    );
    inv_ranged.age_time = Some(1000);
    for (wall_id, dir) in (30u64..).zip(Direction::ALL) {
        let pos = Pos::new(30, 30).unwrap().step(dir).unwrap();
        room.structures.push(Structure {
            id: ObjId::from_u64(wall_id),
            pos,
            owner: None,
            hits: 1000,
            hits_max: overtick_types::constants::WALL_HITS_MAX,
            store: Store::default(),
            off: false,
            data: StructureData::wall(),
        });
    }

    room.creeps.extend([inv_melee, defender, inv_ranged]);

    let tick0 = vec![(
        U1,
        Intent::Creep { actor: ObjId::from_u64(11), action: CreepAction::Move(Direction::Right) },
    )];
    assert_parity(&room, 100, &[tick0, vec![]]);
}

#[test]
fn diff_phase4_downgrade_remainder_link_abort_frozen_amount_and_ruin_cleanup() {
    let mut room = RoomState::empty("W0N0".parse().unwrap(), Terrain::plain());
    // RCL 3 controller with tiny downgradeTime = 100 (so 20 CLAIM parts = 6000 subtraction
    // drives downgradeTime deeply negative and must carry remainder across downgrade!).
    let ctrl_id = ObjId::from_u64(1);
    room.structures.push(Structure {
        id: ctrl_id,
        pos: Pos::new(10, 10).unwrap(),
        owner: Some(U1),
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::Controller {
            level: 3,
            progress: 100,
            downgrade_time: Some(100),
            safe_mode: None,
            safe_mode_available: 1,
            safe_mode_cooldown: None,
            upgrade_blocked: None,
            reservation: None,
            sign: None,
        },
    });

    // Two links: link1 starts with 100 energy, requests transferEnergy(link2, 100),
    // but a creep withdraws 50 from link1 BEFORE link1 transfers -> link1 has 50 < 100 -> ABORT!
    let link1 = ObjId::from_u64(2);
    let link2 = ObjId::from_u64(3);
    let mut l1_store = Store::with_resource_capacity(ResourceType::Energy, 800);
    l1_store.add(ResourceType::Energy, 100);
    room.structures.push(Structure {
        id: link1,
        pos: Pos::new(20, 20).unwrap(),
        owner: Some(U1),
        hits: 1000,
        hits_max: 1000,
        store: l1_store,
        off: false,
        data: StructureData::Link { cooldown: 0 },
    });
    room.structures.push(Structure {
        id: link2,
        pos: Pos::new(25, 20).unwrap(),
        owner: Some(U1),
        hits: 1000,
        hits_max: 1000,
        store: Store::with_resource_capacity(ResourceType::Energy, 800),
        off: false,
        data: StructureData::Link { cooldown: 0 },
    });

    // Storage to destroy (verify Ruin.store capacity reset & effect cleanup)
    let storage_id = ObjId::from_u64(4);
    let mut st_store = Store::with_general_capacity(overtick_types::constants::STORAGE_CAPACITY);
    st_store.add(ResourceType::Energy, 200);
    room.structures.push(Structure {
        id: storage_id,
        pos: Pos::new(30, 30).unwrap(),
        owner: Some(U1),
        hits: 100,
        hits_max: 10_000,
        store: st_store,
        off: false,
        data: StructureData::Storage,
    });
    room.effects.insert(
        storage_id,
        smallvec::smallvec![overtick_types::Effect {
            id: overtick_types::PowerId::OperateStorage.effect_id(),
            level: 1,
            end_time: 500,
        }],
    );

    // U2 attacker on controller with 20 CLAIM parts -> 6000 downgrade subtraction
    let claimer = ObjId::from_u64(10);
    let mut claim_body = vec![BodyPartType::Claim; 20];
    claim_body.push(BodyPartType::Move);
    let mut c_claim = Creep::new(claimer, "c_claim", U2, Pos::new(11, 10).unwrap(), &claim_body);
    c_claim.age_time = Some(500);

    // U1 creep withdraws 50 from link1 before link1 executes transfer(100)
    let withdrawer = ObjId::from_u64(11);
    let mut c_wd = Creep::new(
        withdrawer,
        "c_wd",
        U1,
        Pos::new(21, 20).unwrap(),
        &[BodyPartType::Carry, BodyPartType::Carry, BodyPartType::Move],
    );
    c_wd.age_time = Some(500);

    // U1 creep A gives 40 energy to creep B; creep B started with 10 energy and transfers omitted amount to link2.
    // Official pre-freezes creep B's omitted transfer to 10 (not 50)!
    let giver = ObjId::from_u64(12);
    let mut c_give = Creep::new(
        giver,
        "c_give",
        U1,
        Pos::new(24, 19).unwrap(),
        &[BodyPartType::Carry, BodyPartType::Move],
    );
    c_give.age_time = Some(500);
    c_give.store.add(ResourceType::Energy, 40);

    let relay = ObjId::from_u64(13);
    let mut c_relay = Creep::new(
        relay,
        "c_relay",
        U1,
        Pos::new(24, 20).unwrap(),
        &[BodyPartType::Carry, BodyPartType::Carry, BodyPartType::Move],
    );
    c_relay.age_time = Some(500);
    c_relay.store.add(ResourceType::Energy, 10);

    // U2 dismantler destroys storage
    let killer = ObjId::from_u64(14);
    let mut c_kill = Creep::new(
        killer,
        "c_kill",
        U2,
        Pos::new(31, 30).unwrap(),
        &[BodyPartType::Attack, BodyPartType::Attack, BodyPartType::Attack, BodyPartType::Attack],
    );
    c_kill.age_time = Some(500);

    room.creeps.extend([c_claim, c_wd, c_give, c_relay, c_kill]);

    let tick0 = vec![
        (
            U1,
            Intent::Creep {
                actor: withdrawer,
                action: CreepAction::Withdraw {
                    target: link1,
                    resource: ResourceType::Energy,
                    amount: Some(50),
                },
            },
        ),
        (U1, Intent::LinkTransfer { actor: link1, target: link2, amount: Some(100) }),
        (
            U1,
            Intent::Creep {
                actor: giver,
                action: CreepAction::Transfer {
                    target: relay,
                    resource: ResourceType::Energy,
                    amount: Some(40),
                },
            },
        ),
        (
            U1,
            Intent::Creep {
                actor: relay,
                action: CreepAction::Transfer {
                    target: link2,
                    resource: ResourceType::Energy,
                    amount: None,
                },
            },
        ),
        (U2, Intent::Creep { actor: claimer, action: CreepAction::AttackController(ctrl_id) }),
        (U2, Intent::Creep { actor: killer, action: CreepAction::Attack(storage_id) }),
    ];

    assert_parity(&room, 100, std::slice::from_ref(&tick0));

    // Also verify post-tick invariants directly: storage effects cleared & ruin store capacity reset to 0.
    let mut r_check = room.clone();
    overtick_engine::processor::process_room(&mut r_check, 100, &tick0);
    assert!(!r_check.effects.contains_key(&storage_id));
    let ruin = r_check.ruins.iter().find(|r| r.structure_id == storage_id).unwrap();
    assert_eq!(ruin.store.capacity_for(ResourceType::Energy), None);
    assert_eq!(ruin.store.free_for(ResourceType::Energy), 0);
}

#[test]
fn validate_create_site_and_claim_order_match_official() {
    use overtick_engine::validate::{IntentValidationCtx, validate_intent};

    let mut room = RoomState::empty("W0N0".parse().unwrap(), Terrain::plain());
    let ctrl_id = ObjId::from_u64(1);
    room.structures.push(Structure {
        id: ctrl_id,
        pos: Pos::new(10, 10).unwrap(),
        owner: Some(U2),
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::Controller {
            level: 2,
            progress: 0,
            downgrade_time: Some(5000),
            safe_mode: None,
            safe_mode_available: 0,
            safe_mode_cooldown: None,
            upgrade_blocked: None,
            reservation: None,
            sign: None,
        },
    });
    // Even with 100 existing sites (Full), official checks InvalidArgs / NotOwner / RclNotEnough / InvalidTarget FIRST!
    let mut site_counts = BTreeMap::new();
    site_counts.insert(U1, 100);
    let mut capped = std::collections::BTreeSet::new();
    capped.insert(U1);
    let ctx = IntentValidationCtx::with_world_limits(
        std::collections::BTreeSet::new(),
        capped,
        site_counts,
    );

    assert_eq!(
        validate_intent(
            &room,
            100,
            U1,
            &Intent::Room(RoomAction::CreateConstructionSite {
                pos: Pos::new(20, 20).unwrap(),
                structure_type: StructureType::Controller,
                name: None,
            }),
            &ctx,
        ),
        Err(ErrorCode::InvalidArgs)
    );
    assert_eq!(
        validate_intent(
            &room,
            100,
            U1,
            &Intent::Room(RoomAction::CreateConstructionSite {
                pos: Pos::new(20, 20).unwrap(),
                structure_type: StructureType::Road,
                name: None,
            }),
            &ctx,
        ),
        Err(ErrorCode::NotOwner)
    );
    // U2 owns RCL 2 room: Storage requires RCL 4 -> RclNotEnough; Road on edge -> InvalidTarget
    assert_eq!(
        validate_intent(
            &room,
            100,
            U2,
            &Intent::Room(RoomAction::CreateConstructionSite {
                pos: Pos::new(20, 20).unwrap(),
                structure_type: StructureType::Storage,
                name: None,
            }),
            &ctx,
        ),
        Err(ErrorCode::RclNotEnough)
    );
    assert_eq!(
        validate_intent(
            &room,
            100,
            U2,
            &Intent::Room(RoomAction::CreateConstructionSite {
                pos: Pos::new(0, 20).unwrap(),
                structure_type: StructureType::Road,
                name: None,
            }),
            &ctx,
        ),
        Err(ErrorCode::InvalidTarget)
    );
    // ClaimController checks GclNotEnough BEFORE InvalidTarget/NoBodypart/NotInRange
    let c_id = ObjId::from_u64(9);
    room.creeps.push(Creep::new(
        c_id,
        "no_claim",
        U1,
        Pos::new(30, 30).unwrap(),
        &[BodyPartType::Move],
    ));
    assert_eq!(
        validate_intent(
            &room,
            100,
            U1,
            &Intent::Creep {
                actor: c_id,
                action: CreepAction::ClaimController(ObjId::from_u64(999)),
            },
            &ctx,
        ),
        Err(ErrorCode::GclNotEnough)
    );
}

#[test]
fn diff_audit_tower_dual_power_withdraw_lab_spawn_empty_opts_and_nuke_ruin_order() {
    let mut room = RoomState::empty("W1N1".parse().unwrap(), Terrain::plain());
    let ctrl_id = ObjId::from_u64(1);
    room.structures.push(Structure {
        id: ctrl_id,
        pos: Pos::new(5, 5).unwrap(),
        owner: Some(U1),
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::Controller {
            level: 8,
            progress: 0,
            downgrade_time: Some(50_000),
            safe_mode: Some(200),
            safe_mode_available: 1,
            safe_mode_cooldown: None,
            reservation: None,
            upgrade_blocked: None,
            sign: None,
        },
    });
    // Tower with BOTH PWR_OPERATE_TOWER L4 (1.4x) and PWR_DISRUPT_TOWER L2 (0.8x):
    // Official sequential: Math.floor((600 * 1.4) * 0.8) = 672 (not 600 * (1.4 * 0.8) = 671).
    let tower_id = ObjId::from_u64(2);
    let mut t_store = Store::with_resource_capacity(ResourceType::Energy, TOWER_CAPACITY);
    t_store.add(ResourceType::Energy, 500);
    room.structures.push(Structure {
        id: tower_id,
        pos: Pos::new(10, 10).unwrap(),
        owner: Some(U1),
        hits: TOWER_HITS,
        hits_max: TOWER_HITS,
        store: t_store,
        off: false,
        data: StructureData::Tower,
    });
    room.effects.insert(
        tower_id,
        smallvec::smallvec![
            Effect { id: EffectId::PWR_OPERATE_TOWER, level: 4, end_time: 200 },
            Effect { id: EffectId::PWR_DISRUPT_TOWER, level: 2, end_time: 200 },
        ],
    );
    let mut target = Creep::new(
        ObjId::from_u64(3),
        "tank",
        U2,
        Pos::new(13, 10).unwrap(),
        &[BodyPartType::Tough; 10],
    );
    target.age_time = Some(1000);
    room.creeps.push(target);

    // Lab bound to Hydrogen: withdraw Oxygen must return ERR_INVALID_TARGET (-7)
    let lab_id = ObjId::from_u64(4);
    room.structures.push(make_lab(
        lab_id.raw() as u64,
        Pos::new(20, 20).unwrap(),
        U1,
        1000,
        Some((ResourceType::Hydrogen, 100)),
    ));
    let mut hauler = Creep::new(
        ObjId::from_u64(5),
        "h1",
        U1,
        Pos::new(21, 20).unwrap(),
        &[BodyPartType::Carry, BodyPartType::Move],
    );
    hauler.age_time = Some(1000);
    room.creeps.push(hauler);

    // Enemy creep trying withdraw on storeless Controller under U1 safeMode -> InvalidTarget (-7), not NotOwner (-1)
    let mut enemy = Creep::new(
        ObjId::from_u64(6),
        "e1",
        U2,
        Pos::new(6, 5).unwrap(),
        &[BodyPartType::Carry, BodyPartType::Move],
    );
    enemy.age_time = Some(1000);
    room.creeps.push(enemy);

    // Spawn with 300 energy: explicit empty energy_structures -> NotEnough; explicit empty directions -> InvalidArgs
    let spawn_id = ObjId::from_u64(7);
    let mut s_store = Store::with_resource_capacity(ResourceType::Energy, SPAWN_ENERGY_CAPACITY);
    s_store.add(ResourceType::Energy, 300);
    room.structures.push(Structure {
        id: spawn_id,
        pos: Pos::new(25, 25).unwrap(),
        owner: Some(U1),
        hits: SPAWN_HITS,
        hits_max: SPAWN_HITS,
        store: s_store,
        off: false,
        data: StructureData::Spawn { name: "Spawn1".into(), spawning: None },
    });

    // Expiring ruin (decay_time = 101 -> expires on tick 100) on a Container outside nuke 5x5 blast zone,
    // with nuke landing on tick 100 (land_time = 101): nuke destroys the ruin BEFORE it can dump into Container!
    // A nuke is launched 50 000 ticks before it lands, so it is older (lower id) than any ruin.
    let cont_id = ObjId::from_u64(8);
    room.structures.push(Structure {
        id: cont_id,
        pos: Pos::new(40, 40).unwrap(),
        owner: None,
        hits: CONTAINER_HITS,
        hits_max: CONTAINER_HITS,
        store: Store::with_general_capacity(CONTAINER_CAPACITY),
        off: false,
        data: StructureData::Container { next_decay_time: 500 },
    });
    let mut ruin_store = Store::default();
    ruin_store.add_unchecked(ResourceType::Energy, 500);
    room.ruins.push(Ruin {
        id: ObjId::from_u64(10),
        pos: Pos::new(40, 40).unwrap(),
        structure_id: ObjId::from_u64(90),
        structure_type: StructureType::Storage,
        structure_owner: Some(U1),
        structure_hits_max: STORAGE_HITS,
        destroy_time: 50,
        decay_time: 101,
        store: ruin_store,
    });
    room.nukes.push(Nuke {
        id: ObjId::from_u64(9),
        pos: Pos::new(30, 30).unwrap(),
        launch_room: "W2N1".parse().unwrap(),
        land_time: 101,
    });

    let tick0 = vec![
        (U1, Intent::Tower { actor: tower_id, action: TowerAction::Attack(ObjId::from_u64(3)) }),
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(5),
                action: CreepAction::Withdraw {
                    target: lab_id,
                    resource: ResourceType::Oxygen,
                    amount: Some(10),
                },
            },
        ),
        (
            U2,
            Intent::Creep {
                actor: ObjId::from_u64(6),
                action: CreepAction::Withdraw {
                    target: ctrl_id,
                    resource: ResourceType::Energy,
                    amount: Some(10),
                },
            },
        ),
        (
            U1,
            Intent::Spawn {
                actor: spawn_id,
                action: SpawnAction::SpawnCreep {
                    name: "c_empty_es".into(),
                    body: vec![BodyPartType::Move],
                    directions: None,
                    energy_structures: Some(vec![]),
                },
            },
        ),
        (
            U1,
            Intent::Spawn {
                actor: spawn_id,
                action: SpawnAction::SpawnCreep {
                    name: "c_empty_dir".into(),
                    body: vec![BodyPartType::Move],
                    directions: Some(SmallVec::new()),
                    energy_structures: None,
                },
            },
        ),
    ];

    assert_parity(&room, 100, &[tick0]);
}

#[test]
fn world_audit_global_names_novice_gcl_nuke_expiry_intershard_and_sk_raids() {
    use overtick_types::{
        GlobalIntent, MarketAction, OrderType, RoomStatusKind, constants::GCL_NOVICE,
    };

    let mut world = World::new(100);
    world.register_user(U1, "p1");
    world.register_user(U2, "p2");
    if let Some(u) = world.users.get_mut(&U1) {
        u.gcl = 100_000_000; // GCL > 5
        u.credits_milli = 10_000_000;
        u.resources.insert(ResourceType::Pixel, 10);
    }
    if let Some(u) = world.users.get_mut(&U2) {
        u.credits_milli = 10_000_000;
    }

    // 3 already-claimed rooms for U1 + 1 novice room to test GCL_NOVICE cap in step_world
    let mut rooms_vec = Vec::new();
    for i in 0..=GCL_NOVICE {
        let rn = RoomName::from_coords(i as i16, -1);
        let mut r = RoomState::empty(rn, Terrain::plain());
        r.structures.push(Structure {
            id: ObjId::from_u64(100 + u64::from(i)),
            pos: Pos::new(5, 5).unwrap(),
            owner: (i < GCL_NOVICE).then_some(U1),
            hits: 0,
            hits_max: 0,
            store: Store::default(),
            off: false,
            data: StructureData::Controller {
                level: if i < GCL_NOVICE { 8 } else { 0 },
                progress: 0,
                downgrade_time: (i < GCL_NOVICE).then_some(50_000),
                safe_mode: None,
                safe_mode_available: 0,
                safe_mode_cooldown: None,
                upgrade_blocked: None,
                reservation: None,
                sign: None,
            },
        });
        if i == 0 {
            let mut st = Store::with_resource_capacity(ResourceType::Energy, SPAWN_ENERGY_CAPACITY);
            st.add(ResourceType::Energy, 300);
            r.structures.push(Structure {
                id: ObjId::from_u64(200),
                pos: Pos::new(10, 10).unwrap(),
                owner: Some(U1),
                hits: SPAWN_HITS,
                hits_max: SPAWN_HITS,
                store: st,
                off: false,
                data: StructureData::Spawn { name: "Spawn1".into(), spawning: None },
            });
            let mut c = Creep::new(
                ObjId::from_u64(201),
                "DupName",
                U1,
                Pos::new(12, 12).unwrap(),
                &[BodyPartType::Move],
            );
            c.age_time = Some(1000);
            r.creeps.push(c);
        } else if i == 1 {
            let mut st = Store::with_resource_capacity(ResourceType::Energy, SPAWN_ENERGY_CAPACITY);
            st.add(ResourceType::Energy, 300);
            r.structures.push(Structure {
                id: ObjId::from_u64(202),
                pos: Pos::new(10, 10).unwrap(),
                owner: Some(U1),
                hits: SPAWN_HITS,
                hits_max: SPAWN_HITS,
                store: st,
                off: false,
                data: StructureData::Spawn { name: "Spawn2".into(), spawning: None },
            });
            // Player-built permanent wall at inner ring x=1 + newbie wall at x=0
            r.structures.push(Structure {
                id: ObjId::from_u64(203),
                pos: Pos::new(1, 25).unwrap(),
                owner: None,
                hits: 1000,
                hits_max: overtick_types::constants::WALL_HITS_MAX,
                store: Store::default(),
                off: false,
                data: StructureData::wall(),
            });
            r.structures.push(Structure {
                id: ObjId::from_u64(204),
                pos: Pos::new(0, 25).unwrap(),
                owner: None,
                hits: 1000,
                hits_max: overtick_types::constants::WALL_HITS_MAX,
                store: Store::default(),
                off: false,
                data: StructureData::ConstructedWall { decay_time: Some(100), newbie_wall: true },
            });
            let mut n_store = Store::with_capacities(overtick_types::StoreCapacity::PerResource(
                smallvec::smallvec![
                    (ResourceType::Energy, NUKER_ENERGY_CAPACITY),
                    (ResourceType::Ghodium, NUKER_GHODIUM_CAPACITY),
                ],
            ));
            n_store.add(ResourceType::Energy, NUKER_ENERGY_CAPACITY);
            n_store.add(ResourceType::Ghodium, NUKER_GHODIUM_CAPACITY);
            r.structures.push(Structure {
                id: ObjId::from_u64(205),
                pos: Pos::new(20, 20).unwrap(),
                owner: Some(U1),
                hits: NUKER_HITS,
                hits_max: NUKER_HITS,
                store: n_store,
                off: false,
                data: StructureData::Nuker { cooldown_time: 0 },
            });
        } else if i == GCL_NOVICE {
            let mut claimer = Creep::new(
                ObjId::from_u64(210),
                "claimer",
                U1,
                Pos::new(6, 5).unwrap(),
                &[BodyPartType::Claim, BodyPartType::Move],
            );
            claimer.age_time = Some(1000);
            r.creeps.push(claimer);
        }
        world.insert_room(r);
        rooms_vec.push(rn);
    }
    // Room 3 is active Novice (end_time = 200); Room 1 is expiring Novice (end_time == 100)
    world.set_room_status(rooms_vec[3], RoomStatusKind::Novice, Some(200));
    world.set_room_status(rooms_vec[1], RoomStatusKind::Novice, Some(100));

    let mut intents = BTreeMap::new();
    intents.insert(
        rooms_vec[1],
        vec![
            // Duplicate creep name from room 0 -> NameExists
            (
                U1,
                Intent::Spawn {
                    actor: ObjId::from_u64(202),
                    action: SpawnAction::SpawnCreep {
                        name: "DupName".into(),
                        body: vec![BodyPartType::Move],
                        directions: None,
                        energy_structures: None,
                    },
                },
            ),
            // Duplicate spawn site name from room 0 -> InvalidArgs
            (
                U1,
                Intent::Room(RoomAction::CreateConstructionSite {
                    pos: Pos::new(15, 15).unwrap(),
                    structure_type: StructureType::Spawn,
                    name: Some("Spawn1".into()),
                }),
            ),
            // Launch nuke at expiring Novice room (time == end_time == 100) -> delivered, not dropped!
            (
                U1,
                Intent::LaunchNuke {
                    actor: ObjId::from_u64(205),
                    target_room: rooms_vec[1],
                    target_pos: Pos::new(25, 25).unwrap(),
                },
            ),
        ],
    );
    intents.insert(
        rooms_vec[3],
        vec![(
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(210),
                action: CreepAction::ClaimController(ObjId::from_u64(103)),
            },
        )],
    );

    // Intershard Pixel market order creation + deal
    let globals_t0 = vec![(
        U1,
        GlobalIntent::Market(MarketAction::CreateOrder {
            order_type: OrderType::Sell,
            resource_type: ResourceType::Pixel,
            price_milli: 5_000,
            total_amount: 4,
            room_name: None,
        }),
    )];
    let rep = world.step_with_global(&intents, &globals_t0);
    assert_eq!(
        rep.codes[&rooms_vec[1]],
        vec![ErrorCode::NameExists, ErrorCode::InvalidArgs, ErrorCode::Ok]
    );
    assert_eq!(rep.codes[&rooms_vec[3]], vec![ErrorCode::Full], "GCL_NOVICE cap enforced");
    assert_eq!(rep.global_codes, vec![ErrorCode::Ok]);
    assert_eq!(world.rooms[&rooms_vec[1]].nukes.len(), 1, "nuke delivered on exact expiry tick");
    assert!(
        world.rooms[&rooms_vec[1]].structure(ObjId::from_u64(203)).is_some(),
        "player permanent wall at x=1 preserved on novice expiry"
    );
    assert!(
        world.rooms[&rooms_vec[1]].structure(ObjId::from_u64(204)).is_none(),
        "newbie wall removed on novice expiry"
    );

    // Activate order on tick 101 then deal on tick 102
    world.step(&BTreeMap::new());
    let order_id = *world.orders.keys().next().unwrap();
    assert!(world.orders[&order_id].active);
    let rep2 = world.step_with_global(
        &BTreeMap::new(),
        &[(
            U2,
            GlobalIntent::Market(MarketAction::Deal { order_id, amount: 3, target_room: None }),
        )],
    );
    assert_eq!(rep2.global_codes, vec![ErrorCode::Ok]);
    assert_eq!(world.users[&U1].resources.get(&ResourceType::Pixel).copied(), Some(7));
    assert_eq!(world.users[&U2].resources.get(&ResourceType::Pixel).copied(), Some(3));
}

#[test]
fn diff_p1_npc_order_spawn_validation_intershard_drop_and_ctrl_sleep_parity() {
    let rname: RoomName = "E0N0".parse().unwrap();
    // 1. Official oracle diff: Invader (user "2") executes before player on contested move tile
    let mut room = RoomState::empty(rname, Terrain::plain());
    let mut inv = Creep::new(
        ObjId::from_u64(3001),
        "inv1",
        UserId::INVADER,
        Pos::new(10, 10).unwrap(),
        &[BodyPartType::Attack, BodyPartType::Move],
    );
    inv.age_time = Some(1500);
    room.creeps.push(inv);
    let mut p1 = Creep::new(
        ObjId::from_u64(3002),
        "p1",
        U1,
        Pos::new(12, 10).unwrap(),
        &[BodyPartType::Attack, BodyPartType::Move],
    );
    p1.age_time = Some(1500);
    room.creeps.push(p1);
    let intents = vec![(
        U1,
        Intent::Creep { actor: ObjId::from_u64(3002), action: CreepAction::Move(Direction::Left) },
    )];
    // Both want (11,10): Invader attacks/moves toward p1 -> Invader ("2") must win tile (11,10)
    assert_parity(&room, 100, &[intents]);

    // 2. Validation parity: Spawn.spawnCreep checks !my/Busy/RclNotEnough before empty body;
    //    Creep drop/transfer/withdraw reject intershard Pixel with InvalidArgs;
    //    Unnamed Spawn site reserves "Spawn1" intra-tick.
    let mut vroom = RoomState::empty(rname, Terrain::plain());
    vroom.structures.push(make_controller(
        4000,
        Pos::new(5, 5).unwrap(),
        Some(U1),
        7,
        Some(20_000),
    ));
    vroom.structures.push(Structure {
        id: ObjId::from_u64(4001),
        pos: Pos::new(20, 20).unwrap(),
        owner: Some(U1),
        hits: SPAWN_HITS,
        hits_max: SPAWN_HITS,
        store: Store::with_resource_capacity(ResourceType::Energy, SPAWN_ENERGY_CAPACITY),
        off: true,
        data: StructureData::Spawn { name: "BusyOff".into(), spawning: None },
    });
    vroom.creeps.push(Creep::new(
        ObjId::from_u64(4002),
        "worker",
        U1,
        Pos::new(21, 20).unwrap(),
        &[BodyPartType::Carry, BodyPartType::Move],
    ));
    let mut ctx = overtick_engine::IntentValidationCtx::default();
    assert_eq!(
        overtick_engine::validate_intent(
            &vroom,
            100,
            U2,
            &Intent::Spawn {
                actor: ObjId::from_u64(4001),
                action: SpawnAction::SpawnCreep {
                    name: "c1".into(),
                    body: vec![],
                    directions: None,
                    energy_structures: None,
                },
            },
            &ctx,
        ),
        Err(ErrorCode::NotOwner)
    );
    assert_eq!(
        overtick_engine::validate_intent(
            &vroom,
            100,
            U1,
            &Intent::Spawn {
                actor: ObjId::from_u64(4001),
                action: SpawnAction::SpawnCreep {
                    name: "c1".into(),
                    body: vec![],
                    directions: None,
                    energy_structures: None,
                },
            },
            &ctx,
        ),
        Err(ErrorCode::RclNotEnough)
    );
    assert_eq!(
        overtick_engine::validate_intent(
            &vroom,
            100,
            U1,
            &Intent::Creep {
                actor: ObjId::from_u64(4002),
                action: CreepAction::Drop { resource: ResourceType::Pixel, amount: None },
            },
            &ctx,
        ),
        Err(ErrorCode::InvalidArgs)
    );
    let unnamed_spawn = Intent::Room(RoomAction::CreateConstructionSite {
        pos: Pos::new(10, 10).unwrap(),
        structure_type: StructureType::Spawn,
        name: None,
    });
    assert_eq!(overtick_engine::validate_intent(&vroom, 100, U1, &unnamed_spawn, &ctx), Ok(()));
    ctx.record_accepted_intent(&vroom, U1, &unnamed_spawn);
    let named_spawn1 = Intent::Room(RoomAction::CreateConstructionSite {
        pos: Pos::new(11, 10).unwrap(),
        structure_type: StructureType::Spawn,
        name: Some("Spawn1".into()),
    });
    assert_eq!(
        overtick_engine::validate_intent(&vroom, 100, U1, &named_spawn1, &ctx),
        Err(ErrorCode::InvalidArgs)
    );

    // 3. Controller unclaim schedules follow-up tick so spawn.off flips to true on T+1
    let mut w = World::new(100);
    w.register_user(U1, "u1");
    let mut r = RoomState::empty(rname, Terrain::plain());
    r.structures.push(Structure {
        id: ObjId::from_u64(5001),
        pos: Pos::new(10, 10).unwrap(),
        owner: Some(U1),
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::Controller {
            level: 1,
            progress: 0,
            downgrade_time: Some(20_000),
            safe_mode: None,
            safe_mode_available: 0,
            safe_mode_cooldown: None,
            upgrade_blocked: None,
            reservation: None,
            sign: None,
        },
    });
    r.structures.push(Structure {
        id: ObjId::from_u64(5002),
        pos: Pos::new(20, 20).unwrap(),
        owner: Some(U1),
        hits: SPAWN_HITS,
        hits_max: SPAWN_HITS,
        store: Store::with_resource_capacity(ResourceType::Energy, SPAWN_ENERGY_CAPACITY),
        off: false,
        data: StructureData::Spawn { name: "S1".into(), spawning: None },
    });
    w.insert_room(r);
    let mut unclaim = BTreeMap::new();
    unclaim.insert(
        rname,
        vec![(
            U1,
            Intent::Controller { actor: ObjId::from_u64(5001), action: ControllerAction::Unclaim },
        )],
    );
    w.step(&unclaim);
    assert!(w.active_rooms.contains(&rname), "unclaimed room must stay active for T+1 off sync");
    w.step(&BTreeMap::new());
    assert!(
        w.rooms[&rname].structure(ObjId::from_u64(5002)).unwrap().off,
        "spawn.off must become true after unclaim without waking externally"
    );
}

#[test]
fn diff_cross_room_targets_resolve_globally_then_fail_range() {
    use overtick_engine::validate::{IntentValidationCtx, validate_visible_intent};

    let home: RoomName = "W1N1".parse().unwrap();
    let away: RoomName = "W2N1".parse().unwrap();
    let mut a = RoomState::empty(home, Terrain::plain());
    let mut b = RoomState::empty(away, Terrain::plain());
    let at = |x, y| Pos::new(x, y).unwrap();

    let mut worker = Creep::new(
        ObjId::from_u64(10),
        "w",
        U1,
        at(25, 25),
        &[
            BodyPartType::Work,
            BodyPartType::Carry,
            BodyPartType::Carry,
            BodyPartType::Attack,
            BodyPartType::RangedAttack,
            BodyPartType::Heal,
            BodyPartType::Claim,
            BodyPartType::Move,
        ],
    );
    worker.store.add(ResourceType::Energy, 50);
    a.creeps.push(worker);
    a.structures.push(make_spawn(30, at(40, 40), U2, "Foe1", 300, false));

    let src = |id, energy| Source {
        id: ObjId::from_u64(id),
        pos: at(25, 25),
        energy,
        energy_capacity: 3000,
        next_regeneration_time: None,
        invader_harvested: 0,
    };
    b.sources.push(src(20, 0));
    b.sources.push(src(21, 100));
    b.minerals.push(Mineral {
        id: ObjId::from_u64(22),
        pos: at(24, 24),
        mineral_type: ResourceType::Hydrogen,
        amount: 0,
        density: 2,
        next_regeneration_time: None,
    });
    b.structures.push(make_controller(23, at(26, 26), None, 0, None));
    b.creeps.push(Creep::new(ObjId::from_u64(24), "foe", U2, at(25, 24), &[BodyPartType::Move]));
    let mut unborn =
        Creep::new(ObjId::from_u64(25), "unborn", U2, at(24, 25), &[BodyPartType::Move]);
    unborn.spawning = true;
    b.creeps.push(unborn);
    let mut cont_store = Store::with_general_capacity(CONTAINER_CAPACITY);
    cont_store.add(ResourceType::Energy, 100);
    b.structures.push(Structure {
        id: ObjId::from_u64(26),
        pos: at(26, 25),
        owner: None,
        hits: CONTAINER_HITS,
        hits_max: CONTAINER_HITS,
        store: cont_store,
        off: false,
        data: StructureData::Container { next_decay_time: 500 },
    });
    b.sites.push(ConstructionSite {
        id: ObjId::from_u64(27),
        pos: at(27, 25),
        owner: U1,
        structure_type: StructureType::Road,
        progress: 0,
        progress_total: 300,
        name: None,
    });
    b.resources.push(DroppedResource {
        id: ObjId::from_u64(28),
        pos: at(27, 26),
        resource_type: ResourceType::Energy,
        amount: 10,
    });
    b.structures.push(make_extension(29, at(28, 25), U2, 0));

    let id = |n: u64| ObjId::from_u64(n);
    let cases: Vec<(&str, CreepAction)> = vec![
        ("harvest(o(20))", CreepAction::Harvest(id(20))),
        ("harvest(o(21))", CreepAction::Harvest(id(21))),
        ("harvest(o(22))", CreepAction::Harvest(id(22))),
        ("upgradeController(o(23))", CreepAction::UpgradeController(id(23))),
        ("claimController(o(23))", CreepAction::ClaimController(id(23))),
        ("reserveController(o(23))", CreepAction::ReserveController(id(23))),
        ("attackController(o(23))", CreepAction::AttackController(id(23))),
        (
            "signController(o(23), 'x')",
            CreepAction::SignController { target: id(23), text: "x".into() },
        ),
        ("attack(o(24))", CreepAction::Attack(id(24))),
        ("rangedAttack(o(24))", CreepAction::RangedAttack(id(24))),
        ("heal(o(24))", CreepAction::Heal(id(24))),
        ("rangedHeal(o(24))", CreepAction::RangedHeal(id(24))),
        ("pull(o(24))", CreepAction::Pull(id(24))),
        ("move(o(24))", CreepAction::MoveToCreep(id(24))),
        ("pull(o(25))", CreepAction::Pull(id(25))),
        (
            "transfer(o(25), 'energy')",
            CreepAction::Transfer { target: id(25), resource: ResourceType::Energy, amount: None },
        ),
        (
            "withdraw(o(26), 'energy')",
            CreepAction::Withdraw { target: id(26), resource: ResourceType::Energy, amount: None },
        ),
        (
            "transfer(o(26), 'energy')",
            CreepAction::Transfer { target: id(26), resource: ResourceType::Energy, amount: None },
        ),
        (
            "transfer(o(23), 'energy')",
            CreepAction::Transfer { target: id(23), resource: ResourceType::Energy, amount: None },
        ),
        (
            "transfer(o(29), 'H')",
            CreepAction::Transfer {
                target: id(29),
                resource: ResourceType::Hydrogen,
                amount: None,
            },
        ),
        ("dismantle(o(26))", CreepAction::Dismantle(id(26))),
        ("repair(o(26))", CreepAction::Repair(id(26))),
        ("build(o(27))", CreepAction::Build(id(27))),
        ("pickup(o(28))", CreepAction::Pickup(id(28))),
    ];

    let mut objs = room_to_oracle_objects(&a);
    objs.extend(room_to_oracle_objects(&b));
    let room_objs: Map =
        objs.into_iter().map(|o| (o.get_str("_id").unwrap().to_owned(), o)).collect();
    let mut cases: Vec<(String, Intent)> = cases
        .into_iter()
        .map(|(js, action)| (format!("c.{js}"), Intent::Creep { actor: id(10), action }))
        .collect();
    // `spawnCreep` rejects empty `directions` before the ownership check.
    cases.push((
        "o(30).spawnCreep([MOVE], 'x', {directions: []})".to_owned(),
        Intent::Spawn {
            actor: id(30),
            action: SpawnAction::SpawnCreep {
                name: "x".into(),
                body: vec![BodyPartType::Move],
                directions: Some(SmallVec::new()),
                energy_structures: None,
            },
        },
    ));
    let calls = cases.iter().map(|(js, _)| js.as_str()).collect::<Vec<_>>().join(",");
    let probe_fn = format!(
        "function() {{ const o = (n) => Game.getObjectById(n.toString(16).padStart(24, '0')); \
         const c = Game.creeps.w; return [{calls}]; }}"
    );
    assert_eq!(id(28).to_string(), format!("{:024x}", 28), "probe id encoding");
    let req = json!({
        "mode": "game_api",
        "time": 100,
        "roomName": home.to_string(),
        "extraRooms": [{ "name": away.to_string(), "terrain": b.terrain.to_screeps_str() }],
        "userId": uid_str(U1),
        "users": {
            uid_str(U1): { "_id": uid_str(U1), "username": "p1", "gcl": 1_000_000_000, "power": 0, "rooms": [] },
            uid_str(U2): { "_id": uid_str(U2), "username": "p2", "gcl": 0, "power": 0, "rooms": [] }
        },
        "terrain": a.terrain.to_screeps_str(),
        "roomObjects": Value::from(room_objs),
        "probeFn": probe_fn,
    })
    .encode();
    let mut child = Command::new("node")
        .arg(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../oracle/api_diff_probe.cjs"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(req.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "oracle stderr: {}", String::from_utf8_lossy(&out.stderr));
    let mut bytes = out.stdout;
    let oracle = simd_json::to_owned_value(&mut bytes).unwrap();

    let codes: Vec<i64> =
        oracle.as_array().unwrap().iter().filter_map(ValueAsScalar::as_i64).collect();
    for code in [-6, -7, -9] {
        assert!(codes.contains(&code), "oracle probe lacks {code}: {codes:?}");
    }
    let visible: BTreeMap<RoomName, RoomState> = [(home, a.clone()), (away, b)].into();
    let ctx = IntentValidationCtx::default();
    for (i, (js, intent)) in cases.into_iter().enumerate() {
        let ours = validate_visible_intent(&a, &visible, 100, U1, &intent, &ctx, None)
            .err()
            .map_or(0, |e| i64::from(e.as_i8()));
        assert_eq!(Some(ours), oracle[i].as_i64(), "{js}");
    }
}

#[test]
fn diff_timed_walls_hits_max_unowned_controller_removal_and_any_hit_clears() {
    let timed = |id, x, owner| Structure {
        id: ObjId::from_u64(id),
        pos: Pos::new(x, 30).unwrap(),
        owner,
        hits: 1000,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::ConstructedWall { decay_time: Some(5000), newbie_wall: false },
    };

    // Owned RCL2 room: timed walls get WALL_HITS_MAX; hitting an ownerless one clears owned ones.
    let mut owned = RoomState::empty("W1N1".parse().unwrap(), Terrain::plain());
    owned.structures.push(make_controller(1, Pos::new(5, 5).unwrap(), Some(U1), 2, None));
    owned.structures.push(timed(2, 10, None));
    owned.structures.push(timed(3, 20, Some(U2)));
    let mut atk = Creep::new(
        ObjId::from_u64(4),
        "atk",
        U1,
        Pos::new(10, 31).unwrap(),
        &[BodyPartType::Attack, BodyPartType::Move],
    );
    atk.age_time = Some(1000);
    owned.creeps.push(atk);
    assert_parity(&owned, 100, &[vec![]]);
    assert_parity(
        &owned,
        100,
        &[vec![(
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(4),
                action: CreepAction::Attack(ObjId::from_u64(2)),
            },
        )]],
    );

    // Unowned controller removes every timed wall, owned or not.
    let mut unowned = RoomState::empty("W2N1".parse().unwrap(), Terrain::plain());
    unowned.structures.push(make_controller(1, Pos::new(5, 5).unwrap(), None, 0, None));
    unowned.structures.push(timed(2, 10, None));
    unowned.structures.push(timed(3, 20, Some(U2)));
    assert_parity(&unowned, 100, &[vec![]]);

    // No controller: timed walls stay until decay.
    let mut bare = RoomState::empty("W3N1".parse().unwrap(), Terrain::plain());
    bare.structures.push(timed(2, 10, None));
    bare.structures.push(timed(3, 20, Some(U2)));
    assert_parity(&bare, 100, &[vec![]]);
}

#[test]
fn diff_summoned_invader_empty_corpse_and_despawn_on_foreign_creeps() {
    let p = |x, y| Pos::new(x, y).unwrap();
    let creep = |id, name: &str, owner, pos, parts: &[BodyPartType]| {
        let mut c = Creep::new(ObjId::from_u64(id), name, owner, pos, parts);
        c.age_time = Some(1000);
        c
    };
    let invader = |id, name, pos, summoner| {
        let mut c =
            creep(id, name, UserId::INVADER, pos, &[BodyPartType::Work, BodyPartType::Move]);
        c.body[0].boost = Some(ResourceType::ZynthiumHydride);
        c.body[1].hits = 0;
        c.hits = 100;
        c.user_summoned = summoner;
        c
    };
    let attack = |actor, target| {
        (
            U1,
            Intent::Creep {
                actor: ObjId::from_u64(actor),
                action: CreepAction::Attack(ObjId::from_u64(target)),
            },
        )
    };

    // A killed summoned invader leaves an empty tombstone despite its boosted part.
    let mut owned = RoomState::empty("W1N1".parse().unwrap(), Terrain::plain());
    owned.structures.push(make_controller(1, p(5, 5), Some(U1), 3, None));
    owned.creeps.push(invader(2, "summoned", p(20, 20), Some(U1)));
    for (id, x) in [(4, 20), (5, 21), (6, 22)] {
        let name = format!("a{id}");
        owned.creeps.push(creep(id, &name, U1, p(x, 21), &[BodyPartType::Attack]));
    }
    assert_parity(&owned, 100, &[(4..7).map(|a| attack(a, 2)).collect()]);

    // A foreign creep makes the summoned invader vanish; the owner's own creeps do not.
    let mut visited = RoomState::empty("W1N1".parse().unwrap(), Terrain::plain());
    visited.structures.push(make_controller(1, p(5, 5), Some(U1), 3, None));
    visited.creeps.push(invader(2, "summoned", p(20, 20), Some(U1)));
    visited.creeps.push(creep(4, "mine", U1, p(40, 40), &[BodyPartType::Move]));
    assert_parity(&visited, 100, &[vec![]]);
    visited.creeps.push(creep(5, "guest", U2, p(45, 45), &[BodyPartType::Move]));
    assert_parity(&visited, 100, &[vec![]]);

    // Reserved room: the controller has no owner, so even the summoner's creeps count.
    let mut reserved = RoomState::empty("W1N1".parse().unwrap(), Terrain::plain());
    reserved.structures.push(make_controller(1, p(5, 5), None, 0, None));
    reserved.creeps.push(invader(2, "summoned", p(20, 20), Some(U1)));
    reserved.creeps.push(creep(4, "mine", U1, p(40, 40), &[BodyPartType::Move]));
    assert_parity(&reserved, 100, &[vec![]]);
}

#[test]
fn diff_calc_spawns_off_takes_effect_next_tick() {
    // RCL2 allows 5 extensions; all 6 start `off: false`, so the farthest is still drained this
    // tick and only switched off for the next one.
    let p = |x, y| Pos::new(x, y).unwrap();
    let mut room = RoomState::empty("W1N1".parse().unwrap(), Terrain::plain());
    room.structures.push(make_controller(1, p(5, 5), Some(U1), 2, None));
    room.structures.push(make_spawn(2, p(25, 25), U1, "Spawn1", 0, false));
    for i in 0..6 {
        room.structures.push(make_extension(10 + i, p(10 + i as u8 * 3, 10), U1, 50));
    }
    let spawn = (
        U1,
        Intent::Spawn {
            actor: ObjId::from_u64(2),
            action: SpawnAction::SpawnCreep {
                name: "c".into(),
                body: vec![
                    BodyPartType::Work,
                    BodyPartType::Work,
                    BodyPartType::Carry,
                    BodyPartType::Move,
                ],
                directions: None,
                energy_structures: None,
            },
        },
    );
    assert_parity(&room, 100, &[vec![spawn], vec![]]);

    // Level-up: newly allowed extensions stay off (undrained) for one more tick.
    let mut capped = room.clone();
    for s in &mut capped.structures {
        s.off = s.id == ObjId::from_u64(15);
        if let StructureData::Controller { level, .. } = &mut s.data {
            *level = 3;
        }
    }
    let spawn_all = |name: &str| {
        (
            U1,
            Intent::Spawn {
                actor: ObjId::from_u64(2),
                action: SpawnAction::SpawnCreep {
                    name: name.into(),
                    body: vec![BodyPartType::Work; 3],
                    directions: None,
                    energy_structures: None,
                },
            },
        )
    };
    assert_parity(&capped, 100, &[vec![spawn_all("a")], vec![], vec![spawn_all("b")]]);
}

#[test]
fn diff_ownerless_timed_walls_keep_hits_under_every_attack() {
    let p = |x, y| Pos::new(x, y).unwrap();
    let wall = |id, pos| Structure {
        id: ObjId::from_u64(id),
        pos,
        owner: None,
        hits: 1000,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::ConstructedWall { decay_time: Some(5000), newbie_wall: false },
    };
    let mut room = RoomState::empty("W1N1".parse().unwrap(), Terrain::plain());
    room.structures.push(make_controller(1, p(5, 5), Some(U1), 3, None));
    room.structures.push(make_tower(2, p(40, 40), U1, 1000));
    room.structures.extend([wall(3, p(10, 10)), wall(4, p(20, 20)), wall(5, p(30, 30))]);
    room.structures.push(wall(6, p(25, 25)));
    room.nukes.push(Nuke {
        id: ObjId::from_u64(7),
        pos: p(25, 25),
        launch_room: "W1N0".parse().unwrap(),
        land_time: 101,
    });
    let mut ranged =
        Creep::new(ObjId::from_u64(8), "r", U1, p(10, 12), &[BodyPartType::RangedAttack]);
    ranged.age_time = Some(1000);
    let mut mass =
        Creep::new(ObjId::from_u64(9), "m", U1, p(20, 21), &[BodyPartType::RangedAttack]);
    mass.age_time = Some(1000);
    room.creeps.extend([ranged, mass]);

    let tick = || {
        vec![
            (
                U1,
                Intent::Creep {
                    actor: ObjId::from_u64(8),
                    action: CreepAction::RangedAttack(ObjId::from_u64(3)),
                },
            ),
            (
                U1,
                Intent::Creep { actor: ObjId::from_u64(9), action: CreepAction::RangedMassAttack },
            ),
            (
                U1,
                Intent::Tower {
                    actor: ObjId::from_u64(2),
                    action: TowerAction::Attack(ObjId::from_u64(5)),
                },
            ),
        ]
    };
    assert_parity(&room, 100, &[tick(), tick()]);

    // Divergence: official grants dismantle energy every tick from such a wall; overtick none.
    let mut dismantler = Creep::new(
        ObjId::from_u64(10),
        "d",
        U1,
        p(11, 11),
        &[BodyPartType::Work, BodyPartType::Carry],
    );
    dismantler.age_time = Some(1000);
    room.nukes.clear();
    room.creeps.push(dismantler);
    let dismantle = Intent::Creep {
        actor: ObjId::from_u64(10),
        action: CreepAction::Dismantle(ObjId::from_u64(3)),
    };
    let (codes, _) = process_room(&mut room, 100, &[(U1, dismantle)]);
    assert_eq!(codes, [ErrorCode::Ok]);
    assert_eq!(room.structure(ObjId::from_u64(3)).map(|s| s.hits), Some(1000));
    assert_eq!(room.creep(ObjId::from_u64(10)).map(|c| c.store.used()), Some(0));
}

#[test]
fn diff_power_creep_cross_room_targets_fail_range() {
    use overtick_engine::validate::{IntentValidationCtx, validate_visible_intent};
    use overtick_types::{PowerClass, PowerCreep, PowerCreepAction, PowerId, PowerState};

    let home: RoomName = "W1N1".parse().unwrap();
    let away: RoomName = "W2N1".parse().unwrap();
    let at = |x, y| Pos::new(x, y).unwrap();
    let id = |n: u64| ObjId::from_u64(n);
    let mut a = RoomState::empty(home, Terrain::plain());
    let mut b = RoomState::empty(away, Terrain::plain());
    let mut store = Store::with_general_capacity(1000);
    store.add(ResourceType::Ops, 100);
    a.power_creeps.push(PowerCreep {
        id: id(10),
        name: "pc".into(),
        owner: U1,
        class: PowerClass::Operator,
        pos: at(25, 25),
        level: 1,
        hits: 1000,
        hits_max: 1000,
        age_time: 5000,
        store,
        powers: [(PowerId::OperateSpawn, PowerState { level: 1, cooldown_time: 0 })].into(),
        say: None,
    });
    b.structures.push(make_controller(20, at(25, 26), Some(U2), 8, None));
    b.structures.push(make_spawn(21, at(25, 25), U2, "Foe1", 300, false));
    b.structures.push(Structure {
        id: id(22),
        pos: at(24, 25),
        owner: None,
        hits: POWER_BANK_HITS,
        hits_max: POWER_BANK_HITS,
        store: Store::default(),
        off: false,
        data: StructureData::PowerBank { decay_time: 5000 },
    });
    b.structures.push(Structure {
        id: id(23),
        pos: at(26, 25),
        owner: Some(U2),
        hits: POWER_SPAWN_HITS,
        hits_max: POWER_SPAWN_HITS,
        store: Store::default(),
        off: false,
        data: StructureData::PowerSpawn,
    });

    let cases = [
        (
            "usePower(PWR_OPERATE_SPAWN, o(21))",
            PowerCreepAction::UsePower { power: PowerId::OperateSpawn, target: Some(id(21)) },
        ),
        ("enableRoom(o(20))", PowerCreepAction::EnableRoom(id(20))),
        ("renew(o(22))", PowerCreepAction::Renew(id(22))),
        ("renew(o(23))", PowerCreepAction::Renew(id(23))),
    ];

    let mut objs = room_to_oracle_objects(&a);
    objs.extend(room_to_oracle_objects(&b));
    objs.push(json!({
        "_id": id(10).to_string(), "type": "powerCreep", "room": home.to_string(), "x": 25, "y": 25,
        "user": uid_str(U1), "name": "pc", "hits": 1000, "hitsMax": 1000, "ageTime": 5000,
        "store": { "ops": 100 }, "storeCapacity": 1000,
    }));
    let room_objs: Map =
        objs.into_iter().map(|o| (o.get_str("_id").unwrap().to_owned(), o)).collect();
    let calls = cases.iter().map(|(js, _)| format!("pc.{js}")).collect::<Vec<_>>().join(",");
    let probe_fn = format!(
        "function() {{ const o = (n) => Game.getObjectById(n.toString(16).padStart(24, '0')); \
         const pc = Game.powerCreeps.pc; return [{calls}]; }}"
    );
    let req = json!({
        "mode": "game_api",
        "time": 100,
        "roomName": home.to_string(),
        "extraRooms": [{ "name": away.to_string(), "terrain": b.terrain.to_screeps_str() }],
        "userId": uid_str(U1),
        "users": {
            uid_str(U1): { "_id": uid_str(U1), "username": "p1", "gcl": 1_000_000_000, "power": 1_000_000, "rooms": [] },
            uid_str(U2): { "_id": uid_str(U2), "username": "p2", "gcl": 0, "power": 0, "rooms": [] }
        },
        "userPowerCreeps": {
            id(10).to_string(): {
                "_id": id(10).to_string(), "name": "pc", "className": "operator", "user": uid_str(U1),
                "level": 1, "hitsMax": 1000, "storeCapacity": 1000,
                "powers": { "2": { "level": 1 } },
            }
        },
        "terrain": a.terrain.to_screeps_str(),
        "roomObjects": Value::from(room_objs),
        "probeFn": probe_fn,
    })
    .encode();
    let mut child = Command::new("node")
        .arg(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../oracle/api_diff_probe.cjs"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(req.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "oracle stderr: {}", String::from_utf8_lossy(&out.stderr));
    let mut bytes = out.stdout;
    let oracle = simd_json::to_owned_value(&mut bytes).unwrap();

    let visible: BTreeMap<RoomName, RoomState> = [(home, a.clone()), (away, b)].into();
    let ctx = IntentValidationCtx::default();
    for (i, (js, action)) in cases.into_iter().enumerate() {
        let intent = Intent::PowerCreep { actor: id(10), action };
        let ours = validate_visible_intent(&a, &visible, 100, U1, &intent, &ctx, None)
            .err()
            .map_or(0, |e| i64::from(e.as_i8()));
        assert_eq!(Some(ours), oracle[i].as_i64(), "{js}");
        assert_eq!(ours, i64::from(ErrorCode::NotInRange.as_i8()), "{js}");
    }
}

#[test]
fn diff_link_frozen_zero_amount_still_transfers_zero_with_cooldown() {
    // l1 freezes 0 against a full hub that l2 empties first in the same tick.
    let p = |x, y| Pos::new(x, y).unwrap();
    let mut room = RoomState::empty("W1N1".parse().unwrap(), Terrain::plain());
    room.structures.push(make_controller(1, p(10, 10), Some(U1), 6, None));
    room.structures.push(make_link(3, p(25, 20), U1, 800, 0));
    room.structures.push(make_link(4, p(30, 20), U1, 0, 0));
    room.structures.push(make_link(2, p(20, 20), U1, 400, 0));
    let transfer = |actor, target| {
        (
            U1,
            Intent::LinkTransfer {
                actor: ObjId::from_u64(actor),
                target: ObjId::from_u64(target),
                amount: None,
            },
        )
    };
    assert_parity(&room, 100, &[vec![transfer(3, 4), transfer(2, 3)]]);
}

#[test]
fn diff_orphaned_spawning_creep_uses_busy_spawn_directions() {
    let p = |x, y| Pos::new(x, y).unwrap();
    let mut room = RoomState::empty("W1N1".parse().unwrap(), Terrain::plain());
    room.structures.push(make_controller(1, p(10, 10), Some(U1), 2, None));
    let mut spawn = make_spawn(2, p(25, 25), U1, "S", 300, false);
    spawn.data = StructureData::Spawn {
        name: "S".into(),
        spawning: Some(overtick_types::SpawningCreep {
            name: "b".into(),
            need_time: 30,
            spawn_time: 120,
            directions: SmallVec::from_slice(&[Direction::Bottom]),
        }),
    };
    room.structures.push(spawn);
    for (id, name) in [(3, "a"), (4, "b")] {
        let mut c = Creep::new(ObjId::from_u64(id), name, U1, p(25, 25), &[BodyPartType::Move]);
        c.spawning = true;
        room.creeps.push(c);
    }
    assert_parity(&room, 100, &[vec![]]);
}
