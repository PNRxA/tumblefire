//! A blob for menus and the HUD. To be swapped for the arena's renderer: everything goes through
//! [`blob`], and the counts below bound what the customise screen offers.

use super::kit::*;
use godot::prelude::*;
use std::f32::consts::{PI, TAU};
use tumblefire_core::protocol::{PLAYER_COLORS, PlayerLook};

/// Same numbers and same order as in the arena.
pub const FACES: u8 = 6;
pub const HATS: u8 = 9;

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
}

impl Default for Pose {
    fn default() -> Self {
        Self { look: v2(0.35, 0.05), squash: 1.0, tilt: 0.0, dead: false, blink: false, gun: None }
    }
}

/// Draws a blob of radius `r` around `center`.
pub fn blob(pen: &mut Pen, center: V2, r: f32, look: PlayerLook, pose: Pose) {
    let base = player_color(look);
    let base = if pose.dead { mix(base, rgb(0x5b5472), 0.75) } else { base };
    let scale = v2(1.0 / pose.squash.sqrt(), pose.squash.sqrt());
    pen.at(center, pose.tilt, scale, |pen| {
        if let Some(a) = pose.gun {
            pen.at(V2::ZERO, a, V2::ONE, |pen| {
                pen.round(rect(r * 0.5, -r * 0.24, r * 1.15, r * 0.48), r * 0.12, rgb(INK));
                pen.round(rect(r * 0.6, -r * 0.14, r * 0.96, r * 0.28), r * 0.08, rgb(0x59506f));
            });
        }
        pen.circle(V2::ZERO, r, base.darkened(0.55));
        pen.circle(V2::ZERO, r * 0.91, base.darkened(0.16));
        pen.circle(v2(-r * 0.05, -r * 0.08), r * 0.8, base);
        pen.at(v2(-r * 0.42, -r * 0.5), -0.7, V2::ONE, |pen| {
            pen.ellipse(V2::ZERO, v2(r * 0.2, r * 0.1), Color::WHITE.with_alpha(0.55));
        });
        if pose.dead {
            for side in [-1.0, 1.0] {
                let e = v2(side * r * 0.32, -r * 0.08);
                let d = r * 0.14;
                pen.line(e - v2(d, d), e + v2(d, d), r * 0.09, rgb(INK));
                pen.line(e + v2(-d, d), e + v2(d, -d), r * 0.09, rgb(INK));
            }
            pen.arc(v2(0.0, r * 0.55), r * 0.2, PI * 1.15, PI * 1.85, r * 0.08, rgb(INK));
        } else {
            face(pen, r, look.face % FACES, pose.look, pose.blink);
        }
        hat(pen, r, look.hat % HATS);
    });
}

fn eye(pen: &mut Pen, at: V2, r: f32, look: V2, blink: bool) {
    if blink {
        pen.line(at - v2(r * 0.8, 0.0), at + v2(r * 0.8, 0.0), r * 0.35, rgb(INK));
        return;
    }
    let size = v2(0.92, 1.12) * r;
    pen.ellipse(at, size + v2(1.0, 1.0) * r * 0.16, rgb(INK).with_alpha(0.55));
    pen.ellipse(at, size, Color::WHITE);
    let pupil = at + look * r * 0.42;
    pen.circle(pupil, r * 0.54, rgb(INK));
    pen.circle(pupil - v2(r * 0.17, r * 0.2), r * 0.19, Color::WHITE);
}

fn face(pen: &mut Pen, r: f32, face: u8, look: V2, blink: bool) {
    let ink = rgb(INK);
    // The whole face shifts with the gaze, which makes the ball look round.
    let o = look * r * 0.18 + v2(0.0, -r * 0.08);
    let at = |x: f32, y: f32| o + v2(x, y) * r;
    // (offset, size) of the eyes
    let eyes: &[(f32, f32)] = match face {
        1 => &[(0.0, 0.38)],
        3 => &[(-0.31, 0.3), (0.33, 0.2)],
        _ => &[(-0.32, 0.25), (0.32, 0.25)],
    };
    for &(x, size) in eyes {
        eye(pen, at(x, 0.0), size * r, look, blink);
        let side = -x.signum();
        match face {
            // half asleep
            2 if !blink => {
                let lid: Vec<V2> = (0..=10)
                    .map(|i| {
                        at(x, -0.02)
                            + V2::from_angle(PI + i as f32 / 10.0 * PI) * r * v2(0.27, 0.32)
                    })
                    .collect();
                pen.poly(&lid, ink);
            }
            // up for a fight
            5 => pen.line(at(x - 0.26 * side, -0.36), at(x + 0.25 * side, -0.17), r * 0.12, ink),
            _ => {}
        }
    }
    if matches!(face, 0 | 4) {
        for x in [-0.55, 0.55] {
            pen.ellipse(at(x, 0.33), v2(0.12, 0.075) * r, rgb(0xff4d66).with_alpha(0.5));
        }
    }
    let mouth = at(0.0, 0.46) + v2(look.x * 0.05, 0.0) * r;
    match face {
        4 => {
            let grin: Vec<V2> = (0..=14)
                .map(|i| {
                    mouth + v2(0.0, -0.07 * r) + V2::from_angle(i as f32 / 14.0 * PI) * r * 0.25
                })
                .collect();
            pen.poly(&grin, ink);
            pen.fill(
                rect(mouth.x - r * 0.17, mouth.y - r * 0.07, r * 0.34, r * 0.08),
                Color::WHITE,
            );
        }
        5 => pen.arc(mouth + v2(0.0, r * 0.08), r * 0.19, PI * 1.2, PI * 1.8, r * 0.08, ink),
        _ => {
            pen.arc(mouth - v2(0.0, r * 0.08), r * 0.21, PI * 0.15, PI * 0.85, r * 0.08, ink);
            if face == 3 {
                let fang = [v2(0.03, 0.1), v2(0.14, 0.07), v2(0.09, 0.22)];
                pen.poly(&fang.map(|p| mouth + p * r), Color::WHITE);
            }
        }
    }
}

fn hat(pen: &mut Pen, r: f32, hat: u8) {
    let ink = rgb(INK);
    let line = (r * 0.055).max(1.5);
    let at = |x: f32, y: f32| v2(x * r, y * r);
    match hat {
        // party cone
        1 => {
            let cone = [at(-0.4, -0.78), at(0.02, -1.75), at(0.42, -0.78), at(0.0, -0.7)];
            pen.poly_outlined(&cone, rgb(0xff7ac6), line, ink);
            pen.line(at(-0.27, -1.02), at(0.2, -1.15), r * 0.1, rgb(YELLOW));
            pen.circle(at(0.02, -1.75), r * 0.17, ink);
            pen.circle(at(0.02, -1.75), r * 0.12, rgb(YELLOW));
        }
        // crown
        2 => {
            let crown = [
                at(-0.55, -0.72),
                at(-0.68, -1.42),
                at(-0.32, -1.12),
                at(0.0, -1.55),
                at(0.32, -1.12),
                at(0.68, -1.42),
                at(0.55, -0.72),
                at(0.0, -0.62),
            ];
            pen.poly_outlined(&crown, rgb(YELLOW), line, ink);
            pen.circle(at(0.0, -0.95), r * 0.1, rgb(RED));
            for s in [-0.35, 0.35] {
                pen.circle(at(s, -0.92), r * 0.07, rgb(BLUE));
            }
        }
        // top hat
        3 => {
            let tube = [at(-0.45, -0.85), at(-0.52, -1.7), at(0.52, -1.7), at(0.45, -0.85)];
            pen.poly_outlined(&tube, rgb(0x40385c), line, ink);
            let band = [at(-0.46, -0.85), at(-0.48, -1.12), at(0.48, -1.12), at(0.46, -0.85)];
            pen.poly(&band, rgb(RED));
            pen.round(rect(-r * 0.86, -r * 0.95, r * 1.72, r * 0.26), r * 0.13, ink);
            pen.round(rect(-r * 0.8, -r * 0.91, r * 1.6, r * 0.17), r * 0.08, rgb(0x40385c));
        }
        // propeller cap
        4 => {
            let dome: Vec<V2> = (0..=16)
                .map(|i| at(0.0, -0.62) + V2::from_angle(PI + i as f32 / 16.0 * PI) * r * 0.62)
                .collect();
            pen.poly_outlined(&dome, rgb(BLUE), line, ink);
            let slice: Vec<V2> = (0..=8)
                .map(|i| {
                    at(0.0, -0.62)
                        + V2::from_angle(PI * 1.33 + i as f32 / 8.0 * PI * 0.34) * r * 0.62
                })
                .collect();
            let slice: Vec<V2> = slice.into_iter().chain([at(0.0, -0.62)]).collect();
            pen.poly(&slice, rgb(YELLOW));
            pen.line(at(0.0, -1.24), at(0.0, -1.44), r * 0.08, ink);
            let w = (time() * 9.0).cos() * r * 0.55;
            pen.line(v2(-w, -r * 1.46), v2(w, -r * 1.46), r * 0.17, ink);
            pen.line(v2(-w, -r * 1.46), v2(w, -r * 1.46), r * 0.09, rgb(RED));
        }
        // horns
        5 => {
            for s in [-1.0, 1.0] {
                let horn = [
                    at(s * 0.3, -0.88),
                    at(s * 0.5, -1.2),
                    at(s * 0.92, -1.4),
                    at(s * 0.86, -0.95),
                    at(s * 0.68, -0.68),
                ];
                pen.poly_outlined(&horn, rgb(CREAM), line, ink);
            }
        }
        // halo
        6 => {
            let c = at(0.0, -1.32 + (time() * 2.0).sin() * 0.04);
            let oval = |k: f32| -> Vec<V2> {
                (0..=32)
                    .map(|i| c + V2::from_angle(i as f32 / 32.0 * TAU) * v2(0.58, 0.18) * r * k)
                    .collect()
            };
            pen.path(&oval(1.0), r * 0.2, ink);
            pen.path(&oval(1.0), r * 0.11, mix(rgb(YELLOW), Color::WHITE, 0.3));
        }
        // antennae
        7 => {
            for s in [-1.0f32, 1.0] {
                let bob = (time() * 4.0 + s).sin() * 0.05;
                let tip = at(s * 0.45 + bob, -1.42);
                pen.line(at(s * 0.22, -0.85), tip, r * 0.1, ink);
                pen.circle(tip, r * 0.18, ink);
                pen.circle(tip, r * 0.12, rgb(0x8dff7a));
            }
        }
        // pot plant
        8 => {
            for (s, color) in [(-1.0f32, 0x59c26au32), (1.0, 0x7be36b)] {
                let leaf =
                    [at(0.0, -1.1), at(s * 0.16, -1.5), at(s * 0.44, -1.62), at(s * 0.42, -1.3)];
                pen.poly_outlined(&leaf, rgb(color), line, ink);
            }
            let pot = [at(-0.32, -1.16), at(0.32, -1.16), at(0.24, -0.76), at(-0.24, -0.76)];
            pen.poly_outlined(&pot, rgb(0xd9774a), line, ink);
        }
        _ => {}
    }
}
