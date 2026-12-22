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
the client, so there is only one set of rules. The client shows the arena slightly in the past,
interpolating between snapshots and applying each event when its tick is shown.

- **Protocol**: `crates/core/src/protocol/`. One postcard-encoded message per binary frame. The
  rules are at the top of `mod.rs`. Bump `PROTOCOL_VERSION` with any change to those types.
- **Units**: metres, seconds, radians; y points down; the 32 x 18 m arena is centred on the origin
  (60 px per metre at 1920x1080).
- **Cards** are entries in `cards::CARDS` that modify `stats::Stats`, the only thing the
  simulation reads. A new card is usually one entry; new behaviour is a new field there plus the
  code in the simulation that honours it. Print the list with
  `cargo run -p tumblefire-core --example catalog > docs/cards.md`.
- **Maps** are `MapDef` data in `maps/mod.rs`, sent to clients in full.
- **Bots** turn what they see of the simulation into the same input frames that people send.
- **Godot** holds a single node. The scene is built and drawn in Rust; the only assets are fonts,
  sounds and the icon.
