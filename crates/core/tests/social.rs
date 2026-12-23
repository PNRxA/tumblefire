//! Watching, chatting, voting, and clients that keep up with all of it.

mod common;

use common::{Game, config, timing};
use std::collections::BTreeMap;
use tumblefire_core::protocol::*;
use tumblefire_core::room::{Guest, JoinError, Room, RoomConfig, Timing};
use tumblefire_core::ticks;

fn spectator(g: &mut Game) -> PlayerId {
    let guest = Guest { name: "S".into(), spectate: true, ..Default::default() };
    let id = g.room.admit(guest).unwrap();
    g.ids.push(id);
    id
}

fn refusal(g: &mut Game, id: PlayerId, msg: ClientMsg) -> Option<String> {
    g.collect();
    g.room.handle_msg(id, msg);
    let mut why = None;
    for m in g.room.drain_outbox(id) {
        match m {
            ServerMsg::Error { message, .. } => why = Some(message),
            ServerMsg::Events(b) => g.log.entry(id).or_default().extend(b.events),
            _ => {}
        }
    }
    why
}

#[test]
fn spectators_only_watch() {
    let mut g = Game::new(config(0), 2);
    let a = g.ids[0];
    let s = spectator(&mut g);
    assert!(g.entry(s).spectator);
    g.until(Phase::Playing);
    let snapshot = g.room.snapshot_for(s);
    assert_eq!(snapshot.players.len(), 2);
    assert!(snapshot.own.is_none());
    // Nor do they count.
    g.finish_round(Some(a));
    g.until(Phase::CardPick);
    g.tick();
    assert!(g.last_offer(s).is_none());
    g.pick(g.ids[1], 0);
    g.run(0.3);
    assert_eq!(g.phase(), Phase::Countdown);
    let scores = g.log[&s].iter().find_map(|e| match e {
        GameEvent::RoundEnded { scores, .. } => Some(scores.len()),
        _ => None,
    });
    assert_eq!(scores, Some(2));
    // Changing over waits for the end of the round.
    g.until(Phase::Playing);
    g.room.handle_msg(s, ClientMsg::SetSpectating(false));
    g.run(0.2);
    assert!(g.entry(s).spectator);
    g.finish_round(None);
    assert!(!g.entry(s).spectator);
    g.until(Phase::Playing);
    assert!(g.state(s).alive());
    // And back.
    g.finish_round(None);
    g.room.handle_msg(s, ClientMsg::SetSpectating(true));
    assert!(g.entry(s).spectator);
    g.until(Phase::Playing);
    assert_eq!(g.room.snapshot_for(s).players.len(), 2);
}

#[test]
fn a_seat_for_everybody_who_watches() {
    let mut g = Game::new(RoomConfig { max_players: 2, ..config(0) }, 2);
    let watch = || Guest { spectate: true, ..Default::default() };
    for _ in 0..MAX_SPECTATORS {
        g.room.admit(watch()).unwrap();
    }
    assert_eq!(g.room.admit(watch()), Err(JoinError::Full));
    let s = g.room.roster().find(|r| r.spectator).unwrap().id;
    let play = ClientMsg::SetSpectating(false);
    assert_eq!(refusal(&mut g, s, play.clone()).as_deref(), Some("the room is full"));
    let a = g.ids[0];
    let why = refusal(&mut g, a, ClientMsg::SetSpectating(true));
    assert_eq!(why.as_deref(), Some("there are too many spectators"));
    g.room.leave(g.ids[1]);
    assert_eq!(refusal(&mut g, s, play), None);
    assert!(!g.entry(s).spectator);
    // Nor by coming back as somebody else; and nobody loses their place by trying.
    let watching = g.room.roster().find(|r| r.spectator).unwrap().id;
    let token = Some(g.room.welcome_for(watching).rejoin);
    assert_eq!(g.room.admit(Guest { token, ..Default::default() }), Err(JoinError::Full));
    assert!(g.entry(watching).spectator);
    let summary = g.room.summary();
    assert_eq!((summary.humans, summary.spectators as usize), (2, MAX_SPECTATORS - 1));
}

#[test]
fn only_spectators_left() {
    let mut g = Game::new(config(3), 1);
    let s = spectator(&mut g);
    let host = |g: &Game| g.room.host();
    assert_eq!(host(&g), Some(g.ids[0]));
    g.until(Phase::Playing);
    g.room.leave(g.ids[0]);
    g.tick();
    assert_eq!((host(&g), g.room.player_count(), g.room.human_count()), (Some(s), 0, 1));
    assert_eq!(g.seen(s, |e| *e == GameEvent::HostChanged { id: s }), 1);
    g.run(5.0);
}

#[test]
fn chatting() {
    let mut g = Game::new(config(0), 2);
    let (a, b) = (g.ids[0], g.ids[1]);
    for preset in [3, 4, 5] {
        g.room.handle_msg(a, ClientMsg::Chat(preset));
    }
    g.run(2.0);
    g.room.handle_msg(a, ClientMsg::Chat(6));
    g.room.handle_msg(b, ClientMsg::Chat(7));
    g.tick();
    let said: Vec<(PlayerId, u8)> = g.log[&b]
        .iter()
        .filter_map(|e| match e {
            GameEvent::Chat { id, preset } => Some((*id, *preset)),
            _ => None,
        })
        .collect();
    assert_eq!(said, [(a, 3), (a, 6), (b, 7)]);
    assert!(refusal(&mut g, a, ClientMsg::Chat(CHAT_PRESETS.len() as u8)).is_some());
}

#[test]
fn a_private_host_decides_alone() {
    let mut g = Game::new(RoomConfig { private: true, ..config(0) }, 3);
    let (a, b, c) = (g.ids[0], g.ids[1], g.ids[2]);
    let kick = ClientMsg::Kick { target: c };
    assert!(refusal(&mut g, b, kick.clone()).is_some());
    assert!(refusal(&mut g, a, ClientMsg::CallVote { target: c }).is_some());
    assert!(refusal(&mut g, a, ClientMsg::Kick { target: a }).is_some());
    let token = g.room.welcome_for(c).rejoin;
    assert_eq!(refusal(&mut g, a, kick), None);
    let removed = g.room.take_removed();
    assert_eq!((removed.len(), removed[0].0), (1, c));
    assert!(g.room.roster().all(|r| r.id != c));
    let back = g.room.join_as("H", PlayerLook::default(), Some(token));
    assert_eq!(back, Err(JoinError::Barred));
    g.run(timing().ban);
    assert!(g.room.join_as("H", PlayerLook::default(), Some(token)).is_ok());

    // Not after opening the room to strangers.
    let mut s = g.room.settings().clone();
    s.public = true;
    g.room.handle_msg(a, ClientMsg::SetSettings(Box::new(s)));
    assert!(refusal(&mut g, a, ClientMsg::Kick { target: b }).is_some());
    // And going private does not make a public room one's own.
    let mut g = Game::new(config(0), 2);
    let mut s = g.room.settings().clone();
    s.public = false;
    let (a, b) = (g.ids[0], g.ids[1]);
    g.room.handle_msg(a, ClientMsg::SetSettings(Box::new(s)));
    assert!(refusal(&mut g, a, ClientMsg::Kick { target: b }).is_some());
}

fn results(g: &Game, id: PlayerId) -> Vec<VoteResult> {
    let result = |e: &GameEvent| match e {
        GameEvent::VoteEnded { result, .. } => Some(*result),
        _ => None,
    };
    g.log.get(&id).map_or(vec![], |l| l.iter().filter_map(result).collect())
}

fn vote_config() -> RoomConfig {
    RoomConfig { timing: Timing { vote: 3.0, vote_cooldown: 10.0, ..timing() }, ..config(6) }
}

#[test]
fn votes() {
    let mut g = Game::new(vote_config(), 4);
    let (a, b, c, d) = (g.ids[0], g.ids[1], g.ids[2], g.ids[3]);
    let s = spectator(&mut g);
    let call = |target| ClientMsg::CallVote { target };
    let bot = g.room.roster().find(|r| r.bot).unwrap().id;
    assert!(refusal(&mut g, a, call(bot)).is_some());
    assert!(refusal(&mut g, a, call(a)).is_some());
    assert!(refusal(&mut g, s, call(a)).is_some());
    assert!(refusal(&mut g, a, ClientMsg::CastVote { yes: true }).is_some());

    // Fails as soon as it cannot pass any more: 3 of 4 are needed.
    assert_eq!(refusal(&mut g, a, call(d)), None);
    assert!(refusal(&mut g, b, call(c)).is_some(), "one at a time");
    assert!(refusal(&mut g, s, ClientMsg::CastVote { yes: true }).is_some());
    g.room.handle_msg(d, ClientMsg::CastVote { yes: false });
    g.room.handle_msg(b, ClientMsg::CastVote { yes: false });
    g.tick();
    assert_eq!(results(&g, c), [VoteResult::Failed]);
    let progress: Vec<(u8, u8, u8)> = g.log[&c]
        .iter()
        .filter_map(|e| match e {
            GameEvent::VoteProgress { yes, no, needed } => Some((*yes, *no, *needed)),
            _ => None,
        })
        .collect();
    assert_eq!(progress, [(1, 0, 3), (1, 1, 3), (1, 2, 3)]);
    assert!(refusal(&mut g, a, call(d)).unwrap().contains("wait 10 seconds"));

    // Times out.
    assert_eq!(refusal(&mut g, b, call(d)), None);
    g.run(3.1);
    assert_eq!(results(&g, c).last(), Some(&VoteResult::TimedOut));

    // Passes, and whoever joins meanwhile hears of it.
    assert_eq!(refusal(&mut g, c, call(d)), None);
    let e = g.join();
    g.tick();
    assert_eq!(g.seen(e, |e| matches!(e, GameEvent::VoteStarted { .. })), 1);
    g.room.handle_msg(a, ClientMsg::CastVote { yes: false });
    for id in [a, b] {
        g.room.handle_msg(id, ClientMsg::CastVote { yes: true });
    }
    g.tick();
    assert_eq!(results(&g, c).last(), Some(&VoteResult::Passed));
    assert_eq!(g.room.take_removed()[0].0, d);
    assert!(g.room.roster().all(|r| r.id != d));
}

#[test]
fn votes_when_people_leave() {
    // The target.
    let mut g = Game::new(vote_config(), 4);
    let (a, b, c, d) = (g.ids[0], g.ids[1], g.ids[2], g.ids[3]);
    let call = |target| ClientMsg::CallVote { target };
    g.room.handle_msg(a, call(d));
    g.room.leave(d);
    g.tick();
    assert_eq!(results(&g, b), [], "they could be back at any moment");
    g.run(3.1);
    assert_eq!(results(&g, b), [VoteResult::TargetLeft]);
    // The caller, which leaves it to the others; that they called it counts even if they return.
    assert_eq!(refusal(&mut g, a, call(c)), None);
    let token = g.room.welcome_for(a).rejoin;
    let e = g.join();
    g.room.leave(a);
    g.tick();
    assert_eq!(results(&g, b).len(), 1);
    g.room.handle_msg(b, ClientMsg::CastVote { yes: true });
    g.room.handle_msg(e, ClientMsg::CastVote { yes: true });
    g.tick();
    assert_eq!(results(&g, b).last(), Some(&VoteResult::Passed));
    g.room.join_as("H", PlayerLook::default(), Some(token)).unwrap();
    assert!(refusal(&mut g, a, call(b)).unwrap().starts_with("wait"));
    // Too many.
    assert_eq!(refusal(&mut g, b, call(e)), None);
    g.room.leave(a);
    g.tick();
    assert_eq!(results(&g, b).last(), Some(&VoteResult::Cancelled));
    assert!(refusal(&mut g, b, call(e)).unwrap().contains("at least 3"));
}

/// Neither leaving for a moment nor watching gets anybody out of it, not even among three.
#[test]
fn nobody_dodges_a_vote() {
    for others in [2, 3] {
        for way in ["back", "gone", "watching"] {
            let mut g = Game::new(vote_config(), others + 1);
            let (a, d) = (g.ids[0], g.ids[others]);
            let token = g.room.welcome_for(d).rejoin;
            assert_eq!(refusal(&mut g, a, ClientMsg::CallVote { target: d }), None);
            if way == "watching" {
                g.room.handle_msg(d, ClientMsg::SetSpectating(true));
                assert!(g.entry(d).spectator);
            } else {
                g.room.leave(d);
            }
            g.run(0.5);
            if way == "back" {
                g.room.join_as("H", PlayerLook::default(), Some(token)).unwrap();
                g.tick();
            }
            assert_eq!(results(&g, a), []);
            let voters = g.ids[1..others].to_vec();
            for id in voters {
                assert_eq!(refusal(&mut g, id, ClientMsg::CastVote { yes: true }), None);
            }
            g.tick();
            assert_eq!(results(&g, a), [VoteResult::Passed], "{way}");
            assert_eq!(g.room.take_removed()[0].0, d);
            assert!(g.room.roster().all(|r| r.id != d) && !g.room.knows(token));
            let back = g.room.join_as("H", PlayerLook::default(), Some(token));
            assert_eq!(back, Err(JoinError::Barred));
        }
    }
}

/// Those who are away can be back at any moment, so they can be removed as well.
#[test]
fn being_away_is_no_way_out() {
    for by_vote in [false, true] {
        for spectate in [false, true] {
            let mut g = Game::new(RoomConfig { private: !by_vote, ..vote_config() }, 3);
            let (a, b, c) = (g.ids[0], g.ids[1], g.ids[2]);
            if spectate {
                watch(&mut g, c, true);
                let d = g.join();
                assert_ne!(d, c);
            }
            let token = g.room.welcome_for(c).rejoin;
            g.room.leave(c);
            g.tick();
            if by_vote {
                assert_eq!(refusal(&mut g, a, ClientMsg::CallVote { target: c }), None);
                assert!(refusal(&mut g, a, ClientMsg::CastVote { yes: true }).is_none());
                assert_eq!(results(&g, a), [], "one of three is not enough");
                assert_eq!(refusal(&mut g, b, ClientMsg::CastVote { yes: true }), None);
            } else {
                assert_eq!(refusal(&mut g, a, ClientMsg::Kick { target: c }), None);
            }
            g.tick();
            assert_eq!(g.room.take_removed()[0].0, c);
            let back = g.room.join_as("H", PlayerLook::default(), Some(token));
            assert_eq!(back, Err(JoinError::Barred));
            // Once is enough, and nobody else has gone.
            for msg in [ClientMsg::Kick { target: c }, ClientMsg::CallVote { target: c }] {
                assert!(refusal(&mut g, a, msg).is_some());
            }
            assert_eq!(g.room.take_removed(), []);
        }
    }
}

fn watch(g: &mut Game, id: PlayerId, watch: bool) {
    g.room.handle_msg(id, ClientMsg::SetSpectating(watch));
    g.tick();
    assert_eq!(g.entry(id).spectator, watch);
}

/// Going back and forth between playing and watching is no way to get more cards, or others.
#[test]
fn watching_for_a_moment_yields_no_cards() {
    let timing = Timing { card_pick: 8.0, ..timing() };
    let mut g = Game::new(RoomConfig { timing, ..config(0) }, 4);
    let (a, b, c, d) = (g.ids[0], g.ids[1], g.ids[2], g.ids[3]);
    let s = spectator(&mut g);
    g.finish_round(Some(a));
    g.until(Phase::CardPick);
    g.tick();
    let offer = g.last_offer(c).unwrap();
    g.pick(b, 0);
    for _ in 0..5 {
        for id in [a, b, c] {
            watch(&mut g, id, true);
            g.run(0.05);
            watch(&mut g, id, false);
        }
    }
    assert!(g.last_offer(a).is_none(), "the winner of the round");
    assert_eq!(g.seen(b, |e| matches!(e, GameEvent::CardOffered(_))), 1);
    let again = g.last_offer(c).unwrap();
    assert_eq!((again.offer_id, again.cards), (offer.offer_id, offer.cards.clone()));
    // Nor is leaving in between.
    let token = g.room.welcome_for(b).rejoin;
    g.room.leave(b);
    let guest = Guest { token: Some(token), spectate: true, ..Default::default() };
    assert_eq!(g.room.admit(guest), Ok(b));
    watch(&mut g, b, false);
    assert_eq!(g.seen(b, |e| matches!(e, GameEvent::CardOffered(_))), 1);

    // Too late for a pick of the usual kind.
    g.run(4.0);
    for _ in 0..3 {
        for id in [a, b, c] {
            watch(&mut g, id, true);
            watch(&mut g, id, false);
        }
    }
    let late = g.last_offer(c).unwrap();
    assert_eq!((late.catch_up, late.more, late.cards), (true, 0, offer.cards));
    g.pick(c, 0);
    g.pick(d, 0);
    g.run(0.5);
    assert_eq!(g.phase(), Phase::Countdown);
    let cards = |g: &Game| [a, b, c, d].map(|id| g.entry(id).cards.len());
    assert_eq!(cards(&g), [0, 1, 1, 1]);

    // Two rounds missed, two cards to pick. Whoever has never played gets what others have.
    g.finish_round(Some(a));
    watch(&mut g, b, true);
    for _ in 0..2 {
        g.until(Phase::CardPick);
        g.tick();
        g.pick(c, 0);
        g.pick(d, 0);
        g.finish_round(Some(a));
    }
    watch(&mut g, b, false);
    watch(&mut g, s, false);
    for (id, owed) in [(b, 2), (s, 3)] {
        for _ in 0..owed {
            g.pick(id, 0);
        }
        watch(&mut g, id, true);
        watch(&mut g, id, false);
        assert_eq!(g.entry(id).cards.len(), 3);
        assert_eq!(g.last_offer(id).unwrap().more, 0);
    }
}

/// A match between two survives one of them having a look from outside.
#[test]
fn watching_for_a_moment_keeps_the_match() {
    for patient in [true, false] {
        let mut g = Game::new(config(0), 2);
        let (a, b) = (g.ids[0], g.ids[1]);
        g.finish_round(Some(b));
        g.until(Phase::CardPick);
        g.tick();
        g.pick(a, 0);
        watch(&mut g, a, true);
        g.run(if patient { 20.0 } else { timing().rejoin_grace });
        assert_eq!(g.phase(), Phase::Warmup);
        watch(&mut g, a, false);
        g.until(Phase::Countdown);
        let now = (g.entry(a).cards.len(), g.entry(b).score, g.room.phase().round);
        assert_eq!(now, if patient { (1, 1, 2) } else { (0, 0, 1) });
    }
}

/// Whoever has won the match is at the top, whatever they do while it is being celebrated.
#[test]
fn winners_stay_winners() {
    let ways = ["wish", "watch", "kick", "leave", "return", "goal"];
    for (way, teams) in ways.into_iter().flat_map(|w| [(w, 0), (w, 2)]) {
        let config = RoomConfig { points_to_win: 1, private: true, teams, ..config(0) };
        let mut g = Game::new(config, 4);
        g.until(Phase::Playing);
        let (host, b) = (g.ids[0], g.ids[1]);
        let team = g.entry(b).team;
        let token = g.room.welcome_for(b).rejoin;
        let watching = ClientMsg::SetSpectating(true);
        if way == "wish" {
            g.room.handle_msg(b, watching.clone());
        }
        let before = g.entry(b).deaths;
        g.finish_round(Some(b));
        match way {
            "watch" => g.room.handle_msg(b, watching),
            "kick" => g.room.handle_msg(host, ClientMsg::Kick { target: b }),
            "leave" | "return" => g.room.leave(b),
            "goal" => {
                let mut s = g.room.settings().clone();
                s.points_to_win = 5;
                g.room.handle_msg(host, ClientMsg::SetSettings(Box::new(s)));
            }
            _ => {}
        }
        g.tick();
        if way == "return" {
            g.room.join_as("H", PlayerLook::default(), Some(token)).unwrap();
        }
        g.until(Phase::MatchEnd);
        g.tick();
        let end = g.log[&host].iter().find_map(|e| match e {
            GameEvent::MatchEnded { standings, teams, cut_short } => {
                Some((standings.clone(), teams.clone(), *cut_short))
            }
            _ => None,
        });
        let (standings, sides, cut_short) = end.expect("an end");
        let place = standings.iter().position(|s| s.id == b).expect("among them");
        assert!(place <= (teams > 0) as usize, "{way}: {standings:?}");
        assert_eq!((standings[place].score, standings[place].deaths), (1, before), "{way}");
        assert_eq!((standings.len(), cut_short), (4, false), "{way}");
        assert_eq!(sides.first().map(|t| (Some(t.team), t.score)), team.map(|t| (Some(t), 1)));
    }
}

/// The state a client has to keep, fed with nothing but messages.
struct Mirror {
    roster: BTreeMap<PlayerId, RosterEntry>,
    settings: RoomSettings,
    setup: RoundSetup,
    team_scores: Vec<u8>,
    phase: Phase,
    host: Option<PlayerId>,
    map: String,
}

impl Mirror {
    fn new(w: Welcome) -> Self {
        Self {
            roster: w.roster.into_iter().map(|r| (r.id, r)).collect(),
            settings: *w.settings,
            setup: w.setup,
            team_scores: w.team_scores,
            phase: w.phase.phase,
            host: w.host,
            map: w.map.def.name,
        }
    }

    fn apply(&mut self, event: GameEvent) {
        match event {
            GameEvent::PlayerJoined(r) | GameEvent::RosterUpdated(r) => {
                self.roster.insert(r.id, r);
            }
            GameEvent::PlayerLeft { id } => {
                self.roster.remove(&id).expect("only known players leave");
            }
            GameEvent::CardPicked { id, card, .. } => {
                self.roster.get_mut(&id).unwrap().cards.push(card);
            }
            GameEvent::RoundEnded { scores, team_scores, .. } => {
                for (id, score) in scores {
                    self.roster.get_mut(&id).unwrap().score = score;
                }
                self.team_scores = team_scores;
            }
            GameEvent::MatchReset => {
                self.team_scores.fill(0);
                for r in self.roster.values_mut() {
                    (r.score, r.kills, r.deaths) = (0, 0, 0);
                    r.cards.clear();
                }
            }
            GameEvent::RoundSetup(setup) => {
                if self.team_scores.len() != setup.teams as usize {
                    self.team_scores = vec![0; setup.teams as usize];
                }
                self.setup = *setup;
            }
            GameEvent::SettingsChanged(s) => self.settings = *s,
            GameEvent::PhaseChanged(p) => self.phase = p.phase,
            GameEvent::HostChanged { id } => self.host = Some(id),
            GameEvent::MapChanged(m) => self.map = m.def.name.clone(),
            _ => {}
        }
    }
}

/// People and bots come, go, watch, vote and change everything they can, at random. Whoever
/// follows the messages ends up with the truth.
#[test]
fn churn() {
    use rand::{RngExt, SeedableRng, rngs::StdRng, seq::IndexedRandom};
    let minutes: f32 = std::env::var("SOAK_MINUTES").map_or(4.0, |m| m.parse().unwrap());
    for seed in 0..5 {
        let mut rng = StdRng::seed_from_u64(seed);
        let timing = Timing { ban: 5.0, vote: 5.0, vote_cooldown: 1.0, ..timing() };
        let private = seed % 2 == 1;
        let mut room =
            Room::new(RoomConfig { points_to_win: 2, seed, timing, private, ..config(4) });
        let mut mirrors: BTreeMap<PlayerId, Option<Mirror>> = BTreeMap::new();
        let mut tokens = vec![];
        let mut last = (Phase::Warmup, 0);
        for tick in 0..ticks(minutes * 60.0) {
            if rng.random_bool(0.005) {
                let token = tokens.choose(&mut rng).copied().filter(|_| rng.random_bool(0.5));
                let spectate = rng.random_bool(0.2);
                let guest = Guest { name: "H".into(), token, spectate, ..Default::default() };
                if let Ok(id) = room.admit(guest) {
                    tokens.push(room.welcome_for(id).rejoin);
                    mirrors.insert(id, None);
                }
            }
            if rng.random_bool(0.003) && !mirrors.is_empty() {
                let id = *mirrors.keys().nth(rng.random_range(0..mirrors.len())).unwrap();
                room.leave(id);
                mirrors.remove(&id);
            }
            if rng.random_bool(0.03) && !mirrors.is_empty() {
                let host = room.host().filter(|_| rng.random_bool(0.6));
                let any = *mirrors.keys().nth(rng.random_range(0..mirrors.len())).unwrap();
                let ids: Vec<PlayerId> = room.roster().map(|r| r.id).collect();
                let target = *ids.choose(&mut rng).unwrap();
                let level = *BotLevel::ALL.choose(&mut rng).unwrap();
                let team = rng.random_bool(0.5).then(|| rng.random_range(0..4));
                let msg = match rng.random_range(0..13) {
                    0 | 1 => {
                        let mut s = room.settings().clone();
                        match rng.random_range(0..8) {
                            0 => s.mode = *Mode::ALL.choose(&mut rng).unwrap(),
                            1 => s.teams = [0, 2, 3, 4][rng.random_range(0..4)],
                            2 => s.mutators = Mutators::from_bits_truncate(rng.random()),
                            3 => s.max_players = rng.random_range(2..=8),
                            4 => s.points_to_win = rng.random_range(1..4),
                            5 => s.friendly_fire = rng.random(),
                            6 => s.public = rng.random(),
                            _ => s.bot_level = Some(level),
                        }
                        ClientMsg::SetSettings(Box::new(s))
                    }
                    2 => ClientMsg::AddBot { level, team },
                    3 => ClientMsg::RemoveBot { id: target },
                    4 => ClientMsg::SetBot { id: target, level, team },
                    5 => ClientMsg::SetTeam { team: team.unwrap_or(0) },
                    6 => ClientMsg::ShuffleTeams,
                    7 => ClientMsg::SetSpectating(rng.random()),
                    8 => ClientMsg::Chat(rng.random_range(0..20)),
                    9 => ClientMsg::CallVote { target },
                    10 => ClientMsg::CastVote { yes: rng.random() },
                    11 => ClientMsg::SetBotFill(rng.random_range(0..9)),
                    _ => ClientMsg::Kick { target },
                };
                room.handle_msg(host.unwrap_or(any), msg);
            }
            room.tick();
            for (id, why) in room.take_removed() {
                assert!(!why.is_empty());
                mirrors.remove(&id).expect("only people are removed");
            }
            for (&id, mirror) in &mut mirrors {
                for msg in room.drain_outbox(id) {
                    match (msg, &mut *mirror) {
                        (ServerMsg::Welcome(w), _) => *mirror = Some(Mirror::new(*w)),
                        (ServerMsg::Events(batch), Some(m)) => {
                            batch.events.into_iter().for_each(|e| m.apply(e));
                        }
                        (ServerMsg::Error { code, .. }, _) => {
                            assert_eq!(code, ErrorCode::BadRequest);
                        }
                        (m, _) => panic!("before Welcome: {m:?}"),
                    }
                }
                let mirror = mirror.as_ref().expect("a Welcome");
                let truth: Vec<&RosterEntry> = room.roster().collect();
                assert_eq!(mirror.roster.values().collect::<Vec<_>>(), truth);
                assert_eq!(mirror.phase, room.phase().phase);
                assert_eq!(mirror.settings, *room.settings());
                assert_eq!(mirror.setup, *room.setup());
                assert_eq!(mirror.team_scores, room.welcome_for(id).team_scores);
                assert_eq!(mirror.host, room.host());
                assert_eq!(mirror.map, room.sim().map().def.name);
            }
            // The room as a whole makes sense.
            let players: Vec<&RosterEntry> = room.roster().filter(|r| !r.spectator).collect();
            assert!(players.len() <= 8);
            let teams = room.setup().teams;
            for r in room.roster() {
                assert_eq!(r.team.is_some(), teams > 0 && !r.spectator, "{r:?}");
                assert!(r.team.is_none_or(|t| t < teams));
                let blob = room.sim().blobs().contains_key(&r.id);
                assert_eq!(blob, !r.spectator, "{r:?}");
            }
            if room.human_count() > 0 {
                if room.phase().phase != last.0 || room.phase().phase == Phase::Warmup {
                    last = (room.phase().phase, tick);
                }
                assert!(tick - last.1 < ticks(150.0), "stuck in {:?}", room.phase());
            } else {
                last.1 = tick;
            }
        }
    }
}
