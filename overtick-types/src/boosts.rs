use crate::constants::{BodyPartType, ResourceType};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoostAction {
    Harvest,
    Build,
    Repair,
    Dismantle,
    UpgradeController,
    Attack,
    RangedAttack,
    RangedMassAttack,
    Heal,
    RangedHeal,
    Capacity,
    Fatigue,
}

/// Official `BOOSTS` effectiveness multiplier for a `(part, boost, action)` tuple.
/// Returns `1.0` when the part is unboosted or the boost does not affect `action`.
#[must_use]
pub const fn boost_multiplier(
    part: BodyPartType,
    boost: Option<ResourceType>,
    action: BoostAction,
) -> f64 {
    let Some(res) = boost else {
        return 1.0;
    };
    match (part, action) {
        (BodyPartType::Work, BoostAction::Harvest) => work_harvest_mult(res),
        (BodyPartType::Work, BoostAction::Build | BoostAction::Repair) => work_build_mult(res),
        (BodyPartType::Work, BoostAction::Dismantle) => work_dismantle_mult(res),
        (BodyPartType::Work, BoostAction::UpgradeController) => work_upgrade_mult(res),
        (BodyPartType::Attack, BoostAction::Attack) => attack_mult(res),
        (BodyPartType::RangedAttack, BoostAction::RangedAttack | BoostAction::RangedMassAttack) => {
            ranged_mult(res)
        }
        (BodyPartType::Heal, BoostAction::Heal | BoostAction::RangedHeal) => heal_mult(res),
        (BodyPartType::Carry, BoostAction::Capacity) => carry_mult(res),
        (BodyPartType::Move, BoostAction::Fatigue) => move_mult(res),
        _ => 1.0,
    }
}

/// Official `TOUGH` damage multiplier (`0.7` / `0.5` / `0.3`, else `1.0`).
#[must_use]
pub const fn tough_damage_ratio(part: BodyPartType, boost: Option<ResourceType>) -> f64 {
    if !matches!(part, BodyPartType::Tough) {
        return 1.0;
    }
    match boost {
        Some(ResourceType::GhodiumOxide) => 0.7,
        Some(ResourceType::GhodiumAlkalide) => 0.5,
        Some(ResourceType::CatalyzedGhodiumAlkalide) => 0.3,
        _ => 1.0,
    }
}

#[must_use]
pub const fn can_boost_part(part: BodyPartType, mineral: ResourceType) -> bool {
    match part {
        BodyPartType::Work => {
            work_harvest_mult(mineral) > 1.0
                || work_build_mult(mineral) > 1.0
                || work_dismantle_mult(mineral) > 1.0
                || work_upgrade_mult(mineral) > 1.0
        }
        BodyPartType::Attack => attack_mult(mineral) > 1.0,
        BodyPartType::RangedAttack => ranged_mult(mineral) > 1.0,
        BodyPartType::Heal => heal_mult(mineral) > 1.0,
        BodyPartType::Carry => carry_mult(mineral) > 1.0,
        BodyPartType::Move => move_mult(mineral) > 1.0,
        BodyPartType::Tough => tough_damage_ratio(part, Some(mineral)) < 1.0,
        BodyPartType::Claim => false,
    }
}

const fn work_harvest_mult(r: ResourceType) -> f64 {
    match r {
        ResourceType::UtriumOxide => 3.0,
        ResourceType::UtriumAlkalide => 5.0,
        ResourceType::CatalyzedUtriumAlkalide => 7.0,
        _ => 1.0,
    }
}

const fn work_build_mult(r: ResourceType) -> f64 {
    match r {
        ResourceType::LemergiumHydride => 1.5,
        ResourceType::LemergiumAcid => 1.8,
        ResourceType::CatalyzedLemergiumAcid => 2.0,
        _ => 1.0,
    }
}

const fn work_dismantle_mult(r: ResourceType) -> f64 {
    match r {
        ResourceType::ZynthiumHydride => 2.0,
        ResourceType::ZynthiumAcid => 3.0,
        ResourceType::CatalyzedZynthiumAcid => 4.0,
        _ => 1.0,
    }
}

const fn work_upgrade_mult(r: ResourceType) -> f64 {
    match r {
        ResourceType::GhodiumHydride => 1.5,
        ResourceType::GhodiumAcid => 1.8,
        ResourceType::CatalyzedGhodiumAcid => 2.0,
        _ => 1.0,
    }
}

const fn attack_mult(r: ResourceType) -> f64 {
    match r {
        ResourceType::UtriumHydride => 2.0,
        ResourceType::UtriumAcid => 3.0,
        ResourceType::CatalyzedUtriumAcid => 4.0,
        _ => 1.0,
    }
}

const fn ranged_mult(r: ResourceType) -> f64 {
    match r {
        ResourceType::KeaniumOxide => 2.0,
        ResourceType::KeaniumAlkalide => 3.0,
        ResourceType::CatalyzedKeaniumAlkalide => 4.0,
        _ => 1.0,
    }
}

const fn heal_mult(r: ResourceType) -> f64 {
    match r {
        ResourceType::LemergiumOxide => 2.0,
        ResourceType::LemergiumAlkalide => 3.0,
        ResourceType::CatalyzedLemergiumAlkalide => 4.0,
        _ => 1.0,
    }
}

const fn carry_mult(r: ResourceType) -> f64 {
    match r {
        ResourceType::KeaniumHydride => 2.0,
        ResourceType::KeaniumAcid => 3.0,
        ResourceType::CatalyzedKeaniumAcid => 4.0,
        _ => 1.0,
    }
}

const fn move_mult(r: ResourceType) -> f64 {
    match r {
        ResourceType::ZynthiumOxide => 2.0,
        ResourceType::ZynthiumAlkalide => 3.0,
        ResourceType::CatalyzedZynthiumAlkalide => 4.0,
        _ => 1.0,
    }
}

/// Single source of truth for all 34 official MMO lab reactions `(a, b, product)`.
const REACTIONS: &[(ResourceType, ResourceType, ResourceType)] = {
    use ResourceType::*;
    &[
        (Hydrogen, Oxygen, Hydroxide),
        (Zynthium, Keanium, ZynthiumKeanite),
        (Utrium, Lemergium, UtriumLemergite),
        (ZynthiumKeanite, UtriumLemergite, Ghodium),
        (Utrium, Hydrogen, UtriumHydride),
        (Utrium, Oxygen, UtriumOxide),
        (Keanium, Hydrogen, KeaniumHydride),
        (Keanium, Oxygen, KeaniumOxide),
        (Lemergium, Hydrogen, LemergiumHydride),
        (Lemergium, Oxygen, LemergiumOxide),
        (Zynthium, Hydrogen, ZynthiumHydride),
        (Zynthium, Oxygen, ZynthiumOxide),
        (Ghodium, Hydrogen, GhodiumHydride),
        (Ghodium, Oxygen, GhodiumOxide),
        (UtriumHydride, Hydroxide, UtriumAcid),
        (UtriumOxide, Hydroxide, UtriumAlkalide),
        (KeaniumHydride, Hydroxide, KeaniumAcid),
        (KeaniumOxide, Hydroxide, KeaniumAlkalide),
        (LemergiumHydride, Hydroxide, LemergiumAcid),
        (LemergiumOxide, Hydroxide, LemergiumAlkalide),
        (ZynthiumHydride, Hydroxide, ZynthiumAcid),
        (ZynthiumOxide, Hydroxide, ZynthiumAlkalide),
        (GhodiumHydride, Hydroxide, GhodiumAcid),
        (GhodiumOxide, Hydroxide, GhodiumAlkalide),
        (UtriumAcid, Catalyst, CatalyzedUtriumAcid),
        (UtriumAlkalide, Catalyst, CatalyzedUtriumAlkalide),
        (KeaniumAcid, Catalyst, CatalyzedKeaniumAcid),
        (KeaniumAlkalide, Catalyst, CatalyzedKeaniumAlkalide),
        (LemergiumAcid, Catalyst, CatalyzedLemergiumAcid),
        (LemergiumAlkalide, Catalyst, CatalyzedLemergiumAlkalide),
        (ZynthiumAcid, Catalyst, CatalyzedZynthiumAcid),
        (ZynthiumAlkalide, Catalyst, CatalyzedZynthiumAlkalide),
        (GhodiumAcid, Catalyst, CatalyzedGhodiumAcid),
        (GhodiumAlkalide, Catalyst, CatalyzedGhodiumAlkalide),
    ]
};

/// Official `REACTIONS[a][b]` commutative reaction product table.
#[must_use]
pub fn reaction_product(a: ResourceType, b: ResourceType) -> Option<ResourceType> {
    REACTIONS
        .iter()
        .find(|&&(x, y, _)| (x == a && y == b) || (x == b && y == a))
        .map(|&(_, _, p)| p)
}

/// Official `REACTION_TIME[product]`.
#[must_use]
pub const fn reaction_time(product: ResourceType) -> Option<u32> {
    use ResourceType::*;
    match product {
        Hydroxide | ZynthiumHydride => Some(20),
        ZynthiumKeanite | UtriumLemergite | Ghodium | UtriumAcid | UtriumAlkalide | KeaniumAcid
        | KeaniumAlkalide | LemergiumAlkalide | ZynthiumAlkalide => Some(5),
        UtriumHydride | UtriumOxide | KeaniumHydride | KeaniumOxide | LemergiumOxide
        | ZynthiumOxide | GhodiumHydride | GhodiumOxide | LemergiumAcid => Some(10),
        LemergiumHydride | GhodiumAcid => Some(15),
        GhodiumAlkalide => Some(30),
        ZynthiumAcid => Some(40),
        CatalyzedUtriumAcid
        | CatalyzedUtriumAlkalide
        | CatalyzedKeaniumAcid
        | CatalyzedKeaniumAlkalide
        | CatalyzedLemergiumAlkalide
        | CatalyzedZynthiumAlkalide => Some(60),
        CatalyzedLemergiumAcid => Some(65),
        CatalyzedGhodiumAcid => Some(80),
        CatalyzedGhodiumAlkalide => Some(150),
        CatalyzedZynthiumAcid => Some(160),
        _ => None,
    }
}

/// Official `utils.getReactionVariants(compound)` matching optional existing minerals in `lab1`/`lab2`.
#[must_use]
pub fn reverse_reaction_reagents(
    compound: ResourceType,
    lab1_mineral: Option<ResourceType>,
    lab2_mineral: Option<ResourceType>,
) -> Option<(ResourceType, ResourceType)> {
    for &(r1, r2, prod) in REACTIONS {
        if prod != compound {
            continue;
        }
        if lab1_mineral.is_none_or(|m| m == r1) && lab2_mineral.is_none_or(|m| m == r2) {
            return Some((r1, r2));
        }
        if lab1_mineral.is_none_or(|m| m == r2) && lab2_mineral.is_none_or(|m| m == r1) {
            return Some((r2, r1));
        }
    }
    None
}

/// Official `utils.calcTotalReactionsTime(mineral)` used by `lab.unboostCreep`.
#[must_use]
pub fn total_reaction_time(mineral: ResourceType) -> u32 {
    let Some(t) = reaction_time(mineral) else {
        return 0;
    };
    let Some(&(a, b, _)) = REACTIONS.iter().find(|&&(_, _, p)| p == mineral) else {
        return t;
    };
    t + total_reaction_time(a) + total_reaction_time(b)
}

#[cfg(test)]
mod tests {
    use super::{BoostAction, boost_multiplier, reaction_product, total_reaction_time};
    use crate::constants::{BodyPartType, ResourceType};

    #[test]
    fn reactions_are_commutative_and_sum_total_time() {
        assert_eq!(
            reaction_product(ResourceType::Hydrogen, ResourceType::Oxygen),
            Some(ResourceType::Hydroxide)
        );
        assert_eq!(
            reaction_product(ResourceType::Oxygen, ResourceType::Hydrogen),
            Some(ResourceType::Hydroxide)
        );
        // XUH2O = 60 + UH2O(5 + UH(10) + OH(20)) = 95
        assert_eq!(total_reaction_time(ResourceType::CatalyzedUtriumAcid), 95);
        assert!(
            (boost_multiplier(
                BodyPartType::Attack,
                Some(ResourceType::CatalyzedUtriumAcid),
                BoostAction::Attack,
            ) - 4.0)
                .abs()
                < f64::EPSILON
        );
    }
}
