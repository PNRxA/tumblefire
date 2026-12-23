//! Keeps the books: turns what happens in a room into stats and unlocks, tells people about them,
//! and writes them down. Also has the lesson and the practice range, which are not for the books.

use crate::app::Target;
use crate::args::Args;
use crate::files::Kept;
use crate::net::range::Range;
use crate::progress::recorder::{News, Recorder, Scene};
use crate::progress::{Book, Condition, Record, fixture};
use crate::session::Session;
use crate::tutorial::{self, Tutorial, Wish};
use crate::ui::Shared;
use crate::ui::profile::PARTY;
use crate::ui::state::{ToastKind, Who};
use std::time::{SystemTime, UNIX_EPOCH};
use tumblefire_core::maps;
use tumblefire_core::protocol::*;
use tumblefire_core::room::RoomConfig;

/// Seconds after something worth writing down.
const SAVE_DELAY: f64 = 1.5;

#[derive(Default)]
pub struct Career {
    /// Where the book is kept, if it is.
    file: Option<Kept>,
    save_in: Option<f64>,
    /// What was the matter with it when it was opened, and the last time it was written.
    trouble: Option<String>,
    failed: Option<String>,
    recorder: Recorder,
    mode: Mode,
    mutators: Mutators,
    /// Whether the map is one that comes with the game.
    known_map: bool,
    /// What happens now counts.
    counts: bool,
    online: bool,
    /// `--profile=demo`
    demo: bool,
    pub tutorial: Option<Tutorial>,
    pub range: Option<Range>,
}

/// What has to be done about it.
pub enum Outcome {
    Sound(&'static str),
    Wish(Wish),
}

impl Career {
    /// `usual` is where people's stats normally are. Also returns the book.
    pub fn open(args: &Args, usual: String) -> (Self, Book) {
        let mut career = Self::default();
        let path = match args.profile.as_deref() {
            Some("demo") => {
                career.demo = true;
                return (career, fixture::book());
            }
            Some(path) => path.into(),
            None if args.automated() => return (career, Book::default()),
            None => usual,
        };
        let mut file = Kept::at(path);
        let mut book;
        (book, career.trouble) = Book::load(&mut file);
        if career.trouble.is_some() && !file.closed() {
            // Or there would be another copy of it every time.
            career.save_in = Some(0.0);
        }
        career.file = Some(file);
        // There may be new goals since then.
        for seat in &mut book.seats {
            seat.collect();
        }
        (career, book)
    }
    /// What is wrong with people's stats, if anything is.
    pub fn trouble(&self) -> Option<&str> {
        self.failed.as_deref().or(self.trouble.as_deref())
    }

    /// About to go somewhere. Returns what the room in this process should be like, if it is not
    /// the usual one.
    pub fn prepare(&mut self, target: &Target, seed: u64) -> Option<RoomConfig> {
        self.leave();
        self.online = matches!(target, Target::Server { .. });
        if !self.online {
            self.recorder = Recorder::default();
        }
        self.counts = match target {
            Target::Server { .. } | Target::Offline => true,
            // These are counted apart, like all matches on such maps.
            Target::Map { test, .. } => !test,
            _ => false,
        };
        match target {
            Target::Tutorial => {
                self.tutorial = Some(Tutorial::default());
                return Some(tutorial::room(seed));
            }
            Target::Practice => self.range = Some(Range::new("", seed)),
            _ => {}
        }
        None
    }
    /// The connection is gone. The match may go on once there is another one: see
    /// [`Recorder::welcome`].
    pub fn leave(&mut self) {
        (self.tutorial, self.range) = (None, None);
        self.counts = false;
    }
    /// People get up and go, of their own will: the one on this seat, or all of them. Call while
    /// they are still in the room.
    pub fn walk_out(&mut self, shared: &mut Shared, slot: Option<usize>) {
        let Some(hud) = shared.hud.as_ref().filter(|_| self.counts) else { return };
        // With nobody left to play against, there is nothing to run away from.
        let excused = hud.on_hold().is_some();
        for l in hud.locals.iter().filter(|l| !excused && slot.is_none_or(|s| s == l.slot)) {
            let record = &mut shared.extra.book.seats[l.slot];
            let (me, points) = (hud.roster.get(&l.id), hud.room.points_to_win);
            if self.recorder.give_up(record, l.slot, me, points) {
                self.save_in.get_or_insert(SAVE_DELAY);
            }
        }
    }

    /// `Welcome` arrived for somebody, again perhaps. `fresh`: for everybody.
    pub fn welcome(&mut self, slot: usize, w: &Welcome, fresh: bool) {
        if fresh {
            (self.mode, self.mutators) = (w.setup.mode, w.setup.mutators);
            self.known_map = comes_with_the_game(&w.map.def);
        }
        self.recorder.welcome(slot, w, fresh);
    }

    /// Every frame in a room, with what has just become visible.
    pub fn observe(
        &mut self,
        shared: &mut Shared,
        session: &Session,
        events: &[GameEvent],
        private: &[(usize, GameEvent)],
        dt: f64,
    ) -> Vec<Outcome> {
        let mut out = vec![];
        let (Some(hud), Some(view)) = (&mut shared.hud, &session.view) else { return out };
        let extra = &mut shared.extra;
        for event in events {
            match event {
                GameEvent::RoundSetup(setup) => {
                    (self.mode, self.mutators) = (setup.mode, setup.mutators);
                }
                GameEvent::MapChanged(map) => self.known_map = comes_with_the_game(&map.def),
                GameEvent::MatchReset => extra.summaries.clear(),
                _ => {}
            }
        }
        extra.range = self.range.as_ref().map(Range::setup);
        let locals: Vec<(usize, PlayerId)> = hud.locals.iter().map(|l| (l.slot, l.id)).collect();
        let states: Vec<PlayerState> = session.frame.players.iter().map(|p| p.state).collect();

        if let Some(tutorial) = &mut self.tutorial {
            let ids: Vec<PlayerId> = locals.iter().map(|l| l.1).collect();
            let before = tutorial.coach();
            let wishes = tutorial.observe(&ids, &states, events, dt as f32);
            let coach = tutorial.coach();
            if coach.praise && !before.praise {
                out.push(Outcome::Sound("round_win"));
            }
            extra.coach = Some(coach);
            for wish in &wishes {
                if *wish == Wish::Finish(true) {
                    for &(slot, _) in &locals {
                        let record = &mut extra.book.seats[slot];
                        *record.feats.entry("tutorial".into()).or_default() += 1;
                        for goal in record.collect() {
                            extra.unlocks.push_back((slot, goal, 0.0));
                        }
                    }
                    self.save_in = Some(0.0);
                }
            }
            out.extend(wishes.into_iter().map(Outcome::Wish));
        }

        if !self.counts {
            // Something to look at with `--demo=matchend`.
            if self.demo && hud.phase.phase == Phase::MatchEnd && extra.summaries.is_empty() {
                extra.summaries.extend(locals.iter().map(|l| (l.0, fixture::summary())));
            }
            return out;
        }
        let map = maps::slug(&view.map.def.name);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let scene = Scene {
            locals: &locals,
            roster: &hud.roster,
            states: &states,
            map: &map,
            mode: self.mode,
            points_to_win: hud.room.points_to_win,
            fair: self.known_map && !self.mutators.contains(Mutators::ONE_HIT),
            online: self.online,
            now,
        };
        let news = self.recorder.observe(&mut extra.book, &scene, events, private, dt);
        if !news.is_empty() || events.iter().any(|e| matches!(e, GameEvent::RoundEnded { .. })) {
            self.save_in.get_or_insert(SAVE_DELAY);
        }
        for (slot, item) in news {
            match item {
                // The summary has them as well, and a toast would lie on the headline.
                News::Best(_) if hud.phase.phase == Phase::MatchEnd => {}
                News::Best(text) => {
                    let who =
                        locals.iter().find(|l| l.0 == slot).and_then(|l| hud.roster.get(&l.1));
                    let who = who.filter(|_| hud.couch());
                    let who = who.map(Who::from);
                    hud.toast(ToastKind::Life, who, format!("New record! {text}"));
                }
                News::Unlocked(goal) => extra.unlocks.push_back((slot, goal, 0.0)),
                News::MatchOver(summary) => extra.summaries.push((slot, *summary)),
            }
        }
        out
    }

    /// Every frame, wherever we are. Returns a sound to go with it.
    pub fn update(&mut self, shared: &mut Shared, dt: f64) -> Option<&'static str> {
        if std::mem::take(&mut shared.extra.looked) {
            self.soon();
        }
        if let Some(left) = &mut self.save_in {
            *left -= dt;
            if *left <= 0.0 {
                self.save(&shared.extra.book);
            }
        }
        // Nobody sees it behind the cards.
        if shared.hud.as_ref().is_some_and(|h| h.picking_fullscreen()) {
            return None;
        }
        let first = shared.extra.unlocks.front_mut()?;
        let sound = (first.2 == 0.0).then_some("card_pick_rare");
        first.2 += (dt as f32).min(0.1);
        if first.2 > PARTY {
            shared.extra.unlocks.pop_front();
        }
        sound
    }

    fn soon(&mut self) {
        self.save_in.get_or_insert(SAVE_DELAY);
    }
    /// If there is anything new, or the last time did not work.
    pub fn save_now(&mut self, shared: &Shared) {
        if self.save_in.is_some() || shared.extra.looked || self.failed.is_some() {
            self.save(&shared.extra.book);
        }
    }
    /// Returns whether it is safe now. If not, [`Career::trouble`] says why.
    fn save(&mut self, book: &Book) -> bool {
        self.save_in = None;
        let Some(file) = self.file.as_ref() else { return true };
        // That has been said.
        if file.closed() {
            return false;
        }
        self.failed = book.save(file).err().map(|e| format!("Cannot save your statistics: {e}"));
        self.failed.is_none()
    }

    /// For the page about it; also says what came of it.
    pub fn reset(&mut self, record: &mut Record) -> String {
        if self.closed() {
            return "The file could not be read, so nothing was changed".into();
        }
        record.reset();
        self.soon();
        "Done. A fresh start!".into()
    }

    /// Makes a copy for people to keep.
    pub fn export(&self, book: &Book, to: &str) -> String {
        if self.closed() {
            return "The file could not be read, so there is nothing to copy".into();
        }
        // One from a later version, or a damaged one, is somebody's only one perhaps.
        let mut copy = Kept::at(to);
        Book::load(&mut copy);
        match book.save(&copy) {
            Ok(()) => format!("Saved as {to}"),
            Err(e) => format!("Cannot write {to}: {e}"),
        }
    }

    /// Reads a copy that was made earlier, after putting the current one aside.
    pub fn import(&mut self, book: &mut Book, from: &str) -> String {
        let bytes = match Kept::at(from).read() {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return format!("There is no copy at {from}"),
            Err(e) => return format!("Cannot read {from}: {e}"),
        };
        let (new, condition) = Book::parse(&String::from_utf8_lossy(&bytes));
        if condition != Condition::Fine {
            return format!("Something is wrong with {from}, so nothing was changed");
        }
        // What is about to be replaced may not have been written down yet.
        if self.save_in.is_some() {
            self.save(book);
        }
        if let Some(file) = &mut self.file
            && let Err(e) = file.set_aside("before-import")
        {
            return format!("Cannot copy the current stats, so nothing was changed: {e}");
        }
        self.trouble = None;
        *book = new;
        if !self.save(book) {
            return self.failed.clone().unwrap_or_default();
        }
        "Done: everybody has the stats from the copy.".into()
    }
    /// Nothing is saved, and the book is not what people have.
    fn closed(&self) -> bool {
        self.file.as_ref().is_some_and(Kept::closed)
    }
}

/// Not going by the name, which anybody can give to their own.
fn comes_with_the_game(map: &MapDef) -> bool {
    maps::all().iter().any(|m| m == map)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::Folder;
    use crate::settings::Settings;
    use crate::ui::state::HudState;
    use tumblefire_core::room::Room;

    fn open(path: &str) -> (Career, Shared) {
        let (args, errors) = Args::parse([format!("--profile={path}")]);
        assert!(errors.is_empty());
        let (career, book) = Career::open(&args, "/nowhere/else".into());
        let mut shared = Shared::new(Settings::default());
        shared.extra.book = book;
        (career, shared)
    }

    #[test]
    fn a_file_that_cannot_be_read_is_left_alone() {
        let dir = Folder::new("career");
        let (path, copy) = (dir.block("profile.cfg"), dir.file("copy.cfg"));
        let precious = fixture::book();
        precious.save(&Kept::at(&copy)).unwrap();
        let (mut career, mut shared) = open(&path);
        assert!(career.trouble().unwrap().contains("profile.cfg"));
        assert_eq!(shared.extra.book, Book::default());
        // It was only for a moment, but by now we have a book without anything in it.
        dir.unblock("profile.cfg", &precious.to_text());
        shared.extra.book.seats[0].streak = 1;
        career.soon();
        career.update(&mut shared, SAVE_DELAY);
        career.soon();
        career.save_now(&shared);
        assert_eq!(open(&path).1.extra.book, precious);
        // Nor does that replace what people have put aside themselves.
        career.export(&shared.extra.book, &copy);
        assert_eq!(open(&copy).1.extra.book, precious);
        career.reset(&mut shared.extra.book.seats[0]);
        assert_eq!(shared.extra.book.seats[0].streak, 1);
        assert_eq!(dir.names(), ["copy.cfg", "profile.cfg"]);

        // Loading a copy is a way out, since that makes one of the old file.
        let said = career.import(&mut shared.extra.book, &copy);
        assert!(said.starts_with("Done"), "{said}");
        assert_eq!((&shared.extra.book, career.trouble()), (&precious, None));
        assert_eq!(open(&dir.file("profile.cfg.before-import1")).1.extra.book, precious);
        shared.extra.book.seats[0].streak = 77;
        career.soon();
        career.save_now(&shared);
        assert_eq!(open(&path).1.extra.book.seats[0].streak, 77);

        // But only if that works.
        dir.block("profile.cfg.before-import2.new");
        career.import(&mut shared.extra.book, &copy);
        assert_eq!(shared.extra.book.seats[0].streak, 77);
        assert_eq!(open(&path).1.extra.book.seats[0].streak, 77);
    }

    #[test]
    fn damage_is_copied_once() {
        let dir = Folder::new("career-damage");
        let path = dir.file("profile.cfg");
        std::fs::write(&path, "streak=?").unwrap();
        let (mut career, mut shared) = open(&path);
        assert!(career.trouble().unwrap().contains("profile.cfg.broken1"));
        career.update(&mut shared, 0.1);
        assert_eq!(open(&path).0.trouble(), None);
        assert_eq!(dir.names(), ["profile.cfg", "profile.cfg.broken1"]);
        // The same with somebody's only copy, if they save another one.
        let copy = dir.file("copy.cfg");
        std::fs::write(&copy, "streak=?").unwrap();
        assert!(career.export(&shared.extra.book, &copy).starts_with("Saved"));
        assert_eq!(std::fs::read_to_string(dir.file("copy.cfg.broken1")).unwrap(), "streak=?");
    }

    #[test]
    fn what_has_been_looked_at_is_not_new_next_time() {
        let dir = Folder::new("career-new");
        let path = dir.file("profile.cfg");
        fixture::book().save(&Kept::at(&path)).unwrap();
        let (mut career, mut shared) = open(&path);
        let fresh: Vec<_> = shared.extra.book.seats[0].fresh.iter().copied().collect();
        assert!(fresh.len() >= 2);
        shared.extra.look_at(0, fresh[0]);
        career.update(&mut shared, 0.01);
        career.update(&mut shared, SAVE_DELAY);
        assert!(!open(&path).1.extra.book.seats[0].fresh.contains(&fresh[0]));
        // The disk is full, and then it is not any more.
        dir.block("profile.cfg.new");
        shared.extra.book.seats[0].streak = 77;
        career.soon();
        career.update(&mut shared, SAVE_DELAY);
        assert!(career.trouble().unwrap().contains("Cannot save"));
        assert_eq!(open(&path).1.extra.book.seats[0].streak, 2);
        std::fs::remove_dir(dir.file("profile.cfg.new")).unwrap();
        career.save_now(&shared);
        assert_eq!((career.trouble(), open(&path).1.extra.book.seats[0].streak), (None, 77));
        // Right before the end.
        shared.extra.look_at(0, fresh[1]);
        career.save_now(&shared);
        let again = open(&path).1.extra.book;
        assert!(!again.seats[0].fresh.contains(&fresh[1]));
        assert_eq!(again.seats[0].unlocked, shared.extra.book.seats[0].unlocked);
    }

    /// Leaving a match is one thing, and being thrown out of it by a bad line another.
    #[test]
    fn only_those_who_walk_out_lose_their_streak() {
        for (walks, alone) in [(true, false), (false, false), (true, true)] {
            let config = RoomConfig { bot_fill: 3, seed: 5, ..Default::default() };
            let mut room = Room::new(config);
            let me = room.join("Me", PlayerLook::default()).unwrap();
            let (mut career, mut shared) = open("demo");
            career.demo = false;
            let target = Target::Server {
                via: crate::app::Via::Address("ws://a".into()),
                room: RoomSelector::Quick,
            };
            career.prepare(&target, 0);
            let welcome = room.welcome_for(me);
            career.welcome(0, &welcome, true);
            let mut hud = HudState::new(0, &welcome);
            let phase = |phase| {
                GameEvent::PhaseChanged(PhaseInfo { phase, round: 1, ticks_left: Some(60) })
            };
            let (winner, scores) = (None, vec![]);
            let over = GameEvent::RoundEnded { winner, scores, team: None, team_scores: vec![] };
            let events = [phase(Phase::Playing), phase(Phase::RoundEnd), over];
            events.iter().for_each(|e| hud.apply(e));
            let scene = Scene {
                locals: &[(0, me)],
                roster: &hud.roster,
                states: &[],
                map: "somewhere",
                mode: Mode::LastStanding,
                points_to_win: 5,
                fair: true,
                online: true,
                now: 0,
            };
            career.recorder.observe(&mut shared.extra.book, &scene, &events, &[], 0.1);
            if alone {
                // Everybody else has gone.
                hud.apply(&phase(Phase::Warmup));
            }
            shared.hud = Some(hud);
            shared.extra.book.seats[0].streak = 4;
            if walks {
                career.walk_out(&mut shared, None);
            }
            shared.hud = None;
            career.leave();
            career.prepare(&target, 0);
            let kept = !walks || alone;
            assert_eq!(shared.extra.book.seats[0].streak, if kept { 4 } else { 0 });
        }
    }

    #[test]
    fn knows_maps_that_were_sent() {
        for map in maps::all() {
            let mut room = Room::new(RoomConfig { maps: vec![map.clone()], ..Default::default() });
            let id = room.join("H", PlayerLook::default()).unwrap();
            let bytes = encode(&ServerMsg::Welcome(Box::new(room.welcome_for(id))));
            let Ok(ServerMsg::Welcome(w)) = decode(&bytes) else { panic!("no welcome") };
            assert!(comes_with_the_game(&w.map.def), "{}", map.name);
            let mut fake = map;
            fake.statics.pop();
            assert!(!comes_with_the_game(&fake));
        }
    }
}
