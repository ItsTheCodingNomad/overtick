use overtick_types::{
    ObjId, Pos, ROOM_SIZE, RoomName, Store, Structure, StructureData, StructureType,
    TerminalNetwork, TileTerrain,
    constants::{
        TERMINAL_NODE_BLOCKER_CLEARANCE, TERMINAL_NODE_HITS, TERMINAL_NODE_REPAIR_PER_TICK,
    },
};

use crate::state::{RoomIdGen, RoomState, World};

/// Official `@screeps/common/lib/terminal-nodes.js` placement predicate:
/// interior natural wall tile (`1..=48`) with an adjacent non-wall tile and
/// Chebyshev clearance `>= 3` from all natural/room blockers.
#[must_use]
pub fn is_valid_terminal_node_pos(room: &RoomState, pos: Pos, blockers: &[Pos]) -> bool {
    let (x, y) = (pos.x(), pos.y());
    if x == 0 || y == 0 || x >= ROOM_SIZE - 1 || y >= ROOM_SIZE - 1 {
        return false;
    }
    if room.terrain.get(pos) != TileTerrain::Wall {
        return false;
    }
    if !has_open_neighbor(room, x, y) {
        return false;
    }
    !blockers.iter().any(|&b| pos.range_to(b) < TERMINAL_NODE_BLOCKER_CLEARANCE)
}

fn has_open_neighbor(room: &RoomState, x: u8, y: u8) -> bool {
    for dy in -1_i8..=1 {
        for dx in -1_i8..=1 {
            if dx == 0 && dy == 0 {
                continue;
            }
            let nx = (i16::from(x) + i16::from(dx)) as u8;
            let ny = (i16::from(y) + i16::from(dy)) as u8;
            if let Some(p) = Pos::new(nx, ny)
                && room.terrain.get(p) != TileTerrain::Wall
            {
                return true;
            }
        }
    }
    false
}

#[must_use]
pub fn collect_terminal_node_blockers(room: &RoomState) -> Vec<Pos> {
    let mut blockers = Vec::new();
    for s in &room.structures {
        if matches!(
            s.structure_type(),
            StructureType::Portal
                | StructureType::PowerBank
                | StructureType::Controller
                | StructureType::KeeperLair
        ) {
            blockers.push(s.pos);
        }
    }
    blockers.extend(room.sources.iter().map(|s| s.pos));
    blockers.extend(room.minerals.iter().map(|m| m.pos));
    blockers.extend(room.deposits.iter().map(|d| d.pos));
    blockers
}

/// Deterministically selects a valid `TerminalNode` placement tile if one exists.
#[must_use]
pub fn find_terminal_node_position(room: &RoomState, time: u32) -> Option<Pos> {
    let blockers = collect_terminal_node_blockers(room);
    let mut candidates = Vec::new();
    for y in 1..(ROOM_SIZE - 1) {
        for x in 1..(ROOM_SIZE - 1) {
            if let Some(pos) = Pos::new(x, y)
                && is_valid_terminal_node_pos(room, pos, &blockers)
            {
                candidates.push(pos);
            }
        }
    }
    if candidates.is_empty() {
        return None;
    }
    let idx = deterministic_index(room.name, time, candidates.len());
    Some(candidates[idx])
}

fn deterministic_index(room: RoomName, time: u32, len: usize) -> usize {
    let mut x = (u64::from(room.wx.cast_unsigned()) << 48)
        | (u64::from(room.wy.cast_unsigned()) << 32)
        | u64::from(time);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    (x as usize) % len
}

/// Official `terminal-nodes/respawn.js`: queues a fresh inactive node via `pending`
/// if the room currently has neither a `TerminalNode` nor a `TerminalNode` ruin.
pub(crate) fn maybe_respawn_terminal_node(
    room: &RoomState,
    id_gen: &mut RoomIdGen,
    pending: &mut Vec<Structure>,
    time: u32,
) -> bool {
    let has_node =
        room.structures.iter().any(|s| s.structure_type() == StructureType::TerminalNode);
    let has_ruin = room.ruins.iter().any(|r| r.structure_type == StructureType::TerminalNode);
    if has_node || has_ruin {
        return false;
    }
    let Some(pos) = find_terminal_node_position(room, time) else {
        return false;
    };
    pending.push(Structure {
        id: id_gen.alloc(),
        pos,
        owner: None,
        hits: TERMINAL_NODE_REPAIR_PER_TICK,
        hits_max: TERMINAL_NODE_HITS,
        store: Store::default(),
        off: false,
        data: StructureData::TerminalNode { active: false },
    });
    true
}

/// Official `terminal-nodes/tick.js`: repairs surviving pre-tick nodes by
/// `TERMINAL_NODE_REPAIR_PER_TICK` after nuke impacts and activates them at full hits.
pub(crate) fn tick_terminal_nodes(room: &mut RoomState, pre_tick_node_ids: &[ObjId]) -> bool {
    let mut keep_active = false;
    for &id in pre_tick_node_ids {
        let Some(node) = room.structure_mut(id) else {
            keep_active = true;
            continue;
        };
        let StructureData::TerminalNode { ref mut active } = node.data else {
            continue;
        };
        if node.hits >= TERMINAL_NODE_HITS && *active {
            continue;
        }
        node.hits = node.hits.saturating_add(TERMINAL_NODE_REPAIR_PER_TICK).min(TERMINAL_NODE_HITS);
        *active = *active || node.hits == TERMINAL_NODE_HITS;
        if node.hits < TERMINAL_NODE_HITS {
            keep_active = true;
        }
    }
    keep_active
}

pub(crate) fn room_has_active_terminal_node(room: &RoomState) -> bool {
    room.structures
        .iter()
        .any(|s| s.hits > 0 && matches!(s.data, StructureData::TerminalNode { active: true }))
}

pub(crate) fn room_has_any_terminal_node_state(room: &RoomState) -> bool {
    room.structures.iter().any(|s| s.structure_type() == StructureType::TerminalNode)
        || room.ruins.iter().any(|r| r.structure_type == StructureType::TerminalNode)
}

/// Recomputes `world.terminal_network` from all rooms' active `TerminalNode`s when
/// terminal-node enforcement is enabled (or any room holds terminal-node state).
pub fn rebuild_terminal_network(world: &mut World) {
    let any_node = world.terminal_nodes_enabled
        || world.rooms.values().any(|r| room_has_any_terminal_node_state(r));
    if !any_node {
        world.terminal_network = None;
        return;
    }
    let active_rooms: Vec<RoomName> = world
        .rooms
        .iter()
        .filter(|(_, r)| room_has_active_terminal_node(r))
        .map(|(&name, _)| name)
        .collect();
    world.terminal_network =
        Some(TerminalNetwork::build(world.rooms.keys().copied(), active_rooms));
}
