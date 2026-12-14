use overtick_types::{
    AttackType, BodyPartType, BoostAction, COMMODITIES, Color, Direction, EffectId, ErrorCode,
    EventKind, HealType, POWER_INFO, REACTIONS, ResourceType, StructureType, boost_multiplier,
    can_boost_part,
    constants::{
        ATTACK_POWER, BUILD_POWER, CARRY_CAPACITY, CONSTRUCTION_COST_ROAD_SWAMP_RATIO,
        CONSTRUCTION_COST_ROAD_WALL_RATIO, CONTAINER_CAPACITY, CONTAINER_DECAY,
        CONTAINER_DECAY_TIME, CONTAINER_DECAY_TIME_OWNED, CONTAINER_HITS,
        CONTROLLER_ATTACK_BLOCKED_UPGRADE, CONTROLLER_CLAIM_DOWNGRADE, CONTROLLER_DOWNGRADE,
        CONTROLLER_DOWNGRADE_RESTORE, CONTROLLER_DOWNGRADE_SAFEMODE_THRESHOLD, CONTROLLER_LEVELS,
        CONTROLLER_MAX_UPGRADE_PER_TICK, CONTROLLER_NUKE_BLOCKED_UPGRADE, CONTROLLER_RESERVE,
        CONTROLLER_RESERVE_MAX, CREEP_CLAIM_LIFE_TIME, CREEP_CORPSE_RATE, CREEP_LIFE_TIME,
        CREEP_PART_MAX_ENERGY, CREEP_SPAWN_TIME, DENSITY_HIGH, DENSITY_LOW, DENSITY_MODERATE,
        DENSITY_ULTRA, DEPOSIT_DECAY_TIME, DEPOSIT_EXHAUST_MULTIPLY, DEPOSIT_EXHAUST_POW,
        DISMANTLE_COST, DISMANTLE_POWER, ENERGY_DECAY, ENERGY_REGEN_TIME,
        EXTENSION_ENERGY_CAPACITY, EXTENSION_HITS, EXTRACTOR_COOLDOWN, EXTRACTOR_HITS,
        FACTORY_CAPACITY, FACTORY_HITS, FIND_CONSTANTS, FLAGS_LIMIT, GCL_MULTIPLY, GCL_NOVICE,
        GCL_POW, HARVEST_DEPOSIT_POWER, HARVEST_MINERAL_POWER, HARVEST_POWER, HEAL_POWER,
        INTERSHARD_RESOURCES, INVADER_CORE_CONTROLLER_DOWNGRADE, INVADER_CORE_CONTROLLER_POWER,
        INVADER_CORE_CREEP_SPAWN_TIME, INVADER_CORE_EXPAND_TIME, INVADER_CORE_HITS,
        INVADERS_ENERGY_GOAL, LAB_BOOST_ENERGY, LAB_BOOST_MINERAL, LAB_COOLDOWN,
        LAB_ENERGY_CAPACITY, LAB_HITS, LAB_MINERAL_CAPACITY, LAB_REACTION_AMOUNT,
        LAB_UNBOOST_ENERGY, LAB_UNBOOST_MINERAL, LINK_CAPACITY, LINK_COOLDOWN, LINK_HITS,
        LINK_HITS_MAX, LINK_LOSS_RATIO, LOOK_CONSTANTS, MARKET_FEE, MARKET_MAX_ORDERS,
        MARKET_ORDER_LIFE_TIME, MAX_CONSTRUCTION_SITES, MAX_CREEP_SIZE, MINERAL_DENSITY,
        MINERAL_DENSITY_CHANGE, MINERAL_DENSITY_PROBABILITY, MINERAL_MIN_AMOUNT_VALUE,
        MINERAL_RANDOM_FACTOR, MINERAL_REGEN_TIME, NUKE_DAMAGE_CENTER, NUKE_DAMAGE_SPLASH,
        NUKE_LAND_TIME, NUKE_RANGE, NUKER_COOLDOWN, NUKER_ENERGY_CAPACITY, NUKER_GHODIUM_CAPACITY,
        NUKER_HITS, OBSERVER_HITS, OBSERVER_RANGE, PIXEL_CPU_COST, PORTAL_DECAY,
        PORTAL_MAX_TIMEOUT, PORTAL_MIN_TIMEOUT, PORTAL_UNSTABLE, POWER_BANK_CAPACITY_CRIT,
        POWER_BANK_CAPACITY_MAX, POWER_BANK_CAPACITY_MIN, POWER_BANK_DECAY, POWER_BANK_HIT_BACK,
        POWER_BANK_HITS, POWER_BANK_RESPAWN_TIME, POWER_CREEP_DELETE_COOLDOWN,
        POWER_CREEP_LIFE_TIME, POWER_CREEP_MAX_LEVEL, POWER_CREEP_SPAWN_COOLDOWN,
        POWER_LEVEL_MULTIPLY, POWER_LEVEL_POW, POWER_SPAWN_ENERGY_CAPACITY,
        POWER_SPAWN_ENERGY_RATIO, POWER_SPAWN_HITS, POWER_SPAWN_POWER_CAPACITY,
        RAMPART_DECAY_AMOUNT, RAMPART_DECAY_TIME, RAMPART_HITS, RAMPART_HITS_MAX,
        RANGED_ATTACK_POWER, RANGED_HEAL_POWER, REPAIR_COST, REPAIR_POWER, RESOURCES_ALL,
        ROAD_DECAY_AMOUNT, ROAD_DECAY_TIME, ROAD_HITS, ROAD_WEAROUT, ROAD_WEAROUT_POWER_CREEP,
        RUIN_DECAY, RUIN_DECAY_POWER_BANK, SAFE_MODE_COOLDOWN, SAFE_MODE_COST, SAFE_MODE_DURATION,
        SIGN_PLANNED_AREA, SOURCE_ENERGY_CAPACITY, SOURCE_ENERGY_KEEPER_CAPACITY,
        SOURCE_ENERGY_NEUTRAL_CAPACITY, SPAWN_ENERGY_CAPACITY, SPAWN_ENERGY_START, SPAWN_HITS,
        SPAWN_RENEW_RATIO, STORAGE_CAPACITY, STORAGE_HITS, STRONGHOLD_DECAY_TICKS,
        STRONGHOLD_RAMPART_HITS, SYSTEM_USERNAME, TERMINAL_CAPACITY, TERMINAL_COOLDOWN,
        TERMINAL_HITS, TERMINAL_MIN_SEND, TERMINAL_NODE_HITS, TERMINAL_NODE_REPAIR_PER_TICK,
        TERMINAL_SEND_COST, TERRAIN_MASK_LAVA, TERRAIN_MASK_SWAMP, TERRAIN_MASK_WALL,
        TOMBSTONE_DECAY_PER_PART, TOMBSTONE_DECAY_POWER_CREEP, TOWER_CAPACITY, TOWER_ENERGY_COST,
        TOWER_FALLOFF, TOWER_FALLOFF_RANGE, TOWER_HITS, TOWER_OPTIMAL_RANGE, TOWER_POWER_ATTACK,
        TOWER_POWER_HEAL, TOWER_POWER_REPAIR, UPGRADE_CONTROLLER_POWER, WALL_HITS, WALL_HITS_MAX,
        WORLD_HEIGHT, WORLD_WIDTH, controller_structures,
    },
    reaction_time, tough_damage_ratio,
};
use simd_json::{OwnedValue as Value, json, owned::Object as Map, prelude::*};

const ALL_BODY_PARTS: [BodyPartType; 8] = [
    BodyPartType::Move,
    BodyPartType::Work,
    BodyPartType::Carry,
    BodyPartType::Attack,
    BodyPartType::RangedAttack,
    BodyPartType::Tough,
    BodyPartType::Heal,
    BodyPartType::Claim,
];

const ALL_STRUCTURES: [StructureType; 22] = [
    StructureType::Spawn,
    StructureType::Extension,
    StructureType::Road,
    StructureType::ConstructedWall,
    StructureType::Rampart,
    StructureType::KeeperLair,
    StructureType::Portal,
    StructureType::Controller,
    StructureType::Link,
    StructureType::Storage,
    StructureType::Tower,
    StructureType::Observer,
    StructureType::PowerSpawn,
    StructureType::Extractor,
    StructureType::Lab,
    StructureType::Terminal,
    StructureType::Container,
    StructureType::Nuker,
    StructureType::Factory,
    StructureType::InvaderCore,
    StructureType::PowerBank,
    StructureType::TerminalNode,
];

/// Key orders of the official `constants.js` literals; values still come from `overtick-types`.
const BODYPART_COST_ORDER: [BodyPartType; 8] = [
    BodyPartType::Move,
    BodyPartType::Work,
    BodyPartType::Attack,
    BodyPartType::Carry,
    BodyPartType::Heal,
    BodyPartType::RangedAttack,
    BodyPartType::Tough,
    BodyPartType::Claim,
];

const CONTROLLER_STRUCTURES_ORDER: [StructureType; 16] = [
    StructureType::Spawn,
    StructureType::Extension,
    StructureType::Link,
    StructureType::Road,
    StructureType::ConstructedWall,
    StructureType::Rampart,
    StructureType::Storage,
    StructureType::Tower,
    StructureType::Observer,
    StructureType::PowerSpawn,
    StructureType::Extractor,
    StructureType::Terminal,
    StructureType::Lab,
    StructureType::Container,
    StructureType::Nuker,
    StructureType::Factory,
];

const REACTIONS_ORDER: &[(&str, &[&str])] = &[
    ("H", &["O", "L", "K", "U", "Z", "G"]),
    ("O", &["H", "L", "K", "U", "Z", "G"]),
    ("Z", &["K", "H", "O"]),
    ("L", &["U", "H", "O"]),
    ("K", &["Z", "H", "O"]),
    ("G", &["H", "O"]),
    ("U", &["L", "H", "O"]),
    ("OH", &["UH", "UO", "ZH", "ZO", "KH", "KO", "LH", "LO", "GH", "GO"]),
    ("X", &["UH2O", "UHO2", "LH2O", "LHO2", "KH2O", "KHO2", "ZH2O", "ZHO2", "GH2O", "GHO2"]),
    ("ZK", &["UL"]),
    ("UL", &["ZK"]),
    ("LH", &["OH"]),
    ("ZH", &["OH"]),
    ("GH", &["OH"]),
    ("KH", &["OH"]),
    ("UH", &["OH"]),
    ("LO", &["OH"]),
    ("ZO", &["OH"]),
    ("KO", &["OH"]),
    ("UO", &["OH"]),
    ("GO", &["OH"]),
    ("LH2O", &["X"]),
    ("KH2O", &["X"]),
    ("ZH2O", &["X"]),
    ("UH2O", &["X"]),
    ("GH2O", &["X"]),
    ("LHO2", &["X"]),
    ("UHO2", &["X"]),
    ("KHO2", &["X"]),
    ("ZHO2", &["X"]),
    ("GHO2", &["X"]),
];

const REACTION_TIME_ORDER: &[&str] = &[
    "OH", "ZK", "UL", "G", "UH", "UH2O", "XUH2O", "UO", "UHO2", "XUHO2", "KH", "KH2O", "XKH2O",
    "KO", "KHO2", "XKHO2", "LH", "LH2O", "XLH2O", "LO", "LHO2", "XLHO2", "ZH", "ZH2O", "XZH2O",
    "ZO", "ZHO2", "XZHO2", "GH", "GH2O", "XGH2O", "GO", "GHO2", "XGHO2",
];

fn power_info_field_order(id: u16) -> &'static [&'static str] {
    match id {
        1 => &["className", "level", "cooldown", "effect"],
        6 => &["className", "level", "cooldown", "range", "ops", "effect"],
        7 | 15 => &["className", "level", "cooldown", "duration", "range", "ops"],
        9 | 11 | 17 => &["className", "level", "cooldown", "range", "ops", "duration"],
        12 => &["className", "level", "effect", "duration", "cooldown", "energy"],
        13 | 14 => &["className", "level", "cooldown", "duration", "range", "effect", "period"],
        16 | 18 | 19 => &["className", "level", "cooldown", "range", "duration", "ops", "effect"],
        _ => &[
            "className",
            "level",
            "cooldown",
            "duration",
            "range",
            "ops",
            "effect",
            "period",
            "energy",
        ],
    }
}

/// Exports single-source Screeps rule tables from `overtick-types` into V8 global constants.
/// Plain globals are emitted with sorted keys (deterministic despite `halfbrown::HashMap`);
/// [`Ordered`] tables keep official declaration order.
#[must_use]
pub(crate) fn screeps_constants_json() -> String {
    let mut map = Map::new();
    insert_core_tables(&mut map);
    insert_creep_and_combat_constants(&mut map);
    insert_structure_constants(&mut map);
    insert_world_and_npc_constants(&mut map);
    let mut out = String::with_capacity(64 * 1024);
    encode_deterministic_json(&Value::from(map), &mut out);
    out.pop();
    for (name, table) in ordered_tables() {
        out.push(',');
        out.push_str(&Value::String(name.to_owned()).encode());
        out.push(':');
        table.encode(&mut out);
    }
    out.push('}');
    out
}

fn encode_deterministic_json(val: &Value, out: &mut String) {
    match val {
        Value::Object(obj) => {
            out.push('{');
            let mut keys: Vec<&String> = obj.keys().collect();
            keys.sort_unstable();
            for (i, k) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(k.clone()).encode());
                out.push(':');
                if let Some(v) = obj.get(k.as_str()) {
                    encode_deterministic_json(v, out);
                }
            }
            out.push('}');
        }
        Value::Array(arr) => {
            out.push('[');
            for (i, item) in arr.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                encode_deterministic_json(item, out);
            }
            out.push(']');
        }
        other => out.push_str(&other.encode()),
    }
}

/// A JSON object in insertion order: bots observe `constants.js` declaration order through
/// `for…in` and `_.findKey` (e.g. which boost or commodity comes first).
#[derive(Default)]
struct Ordered(Vec<(String, Node)>);

enum Node {
    Leaf(Value),
    Obj(Ordered),
}

impl Ordered {
    fn leaf(&mut self, key: impl Into<String>, val: impl Into<Value>) {
        self.0.push((key.into(), Node::Leaf(val.into())));
    }

    fn obj(&mut self, key: impl Into<String>, val: Self) {
        self.0.push((key.into(), Node::Obj(val)));
    }

    fn encode(&self, out: &mut String) {
        out.push('{');
        for (i, (k, v)) in self.0.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&Value::String(k.clone()).encode());
            out.push(':');
            match v {
                Node::Leaf(val) => encode_deterministic_json(val, out),
                Node::Obj(obj) => obj.encode(out),
            }
        }
        out.push('}');
    }
}

fn insert_core_tables(map: &mut Map) {
    let body_all: Vec<Value> =
        ALL_BODY_PARTS.iter().map(|p| Value::String(p.screeps_name().to_owned())).collect();
    map.insert("BODYPARTS_ALL".to_owned(), Value::from(body_all));
    map.insert("CONTROLLER_LEVELS".to_owned(), Value::from(nonzero_index_map(&CONTROLLER_LEVELS)));
    map.insert(
        "CONTROLLER_DOWNGRADE".to_owned(),
        Value::from(nonzero_index_map(&CONTROLLER_DOWNGRADE)),
    );
    map.insert("RAMPART_HITS_MAX".to_owned(), Value::from(nonzero_index_map(&RAMPART_HITS_MAX)));
    map.insert(
        "EXTENSION_ENERGY_CAPACITY".to_owned(),
        Value::from(full_index_map(&EXTENSION_ENERGY_CAPACITY)),
    );
    map.insert("OBSTACLE_OBJECT_TYPES".to_owned(), Value::from(obstacle_object_types()));
    insert_event_constants(map);
    insert_enum_constants(map);
}

fn ordered_tables() -> Vec<(&'static str, Ordered)> {
    let mut body_cost = Ordered::default();
    for p in BODYPART_COST_ORDER {
        body_cost.leaf(p.screeps_name(), p.cost());
    }
    let mut construction_cost = Ordered::default();
    for s in ALL_STRUCTURES.into_iter().filter(|s| s.is_constructible()) {
        construction_cost.leaf(s.screeps_name(), s.construction_cost());
    }
    let mut min_amount = Ordered::default();
    for m in ["H", "O", "L", "K", "Z", "U", "X"] {
        min_amount.leaf(m, MINERAL_MIN_AMOUNT_VALUE);
    }
    vec![
        ("BODYPART_COST", body_cost),
        ("CONSTRUCTION_COST", construction_cost),
        ("CONTROLLER_STRUCTURES", build_controller_structures()),
        ("MINERAL_MIN_AMOUNT", min_amount),
        ("POWER_INFO", build_power_info()),
        ("COMMODITIES", build_commodities()),
        ("REACTIONS", build_reactions()),
        ("REACTION_TIME", build_reaction_times()),
        ("BOOSTS", build_boosts()),
    ]
}

fn insert_creep_and_combat_constants(map: &mut Map) {
    let entries: &[(&str, u32)] = &[
        ("CREEP_LIFE_TIME", CREEP_LIFE_TIME),
        ("CREEP_CLAIM_LIFE_TIME", CREEP_CLAIM_LIFE_TIME),
        ("CREEP_SPAWN_TIME", CREEP_SPAWN_TIME),
        ("MAX_CREEP_SIZE", MAX_CREEP_SIZE as u32),
        ("CARRY_CAPACITY", CARRY_CAPACITY),
        ("HARVEST_POWER", HARVEST_POWER),
        ("HARVEST_MINERAL_POWER", HARVEST_MINERAL_POWER),
        ("HARVEST_DEPOSIT_POWER", HARVEST_DEPOSIT_POWER),
        ("REPAIR_POWER", REPAIR_POWER),
        ("DISMANTLE_POWER", DISMANTLE_POWER),
        ("BUILD_POWER", BUILD_POWER),
        ("ATTACK_POWER", ATTACK_POWER),
        ("UPGRADE_CONTROLLER_POWER", UPGRADE_CONTROLLER_POWER),
        ("RANGED_ATTACK_POWER", RANGED_ATTACK_POWER),
        ("HEAL_POWER", HEAL_POWER),
        ("RANGED_HEAL_POWER", RANGED_HEAL_POWER),
    ];
    for &(k, v) in entries {
        map.insert(k.to_owned(), json!(v));
    }
    map.insert("CREEP_CORPSE_RATE".to_owned(), json!(CREEP_CORPSE_RATE));
    map.insert("CREEP_PART_MAX_ENERGY".to_owned(), json!(CREEP_PART_MAX_ENERGY));
    map.insert("REPAIR_COST".to_owned(), json!(REPAIR_COST));
    map.insert("DISMANTLE_COST".to_owned(), json!(DISMANTLE_COST));
}

fn insert_structure_constants(map: &mut Map) {
    let entries: &[(&str, u32)] = &[
        ("SPAWN_HITS", SPAWN_HITS),
        ("SPAWN_ENERGY_START", SPAWN_ENERGY_START),
        ("SPAWN_ENERGY_CAPACITY", SPAWN_ENERGY_CAPACITY),
        ("EXTENSION_HITS", EXTENSION_HITS),
        ("ROAD_HITS", ROAD_HITS),
        ("ROAD_WEAROUT", ROAD_WEAROUT),
        ("ROAD_WEAROUT_POWER_CREEP", ROAD_WEAROUT_POWER_CREEP),
        ("ROAD_DECAY_AMOUNT", ROAD_DECAY_AMOUNT),
        ("ROAD_DECAY_TIME", ROAD_DECAY_TIME),
        ("CONSTRUCTION_COST_ROAD_SWAMP_RATIO", CONSTRUCTION_COST_ROAD_SWAMP_RATIO),
        ("CONSTRUCTION_COST_ROAD_WALL_RATIO", CONSTRUCTION_COST_ROAD_WALL_RATIO),
        ("RAMPART_HITS", RAMPART_HITS),
        ("RAMPART_DECAY_AMOUNT", RAMPART_DECAY_AMOUNT),
        ("RAMPART_DECAY_TIME", RAMPART_DECAY_TIME),
        ("CONTAINER_HITS", CONTAINER_HITS),
        ("CONTAINER_CAPACITY", CONTAINER_CAPACITY),
        ("CONTAINER_DECAY", CONTAINER_DECAY),
        ("CONTAINER_DECAY_TIME", CONTAINER_DECAY_TIME),
        ("CONTAINER_DECAY_TIME_OWNED", CONTAINER_DECAY_TIME_OWNED),
        ("STORAGE_HITS", STORAGE_HITS),
        ("STORAGE_CAPACITY", STORAGE_CAPACITY),
        ("WALL_HITS", WALL_HITS),
        ("WALL_HITS_MAX", WALL_HITS_MAX),
        ("TOWER_HITS", TOWER_HITS),
        ("TOWER_CAPACITY", TOWER_CAPACITY),
        ("TOWER_ENERGY_COST", TOWER_ENERGY_COST),
        ("TOWER_POWER_ATTACK", TOWER_POWER_ATTACK),
        ("TOWER_POWER_HEAL", TOWER_POWER_HEAL),
        ("TOWER_POWER_REPAIR", TOWER_POWER_REPAIR),
        ("TOWER_OPTIMAL_RANGE", u32::from(TOWER_OPTIMAL_RANGE)),
        ("TOWER_FALLOFF_RANGE", u32::from(TOWER_FALLOFF_RANGE)),
        ("LINK_HITS", LINK_HITS),
        ("LINK_HITS_MAX", LINK_HITS_MAX),
        ("LINK_CAPACITY", LINK_CAPACITY),
        ("LINK_COOLDOWN", u32::from(LINK_COOLDOWN)),
        ("EXTRACTOR_HITS", EXTRACTOR_HITS),
        ("EXTRACTOR_COOLDOWN", u32::from(EXTRACTOR_COOLDOWN)),
        ("LAB_HITS", LAB_HITS),
        ("LAB_COOLDOWN", LAB_COOLDOWN),
        ("LAB_ENERGY_CAPACITY", LAB_ENERGY_CAPACITY),
        ("LAB_MINERAL_CAPACITY", LAB_MINERAL_CAPACITY),
        ("LAB_BOOST_ENERGY", LAB_BOOST_ENERGY),
        ("LAB_BOOST_MINERAL", LAB_BOOST_MINERAL),
        ("LAB_UNBOOST_ENERGY", LAB_UNBOOST_ENERGY),
        ("LAB_UNBOOST_MINERAL", LAB_UNBOOST_MINERAL),
        ("LAB_REACTION_AMOUNT", LAB_REACTION_AMOUNT),
        ("TERMINAL_HITS", TERMINAL_HITS),
        ("TERMINAL_CAPACITY", TERMINAL_CAPACITY),
        ("TERMINAL_COOLDOWN", TERMINAL_COOLDOWN),
        ("TERMINAL_MIN_SEND", TERMINAL_MIN_SEND),
        ("OBSERVER_HITS", OBSERVER_HITS),
        ("OBSERVER_RANGE", OBSERVER_RANGE),
        ("POWER_SPAWN_HITS", POWER_SPAWN_HITS),
        ("POWER_SPAWN_ENERGY_CAPACITY", POWER_SPAWN_ENERGY_CAPACITY),
        ("POWER_SPAWN_POWER_CAPACITY", POWER_SPAWN_POWER_CAPACITY),
        ("POWER_SPAWN_ENERGY_RATIO", POWER_SPAWN_ENERGY_RATIO),
        ("NUKER_HITS", NUKER_HITS),
        ("NUKER_ENERGY_CAPACITY", NUKER_ENERGY_CAPACITY),
        ("NUKER_GHODIUM_CAPACITY", NUKER_GHODIUM_CAPACITY),
        ("NUKER_COOLDOWN", NUKER_COOLDOWN),
        ("NUKE_LAND_TIME", NUKE_LAND_TIME),
        ("NUKE_RANGE", NUKE_RANGE),
        ("FACTORY_HITS", FACTORY_HITS),
        ("FACTORY_CAPACITY", FACTORY_CAPACITY),
        ("CONTROLLER_RESERVE", CONTROLLER_RESERVE),
        ("CONTROLLER_RESERVE_MAX", CONTROLLER_RESERVE_MAX),
        ("CONTROLLER_MAX_UPGRADE_PER_TICK", CONTROLLER_MAX_UPGRADE_PER_TICK),
        ("CONTROLLER_DOWNGRADE_RESTORE", CONTROLLER_DOWNGRADE_RESTORE),
        ("CONTROLLER_DOWNGRADE_SAFEMODE_THRESHOLD", CONTROLLER_DOWNGRADE_SAFEMODE_THRESHOLD),
        ("CONTROLLER_CLAIM_DOWNGRADE", CONTROLLER_CLAIM_DOWNGRADE),
        ("CONTROLLER_ATTACK_BLOCKED_UPGRADE", CONTROLLER_ATTACK_BLOCKED_UPGRADE),
        ("CONTROLLER_NUKE_BLOCKED_UPGRADE", CONTROLLER_NUKE_BLOCKED_UPGRADE),
        ("SAFE_MODE_DURATION", SAFE_MODE_DURATION),
        ("SAFE_MODE_COOLDOWN", SAFE_MODE_COOLDOWN),
        ("SAFE_MODE_COST", SAFE_MODE_COST),
        ("MAX_CONSTRUCTION_SITES", MAX_CONSTRUCTION_SITES as u32),
        ("FLAGS_LIMIT", FLAGS_LIMIT as u32),
        ("MARKET_MAX_ORDERS", MARKET_MAX_ORDERS as u32),
    ];
    for &(k, v) in entries {
        map.insert(k.to_owned(), json!(v));
    }
    map.insert("SPAWN_RENEW_RATIO".to_owned(), json!(SPAWN_RENEW_RATIO));
    map.insert("TOWER_FALLOFF".to_owned(), json!(TOWER_FALLOFF));
    map.insert("LINK_LOSS_RATIO".to_owned(), json!(LINK_LOSS_RATIO));
    map.insert("TERMINAL_SEND_COST".to_owned(), json!(TERMINAL_SEND_COST));
}

fn insert_world_and_npc_constants(map: &mut Map) {
    let u32_entries: &[(&str, u32)] = &[
        ("WORLD_WIDTH", WORLD_WIDTH),
        ("WORLD_HEIGHT", WORLD_HEIGHT),
        ("TERRAIN_MASK_WALL", u32::from(TERRAIN_MASK_WALL)),
        ("TERRAIN_MASK_SWAMP", u32::from(TERRAIN_MASK_SWAMP)),
        ("TERRAIN_MASK_LAVA", u32::from(TERRAIN_MASK_LAVA)),
        ("TERMINAL_NODE_HITS", TERMINAL_NODE_HITS),
        ("TERMINAL_NODE_REPAIR_PER_TICK", TERMINAL_NODE_REPAIR_PER_TICK),
        ("ENERGY_REGEN_TIME", ENERGY_REGEN_TIME),
        ("ENERGY_DECAY", ENERGY_DECAY),
        ("SOURCE_ENERGY_CAPACITY", SOURCE_ENERGY_CAPACITY),
        ("SOURCE_ENERGY_NEUTRAL_CAPACITY", SOURCE_ENERGY_NEUTRAL_CAPACITY),
        ("SOURCE_ENERGY_KEEPER_CAPACITY", SOURCE_ENERGY_KEEPER_CAPACITY),
        ("MINERAL_REGEN_TIME", MINERAL_REGEN_TIME),
        ("MINERAL_RANDOM_FACTOR", MINERAL_RANDOM_FACTOR),
        ("DENSITY_LOW", u32::from(DENSITY_LOW)),
        ("DENSITY_MODERATE", u32::from(DENSITY_MODERATE)),
        ("DENSITY_HIGH", u32::from(DENSITY_HIGH)),
        ("DENSITY_ULTRA", u32::from(DENSITY_ULTRA)),
        ("DEPOSIT_DECAY_TIME", DEPOSIT_DECAY_TIME),
        ("GCL_MULTIPLY", GCL_MULTIPLY),
        ("GCL_NOVICE", GCL_NOVICE),
        ("POWER_BANK_HITS", POWER_BANK_HITS),
        ("POWER_BANK_CAPACITY_MIN", POWER_BANK_CAPACITY_MIN),
        ("POWER_BANK_CAPACITY_MAX", POWER_BANK_CAPACITY_MAX),
        ("POWER_BANK_DECAY", POWER_BANK_DECAY),
        ("POWER_BANK_RESPAWN_TIME", POWER_BANK_RESPAWN_TIME),
        ("INVADERS_ENERGY_GOAL", INVADERS_ENERGY_GOAL),
        ("TOMBSTONE_DECAY_PER_PART", TOMBSTONE_DECAY_PER_PART),
        ("TOMBSTONE_DECAY_POWER_CREEP", TOMBSTONE_DECAY_POWER_CREEP),
        ("RUIN_DECAY", RUIN_DECAY),
        ("PORTAL_DECAY", PORTAL_DECAY),
        ("PIXEL_CPU_COST", PIXEL_CPU_COST),
        ("POWER_LEVEL_MULTIPLY", POWER_LEVEL_MULTIPLY),
        ("POWER_LEVEL_POW", POWER_LEVEL_POW),
        ("POWER_CREEP_MAX_LEVEL", u32::from(POWER_CREEP_MAX_LEVEL)),
        ("POWER_CREEP_LIFE_TIME", POWER_CREEP_LIFE_TIME),
        ("INVADER_CORE_HITS", INVADER_CORE_HITS),
        ("INVADER_CORE_CONTROLLER_POWER", INVADER_CORE_CONTROLLER_POWER),
        ("INVADER_CORE_CONTROLLER_DOWNGRADE", INVADER_CORE_CONTROLLER_DOWNGRADE),
        ("STRONGHOLD_DECAY_TICKS", STRONGHOLD_DECAY_TICKS),
    ];
    for &(k, v) in u32_entries {
        map.insert(k.to_owned(), json!(v));
    }
    insert_world_misc_constants(map);
}

fn insert_world_misc_constants(map: &mut Map) {
    map.insert("GCL_POW".to_owned(), json!(GCL_POW));
    map.insert("MINERAL_DENSITY_CHANGE".to_owned(), json!(MINERAL_DENSITY_CHANGE));
    map.insert("DEPOSIT_EXHAUST_MULTIPLY".to_owned(), json!(DEPOSIT_EXHAUST_MULTIPLY));
    map.insert("DEPOSIT_EXHAUST_POW".to_owned(), json!(DEPOSIT_EXHAUST_POW));
    map.insert("POWER_BANK_CAPACITY_CRIT".to_owned(), json!(POWER_BANK_CAPACITY_CRIT));
    map.insert("POWER_BANK_HIT_BACK".to_owned(), json!(POWER_BANK_HIT_BACK));
    map.insert("MARKET_ORDER_LIFE_TIME".to_owned(), json!(MARKET_ORDER_LIFE_TIME));
    map.insert("PORTAL_UNSTABLE".to_owned(), json!(PORTAL_UNSTABLE));
    map.insert("PORTAL_MIN_TIMEOUT".to_owned(), json!(PORTAL_MIN_TIMEOUT));
    map.insert("PORTAL_MAX_TIMEOUT".to_owned(), json!(PORTAL_MAX_TIMEOUT));
    map.insert("POWER_CREEP_SPAWN_COOLDOWN".to_owned(), json!(POWER_CREEP_SPAWN_COOLDOWN));
    map.insert("POWER_CREEP_DELETE_COOLDOWN".to_owned(), json!(POWER_CREEP_DELETE_COOLDOWN));
    map.insert("MODE_SIMULATION".to_owned(), Value::Static(simd_json::StaticNode::Null));
    map.insert("MODE_WORLD".to_owned(), Value::Static(simd_json::StaticNode::Null));
    map.insert("SYSTEM_USERNAME".to_owned(), json!(SYSTEM_USERNAME));
    map.insert("SIGN_NOVICE_AREA".to_owned(), json!(SIGN_PLANNED_AREA));
    map.insert("SIGN_RESPAWN_AREA".to_owned(), json!(SIGN_PLANNED_AREA));
    map.insert("SIGN_PLANNED_AREA".to_owned(), json!(SIGN_PLANNED_AREA));
    map.insert("MARKET_FEE".to_owned(), json!(MARKET_FEE));
    map.insert("ORDER_BUY".to_owned(), json!("buy"));
    map.insert("ORDER_SELL".to_owned(), json!("sell"));
    map.insert("SUBSCRIPTION_TOKEN".to_owned(), json!(res_str(ResourceType::SubscriptionToken)));
    map.insert("CPU_UNLOCK".to_owned(), json!(res_str(ResourceType::CpuUnlock)));
    map.insert("PIXEL".to_owned(), json!(res_str(ResourceType::Pixel)));
    map.insert("ACCESS_KEY".to_owned(), json!(res_str(ResourceType::AccessKey)));
    let intershard: Vec<Value> =
        INTERSHARD_RESOURCES.iter().map(|&r| Value::String(res_str(r))).collect();
    map.insert("INTERSHARD_RESOURCES".to_owned(), Value::from(intershard));
    insert_power_id_constants(map);
    map.insert("MINERAL_DENSITY".to_owned(), Value::from(slice_index_map(&MINERAL_DENSITY, 1)));
    map.insert(
        "MINERAL_DENSITY_PROBABILITY".to_owned(),
        Value::from(slice_f64_index_map(&MINERAL_DENSITY_PROBABILITY, 1)),
    );
    map.insert("NUKE_DAMAGE".to_owned(), json!({"0": NUKE_DAMAGE_CENTER, "2": NUKE_DAMAGE_SPLASH}));
    map.insert("RUIN_DECAY_STRUCTURES".to_owned(), json!({"powerBank": RUIN_DECAY_POWER_BANK}));
    map.insert(
        "INVADER_CORE_CREEP_SPAWN_TIME".to_owned(),
        Value::from(slice_index_map(&INVADER_CORE_CREEP_SPAWN_TIME, 0)),
    );
    map.insert(
        "INVADER_CORE_EXPAND_TIME".to_owned(),
        Value::from(slice_index_map(&INVADER_CORE_EXPAND_TIME, 1)),
    );
    map.insert(
        "STRONGHOLD_RAMPART_HITS".to_owned(),
        Value::from(slice_index_map(&STRONGHOLD_RAMPART_HITS, 0)),
    );
}

/// Official `@screeps/common` order and membership (standard 20 obstacle object types).
fn obstacle_object_types() -> Vec<Value> {
    [
        "spawn",
        "creep",
        "powerCreep",
        "source",
        "mineral",
        "deposit",
        "controller",
        "constructedWall",
        "extension",
        "link",
        "storage",
        "tower",
        "observer",
        "powerSpawn",
        "powerBank",
        "lab",
        "terminal",
        "nuker",
        "factory",
        "invaderCore",
    ]
    .into_iter()
    .map(|s| Value::String(s.to_owned()))
    .collect()
}

fn build_controller_structures() -> Ordered {
    let mut table = Ordered::default();
    for s in CONTROLLER_STRUCTURES_ORDER {
        let start_rcl = match s {
            StructureType::Spawn
            | StructureType::Extension
            | StructureType::Road
            | StructureType::Container => 0u8,
            _ => 1u8,
        };
        let mut by_rcl = Ordered::default();
        for rcl in start_rcl..=8u8 {
            by_rcl.leaf(rcl.to_string(), controller_structures(s, rcl));
        }
        table.obj(s.screeps_name(), by_rcl);
    }
    table
}

fn build_power_info() -> Ordered {
    let mut table = Ordered::default();
    for info in &POWER_INFO {
        let mut fields = Map::new();
        fields.insert("className".to_owned(), json!(info.class.screeps_name()));
        fields.insert("level".to_owned(), json!(info.level));
        fields.insert("cooldown".to_owned(), json!(info.cooldown));
        insert_scalar_or_u32_array(&mut fields, "ops", &info.ops);
        insert_scalar_or_u32_array(&mut fields, "duration", &info.duration);
        if info.effect.iter().any(|&v| v != 0.0) {
            fields.insert("effect".to_owned(), json!(info.effect));
        }
        if let Some(r) = info.range {
            fields.insert("range".to_owned(), json!(r));
        }
        if info.period > 0 {
            fields.insert("period".to_owned(), json!(info.period));
        }
        if info.energy > 0 {
            fields.insert("energy".to_owned(), json!(info.energy));
        }
        let mut entry = Ordered::default();
        for &key in power_info_field_order(info.id.as_u16()) {
            if let Some(v) = fields.remove(key) {
                entry.leaf(key, v);
            }
        }
        table.obj(info.id.as_u16().to_string(), entry);
    }
    table
}

fn insert_scalar_or_u32_array(entry: &mut Map, key: &str, vals: &[u32; 5]) {
    if vals.iter().all(|&v| v == 0) {
        return;
    }
    let val = if vals.iter().all(|&v| v == vals[0]) { json!(vals[0]) } else { json!(vals) };
    entry.insert(key.to_owned(), val);
}

fn build_commodities() -> Ordered {
    let mut table = Ordered::default();
    for recipe in COMMODITIES {
        let mut entry = Ordered::default();
        if let Some(lvl) = recipe.level {
            entry.leaf("level", lvl);
        }
        entry.leaf("amount", recipe.amount);
        entry.leaf("cooldown", recipe.cooldown);
        let mut comps = Ordered::default();
        for &(c, amt) in recipe.components {
            comps.leaf(res_str(c), amt);
        }
        entry.obj("components", comps);
        table.obj(res_str(recipe.resource), entry);
    }
    table
}

fn reaction_product(a: &str, b: &str) -> Option<String> {
    REACTIONS.iter().find_map(|&(x, y, prod)| {
        let (x, y) = (res_str(x), res_str(y));
        ((x == a && y == b) || (x == b && y == a)).then(|| res_str(prod))
    })
}

fn build_reactions() -> Ordered {
    let mut table = Ordered::default();
    for &(reagent, partners) in REACTIONS_ORDER {
        let mut row = Ordered::default();
        for &partner in partners {
            if let Some(prod) = reaction_product(reagent, partner) {
                row.leaf(partner, prod);
            }
        }
        table.obj(reagent, row);
    }
    table
}

fn build_reaction_times() -> Ordered {
    let mut table = Ordered::default();
    for &name in REACTION_TIME_ORDER {
        let time = REACTIONS
            .iter()
            .find(|&&(_, _, prod)| res_str(prod) == name)
            .and_then(|&(_, _, prod)| reaction_time(prod));
        if let Some(t) = time {
            table.leaf(name, t);
        }
    }
    table
}

/// Parts by their first boosted action, minerals by action then tier: the grouping of the
/// official literal.
fn build_boosts() -> Ordered {
    let mut groups: Vec<(BodyPartType, Vec<ResourceType>)> = Vec::new();
    for &(act, _) in BOOST_ACTIONS {
        for part in ALL_BODY_PARTS {
            let boosted = REACTIONS
                .iter()
                .map(|&(_, _, m)| m)
                .filter(|&m| can_boost_part(part, m) && boost_multiplier(part, Some(m), act) > 1.0);
            add_boost_group(&mut groups, part, boosted);
        }
    }
    let tough =
        REACTIONS.iter().map(|&(_, _, m)| m).filter(|&m| can_boost_part(BodyPartType::Tough, m));
    add_boost_group(&mut groups, BodyPartType::Tough, tough);
    let mut table = Ordered::default();
    for (part, minerals) in groups {
        let mut by_mineral = Ordered::default();
        for m in minerals {
            by_mineral.obj(res_str(m), part_boost_effects(part, m));
        }
        table.obj(part.screeps_name(), by_mineral);
    }
    table
}

fn add_boost_group(
    groups: &mut Vec<(BodyPartType, Vec<ResourceType>)>,
    part: BodyPartType,
    minerals: impl Iterator<Item = ResourceType>,
) {
    for m in minerals {
        match groups.iter_mut().find(|(p, _)| *p == part) {
            Some((_, list)) if !list.contains(&m) => list.push(m),
            Some(_) => {}
            None => groups.push((part, vec![m])),
        }
    }
}

const BOOST_ACTIONS: &[(BoostAction, &str)] = &[
    (BoostAction::Harvest, "harvest"),
    (BoostAction::Build, "build"),
    (BoostAction::Repair, "repair"),
    (BoostAction::Dismantle, "dismantle"),
    (BoostAction::UpgradeController, "upgradeController"),
    (BoostAction::Attack, "attack"),
    (BoostAction::RangedAttack, "rangedAttack"),
    (BoostAction::RangedMassAttack, "rangedMassAttack"),
    (BoostAction::Heal, "heal"),
    (BoostAction::RangedHeal, "rangedHeal"),
    (BoostAction::Capacity, "capacity"),
    (BoostAction::Fatigue, "fatigue"),
];

fn part_boost_effects(part: BodyPartType, mineral: ResourceType) -> Ordered {
    let mut effects = Ordered::default();
    if part == BodyPartType::Tough {
        effects.leaf("damage", tough_damage_ratio(part, Some(mineral)));
        return effects;
    }
    for &(act, name) in BOOST_ACTIONS {
        let mult = boost_multiplier(part, Some(mineral), act);
        if mult > 1.0 {
            effects.leaf(name, mult);
        }
    }
    effects
}

fn insert_power_id_constants(map: &mut Map) {
    let entries: &[(&str, EffectId)] = &[
        ("PWR_GENERATE_OPS", EffectId::PWR_GENERATE_OPS),
        ("PWR_OPERATE_SPAWN", EffectId::PWR_OPERATE_SPAWN),
        ("PWR_OPERATE_TOWER", EffectId::PWR_OPERATE_TOWER),
        ("PWR_OPERATE_STORAGE", EffectId::PWR_OPERATE_STORAGE),
        ("PWR_OPERATE_LAB", EffectId::PWR_OPERATE_LAB),
        ("PWR_OPERATE_EXTENSION", EffectId::PWR_OPERATE_EXTENSION),
        ("PWR_OPERATE_OBSERVER", EffectId::PWR_OPERATE_OBSERVER),
        ("PWR_OPERATE_TERMINAL", EffectId::PWR_OPERATE_TERMINAL),
        ("PWR_DISRUPT_SPAWN", EffectId::PWR_DISRUPT_SPAWN),
        ("PWR_DISRUPT_TOWER", EffectId::PWR_DISRUPT_TOWER),
        ("PWR_DISRUPT_SOURCE", EffectId::PWR_DISRUPT_SOURCE),
        ("PWR_SHIELD", EffectId::PWR_SHIELD),
        ("PWR_REGEN_SOURCE", EffectId::PWR_REGEN_SOURCE),
        ("PWR_REGEN_MINERAL", EffectId::PWR_REGEN_MINERAL),
        ("PWR_DISRUPT_TERMINAL", EffectId::PWR_DISRUPT_TERMINAL),
        ("PWR_OPERATE_POWER", EffectId::PWR_OPERATE_POWER),
        ("PWR_FORTIFY", EffectId::PWR_FORTIFY),
        ("PWR_OPERATE_CONTROLLER", EffectId::PWR_OPERATE_CONTROLLER),
        ("PWR_OPERATE_FACTORY", EffectId::PWR_OPERATE_FACTORY),
        ("EFFECT_INVULNERABILITY", EffectId::INVULNERABILITY),
        ("EFFECT_COLLAPSE_TIMER", EffectId::COLLAPSE_TIMER),
    ];
    for &(k, v) in entries {
        map.insert(k.to_owned(), json!(v.0));
    }
}

fn insert_event_constants(map: &mut Map) {
    for (id, name) in (1u8..).zip(EventKind::SCREEPS_NAMES) {
        map.insert(name.to_owned(), json!(id));
    }
    for t in AttackType::ALL {
        map.insert(format!("EVENT_ATTACK_TYPE_{}", screaming_snake(&t)), json!(t as u8));
    }
    for t in HealType::ALL {
        map.insert(format!("EVENT_HEAL_TYPE_{}", screaming_snake(&t)), json!(t as u8));
    }
}

fn insert_enum_constants(map: &mut Map) {
    let errors = [
        ("OK", ErrorCode::Ok),
        ("ERR_NOT_OWNER", ErrorCode::NotOwner),
        ("ERR_NO_PATH", ErrorCode::NoPath),
        ("ERR_NAME_EXISTS", ErrorCode::NameExists),
        ("ERR_BUSY", ErrorCode::Busy),
        ("ERR_NOT_FOUND", ErrorCode::NotFound),
        ("ERR_NOT_ENOUGH_ENERGY", ErrorCode::NotEnough),
        ("ERR_NOT_ENOUGH_RESOURCES", ErrorCode::NotEnough),
        ("ERR_NOT_ENOUGH_EXTENSIONS", ErrorCode::NotEnough),
        ("ERR_INVALID_TARGET", ErrorCode::InvalidTarget),
        ("ERR_FULL", ErrorCode::Full),
        ("ERR_NOT_IN_RANGE", ErrorCode::NotInRange),
        ("ERR_INVALID_ARGS", ErrorCode::InvalidArgs),
        ("ERR_TIRED", ErrorCode::Tired),
        ("ERR_NO_BODYPART", ErrorCode::NoBodypart),
        ("ERR_RCL_NOT_ENOUGH", ErrorCode::RclNotEnough),
        ("ERR_GCL_NOT_ENOUGH", ErrorCode::GclNotEnough),
        ("ERR_ACCESS_DENIED", ErrorCode::AccessDenied),
    ];
    for (name, code) in errors {
        map.insert(name.to_owned(), json!(code.as_i8()));
    }
    for d in Direction::ALL {
        map.insert(screaming_snake(&d), json!(d as u8));
    }
    for p in ALL_BODY_PARTS {
        map.insert(p.screeps_name().to_ascii_uppercase(), json!(p.screeps_name()));
    }
    for st in ALL_STRUCTURES {
        let suffix = match st {
            StructureType::ConstructedWall => "WALL".to_owned(),
            other => screaming_snake(&other),
        };
        map.insert(format!("STRUCTURE_{suffix}"), json!(st.screeps_name()));
    }
    for r in RESOURCES_ALL {
        map.insert(format!("RESOURCE_{}", screaming_snake(&r)), json!(res_str(r)));
    }
    let all: Vec<Value> = RESOURCES_ALL.iter().map(|&r| Value::String(res_str(r))).collect();
    map.insert("RESOURCES_ALL".to_owned(), Value::from(all));
    let colors: Vec<Color> = (1..=10).filter_map(Color::from_u8).collect();
    for &c in &colors {
        map.insert(format!("COLOR_{}", screaming_snake(&c)), json!(c.as_u8()));
    }
    map.insert(
        "COLORS_ALL".to_owned(),
        Value::from(colors.iter().map(|c| json!(c.as_u8())).collect::<Vec<_>>()),
    );
    for (name, id) in FIND_CONSTANTS {
        map.insert(name.to_owned(), json!(id));
    }
    for (name, look) in LOOK_CONSTANTS {
        map.insert(name.to_owned(), json!(look));
    }
}

/// `RangedMass` -> `RANGED_MASS`: JS constant suffixes follow the Rust variant names.
fn screaming_snake(v: &impl std::fmt::Debug) -> String {
    let name = format!("{v:?}");
    let mut out = String::with_capacity(name.len() + 4);
    for (i, ch) in name.chars().enumerate() {
        if ch.is_ascii_uppercase() && i > 0 {
            out.push('_');
        }
        out.push(ch.to_ascii_uppercase());
    }
    out
}

fn nonzero_index_map(arr: &[u32; 9]) -> Map {
    let mut map = Map::new();
    for (i, &v) in arr.iter().enumerate() {
        if i > 0 && v > 0 {
            map.insert(i.to_string(), json!(v));
        }
    }
    map
}

fn full_index_map(arr: &[u32; 9]) -> Map {
    slice_index_map(arr, 0)
}

fn slice_index_map(arr: &[u32], start: usize) -> Map {
    let mut map = Map::new();
    for (i, &v) in arr.iter().enumerate().skip(start) {
        map.insert(i.to_string(), json!(v));
    }
    map
}

fn slice_f64_index_map(arr: &[f64], start: usize) -> Map {
    let mut map = Map::new();
    for (i, &v) in arr.iter().enumerate().skip(start) {
        map.insert(i.to_string(), json!(v));
    }
    map
}

fn res_str(res: ResourceType) -> String {
    simd_json::serde::to_owned_value(res)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}
