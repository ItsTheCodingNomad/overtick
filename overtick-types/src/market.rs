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
    pub room_name: RoomName,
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
    pub from: RoomName,
    pub to: RoomName,
    pub order_id: Option<ObjId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MarketAction {
    CreateOrder {
        order_type: OrderType,
        resource_type: ResourceType,
        price_milli: u64,
        total_amount: u32,
        room_name: RoomName,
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
        target_room: RoomName,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlagAction {
    Create { room: RoomName, pos: Pos, name: SmolStr, color: Color, secondary_color: Color },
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
