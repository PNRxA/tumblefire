//! Keeps the books: turns what happens in a room into stats and unlocks, tells people about them,
//! and writes them down. Also has the lesson and the practice range, which are not for the books.

use crate::app::Target;
use crate::args::Args;
use crate::net::range::Range;
use crate::progress::recorder::{News, Recorder, Scene};
use crate::progress::{Book, fixture};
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
    path: Option<String>,
    save_in: Option<f64>,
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
    /// `usual` is where people's stats normally are. Also returns the book, and whether something
    /// was wrong with it.
    pub fn open(args: &Args, usual: String) -> (Self, Book, Option<String>) {
        let mut career = Self::default();
        match args.profile.as_deref() {
            Some("demo") => {
                career.demo = true;
                return (career, fixture::book(), None);
            }
            Some(path) => career.path = Some(path.into()),
            None if args.automated() => return (career, Book::default(), None),
            None => career.path = Some(usual),
        }
        let (mut book, problem) = Book::load(career.path.as_deref().expect("just set"));
        // There may be new goals since then.
        for seat in &mut book.seats {
            seat.collect();
        }
        (career, book, problem)
    }

    /// About to go somewhere. Returns what the room in this process should be like, if it is not
    /// the usual one.
    pub fn prepare(&mut self, target: &Target, seed: u64) -> Option<RoomConfig> {
        self.leave();
        self.online = matches!(target, Target::Server { .. });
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
    pub fn leave(&mut self) {
        (self.tutorial, self.range) = (None, None);
        self.recorder = Recorder::default();
        self.counts = false;
    }

    /// `Welcome` arrived, again perhaps.
    pub fn welcome(&mut self, w: &Welcome) {
        (self.mode, self.mutators) = (w.setup.mode, w.setup.mutators);
        self.known_map = comes_with_the_game(&w.map.def);
        self.recorder.resync();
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

    pub fn soon(&mut self) {
        self.save_in.get_or_insert(SAVE_DELAY);
    }
    /// If there is anything new.
    pub fn save_now(&mut self, book: &Book) {
        if self.save_in.is_some() {
            self.save(book);
        }
    }
    fn save(&mut self, book: &Book) {
        self.save_in = None;
        if let Some(path) = &self.path
            && let Err(e) = book.save(path)
        {
            godot::global::godot_warn!("cannot save stats: {e}");
        }
    }

    /// Reads a copy that was made earlier, after putting the current one aside.
    pub fn import(&mut self, book: &mut Book, from: &str) -> String {
        if !std::path::Path::new(from).exists() {
            return format!("There is no copy at {from}");
        }
        let text = match std::fs::read(from) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(e) => return format!("Cannot read {from}: {e}"),
        };
        let (new, condition) = Book::parse(&text);
        if condition != crate::progress::Condition::Fine {
            return format!("Something is wrong with {from}, so nothing was changed");
        }
        if let Some(path) = &self.path {
            let _ = crate::progress::set_aside(path, "before-import");
        }
        *book = new;
        self.save(book);
        "Done: everybody has the stats from the copy.".into()
    }
}

/// Not going by the name, which anybody can give to their own.
fn comes_with_the_game(map: &MapDef) -> bool {
    maps::all().iter().any(|m| m == map)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tumblefire_core::room::Room;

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
