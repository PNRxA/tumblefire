//! Blobs: body, face, hat, gun, and the visuals of whatever ails them.

use super::brush::*;
use super::bullets::kind_color;
use super::theme::*;
use crate::fx::particles::{Kind, Particle, Particles, Rng};
use crate::view::PlayerView;
use godot::builtin::{Color, Vector2};
use std::f32::consts::{PI, TAU};
use tumblefire_core::protocol::*;
use tumblefire_core::stats::Stats;

/// Number of distinct [`PlayerLook::face`]s and [`PlayerLook::hat`]s; larger values wrap.
pub const FACES: u8 = 6;
/// Hat 0 is no hat.
pub const HATS: u8 = 9;

/// What a blob looks like regardless of what it is doing.
#[derive(Clone, Copy)]
pub struct Look {
    pub color: Color,
    pub face: u8,
    pub hat: u8,
    pub gun: Gun,
    /// See the card.
    pub moons: u8,
}

/// Derived from the owner's stats, so that cards show.
#[derive(Clone, Copy)]
pub struct Gun {
    length: f32,
    calibre: f32,
    barrels: u8,
    rapid: bool,
    accent: Color,
}

impl Look {
    pub fn new(entry: &RosterEntry, mutators: Mutators) -> Self {
        let color = player_color(entry);
        let s = Stats::for_player(&entry.cards, mutators);
        let gun = Gun {
            length: (20.0 + (s.bullet_speed - 31.0) * 0.45).clamp(12.0, 36.0),
            calibre: (s.bullet_radius * PIXELS_PER_METRE * 1.05).clamp(5.0, 15.0),
            barrels: if s.pellets > 1 { 2 } else { 1 },
            rapid: s.fire_interval < 0.19 || s.burst > 0,
            accent: kind_color(s.bullet_kind, color),
        };
        Self {
            color,
            face: entry.look.face % FACES,
            hat: entry.look.hat % HATS,
            gun,
            moons: s.moons,
        }
    }
}

/// How a blob is animated right now. Positions are in arena pixels.
pub struct Blob {
    pub look: Look,
    pub pos: Vector2,
    pub vel: Vector2,
    pub radius: f32,
    pub rot: f32,
    pub aim: f32,
    pub alive: bool,
    pub hp: f32,
    pub status: StatusFlags,
    pub shield: bool,
    /// Follows `hp` slowly, to show what was just lost.
    pub hp_trail: f32,
    /// 1 right after taking damage.
    pub flash: f32,
    /// Squeezed-shut eyes, seconds left.
    wince: f32,
    pub happy: bool,
    recoil: f32,
    /// Vertical squash (positive = flat) and its speed.
    squash: (f32, f32),
    /// Hats lag behind.
    hat_lean: f32,
    /// Seconds until the next blink ends.
    blink: f32,
    age: f32,
    /// Time since it was put into the arena.
    pub since_spawn: f32,
    seed: u32,
    /// 1 while hanging from the ceiling, i.e. where gravity is reversed.
    flipped: f32,
}

impl Blob {
    /// A picture of a blob that does nothing but breathe.
    pub fn cutout(id: PlayerId, look: Look, pos: Vector2, radius: f32, age: f32) -> Self {
        Self { pos, radius, age, aim: -0.4, alive: true, ..Self::new(id, look) }
    }
    pub fn new(id: PlayerId, look: Look) -> Self {
        Self {
            look,
            pos: v2(0.0, 0.0),
            vel: v2(0.0, 0.0),
            radius: 30.0,
            rot: 0.0,
            aim: 0.0,
            alive: false,
            hp: 1.0,
            status: StatusFlags::empty(),
            shield: false,
            hp_trail: 1.0,
            flash: 0.0,
            wince: 0.0,
            happy: false,
            recoil: 0.0,
            squash: (0.0, 0.0),
            hat_lean: 0.0,
            blink: 1.0,
            age: id as f32 * 3.7,
            since_spawn: 0.0,
            seed: id as u32 * 131 + 7,
            flipped: 0.0,
        }
    }

    /// A fresh start, also for those who never died.
    pub fn respawned(&mut self) {
        (self.since_spawn, self.squash, self.hp_trail) = (0.0, (-0.3, 0.0), 1.0);
        (self.flash, self.wince, self.happy) = (0.0, 0.0, false);
    }

    pub fn update(&mut self, p: &PlayerView, flipped: bool, dt: f32, rng: &mut Rng) {
        let s = &p.state;
        if s.alive() && !self.alive {
            self.respawned();
        }
        self.alive = s.alive();
        self.pos = px(p.pos);
        self.vel = px(p.vel);
        self.rot = p.rot;
        self.aim = p.aim;
        // Card pickups change the size; grow smoothly.
        let radius = s.radius.get() * PIXELS_PER_METRE;
        self.radius += (radius - self.radius) * (dt * 10.0).min(1.0);
        self.hp = s.hp as f32 / s.max_hp.max(1) as f32;
        self.status = s.status;
        self.shield = s.flags.contains(PlayerFlags::SPAWN_SHIELD);

        let turn = if flipped { 1.0 } else { 0.0 };
        self.flipped += (turn - self.flipped).clamp(-dt * 6.0, dt * 6.0);
        self.age += dt;
        self.since_spawn += dt;
        self.flash = (self.flash - dt * 6.0).max(0.0);
        self.wince = (self.wince - dt).max(0.0);
        self.recoil = (self.recoil - dt * 7.0).max(0.0);
        if self.hp_trail > self.hp {
            self.hp_trail = (self.hp_trail - dt * 0.6).max(self.hp);
        } else {
            self.hp_trail = self.hp;
        }
        self.blink -= dt;
        if self.blink < 0.0 {
            self.blink = rng.range(1.4, 4.5);
        }
        let lean = (self.vel.x / 900.0).clamp(-0.45, 0.45);
        self.hat_lean += (lean - self.hat_lean) * (dt * 9.0).min(1.0);
        // Damped spring, in small steps because it is stiff.
        let (mut q, mut v) = self.squash;
        let steps = (dt / 0.008).ceil().max(1.0);
        for _ in 0..steps as i32 {
            v += (-420.0 * q - 17.0 * v) * dt / steps;
            q += v * dt / steps;
        }
        self.squash = (q.clamp(-0.35, 0.4), v);
    }

    /// `speed` in m/s.
    pub fn landed(&mut self, speed: f32) {
        self.squash.1 += (speed * 0.55).min(9.0);
    }
    pub fn jumped(&mut self) {
        self.squash.1 -= 5.5;
    }
    pub fn fired(&mut self) {
        self.recoil = 1.0;
    }
    pub fn hurt(&mut self, amount: f32) {
        self.flash = 1.0;
        self.wince = 0.16 + (amount / 100.0).min(0.35);
        self.squash.1 += 2.5;
    }

    /// The point it stands on.
    pub fn foot(&self) -> Vector2 {
        self.pos + v2(0.0, if self.flipped > 0.5 { -0.9 } else { 0.9 } * self.radius)
    }

    /// Where bullets leave the gun.
    pub fn muzzle(&self) -> Vector2 {
        let reach = self.radius * 0.92 + 18.0 + self.look.gun.length;
        self.pos + dir(self.aim) * reach
    }

    /// Particles of ongoing effects.
    pub fn emit(&self, dt: f32, ps: &mut Particles) {
        let (r, pos) = (self.radius, self.pos);
        let mut now = |per_second: f32| ps.rng.chance(per_second, dt);
        let has = |f| self.status.contains(f);
        let (poison, fire, slow, regen) = (
            has(StatusFlags::POISONED) && now(9.0),
            has(StatusFlags::BURNING) && now(34.0),
            has(StatusFlags::SLOWED) && now(7.0),
            has(StatusFlags::REGENERATING) && now(5.0),
        );
        let (rage, float) =
            (has(StatusFlags::ENRAGED) && now(12.0), has(StatusFlags::LOW_GRAVITY) && now(9.0));
        let sweat = self.hp < 0.3 && now(3.0);
        if poison {
            ps.burst(1, |g| {
                let p =
                    Particle::new(Kind::Bubble, pos + v2(g.range(-r, r) * 0.8, g.range(-r, 0.0)));
                p.vel(v2(g.range(-15.0, 15.0), -50.0))
                    .size(3.0, g.range(6.0, 11.0))
                    .life(0.8)
                    .color(rgb(POISON))
            });
        }
        if fire {
            ps.burst(1, |g| {
                let p = Particle::new(
                    Kind::Flame,
                    pos + v2(g.range(-r, r) * 0.8, g.range(-0.8, 0.5) * r),
                );
                let vel = v2(g.range(-20.0, 20.0), g.range(-170.0, -90.0)) + self.vel * 0.3;
                p.vel(vel)
                    .size(g.range(6.0, 10.0), 0.5)
                    .life(0.42)
                    .colors(rgb(0xffd45e), rgb(0xff4a1a))
            });
        }
        if slow {
            ps.burst(1, |g| {
                let p = Particle::new(Kind::Flake, pos + g.dir() * r);
                p.vel(v2(g.range(-20.0, 20.0), 35.0))
                    .size(6.0, 5.0)
                    .life(0.9)
                    .color(rgb(ICE))
                    .spin(g.unit(), 1.5)
            });
        }
        if regen {
            ps.burst(1, |g| {
                let p = Particle::new(Kind::Plus, pos + v2(g.range(-r, r), g.range(-0.6, 0.6) * r));
                p.vel(v2(0.0, -60.0)).size(7.0, 4.0).life(0.8).color(rgb(HEAL))
            });
        }
        if rage {
            ps.burst(1, |g| {
                let p = Particle::new(Kind::Smoke, pos + v2(g.pick(&[-0.8, 0.8]) * r, -0.5 * r));
                p.vel(v2(g.range(-30.0, 30.0), -90.0))
                    .size(4.0, 11.0)
                    .life(0.5)
                    .color(rgb(0xff8c7a))
            });
        }
        if float {
            ps.burst(1, |g| {
                let p = Particle::new(Kind::Bubble, pos + v2(g.range(-r, r), r));
                p.vel(v2(0.0, -80.0)).size(4.0, 2.0).life(0.8).color(rgb(0xc9a4ff))
            });
        }
        if sweat {
            ps.burst(1, |g| {
                let side = g.pick(&[-1.0, 1.0]);
                let p = Particle::new(Kind::Dot, pos + v2(side * r * 0.8, -r * 0.7));
                p.vel(v2(side * 90.0, -130.0))
                    .size(4.5, 2.0)
                    .life(0.45)
                    .color(rgb(0x9fdcff))
                    .forces(600.0, 0.0)
            });
        }
    }

    pub fn paint(&self, shadow: &mut Brush, b: &mut Brush, glow: &mut Brush) {
        let (pos, r, t) = (self.pos, self.radius, self.age);
        let has = |f| self.status.contains(f);

        // Stretch along the movement, then squash from landings, standing on the lower edge.
        let speed = self.vel.length();
        let along = self.vel.y.atan2(self.vel.x);
        let stretch = 1.0 + (speed / 5200.0).min(0.2);
        let mut q = self.squash.0;
        if speed < 60.0 {
            q += 0.018 * (t * 4.0).sin(); // breathing
        }
        let tilt = self.flipped * PI;
        let stand = pos - dir(tilt - PI / 2.0) * (q.max(0.0) * r);
        let base = Xf::at(stand).rotate(tilt).scale(1.0 + q * 0.8, 1.0 - q);
        let body = base
            .rotate(along - tilt)
            .scale(stretch, 1.0 / stretch)
            .rotate(tilt - along)
            .scale(r, r);
        let zero = v2(0.0, 0.0);
        let one = v2(1.0, 1.0);

        let mut color = self.look.color;
        if has(StatusFlags::POISONED) {
            color = mix(color, rgb(POISON), 0.22 + 0.12 * (t * 7.0).sin());
        }
        if has(StatusFlags::SLOWED) {
            color = mix(color, rgb(ICE), 0.35);
        }
        if has(StatusFlags::ENRAGED) {
            color = mix(color, rgb(0xff2a1a), 0.35 + 0.15 * (t * 12.0).sin());
            glow.glow(pos, r * 2.1, fade(rgb(0xff3a20), 0.4 + 0.1 * (t * 12.0).sin()));
        }
        if has(StatusFlags::BURNING) {
            glow.glow(pos, r * 2.4, fade(rgb(FIRE), 0.45));
        }
        color = mix(color, Color::WHITE, self.flash * 0.85);
        let line = darker(mix(color, rgb(INK), 0.35), 0.5);

        shadow.oval(&body, v2(0.3, 0.42), one, super::terrain::shade());

        // --- body
        let rim = 1.0 + 1.0 / r;
        b.oval(&body, zero, v2(rim, rim), line);
        let inner = 1.0 - 3.6 / r;
        b.oval(&body, zero, v2(inner, inner), darker(color, 0.2));
        b.oval(&body, v2(-0.05, -0.08), v2(inner - 0.09, inner - 0.1), color);
        // freckles roll with the body
        let patch = darker(color, 0.13);
        for (i, (at, size)) in
            [(0.62, 0.15), (0.68, 0.1), (0.55, 0.19), (0.7, 0.12)].iter().enumerate()
        {
            let a = self.rot + i as f32 * 1.7 + hash(self.seed) * TAU;
            b.oval(&body, dir(a) * *at, v2(*size, *size), patch);
        }
        b.oval(&body.rotate(-0.7), v2(0.0, -0.72), v2(0.3, 0.11), fade(lighter(color, 0.75), 0.85));
        if has(StatusFlags::SLOWED) {
            for i in 0..5 {
                let a = 0.3 + i as f32 * TAU / 5.0;
                let spike =
                    [dir(a - 0.24) * 0.86, dir(a) * (1.16 + 0.08 * hash(i)), dir(a + 0.24) * 0.86];
                b.poly(&body.all(&spike), fade(rgb(0xd9f7ff), 0.9));
            }
        }

        // The face stays upright, unlike the hat.
        self.paint_face(b, &body.rotate(-tilt), line);
        self.paint_hat(b, &base, q, line);
        self.paint_gun(b, line);

        // --- around it
        if has(StatusFlags::STUNNED) {
            for i in 0..3 {
                let a = t * 4.0 + i as f32 * TAU / 3.0;
                let at = pos + v2(a.cos() * r * 0.95, -r * 1.15 + a.sin() * r * 0.25);
                b.poly(&star_points(at, 10.0, 5.5, 5, a), rgb(INK));
                let pts = star_points(at, 7.5, 3.6, 5, a);
                b.star(at, &pts, rgb(0xffe25e), rgb(0xffe25e));
            }
        }
        if has(StatusFlags::LOW_GRAVITY) {
            let y = r * (1.05 + 0.08 * (t * 5.0).sin());
            for (k, a) in [(0.9, 0.8), (0.6, 0.5)] {
                let xf = Xf::at(pos + v2(0.0, y + (1.0 - k) * 30.0)).scale(1.0, 0.28);
                let halo =
                    circle_points(zero, r * k).into_iter().map(|p| xf.p(p)).collect::<Vec<_>>();
                b.stroke(&halo, 3.0, fade(rgb(0xc9a4ff), a), true);
            }
        }
        if has(StatusFlags::MARKED) {
            // a note on the back, flapping
            let xf = Xf::new(pos + v2(-r * 0.62, -r * 0.7), -0.25 + 0.12 * (t * 9.0).sin());
            let half = (r * 0.42).max(9.0);
            let paper = rect_points(v2(0.0, 0.0), v2(half, half));
            b.poly(&xf.all(&inset(&paper, -3.0)), rgb(super::theme::INK));
            b.poly(&xf.all(&paper), rgb(0xfff07a));
            for (y, w) in [(-0.45, 0.65), (0.0, 0.5), (0.45, 0.2)] {
                let (from, to) = (v2(-half * 0.65, half * y), v2(half * w, half * y));
                b.line(xf.p(from), xf.p(to), 2.0, rgb(0x6b5a2a));
            }
        }
        if has(StatusFlags::SHIELDED) {
            // hexagonal force field
            let c = rgb(SHIELD);
            let hex: Vec<_> =
                (0..6).map(|i| pos + dir(t * 0.5 + i as f32 * TAU / 6.0) * r * 1.5).collect();
            b.poly(&hex, fade(c, 0.13));
            b.stroke(&hex, 4.0, fade(c, 0.85), true);
            glow.stroke(&hex, 11.0, fade(c, 0.3), true);
        }
        if self.shield {
            let c = rgb(0xeaf6ff);
            let r = r * 1.38 + 2.0 * (t * 6.0).sin();
            b.circle(pos, r, fade(c, 0.14));
            b.ring(pos, r, 3.0, fade(c, 0.8));
            b.arc(pos, r - 7.0, 5.0, PI * 1.05, PI * 1.4, fade(Color::WHITE, 0.85));
            glow.ring(pos, r, 10.0, fade(rgb(SHIELD), 0.3));
        }
    }

    fn paint_face(&self, b: &mut Brush, body: &Xf, line: Color) {
        let t = self.age;
        let look = dir(self.aim);
        let c = v2(look.x * 0.24, look.y * 0.2 - 0.08);
        let has = |f| self.status.contains(f);
        let panic = self.hp < 0.3;
        let wince = self.wince > 0.0;
        let falling = self.vel.y > 800.0;
        let shiver = if panic { (t * 38.0).sin() * 0.02 } else { 0.0 };
        let c = c + v2(shiver, 0.0);
        let ink = rgb(INK);

        // (offset, size) of the eyes
        let eyes: &[(f32, f32)] = match self.look.face {
            1 => &[(0.0, 1.45)],
            3 => &[(-0.31, 1.2), (0.33, 0.8)],
            _ => &[(-0.32, 1.0), (0.32, 1.0)],
        };
        let closed = self.blink < 0.1;
        for (i, &(x, size)) in eyes.iter().enumerate() {
            let at = c + v2(x, 0.0);
            let grow = if panic { 1.15 } else { 1.0 };
            let (w, h) = (0.25 * size * grow, 0.31 * size * grow);
            let side = if i == 0 && eyes.len() > 1 { 1.0 } else { -1.0 };
            if wince {
                // > <
                let tip = body.p(at + v2(0.13 * side, 0.0));
                let w = self.radius * 0.13;
                b.line(body.p(at + v2(-0.13 * side, -0.15)), tip, w, ink);
                b.line(body.p(at + v2(-0.13 * side, 0.15)), tip, w, ink);
                continue;
            }
            if self.happy {
                let arch: Vec<_> = (0..=8)
                    .map(|k| {
                        let a = PI + k as f32 * PI / 8.0;
                        body.p(at + v2(a.cos() * 0.19 * size, a.sin() * 0.2 + 0.08))
                    })
                    .collect();
                b.polyline(&arch, self.radius * 0.12, ink);
                continue;
            }
            if closed {
                let y = v2(0.0, 0.04);
                b.line(
                    body.p(at + y - v2(w * 0.9, 0.0)),
                    body.p(at + y + v2(w * 0.9, 0.0)),
                    4.0,
                    ink,
                );
                continue;
            }
            let edge = 2.6 / self.radius;
            b.oval(body, at, v2(w + edge, h + edge), line);
            b.oval(body, at, v2(w, h), Color::WHITE);
            if has(StatusFlags::STUNNED) {
                // spirals
                let coil: Vec<_> = (0..14)
                    .map(|k| body.p(at + dir(k as f32 * 0.9 + t * 9.0) * (0.017 * k as f32 * size)))
                    .collect();
                b.polyline(&coil, 2.4, ink);
                continue;
            }
            let pupil = (if panic { 0.085 } else { 0.145 }) * size;
            let shift = v2(look.x * (w - pupil * 0.75), look.y * (h - pupil * 0.75)) * 0.92;
            b.oval(body, at + shift, v2(pupil, pupil * 1.12), ink);
            b.oval(
                body,
                at + shift + v2(-0.3, -0.4) * pupil,
                v2(pupil, pupil) * 0.36,
                Color::WHITE,
            );
            // Eyelids: sleepy, or angry brows.
            if self.look.face == 2 && !panic {
                let lid = [
                    v2(-w - edge, -h - edge),
                    v2(w + edge, -h - edge),
                    v2(w + edge, -0.03),
                    v2(-w - edge, -0.03),
                ];
                let lid = lid.map(|p| body.p(at + p));
                let eye: Vec<_> = circle_points(v2(0.0, 0.0), 20.0)
                    .iter()
                    .map(|p| body.p(at + v2(p.x * (w + edge), p.y * (h + edge)) / 20.0))
                    .collect();
                b.poly(&clip(&eye, &lid), darker(self.look.color, 0.22));
                b.line(lid[3], lid[2], 3.0, line);
            }
            if has(StatusFlags::ENRAGED) || self.look.face == 5 || self.recoil > 0.05 {
                let (a, z) =
                    (at + v2(-w * side * 1.1, -h * 1.15), at + v2(w * side * 1.1, -h * 0.55));
                b.line(body.p(a), body.p(z), self.radius * 0.13, ink);
            }
        }

        // --- mouth
        let m = c + v2(look.x * 0.05, 0.47);
        let curve = |from: f32, to: f32, rx: f32, ry: f32| -> Vec<Vector2> {
            (0..=8)
                .map(|k| {
                    let a = from + (to - from) * k as f32 / 8.0;
                    body.p(m + v2(a.cos() * rx, a.sin() * ry))
                })
                .collect()
        };
        let stroke = self.radius * 0.09;
        if panic && !self.happy {
            // wobbly line
            let wave: Vec<_> = (0..=10)
                .map(|k| {
                    let x = k as f32 / 10.0 * 2.0 - 1.0;
                    body.p(m + v2(x * 0.24, (x * 9.0 + t * 22.0).sin() * 0.045))
                })
                .collect();
            b.polyline(&wave, stroke, ink);
        } else if wince || falling || self.since_spawn < 0.4 {
            b.oval(body, m + v2(0.0, 0.02), v2(0.13, 0.16), ink);
            b.oval(body, m + v2(0.0, 0.1), v2(0.07, 0.06), rgb(0xe8637a));
        } else if self.happy || self.look.face == 4 {
            // open grin
            let mut grin = curve(0.0, PI, 0.25, 0.23);
            grin = grin.into_iter().map(|p| p - body.vec(v2(0.0, 0.07))).collect();
            b.poly(&grin, ink);
            let teeth = [v2(-0.17, -0.06), v2(0.17, -0.06), v2(0.15, 0.0), v2(-0.15, 0.0)];
            b.poly(&teeth.map(|p| body.p(m + p)), Color::WHITE);
        } else if self.look.face == 5 {
            b.polyline(&curve(PI * 1.15, PI * 1.85, 0.2, 0.12), stroke, ink);
        } else {
            b.polyline(&curve(PI * 0.12, PI * 0.88, 0.2, 0.13), stroke, ink);
            if self.look.face == 3 {
                let fang = [v2(0.03, 0.1), v2(0.13, 0.08), v2(0.09, 0.21)];
                b.poly(&fang.map(|p| body.p(m + p)), Color::WHITE);
            }
        }
        // cheeks
        if matches!(self.look.face, 0 | 4) {
            for x in [-0.52, 0.52] {
                b.oval(body, c + v2(x, 0.33), v2(0.11, 0.07), fade(rgb(0xff5a6e), 0.45));
            }
        }
    }

    fn paint_hat(&self, b: &mut Brush, base: &Xf, squash: f32, line: Color) {
        let r = self.radius;
        // Local units: blob radii; the hat sits on the origin.
        let hop = (-squash * 0.3).max(0.0) + (self.vel.y / 6000.0).clamp(0.0, 0.18);
        let xf = base.shift(v2(0.0, -r * (0.8 + hop))).rotate(-self.hat_lean).scale(r, r);
        let edge = 3.0 / r;
        let part = |b: &mut Brush, pts: &[Vector2], c: Color| {
            b.poly(&xf.all(&inset(pts, -edge)), line);
            b.poly(&xf.all(pts), c);
        };
        let gold = rgb(0xffcf3f);
        match self.look.hat {
            1 => {
                // party cone
                let cone = [v2(-0.42, 0.1), v2(0.0, -1.0), v2(0.42, 0.1)];
                part(b, &cone, rgb(0xff5fa2));
                for (y, h) in [(-0.6, 0.13), (-0.2, 0.13)] {
                    let stripe =
                        [v2(-1.0, y), v2(1.0, y - 0.16), v2(1.0, y - 0.16 + h), v2(-1.0, y + h)];
                    b.poly(&xf.all(&clip(&stripe, &cone)), rgb(0xffe27a));
                }
                b.oval(&xf, v2(0.0, -1.0), v2(0.18, 0.18), line);
                b.oval(&xf, v2(0.0, -1.0), v2(0.12, 0.12), Color::WHITE);
            }
            2 => {
                // crown
                let (w, h) = (0.5, 0.36);
                for grow in [edge, 0.0] {
                    let c = if grow > 0.0 { line } else { gold };
                    b.poly(&xf.all(&rect_points(v2(0.0, 0.0), v2(w + grow, 0.13 + grow))), c);
                    for i in -1..=1 {
                        let x = i as f32 * w * 0.68;
                        let tip = v2(x, -h - grow * 1.6);
                        let spike = [v2(x - 0.17 - grow, 0.0), tip, v2(x + 0.17 + grow, 0.0)];
                        b.poly(&xf.all(&spike), c);
                    }
                }
                for i in -1..=1 {
                    let c = if i == 0 { rgb(0xff4f6e) } else { rgb(0x4fc3ff) };
                    b.oval(&xf, v2(i as f32 * 0.32, 0.0), v2(0.07, 0.07), c);
                }
            }
            3 => {
                // top hat
                let felt = rgb(0x3a3350);
                part(b, &rect_points(v2(0.0, -0.36), v2(0.36, 0.42)), felt);
                b.poly(&xf.all(&rect_points(v2(0.0, -0.1), v2(0.36, 0.09))), rgb(0xff5a5a));
                part(b, &rounded(&rect_points(v2(0.0, 0.05), v2(0.62, 0.07)), 0.0), felt);
            }
            4 => {
                // propeller beanie
                let dome: Vec<_> =
                    (0..=10).map(|i| dir(PI + i as f32 * PI / 10.0) * 0.5 + v2(0.0, 0.1)).collect();
                part(b, &dome, rgb(0x4fc3ff));
                let wedge = [v2(-0.17, 0.1), v2(0.0, -0.4), v2(0.17, 0.1)];
                b.poly(&xf.all(&clip(&wedge, &dome)), rgb(0xffe27a));
                b.line(xf.p(v2(0.0, -0.4)), xf.p(v2(0.0, -0.58)), 4.0, line);
                let spin = (self.age * (10.0 + self.vel.length() * 0.03)).sin() * 0.5;
                b.line(xf.p(v2(-spin, -0.6)), xf.p(v2(spin, -0.6)), 9.0, line);
                b.line(xf.p(v2(-spin, -0.6)), xf.p(v2(spin, -0.6)), 5.0, rgb(0xff5a5a));
            }
            5 => {
                // horns
                for s in [-1.0, 1.0] {
                    let horn = [v2(s * 0.3, 0.12), v2(s * 0.62, 0.22), v2(s * 0.74, -0.42)];
                    part(b, &horn, rgb(0xf3e6cf));
                }
            }
            6 => {
                // halo
                let y = -0.42 + 0.04 * (self.age * 3.0).sin();
                let ring: Vec<_> = (0..20)
                    .map(|i| dir(i as f32 * TAU / 20.0))
                    .map(|d| xf.p(v2(d.x * 0.46, y + d.y * 0.13)))
                    .collect();
                b.stroke(&ring, 9.0, line, true);
                b.stroke(&ring, 5.0, rgb(0xffe98a), true);
            }
            7 => {
                // antennae
                for s in [-1.0, 1.0] {
                    let bob = 0.05 * (self.age * 6.0 + s).sin() - self.hat_lean * 0.3;
                    let tip = v2(s * 0.42 + bob, -0.55);
                    b.line(xf.p(v2(s * 0.2, 0.15)), xf.p(tip), 5.0, line);
                    b.oval(&xf, tip, v2(0.17, 0.17), line);
                    b.oval(&xf, tip, v2(0.11, 0.11), rgb(0x8dff7a));
                }
            }
            8 => {
                // little pot plant
                let leaf = |s: f32| [v2(0.0, -0.3), v2(s * 0.3, -0.72), v2(s * 0.42, -0.42)];
                part(b, &leaf(-1.0), rgb(0x59c26a));
                part(b, &leaf(1.0), rgb(0x7be36b));
                part(
                    b,
                    &[v2(-0.3, -0.3), v2(0.3, -0.3), v2(0.22, 0.12), v2(-0.22, 0.12)],
                    rgb(0xd9774a),
                );
            }
            _ => {}
        }
    }

    fn paint_gun(&self, b: &mut Brush, line: Color) {
        let g = self.look.gun;
        let aim = self.aim + self.recoil * 0.35 * if self.aim.cos() < 0.0 { 1.0 } else { -1.0 };
        let kick = self.recoil * 9.0;
        // Mirrored when pointing left, so that the grip stays below.
        let flip = if aim.cos() < 0.0 { -1.0 } else { 1.0 };
        let hold = self.radius * 0.92 - kick;
        let xf = Xf::new(self.pos + dir(aim) * hold + v2(0.0, 5.0), aim).scale(1.0, flip);
        let (steel, dark, wood) = (rgb(0x8b95ad), rgb(0x4a5166), rgb(0x3b3450));
        let ink = darker(line, 0.35);
        let c = g.calibre;
        let end = 18.0 + g.length;

        let mut parts: Vec<(Vec<Vector2>, Color)> = vec![];
        let bar = |x0: f32, x1: f32, y: f32, h: f32| {
            rect_points(v2((x0 + x1) / 2.0, y), v2((x1 - x0) / 2.0, h)).to_vec()
        };
        parts.push((vec![v2(1.0, 2.0), v2(10.0, 2.0), v2(7.0, 17.0), v2(-3.0, 16.0)], wood));
        if g.rapid {
            parts.push((rounded(&bar(10.0, 22.0, 10.0, 8.0), 4.0), g.accent));
        }
        for i in 0..g.barrels {
            let y =
                if g.barrels == 2 { (i as f32 * 2.0 - 1.0) * (c * 0.55 + 1.0) - 1.5 } else { -1.5 };
            let h = if g.barrels == 2 { c * 0.5 } else { c * 0.62 };
            parts.push((bar(12.0, end, y, h), steel));
            parts.push((bar(end - 7.0, end + 1.0, y, h + 1.8), dark));
        }
        let h = (c * 0.8 + 1.5).max(7.0);
        parts.push((rounded(&bar(-4.0, 19.0, -1.5, h), 4.0), g.accent));
        for (pts, _) in &parts {
            b.poly(&xf.all(&inset(pts, -3.0)), ink);
        }
        for (pts, color) in &parts {
            b.poly(&xf.all(pts), *color);
        }
        b.poly(&xf.all(&bar(-1.0, 16.0, -h * 0.5 - 1.5, 1.6)), lighter(g.accent, 0.6));
        // hand
        let hand = xf.p(v2(3.0, 7.0));
        b.circle(hand, 8.0, line);
        b.circle(hand, 5.2, mix(lighter(self.look.color, 0.12), Color::WHITE, self.flash * 0.8));
    }
}
