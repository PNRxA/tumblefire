//! Sudden death: the picture itself runs out. A torn edge closes in, with nothing but bad tape
//! behind it.

use super::brush::*;
use super::theme::{DANGER, INK};
use crate::fx::particles::{Kind, Particle, Particles};
use crate::style::colors::PAPER;
use crate::style::finish::calm;
use godot::builtin::{Color, Vector2};
use std::f32::consts::{FRAC_PI_2, TAU};

/// How far beyond the arena the walls reach.
const OUTSIDE: f32 = 260.0;

/// `dots` is printed as dots, see [`super::elements::paint_zones`].
pub fn paint(
    b: &mut Brush,
    dots: &mut Brush,
    glow: &mut Brush,
    arena: Vector2,
    safe: Vector2,
    t: f32,
) {
    let far = arena + v2(OUTSIDE, OUTSIDE);
    let dark = Color::from_rgba(0.09, 0.03, 0.05, 0.8);
    let bright = rgb(DANGER);
    // Static jumps, unless somebody would rather have it still.
    let take = if calm() { 0 } else { (t * 12.0) as u32 };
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
            // Torn, like paper: teeth of all sizes that stay where they are.
            let tooth = hash(i as u32 * 7 + side * 31);
            let spike = if i % 2 == 0 { 0.0 } else { 8.0 + 16.0 * tooth };
            let boil = ((x * 0.021 + t * 1.3).sin() + (x * 0.047 - t * 1.9).sin()) * 3.0;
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
            b.gradient_quad([ml, mr, r, l].map(|p| xf.p(p)), [dark; 4]);
            b.gradient_quad([tl, tr, mr, ml].map(|p| xf.p(p)), [dark; 4]);
            let (hot, cold) = (fade(bright, 0.95), fade(bright, 0.0));
            dots.gradient_quad([ml, mr, r, l].map(|p| xf.p(p)), [cold, cold, hot, hot]);
            glow.line(xf.p(l), xf.p(r), 26.0, fade(bright, 0.1));
        }
        let line: Vec<_> = (0..=n).map(|i| xf.p(edge(i))).collect();
        let under: Vec<_> = (0..=n).map(|i| xf.p(edge(i) - v2(0.0, 5.0))).collect();
        b.polyline(&under, 13.0, rgb(INK));
        b.polyline(&under, 7.0, bright);
        b.polyline(&line, 2.6, rgb(PAPER));
        // Dropouts: short bright lines, all of them level, as the tape runs from left to right.
        for i in 0..12u32 {
            let k = take.wrapping_mul(17).wrapping_add(i * 5 + side * 77);
            let u = hash(k) * 2.0 - 1.0;
            let deep = 0.03 + 0.5 * hash(k + 1);
            let at = xf.p(v2(
                u * (half + (far_half - half) * deep),
                -(near + 30.0 + (deep - 0.03) * 220.0),
            ));
            let w = 14.0 + 46.0 * hash(k + 2);
            let c = if hash(k + 3) > 0.7 { bright } else { rgb(PAPER) };
            b.poly(&rect_points(at, v2(w, 1.8)), fade(c, 0.35 + 0.4 * hash(k + 4)));
        }
        // Arrows pressing inwards.
        let arrows = (half * 2.0 / 150.0) as i32;
        for i in 0..arrows {
            let x = -half + (i as f32 + 0.5) * half * 2.0 / arrows as f32;
            let k = (t * 0.8 + hash(i as u32 + side * 9)).fract();
            let y = -(near + 82.0 - k * 52.0);
            let show = (k * TAU * 0.5).sin();
            let mark = [v2(x - 15.0, y - 11.0), v2(x, y), v2(x + 15.0, y - 11.0)];
            b.polyline(&xf.all(&mark), 12.0, fade(rgb(INK), show));
            b.polyline(&xf.all(&mark), 6.0, fade(bright, show));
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
