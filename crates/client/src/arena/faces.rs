//! Faces: which eyes, which mouth, and what goes with them. Whatever somebody has chosen, everyone
//! winces, panics and rejoices in the same way, so that it can be read in a fight.
//!
//! All of them have been in a few already: bags and heavy lids, thick ink, and here and there a
//! plaster, a scar or a missing tooth.

use super::brush::*;
use super::theme::INK;
use godot::builtin::{Color, Vector2};
use std::f32::consts::{PI, TAU};
use tumblefire_core::protocol::look::FACES;

pub const NAMES: [&str; FACES as usize] = [
    "Gritted",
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
    /// Pale, with pupils; offset and size of each.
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
    /// Clenched teeth, one of them lost.
    Clench,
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

const TWO: Eyes = Round(&[(-0.34, 0.0, 1.05), (0.34, 0.0, 1.05)]);
/// Eyes and teeth.
const EYE: u32 = 0xfdfbf4;
const TONGUE: u32 = 0xff4d6a;

fn parts(face: u8) -> (Eyes, Mouth) {
    match face {
        0 | 5 => (TWO, Mouth::Clench),
        1 => (Round(&[(0.0, 0.0, 1.5)]), Mouth::Grin),
        2 => (TWO, Mouth::Tongue),
        3 => (Round(&[(-0.31, 0.0, 1.2), (0.33, 0.0, 0.8)]), Mouth::Fang),
        4 => (TWO, Mouth::Grin),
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
        8 => (TWO, Mouth::Frown),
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

/// `body` maps the unit circle to the upright body; `r` is its radius in pixels, `base` its
/// colour.
pub fn paint(b: &mut Brush, body: &Xf, r: f32, face: u8, base: Color, m: Mood) {
    let ink = rgb(INK);
    let (line, white) = (ink, rgb(EYE));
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
        // Not to be seen behind what this one wears.
        if !m.dead && (face == 7 && !m.panic || face == 15 && i == 1) {
            continue;
        }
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
                b.oval(body, at + shift + v2(-0.04, -0.06), v2(0.045, 0.05), white);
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
                // Bags: this one has not slept.
                if y > -0.2 && !matches!(face, 7..=9) {
                    let bag: Vec<_> = (0..=6)
                        .map(|k| dir(0.45 + k as f32 * (PI - 0.9) / 6.0))
                        .map(|d| body.p(at + d * v2(w * 1.05, h) + v2(0.0, 0.13)))
                        .collect();
                    b.polyline(&bag, r * 0.055, ink);
                }
                let rim = v2(w + 0.095, h + 0.095);
                b.oval(body, at, rim, line);
                b.oval(body, at, v2(w, h), white);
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
                let pupil = (if m.panic { 0.075 } else { 0.125 }) * size;
                let shift = v2(look.x * (w - pupil * 0.7), look.y * (h - pupil * 0.7)) * 0.95;
                let iris = if face == 22 { rgb(0xc2203c) } else { ink };
                b.oval(body, at + shift, v2(pupil, pupil * 1.1), iris);
                if !m.panic {
                    // Heavy lids, slanting towards the nose, or away from it for worriers.
                    let slant = match face {
                        2 => 0.0,
                        20 => -0.3 * side,
                        _ if x == 0.0 => 0.0,
                        _ => 0.42 * side,
                    };
                    let low = if face == 2 { 0.0 } else { h * 0.5 };
                    let mid = at - v2(0.0, low);
                    let eye: Vec<_> =
                        (0..20).map(|k| at + dir(k as f32 * TAU / 20.0) * rim).collect();
                    let lid = clip_half(&eye, mid, v2(-slant, 1.0));
                    b.poly(&body.all(&lid), darker(base, 0.35));
                    let reach = v2(w + 0.13, (w + 0.13) * slant);
                    let thick = if face == 2 { 0.08 } else { 0.13 };
                    b.line(body.p(mid - reach), body.p(mid + reach), thick * r, ink);
                }
            }
        }
        let sad = face == 20 && !m.angry;
        if (m.angry || sad) && !matches!(eyes, Round(_)) && y > -0.2 {
            let (inner, outer) = if sad { (-1.5, -1.15) } else { (-0.55, -1.15) };
            let a = at + v2(-w * side * 1.1, h * outer);
            let z = at + v2(w * side * 1.1, h * inner);
            b.line(body.p(a), body.p(z), r * if sad { 0.09 } else { 0.13 }, ink);
        }
    }
    if !m.dead {
        eyewear(b, body, r, face, c, m.panic);
    }

    // --- mouth
    let at = c + v2(look.x * 0.05, 0.47);
    let stroke = r * 0.1;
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
        b.oval(body, at + v2(0.0, 0.1), v2(0.07, 0.06), rgb(TONGUE));
    } else if m.happy || mouth == Mouth::Grin {
        // Teeth of all sizes, with a gap.
        let half = |k: Vector2| -> Vec<Vector2> {
            (0..=10).map(|i| at + dir(i as f32 * PI / 10.0) * k - v2(0.0, 0.12)).collect()
        };
        let grin = half(v2(0.4, 0.31));
        b.poly(&body.all(&inset(&grin, -0.05)), ink);
        b.poly(&body.all(&grin), rgb(0x2a1118));
        let tongue: Vec<_> = (0..16)
            .map(|k| at + v2(0.06, 0.2) + dir(k as f32 * TAU / 16.0) * v2(0.2, 0.13))
            .collect();
        // Clipped in pixels, as [`clip`] drops what is too small to see.
        let within = |b: &mut Brush, pts: &[Vector2], c: Color| {
            b.poly(&clip(&body.all(pts), &body.all(&grin)), c);
        };
        within(b, &tongue, rgb(TONGUE));
        for (x, tall) in [(-0.27, 0.055), (-0.11, 0.08), (0.06, 0.05), (0.26, 0.075)] {
            let tooth = rect_points(at + v2(x, -0.1 + tall), v2(0.068, tall));
            within(b, &tooth, white);
        }
    } else {
        let smile = curve(PI * 0.12, PI * 0.88, v2(0.2, 0.13));
        let tooth = |b: &mut Brush, pts: &[Vector2]| {
            let pts: Vec<_> = pts.iter().map(|&p| body.p(at + p)).collect();
            b.poly(&pts, white);
        };
        match mouth {
            Mouth::Clench => {
                let (wide, tall) = if face == 5 { (0.36, 0.14) } else { (0.33, 0.125) };
                let (teeth, lost) = if face == 5 { (5, 9) } else { (4, 2) };
                b.poly(&body.all(&inset(&rect_points(at, v2(wide, tall)), -0.055)), ink);
                for i in (0..teeth * 2).filter(|&i| i != lost) {
                    let w = wide / teeth as f32;
                    let mid = v2(w * (2 * (i % teeth) + 1) as f32 - wide, tall * 0.5);
                    let mid = if i < teeth { v2(mid.x, -mid.y) } else { mid };
                    b.poly(&body.all(&rect_points(at + mid, v2(w * 0.84, tall * 0.44))), white);
                }
            }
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
                b.oval(body, at + v2(0.08, 0.16), v2(0.1, 0.12), rgb(TONGUE));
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
                let tash = if face == 9 { rgb(0x2a2340) } else { rgb(0xb0602c) };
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
                    let half = rounded(&half, 0.05 * r);
                    b.stroke(&half, 0.09 * r, ink, true);
                    b.star(body.p(at + v2(s * 0.2, -0.01)), &half, tash, tash);
                }
            }
            Mouth::Teeth => {
                b.polyline(&smile, stroke, ink);
                for x in [-0.075, 0.075] {
                    let tooth = rect_points(at + v2(x, 0.17), v2(0.065, 0.085));
                    let tooth = body.all(&tooth);
                    b.poly(&inset(&tooth, -1.6), ink);
                    b.poly(&tooth, white);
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
    souvenirs(b, body, r, face, c);
}

/// What is left of earlier fights.
fn souvenirs(b: &mut Brush, body: &Xf, r: f32, face: u8, c: Vector2) {
    let ink = rgb(INK);
    match face {
        0 | 6 | 11 | 18 => {
            // a plaster
            let xf = body.shift(c + v2(0.52, -0.52)).rotate(0.7);
            let strip = |x: f32| rect_points(v2(0.0, 0.0), v2(x, 0.1));
            let tan = rgb(0xf0c9a0);
            b.poly(&xf.all(&inset(&strip(0.27), -0.045)), ink);
            b.poly(&xf.all(&strip(0.27)), tan);
            b.poly(&xf.all(&strip(0.085)), darker(tan, 0.2));
        }
        1 | 3 | 5 | 22 => {
            // a scar with its stitches still in
            let (from, to) = (v2(-0.72, -0.42), v2(-0.42, -0.72));
            b.line(body.p(from), body.p(to), 0.06 * r, ink);
            for k in [0.15, 0.5, 0.85] {
                let (at, side) = (from + (to - from) * k, v2(0.09, 0.09));
                b.line(body.p(at - side), body.p(at + side), 0.05 * r, ink);
            }
        }
        4 | 7 | 17 => {
            // a ring through the brow
            let at = body.p(c + v2(0.62, -0.42));
            b.ring(at, r * 0.12, r * 0.12, ink);
            b.ring(at, r * 0.12, r * 0.05, rgb(0xd9dde4));
        }
        _ => {}
    }
}

/// What is worn in front of the eyes. In a `panic` it slips.
fn eyewear(b: &mut Brush, body: &Xf, r: f32, face: u8, c: Vector2, panic: bool) {
    let ink = rgb(INK);
    let ring = |b: &mut Brush, x: f32, size: f32, width: f32, color: Color| {
        let ring: Vec<_> =
            (0..20).map(|i| body.p(c + v2(x, 0.0) + dir(i as f32 * TAU / 20.0) * size)).collect();
        b.stroke(&ring, width * r, color, true);
    };
    let line = |b: &mut Brush, from: Vector2, to: Vector2, width: f32, color: Color| {
        b.line(body.p(c + from), body.p(c + to), width * r, color);
    };
    match face {
        7 => {
            // sunglasses, one side cracked
            let c = if panic { c + v2(0.0, 0.3) } else { c };
            for s in [-1.0, 1.0] {
                let lens =
                    [v2(0.05, -0.22), v2(0.7, -0.24), v2(0.68, 0.1), v2(0.5, 0.28), v2(0.18, 0.24)];
                let lens: Vec<_> = lens.iter().map(|p| body.p(c + v2(p.x * s, p.y))).collect();
                b.poly(&rounded(&lens, 0.08 * r), ink);
            }
            b.line(body.p(c + v2(-0.8, -0.2)), body.p(c + v2(0.8, -0.2)), 0.12 * r, ink);
            let shine = fade(rgb(EYE), 0.8);
            for (x, w) in [(-0.46, 0.11), (-0.29, 0.04), (0.2, 0.11)] {
                let glint =
                    [v2(x, -0.12), v2(x + w, -0.12), v2(x + w - 0.1, 0.12), v2(x - 0.1, 0.12)];
                b.poly(&body.all(&glint.map(|p| c + p)), shine);
            }
            let crack = [v2(0.62, -0.12), v2(0.48, 0.0), v2(0.54, 0.06), v2(0.42, 0.18)];
            b.polyline(&body.all(&crack.map(|p| c + p)), 0.035 * r, shine);
        }
        8 => {
            // glasses, mended in the middle
            for (width, color) in [(0.17, ink), (0.075, rgb(0xd8443a))] {
                for s in [-1.0, 1.0] {
                    line(b, v2(s * 0.74, -0.06), v2(s * 0.94, -0.12), width, color);
                    ring(b, s * 0.37, 0.37, width, color);
                }
            }
            for (grow, color) in [(0.045, ink), (0.0, rgb(0xf1e9d6))] {
                let tape = inset(&rect_points(c - v2(0.0, 0.02), v2(0.09, 0.12)), -grow);
                b.poly(&body.all(&tape), color);
            }
        }
        9 => {
            let gold = rgb(0xffcf3f);
            let chain = [v2(0.62, 0.16), v2(0.74, 0.4), v2(0.64, 0.62)];
            for (width, color) in [(0.16, ink), (0.075, gold)] {
                ring(b, 0.33, 0.37, width, color);
                b.polyline(&body.all(&chain.map(|p| c + p)), (width - 0.03) * r, color);
            }
        }
        15 => {
            // an eye patch, stitched on by its owner
            let patch =
                [v2(0.02, -0.3), v2(0.66, -0.34), v2(0.68, 0.1), v2(0.38, 0.34), v2(0.06, 0.16)];
            line(b, v2(-0.78, -0.5), v2(0.92, -0.12), 0.09, ink);
            b.poly(&rounded(&body.all(&patch.map(|p| c + p)), 0.12 * r), ink);
            for s in [-1.0, 1.0] {
                line(b, v2(0.36 - 0.1, -0.1 * s), v2(0.36 + 0.1, 0.1 * s), 0.06, rgb(0xc4bba6));
            }
        }
        _ => {}
    }
}
