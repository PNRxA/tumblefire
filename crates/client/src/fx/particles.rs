//! A fixed-size pool of short-lived specks, simulated and drawn on the CPU.

use crate::arena::brush::*;
use crate::arena::faces::heart_points;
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

    pub fn draw(&self, solid: &mut Brush, glow: &mut Brush) {
        for p in self.pool.iter().filter(|p| p.age >= 0.0) {
            let t = (p.age / p.life).clamp(0.0, 1.0);
            let r = p.size.0 + (p.size.1 - p.size.0) * t;
            let c = mix(p.color.0, p.color.1, t);
            let ease = 1.0 - (1.0 - t) * (1.0 - t);
            match p.kind {
                Kind::Dot => solid.circle(p.pos, r, c),
                Kind::Spark => {
                    let tail = p.pos - p.vel * 0.035;
                    glow.taper(tail, p.pos, r * 0.2, r, c);
                }
                Kind::Smoke => solid.circle(p.pos, r, fade(c, 2.0 - 2.0 * t)),
                Kind::Shard => {
                    let xf = Xf::new(p.pos, p.rot).scale(r, r);
                    let pts = [v2(-1.0, -0.5), v2(0.3, -0.8), v2(1.0, 0.3), v2(-0.4, 0.7)];
                    solid.poly(&xf.all(&pts), fade(c, 3.0 - 3.0 * t));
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
                Kind::Ring | Kind::GlowRing => {
                    let r = p.size.0 + (p.size.1 - p.size.0) * ease;
                    let width = (p.size.1 * 0.22).clamp(3.0, 26.0) * (1.0 - t);
                    let brush = if p.kind == Kind::Ring { &mut *solid } else { &mut *glow };
                    brush.ring(p.pos, r, width, fade(c, 1.6 - 1.6 * t));
                }
                Kind::Glow => glow.glow(p.pos, r, fade(c, 1.0 - t)),
                Kind::Flame => {
                    let up = p.vel.try_normalized().unwrap_or(v2(0.0, -1.0));
                    solid.taper(p.pos, p.pos + up * r * 1.6, r * 2.0, r * 0.3, c);
                    glow.glow(p.pos, r * 3.0, fade(c, 0.35 * (1.0 - t)));
                }
                Kind::Star => {
                    let c = fade(c, 3.0 - 3.0 * t);
                    solid.poly(
                        &star_points(p.pos, r + 2.5, r * 0.5 + 2.0, 5, p.rot),
                        darker(c, 0.65),
                    );
                    solid.star(p.pos, &star_points(p.pos, r, r * 0.5, 5, p.rot), c, c);
                }
                Kind::Plus => {
                    let c = fade(c, 3.0 - 3.0 * t);
                    for (grow, c) in [(2.5, darker(c, 0.6)), (0.0, c)] {
                        let (long, thin) = (r + grow, r * 0.38 + grow);
                        solid.poly(&rect_points(p.pos, v2(long, thin)), c);
                        solid.poly(&rect_points(p.pos, v2(thin, long)), c);
                    }
                }
                Kind::Bubble => {
                    let c = fade(c, 3.0 - 3.0 * t);
                    solid.circle(p.pos, r, fade(c, 0.35));
                    solid.ring(p.pos, r, 2.0, c);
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
                    for i in 0..3 {
                        let arm = dir(p.rot + i as f32 * TAU / 6.0) * r;
                        solid.line(p.pos - arm, p.pos + arm, 2.2, fade(c, 2.0 - 2.0 * t));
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
            Eye, Heart, Note,
        ];
        ps.burst(CAPACITY * 2, |rng| {
            let at = rng.dir() * 100.0;
            Particle::new(rng.pick(&kinds), at).vel(rng.dir() * 50.0)
        });
        assert_eq!(ps.len(), CAPACITY);
        ps.update(0.1, |_| None);
        let (mut a, mut b) = <(Brush, Brush)>::default();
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
