//! Goo and soot that stick to terrain, cut off at its edges.

use crate::arena::brush::*;
use crate::arena::terrain::Piece;
use crate::style::colors::INK;
use godot::builtin::{Color, Vector2};
use std::f32::consts::TAU;

const CAPACITY: usize = 70;
/// Soot is translucent and adds up, so a piece only carries this much of it.
const SOOT_PER_PIECE: usize = 3;

struct Stain {
    piece: usize,
    soot: bool,
    /// In the piece's local pixels, so that it moves along.
    mesh: Brush,
}

#[derive(Default)]
pub struct Stains {
    /// Oldest first.
    stains: Vec<Stain>,
    /// Something has changed since [`Stains::still`] was asked.
    fresh: bool,
}

impl Stains {
    pub fn clear(&mut self) {
        self.stains.clear();
        self.fresh = true;
    }

    /// Coats the surface at `at` with goo: a puddle about `radius` pixels thick, with drips.
    /// `normal` points out of the terrain.
    #[allow(clippy::too_many_arguments)]
    pub fn goo(
        &mut self,
        pieces: &[Piece],
        piece: usize,
        at: Vector2,
        normal: Vector2,
        radius: f32,
        color: Color,
        seed: u32,
    ) {
        let along = v2(-normal.y, normal.x);
        let r = |i: u32| hash(seed * 17 + i);
        let mut parts = vec![(at, at, radius * 0.75)];
        for i in 0..4 {
            let x = (i as f32 - 1.5) * radius * (0.62 + 0.2 * r(i));
            let lump = at + along * x;
            parts.push((lump, lump, radius * (0.28 + 0.3 * r(i + 5))));
            if radius > 9.0 && r(i + 9) > 0.35 {
                let drip = lump - normal * radius * (0.5 + 0.9 * r(i + 13));
                parts.push((lump, drip, radius * (0.12 + 0.12 * r(i + 17))));
            }
        }
        let dark = darker(color, 0.5);
        self.add(pieces, piece, false, |out| {
            for (a, z, r) in &parts {
                out.push((capsule(*a, *z, r + 2.6), dark));
            }
            for (a, z, r) in &parts {
                out.push((capsule(*a, *z, *r), color));
            }
        });
    }

    /// Scorched by an explosion: flat ink with streaks going out from it.
    pub fn soot(&mut self, pieces: &[Piece], at: Vector2, radius: f32) {
        let c = Color::from_rgba(0.06, 0.05, 0.06, 0.34);
        let seed = (at.x * 7.0 + at.y * 13.0).to_bits();
        for i in 0..pieces.len() {
            self.add(pieces, i, true, |out| {
                out.extend([0.62, 0.42].map(|k| (circle_points(at, radius * k), c)));
                for k in 0..11u32 {
                    let d = dir(k as f32 * TAU / 11.0 + 0.4 * hash(seed ^ k));
                    let side = v2(-d.y, d.x) * (radius * 0.07);
                    let far = radius * (0.8 + 0.55 * hash(seed ^ (k + 40)));
                    let foot = at + d * (radius * 0.5);
                    out.push((vec![foot + side, at + d * far, foot - side], c));
                }
            });
        }
    }

    /// Where a bullet met something hard: a chip with a pale rim and a crack or two.
    pub fn hole(&mut self, pieces: &[Piece], at: Vector2, normal: Vector2, seed: u32) {
        let near = |p: &Piece| {
            let local = p.to_local(at - normal * 5.0);
            distance_to(p.local_outline(), local).0 < 0.0
        };
        let Some(piece) = pieces.iter().position(near) else { return };
        let r = |i: u32| hash(seed.wrapping_mul(19).wrapping_add(i));
        let at = at - normal * (5.0 + 5.0 * r(0));
        let size = 4.5 + 3.5 * r(1);
        self.add(pieces, piece, false, |out| {
            let chip = |k: f32| -> Vec<Vector2> {
                (0..7u32)
                    .map(|i| at + dir(i as f32 * TAU / 7.0) * size * k * (0.75 + 0.35 * r(i + 4)))
                    .collect()
            };
            out.push((chip(1.45), rgb(0xcfcabf)));
            out.push((chip(1.0), rgb(INK)));
            for i in 0..2 {
                let d = dir(r(i + 12) * TAU);
                let side = v2(-d.y, d.x) * 1.4;
                out.push((vec![at + side, at + d * size * 2.9, at - side], rgb(INK)));
            }
        });
    }

    /// Adds convex shapes given in arena pixels, clipped to a piece.
    fn add(
        &mut self,
        pieces: &[Piece],
        piece: usize,
        soot: bool,
        shapes: impl Fn(&mut Vec<(Vec<Vector2>, Color)>),
    ) {
        let Some(p) = pieces.get(piece) else { return };
        // Keep the terrain's outline visible.
        let hull = inset(p.local_outline(), 4.0);
        let mut out = vec![];
        shapes(&mut out);
        let mut mesh = Brush::default();
        for (shape, color) in out {
            let local: Vec<_> = shape.iter().map(|&q| p.to_local(q)).collect();
            mesh.poly(&clip(&local, &hull), color);
        }
        if mesh.indices.is_empty() {
            return;
        }
        let mut old = (0..self.stains.len())
            .filter(|&i| self.stains[i].soot && self.stains[i].piece == piece);
        if soot && let (Some(first), true) = (old.next(), old.count() + 1 >= SOOT_PER_PIECE) {
            self.stains.remove(first);
        }
        if self.stains.len() >= CAPACITY {
            self.stains.remove(0);
        }
        self.stains.push(Stain { piece, soot, mesh });
        self.fresh = true;
    }

    /// Those on platforms that never move, if there are others than the last time.
    pub fn still(&mut self, pieces: &[Piece]) -> Option<Brush> {
        if !std::mem::take(&mut self.fresh) {
            return None;
        }
        let mut b = Brush::default();
        self.paint_where(pieces, &mut b, true);
        Some(b)
    }
    /// Those on all others, wherever they are now.
    pub fn paint(&self, pieces: &[Piece], b: &mut Brush) {
        self.paint_where(pieces, b, false);
    }
    fn paint_where(&self, pieces: &[Piece], b: &mut Brush, still: bool) {
        for s in &self.stains {
            if let Some(p) = pieces.get(s.piece).filter(|p| p.still() == still && !p.gone()) {
                b.append(&s.mesh, p.xf);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::terrain::Terrain;
    use tumblefire_core::protocol::{MapDef, StaticDef};

    #[test]
    fn stains_stay_inside_their_piece() {
        let map =
            MapDef { statics: vec![StaticDef::block(1.0, 0.0, 2.0, 1.0)], ..Default::default() };
        let terrain = Terrain::new(&map);
        let mut stains = Stains::default();
        stains.goo(&terrain.pieces, 0, v2(0.0, -30.0), v2(0.0, -1.0), 40.0, Color::RED, 1);
        stains.soot(&terrain.pieces, v2(500.0, 0.0), 40.0);
        assert_eq!(stains.stains.len(), 1);
        let b = stains.still(&terrain.pieces).expect("a new stain");
        assert!(stains.still(&terrain.pieces).is_none());
        assert!(!b.points.is_empty());
        assert!(b.points.iter().all(|p| p.x > 3.0 && p.x < 117.0 && p.y > -27.0 && p.y < 27.0));
    }

    #[test]
    fn soot_does_not_pile_up() {
        let map =
            MapDef { statics: vec![StaticDef::block(0.0, 0.0, 2.0, 1.0)], ..Default::default() };
        let terrain = Terrain::new(&map);
        let mut stains = Stains::default();
        (0..9).for_each(|_| stains.soot(&terrain.pieces, v2(0.0, 0.0), 40.0));
        assert_eq!(stains.stains.len(), SOOT_PER_PIECE);
    }
}
