use std::collections::BTreeMap;

use overtick_types::{
    BodyPartType, Color, ConstructionSite, ControllerAction, CpuInfo, Creep, CreepAction, Deposit,
    Direction, DroppedResource, Effect, EffectId, ErrorCode, EventKind, Flag, FlagAction,
    ForeignSegment, GlobalIntent, Intent, IntentRefusal, LabAction, MarketAction, MarketOrder,
    Mineral, Nuke, ObjId, OrderType, Pos, PowerClass, PowerCreepAction, PowerCreepGlobalAction,
    PowerId, Reservation, ResourceType, RoomAction, RoomEvent, RoomName, RoomState, RoomStatusInfo,
    RoomStatusKind, ServerRules, Source, SpawnAction, Store, Structure, StructureData,
    StructureType, TerminalNetwork, Terrain, TileTerrain, TowerAction, UserId, UserState,
};
use overtick_wire::{
    CHANNEL_COUNT, TickBatch, TickHeader,
    codec::Writer,
    frame::{
        decode_flags, decode_market_orders, decode_my_sites, decode_room_status, decode_rules,
        decode_terminal_network, decode_tick_frame, decode_usernames, encode_flags,
        encode_market_orders, encode_my_sites, encode_room_status, encode_rules,
        encode_terminal_network, encode_tick_frame, encode_usernames,
    },
    intent::{decode_refusals, decode_tick_batch, encode_refusals, encode_tick_batch},
};
use smallvec::smallvec;

#[test]
fn tick_frame_and_room_round_trip() {
    let rname: RoomName = "W1N2".parse().unwrap();
    let mut terrain = Terrain::plain();
    terrain.set(Pos::new(5, 6).unwrap(), TileTerrain::Wall);
    terrain.set(Pos::new(7, 8).unwrap(), TileTerrain::Swamp);
    let mut room = RoomState::empty(rname, terrain);
    room.power_enabled = true;
    room.creeps.push(Creep::new(
        ObjId::from_u64(10),
        "c1",
        UserId(1),
        Pos::new(10, 10).unwrap(),
        &[BodyPartType::Work, BodyPartType::Carry, BodyPartType::Move],
    ));
    room.structures.push(Structure {
        id: ObjId::from_u64(20),
        pos: Pos::new(20, 20).unwrap(),
        owner: Some(UserId(1)),
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::Controller {
            level: 4,
            progress: 1234,
            downgrade_time: Some(5000),
            safe_mode: None,
            safe_mode_available: 2,
            safe_mode_cooldown: Some(100),
            upgrade_blocked: None,
            reservation: Some(Reservation { user: UserId(1), end_time: 999 }),
            sign: None,
        },
    });
    room.sources.push(Source {
        id: ObjId::from_u64(30),
        pos: Pos::new(12, 13).unwrap(),
        energy: 3000,
        energy_capacity: 3000,
        next_regeneration_time: Some(250),
        invader_harvested: 0,
    });
    room.minerals.push(Mineral {
        id: ObjId::from_u64(31),
        pos: Pos::new(14, 15).unwrap(),
        mineral_type: ResourceType::Hydrogen,
        amount: 50_000,
        density: 3,
        next_regeneration_time: None,
    });
    room.deposits.push(Deposit {
        id: ObjId::from_u64(32),
        pos: Pos::new(16, 17).unwrap(),
        deposit_type: ResourceType::Metal,
        harvested: 12,
        cooldown_time: 105,
        decay_time: 40_000,
    });
    room.resources.push(DroppedResource {
        id: ObjId::from_u64(33),
        pos: Pos::new(18, 19).unwrap(),
        resource_type: ResourceType::Energy,
        amount: 420,
    });
    room.nukes.push(Nuke {
        id: ObjId::from_u64(34),
        pos: Pos::new(25, 25).unwrap(),
        launch_room: RoomName::from_coords(0, 0),
        land_time: 50_100,
    });
    room.effects.insert(
        ObjId::from_u64(20),
        smallvec![Effect { id: EffectId::PWR_FORTIFY, level: 2, end_time: 200 }],
    );
    room.events.push(RoomEvent {
        object_id: ObjId::from_u64(10),
        kind: EventKind::Harvest { target_id: ObjId::from_u64(30), amount: 2 },
    });

    let header = TickHeader {
        time: 100,
        user: UserId(1),
        user_state: Some(UserState {
            id: UserId(1),
            username: "tester".into(),
            gcl: 1_500_000,
            power: 500,
            credits_milli: 123_456,
            resources: BTreeMap::from([(ResourceType::Pixel, 7)]),
            cpu_bucket_milli: 9_800_000,
        }),
        cpu: CpuInfo { limit: 20.0, tick_limit: 500.0, bucket: 9800.0 },
        season12_score: 42,
        user_site_count: 3,
        channel_revs: [1; CHANNEL_COUNT],
    };
    let segments = BTreeMap::from([(2u8, "intel".to_owned()), (6u8, "plans".to_owned())]);
    let foreign = ForeignSegment { username: "ally".into(), id: 7, data: "secret".to_owned() };

    let mut buf = Vec::new();
    encode_tick_frame(
        &mut Writer::new(&mut buf),
        &header,
        &segments,
        Some(&foreign),
        [(&room, true)],
        1,
    );
    let mut pool = Vec::new();
    let (decoded, missing) = decode_tick_frame(&buf, &mut pool).unwrap();
    assert!(missing.is_empty());
    assert_eq!(decoded.header, header);
    assert_eq!(decoded.segments, segments);
    assert_eq!(decoded.foreign_segment, Some(foreign));
    assert_eq!(decoded.rooms.get(&rname), Some(&room));
}

#[test]
fn tick_batch_refusals_and_channels_round_trip() {
    let r = RoomName::from_coords(-2, -2);
    let batch = TickBatch {
        intents: vec![
            (
                r,
                Intent::Creep {
                    actor: ObjId::from_u64(1),
                    action: CreepAction::Move(Direction::Top),
                },
            ),
            (
                r,
                Intent::Creep {
                    actor: ObjId::from_u64(1),
                    action: CreepAction::Transfer {
                        target: ObjId::from_u64(2),
                        resource: ResourceType::Energy,
                        amount: Some(50),
                    },
                },
            ),
            (
                r,
                Intent::Spawn {
                    actor: ObjId::from_u64(3),
                    action: SpawnAction::SpawnCreep {
                        name: "w1".into(),
                        body: vec![BodyPartType::Work, BodyPartType::Move],
                        directions: Some(smallvec![Direction::Right]),
                        energy_structures: None,
                    },
                },
            ),
            (
                r,
                Intent::Tower {
                    actor: ObjId::from_u64(4),
                    action: TowerAction::Attack(ObjId::from_u64(5)),
                },
            ),
            (
                r,
                Intent::Lab {
                    actor: ObjId::from_u64(6),
                    action: LabAction::BoostCreep {
                        target: ObjId::from_u64(1),
                        body_parts_count: Some(-1),
                    },
                },
            ),
            (
                r,
                Intent::Controller {
                    actor: ObjId::from_u64(7),
                    action: ControllerAction::ActivateSafeMode,
                },
            ),
            (
                r,
                Intent::PowerCreep {
                    actor: ObjId::from_u64(8),
                    action: PowerCreepAction::UsePower {
                        power: PowerId::GenerateOps,
                        target: None,
                    },
                },
            ),
            (
                r,
                Intent::Room(RoomAction::CreateConstructionSite {
                    pos: Pos::new(10, 10).unwrap(),
                    structure_type: StructureType::Road,
                    name: None,
                }),
            ),
        ],
        global_intents: vec![
            GlobalIntent::Market(MarketAction::Deal {
                order_id: ObjId::from_u64(9),
                amount: 100,
                target_room: Some(r),
            }),
            GlobalIntent::PowerCreep(PowerCreepGlobalAction::Create {
                name: "pc1".into(),
                class: PowerClass::Operator,
            }),
            GlobalIntent::Flag(FlagAction::Create {
                room: r,
                pos: Pos::new(5, 5).unwrap(),
                name: Some("F1".into()),
                color: Color::Blue,
                secondary_color: Color::White,
            }),
        ],
        updated_raw_memory: Some(b"{\"v2\":{}}".to_vec()),
        updated_segments: vec![(1, "obs".into())],
        active_segments: Some(vec![1, 2, 6]),
        public_segments: Some(vec![7]),
        default_public_segment: Some(Some(7)),
        active_foreign_segment: Some(("ally".into(), Some(7))),
        visuals: vec![("W1N1".into(), "{\"t\":\"c\"}".into())],
        map_visual: Some("{\"t\":\"t\"}".into()),
        logs: vec!["hello".into()],
    };

    let mut buf = Vec::new();
    encode_tick_batch(&mut Writer::new(&mut buf), &batch);
    assert_eq!(decode_tick_batch(&buf).unwrap(), batch);

    let refusals = vec![
        IntentRefusal { index: 0, code: ErrorCode::NotInRange },
        IntentRefusal { index: 3, code: ErrorCode::Busy },
    ];
    buf.clear();
    encode_refusals(&mut Writer::new(&mut buf), &refusals);
    assert_eq!(decode_refusals(&buf).unwrap(), refusals);

    let orders = vec![MarketOrder {
        id: ObjId::from_u64(99),
        user: None,
        order_type: OrderType::Buy,
        resource_type: ResourceType::Energy,
        room_name: Some(r),
        price_milli: 500,
        total_amount: 1000,
        remaining_amount: 800,
        amount: 800,
        active: true,
        created: 10,
    }];
    buf.clear();
    encode_market_orders(&mut Writer::new(&mut buf), &orders);
    assert_eq!(decode_market_orders(&buf).unwrap(), orders);

    let flags = vec![Flag {
        name: "F1".into(),
        owner: UserId(1),
        room: r,
        pos: Pos::new(3, 4).unwrap(),
        color: Color::Red,
        secondary_color: Color::Green,
    }];
    buf.clear();
    encode_flags(&mut Writer::new(&mut buf), &flags);
    assert_eq!(decode_flags(&buf).unwrap(), flags);

    let status = BTreeMap::from([(
        r,
        RoomStatusInfo { status: RoomStatusKind::Closed, end_time: Some(999) },
    )]);
    buf.clear();
    encode_room_status(&mut Writer::new(&mut buf), &status);
    assert_eq!(decode_room_status(&buf).unwrap(), status);

    let names = BTreeMap::from([(UserId(1), "alice".into()), (UserId::INVADER, "Invader".into())]);
    buf.clear();
    encode_usernames(&mut Writer::new(&mut buf), &names);
    assert_eq!(decode_usernames(&buf).unwrap(), names);

    let sites = vec![(
        r,
        ConstructionSite {
            id: ObjId::from_u64(55),
            pos: Pos::new(9, 9).unwrap(),
            owner: UserId(1),
            structure_type: StructureType::Spawn,
            progress: 0,
            progress_total: 15000,
            name: Some("Spawn1".into()),
        },
    )];
    buf.clear();
    encode_my_sites(&mut Writer::new(&mut buf), &sites);
    assert_eq!(decode_my_sites(&buf).unwrap(), sites);

    let net = TerminalNetwork::build([r], [r]);
    buf.clear();
    encode_terminal_network(&mut Writer::new(&mut buf), Some(&net));
    assert_eq!(decode_terminal_network(&buf).unwrap(), Some(net));

    let rules = ServerRules {
        controller_structures: BTreeMap::from([(
            StructureType::Tower,
            [0, 0, 0, 1, 1, 2, 2, 3, 6],
        )]),
        world_size: 20,
        is_season12: true,
    };
    buf.clear();
    encode_rules(&mut Writer::new(&mut buf), &rules);
    assert_eq!(decode_rules(&buf).unwrap(), rules);
}

#[test]
fn decode_refusals_rejects_ok_and_unknown_codes_and_bridge_js_tables_match_types() {
    use overtick_types::{
        BodyPartType,
        constants::{
            ACCOUNT_RESOURCES, RESOURCES_ALL, validate_raw_memory, validate_segment_write,
        },
    };
    use overtick_wire::WireError;

    // 0 (ErrorCode::Ok) and -100 (unknown) must be rejected as InvalidTag, not silently coerced.
    for bad in [0i8, -100i8, 42i8] {
        let mut buf = Vec::new();
        let mut w = Writer::new(&mut buf);
        w.u32(1);
        w.u32(0);
        w.i8(bad);
        assert!(matches!(
            decode_refusals(&buf),
            Err(WireError::InvalidTag("refusal_error_code", _))
        ));
    }

    // UTF-16 code unit memory validation rejects >2MB ASCII and validates segment IDs < 100.
    assert!(validate_raw_memory(&vec![b'a'; 2 * 1024 * 1024]).is_ok());
    assert!(validate_raw_memory(&vec![b'a'; 2 * 1024 * 1024 + 1]).is_err());
    assert!(validate_segment_write(99, "ok", false, 0).is_ok());
    assert!(validate_segment_write(100, "bad", false, 0).is_err());

    // Parity check: bridge.js enum tables match overtick-types wire indices exactly.
    let js = include_str!("../../overtick-bridge-js/bridge.js");
    let extract = |decl: &str| -> Vec<String> {
        let start = js.find(decl).expect("table decl in bridge.js") + decl.len();
        let body = &js[start..];
        let end = body.find("];").expect("closing ];");
        body[..end].split('"').skip(1).step_by(2).map(ToOwned::to_owned).collect()
    };
    let js_parts = extract("const BODY_PARTS = [");
    let rs_parts: Vec<String> = BodyPartType::ALL.iter().map(ToString::to_string).collect();
    assert_eq!(js_parts, rs_parts);

    let js_structs = extract("const STRUCTURES = [");
    let rs_structs: Vec<String> = StructureType::ALL.iter().map(ToString::to_string).collect();
    assert_eq!(js_structs, rs_structs);

    let js_res = extract("const RESOURCES = [");
    let rs_res: Vec<String> =
        RESOURCES_ALL.iter().chain(&ACCOUNT_RESOURCES).map(ToString::to_string).collect();
    assert_eq!(js_res, rs_res);
}
