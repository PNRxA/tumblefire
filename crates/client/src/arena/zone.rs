//! Sudden death: walls of static closing in on the arena.

use super::brush::*;
use super::theme::DANGER;
use crate::fx::particles::{Kind, Particle, Particles};
use godot::builtin::{Color, Vector2};
use std::f32::consts::{FRAC_PI_2, TAU};

/// How far beyond the arena the walls reach.
const OUTSIDE: f32 = 260.0;

pub fn paint(b: &mut Brush, glow: &mut Brush, arena: Vector2, closing: f32, t: f32) {
    let safe = arena * (1.0 - closing);
    let far = arena + v2(OUTSIDE, OUTSIDE);
    let dark = Color::from_rgba(0.13, 0.02, 0.14, 0.72);
    let bright = rgb(DANGER);
    // Each side as a strip with a jagged inner edge, in a frame where the wall is above.
    for side in 0..4 {
        let xf = Xf::new(v2(0.0, 0.0), side as f32 * FRAC_PI_2);
        // Mitred at the corners, so that the sides neither overlap nor leave gaps.
        let ends = side % 2 == 1;
        let ((near, half), (deep, far_half)) = if ends {
            ((safe.x, safe.y), (far.x, far.y))
        } else {
            ((safe.y, safe.x), (far.y, far.x))
        };
        let n = ((half * 2.0 / 34.0) as i32).max(1) * 2;
        let edge = |i: i32| {
            let x = (i as f32 / n as f32 * 2.0 - 1.0) * half;
            if i == 0 || i == n {
                return v2(x, -near);
            }
            let spike = if i % 2 == 0 { 0.0 } else { 15.0 };
            let boil = ((x * 0.021 + t * 2.3).sin() + (x * 0.047 - t * 3.1).sin()) * 4.0;
            v2(x, -(near + 8.0 + boil - spike))
        };
        let outer = |i: i32, depth: f32| {
            let u = i as f32 / n as f32 * 2.0 - 1.0;
            v2(u * (half + (far_half - half) * depth), -(near + (deep - near) * depth))
        };
        let soft = 70.0 / (deep - near);
        for i in 0..n {
            let (l, r) = (edge(i), edge(i + 1));
            let (ml, mr) = (outer(i, soft), outer(i + 1, soft));
            let (tl, tr) = (outer(i, 1.0), outer(i + 1, 1.0));
            let hot = mix(dark, fade(bright, 0.85), 0.4);
            b.gradient_quad([ml, mr, r, l].map(|p| xf.p(p)), [dark, dark, hot, hot]);
            b.gradient_quad([tl, tr, mr, ml].map(|p| xf.p(p)), [dark; 4]);
            b.line(xf.p(l), xf.p(r), 6.0, rgb(0x2a0716));
            b.line(xf.p(l), xf.p(r), 3.0, lighter(bright, 0.35));
            glow.line(xf.p(l), xf.p(r), 26.0, fade(bright, 0.12 + 0.05 * (t * 6.0).sin()));
        }
        // Arrows pressing inwards.
        let arrows = (half * 2.0 / 150.0) as i32;
        for i in 0..arrows {
            let x = -half + (i as f32 + 0.5) * half * 2.0 / arrows as f32;
            let k = (t * 0.8 + hash(i as u32 + side * 9)).fract();
            let y = -(near + 82.0 - k * 52.0);
            let c = fade(bright, 0.6 * (k * TAU * 0.5).sin());
            b.line(xf.p(v2(x - 13.0, y - 10.0)), xf.p(v2(x, y)), 6.0, c);
            b.line(xf.p(v2(x + 13.0, y - 10.0)), xf.p(v2(x, y)), 6.0, c);
        }
    }
}

/// Sparks spitting off the walls.
pub fn emit(ps: &mut Particles, safe: Vector2, dt: f32) {
    if !ps.rng.chance(40.0, dt) {
        return;
    }
    ps.burst(1, |g| {
        let along = g.range(-1.0, 1.0);
        let s = g.pick(&[-1.0, 1.0]);
        let (at, inward) = if g.unit() < 0.64 {
            (v2(along * safe.x, s * safe.y), v2(0.0, -s))
        } else {
            (v2(s * safe.x, along * safe.y), v2(-s, 0.0))
        };
        let p = Particle::new(Kind::Spark, at).vel(inward * g.range(80.0, 340.0) + g.dir() * 90.0);
        p.size(4.0, 1.0).life(g.range(0.2, 0.5)).color(lighter(rgb(DANGER), 0.3))
    });
}
