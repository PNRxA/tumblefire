//! How mutators change blobs.

use crate::cards::CardId;
use crate::protocol::Mutators;
use crate::stats::Stats;

impl Stats {
    /// What a player has with these cards under these rules ([`crate::protocol::RoundSetup`]).
    /// Clients that predict their own blob need exactly this, or it would move differently.
    pub fn for_player(owned: &[CardId], mutators: Mutators) -> Self {
        let mut s = Self::from_cards(owned);
        if mutators.contains(Mutators::LOW_GRAVITY) {
            s.gravity_scale *= 0.5;
            s.bullet_gravity *= 0.5;
        }
        if mutators.contains(Mutators::GIANTS) {
            // Twice the area, but only a little heavier: big targets, not wrecking balls.
            s.radius *= 1.5;
            s.density *= 0.55;
            s.bullet_radius *= 1.35;
        }
        if mutators.contains(Mutators::BIG_SHOVES) {
            s.knockback *= 2.0;
            s.recoil *= 1.6;
            s.pulse_strength *= 1.5;
        }
        s.sanitize();
        if mutators.contains(Mutators::ONE_HIT) {
            // Less than cards may ever leave somebody with.
            s.max_hp = 1.0;
            s.extra_lives = 0;
            s.reload_shield = 0.0;
            s.pulse_shield = 0.0;
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::CARDS;

    #[test]
    fn mutators_stay_within_limits() {
        let everything: Vec<CardId> = CARDS.iter().flat_map(|c| [c.id; 3]).collect();
        for cards in [&[][..], &everything] {
            assert_eq!(Stats::for_player(cards, Mutators::empty()), Stats::from_cards(cards));
            let s = Stats::for_player(cards, Mutators::all());
            assert!(s.radius <= 1.0 && s.density >= 0.4 && s.gravity_scale >= 0.3);
            assert_eq!(s.max_hp, 1.0);
            // Any hit is the last.
            assert_eq!((s.extra_lives, s.reload_shield, s.pulse_shield), (0, 0.0, 0.0));
        }
    }
}
