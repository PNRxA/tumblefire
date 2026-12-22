//! Lines, edges and prints.

use super::colors::Mark;
use crate::arena::brush::*;
use godot::builtin::{Color, Rect2, Vector2};
use std::f32::consts::TAU;

/// The four corners of a rectangle, for everything here that takes an outline.
pub fn corners(r: Rect2) -> [Vector2; 4] {
    rect_points(r.center(), r.size / 2.0)
}

impl Brush {
    /// Fills a convex outline whose edge is gnawed at, `depth` pixels at most.
    pub fn rough(&mut self, pts: &[Vector2], depth: f32, seed: u32, color: Color) {
        let mid = pts.iter().fold(v2(0.0, 0.0), |a, &p| a + p) / pts.len().max(1) as f32;
        self.star(mid, &gnawed(pts, depth, 13.0, seed), color, color);
    }

    /// Fills the space between two depths below an edge that starts at `a` in the direction `u`,
    /// with `out` pointing away. The depths depend on the way along the edge.
    #[allow(clippy::too_many_arguments)]
    pub fn band(
        &mut self,
        a: Vector2,
        u: Vector2,
        out: Vector2,
        x: (f32, f32),
        step: f32,
        depth: impl Fn(f32) -> (f32, f32),
        colors: (Color, Color),
    ) {
        let n = ((x.1 - x.0) / step).ceil().max(1.0) as i32;
        let base = self.points.len() as i32;
        let clear = |c: Color| Color { a: 0.0, ..c };
        for i in 0..=n {
            let k = x.0 + (x.1 - x.0) * i as f32 / n as f32;
            let (top, low) = depth(k);
            let low = low.max(top);
            let rows = [
                (top - 0.6, clear(colors.0)),
                (top + 0.6, colors.0),
                (low - 0.6, colors.1),
                (low + 0.6, clear(colors.1)),
            ];
            for (d, c) in rows {
                self.points.push(a + u * k - out * d);
                self.colors.push(c);
            }
        }
        for i in 0..n {
            for r in 0..3 {
                let (p, q) = (base + i * 4 + r, base + i * 4 + 4 + r);
                self.indices.extend([p, q, q + 1, p, q + 1, p + 1]);
            }
        }
    }
}

/// An outline with extra corners, moved inwards at random.
pub fn gnawed(pts: &[Vector2], depth: f32, step: f32, seed: u32) -> Vec<Vector2> {
    let n = pts.len();
    let sign = if area(pts) > 0.0 { 1.0 } else { -1.0 };
    let mut out = vec![];
    for i in 0..n {
        let (a, z) = (pts[i], pts[(i + 1) % n]);
        let len = (z - a).length().max(0.01);
        let inward = v2(-(z - a).y, (z - a).x) * (sign / len);
        let parts = (len / step).ceil().max(1.0) as u32;
        for k in 0..parts {
            let r = hash(seed.wrapping_add(i as u32 * 131 + k * 7));
            let along = (k as f32 + if k > 0 { (r - 0.5) * 0.7 } else { 0.0 }) / parts as f32;
            out.push(a + (z - a) * along + inward * (r * r * depth));
        }
    }
    out
}

/// A line drawn in a hurry: twice, and not quite straight.
pub fn scrawl(b: &mut Brush, a: Vector2, z: Vector2, width: f32, color: Color, seed: u32) {
    let side = v2(-(z - a).y, (z - a).x) * 0.05;
    let r = |i: u32| hash(seed * 7 + i) * 2.0 - 1.0;
    let mid = (a + z) * 0.5 + side * r(0) * 2.0;
    b.taper(a + side * r(1), mid, width, width * 0.8, color);
    b.taper(mid, z + side * r(2), width * 0.8, width * 0.35, color);
}

/// Diagonal stripes across a convex outline.
pub fn stripes(b: &mut Brush, pts: &[Vector2], width: f32, color: Color) {
    let (mid, half) = bounds(pts);
    let mut x = -half.x - half.y * 2.0;
    while x < half.x {
        let bar = [
            mid + v2(x, half.y),
            mid + v2(x + width, half.y),
            mid + v2(x + width + half.y * 2.0, -half.y),
            mid + v2(x + half.y * 2.0, -half.y),
        ];
        b.poly(&clip(&bar, pts), color);
        x += width * 2.0;
    }
}

/// A cross, an arrow, a spiral, a crown, a bolt or a skull, drawn with `r` in reach.
pub fn doodle(b: &mut Brush, at: Vector2, r: f32, which: f32, color: Color, seed: u32) {
    let w = r * 0.28;
    let turn = hash(seed + 3) * 0.6 - 0.3;
    let xf = Xf::new(at, turn).scale(r, r);
    let mut line = |x: f32, y: f32, z: f32, v: f32| {
        scrawl(b, xf.p(v2(x, y)), xf.p(v2(z, v)), w, color, seed + (x * 9.0 + 50.0) as u32);
    };
    match which as u32 {
        0 => {
            line(-0.8, -0.8, 0.8, 0.8);
            line(0.8, -0.8, -0.8, 0.8);
        }
        1 => {
            line(-1.6, 0.0, 1.4, 0.0);
            line(1.5, 0.0, 0.6, -0.7);
            line(1.5, 0.0, 0.6, 0.7);
        }
        2 => {
            let coil: Vec<_> =
                (0..18).map(|i| xf.p(dir(i as f32 * 0.8) * (0.07 * i as f32))).collect();
            b.polyline(&coil, w, color);
        }
        3 => {
            line(-1.2, 0.7, -1.3, -0.6);
            line(-1.3, -0.6, -0.5, 0.1);
            line(-0.5, 0.1, 0.0, -0.9);
            line(0.0, -0.9, 0.5, 0.1);
            line(0.5, 0.1, 1.3, -0.6);
            line(1.3, -0.6, 1.2, 0.7);
            line(1.2, 0.7, -1.2, 0.7);
        }
        4 => {
            line(0.4, -1.2, -0.5, 0.1);
            line(-0.5, 0.1, 0.4, 0.0);
            line(0.4, 0.0, -0.3, 1.2);
        }
        _ => {
            let skull: Vec<_> =
                (0..12).map(|i| xf.p(dir(i as f32 * TAU / 12.0) * 0.95 - v2(0.0, 0.2))).collect();
            b.stroke(&skull, w, color, true);
            for x in [-0.38, 0.38] {
                b.oval(&xf, v2(x, -0.2), v2(0.24, 0.28), color);
            }
            for x in [-0.3, 0.0, 0.3] {
                b.line(xf.p(v2(x, 0.65)), xf.p(v2(x, 1.1)), w, color);
            }
        }
    }
}

/// The [`Mark`] that goes with a player's colour, about `r` in reach.
pub fn mark(b: &mut Brush, at: Vector2, r: f32, which: Mark, color: Color) {
    let w = r * 0.42;
    let p = |x: f32, y: f32| at + v2(x, y) * r;
    match which {
        Mark::Cross => {
            b.line(p(-0.75, -0.75), p(0.75, 0.75), w, color);
            b.line(p(0.75, -0.75), p(-0.75, 0.75), w, color);
        }
        Mark::Wave => {
            for y in [-0.4, 0.4] {
                let wave =
                    [p(-1.0, y + 0.2), p(-0.35, y - 0.25), p(0.35, y + 0.2), p(1.0, y - 0.25)];
                b.polyline(&wave, w * 0.9, color);
            }
        }
        Mark::Crown => {
            b.poly(&[p(-1.0, 0.75), p(-1.05, -0.7), p(-0.25, 0.75)], color);
            b.poly(&[p(-0.6, 0.75), p(0.0, -0.95), p(0.6, 0.75)], color);
            b.poly(&[p(1.0, 0.75), p(1.05, -0.7), p(0.25, 0.75)], color);
        }
        Mark::Bolt => {
            b.poly(&[p(0.45, -1.1), p(-0.75, 0.2), p(0.1, 0.2)], color);
            b.poly(&[p(-0.45, 1.1), p(0.75, -0.2), p(-0.1, -0.2)], color);
        }
        Mark::Drop => {
            b.circle(p(0.0, 0.3), r * 0.68, color);
            b.poly(&[p(0.0, -1.1), p(0.6, 0.02), p(-0.6, 0.02)], color);
        }
        Mark::Heart => {
            b.circle(p(-0.42, -0.28), r * 0.52, color);
            b.circle(p(0.42, -0.28), r * 0.52, color);
            b.poly(&[p(-0.86, -0.02), p(0.0, -0.4), p(0.86, -0.02), p(0.0, 0.98)], color);
        }
        Mark::Square => b.poly(&rect_points(at, v2(r, r) * 0.78), color),
        Mark::Ring => b.ring(at, r * 0.72, r * 0.42, color),
    }
}

/// Dots in rows, growing from left to right.
pub fn dots(b: &mut Brush, r: Rect2, cell: f32, color: Color, size: impl Fn(f32, f32) -> f32) {
    let (nx, ny) = ((r.size.x / cell) as i32, (r.size.y / cell * 2.0) as i32);
    for j in 0..ny {
        for i in 0..nx {
            let x = (i as f32 + if j % 2 == 0 { 0.25 } else { 0.75 }) * cell;
            let y = (j as f32 + 0.5) * cell * 0.5;
            let k = size(x / r.size.x, y / r.size.y).min(0.62);
            if k > 0.06 {
                b.circle(r.position + v2(x, y), k * cell * 0.5, color);
            }
        }
    }
}

/// A cloud of paint around an outline that is about `r` large.
pub fn overspray(b: &mut Brush, at: Vector2, r: f32, color: Color, seed: u32) {
    for i in 0..70u32 {
        let a = hash(seed + i * 3) * TAU;
        let k = hash(seed + i * 5);
        let far = r * (0.85 + 0.75 * k * k);
        b.circle(at + dir(a) * far, 1.0 + 3.2 * hash(seed + i * 7), fade(color, 0.75 - 0.5 * k));
    }
}

/// Paint that ran: straight down from `from`, with a drop at the end.
pub fn drip(b: &mut Brush, from: Vector2, long: f32, width: f32, color: Color) {
    let end = from + v2(0.0, long);
    b.taper(from, end, width, width * 0.8, color);
    b.circle(end, width * 0.6, color);
}

pub fn scratches(b: &mut Brush, r: Rect2, n: u32, seed: u32, color: Color) {
    for i in 0..n {
        let at = r.position + v2(hash(seed + i * 3), hash(seed + i * 7 + 1)) * r.size;
        let d = dir(-0.5 + 0.9 * hash(seed + i * 11)) * (10.0 + 50.0 * hash(seed + i * 13).powi(2));
        let to = (at + d).clamp(r.position, r.end());
        b.taper(at, to, 1.8, 0.4, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bites_go_inwards_only() {
        let square = rect_points(v2(0.0, 0.0), v2(50.0, 30.0));
        let torn = gnawed(&square, 6.0, 13.0, 9);
        assert!(torn.len() > 20);
        assert!(torn.iter().all(|&p| {
            let d = distance_to(&square, p).0;
            (-6.1..=0.01).contains(&d)
        }));
        assert_eq!(torn, gnawed(&square, 6.0, 13.0, 9));
    }

    #[test]
    fn stripes_stay_inside() {
        let mut b = Brush::default();
        let bar = rect_points(v2(10.0, 5.0), v2(60.0, 9.0));
        stripes(&mut b, &bar, 12.0, Color::WHITE);
        assert!(!b.points.is_empty());
        // Up to the soft edge of the brush, which is longer at pointed corners.
        assert!(b.points.iter().all(|&p| distance_to(&bar, p).0 < 3.5));
    }
}
