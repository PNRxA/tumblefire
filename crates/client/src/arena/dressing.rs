//! What makes a wall a place: things that hang, grow or leak on it, big letters on the posters,
//! and what drifts through the air.
//!
//! Everything here is behind the arena. It stays dull and near the edges of the picture, so that
//! it can never be taken for something to stand on, to pick up or to run from.

use super::brush::*;
use super::layers::Layer;
use crate::style::colors::{self, INK, PAPER};
use crate::style::fonts::{Fonts, Type, measure};
use crate::style::ink::{corners, doodle, gnawed, scrawl};
use crate::style::paper;
use crate::style::surfaces;
use godot::builtin::{Color, Rect2, Vector2};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use tumblefire_core::protocol::Theme;

// ---------------------------------------------------------------- lettering of the posters

/// Big words that belong to the picture on the wall. They go through the printing shader, which
/// only knows how bright something is.
pub struct Headline {
    pub words: &'static str,
    /// Middle, in pixels from the middle of the screen.
    pub at: (f32, f32),
    pub size: f32,
    pub tilt: f32,
}

const fn head(words: &'static str, x: f32, y: f32, size: f32, tilt: f32) -> Headline {
    Headline { words, at: (x, y), size, tilt }
}

/// `which` chooses between maps of the same theme.
pub fn headlines(theme: Theme, which: usize) -> &'static [Headline] {
    let sets: &[&'static [Headline]] = match theme {
        Theme::Dusk => &[
            const {
                &[
                    head("WISH YOU", -330.0, -210.0, 150.0, -0.05),
                    head("WERE HERE", -290.0, -70.0, 150.0, -0.05),
                    head("INSTEAD OF US", -270.0, 22.0, 46.0, -0.05),
                ]
            },
            const {
                &[
                    head("GONE", 330.0, -190.0, 190.0, 0.04),
                    head("DRIFTING", 320.0, -45.0, 130.0, 0.04),
                    head("back never", 320.0, 40.0, 46.0, 0.04),
                ]
            },
        ],
        Theme::Foundry => &[
            const {
                &[
                    head("SAFETY", -20.0, -190.0, 200.0, 0.0),
                    head("THIRD", -20.0, -20.0, 200.0, 0.0),
                    head("AFTER LUNCH AND PROFIT", -20.0, 92.0, 46.0, 0.0),
                ]
            },
            const {
                &[
                    head("DAYS SINCE", 0.0, -230.0, 96.0, 0.0),
                    head("LAST ACCIDENT", 0.0, -140.0, 96.0, 0.0),
                    head("0", 0.0, 60.0, 260.0, 0.0),
                ]
            },
            const {
                &[
                    head("LOOK UP", 60.0, -200.0, 170.0, 0.0),
                    head("NO, NOT NOW", 60.0, -70.0, 88.0, 0.0),
                ]
            },
        ],
        Theme::Glacier => &[const {
            &[
                head("KEEP", -300.0, -190.0, 170.0, -0.03),
                head("FROZEN", -300.0, -40.0, 170.0, -0.03),
                head("DO NOT LICK THE WALLS", -300.0, 56.0, 46.0, -0.03),
            ]
        }],
        Theme::Meadow => &[
            const {
                &[
                    head("FRESH", -330.0, -200.0, 170.0, -0.04),
                    head("AIR", -330.0, -50.0, 170.0, -0.04),
                    head("NOW WITH LEAD", -330.0, 46.0, 46.0, -0.04),
                ]
            },
            const {
                &[
                    head("MORE", -360.0, -190.0, 170.0, -0.04),
                    head("BUTTER", -330.0, -40.0, 170.0, -0.04),
                    head("FEWER QUESTIONS", -320.0, 58.0, 46.0, -0.04),
                ]
            },
        ],
        Theme::Neon => &[
            const {
                &[
                    head("DANCE", 0.0, -210.0, 200.0, -0.06),
                    head("OR ELSE", 0.0, -50.0, 150.0, -0.06),
                    head("doors never close", 0.0, 44.0, 46.0, -0.06),
                ]
            },
            const {
                &[
                    head("ALL NIGHT", 0.0, -220.0, 160.0, 0.05),
                    head("ALL DAY", 0.0, -80.0, 160.0, 0.05),
                    head("SEND HELP", 0.0, 20.0, 56.0, 0.05),
                ]
            },
        ],
        Theme::Desert => &[const {
            &[
                head("MOTEL", 300.0, -200.0, 190.0, 0.0),
                head("NO VACANCY", 300.0, -70.0, 84.0, 0.0),
                head("NO WATER EITHER", 300.0, 6.0, 50.0, 0.0),
            ]
        }],
        Theme::Lagoon => &[
            const {
                &[
                    head("SINK", -430.0, -200.0, 170.0, -0.04),
                    head("OR SWIM", -380.0, -60.0, 140.0, -0.04),
                    head("CRUISES. ONE WAY.", -380.0, 30.0, 46.0, -0.04),
                ]
            },
            const {
                &[
                    head("SEE", -430.0, -200.0, 170.0, 0.03),
                    head("THE SEA", -380.0, -60.0, 140.0, 0.03),
                    head("FROM BELOW", -380.0, 30.0, 50.0, 0.03),
                ]
            },
        ],
        Theme::Orbit => &[
            const {
                &[
                    head("SPACE", -360.0, -200.0, 170.0, 0.06),
                    head("NEEDS YOU", -340.0, -60.0, 120.0, 0.06),
                    head("TO LEAVE", -340.0, 30.0, 60.0, 0.06),
                ]
            },
            const {
                &[
                    head("UP IS", -380.0, -200.0, 150.0, -0.05),
                    head("A LIE", -360.0, -60.0, 170.0, -0.05),
                    head("ASK ANY PLANET", -350.0, 40.0, 46.0, -0.05),
                ]
            },
        ],
        Theme::Cloudtop => &[const {
            &[
                head("FLY", 80.0, -220.0, 200.0, -0.07),
                head("ANYWAY", 110.0, -60.0, 160.0, -0.07),
                head("MOST OF THE WINGS INCLUDED", 110.0, 40.0, 44.0, -0.07),
            ]
        }],
        Theme::Carnival => &[const {
            &[
                head("ONE NIGHT", -330.0, -200.0, 120.0, -0.04),
                head("ONLY", -330.0, -70.0, 170.0, -0.04),
                head("SAFETY NET EXTRA", -320.0, 24.0, 48.0, -0.04),
            ]
        }],
        Theme::Candy => &[
            const {
                &[
                    head("TEETH ARE", -300.0, -200.0, 120.0, 0.03),
                    head("TEMPORARY", -290.0, -80.0, 130.0, 0.03),
                    head("SUGAR IS FOREVER", -290.0, 8.0, 50.0, 0.03),
                ]
            },
            const {
                &[
                    head("LET THEM", -300.0, -200.0, 120.0, -0.03),
                    head("EAT LEAD", -290.0, -80.0, 140.0, -0.03),
                    head("CAKE IS EXTRA", -290.0, 8.0, 50.0, -0.03),
                ]
            },
        ],
        Theme::Fungus => &[const {
            &[
                head("FIG. 7", -330.0, -170.0, 150.0, 0.0),
                head("PROBABLY FINE", -330.0, -60.0, 70.0, 0.0),
                head("FIG. 8", 380.0, 20.0, 100.0, 0.0),
                head("NOT FINE", 380.0, 96.0, 52.0, 0.0),
            ]
        }],
        Theme::Playroom => &[
            const {
                &[
                    head("SOME ASSEMBLY", -60.0, 40.0, 110.0, 0.0),
                    head("REQUIRED", -60.0, 150.0, 130.0, 0.0),
                    head("AGES 3 TO 300", -60.0, 232.0, 46.0, 0.0),
                ]
            },
            const {
                &[
                    head("BATTERIES", -60.0, 40.0, 130.0, 0.0),
                    head("NOT INCLUDED", -60.0, 150.0, 110.0, 0.0),
                    head("NEITHER ARE YOU", -60.0, 232.0, 46.0, 0.0),
                ]
            },
        ],
    };
    sets[which % sets.len()]
}

/// Puts them on a sheet that is still to be printed. `tone` is what the shader makes a slightly
/// darker paper of.
pub fn print_headlines(layer: &Layer, theme: Theme, which: usize, fonts: &Fonts, tone: Color) {
    for h in headlines(theme, which) {
        let big = h.size >= 60.0;
        let font = fonts.get(if big { Type::Title } else { Type::Stencil });
        // The widest words still have to fit between the torn edges.
        let size = h.size * (1100.0 / measure(font, h.words, h.size)).min(1.0);
        layer.letters(font, h.words, v2(h.at.0, h.at.1), h.tilt, size, tone);
    }
}

// ---------------------------------------------------------------- bills and tags

/// Small bills that somebody pasted over the poster: what they say, and a doodle.
fn bills(theme: Theme) -> [(&'static str, &'static str, f32); 2] {
    match theme {
        Theme::Dusk => [("LOST", "GRAVITY", 2.0), ("WANTED", "A PLAN", 5.0)],
        Theme::Foundry => [("HIRING", "AGAIN", 5.0), ("FOUND", "ONE GLOVE", 0.0)],
        Theme::Glacier => [("MISSING", "MY TOES", 0.0), ("FOR SALE", "ICE, USED", 4.0)],
        Theme::Meadow => [("LOST", "COW, LARGE", 2.0), ("QUIET", "PLEASE", 1.0)],
        Theme::Neon => [("DJ", "WANTED", 4.0), ("LOST", "MY COAT", 2.0)],
        Theme::Desert => [("WATER", "NEXT WEEK", 1.0), ("REWARD", "NONE", 5.0)],
        Theme::Lagoon => [("BOAT", "HALF OFF", 1.0), ("LOST", "ANCHOR", 0.0)],
        Theme::Orbit => [("LOST", "SOCK, EVA", 2.0), ("RIDE", "TO EARTH?", 1.0)],
        Theme::Cloudtop => [("LOST", "ALTITUDE", 1.0), ("BIRDS", "KEEP LEFT", 0.0)],
        Theme::Carnival => [("CLOWN", "RETIRED", 5.0), ("WIN", "A PRIZE*", 3.0)],
        Theme::Candy => [("DENTIST", "CALL NOW", 5.0), ("FREE", "WRAPPERS", 2.0)],
        Theme::Fungus => [("SOUP", "TODAY", 5.0), ("MOULD", "IS ART", 3.0)],
        Theme::Playroom => [("LOST", "BLOCK, RED", 0.0), ("NAP", "CANCELLED", 4.0)],
    }
}

/// Two words per theme for the wall itself.
pub fn tags(theme: Theme) -> [&'static str; 2] {
    match theme {
        Theme::Dusk => ["wobble", "still falling"],
        Theme::Foundry => ["clock off", "splat"],
        Theme::Glacier => ["brrr", "no grip"],
        Theme::Meadow => ["roll", "touch grass"],
        Theme::Neon => ["louder", "wobble"],
        Theme::Desert => ["mirage", "thirsty"],
        Theme::Lagoon => ["glub", "low tide"],
        Theme::Orbit => ["which way", "no up"],
        Theme::Cloudtop => ["don't look", "whoops"],
        Theme::Carnival => ["ha ha", "ouch"],
        Theme::Candy => ["sticky", "one more"],
        Theme::Fungus => ["spore", "it grows"],
        Theme::Playroom => ["not me", "he did it"],
    }
}

/// Paints the wall, then writes on it. Replaces what was on `layer`.
pub fn wall(layer: &Layer, theme: Theme, fonts: &Fonts) {
    let mut b = Brush::default();
    furniture(&mut b, theme);
    let seed = theme as u32 * 71 + 5;
    let sheets: Vec<_> = bills(theme)
        .into_iter()
        .enumerate()
        .map(|(i, bill)| {
            let side = if i == 0 { -1.0 } else { 1.0 };
            let at = v2(
                side * (735.0 + 70.0 * hash(seed + i as u32)),
                90.0 + 130.0 * hash(seed + 7 + i as u32),
            );
            (at, side * (0.03 + 0.08 * hash(seed + 3 + i as u32)), bill)
        })
        .collect();
    for (i, (at, tilt, bill)) in sheets.iter().enumerate() {
        flyer(&mut b, *at, *tilt, bill.2, theme, seed + i as u32);
    }
    layer.show(&b);
    let ink = fade(rgb(INK), 0.72);
    for (at, tilt, (over, under, _)) in &sheets {
        let xf = Xf::new(*at, *tilt);
        let font = fonts.get(Type::Stencil);
        for (words, y, most) in [(over, -57.0, 34.0), (under, 45.0, 25.0)] {
            let size = most * (112.0 / measure(font, words, most)).min(1.0);
            layer.letters(font, words, xf.p(v2(0.0, y)), *tilt, size, ink);
        }
    }
    for (i, (tag, x)) in tags(theme).into_iter().zip([-520.0, 420.0]).enumerate() {
        let at = v2(x + 120.0 * hash(seed + i as u32), 260.0 + 50.0 * hash(seed + 3));
        let tilt = -0.14 + 0.1 * i as f32;
        let font = fonts.get(Type::Wall);
        let size = 140.0 * (460.0 / measure(font, tag, 140.0)).min(1.0);
        layer.letters(font, tag, at, tilt, size, fade(rgb(INK), 0.3));
    }
}

/// Cheap paper, its strips to tear off half gone, held by tape.
fn flyer(b: &mut Brush, at: Vector2, tilt: f32, which: f32, theme: Theme, seed: u32) {
    let site = colors::site(theme);
    let stock = mix(rgb(PAPER), rgb(site.paper), 0.45);
    let mut sheet = Brush::default();
    let r = Rect2::new(v2(-64.0, -84.0), v2(128.0, 150.0));
    paper::shadow(&mut sheet, r, 7.0, seed);
    let strips = Rect2::new(v2(-64.0, -84.0), v2(128.0, 186.0));
    paper::tear_offs(&mut sheet, strips, 66.0, stock, seed, |_| 0.0);
    paper::scrap(&mut sheet, r, 5.0, seed, stock);
    doodle(&mut sheet, v2(0.0, 2.0), 23.0, which, fade(rgb(INK), 0.65), seed);
    let tape = fade(rgb(colors::TAPE), 0.45);
    paper::tape_strip(&mut sheet, v2(0.0, -84.0), 58.0, 0.08, tape);
    b.append(&sheet, Xf::new(at, tilt));
}

// ---------------------------------------------------------------- furniture

/// Tones for things on the wall of a theme: they belong to its paper and its ink.
struct Tones {
    line: Color,
    light: Color,
    body: Color,
    dark: Color,
    /// A hint of the spray colour, for things that have some.
    hue: Color,
}

fn tones(theme: Theme) -> Tones {
    let site = colors::site(theme);
    let (paper, ink) = (rgb(site.paper), rgb(site.ink));
    Tones {
        line: mix(ink, rgb(INK), 0.6),
        light: lighter(mix(paper, rgb(site.wall), 0.3), 0.14),
        body: mix(paper, ink, 0.32),
        dark: mix(paper, ink, 0.62),
        hue: mix(paper, rgb(site.spray), 0.2),
    }
}

fn boxed(
    b: &mut Brush,
    at: Vector2,
    half: Vector2,
    tilt: f32,
    seed: u32,
    line: Color,
    fill: Color,
) {
    let pts = Xf::new(at, tilt).all(&rect_points(v2(0.0, 0.0), half + v2(4.0, 4.0)));
    b.rough(&pts, 2.5, seed, line);
    b.poly(&Xf::new(at, tilt).all(&rect_points(v2(0.0, 0.0), half)), fill);
}

/// A pipe along the wall with flanges, lit on one side.
fn pipe(b: &mut Brush, path: &[Vector2], width: f32, t: &Tones) {
    b.stroke(path, width + 8.0, t.line, false);
    b.stroke(path, width, t.body, false);
    let lit: Vec<_> = path.iter().map(|&p| p + v2(-width * 0.22, -width * 0.22)).collect();
    b.stroke(&lit, width * 0.24, fade(t.light, 0.8), false);
    for pair in path.windows(2) {
        let (a, z) = (pair[0], pair[1]);
        let u = (z - a).normalized_or_zero();
        let n = ((z - a).length() / 260.0).ceil() as i32;
        for i in 0..n {
            let at = a + (z - a) * ((i as f32 + 0.5) / n as f32);
            let turn = u.y.atan2(u.x);
            boxed(b, at, v2(9.0, width * 0.72), turn, i as u32, t.line, t.body);
            for s in [-0.45, 0.45] {
                b.circle(at + v2(-u.y, u.x) * width * s, 3.0, t.line);
            }
        }
    }
}

/// A leaf, a frond, a petal: pointed at both ends.
fn leaf(b: &mut Brush, foot: Vector2, a: f32, len: f32, wide: f32, color: Color) {
    let xf = Xf::new(foot, a);
    let pts = [v2(0.0, 0.0), v2(0.4, -wide), v2(1.0, 0.0), v2(0.4, wide)];
    b.poly(&pts.map(|p| xf.p(p * len)), color);
}

/// A cable that sags between two hooks.
fn sagging(a: Vector2, z: Vector2, sag: f32, n: usize) -> Vec<Vector2> {
    (0..=n)
        .map(|i| {
            let k = i as f32 / n as f32;
            a.lerp(z, k) + v2(0.0, sag * 4.0 * k * (1.0 - k))
        })
        .collect()
}

fn furniture(b: &mut Brush, theme: Theme) {
    let t = &tones(theme);
    match theme {
        Theme::Dusk => {
            // Telephone wires, with the shoes that end up on all of them.
            for (y, sag) in [(-448.0, 70.0), (-420.0, 92.0)] {
                b.polyline(&sagging(v2(-1040.0, y), v2(420.0, y - 60.0), sag, 24), 4.0, t.dark);
                b.polyline(
                    &sagging(v2(420.0, y - 60.0), v2(1040.0, y), sag * 0.5, 14),
                    4.0,
                    t.dark,
                );
            }
            let hook = v2(-610.0, -372.0);
            for (dx, len, turn) in [(-13.0, 62.0, 0.25), (12.0, 84.0, -0.2)] {
                let foot = hook + v2(dx, len);
                b.line(hook, foot, 3.0, t.dark);
                let xf = Xf::new(foot, turn);
                let shoe = [
                    v2(-12.0, -8.0),
                    v2(2.0, -8.0),
                    v2(8.0, 5.0),
                    v2(30.0, 9.0),
                    v2(32.0, 20.0),
                    v2(-13.0, 20.0),
                ];
                b.star(xf.p(v2(4.0, 12.0)), &xf.all(&shoe), t.dark, t.dark);
                b.line(xf.p(v2(-12.0, 21.0)), xf.p(v2(31.0, 21.0)), 5.0, t.light);
            }
            pipe(b, &[v2(905.0, -560.0), v2(905.0, 220.0), v2(880.0, 560.0)], 26.0, t);
        }
        Theme::Foundry => {
            pipe(b, &[v2(-915.0, -560.0), v2(-915.0, 560.0)], 40.0, t);
            pipe(b, &[v2(-840.0, 560.0), v2(-840.0, 250.0), v2(-915.0, 250.0)], 22.0, t);
            pipe(b, &[v2(925.0, -560.0), v2(925.0, 40.0), v2(1030.0, 40.0)], 34.0, t);
            // A valve nobody dares to turn.
            let hub = v2(-840.0, 330.0);
            b.ring(hub, 36.0, 15.0, t.line);
            b.ring(hub, 36.0, 8.0, t.hue);
            for i in 0..4 {
                let d = dir(i as f32 * FRAC_PI_2 + 0.4);
                b.line(hub, hub + d * 34.0, 8.0, t.line);
            }
            b.circle(hub, 9.0, t.hue);
            for (x, y, long) in [(-915.0, -190.0, 90.0), (925.0, -120.0, 120.0)] {
                for k in 0..4 {
                    let from = v2(x - 16.0 + 10.0 * k as f32, y);
                    let long = long * (0.4 + 0.6 * hash(k + x as u32));
                    b.taper(from, from + v2(0.0, long), 6.0, 2.0, fade(rgb(colors::RUST), 0.4));
                }
            }
        }
        Theme::Glacier => {
            pipe(b, &[v2(-1040.0, -330.0), v2(-880.0, -330.0), v2(-880.0, 560.0)], 34.0, t);
            pipe(b, &[v2(1040.0, -250.0), v2(890.0, -250.0), v2(890.0, 560.0)], 24.0, t);
            // Icicles on whatever they can hold on to, and frost in the corners.
            let frost = mix(t.light, rgb(0xe8f4f8), 0.45);
            for i in 0..34 {
                let x = -1030.0 + i as f32 * 62.0 + 26.0 * hash(i);
                let near = (x.abs() / 960.0).powi(2);
                let len = 40.0 + (70.0 + 120.0 * near) * hash(i + 50);
                let top = v2(x, -556.0);
                b.taper(top, top + v2(0.0, len + 26.0), 34.0, 1.5, t.dark);
                b.taper(top, top + v2(-1.0, len + 16.0), 24.0, 1.0, fade(frost, 0.85));
            }
            for (x, y) in [(-880.0, -312.0), (890.0, -236.0)] {
                for k in 0..5 {
                    let from = v2(x - 24.0 + 12.0 * k as f32, y);
                    let len = 20.0 + 44.0 * hash(k + 9);
                    b.taper(from, from + v2(0.0, len), 11.0, 1.0, frost);
                }
            }
            for s in [-1.0, 1.0] {
                for i in 0..9 {
                    let a = FRAC_PI_2 * (i as f32 + 0.5) / 9.0;
                    let foot = v2(s * 1000.0, 580.0);
                    let d = v2(-s * a.cos(), -a.sin());
                    let len = 180.0 + 130.0 * hash(i + 77);
                    b.taper(foot, foot + d * len, 26.0, 1.0, fade(frost, 0.4));
                    for k in 1..5 {
                        let at = foot + d * (len * k as f32 / 5.5);
                        for side in [-0.7, 0.7] {
                            let e = dir(d.y.atan2(d.x) + side) * (len * 0.13);
                            b.taper(at, at + e, 7.0, 1.0, fade(frost, 0.4));
                        }
                    }
                }
            }
        }
        Theme::Meadow => {
            // Ivy takes the wall back from both sides.
            for (k, (x, s)) in [(-985.0, 1.0), (985.0, -1.0)].into_iter().enumerate() {
                for v in 0..4u32 {
                    let seed = v * 31 + k as u32 * 7;
                    let vine: Vec<_> = (0..12)
                        .map(|i| {
                            let u = i as f32 / 11.0;
                            let reach = 60.0 + 180.0 * hash(seed) * u;
                            let way = (u * 7.0 + seed as f32).sin() * 24.0;
                            v2(
                                x + s * (reach * u + way),
                                -560.0 + (420.0 + 460.0 * hash(seed + 1)) * u,
                            )
                        })
                        .collect();
                    b.polyline(&vine, 6.0, t.line);
                    for (i, w) in vine.windows(2).enumerate() {
                        for j in 0..3 {
                            let q = w[0].lerp(w[1], j as f32 / 3.0);
                            let r = hash(seed + i as u32 * 5 + j);
                            let a = if (i as u32 + j).is_multiple_of(2) { 0.5 } else { 2.6 } + r;
                            leaf(b, q, a, 32.0 + 16.0 * r, 0.42, t.line);
                            let c = mix(t.dark, t.hue, 0.25 + 0.6 * r);
                            leaf(b, q + dir(a) * 4.0, a, 24.0 + 14.0 * r, 0.34, c);
                        }
                    }
                }
            }
        }
        Theme::Neon => {
            // Stacks of speakers, and a sign that gave up.
            for (x, s) in [(-900.0, 0), (900.0, 3)] {
                for i in 0..4 {
                    let at = v2(x + 14.0 * (hash(i + s) - 0.5), 470.0 - 190.0 * i as f32);
                    let tilt = 0.05 * (hash(i + s + 9) - 0.5);
                    boxed(b, at, v2(76.0, 88.0), tilt, i + s, t.line, mix(t.dark, t.line, 0.35));
                    for (y, r) in [(34.0, 46.0), (-50.0, 24.0)] {
                        b.circle(at + v2(0.0, y), r, t.line);
                        b.ring(at + v2(0.0, y), r * 0.8, 6.0, t.body);
                        b.circle(at + v2(0.0, y), r * 0.36, t.body);
                    }
                }
            }
            let tube = [v2(560.0, -330.0), v2(730.0, -330.0), v2(730.0, -376.0), v2(812.0, -300.0)];
            let back = [v2(812.0, -300.0), v2(730.0, -224.0), v2(730.0, -270.0), v2(560.0, -270.0)];
            for path in [&tube, &back] {
                b.polyline(path, 15.0, t.line);
                b.polyline(path, 7.0, t.hue);
            }
            b.polyline(&sagging(v2(560.0, -300.0), v2(824.0, -90.0), 60.0, 12), 4.0, t.line);
        }
        Theme::Desert => {
            // Boards over a window, and sand that comes in from everywhere.
            for (x, s) in [(-885.0, 0u32), (890.0, 9)] {
                boxed(b, v2(x, -150.0), v2(88.0, 120.0), 0.0, s, t.line, mix(t.line, t.dark, 0.3));
                for i in 0..4 {
                    let y = -240.0 + 58.0 * i as f32;
                    let tilt = 0.16 * (hash(s + i) - 0.5);
                    boxed(b, v2(x, y), v2(110.0, 19.0), tilt, s + i, t.line, t.body);
                    for e in [-94.0, 94.0] {
                        b.circle(v2(x + e, y + e * tilt), 4.0, t.line);
                    }
                }
            }
            for (k, c) in [(0.0, t.dark), (1.0, t.body), (2.0, t.light)] {
                let dune: Vec<_> = (0..=30)
                    .map(|i| {
                        let x = -1040.0 + i as f32 * 69.4;
                        let edge = (x / 960.0).powi(2);
                        let y = 520.0 - 150.0 * edge * edge
                            + 22.0 * k
                            + (x * 0.012 + k * 2.0).sin() * 12.0;
                        v2(x, y)
                    })
                    .collect();
                for w in dune.windows(2) {
                    b.poly(&[w[0], w[1], v2(w[1].x, 640.0), v2(w[0].x, 640.0)], c);
                }
            }
        }
        Theme::Lagoon => {
            // How high the water has been, and what it left.
            let line = |x: f32| 250.0 + 16.0 * (x * 0.011).sin() + 7.0 * (x * 0.037).sin();
            for i in 0..52 {
                let (x, z) = (-1040.0 + 40.0 * i as f32, -1000.0 + 40.0 * i as f32);
                let wet = fade(t.dark, 0.34);
                b.gradient_quad(
                    [v2(x, line(x)), v2(z, line(z)), v2(z, 640.0), v2(x, 640.0)],
                    [wet, wet, fade(t.dark, 0.7), fade(t.dark, 0.7)],
                );
                b.line(v2(x, line(x)), v2(z, line(z)), 3.0, fade(t.light, 0.5));
            }
            for i in 0..46 {
                let side = if i % 2 == 0 { -1.0 } else { 1.0 };
                let at = v2(side * (700.0 + 260.0 * hash(i)), 275.0 + 210.0 * hash(i + 60));
                let r = 7.0 + 11.0 * hash(i + 90);
                b.circle(at, r + 3.0, t.line);
                b.circle(at, r, t.light);
                b.circle(at, r * 0.4, t.line);
            }
            // A net on a nail.
            let hang = |u: f32, v: f32| {
                let x = 700.0 + 300.0 * u;
                v2(x, -560.0 + v * (180.0 + 170.0 * u) + 40.0 * (u * PI).sin())
            };
            for i in 0..=8 {
                let k = i as f32 / 8.0;
                let down: Vec<_> = (0..=6).map(|j| hang(k, j as f32 / 6.0)).collect();
                let along: Vec<_> = (0..=8).map(|j| hang(j as f32 / 8.0, k)).collect();
                b.polyline(&down, 4.0, t.dark);
                b.polyline(&along, 4.0, t.dark);
            }
            for u in [0.1, 0.45, 0.8] {
                b.circle(hang(u, 1.0), 17.0, t.line);
                b.circle(hang(u, 1.0), 13.0, t.hue);
            }
        }
        Theme::Orbit => {
            // Plates that hold the air in, for now.
            for (x, w) in [(-900.0, 120.0), (905.0, 116.0)] {
                for i in 0..4 {
                    let at = v2(x, -420.0 + 285.0 * i as f32);
                    let c = mix(t.body, t.dark, hash(i + w as u32));
                    boxed(b, at, v2(w * 0.86, 134.0), 0.0, i, t.line, c);
                    for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                        let q = at + v2(sx * (w * 0.86 - 16.0), sy * 118.0);
                        b.circle(q, 7.0, t.line);
                        b.circle(q - v2(1.0, 1.0), 4.0, t.light);
                    }
                    if i % 2 == 1 {
                        for k in 0..5 {
                            let y = -48.0 + 24.0 * k as f32;
                            b.line(at + v2(-58.0, y), at + v2(58.0, y), 10.0, t.line);
                        }
                    }
                }
            }
            let hose = sagging(v2(-800.0, -330.0), v2(-540.0, -560.0), 150.0, 16);
            b.polyline(&hose, 26.0, t.line);
            b.polyline(&hose, 18.0, t.body);
            for q in hose.iter().step_by(2) {
                b.circle(*q, 11.0, t.dark);
            }
        }
        Theme::Cloudtop => {
            // Portholes of whatever this used to be, and a wind sock.
            for (i, x) in [-905.0, 905.0].into_iter().enumerate() {
                for k in 0..3 {
                    let at = v2(x, -290.0 + 250.0 * k as f32);
                    b.poly(&rounded(&rect_points(at, v2(62.0, 84.0)), 44.0), t.line);
                    b.poly(&rounded(&rect_points(at, v2(55.0, 77.0)), 40.0), t.light);
                    let pane = rounded(&rect_points(at, v2(38.0, 60.0)), 30.0);
                    b.poly(&pane, t.line);
                    let blind = [0.2, 0.75, 0.45][(k as usize + i) % 3];
                    let low = clip_half(&pane, at + v2(0.0, 60.0 - 120.0 * blind), v2(0.0, -1.0));
                    b.poly(&inset(&low, 3.0), t.body);
                }
            }
            let mast = v2(640.0, -560.0);
            b.line(mast, mast + v2(0.0, 150.0), 10.0, t.line);
            for i in 0..5 {
                let (k, l) = (i as f32, i as f32 + 1.0);
                let p = |k: f32, s: f32| {
                    mast + v2(-8.0 - 38.0 * k, 128.0 + 5.0 * k * k * 0.5 + s * (27.0 - 3.6 * k))
                };
                let c = if i % 2 == 0 { t.hue } else { t.light };
                b.poly(&inset(&[p(k, -1.0), p(k, 1.0), p(l, 1.0), p(l, -1.0)], -3.0), t.line);
                b.poly(&[p(k, -1.0), p(k, 1.0), p(l, 1.0), p(l, -1.0)], c);
            }
        }
        Theme::Carnival => {
            for (from, to, sag) in [
                (v2(-1040.0, -470.0), v2(-380.0, -560.0), 120.0),
                (v2(380.0, -560.0), v2(1040.0, -470.0), 120.0),
                (v2(-1040.0, -250.0), v2(-690.0, -560.0), 80.0),
                (v2(690.0, -560.0), v2(1040.0, -250.0), 80.0),
            ] {
                let line = sagging(from, to, sag, 12);
                b.polyline(&line, 4.0, t.line);
                for (i, w) in line.windows(2).enumerate() {
                    let mid = (w[0] + w[1]) * 0.5 + v2(0.0, 48.0);
                    let c = [t.hue, t.light, t.dark][i % 3];
                    let k = 0.12;
                    let flag = [w[0].lerp(w[1], k), w[1].lerp(w[0], k), mid];
                    b.poly(&inset(&flag, -4.0), t.line);
                    b.poly(&flag, c);
                }
            }
            for x in [-900.0, 900.0] {
                let at = v2(x, 380.0);
                b.star(at, &star_points(at, 124.0, 92.0, 12, 0.1), t.line, t.line);
                b.star(at, &star_points(at, 114.0, 84.0, 12, 0.1), t.hue, t.hue);
                b.circle(at, 60.0, t.line);
                b.circle(at, 54.0, t.light);
                b.poly(&star_points(at, 42.0, 18.0, 5, -FRAC_PI_2), t.dark);
            }
        }
        Theme::Candy => {
            // Icing comes through the ceiling.
            let icing = mix(t.light, rgb(0xe6d2d6), 0.5);
            for (grow, c) in [(5.0, t.line), (0.0, icing)] {
                b.poly(&rect_points(v2(0.0, -580.0), v2(1040.0, 60.0 + grow)), c);
                for i in 0..30u32 {
                    let x = -1030.0 + 71.0 * i as f32;
                    let near = (x.abs() / 960.0).powi(2);
                    let long = 24.0 + (60.0 + 210.0 * near) * hash(i + 4);
                    let w = 30.0 + 22.0 * hash(i + 40);
                    let top = v2(x, -540.0);
                    b.line(top, top + v2(0.0, long), w + 2.0 * grow, c);
                }
            }
            for i in 0..70 {
                let x = (hash(i) * 2.0 - 1.0) * 1000.0;
                let at = v2(x, -536.0 + 28.0 * hash(i + 70));
                let d = dir(hash(i + 140) * PI) * 7.0;
                b.line(at - d, at + d, 6.0, [t.hue, t.dark, t.body][i as usize % 3]);
            }
            // Gum, chewed by experts.
            for i in 0..12 {
                let s = if i % 2 == 0 { -1.0 } else { 1.0 };
                let at = v2(s * (780.0 + 170.0 * hash(i + 3)), -60.0 + 520.0 * hash(i + 23));
                let r = 13.0 + 9.0 * hash(i + 33);
                let blob = gnawed(&circle_points(at, r), 5.0, 9.0, i);
                b.star(at + v2(3.0, 5.0), &blob, fade(t.line, 0.5), fade(t.line, 0.5));
                b.star(at, &blob, t.hue, t.hue);
                b.arc(at, r * 0.5, 2.5, 2.0, 4.6, t.dark);
            }
        }
        Theme::Fungus => {
            for i in 0..60 {
                let s = if i % 2 == 0 { -1.0 } else { 1.0 };
                let far = hash(i + 11).sqrt();
                let at = v2(s * (560.0 + 420.0 * far), -480.0 + 960.0 * hash(i + 71));
                let r = (6.0 + 26.0 * hash(i + 131).powi(2)) * (0.4 + 0.6 * far);
                b.circle(at, r, fade(t.line, 0.22));
            }
            // Brackets, one above the other, as they do on trees.
            for (x, s) in [(-965.0, 1.0), (965.0, -1.0)] {
                for i in 0..6u32 {
                    let y = -330.0 + 150.0 * i as f32 + 40.0 * hash(i + (s > 0.0) as u32 * 5);
                    let w = 95.0 + 85.0 * hash(i + 17 + (s > 0.0) as u32 * 9);
                    let cap = |k: f32, drop: f32| -> Vec<Vector2> {
                        (0..=12)
                            .map(|j| -FRAC_PI_2 + PI * j as f32 / 12.0)
                            .map(|a| v2(x + s * a.cos() * w * k, y + drop + a.sin() * w * 0.27 * k))
                            .collect()
                    };
                    b.poly(&inset(&cap(1.0, 9.0), -5.0), t.line);
                    b.poly(&cap(1.0, 9.0), t.light);
                    b.poly(&cap(1.0, 0.0), t.dark);
                    b.poly(&cap(0.76, -2.0), t.hue);
                    b.poly(&cap(0.46, -3.0), t.body);
                }
            }
        }
        Theme::Playroom => {
            // Somebody was told not to draw on the walls.
            let crayon =
                [mix(t.dark, rgb(colors::RED), 0.25), mix(t.dark, rgb(colors::BLUE), 0.25)];
            let c = crayon[0];
            let (sun, house) = (v2(-850.0, -250.0), v2(850.0, 330.0));
            b.ring(sun, 44.0, 9.0, c);
            for i in 0..9 {
                let d = dir(i as f32 * TAU / 9.0 + 0.2);
                scrawl(b, sun + d * 60.0, sun + d * 96.0, 9.0, c, i);
            }
            b.arc(sun, 20.0, 6.0, 0.4, 2.7, c);
            let c = crayon[1];
            let q = |x: f32, y: f32| house + v2(x, y);
            let walls =
                [q(-70.0, 60.0), q(-70.0, -30.0), q(0.0, -100.0), q(70.0, -30.0), q(70.0, 60.0)];
            for i in 0..5 {
                scrawl(b, walls[i], walls[(i + 1) % 5], 10.0, c, i as u32 + 3);
            }
            b.stroke(&corners(Rect2::new(q(-18.0, 4.0), v2(36.0, 54.0))), 7.0, c, true);
            // Two friends, one of them a dog, or a table.
            let man = v2(-860.0, 380.0);
            b.ring(man - v2(0.0, 60.0), 20.0, 8.0, c);
            for (i, (p, z)) in [
                (v2(0.0, -40.0), v2(0.0, 24.0)),
                (v2(-34.0, -30.0), v2(34.0, -14.0)),
                (v2(0.0, 24.0), v2(-22.0, 66.0)),
                (v2(0.0, 24.0), v2(24.0, 64.0)),
                (v2(58.0, 26.0), v2(118.0, 22.0)),
                (v2(62.0, 28.0), v2(58.0, 66.0)),
                (v2(112.0, 28.0), v2(116.0, 66.0)),
            ]
            .into_iter()
            .enumerate()
            {
                scrawl(b, man + p, man + z, 9.0, c, i as u32 + 30);
            }
            // How tall they were, every year.
            for i in 0..8 {
                let y = 250.0 - 62.0 * i as f32;
                let w = if i % 2 == 0 { 46.0 } else { 28.0 };
                b.line(v2(952.0 - w, y), v2(952.0, y), 5.0, t.dark);
            }
        }
    }
}

// ---------------------------------------------------------------- air

/// Specks in front of the wall and behind everything that counts: `half` is that of the arena.
pub fn air(b: &mut Brush, theme: Theme, half: Vector2, t: f32) {
    let site = colors::site(theme);
    let pale = mix(rgb(PAPER), rgb(site.paper), 0.35);
    let hue = mix(rgb(site.paper), rgb(site.spray), 0.4);
    // How many, how they drift, and how much they sway.
    let (n, flow, sway) = match theme {
        Theme::Dusk => (9, v2(46.0, 13.0), 22.0),
        Theme::Foundry => (22, v2(10.0, -58.0), 12.0),
        Theme::Glacier => (34, v2(-26.0, 62.0), 16.0),
        Theme::Meadow => (13, v2(38.0, 26.0), 28.0),
        Theme::Neon => (12, v2(5.0, 32.0), 20.0),
        Theme::Desert => (24, v2(150.0, 9.0), 7.0),
        Theme::Lagoon => (9, v2(26.0, 11.0), 30.0),
        Theme::Orbit => (12, v2(-9.0, 4.0), 5.0),
        Theme::Cloudtop => (9, v2(64.0, 16.0), 26.0),
        Theme::Carnival => (20, v2(9.0, 44.0), 22.0),
        Theme::Candy => (20, v2(6.0, 48.0), 10.0),
        Theme::Fungus => (28, v2(7.0, -24.0), 18.0),
        Theme::Playroom => (13, v2(10.0, 8.0), 14.0),
    };
    let room = half + v2(40.0, 40.0);
    for i in 0..n {
        let r = |k: u32| hash(i * 13 + k * 101 + theme as u32 * 7);
        let depth = 0.55 + 0.6 * r(0);
        let x = r(1) * 2.0 * room.x + (flow.x * depth + (r(2) - 0.5) * 9.0) * t;
        let y = r(3) * 2.0 * room.y + flow.y * depth * t;
        let lean = (t * (0.5 + r(4)) + i as f32).sin();
        let at = v2(x.rem_euclid(2.0 * room.x), y.rem_euclid(2.0 * room.y)) - room
            + v2(lean * sway, 0.0);
        let turn = t * (r(5) - 0.5) * 2.4 + lean + i as f32;
        let size = depth * (0.75 + 0.5 * r(6));
        let c = if i % 3 == 0 { hue } else { pale };
        let xf = Xf::new(at, turn).scale(size, size);
        match theme {
            Theme::Glacier => {
                b.circle(at, 1.6 + 3.0 * size, fade(rgb(0xe4eef2), 0.55));
            }
            Theme::Foundry => {
                let heat = 0.45 + 0.4 * (t * 3.0 + i as f32 * 1.7).sin();
                let c = mix(rgb(site.ink), mix(rgb(site.lamp), rgb(site.paper), 0.2), heat);
                b.poly(&xf.all(&rect_points(v2(0.0, 0.0), v2(3.6, 2.4))), c);
            }
            Theme::Fungus => {
                let a = 0.25 + 0.35 * (0.5 + 0.5 * (t * 1.4 + i as f32 * 2.0).sin());
                b.circle(at, 2.0 + 3.6 * size, fade(hue, a));
            }
            Theme::Desert => {
                let d = v2(12.0 * size, 1.0);
                b.taper(at - d, at + d, 1.0, 3.2, fade(pale, 0.4));
            }
            Theme::Meadow | Theme::Lagoon => {
                // Leaves here, feathers there; both spin the same way.
                let flat = 0.18 + 0.2 * (t * 1.9 + i as f32).sin().abs();
                leaf(b, at, turn, 21.0 * size, flat, fade(c, 0.75));
            }
            Theme::Candy => {
                let d = xf.vec(v2(6.5, 0.0));
                b.line(at - d, at + d, 5.0 * size, fade(c, 0.7));
            }
            Theme::Orbit if i % 2 == 0 => {
                // Nuts that belong somewhere.
                b.stroke(
                    &xf.all(&star_points(v2(0.0, 0.0), 8.0, 8.0, 3, 0.0)),
                    4.0,
                    fade(pale, 0.55),
                    true,
                );
            }
            _ => {
                // Scraps: of posters, tickets, confetti.
                let flat = 0.35 + 0.65 * (t * (1.0 + r(7)) + i as f32).sin().abs();
                let (w, h) = match theme {
                    Theme::Carnival | Theme::Neon | Theme::Playroom => (6.0, 4.0),
                    _ => (11.0, 7.5),
                };
                let bit = [v2(-w, -h * 0.8), v2(w * 0.8, -h), v2(w, h * 0.7), v2(-w * 0.7, h)];
                let bit = bit.map(|q| xf.p(v2(q.x, q.y * flat)));
                b.poly(&bit.map(|q| q + v2(3.0, 4.0)), fade(rgb(INK), 0.16));
                b.poly(&bit, fade(c, 0.8));
            }
        }
    }
}

// ---------------------------------------------------------------- trims of platforms

/// What has settled on, grown from or run off the upper edge of a concrete platform. Painted with
/// the shader for concrete.
pub fn trim(b: &mut Brush, top: &surfaces::Top, theme: Theme, seed: u32) {
    // Round and tiny pieces have the coat of paint alone.
    if top.len < 70.0 || top.deep < 12.0 {
        return;
    }
    let site = colors::site(theme);
    let (ink, paint) = (rgb(INK), rgb(site.spray));
    let r = |i: u32| hash(seed.wrapping_mul(61).wrapping_add(i));
    let some = |every: f32| (top.len / every).ceil() as u32;
    let at = |i: u32| 12.0 + (top.len - 24.0) * r(i * 17 + 3);
    match theme {
        Theme::Dusk | Theme::Desert | Theme::Cloudtop => {}
        Theme::Foundry => {
            // An angle iron with rivets: someone expected trouble.
            for i in 0..some(58.0) {
                let x = 16.0 + (i as f32 * 58.0).min(top.len - 32.0);
                b.circle(top.at(x, -13.0), 4.6, ink);
                b.circle(top.at(x - 0.7, -13.7), 2.7, rgb(0xd8d4ca));
            }
        }
        Theme::Glacier => {
            for i in 0..some(26.0) {
                let (x, long) = (at(i), top.deep.min(60.0) * (0.25 + 0.55 * r(i + 9)));
                let (from, to) = (top.at(x, -8.0), top.at(x, -10.0 - long));
                b.taper(from, to, 13.0, 1.4, ink);
                b.taper(from, top.at(x, -6.0 - long), 8.0, 0.8, rgb(0xe6f1f5));
            }
        }
        Theme::Meadow => {
            for i in 0..some(21.0) {
                let foot = top.at(at(i), -3.0);
                let tip =
                    foot + top.out * (9.0 + 9.0 * r(i + 5)) + top.along * (14.0 * r(i + 7) - 7.0);
                b.taper(foot, tip, 7.0, 1.5, ink);
                b.taper(foot, tip, 4.0, 0.7, darker(paint, 0.15 + 0.3 * r(i + 11)));
            }
        }
        Theme::Neon => {
            // Light-up tape: half of the lamps still try.
            for i in 0..(top.len / 34.0) as u32 {
                let x = 20.0 + 34.0 * i as f32;
                let c = if r(i) > 0.45 { rgb(0xe8fffb) } else { rgb(0x2d5a58) };
                b.poly(
                    &[
                        top.at(x, -8.0),
                        top.at(x + 13.0, -8.0),
                        top.at(x + 13.0, -13.0),
                        top.at(x, -13.0),
                    ],
                    c,
                );
            }
        }
        Theme::Lagoon => {
            for i in 0..some(38.0) {
                let (x, long) = (at(i), top.deep.min(70.0) * (0.3 + 0.6 * r(i + 9)));
                let mut p = top.at(x, -7.0);
                for k in 0..4 {
                    let q = top.at(
                        x + ((k + i) as f32 * 2.1).sin() * 6.0,
                        -7.0 - long * (k + 1) as f32 / 4.0,
                    );
                    b.taper(p, q, 8.0 - 1.4 * k as f32, 7.0 - 1.5 * k as f32, darker(paint, 0.52));
                    p = q;
                }
            }
            for i in 0..some(120.0) {
                let q = top.at(at(i + 40), -top.deep.min(60.0) * 0.6);
                b.circle(q, 7.0, ink);
                b.circle(q, 4.6, rgb(0xd8d2c0));
                b.circle(q, 1.8, ink);
            }
        }
        Theme::Orbit => {
            // Plates, bolted on.
            for i in 1..some(110.0) {
                let x = top.len * i as f32 / some(110.0) as f32;
                let deep = top.deep.min(34.0) - 4.0;
                b.line(top.at(x, -7.0), top.at(x, -deep), 3.4, ink);
                for s in [-9.0, 9.0] {
                    b.circle(top.at(x + s, -deep * 0.72), 3.0, ink);
                }
            }
        }
        Theme::Carnival => {
            // Bunting that was meant for one night.
            for i in 0..(top.len / 26.0) as u32 {
                let x = (i as f32 + 0.5) * top.len / (top.len / 26.0).floor();
                let long = top.deep.min(26.0) * 0.8;
                let flag = [top.at(x - 11.0, -6.0), top.at(x + 11.0, -6.0), top.at(x, -6.0 - long)];
                b.poly(&inset(&flag, -2.5), ink);
                b.poly(&flag, [rgb(0xb8463c), rgb(0xe9dfc9), paint][i as usize % 3]);
            }
        }
        Theme::Candy => {
            let icing = rgb(0xf3e3e2);
            for (grow, c) in [(3.0, ink), (0.0, icing)] {
                for i in 0..some(30.0) {
                    let (x, long) = (at(i), top.deep.min(56.0) * (0.12 + 0.5 * r(i + 9).powi(2)));
                    b.line(top.at(x, -7.0), top.at(x, -7.0 - long), 15.0 + 2.0 * grow, c);
                }
            }
            for i in 0..some(24.0) {
                let (q, d) = (top.at(at(i + 60), -10.0), dir(r(i + 80) * PI) * 3.6);
                let c = [paint, rgb(0x57b894), rgb(0xe0a93c)][i as usize % 3];
                b.line(q - d, q + d, 3.6, c);
            }
        }
        Theme::Fungus => {
            for i in 0..some(95.0) {
                let (foot, h) = (top.at(at(i), -3.0), 11.0 + 11.0 * r(i + 7));
                let head = foot + top.out * h + top.along * (8.0 * r(i + 8) - 4.0);
                let w = 7.0 + 6.0 * r(i + 9);
                b.line(foot, head, 7.0, ink);
                b.line(foot, head, 3.4, rgb(0xd8d2c0));
                let cap = |w: f32| -> Vec<Vector2> {
                    (0..=8)
                        .map(|k| PI * k as f32 / 8.0)
                        .map(|a| head + top.along * (a.cos() * w) + top.out * (a.sin() * w * 0.85))
                        .collect()
                };
                b.poly(&inset(&cap(w), -2.6), ink);
                b.poly(&cap(w), if i % 3 == 1 { rgb(0xb77fd8) } else { paint });
                b.circle(head + top.out * (w * 0.45), w * 0.2, rgb(0xe9f4e4));
            }
        }
        Theme::Playroom => {
            // Stickers, the kind that never come off.
            for i in 0..some(150.0) {
                let q = top.at(at(i), -(top.deep * 0.5).min(30.0));
                let size = (top.deep * 0.26).min(13.0);
                let c = [rgb(0xe0a93c), rgb(0xc8534a), rgb(0x5f9f6b)][i as usize % 3];
                let turn = r(i + 3);
                if i % 2 == 0 {
                    b.poly(&star_points(q, size + 3.0, size * 0.5 + 2.4, 5, turn), rgb(0xf0ebdf));
                    b.poly(&star_points(q, size, size * 0.5, 5, turn), c);
                } else {
                    b.circle(q, size, rgb(0xf0ebdf));
                    b.circle(q, size - 3.0, c);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Theme; 13] = [
        Theme::Dusk,
        Theme::Foundry,
        Theme::Glacier,
        Theme::Meadow,
        Theme::Neon,
        Theme::Desert,
        Theme::Lagoon,
        Theme::Orbit,
        Theme::Cloudtop,
        Theme::Carnival,
        Theme::Candy,
        Theme::Fungus,
        Theme::Playroom,
    ];

    #[test]
    fn walls_stay_dull_and_leave_the_middle_alone() {
        for theme in ALL {
            let mut b = Brush::default();
            furniture(&mut b, theme);
            assert!(!b.points.is_empty());
            let loud = b.colors.iter().map(|&c| colors::chroma(c) * c.a).fold(0.0, f32::max);
            assert!(loud < 0.42, "{theme:?} is too loud: {loud}");
            // Stains may reach it, things may not.
            let middle = |p: Vector2| p.x.abs() < 480.0 && p.y.abs() < 300.0;
            let mut points = b.points.iter().zip(&b.colors);
            assert!(!points.any(|(&p, c)| middle(p) && c.a > 0.51), "{theme:?}");
        }
    }

    #[test]
    fn air_stays_near_the_arena() {
        let half = v2(960.0, 540.0);
        for theme in ALL {
            for t in [0.0, 7.3, 4000.0] {
                let mut b = Brush::default();
                air(&mut b, theme, half, t);
                assert!(b.points.iter().all(|p| p.x.abs() < 1080.0 && p.y.abs() < 640.0));
            }
        }
    }

    #[test]
    fn every_poster_has_words() {
        for theme in ALL {
            for which in 0..3 {
                assert!(headlines(theme, which).iter().any(|h| h.size >= 60.0));
            }
        }
    }
}
