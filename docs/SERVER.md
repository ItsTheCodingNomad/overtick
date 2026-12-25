# Running and joining a server

- [Run a server](#run-a-server): for the person hosting
- [Play on a server](#play-on-a-server): for everyone, the host included

## Run a server

### 1. Get a Steam key

Players sign in through Steam, which the server checks with a
[Steam Web API key](https://steamcommunity.com/dev/apikey). One key serves
everybody. Treat it like a password: the server reads it from the environment
variable `STEAM_KEY`, so keep it out of command lines and Git.

### 2. Start it

**With Cargo**, from a clone of this repository, once `STEAM_KEY` is exported:

```bash
cargo run --release -p overtick -- serve --sector --director \
    --tick-ms 1000 --db world.redb --bind 0.0.0.0:21025
```

**With Nix**, without a clone: replace `cargo run --release -p overtick --` by
`nix run github:Xerxes-2/overtick#overtick --`, here and below. The first run
compiles the server.

**On NixOS**, as a service that starts at boot:

```nix
{
  inputs.overtick.url = "github:Xerxes-2/overtick";

  outputs = { nixpkgs, overtick, ... }: {
    nixosConfigurations.myhost = nixpkgs.lib.nixosSystem {
      modules = [
        overtick.nixosModules.overtick
        {
          services.overtick = {
            enable = true;
            address = "0.0.0.0";
            environmentFile = "/etc/overtick.env"; # STEAM_KEY=...
          };
          # Only over Tailscale; `openFirewall = true` opens every interface.
          networking.firewall.interfaces.tailscale0.allowedTCPPorts = [ 21025 ];
        }
      ];
    };
  };
}
```

Create `/etc/overtick.env` yourself, readable by root only. The world is saved
in `/var/lib/overtick/world.redb`, and `journalctl -u overtick` shows the log.

The first line the server prints must say `steam=true`. If it says
`steam=false`, it did not get the key.

### 3. Choose the world

These flags matter most; `overtick serve --help` lists the rest. On NixOS they
go in `services.overtick.settings`, as in `settings.sectors = "2x2"`. Setting
any replaces the module's defaults, `sector`, `director` and `tick-ms = 1000`.

| Flag | Effect |
| :--- | :--- |
| `--db FILE` | Saves the world. Without it, stopping the server loses everything |
| `--sector`, `--sectors WxH` | One 10×10 sector, or a grid of them |
| `--seed N` | Another number gives another map |
| `--director` | Adds invaders, power banks and deposits |
| `--tick-ms N` | Milliseconds per tick; the default is 200 |
| `--season12` | Season 12 rules |
| `--start-at TIME` | Holds the world still until then; see below |

The map flags only apply to a new world: once the `--db` file holds one, that
one continues.

**A common start.** With `--start-at 2026-12-31T20:00+11:00` (the offset from UTC
is required) a new world stays at tick 1 until that moment, so nobody gets a
head start. Until then players can sign in, place a spawn, move it by
respawning, and upload code. Construction sites, flags and console commands
wait for the first tick, and are lost if the server restarts before it.
Restarting is otherwise safe: the server waits again, or runs at once if the
time has passed.

### 4. Let your friends in

Anyone who can reach the port can register, and the connection is not
encrypted. Do not open it to the internet. Share a local network, or a private
one such as [Tailscale](https://tailscale.com), and give your friends your
address there and the port, 21025.

### 5. Give out tokens

A player who uploads code from outside the game needs a token. They must have
signed in once and picked a name. Stop the server first, because it locks the
database:

```bash
cargo run --release -p overtick -- token NAME --db world.redb
```

On NixOS:

```bash
sudo systemctl stop overtick
sudo overtick token NAME --db /var/lib/overtick/world.redb
sudo systemctl start overtick
```

Send it privately. It controls the account, does not expire, and cannot be
revoked yet.

### Back up and update

Stop the server before you copy the `--db` file; a copy of a running one may be
damaged. Before an update, take a backup. Bots uploaded as a raw `.wasm` may
need a rebuild from the same overtick commit.

## Play on a server

### 1. Connect

1. Start Screeps from Steam and add a private server with the address and port
   the host gave you. Leave the server password empty.
2. The first time, pick a user name.
3. Choose a room and place your spawn.

### 2. Upload your code

The in-game editor works as usual. To upload from your own tools, ask the host
for a token. The commands below expect it in `SCREEPS_TOKEN`; replace `HOST` by
the server's address.

**An overtick SDK bot**, as a raw `.wasm`:

```bash
curl -H "X-Token: $SCREEPS_TOKEN" --data-binary @bot.wasm \
    http://HOST:21025/api/user/code
```

This runs in Wasmtime and replaces your JavaScript branches on the server. The
console shows its log but cannot run commands.

**A JavaScript bot**, or a `.wasm` loaded by JavaScript, as on the official
server: point your upload script at `http://HOST:21025` with the token. Or, for
a single file:

```bash
jq -n --rawfile main main.js '{branch: "default", modules: {main: $main}}' |
    curl -H "X-Token: $SCREEPS_TOKEN" -H "Content-Type: application/json" \
        -d @- http://HOST:21025/api/user/code
```

Both answer `{"ok":1,…}` on success, and `{"error":…}` with the reason
otherwise.

### If you cannot sign in

| Message | Cause |
| :--- | :--- |
| `authentication method is not supported` | The server has no `STEAM_KEY` |
| `could not reach Steam` | The server got no usable answer from Steam; its log has the reason, such as a refused key |
| `could not authenticate` | Steam rejected your ticket; restart Steam and the game |
