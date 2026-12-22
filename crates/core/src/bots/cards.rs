use super::BotLevel;
use crate::cards::CardId;
use crate::math::ln;
use crate::stats::Stats;
use rand::{RngExt, rngs::StdRng};

/// Which of `offer` a bot takes. Beginners like all of them; experts know what is good for the
/// cards they have.
pub fn choose_card(
    level: BotLevel,
    owned: &[CardId],
    offer: &[CardId],
    rng: &mut StdRng,
) -> CardId {
    let insight = match level {
        BotLevel::Beginner | BotLevel::Easy => 0.0,
        BotLevel::Medium => 0.35,
        BotLevel::Hard => 0.7,
        BotLevel::Expert => 1.0,
    };
    let Some(&any) = offer.get(rng.random_range(0..offer.len().max(1))) else {
        return CardId(0); // never offered
    };
    if !rng.random_bool(insight) {
        return any;
    }
    let with = |card: CardId| {
        let hand: Vec<CardId> = owned.iter().copied().chain([card]).collect();
        worth(&Stats::from_cards(&hand))
    };
    offer.iter().copied().max_by(|&a, &b| with(a).total_cmp(&with(b))).unwrap_or(any)
}

/// How good these stats are in a fight, roughly, on a logarithmic scale.
fn worth(s: &Stats) -> f32 {
    // How much of what is fired arrives: fast, big, guided and focused bullets do.
    let speed = (s.bullet_speed / 31.0).sqrt().min(1.4);
    let focus = 1.0 / (1.0 + s.spread * 3.0);
    let help = 1.0
        + s.homing * 0.12
        + s.explosive_radius * s.explosive_damage * 0.25
        + (s.bullet_radius - 0.14) * 1.2
        + s.bounces.min(4) as f32 * 0.04
        + s.pierce.min(3) as f32 * 0.04;
    let volley = s.damage * (s.pellets as f32 + s.split as f32 * 0.3) * (1 + s.burst) as f32;
    let extra = 1.0 + s.poison * 0.7 + s.rage * 0.4 + s.lifesteal * 0.6;
    let shots = s.magazine as f32;
    let cycle = shots * s.fire_interval + s.reload_time;
    let dps = (volley * extra + s.burn * 0.6) * shots / cycle * speed * focus * help;

    let soak = s.max_hp / s.damage_taken + s.regen * 5.0 + s.reload_shield * 0.8;
    let lives = 1.0 + s.extra_lives as f32 * 0.8;
    // Small ones are hard to hit.
    let ehp = soak * lives / (0.5 + s.radius);

    let moving = ln(s.speed / 9.5) * 0.4 + s.air_jumps.min(3) as f32 * 0.08;
    let control = s.slow * 0.4 + s.stun * 0.5 + (s.knockback - 4.0) * 0.02;
    let pulse = ln(3.5 / s.pulse_cooldown.max(0.5)) * 0.12 + s.pulse_reflect * 0.05;
    let other = s.thorns * 0.4 + s.kill_heal * 0.15 + s.death_blast * 0.0005;
    ln(dps.max(1.0)) + ln(ehp.max(1.0)) + moving + control + pulse + other
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::CARDS;
    use rand::SeedableRng;

    #[test]
    fn answers_are_always_on_offer() {
        let mut rng = StdRng::seed_from_u64(1);
        for level in BotLevel::ALL {
            for hand in CARDS.windows(3) {
                let offer: Vec<CardId> = hand.iter().map(|c| c.id).collect();
                assert!(offer.contains(&choose_card(level, &offer, &offer, &mut rng)));
                assert!(worth(&Stats::from_cards(&offer)).is_finite());
            }
        }
    }
}
