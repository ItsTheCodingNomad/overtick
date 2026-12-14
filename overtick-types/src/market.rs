use serde::{Deserialize, Serialize};
use smol_str::SmolStr;

use crate::{Color, ObjId, Pos, PowerCreepGlobalAction, ResourceType, RoomName, UserId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OrderType {
    Buy,
    Sell,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarketOrder {
    pub id: ObjId,
    /// `None` represents an NPC market order (unlimited stock / credits).
    pub user: Option<UserId>,
    pub order_type: OrderType,
    pub resource_type: ResourceType,
    /// `None` for inter-shard resources (`token`, `cpuUnlock`, `pixel`, `accessKey`).
    pub room_name: Option<RoomName>,
    /// Price in integer millicredits (`1000 == 1.000` Screeps credit).
    pub price_milli: u64,
    pub total_amount: u32,
    pub remaining_amount: u32,
    pub amount: u32,
    pub active: bool,
    pub created: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarketTransaction {
    pub time: u32,
    pub sender: Option<UserId>,
    pub recipient: Option<UserId>,
    pub resource_type: ResourceType,
    pub amount: u32,
    pub from: Option<RoomName>,
    pub to: Option<RoomName>,
    pub order_id: Option<ObjId>,
    #[serde(default)]
    pub order_type: Option<OrderType>,
    #[serde(default)]
    pub order_price_milli: Option<u64>,
    #[serde(default)]
    pub description: Option<SmolStr>,
    /// Stable `transactionId`, allocated when the transaction is recorded.
    #[serde(default)]
    pub id: ObjId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarketHistoryEntry {
    pub resource_type: ResourceType,
    pub date: SmolStr,
    pub transactions: u32,
    pub volume: u64,
    pub avg_price_milli: u64,
    pub stddev_price_milli: u64,
    /// Exact `Σ amount·price_milli` and `Σ amount·price_milli²` behind the rounded stats.
    #[serde(default)]
    pub sum_price_milli: u128,
    #[serde(default)]
    pub sum_price_milli_sq: u128,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MarketAction {
    CreateOrder {
        order_type: OrderType,
        resource_type: ResourceType,
        price_milli: u64,
        total_amount: u32,
        room_name: Option<RoomName>,
    },
    CancelOrder(ObjId),
    ChangeOrderPrice {
        order_id: ObjId,
        new_price_milli: u64,
    },
    ExtendOrder {
        order_id: ObjId,
        add_amount: u32,
    },
    Deal {
        order_id: ObjId,
        amount: u32,
        target_room: Option<RoomName>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlagAction {
    Create { room: RoomName, pos: Pos, name: Option<SmolStr>, color: Color, secondary_color: Color },
    Remove { name: SmolStr },
    SetPosition { name: SmolStr, room: RoomName, pos: Pos },
    SetColor { name: SmolStr, color: Color, secondary_color: Color },
}

/// Global-scope player intent processed once per world tick after room ticks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GlobalIntent {
    Market(MarketAction),
    PowerCreep(PowerCreepGlobalAction),
    Flag(FlagAction),
}
