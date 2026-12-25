# overtick

Write your Screeps bot in Rust, test it in milliseconds, and ship the same
`.wasm` to Official Screeps.

- **5,000 ticks in 23 ms.** That is a one-room starter colony as native code, or
  111 ms as `.wasm` (Ryzen 9 9950X3D). Bot tests become ordinary `cargo test`s.
- **The real rules.** The engine is a Rust port checked against the official
  `@screeps/engine` 4.4.3 by differential tests and fuzzing. The same world and
  bot always give the same result, and every intentional difference is
  [documented](docs/DIVERGENCES.md).
- **One bot, three places.** The same code runs in the simulator, on your own
  server and on Official Screeps, without `wasm-bindgen`.
- **Replay what happened live.** Record your bot on the official server, re-run
  those ticks offline, and see which intents a new build would change.
- **A private server in one binary.** It speaks the official client protocol,
  runs JavaScript and Rust bots side by side, and loads an official `db.json`.

**Already have a `screeps-game-api` bot?** You can take just the pathfinder:
[`overtick-screeps`](overtick-screeps/README.md) replaces `screeps::pathfinder`
with the same results in 1.5–2.3× less time.

## Write a bot

```toml
[lib]
crate-type = ["cdylib", "rlib"]

[dependencies]
overtick-sdk = { git = "https://github.com/Xerxes-2/overtick" }

[dev-dependencies]
overtick-engine = { git = "https://github.com/Xerxes-2/overtick" }
overtick-sdk = { git = "https://github.com/Xerxes-2/overtick", features = ["native"] }
```

```rust
use overtick_sdk::{ScreepsBot, TickOut, WorldView};

#[derive(Default)]
pub struct MyBot;

impl ScreepsBot for MyBot {
    fn tick(&mut self, world: &WorldView<'_>, out: &mut TickOut<'_>) {
        for creep in world.my_creeps() {
            if let Some(source) = world.sources(creep.room).first() {
                let _ = out.creep(creep).harvest(source.id);
            }
        }
    }
}

overtick_sdk::export_bot!(MyBot);
```

[`colony-bot`](overtick-runtime-wasm/fixtures/colony-bot) is a fuller example.

## Test it

Start from a world in JSON: an official `db.json`, or a small scenario of your
own with the same object fields.

```rust
use my_bot::MyBot;
use overtick_engine::{SimRunner, load_screeps_world_str};
use overtick_sdk::{NativeBotAdapter, ResourceType};

#[test]
fn miner_fills_up() {
    let saved = load_screeps_world_str(include_str!("colony.json")).unwrap();
    let me = saved.user_ids["me"];

    let mut sim = SimRunner::new(saved.world);
    sim.seat_bot(me, "me", Box::new(NativeBotAdapter::new(MyBot)));
    sim.run_ticks(30);

    let room = &sim.world().rooms[&"W1N1".parse().unwrap()];
    assert_eq!(room.creeps[0].store.amount(ResourceType::Energy), 50);
}
```

`tests/colony.json` (a room without `terrain` is all plain):

```json
{
  "gameTime": 100,
  "users": { "me": "me" },
  "rooms": [{
    "name": "W1N1",
    "objects": [
      { "_id": "a1", "type": "source", "x": 10, "y": 10, "energy": 3000, "energyCapacity": 3000 },
      { "_id": "a2", "type": "controller", "x": 30, "y": 30, "level": 1, "user": "me" },
      { "_id": "a3", "type": "creep", "x": 11, "y": 10, "name": "miner", "user": "me",
        "body": [{ "type": "work", "hits": 100 }, { "type": "carry", "hits": 100 }],
        "hits": 200, "hitsMax": 200, "store": {}, "storeCapacity": 50, "ageTime": 1600 }
    ]
  }]
}
```

## Ship it to Official Screeps

```bash
cargo build --release --target wasm32-unknown-unknown
```

Upload the `.wasm` as a binary module (here `my_bot`) next to
[`bridge.js`](overtick-bridge-js/bridge.js), with this as `main`:

```js
const { createBridge } = require("bridge");
module.exports.loop = createBridge(require("my_bot"));
```

Build the bot and take `bridge.js` from the same overtick commit: the two share
a binary format that is versioned together.

## Run your own server

From a clone of this repository:

```bash
# A fresh 10×10 sector, saved to disk, with invaders, power banks and deposits
cargo run --release -p overtick -- serve --sector --director --db world.redb

# Continue from an official private server's save, with your code already loaded
cargo run --release -p overtick -- serve --load db.json \
    --load-user me --load-password secret --load-code ./dist
```

The Steam client signs in with a Steam ticket, which the server checks with a
[Steam Web API key](https://steamcommunity.com/dev/apikey) in `STEAM_KEY`;
without one, only password sign-in works.

Tools outside the client, such as an upload script, need a token. Stop the
server and make one; it does not expire, and whoever holds it controls the
account:

```bash
cargo run --release -p overtick -- token me --db world.redb

# A raw .wasm runs in Wasmtime
curl -H "X-Token: $SCREEPS_TOKEN" --data-binary @bot.wasm \
    http://127.0.0.1:21025/api/user/code
```

The server listens on `127.0.0.1:21025`; register, place a spawn and upload code as on
any private server. `--tick-ms` sets the speed, `--sectors WxH` a bigger world, `--seed` another map,
and `--season12` the Season 12 rules. `serve --help` lists the rest.

## Record and replay live games

Turn on the SDK's `blackbox` feature and call `out.set_blackbox(..)` each tick,
naming a `sink_room` whose visuals carry the recording. Then collect it and
work offline:

```bash
# Record the live bot (token in SCREEPS_TOKEN)
cargo run --release -p overtick-blackbox -- collect --sink-room E13N26 \
    --api-url https://screeps.com --shard shard3

# What happened in this room?
cargo run --release -p overtick-blackbox -- inspect --input slice.parquet \
    --from 100 --to 120 --room E13N26

# What would the new build have done differently?
cargo run --release -p overtick-blackbox --features replay -- diff \
    --base old.wasm --head new.wasm --input slice.parquet
```

---

Contributing: [ARCHITECTURE.md](ARCHITECTURE.md) has the design, and
`./scripts/check.sh` must pass. MIT licensed.
