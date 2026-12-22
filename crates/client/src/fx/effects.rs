//! Recipes: what bursts out when something happens. Positions in arena pixels, angles in radians.

use super::particles::{Kind, Particle, Particles};
use crate::arena::brush::*;
use crate::arena::theme::*;
use godot::builtin::{Color, Vector2};
use std::f32::consts::PI;
use tumblefire_core::protocol::BulletFlags;

fn white() -> Color {
    Color::WHITE
}

pub fn muzzle(ps: &mut Particles, at: Vector2, angle: f32, color: Color, pellets: u8, heavy: bool) {
    let power = 1.0 + (pellets as f32 - 1.0).min(6.0) * 0.1 + if heavy { 0.35 } else { 0.0 };
    let flash = Particle::new(Kind::Flash, at + dir(angle) * 9.0).spin(angle, 0.0);
    let size = 33.0 * power;
    ps.add(flash.size(size, size * 0.7).life(0.085).color(lighter(color, 0.12)));
    let glow = Particle::new(Kind::Glow, at).size(90.0 * power, 50.0).life(0.1);
    ps.add(glow.color(fade(lighter(color, 0.3), 0.6)));
    ps.burst(5 + pellets.min(8) as usize, |g| {
        let p =
            Particle::new(Kind::Spark, at).vel(g.cone(angle, 0.45) * g.range(250.0, 760.0) * power);
        p.size(g.range(3.0, 5.0), 1.0).life(g.range(0.08, 0.17)).color(lighter(color, 0.5))
    });
    ps.burst(3, |g| {
        let p = Particle::new(Kind::Smoke, at).vel(g.cone(angle, 0.5) * g.range(50.0, 170.0));
        p.size(4.0, g.range(9.0, 15.0) * power)
            .life(0.32)
            .color(fade(white(), 0.28))
            .forces(-60.0, 3.0)
    });
}

/// Spray of sparks off a surface.
pub fn sparks(ps: &mut Particles, at: Vector2, normal: f32, color: Color, n: usize) {
    if n > 4 {
        let flash = Particle::new(Kind::Flash, at).spin(normal, 0.0).size(19.0, 13.0);
        ps.add(flash.life(0.09).color(lighter(color, 0.1)));
    }
    ps.burst(n, |g| {
        let p = Particle::new(Kind::Spark, at).vel(g.cone(normal, 1.1) * g.range(160.0, 620.0));
        p.size(g.range(2.5, 4.5), 0.5)
            .life(g.range(0.12, 0.3))
            .colors(lighter(color, 0.7), color)
            .forces(900.0, 1.0)
    });
}

pub fn bounce(ps: &mut Particles, at: Vector2, normal: f32, color: Color) {
    sparks(ps, at, normal, color, 6);
    // Marks of motion, fanning out from where it touched.
    ps.add(Particle::new(Kind::GlowRing, at).size(4.0, 24.0).life(0.16).color(lighter(color, 0.2)));
}

/// Bullet against terrain or a prop made of `chips`-coloured stuff.
pub fn hit_hard(ps: &mut Particles, at: Vector2, normal: f32, color: Color, chips: Color) {
    sparks(ps, at, normal, color, 7);
    ps.burst(5, |g| {
        let p = Particle::new(Kind::Shard, at).vel(g.cone(normal, 1.0) * g.range(90.0, 330.0));
        p.size(g.range(3.5, 7.0), 2.0)
            .life(g.range(0.3, 0.55))
            .color(chips)
            .forces(1100.0, 0.5)
            .spin(g.unit() * PI, g.range(-14.0, 14.0))
    });
    ps.burst(4, |g| {
        let p = Particle::new(Kind::Smoke, at).vel(g.cone(normal, 0.9) * g.range(30.0, 120.0));
        p.size(5.0, g.range(11.0, 18.0))
            .life(0.35)
            .color(fade(lighter(chips, 0.35), 0.45))
            .forces(0.0, 3.0)
    });
}

/// Bullet or anything else against a blob.
pub fn hit_blob(ps: &mut Particles, at: Vector2, travel: f32, color: Color, amount: f32) {
    let k = (amount / 25.0).clamp(0.5, 2.2);
    let flash = Particle::new(Kind::Flash, at).spin(travel + PI, 0.0);
    ps.add(flash.size(30.0 * k.sqrt(), 22.0 * k.sqrt()).life(0.11).color(rgb(0xffc21a)));
    ps.add(Particle::new(Kind::GlowRing, at).size(8.0, 38.0 * k.sqrt()).life(0.2).color(white()));
    ps.burst((5.0 * k) as usize, |g| {
        // Mostly out of the back, a little towards the shooter.
        let angle = if g.unit() < 0.7 { travel } else { travel + PI };
        let p = Particle::new(Kind::Goo, at)
            .vel(g.cone(angle, 0.7) * g.range(150.0, 520.0) + v2(0.0, -90.0));
        p.size(g.range(3.5, 7.0), 2.0).life(0.8).color(color).forces(1300.0, 0.3)
    });
}

/// `radius` in pixels. `echo` is for another one in the same place at the same time (a volley of
/// explosive pellets): it only adds fire and sparks, since stacked flashes would white out.
pub fn explosion(ps: &mut Particles, at: Vector2, radius: f32, echo: bool) {
    let r = radius.max(40.0);
    if echo {
        ps.burst(3, |g| {
            let out = g.dir() * g.range(0.1, 0.8) * r;
            let p = Particle::new(Kind::Dot, at + out).vel(out * 2.0).size(r * 0.26, 0.0);
            p.life(g.range(0.2, 0.36)).colors(rgb(0xff9a2e), rgb(0xe0402a)).forces(0.0, 3.0)
        });
        sparks(ps, at, -PI / 2.0, rgb(0xff8a3d), 4);
        return;
    }
    ps.add(
        Particle::new(Kind::Glow, at)
            .size(r * 3.0, r * 1.6)
            .life(0.32)
            .color(fade(rgb(0xffb45e), 0.65)),
    );
    // fireball: white core, then layered lobes that turn to smoke
    ps.burst(9, |g| {
        let out = g.dir() * g.range(0.1, 0.62) * r;
        let p = Particle::new(Kind::Smoke, at + out).vel(out * 1.3 + v2(0.0, -40.0));
        p.size(r * g.range(0.3, 0.46), r * 0.2)
            .life(g.range(0.55, 0.95))
            .colors(rgb(0x5a4a5c), fade(rgb(0x2c2433), 0.6))
            .forces(-90.0, 2.0)
            .delay(0.05)
    });
    ps.burst(8, |g| {
        let out = g.dir() * g.range(0.0, 0.6) * r;
        let p = Particle::new(Kind::Dot, at + out).vel(out * 2.2);
        p.size(r * g.range(0.3, 0.5), 0.0)
            .life(g.range(0.22, 0.42))
            .colors(g.pick(&[rgb(0xffd45e), rgb(0xff9a2e)]), rgb(0xe0402a))
            .forces(0.0, 3.0)
    });
    ps.add(Particle::new(Kind::Dot, at).size(r * 0.6, r * 0.2).life(0.09).color(rgb(0xfffbe6)));
    ps.add(
        Particle::new(Kind::GlowRing, at)
            .size(r * 0.3, r * 1.7)
            .life(0.42)
            .color(fade(rgb(0xff8a3d), 0.7)),
    );
    ps.burst(18, |g| {
        let p = Particle::new(Kind::Spark, at).vel(g.dir() * g.range(350.0, 1150.0));
        p.size(g.range(3.0, 6.5), 1.0)
            .life(g.range(0.2, 0.5))
            .colors(rgb(0xfff0b0), rgb(0xff6a2a))
            .forces(700.0, 1.5)
    });
    ps.burst(9, |g| {
        let p =
            Particle::new(Kind::Shard, at).vel(g.dir() * g.range(200.0, 700.0) + v2(0.0, -180.0));
        p.size(g.range(5.0, 10.0), 3.0)
            .life(g.range(0.6, 1.1))
            .color(rgb(0x3a3040))
            .forces(1300.0, 0.4)
            .spin(0.0, g.range(-16.0, 16.0))
    });
}

/// Shockwave, or an implosion if it pulls.
pub fn pulse(ps: &mut Particles, at: Vector2, radius: f32, color: Color, pull: bool) {
    let c = lighter(color, 0.45);
    let mut ring = |kind, from: f32, to: f32, life, color, delay| {
        let (from, to) = if pull { (to, from) } else { (from, to) };
        let p = Particle::new(kind, at).size(radius * from, radius * to).life(life).color(color);
        ps.add(p.delay(delay));
    };
    ring(Kind::Ring, 0.2, 1.0, 0.3, fade(c, 0.9), 0.0);
    ring(Kind::GlowRing, 0.25, 1.1, 0.4, rgb(SHIELD), 0.0);
    let glow = Particle::new(Kind::Glow, at).size(radius * 1.4, radius).life(0.22);
    ps.add(glow.color(fade(rgb(SHIELD), 0.7)));
    ps.burst(16, |g| {
        let d = g.dir();
        let (from, sign) = if pull { (0.95, -1.0) } else { (0.3, 1.0) };
        let p = Particle::new(Kind::Spark, at + d * radius * from);
        p.vel(d * sign * g.range(400.0, 950.0)).size(4.0, 1.0).life(0.24).color(c).forces(0.0, 3.0)
    });
}

/// A force field takes a hit; when it breaks, its pieces fly off.
pub fn shield_hit(ps: &mut Particles, at: Vector2, broken: bool) {
    let c = rgb(SHIELD);
    ps.add(Particle::new(Kind::GlowRing, at).size(12.0, 52.0).life(0.28).color(c));
    ps.add(Particle::new(Kind::Glow, at).size(110.0, 50.0).life(0.2).color(c));
    ps.burst(if broken { 14 } else { 4 }, |g| {
        let p = Particle::new(Kind::Shard, at).vel(g.dir() * g.range(120.0, 460.0));
        p.size(g.range(5.0, 11.0), 3.0)
            .life(g.range(0.3, 0.6))
            .color(fade(lighter(c, 0.3), 0.85))
            .forces(700.0, 0.5)
            .spin(g.unit(), g.range(-12.0, 12.0))
    });
}

/// An extra life is used up.
pub fn revive(ps: &mut Particles, at: Vector2, color: Color) {
    spawn(ps, at, color);
    let gold = rgb(0xffe25e);
    ps.add(Particle::new(Kind::GlowRing, at).size(20.0, 150.0).life(0.5).color(gold));
    ps.burst(14, |g| {
        let p =
            Particle::new(Kind::Star, at).vel(v2(g.range(-190.0, 190.0), g.range(-420.0, -120.0)));
        p.size(g.range(8.0, 13.0), 3.0)
            .life(g.range(0.6, 1.0))
            .color(gold)
            .forces(420.0, 0.8)
            .spin(g.unit(), 6.0)
    });
}

pub fn deflect(ps: &mut Particles, at: Vector2) {
    ps.add(Particle::new(Kind::GlowRing, at).size(6.0, 44.0).life(0.25).color(white()));
    ps.add(Particle::new(Kind::Star, at).size(15.0, 4.0).life(0.25).color(white()).spin(0.0, 9.0));
    ps.burst(8, |g| {
        let p = Particle::new(Kind::Spark, at).vel(g.dir() * g.range(250.0, 600.0));
        p.size(4.0, 1.0).life(0.2).color(rgb(SHIELD))
    });
}

/// Puffs along the ground. `strength` 0..1.
pub fn dust(ps: &mut Particles, foot: Vector2, color: Color, strength: f32) {
    let n = 3 + (strength * 9.0) as usize;
    ps.burst(n, |g| {
        let side = g.pick(&[-1.0, 1.0]);
        let vel = v2(side * g.range(40.0, 130.0 + 260.0 * strength), g.range(-70.0, -10.0));
        let p = Particle::new(Kind::Smoke, foot + v2(side * g.range(0.0, 14.0), 0.0)).vel(vel);
        p.size(g.range(4.0, 7.0), g.range(9.0, 13.0 + 12.0 * strength))
            .life(g.range(0.25, 0.5))
            .color(fade(color, 0.5))
            .forces(-60.0, 4.0)
    });
}

/// Push-off in mid-air or from a wall.
pub fn kick_off(ps: &mut Particles, at: Vector2, away: f32, color: Color) {
    ps.add(Particle::new(Kind::Ring, at).size(8.0, 34.0).life(0.25).color(fade(color, 0.6)));
    ps.burst(6, |g| {
        let p = Particle::new(Kind::Smoke, at).vel(g.cone(away, 0.8) * g.range(60.0, 220.0));
        p.size(5.0, g.range(9.0, 14.0)).life(0.3).color(fade(color, 0.55)).forces(0.0, 3.0)
    });
}

/// The end of a blob.
pub fn pop(ps: &mut Particles, at: Vector2, travel: Vector2, color: Color, radius: f32) {
    ps.add(
        Particle::new(Kind::Glow, at)
            .size(radius * 6.5, radius * 3.0)
            .life(0.3)
            .color(lighter(color, 0.3)),
    );
    ps.add(Particle::new(Kind::Dot, at).size(radius * 1.7, radius * 0.3).life(0.12).color(white()));
    ps.add(
        Particle::new(Kind::GlowRing, at).size(radius * 0.8, radius * 5.4).life(0.5).color(color),
    );
    ps.burst(30, |g| {
        let vel = g.dir() * g.range(180.0, 900.0) + travel * 260.0 + v2(0.0, -220.0);
        let p = Particle::new(Kind::Goo, at + g.dir() * radius * 0.5).vel(vel);
        p.size(g.range(4.5, 13.0), 3.0)
            .life(2.2)
            .color(g.pick(&[color, lighter(color, 0.2), darker(color, 0.12)]))
            .forces(1500.0, 0.25)
    });
    // the eyes had it coming
    for side in [-1.0, 1.0] {
        ps.burst(1, |g| {
            let vel = v2(side * g.range(90.0, 260.0), g.range(-620.0, -420.0)) + travel * 150.0;
            let p = Particle::new(Kind::Eye, at + v2(side * 10.0, -6.0)).vel(vel);
            p.size(radius * 0.3, radius * 0.24)
                .life(1.5)
                .forces(1300.0, 0.2)
                .spin(0.0, side * g.range(5.0, 12.0))
        });
    }
    ps.burst(7, |g| {
        let p = Particle::new(Kind::Star, at).vel(g.dir() * g.range(260.0, 560.0));
        p.size(g.range(8.0, 13.0), 3.0)
            .life(g.range(0.45, 0.75))
            .color(rgb(0xffe25e))
            .forces(300.0, 1.6)
            .spin(g.unit(), 8.0)
    });
}

/// Column of light and streaks where somebody left the arena.
pub fn ring_out(ps: &mut Particles, edge: Vector2, inward: Vector2, color: Color) {
    let angle = inward.y.atan2(inward.x);
    ps.add(Particle::new(Kind::Glow, edge).size(420.0, 160.0).life(0.45).color(color));
    ps.burst(9, |g| {
        let reach = g.range(0.2, 1.0);
        let p = Particle::new(Kind::Dot, edge + v2(-inward.y, inward.x) * g.range(-46.0, 46.0));
        p.vel(inward * 950.0 * reach)
            .size(g.range(16.0, 30.0), 0.0)
            .life(g.range(0.3, 0.55))
            .colors(white(), color)
            .forces(0.0, 2.2)
    });
    ps.burst(26, |g| {
        let p = Particle::new(Kind::Spark, edge).vel(g.cone(angle, 0.55) * g.range(500.0, 1500.0));
        p.size(g.range(4.0, 8.0), 1.0)
            .life(g.range(0.3, 0.65))
            .colors(white(), color)
            .forces(500.0, 1.5)
    });
}

/// Streak from above that a blob fell along.
pub fn drop_in(ps: &mut Particles, at: Vector2, color: Color) {
    for i in 0..10 {
        let up = v2(0.0, i as f32 * -26.0);
        let p = Particle::new(Kind::Dot, at + up)
            .size(24.0 - i as f32 * 2.0, 0.0)
            .life(0.5 - i as f32 * 0.02);
        ps.add(p.color(fade(lighter(color, 0.35), 0.55)));
    }
    ps.add(Particle::new(Kind::Glow, at).size(260.0, 90.0).life(0.5).color(color));
}

pub fn spawn(ps: &mut Particles, at: Vector2, color: Color) {
    let c = lighter(color, 0.5);
    ps.add(Particle::new(Kind::GlowRing, at).size(110.0, 26.0).life(0.35).color(color));
    ps.add(Particle::new(Kind::Ring, at).size(20.0, 78.0).life(0.4).color(c).delay(0.1));
    ps.add(Particle::new(Kind::Glow, at).size(150.0, 60.0).life(0.3).color(fade(color, 0.6)));
    ps.burst(10, |g| {
        let d = g.dir();
        let p = Particle::new(Kind::Star, at + d * 24.0).vel(d * g.range(90.0, 240.0));
        p.size(g.range(5.0, 9.0), 2.0).life(0.5).color(c).forces(0.0, 2.0).spin(g.unit(), 5.0)
    });
}

pub fn debris(ps: &mut Particles, at: Vector2, half: Vector2, rot: f32, colors: [Color; 2]) {
    let xf = Xf::new(at, rot);
    let n = ((half.x * half.y / 90.0) as usize).clamp(9, 26);
    ps.burst(n, |g| {
        let local = v2(g.range(-1.0, 1.0) * half.x, g.range(-1.0, 1.0) * half.y);
        let out = xf.vec(local) * g.range(5.0, 13.0) + g.dir() * 90.0 + v2(0.0, -170.0);
        let p = Particle::new(Kind::Shard, xf.p(local)).vel(out);
        p.size(g.range(7.0, 15.0), 5.0)
            .life(g.range(0.6, 1.1))
            .color(g.pick(&colors))
            .forces(1500.0, 0.4)
            .spin(g.unit() * PI, g.range(-13.0, 13.0))
    });
    ps.burst(7, |g| {
        let p = Particle::new(Kind::Smoke, at + g.dir() * half.length() * 0.4).vel(g.dir() * 90.0);
        p.size(10.0, g.range(20.0, 34.0))
            .life(g.range(0.35, 0.6))
            .color(fade(lighter(colors[0], 0.4), 0.45))
            .forces(-60.0, 2.0)
    });
}

pub fn heal(ps: &mut Particles, at: Vector2, radius: f32, amount: f32) {
    let n = 2 + (amount / 8.0).min(6.0) as usize;
    ps.burst(n, |g| {
        let p = Particle::new(
            Kind::Plus,
            at + v2(g.range(-1.0, 1.0) * radius, g.range(-0.5, 0.8) * radius),
        );
        p.vel(v2(0.0, g.range(-130.0, -60.0)))
            .size(g.range(6.0, 10.0), 4.0)
            .life(g.range(0.5, 0.9))
            .color(rgb(HEAL))
    });
    ps.add(
        Particle::new(Kind::Glow, at)
            .size(radius * 2.6, radius * 1.5)
            .life(0.3)
            .color(fade(rgb(HEAL), 0.6)),
    );
}

pub fn pad(ps: &mut Particles, at: Vector2, facing: Vector2) {
    let angle = facing.y.atan2(facing.x);
    let c = rgb(0x6ff5da);
    ps.add(Particle::new(Kind::GlowRing, at).size(14.0, 74.0).life(0.3).color(c));
    ps.burst(12, |g| {
        let p = Particle::new(Kind::Spark, at).vel(g.cone(angle, 0.5) * g.range(300.0, 900.0));
        p.size(4.5, 1.0).life(g.range(0.15, 0.32)).color(c).forces(0.0, 2.0)
    });
}

/// Extra flavour for damage that is not a bullet, on top of [`hit_blob`].
pub fn burn(ps: &mut Particles, at: Vector2, radius: f32) {
    ps.burst(9, |g| {
        let p = Particle::new(Kind::Flame, at + g.dir() * radius * 0.7)
            .vel(v2(g.range(-70.0, 70.0), g.range(-260.0, -110.0)));
        p.size(g.range(7.0, 13.0), 1.0).life(0.45).colors(rgb(0xffe27a), rgb(0xff4a1a))
    });
}

/// Something of this kind of bullet lands: a splash in its colour.
pub fn impact_flavour(ps: &mut Particles, at: Vector2, kind: BulletFlags) {
    if kind.contains(BulletFlags::FIRE) {
        burn(ps, at, 14.0);
    }
    if kind.contains(BulletFlags::POISON) {
        ps.burst(6, |g| {
            let p = Particle::new(Kind::Bubble, at).vel(g.dir() * g.range(40.0, 160.0));
            p.size(3.0, g.range(7.0, 13.0)).life(0.5).color(rgb(POISON)).forces(-120.0, 2.0)
        });
    }
    if kind.contains(BulletFlags::ICE) {
        ps.burst(7, |g| {
            let p = Particle::new(Kind::Flake, at).vel(g.dir() * g.range(80.0, 260.0));
            p.size(g.range(5.0, 9.0), 3.0)
                .life(0.5)
                .color(rgb(ICE))
                .forces(200.0, 2.0)
                .spin(0.0, 5.0)
        });
        ps.burst(4, |g| {
            let p = Particle::new(Kind::Shard, at).vel(g.dir() * g.range(120.0, 340.0));
            p.size(g.range(5.0, 9.0), 3.0)
                .life(0.45)
                .color(rgb(0xd8f4ff))
                .forces(900.0, 0.6)
                .spin(g.unit() * PI, g.range(-12.0, 12.0))
        });
    }
    if kind.contains(BulletFlags::SHOCK) {
        for _ in 0..3 {
            let a = ps.rng.range(-PI, PI);
            let long = ps.rng.range(30.0, 58.0);
            let bolt = Particle::new(Kind::Bolt, at).spin(a, 0.0).size(long, long);
            ps.add(bolt.life(0.18).color(rgb(0xfff04a)));
        }
    }
    if kind.contains(BulletFlags::STICKY) {
        ps.burst(5, |g| {
            let p = Particle::new(Kind::Goo, at).vel(g.dir() * g.range(60.0, 220.0));
            p.size(g.range(3.0, 6.0), 2.0).life(0.5).color(rgb(0xff8fd0)).forces(1100.0, 0.5)
        });
    }
    if kind.contains(BulletFlags::LEECH) {
        ps.burst(3, |g| {
            let p = Particle::new(Kind::Heart, at).vel(g.dir() * 60.0 + v2(0.0, -80.0));
            p.size(g.range(5.0, 8.0), 3.0).life(0.55).color(rgb(0xff4568))
        });
    }
}

/// Something goes into or comes out of a portal.
pub fn portal(ps: &mut Particles, at: Vector2, facing: Vector2, color: Color) {
    let angle = facing.y.atan2(facing.x);
    let c = lighter(color, 0.4);
    ps.add(Particle::new(Kind::GlowRing, at).size(20.0, 96.0).life(0.3).color(color));
    ps.add(Particle::new(Kind::Glow, at).size(150.0, 60.0).life(0.25).color(fade(color, 0.8)));
    ps.burst(14, |g| {
        let p = Particle::new(Kind::Spark, at).vel(g.cone(angle, 0.7) * g.range(200.0, 700.0));
        p.size(5.0, 1.0).life(g.range(0.18, 0.36)).color(c).forces(0.0, 2.0)
    });
}

/// Something breaks the surface of the water, moving with `vel`.
pub fn splash(ps: &mut Particles, at: Vector2, vel: Vector2) {
    let strength = (vel.length() / 700.0).clamp(0.3, 1.2);
    let c = rgb(0xd5eef2);
    ps.burst((22.0 * strength) as usize, |g| {
        let up = g.range(150.0, 520.0) * strength;
        let p = Particle::new(Kind::Dot, at + v2(g.range(-22.0, 22.0), 0.0));
        p.vel(v2(g.range(-230.0, 230.0) * strength + vel.x * 0.2, -up))
            .size(g.range(3.5, 8.0), 1.5)
            .life(g.range(0.35, 0.7))
            .color(fade(c, 0.9))
            .forces(1300.0, 0.6)
    });
    ps.add(Particle::new(Kind::Ring, at).size(12.0, 60.0 * strength + 20.0).life(0.35).color(c));
}

/// Two places trade what is in them.
pub fn swap(ps: &mut Particles, a: Vector2, b: Vector2) {
    let c = rgb(0x35e0c8);
    for at in [a, b] {
        ps.add(Particle::new(Kind::GlowRing, at).size(90.0, 20.0).life(0.3).color(c));
        ps.add(Particle::new(Kind::Ring, at).size(14.0, 80.0).life(0.4).color(c));
    }
    let way = b - a;
    ps.burst(26, |g| {
        let from = g.unit();
        let d = if g.unit() < 0.5 { 1.0 } else { -1.0 };
        let p = Particle::new(Kind::Star, a + way * from + g.dir() * 9.0).vel(way * d * 0.9);
        p.size(g.range(6.0, 11.0), 1.0).life(g.range(0.2, 0.45)).color(c).spin(g.unit(), 8.0)
    });
}

/// Syrup lands.
pub fn splat(ps: &mut Particles, at: Vector2, radius: f32, color: Color) {
    ps.burst(18, |g| {
        let p = Particle::new(Kind::Goo, at).vel(g.dir() * g.range(120.0, 420.0));
        p.size(g.range(5.0, 11.0), 3.0).life(0.7).color(color).forces(1100.0, 0.5)
    });
    ps.add(Particle::new(Kind::Ring, at).size(20.0, radius).life(0.3).color(color));
}

pub fn ember(ps: &mut Particles, at: Vector2) {
    ps.burst(1, |g| {
        let p = Particle::new(Kind::Dot, at).vel(v2(g.range(-30.0, 30.0), g.range(-190.0, -70.0)));
        p.size(g.range(2.5, 4.5), 0.5)
            .life(g.range(0.6, 1.2))
            .colors(rgb(0xffe27a), rgb(0xff5a1a))
            .forces(40.0, 0.5)
    });
}

/// A little lightning.
pub fn arc(ps: &mut Particles, from: Vector2, to: Vector2) {
    let c = rgb(0xfff04a);
    let way = to - from;
    let bolt = Particle::new(Kind::Bolt, from).spin(way.y.atan2(way.x), 0.0);
    ps.add(bolt.size(way.length(), way.length()).life(0.24).color(c));
    let flash = Particle::new(Kind::Flash, to).spin(way.y.atan2(way.x), 0.0);
    ps.add(flash.size(30.0, 20.0).life(0.14).color(c));
    sparks(ps, to, 0.0, c, 4);
}

/// A bullet has slid off somebody.
pub fn suds(ps: &mut Particles, at: Vector2) {
    ps.burst(9, |g| {
        let p = Particle::new(Kind::Bubble, at).vel(g.dir() * g.range(40.0, 170.0));
        p.size(g.range(5.0, 11.0), 2.0).life(g.range(0.35, 0.8)).color(rgb(0xd8f3ff))
    });
}
