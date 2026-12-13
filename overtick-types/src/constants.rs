use serde::{Deserialize, Serialize};

pub const INTENT_CPU_COST: f64 = 0.2;

pub const CREEP_LIFE_TIME: u32 = 1500;
pub const CREEP_CLAIM_LIFE_TIME: u32 = 600;
pub const CREEP_SPAWN_TIME: u32 = 3;
pub const MAX_CREEP_SIZE: usize = 50;
pub const BODYPART_HITS: u8 = 100;
pub const CARRY_CAPACITY: u32 = 50;

pub const HARVEST_POWER: u32 = 2;
pub const HARVEST_MINERAL_POWER: u32 = 1;
pub const HARVEST_DEPOSIT_POWER: u32 = 1;
pub const REPAIR_POWER: u32 = 100;
pub const DISMANTLE_POWER: u32 = 50;
pub const BUILD_POWER: u32 = 5;
pub const ATTACK_POWER: u32 = 30;
pub const UPGRADE_CONTROLLER_POWER: u32 = 1;
pub const RANGED_ATTACK_POWER: u32 = 10;
pub const HEAL_POWER: u32 = 12;
pub const RANGED_HEAL_POWER: u32 = 4;

pub const SOURCE_ENERGY_CAPACITY: u32 = 3000;
pub const SOURCE_ENERGY_NEUTRAL_CAPACITY: u32 = 1500;
pub const SOURCE_ENERGY_KEEPER_CAPACITY: u32 = 4000;
pub const ENERGY_REGEN_TIME: u32 = 300;
pub const ENERGY_DECAY: u32 = 1000;

pub const SPAWN_HITS: u32 = 5000;
pub const SPAWN_ENERGY_START: u32 = 300;
pub const SPAWN_ENERGY_CAPACITY: u32 = 300;
pub const TOMBSTONE_DECAY_PER_PART: u32 = 5;
pub const ROAD_FATIGUE_MULTIPLIER: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(i8)]
pub enum ErrorCode {
    Ok = 0,
    NotOwner = -1,
    NoPath = -2,
    NameExists = -3,
    Busy = -4,
    NotFound = -5,
    NotEnough = -6,
    InvalidTarget = -7,
    Full = -8,
    NotInRange = -9,
    InvalidArgs = -10,
    Tired = -11,
    NoBodypart = -12,
    RclNotEnough = -14,
    GclNotEnough = -15,
}

impl ErrorCode {
    #[must_use]
    pub const fn as_i8(self) -> i8 {
        self as i8
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum BodyPartType {
    Move = 0,
    Work = 1,
    Carry = 2,
    Attack = 3,
    RangedAttack = 4,
    Tough = 5,
    Heal = 6,
    Claim = 7,
}

impl BodyPartType {
    #[must_use]
    pub const fn cost(self) -> u32 {
        match self {
            Self::Move | Self::Carry => 50,
            Self::Work => 100,
            Self::Attack => 80,
            Self::RangedAttack => 150,
            Self::Tough => 10,
            Self::Heal => 250,
            Self::Claim => 600,
        }
    }

    #[must_use]
    pub const fn screeps_name(self) -> &'static str {
        match self {
            Self::Move => "move",
            Self::Work => "work",
            Self::Carry => "carry",
            Self::Attack => "attack",
            Self::RangedAttack => "ranged_attack",
            Self::Tough => "tough",
            Self::Heal => "heal",
            Self::Claim => "claim",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ResourceType {
    #[serde(rename = "energy")]
    Energy,
    #[serde(rename = "power")]
    Power,
    #[serde(rename = "H")]
    Hydrogen,
    #[serde(rename = "O")]
    Oxygen,
    #[serde(rename = "U")]
    Utrium,
    #[serde(rename = "L")]
    Lemergium,
    #[serde(rename = "K")]
    Keanium,
    #[serde(rename = "Z")]
    Zynthium,
    #[serde(rename = "X")]
    Catalyst,
    #[serde(rename = "G")]
    Ghodium,
    #[serde(rename = "OH")]
    Hydroxide,
    #[serde(rename = "ZK")]
    ZynthiumKeanite,
    #[serde(rename = "UL")]
    UtriumLemergite,
    #[serde(rename = "UH")]
    UtriumHydride,
    #[serde(rename = "UO")]
    UtriumOxide,
    #[serde(rename = "KH")]
    KeaniumHydride,
    #[serde(rename = "KO")]
    KeaniumOxide,
    #[serde(rename = "LH")]
    LemergiumHydride,
    #[serde(rename = "LO")]
    LemergiumOxide,
    #[serde(rename = "ZH")]
    ZynthiumHydride,
    #[serde(rename = "ZO")]
    ZynthiumOxide,
    #[serde(rename = "GH")]
    GhodiumHydride,
    #[serde(rename = "GO")]
    GhodiumOxide,
    #[serde(rename = "UH2O")]
    UtriumAcid,
    #[serde(rename = "UHO2")]
    UtriumAlkalide,
    #[serde(rename = "KH2O")]
    KeaniumAcid,
    #[serde(rename = "KHO2")]
    KeaniumAlkalide,
    #[serde(rename = "LH2O")]
    LemergiumAcid,
    #[serde(rename = "LHO2")]
    LemergiumAlkalide,
    #[serde(rename = "ZH2O")]
    ZynthiumAcid,
    #[serde(rename = "ZHO2")]
    ZynthiumAlkalide,
    #[serde(rename = "GH2O")]
    GhodiumAcid,
    #[serde(rename = "GHO2")]
    GhodiumAlkalide,
    #[serde(rename = "XUH2O")]
    CatalyzedUtriumAcid,
    #[serde(rename = "XUHO2")]
    CatalyzedUtriumAlkalide,
    #[serde(rename = "XKH2O")]
    CatalyzedKeaniumAcid,
    #[serde(rename = "XKHO2")]
    CatalyzedKeaniumAlkalide,
    #[serde(rename = "XLH2O")]
    CatalyzedLemergiumAcid,
    #[serde(rename = "XLHO2")]
    CatalyzedLemergiumAlkalide,
    #[serde(rename = "XZH2O")]
    CatalyzedZynthiumAcid,
    #[serde(rename = "XZHO2")]
    CatalyzedZynthiumAlkalide,
    #[serde(rename = "XGH2O")]
    CatalyzedGhodiumAcid,
    #[serde(rename = "XGHO2")]
    CatalyzedGhodiumAlkalide,
    #[serde(rename = "ops")]
    Ops,
    #[serde(rename = "silicon")]
    Silicon,
    #[serde(rename = "metal")]
    Metal,
    #[serde(rename = "biomass")]
    Biomass,
    #[serde(rename = "mist")]
    Mist,
    /// Escape hatch for Season / RuleMod custom resources.
    Custom(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StructureType {
    Spawn,
    Extension,
    Road,
    ConstructedWall,
    Rampart,
    KeeperLair,
    Portal,
    Controller,
    Link,
    Storage,
    Tower,
    Observer,
    PowerBank,
    PowerSpawn,
    Extractor,
    Lab,
    Terminal,
    Container,
    Nuker,
    Factory,
    InvaderCore,
}

impl StructureType {
    #[must_use]
    pub const fn is_always_walkable(self) -> bool {
        matches!(self, Self::Road | Self::Container | Self::Portal)
    }

    #[must_use]
    pub const fn is_attackable(self) -> bool {
        !matches!(self, Self::Controller | Self::KeeperLair | Self::Portal)
    }

    #[must_use]
    pub const fn screeps_name(self) -> &'static str {
        match self {
            Self::Spawn => "spawn",
            Self::Extension => "extension",
            Self::Road => "road",
            Self::ConstructedWall => "constructedWall",
            Self::Rampart => "rampart",
            Self::KeeperLair => "keeperLair",
            Self::Portal => "portal",
            Self::Controller => "controller",
            Self::Link => "link",
            Self::Storage => "storage",
            Self::Tower => "tower",
            Self::Observer => "observer",
            Self::PowerBank => "powerBank",
            Self::PowerSpawn => "powerSpawn",
            Self::Extractor => "extractor",
            Self::Lab => "lab",
            Self::Terminal => "terminal",
            Self::Container => "container",
            Self::Nuker => "nuker",
            Self::Factory => "factory",
            Self::InvaderCore => "invaderCore",
        }
    }
}

#[must_use]
pub fn body_cost(body: &[BodyPartType]) -> u32 {
    body.iter().map(|p| p.cost()).sum()
}

#[must_use]
pub const fn creep_spawn_time(body_len: usize) -> u32 {
    (body_len as u32) * CREEP_SPAWN_TIME
}

#[must_use]
pub fn creep_life_time(body: &[BodyPartType]) -> u32 {
    if body.contains(&BodyPartType::Claim) { CREEP_CLAIM_LIFE_TIME } else { CREEP_LIFE_TIME }
}

#[must_use]
pub const fn ranged_mass_attack_power(distance: u8) -> u32 {
    match distance {
        0 | 1 => 10,
        2 => 4,
        3 => 1,
        _ => 0,
    }
}

#[must_use]
pub const fn tombstone_decay_time(body_len: usize) -> u32 {
    (body_len as u32) * TOMBSTONE_DECAY_PER_PART
}
