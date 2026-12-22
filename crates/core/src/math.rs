use serde::{Deserialize, Serialize};
use std::ops::{Add, AddAssign, Mul, Neg, Sub};

// The standard library leaves these to the C library of the system, and each of those rounds a
// little differently (even two versions of the same one do). Clients have to get what the server
// gets, bit for bit, so everything in this crate uses these instead: see `clippy.toml`. What is
// not here (`+ - * / %`, `sqrt`, rounding) is exact everywhere.
pub fn sin(a: f32) -> f32 {
    libm::sinf(a)
}
pub fn cos(a: f32) -> f32 {
    libm::cosf(a)
}
pub fn atan2(y: f32, x: f32) -> f32 {
    libm::atan2f(y, x)
}
pub fn ln(x: f32) -> f32 {
    libm::logf(x)
}
pub fn powf(x: f32, y: f32) -> f32 {
    libm::powf(x, y)
}

/// Plain 2D vector used in the public API and in map data (full `f32` precision).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

pub const fn vec2(x: f32, y: f32) -> Vec2 {
    Vec2 { x, y }
}

impl Vec2 {
    pub const ZERO: Vec2 = vec2(0.0, 0.0);

    pub fn from_angle(a: f32) -> Self {
        vec2(cos(a), sin(a))
    }
    pub fn angle(self) -> f32 {
        atan2(self.y, self.x)
    }
    pub fn dot(self, o: Self) -> f32 {
        self.x * o.x + self.y * o.y
    }
    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }
    pub fn distance(self, o: Self) -> f32 {
        (self - o).length()
    }
    /// Unit vector, or `fallback` when the length is (almost) zero or not finite.
    pub fn normalize_or(self, fallback: Self) -> Self {
        let l = self.length();
        if l > 1e-5 && l.is_finite() { self * (1.0 / l) } else { fallback }
    }
    pub fn rotated(self, a: f32) -> Self {
        let (s, c) = (sin(a), cos(a));
        vec2(self.x * c - self.y * s, self.x * s + self.y * c)
    }
    pub fn lerp(self, o: Self, t: f32) -> Self {
        self + (o - self) * t
    }
}

impl Add for Vec2 {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        vec2(self.x + o.x, self.y + o.y)
    }
}
impl AddAssign for Vec2 {
    fn add_assign(&mut self, o: Self) {
        *self = *self + o;
    }
}
impl Sub for Vec2 {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        vec2(self.x - o.x, self.y - o.y)
    }
}
impl Mul<f32> for Vec2 {
    type Output = Self;
    fn mul(self, k: f32) -> Self {
        vec2(self.x * k, self.y * k)
    }
}
impl Neg for Vec2 {
    type Output = Self;
    fn neg(self) -> Self {
        self * -1.0
    }
}

/// Interpolates between angles along the shorter arc.
pub fn lerp_angle(a: f32, b: f32, t: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    a + ((b - a + PI).rem_euclid(TAU) - PI) * t
}

type RVec = rapier2d::math::Vector;
impl From<RVec> for Vec2 {
    fn from(v: RVec) -> Self {
        vec2(v.x, v.y)
    }
}
impl From<Vec2> for RVec {
    fn from(v: Vec2) -> Self {
        RVec::new(v.x, v.y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lerp_angle_takes_short_way() {
        let r = lerp_angle(3.0, -3.0, 0.5);
        assert!((r - std::f32::consts::PI).abs() < 1e-3, "{r}");
    }
}
