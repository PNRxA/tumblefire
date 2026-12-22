//! Tumblefire client as a Godot extension.
//!
//! * [`game_root`] - the one node in `main.tscn`: wires everything together.
//! * [`app`] - the state machine: menu, connecting, playing, connection lost.
//! * [`session`] - one stay in a room, from [`net`] (a server, an in-process room, or a scripted
//!   demo) to [`view`] (what the client knows, and what to show right now), with [`predict`]
//!   and [`shots`] showing the local blobs and their bullets without delay.
//! * [`arena`] - drawing the world and everything that happens in it, with the help of [`fx`]
//!   (particles, camera shake, stains).
//! * [`audio`] - playing sounds and music; [`cues`] - which ones, when.
//! * [`ui`] - menus, HUD and card picks, on top of the arena.
//! * [`editor`] - the map workshop: library and editor for one's own maps.
//! * [`couch`] - who plays on this machine, with what.
//! * [`input`] - what is being held on which device; [`controls`] - what that is for.
//! * [`settings`] / [`args`] - what the player configured / command line options.

mod app;
mod arena;
mod args;
mod audio;
mod controls;
mod couch;
mod cues;
mod editor;
#[cfg(test)]
mod feel;
mod fx;
mod game_root;
mod input;
mod net;
mod predict;
mod session;
mod settings;
mod shots;
mod ui;
mod view;

use godot::prelude::*;

struct TumblefireExtension;

#[gdextension]
unsafe impl ExtensionLibrary for TumblefireExtension {}
