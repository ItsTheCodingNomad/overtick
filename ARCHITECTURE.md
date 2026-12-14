# Architecture

`overtick` is a deterministic, strongly-typed Rust Screeps engine and server.
It serves two targets from one engine core: a microsecond-level headless
simulator for Native Rust bots and a multi-user private server (Wasmtime for
native Rust bots, V8 for legacy JS / `wasm-bindgen` bots).

## 1. Crate Layout (flat workspace root)

- `overtick-types` — Shared strongly-typed primitives, constants, views,
  intents, `ErrorCode`, and pure rule arithmetic. `wasm32`-compatible.
- `overtick-pathfinder` — Pure Rust `PathFinder` matching official semantics.
- `overtick-engine` — Pure in-memory deterministic kernel: single-source
  `validate_intent`, parallel Room Phase, sorted-`Outbox` Global Phase,
  pluggable `RuleMod` and `CpuMeter`.
- `overtick-sdk` — Next-generation Rust Bot SDK compiling the same bot code to
  both Native (zero-copy `&WorldSnapshot` + `IntentSink`) and `wasm32`.
- `overtick-runtime-wasm` — Wasmtime sandbox (calibrated fuel + epoch timeout,
  vision-isolated linear-memory snapshots).
- `overtick-runtime-v8` — `rusty_v8` bridge wrapping MIT `@screeps/engine` JS
  game objects for legacy JS and `wasm-bindgen` bots.
- `overtick-server` — Official HTTP/SockJS client protocol, on-demand JSON room
  diffs for observed rooms only, SQLite/redb snapshot + WAL persistence.
- `overtick` — Top-level CLI (`serve` / `sim` / `diff`).
- `oracle/` — Node `@screeps/engine` differential testing harness.

Dependency direction flows strictly downward: `overtick-types` sits at the root
with zero engine or runtime dependencies; `overtick-engine` depends only on
`overtick-types` (and `overtick-pathfinder` when needed); runtimes and server
depend on `overtick-engine`, never the reverse.

## 2. Core Data Model

- **Typed SoA/table layout per room**: `RoomState` stores entities in typed
  tables (`creeps`, `power_creeps`, `structures`, `sites`, `sources`,
  `minerals`, `deposits`, `resources`, `tombstones`, `ruins`, `nukes`).
- **Compact primitives**:
  - `Pos(u16)` packs `x: 0..50`, `y: 0..50`.
  - `RoomName(i32)` packs world coordinates deterministically.
  - `Terrain([u8; 625])` packs 2 bits/tile (plain / wall / swamp).
  - `Store` uses a compact sparse sorted representation (`SmallVec`) with
    explicit capacity mode (general vs per-resource).
  - `Effects` live in a sparse side-table (`FxHashMap<ObjId, SmallVec<[Effect; 2]>>`),
    zero bytes per unaffected object.
- **Single source of truth for validation**:
  `validate_intent(&RoomView, user, &Intent) -> Result<(), ErrorCode>` is shared
  by Native, Wasmtime guest/host, and V8 bridges.
- **Extension points**: `trait RuleMod` hooks into tick phases; custom Season
  resources/objects stay isolated behind mod-only variants.

## 3. Deterministic Parallel Tick Pipeline

1. **Room Phase** (parallel across active rooms via `rayon`):
   - Gather user intents + NPC (SK / Invader / Core) intents.
   - Prune per-creep conflicting intents by official priority rules.
   - Accumulate combat damage and healing against start-of-tick state (creeps
     execute their current-tick intents before dying at end-of-tick).
   - Resolve economy, construction, spawning, towers, links, labs, factories,
     and power.
   - Resolve movement and pull graphs (swaps, cycles, fatigue, exit tiles into
     `Outbox`).
   - Finalize deaths into tombstones/ruins, decay, effect countdowns, and
     `RoomEvent` logs.
2. **Global Phase** (single-threaded sync point):
   - Drain per-room `Outbox`es sorted by `RoomName` for bit-exact determinism
     independent of thread scheduling.
   - Process inter-room transfers, terminal/market, nukes, GCL/GPL, room
     activation/sleep, and seeded-PRNG cron jobs.

## 4. CPU Metering

- **Intent cost**: deterministic `0.2 CPU` per accepted intent in the shared
  validation layer.
- **Compute cost** via pluggable `CpuMeter`:
  - Native sim: `Unlimited` (passive timing only).
  - Pure Rust / Wasmtime: `CalibratedFuel` + explicit host-call metering + epoch
    hard timeout.
  - Mixed Rust + V8 server: `CLOCK_THREAD_CPUTIME_ID` + epoch /
    `TerminateExecution`.

## 5. Verification

Official `@screeps/engine` running under `oracle/` is the behavioral oracle.
Every engine rule is verified with differential tests feeding identical initial
states and intents to both `overtick-engine` and `@screeps/engine`, asserting
exact parity on synchronous `ErrorCode`, post-tick state, and `EventLog`.

Intentional divergences retained for determinism, integer typing, or fixes to
confirmed official JS bugs are documented in [docs/DIVERGENCES.md](docs/DIVERGENCES.md).
