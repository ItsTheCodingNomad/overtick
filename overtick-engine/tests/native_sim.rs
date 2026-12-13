#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;

use overtick_engine::{Bot, IntentSink, RoomState, SimRunner, World, WorldSnapshot};
use overtick_pathfinder::{Goal, RoomDecision, SearchOpts, WorldPos};
use overtick_types::{
    BodyPartType, CreepAction, ErrorCode, Intent, ObjId, Pos, ResourceType, RoomName, Source,
    SpawnAction, Store, Structure, StructureData, Terrain, UserId,
    constants::{
        OBSERVER_HITS, SPAWN_ENERGY_CAPACITY, SPAWN_HITS, TERMINAL_CAPACITY, TERMINAL_COOLDOWN,
        TERMINAL_HITS, terminal_energy_cost,
    },
};
use smallvec::SmallVec;

const U1: UserId = UserId(1);
const U2: UserId = UserId(2);

fn make_controller(id: u64, pos: Pos, owner: UserId, level: u8) -> Structure {
    Structure {
        id: ObjId::from_u64(id),
        pos,
        owner: Some(owner),
        hits: 0,
        hits_max: 0,
        store: Store::default(),
        off: false,
        data: StructureData::Controller {
            level,
            progress: 0,
            downgrade_time: Some(20_100),
            safe_mode: None,
            safe_mode_available: 0,
            safe_mode_cooldown: None,
            upgrade_blocked: None,
            reservation: None,
            sign: None,
        },
    }
}

fn make_terminal(id: u64, pos: Pos, owner: UserId, energy: u32, hydrogen: u32) -> Structure {
    let mut store = Store::with_general_capacity(TERMINAL_CAPACITY);
    store.add(ResourceType::Energy, energy);
    store.add(ResourceType::Hydrogen, hydrogen);
    Structure {
        id: ObjId::from_u64(id),
        pos,
        owner: Some(owner),
        hits: TERMINAL_HITS,
        hits_max: TERMINAL_HITS,
        store,
        off: false,
        data: StructureData::Terminal { cooldown_time: 0 },
    }
}

#[test]
fn terminal_inter_room_send_and_observer_vision() {
    let w1n1: RoomName = "W1N1".parse().unwrap();
    let w4n1: RoomName = "W4N1".parse().unwrap();

    let mut world = World::new(100);
    world.register_user(U1, "alice");
    world.register_user(U2, "bob");

    let mut r1 = RoomState::empty(w1n1, Terrain::plain());
    r1.structures.push(make_controller(1, Pos::new(5, 5).unwrap(), U1, 8));
    r1.structures.push(make_terminal(2, Pos::new(10, 10).unwrap(), U1, 5000, 1000));
    r1.structures.push(Structure {
        id: ObjId::from_u64(3),
        pos: Pos::new(12, 10).unwrap(),
        owner: Some(U1),
        hits: OBSERVER_HITS,
        hits_max: OBSERVER_HITS,
        store: Store::default(),
        off: false,
        data: StructureData::Observer,
    });

    // W4N1 is owned by U2: U1 has zero vision until Observer scans it.
    let mut r2 = RoomState::empty(w4n1, Terrain::plain());
    r2.structures.push(make_controller(10, Pos::new(5, 5).unwrap(), U2, 6));
    r2.structures.push(make_terminal(11, Pos::new(20, 20).unwrap(), U2, 1000, 0));

    world.insert_room(r1);
    world.insert_room(r2);

    assert!(WorldSnapshot::for_user(&world, U1).room(w4n1).is_none());

    let mut intents = BTreeMap::new();
    intents.insert(
        w1n1,
        vec![
            (
                U1,
                Intent::TerminalSend {
                    actor: ObjId::from_u64(2),
                    resource: ResourceType::Hydrogen,
                    amount: 1000,
                    target_room: w4n1,
                },
            ),
            (U1, Intent::ObserveRoom { actor: ObjId::from_u64(3), target_room: w4n1 }),
        ],
    );

    let report = world.step(&intents);
    assert_eq!(report.codes[&w1n1], vec![ErrorCode::Ok, ErrorCode::Ok]);

    let expected_cost = terminal_energy_cost(1000, w1n1.distance_to(w4n1));
    let src_term = world.rooms[&w1n1].structure(ObjId::from_u64(2)).unwrap();
    assert_eq!(src_term.store.amount(ResourceType::Hydrogen), 0);
    assert_eq!(src_term.store.amount(ResourceType::Energy), 5000 - expected_cost);
    assert!(matches!(
        src_term.data,
        StructureData::Terminal { cooldown_time } if cooldown_time == 100 + TERMINAL_COOLDOWN
    ));

    let dst_term = world.rooms[&w4n1].structure(ObjId::from_u64(11)).unwrap();
    assert_eq!(dst_term.store.amount(ResourceType::Hydrogen), 1000);

    // Next tick: U1 now sees W4N1 via Observer!
    assert!(WorldSnapshot::for_user(&world, U1).room(w4n1).is_some());

    // Sending again while on cooldown returns ERR_TIRED; Observer vision expires when not refreshed.
    let mut tick2 = BTreeMap::new();
    tick2.insert(
        w1n1,
        vec![(
            U1,
            Intent::TerminalSend {
                actor: ObjId::from_u64(2),
                resource: ResourceType::Energy,
                amount: 100,
                target_room: w4n1,
            },
        )],
    );
    let report2 = world.step(&tick2);
    assert_eq!(report2.codes[&w1n1], vec![ErrorCode::Tired]);
    assert!(WorldSnapshot::for_user(&world, U1).room(w4n1).is_none());
}

#[derive(Default)]
struct ColonyBot {
    upgrading: bool,
}

impl Bot for ColonyBot {
    fn tick(&mut self, snapshot: &WorldSnapshot<'_>, sink: &mut IntentSink<'_>) {
        let Some((&room_name, room)) = snapshot.rooms().iter().next() else {
            return;
        };
        let Some(source) = room.sources.first() else {
            return;
        };
        let Some(ctrl) = room.controller() else {
            return;
        };

        if snapshot.my_creeps().next().is_none()
            && let Some((_, spawn)) = snapshot.my_spawns().next()
        {
            let _ = sink.submit(
                room_name,
                Intent::Spawn {
                    actor: spawn.id,
                    action: SpawnAction::SpawnCreep {
                        name: "worker".into(),
                        body: vec![
                            BodyPartType::Work,
                            BodyPartType::Work,
                            BodyPartType::Carry,
                            BodyPartType::Move,
                        ],
                        directions: SmallVec::new(),
                        energy_structures: Vec::new(),
                    },
                },
            );
            return;
        }

        for (rname, creep) in snapshot.my_creeps() {
            if creep.spawning {
                continue;
            }
            if creep.store.amount(ResourceType::Energy) == 0 {
                self.upgrading = false;
            } else if creep.store.free_for(ResourceType::Energy) == 0 {
                self.upgrading = true;
            }

            let (target_id, target_pos, range) =
                if self.upgrading { (ctrl.id, ctrl.pos, 3) } else { (source.id, source.pos, 1) };

            if creep.pos.in_range_to(target_pos, range) {
                let action = if self.upgrading {
                    CreepAction::UpgradeController(target_id)
                } else {
                    CreepAction::Harvest(target_id)
                };
                let _ = sink.submit(rname, Intent::Creep { actor: creep.id, action });
            } else {
                let res = snapshot.pathfind(
                    WorldPos::new(rname, creep.pos),
                    &[Goal { pos: WorldPos::new(rname, target_pos), range: u32::from(range) }],
                    &SearchOpts::default(),
                    |_| RoomDecision::Default,
                );
                if let Some(next) = res.path.first()
                    && let Some(dir) = creep.pos.direction_to(next.pos)
                {
                    let _ = sink.submit(
                        rname,
                        Intent::Creep { actor: creep.id, action: CreepAction::Move(dir) },
                    );
                }
            }
        }
    }
}

fn build_starter_world() -> World {
    let w1n1: RoomName = "W1N1".parse().unwrap();
    let mut world = World::new(0);
    let mut room = RoomState::empty(w1n1, Terrain::plain());
    room.structures.push(make_controller(1, Pos::new(28, 25).unwrap(), U1, 1));
    let mut spawn_store =
        Store::with_resource_capacity(ResourceType::Energy, SPAWN_ENERGY_CAPACITY);
    spawn_store.add(ResourceType::Energy, 300);
    room.structures.push(Structure {
        id: ObjId::from_u64(2),
        pos: Pos::new(25, 25).unwrap(),
        owner: Some(U1),
        hits: SPAWN_HITS,
        hits_max: SPAWN_HITS,
        store: spawn_store,
        off: false,
        data: StructureData::Spawn { name: "Spawn1".into(), spawning: None },
    });
    room.sources.push(Source {
        id: ObjId::from_u64(3),
        pos: Pos::new(22, 25).unwrap(),
        energy: 3000,
        energy_capacity: 3000,
        next_regeneration_time: None,
    });
    world.insert_room(room);
    world
}

#[test]
fn native_bot_full_colony_loop_is_deterministic_and_levels_rcl2() {
    let mut sim_a = SimRunner::new(build_starter_world());
    sim_a.seat_bot(U1, "alice", Box::new(ColonyBot::default()));
    sim_a.run_ticks(220);

    let mut sim_b = SimRunner::new(build_starter_world());
    sim_b.seat_bot(U1, "alice", Box::new(ColonyBot::default()));
    sim_b.run_ticks(220);

    let w1n1: RoomName = "W1N1".parse().unwrap();
    assert_eq!(sim_a.world().rooms[&w1n1], sim_b.world().rooms[&w1n1]);
    assert_eq!(sim_a.world().users[&U1], sim_b.world().users[&U1]);

    let ctrl = sim_a.world().rooms[&w1n1].controller().unwrap();
    let StructureData::Controller { level, .. } = ctrl.data else {
        panic!("expected controller");
    };
    assert!(level >= 2, "expected colony bot to reach RCL 2, got RCL {level}");
    assert!(sim_a.world().users[&U1].gcl >= 200);
}
