use overtick_types::CreepAction;

pub const MELEE_SLOT: u8 = 1;
pub const RANGED_SLOT: u8 = 2;

/// Official `@screeps/engine` simultaneous-action conflict pipeline `(slot_mask, priority_rank)`.
/// Lower rank wins on any overlapping slot; `(0, 0)` does not conflict with the combat/work slots.
#[must_use]
pub const fn creep_action_pipeline(action: &CreepAction) -> (u8, u8) {
    match action {
        CreepAction::Heal(_) => (MELEE_SLOT, 0),
        CreepAction::RangedHeal(_) => (MELEE_SLOT | RANGED_SLOT, 1),
        CreepAction::AttackController(_) | CreepAction::Dismantle(_) => (MELEE_SLOT, 2),
        CreepAction::Repair(_) => (MELEE_SLOT | RANGED_SLOT, 3),
        CreepAction::Build(_) => (MELEE_SLOT | RANGED_SLOT, 4),
        CreepAction::RangedMassAttack => (RANGED_SLOT, 5),
        CreepAction::RangedAttack(_) => (RANGED_SLOT, 6),
        CreepAction::Attack(_) => (MELEE_SLOT, 7),
        CreepAction::Harvest(_) => (MELEE_SLOT, 8),
        _ => (0, 0),
    }
}

/// Filters a list of creep actions down to the subset that survives official pipeline conflicts.
#[must_use]
pub fn prune_creep_actions(actions: &[CreepAction]) -> Vec<CreepAction> {
    let beats = |(i, a): (usize, &CreepAction), (j, b): (usize, &CreepAction)| {
        let (sa, ra) = creep_action_pipeline(a);
        let (sb, rb) = creep_action_pipeline(b);
        sa & sb != 0 && (rb < ra || (rb == ra && j > i))
    };
    actions
        .iter()
        .enumerate()
        .filter(|a| !actions.iter().enumerate().any(|b| beats(*a, b)))
        .map(|(_, a)| a.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use overtick_types::{CreepAction, Direction, ObjId};

    use super::prune_creep_actions;

    #[test]
    fn prunes_conflicting_slots_by_official_priority() {
        let id = ObjId::from_u64(1);
        let a = CreepAction::Attack(id);
        let h = CreepAction::Heal(id);
        let r = CreepAction::RangedAttack(id);
        let rh = CreepAction::RangedHeal(id);
        let m = CreepAction::RangedMassAttack;
        let d = CreepAction::Dismantle(id);
        let mv = CreepAction::Move(Direction::Top);
        assert_eq!(prune_creep_actions(&[a.clone(), h.clone()]), vec![h.clone()]);
        assert_eq!(prune_creep_actions(&[h.clone(), r.clone()]), vec![h.clone(), r.clone()]);
        assert_eq!(prune_creep_actions(&[a, rh.clone()]), vec![rh.clone()]);
        assert_eq!(prune_creep_actions(&[r, m.clone()]), vec![m]);
        assert_eq!(prune_creep_actions(&[mv.clone(), h.clone(), d]), vec![mv, h]);
    }
}
