//! A fixed-size pool of short-lived specks, simulated and drawn on the CPU.

use crate::arena::brush::*;
use crate::arena::faces::heart_points;
use crate::style::colors::{INK, PAPER, brightness};
use crate::style::paper;
use godot::builtin::{Color, Vector2};
use std::f32::consts::TAU;

/// When the pool is full, new particles replace old ones.
const CAPACITY: usize = 700;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Round, shrinking or growing from the first size to the second.
    Dot,
    /// Bright streak along the velocity.
    Spark,
    /// Round and soft; fades in the second half of its life.
    Smoke,
    /// Tumbling angular chip.
    Shard,
    /// Outlined droplet that stretches in flight and splats on terrain.
    Goo,
    /// Expanding ring; `size` is the radius, thins out over time.
    Ring,
    /// ... the same, additive.
    GlowRing,
    /// Additive soft light.
    Glow,
    Flame,
    Star,
    Plus,
    /// Hollow circle with a highlight.
    Bubble,
    /// Six-armed snowflake.
    Flake,
    /// Googly eye without an owner.
    Eye,
    Heart,
    /// The musical kind.
    Note,
    /// A jagged flash out of a comic strip, longer in the direction of `rot`.
    Flash,
    /// Lightning from `pos`, as long as its first size, in the direction of `rot`.
    Bolt,
}

#[derive(Clone, Copy, Debug)]
pub struct Particle {
    pub kind: Kind,
    /// Arena pixels, and pixels per second.
    pub pos: Vector2,
    pub vel: Vector2,
    /// Starts negative for a delayed appearance.
    pub age: f32,
    pub life: f32,
    /// At birth and at death.
    pub size: (f32, f32),
    pub color: (Color, Color),
    pub rot: f32,
    pub spin: f32,
    pub gravity: f32,
    /// Share of the velocity lost per second.
    pub drag: f32,
}

impl Particle {
    pub fn new(kind: Kind, pos: Vector2) -> Self {
        let white = Color::WHITE;
        Self {
            kind,
            pos,
            vel: v2(0.0, 0.0),
            age: 0.0,
            life: 0.5,
            size: (4.0, 0.0),
            color: (white, white),
            rot: 0.0,
            spin: 0.0,
            gravity: 0.0,
            drag: 0.0,
        }
    }
    pub fn vel(self, vel: Vector2) -> Self {
        Self { vel, ..self }
    }
    pub fn life(self, life: f32) -> Self {
        Self { life, ..self }
    }
    pub fn delay(self, delay: f32) -> Self {
        Self { age: -delay, ..self }
    }
    pub fn size(self, from: f32, to: f32) -> Self {
        Self { size: (from, to), ..self }
    }
    pub fn color(self, c: Color) -> Self {
        Self { color: (c, c), ..self }
    }
    pub fn colors(self, from: Color, to: Color) -> Self {
        Self { color: (from, to), ..self }
    }
    pub fn spin(self, rot: f32, spin: f32) -> Self {
        Self { rot, spin, ..self }
    }
    pub fn forces(self, gravity: f32, drag: f32) -> Self {
        Self { gravity, drag, ..self }
    }
}

impl Particle {
    /// Something that stays the same for as long as it lives.
    fn seed(&self) -> u32 {
        self.life.to_bits() ^ self.size.0.to_bits().rotate_left(9)
    }
    /// Could hide somebody.
    fn is_large(&self) -> bool {
        let r = self.size.0.max(self.size.1);
        match self.kind {
            Kind::Ring | Kind::GlowRing => true,
            Kind::Dot => r > 9.0,
            Kind::Flash => r > 40.0,
            Kind::Smoke => r > 30.0,
            _ => false,
        }
    }
    /// Age in 0..1, present size and colour.
    fn now(&self) -> (f32, f32, Color) {
        let t = (self.age / self.life).clamp(0.0, 1.0);
        let r = self.size.0 + (self.size.1 - self.size.0) * t;
        (t, r, mix(self.color.0, self.color.1, t))
    }

    fn draw_flash(&self, b: &mut Brush) {
        let (t, r, c) = self.now();
        let r = r * (1.0 - t * t * 0.6);
        let seed = self.seed();
        let xf = Xf::new(self.pos, self.rot);
        let spikes = |k: f32, grow: f32| -> Vec<Vector2> {
            (0..18u32)
                .map(|i| {
                    let a = i as f32 * TAU / 18.0;
                    // Long ahead, short behind.
                    let ahead = 0.62 + 0.38 * a.cos();
                    let reach = if i % 2 == 0 { 0.75 + 0.5 * hash(seed + i) } else { 0.42 };
                    xf.p(dir(a) * (r * k * reach * ahead + grow) + v2(r * 0.16, 0.0))
                })
                .collect()
        };
        let hub = xf.p(v2(r * 0.16, 0.0));
        for (k, grow, c) in
            [(1.0, 3.5, rgb(INK)), (1.0, 0.0, Color { a: 1.0, ..c }), (0.6, 0.0, rgb(0xfff6df))]
        {
            b.star(hub, &spikes(k, grow), c, c);
        }
    }

    fn draw_bolt(&self, b: &mut Brush, glow: &mut Brush) {
        let (t, _, c) = self.now();
        let long = self.size.0;
        // Strikes three times on its way out.
        let take = self.seed().wrapping_add((t * 3.0) as u32 * 57);
        let xf = Xf::new(self.pos, self.rot);
        let n = (long / 26.0).ceil().clamp(2.0, 16.0) as u32;
        let path: Vec<_> = (0..=n)
            .map(|i| {
                let k = i as f32 / n as f32;
                let side = if i == 0 || i == n { 0.0 } else { hash(take + i) * 2.0 - 1.0 };
                xf.p(v2(long * k, side * (long * 0.12).min(20.0)))
            })
            .collect();
        let w = 6.5 * (1.0 - t * t);
        glow.polyline(&path, w * 5.0, fade(c, 0.35 * (1.0 - t)));
        b.polyline(&path, w + 6.0, rgb(INK));
        b.polyline(&path, w + 1.0, Color { a: 1.0, ..c });
        b.polyline(&path, w * 0.4, Color::WHITE);
    }

    /// Out of a comic strip: opaque, with an outline of ink. Goes behind the players.
    fn draw_large(&self, b: &mut Brush) {
        let (t, r, c) = self.now();
        let (ink, paper) = (rgb(INK), rgb(PAPER));
        let c = Color { a: 1.0, ..c };
        let turn = (self.seed() % 628) as f32 * 0.01;
        match self.kind {
            Kind::Smoke => {
                // Nothing shows through it, so there must be less of it.
                let r = r * 0.55 * (1.6 - 1.6 * t).min(1.0);
                if r < 2.0 {
                    return;
                }
                let fill = if brightness(c) < 0.45 { rgb(0xc4bcad) } else { paper };
                for (grow, c) in [(1.5 + r * 0.05, ink), (0.0, fill)] {
                    for i in 0..5u32 {
                        let k = hash(self.seed().wrapping_add(i * 7));
                        let at = dir(i as f32 * TAU / 5.0 + self.rot) * (r * 0.55);
                        b.circle(self.pos + at, r * (0.38 + 0.24 * k) + grow, c);
                    }
                    b.circle(self.pos, r * 0.5 + grow, c);
                }
            }
            Kind::Ring | Kind::GlowRing => {
                // Strokes of a brush that fly apart, not a closed line: whoever is inside stays
                // visible.
                let r = self.size.0 + (self.size.1 - self.size.0) * (1.0 - (1.0 - t) * (1.0 - t));
                let width = (self.size.1 * 0.11).clamp(3.0, 11.0) * (1.0 - t);
                if width > 1.0 {
                    let n = ((r / 11.0) as u32).clamp(6, 16);
                    let c = if self.kind == Kind::Ring { paper } else { c };
                    let seed = self.seed();
                    for i in 0..n {
                        let a = turn + (i as f32 + 0.5 * hash(seed + i)) * TAU / n as f32;
                        let long =
                            TAU / n as f32 * (0.3 + 0.3 * hash(seed + i + 50)) * (1.0 - t * 0.5);
                        let (p, q) = (dir(a) * r, dir(a + long) * (r * 1.03));
                        let (p, q) = (self.pos + p, self.pos + q);
                        let u = (q - p).normalized_or_zero() * 2.5;
                        b.taper(p - u, q + u, width + 5.0, 4.0, ink);
                        b.taper(p, q, width, 1.0, c);
                    }
                }
            }
            Kind::Flash => self.draw_flash(b),
            _ if r > 7.0 => {
                let fill = if brightness(c) > 0.72 { rgb(0xffe14a) } else { c };
                paper::burst(b, self.pos, r * 1.3, 7, turn, fill);
            }
            _ => {
                b.circle(self.pos, r + 2.0, ink);
                b.circle(self.pos, r, c);
            }
        }
    }
}

/// Small xorshift generator; effects do not need more.
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Self(seed | 1)
    }
    /// 0..1
    pub fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
    pub fn dir(&mut self) -> Vector2 {
        dir(self.range(0.0, TAU))
    }
    /// Within `spread` radians of `angle`.
    pub fn cone(&mut self, angle: f32, spread: f32) -> Vector2 {
        dir(angle + self.range(-spread, spread))
    }
    pub fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[(self.unit() * from.len() as f32) as usize % from.len()]
    }
    /// True this often per second, on average.
    pub fn chance(&mut self, per_second: f32, dt: f32) -> bool {
        self.unit() < per_second * dt
    }
}

/// Where a droplet hit something.
pub struct Splash {
    pub piece: usize,
    pub pos: Vector2,
    pub normal: Vector2,
    pub size: f32,
    pub color: Color,
}

pub struct Particles {
    pool: Vec<Particle>,
    /// Next slot to overwrite when full.
    cursor: usize,
    pub rng: Rng,
}

impl Default for Particles {
    fn default() -> Self {
        Self { pool: Vec::with_capacity(CAPACITY), cursor: 0, rng: Rng::new(0x7e57) }
    }
}

impl Particles {
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.pool.len()
    }
    pub fn clear(&mut self) {
        self.pool.clear();
    }

    pub fn add(&mut self, p: Particle) {
        if self.pool.len() < CAPACITY {
            self.pool.push(p);
        } else {
            self.cursor = (self.cursor + 1) % CAPACITY;
            self.pool[self.cursor] = p;
        }
    }
    pub fn burst(&mut self, n: usize, mut make: impl FnMut(&mut Rng) -> Particle) {
        for _ in 0..n {
            let p = make(&mut self.rng);
            self.add(p);
        }
    }

    /// `solid` finds the terrain piece containing a point, the closest point on its surface, and
    /// the normal there.
    pub fn update(
        &mut self,
        dt: f32,
        solid: impl Fn(Vector2) -> Option<(usize, Vector2, Vector2)>,
    ) -> Vec<Splash> {
        let mut splashes = vec![];
        self.pool.retain_mut(|p| {
            p.age += dt;
            if p.age < 0.0 {
                return true;
            }
            p.vel.y += p.gravity * dt;
            p.vel *= 1.0 / (1.0 + p.drag * dt);
            p.pos += p.vel * dt;
            p.rot += p.spin * dt;
            if p.kind == Kind::Goo
                && let Some((piece, pos, normal)) = solid(p.pos)
            {
                let (size, color) = (p.size.0, p.color.0);
                splashes.push(Splash { piece, pos, normal, size, color });
                return false;
            }
            p.age < p.life
        });
        splashes
    }

    /// Drops those that are further from the origin.
    pub fn keep_within(&mut self, reach: f32) {
        self.pool.retain(|p| p.pos.length() < reach);
        self.cursor = 0;
    }

    /// What is large and opaque. Call before painting the players, then [`Self::draw`].
    pub fn draw_behind(&self, solid: &mut Brush) {
        self.pool.iter().filter(|p| p.age >= 0.0 && p.is_large()).for_each(|p| p.draw_large(solid));
    }

    pub fn draw(&self, solid: &mut Brush, glow: &mut Brush) {
        let ink = rgb(INK);
        let mut lights: Vec<Vector2> = vec![];
        for p in self.pool.iter().filter(|p| p.age >= 0.0 && !p.is_large()) {
            let (t, r, c) = p.now();
            match p.kind {
                Kind::Dot => {
                    if r > 2.6 && c.a > 0.5 {
                        solid.circle(p.pos, r + 1.8, fade(ink, c.a));
                    }
                    solid.circle(p.pos, r, c);
                }
                Kind::Flash => p.draw_flash(solid),
                Kind::Bolt => p.draw_bolt(solid, glow),
                Kind::Spark => {
                    let c = Color { a: 1.0, ..c };
                    let c = if brightness(c) > 0.6 { rgb(PAPER) } else { c };
                    let tail = p.pos - p.vel * 0.04;
                    solid.taper(tail, p.pos, r * 0.4 + 2.0, r + 4.0, ink);
                    solid.taper(tail, p.pos, r * 0.2, r, c);
                }
                Kind::Smoke => {
                    // Specks from a can.
                    let (c, r) = (fade(c, 1.1 - 1.1 * t), r * 0.6);
                    let k = |i: u32| hash(p.seed().wrapping_add(i * 11));
                    solid.circle(p.pos, r * 0.68, fade(c, 0.7));
                    for i in 0..6 {
                        let at = p.pos + dir(k(i) * TAU) * (r * (0.7 + 0.6 * k(i + 20)));
                        let w = r * (0.08 + 0.13 * k(i + 40));
                        solid.poly(&rect_points(at, v2(w, w)), c);
                    }
                }
                Kind::Shard => {
                    // A scrap of paper, or of whatever broke.
                    let c = Color { a: 1.0, ..if brightness(c) < 0.3 { rgb(PAPER) } else { c } };
                    let xf = Xf::new(p.pos, p.rot).scale(r, r);
                    let pts = [v2(-1.0, -0.5), v2(0.3, -0.8), v2(1.0, 0.3), v2(-0.4, 0.7)];
                    solid.poly(&inset(&xf.all(&pts), -2.0), ink);
                    solid.poly(&xf.all(&pts), c);
                }
                Kind::Goo => {
                    let speed = p.vel.length();
                    let stretch = 1.0 + (speed / 1500.0).min(0.35);
                    let xf = Xf::new(p.pos, p.vel.y.atan2(p.vel.x)).scale(stretch, 1.0 / stretch);
                    let line = r + 2.6;
                    solid.oval(&xf, v2(0.0, 0.0), v2(line, line), darker(c, 0.6));
                    solid.oval(&xf, v2(0.0, 0.0), v2(r, r), c);
                    solid.circle(p.pos + v2(-0.3, -0.35) * r, r * 0.3, lighter(c, 0.6));
                }
                // Always large.
                Kind::Ring | Kind::GlowRing => {}
                Kind::Glow => {
                    // Several in one place share the light, or everybody there would be white.
                    let near = lights.iter().filter(|q| q.distance_to(p.pos) < r * 0.5).count();
                    lights.push(p.pos);
                    glow.glow(p.pos, r, fade(c, (1.0 - t) / (1.0 + near as f32)));
                }
                Kind::Flame => {
                    let up = p.vel.try_normalized().unwrap_or(v2(0.0, -1.0));
                    // A tongue with a kink in it.
                    let side = v2(-up.y, up.x) * (r * 0.5 * (p.age * 26.0 + p.life * 90.0).sin());
                    let tip = p.pos + up * (r * 2.3) + side;
                    if r > 2.0 {
                        solid.taper(p.pos, tip + up * 3.0, r * 2.0 + 4.0, 2.5, ink);
                    }
                    solid.taper(p.pos, tip, r * 2.0, r * 0.2, c);
                    solid.circle(p.pos, r * 0.5, lighter(c, 0.65));
                    glow.glow(p.pos, r * 2.6, fade(c, 0.25 * (1.0 - t)));
                }
                Kind::Star => {
                    let c = fade(c, 3.0 - 3.0 * t);
                    solid.poly(
                        &star_points(p.pos, r + 2.5, r * 0.5 + 2.0, 5, p.rot),
                        fade(ink, c.a),
                    );
                    solid.star(p.pos, &star_points(p.pos, r, r * 0.5, 5, p.rot), c, c);
                }
                Kind::Plus => {
                    let c = fade(c, 3.0 - 3.0 * t);
                    for (grow, c) in [(2.5, fade(ink, c.a)), (0.0, c)] {
                        let (long, thin) = (r + grow, r * 0.38 + grow);
                        solid.poly(&rect_points(p.pos, v2(long, thin)), c);
                        solid.poly(&rect_points(p.pos, v2(thin, long)), c);
                    }
                }
                Kind::Bubble => {
                    let c = fade(c, 3.0 - 3.0 * t);
                    solid.circle(p.pos, r, fade(c, 0.4));
                    solid.ring(p.pos, r, 5.0, fade(ink, c.a));
                    solid.ring(p.pos, r, 2.4, c);
                    solid.circle(p.pos + v2(-0.35, -0.35) * r, r * 0.22, lighter(c, 0.7));
                }
                Kind::Eye => {
                    solid.circle(p.pos, r + 2.6, darker(Color::RED, 0.85));
                    solid.circle(p.pos, r, c);
                    solid.circle(p.pos + dir(p.rot) * r * 0.45, r * 0.45, Color::BLACK);
                }
                Kind::Heart => {
                    let c = fade(c, 3.0 - 3.0 * t);
                    solid.star(
                        p.pos,
                        &heart_points(p.pos, r + 2.2),
                        darker(c, 0.6),
                        darker(c, 0.6),
                    );
                    solid.star(p.pos, &heart_points(p.pos, r), c, c);
                }
                Kind::Note => {
                    let c = fade(c, 3.0 - 3.0 * t);
                    let dark = darker(c, 0.75);
                    let stem =
                        [v2(0.42, 0.6), v2(0.42, -1.0), v2(1.0, -0.6)].map(|q| p.pos + q * r);
                    for (grow, c) in [(2.2, dark), (0.0, c)] {
                        solid.circle(p.pos + v2(0.0, 0.65) * r, r * 0.48 + grow, c);
                        solid.polyline(&stem, r * 0.26 + 2.0 * grow, c);
                    }
                }
                Kind::Flake => {
                    let show = 2.0 - 2.0 * t;
                    for (w, c) in [(6.0, ink), (2.6, c)] {
                        for i in 0..3 {
                            let arm = dir(p.rot + i as f32 * TAU / 6.0) * (r + w * 0.3);
                            solid.line(p.pos - arm, p.pos + arm, w, fade(c, show));
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn particles_fall_and_expire() {
        let mut ps = Particles::default();
        let falling = Particle::new(Kind::Dot, v2(0.0, 0.0)).life(1.0).forces(100.0, 0.0);
        ps.add(falling);
        ps.add(falling.delay(0.5));
        for _ in 0..50 {
            ps.update(0.01, |_| None);
        }
        assert!((ps.pool[0].pos.y - 12.5).abs() < 0.5, "{}", ps.pool[0].pos.y);
        assert!(ps.pool[1].pos.y < 0.1);
        ps.update(0.6, |_| None);
        assert_eq!(ps.len(), 1);
        ps.update(1.0, |_| None);
        assert_eq!(ps.len(), 0);
    }

    #[test]
    fn pool_is_bounded_and_draws_finite_geometry() {
        let mut ps = Particles::default();
        use Kind::*;
        let kinds = [
            Dot, Spark, Smoke, Shard, Goo, Ring, GlowRing, Glow, Flame, Star, Plus, Bubble, Flake,
            Eye, Heart, Note, Flash, Bolt,
        ];
        ps.burst(CAPACITY * 2, |rng| {
            let at = rng.dir() * 100.0;
            Particle::new(rng.pick(&kinds), at).vel(rng.dir() * 50.0)
        });
        assert_eq!(ps.len(), CAPACITY);
        ps.update(0.1, |_| None);
        let (mut a, mut b) = <(Brush, Brush)>::default();
        ps.draw_behind(&mut a);
        ps.draw(&mut a, &mut b);
        assert!(a.points.iter().chain(&b.points).all(|p| p.x.is_finite() && p.y.is_finite()));
        assert!(!a.indices.is_empty() && !b.indices.is_empty());
    }

    #[test]
    fn goo_splashes_on_terrain() {
        let mut ps = Particles::default();
        ps.add(Particle::new(Kind::Goo, v2(0.0, 0.0)).vel(v2(0.0, 100.0)).life(9.0));
        let floor = |p: Vector2| (p.y > 50.0).then_some((3, p, v2(0.0, -1.0)));
        let hits: Vec<_> = (0..60).flat_map(|_| ps.update(0.01, floor)).collect();
        assert_eq!(hits.len(), 1);
        assert_eq!((hits[0].piece, ps.len()), (3, 0));
    }
}
