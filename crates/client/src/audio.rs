//! STUB with the agreed interface: every call is a no-op. The arena branch's `audio.rs` replaces
//! this file at merge.
#![allow(dead_code, unused_variables)]

use godot::classes::Node;
use godot::prelude::*;
use tumblefire_core::Vec2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bus {
    Master,
    Music,
    Sfx,
    Ui,
    Voice,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Music {
    None,
    Menu,
    Battle,
    CardPick,
    Victory,
}

pub struct Audio {}

impl Audio {
    pub fn new(parent: Gd<Node>) -> Self {
        Self {}
    }
    pub fn play_ui(&mut self, id: &str) {}
    pub fn play(&mut self, id: &str, at: Option<Vec2>) {}
    pub fn set_music(&mut self, track: Music) {}
    /// `linear` in 0..=1.
    pub fn set_volume(&mut self, bus: Bus, linear: f32) {}
    pub fn update(&mut self, dt: f64) {}
}
