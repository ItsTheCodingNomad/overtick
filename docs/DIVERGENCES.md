# Intentional Divergences from Official Screeps

`overtick` targets behavioral parity with official `@screeps/common` (`^2.17.0`),
`@screeps/engine` (`^4.4.2`), `@screeps/driver` native `pf.cc`, and the official
HTTP/SockJS client protocol. Every accidental discrepancy is treated as a bug and
verified against `oracle/`.

This document records the **intentional** divergences retained to uphold
`overtick`'s core invariants in `ARCHITECTURE.md` (bit-exact determinism across
runs and thread schedules, zero wall-clock/RNG leaks inside core engine crates,
strongly-typed integer state, and clean fixes for confirmed official JS engine bugs).

---

## 1. Determinism: Tick-Based Clocks Replacing `Date.now()`

Official `@screeps/engine` uses wall-clock milliseconds (`Date.now()`) for several
long-lived timers, making headless replay depend on real elapsed time and tick speed.
`overtick-engine` forbids wall-clock reads and derives all simulation timers strictly
from `world.time` (converting to Unix epoch milliseconds only at the `overtick-server`
HTTP/client presentation boundary):

| Mechanic | Official Screeps | Overtick | Source |
| :--- | :--- | :--- | :--- |
| Market order lifetime | `30 days` wall-clock ms (`MARKET_ORDER_LIFE_TIME = 2_592_000_000`) | Fixed `864_000` ticks (`MARKET_ORDER_LIFE_TIME_TICKS`, ~30 days @ 3s/tick) | `overtick-types/src/constants.rs`, `overtick-engine/src/processor/market.rs` |
| PowerCreep spawn cooldown | `8 hours` wall-clock ms (`28_800_000`) | Fixed `9_600` ticks (`POWER_CREEP_SPAWN_COOLDOWN_TICKS`) | `overtick-types/src/power.rs`, `overtick-engine/src/processor/power_creeps.rs` |
| PowerCreep delete cooldown | `24 hours` wall-clock ms (`86_400_000`) | Fixed `28_800` ticks (`POWER_CREEP_DELETE_COOLDOWN_TICKS`) | `overtick-types/src/power.rs`, `overtick-engine/src/processor/power_creeps.rs` |
| `ControllerSign.datetime` | `Date.now()` at sign time | Deterministic `time * 3000` ms inside engine (`datetime_ms` preserved on JSON import) | `overtick-engine/src/processor/controller.rs`, `overtick-engine/src/screeps_json.rs` |
| `Game.market.getHistory()` buckets | Calendar UTC day (`YYYY-MM-DD`) | Deterministic `28_800`-tick buckets (`day-NNNN`, rolling 14 buckets per resource) | `overtick-engine/src/processor/market.rs` |
| Portal `unstableDate` | `Date.now() + PORTAL_UNSTABLE` ms | Tick-based `unstable_time` -> `decay_time = time + PORTAL_DECAY` | `overtick-types/src/entities.rs`, `overtick-engine/src/processor/structures.rs` |
| `Game.map.getRoomStatus().timestamp` | `Date.now()`-based epoch ms | Deterministic tick number (`end_time`) inside engine/V8; converted to Unix ms at `overtick-server` HTTP boundary | `overtick-runtime-v8/src/shim.js`, `overtick-server/src/http.rs` |
| `MarketOrder.createdTimestamp` | Wall-clock ms at creation | Omitted in engine/V8 `Game.market` orders (tick `created` exposed); synthesized as Unix ms in `overtick-server` HTTP API | `overtick-runtime-v8/src/shim.js`, `overtick-server/src/http.rs` |

---

## 2. Determinism: Seeded PRNG & Iteration Order

Official `@screeps/engine` calls unseeded `Math.random()` and iterates JavaScript
object/DB insertion order. `overtick-engine` uses deterministic `SplitMix64` / `mix64`
keyed on `(seed, room, time, entity_id)` and deterministic `BTreeMap` / sorted `Pos`
ordering:

| Mechanic | Official Screeps | Overtick | Source |
| :--- | :--- | :--- | :--- |
| Stronghold collapse & refill cadence | `Math.random()` jitter on collapse timer and tower refill timing | Fixed collapse window (`STRONGHOLD_DECAY_TICKS = 75_000`) and deterministic tick cadence | `overtick-engine/src/stronghold.rs` |
| Stronghold loot & guard selection | `Math.random()` reward/template rolls | Seeded `mix64` deterministic rolls from `(room, time, id)` | `overtick-engine/src/stronghold.rs` |
| `WorldDirectorMod` spawns | Unseeded random raid/deposit/PowerBank/Stronghold timers | Deterministic seeded rolls with weighted stronghold levels, SK large squads, and RCL 8 T3 boosts | `overtick-engine/src/director.rs` |
| Legacy `Spawn.createCreep` auto-name | `Math.random()` suffix | Deterministic `${spawn.name}_${Game.time}_${seq}` | `overtick-runtime-v8/src/shim.js` |
| `MovementPlanner` pull-chain deadlock tie-break | JS object insertion order | Sorted `Pos` order (identical on all valid moves; only affects rare simultaneous pull-chain deadlocks) | `overtick-engine/src/processor/movement.rs` |
| Cross-user Market stage order | Single user loop (allows tick-order `changeOrderPrice` front-running against `deal`) | Stage-ordered across all users (`create` -> `changePrice` -> `extend` -> `cancel` -> `deal`) to prevent order-dependent front-running | `overtick-engine/src/processor/market.rs` |
| NPC (`SourceKeeper` / `Invader` / `Stronghold`) pathing | Stale 5/50-tick `memory_move` cache + random tie-breaks | Live deterministic pathing (no stale path cache) and closest-resource SK binding; Stronghold uses deterministic focused target selection | `overtick-engine/src/npc.rs`, `overtick-engine/src/stronghold.rs` |

---

## 3. Strongly-Typed Integer Arithmetic

| Mechanic | Official Screeps | Overtick | Source |
| :--- | :--- | :--- | :--- |
| `POWER_BANK_HIT_BACK` fractional damage | IEEE-754 float `hits` (e.g., `100 - 0.5 = 99.5`; `1 - 0.5 = 0.5` survives 1 tick) | Integer `u32` `hits`: floors fractional damage while clamping surviving creeps to `>= 1` HP (preventing 0-HP living creeps) | `overtick-engine/src/processor/combat.rs` |
| Market order price & fee accounting | JS IEEE-754 `Number` credits | Unsigned integer millicredits (`u64`, `1000 = 1.000` credit); prices `< 0.0005` credit round to `0` (`ERR_INVALID_ARGS`) and expired-order fee refunds truncate cleanly to integer millicredits | `overtick-types/src/market.rs`, `overtick-engine/src/processor/market.rs`, `overtick-runtime-v8/src/shim.js` |
| `needed_gcl` threshold | Unrounded float `pow(level - 1, 2.4) * 1_000_000` | Integer `u64` via `.ceil() as u64` | `overtick-types/src/constants.rs` |
| `RoomName::from_str` | Accepts lowercase (`w0n0`) in some internal helpers | Strict uppercase Screeps canonical format (`[WE]\d+[NS]\d+`) | `overtick-types/src/coords.rs` |

---

## 4. Official Engine Bugs Intentionally Not Replicated

| Official Bug | Official Location | Overtick Behavior | Source |
| :--- | :--- | :--- | :--- |
| Nuke `upgradeBlocked` operator-precedence typo (`user && !invulnerable && !upgradeBlocked \|\| upgradeBlocked < gameTime`) | `nukes/tick.js:70-72` | Applies full `CONTROLLER_NUKE_BLOCKED_UPGRADE` (`200`) consistently only on owned, non-invulnerable controllers | `overtick-engine/src/processor/endgame.rs` |
| `attackController` JS falsy check (`!object.downgradeTime` resets timer if it lands on exact tick `0`) | `controllers/tick.js:33` | Explicit `Option<u32>` (`None` vs `Some(0)`) | `overtick-engine/src/processor/controller.rs` |
| Stronghold tower repair typo (`damagedRoads[0]` instead of `damagedStructures[0]`) | `stronghold.js:194` | Repairs the damaged structure list accurately | `overtick-engine/src/stronghold.rs` |
| `_diePowerCreep` container-drop scope omission (`global.js:47` omits `roomObjects`, skipping container transfer) | `processor/global.js:47`, `_diePowerCreep.js:39-57` | Transfers dead PowerCreep store into a container on the same tile before placing remainder in tombstone | `overtick-engine/src/processor/power_creeps.rs` |
| `Tombstone.creep` PowerCreep `level` off-by-one (`level * 1000` / `level * 100` instead of `(level + 1) * ...`) | `game/tombstones.js:195,215` | Exposes accurate `(level + 1) * 1000` `hitsMax` and `(level + 1) * 100` `storeCapacity` | `overtick-runtime-v8/src/shim.js` |

---

## 5. Opt-In & Private-Server Extensions

- **Terminal Nodes (`StructureTerminalNode`)**: Disabled by default (`World::terminal_nodes_enabled == false`) for classic MMO parity; opt-in via `World::enable_terminal_nodes()`.
- **Season 12 (`Season12Mod`)**: Optional `RuleMod` (`--season12` / `ServerConfig::enable_season12`), keeping classic rules untouched when off.
- **CPU Metering (`CpuMeter`)**: Native headless simulation uses `UnlimitedMeter`; Wasmtime uses deterministic `CalibratedFuel`; V8 uses wall-clock + `0.2 CPU/intent` + `TerminateExecution` watchdog.
- **Steam Auth (`POST /api/auth/steam-ticket`)**: Private-server/local-dev compatible ticket login mapping into local user accounts without requiring Valve Steamworks servers.
