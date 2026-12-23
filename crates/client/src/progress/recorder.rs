//! Turns what happens in a room into statistics. Follows the events that are being shown, for
//! everybody on the couch at once.

use super::goals::Goal;
use super::{Book, Match, Record, Tally, Totals, map_key, mode_key};
use crate::couch::SEATS;
use std::collections::{BTreeMap, BTreeSet};
use tumblefire_core::protocol::*;

/// The room as of now.
pub struct Scene<'a> {
    /// Who sits where.
    pub locals: &'a [(usize, PlayerId)],
    pub roster: &'a BTreeMap<PlayerId, RosterEntry>,
    pub states: &'a [PlayerState],
    /// Slug of the map.
    pub map: &'a str,
    pub mode: Mode,
    pub points_to_win: u8,
    /// Played on a map that everybody has, and without anything that makes knock-outs a gift.
    pub fair: bool,
    pub online: bool,
    /// Seconds since 1970.
    pub now: u64,
}

/// Something to tell people about.
#[derive(Clone, Debug)]
pub enum News {
    /// A personal best, in words.
    Best(String),
    Unlocked(&'static Goal),
    MatchOver(Box<Summary>),
}

/// How a match went for somebody.
#[derive(Clone, Debug, Default)]
pub struct Summary {
    pub sums: Totals,
    pub entry: Match,
    /// Whether it counted.
    pub ranked: bool,
    /// Records broken in it.
    pub bests: Vec<String>,
    /// What it unlocked.
    pub goals: Vec<&'static Goal>,
}

/// A round so far, for one seat.
#[derive(Clone, Default)]
struct Round {
    /// Seconds, whether they were still in it or not.
    length: f64,
    sums: Totals,
    hurt: bool,
}

/// A match so far, for one seat.
#[derive(Clone, Default)]
struct Play {
    sums: Totals,
    /// Of the rounds, how many were [`casual`].
    casual: u32,
    round: Option<Round>,
    /// A rival needed only one more round.
    cornered: bool,
    bests: Vec<String>,
    goals: Vec<&'static Goal>,
    /// Whose place in the room it is.
    token: Option<RejoinToken>,
    /// How far the match was when last heard of.
    known: Known,
}

/// Things that only grow during a match.
#[derive(Clone, Copy, Default)]
struct Known {
    round: u16,
    score: u8,
    kills: u16,
    deaths: u16,
}

impl Known {
    fn new(round: u16, me: &RosterEntry) -> Self {
        // One can move to a team that has fewer points.
        let score = if me.team.is_none() { me.score } else { 0 };
        Self { round, score, kills: me.kills, deaths: me.deaths }
    }
    /// Whether this can be the same match, some time later.
    fn may_become(&self, now: &Self) -> bool {
        self.round <= now.round
            && self.score <= now.score
            && self.kills <= now.kills
            && self.deaths <= now.deaths
    }
}

impl Play {
    /// Another match.
    fn start_over(&mut self) {
        *self = Self { token: self.token, ..Self::default() };
    }
    /// Whether what has been played so far does not count: not just by how it ended, as the others
    /// may have been replaced, and the rules changed.
    fn easy(&self, points_to_win: u8) -> bool {
        points_to_win < FAIR_POINTS || self.casual * 2 > self.sums.rounds
    }
}

#[derive(Default)]
pub struct Recorder {
    plays: [Play; SEATS],
    /// Seconds in the current round; `None` between rounds.
    clock: Option<f64>,
    /// Number of the round.
    round: u16,
}

impl Recorder {
    /// Somebody here has been let into a room, or back into it, or the server had to start over
    /// with them. If they still have their place in the match they were in, it goes on for them.
    /// `fresh`: everybody has lost track of what happened.
    pub fn welcome(&mut self, slot: usize, w: &Welcome, fresh: bool) {
        if fresh {
            self.resync();
            self.round = w.phase.round;
        }
        let play = &mut self.plays[slot];
        let now = w.roster.iter().find(|r| r.id == w.you).map(|r| Known::new(w.phase.round, r));
        let same = play.token == Some(w.rejoin) && now.is_some_and(|n| play.known.may_become(&n));
        if !same {
            *play = Play { token: Some(w.rejoin), ..Play::default() };
        }
        play.known = now.unwrap_or_default();
    }

    /// Somebody goes, of their own will, before the match is over. That does not count as a match,
    /// but it is no way to keep a winning streak. Returns whether they had one.
    pub fn give_up(
        &mut self,
        record: &mut Record,
        slot: usize,
        me: Option<&RosterEntry>,
        points_to_win: u8,
    ) -> bool {
        let play = &mut self.plays[slot];
        // Not everybody waits for the celebrations.
        let won = me.is_some_and(|r| r.score >= points_to_win);
        let lost = play.sums.rounds > 0 && !play.easy(points_to_win) && !won && record.streak > 0;
        if lost {
            record.streak = 0;
        }
        play.start_over();
        lost
    }

    /// Entered a room, or lost track of what happened in it.
    pub fn resync(&mut self) {
        self.clock = None;
        self.plays.iter_mut().for_each(|p| p.round = None);
    }

    /// Every frame. `private`: events for one seat only.
    pub fn observe(
        &mut self,
        book: &mut Book,
        scene: &Scene,
        events: &[GameEvent],
        private: &[(usize, GameEvent)],
        dt: f64,
    ) -> Vec<(usize, News)> {
        let mut news = vec![];
        if let Some(clock) = &mut self.clock {
            *clock += dt;
            for &(slot, id) in scene.locals {
                let Some(round) = &mut self.plays[slot].round else { continue };
                round.length += dt;
                let alive = |s: &PlayerState| s.id == id && s.flags.contains(PlayerFlags::ALIVE);
                if scene.states.iter().any(alive) {
                    round.sums.seconds += dt;
                }
            }
        }
        for event in events {
            match event {
                GameEvent::MatchReset => self.plays.iter_mut().for_each(Play::start_over),
                GameEvent::PhaseChanged(info) => {
                    self.clock = (info.phase == Phase::Playing).then_some(0.0);
                    self.round = info.round;
                    if info.phase == Phase::Playing {
                        // Some may have missed the end of the last one.
                        self.plays.iter_mut().for_each(|p| p.round = None);
                        for &(slot, id) in scene.locals {
                            let fights = scene.roster.get(&id).is_some_and(|r| !r.spectator);
                            self.plays[slot].round = fights.then(Round::default);
                        }
                    }
                }
                GameEvent::CardPicked { id, card, .. } => {
                    for &(slot, _) in scene.locals.iter().filter(|l| l.1 == *id) {
                        if scene.roster.get(id).is_some_and(|me| casual(scene, me)) {
                            continue;
                        }
                        book.seats[slot].cards.entry(card.0).or_default().picked += 1;
                    }
                }
                // `PhaseChanged` comes first, so the clock has stopped.
                GameEvent::RoundEnded { winner, team, scores, .. } => {
                    for &(slot, id) in scene.locals {
                        let Some(me) = scene.roster.get(&id) else { continue };
                        let won = *winner == Some(id) || (team.is_some() && me.team == *team);
                        let rival = |s: &(PlayerId, u8)| {
                            let foe = scene.roster.get(&s.0).is_some_and(|r| foes(me, r));
                            foe && s.1 + 1 == scene.points_to_win
                        };
                        self.plays[slot].cornered |= scores.iter().any(rival);
                        self.round_over(&mut book.seats[slot], scene, slot, me, won, &mut news);
                    }
                }
                GameEvent::MatchEnded { standings, teams, cut_short: false } => {
                    for &(slot, id) in scene.locals {
                        let Some(me) = scene.roster.get(&id) else { continue };
                        let record = &mut book.seats[slot];
                        let place = if me.spectator {
                            // Either they won it before they went to watch, or they gave up.
                            (me.score >= scene.points_to_win).then_some(0)
                        } else if teams.is_empty() {
                            standings.iter().position(|s| s.id == id)
                        } else {
                            teams.iter().position(|t| Some(t.team) == me.team)
                        };
                        let of = if teams.is_empty() { standings.len() } else { teams.len() };
                        match place {
                            Some(place) => {
                                let place = (place, of as u8);
                                self.match_over(record, scene, slot, me, place, &mut news);
                            }
                            None => {
                                self.give_up(record, slot, Some(me), scene.points_to_win);
                            }
                        }
                    }
                }
                // Whoever goes now does not give up anything.
                GameEvent::MatchEnded { .. } => {
                    self.plays.iter_mut().for_each(Play::start_over);
                }
                event => self.deed(book, scene, event),
            }
        }
        for (slot, event) in private {
            if let GameEvent::CardOffered(offer) = event {
                for card in &offer.cards {
                    book.seats[*slot].cards.entry(card.0).or_default().seen += 1;
                }
            }
        }
        let locals: BTreeSet<usize> = scene.locals.iter().map(|l| l.0).collect();
        // Not in the middle of a fight, when nobody has eyes for it.
        if self.clock.is_none() && !(events.is_empty() && private.is_empty()) {
            for slot in locals {
                for goal in book.seats[slot].collect() {
                    self.plays[slot].goals.push(goal);
                    news.push((slot, News::Unlocked(goal)));
                }
            }
        }
        for &(slot, id) in scene.locals {
            if let Some(me) = scene.roster.get(&id) {
                self.plays[slot].known = Known::new(self.round, me);
            }
        }
        // By now it is known what the match has unlocked.
        for (slot, item) in &mut news {
            if let News::MatchOver(summary) = item {
                summary.goals = self.plays[*slot].goals.clone();
            }
        }
        news
    }

    /// Something that somebody did or suffered while fighting.
    fn deed(&mut self, book: &mut Book, scene: &Scene, event: &GameEvent) {
        let mut mine = |id: &PlayerId, f: &mut dyn FnMut(&mut Round, &mut Record)| {
            for &(slot, _) in scene.locals.iter().filter(|l| l.1 == *id) {
                if let Some(round) = &mut self.plays[slot].round {
                    f(round, &mut book.seats[slot]);
                }
            }
        };
        let feat = |id: &PlayerId, record: &mut Record, name: &str| {
            if scene.roster.get(id).is_some_and(|me| !casual(scene, me)) {
                *record.feats.entry(name.into()).or_default() += 1;
            }
        };
        // Hurting one's own team is nothing to be proud of.
        let foe = |a: &PlayerId, b: &PlayerId| match (scene.roster.get(a), scene.roster.get(b)) {
            (Some(x), Some(y)) => foes(x, y),
            _ => a != b,
        };
        match event {
            GameEvent::ShotFired { id, pellets, .. } => {
                mine(id, &mut |r, _| r.sums.shots += *pellets as u32);
            }
            GameEvent::Damaged { id, source, kind, amount, .. } => {
                mine(id, &mut |r, _| r.hurt |= *amount > 0);
                if let Some(source) = source.filter(|s| foe(s, id)) {
                    mine(&source, &mut |r, _| {
                        r.sums.damage += *amount as u64;
                        r.sums.hits += (*kind == DamageKind::Bullet) as u32;
                    });
                }
            }
            GameEvent::Died { id, killer, .. } => {
                let blunder = killer.is_none_or(|k| k == *id);
                mine(id, &mut |r, _| {
                    r.sums.deaths += 1;
                    r.sums.blunders += blunder as u32;
                });
                if let Some(killer) = killer.filter(|k| foe(k, id)) {
                    mine(&killer, &mut |r, _| r.sums.kills += 1);
                }
            }
            GameEvent::Jumped { id, kind: JumpKind::Wall, .. } => {
                mine(id, &mut |_, record| feat(id, record, "wall_jumps"));
            }
            GameEvent::PulseUsed { id, .. } => {
                mine(id, &mut |_, record| feat(id, record, "pulses"))
            }
            _ => {}
        }
    }

    fn round_over(
        &mut self,
        record: &mut Record,
        scene: &Scene,
        slot: usize,
        me: &RosterEntry,
        won: bool,
        news: &mut Vec<(usize, News)>,
    ) {
        let play = &mut self.plays[slot];
        let Some(Round { mut sums, hurt, length }) = play.round.take() else { return };
        sums.rounds = 1;
        sums.round_wins = won as u32;
        play.sums.add(&sums);
        if casual(scene, me) {
            play.casual += 1;
            record.easy.add(&sums);
            return;
        }
        record.ranked.add(&sums);
        let map = record.maps.entry(scene.map.into()).or_default();
        add(map, won);
        let mut feats = vec![];
        if sums.kills >= 3 {
            feats.push("triple");
        }
        if won {
            for card in me.cards.iter().collect::<BTreeSet<_>>() {
                record.cards.entry(card.0).or_default().won += 1;
            }
            let state = scene.states.iter().find(|s| s.id == me.id);
            let barely = |s: &&PlayerState| (1..=5).contains(&s.hp) && s.max_hp > 20;
            if state.filter(barely).is_some() {
                feats.push("close");
            }
            // Weapons do no harm there.
            if scene.mode != Mode::HotPotato {
                if !hurt {
                    feats.push("flawless");
                }
                if sums.shots == 0 {
                    feats.push("pacifist");
                }
            }
            if length < 8.0 {
                feats.push("fast");
            }
        }
        for feat in feats {
            *record.feats.entry(feat.into()).or_default() += 1;
        }
        let best = &mut record.best;
        let mut broken = vec![];
        let seconds = length as f32;
        if won && (best.fastest == 0.0 || seconds < best.fastest) {
            if best.fastest > 0.0 {
                broken.push(format!("Fastest round: {seconds:.1} s"));
            }
            best.fastest = seconds.max(0.1);
        }
        if sums.kills > best.kills {
            if best.kills > 0 {
                broken.push(format!("{} knock-outs in one round", sums.kills));
            }
            best.kills = sums.kills;
        }
        play.bests.extend(broken.iter().cloned());
        news.extend(broken.into_iter().map(|b| (slot, News::Best(b))));
    }

    fn match_over(
        &mut self,
        record: &mut Record,
        scene: &Scene,
        slot: usize,
        me: &RosterEntry,
        (place, players): (usize, u8),
        news: &mut Vec<(usize, News)>,
    ) {
        let play = &mut self.plays[slot];
        if play.sums.rounds == 0 {
            return; // Has not taken part.
        }
        let (won, easy) = (place == 0, play.easy(scene.points_to_win));
        let outcome = Totals { matches: 1, wins: won as u32, ..Default::default() };
        play.sums.add(&outcome);
        let mut broken = vec![];
        if easy {
            record.easy.add(&outcome);
        } else {
            record.ranked.add(&outcome);
            add(record.modes.entry(mode_key(scene.mode)).or_default(), won);
            record.streak = if won { record.streak + 1 } else { 0 };
            let best = &mut record.best;
            let mut beat = |best: &mut u32, now: u32, text: String| {
                if now > *best {
                    if *best > 0 {
                        broken.push(text);
                    }
                    *best = now;
                }
            };
            beat(&mut best.streak, record.streak, format!("{} wins in a row", record.streak));
            let cards = me.cards.len() as u32;
            beat(&mut best.cards, cards, format!("{cards} cards in one match"));
            let damage = play.sums.damage as u32;
            beat(&mut best.damage, damage, format!("{damage} damage in one match"));

            let expert = |r: &RosterEntry| foes(me, r) && r.bot_level == Some(BotLevel::Expert);
            let sharp = play.sums.shots >= 30 && play.sums.accuracy() >= 0.5;
            for (feat, done) in [
                ("couch", scene.locals.len() > 1),
                ("online", scene.online),
                ("sharp", sharp),
                ("comeback", won && play.cornered),
                ("teams", won && me.team.is_some()),
                ("expert", won && scene.roster.values().any(expert)),
            ] {
                if done {
                    *record.feats.entry(feat.into()).or_default() += 1;
                }
            }
        }
        play.bests.extend(broken.iter().cloned());
        news.extend(broken.into_iter().map(|b| (slot, News::Best(b))));
        let entry = Match {
            when: scene.now,
            mode: mode_key(scene.mode),
            map: map_key(scene.map),
            place: place as u8 + 1,
            players,
            kills: play.sums.kills.min(u16::MAX as u32) as u16,
            easy,
            cards: me.cards.clone(),
        };
        record.recent.insert(0, entry.clone());
        record.recent.truncate(super::RECENT);
        let summary = Summary {
            sums: play.sums,
            entry,
            ranked: !easy,
            bests: play.bests.clone(),
            goals: vec![],
        };
        news.push((slot, News::MatchOver(Box::new(summary))));
        // In case the next one begins without a `MatchReset`.
        (play.sums, play.casual) = Default::default();
    }
}

fn add(tally: &mut Tally, won: bool) {
    tally.played += 1;
    tally.won += won as u32;
}

fn foes(a: &RosterEntry, b: &RosterEntry) -> bool {
    a.id != b.id && !b.spectator && (a.team.is_none() || a.team != b.team)
}

/// A match for fewer points is over before it has begun.
const FAIR_POINTS: u8 = 3;

/// Whether a round is only for fun: it is counted apart, and unlocks nothing. That is so when there
/// is nobody but beginner bots to beat, when the match takes fewer than [`FAIR_POINTS`], when one
/// hit is enough, and on maps from the workshop, which can be made to win by themselves. (Cards one
/// has been offered are known from then on, wherever that was.)
fn casual(scene: &Scene, me: &RosterEntry) -> bool {
    let mut foes = scene.roster.values().filter(|r| foes(me, r)).peekable();
    let easy = foes.peek().is_some() && foes.all(|r| r.bot_level == Some(BotLevel::Beginner));
    easy || !scene.fair || scene.points_to_win < FAIR_POINTS
}

#[cfg(test)]
mod tests {
    use super::*;
    use tumblefire_core::Vec2;
    use tumblefire_core::cards::CardId;
    use tumblefire_core::protocol::PlayerLook;
    use tumblefire_core::room::{Room, RoomConfig};

    struct Table {
        rec: Recorder,
        book: Book,
        roster: BTreeMap<PlayerId, RosterEntry>,
        states: Vec<PlayerState>,
        mode: Mode,
        points: u8,
        fair: bool,
    }

    fn at() -> (QVec, QAngle) {
        (QVec::from(Vec2::ZERO), QAngle::from(0.0))
    }
    fn died(id: PlayerId, killer: Option<PlayerId>) -> GameEvent {
        let (pos, dir) = at();
        GameEvent::Died { id, killer, cause: DamageKind::Bullet, pos, dir, respawn_ticks: None }
    }
    fn hurt(id: PlayerId, source: PlayerId, amount: u16) -> GameEvent {
        let (pos, dir) = at();
        let kind = DamageKind::Bullet;
        GameEvent::Damaged { id, source: Some(source), kind, amount, pos, dir }
    }
    fn shot(id: PlayerId, pellets: u8) -> GameEvent {
        let (pos, dir) = at();
        GameEvent::ShotFired { id, pos, dir, kind: BulletFlags::empty(), pellets }
    }
    fn phase(phase: Phase) -> GameEvent {
        GameEvent::PhaseChanged(PhaseInfo { phase, ..Default::default() })
    }
    fn round_end(winner: PlayerId, scores: &[(PlayerId, u8)]) -> GameEvent {
        let scores = scores.to_vec();
        GameEvent::RoundEnded { winner: Some(winner), scores, team: None, team_scores: vec![] }
    }
    fn match_end(order: &[PlayerId]) -> GameEvent {
        let standing = |&id: &PlayerId| Standing { id, score: 0, kills: 0, deaths: 0, damage: 0 };
        let standings = order.iter().map(standing).collect();
        GameEvent::MatchEnded { standings, teams: vec![], cut_short: false }
    }

    impl Table {
        /// Seats 0 and 1 are players 1 and 2; 3 is a bot.
        fn new(level: BotLevel) -> Self {
            let entry =
                |id: PlayerId| RosterEntry::new(id, format!("P{id}"), PlayerLook::default());
            let mut roster: BTreeMap<_, _> = [1, 2, 3].map(|id| (id, entry(id))).into();
            let bot = roster.get_mut(&3).unwrap();
            (bot.bot, bot.bot_level) = (true, Some(level));
            let (rec, book) = Default::default();
            Self {
                rec,
                book,
                roster,
                states: vec![],
                mode: Mode::LastStanding,
                points: 3,
                fair: true,
            }
        }
        fn play(&mut self, seats: usize, events: &[GameEvent], dt: f64) -> Vec<(usize, News)> {
            let scene = Scene {
                locals: &[(0, 1), (1, 2)][..seats],
                roster: &self.roster,
                states: &self.states,
                map: "somewhere",
                mode: self.mode,
                points_to_win: self.points,
                fair: self.fair,
                online: false,
                now: 1000,
            };
            self.rec.observe(&mut self.book, &scene, events, &[], dt)
        }
    }

    #[test]
    fn a_match_on_the_couch() {
        let mut t = Table::new(BotLevel::Medium);
        t.roster.get_mut(&1).unwrap().cards = vec![CardId(4), CardId(4), CardId(7)];
        t.play(2, &[phase(Phase::Playing)], 0.0);
        let fight = [
            shot(1, 3),
            hurt(3, 1, 40),
            hurt(1, 1, 9),
            GameEvent::PulseUsed { id: 2, pos: at().0, radius: QLen::from(1.0) },
            died(3, Some(1)),
            died(2, Some(2)),
        ];
        t.play(2, &fight, 9.0);
        let news =
            t.play(2, &[phase(Phase::RoundEnd), round_end(1, &[(1, 1), (2, 0), (3, 2)])], 0.1);
        let titles: Vec<_> = news
            .iter()
            .filter_map(|n| if let News::Unlocked(g) = &n.1 { Some((n.0, g.title)) } else { None })
            .collect();
        // Player 1 has shot themselves in the foot, so "untouched" is not among them.
        assert_eq!(titles, [(0, "Last one bouncing")]);
        let [a, b, ..] = &t.book.seats;
        let r = a.ranked;
        assert_eq!((r.rounds, r.round_wins, r.kills, r.deaths), (1, 1, 1, 0));
        assert_eq!((r.shots, r.hits, r.damage, r.blunders), (3, 1, 40, 0));
        assert_eq!((a.card(CardId(4)).won, a.card(CardId(7)).won), (1, 1), "once, not per stack");
        assert_eq!(a.maps["somewhere"], Tally { played: 1, won: 1 });
        assert_eq!((b.ranked.deaths, b.ranked.blunders, b.feat("pulses")), (1, 1, 1));
        assert_eq!((b.ranked.round_wins, b.maps["somewhere"].won), (0, 0));

        // What happens between rounds does not count.
        t.play(2, &[died(1, None), shot(2, 1)], 3.0);
        assert_eq!(t.book.seats[0].ranked.deaths, 0);

        let news = t.play(2, &[phase(Phase::MatchEnd), match_end(&[1, 3, 2])], 0.1);
        let over = |slot| {
            news.iter().find_map(|n| match &n.1 {
                News::MatchOver(s) if n.0 == slot => Some(s.clone()),
                _ => None,
            })
        };
        let (first, last) = (over(0).unwrap(), over(1).unwrap());
        assert_eq!((first.entry.place, last.entry.place, last.entry.players), (1, 3, 3));
        assert!(first.goals.iter().any(|g| g.title == "Winner"));
        assert!(first.goals.iter().any(|g| g.title == "Comeback"), "the bot had 2 of 3");
        assert_eq!(first.sums.kills, 1);
        let a = &t.book.seats[0];
        assert_eq!((a.streak, a.best.streak, a.feat("couch")), (1, 1, 1));
        assert_eq!(a.modes["LastStanding"], Tally { played: 1, won: 1 });
        assert_eq!(a.recent.len(), 1);
    }

    #[test]
    fn beating_beginners_is_counted_apart() {
        let mut t = Table::new(BotLevel::Beginner);
        t.play(1, &[phase(Phase::Playing)], 0.0);
        t.roster.remove(&2);
        t.play(1, &[died(3, Some(1))], 2.0);
        t.play(1, &[phase(Phase::RoundEnd), round_end(1, &[(1, 3), (3, 0)])], 0.0);
        t.play(1, &[phase(Phase::MatchEnd), match_end(&[1, 3])], 0.0);
        let a = &t.book.seats[0];
        assert_eq!(a.ranked, Totals::default());
        assert_eq!((a.easy.wins, a.easy.kills, a.easy.round_wins), (1, 1, 1));
        assert!(a.unlocked.is_empty() && a.maps.is_empty() && a.streak == 0);
        assert!(a.recent[0].easy);
    }

    #[test]
    fn matches_that_win_themselves_unlock_nothing() {
        for (points, fair, ranked) in
            [(3, true, true), (2, true, false), (1, true, false), (5, false, false)]
        {
            let mut t = Table::new(BotLevel::Expert);
            (t.points, t.fair) = (points, fair);
            t.play(1, &[phase(Phase::Playing)], 0.0);
            let (pos, _) = at();
            let pulse = GameEvent::PulseUsed { id: 1, pos, radius: QLen::from(1.0) };
            t.play(1, &[pulse, died(3, Some(1)), died(2, Some(1))], 2.0);
            let picked = GameEvent::CardPicked { id: 1, card: CardId(4), auto: false };
            t.play(1, &[phase(Phase::RoundEnd), round_end(1, &[]), picked], 0.0);
            // A map of one's own for all but the last round does not help.
            t.fair = true;
            t.play(1, &[phase(Phase::MatchEnd), match_end(&[1, 2, 3])], 0.0);
            let a = &t.book.seats[0];
            assert_eq!((a.ranked.wins, a.easy.wins), (ranked as u32, !ranked as u32));
            assert_eq!(a.unlocked.is_empty(), !ranked);
            assert_eq!(
                (a.feat("pulses"), a.card(CardId(4)).picked),
                (ranked as u32, ranked as u32)
            );
            assert_eq!(a.recent[0].easy, !ranked, "it is remembered anyway");
        }
    }

    #[test]
    fn feats_need_the_right_circumstances() {
        let state =
            |hp| PlayerState { id: 1, hp, max_hp: 100, flags: PlayerFlags::ALIVE, ..blank() };
        for (mode, hp, close, flawless) in
            [(Mode::LastStanding, 4, 1, 1), (Mode::HotPotato, 6, 0, 0)]
        {
            let mut t = Table::new(BotLevel::Easy);
            (t.mode, t.states) = (mode, vec![state(hp)]);
            t.play(1, &[phase(Phase::Playing)], 0.0);
            t.play(1, &[died(3, Some(1)), died(2, Some(1)), died(3, Some(1))], 7.0);
            t.play(1, &[phase(Phase::RoundEnd), round_end(1, &[])], 0.0);
            let a = &t.book.seats[0];
            assert_eq!((a.feat("close"), a.feat("flawless")), (close, flawless), "{mode:?}");
            assert_eq!((a.feat("triple"), a.feat("fast"), a.best.kills), (1, 1, 3));
            assert_eq!(a.best.fastest, 7.0);
        }
    }

    fn blank() -> PlayerState {
        PlayerState {
            id: 0,
            flags: PlayerFlags::empty(),
            pos: at().0,
            vel: QVel::from(Vec2::ZERO),
            rot: at().1,
            aim: at().1,
            radius: QLen::from(0.5),
            hp: 100,
            max_hp: 100,
            ammo: 1,
            max_ammo: 1,
            reload: QFrac::default(),
            pulse_cooldown: QFrac::default(),
            status: StatusFlags::empty(),
        }
    }

    #[test]
    fn joining_late_or_resyncing_skips_the_round() {
        let mut t = Table::new(BotLevel::Hard);
        t.play(1, &[died(3, Some(1)), phase(Phase::RoundEnd), round_end(1, &[])], 1.0);
        assert_eq!(t.book.seats[0].ranked, Totals::default());
        t.play(1, &[phase(Phase::Playing), shot(1, 1)], 1.0);
        t.rec.resync();
        t.play(1, &[phase(Phase::RoundEnd), round_end(1, &[]), match_end(&[1, 3])], 1.0);
        assert_eq!(t.book.seats[0].ranked, Totals::default());
    }

    /// The connection fails when somebody needs only one more point, and is back right away.
    #[test]
    fn a_real_room_lets_the_match_go_on() {
        let config = RoomConfig { bot_fill: 3, seed: 5, ..Default::default() };
        let mut room = Room::new(config);
        let look = PlayerLook::default();
        let me = room.join("Me", look).unwrap();
        let (mut rec, mut book) = <(Recorder, Book)>::default();
        let mut token = None;
        let mut view = crate::view::View::new(room.welcome_for(me));
        let (mut rounds, mut ticks) = (0, 0);
        loop {
            ticks += 1;
            assert!(ticks < 60 * 60 * 30, "the match does not end");
            room.tick();
            for msg in room.drain_outbox(me) {
                match msg {
                    ServerMsg::Welcome(w) => {
                        rec.welcome(0, &w, true);
                        assert!(token.is_none_or(|t| t == w.rejoin));
                        token = Some(w.rejoin);
                        view = crate::view::View::new(*w);
                    }
                    ServerMsg::Events(batch) => view.push_events(batch),
                    _ => {}
                }
            }
            view.push_snapshot(room.snapshot_for(me));
            let events = view.advance(1.0 / 60.0, None);
            let points_to_win = view.room.points_to_win;
            let scene = Scene {
                locals: &[(0, me)],
                roster: &view.roster,
                states: &[],
                map: "x",
                mode: Mode::LastStanding,
                points_to_win,
                fair: true,
                online: true,
                now: 0,
            };
            rec.observe(&mut book, &scene, &events, &[], 1.0 / 60.0);
            rounds += events.iter().any(|e| matches!(e, GameEvent::RoundEnded { .. })) as u32;
            if events.iter().any(|e| matches!(e, GameEvent::MatchEnded { .. })) {
                break;
            }
            let close = view.roster.values().any(|r| r.score + 1 == points_to_win);
            let fighting = room.welcome_for(me).phase.phase == Phase::Playing;
            if close && fighting && rec.clock.is_some() && room.knows(token.unwrap()) {
                if room.haunted() || rec.plays[0].round.is_none() {
                    continue; // has been done
                }
                room.leave(me);
                assert_eq!(room.join_as("Me", look, token), Ok(me));
            }
        }
        let a = &book.seats[0];
        assert_eq!((a.ranked.matches, a.recent.len(), a.feat("online")), (1, 1, 1));
        assert!(a.ranked.rounds >= 1 && a.ranked.rounds < rounds, "it was not a reconnect");
    }

    fn team_end(order: &[PlayerId], teams: &[u8]) -> GameEvent {
        let GameEvent::MatchEnded { standings, .. } = match_end(order) else { unreachable!() };
        let team = |&team: &u8| TeamStanding { team, score: 0, kills: 0, damage: 0 };
        let teams = teams.iter().map(team).collect();
        GameEvent::MatchEnded { standings, teams, cut_short: false }
    }

    impl Table {
        /// Seat 0 enters a room.
        fn enter(&mut self, token: u128, round: u16) {
            let mut room = Room::new(RoomConfig::default());
            let id = room.join("P1", PlayerLook::default()).unwrap();
            let mut w = room.welcome_for(id);
            (w.you, w.rejoin, w.phase.round) = (1, RejoinToken(token), round);
            w.roster = self.roster.values().cloned().collect();
            self.rec.welcome(0, &w, true);
        }
        fn round(&mut self, n: u16, winner: PlayerId) {
            let info = PhaseInfo { phase: Phase::Playing, round: n, ticks_left: None };
            self.play(1, &[GameEvent::PhaseChanged(info), shot(1, 1), died(3, Some(1))], 1.0);
            let me = self.roster.get_mut(&1).unwrap();
            me.kills += 1;
            me.score += (winner == 1) as u8;
            let info = PhaseInfo { phase: Phase::RoundEnd, ..info };
            self.play(1, &[GameEvent::PhaseChanged(info), round_end(winner, &[])], 0.0);
        }
    }

    /// Two each, and the connection fails in the last round, which goes on without us.
    #[test]
    fn a_match_goes_on_after_a_reconnect() {
        for (token, round, counts) in [(7, 5, true), (8, 5, false), (7, 2, false)] {
            let mut t = Table::new(BotLevel::Medium);
            t.enter(7, 0);
            for (n, winner) in [(1, 1), (2, 3), (3, 1), (4, 3)] {
                t.round(n, winner);
            }
            let info = PhaseInfo { phase: Phase::Playing, round: 5, ticks_left: None };
            t.play(1, &[GameEvent::PhaseChanged(info), shot(1, 9)], 1.0);
            // Somebody else's token, or an earlier round: this is another match.
            t.enter(token, round);
            t.play(1, &[phase(Phase::RoundEnd), round_end(1, &[]), match_end(&[1, 3])], 1.0);
            let a = &t.book.seats[0];
            assert_eq!((a.ranked.matches, a.streak), (counts as u32, counts as u32));
            assert_eq!((a.ranked.rounds, a.ranked.kills), (4, 4), "without the last one");
            assert_eq!(a.recent.first().map(|m| m.kills), counts.then_some(4));
        }
        // The next match may have come to the same round, but not with fewer knock-outs.
        let mut t = Table::new(BotLevel::Medium);
        t.enter(7, 0);
        t.round(1, 3);
        t.roster.get_mut(&1).unwrap().kills = 0;
        t.enter(7, 1);
        t.play(1, &[match_end(&[3, 1])], 0.0);
        assert!(t.book.seats[0].recent.is_empty());
    }

    #[test]
    fn teams_are_ranked_among_teams() {
        let mut t = Table::new(BotLevel::Medium);
        for (id, team) in [(1, 0), (2, 1), (3, 1)] {
            t.roster.get_mut(&id).unwrap().team = Some(team);
        }
        t.round(1, 3);
        t.play(1, &[team_end(&[2, 3, 1], &[1, 0])], 0.0);
        let m = &t.book.seats[0].recent[0];
        assert_eq!((m.place, m.players), (2, 2));
    }

    /// In a row means without running away in between.
    #[test]
    fn giving_up_ends_a_streak() {
        let points = 3;
        for (rounds, level, score, streak) in [
            (2, BotLevel::Medium, 1, 0),
            // Has not taken part, or it would not have counted.
            (0, BotLevel::Medium, 0, 4),
            (2, BotLevel::Beginner, 1, 4),
            // Has just won.
            (3, BotLevel::Medium, 3, 4),
        ] {
            for watch in [false, true] {
                let mut t = Table::new(level);
                t.roster.remove(&2);
                t.book.seats[0].streak = 4;
                for n in 0..rounds {
                    t.round(n + 1, if (n as u8) < score { 1 } else { 3 });
                }
                let me = t.roster.get_mut(&1).unwrap();
                assert_eq!(me.score, score);
                if !watch {
                    let me = me.clone();
                    t.rec.give_up(&mut t.book.seats[0], 0, Some(&me), points);
                    assert_eq!(t.book.seats[0].streak, streak, "{rounds} {level:?}");
                    // Only once.
                    t.book.seats[0].streak = 9;
                    t.rec.give_up(&mut t.book.seats[0], 0, Some(&me), points);
                    assert_eq!(t.book.seats[0].streak, 9);
                    continue;
                }
                // Watching how it ends is no better, unless it has been won already.
                me.spectator = true;
                t.play(1, &[match_end(&[3])], 0.0);
                let a = &t.book.seats[0];
                let won = score == points;
                assert_eq!(a.streak, streak + won as u32, "{rounds} {level:?}");
                assert_eq!(a.recent.len(), won as usize);
            }
        }
        // The host has changed the rules: nobody has lost, so there is nothing to run away from.
        let mut t = Table::new(BotLevel::Medium);
        t.book.seats[0].streak = 4;
        t.round(1, 3);
        let GameEvent::MatchEnded { standings, teams, .. } = match_end(&[1, 3]) else { return };
        t.play(1, &[GameEvent::MatchEnded { standings, teams, cut_short: true }], 0.0);
        let me = t.roster[&1].clone();
        assert!(!t.rec.give_up(&mut t.book.seats[0], 0, Some(&me), points));
        assert_eq!(t.book.seats[0].streak, 4);
    }

    /// The numbers agree with what a real room says about a whole match.
    #[test]
    fn agrees_with_a_real_match() {
        let mut room = Room::new(RoomConfig { bot_fill: 4, seed: 5, ..Default::default() });
        let me = room.join("Me", PlayerLook::default()).unwrap();
        let welcome = room.welcome_for(me);
        let mut pilot = tumblefire_core::bots::Autopilot::new(&welcome, BotLevel::Expert, 3);
        let mut view = crate::view::View::new(welcome);
        let (mut rec, mut book) = <(Recorder, Book)>::default();
        let mut offers = 0;
        for _ in 0..60 * 60 * 20 {
            for msg in pilot.act() {
                room.handle_msg(me, msg);
            }
            room.tick();
            let mut private = vec![];
            for msg in room.drain_outbox(me) {
                pilot.observe(&msg);
                if let ServerMsg::Events(mut batch) = msg {
                    let mine =
                        batch.events.extract_if(.., |e| matches!(e, GameEvent::CardOffered(_)));
                    private.extend(mine.map(|e| (0, e)));
                    view.push_events(batch);
                }
            }
            offers += private.len();
            let snapshot = room.snapshot_for(me);
            pilot.observe(&ServerMsg::Snapshot(snapshot.clone()));
            view.push_snapshot(snapshot);
            let events = view.advance(1.0 / 60.0, None);
            let scene = Scene {
                locals: &[(0, me)],
                roster: &view.roster,
                states: &[],
                map: "x",
                mode: Mode::LastStanding,
                points_to_win: view.room.points_to_win,
                fair: true,
                online: false,
                now: 0,
            };
            let news = rec.observe(&mut book, &scene, &events, &private, 1.0 / 60.0);
            if let Some(GameEvent::MatchEnded { standings, .. }) =
                events.iter().find(|e| matches!(e, GameEvent::MatchEnded { .. }))
            {
                let place = standings.iter().position(|s| s.id == me).unwrap();
                let mine = standings[place];
                let a = &book.seats[0];
                assert_eq!(a.ranked.kills, mine.kills as u32);
                assert_eq!(a.ranked.deaths, mine.deaths as u32);
                assert_eq!(a.ranked.round_wins, mine.score as u32);
                assert_eq!((a.recent[0].place as usize, a.ranked.matches), (place + 1, 1));
                let off = a.ranked.damage as i64 - mine.damage as i64;
                assert!(off.abs() <= 2 + mine.damage as i64 / 20, "{off} of {}", mine.damage);
                assert!(a.ranked.shots > 0, "no shots");
                // Whoever wins a round gets no card.
                let lost = a.ranked.rounds - a.ranked.round_wins;
                assert!(offers > 0 || lost <= 1, "lost {lost} without an offer");
                let picked: u32 = a.cards.values().map(|c| c.picked).sum();
                let seen: u32 = a.cards.values().map(|c| c.seen).sum();
                assert!(picked as usize == a.recent[0].cards.len() && seen >= 3 * picked);
                assert!(news.iter().any(|n| matches!(n.1, News::MatchOver(_))));
                return;
            }
        }
        panic!("the match does not end");
    }
}
