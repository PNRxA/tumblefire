//! Camera feel: trauma-based shake plus a short zoom punch.

use crate::arena::brush::v2;
use godot::builtin::Vector2;

/// Largest displacement in pixels and rotation in radians, at full trauma.
const MAX_OFFSET: f32 = 26.0;
const MAX_ROLL: f32 = 0.012;
const MAX_PUNCH: f32 = 0.035;

/// Adding trauma is linear, but the shake grows with its square: small bumps stay subtle, and
/// many of them together cannot exceed the cap.
pub struct Shake {
    trauma: f32,
    punch: f32,
    time: f32,
    /// User setting, 0 = off.
    pub scale: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shaken {
    pub offset: Vector2,
    pub roll: f32,
    /// Added to a zoom of 1.
    pub zoom: f32,
}

impl Default for Shake {
    fn default() -> Self {
        Self { trauma: 0.0, punch: 0.0, time: 0.0, scale: 1.0 }
    }
}

impl Shake {
    pub fn add(&mut self, trauma: f32) {
        self.trauma = (self.trauma + trauma).min(1.0);
    }
    pub fn punch(&mut self, amount: f32) {
        self.punch = self.punch.max(amount.min(1.0));
    }

    /// Present trauma, as far as the user wants any.
    pub fn strength(&self) -> f32 {
        self.trauma * self.scale
    }

    pub fn update(&mut self, dt: f32) -> Shaken {
        self.time += dt;
        self.trauma = (self.trauma - dt * 1.5).max(0.0);
        self.punch = (self.punch - dt * 3.5).max(0.0);
        let k = self.trauma * self.trauma * self.scale;
        let t = self.time;
        Shaken {
            offset: v2(wobble(t * 11.0, 0.0), wobble(t * 12.3, 9.0)) * (MAX_OFFSET * k),
            roll: wobble(t * 9.0, 21.0) * MAX_ROLL * k,
            zoom: self.punch * self.punch * MAX_PUNCH * self.scale,
        }
    }
}

/// Smooth noise in -1..1.
fn wobble(t: f32, seed: f32) -> f32 {
    ((t * 2.1 + seed).sin() + (t * 3.7 + seed * 1.7).sin() * 0.7 + (t * 5.9 + seed).cos() * 0.4)
        / 2.1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peak(s: &mut Shake) -> f32 {
        (0..20).map(|_| s.update(0.01).offset.length()).fold(0.0, f32::max)
    }

    #[test]
    fn is_capped_and_settles() {
        let mut s = Shake::default();
        (0..50).for_each(|_| s.add(0.5));
        s.punch(9.0);
        assert!(s.update(0.001).zoom <= MAX_PUNCH);
        assert!(peak(&mut s) <= MAX_OFFSET * 1.5);
        s.update(2.0);
        assert_eq!(s.update(0.01), Shaken { offset: s.update(0.0).offset, ..Default::default() });
        assert_eq!(s.update(0.01).offset.length(), 0.0);
    }

    #[test]
    fn small_trauma_is_subtle_and_scale_applies() {
        let (mut small, mut big, mut off) = <(Shake, Shake, Shake)>::default();
        off.scale = 0.0;
        small.add(0.25);
        big.add(1.0);
        off.add(1.0);
        assert!(peak(&mut small) < peak(&mut big) * 0.2);
        assert_eq!(peak(&mut off), 0.0);
    }
}
