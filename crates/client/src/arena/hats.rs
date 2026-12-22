//! Everything blobs wear on their heads. Units are blob radii; a hat sits on the origin, a little
//! below the top of the blob, and may be up to about 1.1 tall and 0.95 wide to either side.

use super::brush::*;
use godot::builtin::{Color, Vector2};
use std::f32::consts::{PI, TAU};
use tumblefire_core::protocol::look::HATS;

/// By number. The first nine are from before there were names.
pub const NAMES: [&str; HATS as usize] = [
    "No hat",
    "Party cone",
    "Crown",
    "Top hat",
    "Propeller cap",
    "Horns",
    "Halo",
    "Antennae",
    "Pot plant",
    "Ball cap",
    "Bobble hat",
    "Cowboy hat",
    "Wizard hat",
    "Tricorne",
    "Chef's hat",
    "Viking helmet",
    "Bowler",
    "Headphones",
    "Fried egg",
    "Pancakes",
    "Traffic cone",
    "Rubber duck",
    "Saucepan",
    "Bucket",
    "Mortarboard",
    "Hard hat",
    "Flower crown",
    "Bunny ears",
    "Cat ears",
    "Shark fin",
    "Rain cloud",
    "Fez",
    "Sombrero",
    "Birthday cake",
    "Jester",
    "Paper boat",
];

/// Draws outlined shapes in the space of the thing being decorated.
pub struct Craft<'a> {
    pub b: &'a mut Brush,
    pub xf: Xf,
    /// Pixels per unit.
    pub r: f32,
    pub line: Color,
    /// Seconds, for what moves by itself.
    pub t: f32,
}

/// Width of outlines, in pixels.
const EDGE: f32 = 3.0;

impl Craft<'_> {
    /// Filled, with an outline around it.
    fn part(&mut self, pts: &[Vector2], c: Color) {
        self.soft(pts, 0.0, c);
    }
    /// ... with round corners.
    fn soft(&mut self, pts: &[Vector2], corner: f32, c: Color) {
        let pts = rounded(&self.xf.all(pts), corner * self.r);
        self.b.poly(&inset(&pts, -EDGE), self.line);
        self.b.poly(&pts, c);
    }
    fn fill(&mut self, pts: &[Vector2], c: Color) {
        self.b.poly(&self.xf.all(pts), c);
    }
    /// The part of `pts` that is within `of`.
    fn inside(&mut self, pts: &[Vector2], of: &[Vector2], c: Color) {
        let pts = clip(&self.xf.all(pts), &self.xf.all(of));
        self.b.poly(&pts, c);
    }
    fn ball(&mut self, at: Vector2, r: Vector2, c: Color) {
        let edge = EDGE / self.r;
        self.b.oval(&self.xf, at, r + v2(edge, edge), self.line);
        self.b.oval(&self.xf, at, r, c);
    }
    fn dot(&mut self, at: Vector2, r: Vector2, c: Color) {
        self.b.oval(&self.xf, at, r, c);
    }
    fn rod(&mut self, a: Vector2, z: Vector2, width: f32, c: Color) {
        let (a, z, w) = (self.xf.p(a), self.xf.p(z), width * self.r);
        self.b.line(a, z, w + 2.0 * EDGE, self.line);
        self.b.line(a, z, w, c);
    }
    fn stroke(&mut self, pts: &[Vector2], width: f32, c: Color) {
        self.b.polyline(&self.xf.all(pts), width * self.r, c);
    }
    fn bar(&mut self, at: Vector2, half: Vector2, corner: f32, c: Color) {
        self.soft(&rect_points(at, half), corner, c);
    }
}

/// Upper half of an ellipse, with a flat base through `at`.
fn dome(at: Vector2, r: Vector2) -> Vec<Vector2> {
    (0..=14).map(|i| at + dir(PI + i as f32 * PI / 14.0) * r).collect()
}
fn flip(pts: &[Vector2], s: f32) -> Vec<Vector2> {
    pts.iter().map(|p| v2(p.x * s, p.y)).collect()
}
fn flower(c: &mut Craft, at: Vector2, r: f32, petals: Color, heart: Color) {
    for grow in [EDGE / c.r, 0.0] {
        let color = if grow > 0.0 { c.line } else { petals };
        for i in 0..5 {
            let p = at + dir(i as f32 * TAU / 5.0 - PI / 2.0) * r * 0.62;
            c.dot(p, v2(1.0, 1.0) * (r * 0.52 + grow), color);
        }
    }
    c.dot(at, v2(1.0, 1.0) * r * 0.38, heart);
}

/// `lean`: how far the wind (or haste) bends things. `speed` in pixels per second.
pub fn paint(c: &mut Craft, hat: u8, lean: f32, speed: f32) {
    let (gold, red, blue, cream) = (rgb(0xffcf3f), rgb(0xff5a5a), rgb(0x4fc3ff), rgb(0xfff3dc));
    let (steel, white, sun) = (rgb(0xaab4cc), Color::WHITE, rgb(0xffe27a));
    let t = c.t;
    match hat {
        1 => {
            // party cone
            let cone = [v2(-0.42, 0.1), v2(0.0, -1.0), v2(0.42, 0.1)];
            c.part(&cone, rgb(0xff5fa2));
            for y in [-0.6, -0.2] {
                let stripe =
                    [v2(-1.0, y), v2(1.0, y - 0.16), v2(1.0, y - 0.03), v2(-1.0, y + 0.13)];
                c.inside(&stripe, &cone, sun);
            }
            c.ball(v2(0.0, -1.0), v2(0.12, 0.12), white);
        }
        2 => {
            // crown
            let (w, h) = (0.5, 0.36);
            let edge = EDGE / c.r;
            for grow in [edge, 0.0] {
                let color = if grow > 0.0 { c.line } else { gold };
                c.fill(&rect_points(v2(0.0, 0.0), v2(w + grow, 0.13 + grow)), color);
                for i in -1..=1 {
                    let x = i as f32 * w * 0.68;
                    let tip = v2(x, -h - grow * 1.6);
                    c.fill(&[v2(x - 0.17 - grow, 0.0), tip, v2(x + 0.17 + grow, 0.0)], color);
                }
            }
            for i in -1..=1 {
                let color = if i == 0 { rgb(0xff4f6e) } else { blue };
                c.dot(v2(i as f32 * 0.32, 0.0), v2(0.07, 0.07), color);
            }
        }
        3 => {
            // top hat
            let felt = rgb(0x4a4266);
            c.part(&[v2(-0.36, 0.05), v2(-0.42, -0.82), v2(0.42, -0.82), v2(0.36, 0.05)], felt);
            c.fill(&[v2(-0.36, 0.0), v2(-0.374, -0.2), v2(0.374, -0.2), v2(0.36, 0.0)], red);
            c.bar(v2(0.0, 0.05), v2(0.64, 0.075), 0.07, felt);
        }
        4 => {
            // propeller cap
            let dome = dome(v2(0.0, 0.1), v2(0.52, 0.52));
            c.part(&dome, blue);
            c.inside(&[v2(-0.19, 0.12), v2(0.0, -0.6), v2(0.19, 0.12)], &dome, sun);
            c.rod(v2(0.0, -0.42), v2(0.0, -0.58), 0.05, steel);
            let spin = (t * (10.0 + speed * 0.03)).sin() * 0.52;
            c.rod(v2(-spin, -0.62), v2(spin, -0.62), 0.12, red);
        }
        5 => {
            // horns
            for s in [-1.0, 1.0] {
                let horn = [
                    v2(0.3, 0.14),
                    v2(0.5, -0.12),
                    v2(0.86, -0.45),
                    v2(0.78, 0.02),
                    v2(0.62, 0.24),
                ];
                c.part(&flip(&horn, s), rgb(0xf3e6cf));
                c.stroke(&flip(&[v2(0.5, -0.02), v2(0.68, 0.1)], s), 0.05, rgb(0xcdb891));
            }
        }
        6 => {
            // halo
            let y = -0.42 + 0.04 * (t * 3.0).sin();
            let ring: Vec<_> = (0..24)
                .map(|i| dir(i as f32 * TAU / 24.0))
                .map(|d| c.xf.p(v2(d.x * 0.48, y + d.y * 0.14)))
                .collect();
            c.b.stroke(&ring, 9.0, c.line, true);
            c.b.stroke(&ring, 5.0, rgb(0xffe98a), true);
        }
        7 => {
            // antennae
            for s in [-1.0, 1.0] {
                let bob = 0.05 * (t * 6.0 + s).sin() - lean * 0.3;
                let tip = v2(s * 0.42 + bob, -0.55);
                let root = c.xf.p(v2(s * 0.2, 0.15));
                c.b.line(root, c.xf.p(tip), 5.0, c.line);
                c.ball(tip, v2(0.12, 0.12), rgb(0x8dff7a));
            }
        }
        8 => {
            // pot plant
            let leaf = |s: f32| {
                [v2(0.0, -0.3), v2(s * 0.16, -0.72), v2(s * 0.46, -0.78), v2(s * 0.42, -0.42)]
            };
            c.part(&leaf(-1.0), rgb(0x59c26a));
            c.part(&leaf(1.0), rgb(0x7be36b));
            c.part(
                &[v2(-0.32, -0.3), v2(0.32, -0.3), v2(0.23, 0.14), v2(-0.23, 0.14)],
                rgb(0xd9774a),
            );
            c.bar(v2(0.0, -0.3), v2(0.37, 0.07), 0.04, rgb(0xe98d5c));
        }
        9 => {
            // ball cap, peak to the side
            c.soft(
                &[v2(0.2, -0.02), v2(0.95, 0.04), v2(0.9, 0.16), v2(0.2, 0.16)],
                0.06,
                rgb(0xc93b46),
            );
            let dome = dome(v2(0.0, 0.13), v2(0.56, 0.6));
            c.part(&dome, red);
            c.inside(
                &[v2(-0.2, 0.13), v2(-0.17, -0.8), v2(0.17, -0.8), v2(0.2, 0.13)],
                &dome,
                white,
            );
            c.ball(v2(0.0, -0.47), v2(0.07, 0.05), red);
        }
        10 => {
            // bobble hat
            let wool = rgb(0x3fb8a8);
            let dome = dome(v2(0.0, 0.05), v2(0.56, 0.68));
            c.part(&dome, wool);
            for i in 0..3 {
                let x = i as f32 * 0.36 - 0.5;
                c.inside(
                    &[v2(x, -0.4), v2(x + 0.14, -0.25), v2(x + 0.28, -0.4), v2(x + 0.14, -0.55)],
                    &dome,
                    white,
                );
            }
            c.bar(v2(0.0, 0.08), v2(0.62, 0.12), 0.1, cream);
            c.ball(v2(-lean * 0.3, -0.72), v2(0.19, 0.19), cream);
        }
        11 => {
            // cowboy hat
            let (felt, dark) = (rgb(0xb9764a), rgb(0x7d4a2c));
            c.soft(
                &[v2(-0.4, 0.08), v2(-0.34, -0.6), v2(0.0, -0.46), v2(0.34, -0.6), v2(0.4, 0.08)],
                0.12,
                felt,
            );
            c.fill(&[v2(-0.395, 0.02), v2(-0.38, -0.13), v2(0.38, -0.13), v2(0.395, 0.02)], dark);
            let brim = [
                v2(-0.98, -0.2),
                v2(-0.45, 0.02),
                v2(0.45, 0.02),
                v2(0.98, -0.2),
                v2(0.55, 0.2),
                v2(-0.55, 0.2),
            ];
            c.soft(&brim, 0.1, felt);
            c.b.star(
                c.xf.p(v2(0.0, -0.06)),
                &c.xf.all(&star_points(v2(0.0, -0.06), 0.12, 0.05, 5, 0.0)),
                gold,
                gold,
            );
        }
        12 => {
            // wizard hat, bent at the tip
            let felt = rgb(0x6a57d6);
            let cone =
                [v2(-0.45, 0.08), v2(-0.16, -0.62), v2(0.12, -0.86), v2(0.2, -0.6), v2(0.45, 0.08)];
            c.part(&[v2(-0.1, -0.7), v2(0.46 - lean * 0.2, -1.02), v2(0.2, -0.62)], felt);
            c.part(&cone, felt);
            for (x, y, s) in [(-0.12, -0.2, 0.12), (0.16, -0.42, 0.08), (0.2, -0.08, 0.07)] {
                let at = c.xf.p(v2(x, y));
                c.b.star(at, &c.xf.all(&star_points(v2(x, y), s, s * 0.45, 5, 0.2)), sun, sun);
            }
            c.bar(v2(0.0, 0.1), v2(0.78, 0.08), 0.07, rgb(0x5443b4));
        }
        13 => {
            // tricorne
            let felt = rgb(0x3b3550);
            c.soft(
                &[
                    v2(-0.9, -0.05),
                    v2(-0.42, -0.42),
                    v2(0.0, -0.62),
                    v2(0.42, -0.42),
                    v2(0.9, -0.05),
                    v2(0.45, 0.2),
                    v2(-0.45, 0.2),
                ],
                0.08,
                felt,
            );
            c.stroke(
                &[
                    v2(-0.82, -0.03),
                    v2(-0.42, 0.12),
                    v2(0.0, 0.05),
                    v2(0.42, 0.12),
                    v2(0.82, -0.03),
                ],
                0.06,
                gold,
            );
            c.dot(v2(0.0, -0.25), v2(0.14, 0.13), white);
            c.dot(v2(0.0, -0.13), v2(0.08, 0.07), white);
            for s in [-0.055, 0.055] {
                c.dot(v2(s, -0.25), v2(0.035, 0.04), felt);
            }
        }
        14 => {
            // chef's hat
            for grow in [EDGE / c.r, 0.0] {
                let color = if grow > 0.0 { c.line } else { white };
                for (x, y, r) in [(-0.32, -0.5, 0.26), (0.32, -0.5, 0.26), (0.0, -0.64, 0.32)] {
                    c.dot(v2(x, y), v2(r + grow, r + grow), color);
                }
                c.fill(&rect_points(v2(0.0, -0.18), v2(0.42 + grow, 0.32 + grow)), color);
            }
            for x in [-0.2, 0.0, 0.2] {
                c.stroke(&[v2(x, -0.1), v2(x, -0.4)], 0.035, rgb(0xd6d3e6));
            }
            c.bar(v2(0.0, 0.06), v2(0.45, 0.1), 0.03, rgb(0xeceaf6));
        }
        15 => {
            // Viking helmet
            for s in [-1.0, 1.0] {
                let horn = [
                    v2(0.42, -0.02),
                    v2(0.66, -0.2),
                    v2(0.8, -0.62),
                    v2(0.98, -0.18),
                    v2(0.74, 0.12),
                    v2(0.44, 0.18),
                ];
                c.part(&flip(&horn, s), cream);
            }
            let dome = dome(v2(0.0, 0.1), v2(0.54, 0.58));
            c.part(&dome, steel);
            c.inside(&rect_points(v2(0.0, -0.2), v2(0.08, 0.5)), &dome, rgb(0x7f8aa8));
            c.bar(v2(0.0, 0.1), v2(0.6, 0.09), 0.04, rgb(0x8893b0));
            for x in [-0.4, 0.0, 0.4] {
                c.dot(v2(x, 0.1), v2(0.045, 0.045), cream);
            }
        }
        16 => {
            // bowler
            let felt = rgb(0x57606f);
            let dome = dome(v2(0.0, 0.05), v2(0.45, 0.58));
            c.part(&dome, felt);
            c.inside(&rect_points(v2(0.0, -0.05), v2(0.6, 0.09)), &dome, rgb(0x2c313c));
            c.bar(v2(0.0, 0.08), v2(0.68, 0.075), 0.07, felt);
        }
        17 => {
            // headphones: around the head, down to the ears
            let band: Vec<_> = (0..=16)
                .map(|i| v2(0.0, 0.72) + dir(PI + i as f32 * PI / 16.0) * v2(0.98, 1.02))
                .collect();
            let points = c.xf.all(&band);
            c.b.polyline(&points, 0.13 * c.r + 2.0 * EDGE, c.line);
            c.b.polyline(&points, 0.13 * c.r, rgb(0x55507a));
            for s in [-1.0, 1.0] {
                c.ball(v2(s * 0.99, 0.74), v2(0.16, 0.27), red);
                c.dot(v2(s * 1.02, 0.7), v2(0.06, 0.13), lighter(red, 0.45));
            }
        }
        18 => {
            // fried egg
            let white_of = |grow: f32| -> Vec<Vector2> {
                (0..20)
                    .map(|i| {
                        let a = i as f32 * TAU / 20.0;
                        let k = 1.0 + 0.13 * (a * 3.0 + 0.6).sin() + 0.06 * (a * 5.0).cos();
                        dir(a) * v2(0.66 * k + grow, 0.23 * k + grow) + v2(0.0, 0.06)
                    })
                    .collect()
            };
            let edge = EDGE / c.r;
            let (hub, line) = (c.xf.p(v2(0.0, 0.06)), c.line);
            c.b.star(hub, &c.xf.all(&white_of(edge)), line, line);
            c.b.star(hub, &c.xf.all(&white_of(0.0)), white, white);
            let wobble = 0.02 * (t * 5.0).sin() + lean * 0.05;
            c.dot(v2(0.05 - wobble, -0.06), v2(0.27, 0.2), rgb(0xffb52e));
            c.dot(v2(-0.03 - wobble, -0.13), v2(0.09, 0.05), fade(white, 0.8));
        }
        19 => {
            // pancakes
            for i in 0..4 {
                let y = 0.08 - i as f32 * 0.17;
                let x = [0.0, -0.05, 0.04, -0.02][i] - lean * 0.12 * i as f32;
                c.bar(
                    v2(x, y),
                    v2(0.56, 0.09),
                    0.09,
                    if i % 2 == 0 { rgb(0xe9a653) } else { rgb(0xf3bd6c) },
                );
            }
            let top = v2(-0.02 - lean * 0.36, -0.51);
            c.dot(top + v2(0.0, 0.02), v2(0.42, 0.06), rgb(0xa9552a));
            c.fill(
                &[
                    top + v2(0.2, 0.0),
                    top + v2(0.34, 0.0),
                    top + v2(0.31, 0.3),
                    top + v2(0.24, 0.3),
                ],
                rgb(0xa9552a),
            );
            c.bar(top - v2(0.03, 0.08), v2(0.13, 0.08), 0.02, sun);
        }
        20 => {
            // traffic cone
            let cone = [v2(-0.36, 0.05), v2(-0.09, -0.95), v2(0.09, -0.95), v2(0.36, 0.05)];
            c.soft(&cone, 0.04, rgb(0xff7d2e));
            c.inside(&rect_points(v2(0.0, -0.22), v2(1.0, 0.1)), &cone, white);
            c.inside(&rect_points(v2(0.0, -0.6), v2(1.0, 0.08)), &cone, white);
            c.bar(v2(0.0, 0.08), v2(0.56, 0.08), 0.03, rgb(0xe5631b));
        }
        21 => {
            // rubber duck
            let yellow = rgb(0xffd92e);
            c.part(&[v2(-0.4, -0.22), v2(-0.72, -0.42), v2(-0.5, 0.05)], yellow);
            c.ball(v2(-0.05, -0.08), v2(0.48, 0.26), yellow);
            c.part(&[v2(0.42, -0.6), v2(0.74, -0.52), v2(0.44, -0.42)], rgb(0xff8a2b));
            c.ball(v2(0.24, -0.52), v2(0.25, 0.25), yellow);
            c.dot(v2(-0.05, -0.05), v2(0.48, 0.23), yellow);
            c.dot(v2(-0.14, -0.1), v2(0.2, 0.11), rgb(0xf2bc1c));
            c.dot(v2(0.32, -0.57), v2(0.05, 0.06), rgb(0x241d38));
        }
        22 => {
            // saucepan
            c.rod(v2(0.4, -0.42), v2(1.0, -0.56), 0.1, rgb(0x5a4a44));
            c.soft(&[v2(-0.52, 0.1), v2(-0.48, -0.5), v2(0.48, -0.5), v2(0.52, 0.1)], 0.08, steel);
            c.fill(&rect_points(v2(-0.26, -0.22), v2(0.05, 0.2)), lighter(steel, 0.5));
            c.bar(v2(0.0, 0.1), v2(0.58, 0.05), 0.04, rgb(0x8893b0));
        }
        23 => {
            // bucket
            let tin = rgb(0x7fb6e8);
            c.soft(&[v2(-0.54, 0.14), v2(-0.4, -0.66), v2(0.4, -0.66), v2(0.54, 0.14)], 0.05, tin);
            for y in [-0.42, -0.12] {
                let w = 0.49 + y * 0.17;
                c.stroke(&[v2(-w, y), v2(w, y)], 0.05, darker(tin, 0.25));
            }
            c.bar(v2(0.0, 0.14), v2(0.6, 0.06), 0.05, lighter(tin, 0.3));
            let handle: Vec<_> =
                (0..=8).map(|i| v2(0.0, 0.1) + dir(PI * i as f32 / 8.0) * v2(0.56, 0.32)).collect();
            c.stroke(&handle, 0.05, c.line);
        }
        24 => {
            // mortarboard
            let felt = rgb(0x4a4266);
            c.soft(&[v2(-0.42, -0.2), v2(0.42, -0.2), v2(0.46, 0.12), v2(-0.46, 0.12)], 0.05, felt);
            c.part(
                &[v2(-0.88, -0.32), v2(0.0, -0.56), v2(0.88, -0.32), v2(0.0, -0.08)],
                lighter(felt, 0.12),
            );
            let swing = 0.68 - lean * 0.3 + 0.03 * (t * 3.0).sin();
            c.stroke(&[v2(0.0, -0.33), v2(0.62, -0.28), v2(swing, 0.08)], 0.05, gold);
            c.ball(v2(swing, 0.14), v2(0.07, 0.1), gold);
        }
        25 => {
            // hard hat
            let yellow = rgb(0xffc22e);
            let dome = dome(v2(0.0, 0.08), v2(0.56, 0.6));
            c.part(&dome, yellow);
            c.bar(v2(0.0, -0.3), v2(0.1, 0.32), 0.08, lighter(yellow, 0.25));
            c.bar(v2(0.0, 0.1), v2(0.74, 0.08), 0.08, yellow);
        }
        26 => {
            // flower crown
            let band: Vec<_> = (0..=10)
                .map(|i| v2(-0.7 + i as f32 * 0.14, 0.12 - 0.13 * (i as f32 * PI / 10.0).sin()))
                .collect();
            c.stroke(&band, 0.14, c.line);
            c.stroke(&band, 0.07, rgb(0x59c26a));
            for (x, y, r, color) in [
                (-0.6, 0.08, 0.2, 0xff8fc7),
                (0.6, 0.08, 0.2, 0xff8fc7),
                (-0.32, -0.04, 0.23, 0xffffff),
                (0.32, -0.04, 0.23, 0xb48cff),
                (0.0, -0.09, 0.27, 0xff6b6b),
            ] {
                flower(c, v2(x, y), r, rgb(color), sun);
            }
        }
        27 => {
            // bunny ears; one has given up
            let fur = rgb(0xf7f1fb);
            let flop = -lean * 0.35;
            c.soft(
                &[
                    v2(-0.42, 0.16),
                    v2(-0.5 + flop, -0.7),
                    v2(-0.3 + flop, -1.04),
                    v2(-0.12 + flop, -0.7),
                    v2(-0.1, 0.12),
                ],
                0.14,
                fur,
            );
            c.soft(
                &[
                    v2(-0.33, 0.02),
                    v2(-0.39 + flop, -0.6),
                    v2(-0.3 + flop, -0.84),
                    v2(-0.21 + flop, -0.6),
                    v2(-0.18, 0.0),
                ],
                0.08,
                rgb(0xffa8c5),
            );
            c.soft(
                &[
                    v2(0.72 + flop, -0.62),
                    v2(0.98 + flop, -0.18),
                    v2(0.8 + flop, -0.12),
                    v2(0.55 + flop, -0.4),
                ],
                0.08,
                fur,
            );
            c.soft(
                &[
                    v2(0.1, 0.12),
                    v2(0.16, -0.72),
                    v2(0.5 + flop, -0.86),
                    v2(0.8 + flop, -0.6),
                    v2(0.6 + flop, -0.42),
                    v2(0.42, 0.16),
                ],
                0.12,
                fur,
            );
        }
        28 => {
            // cat ears
            for s in [-1.0, 1.0] {
                c.soft(
                    &flip(&[v2(0.16, 0.1), v2(0.62, -0.56), v2(0.82, 0.36)], s),
                    0.07,
                    rgb(0x4d4560),
                );
                c.fill(&flip(&[v2(0.34, 0.06), v2(0.6, -0.32), v2(0.7, 0.2)], s), rgb(0xff9dba));
            }
        }
        29 => {
            // shark fin
            let grey = rgb(0x7d93b8);
            let fin = [
                v2(-0.44, 0.12),
                v2(-0.2, -0.42),
                v2(0.12, -0.78),
                v2(0.42, -0.92),
                v2(0.3, -0.45),
                v2(0.46, 0.12),
            ];
            c.soft(&fin, 0.05, grey);
            for y in [-0.08, -0.26] {
                c.stroke(&[v2(-0.04, y), v2(0.2, y - 0.04)], 0.05, darker(grey, 0.28));
            }
        }
        30 => {
            // a cloud of one's own
            let y = -0.62 + 0.03 * (t * 1.7).sin();
            for i in 0..4 {
                let fall = (t * 1.5 + i as f32 * 0.29).fract();
                let x = [-0.34, 0.12, -0.1, 0.36][i];
                let at = v2(x, y + 0.2 + fall * 0.5);
                let color = fade(rgb(0x6fc7ff), 1.0 - fall * fall);
                c.stroke(&[at, at + v2(0.0, 0.1)], 0.07, color);
            }
            for (grow, color) in [(EDGE / c.r, c.line), (0.0, rgb(0xc9cfe6))] {
                for (dx, dy, r) in [
                    (-0.36, 0.04, 0.2),
                    (0.38, 0.03, 0.2),
                    (-0.12, -0.12, 0.26),
                    (0.18, -0.08, 0.24),
                    (0.0, 0.08, 0.2),
                ] {
                    c.dot(v2(dx - lean * 0.4, y + dy), v2(r + grow, r + grow), color);
                }
            }
            c.dot(v2(-0.16 - lean * 0.4, y - 0.18), v2(0.13, 0.09), white);
        }
        31 => {
            // fez
            c.soft(
                &[v2(-0.44, 0.12), v2(-0.32, -0.58), v2(0.32, -0.58), v2(0.44, 0.12)],
                0.05,
                rgb(0xd13a4a),
            );
            let end = v2(0.5 - lean * 0.4, -0.12 + 0.03 * (t * 3.0).sin());
            c.stroke(&[v2(0.0, -0.62), v2(0.36, -0.56), end], 0.05, rgb(0x2a2340));
            c.ball(end, v2(0.06, 0.12), gold);
        }
        32 => {
            // sombrero
            let straw = rgb(0xf0c560);
            c.soft(
                &[v2(-0.34, 0.05), v2(-0.2, -0.74), v2(0.2, -0.74), v2(0.34, 0.05)],
                0.14,
                straw,
            );
            c.fill(
                &[v2(-0.33, -0.02), v2(-0.3, -0.2), v2(0.3, -0.2), v2(0.33, -0.02)],
                rgb(0xe2476a),
            );
            c.soft(
                &[
                    v2(-1.08, -0.2),
                    v2(-0.96, 0.08),
                    v2(-0.5, 0.2),
                    v2(0.5, 0.2),
                    v2(0.96, 0.08),
                    v2(1.08, -0.2),
                    v2(0.62, 0.0),
                    v2(-0.62, 0.0),
                ],
                0.06,
                straw,
            );
            for i in -2..=2 {
                let color = [0x35c2ff, 0xff7ac6, 0x5fd068][(i + 2) as usize % 3];
                c.dot(v2(i as f32 * 0.24, 0.1), v2(0.055, 0.055), rgb(color));
            }
        }
        33 => {
            // birthday cake
            c.bar(v2(0.0, 0.0), v2(0.52, 0.16), 0.05, rgb(0xb06a44));
            c.bar(v2(0.0, -0.27), v2(0.38, 0.14), 0.05, rgb(0xff9ecb));
            for i in -2..=2 {
                c.dot(v2(i as f32 * 0.2, -0.14 + (i & 1) as f32 * 0.03), v2(0.1, 0.07), white);
            }
            for i in -1..=1 {
                let x = i as f32 * 0.22;
                c.b.line(c.xf.p(v2(x, -0.42)), c.xf.p(v2(x, -0.64)), 0.08 * c.r, blue);
                let sway = v2(-lean * 0.1 + 0.02 * (t * 11.0 + i as f32 * 2.0).sin(), 0.0);
                let tip = v2(x, -0.76) + sway;
                c.dot(tip, v2(0.06, 0.1), rgb(0xff8a2b));
                c.dot(tip + v2(0.0, 0.03), v2(0.03, 0.055), rgb(0xfff0a0));
            }
        }
        34 => {
            // jester
            for (s, color) in [(-1.0, 0xe2476a), (1.0, 0x4fc3ff)] {
                let sway = -lean * 0.25 + 0.03 * (t * 4.0 + s).sin();
                let tip = v2(s * 0.92 + sway, -0.2);
                c.soft(
                    &[
                        v2(0.0, 0.14),
                        v2(0.0, -0.46),
                        v2(s * 0.5, -0.66),
                        v2(s * 0.8 + sway, -0.5),
                        tip,
                        v2(s * 0.55, -0.24),
                        v2(s * 0.5, 0.14),
                    ],
                    0.06,
                    rgb(color),
                );
                c.ball(tip, v2(0.1, 0.1), gold);
            }
            let top = v2(-lean * 0.3, -0.92);
            c.part(&[v2(-0.26, -0.3), top, v2(0.26, -0.3)], rgb(0x9a5fe0));
            c.ball(top, v2(0.1, 0.1), gold);
            c.bar(v2(0.0, 0.1), v2(0.56, 0.08), 0.04, cream);
        }
        35 => {
            // paper boat
            let paper = rgb(0xf4f7ff);
            c.part(&[v2(-0.36, -0.12), v2(0.0, -0.78), v2(0.36, -0.12)], paper);
            c.fill(&[v2(0.0, -0.72), v2(0.32, -0.12), v2(0.0, -0.12)], rgb(0xcfd8ee));
            c.part(
                &[
                    v2(-0.86, -0.28),
                    v2(-0.4, -0.12),
                    v2(0.4, -0.12),
                    v2(0.86, -0.28),
                    v2(0.46, 0.18),
                    v2(-0.46, 0.18),
                ],
                paper,
            );
            c.fill(
                &[v2(0.02, -0.1), v2(0.4, -0.1), v2(0.8, -0.24), v2(0.44, 0.16), v2(0.02, 0.16)],
                rgb(0xdde4f6),
            );
        }
        _ => {}
    }
}
