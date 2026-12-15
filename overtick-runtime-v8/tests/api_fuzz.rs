#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Randomised player API calls in overtick's V8 runtime and the official one, on the rooms the
//! engine fuzz draws: every call's result must agree, `oracle/api_probe.js` making the calls and
//! writing the results down on both sides. Environment as in `overtick-engine/tests/oracle_fuzz.rs`.

#[allow(dead_code, unused_imports)]
#[path = "../../overtick-engine/tests/fuzz/mod.rs"]
mod fuzz;
#[path = "../../overtick-engine/tests/oracle/mod.rs"]
mod oracle;

use fuzz::{FuzzCase, Rng, START, caught, gen_room, run_fuzz};
use oracle::*;
use overtick_runtime_v8::{V8BotInstance, V8SandboxConfig, V8TickOutcome};

const PROBE: &str = include_str!("../../oracle/api_probe.js");

const FINDS: [&str; 28] = [
    "FIND_EXIT_TOP",
    "FIND_EXIT_RIGHT",
    "FIND_EXIT_BOTTOM",
    "FIND_EXIT_LEFT",
    "FIND_EXIT",
    "FIND_CREEPS",
    "FIND_MY_CREEPS",
    "FIND_HOSTILE_CREEPS",
    "FIND_SOURCES_ACTIVE",
    "FIND_SOURCES",
    "FIND_DROPPED_RESOURCES",
    "FIND_STRUCTURES",
    "FIND_MY_STRUCTURES",
    "FIND_HOSTILE_STRUCTURES",
    "FIND_FLAGS",
    "FIND_CONSTRUCTION_SITES",
    "FIND_MY_SPAWNS",
    "FIND_HOSTILE_SPAWNS",
    "FIND_MY_CONSTRUCTION_SITES",
    "FIND_HOSTILE_CONSTRUCTION_SITES",
    "FIND_MINERALS",
    "FIND_NUKES",
    "FIND_TOMBSTONES",
    "FIND_POWER_CREEPS",
    "FIND_MY_POWER_CREEPS",
    "FIND_HOSTILE_POWER_CREEPS",
    "FIND_DEPOSITS",
    "FIND_RUINS",
];

const LOOKS: [&str; 14] = [
    "LOOK_CREEPS",
    "LOOK_ENERGY",
    "LOOK_RESOURCES",
    "LOOK_SOURCES",
    "LOOK_MINERALS",
    "LOOK_DEPOSITS",
    "LOOK_STRUCTURES",
    "LOOK_FLAGS",
    "LOOK_CONSTRUCTION_SITES",
    "LOOK_NUKES",
    "LOOK_TERRAIN",
    "LOOK_TOMBSTONES",
    "LOOK_POWER_CREEPS",
    "LOOK_RUINS",
];

const RESOURCES: [&str; 14] = [
    "energy", "energy", "power", "H", "O", "U", "GO", "ZO", "XGHO2", "ops", "battery", "mist", "G",
    "nope",
];

const STRUCTURES: [&str; 17] = [
    "road",
    "container",
    "extension",
    "spawn",
    "tower",
    "constructedWall",
    "rampart",
    "link",
    "storage",
    "lab",
    "terminal",
    "extractor",
    "factory",
    "observer",
    "powerSpawn",
    "nuker",
    "nope",
];

const PARTS: [&str; 9] =
    ["move", "work", "carry", "attack", "ranged_attack", "heal", "tough", "claim", "nope"];

/// What one argument of a call is drawn from.
#[derive(Clone, Copy)]
enum Arg {
    Target,
    /// A target that is never a position (docs/DIVERGENCES.md §6, `usePower`).
    Object,
    Resource,
    Amount,
    /// An amount the official API itself rejects when negative.
    Signed,
    Direction,
    Coord,
    At,
    Text,
    Bool,
    Body,
    Name,
    SpawnOpts,
    MoveOpts,
    Find,
    FindOpts,
    Look,
    Structure,
    Room,
    Power,
    Part,
    Range,
    Intent,
}

use Arg::*;

const CREEP: &[(&str, &[Arg])] = &[
    ("move", &[Direction]),
    ("move", &[Target]),
    ("moveTo", &[Target, MoveOpts]),
    ("moveTo", &[At]),
    ("moveTo", &[Coord, Coord, MoveOpts]),
    ("harvest", &[Target]),
    ("attack", &[Target]),
    ("rangedAttack", &[Target]),
    ("rangedMassAttack", &[]),
    ("heal", &[Target]),
    ("rangedHeal", &[Target]),
    ("build", &[Target]),
    ("repair", &[Target]),
    ("dismantle", &[Target]),
    ("upgradeController", &[Target]),
    ("claimController", &[Target]),
    ("reserveController", &[Target]),
    ("attackController", &[Target]),
    ("generateSafeMode", &[Target]),
    ("signController", &[Target, Text]),
    ("drop", &[Resource, Amount]),
    ("pickup", &[Target]),
    ("transfer", &[Target, Resource, Signed]),
    ("withdraw", &[Target, Resource, Signed]),
    ("say", &[Text, Bool]),
    ("suicide", &[]),
    ("pull", &[Target]),
    ("getActiveBodyparts", &[Part]),
    ("notifyWhenAttacked", &[Bool]),
    ("cancelOrder", &[Intent]),
    ("store.getUsedCapacity", &[Resource]),
    ("store.getFreeCapacity", &[Resource]),
    ("store.getCapacity", &[Resource]),
];

const POWER_CREEP: &[(&str, &[Arg])] = &[
    ("move", &[Direction]),
    ("moveTo", &[Target, MoveOpts]),
    ("usePower", &[Power, Object]),
    ("renew", &[Target]),
    ("enableRoom", &[Target]),
    ("transfer", &[Target, Resource, Signed]),
    ("withdraw", &[Target, Resource, Signed]),
    ("pickup", &[Target]),
    ("drop", &[Resource, Amount]),
    ("say", &[Text, Bool]),
    ("cancelOrder", &[Intent]),
];

fn structure_methods(kind: &str) -> &'static [(&'static str, &'static [Arg])] {
    match kind {
        "spawn" => &[
            ("spawnCreep", &[Body, Name, SpawnOpts]),
            ("renewCreep", &[Target]),
            ("recycleCreep", &[Target]),
        ],
        "tower" => &[("attack", &[Target]), ("heal", &[Target]), ("repair", &[Target])],
        "lab" => &[
            ("runReaction", &[Target, Target]),
            ("reverseReaction", &[Target, Target]),
            ("boostCreep", &[Target, Amount]),
            ("unboostCreep", &[Target]),
        ],
        "link" => &[("transferEnergy", &[Target, Signed])],
        "terminal" => &[("send", &[Resource, Amount, Room, Text])],
        "observer" => &[("observeRoom", &[Room])],
        "powerSpawn" => &[("processPower", &[])],
        "nuker" => &[("launchNuke", &[At])],
        "factory" => &[("produce", &[Resource])],
        "rampart" => &[("setPublic", &[Bool])],
        "controller" => &[("activateSafeMode", &[]), ("unclaim", &[])],
        "constructionSite" => &[("remove", &[])],
        _ => &[],
    }
}

const ANY_STRUCTURE: &[(&str, &[Arg])] = &[
    ("destroy", &[]),
    ("isActive", &[]),
    ("notifyWhenAttacked", &[Bool]),
    ("store.getUsedCapacity", &[Resource]),
    ("store.getFreeCapacity", &[Resource]),
];

const ROOM: &[(&str, &[Arg])] = &[
    ("find", &[Find]),
    ("find", &[Find, FindOpts]),
    ("lookAt", &[Coord, Coord]),
    ("lookAt", &[At]),
    ("lookForAt", &[Look, Coord, Coord]),
    ("lookAtArea", &[Coord, Coord, Coord, Coord, Bool]),
    ("lookForAtArea", &[Look, Coord, Coord, Coord, Coord, Bool]),
    ("createConstructionSite", &[Coord, Coord, Structure, Text]),
    ("createConstructionSite", &[At, Structure]),
    ("createFlag", &[Coord, Coord, Text]),
    ("findPath", &[At, At, MoveOpts]),
    ("findExitTo", &[Room]),
    ("getPositionAt", &[Coord, Coord]),
    ("getEventLog", &[]),
];

const POS: &[(&str, &[Arg])] = &[
    ("getRangeTo", &[Target]),
    ("getRangeTo", &[Coord, Coord]),
    ("getDirectionTo", &[Target]),
    ("inRangeTo", &[Target, Range]),
    ("isNearTo", &[Target]),
    ("isEqualTo", &[Target]),
    ("findClosestByRange", &[Find, FindOpts]),
    ("findClosestByPath", &[Find, FindOpts]),
    ("findInRange", &[Find, Range, FindOpts]),
    ("findPathTo", &[Target, MoveOpts]),
    ("look", &[]),
    ("lookFor", &[Look]),
    ("createConstructionSite", &[Structure]),
];

const MAP: &[(&str, &[Arg])] = &[
    ("describeExits", &[Room]),
    ("findExit", &[Room, Room]),
    ("findRoute", &[Room, Room]),
    ("getRoomLinearDistance", &[Room, Room, Bool]),
    ("getRoomStatus", &[Room]),
    ("getWorldSize", &[]),
];

const GAME: [&str; 9] = [
    "time",
    "creeps",
    "spawns",
    "structures",
    "constructionSites",
    "powerCreeps",
    "rooms",
    "gcl",
    "gpl",
];

struct Draw<'a> {
    rng: Rng,
    room: String,
    ids: &'a [String],
    names: &'a [String],
}

impl Draw<'_> {
    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        self.rng.pick(items)
    }

    fn coord(&mut self) -> Value {
        if self.rng.chance(5) {
            Value::from(self.pick(&[-1, 50, 25]))
        } else {
            self.rng.range(0, 49).into()
        }
    }

    fn at(&mut self) -> Value {
        let room = if self.rng.chance(10) { "W9N9".to_owned() } else { self.room.clone() };
        json!({ "$pos": [self.rng.range(0, 49), self.rng.range(0, 49), room] })
    }

    fn undefined() -> Value {
        json!({ "$undefined": true })
    }

    fn arg(&mut self, arg: Arg) -> Value {
        if self.rng.chance(3) {
            return Self::undefined();
        }
        match arg {
            Target | Object => match self.rng.below(20) {
                0 => json!({ "$id": "ffffffffffffffffffffffff" }),
                1 if matches!(arg, Target) => self.at(),
                2 if matches!(arg, Target) => Value::from(self.rng.pick_ref(self.ids).as_str()),
                _ => json!({ "$id": self.rng.pick_ref(self.ids).as_str() }),
            },
            Resource => self.pick(&RESOURCES).into(),
            // Other negative amounts fail early in overtick (docs/DIVERGENCES.md §3).
            Signed if self.rng.chance(10) => Value::from(-5),
            Amount | Signed => match self.rng.below(10) {
                // A numeric string is an official bug apart (docs/DIVERGENCES.md §4).
                0..=2 => Value::from(1.5),
                3 => Value::from(1_000_000_000),
                4 => Value::from(0),
                _ => self.pick(&[1, 10, 50, 100, 300, 1000, 5000]).into(),
            },
            Direction => {
                if self.rng.chance(10) {
                    self.pick(&[0, 9]).into()
                } else {
                    self.rng.range(1, 8).into()
                }
            }
            Coord => self.coord(),
            At => self.at(),
            Text => self.pick(&["hi", "", "a long message well over the ten characters"]).into(),
            Bool => self.rng.chance(50).into(),
            Body => (0..self.rng.range(0, 6))
                .map(|_| Value::from(self.pick(&PARTS)))
                .collect::<Vec<_>>()
                .into(),
            Name => {
                if self.rng.chance(30) && !self.names.is_empty() {
                    Value::from(self.rng.pick_ref(self.names).as_str())
                } else {
                    format!("n{}", self.rng.range(0, 9)).into()
                }
            }
            SpawnOpts => {
                json!({ "dryRun": self.rng.chance(50), "directions": [self.rng.range(0, 9)] })
            }
            MoveOpts => json!({
                "reusePath": 0,
                "ignoreCreeps": self.rng.chance(50),
                "range": self.rng.range(0, 3),
                "maxRooms": 1,
            }),
            Find => json!({ "$const": self.pick(&FINDS) }),
            FindOpts => json!({ "filter": { "structureType": self.pick(&STRUCTURES) } }),
            Look => json!({ "$const": self.pick(&LOOKS) }),
            Structure => self.pick(&STRUCTURES).into(),
            Room => self.rng.pick(&[self.room.as_str(), "W9N9", "E0S0", "nope"]).into(),
            Power => self.rng.range(1, 19).into(),
            Part => self.pick(&PARTS).into(),
            Range => self.rng.range(0, 10).into(),
            Intent => self.pick(&["move", "harvest", "transfer", "say", "nope"]).into(),
        }
    }

    fn args(&mut self, kinds: &[Arg]) -> Value {
        let mut args: Vec<Value> = kinds.iter().map(|&k| self.arg(k)).collect();
        // A filter poisons the official `FIND_EXIT` cache (docs/DIVERGENCES.md §4).
        if args.first().is_some_and(|a| a.get_str("$const") == Some("FIND_EXIT")) {
            for (arg, kind) in args.iter_mut().zip(kinds) {
                if matches!(kind, FindOpts) {
                    *arg = Self::undefined();
                }
            }
        }
        args.into()
    }

    fn step(&mut self, objects: &[Value]) -> Value {
        match self.rng.below(10) {
            0 | 1 => json!(["props", self.rng.pick_ref(self.ids).as_str()]),
            2..=5 => {
                let o = &objects[self.rng.below(objects.len() as u64) as usize];
                let kind = o["type"].as_str().unwrap_or_default();
                let mut methods: Vec<(&str, &[Arg])> = match kind {
                    "creep" => CREEP.to_vec(),
                    "powerCreep" => POWER_CREEP.to_vec(),
                    _ => structure_methods(kind).to_vec(),
                };
                if o.get("hitsMax").is_some() && !matches!(kind, "creep" | "powerCreep") {
                    methods.extend_from_slice(ANY_STRUCTURE);
                }
                if methods.is_empty() {
                    return json!(["props", o["_id"].clone()]);
                }
                let (method, kinds) = self.pick(&methods);
                json!(["call", o["_id"].clone(), method, self.args(kinds)])
            }
            6 | 7 => {
                let (method, kinds) = self.pick(ROOM);
                json!(["room", method, self.args(kinds)])
            }
            8 => {
                let (method, kinds) = self.pick(POS);
                let (x, y) = (self.rng.range(0, 49), self.rng.range(0, 49));
                json!(["pos", x, y, method, self.args(kinds)])
            }
            _ => {
                if self.rng.chance(50) {
                    json!(["game", self.pick(&GAME)])
                } else {
                    let (method, kinds) = self.pick(MAP);
                    json!(["map", method, self.args(kinds)])
                }
            }
        }
    }
}

#[derive(Clone)]
struct ApiCase {
    room: RoomState,
    steps: Vec<Value>,
}

impl ApiCase {
    fn ops(&self) -> Value {
        json!({ "room": self.room.name.to_string(), "steps": self.steps.clone() })
    }

    fn overtick(&self) -> Result<Value, String> {
        let world = world_of(&self.room, START);
        let src = format!(
            "const probe = (function () {{ const module = {{ exports: {{}} }};\n{PROBE}\nreturn module.exports; }})();\n\
             module.exports.loop = function () {{ console.log(JSON.stringify(probe(globalThis, {}))); }};",
            simd_json::to_string(&self.ops()).unwrap()
        );
        let config = V8SandboxConfig { max_log_bytes: 1 << 24, ..V8SandboxConfig::default() };
        let mut bot = V8BotInstance::from_main_js(&src, config).map_err(|e| format!("{e:?}"))?;
        let res = bot.run_tick(&world, U1).map_err(|e| format!("{e:?}"))?;
        if res.outcome != V8TickOutcome::Ok || res.logs.len() != 1 {
            return Err(format!("{:?}: {:?}", res.outcome, res.logs));
        }
        let mut bytes = res.logs[0].clone().into_bytes();
        simd_json::to_owned_value(&mut bytes).map_err(|e| e.to_string())
    }

    fn official(&self) -> Value {
        let payload = json!({
            "time": START,
            "roomName": self.room.name.to_string(),
            "terrain": self.room.terrain.to_screeps_str(),
            "userId": uid_str(U1),
            "users": room_users(),
            "objects": with_rampart_hits_targets(&self.room, room_to_oracle_objects(&self.room), START),
            "powerCreeps": self.room.power_creeps.iter().map(power_creep_account).collect::<Vec<_>>(),
            "ops": self.ops(),
        });
        let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../oracle/api_step.cjs");
        let mut child = Command::new("node")
            .arg(script)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn node");
        child
            .stdin
            .take()
            .unwrap()
            .write_all(simd_json::to_string(&payload).unwrap().as_bytes())
            .unwrap();
        let mut out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        simd_json::to_owned_value(&mut out.stdout).unwrap()
    }
}

impl FuzzCase for ApiCase {
    fn generate(seed: u64) -> Self {
        let room = gen_room(Rng(seed));
        let objects = room_to_oracle_objects(&room);
        let ids: Vec<String> =
            objects.iter().filter_map(|o| o.get_str("_id")).map(str::to_owned).collect();
        let names: Vec<String> = room.creeps.iter().map(|c| c.name.to_string()).collect();
        let mut draw = Draw {
            rng: Rng(seed ^ 0x4150_4900),
            room: room.name.to_string(),
            ids: &ids,
            names: &names,
        };
        let steps = (0..draw.rng.range(5, 40)).map(|_| draw.step(&objects)).collect();
        Self { room, steps }
    }

    fn check(&self) -> Option<String> {
        caught(|| {
            let ours = match self.overtick() {
                Ok(v) => v,
                Err(e) => return Some(format!("overtick failed: {e}")),
            };
            let theirs = self.official();
            let ours = ours.as_array().unwrap();
            let theirs = theirs["results"].as_array().unwrap();
            ours.iter().zip(theirs).zip(&self.steps).find(|((a, b), _)| a != b).map(
                |((a, b), step)| {
                    format!(
                        "results: {}\nstep {}\nrust={}\noracle={}",
                        canonical_json(&Value::from(ours.clone())),
                        canonical_json(step),
                        canonical_json(a),
                        canonical_json(b)
                    )
                },
            )
        })
    }

    fn reductions(&self) -> Vec<Self> {
        (0..self.steps.len())
            .rev()
            .map(|i| {
                let mut c = self.clone();
                c.steps.remove(i);
                c
            })
            .collect()
    }

    fn describe(&self) -> String {
        format!(
            "objects: {}\nsteps: {}",
            canonical_json(&Value::from(room_to_oracle_objects(&self.room))),
            canonical_json(&Value::from(self.steps.clone()))
        )
    }
}

#[test]
fn fuzz_player_api_against_official_runtime() {
    run_fuzz::<ApiCase>();
}
