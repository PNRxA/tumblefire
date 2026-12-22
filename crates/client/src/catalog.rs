//! What there is to know about cards: exact numbers, what kind they are, filters and sorting.
//! Free of Godot types; [`crate::ui`] shows it.

use crate::progress::Record;
use tumblefire_core::cards::{CARDS, CardDef, CardId, Rarity};
use tumblefire_core::stats::Stats;

/// Which part of the game something changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Body,
    Gun,
    Bullet,
    Pulse,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Self::Body, Self::Gun, Self::Bullet, Self::Pulse];
    pub fn name(self) -> &'static str {
        match self {
            Self::Body => "BODY",
            Self::Gun => "GUN",
            Self::Bullet => "BULLETS",
            Self::Pulse => "PULSE",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Unit {
    /// With this many decimals.
    Number(usize),
    /// Of a share.
    Percent,
    Times,
    Seconds,
    Metres,
    Speed,
    Degrees,
    PerSecond,
    YesNo,
}
use Unit::*;

/// One number about a player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fact {
    pub label: &'static str,
    pub kind: Kind,
    value: f32,
    unit: Unit,
    /// Whether one would like to have more of it, usually.
    more_is_better: bool,
}

impl Fact {
    pub fn text(&self) -> String {
        let v = self.value;
        let trim = |s: String| match s.contains('.') {
            true => s.trim_end_matches('0').trim_end_matches('.').to_string(),
            false => s,
        };
        match self.unit {
            Number(decimals) => trim(format!("{v:.decimals$}")),
            Percent => format!("{:.0}%", v * 100.0),
            Times => format!("x{}", trim(format!("{v:.2}"))),
            Seconds => format!("{} s", trim(format!("{v:.2}"))),
            Metres => format!("{} m", trim(format!("{v:.2}"))),
            Speed => format!("{} m/s", trim(format!("{v:.1}"))),
            Degrees => format!("{}\u{b0}", trim(format!("{:.1}", v.to_degrees()))),
            PerSecond => format!("{}/s", trim(format!("{v:.2}"))),
            YesNo => if v > 0.0 { "yes" } else { "no" }.into(),
        }
    }
    /// `Some(true)` if this is an improvement over `other`.
    pub fn better_than(&self, other: &Fact) -> Option<bool> {
        let change = self.value - other.value;
        (change.abs() > 1e-4).then_some((change > 0.0) == self.more_is_better)
    }
}

/// Everything that cards can change. Not using a field is an error, so that none is forgotten.
#[rustfmt::skip]
pub fn facts(s: &Stats) -> Vec<Fact> {
    let &Stats {
        max_hp, radius, density, speed, jump_speed, air_jumps, gravity_scale, glide, damage_taken,
        regen, thorns, extra_lives, slam_damage, reload_shield, rage, death_blast, kill_heal,
        kill_reload, kill_frenzy, wall_cling, sturdy, ram, stomp, moons, travel_heal,
        aloof, hazard_taken, travel_frenzy, aura, prickle, slippery,
        damage, fire_interval, magazine, reload_time, pellets, burst, spread, recoil, last_shot,
        rested_shot, momentum, mine, air_damage, still_damage, first_shot, back_shots, gamble, toll,
        bullet_speed, bullet_radius, bullet_gravity, bullet_drag, bullet_lifetime, bounces,
        bounce_damage, distance_damage, pierce, split, homing, boomerang, sticky_time,
        explosive_radius, explosive_damage, knockback, prop_force, crush, poison, burn, slow, stun,
        lifesteal, seeking, swell, well, swap, ghost, tether, prop_fuse, wobble,
        accelerate, lift, fumble, pickpocket, wreck, arc, mark, grudge, finisher, ally_heal,
        bullet_kind: _,
        pulse_radius, pulse_strength, pulse_cooldown, pulse_damage, pulse_reflect, pulse_pull,
        pulse_dash, pulse_crate, spare_pulse, molasses, decoy, pulse_heal, pulse_shield, pulse_tow,
        pulse_reload, pulse_chill,
    } = s;
    let n = |v: u8| v as f32;
    let yes = |v: bool| v as u8 as f32;
    use Kind::{Body, Bullet, Gun, Pulse};
    let (more, less) = (true, false);
    [
        ("Health", Body, max_hp, Number(0), more),
        ("Size", Body, radius * 2.0, Metres, less),
        ("Weight", Body, density, Times, more),
        ("Running speed", Body, speed, Speed, more),
        ("Jump speed", Body, jump_speed, Speed, more),
        ("Jumps in the air", Body, n(air_jumps), Number(0), more),
        ("Gravity", Body, gravity_scale, Percent, less),
        ("Glides", Body, yes(glide), YesNo, more),
        ("Damage taken", Body, damage_taken, Percent, less),
        ("Healing", Body, regen, PerSecond, more),
        ("Damage returned", Body, thorns, Percent, more),
        ("Extra lives", Body, n(extra_lives), Number(0), more),
        ("Slam damage", Body, slam_damage, Number(0), more),
        ("Shield on reload", Body, reload_shield, Number(0), more),
        ("Rage when hurt", Body, rage, Percent, more),
        ("Parting blast", Body, death_blast, Number(0), more),
        ("Healed per knock-out", Body, kill_heal, Percent, more),
        ("Knock-outs reload", Body, yes(kill_reload), YesNo, more),
        ("Frenzy per knock-out", Body, kill_frenzy, Seconds, more),
        ("Clings to walls", Body, yes(wall_cling), YesNo, more),
        ("Shoves ignored", Body, sturdy, Percent, more),
        ("Ramming damage", Body, ram, Number(0), more),
        ("Stomping damage", Body, stomp, Number(0), more),
        ("Moons", Body, n(moons), Number(0), more),
        ("Healed by travel", Body, travel_heal, Number(0), more),
        ("Frenzy from travel", Body, travel_frenzy, Seconds, more),
        ("Deaf to wind and magnets", Body, yes(aloof), YesNo, more),
        ("Damage from hazards", Body, hazard_taken, Percent, less),
        ("Healing aura", Body, aura, PerSecond, more),
        ("Damage by touch", Body, prickle, Number(0), more),
        ("Bullets slide off", Body, slippery, Percent, more),

        ("Damage", Gun, damage, Number(1), more),
        ("Time between shots", Gun, fire_interval, Seconds, less),
        ("Magazine", Gun, n(magazine), Number(0), more),
        ("Reload time", Gun, reload_time, Seconds, less),
        ("Bullets per shot", Gun, n(pellets), Number(0), more),
        ("Extra volleys", Gun, n(burst), Number(0), more),
        ("Spread", Gun, spread, Degrees, less),
        ("Recoil", Gun, recoil, Number(1), less),
        ("Last bullet", Gun, last_shot, Times, more),
        ("First shot after a rest", Gun, rested_shot, Percent, more),
        ("Damage from running", Gun, momentum, Percent, more),
        ("Mine on reload", Gun, mine, Number(0), more),
        ("Damage in the air", Gun, air_damage, Percent, more),
        ("Damage standing still", Gun, still_damage, Percent, more),
        ("First bullet", Gun, first_shot, Percent, more),
        ("Bullets backwards", Gun, n(back_shots), Number(0), more),
        ("Gamble on every shot", Gun, gamble, Percent, more),
        ("Health per shot", Gun, toll, Number(1), less),

        ("Bullet speed", Bullet, bullet_speed, Speed, more),
        ("Bullet size", Bullet, bullet_radius * 2.0, Metres, more),
        ("Bullet drop", Bullet, bullet_gravity, Percent, less),
        ("Bullet drag", Bullet, bullet_drag, Percent, less),
        ("Flight time", Bullet, bullet_lifetime, Seconds, more),
        ("Bounces", Bullet, n(bounces), Number(0), more),
        ("Damage per bounce", Bullet, bounce_damage, Percent, more),
        ("Damage per metre", Bullet, distance_damage, Percent, more),
        ("Bodies pierced", Bullet, n(pierce), Number(0), more),
        ("Splits into", Bullet, n(split), Number(0), more),
        ("Homing", Bullet, homing, Number(1), more),
        ("Comes back", Bullet, yes(boomerang), YesNo, more),
        ("Sticks for", Bullet, sticky_time, Seconds, more),
        ("Explosion", Bullet, explosive_radius, Metres, more),
        ("Explosion damage", Bullet, explosive_damage, Percent, more),
        ("Knockback", Bullet, knockback, Number(1), more),
        ("Shoves things", Bullet, prop_force, Times, more),
        ("Crushing damage", Bullet, crush, Times, more),
        ("Poison", Bullet, poison, Percent, more),
        ("Burning damage", Bullet, burn, Number(0), more),
        ("Slows by", Bullet, slow, Percent, more),
        ("Stuns for", Bullet, stun, Seconds, more),
        ("Life stolen", Bullet, lifesteal, Percent, more),
        ("Bounces at enemies", Bullet, yes(seeking), YesNo, more),
        ("Growth per metre", Bullet, swell, Percent, more),
        ("Gravity well", Bullet, well, Seconds, more),
        ("Swaps places", Bullet, yes(swap), YesNo, more),
        ("Through walls", Bullet, yes(ghost), YesNo, more),
        ("Tether", Bullet, tether, Speed, more),
        ("Things blow up", Bullet, prop_fuse, Number(0), more),
        ("Weaving", Bullet, wobble, Number(1), less),
        ("Speeds up", Bullet, accelerate, Percent, more),
        ("Throws people up", Bullet, lift, Speed, more),
        ("Ammo knocked away", Bullet, n(fumble), Number(0), more),
        ("Hits return ammo", Bullet, yes(pickpocket), YesNo, more),
        ("Damage to things", Bullet, wreck, Times, more),
        ("Jumps to others", Bullet, arc, Percent, more),
        ("Marks victims", Bullet, mark, Percent, more),
        ("Revenge damage", Bullet, grudge, Percent, more),
        ("Damage to the hurt", Bullet, finisher, Percent, more),
        ("Heals allies", Bullet, ally_heal, Number(0), more),

        ("Pulse reach", Pulse, pulse_radius, Metres, more),
        ("Pulse strength", Pulse, pulse_strength, Speed, more),
        ("Pulse recharge", Pulse, pulse_cooldown, Seconds, less),
        ("Pulse damage", Pulse, pulse_damage, Number(0), more),
        ("Deflected damage", Pulse, pulse_reflect, Percent, more),
        ("Pulls instead", Pulse, yes(pulse_pull), YesNo, more),
        ("Dash", Pulse, pulse_dash, Speed, more),
        ("Launches a crate", Pulse, yes(pulse_crate), YesNo, more),
        ("Spare pulse", Pulse, yes(spare_pulse), YesNo, more),
        ("Leaves molasses", Pulse, molasses, Seconds, more),
        ("Exploding decoy", Pulse, decoy, Number(0), more),
        ("Pulse heals", Pulse, pulse_heal, Number(0), more),
        ("Pulse shield", Pulse, pulse_shield, Number(0), more),
        ("Reels you in", Pulse, pulse_tow, Speed, more),
        ("Pulse reloads", Pulse, yes(pulse_reload), YesNo, more),
        ("Pulse slows by", Pulse, pulse_chill, Percent, more),
    ]
    .map(|(label, kind, value, unit, more_is_better)| Fact { label, kind, value, unit, more_is_better })
    .into()
}

/// What a card does to somebody who has nothing else.
#[derive(Clone, Copy, Debug)]
pub struct Change {
    pub before: Fact,
    pub one: Fact,
    pub max: Fact,
}

pub fn changes(card: &CardDef) -> Vec<Change> {
    let with = |n: u8| facts(&Stats::from_cards(&vec![card.id; n as usize]));
    let all = with(0).into_iter().zip(with(1)).zip(with(card.max_stacks));
    all.map(|((before, one), max)| Change { before, one, max })
        .filter(|c| [c.one, c.max].iter().any(|f| f.better_than(&c.before).is_some()))
        .collect()
}

pub fn kinds(card: &CardDef) -> Vec<Kind> {
    let changes = changes(card);
    let touches = |k: &Kind| changes.iter().any(|c| c.one.kind == *k);
    Kind::ALL.into_iter().filter(touches).collect()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Rarity,
    Name,
    Picked,
    Won,
}

impl Sort {
    pub const ALL: [Sort; 4] = [Self::Rarity, Self::Name, Self::Picked, Self::Won];
    pub fn name(self) -> &'static str {
        match self {
            Self::Rarity => "RARITY",
            Self::Name => "A TO Z",
            Self::Picked => "MOST PICKED",
            Self::Won => "MOST WON",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filter {
    pub text: String,
    pub rarity: Option<Rarity>,
    pub kind: Option<Kind>,
    pub sort: Sort,
}

/// Whether somebody has come across it.
pub fn known(record: &Record, id: CardId) -> bool {
    let c = record.card(id);
    c.seen + c.picked > 0
}

impl Filter {
    /// The cards to show. Those that `visible` does not know are at the end, and not found by
    /// anything that would give them away.
    pub fn apply(&self, record: &Record, visible: impl Fn(CardId) -> bool) -> Vec<CardId> {
        let words: Vec<String> =
            self.text.to_lowercase().split_whitespace().map(Into::into).collect();
        let matches = |c: &&CardDef| {
            if self.rarity.is_some_and(|r| r != c.rarity) {
                return false;
            }
            if words.is_empty() && self.kind.is_none() {
                return true;
            }
            if !visible(c.id) || self.kind.is_some_and(|k| !kinds(c).contains(&k)) {
                return false;
            }
            let lines: Vec<&str> = c.lines.iter().map(|l| l.0).collect();
            let text = format!("{} {} {}", c.name, c.description, lines.join(" ")).to_lowercase();
            words.iter().all(|w| text.contains(w))
        };
        let mut found: Vec<&CardDef> = CARDS.iter().filter(matches).collect();
        found.sort_by_key(|c| {
            let stat = record.card(c.id);
            let number = match self.sort {
                Sort::Rarity => c.rarity as u32,
                Sort::Name => 0,
                Sort::Picked => u32::MAX - stat.picked,
                Sort::Won => u32::MAX - stat.won,
            };
            (!visible(c.id), number, if visible(c.id) { c.name } else { "" })
        });
        found.iter().map(|c| c.id).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progress::CardStat;

    #[test]
    fn every_card_does_something_that_can_be_told() {
        for card in CARDS {
            let changes = changes(card);
            assert!(!changes.is_empty(), "{} changes nothing", card.name);
            assert!(changes.len() <= 14, "{} changes {}", card.name, changes.len());
            assert!(changes.iter().any(|c| c.max.better_than(&c.before) == Some(true)));
            for c in changes {
                assert!(!c.one.text().contains("NaN") && c.one.text().len() < 12);
            }
        }
        for kind in Kind::ALL {
            assert!(CARDS.iter().any(|c| kinds(c).contains(&kind)), "{kind:?}");
        }
    }

    #[test]
    fn numbers_come_from_the_real_thing() {
        let helping = CARDS.iter().find(|c| c.name == "Second Helping").unwrap();
        let changes = changes(helping);
        let health = changes.iter().find(|c| c.one.label == "Health").unwrap();
        assert_eq!((health.before.text(), health.one.text()), ("100".into(), "135".into()));
        let max = Stats::from_cards(&[helping.id; 2]).max_hp;
        assert_eq!(health.max.text(), format!("{max:.0}"));
        assert_eq!(health.one.better_than(&health.before), Some(true));
        let size = changes.iter().find(|c| c.one.label == "Size").unwrap();
        assert_eq!(size.one.better_than(&size.before), Some(false));
        assert_eq!(kinds(helping), [Kind::Body]);
    }

    #[test]
    fn filters_and_sorting() {
        let mut record = Record::default();
        let all = |f: &Filter, r: &Record| f.apply(r, |_| true);
        assert_eq!(all(&Filter::default(), &record).len(), CARDS.len());
        let rare = Filter { rarity: Some(Rarity::Rare), ..Default::default() };
        let found = all(&rare, &record);
        assert!(!found.is_empty() && found.len() < CARDS.len());
        // By words in any order, from the name or the text.
        let card = &CARDS[7];
        let backwards = card.name.to_uppercase().split(' ').rev().collect::<Vec<_>>().join("  ");
        let search = |text: &str| Filter { text: text.into(), ..Default::default() };
        assert!(all(&search(&backwards), &record).contains(&card.id));
        assert!(all(&search(card.lines[0].0), &record).contains(&card.id));
        assert!(all(&search("xyzzy"), &record).is_empty());

        let stat = CardStat { seen: 3, picked: 2, won: 1 };
        record.cards.insert(card.id.0, stat);
        let picked = Filter { sort: Sort::Picked, ..Default::default() };
        assert_eq!(all(&picked, &record)[0], card.id);
        let names = Filter { sort: Sort::Name, ..Default::default() };
        let names: Vec<_> = all(&names, &record);
        let names: Vec<_> =
            names.iter().map(|&c| tumblefire_core::cards::get(c).unwrap().name).collect();
        assert!(names.is_sorted());

        // Nothing leaks out about cards that have not been seen.
        let seen = |id| known(&record, id);
        assert_eq!(Filter::default().apply(&record, seen).len(), CARDS.len());
        assert_eq!(Filter::default().apply(&record, seen)[0], card.id);
        assert!(search(CARDS[9].name).apply(&record, seen).iter().all(|&c| c == card.id));
    }
}
