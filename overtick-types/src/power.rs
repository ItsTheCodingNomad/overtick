use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use smol_str::SmolStr;

use crate::{
    Direction, EffectId, ObjId, Pos, ResourceType, RoomName, Say, Store, UserId,
    constants::{POWER_LEVEL_MULTIPLY, POWER_LEVEL_POW},
};

/// Deterministic tick equivalent of official 8h spawn cooldown (at ~3s/tick).
pub const POWER_CREEP_SPAWN_COOLDOWN_TICKS: u32 = 9600;
/// Deterministic tick equivalent of official 24h delete cooldown (at ~3s/tick).
pub const POWER_CREEP_DELETE_COOLDOWN_TICKS: u32 = 28_800;

#[must_use]
pub fn power_level(power: u64) -> u32 {
    if power == 0 {
        return 0;
    }
    ((power as f64) / f64::from(POWER_LEVEL_MULTIPLY))
        .powf(1.0 / f64::from(POWER_LEVEL_POW))
        .floor() as u32
}

/// Cumulative power required to reach `level` (`level^2 * 1000`).
#[must_use]
pub fn needed_gpl(level: u32) -> u64 {
    if level == 0 {
        return 0;
    }
    (f64::from(level).powf(f64::from(POWER_LEVEL_POW)) * f64::from(POWER_LEVEL_MULTIPLY)).ceil()
        as u64
}

/// GPL power removed when a power creep is deleted (backend `cronjobs.js` `deletePowerCreeps`):
/// drops the account back one level, keeping its relative progress.
#[must_use]
pub fn power_creep_delete_cost(power: u64) -> i64 {
    let base =
        |level: f64| level.powf(f64::from(POWER_LEVEL_POW)) * f64::from(POWER_LEVEL_MULTIPLY);
    let p = power as f64;
    let level = f64::from(power_level(power));
    let (prev, cur, next) = (base(level - 1.0), base(level), base(level + 1.0));
    // JS `Math.round` rounds halves toward +inf.
    (p - prev - (p - cur) * (cur - prev) / (next - cur) + 0.5).floor() as i64
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PowerClass {
    Operator,
}

impl PowerClass {
    #[must_use]
    pub const fn screeps_name(self) -> &'static str {
        match self {
            Self::Operator => "operator",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u16)]
pub enum PowerId {
    GenerateOps = 1,
    OperateSpawn = 2,
    OperateTower = 3,
    OperateStorage = 4,
    OperateLab = 5,
    OperateExtension = 6,
    OperateObserver = 7,
    OperateTerminal = 8,
    DisruptSpawn = 9,
    DisruptTower = 10,
    DisruptSource = 11,
    Shield = 12,
    RegenSource = 13,
    RegenMineral = 14,
    DisruptTerminal = 15,
    OperatePower = 16,
    Fortify = 17,
    OperateController = 18,
    OperateFactory = 19,
}

#[derive(Debug, Clone, Copy)]
pub struct PowerInfo {
    pub id: PowerId,
    pub class: PowerClass,
    pub level: [u8; 5],
    pub cooldown: u32,
    pub range: Option<u8>,
    pub ops: [u32; 5],
    pub energy: u32,
    pub duration: [u32; 5],
    pub effect: [f64; 5],
    pub period: u32,
}

impl PowerInfo {
    #[must_use]
    pub const fn ops_for(&self, level: u8) -> u32 {
        if level == 0 { 0 } else { self.ops[level_idx(level)] }
    }

    #[must_use]
    pub const fn duration_for(&self, level: u8) -> u32 {
        if level == 0 { 0 } else { self.duration[level_idx(level)] }
    }

    #[must_use]
    pub const fn effect_for(&self, level: u8) -> f64 {
        if level == 0 { 0.0 } else { self.effect[level_idx(level)] }
    }
}

const fn level_idx(level: u8) -> usize {
    if level == 0 {
        0
    } else if level > 5 {
        4
    } else {
        (level - 1) as usize
    }
}

const OP_STD: [u8; 5] = [0, 2, 7, 14, 22];
const OP_MID: [u8; 5] = [10, 11, 12, 14, 22];
const OP_HIGH: [u8; 5] = [20, 21, 22, 23, 24];

pub const POWER_INFO: [PowerInfo; 19] = [
    PowerInfo {
        id: PowerId::GenerateOps,
        class: PowerClass::Operator,
        level: OP_STD,
        cooldown: 50,
        range: None,
        ops: [0; 5],
        energy: 0,
        duration: [0; 5],
        effect: [1.0, 2.0, 4.0, 6.0, 8.0],
        period: 0,
    },
    PowerInfo {
        id: PowerId::OperateSpawn,
        class: PowerClass::Operator,
        level: OP_STD,
        cooldown: 300,
        range: Some(3),
        ops: [100; 5],
        energy: 0,
        duration: [1000; 5],
        effect: [0.9, 0.7, 0.5, 0.35, 0.2],
        period: 0,
    },
    PowerInfo {
        id: PowerId::OperateTower,
        class: PowerClass::Operator,
        level: OP_STD,
        cooldown: 10,
        range: Some(3),
        ops: [10; 5],
        energy: 0,
        duration: [100; 5],
        effect: [1.1, 1.2, 1.3, 1.4, 1.5],
        period: 0,
    },
    PowerInfo {
        id: PowerId::OperateStorage,
        class: PowerClass::Operator,
        level: OP_STD,
        cooldown: 800,
        range: Some(3),
        ops: [100; 5],
        energy: 0,
        duration: [1000; 5],
        effect: [500_000.0, 1_000_000.0, 2_000_000.0, 4_000_000.0, 7_000_000.0],
        period: 0,
    },
    PowerInfo {
        id: PowerId::OperateLab,
        class: PowerClass::Operator,
        level: OP_STD,
        cooldown: 50,
        range: Some(3),
        ops: [10; 5],
        energy: 0,
        duration: [1000; 5],
        effect: [2.0, 4.0, 6.0, 8.0, 10.0],
        period: 0,
    },
    PowerInfo {
        id: PowerId::OperateExtension,
        class: PowerClass::Operator,
        level: OP_STD,
        cooldown: 50,
        range: Some(3),
        ops: [2; 5],
        energy: 0,
        duration: [0; 5],
        effect: [0.2, 0.4, 0.6, 0.8, 1.0],
        period: 0,
    },
    PowerInfo {
        id: PowerId::OperateObserver,
        class: PowerClass::Operator,
        level: OP_STD,
        cooldown: 400,
        range: Some(3),
        ops: [10; 5],
        energy: 0,
        duration: [200, 400, 600, 800, 1000],
        effect: [0.0; 5],
        period: 0,
    },
    PowerInfo {
        id: PowerId::OperateTerminal,
        class: PowerClass::Operator,
        level: OP_STD,
        cooldown: 500,
        range: Some(3),
        ops: [100; 5],
        energy: 0,
        duration: [1000; 5],
        effect: [0.9, 0.8, 0.7, 0.6, 0.5],
        period: 0,
    },
    PowerInfo {
        id: PowerId::DisruptSpawn,
        class: PowerClass::Operator,
        level: OP_STD,
        cooldown: 5,
        range: Some(20),
        ops: [10; 5],
        energy: 0,
        duration: [1, 2, 3, 4, 5],
        effect: [0.0; 5],
        period: 0,
    },
    PowerInfo {
        id: PowerId::DisruptTower,
        class: PowerClass::Operator,
        level: OP_STD,
        cooldown: 0,
        range: Some(50),
        ops: [10; 5],
        energy: 0,
        duration: [5; 5],
        effect: [0.9, 0.8, 0.7, 0.6, 0.5],
        period: 0,
    },
    PowerInfo {
        id: PowerId::DisruptSource,
        class: PowerClass::Operator,
        level: OP_STD,
        cooldown: 100,
        range: Some(3),
        ops: [100; 5],
        energy: 0,
        duration: [100, 200, 300, 400, 500],
        effect: [0.0; 5],
        period: 0,
    },
    PowerInfo {
        id: PowerId::Shield,
        class: PowerClass::Operator,
        level: OP_STD,
        cooldown: 20,
        range: None,
        ops: [0; 5],
        energy: 100,
        duration: [50; 5],
        effect: [5000.0, 10_000.0, 15_000.0, 20_000.0, 25_000.0],
        period: 0,
    },
    PowerInfo {
        id: PowerId::RegenSource,
        class: PowerClass::Operator,
        level: OP_MID,
        cooldown: 100,
        range: Some(3),
        ops: [0; 5],
        energy: 0,
        duration: [300; 5],
        effect: [50.0, 100.0, 150.0, 200.0, 250.0],
        period: 15,
    },
    PowerInfo {
        id: PowerId::RegenMineral,
        class: PowerClass::Operator,
        level: OP_MID,
        cooldown: 100,
        range: Some(3),
        ops: [0; 5],
        energy: 0,
        duration: [100; 5],
        effect: [2.0, 4.0, 6.0, 8.0, 10.0],
        period: 10,
    },
    PowerInfo {
        id: PowerId::DisruptTerminal,
        class: PowerClass::Operator,
        level: OP_HIGH,
        cooldown: 8,
        range: Some(50),
        ops: [50, 40, 30, 20, 10],
        energy: 0,
        duration: [10; 5],
        effect: [0.0; 5],
        period: 0,
    },
    PowerInfo {
        id: PowerId::OperatePower,
        class: PowerClass::Operator,
        level: OP_MID,
        cooldown: 800,
        range: Some(3),
        ops: [200; 5],
        energy: 0,
        duration: [1000; 5],
        effect: [1.0, 2.0, 3.0, 4.0, 5.0],
        period: 0,
    },
    PowerInfo {
        id: PowerId::Fortify,
        class: PowerClass::Operator,
        level: OP_STD,
        cooldown: 5,
        range: Some(3),
        ops: [5; 5],
        energy: 0,
        duration: [1, 2, 3, 4, 5],
        effect: [0.0; 5],
        period: 0,
    },
    PowerInfo {
        id: PowerId::OperateController,
        class: PowerClass::Operator,
        level: OP_HIGH,
        cooldown: 800,
        range: Some(3),
        ops: [200; 5],
        energy: 0,
        duration: [1000; 5],
        effect: [10.0, 20.0, 30.0, 40.0, 50.0],
        period: 0,
    },
    PowerInfo {
        id: PowerId::OperateFactory,
        class: PowerClass::Operator,
        level: OP_STD,
        cooldown: 800,
        range: Some(3),
        ops: [100; 5],
        energy: 0,
        duration: [1000; 5],
        effect: [0.0; 5],
        period: 0,
    },
];

impl PowerId {
    #[must_use]
    pub const fn as_u16(self) -> u16 {
        self as u16
    }

    #[must_use]
    pub const fn from_u16(raw: u16) -> Option<Self> {
        match raw {
            1 => Some(Self::GenerateOps),
            2 => Some(Self::OperateSpawn),
            3 => Some(Self::OperateTower),
            4 => Some(Self::OperateStorage),
            5 => Some(Self::OperateLab),
            6 => Some(Self::OperateExtension),
            7 => Some(Self::OperateObserver),
            8 => Some(Self::OperateTerminal),
            9 => Some(Self::DisruptSpawn),
            10 => Some(Self::DisruptTower),
            11 => Some(Self::DisruptSource),
            12 => Some(Self::Shield),
            13 => Some(Self::RegenSource),
            14 => Some(Self::RegenMineral),
            15 => Some(Self::DisruptTerminal),
            16 => Some(Self::OperatePower),
            17 => Some(Self::Fortify),
            18 => Some(Self::OperateController),
            19 => Some(Self::OperateFactory),
            _ => None,
        }
    }

    #[must_use]
    pub const fn effect_id(self) -> EffectId {
        EffectId(self as u16)
    }

    #[must_use]
    pub const fn info(self) -> &'static PowerInfo {
        &POWER_INFO[(self as usize) - 1]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerState {
    pub level: u8,
    pub cooldown_time: u32,
}

/// Active spawned `PowerCreep` living inside a `RoomState`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerCreep {
    pub id: ObjId,
    pub name: SmolStr,
    pub owner: UserId,
    pub class: PowerClass,
    pub pos: Pos,
    pub level: u8,
    pub hits: u32,
    pub hits_max: u32,
    pub age_time: u32,
    pub store: Store,
    pub powers: BTreeMap<PowerId, PowerState>,
    pub say: Option<Say>,
}

/// Persistent account-level `PowerCreep` record owned by a player in `World`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerCreepAccount {
    pub id: ObjId,
    pub name: SmolStr,
    pub owner: UserId,
    pub class: PowerClass,
    pub level: u8,
    pub hits_max: u32,
    pub store_capacity: u32,
    pub powers: BTreeMap<PowerId, PowerState>,
    /// `None` when spawned on the map; `Some(tick)` when unspawned (spawnable when `tick <= time`).
    pub spawn_cooldown_time: Option<u32>,
    /// Scheduled deletion tick when `deletePowerCreep` was requested (`None` if not pending).
    #[serde(default)]
    pub delete_time: Option<u32>,
    /// Room where currently spawned, if any.
    pub room: Option<RoomName>,
}

/// Room-level actions executed by a spawned `PowerCreep`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PowerCreepAction {
    Move(Direction),
    MoveToCreep(ObjId),
    UsePower { power: PowerId, target: Option<ObjId> },
    EnableRoom(ObjId),
    Renew(ObjId),
    Transfer { target: ObjId, resource: ResourceType, amount: Option<u32> },
    Withdraw { target: ObjId, resource: ResourceType, amount: Option<u32> },
    Pickup(ObjId),
    Drop { resource: ResourceType, amount: Option<u32> },
    Say { message: SmolStr, is_public: bool },
}

/// Account-level `PowerCreep` lifecycle actions processed in the global phase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PowerCreepGlobalAction {
    Create { name: SmolStr, class: PowerClass },
    Upgrade { id: ObjId, power: PowerId },
    Spawn { name: SmolStr, power_spawn_id: ObjId, room: RoomName },
    Suicide(ObjId),
    Delete { id: ObjId },
    CancelDelete { id: ObjId },
    Rename { id: ObjId, name: SmolStr },
}

#[cfg(test)]
mod tests {
    use super::power_creep_delete_cost;

    #[test]
    fn delete_cost_matches_backend_cronjob_samples() {
        // Values computed with backend `cronjobs.js` `deletePowerCreeps` in Node.
        for (power, cost) in
            [(0, -1000), (500, 0), (1000, 1000), (1500, 1333), (4500, 3200), (1_234_567, 69_269)]
        {
            assert_eq!(power_creep_delete_cost(power), cost, "power {power}");
        }
    }
}
