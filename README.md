# Tumblefire

A physics-based party arena shooter for 2-8 blobs, with upgrade cards between rounds and drop-in
multiplayer. Rust server, Rust ([gdext](https://github.com/godot-rust/gdext)) + Godot 4.7 client.

## Run it

Needs Rust (edition 2024) and Godot 4.7 as `godot` in `PATH` (or set `GODOT`).

```sh
scripts/build.sh                                      # everything, and register the extension
scripts/run-client.sh --local                         # offline against bots
scripts/run-server.sh --port 7777                     # dedicated server
scripts/run-client.sh --connect=ws://127.0.0.1:7777 --name=Ada
```

A/D or arrows roll, W/Space jumps (also off walls), mouse aims, left button fires, right button
pulses, R reloads, 1-4 emote, Tab shows the scores, Esc pauses. Gamepads work too; see the settings page.

| Client option | |
|---|---|
| (none) | main menu |
| `--connect=ws://host:port` | straight into a game on a server (`wss://` works too) |
| `--local` | straight into an offline game |
| `--demo=<scenario>` | scripted scene for working on the interface: `round`, `countdown`, `roundend`, `cardpick`, `catchup`, `waiting`, `matchend`, `suddendeath`, `killfeed`, `spectate` |
| `--screen=<page>` | open `menu`, `customize`, `join`, `settings`, `connecting`, `disconnected`, `pause` or `scoreboard` |
| `--press=1.5:game_pause,3:click@960x500` | scripted input: `<seconds>:<action>`; `+` holds; see `input.rs` |
| `--name=...`, `--room=CODE` | player name; join a specific room |
| `--autoplay` | let a bot play for you |
| `--fx-demo[=desert,closing]` | offline match on a map with one of everything, plus staged effects (options: `arena/demo.rs`) |
| `--shot=/abs/path.png`, `--shot-after=<s>` | save a screenshot (default after 3 s), then quit |
| `--quit-after=<s>` | quit after this long |

`scripts/screenshot.sh out.png [client options]` does this on a virtual display (needs `xvfb`).

Hosting, Docker, TLS: [docs/server.md](docs/server.md).

## How it fits together

```
crates/core     protocol, simulation, rooms, cards, maps - no networking, no engine
crates/server   websocket transport: one task per connection, one per room
crates/client   Godot extension: input, interpolation, drawing
godot/          Godot project; the extension library is copied to godot/bin/ by build.sh
```

The server is authoritative. `core::room::Room` takes `ClientMsg`s, steps at 60 Hz, and yields a
reliable, ordered outbox per member plus snapshots (30 Hz). The server puts these on a websocket;
offline play calls the same `Room` inside the client. The client shows the arena 100 ms in the
past, interpolating between snapshots and applying each event when its tick is shown.

- **Protocol**: `crates/core/src/protocol/`. One postcard-encoded message per binary frame. The
  rules are at the top of `mod.rs`. Bump `PROTOCOL_VERSION` with any change to those types.
- **Units**: metres, seconds, radians; y points down; the 32 x 18 m arena is centred on the origin
  (60 px per metre at 1920x1080).
- **Cards** are entries in `cards::CARDS` that modify `stats::Stats`, the only thing the
  simulation reads. **Maps** are `MapDef` data in `maps.rs`, sent to clients in full.

## Develop

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
cargo run -p tumblefire-server --example bot -- ws://127.0.0.1:7777 5 2   # headless clients
```

Without Godot: `cargo test -p tumblefire-core` covers codec, simulation and room logic;
`cargo test -p tumblefire-server` plays over real sockets.
