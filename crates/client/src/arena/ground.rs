//! Platforms that never move. They have the most expensive shader and many triangles, and are the
//! same in every frame, so the game shows a picture of them.

use super::SCREEN;
use super::brush::{Brush, area as signed_area, v2};
use super::layers::Layer;
use crate::style::finish::{Pass, Plate, material};
use godot::builtin::{Rect2, Vector2};
use godot::classes::{Material, Node};
use godot::prelude::*;
use std::collections::BTreeMap;

/// Beyond the edges of the screen, for when the picture shakes.
const MARGIN: f32 = 64.0;
/// The camera may come this much closer before the pixels of the picture would show.
const CLOSEST: f32 = 1.05;
/// Side of the squares that the picture is shown in, pixels of the screen. Those without any
/// ground are left out.
const TILE: f32 = 64.0;

pub struct Ground {
    plate: Plate,
    /// Both have the same contents: one in the world, for unusual cameras, one on the plate.
    live: Layer,
    baked: Layer,
    picture: Layer,
    /// Pixels of the screen per arena pixel.
    fit: f32,
    /// Where there is something to see, in squares from the middle of the screen.
    tiles: Vec<(i32, i32)>,
    /// What the plate covers, from the middle of the screen.
    area: Rect2,
    shows_live: Option<bool>,
}

impl Ground {
    /// Two layers of `world`, only one of which is visible.
    pub fn new(parent: &mut Gd<Node>, live: Layer, picture: Layer, concrete: Gd<Material>) -> Self {
        let plate = Plate::new(parent, true);
        let baked = Layer::new(plate.canvas(), 0).with_material(concrete.clone());
        Self {
            baked,
            live: live.with_material(concrete),
            picture: picture.with_material(material(Pass::Picture).upcast()),
            plate,
            fit: 1.0,
            tiles: vec![],
            area: Rect2::default(),
            shows_live: None,
        }
    }

    /// Replaces the ground. `fit` is the scale of the world when the camera is at rest, and
    /// `letters` adds what is written on it.
    pub fn show(&mut self, mesh: &Brush, fit: f32, letters: impl Fn(&Layer)) {
        for layer in [&self.live, &self.baked] {
            layer.show(mesh);
            letters(layer);
        }
        self.fit = fit;
        self.tiles = tiles(mesh, fit);
        let rest = Transform2D::IDENTITY.scaled(Vector2::ONE * fit).translated(SCREEN * 0.5);
        self.baked.set_transform(rest);
        self.plate.redo();
        self.place();
    }

    /// Prepares for a frame in which the world is `zoom` times as large as at rest, in a window
    /// `window` times as large as the design. `None`: with a camera that is never at rest.
    pub fn focus(&mut self, zoom: Option<f32>, window: f32) {
        let live = zoom.is_none_or(|z| z > CLOSEST);
        if self.shows_live != Some(live) {
            self.shows_live = Some(live);
            self.live.set_visible(live);
            self.picture.set_visible(!live);
        }
        if !live && let Some(area) = self.plate.match_window(SCREEN, MARGIN, window) {
            self.area = Rect2::new(area.position - SCREEN * 0.5, area.size);
            self.place();
        }
    }

    fn place(&self) {
        if self.area.size.x <= 0.0 {
            return;
        }
        let (points, indices) = grid(&self.tiles, self.area);
        let to_uv = |p: Vector2| (p - self.area.position) / self.area.size;
        let uvs: Vec<_> = points.iter().map(|&p| to_uv(p)).collect();
        let points: Vec<_> = points.iter().map(|&p| p / self.fit).collect();
        self.picture.show_texture(&self.plate.texture(), &points, &uvs, &indices);
    }
}

/// The squares that a mesh touches once it is `fit` times as large.
fn tiles(mesh: &Brush, fit: f32) -> Vec<(i32, i32)> {
    let mut found = std::collections::BTreeSet::new();
    let last = |half: f32| ((half + MARGIN) / TILE).ceil() as i32;
    let (right, low) = (last(SCREEN.x * 0.5), last(SCREEN.y * 0.5));
    for t in mesh.indices.as_chunks::<3>().0 {
        // As pixels of the picture are blended with their neighbours, a little larger.
        let mut p = t.map(|i| mesh.points[i as usize] * (fit / TILE));
        if signed_area(&p) < 0.0 {
            p.swap(0, 1);
        }
        let grow = 1.0 / TILE;
        let span = |of: fn(&Vector2) -> f32, most: i32| {
            let lo = p.iter().map(of).fold(f32::MAX, f32::min) - grow;
            let hi = p.iter().map(of).fold(f32::MIN, f32::max) + grow;
            (lo.floor() as i32).max(-most)..(hi.floor() as i32 + 1).min(most)
        };
        for y in span(|p| p.y, low) {
            for x in span(|p| p.x, right) {
                // Nothing if all of the square is beyond one of the sides.
                let beyond = (0..3).any(|i| {
                    let (a, e) = (p[i], p[(i + 1) % 3] - p[i]);
                    let out = v2(e.y, -e.x);
                    let near = v2(
                        x as f32 + (out.x < 0.0) as i32 as f32,
                        y as f32 + (out.y < 0.0) as i32 as f32,
                    );
                    (near - a).dot(out) > grow * out.length()
                });
                if !beyond {
                    found.insert((x, y));
                }
            }
        }
    }
    found.into_iter().collect()
}

/// A mesh of these squares, no further than `area`. Neighbours share their corners, so that there
/// are no gaps when it is turned.
fn grid(tiles: &[(i32, i32)], area: Rect2) -> (Vec<Vector2>, Vec<i32>) {
    let (mut points, mut indices) = (vec![], vec![]);
    let mut known = BTreeMap::new();
    let end = area.end();
    for &(x, y) in tiles {
        let corner = [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(i, j)| {
            *known.entry((x + i, y + j)).or_insert_with(|| {
                let p = v2((x + i) as f32, (y + j) as f32) * TILE;
                points
                    .push(v2(p.x.clamp(area.position.x, end.x), p.y.clamp(area.position.y, end.y)));
                points.len() as i32 - 1
            })
        });
        let [a, b, c, d] = corner;
        indices.extend([a, b, c, a, c, d]);
    }
    (points, indices)
}

#[cfg(test)]
mod tests {
    use super::super::brush::{dir, distance_to, rect_points};
    use super::*;

    #[test]
    fn tiles_cover_the_ground_and_little_else() {
        let mut b = Brush::default();
        b.poly(&rect_points(v2(10.0, 400.0), v2(900.0, 40.0)), Color::WHITE);
        // Across the screen.
        let (along, side) = (dir(0.5), dir(0.5 + std::f32::consts::FRAC_PI_2));
        let ramp = [
            along * -500.0 - side * 20.0,
            along * 500.0 - side * 20.0,
            along * 500.0 + side * 20.0,
            along * -500.0 + side * 20.0,
        ];
        b.poly(&ramp, Color::WHITE);
        // Out of sight.
        b.poly(&rect_points(v2(9000.0, 0.0), v2(50.0, 50.0)), Color::WHITE);
        for fit in [0.7, 1.0] {
            let found = tiles(&b, fit);
            let covered = |p: Vector2| {
                let q = p * fit / TILE;
                found.contains(&(q.x.floor() as i32, q.y.floor() as i32))
            };
            for i in 0..200 {
                for j in 0..100 {
                    let p = v2(i as f32 * 9.0 - 900.0, j as f32 * 9.0 - 450.0);
                    let slab = rect_points(v2(10.0, 400.0), v2(900.0, 40.0));
                    if distance_to(&slab, p).0 < 1.0 || distance_to(&ramp, p).0 < 1.0 {
                        assert!(covered(p), "{p} at {fit}");
                    }
                }
            }
            let all = (1920.0 * 1080.0) / (TILE * TILE);
            assert!((found.len() as f32) < all * 0.35, "{} of {all}", found.len());
        }
    }

    #[test]
    fn squares_share_their_corners() {
        let area = Rect2::new(v2(-1000.0, -600.0), v2(2000.0, 1200.0));
        let (points, indices) = grid(&[(0, 0), (1, 0), (15, 9)], area);
        assert_eq!((points.len(), indices.len()), (10, 18));
        assert!(points.iter().all(|p| p.x <= 1000.0 && p.y <= 600.0));
    }
}
