# Maps

Every arena is 32 x 18 m. Maps are drawn from a shuffled bag, so each comes up once before any
repeats. They are plain data in [`crates/core/src/maps/mod.rs`](../crates/core/src/maps/mod.rs);
`cargo run -p tumblefire-core --example map_preview -- out_dir` draws their layouts as SVG.

| | |
|---|---|
| ![](maps/proving-ground.jpg) | **Proving Ground**<br>A bit of everything: a seesaw in the middle, drifting platforms, pits at both ends. |
| ![](maps/siege-works.jpg) | **Siege Works**<br>Seesaws under ledges with boulders. Roll one off, and whoever stands on the other end flies. |
| ![](maps/hot-crossing.jpg) | **Hot Crossing**<br>Rope bridges over a lake of lava, wrecking balls overhead. The planks can be shot out. |
| ![](maps/old-mill.jpg) | **Old Mill**<br>A windmill that swats jumpers, and two water wheels to ride. |
| ![](maps/cold-storage.jpg) | **Cold Storage**<br>An icy warehouse full of crates, glass, and things that really should not be stored together. |
| ![](maps/tilt.jpg) | **Tilt**<br>Pinball: rubber bumpers, launch pads, and a drain in the middle. |
| ![](maps/cutting-room.jpg) | **Cutting Room**<br>Lifts and shuttles between saw blades, with spikes against camping. |
| ![](maps/loose-moorings.jpg) | **Loose Moorings**<br>Islands and swings with nothing at all underneath. |
| ![](maps/picnic.jpg) | **Picnic**<br>Grass, a table, three branches. Nothing to blame but your aim. |
| ![](maps/cloud-nine.jpg) | **Cloud Nine**<br>Three islands, updrafts in between, and clouds that hold you for just a moment. |
| ![](maps/lost-luggage.jpg) | **Lost Luggage**<br>Conveyor belts that feed each other through portals in the walls. Mind the suitcases. |
| ![](maps/the-pier.jpg) | **The Pier**<br>A plain jetty. Falling off means a swim, not the end. |
| ![](maps/topsy-turvy.jpg) | **Topsy Turvy**<br>Two shafts in which down is up. The ceilings are for standing on. |
| ![](maps/low-tide.jpg) | **Low Tide**<br>A harbour basin with rafts and barrels adrift, some of which go off. |

## What maps are made of

A `MapDef` says everything there is to know about a map; nothing is special-cased by name.

| | |
|---|---|
| Platforms | boxes, circles and convex polygons; `Ground`, `Ice`, `Bouncy`; one-way, moving on rails, spinning, as a **conveyor belt** or **crumbling** a moment after somebody lands |
| Props and joints | crates, barrels, planks, boulders, wheels, on hinges, ropes and motors |
| Pads and hazards | launch pads, lava, spikes, saws |
| **Wind** | pushes everything in an area, steadily or in gusts |
| **Gravity** | scales gravity in an area, down to upside down |
| **Water** | carries what is light, slows bullets, is swum in |
| **Portals** | two ends; whoever goes into one comes out of the other, just as fast, and so do bullets and crates |

`MapDef::validate` lists everything wrong with a map; the limits are in `protocol::limits`.
