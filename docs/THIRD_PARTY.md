# Third-party notices

What Tumblefire is built from. Every download contains the full texts, in `licenses/` (game) or
`licenses.txt` (server); they are collected by `tools/package/licenses.sh`.

| Component | Used for | Licence |
|---|---|---|
| [Godot Engine](https://godotengine.org) 4.7 | the client runs on it | MIT; its own components are listed in `licenses/godot.txt` |
| [godot-rust (gdext)](https://github.com/godot-rust/gdext) | Rust bindings for Godot | MPL-2.0 |
| [Rapier](https://rapier.rs) | physics | Apache-2.0 |
| [Tokio](https://tokio.rs), [Tungstenite](https://github.com/snapview/tungstenite-rs) | networking | MIT; MIT or Apache-2.0 |
| [rustls](https://github.com/rustls/rustls), [ring](https://github.com/briansmith/ring) | TLS for `wss://` | Apache-2.0, ISC or MIT; Apache-2.0 and ISC |
| [webpki-roots](https://github.com/rustls/webpki-roots) | Mozilla's root certificates | CDLA-Permissive-2.0 |
| other Rust crates | | see `licenses/rust-crates.txt`, or `python3 tools/package/crate_licenses.py` |
| [Lilita One](https://fonts.google.com/specimen/Lilita+One) | display font | SIL OFL 1.1, [text](../godot/assets/fonts/LilitaOne-OFL.txt) |
| [Fredoka](https://github.com/hafontia/Fredoka-One) | body font | SIL OFL 1.1, [text](../godot/assets/fonts/Fredoka-OFL.txt) |

Sound effects, music and announcer were generated with [ElevenLabs](https://elevenlabs.io), see
[`tools/audio`](../tools/audio/README.md). All graphics are drawn by the game's own code or made
for it.
