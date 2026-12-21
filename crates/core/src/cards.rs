//! The card catalogue. Static data compiled into both sides; only [`CardId`]s go over the wire.

use crate::protocol::BulletFlags;
use crate::stats::Stats;
use serde::{Deserialize, Serialize};

/// Stable id. Never renumber or reuse one without bumping the protocol version.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CardId(pub u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rarity {
    Common,
    Uncommon,
    Rare,
}

pub struct CardDef {
    pub id: CardId,
    pub name: &'static str,
    /// One line of flavour/behaviour.
    pub description: &'static str,
    /// Stat lines for the card face: text and whether it is an upside.
    pub lines: &'static [(&'static str, bool)],
    pub rarity: Rarity,
    /// Icon name; the client maps it to artwork.
    pub icon: &'static str,
    /// Accent colour, `0xRRGGBB`.
    pub color: u32,
    pub max_stacks: u8,
    pub apply: fn(&mut Stats),
}

pub fn get(id: CardId) -> Option<&'static CardDef> {
    CARDS.iter().find(|c| c.id == id)
}

// Placeholders that exercise each kind of modification; the real set replaces them.
pub static CARDS: &[CardDef] = &[
    CardDef {
        id: CardId(1),
        name: "Second Helping",
        description: "There is simply more of you now.",
        lines: &[("+40% health", true), ("+15% size", false)],
        rarity: Rarity::Common,
        icon: "heart",
        color: 0xff6b6b,
        max_stacks: 4,
        apply: |s| {
            s.max_hp *= 1.4;
            s.radius *= 1.15;
        },
    },
    CardDef {
        id: CardId(2),
        name: "Rubber Rounds",
        description: "Miss first, hit later.",
        lines: &[("+2 bullet bounces", true), ("-10% damage", false)],
        rarity: Rarity::Common,
        icon: "bounce",
        color: 0x7be36b,
        max_stacks: 4,
        apply: |s| {
            s.bounces += 2;
            s.damage *= 0.9;
            s.bullet_kind |= BulletFlags::BOUNCY;
        },
    },
    CardDef {
        id: CardId(3),
        name: "Gravel Mouth",
        description: "Why spit one when you can spit five?",
        lines: &[("+4 pellets", true), ("-65% damage", false), ("Wide spread", false)],
        rarity: Rarity::Uncommon,
        icon: "scatter",
        color: 0xffb03a,
        max_stacks: 2,
        apply: |s| {
            s.pellets += 4;
            s.damage *= 0.35;
            s.spread += 0.18;
            s.recoil *= 1.5;
        },
    },
    CardDef {
        id: CardId(4),
        name: "Moon Boots",
        description: "Gravity becomes more of a suggestion.",
        lines: &[("-40% gravity", true), ("+1 air jump", true)],
        rarity: Rarity::Rare,
        icon: "moon",
        color: 0x9d8cff,
        max_stacks: 2,
        apply: |s| {
            s.gravity_scale *= 0.6;
            s.air_jumps += 1;
        },
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique() {
        let mut ids: Vec<_> = CARDS.iter().map(|c| c.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), CARDS.len());
    }

    #[test]
    fn stacks_and_ignores_unknown() {
        let s = Stats::from_cards(&[CardId(2), CardId(2), CardId(9999)]);
        assert_eq!(s.bounces, 4);
        assert_eq!(s.max_hp, Stats::default().max_hp);
    }
}
