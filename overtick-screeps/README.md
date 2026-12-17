# overtick-screeps

`screeps::pathfinder` for bots built on
[`screeps-game-api`](https://github.com/rustyscreeps/screeps-game-api), searched
inside the bot's own wasm by `overtick-pathfinder` instead of the game's native
`PathFinder`.

- **Same results.** Path, ops, cost and `incomplete` match the official
  PathFinder: checked against the official native module by differential fuzzing,
  and against the runtime's `PathFinder` by a `screeps-game-api` bot on
  `overtick-server` (`tests/server_e2e.rs`).
- **Faster.** On real shard terrain, under Node 26, searches took 1.5–2.3× less
  time than the official `PathFinder.search`; only searches of a few ops break
  even.
- **Fewer trips to JS.** Terrain is read from the game once per room and kept for
  the life of the wasm instance; room callbacks and cost matrices stay in Rust.

## Use

```toml
[dependencies]
overtick-screeps = { git = "https://github.com/Xerxes-2/overtick" }
```

Swap the import; `search`, `search_many`, `SearchOptions`, `SearchGoal` and
`SearchResults` keep their signatures.

```rust
// use screeps::pathfinder::{self, MultiRoomCostResult, SearchOptions};
use overtick_screeps::pathfinder::{self, MultiRoomCostResult, SearchOptions};

let opts = SearchOptions::new(|room| match matrices.get(&room) {
    Some(m) => m.into(), // &LocalCostMatrix
    None => MultiRoomCostResult::Default,
})
.max_ops(20_000);
let res = pathfinder::search(from, to, 1, Some(opts));
```

The one change is what a room callback returns: `MultiRoomCostResult<'a>` holds
overtick's `CostMatrix`, borrowed or owned. `.into()` makes one from:

| From | Cost |
| --- | --- |
| `&pathfinder::CostMatrix` | none: borrowed, the fastest |
| `pathfinder::CostMatrix` | none |
| `&LocalCostMatrix` | a 2500-byte copy (it is column-major; overtick's is row-major) |
| `&screeps::CostMatrix` | a copy out of JS, then as `&LocalCostMatrix` |

To keep matrices you build yourself, keep them as `pathfinder::CostMatrix`
(`convert::cost_matrix` turns a `LocalCostMatrix` into one).

## Behavior

- Options are coerced as the official driver does: `0` means the default, and
  `max_ops` or `max_cost` past 2^31 becomes 1.
- A search reaching a room with no terrain throws the official
  `Error: Could not load terrain data`.
- `search` and `search_many` reuse one search memory per thread; a search
  started from inside a room callback gets its own. `PathFinder` holds a memory
  of your own, and `PathFinder::with_terrain` takes any `TerrainProvider`.
- `convert` maps `Position`, `RoomName`, `LocalCostMatrix` and
  `LocalRoomTerrain` to overtick's types and back.

The Screeps runtime has no `TextDecoder` or `TextEncoder`, which wasm-bindgen's
glue needs: load a polyfill first, as
[`fixtures/pathfinder-bot/loader.js`](fixtures/pathfinder-bot/loader.js) does.
