# overtick

A Rust development environment for Screeps: write a bot once, test it in a
microsecond headless simulator, play it on your own server, and deploy the same
build to Official Screeps. Underneath is a deterministic engine held to official
`@screeps/engine` behavior by differential tests.

One `ScreepsBot`, compiled once, runs on three targets:

- **Native headless sim** — the bot runs zero-copy against `SimRunner`.
- **overtick server** — the same `.wasm` runs in a Wasmtime sandbox (calibrated
  fuel, epoch timeout, memory cap, vision isolation); JavaScript bots run in V8.
- **Official Screeps** — the same `.wasm` runs on the live server through
  `overtick-bridge-js` (no `wasm-bindgen`).

Intents are validated by the same rules everywhere (`overtick-rules`).
Intentional differences from official behavior are listed in
[docs/DIVERGENCES.md](docs/DIVERGENCES.md); the design is in
[ARCHITECTURE.md](ARCHITECTURE.md).

## Workspace

| Crate | Purpose |
| --- | --- |
| `overtick-types` | Primitives (`Pos`, `RoomName`, `Terrain`, `Store`, `RoomState`), constants, `Intent`, `ErrorCode`. `wasm32`-clean. |
| `overtick-rules` | Intent validation shared by the engine and the SDK (`local-validate`). `wasm32`-clean. |
| `overtick-wire` | Compact linear-memory binary ABI between host and `.wasm` bot (`TickFrame`, cached channels, `TickBatch`, `IntentRefusal`, `host_ext`). `wasm32`-clean. |
| `overtick-pathfinder` | Pure Rust multi-room `PathFinder` with official semantics, plus multi-goal distance fields and distance transforms. `wasm32`-clean. |
| `overtick-screeps` | Drop-in `screeps::pathfinder` for `screeps-game-api` bots: searches inside their wasm, terrain cached once per room. |
| `overtick-engine` | Deterministic kernel: parallel Room Phase, sorted-`Outbox` Global Phase, NPCs (Source Keeper, Invader, strongholds), sector world generation, `RuleMod`, `CpuMeter`, `SimRunner`. |
| `overtick-sdk` | Bot SDK: `ScreepsBot`, `WorldView` / `TickOut`, `export_bot!`. Features `native` (zero-copy on `SimRunner`) and `local-validate` (default). |
| `overtick-runtime-wasm` | Wasmtime host for `overtick-wire` bots. |
| `overtick-runtime-v8` | V8 isolate with a Screeps JS API shim and a `TerminateExecution` watchdog, for JavaScript bots. |
| `overtick-bridge-js/` | `bridge.js`: hosts an `overtick-wire` `.wasm` bot on Official Screeps. |
| `overtick-server` | Screeps-compatible HTTP / WebSocket / SockJS server with room diffs for observed rooms only and `redb` snapshots. |
| `overtick-blackbox` | 24/7 Screeps WebSocket wire collector (`compio` + WAL + ZSTD Parquet), timeline `inspect`, and Wasmtime `replay` / `diff`. |
| `overtick` | CLI: `sim`, `bench`, `serve`. |
| `oracle/` | Node harness that runs official `@screeps/engine` with the real driver for differential tests (`nix develop ./oracle`). |

## Writing a bot

```rust
use overtick_sdk::{ScreepsBot, TickOut, WorldView};

#[derive(Default)]
pub struct MyBot;

impl ScreepsBot for MyBot {
    fn tick(&mut self, world: &WorldView<'_>, out: &mut TickOut<'_>) {
        for creep in world.my_creeps() {
            let room = creep.room;
            if let Some(src) = world.sources(room).first() {
                let _ = out.creep(creep).harvest(src.id);
            }
        }
    }
}

// Emits the `overtick-wire` exports on wasm32; does nothing on native targets.
overtick_sdk::export_bot!(MyBot);
```

Build it with `cargo build --release --target wasm32-unknown-unknown`. A full
example lives in `overtick-runtime-wasm/fixtures/colony-bot`.

On Official Screeps, upload the `.wasm` as a binary module next to `bridge.js`:

```js
const { createBridge } = require("bridge");
module.exports.loop = createBridge(require("my_bot"));
```

## CLI

```bash
# Headless sim with the built-in native bot, or a wasm32 bot
cargo run --release -p overtick -- sim --ticks 500 --rooms 1
cargo run --release -p overtick -- sim --ticks 500 --rooms 1 --wasm path/to/bot.wasm

# Multi-room throughput benchmark
cargo run --release -p overtick -- bench --ticks 1000 --rooms 8

# Screeps-compatible server
cargo run --release -p overtick -- serve --db overtick.redb --rooms 4

# Live wire blackbox (collect / query / inspect; replay & diff need `--features replay`)
cargo run --release -p overtick-blackbox -- inspect --input slice.parquet --from 100 --to 120 --room E13N26
cargo run --release -p overtick-blackbox --features replay -- replay --wasm bot.wasm --input slice.parquet --show-intents --allow-mismatch
cargo run --release -p overtick-blackbox --features replay -- diff --base old.wasm --head new.wasm --input slice.parquet --room E13N26
```

`serve` options:

| Flag | Effect |
| --- | --- |
| `--bind ADDR` | Listen address (default `127.0.0.1:21025`). |
| `--db PATH` | Persist snapshots to a `redb` file. |
| `--tick-ms N` | Tick interval (default `200`). |
| `--rooms N` | Simple world with `N` rooms. |
| `--sector` / `--sectors WxH` | Generated sector world(s) with highways, keeper rooms, centre rooms and portals. |
| `--director` | Spawn power banks, deposits, invader cores and invaders. |
| `--terminal-nodes` | Enable terminal nodes. |
| `--season12` | Season 12 rules (implies terminal nodes; no portals, highway keepers, NPC-only market, own terminals only). |

## Verification

```bash
./scripts/check.sh
```

Runs nightly `rustfmt`, native and `wasm32` clippy, `rustqual`, and
`cargo test --workspace`, including the differential tests against `oracle/`.
It enters `nix develop ./oracle` itself.
