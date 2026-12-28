# POST NO BILLS

The look of the game: a wall in a bad part of town. *The world is concrete. Everything that talks
is a poster. Hard hits hurt the tape.*

1. **Solid things are concrete or steel, and words are on paper.** What you can stand on looks
   poured, bolted or nailed. What tells you something is a scrap that somebody pasted there.
2. **Strong colour belongs to players, bullets, spray paint and danger.** Walls and paper keep
   their saturation low, so that whatever moves is seen first.
3. **Damage is an event.** The picture is clean until something hits hard.

## Where things are

Everything is drawn in Rust (`crates/client/src`), into triangle meshes, plus a few shaders in
`godot/assets/shaders`.

| Module | |
|---|---|
| `style/colors.rs` | every colour with a name; colours and marks of players and teams; per theme, the paper, ink, wall and lamp of its billboard (`site`) |
| `style/ink.rs` | lines and prints: torn outlines (`gnawed`, `Brush::rough`), `scrawl`, `doodle`, `stripes`, `dots`, `overspray`, `drip`, `scratches` |
| `style/paper.rs` | `scrap`, `tape_strip`, `taped_corners`, `tear_offs`, `burst` |
| `style/surfaces.rs` | `concrete`, `warning_steel`, `planks`, `bricks`; on top of them `joints`, `cracks`, `holes`, `weeds`, a `coat` of paint and its `runs` |
| `style/fonts.rs` | the five typefaces and what each is for |
| `style/finish.rs` | materials; `Billboard`, which prints the scenery on a wall; `Finish`, the last pass; `Damage` |
| `ui/kit.rs`, `ui/kit/sheets.rs` | the interface: `Pen` and its panels, notes, tabs, rows, bars, tooltips; `button`, `slider`, `toggle` |
| `ui/cards.rs` | cards: `front`, `back`, and the smaller `slip`, `row`, `tile`, `chip` |
| `arena/slab.rs`, `arena/signs.rs` | platforms; lettering on concrete |
| `arena/dressing.rs` | what each theme hangs on its wall, writes on it and lets grow on its platforms, and what floats in its air |

## Rules of thumb

- **Outlines.** Things you must follow have three: ink, a paper-white rim, then their colour. The
  rim of a blob is what keeps it visible on any background; do not draw on it.
- **Shadows** are hard and fall down and to the right. Nothing is blurred, nothing glows but
  light, and nothing has round corners.
- **Dots** are printed at 45° and grow towards the dark side. Leave them out below text, on
  faces, icons and health bars.
- **Wear** (scratches, cracks, dirt) is for things, never for what must be read.
- **Randomness** comes from `hash` with a fixed seed. Something that jitters looks broken.
- **Never colour alone.** Players have a mark (`colors::player_mark`), teams a shape
  (`ui::teams::emblem`), upsides a plus and downsides a cross. Tests in `colors.rs` check that
  players and teams can be told apart with the common kinds of colour-blindness.
- **Our own things only**: no brands, no blood, nothing that anybody could take for a real gang.

| Typeface | For | From |
|---|---|---|
| Rubik Wet Paint (`logo`) | the name of the game | |
| Rubik Dirt (`display`) | titles, countdown, results | 44 px |
| Saira Stencil One (`display` below that, `stencil`) | names, buttons, numbers; capitals on buttons and cards | 16 px |
| Barlow Condensed (`body`) | whatever is read | 18 px |
| Sedgwick Ave Display (`Text::on_wall`) | tags on walls | |

## Something new

**A page.** Start with `page` and `window(ctx, &root, rect, "TITLE")`, which hangs from two strips
of tape and has its title on a yellow scrap. Inside: `button(.., ORANGE, ..)` for the one thing
most people want, `GO` to accept, `BLUE` for ways to other people, `PLAIN` for the rest and `BAD`
for what cannot be undone. Rows are `pen.list_row`, tabs `tabs`, small notes `pen.note`. All of
them show the focus of a gamepad by themselves; for something of your own, draw `pen.focus_ring`.

**A picture in the interface that keeps still** goes through `pen.cached(&key, at, |brush| ..)`.
The key must contain everything that the picture depends on. Round what changes a little all the
time, or it is painted anew with every frame.

**A theme** needs its scenery (`arena/backdrop.rs`), its `palette` (`arena/theme.rs`), its `site`
(`style/colors.rs`) and what it sounds like (`ambience` in `cues.rs`; a quiet loop without melodies,
words or anything that could be taken for a warning). The shader keeps only how bright the scenery is and prints that with
the paper and the ink of the site. So paint large, clear shapes in few tones, the sky lightest;
warm bright spots get the second ink (`lamp`). The scenery is redrawn ten times a second: slow
things look printed, quick ones would stutter.

**An element or a prop** that is solid goes to the `movers` layer in greys: the shader turns them
into concrete, with larger dots the darker they are. Colours become worn paint. What must stay
exact (signs, faces, lamps) belongs in the `main` layer, light in `glow`. Danger is red or has
barrier stripes, and nothing harmless has either; ledges are the exception, being yellow.

**An effect** has hard shapes with an ink outline: bursts, scraps, puffs like in a comic. Large
opaque ones are drawn behind players (`draw_behind` in `fx/particles.rs`). To hurt the tape, shake
the camera: `Finish` does the rest, unless the player has turned on *Reduce screen effects*. If you
add something that flashes or jumps, ask `finish::calm()` first.

**A hat, a pattern, an emote or an icon** is a stencil: a line of text with the outlines of its
pieces and a letter for the colour of each. `arena/stencil.rs` explains the format; it is cut into
triangles once and then stamped at any size. Tests check that every one can be cut.

- A hat (`arena/hats.rs`, units are hundredths of the radius of the blob): outlined, in the dull
  colours of `dye`, with halftone on its large pieces and *one* thing that has happened to it: a
  dent, a patch, a bullet hole. The rim of the sticker goes around it by itself. Pieces that move
  are stencils of their own.
- A pattern (`arena/flair.rs`) is a darker or lighter tone of the blob's own colour, never another
  colour, and happens near the edge: the face covers the middle.
- An icon (`ui/icons/art.rs`) is solid ink with holes in it, readable at 24 px. Every card has its
  own; a test says so.

**How rare a card is** shows in the print of its tape, not only in the colour: plain, striped,
chequered.

**The icon of the game** and the splash are in `ui/brand.rs`; `scripts/brand.sh` makes the files.

Look at everything of a kind side by side with `--proof=<sheet>`: hats, faces, moods, patterns,
small, crowd, trails, pops, poses, icons, chips, fronts, tiles, rows, lines, emotes, symbols or
brand. The four ways to print a card (fronts, tiles, rows, lines) have several pages: `--tab=1` is
the second. Look through them after changing the words on a card.

**Players come first.** Blobs are in front of explosions, big bullets and the colour of water; only
small bullets, the dots of water and numbers cross them. Name tags make room for each other. The
torn strips of the screen spare your own blob, cards, votes and whatever somebody is reading.

## Checking

Look at it: `scripts/screenshot.sh`, with `--screen=`, `--demo=` and `--fx-demo=<theme>` (see
[development.md](development.md)). `--net-debug` logs draw calls, triangles and how long a frame
takes. Shader errors only show up in the log. On a slow machine, count CPU time instead of frames:
Godot's `--fixed-fps 30 --quit-after 200` makes two runs comparable.

## What it costs

A frame of a fight must stay about as cheap as it was before all this. So:

- What moves slowly is printed seldom: the wall six times a second (`Billboard`), the strip with the
  players at most ten times, and only if it looks different (`ui/kit/still.rs` compares what is
  drawn). Anything on the wall is free until the next print.
- What stands still is a picture that is drawn once per map and size of the window (`Plate` in
  `style/finish.rs`): the scenery far and near, and the platforms that never move
  (`arena/ground.rs`). The game goes back to the mesh of those when the camera comes closer.
- Props and moving platforms keep their meshes (`Flock` in `arena/layers.rs`) and are only uploaded
  again when they look different. Their dots move along with them, too.
- Reading the screen in a shader costs as much as a good part of the arena. The damage does it only in
  the strips that slip, and has only those copied (`Finish`): a shader with a screen texture makes the
  engine copy the whole screen otherwise. The grain never reads it.
- Tinted areas (water, zones, light) go to the `dots` and `wash` layers, where the opacity of a vertex
  is the size of the dots.
- `--net-debug` also logs how many pictures were drawn so far. That number grows by 12 per second of the
  game for the wall (two pictures, six times) and by up to 10 for the strip, at any frame rate. If it
  grows with every frame, something is wrong.
