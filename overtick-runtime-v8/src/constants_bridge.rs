use overtick_types::{
    BodyPartType, COMMODITIES, POWER_INFO, ResourceType, StructureType,
    constants::{CONTROLLER_DOWNGRADE, CONTROLLER_LEVELS, RAMPART_HITS_MAX, controller_structures},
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
    let mut body_cost = Map::new();
    for p in ALL_BODY_PARTS {
        body_cost.insert(p.screeps_name().to_owned(), json!(p.cost()));
    }
    let (construction_cost, ctrl_structs, obstacles) = build_structure_tables();
    json!({
        "BODYPART_COST": body_cost,
        "CONSTRUCTION_COST": construction_cost,
        "CONTROLLER_STRUCTURES": ctrl_structs,
        "CONTROLLER_LEVELS": index_map(&CONTROLLER_LEVELS),
        "CONTROLLER_DOWNGRADE": index_map(&CONTROLLER_DOWNGRADE),
        "RAMPART_HITS_MAX": index_map(&RAMPART_HITS_MAX),
        "OBSTACLE_OBJECT_TYPES": obstacles,
        "POWER_INFO": build_power_info(),
        "COMMODITIES": build_commodities(),
    })
    .encode()
}

fn build_structure_tables() -> (Map, Map, Vec<Value>) {
    let mut construction_cost = Map::new();
    let mut ctrl_structs = Map::new();
    let mut obstacles = Vec::new();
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

fn index_map(arr: &[u32; 9]) -> Map {
    let mut map = Map::new();
    for (i, &v) in arr.iter().enumerate() {
        if i > 0 {
            map.insert(i.to_string(), json!(v));
        }
    }
    map
}

fn res_str(res: ResourceType) -> String {
    simd_json::serde::to_owned_value(res)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}
