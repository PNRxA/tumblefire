//! Faces: which eyes, which mouth, and what goes with them. Whatever somebody has chosen, everyone
//! winces, panics and rejoices in the same way, so that it can be read in a fight.

use super::brush::*;
use super::theme::INK;
use godot::builtin::{Color, Vector2};
use std::f32::consts::{PI, TAU};
use tumblefire_core::protocol::look::FACES;

pub const NAMES: [&str; FACES as usize] = [
    "Sunny",
    "Cyclops",
    "Sleepy",
    "Wonky",
    "Grinner",
    "Grump",
    "Beady",
    "Too cool",
    "Bookworm",
    "Dapper",
    "Whiskers",
    "Cheeky",
    "Starstruck",
    "Smitten",
    "Third eye",
    "Buccaneer",
    "Moustache",
    "Duckbill",
    "Bucktooth",
    "Robot",
    "Worrier",
    "Rag doll",
    "Vampire",
    "Zen",
];

#[derive(Clone, Copy, PartialEq)]
enum Eyes {
    /// White, with pupils; offset and size of each.
    Round(&'static [(f32, f32, f32)]),
    Beads,
    Stars,
    Hearts,
    Buttons,
    /// A band with lights in it.
    Visor,
    /// Closed, content.
    Arcs,
}
use Eyes::*;

#[derive(Clone, Copy, PartialEq)]
enum Mouth {
    Smile,
    Grin,
    Frown,
    Fang,
    Fangs,
    Tongue,
    Cat,
    Moustache,
    Beak,
    Teeth,
    Grille,
    Wobble,
    Stitches,
    Smirk,
}

const TWO: Eyes = Round(&[(-0.32, 0.0, 1.0), (0.32, 0.0, 1.0)]);

fn parts(face: u8) -> (Eyes, Mouth) {
    match face {
        1 => (Round(&[(0.0, 0.0, 1.45)]), Mouth::Smile),
        3 => (Round(&[(-0.31, 0.0, 1.2), (0.33, 0.0, 0.8)]), Mouth::Fang),
        4 => (TWO, Mouth::Grin),
        5 => (TWO, Mouth::Frown),
        6 => (Beads, Mouth::Smile),
        7 => (TWO, Mouth::Smirk),
        9 => (TWO, Mouth::Moustache),
        10 => (Beads, Mouth::Cat),
        11 => (TWO, Mouth::Tongue),
        12 => (Stars, Mouth::Grin),
        13 => (Hearts, Mouth::Smile),
        14 => (Round(&[(-0.36, 0.05, 0.85), (0.36, 0.05, 0.85), (0.0, -0.36, 0.85)]), Mouth::Smile),
        15 => (TWO, Mouth::Fang),
        16 => (TWO, Mouth::Moustache),
        17 => (TWO, Mouth::Beak),
        18 => (TWO, Mouth::Teeth),
        19 => (Visor, Mouth::Grille),
        20 => (Round(&[(-0.31, 0.0, 1.1), (0.31, 0.0, 1.1)]), Mouth::Wobble),
        21 => (Buttons, Mouth::Stitches),
        22 => (TWO, Mouth::Fangs),
        23 => (Arcs, Mouth::Smile),
        _ => (TWO, Mouth::Smile),
    }
}

/// What is going on in there.
#[derive(Clone, Copy, Default)]
pub struct Mood {
    /// Direction of the gaze; length up to 1.
    pub look: Vector2,
    pub time: f32,
    pub closed: bool,
    pub wince: bool,
    pub panic: bool,
    pub happy: bool,
    pub stunned: bool,
    /// Brows down.
    pub angry: bool,
    /// Falling, or just arrived: "o".
    pub gasp: bool,
    pub dead: bool,
}

/// Two humps and a point at the bottom.
pub fn heart_points(c: Vector2, r: f32) -> Vec<Vector2> {
    (0..22)
        .map(|i| {
            let a = i as f32 * TAU / 22.0;
            let x = a.sin().powi(3);
            let y = -(0.81 * a.cos()
                - 0.31 * (2.0 * a).cos()
                - 0.125 * (3.0 * a).cos()
                - 0.06 * (4.0 * a).cos());
            c + v2(x, y) * r
        })
        .collect()
}

/// `body` maps the unit circle to the upright body; `r` is its radius in pixels, `base` its colour
/// and `line` that of its outline.
pub fn paint(b: &mut Brush, body: &Xf, r: f32, face: u8, base: Color, line: Color, m: Mood) {
    let ink = rgb(INK);
    let (eyes, mouth) = parts(face);
    let (look, t) = (m.look, m.time);
    let shiver = if m.panic { (t * 38.0).sin() * 0.02 } else { 0.0 };
    // The whole face shifts with the gaze, which makes the ball look round.
    let c = v2(look.x * 0.24 + shiver, look.y * 0.2 - 0.08);

    let spots: &[(f32, f32, f32)] = match eyes {
        Round(spots) => spots,
        _ => &[(-0.32, 0.0, 1.0), (0.32, 0.0, 1.0)],
    };
    if eyes == Visor && !m.dead {
        let band = rounded(&body.all(&rect_points(c, v2(0.62, 0.2))), 0.16 * r);
        b.poly(&inset(&band, -2.6), line);
        b.poly(&band, rgb(0x241d38));
    }
    for (i, &(x, y, size)) in spots.iter().enumerate() {
        let at = c + v2(x, y);
        let side = if x < 0.0 { 1.0 } else { -1.0 };
        let grow = if m.panic { 1.15 } else { 1.0 };
        let (w, h) = (0.25 * size * grow, 0.31 * size * grow);
        let bright = if eyes == Visor { rgb(0x6dffb0) } else { ink };
        if m.dead {
            for s in [-1.0, 1.0] {
                let d = v2(0.14, 0.14 * s) * size;
                b.line(body.p(at - d), body.p(at + d), r * 0.1, ink);
            }
            continue;
        }
        if m.wince {
            // > <
            let tip = body.p(at + v2(0.13 * side, 0.0));
            b.line(body.p(at + v2(-0.13 * side, -0.15)), tip, r * 0.13, bright);
            b.line(body.p(at + v2(-0.13 * side, 0.15)), tip, r * 0.13, bright);
            continue;
        }
        if m.happy || eyes == Arcs {
            let turn = if m.happy { 1.0 } else { -1.0 };
            let arch: Vec<_> = (0..=8)
                .map(|k| dir(PI + k as f32 * PI / 8.0) * v2(0.19 * size, 0.2 * turn))
                .map(|d| body.p(at + d + v2(0.0, 0.08 * turn)))
                .collect();
            b.polyline(&arch, r * 0.12, bright);
            continue;
        }
        if m.closed {
            let half = v2(w * 0.9, 0.0);
            let y = v2(0.0, 0.04);
            b.line(body.p(at + y - half), body.p(at + y + half), 4.0, bright);
            continue;
        }
        let edge = 2.6 / r;
        match eyes {
            Beads => {
                let shift = look * v2(0.06, 0.06);
                let k = if m.panic { 0.7 } else { 1.0 };
                b.oval(body, at + shift, v2(0.13, 0.17) * k, ink);
                b.oval(body, at + shift + v2(-0.04, -0.06), v2(0.045, 0.05), Color::WHITE);
            }
            Visor => {
                let shift = look * v2(0.1, 0.05);
                b.oval(body, at + shift, v2(0.09, 0.09) * grow, bright);
            }
            Buttons => {
                b.oval(body, at, v2(0.23 + edge, 0.23 + edge), line);
                b.oval(
                    body,
                    at,
                    v2(0.23, 0.23),
                    if i == 0 { rgb(0xfff3dc) } else { rgb(0xff8a5a) },
                );
                for (dx, dy) in [(-0.07, -0.07), (0.07, -0.07), (-0.07, 0.07), (0.07, 0.07)] {
                    b.oval(body, at + v2(dx, dy) + look * 0.03, v2(0.035, 0.035), ink);
                }
            }
            Stars | Hearts => {
                let beat = 1.0 + 0.08 * (t * 7.0).sin();
                let (outer, inner, color) = if eyes == Stars {
                    let star = |k: f32| star_points(at + look * 0.03, k, k * 0.5, 5, 0.0);
                    (star(0.36 * beat), star(0.27 * beat), rgb(0xffd92e))
                } else {
                    let heart = |k: f32| heart_points(at + look * 0.03, k);
                    (heart(0.35 * beat), heart(0.27 * beat), rgb(0xff4d6d))
                };
                let hub = body.p(at);
                b.star(hub, &body.all(&outer), line, line);
                b.star(hub, &body.all(&inner), color, color);
                if m.stunned {
                    b.oval(body, at, v2(0.08, 0.08), ink);
                }
            }
            Round(_) | Arcs => {
                b.oval(body, at, v2(w + edge, h + edge), line);
                b.oval(body, at, v2(w, h), Color::WHITE);
                if m.stunned {
                    // spirals
                    let coil: Vec<_> = (0..14)
                        .map(|k| {
                            let a = k as f32 * 0.9 + t * 9.0;
                            body.p(at + dir(a) * (0.017 * k as f32 * size))
                        })
                        .collect();
                    b.polyline(&coil, 2.4, ink);
                    continue;
                }
                let pupil = (if m.panic { 0.085 } else { 0.145 }) * size;
                let shift = v2(look.x * (w - pupil * 0.75), look.y * (h - pupil * 0.75)) * 0.92;
                let iris = if face == 22 { rgb(0xc2203c) } else { ink };
                b.oval(body, at + shift, v2(pupil, pupil * 1.12), iris);
                let shine = at + shift + v2(-0.3, -0.4) * pupil;
                b.oval(body, shine, v2(pupil, pupil) * 0.36, Color::WHITE);
                if matches!(face, 2 | 22) && !m.panic {
                    // eyelids
                    let low = if face == 2 { -0.03 } else { -0.12 };
                    let lid = [
                        v2(-w - edge, -h - edge),
                        v2(w + edge, -h - edge),
                        v2(w + edge, low),
                        v2(-w - edge, low),
                    ];
                    let lid = body.all(&lid.map(|p| at + p));
                    let eye: Vec<_> = (0..24)
                        .map(|k| dir(k as f32 * TAU / 24.0))
                        .map(|d| body.p(at + d * v2(w + edge, h + edge)))
                        .collect();
                    b.poly(&clip(&eye, &lid), darker(base, 0.22));
                    b.line(lid[3], lid[2], 3.0, line);
                }
            }
        }
        let sad = face == 20 && !m.angry;
        if (m.angry || face == 5 || sad) && y > -0.2 {
            let (inner, outer) = if sad { (-1.5, -1.15) } else { (-0.55, -1.15) };
            let a = at + v2(-w * side * 1.1, h * outer);
            let z = at + v2(w * side * 1.1, h * inner);
            b.line(body.p(a), body.p(z), r * if sad { 0.09 } else { 0.13 }, ink);
        }
    }
    if !m.dead {
        eyewear(b, body, r, face, c, line);
    }

    // --- mouth
    let at = c + v2(look.x * 0.05, 0.47);
    let stroke = r * 0.09;
    let curve = |from: f32, to: f32, size: Vector2| -> Vec<Vector2> {
        (0..=8).map(|k| body.p(at + dir(from + (to - from) * k as f32 / 8.0) * size)).collect()
    };
    let wave = |swing: f32, fast: f32| -> Vec<Vector2> {
        (0..=10)
            .map(|k| k as f32 / 5.0 - 1.0)
            .map(|x| body.p(at + v2(x * 0.24, (x * 9.0 + t * fast).sin() * swing)))
            .collect()
    };
    if m.dead {
        b.polyline(&curve(PI * 1.15, PI * 1.85, v2(0.2, 0.14)), stroke, ink);
    } else if mouth == Mouth::Beak {
        // It is always there, but opens.
        let open = if m.wince || m.gasp || m.happy { 0.12 } else { 0.03 };
        let orange = rgb(0xffa02e);
        for (dy, h, c) in [(open, 0.1, darker(orange, 0.22)), (-0.05 - open * 0.3, 0.13, orange)] {
            let xf = body.shift(at + v2(0.0, dy - 0.05));
            b.oval(&xf, v2(0.0, 0.0), v2(0.34 + 2.6 / r, h + 2.6 / r), line);
            b.oval(&xf, v2(0.0, 0.0), v2(0.34, h), c);
        }
    } else if m.panic && !m.happy {
        b.polyline(&wave(0.045, 22.0), stroke, ink);
    } else if m.wince || m.gasp {
        b.oval(body, at + v2(0.0, 0.02), v2(0.13, 0.16), ink);
        b.oval(body, at + v2(0.0, 0.1), v2(0.07, 0.06), rgb(0xe8637a));
    } else if m.happy || mouth == Mouth::Grin {
        let mut grin = curve(0.0, PI, v2(0.25, 0.23));
        grin.iter_mut().for_each(|p| *p -= body.vec(v2(0.0, 0.07)));
        b.poly(&grin, ink);
        let teeth = [v2(-0.17, -0.06), v2(0.17, -0.06), v2(0.15, 0.0), v2(-0.15, 0.0)];
        b.poly(&body.all(&teeth.map(|p| at + p)), Color::WHITE);
    } else {
        let smile = curve(PI * 0.12, PI * 0.88, v2(0.2, 0.13));
        let tooth = |b: &mut Brush, pts: &[Vector2]| {
            let pts: Vec<_> = pts.iter().map(|&p| body.p(at + p)).collect();
            b.poly(&pts, Color::WHITE);
        };
        match mouth {
            Mouth::Frown => b.polyline(&curve(PI * 1.15, PI * 1.85, v2(0.2, 0.12)), stroke, ink),
            Mouth::Fang | Mouth::Fangs => {
                b.polyline(&smile, stroke, ink);
                tooth(b, &[v2(0.03, 0.1), v2(0.13, 0.08), v2(0.09, 0.21)]);
                if mouth == Mouth::Fangs {
                    tooth(b, &[v2(-0.03, 0.1), v2(-0.13, 0.08), v2(-0.09, 0.21)]);
                }
            }
            Mouth::Tongue => {
                b.oval(body, at + v2(0.08, 0.16), v2(0.1 + 2.0 / r, 0.12 + 2.0 / r), ink);
                b.oval(body, at + v2(0.08, 0.16), v2(0.1, 0.12), rgb(0xff6f8a));
                b.polyline(&smile, stroke, ink);
            }
            Mouth::Cat => {
                for s in [-1.0, 1.0] {
                    let half: Vec<_> = (0..=6)
                        .map(|k| dir(PI * k as f32 / 6.0) * v2(0.1, 0.09) + v2(s * 0.1, 0.0))
                        .map(|p| body.p(at + p))
                        .collect();
                    b.polyline(&half, r * 0.07, ink);
                    for y in [-0.12, 0.02] {
                        let from = at + v2(s * 0.42, y);
                        b.line(body.p(from), body.p(from + v2(s * 0.3, y * 0.7)), r * 0.05, ink);
                    }
                }
                let nose = [v2(-0.07, -0.1), v2(0.07, -0.1), v2(0.0, -0.01)];
                b.poly(&body.all(&nose.map(|p| at + p)), rgb(0xff7a96));
            }
            Mouth::Moustache => {
                let tash = if face == 9 { rgb(0x2a2340) } else { rgb(0x8a4b2a) };
                for s in [-1.0, 1.0] {
                    let half = [
                        v2(0.0, -0.13),
                        v2(0.2, -0.13),
                        v2(0.42, -0.02),
                        v2(0.5, -0.14),
                        v2(0.36, 0.12),
                        v2(0.1, 0.09),
                        v2(0.0, 0.02),
                    ];
                    let half: Vec<_> = half.iter().map(|p| body.p(at + v2(p.x * s, p.y))).collect();
                    b.star(body.p(at + v2(s * 0.2, -0.01)), &rounded(&half, 0.05 * r), tash, tash);
                }
            }
            Mouth::Teeth => {
                b.polyline(&smile, stroke, ink);
                for x in [-0.075, 0.075] {
                    let tooth = rect_points(at + v2(x, 0.17), v2(0.065, 0.085));
                    let tooth = body.all(&tooth);
                    b.poly(&inset(&tooth, -1.6), ink);
                    b.poly(&tooth, Color::WHITE);
                }
            }
            Mouth::Grille => {
                let box_ =
                    rounded(&body.all(&rect_points(at + v2(0.0, 0.04), v2(0.26, 0.09))), 0.04 * r);
                b.poly(&inset(&box_, -2.0), line);
                b.poly(&box_, rgb(0xaab4cc));
                for x in [-0.13, 0.0, 0.13] {
                    b.line(
                        body.p(at + v2(x, -0.03)),
                        body.p(at + v2(x, 0.11)),
                        0.05 * r,
                        rgb(0x3c3a55),
                    );
                }
            }
            Mouth::Wobble => b.polyline(&wave(0.035, 3.0), stroke, ink),
            Mouth::Stitches => {
                b.line(body.p(at - v2(0.26, 0.0)), body.p(at + v2(0.26, 0.0)), r * 0.06, ink);
                for x in [-0.18, -0.06, 0.06, 0.18] {
                    b.line(body.p(at + v2(x, -0.07)), body.p(at + v2(x, 0.07)), r * 0.05, ink);
                }
            }
            Mouth::Smirk => {
                let p = [v2(-0.18, 0.06), v2(0.0, 0.1), v2(0.14, 0.05), v2(0.22, -0.06)];
                b.polyline(&body.all(&p.map(|p| at + p)), stroke, ink);
            }
            Mouth::Smile | Mouth::Grin | Mouth::Beak => b.polyline(&smile, stroke, ink),
        }
    }
    if matches!(face, 0 | 4 | 6 | 13 | 18 | 23) && !m.dead {
        for x in [-0.52, 0.52] {
            b.oval(body, c + v2(x, 0.33), v2(0.11, 0.07), fade(rgb(0xff5a6e), 0.45));
        }
    }
}

/// What is worn in front of the eyes.
fn eyewear(b: &mut Brush, body: &Xf, r: f32, face: u8, c: Vector2, line: Color) {
    let ink = rgb(INK);
    let ring = |b: &mut Brush, x: f32, size: f32, color: Color| {
        let ring: Vec<_> =
            (0..20).map(|i| body.p(c + v2(x, 0.0) + dir(i as f32 * TAU / 20.0) * size)).collect();
        b.stroke(&ring, 0.08 * r, color, true);
    };
    match face {
        7 => {
            // sunglasses
            for s in [-1.0, 1.0] {
                let lens =
                    [v2(0.05, -0.2), v2(0.66, -0.2), v2(0.6, 0.13), v2(0.42, 0.22), v2(0.16, 0.18)];
                let lens: Vec<_> = lens.iter().map(|p| body.p(c + v2(p.x * s, p.y))).collect();
                b.poly(&rounded(&lens, 0.08 * r), ink);
            }
            b.line(body.p(c + v2(-0.6, -0.17)), body.p(c + v2(0.6, -0.17)), 0.1 * r, ink);
            for x in [-0.42, 0.2] {
                let glint =
                    [v2(x, -0.1), v2(x + 0.1, -0.1), v2(x + 0.02, 0.06), v2(x - 0.06, 0.06)];
                b.poly(&body.all(&glint.map(|p| c + p)), fade(Color::WHITE, 0.45));
            }
        }
        8 => {
            for s in [-1.0, 1.0] {
                ring(b, s * 0.33, 0.35, ink);
                b.line(
                    body.p(c + v2(s * 0.68, -0.04)),
                    body.p(c + v2(s * 0.92, -0.1)),
                    0.08 * r,
                    ink,
                );
            }
        }
        9 => {
            ring(b, 0.32, 0.36, line);
            ring(b, 0.32, 0.34, rgb(0xffcf3f));
            let chain = [v2(0.62, 0.16), v2(0.74, 0.4), v2(0.64, 0.62)];
            b.polyline(&body.all(&chain.map(|p| c + p)), 0.045 * r, rgb(0xffcf3f));
        }
        15 => {
            // eye patch
            let patch =
                [v2(0.06, -0.26), v2(0.6, -0.26), v2(0.56, 0.12), v2(0.32, 0.27), v2(0.1, 0.12)];
            b.line(body.p(c + v2(-0.72, -0.44)), body.p(c + v2(0.86, -0.02)), 0.08 * r, ink);
            b.poly(&rounded(&body.all(&patch.map(|p| c + p)), 0.1 * r), ink);
        }
        _ => {}
    }
}
