//! Pictures written down as text: hats, patterns and icons. They are cut once, into a mesh that is
//! then stamped wherever it is needed, at any size, with any colours.
//!
//! A picture is a list of shapes separated by `;`, painted one over the other. Coordinates are
//! whole numbers, 100 to the unit, y down. A shape is a letter, the letter of its colour, an
//! optional `,parameter`, and points:
//!
//! | | |
//! |---|---|
//! | `p` | polygon; the parameter rounds its corners |
//! | `g` | smooth closed curve through the points |
//! | `o` | oval: centre, radii, degrees |
//! | `t` | star: centre, reach of the tips and of the corners between, degrees; the parameter is how many tips, 5 if there is none |
//! | `s` | line through the points; the parameter is its width |
//! | `c` | smooth line through the points, likewise |
//! | `a` | arc: centre, radii, from and to in degrees; likewise |
//! | `d` | dots of a printer on the shape before, in the colour given or (`_`) a darker one of the same; the parameter is the distance between them |
//!
//! Capitals get an outline of ink, and make up the silhouette.

use super::brush::*;
use godot::builtin::{Color, Vector2};
use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;

/// The letter of ink, for outlines.
pub const LINE: u8 = b'k';
/// Width of outlines in units.
const EDGE: f32 = 0.095;
/// Width of the soft edge in pixels, like that of [`Brush`].
const FEATHER: f32 = 1.3;

#[derive(Clone, Copy)]
struct Vertex {
    at: Vector2,
    /// Where the outside is.
    out: Vector2,
    /// Which end of the soft edge this is: -1 for the solid one, 1 for the clear one.
    side: f32,
    color: u8,
    dark: bool,
}

/// Triangles that know where their edges are.
#[derive(Default)]
struct Cut {
    vertices: Vec<Vertex>,
    indices: Vec<i32>,
}

/// A picture, ready for stamping.
#[derive(Default)]
pub struct Stencil {
    picture: Cut,
    /// The outlined shapes without colours.
    hull: Cut,
}

thread_local! {
    static CUT: RefCell<HashMap<(usize, usize), Rc<Stencil>>> = RefCell::default();
}

impl Stencil {
    /// Cuts it, unless that has been done before.
    pub fn of(art: &'static str) -> Rc<Self> {
        let key = (art.as_ptr() as usize, art.len());
        if let Some(s) = CUT.with_borrow(|c| c.get(&key).cloned()) {
            return s;
        }
        // Mistakes in there are found by the tests.
        let s = Rc::new(Self::cut(art, None).unwrap_or_default());
        CUT.with_borrow_mut(|c| c.insert(key, s.clone()));
        s
    }
    /// ... only what is inside the unit circle, or a smaller one.
    pub fn within(art: &'static str, reach: f32) -> Rc<Self> {
        let key = (art.as_ptr() as usize, !art.len());
        if let Some(s) = CUT.with_borrow(|c| c.get(&key).cloned()) {
            return s;
        }
        let s = Rc::new(Self::cut(art, Some(reach)).unwrap_or_default());
        CUT.with_borrow_mut(|c| c.insert(key, s.clone()));
        s
    }

    pub fn cut(art: &str, within: Option<f32>) -> Result<Self, String> {
        let mut out = Self::default();
        let disc: Option<Vec<_>> =
            within.map(|r| (0..40).map(|i| dir(i as f32 * TAU / 40.0) * r).collect());
        let mut last: Option<(Vec<Vector2>, u8)> = None;
        for shape in art.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            let bad = || format!("{shape:?} makes no sense");
            let mut words = shape.split_whitespace();
            let head = words.next().ok_or_else(bad)?;
            let (kind, extra) = head.split_once(',').unwrap_or((head, "0"));
            let &[op, color] = kind.as_bytes() else { return Err(bad()) };
            let extra = extra.parse::<f32>().map_err(|_| bad())? / 100.0;
            let numbers: Vec<f32> =
                words.map(|w| w.parse::<f32>().map_err(|_| bad())).collect::<Result<_, _>>()?;
            let points: Vec<Vector2> =
                numbers.chunks_exact(2).map(|c| v2(c[0], c[1]) / 100.0).collect();
            let lined = op.is_ascii_uppercase();
            match op.to_ascii_lowercase() {
                kind @ (b'p' | b'g' | b'o' | b't') => {
                    let edge = match kind {
                        b'p' if points.len() > 2 => bent(&points, extra),
                        b'g' if points.len() > 2 => smooth(&points, true),
                        b't' if numbers.len() >= 4 => {
                            let turn = numbers.get(4).copied().unwrap_or(0.0).to_radians();
                            let tips = if extra > 0.0 { (extra * 100.0) as usize } else { 5 };
                            star_points(points[0], points[1].x, points[1].y, tips, turn)
                        }
                        b'o' if numbers.len() >= 4 => {
                            let turn = numbers.get(4).copied().unwrap_or(0.0).to_radians();
                            let xf = Xf::new(points[0], turn).scale(points[1].x, points[1].y);
                            let n = (points[1].x.max(points[1].y).sqrt() * 26.0) as usize;
                            let n = n.clamp(8, 40);
                            (0..n).map(|i| xf.p(dir(i as f32 * TAU / n as f32))).collect()
                        }
                        _ => return Err(bad()),
                    };
                    if disc.is_none() && crosses(&edge) {
                        return Err(format!("{shape:?} crosses itself"));
                    }
                    let edge = match &disc {
                        Some(disc) => clip_unit(&edge, disc),
                        None => edge,
                    };
                    if edge.len() < 3 {
                        continue;
                    }
                    let clean = if lined {
                        out.hull.polygon(&edge, 0.0, LINE);
                        out.picture.polygon(&edge, EDGE, LINE)
                    } else {
                        true
                    };
                    if !(out.picture.polygon(&edge, 0.0, color) && clean) && disc.is_none() {
                        return Err(format!("{shape:?} crosses itself"));
                    }
                    last = Some((edge, color));
                }
                kind @ (b's' | b'c' | b'a') => {
                    let line = match kind {
                        b's' if points.len() > 1 => points,
                        b'c' if points.len() > 1 => smooth(&points, false),
                        b'a' if numbers.len() == 6 => {
                            let (from, to) = (numbers[4].to_radians(), numbers[5].to_radians());
                            let reach = points[1].x.max(points[1].y);
                            let n = ((to - from).abs() * reach.sqrt() * 4.5).ceil().max(3.0);
                            (0..=n as usize)
                                .map(|i| dir(from + (to - from) * i as f32 / n) * points[1])
                                .map(|p| points[0] + p)
                                .collect()
                        }
                        _ => return Err(bad()),
                    };
                    if extra <= 0.0 {
                        return Err(format!("{shape:?} has no width"));
                    }
                    if lined {
                        out.hull.line(&line, extra / 2.0, LINE);
                        out.picture.line(&line, extra / 2.0 + EDGE, LINE);
                    }
                    out.picture.line(&line, extra / 2.0, color);
                }
                b'd' => {
                    let (edge, of) = last.as_ref().ok_or_else(bad)?;
                    let color = if color == b'_' { (*of, true) } else { (color, false) };
                    out.picture.dots(edge, extra.max(0.04), color);
                }
                _ => return Err(bad()),
            }
        }
        Ok(out)
    }
}

impl Cut {
    fn vertex(&mut self, at: Vector2, out: Vector2, side: f32, color: u8) -> i32 {
        self.vertices.push(Vertex { at, out, side, color, dark: false });
        self.vertices.len() as i32 - 1
    }

    /// Fills an outline, moved outwards by `grow`. False if it crosses itself.
    fn polygon(&mut self, pts: &[Vector2], grow: f32, color: u8) -> bool {
        let mut pts = pts.to_vec();
        pts.dedup_by(|a, b| a.distance_to(*b) < 0.002);
        while pts.len() > 3 && pts[0].distance_to(pts[pts.len() - 1]) < 0.002 {
            pts.pop();
        }
        if area(&pts) < 0.0 {
            pts.reverse();
        }
        let n = pts.len();
        let Some(ears) = ears(&pts) else { return false };
        let normal = |a: Vector2, b: Vector2| {
            let e = (b - a).normalized_or_zero();
            v2(e.y, -e.x)
        };
        // Sharp corners become round when they grow, and need several vertices for that.
        let mut ring: Vec<(i32, i32)> = vec![];
        for i in 0..n {
            let (a, p, z) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
            let (one, two) = (normal(a, p), normal(p, z));
            let turn = one.cross(two).atan2(one.dot(two));
            let outs: Vec<Vector2> = if turn > 0.9 {
                let steps = (turn / 0.7).ceil() as i32;
                let from = one.y.atan2(one.x);
                (0..=steps).map(|k| dir(from + turn * k as f32 / steps as f32)).collect()
            } else {
                let m = one + two;
                vec![m * (2.0 / m.length_squared().max(1.4))]
            };
            let first = self.vertices.len() as i32;
            for out in &outs {
                self.vertex(p + *out * grow, *out, -1.0, color);
                self.vertex(p + *out * grow, *out, 1.0, color);
            }
            let last = self.vertices.len() as i32 - 2;
            for k in 1..outs.len() as i32 - 1 {
                self.indices.extend([first, first + 2 * k, first + 2 * k + 2]);
            }
            for k in 0..outs.len() as i32 - 1 {
                let v = first + 2 * k;
                self.indices.extend([v, v + 2, v + 3, v, v + 3, v + 1]);
            }
            ring.push((first, last));
        }
        for i in 0..n {
            let ((first, last), (next, _)) = (ring[i], ring[(i + 1) % n]);
            if first != last {
                self.indices.extend([first, last, next]);
            }
            self.indices.extend([last, next, next + 1, last, next + 1, last + 1]);
        }
        self.indices.extend(ears.into_iter().flatten().map(|i| ring[i].0));
        true
    }

    fn disc(&mut self, at: Vector2, r: f32, n: i32, color: (u8, bool)) {
        let base = self.vertices.len() as i32;
        for i in 0..n {
            let out = dir(i as f32 * TAU / n as f32);
            for side in [-1.0, 1.0] {
                let v = Vertex { at: at + out * r, out, side, color: color.0, dark: color.1 };
                self.vertices.push(v);
            }
        }
        for i in 0..n {
            let (a, b) = (base + 2 * i, base + 2 * ((i + 1) % n));
            self.indices.extend([a, b, b + 1, a, b + 1, a + 1]);
            if i > 0 && i < n - 1 {
                self.indices.extend([base, a, b]);
            }
        }
    }

    /// With round ends and joints.
    fn line(&mut self, pts: &[Vector2], half: f32, color: u8) {
        let round = ((half.sqrt() * 26.0) as i32).clamp(7, 22);
        let sharp = |i: usize| (pts[i] - pts[i - 1]).angle_to(pts[i + 1] - pts[i]).abs() > 0.5;
        let last = pts.len() - 1;
        let mut from = 0;
        for i in 1..=last {
            // Corners belong to both sides, with a disc on top.
            if i == last || sharp(i) {
                self.strip(&pts[from..=i], half, color);
                self.disc(pts[from], half, round, (color, false));
                from = i;
            }
        }
        self.disc(pts[last], half, round, (color, false));
    }
    fn strip(&mut self, pts: &[Vector2], half: f32, color: u8) {
        let n = pts.len();
        let base = self.vertices.len() as i32;
        let along = |a: usize| (pts[a + 1] - pts[a]).normalized_or_zero();
        for (i, &p) in pts.iter().enumerate() {
            let (one, two) = (along(i.max(1) - 1), along(i.min(n - 2)));
            let m = v2(one.y, -one.x) + v2(two.y, -two.x);
            let m = m * (2.0 / m.length_squared().max(1.4));
            for (out, side) in [(m, 1.0), (m, -1.0), (-m, -1.0), (-m, 1.0)] {
                self.vertex(p + out * half, out, side, color);
            }
        }
        for i in 0..n as i32 - 1 {
            let (a, b) = (base + 4 * i, base + 4 * i + 4);
            for k in 0..3 {
                self.indices.extend([a + k, b + k, b + k + 1, a + k, b + k + 1, a + k + 1]);
            }
        }
    }

    /// Larger towards the lower right, as on everything here.
    fn dots(&mut self, edge: &[Vector2], cell: f32, color: (u8, bool)) {
        let (mid, half) = bounds(edge);
        let reach = ((half.x + half.y) / cell * 1.5) as i32 + 1;
        for i in -reach..=reach {
            for j in -reach..=reach {
                let p = mid + (dir(PI / 4.0) * i as f32 + dir(-PI / 4.0) * j as f32) * cell;
                let k = ((p.x - mid.x) / half.x * 0.55 + (p.y - mid.y) / half.y * 0.6 + 0.05)
                    .clamp(0.0, 1.0);
                let r = cell * 0.5 * (k * 1.1).sqrt().min(0.86);
                if r > cell * 0.12 && inside(edge, p) && reach_of(edge, p) > r * 0.8 {
                    self.disc(p, r, if r < 0.04 { 6 } else { 9 }, color);
                }
            }
        }
    }
}

impl Brush {
    /// Puts a picture there: `xf` maps its units, of `px` pixels each.
    pub fn stamp(&mut self, s: &Stencil, xf: &Xf, px: f32, color: impl Fn(u8) -> Color) {
        self.press(&s.picture, xf, px, 0.0, color);
    }
    /// Its silhouette, grown by `grow` units.
    pub fn hull(&mut self, s: &Stencil, xf: &Xf, px: f32, grow: f32, color: Color) {
        self.press(&s.hull, xf, px, grow, |_| color);
    }

    fn press(&mut self, c: &Cut, xf: &Xf, px: f32, grow: f32, color: impl Fn(u8) -> Color) {
        let base = self.points.len() as i32;
        let soft = FEATHER * 0.5 / (self.zoom * px).max(0.01);
        let mut known = (0u8, Color::WHITE);
        self.points.reserve(c.vertices.len());
        self.colors.reserve(c.vertices.len());
        self.indices.reserve(c.indices.len());
        for v in &c.vertices {
            if v.color != known.0 {
                known = (v.color, color(v.color));
            }
            let c = if v.dark { darker(known.1, 0.42) } else { known.1 };
            self.points.push(xf.p(v.at + v.out * (grow + v.side * soft)));
            self.colors.push(if v.side > 0.0 { Color { a: 0.0, ..c } } else { c });
        }
        self.indices.extend(c.indices.iter().map(|i| i + base));
    }
}

// ---------------------------------------------------------------- geometry

/// Rounds corners by at most `r`.
fn bent(pts: &[Vector2], r: f32) -> Vec<Vector2> {
    if r <= 0.0 {
        return pts.to_vec();
    }
    let n = pts.len();
    let mut out = vec![];
    for i in 0..n {
        let (a, b, c) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
        let (ab, cb) = (a - b, c - b);
        let cut = r.min(ab.length() * 0.48).min(cb.length() * 0.48);
        let (p, q) = (b + ab.normalized_or_zero() * cut, b + cb.normalized_or_zero() * cut);
        let steps = ((cut * 60.0).sqrt() as i32).clamp(2, 6);
        for k in 0..=steps {
            let t = k as f32 / steps as f32;
            let u = 1.0 - t;
            out.push(p * (u * u) + b * (2.0 * u * t) + q * (t * t));
        }
    }
    out
}

/// A curve through all points (centripetal enough for points that are roughly evenly spread).
fn smooth(pts: &[Vector2], closed: bool) -> Vec<Vector2> {
    let n = pts.len() as i32;
    let at = |i: i32| {
        if closed { pts[i.rem_euclid(n) as usize] } else { pts[i.clamp(0, n - 1) as usize] }
    };
    let mut out = vec![];
    for i in 0..if closed { n } else { n - 1 } {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        // Tangents no longer than the piece, so that uneven points make no loops.
        let long = (c - b).length();
        let limit = |t: Vector2| t * (long / t.length().max(long).max(1e-4));
        let (tb, tc) = (limit((c - a) * 0.5), limit((d - b) * 0.5));
        let steps = ((long * 30.0).sqrt() as i32).clamp(2, 9);
        for k in 0..steps {
            let t = k as f32 / steps as f32;
            let (t2, t3) = (t * t, t * t * t);
            out.push(
                b * (2.0 * t3 - 3.0 * t2 + 1.0)
                    + tb * (t3 - 2.0 * t2 + t)
                    + c * (3.0 * t2 - 2.0 * t3)
                    + tc * (t3 - t2),
            );
        }
    }
    if !closed {
        out.push(at(n - 1));
    }
    out
}

/// Like [`clip`], for things as small as these.
fn clip_unit(pts: &[Vector2], to: &[Vector2]) -> Vec<Vector2> {
    let up: Vec<_> = pts.iter().map(|&p| p * 100.0).collect();
    let to: Vec<_> = to.iter().map(|&p| p * 100.0).collect();
    clip(&up, &to).into_iter().map(|p| p / 100.0).collect()
}

fn inside(pts: &[Vector2], p: Vector2) -> bool {
    let n = pts.len();
    let mut odd = false;
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y) {
            odd = !odd;
        }
    }
    odd
}
/// Distance to the outline.
fn reach_of(pts: &[Vector2], p: Vector2) -> f32 {
    let n = pts.len();
    (0..n)
        .map(|i| {
            let (a, e) = (pts[i], pts[(i + 1) % n] - pts[i]);
            let k = ((p - a).dot(e) / e.length_squared().max(1e-9)).clamp(0.0, 1.0);
            (p - a - e * k).length()
        })
        .fold(f32::MAX, f32::min)
}

/// Triangles of any polygon with positive [`area`], unless it crosses itself.
fn ears(pts: &[Vector2]) -> Option<Vec<[usize; 3]>> {
    let mut left: Vec<usize> = (0..pts.len()).collect();
    let mut out = vec![];
    let turn = |a: Vector2, b: Vector2, c: Vector2| (b - a).cross(c - b);
    while left.len() > 3 {
        let n = left.len();
        let mut best: Option<(f32, usize)> = None;
        for i in 0..n {
            let [a, b, c] = [left[(i + n - 1) % n], left[i], left[(i + 1) % n]];
            let (p, q, r) = (pts[a], pts[b], pts[c]);
            let size = turn(p, q, r);
            if size < -1e-7 {
                continue;
            }
            let free = left.iter().filter(|&&j| j != a && j != b && j != c).all(|&j| {
                let x = pts[j];
                let same = [p, q, r].iter().any(|&o| o.distance_to(x) < 1e-5);
                same || turn(p, q, x) < 0.0 || turn(q, r, x) < 0.0 || turn(r, p, x) < 0.0
            });
            // Thick ones first: thin triangles leave seams.
            let longest = (q - p).length().max((r - q).length()).max((p - r).length());
            let thick = size / (longest * longest).max(1e-9);
            if free && best.is_none_or(|b| thick > b.0) {
                best = Some((thick, i));
            }
        }
        let (_, i) = best?;
        out.push([left[(i + n - 1) % n], left[i], left[(i + 1) % n]]);
        left.remove(i);
    }
    out.push([left[0], *left.get(1)?, *left.get(2)?]);
    Some(out)
}

/// Whether two edges of an outline meet anywhere but at their ends.
fn crosses(pts: &[Vector2]) -> bool {
    let n = pts.len();
    let side = |a: Vector2, b: Vector2, p: Vector2| (b - a).cross(p - a);
    let edge = |i: usize| (pts[i], pts[(i + 1) % n]);
    (0..n).any(|i| {
        let (a, b) = edge(i);
        (i + 2..n).filter(|j| (j + 1) % n != i).any(|j| {
            let (c, d) = edge(j);
            side(a, b, c) * side(a, b, d) < -1e-9 && side(c, d, a) * side(c, d, b) < -1e-9
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn covered(c: &Cut) -> f32 {
        c.indices
            .chunks_exact(3)
            .filter(|t| t.iter().all(|&i| c.vertices[i as usize].side < 0.0))
            .map(|t| {
                let p = [t[0], t[1], t[2]].map(|i| c.vertices[i as usize].at);
                (p[1] - p[0]).cross(p[2] - p[0]).abs() / 2.0
            })
            .sum()
    }

    #[test]
    fn fills_what_is_not_convex() {
        // An L in both directions
        for art in
            ["pa 0 0 100 0 100 40 40 40 40 100 0 100", "pa 0 100 40 100 40 40 100 40 100 0 0 0"]
        {
            let s = Stencil::cut(art, None).unwrap();
            assert!((covered(&s.picture) - 0.64).abs() < 1e-3, "{}", covered(&s.picture));
            assert!(s.hull.indices.is_empty());
        }
        let s = Stencil::cut("Pa 0 0 100 0 100 100 0 100", None).unwrap();
        assert!((covered(&s.hull) - 1.0).abs() < 1e-3);
        assert!(covered(&s.picture) > 1.0 + 1.38, "the outline is below the shape");
    }

    #[test]
    fn complains() {
        for art in
            ["pa 0 0 1", "xa 0 0", "pa 0 0 100 100 100 0 0 100", "sa 0 0 50 50", "d_,9", "p 1"]
        {
            assert!(Stencil::cut(art, None).is_err(), "{art}");
        }
    }

    #[test]
    fn stays_within() {
        let s = Stencil::cut("pa -200 -20 200 -20 200 20 -200 20", Some(0.9)).unwrap();
        assert!(!s.picture.vertices.is_empty());
        assert!(s.picture.vertices.iter().all(|v| v.at.length() < 0.91));
    }
}
