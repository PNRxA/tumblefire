//! A blob for menus and the HUD: a [`Portrait`] by the arena's own painter, at any size.

use super::kit::*;
use crate::arena::blob::Portrait;
use crate::arena::brush::{Brush, Xf};
use godot::prelude::*;
use tumblefire_core::protocol::PlayerLook;

pub fn player_color(look: PlayerLook) -> Color {
    crate::style::colors::player(look.color)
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
    let zoom = k * pen.scale();
    // Small ones hardly move, and there are many of them.
    if r < 40.0 && pose.cheer.is_none() {
        let step = |v: f32| (v * 16.0).round() as i32;
        let steps = [pose.look.x, pose.look.y, pose.squash, pose.tilt].map(step);
        let gun = pose.gun.map(step);
        let key = ("blob", look, steps, gun, pose.dead, pose.blink, step(zoom));
        return pen.at(center, 0.0, v2(k, k), |pen| {
            pen.cached(&key, V2::ZERO, |b| {
                let (mut body, mut glow) = (Brush::zoomed(zoom), Brush::zoomed(zoom));
                portrait(look, pose, 0.0).paint(&mut body, &mut glow);
                b.append(&glow, Xf::IDENTITY);
                b.append(&body, Xf::IDENTITY);
            });
        });
    }
    let (mut body, mut glow) = (Brush::zoomed(zoom), Brush::zoomed(zoom));
    portrait(look, pose, time()).paint(&mut body, &mut glow);
    // Not additive here, which will do for a little light.
    glow.append(&body, Xf::IDENTITY);
    pen.at(center, 0.0, v2(k, k), |pen| pen.mesh(&glow));
}

fn portrait(look: PlayerLook, pose: Pose, time: f32) -> Portrait {
    Portrait {
        look,
        gaze: pose.look,
        squash: 1.0 - pose.squash.sqrt(),
        tilt: pose.tilt,
        dead: pose.dead,
        blink: pose.blink,
        gun: pose.gun,
        cheer: pose.cheer,
        time,
    }
}
