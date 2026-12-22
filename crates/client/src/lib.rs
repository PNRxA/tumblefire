//! Tumblefire client as a Godot extension.
//!
//! * [`game_root`] - the one node in `main.tscn`: wires input, network, state and drawing.
//! * [`net`] - where messages come from: a remote server or an in-process room.
//! * [`view`] - what the client knows about the game, and what to show right now (interpolation).
//! * [`arena`] - drawing the world and everything that happens in it.
//! * [`audio`] - playing sounds and music; [`cues`] - which ones, when.
//! * [`fx`] - particles, camera shake and stains used by the arena.
//! * [`args`] - command line options, including the screenshot harness.

mod arena;
mod args;
mod audio;
mod cues;
mod fx;
mod game_root;
mod net;
mod view;

use godot::prelude::*;

struct TumblefireExtension;

#[gdextension]
unsafe impl ExtensionLibrary for TumblefireExtension {}
