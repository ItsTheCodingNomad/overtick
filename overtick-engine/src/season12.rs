use std::borrow::Cow;

use overtick_pathfinder::{
    CostMatrix, Goal, RoomDecision, SearchOpts, TerrainProvider, WorldPos, search,
};
use overtick_types::{
    BodyPartType, Creep, CreepAction, Direction, Intent, Pos, ResourceType, RoomName,
    StructureType, Terrain, UserId,
};

use crate::{
    meter::RuleMod,
    state::{RoomState, TerminalTransfer, World},
    worldgen::{is_highway_corridor, mix64},
};

/// Optional Season 12 rule toggles (isolated from standard classic Screeps rules).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Season12Config {
    /// Remove any `StructureType::Portal` when its room ticks.
    pub no_portals: bool,
    /// Strip player-owned market orders (`order.user.is_some()`), leaving NPC orders only.
    pub npc_market_only: bool,
    /// Restrict `Terminal.send` to target terminals owned by the same player.
    pub own_terminals_only: bool,
    /// Boost Highway Source Keepers (27 deterministic boost mixes) and have them attack the
    /// room's `TerminalNode` when no player creep is in range.
    pub highway_keepers: bool,
}

impl Default for Season12Config {
    fn default() -> Self {
        Self {
            no_portals: true,
            npc_market_only: true,
            own_terminals_only: true,
            highway_keepers: true,
        }
    }
}

/// Dedicated optional `RuleMod` implementing Season 12's non-core rules.
#[derive(Debug, Clone, Copy, Default)]
pub struct Season12Mod {
    pub config: Season12Config,
}

impl Season12Mod {
    #[must_use]
    pub const fn new(config: Season12Config) -> Self {
        Self { config }
    }
}

impl RuleMod for Season12Mod {
    fn pre_room_tick(&self, room: &mut RoomState, _time: u32) {
        if self.config.no_portals {
            room.structures.retain(|s| s.structure_type() != StructureType::Portal);
        }
        if self.config.highway_keepers && is_highway_corridor(room.name) {
            boost_highway_keepers(room);
        }
    }

    fn extra_room_intents(&self, room: &RoomState, _time: u32, out: &mut Vec<(UserId, Intent)>) {
        if !self.config.highway_keepers || !is_highway_corridor(room.name) {
            return;
        }
        let Some(node) =
            room.structures.iter().find(|s| s.structure_type() == StructureType::TerminalNode)
        else {
            return;
        };
        for creep in &room.creeps {
            if creep.owner != UserId::SOURCE_KEEPER || creep.spawning {
                continue;
            }
            push_highway_keeper_intents(room, creep, node.id, node.pos, out);
        }
    }

    fn post_room_tick(&self, room: &mut RoomState, _time: u32) {
        if self.config.highway_keepers && is_highway_corridor(room.name) {
            boost_highway_keepers(room);
        }
    }

    fn allow_terminal_send(&self, world: &World, send: &TerminalTransfer) -> bool {
        if !self.config.own_terminals_only {
            return true;
        }
        let sender_owner = world
            .rooms
            .get(&send.sender_room)
            .and_then(|r| r.structure(send.sender_id))
            .and_then(|s| s.owner);
        let dest_owner = world.rooms.get(&send.target_room).and_then(|r| {
            r.structures
                .iter()
                .find(|s| s.structure_type() == StructureType::Terminal)
                .and_then(|s| s.owner)
        });
        sender_owner.is_some() && sender_owner == dest_owner
    }

    fn post_global_tick(&self, world: &mut World) {
        if self.config.npc_market_only {
            world.orders.retain(|_, order| order.user.is_none());
        }
    }
}

/// Deterministic 27-mix Season 12 Highway Keeper boost tiers derived from `id`.
#[must_use]
pub fn highway_keeper_boosts(seed: u64) -> (ResourceType, ResourceType, ResourceType) {
    const TOUGH_TIERS: [ResourceType; 3] = [
        ResourceType::GhodiumOxide,
        ResourceType::GhodiumAlkalide,
        ResourceType::CatalyzedGhodiumAlkalide,
    ];
    const ATTACK_TIERS: [ResourceType; 3] =
        [ResourceType::UtriumHydride, ResourceType::UtriumAcid, ResourceType::CatalyzedUtriumAcid];
    const RANGED_TIERS: [ResourceType; 3] = [
        ResourceType::KeaniumOxide,
        ResourceType::KeaniumAlkalide,
        ResourceType::CatalyzedKeaniumAlkalide,
    ];
    let h = mix64(seed);
    (
        TOUGH_TIERS[(h % 3) as usize],
        ATTACK_TIERS[((h >> 16) % 3) as usize],
        RANGED_TIERS[((h >> 32) % 3) as usize],
    )
}

fn boost_highway_keepers(room: &mut RoomState) {
    for creep in &mut room.creeps {
        if creep.owner != UserId::SOURCE_KEEPER || creep.body.iter().any(|p| p.boost.is_some()) {
            continue;
        }
        let (tough_b, atk_b, rng_b) = highway_keeper_boosts(creep.id.raw() as u64);
        for part in &mut creep.body {
            part.boost = match part.kind {
                BodyPartType::Tough => Some(tough_b),
                BodyPartType::Attack => Some(atk_b),
                BodyPartType::RangedAttack => Some(rng_b),
                _ => part.boost,
            };
        }
    }
}

fn push_highway_keeper_intents(
    room: &RoomState,
    creep: &Creep,
    node_id: overtick_types::ObjId,
    node_pos: Pos,
    out: &mut Vec<(UserId, Intent)>,
) {
    let hostile_near_melee = room.creeps.iter().any(|c| {
        !matches!(c.owner, UserId::INVADER | UserId::SOURCE_KEEPER)
            && creep.pos.range_to(c.pos) <= 1
    });
    let hostile_near_ranged = room.creeps.iter().any(|c| {
        !matches!(c.owner, UserId::INVADER | UserId::SOURCE_KEEPER)
            && creep.pos.range_to(c.pos) <= 3
    });
    let dist = creep.pos.range_to(node_pos);
    if dist > 1
        && let Some(dir) = step_toward_node(room, creep.pos, node_pos)
    {
        out.push((
            UserId::SOURCE_KEEPER,
            Intent::Creep { actor: creep.id, action: CreepAction::Move(dir) },
        ));
    }
    if !hostile_near_melee && dist <= 1 {
        out.push((
            UserId::SOURCE_KEEPER,
            Intent::Creep { actor: creep.id, action: CreepAction::Attack(node_id) },
        ));
    }
    if !hostile_near_ranged && dist <= 3 {
        out.push((
            UserId::SOURCE_KEEPER,
            Intent::Creep { actor: creep.id, action: CreepAction::RangedAttack(node_id) },
        ));
    }
}

struct RoomTerrainOnly<'a>(&'a RoomState);

impl TerrainProvider for RoomTerrainOnly<'_> {
    fn terrain(&self, room: RoomName) -> Option<Cow<'_, Terrain>> {
        (room == self.0.name).then_some(Cow::Borrowed(&self.0.terrain))
    }
}

fn step_toward_node(room: &RoomState, from: Pos, target: Pos) -> Option<Direction> {
    let mut cm = CostMatrix::new();
    for c in &room.creeps {
        cm.set(c.pos, CostMatrix::IMPASSABLE);
    }
    for s in &room.structures {
        if s.structure_type().is_obstacle() {
            cm.set(s.pos, CostMatrix::IMPASSABLE);
        }
    }
    let goal = Goal { pos: WorldPos::new(room.name, target), range: 1 };
    let opts = SearchOpts { plain_cost: 2, swamp_cost: 10, max_rooms: 1, ..SearchOpts::default() };
    let res = search(WorldPos::new(room.name, from), &[goal], &opts, &RoomTerrainOnly(room), |r| {
        if r == room.name { RoomDecision::Matrix(cm.clone()) } else { RoomDecision::Blocked }
    });
    from.direction_to(res.path.first()?.pos)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use overtick_types::{
        BodyPartType, Creep, MarketOrder, ObjId, OrderType, Pos, ResourceType, RoomName, Store,
        Structure, StructureData, StructureType, Terrain, TileTerrain, UserId,
        constants::{TERMINAL_CAPACITY, TERMINAL_HITS, TERMINAL_NODE_HITS},
    };

    use super::*;

    #[test]
    fn season12_mod_enforces_no_portals_npc_market_own_terminals_and_highway_keepers() {
        let mut world = World::new(100);
        let u1 = UserId(10);
        let u2 = UserId(11);
        world.register_user(u1, "p1");
        world.register_user(u2, "p2");

        // Highway corridor room E0N1 (mx==0, my==1) with a portal, a TerminalNode, and an unboosted keeper
        let hw: RoomName = "E0N1".parse().unwrap();
        let mut terrain = Terrain::plain();
        terrain.set(Pos::new(10, 10).unwrap(), TileTerrain::Wall);
        let mut hw_room = RoomState::empty(hw, terrain);
        let node_id = ObjId::from_u64(1);
        hw_room.structures.push(Structure {
            id: node_id,
            pos: Pos::new(10, 10).unwrap(),
            owner: None,
            hits: TERMINAL_NODE_HITS,
            hits_max: TERMINAL_NODE_HITS,
            store: Store::default(),
            off: false,
            data: StructureData::TerminalNode { active: true },
        });
        hw_room.structures.push(Structure {
            id: ObjId::from_u64(2),
            pos: Pos::new(25, 25).unwrap(),
            owner: None,
            hits: 0,
            hits_max: 0,
            store: Store::default(),
            off: false,
            data: StructureData::Portal {
                destination_room: "E5N5".parse().unwrap(),
                destination_pos: Pos::new(25, 25).unwrap(),
                decay_time: None,
            },
        });
        let keeper_id = ObjId::from_u64(3);
        let mut parts = vec![BodyPartType::Tough; 17];
        parts.extend(std::iter::repeat_n(BodyPartType::Move, 13));
        for _ in 0..10 {
            parts.push(BodyPartType::Attack);
            parts.push(BodyPartType::RangedAttack);
        }
        hw_room.creeps.push(Creep::new(
            keeper_id,
            "KeeperHW",
            UserId::SOURCE_KEEPER,
            Pos::new(11, 10).unwrap(),
            &parts,
        ));
        world.insert_room(hw_room);

        // Two rooms with different terminal owners to verify own_terminals_only
        let r1: RoomName = "E1N1".parse().unwrap();
        let r2: RoomName = "E2N1".parse().unwrap();
        for (rname, owner, tid) in [(r1, u1, 20), (r2, u2, 21)] {
            let mut r = RoomState::empty(rname, Terrain::plain());
            r.structures.push(Structure {
                id: ObjId::from_u64(tid + 100),
                pos: Pos::new(5, 5).unwrap(),
                owner: Some(owner),
                hits: 0,
                hits_max: 0,
                store: Store::default(),
                off: false,
                data: StructureData::Controller {
                    level: 6,
                    progress: 0,
                    downgrade_time: Some(50_000),
                    safe_mode: None,
                    safe_mode_available: 0,
                    safe_mode_cooldown: None,
                    upgrade_blocked: None,
                    reservation: None,
                    sign: None,
                },
            });
            let mut store = Store::with_general_capacity(TERMINAL_CAPACITY);
            store.add(ResourceType::Energy, 50_000);
            r.structures.push(Structure {
                id: ObjId::from_u64(tid),
                pos: Pos::new(10, 10).unwrap(),
                owner: Some(owner),
                hits: TERMINAL_HITS,
                hits_max: TERMINAL_HITS,
                store,
                off: false,
                data: StructureData::Terminal { cooldown_time: 0 },
            });
            world.insert_room(r);
        }

        // One NPC order (kept) + one player order (stripped by npc_market_only)
        let npc_ord = ObjId::from_u64(300);
        let player_ord = ObjId::from_u64(301);
        for (oid, owner) in [(npc_ord, None), (player_ord, Some(u1))] {
            world.orders.insert(
                oid,
                MarketOrder {
                    id: oid,
                    user: owner,
                    order_type: OrderType::Buy,
                    resource_type: ResourceType::Energy,
                    room_name: r1,
                    price_milli: 1000,
                    total_amount: 1000,
                    remaining_amount: 1000,
                    amount: 1000,
                    active: true,
                    created: 100,
                },
            );
        }

        let mut intents = BTreeMap::new();
        intents.insert(
            r1,
            vec![(
                u1,
                Intent::TerminalSend {
                    actor: ObjId::from_u64(20),
                    resource: ResourceType::Energy,
                    amount: 1000,
                    target_room: r2,
                },
            )],
        );

        let s12 = Season12Mod::default();
        world.step_with_global_and_mod(&intents, &[], &s12);

        // 1. Portal removed
        assert!(
            !world.rooms[&hw]
                .structures
                .iter()
                .any(|s| s.structure_type() == StructureType::Portal)
        );
        // 2. Highway keeper got boosted AND damaged the TerminalNode
        let keeper = world.rooms[&hw].creep(keeper_id).unwrap();
        assert!(keeper.body.iter().any(|p| p.boost.is_some()));
        let node = world.rooms[&hw].structure(node_id).unwrap();
        assert!(node.hits < TERMINAL_NODE_HITS, "highway keeper attacked TerminalNode");
        // 3. Player order stripped, NPC order kept
        assert!(world.orders.contains_key(&npc_ord));
        assert!(!world.orders.contains_key(&player_ord));
        // 4. Cross-owner terminal send blocked by own_terminals_only
        assert_eq!(
            world.rooms[&r2]
                .structure(ObjId::from_u64(21))
                .unwrap()
                .store
                .amount(ResourceType::Energy),
            50_000
        );
    }
}
