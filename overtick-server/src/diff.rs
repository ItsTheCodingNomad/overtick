use std::collections::{BTreeMap, BTreeSet};

use overtick_engine::World;
use overtick_types::{
    Creep, PowerCreep, ResourceType, RoomName, RoomState, Say, Store, StoreCapacity, Structure,
    StructureData, UserId,
};
use simd_json::{OwnedValue as Value, StaticNode, json, owned::Object as Map, prelude::*};

pub type ObjectMap = BTreeMap<String, Value>;

/// Tracks previous serialized JSON object maps ONLY for actively subscribed rooms.
/// Unobserved rooms incur zero JSON serialization or diffing work.
#[derive(Debug, Default)]
pub struct RoomDiffTracker {
    baselines: BTreeMap<RoomName, ObjectMap>,
    last_flags: BTreeMap<RoomName, String>,
    last_visuals: BTreeMap<RoomName, String>,
}

impl RoomDiffTracker {
    /// Produces the full initial object map for a newly subscribed client,
    /// caching the baseline only if the room is not already tracked (avoiding
    /// clobbering an active baseline when a second client subscribes).
    pub fn snapshot_for(&mut self, room: &RoomState, time: u32) -> Value {
        let map = self.baselines.entry(room.name).or_insert_with(|| serialize_room_objects(room));
        build_room_frame(map_to_json_obj(map), time, None, None, None)
    }

    /// World-aware initial snapshot for a specific viewer (`None` = spectator).
    /// Includes viewer-isolated `flags`, viewer-isolated private `say`, and `visual` without
    /// polluting shared tracker state.
    pub fn snapshot_for_viewer(
        &mut self,
        world: &World,
        room_name: RoomName,
        viewer: Option<UserId>,
        visual: &str,
        badges: &BTreeMap<UserId, Value>,
    ) -> Option<Value> {
        let room = world.rooms.get(&room_name)?;
        self.baselines.entry(room_name).or_insert_with(|| serialize_room_objects_public(room));
        let viewer_objs = serialize_room_objects_for_viewer(room, viewer);
        let flags = serialize_room_flags_for_user(world, room_name, viewer);
        let vis_opt = (!visual.is_empty()).then(|| visual.to_owned());
        let users = collect_room_users_with_badges(world, room, badges);
        Some(build_room_frame(
            map_to_json_obj(&viewer_objs),
            world.time,
            Some(users),
            Some(flags),
            vis_opt,
        ))
    }

    /// World-aware incremental object diff using public-safe baseline (zero private `say` leakage).
    pub fn diff_and_advance_world_public(
        &mut self,
        world: &World,
        room_name: RoomName,
        badges: &BTreeMap<UserId, Value>,
    ) -> Option<Value> {
        let room = world.rooms.get(&room_name)?;
        let next = serialize_room_objects_public(room);
        let patch = match self.baselines.get(&room_name) {
            Some(prev) => compute_object_diff(prev, &next),
            None => map_to_json_obj(&next),
        };
        self.baselines.insert(room_name, next);
        if patch.is_empty() && !room_has_active_timers(room, world.time) {
            return None;
        }
        let users =
            (!patch.is_empty()).then(|| collect_room_users_with_badges(world, room, badges));
        Some(build_room_frame(patch, world.time, users, None, None))
    }

    /// World-aware initial snapshot including `users`, `flags`, and optional `visual`.
    pub fn snapshot_for_world(&mut self, world: &World, room_name: RoomName) -> Option<Value> {
        self.snapshot_for_world_with_visual(world, room_name, "")
    }

    pub fn snapshot_for_world_with_visual(
        &mut self,
        world: &World,
        room_name: RoomName,
        visual: &str,
    ) -> Option<Value> {
        let room = world.rooms.get(&room_name)?;
        let map = self.baselines.entry(room_name).or_insert_with(|| serialize_room_objects(room));
        let flags = serialize_room_flags(world, room_name);
        self.last_flags.entry(room_name).or_insert_with(|| flags.clone());
        let vis_opt = if visual.is_empty() {
            None
        } else {
            self.last_visuals.entry(room_name).or_insert_with(|| visual.to_owned());
            Some(visual.to_owned())
        };
        let users = collect_room_users(world, room);
        Some(build_room_frame(map_to_json_obj(map), world.time, Some(users), Some(flags), vis_opt))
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
        Some(build_room_frame(patch, time, None, None, None))
    }

    /// World-aware incremental diff including updated `users`, changed `flags`, and `visual`.
    pub fn diff_and_advance_world(&mut self, world: &World, room_name: RoomName) -> Option<Value> {
        self.diff_and_advance_world_with_visual(world, room_name, "")
    }

    pub fn diff_and_advance_world_with_visual(
        &mut self,
        world: &World,
        room_name: RoomName,
        visual: &str,
    ) -> Option<Value> {
        let room = world.rooms.get(&room_name)?;
        let next = serialize_room_objects(room);
        let patch = match self.baselines.get(&room_name) {
            Some(prev) => compute_object_diff(prev, &next),
            None => map_to_json_obj(&next),
        };
        self.baselines.insert(room_name, next);

        let flags = serialize_room_flags(world, room_name);
        let flags_changed = self.last_flags.get(&room_name).is_none_or(|prev| prev != &flags);
        if flags_changed {
            self.last_flags.insert(room_name, flags.clone());
        }
        let prev_vis = self.last_visuals.get(&room_name).map_or("", String::as_str);
        let vis_changed = !visual.is_empty() || !prev_vis.is_empty();
        if vis_changed {
            self.last_visuals.insert(room_name, visual.to_owned());
        }
        if patch.is_empty() && !flags_changed && !vis_changed {
            return None;
        }
        let users = collect_room_users(world, room);
        Some(build_room_frame(
            patch,
            world.time,
            Some(users),
            flags_changed.then_some(flags),
            vis_changed.then(|| visual.to_owned()),
        ))
    }

    /// Evicts cached JSON state immediately when the last observer unsubscribes.
    pub fn evict(&mut self, room: RoomName) {
        self.baselines.remove(&room);
        self.last_flags.remove(&room);
        self.last_visuals.remove(&room);
    }

    #[must_use]
    pub fn tracked_rooms(&self) -> usize {
        self.baselines.len()
    }
}

fn build_room_frame(
    objects: Map,
    game_time: u32,
    users: Option<Map>,
    flags: Option<String>,
    visual: Option<String>,
) -> Value {
    let mut frame = json!({
        "objects": Value::from(objects),
        "gameTime": game_time,
        "info": { "mode": "world" },
    });
    if let Some(u) = users {
        let _ = frame.insert("users", Value::from(u));
    }
    if let Some(f) = flags {
        let _ = frame.insert("flags", f);
    }
    if let Some(v) = visual {
        let _ = frame.insert("visual", v);
    }
    frame
}

fn map_to_json_obj(map: &ObjectMap) -> Map {
    map.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
}

/// Computes official Screeps room diff:
/// - New object -> full JSON object
/// - Removed object -> `null`
/// - Modified object -> recursive diff containing only changed keys (removed keys as `null`)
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
                diff.insert(id.clone(), diff_single_object(prev_val, next_val, 0));
            }
            _ => {}
        }
    }
    diff
}

fn diff_single_object(prev: &Value, next: &Value, depth: u8) -> Value {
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
        match p_obj.get(k.as_str()) {
            Some(pv) if pv == nv => {}
            Some(pv) if depth == 0 && pv.is_object() && nv.is_object() => {
                patch.insert(k.clone(), diff_single_object(pv, nv, 1));
            }
            _ => {
                patch.insert(k.clone(), nv.clone());
            }
        }
    }
    Value::from(patch)
}

#[must_use]
pub fn serialize_room_objects(room: &RoomState) -> ObjectMap {
    serialize_room_objects_inner(room, None, true)
}

#[must_use]
pub fn serialize_room_objects_public(room: &RoomState) -> ObjectMap {
    serialize_room_objects_inner(room, None, false)
}

#[must_use]
pub fn serialize_room_objects_for_viewer(room: &RoomState, viewer: Option<UserId>) -> ObjectMap {
    serialize_room_objects_inner(room, viewer, false)
}

#[must_use]
pub fn private_says_for_user(room: &RoomState, viewer: UserId) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    for c in &room.creeps {
        if c.owner == viewer
            && let Some(ref s) = c.say
            && !s.is_public
        {
            out.insert(c.id.to_string(), json!({ "message": s.message, "isPublic": false }));
        }
    }
    for pc in &room.power_creeps {
        if pc.owner == viewer
            && let Some(ref s) = pc.say
            && !s.is_public
        {
            out.insert(pc.id.to_string(), json!({ "message": s.message, "isPublic": false }));
        }
    }
    out
}

fn serialize_room_objects_inner(
    room: &RoomState,
    viewer: Option<UserId>,
    include_all_private: bool,
) -> ObjectMap {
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
        out.insert(
            creep.id.to_string(),
            serialize_creep(creep, &room_str, viewer, include_all_private),
        );
    }

    for pc in &room.power_creeps {
        out.insert(
            pc.id.to_string(),
            serialize_power_creep(pc, &room_str, viewer, include_all_private),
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
        out.insert(st.id.to_string(), serialize_structure(st, &room_str, room.power_enabled));
    }

    serialize_ephemeral_objects(room, &room_str, &mut out);
    attach_effects(room, &mut out);
    attach_action_logs(room, &mut out);
    out
}

fn attach_effects(room: &RoomState, out: &mut ObjectMap) {
    for (id, effects) in &room.effects {
        if effects.is_empty() {
            continue;
        }
        if let Some(obj) = out.get_mut(&id.to_string()) {
            let list: Vec<Value> = effects
                .iter()
                .map(|e| {
                    let mut entry = json!({ "effect": e.id.0, "endTime": e.end_time });
                    if e.id.0 < 1000 {
                        let _ = entry.insert("power", e.id.0);
                        let _ = entry.insert("level", e.level);
                    }
                    entry
                })
                .collect();
            let _ = obj.insert("effects", Value::from(list));
        }
    }
}

fn attach_say_filtered(
    obj: &mut Value,
    say: Option<&Say>,
    owner: UserId,
    viewer: Option<UserId>,
    include_all_private: bool,
) {
    let Some(s) = say else {
        return;
    };
    if !s.is_public && !include_all_private && viewer != Some(owner) {
        return;
    }
    if !obj.get("actionLog").is_some_and(Value::is_object) {
        let _ = obj.insert("actionLog", Value::object());
    }
    if let Some(log) = obj.get_mut("actionLog") {
        let _ = log.insert("say", json!({ "message": s.message, "isPublic": s.is_public }));
    }
}

fn serialize_power_creep(
    pc: &PowerCreep,
    room_str: &str,
    viewer: Option<UserId>,
    include_all_private: bool,
) -> Value {
    let mut powers_map = Map::new();
    for (&pid, st) in &pc.powers {
        powers_map.insert(
            (pid as u16).to_string(),
            json!({ "level": st.level, "cooldownTime": st.cooldown_time }),
        );
    }
    let mut obj = json!({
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
        "powers": powers_map,
    });
    attach_store_fields(&mut obj, &pc.store);
    attach_say_filtered(&mut obj, pc.say.as_ref(), pc.owner, viewer, include_all_private);
    obj
}

fn lookup_target_pos(
    room: &RoomState,
    out: &ObjectMap,
    id: overtick_types::ObjId,
) -> Option<(u8, u8)> {
    if let Some(obj) = out.get(&id.to_string())
        && let (Some(x), Some(y)) =
            (obj.get("x").and_then(Value::as_u64), obj.get("y").and_then(Value::as_u64))
    {
        return Some((x as u8, y as u8));
    }
    if let Some(t) = room.tombstones.iter().find(|t| t.creep_id == id) {
        return Some((t.pos.x(), t.pos.y()));
    }
    if let Some(r) = room.ruins.iter().find(|r| r.structure_id == id) {
        return Some((r.pos.x(), r.pos.y()));
    }
    None
}

fn event_action_log_entry(
    room: &RoomState,
    actor_id: overtick_types::ObjId,
    kind: &overtick_types::EventKind,
    ctrl_pos: Option<overtick_types::Pos>,
    out: &ObjectMap,
) -> Option<(&'static str, Value)> {
    use overtick_types::{AttackType, EventKind, HealType};
    let xy_val = |(x, y): (u8, u8)| json!({ "x": x, "y": y });
    let actor_type =
        out.get(&actor_id.to_string()).and_then(|o| o.get("type")).and_then(Value::as_str);
    let is_tower = actor_type == Some("tower");
    match *kind {
        EventKind::Attack { target_id, attack_type, .. } => match attack_type {
            AttackType::Ranged => {
                let field = if is_tower { "attack" } else { "rangedAttack" };
                lookup_target_pos(room, out, target_id).map(|p| (field, xy_val(p)))
            }
            AttackType::RangedMass => Some(("rangedMassAttack", Value::object())),
            AttackType::Melee | AttackType::Dismantle => {
                lookup_target_pos(room, out, target_id).map(|p| ("attack", xy_val(p)))
            }
            AttackType::HitBack | AttackType::Nuke => None,
        },
        EventKind::Heal { target_id, heal_type, .. } => {
            let field = if is_tower {
                "heal"
            } else {
                match heal_type {
                    HealType::Ranged => "rangedHeal",
                    HealType::Melee => "heal",
                }
            };
            lookup_target_pos(room, out, target_id).map(|p| (field, xy_val(p)))
        }
        EventKind::Repair { target_id, .. } => {
            lookup_target_pos(room, out, target_id).map(|p| ("repair", xy_val(p)))
        }
        EventKind::Build { pos, .. } => Some(("build", xy_val((pos.x(), pos.y())))),
        EventKind::Harvest { target_id, .. } => {
            lookup_target_pos(room, out, target_id).map(|p| ("harvest", xy_val(p)))
        }
        EventKind::UpgradeController { .. } => {
            ctrl_pos.map(|p| ("upgradeController", xy_val((p.x(), p.y()))))
        }
        EventKind::ReserveController { .. } => {
            ctrl_pos.map(|p| ("reserveController", xy_val((p.x(), p.y()))))
        }
        EventKind::AttackController => {
            let field =
                if actor_type == Some("invaderCore") { "reserveController" } else { "attack" };
            ctrl_pos.map(|p| (field, xy_val((p.x(), p.y()))))
        }
        EventKind::Power { power, target_id } => {
            let pos = target_id
                .and_then(|tid| lookup_target_pos(room, out, tid))
                .or_else(|| lookup_target_pos(room, out, actor_id))?;
            Some(("power", json!({ "id": power as u16, "x": pos.0, "y": pos.1 })))
        }
        _ => None,
    }
}

fn attach_action_logs(room: &RoomState, out: &mut ObjectMap) {
    let ctrl_pos = room.controller().map(|c| c.pos);
    let mut updates: Vec<(String, &'static str, Value)> = Vec::new();
    for ev in &room.events {
        let actor_key = ev.object_id.to_string();
        if let Some((field, val)) =
            event_action_log_entry(room, ev.object_id, &ev.kind, ctrl_pos, out)
        {
            updates.push((actor_key.clone(), field, val));
        }
        collect_reciprocal_action_log(room, &ev.kind, &actor_key, out, &mut updates);
    }
    for (obj_key, field, val) in updates {
        if let Some(obj) = out.get_mut(&obj_key) {
            if !obj.get("actionLog").is_some_and(Value::is_object) {
                let _ = obj.insert("actionLog", Value::object());
            }
            if let Some(log) = obj.get_mut("actionLog") {
                let _ = log.insert(field, val);
            }
        }
    }
}

fn collect_reciprocal_action_log(
    room: &RoomState,
    kind: &overtick_types::EventKind,
    actor_key: &str,
    out: &ObjectMap,
    updates: &mut Vec<(String, &'static str, Value)>,
) {
    use overtick_types::EventKind;
    let pos_of_key = |key: &str| -> Option<(u8, u8)> {
        if let Some(obj) = out.get(key) {
            return Some((obj.get("x")?.as_u64()? as u8, obj.get("y")?.as_u64()? as u8));
        }
        let oid = key.parse::<overtick_types::ObjId>().ok()?;
        lookup_target_pos(room, out, oid)
    };
    match *kind {
        EventKind::Attack { target_id, .. } => {
            let tkey = target_id.to_string();
            let target_has_log =
                out.get(&tkey).and_then(|o| o.get("type")).and_then(Value::as_str).is_some_and(
                    |t| {
                        matches!(
                            t,
                            "creep"
                                | "powerCreep"
                                | "tower"
                                | "link"
                                | "lab"
                                | "factory"
                                | "invaderCore"
                        )
                    },
                );
            if target_has_log && let Some((x, y)) = pos_of_key(actor_key) {
                updates.push((tkey, "attacked", json!({ "x": x, "y": y })));
            }
        }
        EventKind::Heal { target_id, .. } => {
            if let Some((x, y)) = pos_of_key(actor_key) {
                updates.push((target_id.to_string(), "healed", json!({ "x": x, "y": y })));
            }
        }
        EventKind::Transfer { target_id, .. } => {
            let actor_type = out.get(actor_key).and_then(|o| o.get("type")).and_then(Value::as_str);
            if matches!(actor_type, Some("link" | "invaderCore"))
                && let Some((x, y)) = lookup_target_pos(room, out, target_id)
            {
                updates.push((actor_key.to_owned(), "transferEnergy", json!({ "x": x, "y": y })));
            }
        }
        _ => {}
    }
}

fn serialize_tombstone(tomb: &overtick_types::Tombstone, room_str: &str) -> Value {
    let mut obj = json!({
        "_id": tomb.id.to_string(),
        "type": "tombstone",
        "room": room_str,
        "x": tomb.pos.x(),
        "y": tomb.pos.y(),
        "user": format_user_id(tomb.creep_owner),
        "deathTime": tomb.death_time,
        "decayTime": tomb.decay_time,
        "store": serialize_store(&tomb.store),
    });
    if let Some(ref pc) = tomb.power_creep {
        let mut powers_map = Map::new();
        for (&pid, st) in &pc.powers {
            powers_map.insert((pid as u16).to_string(), json!({ "level": st.level }));
        }
        let _ = obj.insert("powerCreepId", tomb.creep_id.to_string());
        let _ = obj.insert("powerCreepName", tomb.creep_name.as_str());
        let _ = obj.insert("powerCreepClassName", pc.class.screeps_name());
        let _ = obj.insert("powerCreepLevel", pc.level);
        let _ = obj.insert("powerCreepTicksToLive", tomb.creep_ticks_to_live);
        let _ = obj.insert("powerCreepPowers", Value::from(powers_map));
        if let Some(ref saying) = tomb.creep_saying {
            let _ = obj.insert("powerCreepSaying", saying.as_str());
        }
    } else {
        let body: Vec<&str> = tomb.creep_body.iter().map(|b| b.screeps_name()).collect();
        let _ = obj.insert("creepId", tomb.creep_id.to_string());
        let _ = obj.insert("creepName", tomb.creep_name.as_str());
        let _ = obj.insert("creepTicksToLive", tomb.creep_ticks_to_live);
        let _ = obj.insert("creepBody", body);
        if let Some(ref saying) = tomb.creep_saying {
            let _ = obj.insert("creepSaying", saying.as_str());
        }
    }
    obj
}

fn serialize_ephemeral_objects(room: &RoomState, room_str: &str, out: &mut ObjectMap) {
    for site in &room.sites {
        let mut obj = json!({
            "_id": site.id.to_string(),
            "type": "constructionSite",
            "room": room_str,
            "x": site.pos.x(),
            "y": site.pos.y(),
            "user": format_user_id(site.owner),
            "structureType": site.structure_type.screeps_name(),
            "progress": site.progress,
            "progressTotal": site.progress_total,
        });
        if let Some(ref name) = site.name {
            let _ = obj.insert("name", name.as_str());
        }
        out.insert(site.id.to_string(), obj);
    }
    for r in &room.resources {
        let res_key = resource_key(r.resource_type).unwrap_or_else(|| "energy".to_owned());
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
        out.insert(tomb.id.to_string(), serialize_tombstone(tomb, room_str));
    }
    for ruin in &room.ruins {
        let mut st_obj = json!({
            "id": ruin.structure_id.to_string(),
            "type": ruin.structure_type.screeps_name(),
            "hits": 0,
            "hitsMax": ruin.structure_hits_max,
        });
        if let Some(uid) = ruin.structure_owner {
            let _ = st_obj.insert("user", format_user_id(uid));
        }
        let mut obj = json!({
            "_id": ruin.id.to_string(),
            "type": "ruin",
            "room": room_str,
            "x": ruin.pos.x(),
            "y": ruin.pos.y(),
            "structure": st_obj,
            "destroyTime": ruin.destroy_time,
            "decayTime": ruin.decay_time,
            "store": serialize_store(&ruin.store),
        });
        if let Some(uid) = ruin.structure_owner {
            let _ = obj.insert("user", format_user_id(uid));
        }
        out.insert(ruin.id.to_string(), obj);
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

fn serialize_creep(
    c: &Creep,
    room_str: &str,
    viewer: Option<UserId>,
    include_all_private: bool,
) -> Value {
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
    attach_say_filtered(&mut obj, c.say.as_ref(), c.owner, viewer, include_all_private);
    obj
}

fn serialize_structure(s: &Structure, room_str: &str, power_enabled: bool) -> Value {
    let stype = s.structure_type();
    let indestructible =
        matches!(
            stype,
            overtick_types::StructureType::Controller
                | overtick_types::StructureType::KeeperLair
                | overtick_types::StructureType::Portal
        ) || matches!(s.data, StructureData::ConstructedWall { newbie_wall: true, .. });
    let mut obj = json!({
        "_id": s.id.to_string(),
        "type": stype.screeps_name(),
        "room": room_str,
        "x": s.pos.x(),
        "y": s.pos.y(),
    });
    if !indestructible {
        let _ = obj.insert("hits", s.hits);
        let _ = obj.insert("hitsMax", s.hits_max);
        if s.owner.is_some() && stype.is_constructible() {
            let _ = obj.insert("off", s.off);
        }
    }
    if let Some(owner) = s.owner {
        let _ = obj.insert("user", format_user_id(owner));
    }
    if stype != overtick_types::StructureType::PowerBank {
        let always_store = matches!(
            stype,
            overtick_types::StructureType::Storage
                | overtick_types::StructureType::Terminal
                | overtick_types::StructureType::Factory
                | overtick_types::StructureType::Container
        );
        attach_store_fields_ex(&mut obj, &s.store, always_store);
    }
    attach_structure_fields(&mut obj, s, power_enabled);
    obj
}

fn attach_structure_fields(obj: &mut Value, s: &Structure, power_enabled: bool) {
    match &s.data {
        StructureData::Spawn { name, spawning } => {
            let _ = obj.insert("name", name.as_str());
            attach_spawning(obj, spawning.as_ref());
        }
        StructureData::Controller { .. } => {
            attach_controller_fields(obj, &s.data, power_enabled);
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
            if *level > 0 {
                let _ = obj.insert("level", *level);
            }
            let _ = obj.insert("cooldownTime", *cooldown_time);
        }
        _ => attach_special_structure_fields(obj, s),
    }
}

fn attach_special_structure_fields(obj: &mut Value, s: &Structure) {
    match &s.data {
        StructureData::KeeperLair { next_spawn_time: Some(t) } => {
            let _ = obj.insert("nextSpawnTime", *t);
        }
        StructureData::PowerBank { decay_time } => {
            let _ = obj.insert("power", s.store.amount(ResourceType::Power));
            let _ = obj.insert("decayTime", *decay_time);
        }
        StructureData::ConstructedWall { decay_time, newbie_wall } => {
            if let Some(dt) = decay_time {
                let _ = obj.insert("decayTime", *dt);
            }
            if *newbie_wall {
                let _ = obj.insert("newbieWall", true);
            }
        }
        StructureData::Portal { destination_room, destination_pos, decay_time, unstable_time } => {
            let _ = obj.insert(
                "destination",
                json!({
                    "x": destination_pos.x(),
                    "y": destination_pos.y(),
                    "room": destination_room.to_string(),
                }),
            );
            if let Some(dt) = decay_time {
                let _ = obj.insert("decayTime", *dt);
            }
            if let Some(ut) = unstable_time {
                let _ = obj.insert("unstableDate", *ut);
            }
        }
        StructureData::TerminalNode { active } => {
            let _ = obj.insert("active", *active);
        }
        StructureData::InvaderCore { .. } => attach_invader_core_fields(obj, &s.data),
        _ => {}
    }
}

fn attach_spawning(obj: &mut Value, spawning: Option<&overtick_types::SpawningCreep>) {
    if let Some(sp) = spawning {
        let mut val = json!({
            "name": sp.name,
            "needTime": sp.need_time,
            "spawnTime": sp.spawn_time,
        });
        if !sp.directions.is_empty() {
            let dirs: Vec<u8> = sp.directions.iter().map(|d| *d as u8).collect();
            let _ = val.insert("directions", dirs);
        }
        let _ = obj.insert("spawning", val);
    }
}

fn attach_invader_core_fields(obj: &mut Value, data: &StructureData) {
    let StructureData::InvaderCore {
        level,
        deploy_time,
        template_name,
        deposit_type,
        spawning,
        stronghold_id,
        next_expand_time,
        ..
    } = data
    else {
        return;
    };
    let _ = obj.insert("level", *level);
    if let Some(dt) = deploy_time {
        let _ = obj.insert("deployTime", *dt);
    }
    if let Some(tpl) = template_name {
        let _ = obj.insert("templateName", tpl.as_str());
    }
    if let Some(dt) = deposit_type
        && let Some(key) = resource_key(*dt)
    {
        let _ = obj.insert("depositType", key);
    }
    if let Some(id) = stronghold_id {
        let _ = obj.insert("strongholdId", id.to_string());
    }
    if let Some(t) = next_expand_time {
        let _ = obj.insert("nextExpandTime", *t);
    }
    attach_spawning(obj, spawning.as_ref());
}

fn attach_controller_fields(obj: &mut Value, data: &StructureData, power_enabled: bool) {
    let StructureData::Controller {
        level,
        progress,
        downgrade_time,
        safe_mode,
        safe_mode_available,
        safe_mode_cooldown,
        upgrade_blocked,
        reservation,
        sign,
    } = data
    else {
        return;
    };
    let _ = obj.insert("level", *level);
    let _ = obj.insert("progress", *progress);
    let _ = obj.insert("safeModeAvailable", *safe_mode_available);
    let _ = obj.insert("isPowerEnabled", power_enabled);
    if let Some(dt) = downgrade_time {
        let _ = obj.insert("downgradeTime", *dt);
    }
    if let Some(sm) = safe_mode {
        let _ = obj.insert("safeMode", *sm);
    }
    if let Some(cd) = safe_mode_cooldown {
        let _ = obj.insert("safeModeCooldown", *cd);
    }
    if let Some(ub) = upgrade_blocked {
        let _ = obj.insert("upgradeBlocked", *ub);
    }
    if let Some(res) = reservation {
        let _ = obj.insert(
            "reservation",
            json!({ "user": format_user_id(res.user), "endTime": res.end_time }),
        );
    }
    if let Some(sg) = sign {
        let _ = obj.insert(
            "sign",
            json!({
                "user": format_user_id(sg.user),
                "text": sg.text,
                "time": sg.time,
                "datetime": sg.datetime_ms,
            }),
        );
    }
}

fn attach_store_fields(obj: &mut Value, store: &Store) {
    attach_store_fields_ex(obj, store, false);
}

fn attach_store_fields_ex(obj: &mut Value, store: &Store, always_general: bool) {
    match store.capacity_mode() {
        StoreCapacity::General(cap) if always_general || *cap > 0 || !store.is_empty() => {
            let _ = obj.insert("store", serialize_store(store));
            let _ = obj.insert("storeCapacity", *cap);
        }
        StoreCapacity::PerResource(caps) if !caps.is_empty() || !store.is_empty() => {
            let _ = obj.insert("store", serialize_store(store));
            let mut cap_map = Map::new();
            for &(res, cap) in caps {
                if let Some(k) = resource_key(res) {
                    cap_map.insert(k, json!(cap));
                }
            }
            let _ = obj.insert("storeCapacityResource", Value::from(cap_map));
        }
        StoreCapacity::Hybrid { total, per_resource } => {
            let _ = obj.insert("store", serialize_store(store));
            let _ = obj.insert("storeCapacity", *total);
            let mut cap_map = Map::new();
            for &(res, cap) in per_resource {
                if let Some(k) = resource_key(res) {
                    cap_map.insert(k, json!(cap));
                }
            }
            let _ = obj.insert("storeCapacityResource", Value::from(cap_map));
        }
        _ => {}
    }
}

fn resource_key(res: ResourceType) -> Option<String> {
    match simd_json::serde::to_owned_value(res) {
        Ok(Value::String(k)) => Some(k),
        _ => None,
    }
}

fn serialize_store(store: &Store) -> Value {
    let mut map = Map::new();
    for (res, amt) in store.iter() {
        if let Some(key) = resource_key(res) {
            map.insert(key, json!(amt));
        }
    }
    Value::from(map)
}

fn collect_room_user_ids(room: &RoomState) -> BTreeSet<UserId> {
    let mut ids = BTreeSet::new();
    for s in &room.structures {
        ids.extend(s.owner);
        if let StructureData::Controller { reservation, sign, .. } = &s.data {
            ids.extend(reservation.as_ref().map(|r| r.user));
            ids.extend(sign.as_ref().map(|sg| sg.user));
        }
    }
    ids.extend(room.creeps.iter().map(|c| c.owner));
    ids.extend(room.power_creeps.iter().map(|pc| pc.owner));
    ids.extend(room.sites.iter().map(|si| si.owner));
    ids.extend(room.tombstones.iter().map(|t| t.creep_owner));
    ids.extend(room.ruins.iter().filter_map(|r| r.structure_owner));
    ids
}

fn hsl_to_hex(hue_deg: u32) -> String {
    // S = 0.70, L = 0.50 -> C = 0.70, m = 0.15
    let h = f64::from(hue_deg % 360) / 60.0;
    let c = 0.70_f64;
    let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let (r1, g1, b1) = match hue_deg % 360 {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let to_u8 = |v: f64| ((v + 0.15) * 255.0).round().clamp(0.0, 255.0) as u8;
    format!("#{:02x}{:02x}{:02x}", to_u8(r1), to_u8(g1), to_u8(b1))
}

#[must_use]
pub fn default_user_badge(uid: UserId) -> Value {
    let hue = (uid.0.wrapping_mul(53) % 360) as u32;
    json!({
        "type": (uid.0 % 24) + 1,
        "color1": hsl_to_hex(hue),
        "color2": "#ffffff",
        "color3": "#333333",
        "param": 0,
        "flip": false,
    })
}

/// Collects user records (`_id`, `username`, `badge`) for every user referenced in `room`.
#[must_use]
pub fn collect_room_users(world: &World, room: &RoomState) -> Map {
    collect_room_users_with_badges(world, room, &BTreeMap::new())
}

/// Collects user records applying custom user badges where configured.
#[must_use]
pub fn collect_room_users_with_badges(
    world: &World,
    room: &RoomState,
    badges: &BTreeMap<UserId, Value>,
) -> Map {
    let mut out = Map::new();
    for uid in collect_room_user_ids(room) {
        let key = format_user_id(uid);
        let username = if uid == UserId::INVADER {
            "Invader"
        } else if uid == UserId::SOURCE_KEEPER {
            "Source Keeper"
        } else {
            world.users.get(&uid).map_or("", |u| u.username.as_str())
        };
        let badge = badges.get(&uid).cloned().unwrap_or_else(|| default_user_badge(uid));
        out.insert(key.clone(), json!({ "_id": key, "username": username, "badge": badge }));
    }
    out
}

fn escape_flag_name(name: &str) -> String {
    name.replace('|', "$VLINE$").replace('~', "$TILDE$")
}

fn format_flag_entry(f: &overtick_types::Flag) -> String {
    format!(
        "{}~{}~{}~{}~{}",
        escape_flag_name(&f.name),
        f.color as u8,
        f.secondary_color as u8,
        f.pos.x(),
        f.pos.y()
    )
}

/// Serializes all flags in `room_name` into official Screeps `name~c1~c2~x~y|...` format.
#[must_use]
pub fn serialize_room_flags(world: &World, room_name: RoomName) -> String {
    world
        .flags
        .values()
        .filter(|f| f.room == room_name)
        .map(format_flag_entry)
        .collect::<Vec<_>>()
        .join("|")
}

/// Serializes only `viewer`'s flags in `room_name` (`None` -> empty string).
#[must_use]
pub fn serialize_room_flags_for_user(
    world: &World,
    room_name: RoomName,
    viewer: Option<UserId>,
) -> String {
    let Some(uid) = viewer else {
        return String::new();
    };
    world
        .flags
        .values()
        .filter(|f| f.room == room_name && f.owner == uid)
        .map(format_flag_entry)
        .collect::<Vec<_>>()
        .join("|")
}

fn structure_has_active_timer(data: &StructureData, time: u32) -> bool {
    match data {
        StructureData::Spawn { spawning: Some(_), .. } => true,
        StructureData::Controller {
            downgrade_time,
            safe_mode,
            safe_mode_cooldown,
            upgrade_blocked,
            reservation,
            ..
        } => {
            [downgrade_time, safe_mode, safe_mode_cooldown, upgrade_blocked]
                .into_iter()
                .flatten()
                .any(|&t| t > time)
                || reservation.as_ref().is_some_and(|r| r.end_time > time)
        }
        StructureData::Lab { cooldown_time: t }
        | StructureData::Terminal { cooldown_time: t }
        | StructureData::Factory { cooldown_time: t, .. }
        | StructureData::Nuker { cooldown_time: t }
        | StructureData::Road { next_decay_time: t }
        | StructureData::Container { next_decay_time: t }
        | StructureData::Rampart { next_decay_time: t, .. }
        | StructureData::PowerBank { decay_time: t } => *t > time,
        StructureData::Link { cooldown } | StructureData::Extractor { cooldown } => *cooldown > 0,
        StructureData::ConstructedWall { decay_time, .. }
        | StructureData::KeeperLair { next_spawn_time: decay_time } => {
            decay_time.is_some_and(|t| t > time)
        }
        StructureData::Portal { decay_time, unstable_time, .. } => {
            decay_time.is_some_and(|t| t > time) || unstable_time.is_some_and(|t| t > time)
        }
        StructureData::InvaderCore { deploy_time, spawning, .. } => {
            deploy_time.is_some_and(|t| t > time) || spawning.is_some()
        }
        _ => false,
    }
}

fn room_has_active_timers(room: &RoomState, time: u32) -> bool {
    let has_ephemeral = !(room.creeps.is_empty()
        && room.power_creeps.is_empty()
        && room.resources.is_empty()
        && room.tombstones.is_empty()
        && room.ruins.is_empty()
        && room.nukes.is_empty()
        && room.effects.is_empty());
    has_ephemeral
        || room.sources.iter().any(|s| s.next_regeneration_time.is_some_and(|t| t > time))
        || room.minerals.iter().any(|m| m.next_regeneration_time.is_some_and(|t| t > time))
        || room.deposits.iter().any(|d| d.cooldown_time > time || d.decay_time > time)
        || room.structures.iter().any(|s| structure_has_active_timer(&s.data, time))
}

#[derive(Default)]
struct RoomMap2Buckets {
    walls: Vec<Value>,
    roads: Vec<Value>,
    pbs: Vec<Value>,
    portals: Vec<Value>,
    ctrls: Vec<Value>,
    lairs: Vec<Value>,
    by_user: BTreeMap<String, Vec<Value>>,
}

impl RoomMap2Buckets {
    fn push_structure(&mut self, st: &Structure) {
        let pt = json!([st.pos.x(), st.pos.y()]);
        if st.structure_type() == overtick_types::StructureType::KeeperLair {
            self.lairs.push(pt);
            return;
        }
        if let Some(uid) = st.owner {
            if !matches!(
                st.data,
                StructureData::Rampart { is_public: true, .. }
                    | StructureData::ConstructedWall { newbie_wall: true, .. }
            ) {
                self.by_user.entry(format_user_id(uid)).or_default().push(pt);
            }
            return;
        }
        match st.structure_type() {
            overtick_types::StructureType::ConstructedWall => self.walls.push(pt),
            overtick_types::StructureType::Road => self.roads.push(pt),
            overtick_types::StructureType::PowerBank => self.pbs.push(pt),
            overtick_types::StructureType::Portal => self.portals.push(pt),
            overtick_types::StructureType::Controller => self.ctrls.push(pt),
            _ => {}
        }
    }
}

/// Builds official Screeps `roomMap2` minimap overlay coordinates for a room.
#[must_use]
pub fn serialize_room_map2(room: &RoomState) -> Value {
    let mut b = RoomMap2Buckets::default();
    for st in &room.structures {
        b.push_structure(st);
    }
    for c in &room.creeps {
        b.by_user.entry(format_user_id(c.owner)).or_default().push(json!([c.pos.x(), c.pos.y()]));
    }
    for pc in &room.power_creeps {
        b.by_user
            .entry(format_user_id(pc.owner))
            .or_default()
            .push(json!([pc.pos.x(), pc.pos.y()]));
    }
    for res in &room.resources {
        if res.resource_type == ResourceType::Power {
            b.pbs.push(json!([res.pos.x(), res.pos.y()]));
        }
    }
    let sources: Vec<Value> = room.sources.iter().map(|s| json!([s.pos.x(), s.pos.y()])).collect();
    let minerals: Vec<Value> = room
        .minerals
        .iter()
        .map(|m| json!([m.pos.x(), m.pos.y()]))
        .chain(room.deposits.iter().map(|d| json!([d.pos.x(), d.pos.y()])))
        .collect();

    let mut map = Map::new();
    map.insert("w".to_owned(), Value::from(b.walls));
    map.insert("r".to_owned(), Value::from(b.roads));
    map.insert("pb".to_owned(), Value::from(b.pbs));
    map.insert("p".to_owned(), Value::from(b.portals));
    map.insert("s".to_owned(), Value::from(sources));
    map.insert("c".to_owned(), Value::from(b.ctrls));
    map.insert("m".to_owned(), Value::from(minerals));
    map.insert("k".to_owned(), Value::from(b.lairs));
    for (uid, pts) in b.by_user {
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

#[must_use]
pub fn parse_user_id(id: &str) -> Option<UserId> {
    match id {
        "2" => Some(UserId::INVADER),
        "3" => Some(UserId::SOURCE_KEEPER),
        other => other.strip_prefix('u').and_then(|s| s.parse::<u64>().ok()).map(UserId),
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

    #[test]
    fn recursive_store_diff_renderer_fields_users_flags_and_second_subscriber() {
        use overtick_engine::World;
        use overtick_types::{
            Color, ConstructionSite, ControllerSign, Effect, EffectId, Flag, Reservation,
            ResourceType, Ruin, Say, Store, Structure, StructureData, StructureType, Tombstone,
        };

        let rname: RoomName = "W0N0".parse().unwrap();
        let mut world = World::new(50);
        world.register_user(UserId(1), "alice");

        let mut room = RoomState::empty(rname, Terrain::plain());
        room.power_enabled = true;

        let cid = ObjId::from_u64(10);
        let mut creep = Creep::new(
            cid,
            "hauler",
            UserId(1),
            Pos::new(10, 10).unwrap(),
            &[BodyPartType::Carry, BodyPartType::Move],
        );
        creep.store.add(ResourceType::Energy, 20);
        creep.store.add(ResourceType::Hydrogen, 5);
        creep.say = Some(Say { message: "hi".into(), is_public: true });
        room.creeps.push(creep);

        let sp_id = ObjId::from_u64(11);
        room.structures.push(Structure {
            id: sp_id,
            pos: Pos::new(12, 12).unwrap(),
            owner: Some(UserId(1)),
            hits: 5000,
            hits_max: 5000,
            store: Store::with_resource_capacity(ResourceType::Energy, 300),
            off: false,
            data: StructureData::Spawn { name: "S1".into(), spawning: None },
        });
        let ctrl_id = ObjId::from_u64(12);
        room.structures.push(Structure {
            id: ctrl_id,
            pos: Pos::new(14, 14).unwrap(),
            owner: Some(UserId(1)),
            hits: 0,
            hits_max: 0,
            store: Store::default(),
            off: false,
            data: StructureData::Controller {
                level: 3,
                progress: 100,
                downgrade_time: Some(5000),
                safe_mode: None,
                safe_mode_available: 2,
                safe_mode_cooldown: Some(200),
                upgrade_blocked: Some(150),
                reservation: Some(Reservation { user: UserId(1), end_time: 1000 }),
                sign: Some(ControllerSign {
                    user: UserId(1),
                    text: "home".into(),
                    time: 10,
                    datetime_ms: 10_000,
                }),
            },
        });
        let pb_id = ObjId::from_u64(13);
        let mut pb_store = Store::with_general_capacity(10_000);
        pb_store.add(ResourceType::Power, 3000);
        room.structures.push(Structure {
            id: pb_id,
            pos: Pos::new(16, 16).unwrap(),
            owner: None,
            hits: 2_000_000,
            hits_max: 2_000_000,
            store: pb_store,
            off: false,
            data: StructureData::PowerBank { decay_time: 5050 },
        });
        let portal_id = ObjId::from_u64(14);
        room.structures.push(Structure {
            id: portal_id,
            pos: Pos::new(17, 17).unwrap(),
            owner: None,
            hits: 0,
            hits_max: 0,
            store: Store::default(),
            off: false,
            data: StructureData::Portal {
                destination_room: "E0N0".parse().unwrap(),
                destination_pos: Pos::new(25, 25).unwrap(),
                decay_time: Some(9000),
                unstable_time: None,
            },
        });
        let tomb_id = ObjId::from_u64(15);
        room.tombstones.push(Tombstone {
            id: tomb_id,
            pos: Pos::new(18, 18).unwrap(),
            creep_id: ObjId::from_u64(99),
            creep_name: "fallen".into(),
            creep_owner: UserId(1),
            creep_body: vec![BodyPartType::Move],
            creep_ticks_to_live: 42,
            creep_saying: Some("oof".into()),
            power_creep: None,
            death_time: 49,
            decay_time: 54,
            store: Store::default(),
        });
        let ruin_id = ObjId::from_u64(16);
        room.ruins.push(Ruin {
            id: ruin_id,
            pos: Pos::new(19, 19).unwrap(),
            structure_id: ObjId::from_u64(98),
            structure_type: StructureType::Extension,
            structure_owner: Some(UserId(1)),
            structure_hits_max: 1000,
            destroy_time: 48,
            decay_time: 548,
            store: Store::default(),
        });
        let site_id = ObjId::from_u64(17);
        room.sites.push(ConstructionSite {
            id: site_id,
            pos: Pos::new(20, 20).unwrap(),
            owner: UserId(1),
            structure_type: StructureType::Spawn,
            progress: 10,
            progress_total: 15_000,
            name: Some("S2".into()),
        });
        room.effects.entry(sp_id).or_default().push(Effect {
            id: EffectId(2),
            level: 1,
            end_time: 1050,
        });
        world.insert_room(room);
        world.flags.insert(
            (UserId(1), "Rally".into()),
            Flag {
                name: "Rally".into(),
                owner: UserId(1),
                room: rname,
                pos: Pos::new(5, 6).unwrap(),
                color: Color::Red,
                secondary_color: Color::Yellow,
            },
        );

        let mut tracker = RoomDiffTracker::default();
        let snap = tracker.snapshot_for_world(&world, rname).unwrap();
        assert_eq!(snap["users"]["u1"]["username"], "alice");
        assert_eq!(snap["flags"], "Rally~1~6~5~6");
        assert_eq!(
            snap["objects"][sp_id.to_string().as_str()]["storeCapacityResource"]["energy"],
            300
        );
        assert_eq!(snap["objects"][sp_id.to_string().as_str()]["effects"][0]["effect"], 2);
        assert_eq!(snap["objects"][ctrl_id.to_string().as_str()]["isPowerEnabled"], true);
        assert_eq!(snap["objects"][ctrl_id.to_string().as_str()]["safeModeAvailable"], 2);
        assert_eq!(snap["objects"][ctrl_id.to_string().as_str()]["sign"]["text"], "home");
        assert_eq!(snap["objects"][pb_id.to_string().as_str()]["power"], 3000);
        assert_eq!(snap["objects"][pb_id.to_string().as_str()]["decayTime"], 5050);
        assert_eq!(snap["objects"][portal_id.to_string().as_str()]["destination"]["room"], "E0N0");
        assert_eq!(snap["objects"][tomb_id.to_string().as_str()]["creepName"], "fallen");
        assert_eq!(snap["objects"][ruin_id.to_string().as_str()]["structure"]["type"], "extension");
        assert_eq!(snap["objects"][site_id.to_string().as_str()]["name"], "S2");
        assert_eq!(snap["objects"][cid.to_string().as_str()]["actionLog"]["say"]["message"], "hi");

        // Second subscriber joins mid-tick after room mutates: baseline must NOT be overwritten
        world.rooms.get_mut(&rname).unwrap().creeps[0].store.remove(ResourceType::Hydrogen, 5);
        world.time = 51;
        let _snap2 = tracker.snapshot_for_world(&world, rname).unwrap();

        // Recursive diff must emit `store: { H: null }` (leaving `energy` untouched)!
        let delta = tracker.diff_and_advance_world(&world, rname).unwrap();
        let store_patch = delta["objects"][cid.to_string().as_str()]["store"].as_object().unwrap();
        assert_eq!(store_patch.len(), 1);
        assert!(store_patch.get("H").is_some_and(simd_json::OwnedValue::is_null));

        // Reciprocal actionLog (`attacked` / `healed`) + visual streaming
        let attacker_id = ObjId::from_u64(50);
        world.rooms.get_mut(&rname).unwrap().creeps.push(Creep::new(
            attacker_id,
            "atk",
            UserId(2),
            Pos::new(11, 10).unwrap(),
            &[BodyPartType::Attack],
        ));
        world.rooms.get_mut(&rname).unwrap().events.push(overtick_types::RoomEvent {
            object_id: attacker_id,
            kind: overtick_types::EventKind::Attack {
                target_id: cid,
                damage: 30,
                attack_type: overtick_types::AttackType::Melee,
            },
        });
        world.time = 52;
        let vis_delta = tracker
            .diff_and_advance_world_with_visual(&world, rname, r#"{"t":"c","x":10,"y":10}"#)
            .unwrap();
        assert_eq!(
            vis_delta["objects"][cid.to_string().as_str()]["actionLog"]["attacked"]["x"],
            11
        );
        assert_eq!(vis_delta["visual"], r#"{"t":"c","x":10,"y":10}"#);
    }

    #[test]
    fn diff_matches_official_engine_utils_get_diff() {
        use std::{
            io::Write,
            path::Path,
            process::{Command, Stdio},
        };

        use overtick_types::{ResourceType, Store, Structure, StructureData};
        use simd_json::{OwnedValue as Value, json};

        use super::{compute_object_diff, serialize_room_objects};

        let rname: RoomName = "W0N0".parse().unwrap();
        let mut room = RoomState::empty(rname, Terrain::plain());
        let cid = ObjId::from_u64(1);
        let mut c1 = Creep::new(
            cid,
            "c1",
            UserId(1),
            Pos::new(10, 10).unwrap(),
            &[BodyPartType::Carry, BodyPartType::Move],
        );
        c1.store.add(ResourceType::Energy, 25);
        c1.store.add(ResourceType::Hydrogen, 10);
        room.creeps.push(c1);
        let doomed_id = ObjId::from_u64(2);
        room.creeps.push(Creep::new(
            doomed_id,
            "doomed",
            UserId(1),
            Pos::new(12, 12).unwrap(),
            &[BodyPartType::Move],
        ));
        let prev = serialize_room_objects(&room);

        // Mutate room: move c1, drop H from store, remove doomed, add new container
        room.creeps[0].pos = Pos::new(11, 10).unwrap();
        room.creeps[0].store.remove(ResourceType::Hydrogen, 10);
        room.creeps[0].store.add(ResourceType::Energy, 5);
        room.creeps.retain(|c| c.id != doomed_id);
        room.structures.push(Structure {
            id: ObjId::from_u64(3),
            pos: Pos::new(15, 15).unwrap(),
            owner: None,
            hits: 250_000,
            hits_max: 250_000,
            store: Store::with_general_capacity(2000),
            off: false,
            data: StructureData::Container { next_decay_time: 5000 },
        });
        let next = serialize_room_objects(&room);

        let rust_diff = Value::from(compute_object_diff(&prev, &next));

        let probe = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("oracle/api_diff_probe.cjs");
        let req = json!({
            "mode": "get_diff",
            "prev": prev.values().cloned().collect::<Vec<_>>(),
            "next": next.values().cloned().collect::<Vec<_>>(),
        })
        .encode();
        let mut child = Command::new("node")
            .arg(probe)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("spawn node oracle probe");
        child.stdin.take().unwrap().write_all(req.as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "oracle stderr: {}", String::from_utf8_lossy(&out.stderr));
        let mut stdout = out.stdout;
        let oracle_diff = simd_json::to_owned_value(&mut stdout).unwrap();
        assert_eq!(
            rust_diff, oracle_diff,
            "compute_object_diff diverged from official utils.getDiff"
        );
    }

    #[test]
    fn audit_two_level_diff_tower_action_log_hybrid_lab_and_schema() {
        use overtick_types::{
            AttackType, EventKind, HealType, ResourceType, RoomEvent, Store, Structure,
            StructureData,
        };

        use super::{
            compute_object_diff, default_user_badge, serialize_room_map2, serialize_room_objects,
        };

        let rname: RoomName = "W0N0".parse().unwrap();
        let mut room = RoomState::empty(rname, Terrain::plain());
        let tower_id = ObjId::from_u64(1);
        let lab_id = ObjId::from_u64(2);
        let lair_id = ObjId::from_u64(3);
        let target_a = ObjId::from_u64(4);
        let target_b = ObjId::from_u64(5);

        room.structures.push(Structure {
            id: tower_id,
            pos: Pos::new(20, 20).unwrap(),
            owner: Some(UserId(1)),
            hits: 3000,
            hits_max: 3000,
            store: Store::with_resource_capacity(ResourceType::Energy, 1000),
            off: false,
            data: StructureData::Tower,
        });
        room.structures.push(Structure {
            id: lab_id,
            pos: Pos::new(21, 20).unwrap(),
            owner: Some(UserId(1)),
            hits: 5000,
            hits_max: 5000,
            store: Store::for_empty_lab(),
            off: false,
            data: StructureData::Lab { cooldown_time: 0 },
        });
        room.structures.push(Structure {
            id: lair_id,
            pos: Pos::new(22, 20).unwrap(),
            owner: None,
            hits: 0,
            hits_max: 0,
            store: Store::default(),
            off: false,
            data: StructureData::KeeperLair { next_spawn_time: Some(50) },
        });
        room.creeps.push(Creep::new(
            target_a,
            "a",
            UserId(2),
            Pos::new(25, 20).unwrap(),
            &[BodyPartType::Move],
        ));
        room.creeps.push(Creep::new(
            target_b,
            "b",
            UserId(2),
            Pos::new(26, 20).unwrap(),
            &[BodyPartType::Move],
        ));
        room.events.push(RoomEvent {
            object_id: tower_id,
            kind: EventKind::Attack {
                target_id: target_a,
                damage: 600,
                attack_type: AttackType::Ranged,
            },
        });
        room.events.push(RoomEvent {
            object_id: tower_id,
            kind: EventKind::Heal { target_id: target_a, amount: 400, heal_type: HealType::Ranged },
        });

        let prev = serialize_room_objects(&room);
        let t_obj = &prev[&tower_id.to_string()];
        // H18: Tower uses `attack` & `heal` (not `rangedAttack` / `rangedHeal`)
        assert_eq!(t_obj["actionLog"]["attack"]["x"], 25);
        assert_eq!(t_obj["actionLog"]["attack"]["y"], 20);
        assert_eq!(t_obj["actionLog"]["heal"]["x"], 25);
        assert!(t_obj["actionLog"].get("rangedAttack").is_none());

        // H19: Empty lab hybrid store exposes both storeCapacity=5000 and storeCapacityResource.energy=2000
        let l_obj = &prev[&lab_id.to_string()];
        assert_eq!(l_obj["storeCapacity"], 5000);
        assert_eq!(l_obj["storeCapacityResource"]["energy"], 2000);

        // M31: KeeperLair omits hits/hitsMax/off, and H23: routes to roomMap2["k"]
        let k_obj = &prev[&lair_id.to_string()];
        assert!(k_obj.get("hits").is_none() && k_obj.get("off").is_none());
        let map2 = serialize_room_map2(&room);
        assert_eq!(map2["k"].as_array().map(Vec::len), Some(1));

        // M28: 2-level diff replaces `actionLog.attack` atomically (both x AND y) when only x changes
        room.events[0] = RoomEvent {
            object_id: tower_id,
            kind: EventKind::Attack {
                target_id: target_b,
                damage: 600,
                attack_type: AttackType::Ranged,
            },
        };
        let next = serialize_room_objects(&room);
        let diff = compute_object_diff(&prev, &next);
        let atk_patch = &diff[&tower_id.to_string()]["actionLog"]["attack"];
        assert_eq!(atk_patch["x"], 26);
        assert_eq!(atk_patch["y"], 20, "depth-2 actionLog.attack must be replaced atomically");

        // Badge HSL->RGB produces non-dark color
        let badge = default_user_badge(UserId(1));
        assert_ne!(badge["color1"].as_str(), Some("#000035"));
    }
}
