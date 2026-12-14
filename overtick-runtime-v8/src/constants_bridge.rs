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

/// Exports single-source Screeps rule tables from `overtick-types` into V8 global constants
/// with deterministic sorted object keys (preventing random `halfbrown::HashMap` key order
/// for tables with >32 entries like `COMMODITIES` and `REACTION_TIME`).
#[must_use]
pub(crate) fn screeps_constants_json() -> String {
    let mut map = Map::new();
    insert_core_tables(&mut map);
    insert_creep_and_combat_constants(&mut map);
    insert_structure_constants(&mut map);
    insert_world_and_npc_constants(&mut map);
    let mut out = String::with_capacity(64 * 1024);
    encode_deterministic_json(&Value::from(map), &mut out);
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

fn insert_core_tables(map: &mut Map) {
    let mut body_cost = Map::new();
    for p in ALL_BODY_PARTS {
        body_cost.insert(p.screeps_name().to_owned(), json!(p.cost()));
    }
    let (construction_cost, ctrl_structs, obstacles) = build_structure_tables();
    let body_all: Vec<Value> =
        ALL_BODY_PARTS.iter().map(|p| Value::String(p.screeps_name().to_owned())).collect();
    map.insert("BODYPART_COST".to_owned(), Value::from(body_cost));
    map.insert("BODYPARTS_ALL".to_owned(), Value::from(body_all));
    map.insert("CONSTRUCTION_COST".to_owned(), Value::from(construction_cost));
    map.insert("CONTROLLER_STRUCTURES".to_owned(), Value::from(ctrl_structs));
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
    map.insert("OBSTACLE_OBJECT_TYPES".to_owned(), Value::from(obstacles));
    map.insert("POWER_INFO".to_owned(), Value::from(build_power_info()));
    map.insert("COMMODITIES".to_owned(), Value::from(build_commodities()));
    let (reactions, reaction_times) = build_reactions();
    map.insert("REACTIONS".to_owned(), Value::from(reactions));
    map.insert("REACTION_TIME".to_owned(), Value::from(reaction_times));
    map.insert("BOOSTS".to_owned(), Value::from(build_boosts()));
    insert_event_constants(map);
    insert_enum_constants(map);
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
    map.insert(
        "MINERAL_MIN_AMOUNT".to_owned(),
        json!({
            "H": MINERAL_MIN_AMOUNT_VALUE, "O": MINERAL_MIN_AMOUNT_VALUE,
            "L": MINERAL_MIN_AMOUNT_VALUE, "K": MINERAL_MIN_AMOUNT_VALUE,
            "Z": MINERAL_MIN_AMOUNT_VALUE, "U": MINERAL_MIN_AMOUNT_VALUE,
            "X": MINERAL_MIN_AMOUNT_VALUE,
        }),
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

fn build_structure_tables() -> (Map, Map, Vec<Value>) {
    let mut construction_cost = Map::new();
    let mut ctrl_structs = Map::new();
    // Official `@screeps/common` order and membership (standard 20 obstacle object types).
    let obstacles: Vec<Value> = [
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
    .collect();
    for s in ALL_STRUCTURES {
        if !s.is_constructible() {
            continue;
        }
        let name = s.screeps_name().to_owned();
        construction_cost.insert(name.clone(), json!(s.construction_cost()));
        let start_rcl = match s {
            StructureType::Spawn
            | StructureType::Extension
            | StructureType::Road
            | StructureType::Container => 0u8,
            _ => 1u8,
        };
        let mut by_rcl = Map::new();
        for rcl in start_rcl..=8u8 {
            by_rcl.insert(rcl.to_string(), json!(controller_structures(s, rcl)));
        }
        ctrl_structs.insert(name, Value::from(by_rcl));
    }
    (construction_cost, ctrl_structs, obstacles)
}

fn build_power_info() -> Map {
    let mut power_info = Map::new();
    for info in &POWER_INFO {
        let mut entry = json!({
            "className": info.class.screeps_name(),
            "level": info.level,
            "cooldown": info.cooldown,
        });
        insert_scalar_or_u32_array(&mut entry, "ops", &info.ops);
        insert_scalar_or_u32_array(&mut entry, "duration", &info.duration);
        if info.effect.iter().any(|&v| v != 0.0) {
            let _ = entry.insert("effect", json!(info.effect));
        }
        if let Some(r) = info.range {
            let _ = entry.insert("range", r);
        }
        if info.period > 0 {
            let _ = entry.insert("period", info.period);
        }
        if info.energy > 0 {
            let _ = entry.insert("energy", info.energy);
        }
        power_info.insert(info.id.as_u16().to_string(), entry);
    }
    power_info
}

fn insert_scalar_or_u32_array(entry: &mut Value, key: &str, vals: &[u32; 5]) {
    if vals.iter().all(|&v| v == 0) {
        return;
    }
    if vals.iter().all(|&v| v == vals[0]) {
        let _ = entry.insert(key, vals[0]);
    } else {
        let _ = entry.insert(key, json!(vals));
    }
}

fn build_commodities() -> Map {
    let mut commodities = Map::new();
    for recipe in COMMODITIES {
        let key = res_str(recipe.resource);
        let mut comps = Map::new();
        for &(c, amt) in recipe.components {
            comps.insert(res_str(c), json!(amt));
        }
        let mut entry = json!({
            "amount": recipe.amount,
            "cooldown": recipe.cooldown,
            "components": comps,
        });
        if let Some(lvl) = recipe.level {
            let _ = entry.insert("level", lvl);
        }
        commodities.insert(key, entry);
    }
    commodities
}

fn build_reactions() -> (Map, Map) {
    let mut reactions = Map::new();
    let mut times = Map::new();
    for &(a, b, prod) in REACTIONS {
        let (ka, kb, kp) = (res_str(a), res_str(b), res_str(prod));
        insert_nested_str(&mut reactions, &ka, &kb, &kp);
        insert_nested_str(&mut reactions, &kb, &ka, &kp);
        if let Some(t) = reaction_time(prod) {
            times.insert(kp, json!(t));
        }
    }
    (reactions, times)
}

fn insert_nested_str(root: &mut Map, k1: &str, k2: &str, val: &str) {
    if !root.get(k1).is_some_and(Value::is_object) {
        root.insert(k1.to_owned(), Value::object());
    }
    if let Some(sub) = root.get_mut(k1) {
        let _ = sub.insert(k2, val);
    }
}

fn build_boosts() -> Map {
    let mut boosts = Map::new();
    for part in ALL_BODY_PARTS {
        let mut by_min = Map::new();
        for &(_, _, mineral) in REACTIONS {
            if can_boost_part(part, mineral) {
                let effects = part_boost_effects(part, mineral);
                if !effects.is_empty() {
                    by_min.insert(res_str(mineral), Value::from(effects));
                }
            }
        }
        if !by_min.is_empty() {
            boosts.insert(part.screeps_name().to_owned(), Value::from(by_min));
        }
    }
    boosts
}

fn part_boost_effects(part: BodyPartType, mineral: ResourceType) -> Map {
    const ACTIONS: &[(BoostAction, &str)] = &[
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
    let mut effects = Map::new();
    if part == BodyPartType::Tough {
        effects.insert("damage".to_owned(), json!(tough_damage_ratio(part, Some(mineral))));
        return effects;
    }
    for &(act, name) in ACTIONS {
        let mult = boost_multiplier(part, Some(mineral), act);
        if mult > 1.0 {
            effects.insert(name.to_owned(), json!(mult));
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
