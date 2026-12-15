use std::borrow::Cow;

use overtick_pathfinder::{
    CostMatrix, Goal, RoomDecision, SearchOpts, SearchResult, TerrainProvider, WorldPos,
};
use overtick_types::{
    BodyPartType, Color, ConstructionSite, Creep, CreepAction, Direction, ErrorCode, Flag,
    FlagAction, GlobalIntent, Intent, MarketAction, MarketHistoryEntry, MarketOrder,
    MarketTransaction, ObjId, OrderType, Pos, PowerClass, PowerCreepAccount, PowerCreepAction,
    PowerCreepGlobalAction, PowerId, ResourceType, RoomAction, RoomName, RoomState, RoomStatusInfo,
    Source, SpawnAction, Structure, StructureType, Terrain, TowerAction, UserId, UserState,
    constants::gcl_level,
};
use smallvec::SmallVec;
use smol_str::SmolStr;

/// Runtime bridge implemented by both zero-copy Native host and Wasm32 guest ABI.
pub trait HostBackend {
    fn time(&self) -> u32;
    fn user_id(&self) -> UserId;
    fn user(&self) -> Option<&UserState>;
    fn room_names(&self) -> Vec<RoomName>;
    fn room(&self, name: RoomName) -> Option<&RoomState>;
    fn terrain(&self, room: RoomName) -> Option<Cow<'_, Terrain>>;
    fn has_terminal_connection(&self, _from: RoomName, _to: RoomName) -> bool {
        true
    }
    fn market_orders(&self) -> Vec<MarketOrder> {
        Vec::new()
    }
    fn flags(&self) -> Vec<Flag> {
        Vec::new()
    }
    fn power_creeps(&self) -> Vec<PowerCreepAccount> {
        Vec::new()
    }
    fn transactions(&self) -> Vec<MarketTransaction> {
        Vec::new()
    }
    fn room_status(&self, _room: RoomName) -> Option<RoomStatusInfo> {
        None
    }
    fn my_construction_sites(&self) -> Vec<(RoomName, ConstructionSite)> {
        Vec::new()
    }
    fn market_history(&self) -> Vec<MarketHistoryEntry> {
        Vec::new()
    }
    fn username(&self, _user: UserId) -> Option<SmolStr> {
        None
    }
    fn season12_score(&self) -> u64 {
        0
    }
    fn submit_intent(&mut self, room: RoomName, intent: Intent) -> Result<(), ErrorCode>;
    fn submit_global(&mut self, _intent: GlobalIntent) -> Result<(), ErrorCode> {
        Err(ErrorCode::InvalidArgs)
    }
    fn raw_memory(&self) -> Cow<'_, [u8]>;
    fn set_raw_memory(&mut self, bytes: &[u8]) -> Result<(), ErrorCode>;
    fn cpu_used(&self) -> f64;
    fn log(&mut self, message: &str);
}

struct BackendTerrain<'a>(&'a dyn HostBackend);

impl TerrainProvider for BackendTerrain<'_> {
    fn terrain(&self, room: RoomName) -> Option<Cow<'_, Terrain>> {
        self.0.terrain(room)
    }
}

/// High-level per-tick context passed to every `SdkBot`.
pub struct GameCtx<'a> {
    backend: &'a mut dyn HostBackend,
}

impl std::fmt::Debug for GameCtx<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GameCtx")
            .field("time", &self.backend.time())
            .field("user", &self.backend.user_id())
            .field("cpu_used", &self.backend.cpu_used())
            .finish()
    }
}

impl<'a> GameCtx<'a> {
    pub fn new(backend: &'a mut dyn HostBackend) -> Self {
        Self { backend }
    }

    #[must_use]
    pub fn time(&self) -> u32 {
        self.backend.time()
    }

    #[must_use]
    pub fn user_id(&self) -> UserId {
        self.backend.user_id()
    }

    #[must_use]
    pub fn user(&self) -> Option<&UserState> {
        self.backend.user()
    }

    #[must_use]
    pub fn gcl_level(&self) -> u32 {
        self.backend.user().map_or(1, |u| gcl_level(u.gcl))
    }

    #[must_use]
    pub fn raw_memory(&self) -> Cow<'_, [u8]> {
        self.backend.raw_memory()
    }

    pub fn set_raw_memory(&mut self, bytes: &[u8]) -> Result<(), ErrorCode> {
        self.backend.set_raw_memory(bytes)
    }

    #[must_use]
    pub fn cpu_used(&self) -> f64 {
        self.backend.cpu_used()
    }

    pub fn log(&mut self, message: &str) {
        self.backend.log(message);
    }

    #[must_use]
    pub fn room_names(&self) -> Vec<RoomName> {
        self.backend.room_names()
    }

    #[must_use]
    pub fn room(&self, name: RoomName) -> Option<&RoomState> {
        self.backend.room(name)
    }

    #[must_use]
    pub fn terrain(&self, room: RoomName) -> Option<Cow<'_, Terrain>> {
        self.backend.terrain(room)
    }

    #[must_use]
    pub fn has_terminal_connection(&self, from: RoomName, to: RoomName) -> bool {
        self.backend.has_terminal_connection(from, to)
    }

    fn collect_from_rooms<'r, T>(
        &'r self,
        mut f: impl FnMut(RoomName, &'r RoomState, &mut Vec<(RoomName, T)>),
    ) -> Vec<(RoomName, T)> {
        let mut out = Vec::new();
        for name in self.backend.room_names() {
            if let Some(room) = self.backend.room(name) {
                f(name, room, &mut out);
            }
        }
        out
    }

    #[must_use]
    pub fn my_creeps(&self) -> Vec<(RoomName, &Creep)> {
        let user = self.user_id();
        self.collect_from_rooms(|name, room, out| {
            out.extend(room.creeps.iter().filter(|c| c.owner == user).map(|c| (name, c)));
        })
    }

    #[must_use]
    pub fn my_spawns(&self) -> Vec<(RoomName, &Structure)> {
        let user = self.user_id();
        self.collect_from_rooms(|name, room, out| {
            out.extend(
                room.structures
                    .iter()
                    .filter(|s| s.owner == Some(user) && s.structure_type() == StructureType::Spawn)
                    .map(|s| (name, s)),
            );
        })
    }

    #[must_use]
    pub fn sources(&self, room: RoomName) -> &[Source] {
        self.backend.room(room).map_or(&[], |r| r.sources.as_slice())
    }

    #[must_use]
    pub fn controller(&self, room: RoomName) -> Option<&Structure> {
        self.backend.room(room).and_then(RoomState::controller)
    }

    pub fn pathfind<'m>(
        &self,
        origin: WorldPos,
        goals: &[Goal],
        opts: &SearchOpts,
        room_callback: impl FnMut(RoomName) -> RoomDecision<'m>,
    ) -> SearchResult {
        let provider = BackendTerrain(self.backend);
        overtick_pathfinder::search(origin, goals, opts, &provider, room_callback)
    }

    pub fn submit(&mut self, room: RoomName, intent: Intent) -> Result<(), ErrorCode> {
        self.backend.submit_intent(room, intent)
    }

    #[must_use]
    pub fn market_orders(&self) -> Vec<MarketOrder> {
        self.backend.market_orders()
    }

    #[must_use]
    pub fn power_creeps(&self) -> Vec<PowerCreepAccount> {
        self.backend.power_creeps()
    }

    #[must_use]
    pub fn transactions(&self) -> Vec<MarketTransaction> {
        self.backend.transactions()
    }

    #[must_use]
    pub fn room_status(&self, room: RoomName) -> Option<RoomStatusInfo> {
        self.backend.room_status(room)
    }

    #[must_use]
    pub fn my_construction_sites(&self) -> Vec<(RoomName, ConstructionSite)> {
        self.backend.my_construction_sites()
    }

    #[must_use]
    pub fn market_history(&self) -> Vec<MarketHistoryEntry> {
        self.backend.market_history()
    }

    #[must_use]
    pub fn username(&self, user: UserId) -> Option<SmolStr> {
        self.backend.username(user)
    }

    #[must_use]
    pub fn season12_score(&self) -> u64 {
        self.backend.season12_score()
    }

    pub fn submit_global(&mut self, intent: GlobalIntent) -> Result<(), ErrorCode> {
        self.backend.submit_global(intent)
    }

    pub fn market_create_order(
        &mut self,
        order_type: OrderType,
        resource_type: ResourceType,
        price_milli: u64,
        total_amount: u32,
        room_name: impl Into<Option<RoomName>>,
    ) -> Result<(), ErrorCode> {
        self.submit_global(GlobalIntent::Market(MarketAction::CreateOrder {
            order_type,
            resource_type,
            price_milli,
            total_amount,
            room_name: room_name.into(),
        }))
    }

    pub fn market_cancel_order(&mut self, order_id: ObjId) -> Result<(), ErrorCode> {
        self.submit_global(GlobalIntent::Market(MarketAction::CancelOrder(order_id)))
    }

    pub fn market_change_order_price(
        &mut self,
        order_id: ObjId,
        new_price_milli: u64,
    ) -> Result<(), ErrorCode> {
        self.submit_global(GlobalIntent::Market(MarketAction::ChangeOrderPrice {
            order_id,
            new_price_milli,
        }))
    }

    pub fn market_extend_order(
        &mut self,
        order_id: ObjId,
        add_amount: u32,
    ) -> Result<(), ErrorCode> {
        self.submit_global(GlobalIntent::Market(MarketAction::ExtendOrder { order_id, add_amount }))
    }

    pub fn market_deal(
        &mut self,
        order_id: ObjId,
        amount: u32,
        target_room: impl Into<Option<RoomName>>,
    ) -> Result<(), ErrorCode> {
        self.submit_global(GlobalIntent::Market(MarketAction::Deal {
            order_id,
            amount,
            target_room: target_room.into(),
        }))
    }

    pub fn power_creep_create(
        &mut self,
        name: impl Into<SmolStr>,
        class: PowerClass,
    ) -> Result<(), ErrorCode> {
        self.submit_global(GlobalIntent::PowerCreep(PowerCreepGlobalAction::Create {
            name: name.into(),
            class,
        }))
    }

    pub fn power_creep_upgrade(&mut self, id: ObjId, power: PowerId) -> Result<(), ErrorCode> {
        self.submit_global(GlobalIntent::PowerCreep(PowerCreepGlobalAction::Upgrade { id, power }))
    }

    pub fn power_creep_spawn(
        &mut self,
        name: impl Into<SmolStr>,
        power_spawn_id: ObjId,
        room: RoomName,
    ) -> Result<(), ErrorCode> {
        self.submit_global(GlobalIntent::PowerCreep(PowerCreepGlobalAction::Spawn {
            name: name.into(),
            power_spawn_id,
            room,
        }))
    }

    pub fn power_creep_enable_room(
        &mut self,
        room: RoomName,
        actor: ObjId,
        controller: ObjId,
    ) -> Result<(), ErrorCode> {
        self.submit(
            room,
            Intent::PowerCreep { actor, action: PowerCreepAction::EnableRoom(controller) },
        )
    }

    pub fn power_creep_renew(
        &mut self,
        room: RoomName,
        actor: ObjId,
        target: ObjId,
    ) -> Result<(), ErrorCode> {
        self.submit(room, Intent::PowerCreep { actor, action: PowerCreepAction::Renew(target) })
    }

    pub fn power_creep_use_power(
        &mut self,
        room: RoomName,
        actor: ObjId,
        power: PowerId,
        target: Option<ObjId>,
    ) -> Result<(), ErrorCode> {
        self.submit(
            room,
            Intent::PowerCreep { actor, action: PowerCreepAction::UsePower { power, target } },
        )
    }

    pub fn power_creep_suicide(&mut self, id: ObjId) -> Result<(), ErrorCode> {
        self.submit_global(GlobalIntent::PowerCreep(PowerCreepGlobalAction::Suicide(id)))
    }

    pub fn power_creep_delete(&mut self, id: ObjId) -> Result<(), ErrorCode> {
        self.submit_global(GlobalIntent::PowerCreep(PowerCreepGlobalAction::Delete { id }))
    }

    pub fn power_creep_cancel_delete(&mut self, id: ObjId) -> Result<(), ErrorCode> {
        self.submit_global(GlobalIntent::PowerCreep(PowerCreepGlobalAction::CancelDelete { id }))
    }

    pub fn power_creep_rename(
        &mut self,
        id: ObjId,
        name: impl Into<SmolStr>,
    ) -> Result<(), ErrorCode> {
        self.submit_global(GlobalIntent::PowerCreep(PowerCreepGlobalAction::Rename {
            id,
            name: name.into(),
        }))
    }

    pub fn power_creep_move(
        &mut self,
        room: RoomName,
        actor: ObjId,
        dir: Direction,
    ) -> Result<(), ErrorCode> {
        self.submit(room, Intent::PowerCreep { actor, action: PowerCreepAction::Move(dir) })
    }

    #[must_use]
    pub fn my_flags(&self) -> Vec<Flag> {
        self.backend.flags()
    }

    pub fn create_flag(
        &mut self,
        room: RoomName,
        pos: Pos,
        name: impl Into<SmolStr>,
        color: Color,
        secondary_color: Color,
    ) -> Result<(), ErrorCode> {
        self.submit_global(GlobalIntent::Flag(FlagAction::Create {
            room,
            pos,
            name: Some(name.into()),
            color,
            secondary_color,
        }))
    }

    pub fn remove_flag(&mut self, name: impl Into<SmolStr>) -> Result<(), ErrorCode> {
        self.submit_global(GlobalIntent::Flag(FlagAction::Remove { name: name.into() }))
    }

    pub fn set_flag_position(
        &mut self,
        name: impl Into<SmolStr>,
        room: RoomName,
        pos: Pos,
    ) -> Result<(), ErrorCode> {
        self.submit_global(GlobalIntent::Flag(FlagAction::SetPosition {
            name: name.into(),
            room,
            pos,
        }))
    }

    pub fn set_flag_color(
        &mut self,
        name: impl Into<SmolStr>,
        color: Color,
        secondary_color: Color,
    ) -> Result<(), ErrorCode> {
        self.submit_global(GlobalIntent::Flag(FlagAction::SetColor {
            name: name.into(),
            color,
            secondary_color,
        }))
    }

    pub fn creep_move(
        &mut self,
        room: RoomName,
        actor: ObjId,
        dir: Direction,
    ) -> Result<(), ErrorCode> {
        self.submit(room, Intent::Creep { actor, action: CreepAction::Move(dir) })
    }

    pub fn creep_harvest(
        &mut self,
        room: RoomName,
        actor: ObjId,
        target: ObjId,
    ) -> Result<(), ErrorCode> {
        self.submit(room, Intent::Creep { actor, action: CreepAction::Harvest(target) })
    }

    pub fn creep_transfer(
        &mut self,
        room: RoomName,
        actor: ObjId,
        target: ObjId,
        resource: ResourceType,
        amount: Option<u32>,
    ) -> Result<(), ErrorCode> {
        self.submit(
            room,
            Intent::Creep { actor, action: CreepAction::Transfer { target, resource, amount } },
        )
    }

    pub fn creep_withdraw(
        &mut self,
        room: RoomName,
        actor: ObjId,
        target: ObjId,
        resource: ResourceType,
        amount: Option<u32>,
    ) -> Result<(), ErrorCode> {
        self.submit(
            room,
            Intent::Creep { actor, action: CreepAction::Withdraw { target, resource, amount } },
        )
    }

    pub fn creep_pickup(
        &mut self,
        room: RoomName,
        actor: ObjId,
        target: ObjId,
    ) -> Result<(), ErrorCode> {
        self.submit(room, Intent::Creep { actor, action: CreepAction::Pickup(target) })
    }

    pub fn creep_build(
        &mut self,
        room: RoomName,
        actor: ObjId,
        site: ObjId,
    ) -> Result<(), ErrorCode> {
        self.submit(room, Intent::Creep { actor, action: CreepAction::Build(site) })
    }

    pub fn creep_repair(
        &mut self,
        room: RoomName,
        actor: ObjId,
        target: ObjId,
    ) -> Result<(), ErrorCode> {
        self.submit(room, Intent::Creep { actor, action: CreepAction::Repair(target) })
    }

    pub fn creep_upgrade_controller(
        &mut self,
        room: RoomName,
        actor: ObjId,
        controller: ObjId,
    ) -> Result<(), ErrorCode> {
        self.submit(
            room,
            Intent::Creep { actor, action: CreepAction::UpgradeController(controller) },
        )
    }

    pub fn creep_claim_controller(
        &mut self,
        room: RoomName,
        actor: ObjId,
        controller: ObjId,
    ) -> Result<(), ErrorCode> {
        self.submit(room, Intent::Creep { actor, action: CreepAction::ClaimController(controller) })
    }

    pub fn creep_generate_safe_mode(
        &mut self,
        room: RoomName,
        actor: ObjId,
        controller: ObjId,
    ) -> Result<(), ErrorCode> {
        self.submit(
            room,
            Intent::Creep { actor, action: CreepAction::GenerateSafeMode(controller) },
        )
    }

    pub fn creep_attack(
        &mut self,
        room: RoomName,
        actor: ObjId,
        target: ObjId,
    ) -> Result<(), ErrorCode> {
        self.submit(room, Intent::Creep { actor, action: CreepAction::Attack(target) })
    }

    pub fn creep_ranged_attack(
        &mut self,
        room: RoomName,
        actor: ObjId,
        target: ObjId,
    ) -> Result<(), ErrorCode> {
        self.submit(room, Intent::Creep { actor, action: CreepAction::RangedAttack(target) })
    }

    pub fn creep_heal(
        &mut self,
        room: RoomName,
        actor: ObjId,
        target: ObjId,
    ) -> Result<(), ErrorCode> {
        self.submit(room, Intent::Creep { actor, action: CreepAction::Heal(target) })
    }

    pub fn creep_say(
        &mut self,
        room: RoomName,
        actor: ObjId,
        message: impl Into<SmolStr>,
        is_public: bool,
    ) -> Result<(), ErrorCode> {
        self.submit(
            room,
            Intent::Creep {
                actor,
                action: CreepAction::Say { message: message.into(), is_public },
            },
        )
    }

    pub fn spawn_creep(
        &mut self,
        room: RoomName,
        actor: ObjId,
        name: impl Into<SmolStr>,
        body: Vec<BodyPartType>,
    ) -> Result<(), ErrorCode> {
        self.submit(
            room,
            Intent::Spawn {
                actor,
                action: SpawnAction::SpawnCreep {
                    name: name.into(),
                    body,
                    directions: None,
                    energy_structures: None,
                },
            },
        )
    }

    pub fn spawn_set_directions(
        &mut self,
        room: RoomName,
        actor: ObjId,
        directions: SmallVec<[Direction; 8]>,
    ) -> Result<(), ErrorCode> {
        self.submit(room, Intent::Spawn { actor, action: SpawnAction::SetDirections(directions) })
    }

    pub fn lab_reverse_reaction(
        &mut self,
        room: RoomName,
        actor: ObjId,
        lab1: ObjId,
        lab2: ObjId,
    ) -> Result<(), ErrorCode> {
        self.submit(
            room,
            Intent::Lab {
                actor,
                action: overtick_types::LabAction::ReverseReaction { lab1, lab2 },
            },
        )
    }

    pub fn tower_attack(
        &mut self,
        room: RoomName,
        actor: ObjId,
        target: ObjId,
    ) -> Result<(), ErrorCode> {
        self.submit(room, Intent::Tower { actor, action: TowerAction::Attack(target) })
    }

    pub fn tower_heal(
        &mut self,
        room: RoomName,
        actor: ObjId,
        target: ObjId,
    ) -> Result<(), ErrorCode> {
        self.submit(room, Intent::Tower { actor, action: TowerAction::Heal(target) })
    }

    pub fn tower_repair(
        &mut self,
        room: RoomName,
        actor: ObjId,
        target: ObjId,
    ) -> Result<(), ErrorCode> {
        self.submit(room, Intent::Tower { actor, action: TowerAction::Repair(target) })
    }

    pub fn link_transfer(
        &mut self,
        room: RoomName,
        actor: ObjId,
        target: ObjId,
        amount: Option<u32>,
    ) -> Result<(), ErrorCode> {
        self.submit(room, Intent::LinkTransfer { actor, target, amount })
    }

    pub fn process_power(&mut self, room: RoomName, actor: ObjId) -> Result<(), ErrorCode> {
        self.submit(room, Intent::ProcessPower { actor })
    }

    pub fn launch_nuke(
        &mut self,
        room: RoomName,
        actor: ObjId,
        target_room: RoomName,
        target_pos: Pos,
    ) -> Result<(), ErrorCode> {
        self.submit(room, Intent::LaunchNuke { actor, target_room, target_pos })
    }

    pub fn factory_produce(
        &mut self,
        room: RoomName,
        actor: ObjId,
        resource: ResourceType,
    ) -> Result<(), ErrorCode> {
        self.submit(room, Intent::FactoryProduce { actor, resource })
    }

    pub fn create_construction_site(
        &mut self,
        room: RoomName,
        pos: Pos,
        structure_type: StructureType,
        name: Option<SmolStr>,
    ) -> Result<(), ErrorCode> {
        self.submit(
            room,
            Intent::Room(RoomAction::CreateConstructionSite { pos, structure_type, name }),
        )
    }

    /// Pathfinds from `from` to within `range` of `target_pos` in the same room and issues a move.
    pub fn move_towards(
        &mut self,
        room: RoomName,
        creep_id: ObjId,
        from: Pos,
        target_pos: Pos,
        range: u32,
    ) -> Result<(), ErrorCode> {
        let user = self.user_id();
        let res = self.pathfind(
            WorldPos::new(room, from),
            &[Goal { pos: WorldPos::new(room, target_pos), range }],
            &SearchOpts::default(),
            |rn| {
                let Some(r) = self.backend.room(rn) else {
                    return RoomDecision::Default;
                };
                let mut cm = CostMatrix::new();
                for s in &r.structures {
                    if !s.is_walkable_for(user) {
                        cm.set(s.pos, CostMatrix::IMPASSABLE);
                    }
                }
                RoomDecision::Matrix(Cow::Owned(cm))
            },
        );
        let Some(first) = res.path.first() else {
            return Err(ErrorCode::NoPath);
        };
        let Some(dir) = from.direction_to(first.pos) else {
            return Err(ErrorCode::NoPath);
        };
        self.creep_move(room, creep_id, dir)
    }
}
