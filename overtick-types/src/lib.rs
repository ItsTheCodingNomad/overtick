#![forbid(unsafe_code)]

pub mod constants;
pub mod coords;
pub mod effect;
pub mod entities;
pub mod ids;
pub mod intent;
pub mod store;

pub use constants::{BodyPartType, ErrorCode, ResourceType, StructureType};
pub use coords::{Direction, Pos, ROOM_SIZE, RoomName, Terrain, TileTerrain};
pub use effect::{Effect, EffectId};
pub use entities::{
    BodyPart, ConstructionSite, Creep, Deposit, DroppedResource, Mineral, Nuke, Reservation, Ruin,
    Say, Source, SpawningCreep, Structure, StructureData, Tombstone,
};
pub use ids::{ObjId, UserId};
pub use intent::{
    AttackType, CreepAction, DestroyedObjectType, EventKind, HealType, Intent, RoomEvent,
    SpawnAction, TowerAction,
};
pub use store::{Store, StoreCapacity};
