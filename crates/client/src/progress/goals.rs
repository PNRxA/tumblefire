//! What there is to wear, and what one has to do for it.

use super::Record;
use crate::arena::{faces, flair, hats};
use std::fmt;
use tumblefire_core::cards::CARDS;
use tumblefire_core::protocol::look::{FACES, HATS, PATTERNS, POPS, POSES, TRAILS};
use tumblefire_core::protocol::{Mode, PLAYER_COLORS, PlayerLook};

/// A part of a [`PlayerLook`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Slot {
    Color,
    Face,
    Hat,
    Pattern,
    Trail,
    Pop,
    Pose,
}

impl Slot {
    pub const ALL: [Slot; 7] =
        [Self::Color, Self::Hat, Self::Face, Self::Pattern, Self::Trail, Self::Pop, Self::Pose];

    pub const fn title(self) -> &'static str {
        match self {
            Self::Color => "COLOUR",
            Self::Face => "FACE",
            Self::Hat => "HAT",
            Self::Pattern => "PATTERN",
            Self::Trail => "TRAIL",
            Self::Pop => "KNOCK-OUT",
            Self::Pose => "VICTORY",
        }
    }
    fn key(self) -> &'static str {
        match self {
            Self::Color => "color",
            Self::Face => "face",
            Self::Hat => "hat",
            Self::Pattern => "pattern",
            Self::Trail => "trail",
            Self::Pop => "pop",
            Self::Pose => "pose",
        }
    }
    pub fn count(self) -> u8 {
        match self {
            Self::Color => PLAYER_COLORS.len() as u8,
            Self::Face => FACES,
            Self::Hat => HATS,
            Self::Pattern => PATTERNS,
            Self::Trail => TRAILS,
            Self::Pop => POPS,
            Self::Pose => POSES,
        }
    }
    pub fn get(self, look: PlayerLook) -> u8 {
        match self {
            Self::Color => look.color % self.count(),
            Self::Face => look.known().face,
            Self::Hat => look.known().hat,
            Self::Pattern => look.known().pattern,
            Self::Trail => look.known().trail,
            Self::Pop => look.known().pop,
            Self::Pose => look.known().pose,
        }
    }
    pub fn set(self, look: &mut PlayerLook, n: u8) {
        *match self {
            Self::Color => &mut look.color,
            Self::Face => &mut look.face,
            Self::Hat => &mut look.hat,
            Self::Pattern => &mut look.pattern,
            Self::Trail => &mut look.trail,
            Self::Pop => &mut look.pop,
            Self::Pose => &mut look.pose,
        } = n;
    }
    /// How many of them everybody has from the start: the first ones. Never fewer than there used
    /// to be, or people would lose what they wear.
    fn free(self) -> u8 {
        match self {
            Self::Color => self.count(),
            Self::Face => 7,
            Self::Hat => 11,
            Self::Pattern => 4,
            Self::Trail | Self::Pop => 3,
            Self::Pose => 2,
        }
    }
}

/// Something to wear.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Item(pub Slot, pub u8);

impl Item {
    pub fn parse(text: &str) -> Option<Self> {
        let digits = text.find(|c: char| c.is_ascii_digit())?;
        let slot = Slot::ALL.into_iter().find(|s| s.key() == &text[..digits])?;
        let n = text[digits..].parse().ok()?;
        (n < slot.count()).then_some(Self(slot, n))
    }
    pub fn free(self) -> bool {
        self.1 < self.0.free()
    }
    pub fn name(self) -> &'static str {
        const COLORS: [&str; PLAYER_COLORS.len()] =
            ["Ember", "Sky", "Lemon", "Lime", "Violet", "Candy", "Mint", "Cream"];
        let names: &[&str] = match self.0 {
            Slot::Color => &COLORS,
            Slot::Face => &faces::NAMES,
            Slot::Hat => &hats::NAMES,
            Slot::Pattern => &flair::PATTERN_NAMES,
            Slot::Trail => &flair::TRAIL_NAMES,
            Slot::Pop => &flair::POP_NAMES,
            Slot::Pose => &flair::POSE_NAMES,
        };
        names[self.1 as usize]
    }
    /// What it takes; `None` if it is free.
    pub fn goal(self) -> Option<&'static Goal> {
        GOALS.iter().find(|g| g.gives.contains(&self))
    }
}

impl fmt::Display for Item {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}{}", self.0.key(), self.1)
    }
}

#[derive(Debug)]
pub struct Goal {
    pub title: &'static str,
    /// What to do, as an order.
    pub text: &'static str,
    /// How far along somebody is, and how far they have to get.
    pub progress: fn(&Record) -> (u32, u32),
    pub gives: &'static [Item],
}

impl Goal {
    pub fn done(&self, r: &Record) -> bool {
        let (now, need) = (self.progress)(r);
        now >= need
    }
    /// 0..=1
    pub fn share(&self, r: &Record) -> f32 {
        let (now, need) = (self.progress)(r);
        (now as f32 / need.max(1) as f32).min(1.0)
    }
}

const fn face(n: u8) -> Item {
    Item(Slot::Face, n)
}
const fn hat(n: u8) -> Item {
    Item(Slot::Hat, n)
}
const fn pattern(n: u8) -> Item {
    Item(Slot::Pattern, n)
}
const fn trail(n: u8) -> Item {
    Item(Slot::Trail, n)
}
const fn pop(n: u8) -> Item {
    Item(Slot::Pop, n)
}
const fn pose(n: u8) -> Item {
    Item(Slot::Pose, n)
}

/// Maps of the game itself: those that people made do not count.
fn maps() -> Vec<String> {
    tumblefire_core::maps::all().iter().map(|m| tumblefire_core::maps::slug(&m.name)).collect()
}
fn maps_won(r: &Record) -> u32 {
    maps().iter().filter(|m| r.maps.get(*m).is_some_and(|t| t.won > 0)).count() as u32
}
fn cards_picked(r: &Record) -> u32 {
    CARDS.iter().filter(|c| r.card(c.id).picked > 0).count() as u32
}
fn cards_seen(r: &Record) -> u32 {
    CARDS.iter().filter(|c| r.card(c.id).seen > 0).count() as u32
}
fn modes(r: &Record, won: bool) -> u32 {
    let hit = |m: &&Mode| {
        let t = r.modes.get(&super::mode_key(**m)).copied().unwrap_or_default();
        if won { t.won > 0 } else { t.played > 0 }
    };
    Mode::ALL.iter().filter(hit).count() as u32
}

/// From things that happen by themselves to those that take a while.
pub const GOALS: &[Goal] = &[
    Goal {
        title: "Graduate",
        text: "Finish How to Play",
        progress: |r| (r.feat("tutorial"), 1),
        gives: &[hat(24), face(8)],
    },
    Goal {
        title: "Warmed up",
        text: "Finish a match",
        progress: |r| (r.ranked.matches, 1),
        gives: &[pose(4), face(11)],
    },
    Goal {
        title: "Last one bouncing",
        text: "Win a round",
        progress: |r| (r.ranked.round_wins, 1),
        gives: &[hat(20), trail(4)],
    },
    Goal {
        title: "Winner",
        text: "Win a match",
        progress: |r| (r.ranked.wins, 1),
        gives: &[hat(31), pop(3)],
    },
    Goal {
        title: "High noon",
        text: "Win 10 rounds",
        progress: |r| (r.ranked.round_wins, 10),
        gives: &[hat(11), pattern(4)],
    },
    Goal {
        title: "Window shopping",
        text: "Pick 10 different cards",
        progress: |r| (cards_picked(r), 10),
        gives: &[pattern(5)],
    },
    Goal {
        title: "Good company",
        text: "Finish a match with two or more on the couch",
        progress: |r| (r.feat("couch"), 1),
        gives: &[hat(27), pose(5)],
    },
    Goal {
        title: "Out in the world",
        text: "Finish an online match",
        progress: |r| (r.feat("online"), 1),
        gives: &[pose(8), face(14)],
    },
    Goal {
        title: "Hat trick",
        text: "Knock out 3 in one round",
        progress: |r| (r.feat("triple"), 1),
        gives: &[hat(29), trail(12)],
    },
    Goal {
        title: "That was close",
        text: "Win a round with 5 health or less",
        progress: |r| (r.feat("close"), 1),
        gives: &[face(20), pop(4)],
    },
    Goal {
        title: "Untouched",
        text: "Win a round without taking damage",
        progress: |r| (r.feat("flawless"), 1),
        gives: &[face(23), pattern(8)],
    },
    Goal {
        title: "No time to lose",
        text: "Win a round in under 8 seconds",
        progress: |r| (r.feat("fast"), 1),
        gives: &[hat(17), trail(11)],
    },
    Goal {
        title: "Pacifist",
        text: "Win a round without firing a shot",
        progress: |r| (r.feat("pacifist"), 1),
        gives: &[pop(6)],
    },
    Goal {
        title: "Comeback",
        text: "Win a match after a rival was at match point",
        progress: |r| (r.feat("comeback"), 1),
        gives: &[pop(7), pose(9)],
    },
    Goal {
        title: "Better together",
        text: "Win a match with a team",
        progress: |r| (r.feat("teams"), 1),
        gives: &[face(13), pattern(6), trail(5)],
    },
    Goal {
        title: "Sharpshooter",
        text: "Hit with half of 30 or more shots in a match",
        progress: |r| (r.feat("sharp"), 1),
        gives: &[pattern(7)],
    },
    Goal {
        title: "Climber",
        text: "Do 100 wall jumps",
        progress: |r| (r.feat("wall_jumps"), 100),
        gives: &[hat(28), face(10)],
    },
    Goal {
        title: "Personal space",
        text: "Use your pulse 150 times",
        progress: |r| (r.feat("pulses"), 150),
        gives: &[pop(5), trail(7)],
    },
    Goal {
        title: "Oops",
        text: "Knock yourself out 10 times",
        progress: |r| (r.ranked.blunders, 10),
        gives: &[hat(23), face(18)],
    },
    Goal {
        title: "It rains on everyone",
        text: "Get knocked out 25 times",
        progress: |r| (r.ranked.deaths, 25),
        gives: &[hat(30), pop(10)],
    },
    Goal {
        title: "Full hand",
        text: "Hold 6 cards at once",
        progress: |r| (r.best.cards, 6),
        gives: &[hat(22), face(16)],
    },
    Goal {
        title: "Short stack",
        text: "Pick 25 different cards",
        progress: |r| (cards_picked(r), 25),
        gives: &[hat(19), pattern(9)],
    },
    Goal {
        title: "Buccaneer",
        text: "Knock out 50",
        progress: |r| (r.ranked.kills, 50),
        gives: &[hat(13), face(15)],
    },
    Goal {
        title: "On a roll",
        text: "Win 3 matches in a row",
        progress: |r| (r.best.streak, 3),
        gives: &[face(7)],
    },
    Goal {
        title: "Tourist",
        text: "Win a round on 5 different maps",
        progress: |r| (maps_won(r), 5),
        gives: &[hat(35)],
    },
    Goal {
        title: "About town",
        text: "Win 5 matches",
        progress: |r| (r.ranked.wins, 5),
        gives: &[hat(16), face(9)],
    },
    Goal {
        title: "Something for everyone",
        text: "Finish a match in every mode",
        progress: |r| (modes(r, false), Mode::ALL.len() as u32),
        gives: &[hat(32), pose(6)],
    },
    Goal {
        title: "Demolition",
        text: "Deal 10 000 damage",
        progress: |r| (r.ranked.damage.min(u32::MAX as u64) as u32, 10_000),
        gives: &[hat(25), pattern(10)],
    },
    Goal {
        title: "Bath time",
        text: "Fight for an hour",
        progress: |r| ((r.ranked.seconds / 60.0) as u32, 60),
        gives: &[hat(21), face(17)],
    },
    Goal {
        title: "Kitchen's closed",
        text: "Win a match against an expert bot",
        progress: |r| (r.feat("expert"), 1),
        gives: &[hat(14), pose(3)],
    },
    Goal {
        title: "Feeding frenzy",
        text: "Knock out 5 in one round",
        progress: |r| (r.best.kills, 5),
        gives: &[face(22)],
    },
    Goal {
        title: "Spellbound",
        text: "Win 50 rounds",
        progress: |r| (r.ranked.round_wins, 50),
        gives: &[hat(12), trail(3)],
    },
    Goal {
        title: "House of cards",
        text: "Hold 10 cards at once",
        progress: |r| (r.best.cards, 10),
        gives: &[hat(18), pattern(11)],
    },
    Goal {
        title: "Stargazer",
        text: "Be offered three quarters of all cards",
        progress: |r| (cards_seen(r), (CARDS.len() * 3 / 4) as u32),
        gives: &[face(12), trail(8)],
    },
    Goal {
        title: "Unstoppable",
        text: "Win 5 matches in a row",
        progress: |r| (r.best.streak, 5),
        gives: &[pose(7)],
    },
    Goal {
        title: "Stuffing everywhere",
        text: "Get knocked out 100 times",
        progress: |r| (r.ranked.deaths, 100),
        gives: &[face(21), trail(13)],
    },
    Goal {
        title: "Raider",
        text: "Win 25 matches",
        progress: |r| (r.ranked.wins, 25),
        gives: &[hat(15), pop(8)],
    },
    Goal {
        title: "World tour",
        text: "Win a round on every map",
        progress: |r| (maps_won(r), maps().len() as u32),
        gives: &[hat(26), trail(9)],
    },
    Goal {
        title: "Wild card",
        text: "Pick 60 different cards",
        progress: |r| (cards_picked(r), 60),
        gives: &[hat(34)],
    },
    Goal {
        title: "Glass cannon",
        text: "Knock out 250",
        progress: |r| (r.ranked.kills, 250),
        gives: &[pop(9)],
    },
    Goal {
        title: "Machine",
        text: "Fight for 10 hours",
        progress: |r| ((r.ranked.seconds / 3600.0) as u32, 10),
        gives: &[face(19), pattern(13)],
    },
    Goal {
        title: "Scorched earth",
        text: "Deal 100 000 damage",
        progress: |r| (r.ranked.damage.min(u32::MAX as u64) as u32, 100_000),
        gives: &[trail(6)],
    },
    Goal {
        title: "Among the stars",
        text: "Win 200 rounds",
        progress: |r| (r.ranked.round_wins, 200),
        gives: &[pose(11), pattern(12)],
    },
    Goal {
        title: "Encore!",
        text: "Knock out 1 000",
        progress: |r| (r.ranked.kills, 1000),
        gives: &[pose(10), pop(11)],
    },
    Goal {
        title: "Centenary",
        text: "Win 100 matches",
        progress: |r| (r.ranked.wins, 100),
        gives: &[hat(33), trail(10), pose(2)],
    },
];

impl Record {
    pub fn has(&self, item: Item) -> bool {
        item.free() || self.unlocked.contains(&item)
    }
    /// Hands out whatever has been earned since the last time.
    pub fn collect(&mut self) -> Vec<&'static Goal> {
        let mut news = vec![];
        for goal in GOALS {
            if goal.gives.iter().all(|i| self.unlocked.contains(i)) || !goal.done(self) {
                continue;
            }
            for &item in goal.gives {
                if self.unlocked.insert(item) {
                    self.fresh.insert(item);
                }
            }
            news.push(goal);
        }
        news
    }
    /// What is left to do, the nearest first.
    pub fn next_goals(&self) -> Vec<&'static Goal> {
        let left = |g: &&Goal| !g.gives.iter().all(|i| self.unlocked.contains(i));
        let mut goals: Vec<_> = GOALS.iter().filter(left).collect();
        // Those about to be reached, but otherwise in the order above.
        goals.sort_by_key(|g| std::cmp::Reverse((g.share(self) * 20.0) as u32));
        goals
    }
    /// ... without what it does not have yet.
    pub fn dress(&self, look: PlayerLook) -> PlayerLook {
        let mut out = look;
        for slot in Slot::ALL {
            if !self.has(Item(slot, slot.get(look))) {
                slot.set(&mut out, 0);
            }
        }
        out
    }
    /// Something they have. `random` is asked for numbers in 0..1.
    pub fn shuffled(&self, mut random: impl FnMut() -> f32) -> PlayerLook {
        let mut look = PlayerLook::default();
        for slot in Slot::ALL {
            let mine: Vec<u8> = (0..slot.count()).filter(|&n| self.has(Item(slot, n))).collect();
            slot.set(&mut look, mine[(random() * mine.len() as f32) as usize % mine.len()]);
        }
        look
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn everything_can_be_had_in_exactly_one_way() {
        let mut from: BTreeMap<Item, u32> = BTreeMap::new();
        for goal in GOALS {
            assert!(!goal.gives.is_empty(), "{}", goal.title);
            for &item in goal.gives {
                *from.entry(item).or_default() += 1;
            }
        }
        for slot in Slot::ALL {
            for n in 0..slot.count() {
                let (item, times) = (Item(slot, n), from.remove(&Item(slot, n)).unwrap_or(0));
                assert_eq!(times, !item.free() as u32, "{item} ({})", item.name());
                assert_eq!(Item::parse(&item.to_string()), Some(item));
            }
        }
        assert!(from.is_empty(), "{from:?}");
        assert_eq!(Item::parse("hat250"), None);
        assert_eq!(Item::parse("shoe1"), None);
        assert_eq!(Item::parse("hat"), None);
    }

    #[test]
    fn nothing_is_done_at_first_and_everything_can_be() {
        let mut r = Record::default();
        assert!(r.collect().is_empty());
        assert_eq!(r.next_goals().len(), GOALS.len());
        for goal in GOALS {
            let (now, need) = (goal.progress)(&r);
            assert!(now == 0 && need > 0, "{}", goal.title);
        }
        r.ranked = super::super::Totals {
            matches: 1000,
            wins: 1000,
            rounds: 9000,
            round_wins: 9000,
            kills: 9000,
            deaths: 9000,
            blunders: 9000,
            damage: 1_000_000,
            shots: 1,
            hits: 1,
            seconds: 1e6,
        };
        r.best = super::super::Records { streak: 9, cards: 20, fastest: 1.0, kills: 7, damage: 1 };
        for c in CARDS {
            r.cards.insert(c.id.0, super::super::CardStat { seen: 1, picked: 1, won: 1 });
        }
        for m in maps() {
            r.maps.insert(m, super::super::Tally { played: 1, won: 1 });
        }
        for m in Mode::ALL {
            r.modes.insert(super::super::mode_key(m), super::super::Tally { played: 1, won: 0 });
        }
        let feats = "tutorial couch online triple close flawless fast pacifist comeback teams sharp \
                     expert";
        r.feats = feats.split(' ').map(|f| (f.to_string(), 1)).collect();
        r.feats.extend([("wall_jumps".into(), 100), ("pulses".into(), 150)]);
        assert_eq!(r.collect().len(), GOALS.len());
        assert!(r.next_goals().is_empty() && r.collect().is_empty());
        for slot in Slot::ALL {
            assert!((0..slot.count()).all(|n| r.has(Item(slot, n))));
        }
    }

    #[test]
    fn unlocking_in_steps() {
        let mut r = Record::default();
        r.ranked.round_wins = 9;
        let titles: Vec<_> = r.collect().iter().map(|g| g.title).collect();
        assert_eq!(titles, ["Last one bouncing"]);
        assert!(r.has(hat(20)) && !r.has(hat(11)) && r.fresh.contains(&hat(20)));
        assert_eq!(r.next_goals()[0].title, "High noon", "the nearest one");
        r.ranked.round_wins = 10;
        assert_eq!(r.collect().len(), 1);
        assert!(r.has(hat(11)));
        // One cannot wear what one does not have.
        let look = PlayerLook { color: 3, hat: 33, face: 2, trail: 4, ..Default::default() };
        let dressed = PlayerLook { hat: 0, ..look };
        assert_eq!(r.dress(look), dressed);
        let mut n = 0.0;
        for _ in 0..200 {
            let look = r.shuffled(|| {
                n += 0.377;
                n % 1.0
            });
            assert_eq!(r.dress(look), look);
        }
    }
}
