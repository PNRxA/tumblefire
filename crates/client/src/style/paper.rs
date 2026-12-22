//! What is made of paper, and what holds it. Shadows are hard and fall down to the right.

use super::colors::{INK, TAPE};
use super::ink::{corners, gnawed};
use crate::arena::brush::*;
use godot::builtin::{Color, Rect2, Vector2};

/// `r`, moved.
pub fn shifted(r: Rect2, by: Vector2) -> Rect2 {
    Rect2::new(r.position + by, r.size)
}
/// Repeatable scraps: boxes of the same size are torn in the same way, wherever they are.
pub fn seed_of(size: Vector2) -> u32 {
    (size.x.round() * 31.0 + size.y.round()) as u32
}

/// A scrap of paper with torn edges, bitten into by `depth` pixels at most.
pub fn scrap(b: &mut Brush, r: Rect2, depth: f32, seed: u32, color: Color) {
    b.star(r.center(), &gnawed(&corners(r), depth, 14.0, seed), color, color);
}
/// The shadow of a [`scrap`] that is lifted by `lift` pixels.
pub fn shadow(b: &mut Brush, r: Rect2, lift: f32, seed: u32) {
    scrap(b, shifted(r, v2(lift * 0.75, lift)), 6.0, seed + 9, fade(rgb(0x050404), 0.6));
}

/// See-through sticky tape, `long` pixels, around `at`.
pub fn tape_strip(b: &mut Brush, at: Vector2, long: f32, turn: f32, color: Color) {
    let xf = Xf::new(at, turn);
    let mut pts = vec![];
    let teeth = 5;
    for side in [1.0f32, -1.0] {
        for i in 0..=teeth {
            let y = (i as f32 / teeth as f32 * 2.0 - 1.0) * side * 15.0;
            let x = long / 2.0 + if i % 2 == 0 { 0.0 } else { -4.0 };
            pts.push(xf.p(v2(x * side, y)));
        }
    }
    b.star(at, &pts, color, color);
    for x in [-0.2, 0.25] {
        b.line(
            xf.p(v2(x * long, -13.0)),
            xf.p(v2(x * long + 5.0, 13.0)),
            2.0,
            fade(Color::WHITE, 0.2),
        );
    }
}

/// The usual tape across the upper corners of something that hangs on a wall.
pub fn taped_corners(b: &mut Brush, r: Rect2) {
    for (x, turn) in [(0.06, -0.6), (0.94, 0.55)] {
        let at = v2(r.position.x + r.size.x * x, r.position.y + 3.0);
        tape_strip(b, at, 96.0, turn, fade(rgb(TAPE), 0.82));
    }
}

/// Strips to tear off along the lower edge of `r`, whose sheet ends at `foot`. Somebody already
/// took some. `swing` moves their ends.
pub fn tear_offs(
    b: &mut Brush,
    r: Rect2,
    foot: f32,
    paper: Color,
    seed: u32,
    swing: impl Fn(u32) -> f32,
) {
    const N: u32 = 9;
    let (w, end) = (r.size.x / N as f32, r.end().y);
    let ink = fade(rgb(INK), 0.6);
    for i in (0..N).filter(|i| (i + seed) % N != 2 && (i + seed) % N != 6) {
        let bend = 5.0 * (hash(seed + i) - 0.5) + swing(i);
        let x = r.position.x + w * i as f32;
        let strip = [
            v2(x + 1.5, foot - 3.0),
            v2(x + w - 1.5, foot - 3.0),
            v2(x + w - 1.5 + bend, end),
            v2(x + 1.5 + bend, end),
        ];
        b.poly(&strip, darker(paper, 0.07));
        for x in [x + w * 0.33, x + w * 0.65] {
            b.line(v2(x, foot + 6.0), v2(x + bend * 0.7, end - 8.0), 3.0, ink);
        }
    }
}

/// A burst out of a comic strip: ink around `color`.
pub fn burst(b: &mut Brush, at: Vector2, r: f32, tips: usize, turn: f32, color: Color) {
    let line = 2.5 + r * 0.06;
    let points = |grow: f32| star_points(at, r + grow, r * 0.7 + grow, tips, turn);
    b.star(at, &points(line), rgb(INK), rgb(INK));
    b.star(at, &points(0.0), color, color);
}

#[cfg(test)]
mod tests {
    use super::*;
    use godot::builtin::Vector2;

    #[test]
    fn two_strips_are_missing_from_every_sheet() {
        let r = Rect2::new(v2(0.0, 0.0), Vector2::new(90.0, 100.0));
        for seed in 0..9 {
            let (mut all, mut one) = <(Brush, Brush)>::default();
            tear_offs(&mut all, r, 80.0, Color::WHITE, seed, |_| 0.0);
            one.poly(&corners(Rect2::new(v2(0.0, 0.0), v2(7.0, 20.0))), Color::WHITE);
            let lines = all.points.iter().filter(|p| p.y > 99.0).count();
            assert!(lines >= 7 * 2, "{lines}");
            assert!(all.points.len() > one.points.len() * 7);
        }
    }
}
