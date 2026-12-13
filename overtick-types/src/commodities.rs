use crate::constants::ResourceType;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommodityRecipe {
    pub resource: ResourceType,
    pub level: Option<u8>,
    pub amount: u32,
    pub cooldown: u32,
    pub components: &'static [(ResourceType, u32)],
}

const fn recipe(
    resource: ResourceType,
    level: Option<u8>,
    amount: u32,
    cooldown: u32,
    components: &'static [(ResourceType, u32)],
) -> CommodityRecipe {
    CommodityRecipe { resource, level, amount, cooldown, components }
}

/// Official `@screeps/common` `COMMODITIES` table (all 45 recipes).
pub const COMMODITIES: &[CommodityRecipe] = {
    use ResourceType as R;
    &[
        recipe(R::UtriumBar, None, 100, 20, &[(R::Utrium, 500), (R::Energy, 200)]),
        recipe(R::Utrium, None, 500, 20, &[(R::UtriumBar, 100), (R::Energy, 200)]),
        recipe(R::LemergiumBar, None, 100, 20, &[(R::Lemergium, 500), (R::Energy, 200)]),
        recipe(R::Lemergium, None, 500, 20, &[(R::LemergiumBar, 100), (R::Energy, 200)]),
        recipe(R::ZynthiumBar, None, 100, 20, &[(R::Zynthium, 500), (R::Energy, 200)]),
        recipe(R::Zynthium, None, 500, 20, &[(R::ZynthiumBar, 100), (R::Energy, 200)]),
        recipe(R::KeaniumBar, None, 100, 20, &[(R::Keanium, 500), (R::Energy, 200)]),
        recipe(R::Keanium, None, 500, 20, &[(R::KeaniumBar, 100), (R::Energy, 200)]),
        recipe(R::GhodiumMelt, None, 100, 20, &[(R::Ghodium, 500), (R::Energy, 200)]),
        recipe(R::Ghodium, None, 500, 20, &[(R::GhodiumMelt, 100), (R::Energy, 200)]),
        recipe(R::Oxidant, None, 100, 20, &[(R::Oxygen, 500), (R::Energy, 200)]),
        recipe(R::Oxygen, None, 500, 20, &[(R::Oxidant, 100), (R::Energy, 200)]),
        recipe(R::Reductant, None, 100, 20, &[(R::Hydrogen, 500), (R::Energy, 200)]),
        recipe(R::Hydrogen, None, 500, 20, &[(R::Reductant, 100), (R::Energy, 200)]),
        recipe(R::Purifier, None, 100, 20, &[(R::Catalyst, 500), (R::Energy, 200)]),
        recipe(R::Catalyst, None, 500, 20, &[(R::Purifier, 100), (R::Energy, 200)]),
        recipe(R::Battery, None, 50, 10, &[(R::Energy, 600)]),
        recipe(R::Energy, None, 500, 10, &[(R::Battery, 50)]),
        recipe(
            R::Composite,
            Some(1),
            20,
            50,
            &[(R::UtriumBar, 20), (R::ZynthiumBar, 20), (R::Energy, 20)],
        ),
        recipe(
            R::Crystal,
            Some(2),
            6,
            21,
            &[(R::LemergiumBar, 6), (R::KeaniumBar, 6), (R::Purifier, 6), (R::Energy, 45)],
        ),
        recipe(
            R::Liquid,
            Some(3),
            12,
            60,
            &[(R::Oxidant, 12), (R::Reductant, 12), (R::GhodiumMelt, 12), (R::Energy, 90)],
        ),
        recipe(R::Wire, None, 20, 8, &[(R::UtriumBar, 20), (R::Silicon, 100), (R::Energy, 40)]),
        recipe(
            R::Switch,
            Some(1),
            5,
            70,
            &[(R::Wire, 40), (R::Oxidant, 95), (R::UtriumBar, 35), (R::Energy, 20)],
        ),
        recipe(
            R::Transistor,
            Some(2),
            1,
            59,
            &[(R::Switch, 4), (R::Wire, 15), (R::Reductant, 85), (R::Energy, 8)],
        ),
        recipe(
            R::Microchip,
            Some(3),
            1,
            250,
            &[
                (R::Transistor, 2),
                (R::Composite, 50),
                (R::Wire, 117),
                (R::Purifier, 25),
                (R::Energy, 16),
            ],
        ),
        recipe(
            R::Circuit,
            Some(4),
            1,
            800,
            &[
                (R::Microchip, 1),
                (R::Transistor, 5),
                (R::Switch, 4),
                (R::Oxidant, 115),
                (R::Energy, 32),
            ],
        ),
        recipe(
            R::Device,
            Some(5),
            1,
            600,
            &[
                (R::Circuit, 1),
                (R::Microchip, 3),
                (R::Crystal, 110),
                (R::GhodiumMelt, 150),
                (R::Energy, 64),
            ],
        ),
        recipe(R::Cell, None, 20, 8, &[(R::LemergiumBar, 20), (R::Biomass, 100), (R::Energy, 40)]),
        recipe(
            R::Phlegm,
            Some(1),
            2,
            35,
            &[(R::Cell, 20), (R::Oxidant, 36), (R::LemergiumBar, 16), (R::Energy, 8)],
        ),
        recipe(
            R::Tissue,
            Some(2),
            2,
            164,
            &[(R::Phlegm, 10), (R::Cell, 10), (R::Reductant, 110), (R::Energy, 16)],
        ),
        recipe(
            R::Muscle,
            Some(3),
            1,
            250,
            &[
                (R::Tissue, 3),
                (R::Phlegm, 3),
                (R::ZynthiumBar, 50),
                (R::Reductant, 50),
                (R::Energy, 16),
            ],
        ),
        recipe(
            R::Organoid,
            Some(4),
            1,
            800,
            &[
                (R::Muscle, 1),
                (R::Tissue, 5),
                (R::Purifier, 208),
                (R::Oxidant, 256),
                (R::Energy, 32),
            ],
        ),
        recipe(
            R::Organism,
            Some(5),
            1,
            600,
            &[(R::Organoid, 1), (R::Liquid, 150), (R::Tissue, 6), (R::Cell, 310), (R::Energy, 64)],
        ),
        recipe(R::Alloy, None, 20, 8, &[(R::ZynthiumBar, 20), (R::Metal, 100), (R::Energy, 40)]),
        recipe(R::Tube, Some(1), 2, 45, &[(R::Alloy, 40), (R::ZynthiumBar, 16), (R::Energy, 8)]),
        recipe(
            R::Fixtures,
            Some(2),
            1,
            115,
            &[(R::Composite, 20), (R::Alloy, 41), (R::Oxidant, 161), (R::Energy, 8)],
        ),
        recipe(
            R::Frame,
            Some(3),
            1,
            125,
            &[
                (R::Fixtures, 2),
                (R::Tube, 4),
                (R::Reductant, 330),
                (R::ZynthiumBar, 31),
                (R::Energy, 16),
            ],
        ),
        recipe(
            R::Hydraulics,
            Some(4),
            1,
            800,
            &[
                (R::Liquid, 150),
                (R::Fixtures, 3),
                (R::Tube, 15),
                (R::Purifier, 208),
                (R::Energy, 32),
            ],
        ),
        recipe(
            R::Machine,
            Some(5),
            1,
            600,
            &[(R::Hydraulics, 1), (R::Frame, 2), (R::Fixtures, 3), (R::Tube, 12), (R::Energy, 64)],
        ),
        recipe(R::Condensate, None, 20, 8, &[(R::KeaniumBar, 20), (R::Mist, 100), (R::Energy, 40)]),
        recipe(
            R::Concentrate,
            Some(1),
            3,
            41,
            &[(R::Condensate, 30), (R::KeaniumBar, 15), (R::Reductant, 54), (R::Energy, 12)],
        ),
        recipe(
            R::Extract,
            Some(2),
            2,
            128,
            &[(R::Concentrate, 10), (R::Condensate, 30), (R::Oxidant, 60), (R::Energy, 16)],
        ),
        recipe(
            R::Spirit,
            Some(3),
            1,
            200,
            &[
                (R::Extract, 2),
                (R::Concentrate, 6),
                (R::Reductant, 90),
                (R::Purifier, 20),
                (R::Energy, 16),
            ],
        ),
        recipe(
            R::Emanation,
            Some(4),
            1,
            800,
            &[
                (R::Spirit, 2),
                (R::Extract, 2),
                (R::Concentrate, 3),
                (R::KeaniumBar, 112),
                (R::Energy, 32),
            ],
        ),
        recipe(
            R::Essence,
            Some(5),
            1,
            600,
            &[
                (R::Emanation, 1),
                (R::Spirit, 3),
                (R::Crystal, 110),
                (R::GhodiumMelt, 150),
                (R::Energy, 64),
            ],
        ),
    ]
};

#[must_use]
pub fn commodity_recipe(resource: ResourceType) -> Option<&'static CommodityRecipe> {
    COMMODITIES.iter().find(|r| r.resource == resource)
}

#[cfg(test)]
mod tests {
    use super::{COMMODITIES, commodity_recipe};
    use crate::constants::ResourceType;

    #[test]
    fn commodities_table_has_all_45_unique_recipes() {
        assert_eq!(COMMODITIES.len(), 45);
        assert_eq!(commodity_recipe(ResourceType::Battery).unwrap().amount, 50);
        assert_eq!(commodity_recipe(ResourceType::Essence).unwrap().level, Some(5));
        assert!(commodity_recipe(ResourceType::Power).is_none());
    }
}
