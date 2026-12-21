//! Tumblefire client as a Godot extension.
//!
//! * [`game_root`] - the one node in `main.tscn`: wires input, network, state and drawing.
//! * [`net`] - where messages come from: a remote server or an in-process room.
//! * [`view`] - what the client knows about the game, and what to show right now (interpolation).
//! * [`paint`] - drawing a [`view::Frame`].
//! * [`args`] - command line options, including the screenshot harness.

mod args;
mod game_root;
mod net;
mod paint;
mod view;

use godot::prelude::*;

struct TumblefireExtension;

#[gdextension]
unsafe impl ExtensionLibrary for TumblefireExtension {}
