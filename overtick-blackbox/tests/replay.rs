#![cfg(feature = "replay")]
#![allow(clippy::unwrap_used)]

use std::{path::Path, process::Command, sync::Arc};

use overtick_blackbox::{
    reassemble::Reassembler,
    replay::{ReplayOptions, replay_parquet},
    schema::encode_ticks_parquet,
};
use overtick_engine::{RoomState, World, WorldSnapshot};
use overtick_runtime_wasm::{SandboxConfig, WasmEngine};
use overtick_types::{BodyPartType, Creep, ObjId, Pos, RoomName, Terrain, UserId};

#[test]
fn replay_restarts_with_the_bot_and_names_rooms_without_terrain() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let target = root.join("target/wasm-fixtures");
    let status = Command::new("cargo")
        .args(["build", "--release", "--target", "wasm32-unknown-unknown", "--manifest-path"])
        .arg(root.join("overtick-runtime-wasm/fixtures/colony-bot/Cargo.toml"))
        .arg("--target-dir")
        .arg(&target)
        .status()
        .unwrap();
    assert!(status.success());
    let wasm = target.join("wasm32-unknown-unknown/release/colony_bot.wasm");

    let (user, home) = (UserId(1), "W0N0".parse::<RoomName>().unwrap());
    let mut world = World::new(101);
    world.register_user(user, "me");
    let mut room = RoomState::empty(home, Terrain::plain());
    let at = Pos::new(10, 20).unwrap();
    room.creeps.push(Creep::new(ObjId::from_u64(5), "w", user, at, &[BodyPartType::Move]));
    world.insert_room(room);
    let module = WasmEngine::new().unwrap().compile(&std::fs::read(&wasm).unwrap()).unwrap();
    let mut bot = module.instantiate(SandboxConfig::default()).unwrap();
    let mut reassembler = Reassembler::new();
    let mut rows = Vec::new();
    for time in 101..=112 {
        world.time = time;
        if time == 104 {
            bot = module.instantiate(SandboxConfig::default()).unwrap();
        }
        // It counts its ticks, and writes the count to Memory.
        let snapshot = WorldSnapshot::for_user_with_memory(&world, user, b"record");
        let output = bot.run_snapshot(&snapshot).unwrap().output;
        let visual = &output.visuals[&home.to_string()];
        rows.extend(reassembler.feed_visual_text(visual, 0).unwrap().into_iter().map(Arc::new));
    }

    let input = Path::new(env!("CARGO_TARGET_TMPDIR")).join("replay.parquet");
    let replay = |rows: &[_]| {
        std::fs::write(&input, encode_ticks_parquet(rows).unwrap()).unwrap();
        replay_parquet(&wasm, &input, &ReplayOptions::default()).unwrap()
    };
    let whole = replay(&rows);
    assert_eq!((whole.ticks, whole.mismatches), (12, vec![]));
    assert_eq!(whole.without_terrain, []);

    let from_keyframe = replay(&rows[9..]);
    assert_eq!((from_keyframe.ticks, from_keyframe.without_terrain), (3, vec![home]));
}
