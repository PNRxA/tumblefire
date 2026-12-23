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
//! * [`catalog`] - facts about cards.
//! * [`progress`] - statistics, and what they unlock; [`career`] keeps them up to date.
//! * [`guide`] - what there is on the maps; [`tutorial`] - the lesson for new players.
//! * [`settings`] / [`args`] - what the player configured / command line options.
//! * [`files`] - keeping statistics and settings safe on the disk.

// Nothing is unloaded under the threads of tests.
#![cfg_attr(test, allow(clippy::disallowed_methods))]

mod app;
mod arena;
mod args;
mod audio;
mod career;
mod catalog;
mod controls;
mod couch;
mod cues;
mod editor;
#[cfg(test)]
mod feel;
mod files;
mod fx;
mod game_root;
mod guide;
mod input;
mod net;
mod predict;
mod progress;
mod session;
mod settings;
mod shots;
mod style;
mod tutorial;
mod ui;
mod view;

use godot::prelude::*;

struct TumblefireExtension;

#[gdextension]
unsafe impl ExtensionLibrary for TumblefireExtension {}
