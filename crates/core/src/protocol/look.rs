use rand::{Rng, RngExt};
use serde::{Deserialize, Serialize};

/// Cosmetics. In every slot but the colour, 0 is the plain one ("none").
///
/// Clients draw these; the numbers mean what their catalogue says. Anybody may send values that do
/// not exist (yet) here: those become 0, see [`PlayerLook::known`]. Colours wrap instead.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerLook {
    /// Index into [`super::PLAYER_COLORS`]. The room may assign another one to keep colours
    /// distinct.
    pub color: u8,
    pub face: u8,
    pub hat: u8,
    /// What is painted on the body.
    pub pattern: u8,
    /// What the blob leaves behind when it is fast.
    pub trail: u8,
    /// How it goes when it is knocked out.
    pub pop: u8,
    /// How it celebrates.
    pub pose: u8,
}

/// How many there are of each. Only ever grows: the numbers are in people's settings.
pub const FACES: u8 = 24;
pub const HATS: u8 = 36;
pub const PATTERNS: u8 = 14;
pub const TRAILS: u8 = 14;
pub const POPS: u8 = 12;
pub const POSES: u8 = 12;

impl PlayerLook {
    /// With 0 for whatever this version has never heard of.
    pub fn known(self) -> Self {
        let within = |v: u8, n: u8| if v < n { v } else { 0 };
        Self {
            color: self.color,
            face: within(self.face, FACES),
            hat: within(self.hat, HATS),
            pattern: within(self.pattern, PATTERNS),
            trail: within(self.trail, TRAILS),
            pop: within(self.pop, POPS),
            pose: within(self.pose, POSES),
        }
    }

    /// Anything there is, but not everything at once: a crowd in which everybody wears everything
    /// is hard to read.
    pub fn random(rng: &mut impl Rng) -> Self {
        let mut some = |n: u8, chance: f32| {
            if rng.random::<f32>() < chance { rng.random_range(1..n) } else { 0 }
        };
        let (hat, pattern, trail) = (some(HATS, 0.9), some(PATTERNS, 0.6), some(TRAILS, 0.35));
        let (pop, pose) = (some(POPS, 0.7), some(POSES, 0.9));
        let (color, face) = (rng.random(), rng.random_range(0..FACES));
        Self { color, face, hat, pattern, trail, pop, pose }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{SeedableRng, rngs::StdRng};
    use std::collections::BTreeSet;

    #[test]
    fn unknown_things_are_left_out() {
        let odd = PlayerLook {
            color: 200,
            face: FACES,
            hat: HATS - 1,
            pattern: 255,
            trail: TRAILS,
            pop: 1,
            pose: 99,
        };
        let known = PlayerLook { color: 200, hat: HATS - 1, pop: 1, ..Default::default() };
        assert_eq!(odd.known(), known);
        assert_eq!(known.known(), known);
    }

    #[test]
    fn random_looks_use_the_whole_catalogue() {
        let mut rng = StdRng::seed_from_u64(1);
        let all: Vec<_> = (0..3000).map(|_| PlayerLook::random(&mut rng)).collect();
        assert!(all.iter().all(|l| l.known() == *l));
        let count = |get: fn(&PlayerLook) -> u8| all.iter().map(get).collect::<BTreeSet<_>>().len();
        assert_eq!(count(|l| l.face), FACES as usize);
        assert_eq!(count(|l| l.hat), HATS as usize);
        assert_eq!(count(|l| l.pattern), PATTERNS as usize);
        assert_eq!(count(|l| l.trail), TRAILS as usize);
        assert_eq!(count(|l| l.pop), POPS as usize);
        assert_eq!(count(|l| l.pose), POSES as usize);
    }
}
