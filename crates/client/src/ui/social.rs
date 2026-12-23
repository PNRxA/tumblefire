//! Quick chat, votes and mutes: what people say to each other, and about each other. Free of
//! Godot types; [`super::talk`] draws it.

use super::state::Who;
use std::collections::{BTreeMap, VecDeque};
use tumblefire_core::TICK_RATE;
use tumblefire_core::protocol::*;

/// The room takes one line per person in this time and drops the rest without a word.
pub const CHAT_PAUSE: f64 = 1.5;
/// A little more than the room asks for, as the way there takes time.
const CHAT_MARGIN: f64 = 0.15;
const LOG_LIFE: f64 = 9.0;
const LOG_MAX: usize = 6;
/// Nobody wants to choose for longer than that in the middle of a fight.
const MENU_PATIENCE: f64 = 6.0;
/// How long the result of a vote is shown.
const VERDICT_LIFE: f64 = 4.0;

/// Four directions with four lines each: two presses for any of them, on any device. In order:
/// up, right, down, left. Numbers index [`CHAT_PRESETS`].
pub const GROUPS: [(&str, [usize; 4]); 4] = [
    ("Manners", [0, 1, 10, 15]),
    ("Careful!", [12, 7, 8, 9]),
    ("Excuses", [3, 4, 5, 2]),
    ("Banter", [6, 14, 13, 11]),
];

/// Somebody's open chat menu.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Menu {
    pub group: Option<usize>,
    age: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub who: Who,
    pub preset: usize,
    pub age: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Vote {
    pub by: Who,
    pub target: Who,
    /// Seconds.
    pub left: f64,
    pub yes: u8,
    pub no: u8,
    pub needed: u8,
    /// What people here have said, by seat.
    pub said: BTreeMap<usize, bool>,
    /// How it ended, and how long ago.
    pub verdict: Option<(VoteResult, f64)>,
}

#[derive(Clone, Debug, Default)]
pub struct Social {
    pub log: VecDeque<Line>,
    pub vote: Option<Vote>,
    pub menus: BTreeMap<usize, Menu>,
    /// Seconds until somebody may say something again, by seat.
    quiet: BTreeMap<usize, f64>,
    /// With their names, since numbers are used again eventually.
    pub muted: BTreeMap<PlayerId, String>,
}

impl Social {
    pub fn update(&mut self, dt: f64) {
        self.log.iter_mut().for_each(|l| l.age += dt);
        self.log.retain(|l| l.age < LOG_LIFE);
        self.quiet.values_mut().for_each(|t| *t -= dt);
        self.quiet.retain(|_, t| *t > 0.0);
        self.menus.values_mut().for_each(|m| m.age += dt);
        self.menus.retain(|_, m| m.age < MENU_PATIENCE);
        if let Some(v) = &mut self.vote {
            match &mut v.verdict {
                Some((_, age)) => *age += dt,
                None => v.left = (v.left - dt).max(0.0),
            }
        }
        self.vote = self.vote.take().filter(|v| v.verdict.is_none_or(|(_, a)| a < VERDICT_LIFE));
    }

    // ---- chat

    /// Whether to show it: somebody said something, and we want to know.
    pub fn say(&mut self, who: Who, preset: u8) -> bool {
        let preset = preset as usize;
        if self.is_muted(who.id) || preset >= CHAT_PRESETS.len() {
            return false;
        }
        if self.log.len() >= LOG_MAX {
            self.log.pop_front();
        }
        self.log.push_back(Line { who, preset, age: 0.0 });
        true
    }
    /// How much of the pause between two lines is left, 0 to 1.
    pub fn hush(&self, slot: usize) -> f32 {
        self.quiet.get(&slot).map_or(0.0, |t| (t / (CHAT_PAUSE + CHAT_MARGIN)) as f32)
    }
    pub fn toggle_menu(&mut self, slot: usize) {
        if self.menus.remove(&slot).is_none() {
            self.menus.insert(slot, Menu::default());
        }
    }
    /// A direction (or number) in the menu: 0 to 3. Returns the line to say, once there is one.
    pub fn press(&mut self, slot: usize, direction: usize) -> Option<u8> {
        let hushed = self.hush(slot) > 0.0;
        let menu = self.menus.get_mut(&slot)?;
        menu.age = 0.0;
        let Some(group) = menu.group else {
            menu.group = Some(direction % 4);
            return None;
        };
        if hushed {
            return None;
        }
        self.menus.remove(&slot);
        Some(self.speak(slot, GROUPS[group].1[direction % 4] as u8))
    }
    /// Takes note that somebody here says something.
    pub fn speak(&mut self, slot: usize, preset: u8) -> u8 {
        self.quiet.insert(slot, CHAT_PAUSE + CHAT_MARGIN);
        preset
    }
    /// One step back in the menu.
    pub fn back(&mut self, slot: usize) {
        match self.menus.get_mut(&slot) {
            Some(m) if m.group.is_some() => *m = Menu::default(),
            _ => {
                self.menus.remove(&slot);
            }
        }
    }
    pub fn toggle_mute(&mut self, who: Who) {
        if self.muted.remove(&who.id).is_none() {
            self.log.retain(|l| l.who.id != who.id);
            self.muted.insert(who.id, who.name);
        }
    }
    pub fn is_muted(&self, id: PlayerId) -> bool {
        self.muted.contains_key(&id)
    }
    /// Somebody has this number now. Whoever had it before may have been somebody else.
    pub fn meet(&mut self, id: PlayerId, name: &str) {
        if self.muted.get(&id).is_some_and(|before| before != name) {
            self.muted.remove(&id);
        }
    }

    // ---- votes

    /// `seat`: whose idea it was, if they are here.
    pub fn vote_started(&mut self, by: Who, target: Who, ticks: u16, seat: Option<usize>) {
        let said = seat.map(|s| (s, true)).into_iter().collect();
        let left = ticks as f64 / TICK_RATE as f64;
        let (yes, no, needed) = (1, 0, 2);
        self.vote = Some(Vote { by, target, left, yes, no, needed, said, verdict: None });
    }
    pub fn vote_progress(&mut self, yes: u8, no: u8, needed: u8) {
        if let Some(v) = &mut self.vote {
            (v.yes, v.no, v.needed) = (yes, no, needed);
        }
    }
    /// Returns what to tell everybody.
    pub fn vote_ended(&mut self, target: Who, result: VoteResult) -> String {
        let mut name = target.name;
        if let Some(v) = self.vote.as_mut().filter(|v| v.target.id == target.id) {
            v.verdict = Some((result, 0.0));
            // They may have left in the meantime, so that nobody knows them any more.
            name = v.target.name.clone();
        }
        match result {
            VoteResult::Passed => format!("{name} has been voted out"),
            VoteResult::Failed => format!("{name} may stay"),
            VoteResult::TimedOut => format!("Too few votes: {name} may stay"),
            VoteResult::TargetLeft => format!("{name} has left, so there is nothing to vote about"),
            VoteResult::Cancelled => "The vote is off: too few people".into(),
        }
    }
    /// Somebody here says yes or no; one can change one's mind. Returns what to send.
    pub fn cast(&mut self, slot: usize, yes: bool) -> Option<ClientMsg> {
        let v = self.vote.as_mut().filter(|v| v.verdict.is_none())?;
        (v.said.insert(slot, yes) != Some(yes)).then_some(ClientMsg::CastVote { yes })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn who(id: PlayerId, name: &str) -> Who {
        Who { id, name: name.into(), look: PlayerLook::default(), team: None }
    }

    #[test]
    fn every_line_is_in_the_menu_once() {
        let mut all: Vec<usize> = GROUPS.iter().flat_map(|g| g.1).collect();
        all.sort();
        assert_eq!(all, (0..CHAT_PRESETS.len()).collect::<Vec<_>>());
    }

    #[test]
    fn two_presses_say_something() {
        let mut s = Social::default();
        assert_eq!(s.press(0, 1), None, "no menu");
        s.toggle_menu(0);
        assert_eq!(s.press(0, 1), None);
        assert_eq!(s.press(0, 0), Some(12));
        assert!(s.menus.is_empty());
        // Not again right away, but the menu stays for that.
        s.toggle_menu(0);
        s.press(0, 0);
        assert_eq!(s.press(0, 0), None);
        assert!(s.hush(0) > 0.9);
        s.update(CHAT_PAUSE + CHAT_MARGIN + 0.01);
        assert_eq!((s.hush(0), s.press(0, 0)), (0.0, Some(0)));
        // Somebody else on the couch is not affected.
        s.toggle_menu(2);
        s.press(2, 3);
        s.back(2);
        assert_eq!(s.menus[&2].group, None);
        s.back(2);
        assert!(s.menus.is_empty());
        s.toggle_menu(2);
        s.update(MENU_PATIENCE);
        assert!(s.menus.is_empty(), "closes by itself");
    }

    #[test]
    fn muted_people_are_not_heard() {
        let mut s = Social::default();
        assert!(s.say(who(2, "Pip"), 0));
        assert!(!s.say(who(2, "Pip"), 99), "from a newer version");
        s.toggle_mute(who(2, "Pip"));
        assert!(s.log.is_empty() && !s.say(who(2, "Pip"), 0));
        assert!(s.say(who(3, "Bao"), 0));
        s.toggle_mute(who(2, "Pip"));
        assert!(s.say(who(2, "Pip"), 0));
        for _ in 0..9 {
            s.say(who(2, "Pip"), 0);
        }
        assert_eq!(s.log.len(), LOG_MAX);
        s.update(LOG_LIFE);
        assert!(s.log.is_empty());
    }

    #[test]
    fn a_vote() {
        let mut s = Social::default();
        assert_eq!(s.cast(0, true), None);
        s.vote_started(who(2, "Pip"), who(3, "Bao"), 1800, None);
        s.vote_progress(1, 0, 3);
        assert_eq!(s.cast(0, true), Some(ClientMsg::CastVote { yes: true }));
        assert_eq!(s.cast(0, true), None, "said so already");
        assert_eq!(s.cast(0, false), Some(ClientMsg::CastVote { yes: false }));
        assert_eq!(s.cast(1, true), Some(ClientMsg::CastVote { yes: true }));
        s.update(10.0);
        assert_eq!(s.vote.as_ref().unwrap().left, 20.0);
        assert!(s.vote_ended(who(3, "Bao"), VoteResult::Passed).contains("Bao"));
        assert!(s.vote.as_ref().unwrap().verdict.is_some());
        assert_eq!(s.cast(0, true), None);
        s.update(VERDICT_LIFE);
        assert!(s.vote.is_none());
    }

    #[test]
    fn whoever_calls_a_vote_is_for_it() {
        let mut s = Social::default();
        s.vote_started(who(1, "Ada"), who(3, "Bao"), 1800, Some(0));
        assert_eq!(s.cast(0, true), None);
        for result in [VoteResult::Failed, VoteResult::TimedOut, VoteResult::Cancelled] {
            assert!(!s.vote_ended(who(3, "Bao"), result).is_empty());
        }
    }
}
