use overtick_types::{
    ControllerAction, CreepAction, Direction, LabAction, ObjId, PowerCreepAction, ResourceType,
    RoomAction, SpawnAction, TowerAction, UserId,
};
use rustc_hash::FxHashMap;
use smallvec::SmallVec;
use smol_str::SmolStr;

#[derive(Debug, Clone, Copy)]
pub(crate) enum MoveTarget {
    Dir(Direction),
    Creep(ObjId),
}

#[derive(Debug, Default)]
pub(crate) struct CreepIntentSet {
    pub drop: Option<(ResourceType, Option<u32>)>,
    pub transfer: Option<(ObjId, ResourceType, Option<u32>)>,
    pub withdraw: Option<(ObjId, ResourceType, Option<u32>)>,
    pub pickup: Option<ObjId>,
    pub heal: Option<ObjId>,
    pub ranged_heal: Option<ObjId>,
    pub dismantle: Option<ObjId>,
    pub attack: Option<ObjId>,
    pub harvest: Option<ObjId>,
    pub mv: Option<MoveTarget>,
    pub pull: Option<ObjId>,
    pub repair: Option<ObjId>,
    pub build: Option<ObjId>,
    pub ranged_mass_attack: bool,
    pub ranged_attack: Option<ObjId>,
    pub say: Option<(SmolStr, bool)>,
    pub suicide: bool,
    pub claim_controller: Option<ObjId>,
    pub upgrade_controller: Option<ObjId>,
    pub reserve_controller: Option<ObjId>,
    pub attack_controller: Option<ObjId>,
    pub generate_safe_mode: Option<ObjId>,
    pub sign_controller: Option<(ObjId, SmolStr)>,
}

impl CreepIntentSet {
    pub(crate) fn record(&mut self, action: &CreepAction, redirect_transfer_to_upgrade: bool) {
        match action {
            CreepAction::Drop { resource, amount } => self.drop = Some((*resource, *amount)),
            CreepAction::Transfer { target, resource, amount } => {
                if redirect_transfer_to_upgrade {
                    self.upgrade_controller = Some(*target);
                } else {
                    self.transfer = Some((*target, *resource, *amount));
                }
            }
            CreepAction::Withdraw { target, resource, amount } => {
                self.withdraw = Some((*target, *resource, *amount));
            }
            CreepAction::Pickup(id) => self.pickup = Some(*id),
            CreepAction::Move(dir) => self.mv = Some(MoveTarget::Dir(*dir)),
            CreepAction::MoveToCreep(id) => self.mv = Some(MoveTarget::Creep(*id)),
            CreepAction::Pull(id) => self.pull = Some(*id),
            CreepAction::Say { message, is_public } => {
                self.say = Some((message.clone(), *is_public));
            }
            CreepAction::Suicide => self.suicide = true,
            _ => self.record_combat_or_work(action),
        }
    }

    fn record_combat_or_work(&mut self, action: &CreepAction) {
        match action {
            CreepAction::Heal(id) => self.heal = Some(*id),
            CreepAction::RangedHeal(id) => self.ranged_heal = Some(*id),
            CreepAction::Dismantle(id) => self.dismantle = Some(*id),
            CreepAction::Attack(id) => self.attack = Some(*id),
            CreepAction::Harvest(id) => self.harvest = Some(*id),
            CreepAction::Repair(id) => self.repair = Some(*id),
            CreepAction::Build(id) => self.build = Some(*id),
            CreepAction::RangedMassAttack => self.ranged_mass_attack = true,
            CreepAction::RangedAttack(id) => self.ranged_attack = Some(*id),
            _ => self.record_controller(action),
        }
    }

    fn record_controller(&mut self, action: &CreepAction) {
        match action {
            CreepAction::ClaimController(id) => self.claim_controller = Some(*id),
            CreepAction::UpgradeController(id) => self.upgrade_controller = Some(*id),
            CreepAction::ReserveController(id) => self.reserve_controller = Some(*id),
            CreepAction::AttackController(id) => self.attack_controller = Some(*id),
            CreepAction::GenerateSafeMode(id) => self.generate_safe_mode = Some(*id),
            CreepAction::SignController { target, text } => {
                self.sign_controller = Some((*target, text.clone()));
            }
            _ => {}
        }
    }

    /// Official `@screeps/engine/src/processor/intents/creeps/intents.js` conflict pruning.
    pub(crate) fn allow_ranged_heal(&self) -> bool {
        self.ranged_heal.is_some() && self.heal.is_none()
    }

    pub(crate) fn allow_attack_controller(&self) -> bool {
        self.attack_controller.is_some() && self.heal.is_none() && self.ranged_heal.is_none()
    }

    pub(crate) fn allow_dismantle(&self) -> bool {
        self.dismantle.is_some()
            && self.attack_controller.is_none()
            && self.ranged_heal.is_none()
            && self.heal.is_none()
    }

    pub(crate) fn allow_repair(&self) -> bool {
        self.repair.is_some()
            && self.dismantle.is_none()
            && self.attack_controller.is_none()
            && self.ranged_heal.is_none()
            && self.heal.is_none()
    }

    pub(crate) fn allow_build(&self) -> bool {
        self.build.is_some()
            && self.repair.is_none()
            && self.dismantle.is_none()
            && self.attack_controller.is_none()
            && self.ranged_heal.is_none()
            && self.heal.is_none()
    }

    pub(crate) fn allow_attack(&self) -> bool {
        self.attack.is_some()
            && self.build.is_none()
            && self.repair.is_none()
            && self.dismantle.is_none()
            && self.attack_controller.is_none()
            && self.ranged_heal.is_none()
            && self.heal.is_none()
    }

    pub(crate) fn allow_harvest(&self) -> bool {
        self.harvest.is_some()
            && self.attack.is_none()
            && self.build.is_none()
            && self.repair.is_none()
            && self.dismantle.is_none()
            && self.attack_controller.is_none()
            && self.ranged_heal.is_none()
            && self.heal.is_none()
    }

    pub(crate) fn allow_ranged_mass_attack(&self) -> bool {
        self.ranged_mass_attack
            && self.build.is_none()
            && self.repair.is_none()
            && self.ranged_heal.is_none()
    }

    pub(crate) fn allow_ranged_attack(&self) -> bool {
        self.ranged_attack.is_some()
            && !self.ranged_mass_attack
            && self.build.is_none()
            && self.repair.is_none()
            && self.ranged_heal.is_none()
    }
}

#[derive(Debug, Default)]
pub(crate) struct SpawnIntentSet {
    pub create_creep: Option<SpawnAction>,
    pub renew_creep: Option<ObjId>,
    pub recycle_creep: Option<ObjId>,
    pub cancel_spawning: bool,
    pub set_directions: Option<SmallVec<[Direction; 8]>>,
}

impl SpawnIntentSet {
    pub(crate) fn record(&mut self, action: &SpawnAction) {
        match action {
            SpawnAction::SpawnCreep { .. } => self.create_creep = Some(action.clone()),
            SpawnAction::RenewCreep(id) => self.renew_creep = Some(*id),
            SpawnAction::RecycleCreep(id) => self.recycle_creep = Some(*id),
            SpawnAction::CancelSpawning => self.cancel_spawning = true,
            SpawnAction::SetDirections(dirs) => self.set_directions = Some(dirs.clone()),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct TowerIntentSet {
    pub heal: Option<ObjId>,
    pub repair: Option<ObjId>,
    pub attack: Option<ObjId>,
}

impl TowerIntentSet {
    pub(crate) fn record(&mut self, action: &TowerAction) {
        match *action {
            TowerAction::Heal(id) => self.heal = Some(id),
            TowerAction::Repair(id) => self.repair = Some(id),
            TowerAction::Attack(id) => self.attack = Some(id),
        }
    }

    /// Official `towers/intents.js` priority: heal > repair > attack.
    pub(crate) fn chosen(&self) -> Option<TowerAction> {
        if let Some(id) = self.heal {
            Some(TowerAction::Heal(id))
        } else if let Some(id) = self.repair {
            Some(TowerAction::Repair(id))
        } else {
            self.attack.map(TowerAction::Attack)
        }
    }
}

#[derive(Debug)]
pub(crate) struct OrderedActorMap<V> {
    pub order: Vec<ObjId>,
    pub map: FxHashMap<ObjId, V>,
}

impl<V> Default for OrderedActorMap<V> {
    fn default() -> Self {
        Self { order: Vec::new(), map: FxHashMap::default() }
    }
}

impl<V> OrderedActorMap<V> {
    pub(crate) fn insert(&mut self, actor: ObjId, value: V) {
        if !self.map.contains_key(&actor) {
            self.order.push(actor);
        }
        self.map.insert(actor, value);
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (ObjId, &V)> {
        self.order.iter().filter_map(|id| self.map.get(id).map(|v| (*id, v)))
    }
}

#[derive(Debug, Default)]
pub(crate) struct LabIntentSet {
    pub boost: Option<(ObjId, Option<u8>)>,
    pub unboost: Option<ObjId>,
    pub run_reaction: Option<(ObjId, ObjId)>,
    pub reverse_reaction: Option<(ObjId, ObjId)>,
}

impl LabIntentSet {
    pub(crate) fn record(&mut self, action: &LabAction) {
        match *action {
            LabAction::BoostCreep { target, body_parts_count } => {
                self.boost = Some((target, body_parts_count));
            }
            LabAction::UnboostCreep(target) => self.unboost = Some(target),
            LabAction::RunReaction { lab1, lab2 } => self.run_reaction = Some((lab1, lab2)),
            LabAction::ReverseReaction { lab1, lab2 } => {
                self.reverse_reaction = Some((lab1, lab2));
            }
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct ControllerIntentSet {
    pub unclaim: bool,
    pub activate_safe_mode: bool,
}

impl ControllerIntentSet {
    pub(crate) fn record(&mut self, action: &ControllerAction) {
        match action {
            ControllerAction::Unclaim => self.unclaim = true,
            ControllerAction::ActivateSafeMode => self.activate_safe_mode = true,
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct PowerCreepIntentSet {
    pub move_dir: Option<Direction>,
    pub use_power: Option<(overtick_types::PowerId, Option<ObjId>)>,
    pub withdraw: Option<(ObjId, ResourceType, Option<u32>)>,
    pub transfer: Option<(ObjId, ResourceType, Option<u32>)>,
    pub say: Option<(SmolStr, bool)>,
    pub drop: Option<(ResourceType, Option<u32>)>,
    pub pickup: Option<ObjId>,
    pub enable_room: Option<ObjId>,
    pub renew: Option<ObjId>,
}

impl PowerCreepIntentSet {
    pub(crate) fn record(&mut self, action: &PowerCreepAction) {
        match action {
            PowerCreepAction::Move(dir) => self.move_dir = Some(*dir),
            PowerCreepAction::UsePower { power, target } => {
                self.use_power = Some((*power, *target))
            }
            PowerCreepAction::Withdraw { target, resource, amount } => {
                self.withdraw = Some((*target, *resource, *amount));
            }
            PowerCreepAction::Transfer { target, resource, amount } => {
                self.transfer = Some((*target, *resource, *amount));
            }
            PowerCreepAction::Say { message, is_public } => {
                self.say = Some((message.clone(), *is_public));
            }
            PowerCreepAction::Drop { resource, amount } => self.drop = Some((*resource, *amount)),
            PowerCreepAction::Pickup(id) => self.pickup = Some(*id),
            PowerCreepAction::EnableRoom(id) => self.enable_room = Some(*id),
            PowerCreepAction::Renew(id) => self.renew = Some(*id),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct RoomIntentTable {
    pub creep_order: Vec<ObjId>,
    pub creeps: FxHashMap<ObjId, CreepIntentSet>,
    pub spawn_order: Vec<ObjId>,
    pub spawns: FxHashMap<ObjId, SpawnIntentSet>,
    pub tower_order: Vec<ObjId>,
    pub towers: FxHashMap<ObjId, TowerIntentSet>,
    pub labs: OrderedActorMap<LabIntentSet>,
    pub controllers: OrderedActorMap<ControllerIntentSet>,
    pub room_actions: Vec<(UserId, RoomAction)>,
    pub link_transfers: OrderedActorMap<(ObjId, Option<u32>)>,
    pub terminal_sends: OrderedActorMap<(ResourceType, u32, overtick_types::RoomName)>,
    pub observe_rooms: OrderedActorMap<overtick_types::RoomName>,
    pub power_spawns: OrderedActorMap<()>,
    pub nuke_launches: OrderedActorMap<(overtick_types::RoomName, overtick_types::Pos)>,
    pub factory_produces: OrderedActorMap<ResourceType>,
    pub rampart_public: OrderedActorMap<bool>,
    pub power_creeps: OrderedActorMap<PowerCreepIntentSet>,
}

impl RoomIntentTable {
    pub(crate) fn record_creep(
        &mut self,
        actor: ObjId,
        action: &CreepAction,
        redirect_transfer_to_upgrade: bool,
    ) {
        if !self.creeps.contains_key(&actor) {
            self.creep_order.push(actor);
        }
        self.creeps.entry(actor).or_default().record(action, redirect_transfer_to_upgrade);
    }

    pub(crate) fn record_spawn(&mut self, actor: ObjId, action: &SpawnAction) {
        if !self.spawns.contains_key(&actor) {
            self.spawn_order.push(actor);
        }
        self.spawns.entry(actor).or_default().record(action);
    }

    pub(crate) fn record_tower(&mut self, actor: ObjId, action: &TowerAction) {
        if !self.towers.contains_key(&actor) {
            self.tower_order.push(actor);
        }
        self.towers.entry(actor).or_default().record(action);
    }

    pub(crate) fn record_lab(&mut self, actor: ObjId, action: &LabAction) {
        if !self.labs.map.contains_key(&actor) {
            self.labs.order.push(actor);
        }
        self.labs.map.entry(actor).or_default().record(action);
    }

    pub(crate) fn record_controller(&mut self, actor: ObjId, action: &ControllerAction) {
        if !self.controllers.map.contains_key(&actor) {
            self.controllers.order.push(actor);
        }
        self.controllers.map.entry(actor).or_default().record(action);
    }

    pub(crate) fn record_power_creep(&mut self, actor: ObjId, action: &PowerCreepAction) {
        if !self.power_creeps.map.contains_key(&actor) {
            self.power_creeps.order.push(actor);
        }
        self.power_creeps.map.entry(actor).or_default().record(action);
    }
}
