//! What cards a player gets to choose from.

use crate::cards::{CARDS, CardDef, CardId, Rarity};
use rand::{RngExt, rngs::StdRng};

/// Cards per offer, as long as enough different ones are left.
pub const OFFER_SIZE: usize = 3;

fn weight(rarity: Rarity) -> u32 {
    match rarity {
        Rarity::Common => 60,
        Rarity::Uncommon => 30,
        Rarity::Rare => 10,
    }
}

/// Draws up to [`OFFER_SIZE`] different cards that somebody holding `owned` may still take, except
/// for those that are `banned`. Empty only when they own every card as often as allowed.
pub fn draw(rng: &mut StdRng, owned: &[CardId], banned: &[CardId]) -> Vec<CardId> {
    draw_from(CARDS, rng, owned, banned)
}

fn draw_from(
    cards: &[CardDef],
    rng: &mut StdRng,
    owned: &[CardId],
    banned: &[CardId],
) -> Vec<CardId> {
    let copies = |id: CardId| owned.iter().filter(|&&o| o == id).count();
    let open = |c: &&CardDef| copies(c.id) < c.max_stacks as usize && !banned.contains(&c.id);
    let mut left: Vec<&CardDef> = cards.iter().filter(open).collect();
    let mut offer = vec![];
    while offer.len() < OFFER_SIZE && !left.is_empty() {
        // Rarity first, then a card of that rarity, so that the odds do not depend on how many
        // cards of each rarity exist.
        let rarities: Vec<Rarity> = [Rarity::Common, Rarity::Uncommon, Rarity::Rare]
            .into_iter()
            .filter(|&r| left.iter().any(|c| c.rarity == r))
            .collect();
        let mut roll = rng.random_range(0..rarities.iter().map(|&r| weight(r)).sum::<u32>());
        let rarity = rarities
            .into_iter()
            .find(|&r| {
                let hit = roll < weight(r);
                roll = roll.saturating_sub(weight(r));
                hit
            })
            .expect("the roll is below the sum of the weights");
        let pool: Vec<usize> = (0..left.len()).filter(|&i| left[i].rarity == rarity).collect();
        offer.push(left.swap_remove(pool[rng.random_range(0..pool.len())]).id);
    }
    offer
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;

    fn catalogue() -> Vec<CardDef> {
        (0..12)
            .map(|i| CardDef {
                id: CardId(i),
                name: "",
                description: "",
                lines: &[],
                rarity: [Rarity::Common, Rarity::Uncommon, Rarity::Rare][i as usize / 4],
                icon: "",
                color: 0,
                max_stacks: 2,
                apply: |_| {},
            })
            .collect()
    }

    #[test]
    fn offers_are_distinct_and_weighted() {
        let (cards, mut rng) = (catalogue(), StdRng::seed_from_u64(1));
        let mut seen = [0; 3];
        for _ in 0..4000 {
            let offer = draw_from(&cards, &mut rng, &[], &[]);
            assert_eq!(offer.len(), OFFER_SIZE);
            assert!(offer[0] != offer[1] && offer[1] != offer[2] && offer[0] != offer[2]);
            for card in offer {
                seen[card.0 as usize / 4] += 1;
            }
        }
        let share = seen.map(|n| n as f32 / 12_000.0);
        assert!((share[0] - 0.6).abs() < 0.03, "{share:?}");
        assert!((share[1] - 0.3).abs() < 0.03, "{share:?}");
        assert!((share[2] - 0.1).abs() < 0.03, "{share:?}");
    }

    #[test]
    fn banned_cards_never_come_up() {
        let (cards, mut rng) = (catalogue(), StdRng::seed_from_u64(3));
        let banned: Vec<CardId> = (0..9).map(CardId).collect();
        let mut offer = draw_from(&cards, &mut rng, &[], &banned);
        offer.sort();
        assert_eq!(offer, [CardId(9), CardId(10), CardId(11)]);
    }

    #[test]
    fn full_stacks_are_not_offered() {
        let (cards, mut rng) = (catalogue(), StdRng::seed_from_u64(2));
        // Everything maxed out except card 7 (one copy left) and card 11 (untouched).
        let mut owned: Vec<CardId> = (0..11).flat_map(|i| [CardId(i); 2]).collect();
        owned.retain(|c| c.0 != 7);
        owned.push(CardId(7));
        for _ in 0..50 {
            let mut offer = draw_from(&cards, &mut rng, &owned, &[]);
            offer.sort();
            assert_eq!(offer, [CardId(7), CardId(11)]);
        }
        owned.extend([CardId(7), CardId(11), CardId(11)]);
        assert!(draw_from(&cards, &mut rng, &owned, &[]).is_empty());
    }
}
