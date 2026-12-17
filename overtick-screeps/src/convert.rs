//! Between `screeps-game-api` types and overtick's.

use overtick_pathfinder::{CostMatrix, WorldPos};
use overtick_types::{Pos, RoomName, Terrain};
use screeps::{LocalCostMatrix, LocalRoomTerrain, Position, RoomCoordinate};

#[must_use]
pub const fn room_name(room: screeps::RoomName) -> RoomName {
    RoomName::from_coords(room.x_coord() as i16, room.y_coord() as i16)
}

/// `None` past W128/E127 and N128/S127, the edge of the official world.
#[must_use]
pub fn screeps_room_name(room: RoomName) -> Option<screeps::RoomName> {
    let half = |c: i16| u8::try_from(i32::from(c) + 128).ok();
    Some(screeps::RoomName::from_packed(u16::from_be_bytes([half(room.wx)?, half(room.wy)?])))
}

#[must_use]
pub fn world_pos(pos: Position) -> Option<WorldPos> {
    Some(WorldPos::new(room_name(pos.room_name()), Pos::new(pos.x().u8(), pos.y().u8())?))
}

#[must_use]
pub fn position(pos: WorldPos) -> Option<Position> {
    let coord = |c| RoomCoordinate::new(c).ok();
    Some(Position::new(coord(pos.pos.x())?, coord(pos.pos.y())?, screeps_room_name(pos.room)?))
}

/// `LocalCostMatrix` is column-major (`x * 50 + y`), as official `CostMatrix._bits` is.
#[must_use]
pub fn cost_matrix(local: &LocalCostMatrix) -> CostMatrix {
    let columns = &local.as_ref().0;
    let mut m = CostMatrix::new();
    for (i, cost) in m.raw_mut().iter_mut().enumerate() {
        *cost = columns[i % 50][i / 50];
    }
    m
}

#[must_use]
pub fn local_cost_matrix(m: &CostMatrix) -> LocalCostMatrix {
    let mut local = LocalCostMatrix::new();
    for (i, &cost) in m.raw().iter().enumerate() {
        local.as_mut().0[i % 50][i / 50] = cost;
    }
    local
}

#[must_use]
pub fn terrain(local: &LocalRoomTerrain) -> Terrain {
    Terrain::from_tiles(local.get_bits())
}
