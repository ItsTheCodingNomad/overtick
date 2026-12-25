use std::{
    borrow::Borrow,
    collections::BTreeMap,
    ops::{Deref, DerefMut},
};

use overtick_types::{KEEPER_REUSE_PATH, ObjId, Pos, ResourceType, RoomState};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use smallvec::SmallVec;

/// A room as the engine keeps it: the [`RoomState`] a bot may see, and what no bot may.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Room {
    pub state: RoomState,
    pub actions: Vec<LoggedAction>,
    /// Official NPC creep `memory_move`, keyed by creep.
    pub npc_move: BTreeMap<ObjId, NpcMoveMemory>,
}

impl Room {
    pub fn log_action(&mut self, object_id: ObjId, kind: LoggedActionKind) {
        let after_events = self.state.events.len();
        self.actions.push(LoggedAction { object_id, after_events, kind });
    }
}

impl From<RoomState> for Room {
    fn from(state: RoomState) -> Self {
        Self { state, actions: Vec::new(), npc_move: BTreeMap::new() }
    }
}

impl Deref for Room {
    type Target = RoomState;

    fn deref(&self) -> &RoomState {
        &self.state
    }
}

impl DerefMut for Room {
    fn deref_mut(&mut self) -> &mut RoomState {
        &mut self.state
    }
}

impl Borrow<RoomState> for Room {
    fn borrow(&self) -> &RoomState {
        &self.state
    }
}

/// The field order of saves from when `RoomState` held all of it, so those still load.
impl Serialize for Room {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let Self { state, actions, npc_move } = self;
        (state, actions, npc_move, &state.unknown_obstacles).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Room {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let (mut state, actions, npc_move, unknown_obstacles): (RoomState, _, _, _) =
            Deserialize::deserialize(deserializer)?;
        state.unknown_obstacles = unknown_obstacles;
        Ok(Self { state, actions, npc_move })
    }
}

/// Official `actionLog` writes that no `EventKind` carries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoggedAction {
    pub object_id: ObjId,
    /// `events.len()` when logged: later writes to one `actionLog` key win, events included.
    pub after_events: usize,
    pub kind: LoggedActionKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LoggedActionKind {
    RunReaction { lab1: Pos, lab2: Pos },
    ReverseReaction { lab1: Pos, lab2: Pos },
    Produce { pos: Pos, resource: ResourceType },
    Spawned,
    Healed { by: Pos },
    Attack { target: Pos },
}

/// Official NPC `memory_move`: the `fake-runtime.js` `moveTo` path cache.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NpcMoveMemory {
    /// `dest`/`time`/`path`; `walkTo` clears it when it pushes this creep back.
    pub route: Option<NpcRoute>,
    pub last_move: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NpcRoute {
    pub dest: Pos,
    pub time: u32,
    /// Only the head is kept: within `reusePath` ticks a creep advances at most that many tiles.
    pub path: NpcPath,
}

/// A cached path's first `reusePath + 1` tiles.
pub type NpcPath = SmallVec<[Pos; KEEPER_REUSE_PATH as usize + 1]>;
