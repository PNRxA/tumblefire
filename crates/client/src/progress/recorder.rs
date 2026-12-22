//! Turns what happens in a room into statistics. Follows the events that are being shown, for
//! everybody on the couch at once.

use super::goals::Goal;
use super::{Book, Match, Record, Tally, Totals, mode_key};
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
}

#[derive(Default)]
pub struct Recorder {
    plays: [Play; SEATS],
    /// Seconds in the current round; `None` between rounds.
    clock: Option<f64>,
}

impl Recorder {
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
                GameEvent::MatchReset => self.plays = Default::default(),
                GameEvent::PhaseChanged(info) => {
                    self.clock = (info.phase == Phase::Playing).then_some(0.0);
                    if info.phase == Phase::Playing {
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
                        let mut place = standings.iter().position(|s| s.id == id);
                        if !teams.is_empty() {
                            place = teams.iter().position(|t| Some(t.team) == me.team);
                        }
                        if let Some(place) = place {
                            let record = &mut book.seats[slot];
                            let players = standings.len() as u8;
                            self.match_over(record, scene, slot, me, (place, players), &mut news);
                        }
                    }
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
        // Not just by how it ended: the others may have been replaced, and the rules changed.
        let short = scene.points_to_win < FAIR_POINTS;
        let (won, easy) = (place == 0, short || play.casual * 2 > play.sums.rounds);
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
            map: scene.map.into(),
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
