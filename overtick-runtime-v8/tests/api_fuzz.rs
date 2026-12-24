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
    ("transfer", &[Target, Resource, Amount]),
    ("withdraw", &[Target, Resource, Amount]),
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
    ("transfer", &[Target, Resource, Amount]),
    ("withdraw", &[Target, Resource, Amount]),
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
        "link" => &[("transferEnergy", &[Target, Amount])],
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
    /// Objects within 3 tiles of the call's actor, and what they and the actor hold: most
    /// calls aim there, or few would get past the range and resource checks.
    near: Vec<String>,
    held: Vec<String>,
    /// This call's arguments are all well-formed, so it gets past validation more often.
    plausible: bool,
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
        if !self.plausible && self.rng.chance(3) {
            return Self::undefined();
        }
        match arg {
            Target | Object if !self.near.is_empty() && (self.plausible || self.rng.chance(60)) => {
                json!({ "$id": self.rng.pick_ref(&self.near).as_str() })
            }
            Resource if !self.held.is_empty() && (self.plausible || self.rng.chance(50)) => {
                Value::from(self.rng.pick_ref(&self.held).as_str())
            }
            Amount if self.plausible => match self.rng.below(3) {
                0 => Self::undefined(),
                _ => self.pick(&[1, 10, 50]).into(),
            },
            Target | Object => match self.rng.below(20) {
                0 => json!({ "$id": "ffffffffffffffffffffffff" }),
                1 if matches!(arg, Target) => self.at(),
                2 if matches!(arg, Target) => Value::from(self.rng.pick_ref(self.ids).as_str()),
                _ => json!({ "$id": self.rng.pick_ref(self.ids).as_str() }),
            },
            Resource => self.pick(&RESOURCES).into(),
            // Some official methods accept a negative amount and then do less or nothing.
            Amount if self.rng.chance(20) => Value::from(-5),
            // Fractions (§3) and numeric strings (§4) are divergences apart (docs/DIVERGENCES.md).
            Amount => match self.rng.below(10) {
                0..=3 => Value::from(1_000_000_000),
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

    /// Picks an actor and one of its methods, mostly the player's own (the rest stop at the
    /// owner check). A plausible call moves to an actor of that type and owner that can make
    /// it and has a fitting target next to it.
    fn pick_call<'o>(
        &mut self,
        objects: &'o [Value],
    ) -> (&'o Value, Option<(&'static str, &'static [Arg])>) {
        let mine: Vec<&Value> =
            objects.iter().filter(|o| o.get_str("user") == Some(uid_str(U1).as_str())).collect();
        let o = if !mine.is_empty() && self.rng.chance(70) {
            *self.rng.pick_ref(&mine)
        } else {
            self.rng.pick_ref(objects)
        };
        let kind = o.get_str("type").unwrap_or_default();
        let mut methods: Vec<(&str, &[Arg])> = match kind {
            "creep" => CREEP.to_vec(),
            "powerCreep" => POWER_CREEP.to_vec(),
            _ => structure_methods(kind).to_vec(),
        };
        if o.get("hitsMax").is_some() && !matches!(kind, "creep" | "powerCreep") {
            methods.extend_from_slice(ANY_STRUCTURE);
        }
        if methods.is_empty() {
            return (o, None);
        }
        let (method, kinds) = self.pick(&methods);
        self.plausible = self.rng.chance(40);
        let reach = match method {
            _ if !self.plausible => 3,
            "upgradeController" | "build" | "repair" | "rangedAttack" | "rangedHeal" => 3,
            _ => 1,
        };
        let targets = |a: &Value| -> Vec<&'o Value> {
            objects.iter().filter(|n| range(a, n) <= reach && suits(method, a, n)).collect()
        };
        let o = if self.plausible {
            let fit: Vec<&Value> = objects
                .iter()
                .filter(|a| a["type"] == o["type"] && a.get("user") == o.get("user"))
                .filter(|a| able(method, a) && !targets(a).is_empty())
                .collect();
            if fit.is_empty() { o } else { *self.rng.pick_ref(&fit) }
        } else {
            o
        };
        let near = targets(o);
        let holders = if method == "transfer" { std::slice::from_ref(&o) } else { &near };
        self.held = holders
            .iter()
            .filter_map(|n| n.get("store").and_then(Value::as_object))
            .flat_map(|store| {
                store.iter().filter(|(_, v)| v.as_u64() > Some(0)).map(|(k, _)| k.clone())
            })
            .collect();
        self.near = near.iter().filter_map(|n| n.get_str("_id")).map(str::to_owned).collect();
        (o, Some((method, kinds)))
    }

    fn call(&mut self, objects: &[Value]) -> Value {
        let (o, call) = self.pick_call(objects);
        let Some((method, kinds)) = call else {
            return json!(["props", o["_id"].clone()]);
        };
        let mut args = self.args(kinds);
        (self.near, self.held, self.plausible) = (Vec::new(), Vec::new(), false);
        // An official bug apart (docs/DIVERGENCES.md §4).
        let controller = |a: &Value| {
            objects.iter().any(|c| {
                c["type"] == "controller" && a.get("$id").is_some_and(|id| id == &c["_id"])
            })
        };
        if o["type"] == "powerCreep" && method == "transfer" && controller(&args[0]) {
            args[1] = Value::from("ops");
        }
        json!(["call", o["_id"].clone(), method, args])
    }

    fn step(&mut self, objects: &[Value]) -> Value {
        match self.rng.below(10) {
            0 | 1 => json!(["props", self.rng.pick_ref(self.ids).as_str()]),
            2..=5 => self.call(objects),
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
                if self.rng.chance(20) {
                    let key = self.pick(&["=", "=", "a", "b"]);
                    json!(["memory", key, { "n": self.rng.range(0, 9) }])
                } else if self.rng.chance(50) {
                    json!(["game", self.pick(&GAME)])
                } else {
                    let (method, kinds) = self.pick(MAP);
                    json!(["map", method, self.args(kinds)])
                }
            }
        }
    }
}

/// One recorded intent: the object (or `room`), the official intent name, and its data.
type Entry = (String, String, Value);

/// What the official runtime recorded; `notifyWhenAttacked` only validates in overtick
/// (docs/DIVERGENCES.md §6).
fn official_intents(out: &Value) -> Vec<Entry> {
    let mut entries = Vec::new();
    for (actor, by_name) in out["intents"].as_object().unwrap() {
        for (name, data) in by_name.as_object().unwrap() {
            if name == "notifyWhenAttacked" {
                continue;
            }
            let mut data = data.clone();
            // `say` keeps an omitted `isPublic` undefined, which reads as false.
            if name == "say" && data.get("isPublic").is_none() {
                data.insert("isPublic", false).unwrap();
            }
            // The target's tile rides along for the action log; the target names it already.
            if actor != "room" && data.get("id").is_some() {
                let fields = data.as_object_mut().unwrap();
                fields.remove("x");
                fields.remove("y");
            }
            match data.as_array().cloned() {
                Some(list) => {
                    entries.extend(list.into_iter().map(|d| (actor.clone(), name.clone(), d)));
                }
                None => entries.push((actor.clone(), name.clone(), data)),
            }
        }
    }
    entries
}

/// (intent, overtick's field, the official one).
const RENAMED_FIELDS: &[(&str, &str, &str)] =
    &[("signController", "text", "sign"), ("createFlag", "flagName", "name")];

/// overtick's intents under the names and fields the official runtime records them with; of an
/// object's repeated ones the last counts, as the processor takes it and `intents.set` keeps it.
fn overtick_intents(out: &Value) -> Vec<Entry> {
    let all: Vec<Entry> = out["intents"]
        .as_array()
        .unwrap()
        .iter()
        .chain(out["global"].as_array().unwrap())
        .map(|i| {
            let mut data = i["payload"].clone();
            let name = match i["method"].as_str().unwrap() {
                "moveToCreep" => "move",
                "towerAttack" => "attack",
                "towerHeal" => "heal",
                "towerRepair" => "repair",
                "spawnCreep" => "createCreep",
                "linkTransfer" => {
                    data.insert("resourceType", "energy").unwrap();
                    "transfer"
                }
                "terminalSend" => "send",
                m => m,
            };
            if let Some(fields) = data.as_object_mut() {
                // The processor reads an amount of 0 as all there is.
                if fields.get("amount") == Some(&Value::from(0)) {
                    fields.remove("amount");
                }
                for (intent, ours, theirs) in RENAMED_FIELDS {
                    if *intent == name
                        && let Some(v) = fields.remove(*ours)
                    {
                        fields.insert((*theirs).into(), v);
                    }
                }
            }
            (i.get_str("actor").unwrap_or("room").to_owned(), name.to_owned(), data)
        })
        .collect();
    all.iter()
        .enumerate()
        .filter(|&(n, (actor, name, _))| {
            actor == "room" || !all[n + 1..].iter().any(|(a, m, _)| a == actor && m == name)
        })
        .map(|(_, e)| e.clone())
        .collect()
}

/// `None` when both runtimes recorded the same intents. An amount overtick leaves to the
/// processor is one the official API works out at the call.
fn intents_diff(mut ours: Vec<Entry>, mut theirs: Vec<Entry>) -> Option<String> {
    // A drop or send of no positive amount does nothing; overtick queues the send as 0 and the
    // drop not at all, so an earlier drop it overwrites officially stays (docs/DIVERGENCES.md §3).
    let positive = |d: &Value| d.get("amount").and_then(Value::as_f64).is_some_and(|a| a > 0.0);
    let idle: Vec<(String, String)> = theirs
        .iter()
        .filter(|(_, name, data)| matches!(name.as_str(), "drop" | "send") && !positive(data))
        .map(|(actor, name, _)| (actor.clone(), name.clone()))
        .collect();
    let busy = |(actor, name, data): &Entry| {
        !idle.iter().any(|(a, m)| a == actor && m == name) && !(name == "send" && !positive(data))
    };
    theirs.retain(busy);
    ours.retain(busy);
    for (actor, name, data) in &mut theirs {
        let open = ours
            .iter()
            .any(|(a, m, d)| a == actor && m == name && d.get("amount").is_none_or(Value::is_null));
        if open && let Some(fields) = data.as_object_mut() {
            fields.remove("amount");
        }
    }
    let show = |entries: Vec<Entry>| {
        let mut out: Vec<String> = entries
            .into_iter()
            .map(|(actor, name, mut data)| {
                if let Some(fields) = data.as_object_mut() {
                    // A count of 0 boosts every part, as an omitted one does.
                    let all_parts =
                        |k: &str, v: &Value| k == "bodyPartsCount" && v == &Value::from(0);
                    fields.retain(|k, v| !v.is_null() && k != "roomName" && !all_parts(k, v));
                }
                format!("{actor} {name} {}", canonical_json(&data))
            })
            .collect();
        out.sort();
        out
    };
    let (ours, theirs) = (show(ours), show(theirs));
    (ours != theirs).then(|| format!("intents\nrust={ours:#?}\noracle={theirs:#?}"))
}

/// Chebyshev distance between two objects' tiles.
fn range(a: &Value, b: &Value) -> i64 {
    let at = |o: &Value| (o.get_i64("x").unwrap(), o.get_i64("y").unwrap());
    let ((ax, ay), (bx, by)) = (at(a), at(b));
    (ax - bx).abs().max((ay - by).abs())
}

/// Whether `actor` has the body and the energy `method` takes, as far as its fields tell.
fn able(method: &str, actor: &Value) -> bool {
    let active = |part: &str| {
        actor.get("body").and_then(Value::as_array).is_some_and(|body| {
            body.iter().any(|p| p["type"] == part && p["hits"].as_u64() > Some(0))
        })
    };
    let energy = actor.get("store").and_then(|s| s.get_u64("energy")) > Some(0);
    match method {
        "harvest" | "dismantle" => active("work"),
        "build" | "repair" | "upgradeController" => active("work") && energy,
        _ => true,
    }
}

/// Whether `o` is the kind of object `actor`'s `method` acts on, as far as its type tells.
fn suits(method: &str, actor: &Value, o: &Value) -> bool {
    let kind = o.get_str("type").unwrap_or_default();
    let creep = matches!(kind, "creep" | "powerCreep");
    match method {
        "pickup" => kind == "energy",
        "withdraw" => o.get("store").is_some() && !creep,
        "transfer" => {
            let room = !creep || o.get("storeCapacity").and_then(Value::as_u64).unwrap_or(0) > 0;
            (o.get("store").is_some() || kind == "controller")
                && room
                && !matches!(kind, "tombstone" | "ruin")
                && o.get("_id") != actor.get("_id")
        }
        "harvest" => matches!(kind, "source" | "mineral" | "deposit"),
        "build" => kind == "constructionSite",
        "repair" | "dismantle" => o.get("hitsMax").is_some() && kind != "creep",
        m if m.ends_with("Controller") => kind == "controller",
        "heal" | "rangedHeal" | "pull" | "renewCreep" | "recycleCreep" | "boostCreep"
        | "unboostCreep" => kind == "creep",
        _ => true,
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
        if res.outcome != V8TickOutcome::Ok || res.output.logs.len() != 1 {
            return Err(format!("{:?}: {:?}", res.outcome, res.output.logs));
        }
        let mut bytes = res.output.logs[0].clone().into_bytes();
        let results = simd_json::to_owned_value(&mut bytes).map_err(|e| e.to_string())?;
        let intents: Vec<Value> =
            res.intents.values().flatten().map(|(u, i)| intent_to_oracle(*u, i)).collect();
        let global: Vec<Value> =
            res.global_intents.iter().map(|(u, i)| global_intent_to_oracle(*u, i)).collect();
        Ok(json!({ "results": results, "intents": intents, "global": global }))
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
            near: Vec::new(),
            held: Vec::new(),
            plausible: false,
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
            let (our_intents, their_intents) = (overtick_intents(&ours), official_intents(&theirs));
            let ours = ours["results"].as_array().unwrap();
            let theirs = theirs["results"].as_array().unwrap();
            let results = ours.iter().zip(theirs).zip(&self.steps).find(|((a, b), _)| a != b).map(
                |((a, b), step)| {
                    format!(
                        "results: {}\nstep {}\nrust={}\noracle={}",
                        canonical_json(&Value::from(ours.clone())),
                        canonical_json(step),
                        canonical_json(a),
                        canonical_json(b)
                    )
                },
            );
            results.or_else(|| intents_diff(our_intents, their_intents))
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

fn check_move_by_path(path: Value) {
    let mut room = RoomState::empty("W1N1".parse().unwrap(), Terrain::plain());
    let id = ObjId::from_u64(1);
    let mut creep = Creep::new(id, "mover", U1, Pos::new(10, 10).unwrap(), &[BodyPartType::Move]);
    creep.age_time = Some(START + 500);
    room.creeps.push(creep);
    let steps = vec![json!(["call", id.to_string(), "moveByPath", [path]])];
    assert_eq!(ApiCase { room, steps }.check(), None);
}

#[test]
fn move_by_path_missing_direction() {
    check_move_by_path(json!([{ "x": 11, "y": 10, "dx": 1, "dy": 0 }]));
}

#[test]
fn move_by_path_zero_direction() {
    check_move_by_path(json!([{ "x": 11, "y": 10, "dx": 1, "dy": 0, "direction": 0 }]));
}

#[test]
fn move_by_path_missing_dy() {
    check_move_by_path(json!([{ "x": 11, "y": 10, "dx": 1, "direction": 3 }]));
}

#[test]
fn move_by_path_skips_a_step_with_missing_dx() {
    check_move_by_path(json!([
        { "x": 10, "y": 11, "dy": 1, "direction": 5 },
        { "x": 11, "y": 10, "dx": 1, "dy": 0, "direction": 3 }
    ]));
}
