//! Compares the `actionLog` entries `RoomState::actions` carries; shared by the oracle harnesses.

use std::collections::{BTreeMap, BTreeSet};

use overtick_engine::RoomState;
use overtick_types::{EventKind, ObjId};
use simd_json::{OwnedValue as Value, prelude::*};

pub(crate) type ActionLogs = Vec<(String, String, String)>;

/// Both sides' entries, ids passed through `id` (to mask ones each side creates differently).
/// A `healed` that a heal event may also write, and an `attack` of anything but a power creep,
/// come from events instead.
pub(crate) fn logged_actions(
    room: &RoomState,
    official: &Value,
    id: impl Fn(String) -> String,
    canonical: fn(&Value) -> String,
) -> (ActionLogs, ActionLogs) {
    let healed_by_event: BTreeSet<String> = room
        .events
        .iter()
        .filter_map(|e| match e.kind {
            EventKind::Heal { target_id, .. } => Some(id(target_id.to_string())),
            _ => None,
        })
        .collect();
    let compared = |id: &str, ty: &str, key: &str| match key {
        "runReaction" | "reverseReaction" | "produce" | "spawned" => true,
        "attack" => ty == "powerCreep",
        "healed" => !healed_by_event.contains(id),
        _ => false,
    };
    let alive = |id| {
        room.creep(id).is_some() || room.power_creep(id).is_some() || room.structure(id).is_some()
    };
    // Later writes to one key win.
    let mut last: BTreeMap<(ObjId, &str), Value> = BTreeMap::new();
    for a in room.actions.iter().filter(|a| alive(a.object_id)) {
        let (key, value) = overtick_engine::action_log_entry(&a.kind);
        let _ = last.insert((a.object_id, key), value);
    }
    let mut rust = ActionLogs::new();
    for ((oid, key), value) in last {
        let oid_str = id(oid.to_string());
        let ty = if room.power_creep(oid).is_some() { "powerCreep" } else { "" };
        if compared(&oid_str, ty, key) {
            rust.push((oid_str, key.to_owned(), canonical(&value)));
        }
    }
    let mut theirs = ActionLogs::new();
    for (oid, o) in official.as_object().into_iter().flatten() {
        let oid = id(oid.to_string());
        let ty = o.get_str("type").unwrap_or_default();
        for (key, value) in o.get("log").and_then(Value::as_object).into_iter().flatten() {
            if compared(&oid, ty, key) {
                theirs.push((oid.clone(), key.to_string(), canonical(value)));
            }
        }
    }
    rust.sort();
    theirs.sort();
    (rust, theirs)
}
