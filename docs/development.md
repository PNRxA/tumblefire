# Development

You need Rust 1.97 or newer with edition 2024, and [Godot 4.7](https://godotengine.org/download)
(the standard build, not .NET) as `godot` in `PATH`, or its path in `GODOT`.

```sh
scripts/build.sh                                      # everything, and register the extension
scripts/run-client.sh --local                         # offline against bots
scripts/run-server.sh --port 7777                     # dedicated server
scripts/run-client.sh --connect=ws://127.0.0.1:7777 --name=Ada
```

Run `build.sh` again after changing Rust code. To make a standalone game, see
[releasing.md](releasing.md#exporting-locally).

## Checks

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

None of these need Godot. `cargo test -p tumblefire-core` covers codec, simulation and room logic;
`cargo test -p tumblefire-server` plays over real sockets.

```sh
# Two headless players for a minute, optionally in a certain room.
cargo run -p tumblefire-server --example bot -- ws://127.0.0.1:7777 60 2 [CODE]
# The same in a room of their own, in teams, with a bot, and one who watches; all options are
# explained in the example.
cargo run -p tumblefire-server --example bot -- ws://127.0.0.1:7777 60 3 create mode=hill teams=2 bots=expert spectate=1
# Bots against bots at full speed, with statistics: 4 bots, 30 simulated minutes, seed 1.
cargo run --release -p tumblefire-core --example botlab -- 4 30 1 [mode=stock teams=2 levels=easy,hard]
```

`crates/core/tests/soak.rs` puts rooms through everything at once (people coming, going, coming
back, watching, voting and changing the rules, in every mode with and without teams) and watches
for stalls, growing queues, and clients who believe something else than the room. A short version
is among the tests; the long one takes the minutes to simulate per combination:

```sh
SOAK=30 cargo test -p tumblefire-core --test soak -- --ignored --nocapture
# Where the hills are that people fight over, drawn as a picture per map.
cargo run -p tumblefire-core --example map_preview -- /tmp/hills 1 hills
```

How the controls feel can be measured: `cargo test -p tumblefire-client feel_report -- --ignored
--nocapture` plays scripted and bot matches over pretended connections, and prints how far the
picture is from the truth (`LAG=80,20` for only that connection).

Tests count work (ticks simulated, things in the arena) instead of looking at the clock, or they
would fail whenever the machine is busy. Limits on the time are checked on request; do that on an
idle machine after changing something in the simulation or the prediction:

```sh
TIMED=1 cargo test --release -p tumblefire-core --test perf --test cards -- --nocapture --test-threads 1
TIMED=1 cargo test --release -p tumblefire-core --lib trials_count -- --nocapture
TIMED=1 cargo test --release -p tumblefire-client every_map_is_fine -- --nocapture
```

## Client options

They follow a `--`, unless a script passes them on: `./tumblefire.x86_64 -- --local`.

| Option | |
|---|---|
| (none) | main menu |
| `--connect=ws://host:port` | straight into a game on a server (`wss://` works too) |
| `--local` | straight into an offline game |
| `--demo=<scenario>` | scripted scene for working on the interface: `round`, `countdown`, `roundend`, `cardpick`, `catchup`, `waiting`, `matchend`, `suddendeath`, `killfeed`, `spectate` |
| `--screen=<page>` | open `menu`, `customize`, `join`, `friend` (a friend's code), `settings`, `connecting`, `disconnected`, `controls`, `pause`, `setup` (the rules; of the running game with `--local` or `--connect`), `browser` (public rooms of the server given with `--connect`), `editor` (the map workshop), `scoreboard`, `codex`, `profile`, `howto`, `welcome`, `graduated`, `range`, `data`, `online` or `ending` (for the host of a game that friends join by code) |
| `--mode=hill`, `--teams=2`, `--ff`, `--points=3`, `--fill=6`, `--bots=easy,expert`, `--mutators=rush,giants`, `--map=picnic,tilt`, `--lives=`, `--hill=`, `--bomb=` | rules of an offline game, also for `--screen=setup`; modes are `last`, `hill`, `potato` and `stock` |
| `--lobby-tab=twists` | which part of the setup page to show: `twists`, `maps` or `cards` |
| `--spectate` | only watch |
| `--tab=<n>` | which tab to open on pages that have some (`codex`, `customize`, `profile`), from 0 |
| `--tutorial`, `--practice` | straight into the lesson, or onto the practice range |
| `--profile=<file>` | keep stats and unlocks in this file, even if the run is scripted (which otherwise keeps none); `--profile=demo` pretends that somebody has played for weeks |
| `--editor-map=<map>` | open the map editor with a copy of a built-in map (`old-mill`, `blank`, ...), a map from the library, a file, or a share code; with `--connect`, that server is only where OPEN A ROOM goes |
| `--maps-dir=<path>` | the library of the map editor; default `user://maps`, or an empty one for scripted runs |
| `--press=1.5:game_pause,3:click@960x500` | scripted input: `<seconds>:<action>`; `+` holds; `pad1:` and so on say which (pretended) gamepad: `3:pad1:join,4:+pad1:stick@80x-60,9:pad1:unplug`; `drag@10x20>300x400@shift`, `key@ctrl+z` and `clip@text` are for the editor, `@/path/to/file` reads a script from a file; everything it can do: `Press::parse` in `input.rs` |
| `--couch=3` | that many players on this screen from the start, on pretended gamepads; bots with `--autoplay` |
| `--host-online` | straight into a game that friends can join by code, with the rules of an offline game; the code is in the log if the run is scripted |
| `--join-code=7K3M-QX9D` | straight into a friend's game |
| `--relay-only` | as if *Hide my IP address* were switched on, both for hosting and for joining |
| `--online=<state>` | pretend that such a game is going like that, for working on the interface: `offline`, `ready`, `starting`, `online0` ... `online15` (so many guests), `closed`, `removed` (somebody was, by the host), `refused` (there is no new code), `renewing`, `retrying`, `cannothide` (the lilypad server is too old for a host who hides), `failed`, `direct` or `relayed` |
| `--name=...`, `--room=CODE` | player name; join a specific room |
| `--autoplay` | let a bot play for you |
| `--lag=80,20[,120]` | with `--connect`: pretend that messages take 80 ms each way, give or take 20 (and that everything stalls for 120 now and then) |
| `--net-debug` | numbers about connection and prediction, on screen and once per second in the log, there with draw calls and triangles |
| `--no-prediction` | show your blob as the server reports it (also in the settings: *Instant controls*) |
| `--fx-demo[=<map>][,cards\|fresh\|absurd\|astray\|tall\|wide\|flat]` | offline match on a map with one of everything, plus staged effects; or a real map by name, on which `cards`, `fresh` and `absurd` hand out a few, the newest or far too many cards; `astray` keeps most players off the sides; `tall`, `wide` and `flat` are the most extreme arenas (all options: `arena/demo.rs`) |
| `--shot=/abs/path.png`, `--shot-after=<s>` | save a screenshot (default after 3 s), then quit |
| `--proof=<sheet>` | everything of one kind side by side: hats, card icons ... (see `ui/proofs.rs`) |
| `--brand=<directory>` | save the pictures for the icons and the splash; `scripts/brand.sh` does the rest |
| `--quit-after=<s>` | quit after this long |

With `TUMBLEFIRE_LOG_AUDIO=1` in the environment, the client logs every sound it plays, and which
music and ambience it changes to.

`scripts/screenshot.sh out.png [client options]` takes a screenshot on a virtual display (needs
`xvfb`).

## Games between friends

They need the address of a [lilypad server](https://github.com/PNRxA/lilypad): `LILYPAD_SERVER` in the
environment, either when the game starts, or, for builds to give away, when it is compiled. The
former counts, and empty means unset. Without one, both buttons are grey. Scripted runs say in
their log what there is, but never the address:

```
[online] available: yes, address built in: no
```

To try it on one machine, with a lilypad server of your own (`cargo build` in a clone of it):

```sh
lilypad-server --data /tmp/lily --public-host 127.0.0.1 &
export LILYPAD_SERVER=$(lilypad-server --data /tmp/lily --public-host 127.0.0.1 address)
godot --path godot -- --host-online --autoplay --quit-after=120   # says "the code is ..."
godot --path godot -- --join-code=7K3M-QX9D
```

`cargo test -p tumblefire-client online::` does the same without a picture, and starts all it needs,
also a lilypad server from before 0.1.5, which cannot hide anybody, and a guest from before 0.2.0, who
is not let in.

## Looks

Everything is drawn by code. What the game looks like, which module does what, and how to give
something new its looks: [style.md](style.md).

## Sounds

The finished files are committed; you need nothing to play or build with them. To change or add
some, edit `tools/audio/manifest.json` and run `python3 tools/audio/generate.py`, which needs
ffmpeg and an [ElevenLabs](https://elevenlabs.io) API key in `ELEVENLABS_API_KEY`. Then run
`scripts/build.sh`, so that Godot imports them, and commit the `.import` files as well. Details:
[tools/audio/README.md](../tools/audio/README.md), also on which music plays when.

Which effect plays when is in `crates/client/src/cues.rs`, also which ambience belongs to which theme. Tests
check that whatever the code plays is in the manifest, and that nothing in there is left over. A sound
may serve for something else at another pitch, unless that would mislead: no two things that a player
answers differently should sound the same, least of all a warning.
