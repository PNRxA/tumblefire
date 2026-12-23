//! Where the mouse goes: to the map, or to the panels. What is pressed on one of them stays there
//! until it is let go.

use super::im::Im;
use super::tools::{Editor, Mods};
use crate::ui::kit::V2;
use tumblefire_core::Vec2;

/// A place on the map.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub at: Vec2,
    /// How far one may be off, m.
    pub reach: f32,
    /// Not covered by a panel or a dialog.
    pub free: bool,
}

#[derive(Default)]
pub struct Hand {
    /// Pressed on the map, so that everything until the release goes there.
    drawing: bool,
    /// Holding the right or middle button.
    panning: bool,
}

impl Hand {
    pub fn panning(&self) -> bool {
        self.panning
    }
    pub fn pan(&mut self, on: bool, spot: Spot) {
        self.panning = on && (self.panning || spot.free);
    }

    /// `still`: nothing on the map reacts to the mouse unless it is pressed there.
    pub fn moved(&mut self, ed: &mut Editor, spot: Spot, mods: Mods, still: bool) {
        if self.drawing || (spot.free && !still) {
            ed.drag(spot.at, spot.reach, mods);
        } else {
            ed.hover = None;
        }
    }

    pub fn press(
        &mut self,
        ed: &mut Editor,
        im: &mut Im,
        at: V2,
        spot: Spot,
        mods: Mods,
        double: bool,
    ) {
        if spot.free && !im.holds() {
            im.moved(at);
            self.drawing = true;
            ed.press(spot.at, spot.reach, mods, double);
        } else {
            // Whatever it does to a number is a step of its own.
            ed.doc.pause();
            im.button(at, true);
        }
    }
    pub fn release(&mut self, ed: &mut Editor, im: &mut Im, at: V2, spot: Spot, mods: Mods) {
        if std::mem::take(&mut self.drawing) {
            im.moved(at);
            ed.release(spot.at, spot.reach, mods);
        } else {
            im.button(at, false);
        }
    }

    /// Lets go of everything, where it is: the buttons may be released without anybody here
    /// getting to know.
    pub fn let_go(&mut self, ed: &mut Editor, im: &mut Im) {
        *self = Self::default();
        ed.finish_gesture();
        im.let_go();
    }
}
