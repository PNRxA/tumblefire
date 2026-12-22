//! Fixed-point wire types. Postcard writes integers as varints, so the scales are chosen to keep
//! typical values within two bytes.

use crate::Vec2;
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

fn q16(v: f32, scale: f32) -> i16 {
    // `as` saturates and maps NaN to 0.
    (v * scale).round() as i16
}

/// Position: 1/256 m steps (a quarter pixel at 60 px/m), range +-128 m.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QVec {
    x: i16,
    y: i16,
}

impl QVec {
    const SCALE: f32 = 256.0;
    pub fn get(self) -> Vec2 {
        Vec2 { x: self.x as f32 / Self::SCALE, y: self.y as f32 / Self::SCALE }
    }
}
impl From<Vec2> for QVec {
    fn from(v: Vec2) -> Self {
        Self { x: q16(v.x, Self::SCALE), y: q16(v.y, Self::SCALE) }
    }
}

/// Velocity: 1/32 m/s steps, range +-1024 m/s.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QVel {
    x: i16,
    y: i16,
}

impl QVel {
    const SCALE: f32 = 32.0;
    pub fn get(self) -> Vec2 {
        Vec2 { x: self.x as f32 / Self::SCALE, y: self.y as f32 / Self::SCALE }
    }
}
impl From<Vec2> for QVel {
    fn from(v: Vec2) -> Self {
        Self { x: q16(v.x, Self::SCALE), y: q16(v.y, Self::SCALE) }
    }
}

/// Angle in 1/4096 turns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QAngle(u16);

impl QAngle {
    const STEPS: f32 = 4096.0;
    /// Radians in `0..TAU`.
    pub fn get(self) -> f32 {
        self.0 as f32 / Self::STEPS * TAU
    }
    pub fn dir(self) -> Vec2 {
        Vec2::from_angle(self.get())
    }
}
impl From<f32> for QAngle {
    fn from(radians: f32) -> Self {
        let turns = (radians / TAU).rem_euclid(1.0);
        Self((turns * Self::STEPS).round() as u16 % Self::STEPS as u16)
    }
}

/// Small length in one byte: centimetres up to 1.5 m, decimetres from there to 12 m.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QLen(u8);

impl QLen {
    const FINE: u8 = 150;
    pub fn get(self) -> f32 {
        let coarse = self.0.saturating_sub(Self::FINE) as f32 / 10.0;
        self.0.min(Self::FINE) as f32 / 100.0 + coarse
    }
}
impl From<f32> for QLen {
    fn from(metres: f32) -> Self {
        let steps = if metres <= 1.5 { metres * 100.0 } else { 150.0 + (metres - 1.5) * 10.0 };
        Self(steps.round() as u8)
    }
}

/// Fraction 0.0..=1.0 in one byte. Only an exact zero encodes as zero, so "almost done" and
/// "done" stay distinguishable.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QFrac(u8);

impl QFrac {
    pub fn get(self) -> f32 {
        self.0 as f32 / 255.0
    }
    pub fn is_zero(self) -> bool {
        self.0 == 0
    }
}
impl From<f32> for QFrac {
    fn from(f: f32) -> Self {
        Self((f * 255.0).ceil() as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::vec2;

    #[test]
    fn quantization_error_is_small() {
        for i in -200..200 {
            let v = vec2(i as f32 * 0.137, i as f32 * -0.071);
            assert!(QVec::from(v).get().distance(v) < 0.004);
            assert!(QVel::from(v).get().distance(v) < 0.03);
            let a = i as f32 * 0.31;
            assert!(QAngle::from(a).dir().distance(Vec2::from_angle(a)) < 0.001);
        }
    }

    #[test]
    fn extremes_saturate() {
        assert_eq!(QVec::from(vec2(1e9, f32::NAN)).get().y, 0.0);
        assert!(QVec::from(vec2(1e9, 0.0)).get().x > 127.0);
        assert_eq!(QLen::from(-1.0).get(), 0.0);
        assert_eq!(QLen::from(1e9).get(), 12.0);
        for (len, error) in [(0.13, 0.001), (0.5, 0.001), (1.5, 0.001), (2.5, 0.001), (4.44, 0.051)]
        {
            assert!((QLen::from(len).get() - len).abs() < error);
        }
        assert!(!QFrac::from(0.0001).is_zero());
        assert_eq!(QFrac::from(1.0).get(), 1.0);
        assert_eq!(QAngle::from(-1e-9).get(), 0.0);
    }
}
