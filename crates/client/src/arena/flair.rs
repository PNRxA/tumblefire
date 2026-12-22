//! The rest of what makes a blob somebody's own: what is painted on it, what it leaves behind, how
//! it goes and how it celebrates. All of it keeps the blob's colour recognisable, and small or
//! brief enough not to be in the way of a fight.
//!
//! Patterns are a second ink on the same sticker: a darker or lighter tone of the blob's own
//! colour, never another one. The rest is what a street has to offer: spray, scrap paper, sparks.

use super::brush::*;
use super::stencil::Stencil;
use super::theme::INK;
use crate::fx::effects;
use crate::fx::particles::{Kind, Particle, Particles};
use godot::builtin::{Color, Vector2};
use std::f32::consts::{PI, TAU};
use tumblefire_core::protocol::look::{PATTERNS, POPS, POSES, TRAILS};

pub const PATTERN_NAMES: [&str; PATTERNS as usize] = [
    "Freckles",
    "Spots",
    "Hazard stripes",
    "Half dipped",
    "Bullseye",
    "Stars",
    "Hearts",
    "Checkers",
    "Swirl",
    "Sunburst",
    "Zigzag",
    "Paint splat",
    "Galaxy",
    "Racing stripe",
];
pub const TRAIL_NAMES: [&str; TRAILS as usize] = [
    "No trail",
    "Dust",
    "Bubbles",
    "Sparks",
    "Stars",
    "Hearts",
    "Embers",
    "Snow",
    "Torn posters",
    "Dead leaves",
    "Rainbow",
    "Music",
    "Static",
    "Wet paint",
];
pub const POP_NAMES: [&str; POPS as usize] = [
    "Splat",
    "Ticker tape",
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
    "Paper rain",
    "Lift-off",
    "Glory",
];

/// The inks that posters are printed in, and the paper.
const SCRAPS: [u32; 6] = [0xff5a1f, 0x27a4dc, 0xffc21a, 0x5fbf2a, 0xff2d78, 0xf6efdf];

// ---------------------------------------------------------------- patterns

/// By number, on a unit circle; `d` and `l` are the dark and the light ink. The face covers the
/// middle, so whatever matters is near the edge.
const PATTERNS_ART: [&str; PATTERNS as usize] = [
    // Freckles
    "gd 38 -80 66 -70 78 -44 60 -34 40 -48; gd -84 14 -62 6 -50 30 -62 52 -82 40; gd 20 60 48 54 56 72 34 86 14 80;
     od -58 -56 8 7; od -42 -68 5 5; od -70 -38 5 5; od 78 14 7 7; od 70 32 5 5; od -20 78 7 6; od -4 86 4 4",
    // Spots
    "gd -6 -92 20 -94 30 -72 14 -54 -8 -60 -16 -76; gd 62 -52 86 -44 90 -14 66 -4 50 -22; gd 56 34 80 34 74 64 50 70 40 52;
     gd -12 58 14 60 18 88 -10 94 -22 76; gd -80 28 -56 22 -44 44 -58 68 -78 58; gd -90 -46 -62 -60 -44 -40 -54 -14 -80 -12;
     od -40 -84 6 6; od 46 -74 7 6; od 92 12 6 7; od 34 84 5 5; od -36 78 6 6; od -92 6 5 6",
    // Hazard stripes
    "pd -100 -62 -62 -100 -38 -100 -100 -38; pd -100 8 -48 -44 -40 -56 8 -100 40 -100 -100 40;
     pd -100 84 -30 16 -22 4 100 -100 100 -84 -84 100 -100 100; pd -52 100 24 26 30 14 100 -52 100 -20 -20 100;
     pd 26 100 100 26 100 56 56 100; pl -64 -14 -56 -24 -50 -20 -60 -10; pl 40 -46 48 -52 52 -48 44 -40",
    // Half dipped
    "pl,9 -100 6 -78 10 -72 44 -60 44 -56 12 -36 6 -30 26 -18 26 -14 4 8 8 12 58 26 58 30 10 48 4 54 30 66 30 70 8 100 4 100 -100 -100 -100;
     ol -48 58 5 7; ol 60 46 5 8; dd,10",
    // Bullseye
    "ad,17 0 0 78 78 0 360; ad,13 0 0 46 46 0 360; sd,5 58 -58 74 -40; sd,5 58 -58 40 -70; sd,5 58 -58 70 -74; ok 58 -58 8 8",
    // Stars
    "tl 62 -52 34 14 20; tl -66 38 30 13 -10; tl,5 24 74 20 9 30; tl -44 -72 18 8 8; tl 82 22 14 6 0; tl -90 -14 11 5 20; pd,1 60 -56 74 -44 71 -41 57 -53",
    // Hearts
    "gl 58 -60 72 -74 90 -58 84 -36 66 -16 46 -36 40 -56 50 -70; pd 64 -64 58 -48 68 -42 62 -18 66 -40 56 -46; gl -70 34 -58 24 -44 38 -50 56 -66 70 -82 54 -86 38 -78 28;
     gl 28 62 38 56 48 66 42 78 30 88 18 78 14 66 20 58; gl -52 -76 -44 -82 -36 -74 -40 -64 -50 -56 -60 -64 -62 -74 -58 -80; ol 88 18 6 6; ol -90 -20 5 5",
    // Checkers
    "pd -92 -92 -56 -92 -56 -56 -92 -56; pd -20 -92 18 -92 18 -56 -20 -56; pd 54 -92 92 -92 92 -56 54 -56; pd -56 -56 -20 -56 -20 -20 -56 -20;
     pd 18 -56 54 -56 54 -20 18 -20; pd -92 -20 -56 -20 -56 18 -92 18; pd -20 -20 18 -20 18 18 -20 18; pd 54 -20 92 -20 92 18 54 18;
     pd -56 18 -20 18 -20 54 -56 54; pd 18 18 54 18 54 54 18 54; pd -92 54 -56 54 -56 92 -92 92; pd -20 54 18 54 18 92 -20 92; pd 54 54 92 54 92 92 54 92",
    // Swirl
    "gl 0 0 20 -30 62 -46 98 -30 100 -4 74 -20 44 -16 22 0; gl 0 0 20 26 14 66 -18 98 -44 92 -18 64 -14 34 -8 14; gl 0 0 -32 10 -66 -8 -86 -46 -66 -72 -54 -44 -34 -22 -14 -12",
    // Sunburst
    "pl 0 0 -14 -100 14 -100; pl 0 0 58 -82 80 -62; pl 0 0 100 -14 100 14; pl 0 0 82 58 62 80; pl 0 0 14 100 -14 100; pl 0 0 -58 82 -80 62; pl 0 0 -100 14 -100 -14; pl 0 0 -82 -58 -62 -80",
    // Zigzag
    "pd -100 -40 -76 -70 -50 -44 -26 -74 0 -48 26 -76 50 -46 74 -72 100 -42 100 -16 74 -46 50 -20 26 -50 0 -22 -26 -48 -50 -18 -76 -44 -100 -14;
     pd -100 40 -76 14 -50 42 -26 16 0 44 26 14 50 42 74 16 100 40 100 66 74 42 50 68 26 40 0 70 -26 42 -50 68 -76 40 -100 66",
    // Paint splat
    "gl 20 -92 44 -76 70 -70 66 -50 92 -36 74 -18 60 -26 44 -8 40 -36 16 -40 26 -60 6 -74; gl -88 0 -66 4 -58 -10 -46 10 -26 16 -42 34 -34 60 -54 48 -76 64 -72 38 -94 28;
     ol 88 0 7 7; ol 8 -50 5 5; ol -20 50 7 6; ol -40 78 5 5; ol 40 66 14 12; ol 62 58 5 5; ol 30 86 5 4; sl,5 46 -14 46 14; ol 46 16 5 7",
    // Galaxy
    "gd -100 -100 40 -100 10 -66 -30 -44 -50 0 -100 30; gd 100 100 -40 100 -6 66 34 46 56 4 100 -30; ol 62 -56 19 19; al,6 62 -56 32 10 20 160; cd,4 48 -62 60 -58 78 -62",
    // Racing stripe
    "pl 22 -100 52 -100 50 -40 56 -34 52 100 22 100 24 30 20 22; pl 60 -100 68 -100 68 100 60 100; pd 26 60 38 56 36 66 28 68",
];

/// `body` maps the unit circle to the body and turns with it.
pub fn paint_pattern(b: &mut Brush, body: &Xf, r: f32, pattern: u8, color: Color, t: f32) {
    let (dark, light) = (darker(color, 0.36), lighter(color, 0.5));
    let Some(art) = PATTERNS_ART.get(pattern as usize) else { return };
    b.stamp(&Stencil::within(art, 0.93), body, r, |letter| match letter {
        b'l' => light,
        b'k' => darker(color, 0.75),
        _ => dark,
    });
    if pattern == 12 {
        for i in 0..13u32 {
            let at = dir(hash(i * 3) * TAU) * (0.45 + 0.42 * hash(i * 3 + 1));
            let twinkle = 0.5 + 0.5 * (t * (1.5 + hash(i)) + i as f32).sin();
            let size = (0.05 + 0.06 * hash(i * 3 + 2)) * (0.8 + 0.4 * twinkle);
            let pts = star_points(at, size, size * 0.35, 4, 0.0);
            b.star(body.p(at), &body.all(&pts), light, light);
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
    let soft = |c: u32| fade(rgb(c), 0.9);
    ps.burst(1, |g| {
        let at = behind + g.dir() * r * 0.55;
        let drift = g.dir() * 26.0;
        let new = |kind| Particle::new(kind, at).vel(vel * 0.08 + drift);
        match trail {
            1 => new(Kind::Smoke).size(5.0, 13.0).life(0.45).color(soft(0xcfc4ae)),
            2 => {
                new(Kind::Bubble).size(4.0, 9.0).life(0.7).color(soft(0xbfe4ee)).forces(-90.0, 1.0)
            }
            // off a grinder
            3 => new(Kind::Spark)
                .vel(vel * -0.2 + drift * 7.0 + v2(0.0, -120.0))
                .size(3.4, 1.0)
                .life(0.45)
                .colors(rgb(0xffc21a), soft(0xff5a1f))
                .forces(900.0, 0.4),
            4 => new(Kind::Star).size(9.0, 3.0).life(0.55).color(soft(0xffc21a)).spin(t, 5.0),
            5 => {
                new(Kind::Heart).size(8.0, 4.0).life(0.65).color(soft(0xff2d78)).forces(-70.0, 1.0)
            }
            6 => new(Kind::Flame).size(8.0, 1.0).life(0.4).colors(soft(0xffc21a), soft(0xf0322f)),
            7 => new(Kind::Flake)
                .size(7.0, 4.0)
                .life(0.8)
                .color(soft(0xeef4f2))
                .spin(t, 1.5)
                .forces(40.0, 1.0),
            8 => {
                let c = SCRAPS[(t * 60.0) as usize % SCRAPS.len()];
                new(Kind::Shard)
                    .size(8.0, 5.0)
                    .life(0.8)
                    .color(soft(c))
                    .spin(t, 7.0)
                    .forces(180.0, 2.0)
            }
            9 => {
                let c = [0xa2754c, 0xc78a26, 0x9a4326][(t * 40.0) as usize % 3];
                new(Kind::Shard)
                    .size(7.0, 6.0)
                    .life(1.0)
                    .color(soft(c))
                    .spin(t, 3.0)
                    .forces(70.0, 2.4)
            }
            // out of six cans, one after the other
            10 => {
                let c = SCRAPS[(t * 9.0) as usize % 5];
                new(Kind::Dot)
                    .vel(v2(0.0, 0.0))
                    .size(r * 0.3, 1.0)
                    .life(0.45)
                    .color(fade(rgb(c), 0.85))
            }
            11 => {
                new(Kind::Note).size(10.0, 7.0).life(0.8).color(soft(0xf6efdf)).forces(-60.0, 1.0)
            }
            12 => new(Kind::Spark)
                .vel(vel * -0.25 + drift * 9.0)
                .size(3.4, 1.0)
                .life(0.22)
                .color(soft(0x8fdcf5)),
            // what has not dried yet comes off
            _ => new(Kind::Dot)
                .vel(vel * 0.05)
                .size(r * 0.2, 2.0)
                .life(0.7)
                .color(darker(color, 0.1))
                .forces(520.0, 1.0),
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
            let c = if g.unit() < 0.4 { color } else { rgb(g.pick(&SCRAPS)) };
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
                .color(g.pick(&[lighter(color, 0.3), rgb(0xf6efdf)]))
                .forces(-220.0, 2.4)
        }),
        3 => {
            for i in 0..3 {
                let hub = at + dir(i as f32 * TAU / 3.0 - PI / 2.0) * r * 2.2;
                let (delay, c) = (i as f32 * 0.13, rgb(SCRAPS[(i * 2) % 6]));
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
                .color(g.pick(&[color, rgb(0xff2d78), rgb(0xf6efdf)]))
                .forces(-60.0, 2.2)
        }),
        5 => ps.burst(34, |g| {
            let vel = g.dir() * g.range(100.0, 620.0) + travel * 200.0 + v2(0.0, -160.0);
            let kind = g.pick(&[Kind::Flake, Kind::Dot]);
            let p = Particle::new(kind, at).vel(vel).size(g.range(4.0, 11.0), 3.0);
            p.life(g.range(0.6, 1.2))
                .color(g.pick(&[Color::WHITE, rgb(0xcfe6ea), lighter(color, 0.5)]))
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
                    .color(g.pick(&[rgb(0xffc21a), lighter(color, 0.5), rgb(0xf6efdf)]))
                    .forces(-30.0, 2.6)
                    .spin(g.unit(), 6.0)
            });
            ps.add(
                Particle::new(Kind::GlowRing, at).size(r, r * 7.0).life(0.7).color(rgb(0xffc21a)),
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

/// What is printed behind a celebrating blob.
pub fn backlight(b: &mut Brush, glow: &mut Brush, pose: u8, at: Vector2, r: f32, t: f32) {
    let wedge = |b: &mut Brush, a: f32, half: f32, from: f32, to: f32, c: Color| {
        let quad = [
            at + dir(a - half * 0.6) * from,
            at + dir(a - half) * to,
            at + dir(a + half) * to,
            at + dir(a + half * 0.6) * from,
        ];
        b.poly(&quad, c);
    };
    match pose {
        7 => {
            // coloured gels on six lamps, none of them in time
            for i in 0..6 {
                let a = t * 1.8 + i as f32 * TAU / 6.0;
                let c = rgb(SCRAPS[(i + (t * 4.0) as usize) % 5]);
                wedge(b, a, 0.24, r, r * 2.75, rgb(INK));
                wedge(b, a, 0.2, r, r * 2.65, c);
            }
            glow.glow(at, r * 2.4, fade(rgb(0xff2d78), 0.25));
        }
        11 => {
            // the sort of rays that are only printed behind heroes and washing powder
            for (more, c) in [(0.09, INK), (0.0, 0xffc21a)] {
                for i in 0..12 {
                    let a = t * 0.6 + i as f32 * TAU / 12.0;
                    let long = if i % 2 == 0 { 2.5 } else { 2.05 };
                    wedge(b, a, 0.13 + more * 0.45, r * 1.1, r * (long + more), rgb(c));
                }
            }
            glow.glow(at, r * 2.8, fade(rgb(0xffc21a), 0.35));
        }
        _ => {}
    }
}

/// Things that fly about during a celebration; called every frame.
pub fn celebrate(ps: &mut Particles, pose: u8, at: Vector2, r: f32, dt: f32) {
    match pose {
        9 if ps.rng.chance(26.0, dt) => ps.burst(1, |g| {
            let p = Particle::new(Kind::Shard, at + v2(g.range(-2.6, 2.6) * r, -r * 3.4));
            let c = rgb(g.pick(&SCRAPS));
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
                .colors(rgb(0xffc21a), rgb(0xf0322f))
        }),
        5 if ps.rng.chance(5.0, dt) => ps.burst(1, |g| {
            let p = Particle::new(Kind::Star, at + v2(g.pick(&[-1.0, 1.0]) * r * 1.2, -r * 0.5));
            p.vel(v2(0.0, -50.0)).size(9.0, 3.0).life(0.5).color(rgb(0xffc21a)).spin(g.unit(), 4.0)
        }),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pattern_can_be_cut() {
        let wrong: Vec<_> =
            PATTERNS_ART.iter().filter_map(|art| Stencil::cut(art, Some(0.93)).err()).collect();
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}
