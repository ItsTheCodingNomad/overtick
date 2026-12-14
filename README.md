# overtick

Deterministic, strongly-typed Rust Screeps simulation engine and multi-runtime server.

One engine kernel drives three bot execution targets with shared single-source intent validation (`validate_intent`):

- **Native Rust** (`overtick-sdk` + `SimRunner`): zero-copy `&WorldSnapshot`, microsecond headless simulation (`~2.2 µs/tick`).
- **Wasmtime `wasm32`** (`overtick-sdk` + `overtick-runtime-wasm`): vision-isolated `postcard` snapshots, deterministic `CalibratedFuel` + epoch interruption + memory limits (`~6.5 µs/tick`, bit-exact parity with Native).
- **V8 Legacy JS** (`overtick-runtime-v8`): persistent V8 isolate + Screeps JS API shim + `TerminateExecution` watchdog for existing JavaScript bots.

See [ARCHITECTURE.md](ARCHITECTURE.md) for the design and crate boundaries.

## Workspace Crates

| Crate | Purpose |
| --- | --- |
| `overtick-types` | Shared primitives (`Pos`, `RoomName`, `Terrain`, `Store`, `RoomState`), constants, `BOOSTS`/`REACTIONS`, `COMMODITIES`, `Intent`, `ErrorCode`. `wasm32`-clean. |
| `overtick-pathfinder` | Pure Rust multi-room weighted A* `PathFinder` (`CostMatrix`, `flee`, `maxOps`, room exits). `wasm32`-clean. |
| `overtick-engine` | Deterministic parallel Room Phase (`rayon`) + sorted-`Outbox` Global Phase, single-source `validate_intent`, NPC AI (Source Keeper / Invader), `RuleMod`, `CpuMeter`, `SimRunner`. |
| `overtick-sdk` | Dual-target Rust Bot SDK: write one `SdkBot`, run zero-copy on Native or export via `export_bot!` to `wasm32-unknown-unknown`. |
| `overtick-runtime-wasm` | Wasmtime sandbox with fuel metering, epoch timeout, linear-memory cap, and vision isolation. |
| `overtick-runtime-v8` | V8 (`v8` 158) isolate runtime with Screeps JS API shim and `TerminateExecution` watchdog. |
| `overtick-server` | Screeps-compatible HTTP / WebSocket / SockJS server, on-demand incremental room JSON diffs (zero cost for unobserved rooms), and ACID `redb` per-room snapshot persistence. |
| `overtick` | CLI binary (`sim` / `bench` / `serve`). |
| `oracle/` | Differential harness running the official engine `processRoom` over the real driver bulk, storage and native pathfinder; `nix develop ./oracle` provides them. |

## Quickstart

```bash
# Full verification gate (nightly rustfmt, native + wasm32 clippy, rustqual, unit + oracle diff + Wasm + V8 + server tests)
./scripts/check.sh

# Headless Native colony simulation (500 ticks)
cargo run --release -p overtick -- sim --ticks 500 --rooms 1

# Run a compiled wasm32 overtick-sdk bot inside Wasmtime
cargo run --release -p overtick -- sim --ticks 500 --rooms 1 \
  --wasm target/wasm-fixtures/wasm32-unknown-unknown/release/colony_bot.wasm

# Parallel multi-room throughput benchmark
cargo run --release -p overtick -- bench --ticks 1000 --rooms 8

# Start local Screeps-compatible HTTP/SockJS server with ACID redb persistence
cargo run --release -p overtick -- serve --bind 127.0.0.1:21025 --db overtick.redb --tick-ms 200 --rooms 4
```

## Dual-Target Bot Example (`overtick-sdk`)

```rust
use overtick_sdk::{GameCtx, SdkBot};

#[derive(Default)]
pub struct MyBot;

impl SdkBot for MyBot {
    fn tick(&mut self, ctx: &mut GameCtx<'_>) {
        if ctx.time() == 1 {
            ctx.log("online");
        }
    }
}

// Expands to Wasm exports on wasm32-unknown-unknown and a no-op on native targets.
overtick_sdk::export_bot!(MyBot);
```
