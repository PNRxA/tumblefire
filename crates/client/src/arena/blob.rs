//! Blobs: body, face, hat, gun, and the visuals of whatever ails them. Menus and the HUD show the
//! same ones as [`Portrait`]s.

use super::brush::*;
use super::bullets::kind_color;
use super::faces::{self, Mood};
use super::flair::{self, Motion};
use super::hats::{self, Worn};
use super::theme::*;
use crate::fx::particles::{Kind, Particle, Particles, Rng};
use crate::style::colors;
use crate::view::PlayerView;
use godot::builtin::{Color, Vector2};
use std::f32::consts::{PI, TAU};
use tumblefire_core::protocol::*;
use tumblefire_core::stats::Stats;

/// What a blob looks like regardless of what it is doing.
#[derive(Clone, Copy)]
pub struct Look {
    pub color: Color,
    /// Goes with the colour, for those who cannot tell it from another.
    pub mark: colors::Mark,
    pub face: u8,
    pub hat: u8,
    pub pattern: u8,
    pub trail: u8,
    pub pop: u8,
    pub pose: u8,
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
        Self { moons: s.moons, ..Self::plain(entry.look, color, Gun::new(&s, color)) }
    }
    fn plain(look: PlayerLook, color: Color, gun: Gun) -> Self {
        let mark = colors::player_mark(look.color);
        let PlayerLook { color: _, face, hat, pattern, trail, pop, pose } = look.known();
        Self { color, mark, face, hat, pattern, trail, pop, pose, gun, moons: 0 }
    }
}

impl Gun {
    fn new(s: &Stats, color: Color) -> Self {
        Self {
            length: (20.0 + (s.bullet_speed - 31.0) * 0.45).clamp(12.0, 36.0),
            calibre: (s.bullet_radius * PIXELS_PER_METRE * 1.05).clamp(5.0, 15.0),
            barrels: if s.pellets > 1 { 2 } else { 1 },
            rapid: s.fire_interval < 0.19 || s.burst > 0,
            accent: kind_color(s.bullet_kind, color),
        }
    }
}

/// A blob for looking at, around the origin and with a radius of [`Portrait::R`].
#[derive(Clone, Copy)]
pub struct Portrait {
    pub look: PlayerLook,
    /// Where the eyes look; length up to 1.
    pub gaze: Vector2,
    /// Positive = flat.
    pub squash: f32,
    pub tilt: f32,
    pub dead: bool,
    pub blink: bool,
    /// Direction of the gun, if it should be there.
    pub gun: Option<f32>,
    /// How long it has been celebrating, if it is.
    pub cheer: Option<f32>,
    pub time: f32,
}

impl Portrait {
    pub const R: f32 = 30.0;

    pub fn paint(&self, b: &mut Brush, glow: &mut Brush) {
        let color = colors::player(self.look.color);
        let color = if self.dead { mix(color, rgb(0x6d6a66), 0.7) } else { color };
        let look = Look::plain(self.look, color, Gun::new(&Stats::default(), color));
        let blob = Blob {
            // Whoever draws this has the ground in mind already.
            pos: v2(0.0, -self.squash.max(0.0) * Self::R),
            gaze: Some(self.gaze),
            squash: (self.squash, 0.0),
            turn: self.tilt,
            dead: self.dead,
            blink: if self.blink { 0.0 } else { 1.0 },
            aim: self.gun.unwrap_or(0.0),
            armed: self.gun.is_some(),
            happy: self.cheer.is_some(),
            cheer: self.cheer.unwrap_or(0.0),
            radius: Self::R,
            alive: true,
            age: self.time,
            since_spawn: 9.0,
            ..Blob::new(self.look.color, look)
        };
        blob.paint(&mut Brush::default(), b, glow);
    }
}

/// How a blob is animated right now. Positions are in arena pixels.
#[derive(Clone, Copy)]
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
    /// For how long.
    pub cheer: f32,
    /// Tilt of a portrait.
    turn: f32,
    /// Where it looks, unless along the gun.
    gaze: Option<Vector2>,
    armed: bool,
    /// Knocked out, but still shown.
    dead: bool,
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
    /// How far the sticker reaches, in radii.
    pub const RIM: f32 = 1.27;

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
            cheer: 0.0,
            turn: 0.0,
            gaze: None,
            armed: true,
            dead: false,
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
        self.cheer = 0.0;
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
        self.cheer = if self.happy { self.cheer + dt } else { 0.0 };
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
        flair::trail(ps, self.look.trail, pos, self.vel, r, self.look.color, self.age, dt);
        if self.happy {
            let at = pos + flair::motion(self.look.pose, self.cheer).offset * r;
            flair::celebrate(ps, self.look.pose, at, r, dt);
        }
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
        if !self.happy {
            return self.paint_as(shadow, b, glow, Motion::default());
        }
        let m = flair::motion(self.look.pose, self.cheer);
        let up = if self.flipped > 0.5 { -1.0 } else { 1.0 };
        let mut me = *self;
        me.pos += m.offset * (self.radius * up);
        me.squash.0 += m.squash;
        me.turn += m.tilt;
        flair::backlight(b, glow, self.look.pose, me.pos, self.radius, self.cheer);
        me.paint_as(shadow, b, glow, m);
    }

    fn paint_as(&self, shadow: &mut Brush, b: &mut Brush, glow: &mut Brush, motion: Motion) {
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
        let base = Xf::at(stand).rotate(tilt + self.turn).scale(1.0 + q * 0.8, 1.0 - q);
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
        let line = rgb(INK);

        shadow.oval(&body, v2(0.3, 0.42), one, super::terrain::shade());

        let hat = self.hat(&base, q, motion.hat);
        self.paint_sticker(b, &base, &body, color, &hat);
        if has(StatusFlags::SLOWED) {
            for i in 0..5 {
                let a = 0.3 + i as f32 * TAU / 5.0;
                let spike =
                    [dir(a - 0.24) * 0.86, dir(a) * (1.2 + 0.08 * hash(i)), dir(a + 0.24) * 0.86];
                b.poly(&body.all(&spike), fade(rgb(0xd9f7ff), 0.9));
            }
        }

        // The face stays upright, unlike the hat.
        self.paint_face(b, &body.rotate(-tilt));
        hat.paint(b);
        if self.armed {
            self.paint_gun(b, line);
        }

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

    /// A die-cut vinyl sticker of something sprayed on a wall: ink, a rim of paper, and paint that
    /// ran. `base` is upright and in pixels, `body` maps the unit circle.
    fn paint_sticker(&self, b: &mut Brush, base: &Xf, body: &Xf, color: Color, hat: &Worn) {
        let zero = v2(0.0, 0.0);
        let r = self.radius;
        // The drips hang straight down whatever the body does.
        let drips = [-0.5, 0.06, 0.52].map(|x| {
            let i = self.seed % 9973 + ((x + 1.0) * 100.0) as u32;
            let x = x + 0.12 * hash(i);
            let long = 0.22 + 0.34 * hash(i * 5) - (self.vel.y / 4000.0).max(0.0);
            let foot = (1.0 - x * x).sqrt() * 0.86;
            let end = v2(x - self.vel.x / 5000.0, foot + long.max(0.06));
            (base.p(v2(x, foot * 0.8) * r), base.p(end * r), 0.10 + 0.05 * hash(i * 3))
        });
        for (grow, c) in [
            (Self::RIM - 1.0, rgb(INK)),
            (0.185, rgb(colors::PAPER_WHITE)),
            (0.045, darker(color, 0.62)),
        ] {
            // One cut around both.
            if grow > 0.1 {
                hat.hull(b, grow + 0.02, c);
            }
            b.oval(body, zero, v2(1.0 + grow, 1.0 + grow), c);
            for &(a, z, w) in &drips {
                b.line(a, z, (w + grow) * 2.0 * r, c);
            }
        }
        if self.wince > 0.0 {
            // The printing plates jump apart when somebody is hit.
            for (x, c) in [(-0.16, colors::PLATE_RED), (0.16, colors::PLATE_BLUE)] {
                b.oval(body, v2(x, 0.0), v2(1.1, 1.05), rgb(c));
            }
        }
        let low = darker(color, 0.13);
        for &(a, z, w) in &drips {
            b.line(a, z, w * 2.0 * r, low);
        }
        b.oval(body, zero, v2(0.97, 0.97), low);
        b.oval(body, v2(-0.06, -0.1), v2(0.83, 0.81), color);
        // What is painted on it rolls with it.
        let painted = body.rotate(self.rot);
        flair::paint_pattern(b, &painted, r, self.look.pattern, color, self.age);
        self.paint_dots(b, body, darker(color, 0.55));
        // Speckle from the can, and scuffs.
        for i in 0..14 {
            let i = self.seed % 9973 + i;
            let at = dir(hash(i * 3) * TAU) * (0.35 + 0.55 * hash(i * 5));
            let s = 0.018 + 0.035 * hash(i * 11);
            let c = if i.is_multiple_of(3) { lighter(color, 0.6) } else { darker(color, 0.45) };
            b.oval(&painted, at, v2(s, s), c);
        }
        for i in 0..3 {
            let a = i as f32 * 2.1 + hash(self.seed) * TAU;
            let (from, to) = (painted.p(dir(a) * 0.86), painted.p(dir(a + 0.3) * 0.56));
            b.taper(from, to, 0.075 * r, 0.02 * r, darker(color, 0.4));
        }
        b.oval(&body.rotate(-0.7), v2(0.0, -0.74), v2(0.34, 0.085), lighter(color, 0.85));
        b.oval(&body.rotate(-0.22), v2(0.0, -0.77), v2(0.07, 0.07), lighter(color, 0.85));
    }

    /// Shading as a printer does it: dots that grow towards the lower right.
    fn paint_dots(&self, b: &mut Brush, body: &Xf, ink: Color) {
        const CELL: f32 = 0.21;
        let (turned, w) = (body.rotate(0.6), dir(0.6));
        for i in -5..=5 {
            for j in -5..=5 {
                let p = v2(i as f32, j as f32) * CELL;
                let world = v2(p.x * w.x - p.y * w.y, p.x * w.y + p.y * w.x);
                let shade = world.dot(v2(0.55, 0.83)) - 0.36;
                if p.length() < 0.9 && shade > 0.0 {
                    let r = (0.13 * (shade * 1.35).sqrt()).min(0.125);
                    b.oval(&turned, p, v2(r, r), ink);
                }
            }
        }
    }

    fn paint_face(&self, b: &mut Brush, body: &Xf) {
        let mood = Mood {
            look: self.gaze.unwrap_or(dir(self.aim)),
            time: self.age,
            closed: self.blink < 0.1,
            wince: self.wince > 0.0,
            panic: self.hp < 0.3,
            happy: self.happy,
            stunned: self.status.contains(StatusFlags::STUNNED),
            angry: self.status.contains(StatusFlags::ENRAGED) || self.recoil > 0.05,
            gasp: self.vel.y > 800.0 || self.since_spawn < 0.4,
            dead: self.dead,
        };
        faces::paint(b, body, self.radius, self.look.face, self.look.color, mood);
    }

    /// `off`: how far it has been thrown, in radii.
    fn hat(&self, base: &Xf, squash: f32, off: f32) -> Worn {
        let r = self.radius;
        let hop = (-squash * 0.3).max(0.0) + (self.vel.y / 6000.0).clamp(0.0, 0.18) + off;
        // Local units: blob radii; the hat sits on the origin.
        let xf = base.shift(v2(0.0, -r * (0.8 + hop))).rotate(off * 2.0 - self.hat_lean);
        let speed = self.vel.length();
        hats::wear(self.look.hat, xf.scale(r, r), r, self.hat_lean, speed, self.age)
    }

    fn paint_gun(&self, b: &mut Brush, line: Color) {
        let g = self.look.gun;
        let aim = self.aim + self.recoil * 0.35 * if self.aim.cos() < 0.0 { 1.0 } else { -1.0 };
        let kick = self.recoil * 9.0;
        // Mirrored when pointing left, so that the grip stays below.
        let flip = if aim.cos() < 0.0 { -1.0 } else { 1.0 };
        let hold = self.radius * 0.92 - kick;
        let xf = Xf::new(self.pos + dir(aim) * hold + v2(0.0, 5.0), aim).scale(1.0, flip);
        let (steel, dark, wood) = (rgb(STEEL), rgb(0x4c4a4b), rgb(0x3a3230));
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
            b.poly(&xf.all(&inset(pts, -3.4)), line);
        }
        for (pts, color) in &parts {
            b.poly(&xf.all(pts), *color);
        }
        // Its shaded side, a scratch, and tape where it came apart.
        let low = rounded(&bar(-4.0, 19.0, -1.5 + h * 0.62, h * 0.38), 2.0);
        b.poly(&xf.all(&low), darker(g.accent, 0.3));
        b.line(xf.p(v2(11.0, -h * 0.3)), xf.p(v2(15.0, h * 0.25)), 1.3, darker(g.accent, 0.55));
        b.poly(&xf.all(&bar(-2.0, 9.0, -h * 0.5 - 1.5, 1.6)), lighter(g.accent, 0.6));
        let wrap = [v2(20.5, -4.4), v2(24.5, -4.4), v2(25.5, 1.4), v2(21.5, 1.4)];
        b.poly(&xf.all(&wrap), rgb(colors::PAPER));
        // How it looks at whoever is in front of it.
        for (barrel, _) in parts.iter().filter(|p| p.1 == dark) {
            let x = barrel[1].x;
            let (top, foot) = (barrel[1].y + 1.4, barrel[2].y - 1.4);
            b.line(xf.p(v2(x - 2.0, top)), xf.p(v2(x - 2.0, foot)), 1.8, line);
        }
        // hand
        let hand = xf.p(v2(3.0, 7.0));
        b.circle(hand, 8.0, line);
        b.circle(hand, 5.2, mix(lighter(self.look.color, 0.12), Color::WHITE, self.flash * 0.8));
    }
}
