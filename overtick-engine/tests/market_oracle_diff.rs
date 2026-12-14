#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

use overtick_engine::{RoomState, World};
use overtick_types::{
    Effect, EffectId, GlobalIntent, MarketAction, MarketOrder, ObjId, OrderType, Pos, ResourceType,
    RoomName, Store, Structure, StructureData, StructureType, Terrain, UserId,
    constants::{TERMINAL_CAPACITY, TERMINAL_HITS},
};
use simd_json::{OwnedValue as Value, StaticNode, json, owned::Object as Map, prelude::*};
use smallvec::SmallVec;

const U1: UserId = UserId(10);
const U2: UserId = UserId(20);
const U3: UserId = UserId(30);

fn uid_str(u: UserId) -> String {
    format!("u{}", u.0)
}

fn oracle_market_script() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../oracle/market_step.cjs")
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

fn world_to_oracle(world: &World) -> (Value, Vec<Value>, Vec<Value>) {
    let mut users = Map::new();
    for (&uid, u) in &world.users {
        users.insert(
            uid_str(uid),
            json!({
                "_id": uid_str(uid),
                "username": u.username,
                "money": u.credits_milli,
                "resources": {},
            }),
        );
    }

    let mut objects = Vec::new();
    for (&rname, room) in &world.rooms {
        for st in &room.structures {
            if st.structure_type() != StructureType::Terminal {
                continue;
            }
            let cooldown_time = match st.data {
                StructureData::Terminal { cooldown_time } => cooldown_time,
                _ => 0,
            };
            let mut obj = json!({
                "_id": st.id.to_string(),
                "type": "terminal",
                "room": rname.to_string(),
                "x": st.pos.x(),
                "y": st.pos.y(),
                "store": store_to_json(&st.store),
                "storeCapacity": TERMINAL_CAPACITY,
                "cooldownTime": cooldown_time,
            });
            if let Some(owner) = st.owner {
                obj.insert("user", uid_str(owner)).unwrap();
            }
            if let Some(effects) = room.effects.get(&st.id) {
                obj.insert(
                    "effects",
                    json!(
                        effects
                            .iter()
                            .map(|e| json!({
                                "power": e.id.0,
                                "level": e.level,
                                "endTime": e.end_time,
                            }))
                            .collect::<Vec<_>>()
                    ),
                )
                .unwrap();
            }
            objects.push(obj);
        }
    }

    let mut orders = Vec::new();
    for o in world.orders.values() {
        let mut obj = json!({
            "_id": o.id.to_string(),
            "created": o.created,
            "createdTimestamp": 1_900_000_000_000_i64,
            "active": o.active,
            "type": simd_json::serde::to_owned_value(o.order_type).unwrap(),
            "resourceType": simd_json::serde::to_owned_value(o.resource_type).unwrap(),
            "roomName": o.room_name.map(|r| r.to_string()),
            "price": o.price_milli,
            "totalAmount": o.total_amount,
            "remainingAmount": o.remaining_amount,
            "amount": o.amount,
        });
        if let Some(u) = o.user {
            obj.insert("user", uid_str(u)).unwrap();
        }
        orders.push(obj);
    }

    (Value::from(users), objects, orders)
}

fn global_intent_to_oracle(user: UserId, intent: &GlobalIntent) -> Value {
    let GlobalIntent::Market(action) = intent else {
        panic!("expected Market intent");
    };
    let (method, payload) = match action {
        MarketAction::CreateOrder {
            order_type,
            resource_type,
            price_milli,
            total_amount,
            room_name,
        } => (
            "createOrder",
            json!({
                "type": simd_json::serde::to_owned_value(order_type).unwrap(),
                "resourceType": simd_json::serde::to_owned_value(resource_type).unwrap(),
                "price": (*price_milli as f64) / 1000.0,
                "totalAmount": total_amount,
                "roomName": room_name.map(|r| r.to_string()),
            }),
        ),
        MarketAction::CancelOrder(id) => ("cancelOrder", json!({ "orderId": id.to_string() })),
        MarketAction::ChangeOrderPrice { order_id, new_price_milli } => (
            "changeOrderPrice",
            json!({
                "orderId": order_id.to_string(),
                "newPrice": (*new_price_milli as f64) / 1000.0,
            }),
        ),
        MarketAction::ExtendOrder { order_id, add_amount } => (
            "extendOrder",
            json!({
                "orderId": order_id.to_string(),
                "addAmount": add_amount,
            }),
        ),
        MarketAction::Deal { order_id, amount, target_room } => (
            "deal",
            json!({
                "orderId": order_id.to_string(),
                "amount": amount,
                "targetRoomName": target_room.map(|r| r.to_string()),
            }),
        ),
    };
    json!({
        "user": uid_str(user),
        "method": method,
        "payload": payload,
    })
}

fn run_market_oracle(world: &World, tick_intents: &[Vec<(UserId, GlobalIntent)>]) -> Value {
    let (users, objects, orders) = world_to_oracle(world);
    let payload = json!({
        "time": world.time,
        "users": users,
        "objects": objects,
        "orders": orders,
        "tickIntents": tick_intents
            .iter()
            .map(|batch| batch.iter().map(|(u, i)| global_intent_to_oracle(*u, i)).collect::<Vec<_>>())
            .collect::<Vec<_>>(),
    });

    let mut child = Command::new("node")
        .arg(oracle_market_script())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn market oracle");

    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(simd_json::to_string(&payload).unwrap().as_bytes())
        .unwrap();

    let mut output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "market oracle failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    simd_json::to_owned_value(&mut output.stdout).unwrap()
}

fn assert_market_parity(initial: &World, tick_intents: &[Vec<(UserId, GlobalIntent)>]) {
    let oracle = run_market_oracle(initial, tick_intents);
    let mut world = initial.clone();
    let empty_room_intents = BTreeMap::new();

    for (tick_idx, batch) in tick_intents.iter().enumerate() {
        let report = world.step_with_global(&empty_room_intents, batch);
        let rust_codes: Vec<i64> =
            report.global_codes.iter().map(|c| i64::from(c.as_i8())).collect();
        let oracle_codes: Vec<i64> = oracle["ticks"][tick_idx]["codes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_i64().unwrap())
            .collect();
        assert_eq!(rust_codes, oracle_codes, "tick {tick_idx} global error codes diverged");
    }

    // 1. Compare user credits (millicredits)
    for (&uid, u) in &world.users {
        let oracle_money = oracle["users"][uid_str(uid).as_str()]["money"].as_u64().unwrap();
        assert_eq!(u.credits_milli, oracle_money, "user {} credits diverged", uid_str(uid));
    }

    // 2. Compare terminal stores & cooldowns
    let oracle_objs = oracle["objects"].as_array().unwrap();
    for (&rname, room) in &world.rooms {
        for st in &room.structures {
            if st.structure_type() != StructureType::Terminal {
                continue;
            }
            let o = oracle_objs
                .iter()
                .find(|v| v["_id"].as_str() == Some(&st.id.to_string()))
                .expect("oracle terminal missing");
            let rust_cd = match st.data {
                StructureData::Terminal { cooldown_time } => cooldown_time,
                _ => 0,
            };
            assert_eq!(
                u64::from(rust_cd),
                o.get("cooldownTime").and_then(Value::as_u64).unwrap_or(0),
                "terminal cooldown in {rname} diverged"
            );
            let mut rust_store = Map::new();
            for (r, a) in st.store.iter() {
                if a > 0 {
                    let k =
                        simd_json::serde::to_owned_value(r).unwrap().as_str().unwrap().to_owned();
                    rust_store.insert(k, json!(a));
                }
            }
            let mut oracle_store = Map::new();
            if let Some(map) = o.get("store").and_then(Value::as_object) {
                for (k, v) in map {
                    if v.as_u64().unwrap_or(0) > 0 {
                        oracle_store.insert(k.clone(), v.clone());
                    }
                }
            }
            assert_eq!(rust_store, oracle_store, "terminal store in {rname} diverged");
        }
    }

    // 3. Compare orders (ignoring generated _id for newly created orders)
    let mut rust_orders: Vec<Value> = world
        .orders
        .values()
        .map(|o| {
            json!({
                "user": o.user.map(uid_str),
                "type": simd_json::serde::to_owned_value(o.order_type).unwrap(),
                "resourceType": simd_json::serde::to_owned_value(o.resource_type).unwrap(),
                "roomName": o.room_name.map(|r| r.to_string()),
                "price": o.price_milli,
                "totalAmount": o.total_amount,
                "remainingAmount": o.remaining_amount,
                "amount": o.amount,
                "active": o.active,
                "created": o.created,
            })
        })
        .collect();
    let mut oracle_orders: Vec<Value> = oracle["orders"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| {
            json!({
                "user": o.get("user").cloned().unwrap_or(Value::Static(StaticNode::Null)),
                "type": o["type"].clone(),
                "resourceType": o["resourceType"].clone(),
                "roomName": o["roomName"].clone(),
                "price": o["price"].clone(),
                "totalAmount": o["totalAmount"].clone(),
                "remainingAmount": o["remainingAmount"].clone(),
                "amount": o["amount"].clone(),
                "active": o["active"].clone(),
                "created": o["created"].clone(),
            })
        })
        .collect();
    rust_orders.sort_by_key(canonical_json);
    oracle_orders.sort_by_key(canonical_json);
    assert_eq!(rust_orders, oracle_orders, "market orders state diverged");
}

fn add_terminal_room(
    world: &mut World,
    room_name: &str,
    term_id: u64,
    owner: Option<UserId>,
    resources: &[(ResourceType, u32)],
) -> (RoomName, ObjId) {
    let rname: RoomName = room_name.parse().unwrap();
    let mut room = RoomState::empty(rname, Terrain::plain());
    let mut store = Store::with_general_capacity(TERMINAL_CAPACITY);
    for &(res, amt) in resources {
        store.add(res, amt);
    }
    let id = ObjId::from_u64(term_id);
    room.structures.push(Structure {
        id,
        pos: Pos::new(25, 25).unwrap(),
        owner,
        hits: TERMINAL_HITS,
        hits_max: TERMINAL_HITS,
        store,
        off: false,
        data: StructureData::Terminal { cooldown_time: 0 },
    });
    world.insert_room(room);
    (rname, id)
}

#[test]
fn diff_market_create_activate_extend_price_change_and_cancel() {
    let mut world = World::new(100);
    world.register_user(U1, "alice");
    world.register_user(U2, "bob");
    world.users.get_mut(&U1).unwrap().credits_milli = 500_000; // 500.0 credits
    world.users.get_mut(&U2).unwrap().credits_milli = 500_000;

    let (r1, _) = add_terminal_room(
        &mut world,
        "W0N0",
        1,
        Some(U1),
        &[(ResourceType::Energy, 20_000), (ResourceType::Oxygen, 300)],
    );
    let (r2, _) =
        add_terminal_room(&mut world, "W1N0", 2, Some(U2), &[(ResourceType::Energy, 20_000)]);

    // Pre-existing active order to test extendOrder, changeOrderPrice + _skip, and cancelOrder
    let ord_price_id = ObjId::from_u64(100);
    world.orders.insert(
        ord_price_id,
        MarketOrder {
            id: ord_price_id,
            user: Some(U1),
            order_type: OrderType::Sell,
            resource_type: ResourceType::Oxygen,
            room_name: Some(r1),
            price_milli: 2_000, // 2.000
            total_amount: 100,
            remaining_amount: 100,
            amount: 100,
            active: true,
            created: 90,
        },
    );
    let ord_cancel_id = ObjId::from_u64(101);
    world.orders.insert(
        ord_cancel_id,
        MarketOrder {
            id: ord_cancel_id,
            user: Some(U1),
            order_type: OrderType::Sell,
            resource_type: ResourceType::Oxygen,
            room_name: Some(r1),
            price_milli: 1_500,
            total_amount: 50,
            remaining_amount: 50,
            amount: 50,
            active: true,
            created: 90,
        },
    );

    // Tick 100:
    // - U1 creates new Buy order (activates on tick 101!)
    // - U1 tries creating order in U2's room -> NotOwner
    // - U1 extends ord_price_id (+50, pays 5% fee)
    // - U1 raises price of ord_price_id (2.0 -> 3.0, pays 5% delta fee on remaining, sets _skip!)
    // - U2 attempts deal on ord_price_id same tick -> passes sync check, skipped by _skip!
    // - U1 cancels ord_cancel_id; U2 attempts deal on ord_cancel_id -> skipped!
    // Tick 101:
    // - Newly created order activates; U1 lowers ord_price_id price (3.0 -> 2.5, 0 fee).
    assert_market_parity(
        &world,
        &[
            vec![
                (
                    U1,
                    GlobalIntent::Market(MarketAction::CreateOrder {
                        order_type: OrderType::Buy,
                        resource_type: ResourceType::Hydrogen,
                        price_milli: 1_000,
                        total_amount: 200,
                        room_name: Some(r1),
                    }),
                ),
                (
                    U1,
                    GlobalIntent::Market(MarketAction::CreateOrder {
                        order_type: OrderType::Buy,
                        resource_type: ResourceType::Hydrogen,
                        price_milli: 1_000,
                        total_amount: 50,
                        room_name: Some(r2),
                    }),
                ),
                (
                    U1,
                    GlobalIntent::Market(MarketAction::ExtendOrder {
                        order_id: ord_price_id,
                        add_amount: 50,
                    }),
                ),
                (
                    U1,
                    GlobalIntent::Market(MarketAction::ChangeOrderPrice {
                        order_id: ord_price_id,
                        new_price_milli: 3_000,
                    }),
                ),
                (
                    U2,
                    GlobalIntent::Market(MarketAction::Deal {
                        order_id: ord_price_id,
                        amount: 10,
                        target_room: Some(r2),
                    }),
                ),
                (U1, GlobalIntent::Market(MarketAction::CancelOrder(ord_cancel_id))),
                (
                    U2,
                    GlobalIntent::Market(MarketAction::Deal {
                        order_id: ord_cancel_id,
                        amount: 10,
                        target_room: Some(r2),
                    }),
                ),
            ],
            vec![(
                U1,
                GlobalIntent::Market(MarketAction::ChangeOrderPrice {
                    order_id: ord_price_id,
                    new_price_milli: 2_500,
                }),
            )],
        ],
    );
}

#[test]
fn diff_market_deals_distance_sort_energy_cost_cooldown_operate_and_npc() {
    let mut world = World::new(200);
    world.register_user(U1, "alice");
    world.register_user(U2, "bob");
    world.register_user(U3, "carol");
    world.users.get_mut(&U1).unwrap().credits_milli = 1_000_000;
    world.users.get_mut(&U2).unwrap().credits_milli = 1_000_000;
    world.users.get_mut(&U3).unwrap().credits_milli = 1_000_000;

    let (r0, _) = add_terminal_room(
        &mut world,
        "W0N0",
        1,
        Some(U1),
        &[(ResourceType::Energy, 50_000), (ResourceType::Utrium, 1_000)],
    );
    let (r1, t1_id) =
        add_terminal_room(&mut world, "W1N0", 2, Some(U2), &[(ResourceType::Energy, 50_000)]);
    let (r2, _) =
        add_terminal_room(&mut world, "W2N0", 3, Some(U3), &[(ResourceType::Energy, 50_000)]);
    let (r_npc, _) = add_terminal_room(&mut world, "W3N0", 4, None, &[]);

    // Apply PWR_OPERATE_TERMINAL level 2 (0.8x transfer cost & cooldown) to U2's terminal in W1N0
    world.rooms.get_mut(&r1).unwrap().effects.insert(
        t1_id,
        SmallVec::from_slice(&[Effect {
            id: EffectId::PWR_OPERATE_TERMINAL,
            level: 2,
            end_time: 500,
        }]),
    );

    // Limited Sell order (1000 U) in W0N0: W2N0 (dist 2) submits BEFORE W1N0 (dist 1),
    // but W1N0 must win priority because deals sort by distance!
    let sell_u_id = ObjId::from_u64(200);
    world.orders.insert(
        sell_u_id,
        MarketOrder {
            id: sell_u_id,
            user: Some(U1),
            order_type: OrderType::Sell,
            resource_type: ResourceType::Utrium,
            room_name: Some(r0),
            price_milli: 500, // 0.500
            total_amount: 1_000,
            remaining_amount: 1_000,
            amount: 1_000,
            active: true,
            created: 150,
        },
    );

    // NPC Sell order (Energy) in W3N0
    let npc_order_id = ObjId::from_u64(201);
    world.orders.insert(
        npc_order_id,
        MarketOrder {
            id: npc_order_id,
            user: None,
            order_type: OrderType::Sell,
            resource_type: ResourceType::Keanium,
            room_name: Some(r_npc),
            price_milli: 250,
            total_amount: 5_000,
            remaining_amount: 5_000,
            amount: 5_000,
            active: true,
            created: 100,
        },
    );

    // Tick 200:
    // - U3 (W2N0, dist 2) requests 800 U, U2 (W1N0, dist 1, PWR_OPERATE_TERMINAL) requests 700 U.
    //   Distance sort gives U2 700 U first (leaving 300 U for U3!), sets U2 cooldown = 200 + 8 = 208.
    // - U1 buys 400 K from NPC order in W3N0.
    // Tick 201:
    // - U2 attempts another deal while terminal is on cooldown -> Tired!
    assert_market_parity(
        &world,
        &[
            vec![
                (
                    U3,
                    GlobalIntent::Market(MarketAction::Deal {
                        order_id: sell_u_id,
                        amount: 800,
                        target_room: Some(r2),
                    }),
                ),
                (
                    U2,
                    GlobalIntent::Market(MarketAction::Deal {
                        order_id: sell_u_id,
                        amount: 700,
                        target_room: Some(r1),
                    }),
                ),
                (
                    U1,
                    GlobalIntent::Market(MarketAction::Deal {
                        order_id: npc_order_id,
                        amount: 400,
                        target_room: Some(r0),
                    }),
                ),
            ],
            vec![(
                U2,
                GlobalIntent::Market(MarketAction::Deal {
                    order_id: npc_order_id,
                    amount: 100,
                    target_room: Some(r1),
                }),
            )],
        ],
    );
}

#[test]
fn diff_market_buy_energy_credit_clamp_and_order_deactivation() {
    let mut world = World::new(300);
    world.register_user(U1, "buyer");
    world.register_user(U2, "seller");
    // Buyer only has 100.5 credits (100_500 milli) -> at price 2.000 (2000 milli), can afford at most 50 units!
    world.users.get_mut(&U1).unwrap().credits_milli = 100_500;
    world.users.get_mut(&U2).unwrap().credits_milli = 0;

    let (r_buy, _) = add_terminal_room(&mut world, "W0N0", 1, Some(U1), &[]);
    let (r_sell, _) =
        add_terminal_room(&mut world, "W2N0", 2, Some(U2), &[(ResourceType::Energy, 200)]);

    let buy_energy_id = ObjId::from_u64(300);
    world.orders.insert(
        buy_energy_id,
        MarketOrder {
            id: buy_energy_id,
            user: Some(U1),
            order_type: OrderType::Buy,
            resource_type: ResourceType::Energy,
            room_name: Some(r_buy),
            price_milli: 2_000,
            total_amount: 100,
            remaining_amount: 100,
            amount: 50,
            active: true,
            created: 250,
        },
    );

    // Tick 300:
    // - U2 tries selling 180 Energy (180 + transfer_cost > 200) -> NotEnough!
    // - U2 sells 80 Energy -> clamped by buyer's 100.5 credits to 50 Energy!
    //   After deal, buyer has 0.5 credits (< 2.0) -> Buy order auto-deactivates (`active: false, amount: 0`)!
    assert_market_parity(
        &world,
        &[vec![
            (
                U2,
                GlobalIntent::Market(MarketAction::Deal {
                    order_id: buy_energy_id,
                    amount: 180,
                    target_room: Some(r_sell),
                }),
            ),
            (
                U2,
                GlobalIntent::Market(MarketAction::Deal {
                    order_id: buy_energy_id,
                    amount: 80,
                    target_room: Some(r_sell),
                }),
            ),
        ]],
    );
}

#[test]
fn diff_operate_terminal_discounted_validation_for_deal_and_send() {
    use overtick_engine::IntentValidationCtx;
    use overtick_types::{ErrorCode, Intent, constants::terminal_energy_cost};

    let mut world = World::new(400);
    world.register_user(U1, "seller");
    world.register_user(U2, "buyer");
    world.users.get_mut(&U2).unwrap().credits_milli = 1_000_000;

    // Distance 5: base cost for 1000 U is ~862, level 5 PWR_OPERATE_TERMINAL (0.5x) is ~431.
    // Give U2 exactly discounted_cost + 5 (strictly below undiscounted base_cost!).
    let base_cost = terminal_energy_cost(1000, 5);
    let discounted_cost = (f64::from(base_cost) * 0.5).ceil() as u32;
    assert!(discounted_cost + 5 < base_cost);

    let (r_sell, _) = add_terminal_room(
        &mut world,
        "W0N0",
        1,
        Some(U1),
        &[(ResourceType::Utrium, 2000), (ResourceType::Energy, 5000)],
    );
    let (r_buy, t_buy_id) = add_terminal_room(
        &mut world,
        "W5N0",
        2,
        Some(U2),
        &[(ResourceType::Energy, discounted_cost + 5), (ResourceType::Hydrogen, 1000)],
    );
    world.rooms.get_mut(&r_buy).unwrap().structures.push(Structure {
        id: ObjId::from_u64(99),
        pos: Pos::new(10, 10).unwrap(),
        owner: Some(U2),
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
    world.rooms.get_mut(&r_buy).unwrap().effects.insert(
        t_buy_id,
        SmallVec::from_slice(&[Effect {
            id: EffectId::PWR_OPERATE_TERMINAL,
            level: 5,
            end_time: 600,
        }]),
    );

    // 1. Official `@screeps/engine` validates against undiscounted cost -> NotEnough when below base_cost
    let send_intent = Intent::TerminalSend {
        actor: t_buy_id,
        resource: ResourceType::Hydrogen,
        amount: 1000,
        target_room: r_sell,
        description: None,
    };
    let send_res = overtick_engine::validate_intent(
        world.rooms.get(&r_buy).unwrap(),
        world.time,
        U2,
        &send_intent,
        &IntentValidationCtx::default(),
    );
    assert_eq!(send_res, Err(ErrorCode::NotEnough));

    // 2. Market Deal below undiscounted cost returns NotEnough in BOTH overtick and official oracle!
    let ord_id = ObjId::from_u64(400);
    world.orders.insert(
        ord_id,
        MarketOrder {
            id: ord_id,
            user: Some(U1),
            order_type: OrderType::Sell,
            resource_type: ResourceType::Utrium,
            room_name: Some(r_sell),
            price_milli: 1_000,
            total_amount: 1000,
            remaining_amount: 1000,
            amount: 1000,
            active: true,
            created: 350,
        },
    );
    assert_market_parity(
        &world,
        &[vec![(
            U2,
            GlobalIntent::Market(MarketAction::Deal {
                order_id: ord_id,
                amount: 1000,
                target_room: Some(r_buy),
            }),
        )]],
    );
}

#[test]
fn global_construction_site_limit_spans_multiple_rooms() {
    use overtick_types::{ConstructionSite, ErrorCode, Intent, RoomAction, StructureType};

    let mut world = World::new(10);
    world.register_user(U1, "builder");
    let r1: RoomName = "E0N0".parse().unwrap();
    let r2: RoomName = "E1N0".parse().unwrap();
    let mut room1 = RoomState::empty(r1, Terrain::plain());
    let mut room2 = RoomState::empty(r2, Terrain::plain());

    // 60 existing sites in W0N0 + 39 in W1N0 = 99 global sites for U1
    for i in 0..60u32 {
        room1.sites.push(ConstructionSite {
            id: ObjId::from_u64(1000 + u64::from(i)),
            pos: Pos::new(2 + (i % 40) as u8, 2 + (i / 40) as u8).unwrap(),
            owner: U1,
            structure_type: StructureType::Road,
            progress: 0,
            progress_total: 300,
            name: None,
        });
    }
    for i in 0..39u32 {
        room2.sites.push(ConstructionSite {
            id: ObjId::from_u64(2000 + u64::from(i)),
            pos: Pos::new(2 + (i % 40) as u8, 2 + (i / 40) as u8).unwrap(),
            owner: U1,
            structure_type: StructureType::Road,
            progress: 0,
            progress_total: 300,
            name: None,
        });
    }
    world.insert_room(room1);
    world.insert_room(room2);

    // Same-tick cross-room burst: 1 valid site in W0N0 (hits 100) + 1 in W1N0 (must return Full!)
    let mut intents = BTreeMap::new();
    intents.insert(
        r1,
        vec![(
            U1,
            Intent::Room(RoomAction::CreateConstructionSite {
                pos: Pos::new(30, 30).unwrap(),
                structure_type: StructureType::Road,
                name: None,
            }),
        )],
    );
    intents.insert(
        r2,
        vec![(
            U1,
            Intent::Room(RoomAction::CreateConstructionSite {
                pos: Pos::new(30, 30).unwrap(),
                structure_type: StructureType::Road,
                name: None,
            }),
        )],
    );

    let rep = world.step(&intents);
    assert_eq!(rep.codes.get(&r1), Some(&vec![ErrorCode::Ok]));
    assert_eq!(rep.codes.get(&r2), Some(&vec![ErrorCode::Full]));
    let total_sites: usize = world.rooms.values().map(|r| r.sites.len()).sum();
    assert_eq!(total_sites, 100);
}

#[test]
fn market_order_expiration_refund_and_inactive_recipient_terminal_send() {
    use overtick_types::{Intent, constants::MARKET_ORDER_LIFE_TIME_TICKS};

    let mut world = World::new(MARKET_ORDER_LIFE_TIME_TICKS + 10);
    world.register_user(U1, "alice");
    world.register_user(U2, "bob");
    let (r1, t1) = add_terminal_room(
        &mut world,
        "E0N0",
        1,
        Some(U1),
        &[(ResourceType::Energy, 50_000), (ResourceType::Hydrogen, 2_000)],
    );
    // Give r1 an RCL 6 controller so t1 is active; r2 has NO controller (inactive terminal, storeCapacity 300_000)
    world.rooms.get_mut(&r1).unwrap().structures.push(Structure {
        id: ObjId::from_u64(50),
        pos: Pos::new(10, 10).unwrap(),
        owner: Some(U1),
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::Controller {
            level: 6,
            progress: 0,
            downgrade_time: Some(MARKET_ORDER_LIFE_TIME_TICKS + 50_000),
            safe_mode: None,
            safe_mode_available: 0,
            safe_mode_cooldown: None,
            upgrade_blocked: None,
            reservation: None,
            sign: None,
        },
    });
    let (r2, t2) = add_terminal_room(&mut world, "E1N0", 2, Some(U2), &[]);
    // Expired player order (created at tick 1, current tick = MARKET_ORDER_LIFE_TIME_TICKS + 10)
    let expired_id = ObjId::from_u64(900);
    world.orders.insert(
        expired_id,
        MarketOrder {
            id: expired_id,
            user: Some(U1),
            order_type: OrderType::Sell,
            resource_type: ResourceType::Hydrogen,
            room_name: Some(r1),
            price_milli: 2_000,
            total_amount: 1_000,
            remaining_amount: 400,
            amount: 400,
            active: true,
            created: 1,
        },
    );
    // NPC order in a room WITHOUT a terminal must not execute deals
    let r_empty: RoomName = "E2N0".parse().unwrap();
    world.insert_room(RoomState::empty(r_empty, Terrain::plain()));
    let npc_no_term = ObjId::from_u64(901);
    world.orders.insert(
        npc_no_term,
        MarketOrder {
            id: npc_no_term,
            user: None,
            order_type: OrderType::Sell,
            resource_type: ResourceType::Oxygen,
            room_name: Some(r_empty),
            price_milli: 100,
            total_amount: 500,
            remaining_amount: 500,
            amount: 500,
            active: true,
            created: 1,
        },
    );

    let mut intents = BTreeMap::new();
    intents.insert(
        r1,
        vec![(
            U1,
            Intent::TerminalSend {
                actor: t1,
                resource: ResourceType::Hydrogen,
                amount: 300,
                target_room: r2,
                description: None,
            },
        )],
    );
    let globals = vec![(
        U1,
        GlobalIntent::Market(MarketAction::Deal {
            order_id: npc_no_term,
            amount: 100,
            target_room: Some(r1),
        }),
    )];
    world.step_with_global(&intents, &globals);

    assert!(!world.orders.contains_key(&expired_id), "expired order must be removed");
    assert_eq!(world.users[&U1].credits_milli, 40_000, "5% remaining fee refunded (400*2000*0.05)");
    assert_eq!(
        world.rooms[&r2].structure(t2).unwrap().store.amount(ResourceType::Hydrogen),
        300,
        "Terminal.send delivers to recipient terminal with free store capacity even without active controller"
    );
    assert_eq!(
        world.rooms[&r1].structure(t1).unwrap().store.amount(ResourceType::Oxygen),
        0,
        "NPC deal in room without terminal must not execute"
    );
}

#[test]
fn market_history_counts_only_user_seller_deals() {
    let mut world = World::new(200);
    world.register_user(U1, "buyer");
    world.register_user(U2, "seller");
    world.users.get_mut(&U1).unwrap().credits_milli = 10_000_000;
    let (r0, _) =
        add_terminal_room(&mut world, "W0N0", 1, Some(U1), &[(ResourceType::Energy, 5000)]);
    let (r0b, _) =
        add_terminal_room(&mut world, "W0N1", 4, Some(U1), &[(ResourceType::Energy, 5000)]);
    let (r_npc, _) = add_terminal_room(&mut world, "W1N0", 2, None, &[]);
    let (r_user, _) =
        add_terminal_room(&mut world, "W2N0", 3, Some(U2), &[(ResourceType::Utrium, 1000)]);
    let order = |id, user, resource, room| MarketOrder {
        id: ObjId::from_u64(id),
        user,
        order_type: OrderType::Sell,
        resource_type: resource,
        room_name: Some(room),
        price_milli: 1_000,
        total_amount: 1_000,
        remaining_amount: 1_000,
        amount: 1_000,
        active: true,
        created: 100,
    };
    world.orders.insert(ObjId::from_u64(10), order(10, None, ResourceType::Keanium, r_npc));
    world.orders.insert(ObjId::from_u64(11), order(11, Some(U2), ResourceType::Utrium, r_user));
    let deal = |id, room| {
        (
            U1,
            GlobalIntent::Market(MarketAction::Deal {
                order_id: ObjId::from_u64(id),
                amount: 100,
                target_room: Some(room),
            }),
        )
    };
    world.step_with_global(&BTreeMap::new(), &[deal(10, r0), deal(11, r0b)]);
    assert_eq!(world.users[&U1].credits_milli, 9_800_000, "both deals executed");
    let traded: Vec<_> = world.market_history.iter().map(|h| h.resource_type).collect();
    assert_eq!(traded, [ResourceType::Utrium], "backend calcMarketStats skips NPC sellers");
}

#[test]
fn market_history_rounds_exact_weighted_stats_like_calc_market_stats() {
    let mut world = World::new(200);
    world.register_user(U1, "buyer");
    world.register_user(U2, "seller");
    world.users.get_mut(&U1).unwrap().credits_milli = 10_000_000;
    let (r_user, _) =
        add_terminal_room(&mut world, "W2N0", 9, Some(U2), &[(ResourceType::Utrium, 1000)]);
    let mut globals = Vec::new();
    // Backend `calcMarketStats` on these deals gives avgPrice 1.002 and stddevPrice 0.001.
    for (i, (amount, price_milli)) in
        [(1, 1_000), (2, 1_001), (5, 1_003), (1, 999)].into_iter().enumerate()
    {
        let id = ObjId::from_u64(10 + i as u64);
        world.orders.insert(
            id,
            MarketOrder {
                id,
                user: Some(U2),
                order_type: OrderType::Sell,
                resource_type: ResourceType::Utrium,
                room_name: Some(r_user),
                price_milli,
                total_amount: 100,
                remaining_amount: 100,
                amount: 100,
                active: true,
                created: 100,
            },
        );
        let (room, _) = add_terminal_room(
            &mut world,
            &format!("W0N{i}"),
            i as u64 + 1,
            Some(U1),
            &[(ResourceType::Energy, 5000)],
        );
        globals.push((
            U1,
            GlobalIntent::Market(MarketAction::Deal {
                order_id: id,
                amount,
                target_room: Some(room),
            }),
        ));
    }
    world.step_with_global(&BTreeMap::new(), &globals);
    let [h] = world.market_history.as_slice() else { panic!("one bucket") };
    assert_eq!(
        (h.transactions, h.volume, h.avg_price_milli, h.stddev_price_milli),
        (4, 9, 1_002, 1)
    );

    let ids: BTreeSet<_> = world.transactions.iter().map(|t| t.id).collect();
    assert_eq!(ids.len(), 4, "every transaction gets its own stable id");
    assert!(!ids.contains(&ObjId::default()));
}

#[test]
fn zero_price_orders_are_rejected_on_import_and_never_panic() {
    let loaded = overtick_engine::screeps_json::load_screeps_world_str(
        r#"{"time": 100, "rooms": [], "marketOrders": [
            {"_id": "a", "type": "buy", "resourceType": "pixel", "price": 0.0001, "amount": 5},
            {"_id": "b", "type": "buy", "resourceType": "pixel", "price": 0.5, "amount": 5}
        ]}"#,
    )
    .unwrap();
    let prices: Vec<_> = loaded.world.orders.values().map(|o| o.price_milli).collect();
    assert_eq!(prices, [500]);

    let mut world = World::new(200);
    world.register_user(U1, "buyer");
    world.users.get_mut(&U1).unwrap().credits_milli = 1_000_000;
    let (r_npc, _) = add_terminal_room(&mut world, "W1N0", 2, None, &[]);
    let (r0, _) =
        add_terminal_room(&mut world, "W0N0", 1, Some(U1), &[(ResourceType::Energy, 5000)]);
    for (id, user, order_type, resource_type, room_name) in [
        (10, None, OrderType::Sell, ResourceType::Keanium, Some(r_npc)),
        (11, Some(U1), OrderType::Buy, ResourceType::Hydrogen, Some(r0)),
        (12, Some(U1), OrderType::Buy, ResourceType::Pixel, None),
    ] {
        let id = ObjId::from_u64(id);
        world.orders.insert(
            id,
            MarketOrder {
                id,
                user,
                order_type,
                resource_type,
                room_name,
                price_milli: 0,
                total_amount: 100,
                remaining_amount: 100,
                amount: 100,
                active: true,
                created: 100,
            },
        );
    }
    let deal = GlobalIntent::Market(MarketAction::Deal {
        order_id: ObjId::from_u64(10),
        amount: 10,
        target_room: Some(r0),
    });
    world.step_with_global(&BTreeMap::new(), &[(U1, deal)]);
    world.step_with_global(&BTreeMap::new(), &[]);
}
