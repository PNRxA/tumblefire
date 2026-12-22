//! Goo and soot that stick to terrain, cut off at its edges.

use crate::arena::brush::*;
use crate::arena::terrain::Piece;
use godot::builtin::{Color, Vector2};
use std::f32::consts::TAU;

const CAPACITY: usize = 90;

struct Stain {
    piece: usize,
    /// In the piece's local pixels, so that it moves along.
    mesh: Brush,
}

#[derive(Default)]
pub struct Stains {
    /// Oldest first.
    stains: Vec<Stain>,
}

impl Stains {
    pub fn clear(&mut self) {
        self.stains.clear();
    }

    /// Splat of `radius` pixels on a piece of terrain.
    pub fn goo(
        &mut self,
        pieces: &[Piece],
        piece: usize,
        at: Vector2,
        radius: f32,
        color: Color,
        seed: u32,
    ) {
        // A few soft lobes of uneven length.
        let bulge = |i: u32| hash(seed * 17 + i % 6);
        let lobes = |grow: f32| -> Vec<Vector2> {
            (0..30)
                .map(|i| {
                    let (lobe, t) = (i / 5, (i % 5) as f32 / 5.0);
                    let t = t * t * (3.0 - 2.0 * t);
                    let k = bulge(lobe) * (1.0 - t) + bulge(lobe + 1) * t;
                    let wave = 0.12 * (i as f32 * TAU / 5.0).cos();
                    dir(i as f32 * TAU / 30.0) * (radius * (0.6 + 0.55 * k + wave) + grow)
                })
                .collect()
        };
        let layers = [(lobes(2.5), darker(color, 0.5)), (lobes(0.0), color)];
        self.add(pieces, piece, at, &layers);
    }

    pub fn soot(&mut self, pieces: &[Piece], at: Vector2, radius: f32) {
        let ring = |r: f32| circle_points(v2(0.0, 0.0), r);
        let c = Color::from_rgba(0.03, 0.02, 0.05, 0.22);
        let layers = [(ring(radius), c), (ring(radius * 0.74), c), (ring(radius * 0.45), c)];
        for i in 0..pieces.len() {
            self.add(pieces, i, at, &layers);
        }
    }

    fn add(
        &mut self,
        pieces: &[Piece],
        piece: usize,
        at: Vector2,
        layers: &[(Vec<Vector2>, Color)],
    ) {
        let Some(p) = pieces.get(piece) else { return };
        let center = p.to_local(at);
        // Keep the terrain's outline visible.
        let hull = inset(p.local_outline(), 4.0);
        let mut mesh = Brush::default();
        for (shape, color) in layers {
            for i in 0..shape.len() {
                let tri = [center, center + shape[i], center + shape[(i + 1) % shape.len()]];
                mesh.flat_fan(&clip(&tri, &hull), *color);
            }
        }
        if mesh.indices.is_empty() {
            return;
        }
        if self.stains.len() >= CAPACITY {
            self.stains.remove(0);
        }
        self.stains.push(Stain { piece, mesh });
    }

    pub fn paint(&self, pieces: &[Piece], b: &mut Brush) {
        for s in &self.stains {
            if let Some(p) = pieces.get(s.piece) {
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
        stains.goo(&terrain.pieces, 0, v2(0.0, -30.0), 40.0, Color::RED, 1);
        stains.soot(&terrain.pieces, v2(500.0, 0.0), 40.0);
        assert_eq!(stains.stains.len(), 1);
        let mut b = Brush::default();
        stains.paint(&terrain.pieces, &mut b);
        assert!(!b.points.is_empty());
        assert!(b.points.iter().all(|p| p.x > 3.5 && p.x < 116.5 && p.y > -26.5 && p.y < 26.5));
    }
}
