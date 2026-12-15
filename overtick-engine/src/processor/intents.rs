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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DispatchEntry {
    Creep(ObjId),
    PowerCreep(ObjId),
    Spawn(ObjId),
    Tower(ObjId),
    Lab(ObjId),
    Controller(ObjId),
    Link(ObjId),
    Terminal(ObjId),
    Observer(ObjId),
    PowerSpawn(ObjId),
    Nuker(ObjId),
    Factory(ObjId),
    Rampart(ObjId),
    InvaderCore(ObjId),
    Room(UserId),
}

#[derive(Debug, Default)]
pub(crate) struct LabIntentSet {
    pub boost: Option<(ObjId, Option<i8>)>,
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
    pub mv: Option<MoveTarget>,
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
            PowerCreepAction::Move(dir) => self.mv = Some(MoveTarget::Dir(*dir)),
            PowerCreepAction::MoveToCreep(id) => self.mv = Some(MoveTarget::Creep(*id)),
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
    // Official `processor.js` executes intents per user in first-seen actor insertion order.
    pub user_order: Vec<UserId>,
    pub user_dispatch: FxHashMap<UserId, Vec<DispatchEntry>>,
    pub creeps: FxHashMap<ObjId, CreepIntentSet>,
    pub spawns: FxHashMap<ObjId, SpawnIntentSet>,
    pub towers: FxHashMap<ObjId, TowerIntentSet>,
    pub labs: FxHashMap<ObjId, LabIntentSet>,
    pub controllers: FxHashMap<ObjId, ControllerIntentSet>,
    pub room_actions: FxHashMap<UserId, Vec<RoomAction>>,
    pub link_transfers: FxHashMap<ObjId, (ObjId, Option<u32>)>,
    pub terminal_sends:
        FxHashMap<ObjId, (ResourceType, u32, overtick_types::RoomName, Option<SmolStr>)>,
    pub observe_rooms: FxHashMap<ObjId, overtick_types::RoomName>,
    pub power_spawns: FxHashMap<ObjId, ()>,
    pub nuke_launches: FxHashMap<ObjId, (overtick_types::RoomName, overtick_types::Pos)>,
    pub factory_produces: FxHashMap<ObjId, ResourceType>,
    pub rampart_public: FxHashMap<ObjId, bool>,
    pub power_creeps: FxHashMap<ObjId, PowerCreepIntentSet>,
}

impl RoomIntentTable {
    fn push_dispatch(&mut self, user: UserId, entry: DispatchEntry) {
        if !self.user_dispatch.contains_key(&user) {
            self.user_order.push(user);
        }
        self.user_dispatch.entry(user).or_default().push(entry);
    }

    pub(crate) fn record_creep(
        &mut self,
        user: UserId,
        actor: ObjId,
        action: &CreepAction,
        redirect_transfer_to_upgrade: bool,
    ) {
        if !self.creeps.contains_key(&actor) {
            self.push_dispatch(user, DispatchEntry::Creep(actor));
        }
        self.creeps.entry(actor).or_default().record(action, redirect_transfer_to_upgrade);
    }

    pub(crate) fn record_spawn(&mut self, user: UserId, actor: ObjId, action: &SpawnAction) {
        if !self.spawns.contains_key(&actor) {
            self.push_dispatch(user, DispatchEntry::Spawn(actor));
        }
        self.spawns.entry(actor).or_default().record(action);
    }

    pub(crate) fn record_tower(&mut self, user: UserId, actor: ObjId, action: &TowerAction) {
        if !self.towers.contains_key(&actor) {
            self.push_dispatch(user, DispatchEntry::Tower(actor));
        }
        self.towers.entry(actor).or_default().record(action);
    }

    pub(crate) fn record_lab(&mut self, user: UserId, actor: ObjId, action: &LabAction) {
        if !self.labs.contains_key(&actor) {
            self.push_dispatch(user, DispatchEntry::Lab(actor));
        }
        self.labs.entry(actor).or_default().record(action);
    }

    pub(crate) fn record_controller(
        &mut self,
        user: UserId,
        actor: ObjId,
        action: &ControllerAction,
    ) {
        if !self.controllers.contains_key(&actor) {
            self.push_dispatch(user, DispatchEntry::Controller(actor));
        }
        self.controllers.entry(actor).or_default().record(action);
    }

    pub(crate) fn record_power_creep(
        &mut self,
        user: UserId,
        actor: ObjId,
        action: &PowerCreepAction,
    ) {
        if !self.power_creeps.contains_key(&actor) {
            self.push_dispatch(user, DispatchEntry::PowerCreep(actor));
        }
        self.power_creeps.entry(actor).or_default().record(action);
    }

    pub(crate) fn record_link_transfer(
        &mut self,
        user: UserId,
        actor: ObjId,
        target: ObjId,
        amount: Option<u32>,
    ) {
        if !self.link_transfers.contains_key(&actor) {
            self.push_dispatch(user, DispatchEntry::Link(actor));
        }
        self.link_transfers.insert(actor, (target, amount));
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record_terminal_send(
        &mut self,
        user: UserId,
        actor: ObjId,
        resource: ResourceType,
        amount: u32,
        target_room: overtick_types::RoomName,
        description: Option<SmolStr>,
    ) {
        if !self.terminal_sends.contains_key(&actor) {
            self.push_dispatch(user, DispatchEntry::Terminal(actor));
        }
        self.terminal_sends.insert(actor, (resource, amount, target_room, description));
    }

    pub(crate) fn record_observe_room(
        &mut self,
        user: UserId,
        actor: ObjId,
        target_room: overtick_types::RoomName,
    ) {
        if !self.observe_rooms.contains_key(&actor) {
            self.push_dispatch(user, DispatchEntry::Observer(actor));
        }
        self.observe_rooms.insert(actor, target_room);
    }

    pub(crate) fn record_process_power(&mut self, user: UserId, actor: ObjId) {
        if !self.power_spawns.contains_key(&actor) {
            self.push_dispatch(user, DispatchEntry::PowerSpawn(actor));
        }
        self.power_spawns.insert(actor, ());
    }

    pub(crate) fn record_launch_nuke(
        &mut self,
        user: UserId,
        actor: ObjId,
        target_room: overtick_types::RoomName,
        target_pos: overtick_types::Pos,
    ) {
        if !self.nuke_launches.contains_key(&actor) {
            self.push_dispatch(user, DispatchEntry::Nuker(actor));
        }
        self.nuke_launches.insert(actor, (target_room, target_pos));
    }

    pub(crate) fn record_factory_produce(
        &mut self,
        user: UserId,
        actor: ObjId,
        resource: ResourceType,
    ) {
        if !self.factory_produces.contains_key(&actor) {
            self.push_dispatch(user, DispatchEntry::Factory(actor));
        }
        self.factory_produces.insert(actor, resource);
    }

    pub(crate) fn record_rampart_public(&mut self, user: UserId, actor: ObjId, is_public: bool) {
        if !self.rampart_public.contains_key(&actor) {
            self.push_dispatch(user, DispatchEntry::Rampart(actor));
        }
        self.rampart_public.insert(actor, is_public);
    }

    pub(crate) fn record_invader_core(&mut self, user: UserId, actor: ObjId) {
        self.push_dispatch(user, DispatchEntry::InvaderCore(actor));
    }

    pub(crate) fn record_room_action(&mut self, user: UserId, action: RoomAction) {
        if !self.room_actions.contains_key(&user) {
            self.push_dispatch(user, DispatchEntry::Room(user));
        }
        self.room_actions.entry(user).or_default().push(action);
    }
}
