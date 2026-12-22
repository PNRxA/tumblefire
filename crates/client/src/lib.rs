//! Tumblefire client as a Godot extension.
//!
//! * [`game_root`] - the one node in `main.tscn`: wires everything together.
//! * [`app`] - the state machine: menu, connecting, playing, connection lost.
//! * [`session`] - one stay in a room, from [`net`] (a server, an in-process room, or a scripted
//!   demo) to [`view`] (what the client knows, and what to show right now).
//! * [`paint`] - drawing the arena; [`audio`] - sound.
//! * [`ui`] - menus, HUD and card picks, on top of the arena.
//! * [`input`] - keyboard, mouse and gamepad.
//! * [`settings`] / [`args`] - what the player configured / command line options.

mod app;
mod args;
mod audio;
mod game_root;
mod input;
mod net;
mod paint;
mod session;
mod settings;
mod ui;
mod view;

use godot::prelude::*;

struct TumblefireExtension;

#[gdextension]
unsafe impl ExtensionLibrary for TumblefireExtension {}
