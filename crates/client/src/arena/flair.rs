//! The rest of what makes a blob somebody's own: what is painted on it, what it leaves behind, how
//! it goes and how it celebrates. All of it keeps the blob's colour recognisable, and small or
//! brief enough not to be in the way of a fight.

use super::brush::*;
use super::faces::heart_points;
use crate::fx::effects;
use crate::fx::particles::{Kind, Particle, Particles};
use godot::builtin::{Color, Vector2};
use std::f32::consts::{PI, TAU};
use tumblefire_core::protocol::look::{PATTERNS, POPS, POSES, TRAILS};

pub const PATTERN_NAMES: [&str; PATTERNS as usize] = [
    "Freckles",
    "Spots",
    "Stripes",
    "Half and half",
    "Bullseye",
    "Stars",
    "Hearts",
    "Checkers",
    "Swirl",
    "Beach ball",
    "Zigzag",
    "Paint splat",
    "Galaxy",
    "Racing stripe",
];
pub const TRAIL_NAMES: [&str; TRAILS as usize] = [
    "No trail", "Dust", "Bubbles", "Sparkles", "Stars", "Hearts", "Embers", "Snow", "Confetti",
    "Leaves", "Rainbow", "Music", "Static", "Slime",
];
pub const POP_NAMES: [&str; POPS as usize] = [
    "Splat",
    "Confetti",
    "Bubbles",
    "Fireworks",
    "Heartbreak",
    "Snowball",
    "Smoke bomb",
    "Eye party",
    "Stardust",
    "Shatter",
    "Ghost",
    "Encore",
];
pub const POSE_NAMES: [&str; POSES as usize] = [
    "Big grin",
    "Hop",
    "Pirouette",
    "Backflip",
    "Wiggle",
    "Flex",
    "Strut",
    "Disco",
    "Hats off",
    "Confetti rain",
    "Lift-off",
    "Glory",
];

const CONFETTI: [u32; 6] = [0xff6b4a, 0x35c2ff, 0xffd23f, 0x7be36b, 0xc77dff, 0xff7ac6];

// ---------------------------------------------------------------- patterns

/// `body` maps the unit circle to the body and turns with it.
pub fn paint_pattern(
    b: &mut Brush,
    body: &Xf,
    r: f32,
    pattern: u8,
    color: Color,
    seed: u32,
    t: f32,
) {
    let (dark, light) = (darker(color, 0.24), lighter(color, 0.42));
    let disc: Vec<Vector2> = (0..32).map(|i| body.p(dir(i as f32 * TAU / 32.0) * 0.88)).collect();
    let within = |b: &mut Brush, pts: &[Vector2], c: Color| b.poly(&clip(&body.all(pts), &disc), c);
    match pattern {
        1 => {
            for i in 0..7 {
                let a = i as f32 * TAU / 6.0;
                let (at, size) = if i == 6 { (0.0, 0.2) } else { (0.64, 0.17) };
                b.oval(body, dir(a) * at, v2(size, size), dark);
            }
        }
        2 => {
            for i in -2..=2 {
                let x = i as f32 * 0.38;
                within(b, &rect_points(v2(x, 0.0), v2(0.09, 1.1)), dark);
            }
        }
        3 => within(b, &[v2(0.0, -1.1), v2(1.1, -1.1), v2(1.1, 1.1), v2(0.0, 1.1)], light),
        4 => {
            for (size, c) in [(0.74, dark), (0.52, color), (0.3, dark)] {
                b.oval(body, v2(0.0, 0.0), v2(size, size), c);
            }
        }
        5 | 6 => {
            for i in 0..5 {
                let a = i as f32 * TAU / 5.0;
                let at = dir(a) * 0.62;
                let pts = if pattern == 5 {
                    star_points(at, 0.22, 0.1, 5, a)
                } else {
                    heart_points(at, 0.17)
                };
                b.star(body.p(at), &body.all(&pts), light, light);
            }
        }
        7 => {
            for i in -2..=2i32 {
                for j in -2..=2i32 {
                    if (i + j) % 2 == 0 {
                        let at = v2(i as f32, j as f32) * 0.36;
                        within(b, &rect_points(at, v2(0.18, 0.18)), dark);
                    }
                }
            }
        }
        8 => {
            for arm in 0..3 {
                let arm = arm as f32 * TAU / 3.0;
                let curl: Vec<_> = (0..=12)
                    .map(|i| i as f32 / 12.0)
                    .map(|k| body.p(dir(arm + k * 2.4) * (0.1 + 0.7 * k)))
                    .collect();
                b.polyline(&curl, 0.13 * r, light);
            }
        }
        9 => {
            for i in 0..6 {
                let a = i as f32 * TAU / 6.0;
                let c = [light, color, dark][i % 3];
                let mut slice = vec![v2(0.0, 0.0)];
                slice.extend((0..=4).map(|k| dir(a + k as f32 * TAU / 24.0) * 0.86));
                b.poly(&body.all(&slice), c);
            }
            b.oval(body, v2(0.0, 0.0), v2(0.14, 0.14), light);
        }
        10 => {
            for y in [-0.45, 0.0, 0.45] {
                let zig: Vec<_> = (0..=8)
                    .map(|i| v2(i as f32 * 0.21 - 0.84, y + if i % 2 == 0 { 0.1 } else { -0.1 }))
                    .filter(|p| p.length() < 0.84)
                    .map(|p| body.p(p))
                    .collect();
                b.polyline(&zig, 0.1 * r, dark);
            }
        }
        11 => {
            for i in 0..6u32 {
                let at = dir(hash(seed + i) * TAU) * (0.3 + 0.42 * hash(seed + i + 40));
                let size = 0.09 + 0.13 * hash(seed + i + 80);
                b.oval(body, at, v2(size, size * 0.8), light);
                b.oval(body, at + dir(i as f32) * size * 1.5, v2(size, size) * 0.35, light);
            }
        }
        12 => {
            b.oval(body, v2(0.1, 0.2), v2(0.66, 0.5), fade(rgb(0x2a1c6b), 0.4));
            for i in 0..12u32 {
                let at = dir(hash(i * 3) * TAU) * (0.2 + 0.62 * hash(i * 3 + 1));
                let twinkle = 0.5 + 0.5 * (t * (1.5 + hash(i)) + i as f32).sin();
                let size = 0.03 + 0.035 * hash(i * 3 + 2) * (1.0 + twinkle);
                b.oval(body, at, v2(size, size), fade(Color::WHITE, 0.45 + 0.5 * twinkle));
            }
        }
        13 => {
            within(b, &rect_points(v2(0.0, 0.0), v2(0.24, 1.1)), light);
            for x in [-0.34, 0.34] {
                within(b, &rect_points(v2(x, 0.0), v2(0.04, 1.1)), light);
            }
        }
        _ => {
            // freckles
            let patch = darker(color, 0.13);
            for (i, (at, size)) in
                [(0.62, 0.15), (0.68, 0.1), (0.55, 0.19), (0.7, 0.12)].iter().enumerate()
            {
                let a = i as f32 * 1.7 + hash(seed) * TAU;
                b.oval(body, dir(a) * *at, v2(*size, *size), patch);
            }
        }
    }
}

// ---------------------------------------------------------------- trails

/// Pixels per second at which there is something to leave behind.
const FAST: f32 = 260.0;

/// Called every frame for a living blob.
#[allow(clippy::too_many_arguments)]
pub fn trail(
    ps: &mut Particles,
    trail: u8,
    at: Vector2,
    vel: Vector2,
    r: f32,
    color: Color,
    t: f32,
    dt: f32,
) {
    let speed = vel.length();
    if trail == 0 || speed < FAST {
        return;
    }
    let per_second = (speed / 45.0).min(24.0);
    if !ps.rng.chance(per_second, dt) {
        return;
    }
    let behind = at - vel / speed * r * 0.8;
    let soft = |c: u32| fade(rgb(c), 0.75);
    ps.burst(1, |g| {
        let at = behind + g.dir() * r * 0.55;
        let drift = g.dir() * 26.0;
        let new = |kind| Particle::new(kind, at).vel(vel * 0.08 + drift);
        match trail {
            1 => new(Kind::Smoke).size(5.0, 12.0).life(0.45).color(soft(0xe8dfd0)),
            2 => {
                new(Kind::Bubble).size(4.0, 9.0).life(0.7).color(soft(0xbfeaff)).forces(-90.0, 1.0)
            }
            3 => {
                let size = 5.0 + 4.0 * hash((t * 977.0) as u32);
                new(Kind::Plus).size(size, 1.0).life(0.5).color(soft(0xfff3b0)).spin(0.6, 3.0)
            }
            4 => new(Kind::Star).size(8.0, 2.0).life(0.55).color(soft(0xffe25e)).spin(t, 5.0),
            5 => {
                new(Kind::Heart).size(7.0, 3.0).life(0.65).color(soft(0xff6f91)).forces(-70.0, 1.0)
            }
            6 => new(Kind::Flame).size(7.0, 1.0).life(0.4).colors(soft(0xffd45e), soft(0xff4a1a)),
            7 => new(Kind::Flake)
                .size(7.0, 4.0)
                .life(0.8)
                .color(soft(0xe6f8ff))
                .spin(t, 1.5)
                .forces(40.0, 1.0),
            8 => {
                let c = CONFETTI[(t * 60.0) as usize % CONFETTI.len()];
                new(Kind::Shard)
                    .size(6.0, 4.0)
                    .life(0.7)
                    .color(soft(c))
                    .spin(t, 9.0)
                    .forces(220.0, 1.5)
            }
            9 => {
                let c = [0x7cc24a, 0xe0a030, 0xd4682c][(t * 40.0) as usize % 3];
                new(Kind::Shard)
                    .size(7.0, 5.0)
                    .life(0.9)
                    .color(soft(c))
                    .spin(t, 4.0)
                    .forces(90.0, 2.0)
            }
            10 => {
                let c = CONFETTI[(t * 9.0) as usize % CONFETTI.len()];
                new(Kind::Dot)
                    .vel(v2(0.0, 0.0))
                    .size(r * 0.34, 1.0)
                    .life(0.42)
                    .color(fade(rgb(c), 0.6))
            }
            11 => new(Kind::Note).size(9.0, 6.0).life(0.8).color(soft(0xffffff)).forces(-60.0, 1.0),
            12 => new(Kind::Spark)
                .vel(vel * -0.25 + drift * 9.0)
                .size(3.0, 1.0)
                .life(0.22)
                .color(soft(0x9fe8ff)),
            _ => new(Kind::Dot)
                .size(r * 0.2, 1.0)
                .life(0.7)
                .color(fade(lighter(color, 0.15), 0.7))
                .forces(320.0, 1.0),
        }
    });
}

// ---------------------------------------------------------------- pops

/// The end of a blob, the way it wanted.
pub fn pop(ps: &mut Particles, pop: u8, at: Vector2, travel: Vector2, color: Color, r: f32) {
    if pop == 0 || pop == 11 {
        effects::pop(ps, at, travel, color, r);
        if pop == 11 {
            // twice as good
            ps.add(
                Particle::new(Kind::Ring, at)
                    .size(r, r * 6.0)
                    .life(0.5)
                    .delay(0.22)
                    .color(lighter(color, 0.6)),
            );
            ps.burst(16, |g| {
                let p =
                    Particle::new(Kind::Star, at).delay(0.22).vel(g.dir() * g.range(300.0, 700.0));
                p.size(g.range(9.0, 14.0), 3.0)
                    .life(0.6)
                    .color(lighter(color, 0.4))
                    .forces(300.0, 1.6)
                    .spin(g.unit(), 8.0)
            });
        }
        return;
    }
    // What it takes for everybody to notice.
    ps.add(
        Particle::new(Kind::Glow, at).size(r * 6.0, r * 3.0).life(0.3).color(lighter(color, 0.3)),
    );
    ps.add(Particle::new(Kind::Dot, at).size(r * 1.7, r * 0.3).life(0.12).color(Color::WHITE));
    ps.add(Particle::new(Kind::Ring, at).size(r, r * 4.2).life(0.4).color(lighter(color, 0.5)));
    let own = [color, lighter(color, 0.25), darker(color, 0.12)];
    match pop {
        1 => ps.burst(46, |g| {
            let vel = g.dir() * g.range(140.0, 760.0) + travel * 160.0 + v2(0.0, -260.0);
            let c = if g.unit() < 0.4 { color } else { rgb(g.pick(&CONFETTI)) };
            let p = Particle::new(Kind::Shard, at).vel(vel).size(g.range(6.0, 11.0), 5.0);
            p.life(g.range(0.9, 1.6))
                .color(c)
                .forces(700.0, 1.8)
                .spin(g.unit() * TAU, g.range(-14.0, 14.0))
        }),
        2 => ps.burst(26, |g| {
            let p = Particle::new(Kind::Bubble, at + g.dir() * r * 0.7)
                .vel(g.dir() * g.range(60.0, 420.0));
            let size = g.range(6.0, 17.0);
            p.size(size, size * 1.2)
                .life(g.range(0.6, 1.3))
                .color(g.pick(&[lighter(color, 0.3), rgb(0xd8f4ff)]))
                .forces(-220.0, 2.4)
        }),
        3 => {
            for i in 0..3 {
                let hub = at + dir(i as f32 * TAU / 3.0 - PI / 2.0) * r * 2.2;
                let (delay, c) = (i as f32 * 0.13, rgb(CONFETTI[(i * 2) % 6]));
                let c = if i == 0 { lighter(color, 0.2) } else { c };
                ps.add(
                    Particle::new(Kind::Glow, hub)
                        .size(90.0, 30.0)
                        .life(0.25)
                        .delay(delay)
                        .color(c),
                );
                for k in 0..14 {
                    let d = dir(k as f32 * TAU / 14.0);
                    ps.add(
                        Particle::new(Kind::Spark, hub)
                            .vel(d * 430.0)
                            .size(6.0, 1.0)
                            .life(0.5)
                            .delay(delay)
                            .colors(Color::WHITE, c)
                            .forces(380.0, 2.0),
                    );
                }
            }
        }
        4 => ps.burst(20, |g| {
            let vel = g.dir() * g.range(120.0, 520.0) + v2(0.0, -120.0);
            let p = Particle::new(Kind::Heart, at).vel(vel).size(g.range(8.0, 17.0), 5.0);
            p.life(g.range(0.6, 1.1))
                .color(g.pick(&[color, rgb(0xff4d6d), rgb(0xff9ab0)]))
                .forces(-60.0, 2.2)
        }),
        5 => ps.burst(34, |g| {
            let vel = g.dir() * g.range(100.0, 620.0) + travel * 200.0 + v2(0.0, -160.0);
            let kind = g.pick(&[Kind::Flake, Kind::Dot]);
            let p = Particle::new(kind, at).vel(vel).size(g.range(4.0, 11.0), 3.0);
            p.life(g.range(0.6, 1.2))
                .color(g.pick(&[Color::WHITE, rgb(0xd9f7ff), lighter(color, 0.5)]))
                .forces(620.0, 1.4)
                .spin(g.unit(), 3.0)
        }),
        6 => {
            ps.burst(22, |g| {
                let p = Particle::new(Kind::Smoke, at + g.dir() * r * 0.4)
                    .vel(g.dir() * g.range(40.0, 330.0));
                p.size(g.range(12.0, 20.0), g.range(30.0, 46.0))
                    .life(g.range(0.5, 1.0))
                    .color(fade(g.pick(&own), 0.8))
                    .forces(-60.0, 3.0)
            });
        }
        7 => ps.burst(13, |g| {
            let vel = g.dir() * g.range(160.0, 640.0) + v2(0.0, -320.0);
            let p = Particle::new(Kind::Eye, at).vel(vel).size(g.range(6.0, 12.0), 6.0);
            p.life(g.range(1.0, 1.7)).forces(1300.0, 0.2).spin(0.0, g.range(-12.0, 12.0))
        }),
        8 => {
            ps.burst(30, |g| {
                let d = g.dir();
                let p = Particle::new(Kind::Star, at + d * r).vel(d * g.range(60.0, 460.0));
                p.size(g.range(5.0, 12.0), 1.0)
                    .life(g.range(0.5, 1.2))
                    .color(g.pick(&[rgb(0xfff0a8), lighter(color, 0.5), Color::WHITE]))
                    .forces(-30.0, 2.6)
                    .spin(g.unit(), 6.0)
            });
            ps.add(
                Particle::new(Kind::GlowRing, at).size(r, r * 7.0).life(0.7).color(rgb(0xffe9a0)),
            );
        }
        9 => ps.burst(26, |g| {
            let vel = g.dir() * g.range(200.0, 820.0) + travel * 260.0 + v2(0.0, -200.0);
            let p = Particle::new(Kind::Shard, at + g.dir() * r * 0.5)
                .vel(vel)
                .size(g.range(8.0, 19.0), 6.0);
            p.life(g.range(0.7, 1.2))
                .color(g.pick(&own))
                .forces(1400.0, 0.4)
                .spin(g.unit() * TAU, g.range(-12.0, 12.0))
        }),
        _ => {
            // Goes up, eyes and all.
            for (dx, size, delay) in [(0.0, 1.0, 0.0), (0.0, 0.8, 0.08), (0.0, 0.6, 0.16)] {
                let p =
                    Particle::new(Kind::Smoke, at + v2(dx, r * delay * 6.0)).vel(v2(0.0, -210.0));
                ps.add(
                    p.size(r * size, r * size * 0.8)
                        .life(1.2)
                        .delay(delay)
                        .color(fade(Color::WHITE, 0.55))
                        .forces(-40.0, 0.4),
                );
            }
            for s in [-1.0, 1.0] {
                let p = Particle::new(Kind::Eye, at + v2(s * r * 0.35, -r * 0.1))
                    .vel(v2(s * 6.0, -210.0));
                ps.add(p.size(r * 0.3, r * 0.24).life(1.2).forces(-40.0, 0.4));
            }
            ps.burst(10, |g| {
                let p = Particle::new(Kind::Dot, at + g.dir() * r)
                    .vel(v2(g.range(-60.0, 60.0), g.range(-240.0, -80.0)));
                p.size(g.range(3.0, 7.0), 1.0)
                    .life(g.range(0.6, 1.1))
                    .color(fade(lighter(color, 0.5), 0.8))
            });
        }
    }
}

// ---------------------------------------------------------------- poses

/// What a celebration does to the body, on top of whatever else it is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Motion {
    /// In radii.
    pub offset: Vector2,
    pub tilt: f32,
    /// Positive = flat.
    pub squash: f32,
    /// How far the hat is off, in radii.
    pub hat: f32,
}

/// `t`: seconds since the good news.
pub fn motion(pose: u8, t: f32) -> Motion {
    let hop = |period: f32, height: f32| {
        let k = (t / period).fract();
        let up = 4.0 * k * (1.0 - k);
        // Flat at the bottom.
        (v2(0.0, -height * up), 0.22 * (1.0 - (up * 4.0).min(1.0)) - 0.08 * up)
    };
    let still = Motion::default();
    match pose {
        1 => {
            let (offset, squash) = hop(0.5, 0.9);
            Motion { offset, squash, ..still }
        }
        2 => Motion { offset: v2(0.0, -0.12), tilt: t * 9.0, hat: 0.05, ..still },
        3 => {
            let (offset, squash) = hop(0.9, 1.5);
            let k = (t / 0.9).fract();
            let turn = ((k - 0.15) / 0.7).clamp(0.0, 1.0);
            Motion { offset, squash, tilt: -TAU * turn * turn * (3.0 - 2.0 * turn), ..still }
        }
        4 => Motion {
            offset: v2(0.28 * (t * 9.0).sin(), 0.0),
            tilt: 0.35 * (t * 9.0 + 0.7).sin(),
            squash: 0.06 * (t * 18.0).sin(),
            ..still
        },
        5 => Motion { squash: -0.2 * (t * 6.0).sin().max(-0.4), ..still },
        6 => Motion {
            offset: v2(0.8 * (t * 2.6).sin(), -0.16 * (t * 10.4).sin().abs()),
            tilt: 0.25 * (t * 2.6).cos(),
            ..still
        },
        7 => Motion {
            offset: v2(0.0, -0.2 * (t * 8.0).sin().abs()),
            tilt: 0.3 * if (t * 2.6).fract() < 0.5 { 1.0 } else { -1.0 },
            ..still
        },
        8 => {
            let k = (t / 1.1).fract();
            let up = (4.0 * k * (1.0 - k)).max(0.0);
            Motion { hat: 1.5 * up, squash: 0.1 * (1.0 - up), ..still }
        }
        9 => {
            let (offset, squash) = hop(0.7, 0.3);
            Motion { offset, squash, ..still }
        }
        10 => Motion {
            offset: v2(0.06 * (t * 21.0).sin(), -(t * 1.6).min(1.5) - 0.1 * (t * 4.0).sin()),
            tilt: 0.06 * (t * 5.0).sin(),
            squash: -0.08,
            ..still
        },
        11 => Motion { offset: v2(0.0, -0.35 - 0.1 * (t * 2.2).sin()), ..still },
        _ => still,
    }
}

/// Lights behind a celebrating blob.
pub fn backlight(b: &mut Brush, glow: &mut Brush, pose: u8, at: Vector2, r: f32, t: f32) {
    match pose {
        7 => {
            for i in 0..6 {
                let a = t * 1.8 + i as f32 * TAU / 6.0;
                let c = rgb(CONFETTI[(i + (t * 4.0) as usize) % 6]);
                let beam = [at, at + dir(a - 0.16) * r * 3.2, at + dir(a + 0.16) * r * 3.2];
                glow.gradient_quad(
                    [beam[0], beam[1], beam[2], beam[0]],
                    [fade(c, 0.6), fade(c, 0.0), fade(c, 0.0), fade(c, 0.6)],
                );
            }
        }
        11 => {
            for i in 0..12 {
                let a = t * 0.6 + i as f32 * TAU / 12.0;
                let long = r * if i % 2 == 0 { 2.5 } else { 2.0 };
                let c = rgb(0xffe27a);
                let ray = [
                    at + dir(a - 0.1) * r * 1.15,
                    at + dir(a) * long,
                    at + dir(a + 0.1) * r * 1.15,
                ];
                b.poly(&ray, fade(c, 0.8));
            }
            glow.glow(at, r * 2.8, fade(rgb(0xffd76a), 0.5));
        }
        _ => {}
    }
}

/// Things that fly about during a celebration; called every frame.
pub fn celebrate(ps: &mut Particles, pose: u8, at: Vector2, r: f32, dt: f32) {
    match pose {
        9 if ps.rng.chance(26.0, dt) => ps.burst(1, |g| {
            let p = Particle::new(Kind::Shard, at + v2(g.range(-2.6, 2.6) * r, -r * 3.4));
            let c = rgb(g.pick(&CONFETTI));
            p.vel(v2(g.range(-30.0, 30.0), 60.0))
                .size(7.0, 6.0)
                .life(1.3)
                .color(c)
                .forces(160.0, 1.0)
                .spin(g.unit() * TAU, 8.0)
        }),
        10 if ps.rng.chance(50.0, dt) => ps.burst(1, |g| {
            let p = Particle::new(Kind::Flame, at + v2(g.range(-0.4, 0.4) * r, r * 0.9));
            p.vel(v2(g.range(-30.0, 30.0), 330.0))
                .size(11.0, 2.0)
                .life(0.32)
                .colors(rgb(0xffe07a), rgb(0xff4a1a))
        }),
        5 if ps.rng.chance(5.0, dt) => ps.burst(1, |g| {
            let p = Particle::new(Kind::Star, at + v2(g.pick(&[-1.0, 1.0]) * r * 1.2, -r * 0.5));
            p.vel(v2(0.0, -50.0)).size(9.0, 3.0).life(0.5).color(rgb(0xfff0a8)).spin(g.unit(), 4.0)
        }),
        _ => {}
    }
}
