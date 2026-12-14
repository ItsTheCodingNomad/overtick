use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct EffectId(pub u16);

impl EffectId {
    pub const COLLAPSE_TIMER: Self = Self(1002);
    pub const INVULNERABILITY: Self = Self(1001);
    pub const PWR_DISRUPT_SOURCE: Self = Self(11);
    pub const PWR_DISRUPT_SPAWN: Self = Self(9);
    pub const PWR_DISRUPT_TERMINAL: Self = Self(15);
    pub const PWR_DISRUPT_TOWER: Self = Self(10);
    pub const PWR_FORTIFY: Self = Self(17);
    pub const PWR_GENERATE_OPS: Self = Self(1);
    pub const PWR_OPERATE_CONTROLLER: Self = Self(18);
    pub const PWR_OPERATE_EXTENSION: Self = Self(6);
    pub const PWR_OPERATE_FACTORY: Self = Self(19);
    pub const PWR_OPERATE_LAB: Self = Self(5);
    pub const PWR_OPERATE_OBSERVER: Self = Self(7);
    pub const PWR_OPERATE_POWER: Self = Self(16);
    pub const PWR_OPERATE_SPAWN: Self = Self(2);
    pub const PWR_OPERATE_STORAGE: Self = Self(4);
    pub const PWR_OPERATE_TERMINAL: Self = Self(8);
    pub const PWR_OPERATE_TOWER: Self = Self(3);
    pub const PWR_REGEN_MINERAL: Self = Self(14);
    pub const PWR_REGEN_SOURCE: Self = Self(13);
    pub const PWR_SHIELD: Self = Self(12);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Effect {
    pub id: EffectId,
    pub level: u8,
    pub end_time: u32,
}
