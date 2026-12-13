use std::collections::BTreeMap;

use overtick_types::{
    Creep, ResourceType, RoomName, RoomState, Store, Structure, StructureData, UserId,
};
use simd_json::{OwnedValue as Value, StaticNode, json, owned::Object as Map, prelude::*};

pub type ObjectMap = BTreeMap<String, Value>;

/// Tracks previous serialized JSON object maps ONLY for actively subscribed rooms.
/// Unobserved rooms incur zero JSON serialization or diffing work.
#[derive(Debug, Default)]
pub struct RoomDiffTracker {
    baselines: BTreeMap<RoomName, ObjectMap>,
}

impl RoomDiffTracker {
    /// Produces the full initial object map for a newly subscribed client,
    /// caching the baseline for subsequent incremental diffs.
    pub fn snapshot_for(&mut self, room: &RoomState, time: u32) -> Value {
        let map = serialize_room_objects(room);
        let payload = build_room_frame(map_to_json_obj(&map), time);
        self.baselines.insert(room.name, map);
        payload
    }

    /// Computes a minimal Screeps client diff patch (`changed fields` / `null` deletions)
    /// against the room's last broadcast state and advances the baseline.
    /// Returns `None` if nothing changed on this tick.
    pub fn diff_and_advance(&mut self, room: &RoomState, time: u32) -> Option<Value> {
        let next = serialize_room_objects(room);
        let patch = match self.baselines.get(&room.name) {
            Some(prev) => compute_object_diff(prev, &next),
            None => map_to_json_obj(&next),
        };
        self.baselines.insert(room.name, next);
        if patch.is_empty() {
            return None;
        }
        Some(build_room_frame(patch, time))
    }

    /// Evicts cached JSON state immediately when the last observer unsubscribes.
    pub fn evict(&mut self, room: RoomName) {
        self.baselines.remove(&room);
    }

    #[must_use]
    pub fn tracked_rooms(&self) -> usize {
        self.baselines.len()
    }
}

fn build_room_frame(objects: Map, game_time: u32) -> Value {
    json!({
        "objects": Value::from(objects),
        "gameTime": game_time,
        "info": { "mode": "world" },
    })
}

fn map_to_json_obj(map: &ObjectMap) -> Map {
    map.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
}

/// Computes official Screeps room diff:
/// - New object -> full JSON object
/// - Removed object -> `null`
/// - Modified object -> JSON object containing only changed keys (removed keys as `null`)
#[must_use]
pub fn compute_object_diff(prev: &ObjectMap, next: &ObjectMap) -> Map {
    let mut diff = Map::new();
    for id in prev.keys() {
        if !next.contains_key(id) {
            diff.insert(id.clone(), Value::Static(StaticNode::Null));
        }
    }
    for (id, next_val) in next {
        match prev.get(id) {
            None => {
                diff.insert(id.clone(), next_val.clone());
            }
            Some(prev_val) if prev_val != next_val => {
                diff.insert(id.clone(), diff_single_object(prev_val, next_val));
            }
            _ => {}
        }
    }
    diff
}

fn diff_single_object(prev: &Value, next: &Value) -> Value {
    let (Some(p_obj), Some(n_obj)) = (prev.as_object(), next.as_object()) else {
        return next.clone();
    };
    let mut patch = Map::new();
    for k in p_obj.keys() {
        if !n_obj.contains_key(k.as_str()) {
            patch.insert(k.clone(), Value::Static(StaticNode::Null));
        }
    }
    for (k, nv) in n_obj {
        if p_obj.get(k.as_str()) != Some(nv) {
            patch.insert(k.clone(), nv.clone());
        }
    }
    Value::from(patch)
}

#[must_use]
pub fn serialize_room_objects(room: &RoomState) -> ObjectMap {
    let room_str = room.name.to_string();
    let mut out = ObjectMap::new();

    for src in &room.sources {
        let mut obj = json!({
            "_id": src.id.to_string(),
            "type": "source",
            "room": room_str,
            "x": src.pos.x(),
            "y": src.pos.y(),
            "energy": src.energy,
            "energyCapacity": src.energy_capacity,
        });
        if let Some(regen) = src.next_regeneration_time {
            let _ = obj.insert("nextRegenerationTime", regen);
        }
        out.insert(src.id.to_string(), obj);
    }

    for min in &room.minerals {
        let mut obj = json!({
            "_id": min.id.to_string(),
            "type": "mineral",
            "room": room_str,
            "x": min.pos.x(),
            "y": min.pos.y(),
            "mineralType": simd_json::serde::to_owned_value(min.mineral_type).unwrap_or(Value::Static(StaticNode::Null)),
            "mineralAmount": min.amount,
            "density": min.density,
        });
        if let Some(regen) = min.next_regeneration_time {
            let _ = obj.insert("nextRegenerationTime", regen);
        }
        out.insert(min.id.to_string(), obj);
    }

    for creep in &room.creeps {
        out.insert(creep.id.to_string(), serialize_creep(creep, &room_str));
    }

    for pc in &room.power_creeps {
        out.insert(
            pc.id.to_string(),
            json!({
                "_id": pc.id.to_string(),
                "type": "powerCreep",
                "room": room_str,
                "x": pc.pos.x(),
                "y": pc.pos.y(),
                "user": format_user_id(pc.owner),
                "name": pc.name,
                "className": pc.class.screeps_name(),
                "level": pc.level,
                "hits": pc.hits,
                "hitsMax": pc.hits_max,
                "ageTime": pc.age_time,
                "store": serialize_store(&pc.store),
            }),
        );
    }

    for dep in &room.deposits {
        out.insert(
            dep.id.to_string(),
            json!({
                "_id": dep.id.to_string(),
                "type": "deposit",
                "room": room_str,
                "x": dep.pos.x(),
                "y": dep.pos.y(),
                "depositType": simd_json::serde::to_owned_value(dep.deposit_type).unwrap_or(Value::Static(StaticNode::Null)),
                "harvested": dep.harvested,
                "cooldownTime": dep.cooldown_time,
                "decayTime": dep.decay_time,
            }),
        );
    }

    for st in &room.structures {
        out.insert(st.id.to_string(), serialize_structure(st, &room_str));
    }

    serialize_ephemeral_objects(room, &room_str, &mut out);
    attach_action_logs(room, &mut out);
    out
}

fn event_action_log_entry(
    kind: &overtick_types::EventKind,
    ctrl_pos: Option<overtick_types::Pos>,
    out: &ObjectMap,
) -> Option<(&'static str, (u8, u8))> {
    use overtick_types::{AttackType, EventKind, HealType};
    let pos_of = |id: overtick_types::ObjId| -> Option<(u8, u8)> {
        let obj = out.get(&id.to_string())?;
        Some((obj.get("x")?.as_u64()? as u8, obj.get("y")?.as_u64()? as u8))
    };
    match *kind {
        EventKind::Attack { target_id, attack_type, .. } => {
            let field = match attack_type {
                AttackType::Ranged => "rangedAttack",
                AttackType::RangedMass => "rangedMassAttack",
                _ => "attack",
            };
            pos_of(target_id).map(|p| (field, p))
        }
        EventKind::Heal { target_id, heal_type, .. } => {
            let field = match heal_type {
                HealType::Ranged => "rangedHeal",
                HealType::Melee => "heal",
            };
            pos_of(target_id).map(|p| (field, p))
        }
        EventKind::Repair { target_id, .. } => pos_of(target_id).map(|p| ("repair", p)),
        EventKind::Build { pos, .. } => Some(("build", (pos.x(), pos.y()))),
        EventKind::Harvest { target_id, .. } => pos_of(target_id).map(|p| ("harvest", p)),
        EventKind::UpgradeController { .. } => {
            ctrl_pos.map(|p| ("upgradeController", (p.x(), p.y())))
        }
        EventKind::ReserveController { .. } => {
            ctrl_pos.map(|p| ("reserveController", (p.x(), p.y())))
        }
        EventKind::AttackController => ctrl_pos.map(|p| ("attackController", (p.x(), p.y()))),
        EventKind::Power { target_id: Some(tid), .. } => pos_of(tid).map(|p| ("power", p)),
        _ => None,
    }
}

fn attach_action_logs(room: &RoomState, out: &mut ObjectMap) {
    let ctrl_pos = room.controller().map(|c| c.pos);
    let updates: Vec<(String, &'static str, (u8, u8))> = room
        .events
        .iter()
        .filter_map(|ev| {
            let (field, xy) = event_action_log_entry(&ev.kind, ctrl_pos, out)?;
            Some((ev.object_id.to_string(), field, xy))
        })
        .collect();
    for (actor_key, field, (x, y)) in updates {
        if let Some(obj) = out.get_mut(&actor_key) {
            if !obj.get("actionLog").is_some_and(Value::is_object) {
                let _ = obj.insert("actionLog", Value::object());
            }
            if let Some(log) = obj.get_mut("actionLog") {
                let _ = log.insert(field, json!({ "x": x, "y": y }));
            }
        }
    }
}

fn serialize_ephemeral_objects(room: &RoomState, room_str: &str, out: &mut ObjectMap) {
    for site in &room.sites {
        out.insert(
            site.id.to_string(),
            json!({
                "_id": site.id.to_string(),
                "type": "constructionSite",
                "room": room_str,
                "x": site.pos.x(),
                "y": site.pos.y(),
                "user": format_user_id(site.owner),
                "structureType": site.structure_type.screeps_name(),
                "progress": site.progress,
                "progressTotal": site.progress_total,
            }),
        );
    }
    for r in &room.resources {
        let res_key = simd_json::serde::to_owned_value(r.resource_type)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_else(|| "energy".to_owned());
        let mut obj = json!({
            "_id": r.id.to_string(),
            "type": "energy",
            "room": room_str,
            "x": r.pos.x(),
            "y": r.pos.y(),
            "resourceType": res_key,
        });
        let _ = obj.insert(res_key, r.amount);
        out.insert(r.id.to_string(), obj);
    }
    for tomb in &room.tombstones {
        out.insert(
            tomb.id.to_string(),
            json!({
                "_id": tomb.id.to_string(),
                "type": "tombstone",
                "room": room_str,
                "x": tomb.pos.x(),
                "y": tomb.pos.y(),
                "deathTime": tomb.death_time,
                "decayTime": tomb.decay_time,
                "store": serialize_store(&tomb.store),
            }),
        );
    }
    for ruin in &room.ruins {
        out.insert(
            ruin.id.to_string(),
            json!({
                "_id": ruin.id.to_string(),
                "type": "ruin",
                "room": room_str,
                "x": ruin.pos.x(),
                "y": ruin.pos.y(),
                "destroyTime": ruin.destroy_time,
                "decayTime": ruin.decay_time,
                "store": serialize_store(&ruin.store),
            }),
        );
    }
    for nuke in &room.nukes {
        out.insert(
            nuke.id.to_string(),
            json!({
                "_id": nuke.id.to_string(),
                "type": "nuke",
                "room": room_str,
                "x": nuke.pos.x(),
                "y": nuke.pos.y(),
                "launchRoomName": nuke.launch_room.to_string(),
                "landTime": nuke.land_time,
            }),
        );
    }
}

fn serialize_creep(c: &Creep, room_str: &str) -> Value {
    let body: Vec<Value> = c
        .body
        .iter()
        .map(|p| match p.boost {
            Some(b) => json!({
                "type": p.kind.screeps_name(),
                "hits": p.hits,
                "boost": simd_json::serde::to_owned_value(b).unwrap_or(Value::Static(StaticNode::Null)),
            }),
            None => json!({ "type": p.kind.screeps_name(), "hits": p.hits }),
        })
        .collect();
    let mut obj = json!({
        "_id": c.id.to_string(),
        "type": "creep",
        "room": room_str,
        "x": c.pos.x(),
        "y": c.pos.y(),
        "user": format_user_id(c.owner),
        "name": c.name,
        "hits": c.hits,
        "hitsMax": c.hits_max,
        "fatigue": c.fatigue,
        "spawning": c.spawning,
        "store": serialize_store(&c.store),
        "storeCapacity": c.store.capacity_for(ResourceType::Energy).unwrap_or(0),
        "body": body,
    });
    if let Some(age) = c.age_time {
        let _ = obj.insert("ageTime", age);
    }
    if let Some(sh) = c.stronghold_id {
        let _ = obj.insert("strongholdId", sh.to_string());
    }
    obj
}

fn serialize_structure(s: &Structure, room_str: &str) -> Value {
    let mut obj = json!({
        "_id": s.id.to_string(),
        "type": s.structure_type().screeps_name(),
        "room": room_str,
        "x": s.pos.x(),
        "y": s.pos.y(),
        "hits": s.hits,
        "hitsMax": s.hits_max,
        "off": s.off,
    });
    if let Some(owner) = s.owner {
        let _ = obj.insert("user", format_user_id(owner));
    }
    if !s.store.is_empty() || s.store.capacity_for(ResourceType::Energy).unwrap_or(0) > 0 {
        let _ = obj.insert("store", serialize_store(&s.store));
    }
    attach_structure_fields(&mut obj, &s.data);
    obj
}

fn attach_structure_fields(obj: &mut Value, data: &StructureData) {
    match data {
        StructureData::Spawn { name, spawning } => {
            let _ = obj.insert("name", name.as_str());
            if let Some(sp) = spawning {
                let _ = obj.insert(
                    "spawning",
                    json!({
                        "name": sp.name,
                        "needTime": sp.need_time,
                        "spawnTime": sp.spawn_time,
                    }),
                );
            }
        }
        StructureData::Controller { level, progress, downgrade_time, safe_mode, .. } => {
            attach_controller_fields(obj, *level, *progress, *downgrade_time, *safe_mode);
        }
        StructureData::Rampart { is_public, next_decay_time } => {
            let _ = obj.insert("isPublic", *is_public);
            let _ = obj.insert("nextDecayTime", *next_decay_time);
        }
        StructureData::Road { next_decay_time } | StructureData::Container { next_decay_time } => {
            let _ = obj.insert("nextDecayTime", *next_decay_time);
        }
        StructureData::Link { cooldown } | StructureData::Extractor { cooldown } => {
            let _ = obj.insert("cooldown", *cooldown);
        }
        StructureData::Lab { cooldown_time }
        | StructureData::Terminal { cooldown_time }
        | StructureData::Nuker { cooldown_time } => {
            let _ = obj.insert("cooldownTime", *cooldown_time);
        }
        StructureData::Factory { level, cooldown_time } => {
            let _ = obj.insert("level", *level);
            let _ = obj.insert("cooldownTime", *cooldown_time);
        }
        StructureData::KeeperLair { next_spawn_time: Some(t) } => {
            let _ = obj.insert("nextSpawnTime", *t);
        }
        StructureData::TerminalNode { active } => {
            let _ = obj.insert("active", *active);
        }
        StructureData::InvaderCore { level, deploy_time, template_name, spawning, .. } => {
            attach_invader_core_fields(
                obj,
                *level,
                *deploy_time,
                template_name.as_deref(),
                spawning.as_ref(),
            );
        }
        _ => {}
    }
}

fn attach_invader_core_fields(
    obj: &mut Value,
    level: u8,
    deploy_time: Option<u32>,
    template_name: Option<&str>,
    spawning: Option<&overtick_types::SpawningCreep>,
) {
    let _ = obj.insert("level", level);
    if let Some(dt) = deploy_time {
        let _ = obj.insert("deployTime", dt);
    }
    if let Some(tpl) = template_name {
        let _ = obj.insert("templateName", tpl);
    }
    if let Some(sp) = spawning {
        let _ = obj.insert(
            "spawning",
            json!({
                "name": sp.name,
                "needTime": sp.need_time,
                "spawnTime": sp.spawn_time,
            }),
        );
    }
}

fn attach_controller_fields(
    obj: &mut Value,
    level: u8,
    progress: u32,
    downgrade_time: Option<u32>,
    safe_mode: Option<u32>,
) {
    let _ = obj.insert("level", level);
    let _ = obj.insert("progress", progress);
    if let Some(dt) = downgrade_time {
        let _ = obj.insert("downgradeTime", dt);
    }
    if let Some(sm) = safe_mode {
        let _ = obj.insert("safeMode", sm);
    }
}

fn serialize_store(store: &Store) -> Value {
    let mut map = Map::new();
    for (res, amt) in store.iter() {
        if let Ok(Value::String(key)) = simd_json::serde::to_owned_value(res) {
            map.insert(key, json!(amt));
        }
    }
    Value::from(map)
}

/// Builds official Screeps `roomMap2` minimap overlay coordinates for a room.
#[must_use]
pub fn serialize_room_map2(room: &RoomState) -> Value {
    let mut map = Map::new();
    let mut walls = Vec::new();
    let mut roads = Vec::new();
    let mut pbs = Vec::new();
    let mut portals = Vec::new();
    let mut ctrls = Vec::new();
    let mut lairs = Vec::new();
    let mut by_user: BTreeMap<String, Vec<Value>> = BTreeMap::new();

    for st in &room.structures {
        let pt = json!([st.pos.x(), st.pos.y()]);
        match st.structure_type() {
            overtick_types::StructureType::ConstructedWall => walls.push(pt),
            overtick_types::StructureType::Road => roads.push(pt),
            overtick_types::StructureType::PowerBank => pbs.push(pt),
            overtick_types::StructureType::Portal => portals.push(pt),
            overtick_types::StructureType::Controller => ctrls.push(pt),
            overtick_types::StructureType::KeeperLair => lairs.push(pt),
            _ => {
                if let Some(uid) = st.owner {
                    by_user.entry(format_user_id(uid)).or_default().push(pt);
                }
            }
        }
    }
    for c in &room.creeps {
        by_user.entry(format_user_id(c.owner)).or_default().push(json!([c.pos.x(), c.pos.y()]));
    }
    let sources: Vec<Value> = room.sources.iter().map(|s| json!([s.pos.x(), s.pos.y()])).collect();
    let minerals: Vec<Value> = room
        .minerals
        .iter()
        .map(|m| json!([m.pos.x(), m.pos.y()]))
        .chain(room.deposits.iter().map(|d| json!([d.pos.x(), d.pos.y()])))
        .collect();

    map.insert("w".to_owned(), Value::from(walls));
    map.insert("r".to_owned(), Value::from(roads));
    map.insert("pb".to_owned(), Value::from(pbs));
    map.insert("p".to_owned(), Value::from(portals));
    map.insert("s".to_owned(), Value::from(sources));
    map.insert("c".to_owned(), Value::from(ctrls));
    map.insert("m".to_owned(), Value::from(minerals));
    map.insert("k".to_owned(), Value::from(lairs));
    for (uid, pts) in by_user {
        map.insert(uid, Value::from(pts));
    }
    Value::from(map)
}

#[must_use]
pub fn format_user_id(user: UserId) -> String {
    if user == UserId::INVADER {
        "2".to_owned()
    } else if user == UserId::SOURCE_KEEPER {
        "3".to_owned()
    } else {
        format!("u{}", user.0)
    }
}

#[cfg(test)]
mod tests {
    use overtick_types::{BodyPartType, Creep, ObjId, Pos, RoomName, RoomState, Terrain, UserId};
    use simd_json::prelude::*;

    use super::RoomDiffTracker;

    #[test]
    fn incremental_diff_emits_only_changed_fields_and_null_deletions() {
        let name: RoomName = "W0N0".parse().unwrap();
        let mut room = RoomState::empty(name, Terrain::plain());
        let id = ObjId::from_u64(42);
        room.creeps.push(Creep::new(
            id,
            "c1",
            UserId(1),
            Pos::new(10, 10).unwrap(),
            &[BodyPartType::Move],
        ));

        let mut tracker = RoomDiffTracker::default();
        let snap = tracker.snapshot_for(&room, 1);
        assert!(snap["objects"][id.to_string().as_str()].is_object());

        // No change -> None (zero frame sent)
        assert!(tracker.diff_and_advance(&room, 2).is_none());

        // Move creep -> only `x` changes!
        room.creeps[0].pos = Pos::new(11, 10).unwrap();
        let delta = tracker.diff_and_advance(&room, 3).unwrap();
        let patch = delta["objects"][id.to_string().as_str()].as_object().unwrap();
        assert_eq!(patch.len(), 1);
        assert_eq!(patch.get("x").and_then(simd_json::OwnedValue::as_u64), Some(11));

        // Remove creep -> `null` deletion marker!
        room.creeps.clear();
        let del = tracker.diff_and_advance(&room, 4).unwrap();
        assert!(del["objects"][id.to_string().as_str()].is_null());

        // Unsubscribe -> evicts baseline cleanly
        tracker.evict(name);
        assert_eq!(tracker.tracked_rooms(), 0);
    }
}
