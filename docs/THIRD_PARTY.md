# Third-party notices

What Tumblefire is built from. Every download contains the full texts, in `licenses/` (game) or
`licenses.txt` (server); they are collected by `tools/package/licenses.sh`. The server's container image
has them in `/usr/share/doc/tumblefire-server/licenses.txt`.

| Component | Used for | Licence |
|---|---|---|
| [Godot Engine](https://godotengine.org) 4.7 | the client runs on it | MIT; its own components are listed in `licenses/godot.txt` |
| [godot-rust (gdext)](https://github.com/godot-rust/gdext) | Rust bindings for Godot | MPL-2.0 |
| [Rapier](https://rapier.rs) | physics | Apache-2.0 |
| [Tokio](https://tokio.rs), [Tungstenite](https://github.com/snapview/tungstenite-rs) | networking | MIT; MIT or Apache-2.0 |
| [rustls](https://github.com/rustls/rustls), [ring](https://github.com/briansmith/ring) | TLS for `wss://` | Apache-2.0, ISC or MIT; Apache-2.0 and ISC |
| [Lilypad](https://github.com/PNRxA/lilypad), [iroh](https://www.iroh.computer) | games between friends by code | by the maker of this game, MIT; MIT or Apache-2.0 |
| [webpki-roots](https://github.com/rustls/webpki-roots) | Mozilla's root certificates | CDLA-Permissive-2.0 |
| other Rust crates | | see `licenses/rust-crates.txt`, or `python3 tools/package/crate_licenses.py` |
| [Rubik Wet Paint](https://fonts.google.com/specimen/Rubik+Wet+Paint) | font: logo | SIL OFL 1.1, [text](../godot/assets/fonts/RubikWetPaint-OFL.txt) |
| [Rubik Dirt](https://fonts.google.com/specimen/Rubik+Dirt) | font: titles | SIL OFL 1.1, [text](../godot/assets/fonts/RubikDirt-OFL.txt) |
| [Saira Stencil One](https://fonts.google.com/specimen/Saira+Stencil+One) | font: names, buttons, numbers | SIL OFL 1.1, [text](../godot/assets/fonts/SairaStencilOne-OFL.txt) |
| [Barlow Condensed](https://fonts.google.com/specimen/Barlow+Condensed) | font: everything that is read | SIL OFL 1.1, [text](../godot/assets/fonts/BarlowCondensed-OFL.txt) |
| [Sedgwick Ave Display](https://fonts.google.com/specimen/Sedgwick+Ave+Display) | font: tags on walls | SIL OFL 1.1, [text](../godot/assets/fonts/SedgwickAveDisplay-OFL.txt) |

Sound effects and music were generated with [ElevenLabs](https://elevenlabs.io), see
[`tools/audio`](../tools/audio/README.md). All graphics are drawn by the game's own code or made
for it.
