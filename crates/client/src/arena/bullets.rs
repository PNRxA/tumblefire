//! Bullets: a body per kind, and a trail that remembers where each one has been.

use super::brush::*;
use super::theme::*;
use crate::fx::particles::{Kind, Particle, Particles};
use crate::style::colors::PAPER_WHITE;
use crate::view::BulletView;
use godot::builtin::{Color, Vector2};
use std::collections::{BTreeMap, VecDeque};
use std::f32::consts::{PI, TAU};
use tumblefire_core::protocol::*;

const TRAIL_SECONDS: f32 = 0.13;
/// Bullets with a larger radius fly behind players, in pixels.
const LARGE: f32 = 12.0;

/// The colour that tells bullets apart; plain ones carry their owner's.
pub fn kind_color(kind: BulletFlags, owner: Color) -> Color {
    let special = [
        (BulletFlags::STICKY, 0xff8fd0),
        (BulletFlags::WELL, 0xa36bff),
        (BulletFlags::SWAP, 0x35e0c8),
        (BulletFlags::TETHER, 0xff7f9f),
        (BulletFlags::SHOCK, 0xfff04a),
        (BulletFlags::EXPLOSIVE, 0xff7a2e),
        (BulletFlags::FIRE, FIRE),
        (BulletFlags::POISON, POISON),
        (BulletFlags::ICE, ICE),
        (BulletFlags::LEECH, 0xff4568),
        (BulletFlags::HOMING, 0xff7bf0),
        (BulletFlags::GHOST, 0xdfe6ff),
        (BulletFlags::FUSE, 0xffb03a),
        (BulletFlags::SWELLING, 0xff8a8a),
        (BulletFlags::SPLITTING, 0xffe25e),
        (BulletFlags::PIERCING, 0xb9f3ff),
        (BulletFlags::ARCING, 0xa5b8ff),
        (BulletFlags::MARKING, 0xfff07a),
        (BulletFlags::WOBBLY, 0xffd23f),
        (BulletFlags::KIND, 0xffb3c9),
    ];
    special.iter().find(|s| kind.contains(s.0)).map_or(owner, |s| rgb(s.1))
}

#[derive(Default)]
pub struct Bullets {
    trails: BTreeMap<BulletId, Trail>,
    time: f32,
}

struct Trail {
    /// Newest last: position and time.
    points: VecDeque<(Vector2, f32)>,
    kind: BulletFlags,
    color: Color,
    width: f32,
    seen: f32,
}

impl Bullets {
    pub fn clear(&mut self) {
        self.trails.clear();
    }

    /// Kind and colour of a bullet that is or was recently visible.
    pub fn info(&self, id: BulletId) -> Option<(BulletFlags, Color)> {
        self.trails.get(&id).map(|t| (t.kind, t.color))
    }
    /// Extends the trail to where the bullet ended.
    pub fn end(&mut self, id: BulletId, at: Vector2) {
        let now = self.time;
        if let Some(t) = self.trails.get_mut(&id) {
            t.points.push_back((at, now));
        }
    }

    pub fn update(
        &mut self,
        bullets: &[BulletView],
        owner_color: impl Fn(PlayerId) -> Color,
        dt: f32,
        ps: &mut Particles,
    ) {
        self.time += dt;
        let now = self.time;
        for b in bullets {
            let kind = b.state.kind;
            let color = kind_color(kind, owner_color(b.state.owner));
            let pos = px(b.pos);
            let trail = self.trails.entry(b.state.id).or_insert_with(|| Trail {
                points: VecDeque::new(),
                kind,
                color,
                width: 0.0,
                seen: now,
            });
            // Ids are reused eventually. No trail through portals, either.
            let far = (px(b.vel).length() * dt * 2.5).max(120.0);
            if trail.points.back().is_some_and(|p| p.0.distance_to(pos) > far) {
                trail.points.clear();
            }
            trail.points.push_back((pos, now));
            (trail.kind, trail.color) = (kind, color);
            trail.width = (b.state.radius.get() * PIXELS_PER_METRE * 1.9).max(6.0);
            trail.seen = now;
            emit(kind, pos, px(b.vel), color, dt, ps);
        }
        self.trails.retain(|_, t| {
            while t.points.front().is_some_and(|p| now - p.1 > TRAIL_SECONDS) {
                t.points.pop_front();
            }
            now - t.seen < TRAIL_SECONDS
        });
    }

    pub fn paint_trails(&self, b: &mut Brush, glow: &mut Brush) {
        for t in self.trails.values() {
            let has = |f| t.kind.contains(f);
            // How each kind disturbs the air: how wide, how far it swerves, and where it is broken.
            let slim = has(BulletFlags::PIERCING) || has(BulletFlags::GHOST);
            let wide = if slim {
                0.7
            } else if has(BulletFlags::HEAVY) || has(BulletFlags::EXPLOSIVE) {
                1.25
            } else {
                1.0
            };
            let swerve = if has(BulletFlags::SHOCK) {
                0.9
            } else if has(BulletFlags::WOBBLY) || has(BulletFlags::HOMING) {
                0.35
            } else {
                0.0
            };
            let broken = has(BulletFlags::GHOST) || has(BulletFlags::BOUNCY);
            let n = t.points.len();
            let strip = |width: f32, alpha: f32, color: Color| -> Vec<_> {
                (0..n)
                    .map(|i| {
                        let (p, at) = t.points[i];
                        let k = 1.0 - (self.time - at) / TRAIL_SECONDS;
                        let way = t.points[(i + 1).min(n - 1)].0 - t.points[i.saturating_sub(1)].0;
                        let side = v2(-way.y, way.x).normalized_or_zero();
                        // Fixed in the air, so that it does not wriggle along with the bullet.
                        let phase = (at * 173.0).sin();
                        let gap = if broken && (at * 31.0).fract() < 0.4 { 0.0 } else { 1.0 };
                        let p = p + side * (t.width * swerve * phase * (1.0 - k));
                        (p, t.width * wide * width * k.max(0.05), fade(color, alpha * k * gap))
                    })
                    .collect()
            };
            b.ribbon(&strip(1.9, 0.4, rgb(INK)));
            b.ribbon(&strip(1.4, 0.95, t.color));
            b.ribbon(&strip(0.5, 0.9, rgb(PAPER_WHITE)));
            glow.ribbon(&strip(2.6, 0.28, t.color));
        }
    }

    /// Either those that could hide a player, or the others.
    pub fn paint(
        &self,
        bullets: &[BulletView],
        owner_color: impl Fn(PlayerId) -> Color,
        large: bool,
        b: &mut Brush,
        glow: &mut Brush,
    ) {
        // Many lights in one place would only be white.
        let shine = (16.0 / bullets.len().max(1) as f32).min(1.0);
        for s in bullets {
            let owner = owner_color(s.state.owner);
            let r = (s.state.radius.get() * PIXELS_PER_METRE).max(3.5);
            if (r > LARGE) == large {
                body(b, glow, s.state.kind, px(s.pos), px(s.vel), r, owner, shine, self.time);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn body(
    b: &mut Brush,
    glow: &mut Brush,
    kind: BulletFlags,
    at: Vector2,
    vel: Vector2,
    r: f32,
    owner: Color,
    shine: f32,
    t: f32,
) {
    let has = |f| kind.contains(f);
    let color = kind_color(kind, owner);
    let ink = rgb(INK);
    let along = vel.y.atan2(vel.x);
    let xf = Xf::new(at, along);
    // Ink and a rim of paper, so that nothing behind them can hide them.
    let half = v2((vel.length() * 0.004).min(r * 1.3), 0.0);
    for (grow, c) in [(18.0, ink), (13.0, rgb(PAPER_WHITE))] {
        b.line(xf.p(-half), xf.p(half), r * 2.0 + grow, c);
    }
    glow.glow(at, r * 5.0, fade(color, 0.55 * shine));

    if has(BulletFlags::STICKY) {
        // chewed gum with something ticking inside, faster and brighter once stuck
        let stuck = vel.length() < 5.0;
        let beat = 0.5 + 0.5 * (t * if stuck { 34.0 } else { 12.0 }).sin();
        let r = r * if stuck { 1.5 + 0.25 * beat } else { 1.25 };
        for (grow, c) in [(3.0, ink), (0.0, color)] {
            for i in 0..5 {
                let a = i as f32 * TAU / 5.0 + 0.4;
                b.circle(at + dir(a) * r * 0.55, r * 0.6 + grow, c);
            }
        }
        b.circle(at, r * 0.5, mix(rgb(0x7a1f4a), rgb(0xfff0a0), beat));
        glow.glow(at, r * 4.0, fade(rgb(DANGER), if stuck { 0.7 * beat } else { 0.0 }));
    } else if has(BulletFlags::BOOMERANG) {
        let spin = t * 22.0;
        let arm = |a: f32, grow: f32| (at + dir(spin + a) * r * 2.3, r * 1.1 + grow);
        for (grow, c) in [(5.0, ink), (0.0, lighter(color, 0.25))] {
            for a in [0.0, 1.9] {
                let (tip, width) = arm(a, grow);
                b.taper(at, tip, width * 1.25, width, c);
            }
        }
        b.circle(at, r * 0.35, Color::WHITE);
    } else if has(BulletFlags::EXPLOSIVE) {
        // cartoon bomb with a blinking fuse
        let r = r * 1.25;
        let blink = 0.5 + 0.5 * (t * 26.0).sin();
        b.circle(at, r + 3.0, ink);
        b.circle(at, r, mix(ink, color, 0.15 + 0.5 * blink));
        b.circle(at - v2(0.3, 0.35) * r, r * 0.28, fade(Color::WHITE, 0.8));
        let fuse = xf.p(v2(-r * 1.4, 0.0));
        b.line(xf.p(v2(-r, 0.0)), fuse, 3.5, rgb(0xe8d9b0));
        glow.glow(fuse, r * 2.2, fade(rgb(0xffe27a), 0.5 + 0.5 * blink));
        b.circle(fuse, 3.0, Color::WHITE);
    } else if has(BulletFlags::WELL) {
        // a hole with a rim
        b.circle(at, r * 1.3 + 3.0, ink);
        b.circle(at, r * 1.3, lighter(color, 0.35));
        b.circle(at, r * 0.95, rgb(0x120a1f));
        for i in 0..2 {
            let a = -t * 13.0 + i as f32 * PI;
            b.arc(at, r * 2.0, 3.0, a, a + 1.9, fade(color, 0.9));
        }
    } else if has(BulletFlags::SWAP) {
        // two halves chasing each other
        let a = t * 12.0;
        b.circle(at, r * 1.2 + 3.0, ink);
        b.circle(at, r * 1.2, color);
        b.arc(at, r * 0.6, r * 1.2, a, a + PI, owner);
        for s in [0.0, PI] {
            let tip = at + dir(a + s) * r * 1.9;
            let side = dir(a + s + PI / 2.0);
            b.poly(
                &[
                    tip + side * r,
                    tip - side * r * 0.3 + dir(a + s) * r * 0.6,
                    tip - side * r * 0.3 - dir(a + s) * r * 0.6,
                ],
                Color::WHITE,
            );
        }
    } else if has(BulletFlags::TETHER) {
        // the sticky end of a tongue
        b.circle(at, r * 1.5 + 3.0, ink);
        b.circle(at, r * 1.5, color);
        b.circle(xf.p(v2(r * 0.3, -r * 0.4)), r * 0.45, lighter(color, 0.7));
    } else if has(BulletFlags::GHOST) {
        // sheet with eyes, flapping behind
        let sheet = |grow: f32| -> Vec<Vector2> {
            let (r, tail) = (r * 1.35 + grow, -r * 2.6 - grow);
            let mut pts: Vec<_> =
                (0..=8).map(|i| dir(-PI / 2.0 + i as f32 * PI / 8.0) * r).collect();
            for i in 0..5 {
                let y = r - i as f32 * r / 2.0;
                let flap = if i % 2 == 0 { 0.0 } else { r * 0.7 };
                pts.push(v2(tail + flap + (t * 20.0 + i as f32).sin() * 2.0, y));
            }
            pts.iter().map(|&p| xf.p(p)).collect()
        };
        b.star(at, &sheet(3.0), fade(ink, 0.9), fade(ink, 0.5));
        b.star(at, &sheet(0.0), fade(Color::WHITE, 0.9), fade(mix(color, owner, 0.4), 0.55));
        for y in [-0.45, 0.45] {
            b.circle(xf.p(v2(r * 0.35, y * r)), r * 0.28, ink);
        }
    } else if has(BulletFlags::PIERCING) {
        // dart
        let dart =
            [v2(-2.8, 0.0), v2(-0.6, -0.85), v2(2.6, 0.0), v2(-0.6, 0.85)].map(|p| xf.p(p * r));
        b.poly(&inset(&dart, -3.0), ink);
        b.poly(&dart, color);
        b.poly(&[v2(-1.6, 0.0), v2(-0.3, -0.35), v2(1.6, 0.0)].map(|p| xf.p(p * r)), Color::WHITE);
    } else if has(BulletFlags::HOMING) {
        // rocket with fins
        for s in [-1.0, 1.0] {
            let fin =
                [v2(-0.4, 0.4 * s), v2(-1.9, 1.7 * s), v2(-1.5, 0.2 * s)].map(|p| xf.p(p * r));
            b.poly(&inset(&fin, -2.5), ink);
            b.poly(&fin, lighter(color, 0.3));
        }
        b.line(xf.p(v2(-r, 0.0)), xf.p(v2(r, 0.0)), r * 2.0 + 5.0, ink);
        b.line(xf.p(v2(-r, 0.0)), xf.p(v2(r, 0.0)), r * 2.0, color);
        b.circle(xf.p(v2(r * 0.9, 0.0)), r * 0.55, Color::WHITE);
    } else if has(BulletFlags::ICE) {
        let shard = star_points(at, r * 1.8, r * 0.9, 4, along + PI / 2.0 + t * 3.0);
        b.poly(&star_points(at, r * 1.8 + 4.0, r * 0.9 + 3.0, 4, along + PI / 2.0 + t * 3.0), ink);
        b.star(at, &shard, Color::WHITE, color);
    } else if has(BulletFlags::HEAVY) {
        b.circle(at, r + 3.0, ink);
        b.circle(at, r, rgb(0x59627a));
        b.arc(at, r * 0.72, r * 0.3, PI, PI * 1.5, rgb(0xaab4ca));
        b.ring(at, r, 2.0, owner);
    } else {
        // Capsule stretched by speed, hot in the middle.
        b.line(xf.p(-half), xf.p(half), r * 2.0 + 5.0, ink);
        b.line(xf.p(-half), xf.p(half), r * 2.0, lighter(color, 0.25));
        b.line(xf.p(-half * 0.4), xf.p(half), r * 1.05, lighter(color, 0.85));
    }

    // Traits that combine with any of the above.
    if has(BulletFlags::SEEKING) {
        // cue ball stripe and a sight
        let a = -t * 5.0;
        b.ring(at, r * 1.9, 2.2, fade(Color::WHITE, 0.55));
        for i in 0..3 {
            let d = dir(a + i as f32 * TAU / 3.0);
            b.line(at + d * r * 1.6, at + d * r * 2.4, 3.0, Color::WHITE);
        }
    }
    if has(BulletFlags::FUSE) {
        let tip = xf.p(v2(-r * 2.1, r * 0.5 * (t * 30.0).sin()));
        b.line(xf.p(v2(-r * 0.8, 0.0)), tip, 3.0, rgb(0xe8d9b0));
        let spark = star_points(tip, 8.0, 3.0, 4, t * 25.0);
        b.star(tip, &spark, Color::WHITE, rgb(0xffb03a));
        glow.glow(tip, 34.0, fade(rgb(0xffb03a), 0.8));
    }
    if has(BulletFlags::SWELLING) {
        // a balloon's shine and knot
        b.circle(xf.p(v2(-r * 1.05, 0.0)), r * 0.22 + 1.0, darker(color, 0.35));
        b.arc(at, r * 0.7, r * 0.2, -PI * 0.9, -PI * 0.5, fade(Color::WHITE, 0.85));
    }
    if has(BulletFlags::SPLITTING) {
        for i in 0..3 {
            b.circle(at + dir(t * 14.0 + i as f32 * TAU / 3.0) * r * 1.3, r * 0.45, rgb(0xfff2a8));
        }
    }
    if has(BulletFlags::SHOCK) {
        // little arcs that jump around
        let frame = (t * 30.0) as u32;
        for i in 0..3 {
            let k = frame * 7 + i;
            let a = hash(k) * TAU;
            let bolt = [
                at + dir(a) * r * 0.9,
                at + dir(a + 0.5) * r * 1.6,
                at + dir(a + 0.1) * r * 2.0,
                at + dir(a + 0.7) * r * 2.8,
            ];
            b.polyline(&bolt, 2.4, rgb(0xfffbc0));
            glow.polyline(&bolt, 7.0, fade(rgb(0xfff04a), 0.5));
        }
    }
    if has(BulletFlags::BOUNCY) {
        let k = r * 1.75 + (t * 18.0).sin();
        b.arc(at, k, 2.5, t * 8.0, t * 8.0 + 2.0, lighter(owner, 0.5));
        b.arc(at, k, 2.5, t * 8.0 + PI, t * 8.0 + PI + 2.0, lighter(owner, 0.5));
    }
    if has(BulletFlags::LEECH) {
        for i in 0..2 {
            let a = t * 11.0 + i as f32 * PI;
            glow.circle(at + dir(a) * r * 1.8, r * 0.6, fade(rgb(0xff4568), 0.9));
        }
    }
    if has(BulletFlags::DEFLECTED) {
        b.ring(at, r * 2.1, 2.5, fade(Color::WHITE, 0.9));
        glow.ring(at, r * 2.1, 8.0, fade(rgb(SHIELD), 0.5));
    }
}

fn emit(kind: BulletFlags, at: Vector2, vel: Vector2, color: Color, dt: f32, ps: &mut Particles) {
    let has = |f| kind.contains(f);
    let now = ps.rng.unit() < 60.0 * dt;
    if !now {
        return;
    }
    let back = vel * 0.08;
    if has(BulletFlags::FIRE) {
        ps.burst(1, |g| {
            let p = Particle::new(Kind::Flame, at + g.dir() * 3.0).vel(back + g.dir() * 40.0);
            p.size(g.range(5.0, 9.0), 0.5).life(0.28).colors(rgb(0xffe27a), rgb(0xff4a1a))
        });
    }
    if has(BulletFlags::EXPLOSIVE) || has(BulletFlags::HOMING) {
        ps.burst(1, |g| {
            let p = Particle::new(Kind::Smoke, at - vel * 0.012).vel(g.dir() * 18.0);
            p.size(4.0, g.range(8.0, 13.0)).life(0.45).color(fade(lighter(color, 0.6), 0.35))
        });
    }
    if has(BulletFlags::POISON) && ps.rng.unit() < 0.5 {
        ps.burst(1, |g| {
            let p = Particle::new(Kind::Dot, at).vel(back + g.dir() * 20.0);
            p.size(g.range(3.0, 5.5), 0.0).life(0.5).color(color).forces(500.0, 0.0)
        });
    }
    if has(BulletFlags::ICE) && ps.rng.unit() < 0.4 {
        ps.burst(1, |g| {
            let p = Particle::new(Kind::Flake, at).vel(back + g.dir() * 25.0);
            p.size(5.0, 3.0).life(0.5).color(color).spin(g.unit(), 3.0)
        });
    }
}
