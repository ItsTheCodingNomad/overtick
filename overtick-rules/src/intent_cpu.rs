use std::collections::HashSet;

use overtick_types::{
    ControllerAction, CreepAction, Intent, LabAction, ObjId, PowerCreepAction, SpawnAction,
    TowerAction, constants::INTENT_CPU_COST,
};

/// Official runtime `intents` CPU: per-object intents replace each other and
/// `say`/`pull` are free; room and global pushes are charged each time.
#[derive(Debug, Default)]
pub struct IntentCpu {
    running: f64,
    slots: HashSet<(ObjId, &'static str)>,
    pushes: u32,
}

impl IntentCpu {
    pub fn charge(&mut self, intent: &Intent) {
        match intent_cpu_slot(intent) {
            Some((_, "say" | "pull")) => {}
            Some(key) => {
                if self.slots.insert(key) {
                    self.running += INTENT_CPU_COST;
                }
            }
            None => self.charge_push(),
        }
    }

    pub fn charge_push(&mut self) {
        self.pushes += 1;
        self.running += INTENT_CPU_COST;
    }

    /// `Game.cpu.getUsed()` share, refunds included (runtime.js).
    #[must_use]
    pub const fn running(&self) -> f64 {
        self.running
    }

    /// `intents.remove` refunds even free methods.
    pub fn refund(&mut self, actor: ObjId, name: &'static str) {
        self.slots.remove(&(actor, name));
        self.running -= INTENT_CPU_COST;
    }

    /// Bucket charge: intents still standing at tick end (make.js `intentsCount`).
    #[must_use]
    pub fn billed(&self) -> f64 {
        (self.slots.len() + self.pushes as usize) as f64 * INTENT_CPU_COST
    }
}

/// Official `intents.set(id, name)` key; `None` for `push`/`pushByName` intents.
#[must_use]
pub fn intent_cpu_slot(intent: &Intent) -> Option<(ObjId, &'static str)> {
    let (actor, name) = match intent {
        Intent::Creep { actor, action } => (*actor, creep_action_name(action)),
        Intent::PowerCreep { actor, action } => (*actor, power_creep_action_name(action)),
        Intent::Spawn { actor, action } => (
            *actor,
            match action {
                SpawnAction::SpawnCreep { .. } => "createCreep",
                SpawnAction::RenewCreep(_) => "renewCreep",
                SpawnAction::RecycleCreep(_) => "recycleCreep",
                SpawnAction::CancelSpawning => "cancelSpawning",
                SpawnAction::SetDirections(_) => "setSpawnDirections",
            },
        ),
        Intent::Tower { actor, action } => (
            *actor,
            match action {
                TowerAction::Attack(_) => "attack",
                TowerAction::Heal(_) => "heal",
                TowerAction::Repair(_) => "repair",
            },
        ),
        Intent::Lab { actor, action } => (
            *actor,
            match action {
                LabAction::RunReaction { .. } => "runReaction",
                LabAction::ReverseReaction { .. } => "reverseReaction",
                LabAction::BoostCreep { .. } => "boostCreep",
                LabAction::UnboostCreep(_) => "unboostCreep",
            },
        ),
        Intent::Controller { actor, action } => (
            *actor,
            match action {
                ControllerAction::Unclaim => "unclaim",
                ControllerAction::ActivateSafeMode => "activateSafeMode",
            },
        ),
        Intent::LinkTransfer { actor, .. } => (*actor, "transfer"),
        Intent::TerminalSend { actor, .. } => (*actor, "send"),
        Intent::ObserveRoom { actor, .. } => (*actor, "observeRoom"),
        Intent::ProcessPower { actor } => (*actor, "processPower"),
        Intent::LaunchNuke { actor, .. } => (*actor, "launchNuke"),
        Intent::FactoryProduce { actor, .. } => (*actor, "produce"),
        Intent::SetPublic { actor, .. } => (*actor, "setPublic"),
        Intent::Room(_) => return None,
    };
    Some((actor, name))
}

#[must_use]
pub const fn creep_action_name(action: &CreepAction) -> &'static str {
    match action {
        CreepAction::Move(_) | CreepAction::MoveToCreep(_) => "move",
        CreepAction::Pull(_) => "pull",
        CreepAction::Harvest(_) => "harvest",
        CreepAction::Attack(_) => "attack",
        CreepAction::RangedAttack(_) => "rangedAttack",
        CreepAction::RangedMassAttack => "rangedMassAttack",
        CreepAction::Heal(_) => "heal",
        CreepAction::RangedHeal(_) => "rangedHeal",
        CreepAction::Build(_) => "build",
        CreepAction::Repair(_) => "repair",
        CreepAction::Dismantle(_) => "dismantle",
        CreepAction::Transfer { .. } => "transfer",
        CreepAction::Withdraw { .. } => "withdraw",
        CreepAction::Drop { .. } => "drop",
        CreepAction::Pickup(_) => "pickup",
        CreepAction::UpgradeController(_) => "upgradeController",
        CreepAction::ClaimController(_) => "claimController",
        CreepAction::ReserveController(_) => "reserveController",
        CreepAction::AttackController(_) => "attackController",
        CreepAction::SignController { .. } => "signController",
        CreepAction::GenerateSafeMode(_) => "generateSafeMode",
        CreepAction::Say { .. } => "say",
        CreepAction::Suicide => "suicide",
    }
}

#[must_use]
pub const fn power_creep_action_name(action: &PowerCreepAction) -> &'static str {
    match action {
        PowerCreepAction::Move(_) | PowerCreepAction::MoveToCreep(_) => "move",
        PowerCreepAction::UsePower { .. } => "usePower",
        PowerCreepAction::EnableRoom(_) => "enableRoom",
        PowerCreepAction::Renew(_) => "renew",
        PowerCreepAction::Transfer { .. } => "transfer",
        PowerCreepAction::Withdraw { .. } => "withdraw",
        PowerCreepAction::Drop { .. } => "drop",
        PowerCreepAction::Pickup(_) => "pickup",
        PowerCreepAction::Say { .. } => "say",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_and_free_intents_are_not_charged() {
        let creep = |action| Intent::Creep { actor: ObjId::from_u64(1), action };
        let mut cpu = IntentCpu::default();
        cpu.charge(&creep(CreepAction::Say { message: "hi".into(), is_public: true }));
        assert!(cpu.billed().abs() < 1e-9);
        cpu.charge(&creep(CreepAction::RangedMassAttack));
        cpu.charge(&creep(CreepAction::RangedMassAttack));
        cpu.charge_push();
        cpu.charge_push();
        assert!((cpu.billed() - 3.0 * INTENT_CPU_COST).abs() < 1e-9);
        assert!((cpu.running() - cpu.billed()).abs() < 1e-9);
    }
}
