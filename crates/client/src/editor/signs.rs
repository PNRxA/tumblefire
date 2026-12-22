//! Small pictures for the editor's buttons.

use crate::ui::icons;
use crate::ui::kit::*;
use godot::prelude::*;
use std::f32::consts::PI;

/// Draws a sign that fits a circle of radius `s` around `c`.
pub fn sign(pen: &mut Pen, name: &str, c: V2, s: f32, color: Color, hole: Color) {
    let p = |x: f32, y: f32| c + v2(x, y) * s;
    let w = (s * 0.26).max(2.5);
    match name {
        "undo" | "redo" => {
            let m = if name == "undo" { 1.0 } else { -1.0 };
            let q = |x: f32, y: f32| p(x * m, y);
            pen.path(
                &[
                    q(-0.5, -0.25),
                    q(0.25, -0.25),
                    q(0.68, 0.0),
                    q(0.68, 0.38),
                    q(0.3, 0.66),
                    q(-0.4, 0.66),
                ],
                w,
                color,
            );
            pen.poly(&[q(-0.95, -0.25), q(-0.35, -0.75), q(-0.35, 0.25)], color);
        }
        "grid" => {
            for i in 0..3 {
                let k = i as f32 * 0.7 - 0.7;
                pen.line(p(k, -0.9), p(k, 0.9), w * 0.7, color);
                pen.line(p(-0.9, k), p(0.9, k), w * 0.7, color);
            }
        }
        "mirror" => {
            for i in 0..4 {
                let y = i as f32 * 0.55 - 0.9;
                pen.line(p(0.0, y), p(0.0, y + 0.22), w * 0.7, color);
            }
            pen.poly(&[p(-0.25, -0.6), p(-0.25, 0.6), p(-1.0, 0.6)], color);
            pen.path(&[p(0.25, -0.6), p(0.25, 0.6), p(1.0, 0.6), p(0.25, -0.6)], w * 0.6, color);
        }
        "play" => pen.poly(&[p(-0.6, -0.8), p(0.85, 0.0), p(-0.6, 0.8)], color),
        "stop" => pen.round(Rect2::new(p(-0.65, -0.65), v2(1.3, 1.3) * s), s * 0.2, color),
        "gears" => {
            icons::glyph(pen, "saw", c, s, color, hole);
        }
        "back" => {
            pen.path(&[p(0.35, -0.75), p(-0.4, 0.0), p(0.35, 0.75)], w * 1.3, color);
        }
        "forward" => {
            pen.path(&[p(-0.35, -0.75), p(0.4, 0.0), p(-0.35, 0.75)], w * 1.3, color);
        }
        "save" => {
            pen.poly(
                &[p(-0.8, -0.8), p(0.5, -0.8), p(0.85, -0.45), p(0.85, 0.8), p(-0.8, 0.8)],
                color,
            );
            pen.fill(Rect2::new(p(-0.45, -0.8), v2(0.85, 0.5) * s), hole);
            pen.fill(Rect2::new(p(-0.5, 0.1), v2(1.05, 0.7) * s), hole);
        }
        "share" => {
            for q in [p(0.55, -0.6), p(0.55, 0.6)] {
                pen.line(p(-0.6, 0.0), q, w * 0.8, color);
            }
            for q in [p(-0.6, 0.0), p(0.55, -0.6), p(0.55, 0.6)] {
                pen.circle(q, s * 0.32, color);
            }
        }
        "pointer" => pen.poly(
            &[p(-0.55, -0.9), p(0.65, 0.2), p(0.1, 0.27), p(-0.2, 0.85), p(-0.55, 0.45)],
            color,
        ),
        "copy" => {
            pen.round(Rect2::new(p(-0.8, -0.85), v2(1.1, 1.2) * s), s * 0.18, color);
            pen.round(Rect2::new(p(-0.4, -0.45), v2(1.3, 1.4) * s), s * 0.18, hole);
            pen.round(Rect2::new(p(-0.25, -0.3), v2(1.05, 1.15) * s), s * 0.18, color);
        }
        "bin" => {
            pen.poly(&[p(-0.6, -0.35), p(0.6, -0.35), p(0.45, 0.9), p(-0.45, 0.9)], color);
            pen.line(p(-0.75, -0.6), p(0.75, -0.6), w, color);
            pen.line(p(-0.2, -0.85), p(0.2, -0.85), w, color);
        }
        "turn" => {
            pen.arc(c, s * 0.68, -PI * 0.35, PI * 1.2, w, color);
            let tip = c + V2::from_angle(-PI * 0.35) * s * 0.68;
            pen.poly(
                &[tip + v2(-0.42, -0.36) * s, tip + v2(0.3, -0.12) * s, tip + v2(-0.2, 0.42) * s],
                color,
            );
        }
        "flip" => {
            pen.poly(&[p(-0.15, -0.7), p(-0.15, 0.7), p(-0.95, 0.7)], color);
            pen.poly(&[p(0.15, -0.7), p(0.15, 0.7), p(0.95, 0.7)], color);
        }
        "corner" => {
            pen.path(
                &[p(-0.7, 0.7), p(-0.7, -0.1), p(0.0, -0.7), p(0.7, 0.7), p(-0.7, 0.7)],
                w * 0.7,
                color,
            );
            for q in [p(-0.7, 0.7), p(-0.7, -0.1), p(0.0, -0.7), p(0.7, 0.7)] {
                pen.circle(q, s * 0.22, color);
            }
        }
        "folder" => {
            pen.round(Rect2::new(p(-0.9, -0.65), v2(0.9, 0.5) * s), s * 0.15, color);
            pen.round(Rect2::new(p(-0.9, -0.4), v2(1.8, 1.15) * s), s * 0.18, color);
        }
        "pin" => {
            pen.circle(c, s * 0.75, color);
            pen.circle(c, s * 0.45, hole);
            pen.circle(c, s * 0.2, color);
        }
        "rope" => {
            pen.line(p(-0.65, -0.65), p(0.65, 0.65), w * 0.8, color);
            pen.circle(p(-0.65, -0.65), s * 0.3, color);
            pen.circle(p(0.65, 0.65), s * 0.3, color);
        }
        "glue" => {
            pen.round(Rect2::new(p(-0.9, -0.5), v2(1.0, 1.0) * s), s * 0.15, color);
            pen.round(Rect2::new(p(-0.1, -0.5), v2(1.0, 1.0) * s), s * 0.15, color);
            icons::glyph(pen, "drop", c, s * 0.42, hole, color);
        }
        "wire" => {
            pen.path(&[p(-0.6, 0.55), p(-0.6, -0.1), p(0.6, 0.1), p(0.6, -0.55)], w, color);
            pen.circle(p(-0.6, 0.6), s * 0.32, color);
            pen.circle(p(0.6, -0.6), s * 0.32, color);
        }
        "fit" => {
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0f32)] {
                pen.path(
                    &[p(x * 0.8, y * 0.3), p(x * 0.8, y * 0.7), p(x * 0.35, y * 0.7)],
                    w * 0.8,
                    color,
                );
            }
        }
        "wind" => {
            for (y, x) in [(-0.5, 0.55), (0.0, 0.95), (0.5, 0.35)] {
                pen.line(p(-0.9, y), p(x, y), w * 0.8, color);
                pen.poly(&[p(x + 0.25, y), p(x - 0.15, y - 0.3), p(x - 0.15, y + 0.3)], color);
            }
        }
        "gravity" => {
            pen.line(p(0.0, 0.9), p(0.0, -0.3), w, color);
            pen.poly(&[p(0.0, -0.95), p(-0.6, -0.2), p(0.6, -0.2)], color);
        }
        "travel" => {
            pen.line(p(-0.5, 0.0), p(0.5, 0.0), w, color);
            pen.poly(&[p(1.0, 0.0), p(0.4, -0.45), p(0.4, 0.45)], color);
            pen.poly(&[p(-1.0, 0.0), p(-0.4, -0.45), p(-0.4, 0.45)], color);
        }
        "minus" => pen.line(p(-0.65, 0.0), p(0.65, 0.0), w * 1.2, color),
        "check" => pen.path(&[p(-0.65, 0.05), p(-0.15, 0.55), p(0.7, -0.5)], w * 1.3, color),
        "warn" => {
            pen.poly(&[p(0.0, -0.9), p(0.95, 0.75), p(-0.95, 0.75)], color);
            pen.line(p(0.0, -0.3), p(0.0, 0.2), w * 0.8, hole);
            pen.circle(p(0.0, 0.5), w * 0.5, hole);
        }
        "person" => {
            pen.circle(p(0.0, 0.05), s * 0.72, color);
            pen.circle(p(-0.22, -0.05), s * 0.15, hole);
            pen.circle(p(0.25, -0.05), s * 0.15, hole);
        }
        other => icons::glyph(pen, other, c, s, color, hole),
    }
}
