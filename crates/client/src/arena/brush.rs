//! Vector drawing into one triangle mesh.
//!
//! gl_compatibility has no MSAA, and Godot allocates a buffer for every polygon and circle drawn
//! on a canvas. A [`Brush`] solves both: shapes get a soft edge baked into their vertices, and a
//! whole layer goes to the engine as a single triangle array.
//!
//! Coordinates are arena pixels: 60 per metre, origin in the middle of the arena, y down.

use crate::style::colors;
use godot::builtin::{Color, Transform2D, Vector2};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use tumblefire_core::Vec2;
use tumblefire_core::protocol::Shape;

pub const PIXELS_PER_METRE: f32 = 60.0;

/// Metres to arena pixels.
pub fn px(p: Vec2) -> Vector2 {
    Vector2::new(p.x, p.y) * PIXELS_PER_METRE
}
pub const fn v2(x: f32, y: f32) -> Vector2 {
    Vector2::new(x, y)
}
/// Unit vector at an angle.
pub fn dir(a: f32) -> Vector2 {
    let (s, c) = a.sin_cos();
    v2(c, s)
}
pub fn rgb(hex: u32) -> Color {
    let channel = |shift: u32| ((hex >> shift) & 0xff) as f32 / 255.0;
    Color::from_rgba(channel(16), channel(8), channel(0), 1.0)
}
pub fn fade(c: Color, a: f32) -> Color {
    Color { a: c.a * a.clamp(0.0, 1.0), ..c }
}
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    let f = |x: f32, y: f32| x + (y - x) * t;
    Color { r: f(a.r, b.r), g: f(a.g, b.g), b: f(a.b, b.b), a: f(a.a, b.a) }
}
pub fn lighter(c: Color, t: f32) -> Color {
    mix(c, Color { a: c.a, ..Color::WHITE }, t)
}
pub fn darker(c: Color, t: f32) -> Color {
    mix(c, Color { a: c.a, ..Color::BLACK }, t)
}

/// Cheap repeatable pseudo-random number in 0..1, for decoration that must not flicker.
pub fn hash(seed: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995;
    x = (x ^ (x >> 15)).wrapping_mul(0x2c1b_3c6d);
    x = (x ^ (x >> 12)).wrapping_mul(0x297a_2d39);
    ((x ^ (x >> 15)) >> 8) as f32 / (1u32 << 24) as f32
}

/// Every `step` from `from` on, as long as it is less than `to`. Use this rather than adding up
/// in a loop, which never ends once the numbers are too large for a step to make a difference.
pub fn steps(from: f32, to: f32, step: f32) -> impl Iterator<Item = f32> {
    // More than along the longest thing on the largest map, and little enough to draw.
    const MOST: f32 = 2000.0;
    // Nothing for what is not a number.
    let n = ((to - from) / step).ceil().clamp(0.0, MOST) as u32;
    (0..n).map(move |i| from + step * i as f32)
}

/// Affine transform.
#[derive(Clone, Copy, Debug)]
pub struct Xf {
    x: Vector2,
    y: Vector2,
    o: Vector2,
}

impl Xf {
    pub const IDENTITY: Self = Self { x: v2(1.0, 0.0), y: v2(0.0, 1.0), o: v2(0.0, 0.0) };
    pub fn new(origin: Vector2, rot: f32) -> Self {
        let x = dir(rot);
        Self { x, y: v2(-x.y, x.x), o: origin }
    }
    pub fn at(origin: Vector2) -> Self {
        Self { o: origin, ..Self::IDENTITY }
    }
    /// Applied to points before the rest of this transform.
    pub fn scale(self, x: f32, y: f32) -> Self {
        Self { x: self.x * x, y: self.y * y, o: self.o }
    }
    pub fn rotate(self, a: f32) -> Self {
        let r = dir(a);
        Self { x: self.vec(r), y: self.vec(v2(-r.y, r.x)), o: self.o }
    }
    pub fn shift(self, by: Vector2) -> Self {
        Self { o: self.p(by), ..self }
    }
    /// The same, elsewhere.
    pub fn moved(self, by: Vector2) -> Self {
        Self { o: self.o + by, ..self }
    }
    /// Transforms a point.
    pub fn p(&self, p: Vector2) -> Vector2 {
        self.x * p.x + self.y * p.y + self.o
    }
    /// Transforms a direction.
    pub fn vec(&self, p: Vector2) -> Vector2 {
        self.x * p.x + self.y * p.y
    }
    pub fn all(&self, points: &[Vector2]) -> Vec<Vector2> {
        points.iter().map(|&p| self.p(p)).collect()
    }
    pub fn origin(&self) -> Vector2 {
        self.o
    }
    pub fn transform(&self) -> Transform2D {
        Transform2D::from_cols(self.x, self.y, self.o)
    }
}

#[derive(Clone)]
pub struct Brush {
    pub points: Vec<Vector2>,
    pub colors: Vec<Color>,
    pub indices: Vec<i32>,
    /// By how much the result will be enlarged, so that edges are as soft, and curves as round, as
    /// they should be after that.
    pub zoom: f32,
}

impl Default for Brush {
    fn default() -> Self {
        Self { points: vec![], colors: vec![], indices: vec![], zoom: 1.0 }
    }
}

/// Width of the soft edge.
const FEATHER: f32 = 1.3;

impl Brush {
    /// For something that will be shown at another size.
    pub fn zoomed(zoom: f32) -> Self {
        Self { zoom, ..Self::default() }
    }
    fn feather(&self) -> f32 {
        FEATHER / self.zoom
    }
    fn segments(&self, r: f32) -> usize {
        segments(r * self.zoom)
    }

    pub fn clear(&mut self) {
        self.points.clear();
        self.colors.clear();
        self.indices.clear();
    }

    /// Makes everything painted since there were `from` points look [`worn`](colors::worn).
    pub fn wear(&mut self, from: usize) {
        self.colors[from..].iter_mut().for_each(|c| *c = colors::worn(*c));
    }

    fn vertex(&mut self, p: Vector2, c: Color) -> i32 {
        self.points.push(p);
        self.colors.push(c);
        self.points.len() as i32 - 1
    }
    fn quad(&mut self, a: i32, b: i32, c: i32, d: i32) {
        self.indices.extend([a, b, c, a, c, d]);
    }

    /// Copies another mesh into this one.
    pub fn append(&mut self, other: &Brush, xf: Xf) {
        self.append_tinted(other, xf, Color::WHITE, 0.0);
    }
    /// ... with every colour moved towards `tint` by `amount`.
    pub fn append_tinted(&mut self, other: &Brush, xf: Xf, tint: Color, amount: f32) {
        let base = self.points.len() as i32;
        self.points.extend(other.points.iter().map(|&p| xf.p(p)));
        if amount > 0.0 {
            self.colors
                .extend(other.colors.iter().map(|&c| mix(c, Color { a: c.a, ..tint }, amount)));
        } else {
            self.colors.extend_from_slice(&other.colors);
        }
        self.indices.extend(other.indices.iter().map(|i| i + base));
    }

    /// Filled convex (or mildly star-shaped) polygon with a colour per position.
    pub fn poly_with(&mut self, pts: &[Vector2], color: impl Fn(Vector2) -> Color) {
        let n = pts.len();
        if n < 3 {
            return;
        }
        let sign = if area(pts) > 0.0 { 1.0 } else { -1.0 };
        let feather = self.feather();
        let base = self.points.len() as i32;
        for i in 0..n {
            let m = miter(pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]) * sign * (feather * 0.5);
            let c = color(pts[i]);
            self.vertex(pts[i] - m, c);
            self.vertex(pts[i] + m, Color { a: 0.0, ..c });
        }
        let n = n as i32;
        for i in 1..n - 1 {
            self.indices.extend([base, base + 2 * i, base + 2 * (i + 1)]);
        }
        self.edge_strip(base, n);
    }
    fn edge_strip(&mut self, base: i32, n: i32) {
        for i in 0..n {
            let j = (i + 1) % n;
            self.quad(base + 2 * i, base + 2 * j, base + 2 * j + 1, base + 2 * i + 1);
        }
    }

    pub fn poly(&mut self, pts: &[Vector2], color: Color) {
        self.poly_with(pts, |_| color);
    }

    /// Outline of any shape around `center`, filled as a fan from there.
    pub fn star(&mut self, center: Vector2, pts: &[Vector2], inner: Color, outer: Color) {
        let n = pts.len();
        if n < 3 {
            return;
        }
        let sign = if area(pts) > 0.0 { 1.0 } else { -1.0 };
        let feather = self.feather();
        let hub = self.vertex(center, inner);
        let base = hub + 1;
        for i in 0..n {
            let m = miter(pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]) * sign * (feather * 0.5);
            self.vertex(pts[i] - m, outer);
            self.vertex(pts[i] + m, Color { a: 0.0, ..outer });
        }
        let n = n as i32;
        for i in 0..n {
            self.indices.extend([hub, base + 2 * i, base + 2 * ((i + 1) % n)]);
        }
        self.edge_strip(base, n);
    }

    /// Unfeathered quad with a colour per corner, for gradients.
    pub fn gradient_quad(&mut self, corners: [Vector2; 4], colors: [Color; 4]) {
        let [a, b, c, d] = std::array::from_fn(|i| self.vertex(corners[i], colors[i]));
        self.quad(a, b, c, d);
    }

    pub fn circle(&mut self, c: Vector2, r: f32, color: Color) {
        if r * self.zoom > 0.3 {
            let points = arc_points(0.0, TAU, self.segments(r), false).map(|d| c + d * r);
            self.poly(&points.collect::<Vec<_>>(), color);
        }
    }
    /// Ellipse given in the space of `xf`.
    pub fn oval(&mut self, xf: &Xf, c: Vector2, r: Vector2, color: Color) {
        let reach = (xf.x.length() * r.x).max(xf.y.length() * r.y);
        let pts: Vec<_> = arc_points(0.0, TAU, self.segments(reach), false)
            .map(|d| xf.p(c + v2(d.x * r.x, d.y * r.y)))
            .collect();
        self.poly(&pts, color);
    }

    pub fn ring(&mut self, c: Vector2, r: f32, width: f32, color: Color) {
        self.arc(c, r, width, 0.0, TAU, color);
    }
    /// Stroked arc; `r` is the middle of the stroke.
    pub fn arc(&mut self, c: Vector2, r: f32, width: f32, from: f32, to: f32, color: Color) {
        let sweep = to - from;
        if r <= 0.5 || sweep.abs() < 0.01 || width <= 0.0 {
            return;
        }
        let n = ((self.segments(r) as f32 * sweep.abs() / TAU).ceil() as usize).max(2);
        let w = (width * 0.5).min(r);
        let (i, o) = (r - w, r + w);
        let clear = Color { a: 0.0, ..color };
        let feather = self.feather();
        let base = self.points.len() as i32;
        for d in arc_points(from, sweep, n, true) {
            self.vertex(c + d * (i - feather * 0.5).max(0.0), clear);
            self.vertex(c + d * (i + feather * 0.5), color);
            self.vertex(c + d * (o - feather * 0.5).max(i), color);
            self.vertex(c + d * (o + feather * 0.5), clear);
        }
        for s in 0..n as i32 {
            let (a, b) = (base + s * 4, base + s * 4 + 4);
            for k in 0..3 {
                self.quad(a + k, b + k, b + k + 1, a + k + 1);
            }
        }
    }

    /// Radial glow, brightest in the middle and gone at `r`.
    pub fn glow(&mut self, c: Vector2, r: f32, color: Color) {
        if r <= 0.5 || color.a <= 0.003 {
            return;
        }
        let n = self.segments(r).min(28);
        let hub = self.vertex(c, color);
        // Rings approximating a smooth falloff.
        let rings = [(0.3, 0.62), (0.6, 0.2), (1.0, 0.0)];
        for d in arc_points(0.0, TAU, n, false) {
            for (at, strength) in rings {
                self.vertex(c + d * (r * at), fade(color, strength));
            }
        }
        let (base, n) = (hub + 1, n as i32);
        for i in 0..n {
            let (a, b) = (base + i * 3, base + (i + 1) % n * 3);
            self.indices.extend([hub, a, b]);
            self.quad(a, b, b + 1, a + 1);
            self.quad(a + 1, b + 1, b + 2, a + 2);
        }
    }

    /// Straight line with round caps.
    pub fn line(&mut self, a: Vector2, b: Vector2, width: f32, color: Color) {
        self.taper(a, b, width, width, color);
    }
    /// Line whose width changes along the way.
    pub fn taper(&mut self, a: Vector2, b: Vector2, wa: f32, wb: f32, color: Color) {
        let along = b - a;
        let len = along.length();
        if len < 0.05 {
            return self.circle(a, wa.max(wb) * 0.5, color);
        }
        if wa.max(wb) * self.zoom < 3.5 {
            let side = v2(-along.y, along.x) / len;
            let (wa, wb) = (side * (wa * 0.5), side * (wb * 0.5));
            return self.poly(&[a + wa, b + wb, b - wb, a - wa], color);
        }
        self.poly(&tapered_capsule(a, b, wa * 0.5, wb * 0.5, self.zoom), color);
    }
    /// Line with joined corners. Ends are round if it is opaque.
    pub fn polyline(&mut self, pts: &[Vector2], width: f32, color: Color) {
        self.stroke(pts, width, color, false);
    }
    pub fn stroke(&mut self, pts: &[Vector2], width: f32, color: Color, closed: bool) {
        let n = pts.len();
        if n < 2 {
            return;
        }
        let clear = Color { a: 0.0, ..color };
        let feather = self.feather();
        let (inner, outer) = ((width * 0.5 - feather * 0.5).max(0.0), (width + feather) * 0.5);
        let base = self.points.len() as i32;
        for i in 0..n {
            let (a, c) = if closed {
                (pts[(i + n - 1) % n], pts[(i + 1) % n])
            } else {
                (pts[i.saturating_sub(1)], pts[(i + 1).min(n - 1)])
            };
            let mut m = miter(a, pts[i], c);
            if !closed && (i == 0 || i == n - 1) {
                m *= 0.5; // there is only one edge
            }
            for (d, c) in [(outer, clear), (inner, color), (-inner, color), (-outer, clear)] {
                self.vertex(pts[i] + m * d, c);
            }
        }
        for i in 0..(if closed { n } else { n - 1 }) as i32 {
            let (a, b) = (base + i * 4, base + (i + 1) % n as i32 * 4);
            for k in 0..3 {
                self.quad(a + k, b + k, b + k + 1, a + k + 1);
            }
        }
        if !closed && width * self.zoom > 2.0 && color.a > 0.95 {
            self.circle(pts[0], width * 0.5, color);
            self.circle(pts[n - 1], width * 0.5, color);
        }
    }
    /// Soft-edged strip through points with a full width and colour each. For trails.
    pub fn ribbon(&mut self, pts: &[(Vector2, f32, Color)]) {
        if pts.len() < 2 {
            return;
        }
        let base = self.points.len() as i32;
        for i in 0..pts.len() {
            let (p, w, c) = pts[i];
            let along = pts[(i + 1).min(pts.len() - 1)].0 - pts[i.saturating_sub(1)].0;
            let l = along.length().max(1e-3);
            let side = v2(-along.y / l, along.x / l) * (w * 0.5);
            self.vertex(p + side, Color { a: 0.0, ..c });
            self.vertex(p, c);
            self.vertex(p - side, Color { a: 0.0, ..c });
        }
        for i in 0..pts.len() as i32 - 1 {
            let (a, b) = (base + i * 3, base + i * 3 + 3);
            self.quad(a, b, b + 1, a + 1);
            self.quad(a + 1, b + 1, b + 2, a + 2);
        }
    }
}

fn segments(r: f32) -> usize {
    ((r.max(0.0).sqrt() * 3.7) as usize).clamp(6, 80)
}

/// Unit vectors along an arc: `n` of them, or `n + 1` to include the end.
fn arc_points(from: f32, sweep: f32, n: usize, end: bool) -> impl Iterator<Item = Vector2> {
    let step = dir(sweep / n as f32);
    let mut d = dir(from);
    (0..n + end as usize).map(move |_| {
        let now = d;
        d = v2(d.x * step.x - d.y * step.y, d.x * step.y + d.y * step.x);
        now
    })
}

pub fn circle_points(c: Vector2, r: f32) -> Vec<Vector2> {
    arc_points(0.0, TAU, segments(r), false).map(|d| c + d * r).collect()
}

/// Everything within `r` of a line segment.
pub fn capsule(a: Vector2, b: Vector2, r: f32) -> Vec<Vector2> {
    if a.distance_to(b) < 0.05 { circle_points(a, r) } else { tapered_capsule(a, b, r, r, 1.0) }
}
fn tapered_capsule(a: Vector2, b: Vector2, ra: f32, rb: f32, zoom: f32) -> Vec<Vector2> {
    let along = b - a;
    let start = along.x.atan2(-along.y);
    let caps = |r: f32| (segments(r * zoom) / 2).max(3);
    let mut pts = Vec::with_capacity(24);
    pts.extend(arc_points(start, PI, caps(ra), true).map(|d| a + d * ra));
    pts.extend(arc_points(start + PI, PI, caps(rb), true).map(|d| b + d * rb));
    pts
}

/// Positive when the points run clockwise on screen (y down).
pub fn area(pts: &[Vector2]) -> f32 {
    let n = pts.len();
    (0..n).map(|i| pts[i].cross(pts[(i + 1) % n])).sum::<f32>() * 0.5
}

/// Outward offset at `b` that moves both adjacent edges by 1, for positive [`area`].
fn miter(a: Vector2, b: Vector2, c: Vector2) -> Vector2 {
    let normal = |p: Vector2, q: Vector2| {
        let e = q - p;
        let l = e.length();
        if l > 1e-4 { v2(e.y / l, -e.x / l) } else { v2(0.0, 0.0) }
    };
    let m = normal(a, b) + normal(b, c);
    m * (2.0 / m.length_squared().max(0.6))
}

/// Shrinks a convex polygon. Collapses gracefully towards the middle if `d` is too large.
pub fn inset(pts: &[Vector2], d: f32) -> Vec<Vector2> {
    let n = pts.len();
    let sign = if area(pts) > 0.0 { 1.0 } else { -1.0 };
    let mid = pts.iter().fold(v2(0.0, 0.0), |a, &p| a + p) / n.max(1) as f32;
    (0..n)
        .map(|i| {
            let m = miter(pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]) * sign * d;
            if d > 0.0 && m.length() > (pts[i] - mid).length() * 0.95 { mid } else { pts[i] - m }
        })
        .collect()
}

/// Rounds the corners of a polygon.
pub fn rounded(pts: &[Vector2], r: f32) -> Vec<Vector2> {
    let n = pts.len();
    if r <= 0.5 || n > 14 {
        return pts.to_vec();
    }
    let mut out = Vec::with_capacity(n * 5);
    for i in 0..n {
        let (a, b, c) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
        let (ab, cb) = (a - b, c - b);
        let cut = r.min(ab.length() * 0.45).min(cb.length() * 0.45);
        let p = b + ab.normalized_or_zero() * cut;
        let q = b + cb.normalized_or_zero() * cut;
        let steps = if cut < 3.0 { 2 } else { 4 };
        for k in 0..=steps {
            let t = k as f32 / steps as f32;
            let u = 1.0 - t;
            out.push(p * (u * u) + b * (2.0 * u * t) + q * (t * t));
        }
    }
    out
}

/// The part of a convex polygon on the inner side of a line: where `(p - at) . normal <= 0`.
pub fn clip_half(pts: &[Vector2], at: Vector2, normal: Vector2) -> Vec<Vector2> {
    let n = pts.len();
    let mut out = Vec::with_capacity(n + 2);
    for i in 0..n {
        let (p, q) = (pts[i], pts[(i + 1) % n]);
        let (dp, dq) = ((p - at).dot(normal), (q - at).dot(normal));
        if dp <= 0.0 {
            out.push(p);
        }
        if (dp < 0.0 && dq > 0.0) || (dp > 0.0 && dq < 0.0) {
            out.push(p + (q - p) * (dp / (dp - dq)));
        }
    }
    out
}

/// Intersection of two convex polygons.
pub fn clip(pts: &[Vector2], to: &[Vector2]) -> Vec<Vector2> {
    let n = to.len();
    let sign = if area(to) > 0.0 { 1.0 } else { -1.0 };
    let mut out = pts.to_vec();
    for i in 0..n {
        if out.len() < 3 {
            return vec![];
        }
        let e = to[(i + 1) % n] - to[i];
        out = clip_half(&out, to[i], v2(e.y, -e.x) * sign);
    }
    if out.len() < 3 || area(&out).abs() < 0.5 { vec![] } else { out }
}

/// Signed distance to a convex polygon (negative inside) and the outward normal there.
pub fn distance_to(pts: &[Vector2], p: Vector2) -> (f32, Vector2) {
    let n = pts.len();
    let sign = if area(pts) > 0.0 { 1.0 } else { -1.0 };
    let mut inside = (f32::NEG_INFINITY, v2(0.0, -1.0));
    let mut outside = (f32::INFINITY, v2(0.0, -1.0));
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        let e = b - a;
        let l2 = e.length_squared();
        if l2 < 1e-6 {
            continue;
        }
        let normal = v2(e.y, -e.x) * (sign / l2.sqrt());
        let d = (p - a).dot(normal);
        if d > inside.0 {
            inside = (d, normal);
        }
        let near = p - (a + e * ((p - a).dot(e) / l2).clamp(0.0, 1.0));
        let d = near.length();
        if d < outside.0 {
            outside = (d, if d > 1e-3 { near / d } else { normal });
        }
    }
    if inside.0 <= 0.0 { inside } else { outside }
}

/// Outline of a protocol shape in local arena pixels.
pub fn outline(shape: &Shape) -> Vec<Vector2> {
    match shape {
        Shape::Ball { radius } => circle_points(v2(0.0, 0.0), radius * PIXELS_PER_METRE),
        Shape::Box { half } => {
            let h = px(*half);
            vec![v2(-h.x, -h.y), v2(h.x, -h.y), v2(h.x, h.y), v2(-h.x, h.y)]
        }
        Shape::Poly { points } => points.iter().map(|&p| px(p)).collect(),
    }
}
/// Outline with softened corners; balls stay as they are.
pub fn soft_outline(shape: &Shape, corner: f32) -> Vec<Vector2> {
    rounded(&outline(shape), if matches!(shape, Shape::Ball { .. }) { 0.0 } else { corner })
}
/// Half extents of the bounding box around a set of points, and its centre.
pub fn bounds(pts: &[Vector2]) -> (Vector2, Vector2) {
    let (mut lo, mut hi) = (v2(f32::MAX, f32::MAX), v2(f32::MIN, f32::MIN));
    for p in pts {
        lo = v2(lo.x.min(p.x), lo.y.min(p.y));
        hi = v2(hi.x.max(p.x), hi.y.max(p.y));
    }
    ((lo + hi) * 0.5, (hi - lo) * 0.5)
}

pub fn rect_points(c: Vector2, half: Vector2) -> [Vector2; 4] {
    [c + v2(-half.x, -half.y), c + v2(half.x, -half.y), c + half, c + v2(-half.x, half.y)]
}

/// Corners of a regular star, starting at the top.
pub fn star_points(c: Vector2, outer: f32, inner: f32, tips: usize, rot: f32) -> Vec<Vector2> {
    (0..tips * 2)
        .map(|i| {
            let r = if i % 2 == 0 { outer } else { inner };
            c + dir(rot - FRAC_PI_2 + i as f32 * PI / tips as f32) * r
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(r: f32) -> Vec<Vector2> {
        rect_points(v2(0.0, 0.0), v2(r, r)).to_vec()
    }

    #[test]
    fn inset_and_clip_keep_expected_areas() {
        assert!((area(&inset(&square(10.0), 2.0)).abs() - 256.0).abs() < 0.1);
        assert!((area(&inset(&square(10.0), -1.0)).abs() - 484.0).abs() < 0.1);
        let right: Vec<_> = square(10.0).iter().map(|&p| p + v2(10.0, 0.0)).collect();
        assert!((area(&clip(&square(10.0), &right)).abs() - 200.0).abs() < 0.1);
        let reversed: Vec<_> = right.into_iter().rev().collect();
        assert!((area(&clip(&square(10.0), &reversed)).abs() - 200.0).abs() < 0.1);
        let far: Vec<_> = square(10.0).iter().map(|&p| p + v2(50.0, 0.0)).collect();
        assert!(clip(&square(10.0), &far).is_empty());
    }

    #[test]
    fn steps_come_to_an_end() {
        let all = |from, to, step| steps(from, to, step).collect::<Vec<_>>();
        assert_eq!(all(-1.0, 1.0, 0.5), [-1.0, -0.5, 0.0, 0.5]);
        assert_eq!(all(0.0, 1.1, 0.5), [0.0, 0.5, 1.0]);
        assert!(all(1.0, 1.0, 0.5).is_empty() && all(2.0, 1.0, 0.5).is_empty());
        for far in [1e9, 1e30, f32::MAX, f32::INFINITY] {
            assert!(all(-far, far, 0.5).len() <= 2000, "{far}");
        }
        assert!(all(f32::NAN, 1.0, 0.5).is_empty() && all(0.0, f32::NAN, 0.5).is_empty());
    }

    #[test]
    fn distance_is_signed() {
        let (d, n) = distance_to(&square(10.0), v2(0.0, -14.0));
        assert!((d - 4.0).abs() < 1e-3 && n.y < -0.99);
        let (d, n) = distance_to(&square(10.0), v2(8.0, 0.0));
        assert!((d + 2.0).abs() < 1e-3 && n.x > 0.99);
    }

    #[test]
    fn meshes_are_consistent() {
        let mut b = Brush::default();
        b.circle(v2(0.0, 0.0), 20.0, Color::WHITE);
        b.arc(v2(0.0, 0.0), 20.0, 3.0, 0.0, 2.0, Color::WHITE);
        b.glow(v2(0.0, 0.0), 30.0, Color::WHITE);
        b.line(v2(0.0, 0.0), v2(9.0, 9.0), 8.0, Color::WHITE);
        b.star(
            v2(0.0, 0.0),
            &star_points(v2(0.0, 0.0), 9.0, 4.0, 5, 0.0),
            Color::WHITE,
            Color::RED,
        );
        b.ribbon(&[(v2(0.0, 0.0), 3.0, Color::WHITE), (v2(5.0, 0.0), 1.0, Color::WHITE)]);
        let copy = b.clone();
        b.append(&copy, Xf::new(v2(5.0, 5.0), 1.0).scale(2.0, 1.0));
        assert_eq!(b.points.len(), b.colors.len());
        assert!(b.indices.iter().all(|&i| (i as usize) < b.points.len()));
        assert!(b.points.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
    }
}
