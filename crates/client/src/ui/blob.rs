//! A blob for menus and the HUD: a [`Portrait`] by the arena's own painter, at any size.

use super::kit::*;
use crate::arena::blob::Portrait;
use crate::arena::brush::{Brush, Xf};
use godot::prelude::*;
use tumblefire_core::protocol::{PLAYER_COLORS, PlayerLook};

pub fn player_color(look: PlayerLook) -> Color {
    rgb(PLAYER_COLORS[look.color as usize % PLAYER_COLORS.len()])
}

#[derive(Clone, Copy)]
pub struct Pose {
    /// Where the eyes look; length up to 1.
    pub look: V2,
    /// Stretch, 1 = round. Keeps the volume.
    pub squash: f32,
    pub tilt: f32,
    pub dead: bool,
    pub blink: bool,
    /// Direction of the gun, if it should be drawn.
    pub gun: Option<f32>,
    /// How long it has been celebrating, if it is.
    pub cheer: Option<f32>,
}

impl Default for Pose {
    fn default() -> Self {
        Self {
            look: v2(0.35, 0.05),
            squash: 1.0,
            tilt: 0.0,
            dead: false,
            blink: false,
            gun: None,
            cheer: None,
        }
    }
}

/// Draws a blob of radius `r` around `center`.
pub fn blob(pen: &mut Pen, center: V2, r: f32, look: PlayerLook, pose: Pose) {
    let k = r / Portrait::R;
    let portrait = Portrait {
        look,
        gaze: pose.look,
        squash: 1.0 - pose.squash.sqrt(),
        tilt: pose.tilt,
        dead: pose.dead,
        blink: pose.blink,
        gun: pose.gun,
        cheer: pose.cheer,
        time: time(),
    };
    let zoom = k * pen.scale();
    let (mut body, mut glow) = (Brush::zoomed(zoom), Brush::zoomed(zoom));
    portrait.paint(&mut body, &mut glow);
    // Not additive here, which will do for a little light.
    glow.append(&body, Xf::IDENTITY);
    pen.at(center, 0.0, v2(k, k), |pen| pen.mesh(&glow));
}
