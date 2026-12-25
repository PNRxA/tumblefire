<p align="center"><img src="docs/screenshots/menu.jpg" alt="Tumblefire's main menu" width="840"></p>

**Tumblefire** is a physics-based party arena shooter. Two to eight round fellows with guns roll,
jump and shoot each other off seesaws, rope bridges and windmills. Whoever loses a round picks an
upgrade card, so the losers get steadily more ridiculous until somebody has won five rounds.

- **Post no bills.** The world is concrete and everything that talks is a poster: torn paper, wet
  paint, barrier tape, and hits so hard that the picture tears.
- **Everything is physical.** Crates, barrels, boulders and bridges can be shot, shoved, dropped on
  people and blown up. Recoil moves you. So does everyone else.
- **[100 cards](docs/cards.md)** that stack and combine: homing chewing gum, boomerang shotguns, a
  gun that is mostly an engine.
- **[22 maps](docs/maps.md)**, from lava lakes and circus cannons to a pinball
  table and upside-down space stations.
- **Four modes**: last blob standing, king of the hill, hot potato and stock, each for everybody on
  their own or in teams, with ten twists from low gravity to one hit.
- **Build your own maps** in the workshop, with everything the built-in ones have. Try them on the
  spot, share them as a line of text or a file, or open a room online with one: everybody who
  joins gets it by themselves.
- **Play with friends by code.** *Host online* starts a game on your computer and shows a code;
  friends type it and are in. No server, no forwarded port.
- **Drop in any time.** Join a running match, get cards to catch up, and play. Bots fill the empty
  seats and make room when people arrive.
- **Up to four on one couch**, with a gamepad each (or one of you on mouse and keyboard), offline
  or together in a friend's game or a room on a server. Press A to join in, whenever you like.
- **New here?** A two-minute lesson shows how it works, a practice range lets you try any card on
  patient targets, and the codex explains every card, map and hazard.
- **Dress up.** Hats, faces, patterns, trails, knock-outs and victory poses, most of them unlocked by
  playing. Your statistics stay on your machine.
- **Online or offline**, on Linux, Windows and macOS, with mouse and keyboard or a gamepad.

| | |
|---|---|
| ![A fight on Hot Crossing](docs/screenshots/hot-crossing.jpg) | ![Choosing a card](docs/screenshots/card-pick.jpg) |
| ![Six blobs, many explosions](docs/screenshots/chaos.jpg) | ![The podium](docs/screenshots/match-end.jpg) |

<details>
<summary>More pictures</summary>

| | |
|---|---|
| ![Four on one couch](docs/screenshots/couch.jpg) | ![A fight on the Proving Ground](docs/screenshots/proving-ground.jpg) |
| ![The rules of a match](docs/screenshots/setup.jpg) | ![Dressing up](docs/screenshots/customise.jpg) |
| ![The map workshop](docs/screenshots/workshop.jpg) | ![The codex](docs/screenshots/codex.jpg) |

</details>

## Get it

Download the zip for your system from the
**[releases page](https://github.com/PNRxA/tumblefire/releases)**, unpack it, and start it.

| System | Start | First time |
|---|---|---|
| Windows x86_64 | `tumblefire.exe` | SmartScreen warns, as the game is not signed: *More info*, *Run anyway* |
| macOS 11+ (Apple silicon and Intel) | `Tumblefire.app` | right-click, *Open*, or allow it in *System Settings > Privacy & Security*. If it is "damaged": `xattr -dr com.apple.quarantine Tumblefire.app` |
| Linux x86_64 | `./tumblefire.x86_64` | needs OpenGL 3.3 and glibc 2.35 (Ubuntu 22.04, Debian 12 or newer) |

The download for macOS may appear some hours after the others. Newer, unreleased builds are attached
to the runs of the [Release
workflow](https://github.com/PNRxA/tumblefire/actions/workflows/release.yml) (needs a GitHub login).
Or [build it yourself](#build-it).

## Controls

| | Keyboard and mouse | Gamepad |
|---|---|---|
| Roll | A / D or arrows | left stick |
| Jump, wall jump | W, Up or Space | A or LB |
| Fast fall, drop through ledges | S or Down | left stick down |
| Aim | mouse | right stick |
| Fire | left button | RT |
| Pulse: shoves blobs and props, deflects bullets | right button | LT or RB |
| Reload | R | X |
| Pick a card | click, or 1 2 3 | left stick or d-pad, then A |
| Emotes | 1 2 3 4 | d-pad |
| Scores | Tab | View / Back |
| Pause | Esc | Menu / Start |
| Join on the same screen | Enter | A or Menu / Start |
| Drop out | pause menu | hold View / Back for a second |

All of this except joining and dropping out can be changed under **Settings > Change controls**, as
well as the dead zones, the aiming speed, and which stick does what.

If a gamepad runs out of battery, its player has 20 seconds to reconnect it or to pick up another.

## Rules

- **A round** ends when at most one blob is left; that one scores. Falling out of the
  arena counts as leaving life. Off its side, you have three seconds to make it back, unless you
  are more than some 8 m beyond the edge. The first to win **five** rounds wins the match, and the
  next one starts by itself.
- **Cards**: after each round, everybody but its winner chooses one of three. They last until the
  end of the match.
- **Sudden death**: after 40 seconds, the arena closes in.
- **Late?** You drop in from the sky, unless the round is nearly over. If the others have cards
  already, you get to choose as many as they have (the median, to be exact), in the middle of the
  fight if you like.
- **Disconnected?** Come back to the same room within 90 seconds and you have your score and cards
  again. If you left in the middle of a round, you wait for the next one.
- **Statistics and unlocks**: what you play against nobody but beginner bots, to fewer than three
  points, with one hit being enough, or on maps from the workshop is "just for fun". It is counted
  apart and unlocks nothing. Whoever leaves any other match before it is over ends their
  winning streak, unless the connection is to blame or nobody else is left.
- **Bots** fill rooms up to three players by default. The host of a room changes that in the pause
  menu, down to none.

## Play online

### With friends, by code

**Host Online** starts a game on your computer, with your rules, and shows a code such as
`7K3M-QX9D`. Friends choose **Join with Code** and type it; lower case, spaces and dashes do not
matter. The code is on the pause menu, too, where you see who has come, and can stop letting people
in: those who are there can stay, and return if they lose the connection. The game lasts as long as
you are in it, and the next one has a new code.

It is easiest if everybody has the newest version of the game. What it takes is that a guest's is not
older than the host's: **games before 0.4.0 cannot join a host with 0.4.0 or later**. The other way
round works, with hosts from 0.2.0 on. If two versions do not go together, the game says who has to
update.

You can also remove somebody there. That closes the door, as they still have the code: **New Code**
makes that one useless and opens the door again. Whoever is there stays, and whoever loses the
connection after that gets back to their seat with the new one.

Who can see what:

- Computers connect directly where they can, so **you and your guests can see each other's internet
  (IP) address**, including those in the local network. This is so even if there is no direct way and
  the game is relayed, which it says next to the ping.
- With *Hide my IP address (slower)*, everything takes a detour through the lilypad server. There is
  one switch where you host and one where you join, each for itself, and a game stays as it began:
  - **If the host hides, everybody is hidden**: neither the host nor the guests see anybody's address,
    whatever the guests have chosen. (A host whose own game is older than 0.3.0 hides only themselves.)
  - **A guest who hides** keeps their own address from the host, and may still see the host's.
  - A host with a modified game could still choose to see the addresses of guests who do not hide
    themselves, so **the only sure way for a guest is their own switch**.
- **Whoever runs the lilypad server sees everybody's address**, and who plays with whom, hidden or
  not.
- All of it is encrypted on its way. Still, the lilypad server is what brings the computers together,
  so whoever runs it **could in principle read or change the game**. Play with a server you trust.
- To connect directly, the game asks your router for an open port, whether you host or join (UPnP,
  NAT-PMP or PCP; many routers have this switched off, and it is not a must). It is a single UDP
  port that leads to nothing but the game, and only while a game with a code is running: it is given
  back at the end, or, after a crash, by the router within two hours. While you hide your address, or
  the host hides everybody's, your router is left alone.

This needs a [lilypad server](https://github.com/PNRxA/lilypad), which knows the codes. If both
buttons are grey, the build has none; [here](docs/development.md#games-between-friends) is how to
set it. Everything else works without it.

The lilypad server should be 0.2.0 or newer: with an older one, a friend whose game is too old only
hears that the host could not be reached. And a host can only hide with 0.1.5 or newer. Otherwise there
is no code then, and the page where it would be says why: either the server is updated, or the host
switches hiding off there. That never happens by itself.

### On a server

Somebody has to run a server; there is no official one. Enter its address under **Settings >
Server**, such as `ws://203.0.113.5:7777` or `wss://play.example.com`. Then:

- **Quick Play** joins the fullest public room, or opens one.
- **Find a Room** lists the public rooms, to join or to watch.
- **New Room** opens your own, with your rules. Give friends the code shown in the pause menu.
- **Room Code** gets them in.

Whoever opened a room is its host and can change rules and bots at any time (pause menu, *Rules and
bots*). Troublemakers can be muted there, removed by the host of a private room, or voted out of a
public one.

The first start makes up a name for you; change it in the menu. Namesakes in a room get a number.

Your own blob reacts at once, whatever the connection; the server has the last word. If you would
rather see exactly what the server sees, turn off *Instant controls* in the settings.

To run a server, take `tumblefire-server` from the releases page, or Docker:

```sh
./tumblefire-server --port 7777
docker run -d -p 7777:7777 ghcr.io/pnrxa/tumblefire-server
```

It is a single program with no state and little appetite. Options, deployment, Unraid and TLS for
`wss://`: **[docs/server.md](docs/server.md)**.

## Release it

Open the [Release workflow](https://github.com/PNRxA/tumblefire/actions/workflows/release.yml), press
**Run workflow**, tick the box for publishing, and type a new version such as `0.2.0`. GitHub builds
and tests everything, and publishes the release some 25 minutes later. The downloads for the Mac may
follow later, as GitHub does not always have a Mac to spare.
The server's image goes to ghcr.io and, once set up, to Docker Hub.
Details: **[docs/releasing.md](docs/releasing.md)**.

## Build it

With Rust 1.97+ and Godot 4.7 as `godot` in `PATH`:

```sh
scripts/build.sh                   # build everything, set up the Godot project
scripts/run-client.sh --local      # play against bots
scripts/run-server.sh              # or run a server
```

The game is a Rust workspace: `crates/core` is the entire game without graphics or network,
`crates/server` puts it on websockets, and `crates/client` draws it, as a Godot extension written
with [godot-rust](https://github.com/godot-rust/gdext).

| | |
|---|---|
| [docs/development.md](docs/development.md) | setup, checks, client options, screenshots, sounds |
| [docs/architecture.md](docs/architecture.md) | how it works, how to add cards and maps |
| [docs/server.md](docs/server.md) | hosting |
| [docs/releasing.md](docs/releasing.md) | making a release, CI, exports |
| [docs/cards.md](docs/cards.md), [docs/maps.md](docs/maps.md) | what is in the game |
| [docs/THIRD_PARTY.md](docs/THIRD_PARTY.md) | third-party notices |
