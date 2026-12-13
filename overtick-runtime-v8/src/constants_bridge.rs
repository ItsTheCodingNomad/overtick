use overtick_types::{
    BodyPartType, COMMODITIES, POWER_INFO, ResourceType, StructureType,
    constants::{
        ATTACK_POWER, BUILD_POWER, CARRY_CAPACITY, CONTAINER_CAPACITY, CONTAINER_HITS,
        CONTROLLER_DOWNGRADE, CONTROLLER_LEVELS, CONTROLLER_MAX_UPGRADE_PER_TICK,
        CONTROLLER_RESERVE_MAX, CREEP_CLAIM_LIFE_TIME, CREEP_LIFE_TIME, CREEP_SPAWN_TIME,
        DISMANTLE_POWER, EXTENSION_ENERGY_CAPACITY, FACTORY_CAPACITY, FLAGS_LIMIT,
        HARVEST_DEPOSIT_POWER, HARVEST_MINERAL_POWER, HARVEST_POWER, HEAL_POWER, LAB_BOOST_ENERGY,
        LAB_BOOST_MINERAL, LAB_ENERGY_CAPACITY, LAB_MINERAL_CAPACITY, LAB_REACTION_AMOUNT,
        LINK_CAPACITY, LINK_COOLDOWN, LINK_LOSS_RATIO, MARKET_MAX_ORDERS, MAX_CONSTRUCTION_SITES,
        MAX_CREEP_SIZE, NUKE_LAND_TIME, NUKE_RANGE, NUKER_COOLDOWN, NUKER_ENERGY_CAPACITY,
        NUKER_GHODIUM_CAPACITY, OBSERVER_RANGE, POWER_SPAWN_ENERGY_CAPACITY,
        POWER_SPAWN_ENERGY_RATIO, POWER_SPAWN_POWER_CAPACITY, RAMPART_HITS_MAX,
        RANGED_ATTACK_POWER, RANGED_HEAL_POWER, REPAIR_POWER, SAFE_MODE_COOLDOWN, SAFE_MODE_COST,
        SAFE_MODE_DURATION, SPAWN_ENERGY_CAPACITY, STORAGE_CAPACITY, TERMINAL_CAPACITY,
        TERMINAL_COOLDOWN, TOWER_CAPACITY, TOWER_ENERGY_COST, TOWER_FALLOFF, TOWER_FALLOFF_RANGE,
        TOWER_OPTIMAL_RANGE, TOWER_POWER_ATTACK, TOWER_POWER_HEAL, TOWER_POWER_REPAIR,
        UPGRADE_CONTROLLER_POWER, WALL_HITS_MAX, controller_structures,
    },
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

/// Exports single-source Screeps rule tables from `overtick-types` into V8 global constants.
#[must_use]
pub(crate) fn screeps_constants_json() -> String {
    let mut map = Map::new();
    insert_core_tables(&mut map);
    insert_creep_and_combat_constants(&mut map);
    insert_structure_constants(&mut map);
    Value::from(map).encode()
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
    map.insert("COLORS_ALL".to_owned(), json!([1, 2, 3, 4, 5, 6, 7, 8, 9, 10]));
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
        ("EFFECT_INVULNERABILITY", 1001),
        ("EFFECT_COLLAPSE_TIMER", 1002),
    ];
    for &(k, v) in entries {
        map.insert(k.to_owned(), json!(v));
    }
}

fn insert_structure_constants(map: &mut Map) {
    let entries: &[(&str, u32)] = &[
        ("SPAWN_ENERGY_CAPACITY", SPAWN_ENERGY_CAPACITY),
        ("CONTAINER_HITS", CONTAINER_HITS),
        ("CONTAINER_CAPACITY", CONTAINER_CAPACITY),
        ("STORAGE_CAPACITY", STORAGE_CAPACITY),
        ("WALL_HITS_MAX", WALL_HITS_MAX),
        ("TOWER_CAPACITY", TOWER_CAPACITY),
        ("TOWER_ENERGY_COST", TOWER_ENERGY_COST),
        ("TOWER_POWER_ATTACK", TOWER_POWER_ATTACK),
        ("TOWER_POWER_HEAL", TOWER_POWER_HEAL),
        ("TOWER_POWER_REPAIR", TOWER_POWER_REPAIR),
        ("TOWER_OPTIMAL_RANGE", u32::from(TOWER_OPTIMAL_RANGE)),
        ("TOWER_FALLOFF_RANGE", u32::from(TOWER_FALLOFF_RANGE)),
        ("LINK_CAPACITY", LINK_CAPACITY),
        ("LINK_COOLDOWN", u32::from(LINK_COOLDOWN)),
        ("LAB_ENERGY_CAPACITY", LAB_ENERGY_CAPACITY),
        ("LAB_MINERAL_CAPACITY", LAB_MINERAL_CAPACITY),
        ("LAB_BOOST_ENERGY", LAB_BOOST_ENERGY),
        ("LAB_BOOST_MINERAL", LAB_BOOST_MINERAL),
        ("LAB_REACTION_AMOUNT", LAB_REACTION_AMOUNT),
        ("TERMINAL_CAPACITY", TERMINAL_CAPACITY),
        ("TERMINAL_COOLDOWN", TERMINAL_COOLDOWN),
        ("OBSERVER_RANGE", OBSERVER_RANGE),
        ("POWER_SPAWN_ENERGY_CAPACITY", POWER_SPAWN_ENERGY_CAPACITY),
        ("POWER_SPAWN_POWER_CAPACITY", POWER_SPAWN_POWER_CAPACITY),
        ("POWER_SPAWN_ENERGY_RATIO", POWER_SPAWN_ENERGY_RATIO),
        ("NUKER_ENERGY_CAPACITY", NUKER_ENERGY_CAPACITY),
        ("NUKER_GHODIUM_CAPACITY", NUKER_GHODIUM_CAPACITY),
        ("NUKER_COOLDOWN", NUKER_COOLDOWN),
        ("NUKE_LAND_TIME", NUKE_LAND_TIME),
        ("NUKE_RANGE", NUKE_RANGE),
        ("FACTORY_CAPACITY", FACTORY_CAPACITY),
        ("CONTROLLER_RESERVE_MAX", CONTROLLER_RESERVE_MAX),
        ("CONTROLLER_MAX_UPGRADE_PER_TICK", CONTROLLER_MAX_UPGRADE_PER_TICK),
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
    map.insert("TOWER_FALLOFF".to_owned(), json!(TOWER_FALLOFF));
    map.insert("LINK_LOSS_RATIO".to_owned(), json!(LINK_LOSS_RATIO));
}

fn build_structure_tables() -> (Map, Map, Vec<Value>) {
    let mut construction_cost = Map::new();
    let mut ctrl_structs = Map::new();
    let mut obstacles: Vec<Value> = ["creep", "powerCreep", "source", "mineral", "deposit"]
        .into_iter()
        .map(|s| Value::String(s.to_owned()))
        .collect();
    for s in ALL_STRUCTURES {
        let name = s.screeps_name().to_owned();
        if s.is_constructible() {
            construction_cost.insert(name.clone(), json!(s.construction_cost()));
        }
        if s.is_obstacle() {
            obstacles.push(Value::String(name.clone()));
        }
        let mut by_rcl = Map::new();
        for rcl in 0..=8u8 {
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
            "ops": info.ops,
            "duration": info.duration,
            "effect": info.effect,
        });
        if let Some(r) = info.range {
            let _ = entry.insert("range", r);
        }
        if info.period > 0 {
            let _ = entry.insert("period", info.period);
        }
        power_info.insert(info.id.as_u16().to_string(), entry);
    }
    power_info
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
    let mut map = Map::new();
    for (i, &v) in arr.iter().enumerate() {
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
