//! A blob for menus and the HUD. To be swapped for the arena's renderer: everything goes through
//! [`blob`], and the counts below bound what the customise screen offers.

use super::kit::*;
use godot::prelude::*;
use std::f32::consts::{PI, TAU};
use tumblefire_core::protocol::{PLAYER_COLORS, PlayerLook};

pub const FACES: u8 = 8;
pub const HATS: u8 = 8;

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
        hat(pen, r, look.hat % HATS, base);
    });
}

fn eye(pen: &mut Pen, at: V2, r: f32, look: V2, blink: bool) {
    if blink {
        pen.arc(at - v2(0.0, r * 0.3), r * 0.8, 0.3, PI - 0.3, r * 0.35, rgb(INK));
        return;
    }
    pen.circle(at, r, Color::WHITE);
    let pupil = at + look * r * 0.4;
    pen.circle(pupil, r * 0.56, rgb(INK));
    pen.circle(pupil - v2(r * 0.18, r * 0.2), r * 0.18, Color::WHITE);
}

fn face(pen: &mut Pen, r: f32, face: u8, look: V2, blink: bool) {
    let ink = rgb(INK);
    // The whole face shifts with the gaze, which makes the ball look round.
    let o = look * r * 0.16 + v2(0.0, -r * 0.06);
    let (l, right) = (o + v2(-r * 0.31, 0.0), o + v2(r * 0.31, 0.0));
    let mouth = o + v2(0.0, r * 0.38);
    let smile = |pen: &mut Pen, w: f32| {
        pen.arc(mouth - v2(0.0, w * 0.75), w, 0.5, PI - 0.5, r * 0.075, ink);
    };
    match face {
        // cheerful
        0 => {
            eye(pen, l, r * 0.23, look, blink);
            eye(pen, right, r * 0.23, look, blink);
            smile(pen, r * 0.24);
        }
        // determined
        1 => {
            eye(pen, l, r * 0.21, look, blink);
            eye(pen, right, r * 0.21, look, blink);
            for s in [-1.0f32, 1.0] {
                let b = o + v2(s * r * 0.33, -r * 0.24);
                let d = v2(r * 0.2, s * -r * 0.1);
                pen.line(b - d, b + d, r * 0.11, ink);
            }
            pen.line(mouth - v2(r * 0.14, 0.0), mouth + v2(r * 0.14, 0.0), r * 0.08, ink);
        }
        // sleepy
        2 => {
            for e in [l, right] {
                eye(pen, e, r * 0.23, look, blink);
                if !blink {
                    let lid: Vec<V2> = (0..=10)
                        .map(|i| e + V2::from_angle(PI + i as f32 / 10.0 * PI) * r * 0.25)
                        .collect();
                    pen.poly(&lid, ink);
                }
            }
            pen.circle(mouth, r * 0.08, ink);
        }
        // cyclops
        3 => {
            eye(pen, o + v2(0.0, -r * 0.06), r * 0.36, look, blink);
            smile(pen, r * 0.2);
        }
        // tiny dots, rosy cheeks
        4 => {
            for (e, s) in [(l, -1.0), (right, 1.0)] {
                pen.circle(e, r * if blink { 0.05 } else { 0.11 }, ink);
                let cheek = e + v2(s * r * 0.12, r * 0.26);
                pen.ellipse(cheek, v2(r * 0.14, r * 0.08), rgb(0xff5f7a).with_alpha(0.55));
            }
            let w = r * 0.1;
            pen.arc(mouth - v2(w, w), w, 0.2, PI - 0.1, r * 0.06, ink);
            pen.arc(mouth - v2(-w, w), w, 0.1, PI - 0.2, r * 0.06, ink);
        }
        // big laugh
        5 => {
            eye(pen, l, r * 0.2, look, blink);
            eye(pen, right, r * 0.2, look, blink);
            let grin: Vec<V2> = (0..=14)
                .map(|i| mouth - v2(0.0, r * 0.1) + V2::from_angle(i as f32 / 14.0 * PI) * r * 0.3)
                .collect();
            pen.poly(&grin, ink);
            pen.round(
                rect(mouth.x - r * 0.16, mouth.y - r * 0.1, r * 0.32, r * 0.09),
                2.0,
                Color::WHITE,
            );
            pen.ellipse(mouth + v2(0.0, r * 0.12), v2(r * 0.13, r * 0.06), rgb(0xff5f7a));
        }
        // shades
        6 => {
            let y = o.y - r * 0.02;
            pen.line(
                v2(o.x - r * 0.62, y - r * 0.1),
                v2(o.x + r * 0.62, y - r * 0.1),
                r * 0.1,
                ink,
            );
            for e in [l, right] {
                let g = Rect2::new(v2(e.x - r * 0.25, y - r * 0.14), v2(r * 0.5, r * 0.34));
                pen.round(g, r * 0.12, ink);
                let shine = v2(e.x - r * 0.08, y - r * 0.02);
                pen.line(
                    shine,
                    shine + v2(r * 0.1, r * 0.1),
                    r * 0.04,
                    Color::WHITE.with_alpha(0.8),
                );
            }
            pen.arc(mouth - v2(-r * 0.04, r * 0.16), r * 0.2, 0.3, PI - 1.2, r * 0.075, ink);
        }
        // astonished
        _ => {
            eye(pen, l, r * 0.26, look * 0.4, blink);
            eye(pen, right, r * 0.26, look * 0.4, blink);
            pen.ellipse(mouth + v2(0.0, r * 0.02), v2(r * 0.1, r * 0.13), ink);
        }
    }
}

fn hat(pen: &mut Pen, r: f32, hat: u8, base: Color) {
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
        // sprout
        6 => {
            pen.path(&[at(0.0, -0.88), at(0.03, -1.15), at(0.0, -1.35)], r * 0.1, rgb(0x2f7d3a));
            for s in [-1.0f32, 1.0] {
                pen.at(at(s * 0.25, -1.44), s * -0.45, V2::ONE, |pen| {
                    pen.ellipse(V2::ZERO, v2(r * 0.33, r * 0.19), ink);
                    pen.ellipse(V2::ZERO, v2(r * 0.27, r * 0.13), rgb(GREEN));
                });
            }
        }
        // halo
        7 => {
            let c = at(0.0, -1.32 + (time() * 2.0).sin() * 0.04);
            let oval = |k: f32| -> Vec<V2> {
                (0..=32)
                    .map(|i| c + V2::from_angle(i as f32 / 32.0 * TAU) * v2(0.58, 0.18) * r * k)
                    .collect()
            };
            pen.path(&oval(1.0), r * 0.2, ink);
            pen.path(&oval(1.0), r * 0.11, mix(rgb(YELLOW), Color::WHITE, 0.3));
        }
        _ => {
            let _ = base;
        }
    }
}
