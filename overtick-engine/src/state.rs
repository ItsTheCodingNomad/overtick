use std::collections::{BTreeMap, BTreeSet};

use overtick_types::{
    ConstructionSite, Creep, Deposit, DroppedResource, Effect, ErrorCode, Intent, Mineral, Nuke,
    ObjId, Pos, ResourceType, RoomEvent, RoomName, Ruin, Source, Structure, StructureData,
    StructureType, Terrain, Tombstone, UserId,
};
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use smol_str::SmolStr;

use crate::meter::{NoopMod, RuleMod};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomState {
    pub name: RoomName,
    pub terrain: Terrain,
    pub creeps: Vec<Creep>,
    pub structures: Vec<Structure>,
    pub sources: Vec<Source>,
    pub minerals: Vec<Mineral>,
    pub deposits: Vec<Deposit>,
    pub resources: Vec<DroppedResource>,
    pub tombstones: Vec<Tombstone>,
    pub ruins: Vec<Ruin>,
    pub sites: Vec<ConstructionSite>,
    pub nukes: Vec<Nuke>,
    /// Zero-cost side-table for Power Creep / Stronghold effects.
    pub effects: FxHashMap<ObjId, SmallVec<[Effect; 2]>>,
    pub events: Vec<RoomEvent>,
}

impl RoomState {
    #[must_use]
    pub fn empty(name: RoomName, terrain: Terrain) -> Self {
        Self {
            name,
            terrain,
            creeps: Vec::new(),
            structures: Vec::new(),
            sources: Vec::new(),
            minerals: Vec::new(),
            deposits: Vec::new(),
            resources: Vec::new(),
            tombstones: Vec::new(),
            ruins: Vec::new(),
            sites: Vec::new(),
            nukes: Vec::new(),
            effects: FxHashMap::default(),
            events: Vec::new(),
        }
    }

    #[must_use]
    pub fn creep(&self, id: ObjId) -> Option<&Creep> {
        self.creeps.iter().find(|c| c.id == id)
    }

    pub fn creep_mut(&mut self, id: ObjId) -> Option<&mut Creep> {
        self.creeps.iter_mut().find(|c| c.id == id)
    }

    #[must_use]
    pub fn structure(&self, id: ObjId) -> Option<&Structure> {
        self.structures.iter().find(|s| s.id == id)
    }

    pub fn structure_mut(&mut self, id: ObjId) -> Option<&mut Structure> {
        self.structures.iter_mut().find(|s| s.id == id)
    }

    #[must_use]
    pub fn source(&self, id: ObjId) -> Option<&Source> {
        self.sources.iter().find(|s| s.id == id)
    }

    #[must_use]
    pub fn site(&self, id: ObjId) -> Option<&ConstructionSite> {
        self.sites.iter().find(|s| s.id == id)
    }

    #[must_use]
    pub fn dropped_resource(&self, id: ObjId) -> Option<&DroppedResource> {
        self.resources.iter().find(|r| r.id == id)
    }

    #[must_use]
    pub fn tombstone(&self, id: ObjId) -> Option<&Tombstone> {
        self.tombstones.iter().find(|t| t.id == id)
    }

    #[must_use]
    pub fn ruin(&self, id: ObjId) -> Option<&Ruin> {
        self.ruins.iter().find(|r| r.id == id)
    }

    #[must_use]
    pub fn has_hostile_closed_rampart(&self, pos: Pos, user: UserId) -> bool {
        self.structures.iter().any(|s| {
            s.pos == pos
                && s.owner != Some(user)
                && matches!(s.data, StructureData::Rampart { is_public: false, .. })
        })
    }

    #[must_use]
    pub fn is_build_tile_blocked(
        &self,
        pos: Pos,
        structure_type: StructureType,
        builder: UserId,
        time: u32,
    ) -> bool {
        if !structure_type.is_obstacle() {
            return false;
        }
        let has_obstacle_struct =
            self.structures.iter().any(|s| s.pos == pos && s.structure_type().is_obstacle());
        if has_obstacle_struct {
            return true;
        }
        let my_safe_mode = self.safe_mode_owner(time) == Some(builder);
        self.creeps.iter().any(|c| c.pos == pos && (!my_safe_mode || c.owner == builder))
    }

    #[must_use]
    pub fn controller(&self) -> Option<&Structure> {
        self.structures.iter().find(|s| s.structure_type() == StructureType::Controller)
    }

    #[must_use]
    pub fn safe_mode_owner(&self, time: u32) -> Option<UserId> {
        let ctrl = self.controller()?;
        match ctrl.data {
            StructureData::Controller { safe_mode: Some(end), .. } if end > time => ctrl.owner,
            _ => None,
        }
    }

    #[must_use]
    pub fn energy_available(&self, user: UserId) -> u32 {
        self.structures
            .iter()
            .filter(|s| {
                !s.off
                    && s.owner == Some(user)
                    && matches!(s.structure_type(), StructureType::Spawn | StructureType::Extension)
            })
            .map(|s| s.store.amount(ResourceType::Energy))
            .sum()
    }

    #[must_use]
    pub fn rampart_at(&self, pos: Pos) -> Option<&Structure> {
        self.structures
            .iter()
            .find(|s| s.pos == pos && s.structure_type() == StructureType::Rampart)
    }

    #[must_use]
    pub fn has_road_at(&self, pos: Pos) -> bool {
        self.structures.iter().any(|s| s.pos == pos && s.structure_type() == StructureType::Road)
    }

    /// Official `utils.checkStructureAgainstController`: checks RCL cap and
    /// distance-to-controller ordering for owned structures.
    #[must_use]
    pub fn is_structure_active(&self, structure: &Structure) -> bool {
        let Some(owner) = structure.owner else {
            return true;
        };
        let Some(ctrl) = self.controller() else {
            return false;
        };
        let StructureData::Controller { level, .. } = ctrl.data else {
            return false;
        };
        if level < 1 || ctrl.owner != Some(owner) {
            return false;
        }
        let stype = structure.structure_type();
        let allowed = overtick_types::constants::controller_structures(stype, level);
        if allowed == 0 {
            return false;
        }
        let dist = structure.pos.range_to(ctrl.pos);
        let closer = self
            .structures
            .iter()
            .filter(|s| {
                s.id != structure.id
                    && s.structure_type() == stype
                    && s.owner == Some(owner)
                    && s.pos.range_to(ctrl.pos) < dist
            })
            .count();
        closer < usize::from(allowed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreepExit {
    pub creep: Creep,
    pub dest_room: RoomName,
    pub dest_pos: Pos,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalTransfer {
    pub sender_room: RoomName,
    pub sender_id: ObjId,
    pub target_room: RoomName,
    pub resource: ResourceType,
    pub amount: u32,
    pub energy_cost: u32,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Outbox {
    pub exits: Vec<CreepExit>,
    pub terminal_sends: Vec<TerminalTransfer>,
    pub observed_rooms: Vec<(UserId, RoomName)>,
    pub gcl_gains: Vec<(UserId, u64)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserState {
    pub id: UserId,
    pub username: SmolStr,
    pub gcl: u64,
}

/// Per-room deterministic ID allocator derived from `(room, time, seq)` so
/// parallel room processing never shares mutable state and stays bit-exact.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RoomIdGen {
    prefix: u128,
    seq: u32,
}

impl RoomIdGen {
    pub(crate) fn new(room: RoomName, time: u32) -> Self {
        let wx = u128::from(room.wx.cast_unsigned());
        let wy = u128::from(room.wy.cast_unsigned());
        let prefix = (wx << 80) | (wy << 64) | (u128::from(time) << 32);
        Self { prefix, seq: 1 }
    }

    pub(crate) fn alloc(&mut self) -> ObjId {
        let id = ObjId::from_u128(self.prefix | u128::from(self.seq));
        self.seq = self.seq.wrapping_add(1);
        id
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TickReport {
    pub codes: BTreeMap<RoomName, Vec<ErrorCode>>,
}

#[derive(Debug, Default, Clone)]
pub struct World {
    pub time: u32,
    pub rooms: BTreeMap<RoomName, RoomState>,
    pub active_rooms: BTreeSet<RoomName>,
    pub users: BTreeMap<UserId, UserState>,
    /// Rooms granted observer vision for the current tick (reset each tick).
    pub observed_rooms: BTreeMap<UserId, BTreeSet<RoomName>>,
}

impl World {
    #[must_use]
    pub fn new(time: u32) -> Self {
        Self {
            time,
            rooms: BTreeMap::new(),
            active_rooms: BTreeSet::new(),
            users: BTreeMap::new(),
            observed_rooms: BTreeMap::new(),
        }
    }

    pub fn register_user(&mut self, id: UserId, username: impl Into<SmolStr>) {
        self.users.insert(id, UserState { id, username: username.into(), gcl: 0 });
    }

    pub fn insert_room(&mut self, room: RoomState) {
        let name = room.name;
        self.rooms.insert(name, room);
        self.active_rooms.insert(name);
    }

    /// Official Screeps vision rule: a user sees any room containing their creep,
    /// their owned structure, or a room observed by their Observer on the previous tick.
    #[must_use]
    pub fn has_vision(&self, user: UserId, room_name: RoomName) -> bool {
        if self.observed_rooms.get(&user).is_some_and(|set| set.contains(&room_name)) {
            return true;
        }
        let Some(room) = self.rooms.get(&room_name) else {
            return false;
        };
        room.creeps.iter().any(|c| c.owner == user)
            || room.structures.iter().any(|s| s.owner == Some(user))
    }

    pub fn step(&mut self, intents: &BTreeMap<RoomName, Vec<(UserId, Intent)>>) -> TickReport {
        self.step_with_mod(intents, &NoopMod)
    }

    pub fn step_with_mod(
        &mut self,
        intents: &BTreeMap<RoomName, Vec<(UserId, Intent)>>,
        rule_mod: &dyn RuleMod,
    ) -> TickReport {
        crate::processor::step_world(self, intents, rule_mod)
    }
}
