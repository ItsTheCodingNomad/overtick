use overtick_types::{CreepAction, Direction, ObjId, ResourceType, SpawnAction};
use rustc_hash::FxHashMap;
use smol_str::SmolStr;

#[derive(Debug, Default)]
pub(crate) struct CreepIntentSet {
    pub drop: Option<(ResourceType, Option<u32>)>,
    pub heal: Option<ObjId>,
    pub ranged_heal: Option<ObjId>,
    pub attack: Option<ObjId>,
    pub harvest: Option<ObjId>,
    pub mv: Option<Direction>,
    pub ranged_mass_attack: bool,
    pub ranged_attack: Option<ObjId>,
    pub say: Option<(SmolStr, bool)>,
    pub suicide: bool,
}

impl CreepIntentSet {
    pub(crate) fn record(&mut self, action: &CreepAction) {
        match action {
            CreepAction::Drop { resource, amount } => self.drop = Some((*resource, *amount)),
            CreepAction::Heal(id) => self.heal = Some(*id),
            CreepAction::RangedHeal(id) => self.ranged_heal = Some(*id),
            CreepAction::Attack(id) => self.attack = Some(*id),
            CreepAction::Harvest(id) => self.harvest = Some(*id),
            CreepAction::Move(dir) => self.mv = Some(*dir),
            CreepAction::RangedMassAttack => self.ranged_mass_attack = true,
            CreepAction::RangedAttack(id) => self.ranged_attack = Some(*id),
            CreepAction::Say { message, is_public } => {
                self.say = Some((message.clone(), *is_public));
            }
            CreepAction::Suicide => self.suicide = true,
            CreepAction::Pickup(_)
            | CreepAction::Transfer { .. }
            | CreepAction::Withdraw { .. } => {}
        }
    }

    /// Official `@screeps/engine/src/processor/intents/creeps/intents.js` conflict pruning.
    pub(crate) fn allow_ranged_heal(&self) -> bool {
        self.ranged_heal.is_some() && self.heal.is_none()
    }

    pub(crate) fn allow_attack(&self) -> bool {
        self.attack.is_some() && self.heal.is_none() && self.ranged_heal.is_none()
    }

    pub(crate) fn allow_harvest(&self) -> bool {
        self.harvest.is_some()
            && self.attack.is_none()
            && self.heal.is_none()
            && self.ranged_heal.is_none()
    }

    pub(crate) fn allow_ranged_mass_attack(&self) -> bool {
        self.ranged_mass_attack && self.ranged_heal.is_none()
    }

    pub(crate) fn allow_ranged_attack(&self) -> bool {
        self.ranged_attack.is_some() && !self.ranged_mass_attack && self.ranged_heal.is_none()
    }
}

#[derive(Debug, Default)]
pub(crate) struct SpawnIntentSet {
    pub create_creep: Option<SpawnAction>,
    pub cancel_spawning: bool,
}

impl SpawnIntentSet {
    pub(crate) fn record(&mut self, action: &SpawnAction) {
        match action {
            SpawnAction::SpawnCreep { .. } => self.create_creep = Some(action.clone()),
            SpawnAction::CancelSpawning => self.cancel_spawning = true,
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct RoomIntentTable {
    pub creep_order: Vec<ObjId>,
    pub creeps: FxHashMap<ObjId, CreepIntentSet>,
    pub spawn_order: Vec<ObjId>,
    pub spawns: FxHashMap<ObjId, SpawnIntentSet>,
}

impl RoomIntentTable {
    pub(crate) fn record_creep(&mut self, actor: ObjId, action: &CreepAction) {
        if !self.creeps.contains_key(&actor) {
            self.creep_order.push(actor);
        }
        self.creeps.entry(actor).or_default().record(action);
    }

    pub(crate) fn record_spawn(&mut self, actor: ObjId, action: &SpawnAction) {
        if !self.spawns.contains_key(&actor) {
            self.spawn_order.push(actor);
        }
        self.spawns.entry(actor).or_default().record(action);
    }
}
