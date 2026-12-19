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

/// Returns `true` if `mineral` is a valid creep boost compound for any body part.
#[must_use]
pub const fn is_boost(mineral: ResourceType) -> bool {
    work_harvest_mult(mineral) > 1.0
        || work_build_mult(mineral) > 1.0
        || work_dismantle_mult(mineral) > 1.0
        || work_upgrade_mult(mineral) > 1.0
        || attack_mult(mineral) > 1.0
        || ranged_mult(mineral) > 1.0
        || heal_mult(mineral) > 1.0
        || carry_mult(mineral) > 1.0
        || move_mult(mineral) > 1.0
        || tough_damage_ratio(BodyPartType::Tough, Some(mineral)) < 1.0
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
/// Pair order matches `@screeps/common` `REACTIONS` key order so `reverse_reaction_reagents`
/// assigns `(lab1, lab2)` identically to `utils.getReactionVariants`.
pub const REACTIONS: &[(ResourceType, ResourceType, ResourceType)] = {
    use ResourceType::*;
    &[
        (Hydrogen, Oxygen, Hydroxide),
        (Hydrogen, Lemergium, LemergiumHydride),
        (Hydrogen, Keanium, KeaniumHydride),
        (Hydrogen, Utrium, UtriumHydride),
        (Hydrogen, Zynthium, ZynthiumHydride),
        (Hydrogen, Ghodium, GhodiumHydride),
        (Oxygen, Lemergium, LemergiumOxide),
        (Oxygen, Keanium, KeaniumOxide),
        (Oxygen, Utrium, UtriumOxide),
        (Oxygen, Zynthium, ZynthiumOxide),
        (Oxygen, Ghodium, GhodiumOxide),
        (Zynthium, Keanium, ZynthiumKeanite),
        (Lemergium, Utrium, UtriumLemergite),
        (Hydroxide, UtriumHydride, UtriumAcid),
        (Hydroxide, UtriumOxide, UtriumAlkalide),
        (Hydroxide, ZynthiumHydride, ZynthiumAcid),
        (Hydroxide, ZynthiumOxide, ZynthiumAlkalide),
        (Hydroxide, KeaniumHydride, KeaniumAcid),
        (Hydroxide, KeaniumOxide, KeaniumAlkalide),
        (Hydroxide, LemergiumHydride, LemergiumAcid),
        (Hydroxide, LemergiumOxide, LemergiumAlkalide),
        (Hydroxide, GhodiumHydride, GhodiumAcid),
        (Hydroxide, GhodiumOxide, GhodiumAlkalide),
        (Catalyst, UtriumAcid, CatalyzedUtriumAcid),
        (Catalyst, UtriumAlkalide, CatalyzedUtriumAlkalide),
        (Catalyst, LemergiumAcid, CatalyzedLemergiumAcid),
        (Catalyst, LemergiumAlkalide, CatalyzedLemergiumAlkalide),
        (Catalyst, KeaniumAcid, CatalyzedKeaniumAcid),
        (Catalyst, KeaniumAlkalide, CatalyzedKeaniumAlkalide),
        (Catalyst, ZynthiumAcid, CatalyzedZynthiumAcid),
        (Catalyst, ZynthiumAlkalide, CatalyzedZynthiumAlkalide),
        (Catalyst, GhodiumAcid, CatalyzedGhodiumAcid),
        (Catalyst, GhodiumAlkalide, CatalyzedGhodiumAlkalide),
        (ZynthiumKeanite, UtriumLemergite, Ghodium),
    ]
};

/// Official `REACTIONS` input reagents `[a, b]` that produce `product`.
#[must_use]
pub const fn reaction_components(product: ResourceType) -> Option<[ResourceType; 2]> {
    use ResourceType::*;
    Some(match product {
        Hydroxide => [Hydrogen, Oxygen],
        LemergiumHydride => [Hydrogen, Lemergium],
        KeaniumHydride => [Hydrogen, Keanium],
        UtriumHydride => [Hydrogen, Utrium],
        ZynthiumHydride => [Hydrogen, Zynthium],
        GhodiumHydride => [Hydrogen, Ghodium],
        LemergiumOxide => [Oxygen, Lemergium],
        KeaniumOxide => [Oxygen, Keanium],
        UtriumOxide => [Oxygen, Utrium],
        ZynthiumOxide => [Oxygen, Zynthium],
        GhodiumOxide => [Oxygen, Ghodium],
        ZynthiumKeanite => [Zynthium, Keanium],
        UtriumLemergite => [Lemergium, Utrium],
        UtriumAcid => [Hydroxide, UtriumHydride],
        UtriumAlkalide => [Hydroxide, UtriumOxide],
        ZynthiumAcid => [Hydroxide, ZynthiumHydride],
        ZynthiumAlkalide => [Hydroxide, ZynthiumOxide],
        KeaniumAcid => [Hydroxide, KeaniumHydride],
        KeaniumAlkalide => [Hydroxide, KeaniumOxide],
        LemergiumAcid => [Hydroxide, LemergiumHydride],
        LemergiumAlkalide => [Hydroxide, LemergiumOxide],
        GhodiumAcid => [Hydroxide, GhodiumHydride],
        GhodiumAlkalide => [Hydroxide, GhodiumOxide],
        CatalyzedUtriumAcid => [Catalyst, UtriumAcid],
        CatalyzedUtriumAlkalide => [Catalyst, UtriumAlkalide],
        CatalyzedLemergiumAcid => [Catalyst, LemergiumAcid],
        CatalyzedLemergiumAlkalide => [Catalyst, LemergiumAlkalide],
        CatalyzedKeaniumAcid => [Catalyst, KeaniumAcid],
        CatalyzedKeaniumAlkalide => [Catalyst, KeaniumAlkalide],
        CatalyzedZynthiumAcid => [Catalyst, ZynthiumAcid],
        CatalyzedZynthiumAlkalide => [Catalyst, ZynthiumAlkalide],
        CatalyzedGhodiumAcid => [Catalyst, GhodiumAcid],
        CatalyzedGhodiumAlkalide => [Catalyst, GhodiumAlkalide],
        Ghodium => [ZynthiumKeanite, UtriumLemergite],
        _ => return None,
    })
}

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
    use super::{
        BoostAction, boost_multiplier, reaction_product, reverse_reaction_reagents,
        total_reaction_time,
    };
    use crate::{
        constants::{
            BodyPartType, ResourceType, StructureType, controller_structures, gcl_level, needed_gcl,
        },
        coords::Pos,
        entities::{BodyPart, Creep},
        ids::{ObjId, UserId},
    };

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
        assert_eq!(
            reverse_reaction_reagents(ResourceType::UtriumHydride, None, None),
            Some((ResourceType::Hydrogen, ResourceType::Utrium))
        );
        assert_eq!(
            reverse_reaction_reagents(ResourceType::CatalyzedUtriumAcid, None, None),
            Some((ResourceType::Catalyst, ResourceType::UtriumAcid))
        );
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

    #[test]
    fn gcl_controller_limits_and_boost_effectiveness_match_official() {
        for lvl in 1..=25 {
            let need = needed_gcl(lvl);
            assert_eq!(gcl_level(need), lvl);
            if lvl >= 2 {
                assert_eq!(gcl_level(need - 1), lvl - 1);
            }
        }
        assert_eq!(controller_structures(StructureType::ConstructedWall, 1), 0);
        assert_eq!(controller_structures(StructureType::Rampart, 1), 0);
        assert_eq!(controller_structures(StructureType::Rampart, 2), 2500);
        assert_eq!(controller_structures(StructureType::Road, 0), 2500);

        let mut creep = Creep::new(
            ObjId::from_u64(1),
            "r",
            UserId(1),
            Pos::new(10, 10).unwrap(),
            &[BodyPartType::Work; 21],
        );
        for p in &mut creep.body {
            p.boost = Some(ResourceType::LemergiumAcid);
        }
        assert_eq!(
            creep.part_effectiveness(BodyPartType::Work, BoostAction::Repair, 100, true),
            3780
        );

        let mut hauler = Creep::new(
            ObjId::from_u64(2),
            "h",
            UserId(1),
            Pos::new(10, 10).unwrap(),
            &[BodyPartType::Move],
        );
        hauler.body.push(BodyPart {
            kind: BodyPartType::Carry,
            hits: 100,
            boost: Some(ResourceType::CatalyzedKeaniumAcid),
        });
        hauler.store = crate::Store::with_general_capacity(200);
        hauler.store.add(ResourceType::Energy, 200);
        assert_eq!(hauler.movement_weight(), 1);
    }
}
