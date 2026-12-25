use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use smol_str::SmolStr;

use crate::{
    constants::{BodyPartType, ResourceType, StructureType},
    coords::{Direction, Pos, RoomName},
    ids::ObjId,
    power::{PowerCreepAction, PowerId},
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CreepAction {
    Move(Direction),
    MoveToCreep(ObjId),
    Pull(ObjId),
    Harvest(ObjId),
    Attack(ObjId),
    RangedAttack(ObjId),
    RangedMassAttack,
    Heal(ObjId),
    RangedHeal(ObjId),
    Build(ObjId),
    Repair(ObjId),
    Dismantle(ObjId),
    UpgradeController(ObjId),
    ClaimController(ObjId),
    ReserveController(ObjId),
    AttackController(ObjId),
    GenerateSafeMode(ObjId),
    SignController { target: ObjId, text: SmolStr },
    Drop { resource: ResourceType, amount: Option<u32> },
    Pickup(ObjId),
    Transfer { target: ObjId, resource: ResourceType, amount: Option<u32> },
    Withdraw { target: ObjId, resource: ResourceType, amount: Option<u32> },
    Say { message: SmolStr, is_public: bool },
    Suicide,
}

impl CreepAction {
    #[must_use]
    pub const fn target(&self) -> Option<ObjId> {
        match self {
            Self::MoveToCreep(t)
            | Self::Pull(t)
            | Self::Harvest(t)
            | Self::Attack(t)
            | Self::RangedAttack(t)
            | Self::Heal(t)
            | Self::RangedHeal(t)
            | Self::Build(t)
            | Self::Repair(t)
            | Self::Dismantle(t)
            | Self::UpgradeController(t)
            | Self::ClaimController(t)
            | Self::ReserveController(t)
            | Self::AttackController(t)
            | Self::GenerateSafeMode(t)
            | Self::Pickup(t)
            | Self::SignController { target: t, .. }
            | Self::Transfer { target: t, .. }
            | Self::Withdraw { target: t, .. } => Some(*t),
            Self::Move(_)
            | Self::RangedMassAttack
            | Self::Drop { .. }
            | Self::Say { .. }
            | Self::Suicide => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpawnAction {
    SpawnCreep {
        name: SmolStr,
        body: Vec<BodyPartType>,
        /// `None` = omitted (all 8 directions); `Some(empty)` = explicit `[]` (`ERR_INVALID_ARGS`).
        directions: Option<SmallVec<[Direction; 8]>>,
        /// `None` = omitted (all room spawns/extensions); `Some(empty)` = 0 energy.
        energy_structures: Option<Vec<ObjId>>,
    },
    RenewCreep(ObjId),
    RecycleCreep(ObjId),
    CancelSpawning,
    SetDirections(SmallVec<[Direction; 8]>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TowerAction {
    Attack(ObjId),
    Heal(ObjId),
    Repair(ObjId),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LabAction {
    RunReaction {
        lab1: ObjId,
        lab2: ObjId,
    },
    ReverseReaction {
        lab1: ObjId,
        lab2: ObjId,
    },
    /// A negative count leaves that many of the boostable parts unboosted, as official `slice`.
    BoostCreep {
        target: ObjId,
        body_parts_count: Option<i8>,
    },
    UnboostCreep(ObjId),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ControllerAction {
    Unclaim,
    ActivateSafeMode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoomAction {
    CreateConstructionSite { pos: Pos, structure_type: StructureType, name: Option<SmolStr> },
    RemoveConstructionSite(ObjId),
    DestroyStructure(ObjId),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Intent {
    Creep {
        actor: ObjId,
        action: CreepAction,
    },
    Spawn {
        actor: ObjId,
        action: SpawnAction,
    },
    Tower {
        actor: ObjId,
        action: TowerAction,
    },
    Lab {
        actor: ObjId,
        action: LabAction,
    },
    Controller {
        actor: ObjId,
        action: ControllerAction,
    },
    LinkTransfer {
        actor: ObjId,
        target: ObjId,
        amount: Option<u32>,
    },
    TerminalSend {
        actor: ObjId,
        resource: ResourceType,
        amount: u32,
        target_room: RoomName,
        #[serde(default)]
        description: Option<SmolStr>,
    },
    ObserveRoom {
        actor: ObjId,
        target_room: RoomName,
    },
    ProcessPower {
        actor: ObjId,
    },
    LaunchNuke {
        actor: ObjId,
        target_room: RoomName,
        target_pos: Pos,
    },
    FactoryProduce {
        actor: ObjId,
        resource: ResourceType,
    },
    SetPublic {
        actor: ObjId,
        is_public: bool,
    },
    PowerCreep {
        actor: ObjId,
        action: PowerCreepAction,
    },
    Room(RoomAction),
}

impl Intent {
    #[must_use]
    pub const fn is_safe_mode_activation(&self) -> bool {
        matches!(self, Self::Controller { action: ControllerAction::ActivateSafeMode, .. })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum AttackType {
    Melee = 1,
    Ranged = 2,
    RangedMass = 3,
    Dismantle = 4,
    HitBack = 5,
    Nuke = 6,
}

impl AttackType {
    pub const ALL: [Self; 6] =
        [Self::Melee, Self::Ranged, Self::RangedMass, Self::Dismantle, Self::HitBack, Self::Nuke];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum HealType {
    Melee = 1,
    Ranged = 2,
}

impl HealType {
    pub const ALL: [Self; 2] = [Self::Melee, Self::Ranged];
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum EventKind {
    Attack {
        target_id: ObjId,
        damage: u32,
        attack_type: AttackType,
    },
    ObjectDestroyed {
        object_type: DestroyedObjectType,
    },
    AttackController,
    Build {
        target_id: ObjId,
        amount: u32,
        structure_type: StructureType,
        pos: Pos,
        incomplete: bool,
    },
    Harvest {
        target_id: ObjId,
        amount: u32,
    },
    Heal {
        target_id: ObjId,
        amount: u32,
        heal_type: HealType,
    },
    Repair {
        target_id: ObjId,
        amount: u32,
        energy_spent: u32,
    },
    ReserveController {
        amount: u32,
    },
    UpgradeController {
        amount: u32,
        energy_spent: u32,
    },
    Exit {
        room: RoomName,
        pos: Pos,
    },
    Power {
        power: PowerId,
        target_id: Option<ObjId>,
    },
    Transfer {
        target_id: ObjId,
        resource_type: ResourceType,
        amount: u32,
    },
}

impl EventKind {
    /// JS `EVENT_*` names, indexed by `event_id() - 1`.
    pub const SCREEPS_NAMES: [&str; 12] = [
        "EVENT_ATTACK",
        "EVENT_OBJECT_DESTROYED",
        "EVENT_ATTACK_CONTROLLER",
        "EVENT_BUILD",
        "EVENT_HARVEST",
        "EVENT_HEAL",
        "EVENT_REPAIR",
        "EVENT_RESERVE_CONTROLLER",
        "EVENT_UPGRADE_CONTROLLER",
        "EVENT_EXIT",
        "EVENT_POWER",
        "EVENT_TRANSFER",
    ];

    /// Official `@screeps/common` numeric `EVENT_*` identifier (`1..=12`).
    #[must_use]
    pub const fn event_id(&self) -> u8 {
        match self {
            Self::Attack { .. } => 1,
            Self::ObjectDestroyed { .. } => 2,
            Self::AttackController => 3,
            Self::Build { .. } => 4,
            Self::Harvest { .. } => 5,
            Self::Heal { .. } => 6,
            Self::Repair { .. } => 7,
            Self::ReserveController { .. } => 8,
            Self::UpgradeController { .. } => 9,
            Self::Exit { .. } => 10,
            Self::Power { .. } => 11,
            Self::Transfer { .. } => 12,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DestroyedObjectType {
    Creep,
    Structure(StructureType),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomEvent {
    pub object_id: ObjId,
    pub kind: EventKind,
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
