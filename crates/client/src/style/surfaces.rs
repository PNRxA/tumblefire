//! What is solid: poured concrete, steel with warning paint, planks, bricks, and the wear on them.
//!
//! All of them fill a convex outline in local pixels; `rot` is how it will be turned, so that
//! light comes from above. Greys go through the shader `concrete.gdshader`, which gives them their
//! grain and turns shadow into dots of ink; colours become worn paint there.

use super::colors::{CONCRETE, CONCRETE_LOW, INK, RUST, STEEL_LIGHT, WOOD, YELLOW, YELLOW_LOW};
use super::ink::{drip, stripes};
use crate::arena::brush::*;
use godot::builtin::{Color, Vector2};
use std::f32::consts::{PI, TAU};

/// An edge that faces up, and can be stood on.
#[derive(Clone, Copy, Debug)]
pub struct Top {
    pub from: Vector2,
    /// Unit vectors along the edge and out of the piece.
    pub along: Vector2,
    pub out: Vector2,
    pub len: f32,
    /// How deep the piece is below it.
    pub deep: f32,
    /// How a covering ends: on boxes it is cut off, on slanted and round pieces, where it would
    /// stick out, it thins out.
    pub square: bool,
}

pub fn tops(raw: &[Vector2], rot: f32) -> Vec<Top> {
    let world = Xf::new(v2(0.0, 0.0), rot);
    let n = raw.len();
    let sign = if area(raw) > 0.0 { 1.0 } else { -1.0 };
    let mut out = vec![];
    for i in 0..n {
        let (from, to) = (raw[i], raw[(i + 1) % n]);
        let len = (to - from).length();
        if len < 1.0 {
            continue;
        }
        let along = (to - from) / len;
        let normal = v2(along.y, -along.x) * sign;
        if world.vec(normal).y < -0.6 {
            let deep = raw.iter().map(|&p| (from - p).dot(normal)).fold(0.0, f32::max);
            out.push(Top { from, along, out: normal, len, deep, square: n == 4 || len < 40.0 });
        }
    }
    out
}

impl Top {
    pub fn at(&self, x: f32, height: f32) -> Vector2 {
        self.from + self.along * x + self.out * height
    }
    /// Pieces of a circle: short, and joined to the next one.
    fn short(&self) -> bool {
        self.len < 40.0
    }
    fn ends(&self, x: f32) -> f32 {
        if self.square { 1.0 } else { (x.min(self.len - x) / 26.0).clamp(0.0, 1.0) }
    }
    /// A covering between two depths.
    pub fn cover(&self, b: &mut Brush, colors: (Color, Color), depth: impl Fn(f32) -> (f32, f32)) {
        let (x, step) =
            if self.short() { ((0.0, self.len), self.len) } else { ((3.0, self.len - 3.0), 9.0) };
        b.band(self.from, self.along, self.out, x, step, depth, colors);
    }
}

/// 0 at the top of an outline, 1 at its foot.
fn down(inner: &[Vector2], rot: f32) -> impl Fn(Vector2) -> f32 {
    let (mid, half) = bounds(inner);
    let world = Xf::new(v2(0.0, 0.0), rot);
    move |q| (world.vec(q - mid).y / half.y.max(1.0) * 0.5 + 0.5).clamp(0.0, 1.0)
}

// ---------------------------------------------------------------- concrete

/// Lit from above, ink by the time it reaches the foot, as deep on small pieces as on large.
pub fn concrete(b: &mut Brush, inner: &[Vector2], rot: f32) {
    let (mid, half) = bounds(inner);
    let up = Xf::new(v2(0.0, 0.0), rot).vec(v2(0.0, 1.0)).y.signum();
    let (top, low) = (rgb(CONCRETE), rgb(CONCRETE_LOW));
    let shade = |q: Vector2| {
        let d = ((q.y - mid.y) * up + half.y).max(0.0) / 330.0;
        mix(top, low, (d.powf(0.7) * 1.05).min(1.0))
    };
    // In slices, because colours are only blended between corners.
    let n = (half.y / 24.0).ceil().max(1.0) as i32;
    let h = half.y / n as f32;
    for i in 0..n {
        let at = mid + v2(0.0, -half.y + h * (2 * i + 1) as f32);
        b.poly_with(&clip(&rect_points(at, v2(half.x + 1.0, h + 0.8)), inner), shade);
    }
}

/// Expansion joints, about `every` pixels.
pub fn joints(b: &mut Brush, inner: &[Vector2], every: f32) {
    let (mid, half) = bounds(inner);
    let n = (half.x * 2.0 / every).round().max(1.0) as u32;
    for i in 1..n {
        let x = mid.x - half.x + 2.0 * half.x * i as f32 / n as f32;
        let seam = rect_points(v2(x, mid.y), v2(1.4, half.y));
        b.poly(&clip(&seam, inner), fade(rgb(INK), 0.55));
    }
}

/// `n` cracks from the upper edge.
pub fn cracks(b: &mut Brush, inner: &[Vector2], rot: f32, n: u32, width: f32, seed: u32) {
    let (mid, half) = bounds(inner);
    let up = Xf::new(v2(0.0, 0.0), rot).vec(v2(0.0, 1.0)).y;
    let r = |i: u32| hash(seed.wrapping_mul(53).wrapping_add(i));
    let ink = fade(rgb(INK), 0.8);
    for i in 0..n {
        let mut at = mid + v2((r(i * 5) * 1.8 - 0.9) * half.x, -half.y * up);
        let mut heading = PI / 2.0 - rot + (r(i * 5 + 1) - 0.5) * 0.9;
        let mut width = width;
        for k in 0..5 {
            let next = at + dir(heading) * (7.0 + 12.0 * r(i * 5 + k * 3 + 2));
            if distance_to(inner, next).0 > -2.0 && k > 0 {
                break;
            }
            b.taper(at, next, width, width * 0.7, ink);
            (at, width) = (next, width * 0.75);
            heading += (r(i * 7 + k + 60) - 0.5) * 1.7;
        }
    }
}

/// Lumps knocked out of it, with the reinforcement showing.
pub fn holes(b: &mut Brush, inner: &[Vector2], n: u32, seed: u32) {
    let (mid, half) = bounds(inner);
    let r = |i: u32| hash(seed.wrapping_mul(53).wrapping_add(i + 200));
    for i in 0..n {
        let at = mid + v2((r(i) * 1.6 - 0.8) * half.x, half.y * (0.1 + 0.6 * r(i + 10)));
        let size = 11.0 + 9.0 * r(i + 20);
        let hole: Vec<_> = (0..9)
            .map(|k| {
                let d = dir(k as f32 * TAU / 9.0);
                at + v2(d.x * 1.7, d.y) * size * (0.7 + 0.5 * r(i * 9 + k + 30))
            })
            .collect();
        if hole.iter().any(|&q| distance_to(inner, q).0 > -3.0) {
            continue;
        }
        let lit: Vec<_> = hole.iter().map(|&q| q + v2(0.0, 2.5)).collect();
        b.star(at, &lit, rgb(0xc4c0b6), rgb(0xc4c0b6));
        b.star(at, &hole, rgb(0x2c2a2a), rgb(0x3a3735));
        for y in [-0.3, 0.35] {
            let bar = v2(size * 1.25, 0.0);
            let at = at + v2(0.0, y * size);
            b.line(at - bar, at + bar, 3.4, rgb(RUST));
        }
    }
}

// ---------------------------------------------------------------- paint and weeds

/// Spray paint along an edge that can be stood on: a mist, the coat itself, and what ran down.
/// `light` is the bare rim on top.
pub fn coat(b: &mut Brush, top: &Top, paint: Color, light: Color, seed: u32) {
    let k = (top.deep / 40.0).clamp(0.4, 1.0);
    top.cover(b, (fade(paint, 0.42), fade(paint, 0.0)), |x| (3.0, 3.0 + 30.0 * k * top.ends(x)));
    let low = darker(paint, 0.12);
    top.cover(b, (paint, low), |x| {
        let wave = (x * 0.05 + seed as f32).sin() + (x * 0.13).sin() * 0.6;
        (3.0, 4.0 + (9.0 + 1.6 * wave) * k * top.ends(x))
    });
    if !top.short() && top.deep > 14.0 {
        for i in 0..(top.len / 34.0) as u32 {
            let x = 14.0 + (top.len - 28.0) * hash(seed * 3 + i * 11);
            let long = (top.deep * 0.72).min(8.0 + 46.0 * hash(seed + i * 3).powi(2));
            let w = 3.0 + 3.0 * hash(seed + i * 17);
            let (from, end) = (top.at(x, -8.0), top.at(x, -8.0 - long));
            b.taper(from, end, w, w * 0.8, low);
            b.circle(end, w * 0.62, low);
        }
    }
    top.cover(b, (light, light), |_| (2.8, 5.4));
}

/// Bumps, for what is bouncy.
pub fn studs(b: &mut Brush, top: &Top, color: Color) {
    for i in 0..(top.len / 24.0) as i32 {
        b.circle(top.at((i as f32 + 0.5) * 24.0, -9.0), 3.2, color);
    }
}

/// They find a way.
pub fn weeds(b: &mut Brush, top: &Top, seed: u32) {
    if top.short() {
        return;
    }
    for i in 0..(top.len / 190.0).ceil() as u32 {
        let foot = top.at(10.0 + (top.len - 20.0) * hash(seed * 5 + i * 19), -3.0);
        for (lean, h) in [(-0.8, 9.0), (-0.3, 15.0), (0.25, 13.0), (0.75, 8.0)] {
            let from = foot + top.along * (lean * 3.0);
            let tip = foot + top.out * h + top.along * (lean * 11.0);
            b.taper(from, tip, 4.6, 1.6, rgb(INK));
            b.taper(from, tip, 2.6, 0.8, rgb(0x7f8a3a));
        }
    }
}

// ---------------------------------------------------------------- steel, wood, brick

/// Site equipment: steel in warning paint. For everything that moves or lets somebody through.
pub fn warning_steel(b: &mut Brush, raw: &[Vector2], inner: &[Vector2], rot: f32, stripe: f32) {
    let down = down(inner, rot);
    b.poly_with(inner, |q| mix(rgb(YELLOW), rgb(YELLOW_LOW), down(q)));
    stripes(b, inner, stripe, rgb(0x1c1a1b));
    // Worn down to the metal where people stand.
    for top in tops(raw, rot) {
        top.cover(b, (rgb(STEEL_LIGHT), rgb(STEEL_LIGHT)), |_| (3.0, 7.0));
    }
}

/// A girder with bolts and with warning paint at its ends: for what moves by itself.
pub fn girder(b: &mut Brush, raw: &[Vector2], inner: &[Vector2], rot: f32) {
    let (mid, half) = bounds(inner);
    let down = down(inner, rot);
    b.poly_with(inner, |q| mix(rgb(0xb4b0a8), rgb(0x5a5654), down(q)));
    let wide = half.x >= half.y;
    let (long, short) = if wide { (half.x, half.y) } else { (half.y, half.x) };
    let at = |x: f32, y: f32| mid + if wide { v2(x, y) } else { v2(y, x) };
    let ink = rgb(INK);
    if short > 9.0 {
        // The web between the flanges lies deeper.
        let web = [
            at(-long, -short * 0.42),
            at(long, -short * 0.42),
            at(long, short * 0.42),
            at(-long, short * 0.42),
        ];
        b.poly(&clip(&web, inner), rgb(0x4a4644));
    }
    let end = (long * 0.3).min(46.0);
    for s in [-1.0, 1.0] {
        let cap = [
            at(s * (long - end), -short),
            at(s * long, -short),
            at(s * long, short),
            at(s * (long - end), short),
        ];
        let cap = clip(&cap, inner);
        b.poly(&cap, rgb(YELLOW));
        stripes(b, &cap, 13.0, rgb(0x1c1a1b));
        b.line(at(s * (long - end), -short), at(s * (long - end), short), 3.0, ink);
    }
    let n = ((long - end) / 34.0) as i32;
    for i in -n..=n {
        let q = at(i as f32 * 34.0, 0.0);
        b.circle(q, 4.4, ink);
        b.circle(q - v2(0.7, 0.7), 2.5, rgb(STEEL_LIGHT));
    }
    for top in tops(raw, rot) {
        top.cover(b, (rgb(STEEL_LIGHT), rgb(STEEL_LIGHT)), |_| (3.0, 7.0));
    }
}

/// How many pieces to divide a side into. On something larger than any wall they get larger, too,
/// as their number grows with the square of its size.
fn across(n: f32) -> i32 {
    n.round().clamp(1.0, 64.0) as i32
}

/// Bars of chocolate, with a bit of their foil left.
pub fn chocolate(b: &mut Brush, inner: &[Vector2], rot: f32, seed: u32) {
    let (mid, half) = bounds(inner);
    let down = down(inner, rot);
    b.poly(inner, rgb(0x3b1f16));
    let (nx, ny) = (across(half.x / 15.0), across(half.y / 13.0));
    let (w, h) = (half.x / nx as f32, half.y / ny as f32);
    for j in 0..ny {
        for i in 0..nx {
            let at = mid + v2(-half.x + w * (2 * i + 1) as f32, -half.y + h * (2 * j + 1) as f32);
            let piece = clip(&rect_points(at, v2(w - 1.5, h - 1.5)), inner);
            b.poly_with(&piece, |q| mix(rgb(0x9a5a3a), rgb(0x6e3b27), down(q)));
            let top = clip(&rect_points(at - v2(0.8, 0.8), v2(w * 0.6, h * 0.55)), inner);
            b.poly_with(&top, |q| mix(rgb(0xb0704a), rgb(0x84492f), down(q)));
        }
    }
    // Foil, torn off along a zigzag.
    let foot = mid.y + half.y;
    let n = (half.x / 7.0).ceil().max(2.0) as i32;
    let tall = (half.y * 0.5).min(16.0);
    for i in 0..n {
        let x = |k: i32| mid.x - half.x + 2.0 * half.x * k as f32 / n as f32;
        let y = |k: i32| foot - tall * (0.45 + 0.55 * hash(seed * 5 + k as u32));
        let bit = [v2(x(i), y(i)), v2(x(i + 1), y(i + 1)), v2(x(i + 1), foot), v2(x(i), foot)];
        let c = if i % 2 == 0 { rgb(0xd8d4ca) } else { rgb(0xb4b0a8) };
        b.poly(&clip(&bit, inner), c);
    }
}

/// Boards that have seen better days, `wide` pixels each, with their nails.
pub fn planks(b: &mut Brush, inner: &[Vector2], rot: f32, wide: f32, seed: u32) {
    let (mid, half) = bounds(inner);
    let down = down(inner, rot);
    let n = (half.x * 2.0 / wide).round().max(1.0) as u32;
    let w = half.x / n as f32;
    for i in 0..n {
        let r = |k: u32| hash(seed.wrapping_mul(31).wrapping_add(i * 7 + k));
        let at = v2(mid.x - half.x + w * (2 * i + 1) as f32, mid.y);
        let wood = mix(rgb(WOOD), rgb(0x8a8378), 0.25 + 0.5 * r(0));
        let board = clip(&rect_points(at, v2(w - 1.2, half.y)), inner);
        b.poly_with(&board, |q| darker(wood, 0.1 + 0.35 * down(q)));
        for k in 0..2 {
            let x = at.x + (r(k + 1) - 0.5) * w * 1.2;
            let grain = [v2(x, at.y - half.y * 0.8), v2(x + 3.0, at.y + half.y * (0.9 - r(k + 3)))];
            b.taper(grain[0], grain[1], 2.0, 0.8, fade(rgb(INK), 0.45));
        }
        for y in [-1.0, 1.0] {
            let nail = v2(at.x, at.y + y * (half.y - 7.0).max(0.0));
            b.circle(nail, 2.2, rgb(INK));
        }
    }
}

/// Bricks that can be knocked out, with crumbling joints.
pub fn bricks(b: &mut Brush, inner: &[Vector2], rot: f32, clay: Color, seed: u32) {
    let (mid, half) = bounds(inner);
    let down = down(inner, rot);
    b.poly(inner, rgb(0x3a3634));
    let rows = across(half.y * 2.0 / 19.0);
    let h = half.y / rows as f32;
    let columns = across(half.x * 2.0 / 40.0);
    let w = half.x / columns as f32;
    for row in 0..rows {
        let shift = if row % 2 == 0 { 0.0 } else { w };
        for i in -1..=columns {
            let k = hash(seed.wrapping_mul(17).wrapping_add((row * 31 + i + 5) as u32));
            let at = mid
                + v2(-half.x + w * (2 * i + 1) as f32 + shift, -half.y + h * (2 * row + 1) as f32);
            let brick = clip(&rect_points(at, v2(w - 1.6, h - 1.4)), inner);
            b.poly_with(&brick, |q| darker(clay, 0.3 * k + 0.28 * down(q)));
        }
    }
}

/// Paint that ran down from the edge between two points: `n` drops, `size` long and wide at most.
pub fn runs(
    b: &mut Brush,
    (from, to): (Vector2, Vector2),
    n: u32,
    (long, wide): (f32, f32),
    color: Color,
    seed: u32,
) {
    for i in 0..n {
        let k = (i as f32 + 0.2 + 0.6 * hash(seed + i)) / n as f32;
        let long = long * (0.15 + 0.85 * hash(seed + i * 5).powi(2));
        if long > 0.0 {
            drip(b, from + (to - from) * k, long, wide * (0.6 + 0.4 * hash(seed + i * 3)), color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_top_whichever_way_a_piece_lies() {
        let slab = rect_points(v2(0.0, 0.0), v2(100.0, 20.0));
        for (rot, len, deep) in
            [(0.0, 200.0, 40.0), (PI, 200.0, 40.0), (PI / 2.0, 40.0, 200.0), (0.3, 200.0, 40.0)]
        {
            let found = tops(&slab, rot);
            assert_eq!(found.len(), 1, "{rot}");
            assert!((found[0].len - len).abs() < 0.1 && (found[0].deep - deep).abs() < 0.1);
            assert!(Xf::new(v2(0.0, 0.0), rot).vec(found[0].out).y < -0.9);
        }
    }

    #[test]
    fn fillings_stay_inside() {
        let inner = rect_points(v2(5.0, -9.0), v2(130.0, 60.0));
        let mut b = Brush::default();
        concrete(&mut b, &inner, 0.0);
        joints(&mut b, &inner, 90.0);
        cracks(&mut b, &inner, 0.0, 5, 3.0, 4);
        planks(&mut b, &inner, 0.0, 30.0, 4);
        bricks(&mut b, &inner, 0.0, Color::RED, 4);
        assert!(b.points.iter().all(|&p| distance_to(&inner, p).0 < 4.0));
    }
}
