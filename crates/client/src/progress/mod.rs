//! What people have done so far: statistics, records and what those unlock. Everything here is
//! local and on one's honour: servers neither know nor check it. Free of Godot types.
//!
//! * [`Book`] - all of it, one [`Record`] for each seat on the couch, and its file format.
//! * [`recorder`] - turns the events of a game into numbers in the book.
//! * [`goals`] - what there is to unlock, and how.
//! * [`fixture`] - a well-filled book, for looking at the pages about it.

pub mod fixture;
pub mod goals;
pub mod recorder;

use crate::couch::SEATS;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use tumblefire_core::cards::CardId;

/// Of the file. Newer ones are read as far as possible, but kept.
pub const VERSION: u32 = 1;
const RECENT: usize = 20;
const HEAD: &str = "[tumblefire-profile]";
const END: &str = "[end]";

/// Sums over many matches.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Totals {
    pub matches: u32,
    pub wins: u32,
    pub rounds: u32,
    pub round_wins: u32,
    pub kills: u32,
    pub deaths: u32,
    /// Those of them that were nobody else's doing.
    pub blunders: u32,
    pub damage: u64,
    pub shots: u32,
    pub hits: u32,
    /// Spent fighting.
    pub seconds: f64,
}

impl Totals {
    pub fn add(&mut self, o: &Totals) {
        self.matches += o.matches;
        self.wins += o.wins;
        self.rounds += o.rounds;
        self.round_wins += o.round_wins;
        self.kills += o.kills;
        self.deaths += o.deaths;
        self.blunders += o.blunders;
        self.damage += o.damage;
        self.shots += o.shots;
        self.hits += o.hits;
        self.seconds += o.seconds;
    }
    /// 0..=1. Bullets that go through several people hit more often than they are fired.
    pub fn accuracy(&self) -> f32 {
        (self.hits as f32 / self.shots.max(1) as f32).min(1.0)
    }
    fn to_text(self) -> String {
        format!(
            "{} {} {} {} {} {} {} {} {} {} {:.1}",
            self.matches,
            self.wins,
            self.rounds,
            self.round_wins,
            self.kills,
            self.deaths,
            self.blunders,
            self.damage,
            self.shots,
            self.hits,
            self.seconds
        )
    }
    fn parse(text: &str) -> Option<Self> {
        let n: Vec<f64> = text.split(' ').map(|v| v.parse().ok()).collect::<Option<_>>()?;
        if n.len() < 11 || n.iter().any(|v| !v.is_finite() || *v < 0.0) {
            return None;
        }
        let i = |k: usize| n[k] as u32;
        Some(Self {
            matches: i(0),
            wins: i(1),
            rounds: i(2),
            round_wins: i(3),
            kills: i(4),
            deaths: i(5),
            blunders: i(6),
            damage: n[7] as u64,
            shots: i(8),
            hits: i(9),
            seconds: n[10],
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CardStat {
    /// Times it was offered.
    pub seen: u32,
    pub picked: u32,
    /// Rounds won while holding it.
    pub won: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub played: u32,
    pub won: u32,
}

/// A finished match.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Match {
    /// Seconds since 1970.
    pub when: u64,
    pub mode: String,
    /// See [`tumblefire_core::maps::slug`]; the one of the last round.
    pub map: String,
    /// 1 = won.
    pub place: u8,
    pub players: u8,
    pub kills: u16,
    /// Did not count; see [`recorder`].
    pub easy: bool,
    pub cards: Vec<CardId>,
}

/// Personal bests; 0 = none yet.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Records {
    /// Matches won in a row.
    pub streak: u32,
    /// Cards in one match.
    pub cards: u32,
    /// Seconds it took to win a round.
    pub fastest: f32,
    /// Knock-outs in one round.
    pub kills: u32,
    /// In one match.
    pub damage: u32,
}

/// One person's career.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Record {
    /// Matches that count.
    pub ranked: Totals,
    /// Those that do not, being too easy to win: against nobody but beginner bots, for less than
    /// three points, with one hit being enough, or on maps from the workshop.
    pub easy: Totals,
    /// Matches won in a row, up to now.
    pub streak: u32,
    pub best: Records,
    pub cards: BTreeMap<u16, CardStat>,
    /// By slug. Rounds.
    pub maps: BTreeMap<String, Tally>,
    /// By [`mode_key`]. Matches.
    pub modes: BTreeMap<String, Tally>,
    /// How often certain things have happened; see [`goals`].
    pub feats: BTreeMap<String, u32>,
    /// Newest first.
    pub recent: Vec<Match>,
    pub unlocked: BTreeSet<goals::Item>,
    /// Unlocked, but not looked at yet.
    pub fresh: BTreeSet<goals::Item>,
}

/// How a mode is called in the file.
pub fn mode_key(mode: tumblefire_core::protocol::Mode) -> String {
    format!("{mode:?}")
}

impl Record {
    pub fn feat(&self, name: &str) -> u32 {
        self.feats.get(name).copied().unwrap_or(0)
    }
    pub fn card(&self, id: CardId) -> CardStat {
        self.cards.get(&id.0).copied().unwrap_or_default()
    }
    /// Picked most often; then won with.
    pub fn favourite(&self) -> Option<(CardId, CardStat)> {
        let known = |id: &&u16| tumblefire_core::cards::get(CardId(**id)).is_some();
        let ids = self.cards.keys().filter(known);
        let best = ids.max_by_key(|id| (self.cards[id].picked, self.cards[id].won))?;
        Some((CardId(*best), self.cards[best])).filter(|b| b.1.picked > 0)
    }
    /// Starts over. What has been unlocked stays: it was earned.
    pub fn reset(&mut self) {
        let (unlocked, fresh) =
            (std::mem::take(&mut self.unlocked), std::mem::take(&mut self.fresh));
        *self = Self { unlocked, fresh, ..Self::default() };
    }

    fn to_text(&self, out: &mut String) {
        let mut line = |key: &str, value: String| *out += &format!("{key}={value}\n");
        line("ranked", self.ranked.to_text());
        line("easy", self.easy.to_text());
        line("streak", self.streak.to_string());
        let b = self.best;
        line("best", format!("{} {} {:.2} {} {}", b.streak, b.cards, b.fastest, b.kills, b.damage));
        for (id, c) in &self.cards {
            line(&format!("card.{id}"), format!("{} {} {}", c.seen, c.picked, c.won));
        }
        for (what, all) in [("map", &self.maps), ("mode", &self.modes)] {
            for (name, t) in all {
                line(&format!("{what}.{name}"), format!("{} {}", t.played, t.won));
            }
        }
        for (name, n) in &self.feats {
            line(&format!("feat.{name}"), n.to_string());
        }
        for m in &self.recent {
            let cards: Vec<_> = m.cards.iter().map(|c| c.0.to_string()).collect();
            let (easy, cards) = (m.easy as u8, cards.join(","));
            let numbers = format!("{} {} {} {} {easy}", m.when, m.place, m.players, m.kills);
            line("match", format!("{numbers} {} {} {cards}", m.mode, m.map));
        }
        for item in &self.unlocked {
            let fresh = if self.fresh.contains(item) { " new" } else { "" };
            line("item", format!("{item}{fresh}"));
        }
    }

    /// `None` if it makes no sense.
    fn read(&mut self, key: &str, value: &str) -> Option<()> {
        let numbers =
            || value.split(' ').map(|v| v.parse::<u32>().ok()).collect::<Option<Vec<_>>>();
        let tally = || match numbers()?[..] {
            [played, won, ..] => Some(Tally { played, won }),
            _ => None,
        };
        let sane = |name: &str| {
            let ok = |c: char| c.is_alphanumeric() || "-_".contains(c);
            (!name.is_empty() && name.len() <= 80 && name.chars().all(ok)).then(|| name.to_string())
        };
        match key.split_once('.') {
            None => match key {
                "ranked" => self.ranked = Totals::parse(value)?,
                "easy" => self.easy = Totals::parse(value)?,
                "streak" => self.streak = value.parse().ok()?,
                "best" => {
                    let parts: Vec<&str> = value.split(' ').collect();
                    let [streak, cards, fastest, kills, damage, ..] = parts[..] else {
                        return None;
                    };
                    let fastest: f32 = fastest.parse().ok()?;
                    self.best = Records {
                        streak: streak.parse().ok()?,
                        cards: cards.parse().ok()?,
                        fastest: Some(fastest).filter(|f| f.is_finite() && *f >= 0.0)?,
                        kills: kills.parse().ok()?,
                        damage: damage.parse().ok()?,
                    };
                }
                "match" => {
                    let parts: Vec<&str> = value.splitn(8, ' ').collect();
                    let [when, place, players, kills, easy, mode, map, cards] = parts[..] else {
                        return None;
                    };
                    let cards = cards.split(',').filter(|c| !c.is_empty());
                    let cards = cards.map(|c| c.parse().ok().map(CardId)).collect::<Option<_>>()?;
                    if self.recent.len() < RECENT {
                        self.recent.push(Match {
                            when: when.parse().ok()?,
                            place: place.parse().ok()?,
                            players: players.parse().ok()?,
                            kills: kills.parse().ok()?,
                            easy: easy == "1",
                            mode: sane(mode)?,
                            map: sane(map)?,
                            cards,
                        });
                    }
                }
                "item" => {
                    let (item, fresh) = match value.split_once(' ') {
                        Some((item, _)) => (item, true),
                        None => (value, false),
                    };
                    let item = goals::Item::parse(item)?;
                    self.unlocked.insert(item);
                    if fresh {
                        self.fresh.insert(item);
                    }
                }
                // From a later version, perhaps.
                _ => {}
            },
            Some(("card", id)) => {
                let [seen, picked, won, ..] = numbers()?[..] else { return None };
                self.cards.insert(id.parse().ok()?, CardStat { seen, picked, won });
            }
            Some(("map", name)) => {
                self.maps.insert(sane(name)?, tally()?);
            }
            Some(("mode", name)) => {
                self.modes.insert(sane(name)?, tally()?);
            }
            Some(("feat", name)) => {
                self.feats.insert(sane(name)?, value.parse().ok()?);
            }
            Some(_) => {}
        }
        Some(())
    }
}

/// Everybody's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Book {
    pub seats: [Record; SEATS],
}

/// How well a file could be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Condition {
    Fine,
    /// Parts were missing or made no sense.
    Damaged,
    /// Written by a later version, which knows more.
    Newer,
}

impl Book {
    pub fn to_text(&self) -> String {
        let mut out = format!("{HEAD}\nversion={VERSION}\n");
        for (i, record) in self.seats.iter().enumerate() {
            out += &format!("\n[p{}]\n", i + 1);
            record.to_text(&mut out);
        }
        out + "\n" + END + "\n"
    }

    /// Whatever can be made out.
    pub fn parse(text: &str) -> (Self, Condition) {
        let mut book = Self::default();
        let (mut seat, mut version, mut ok) = (None, 0, text.trim_start().starts_with(HEAD));
        ok &= text.trim_end().ends_with(END);
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if let Some(section) = line.strip_prefix('[') {
                let n = section.strip_prefix('p').and_then(|s| s.strip_suffix(']'));
                seat = n.and_then(|n| n.parse::<usize>().ok()).filter(|n| (1..=SEATS).contains(n));
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                ok = false;
                continue;
            };
            match seat {
                Some(n) => ok &= book.seats[n - 1].read(key, value).is_some(),
                None if key == "version" => version = value.parse().unwrap_or(0),
                None => {}
            }
        }
        let condition = match version {
            _ if version > VERSION => Condition::Newer,
            0 => Condition::Damaged,
            _ if !ok => Condition::Damaged,
            _ => Condition::Fine,
        };
        (book, condition)
    }

    /// A file that is not in order is put aside before anything overwrites it. The second value
    /// says so, for people.
    pub fn load(path: &str) -> (Self, Option<String>) {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => return Default::default(),
            Err(e) => return (Self::default(), Some(format!("Cannot read your statistics: {e}"))),
        };
        let (book, condition) = Self::parse(&String::from_utf8_lossy(&bytes));
        let what = match condition {
            Condition::Fine => return (book, None),
            Condition::Damaged => "broken",
            Condition::Newer => "newer",
        };
        let note = match set_aside(path, what) {
            Ok(copy) => {
                let name = copy.file_name().map_or("?".into(), |n| n.to_string_lossy());
                match condition {
                    Condition::Newer => format!("Statistics from a newer version: kept as {name}"),
                    _ => format!("Your statistics were damaged: the old file is {name}"),
                }
            }
            Err(e) => format!("Your statistics are damaged, and there is no copy: {e}"),
        };
        (book, Some(note))
    }

    /// All or nothing.
    pub fn save(&self, path: &str) -> io::Result<()> {
        crate::settings::write(path, &self.to_text())
    }
}

/// Copies a file to a name that is still free. Returns that.
pub fn set_aside(path: &str, what: &str) -> io::Result<PathBuf> {
    let free = (1..1000).map(|n| PathBuf::from(format!("{path}.{what}{n}"))).find(|p| !p.exists());
    let copy = free.ok_or_else(|| io::Error::other("too many copies"))?;
    std::fs::copy(Path::new(path), &copy)?;
    Ok(copy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_survive_the_round_trip() {
        let book = fixture::book();
        let (again, condition) = Book::parse(&book.to_text());
        assert_eq!((&again, condition), (&book, Condition::Fine));
        assert_eq!(Book::parse(&Book::default().to_text()), (Book::default(), Condition::Fine));
    }

    #[test]
    fn damage_is_noticed_and_contained() {
        let book = fixture::book();
        let text = book.to_text();
        // Cut off in the middle, like after a crash of the machine.
        let (half, condition) = Book::parse(&text[..text.len() / 2]);
        assert_eq!(condition, Condition::Damaged);
        assert_eq!(half.seats[0].ranked, book.seats[0].ranked);
        // A line with nonsense in it.
        let odd = text.replacen("streak=", "streak=lots", 1);
        let (rest, condition) = Book::parse(&odd);
        assert_eq!(condition, Condition::Damaged);
        assert_eq!(rest.seats[0].streak, 0);
        assert_eq!(rest.seats[0].cards, book.seats[0].cards);
        for junk in ["", "\0\0\0", "[p1]\n=\n[p9]\nx=y", "ranked=NaN NaN", "[p1]\nmatch=1 2 3"] {
            assert_eq!(Book::parse(junk).1, Condition::Damaged, "{junk:?}");
        }
        let odd = format!("{HEAD}\nversion=1\n[p1]\nranked=1 1 1 1 1 1 1 1 1 1 -5\n{END}");
        assert_eq!(Book::parse(&odd), (Book::default(), Condition::Damaged));
    }

    #[test]
    fn what_newer_versions_add_is_no_damage() {
        let text = Book::default().to_text().replace("streak=0", "streak=3\nshoes=4\npet.dog=1");
        let (book, condition) = Book::parse(&text);
        assert_eq!((book.seats[1].streak, condition), (3, Condition::Fine));
        let newer = text.replace("version=1", "version=2");
        assert_eq!(Book::parse(&newer).1, Condition::Newer);
    }

    #[test]
    fn broken_files_are_kept() {
        let dir = std::env::temp_dir().join(format!("tumblefire-profile-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("profile.cfg");
        let path = path.to_str().unwrap();
        assert_eq!(Book::load(path), (Book::default(), None), "a first run");
        let book = fixture::book();
        book.save(path).unwrap();
        assert_eq!(Book::load(path), (book.clone(), None));
        for n in 1..=2 {
            std::fs::write(path, b"\xff\xfe nonsense").unwrap();
            let (empty, note) = Book::load(path);
            assert!(empty == Book::default() && note.unwrap().contains("damaged"));
            let copy = std::fs::read(format!("{path}.broken{n}")).unwrap();
            assert_eq!(copy, b"\xff\xfe nonsense");
        }
        // There, but not readable.
        assert!(Book::load(dir.to_str().unwrap()).1.is_some());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn starting_over_keeps_what_was_earned() {
        let mut record = fixture::book().seats[0].clone();
        let unlocked = record.unlocked.clone();
        assert!(!unlocked.is_empty());
        record.reset();
        assert_eq!(record.unlocked, unlocked);
        assert_eq!((record.ranked, record.cards.len()), (Totals::default(), 0));
    }
}
