//! Terrain map tiles at the official CDN's paths (`/assets/map/{shard}/…`), as xxscreeps serves them:
//! a room (`W1N1.png`), a 4×4-room block (`zoom2/…`) and a 10×10-room sector (`zoom1/…`),
//! each named by its north-west room.

use std::io::Write;

use axum::{
    Router,
    extract::{Path, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use flate2::{Compression, Crc, write::ZlibEncoder};
use overtick_types::RoomName;

use crate::runtime::ServerState;

const ROOM: usize = 50;
const PLAIN: [u8; 3] = [0x2b, 0x2b, 0x2b];
const WALL: [u8; 3] = [0x11, 0x11, 0x11];
const SWAMP: [u8; 3] = [0x23, 0x25, 0x13];
const VOID: [u8; 3] = [0, 0, 0];

pub(crate) fn mount_map_tile_routes(router: Router<ServerState>) -> Router<ServerState> {
    router
        .route("/assets/map/{shard}/{file}", get(room_tile))
        .route("/assets/map/{shard}/{zoom}/{file}", get(zoomed_tile))
}

async fn room_tile(
    State(state): State<ServerState>,
    Path((_shard, file)): Path<(String, String)>,
) -> Response {
    let Some(corner) = corner(&file, 1) else { return StatusCode::NOT_FOUND.into_response() };
    if state.room_terrain_encoded(corner).is_none() {
        return StatusCode::NOT_FOUND.into_response();
    }
    tile(&state, corner, 1, 150)
}

async fn zoomed_tile(
    State(state): State<ServerState>,
    Path((_shard, zoom, file)): Path<(String, String, String)>,
) -> Response {
    let rooms = match zoom.as_str() {
        "zoom2" => 4,
        "zoom1" => 10,
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    match corner(&file, rooms) {
        Some(corner) => tile(&state, corner, rooms as usize, 200),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// The tile's north-west room, which must sit on the `rooms` grid as the CDN requires.
fn corner(file: &str, rooms: i16) -> Option<RoomName> {
    let name = crate::http::parse_room_name(file.strip_suffix(".png"))?;
    (name.wx.rem_euclid(rooms) == 0 && name.wy.rem_euclid(rooms) == 0).then_some(name)
}

/// A `size`-pixel square covering `rooms`×`rooms` rooms from `corner`, sampled nearest-tile.
fn tile(state: &ServerState, corner: RoomName, rooms: usize, size: usize) -> Response {
    let terrains: Vec<Option<Vec<u8>>> = (0..rooms * rooms)
        .map(|i| {
            let (dx, dy) = ((i % rooms) as i16, (i / rooms) as i16);
            let room = RoomName::from_coords(corner.wx + dx, corner.wy + dy);
            state.room_terrain_encoded(room).map(String::into_bytes)
        })
        .collect();
    let mut rgb = Vec::with_capacity(size * size * 3);
    for py in 0..size {
        let gy = py * rooms * ROOM / size;
        for px in 0..size {
            let gx = px * rooms * ROOM / size;
            let terrain = &terrains[(gy / ROOM) * rooms + gx / ROOM];
            let cell = terrain.as_ref().map(|t| t[(gy % ROOM) * ROOM + gx % ROOM] - b'0');
            rgb.extend_from_slice(match cell {
                None => &VOID,
                Some(c) if c & 1 != 0 => &WALL,
                Some(c) if c & 2 != 0 => &SWAMP,
                Some(_) => &PLAIN,
            });
        }
    }
    match png(size, &rgb) {
        Ok(png) => ([(header::CONTENT_TYPE, "image/png")], png).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// An 8-bit RGB PNG, unfiltered.
fn png(size: usize, rgb: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut zlib = ZlibEncoder::new(Vec::new(), Compression::fast());
    for row in rgb.chunks(size * 3) {
        zlib.write_all(&[0])?;
        zlib.write_all(row)?;
    }
    let side = (size as u32).to_be_bytes();
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let ihdr = [&side[..], &side, &[8, 2, 0, 0, 0]].concat();
    for (kind, data) in [(b"IHDR", ihdr), (b"IDAT", zlib.finish()?), (b"IEND", vec![])] {
        let mut crc = Crc::new();
        crc.update(kind);
        crc.update(&data);
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(&data);
        out.extend_from_slice(&crc.sum().to_be_bytes());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{corner, png};

    #[test]
    fn corners_sit_on_the_cdn_grid() {
        assert!(corner("W9N9.png", 10).is_some());
        assert!(corner("E0S0.png", 10).is_some());
        assert!(corner("E1S0.png", 10).is_none());
        assert!(corner("W3N3.png", 4).is_some());
        assert!(corner("W1N1.png", 1).is_some());
        assert!(corner("W1N1", 1).is_none());
    }

    #[test]
    fn png_has_signature_header_and_end() {
        let out = png(2, &[0; 12]).unwrap();
        assert_eq!(&out[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&out[12..16], b"IHDR");
        assert_eq!(&out[out.len() - 8..out.len() - 4], b"IEND");
    }
}
