# Changelog

What a bot or a server owner has to change, newest first.

## 0.1.3 — 2026-12-28

Nothing to change. `SimRunner::step_tick` returns the `TickReport` of the tick, so
a simulation sees which queued intents were refused.

## 0.1.2 — 2026-12-27

**Bots**

- On the official or a vanilla server, bundle the new `bridge.js`: with the old
  one, every frame fails to decode while a power creep's tombstone is in sight.

## 0.1.1 — 2026-12-27

Nothing to change. `overtick-blackbox export` writes a recorded tick as a world to
simulate from, and the bridge costs less for empty creeps, tombstones and ruins.

## 0.1.0 — 2026-12-25

The first tagged release. Coming from a pinned commit (`94497fc0` or later):

**Bots**

- Depend on `overtick-sdk` alone; drop `overtick-types` and
  `overtick-pathfinder`. Game types are in `overtick_sdk::types`, path search in
  `overtick_sdk::pathfinder`.
- `view::X`, `out::X` and `native::X` are now `overtick_sdk::X`; `types::boosts::X`
  and `types::commodities::X` are now `types::X`.
- `rules` holds only `can_place_construction_site`.
- A panic is logged. Override `ScreepsBot::on_panic` to save something first, and
  `ScreepsBot::before_decode` to time the decode.
- `host::cpu_used` and `host::has_terminal_connection` work without a `WorldView`.
- `RoomState` has no `actions` or `npc_move`; bots always got them empty.

**Simulators**

- `World.rooms` holds `overtick_engine::Room`, which derefs to `RoomState` and has
  `actions` and `npc_move`. Turn a `RoomState` into one with `.into()`.
- `LoggedAction`, `LoggedActionKind`, `NpcMoveMemory` and `BotOutput` are in
  `overtick_engine`.

**Servers**

- Bots are billed and timed out by thread CPU time, not wall time.
- `ArrayBuffer` and WASM memory count toward a JavaScript bot's memory limit.
- `--start-at` holds the world still until a set time; `overtick token` issues a
  player's token; a NixOS module is in the flake ([guide](docs/SERVER.md)).
- Older saves load unchanged.
