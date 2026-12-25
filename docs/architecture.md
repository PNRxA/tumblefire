# How it fits together

```
crates/core     protocol, simulation, rooms, bots, cards, maps - no networking, no engine
crates/server   websocket transport: one task per connection, one per room
crates/client   Godot extension: input, interpolation, drawing, sound
godot/          Godot project; the extension library is copied to godot/bin/ by build.sh
tools/audio     generates the sounds; tools/brand the icons; tools/package the archives' extras
```

The server is authoritative. `core::room::Room` takes `ClientMsg`s, steps the
[Rapier](https://rapier.rs) world at 60 Hz, and yields a reliable, ordered outbox per member plus
snapshots (30 Hz). The server puts these on a websocket; offline play calls the same `Room` inside
the client, one tick per input, without any delay. So there is only one set of rules.

Online, the client shows the arena some 60 ms in the past (as little as the connection allows),
interpolating between snapshots and applying each event when its tick is shown. The player's own
blob is shown in the present: `predict.rs` runs the server's movement code ahead of the snapshots
and corrects it with each of them, and `shots.rs` does something similar for the bullets. The
server uses exactly one input per tick, from a small queue (`room/inputs.rs`), which is what makes
this exact. Anything new that moves a blob must be in `Sim::step`, and if it has a memory, in
`OwnState`, or `Sim::rewind` must at least put back what was predicted; `cargo test -p
tumblefire-client feel` notices if it is not. The predictor also has to know whatever the movement
of blobs depends on: cards, mutators and teams.

The server and the client may run on different systems, whose C libraries disagree about the last
bit of `sin` and the like. So the core gets those from `math.rs`, clippy refuses the ones of the
standard library there (`crates/core/clippy.toml`), and Rapier is built with
`enhanced-determinism`.

A player who leaves keeps a ghost in the room (`room/ghosts.rs`) for `Timing::rejoin_grace`, with
score, statistics and cards. The private token from the first welcome turns it back into a player.
Somebody who goes from playing to watching keeps their claims in the same way.

- **Protocol**: `crates/core/src/protocol/`. One postcard-encoded message per binary frame. The
  rules are at the top of `mod.rs`. Bump `PROTOCOL_VERSION` with any change to those types.
- **Units**: metres, seconds, radians; y points down; the 32 x 18 m arena is centred on the origin
  (60 px per metre at 1920x1080).
- **Cards** are entries in `cards::CARDS` that modify `stats::Stats`, the only thing the
  simulation reads. A new card is usually one entry; new behaviour is a new field there plus the
  code in the simulation that honours it. What bullets do to whom they hit belongs in
  `Sim::bullet_hit`, and in `Sim::detonate` for those that stick first. Print the list with
  `cargo run -p tumblefire-core --example catalog > docs/cards.md`.
- **Maps** are `MapDef` data in `maps/mod.rs`, sent to clients in full.
- **Bots** turn what they see of the simulation into the same input frames that people send. What
  they may think about per tick is limited (`bots::THINKING`), in units of work rather than time.
- **Godot** holds a single node. The scene is built and drawn in Rust; the only assets are fonts,
  sounds and the icon.

## Several players on one screen

`couch.rs` decides who sits in which of the four seats, and with what device. Every seat is an
ordinary member of the room with its own connection (`Link` in `session.rs`); offline, these are
places in the same `LocalRoom`. The picture comes from one of them, the *feed*. The others only
contribute what is private, such as card offers and what the server made of their inputs, and keep
the last public events, so that another one can take over without a gap when the feed's player
leaves. Each has its own `Predictor`. Neither the server nor the protocol knows about couches.

## Games between friends

`net/online.rs` looks after everything about them, and is the only client module that knows
[Lilypad](https://github.com/PNRxA/lilypad). The host's game runs the ordinary server in its own
process (`net/home.rs`: a thread with its own Tokio runtime), as a *house*: a single private room
where everybody ends up. It listens on loopback only, at one port for the people on this machine and
at another for guests. Lilypad finds that by a code, and a guest's client connects to a port on its
own machine from where Lilypad carries the connection across. So on both sides `Remote` talks to an
ordinary server, and prediction, couches, custom maps and reconnecting need nothing special.

- A `Target` says how to get there by its `Via`: an address, home, or a code. The port behind a code
  changes, and so may the code, so tickets for coming back are filed by the key that the host has
  proven to own (`Online::host`, `Flow::arrived`). `Online::way` turns a `Via` into an
  address as soon as there is one; until then, `GameRoot` waits with the page "Connecting".
- Whether to hide one's address is two settings, one for hosting and one for joining, on the pages
  where that begins. They are read once: a hosted game keeps the choice in `Online` for all its codes,
  a joined one in the `Flow` for every way back (`Flow::choose`, `Flow::kept`). What is shown during a
  game comes from the `View`, never from the settings. Where a choice is already made, the switch is
  locked and says why (`Hide::state` in `ui/online.rs`).
- A host who hides does it for everybody: Lilypad makes the guests hide, too, or does not let them in.
  A guest hears of it on the way there (`Online::hides_everyone`). It is never taken for their own
  choice, but holds for every way back, and for whatever code they type after that one has stopped
  working (`Kept::Everyone`), as that page says that they are hidden. A host with a modified game could
  still choose to see the address of a guest who does not hide, so the only sure way for a guest is
  their own switch. If the lilypad server is too old for this, there is no code
  (`Status::CannotHide`), and only the host can decide to be seen instead (`Online::stop_hiding`).
- Two versions of Lilypad need not go together even if ours speak the same protocol: since 0.2.0 it
  does not let older guests join. They hear that from the lilypad server (`version_words`).
- A guest has another address after each time that the code is entered (`PeerTable::guest_ip`), so a
  limit per address stops nobody. In a hosted game there is nothing to guess: whoever has the code
  gets into its only room. On a dedicated server there are the codes of private rooms, for which all
  guests share an allowance (`Visitors::guesses`).
- A code that leads nowhere is final (`Way::Wrong`), also if the host has changed it only a moment
  ago. Coming back by itself after a hiccup never asks for the code again, but uses the connection
  that Lilypad still has, so it cannot run into that.
- Nothing here blocks a frame: `Online` is polled, and gives the interface a `View` of plain values.
  If the library stays silent for 40 seconds, it counts as broken. If the server's thread ends,
  the game says so and returns to the menu.
- If the lilypad server is gone, nobody new can come. Guests who are connected directly play on.
  Relayed ones play through that server, so they are thrown out if it stays away for more than a few
  seconds.
- When the host leaves, the server says goodbye first, and only then the tunnel is closed.
- The host's room keeps a list of the guests who have a place in it (`Doorman::guests`), including
  those who may still return. It changes all the time: whoever joins again through Lilypad has
  another address, so `Online` asks for it at the moment it is needed. Computers without anybody on
  that list are cut off after 30 seconds, or strangers with the code could take up all connections.
- When the host removes somebody, the server closes the door (`Doorman::take_removal`), so that
  nobody comes back as somebody new. Then, and when the host gets a new code, computers without
  anybody on the list become strangers (`Doorman::set_strangers`): for five seconds they can still
  return to a place they had, but not take a new one, whether the door is open or not. After that
  they are cut off. Whoever shares a computer with somebody who may stay is only out of the room. A
  guest whose computer was cut off (`Way::Removed`) does not try to come back.
- Quitting waits for Lilypad's goodbyes for half a second at most. Its threads may take longer, and
  Godot unloads the library in the meantime, so `net/stay.rs` keeps it loaded until the process ends.
  That also covers the threads of the hosted game, of connections by address and of the list of
  rooms, whether or not Lilypad is in use.
- On Linux, whoever writes to a connection that is gone gets the signal SIGPIPE, which would end the
  game without a word, as Godot does not ignore it. Lilypad blocks it in its threads, and
  `stay::survive_hangups` in ours. A new thread or runtime that writes to a connection needs that, too.
- The code is shown only to the host, and not while they merely watch. Guests see how they are
  connected instead. The code of the room itself means nothing here and is never shown.

## Rules, teams and modes on screen

`ui/state.rs` keeps two sets of rules: the settings (what the host wants, shown and edited in
`ui/lobby.rs` by way of the `Form` in `ui/rules.rs`) and the setup of the running round, from which
everything else is drawn. Objectives come with the snapshots: `ui/modes.rs` shows them in the HUD,
`arena/hill.rs` in the arena. Votes and chat live in `ui/social.rs` and are drawn by `ui/talk.rs`,
public rooms in `ui/browser.rs`. The rooms themselves are described in `docs/server.md`.

## Input

What to press is up to `controls.rs`; `input.rs` turns events into deeds and input per device.
