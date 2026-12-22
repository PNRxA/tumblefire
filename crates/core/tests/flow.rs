//! The match flow, seen from the outside: join, tick, read the outbox.

use std::collections::BTreeMap;
use tumblefire_core::cards::{self, CardId};
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;
use tumblefire_core::room::{Room, RoomConfig, Timing};
use tumblefire_core::stats::Stats;
use tumblefire_core::ticks;

/// Short enough to wait for, long enough to do something in between.
fn timing() -> Timing {
    Timing {
        warmup_grace: 0.2,
        countdown: 0.5,
        round_end: 0.5,
        card_pick: 6.0,
        card_pick_linger: 0.1,
        match_end: 1.0,
        catch_up_pick: 5.0,
        bot_pick: (0.1, 0.5),
        ..Default::default()
    }
}

fn config(bot_fill: u8) -> RoomConfig {
    RoomConfig { bot_fill, timing: timing(), ..Default::default() }
}

struct Game {
    room: Room,
    ids: Vec<PlayerId>,
    /// Everything each human was sent, in order.
    log: BTreeMap<PlayerId, Vec<GameEvent>>,
}

impl Game {
    fn new(config: RoomConfig, humans: usize) -> Self {
        let mut game = Self { room: Room::new(config), ids: vec![], log: BTreeMap::new() };
        for _ in 0..humans {
            game.join();
        }
        game
    }

    fn join(&mut self) -> PlayerId {
        let id = self.room.join("H", PlayerLook::default()).unwrap();
        self.ids.push(id);
        id
    }

    fn collect(&mut self) {
        for &id in &self.ids {
            for msg in self.room.drain_outbox(id) {
                if let ServerMsg::Events(batch) = msg {
                    self.log.entry(id).or_default().extend(batch.events);
                }
            }
        }
    }

    fn tick(&mut self) {
        self.room.tick();
        self.collect();
    }

    fn run(&mut self, seconds: f32) {
        (0..ticks(seconds)).for_each(|_| self.tick());
    }

    fn until(&mut self, phase: Phase) {
        self.until_or(phase, |_| {});
    }

    /// Ticks until the phase starts, calling `each` before every tick.
    fn until_or(&mut self, phase: Phase, mut each: impl FnMut(&mut Self)) {
        for _ in 0..ticks(300.0) {
            if self.phase() == phase {
                return;
            }
            each(self);
            self.tick();
        }
        panic!("{phase:?} never came, stuck in {:?}", self.room.phase());
    }

    fn phase(&self) -> Phase {
        self.room.phase().phase
    }

    fn state(&self, id: PlayerId) -> PlayerState {
        let snapshot = self.room.snapshot_for(id);
        snapshot.players.into_iter().find(|p| p.id == id).unwrap()
    }

    fn entry(&self, id: PlayerId) -> &RosterEntry {
        self.room.roster().find(|r| r.id == id).unwrap()
    }

    fn seen(&self, id: PlayerId, f: impl Fn(&GameEvent) -> bool) -> usize {
        self.log.get(&id).map_or(0, |l| l.iter().filter(|e| f(e)).count())
    }

    fn last_offer(&self, id: PlayerId) -> Option<CardOffer> {
        self.log.get(&id)?.iter().rev().find_map(|e| match e {
            GameEvent::CardOffered(o) => Some(o.clone()),
            _ => None,
        })
    }

    fn pick(&mut self, id: PlayerId, index: u8) {
        let offer_id = self.last_offer(id).expect("an offer").offer_id;
        self.room.handle_msg(id, ClientMsg::PickCard { offer_id, index });
        self.tick();
    }

    /// Ends the round in favour of `winner`, or in a draw.
    fn finish_round(&mut self, winner: Option<PlayerId>) {
        self.until(Phase::Playing);
        let losers: Vec<PlayerId> =
            self.room.roster().map(|r| r.id).filter(|&id| Some(id) != winner).collect();
        for id in losers {
            self.room.eliminate(id);
        }
        self.run(0.3);
        assert_eq!(self.phase(), Phase::RoundEnd);
    }
}

/// The match flow events only, by name.
fn outline(events: &[GameEvent]) -> Vec<String> {
    let name = |e: &GameEvent| match e {
        GameEvent::PhaseChanged(p) => Some(format!("{:?}", p.phase)),
        GameEvent::MapChanged(_) => Some("map".into()),
        GameEvent::RoundEnded { .. } => Some("ended".into()),
        GameEvent::PicksStarted { .. } => Some("picks".into()),
        GameEvent::CardOffered(_) => Some("offer".into()),
        GameEvent::CardPicked { .. } => Some("picked".into()),
        GameEvent::MatchEnded { .. } => Some("standings".into()),
        GameEvent::MatchReset => Some("reset".into()),
        GameEvent::Spawned { kind, .. } => Some(format!("{kind:?}")),
        GameEvent::SuddenDeath => Some("sudden".into()),
        _ => None,
    };
    events.iter().filter_map(name).collect()
}

#[test]
fn a_whole_match_in_order() {
    let mut g = Game::new(RoomConfig { points_to_win: 2, ..config(0) }, 2);
    let (a, b) = (g.ids[0], g.ids[1]);
    assert_eq!(g.phase(), Phase::Warmup);

    g.finish_round(Some(a));
    assert_eq!((g.entry(a).score, g.entry(b).score), (1, 0));
    g.until(Phase::CardPick);
    g.tick();
    // The offer is private and the winner gets none.
    assert!(g.last_offer(a).is_none());
    let offer = g.last_offer(b).unwrap();
    assert!(!offer.catch_up && offer.more == 0);
    assert_eq!(offer.cards.len(), 3);
    assert_eq!(g.seen(a, |e| *e == GameEvent::PicksStarted { pickers: vec![b] }), 1);
    g.pick(b, 1);
    assert_eq!(g.entry(b).cards, [offer.cards[1]]);
    let stats = Stats::from_cards(&[offer.cards[1]]);
    assert_eq!(g.state(b).max_hp, stats.max_hp.ceil() as u16);

    g.finish_round(Some(a));
    g.until(Phase::MatchEnd);
    g.tick();
    let standings = g.log[&b].iter().find_map(|e| match e {
        GameEvent::MatchEnded { standings } => Some(standings.clone()),
        _ => None,
    });
    let order: Vec<_> = standings.unwrap().iter().map(|s| (s.id, s.score, s.deaths)).collect();
    assert_eq!(order, [(a, 2, 0), (b, 0, 2)]);

    g.until(Phase::Countdown);
    assert!(g.room.roster().all(|r| r.score == 0 && r.deaths == 0 && r.cards.is_empty()));
    assert_eq!(g.state(b).max_hp, 100);
    assert_eq!(g.room.phase().round, 1);

    let expected = "DropIn DropIn \
        reset Countdown map RoundStart RoundStart Playing RoundEnd ended \
        CardPick picks offer picked Countdown map RoundStart RoundStart Playing RoundEnd ended \
        MatchEnd standings DropIn reset Countdown map RoundStart RoundStart";
    let seen = outline(&g.log[&b]).join(" ");
    // B joined after A had dropped in.
    assert_eq!(seen, expected.strip_prefix("DropIn ").unwrap());
}

#[test]
fn everybody_is_frozen_during_the_countdown() {
    let map = MapDef {
        half_size: vec2(16.0, 9.0),
        kill_margin: 1.5,
        statics: vec![StaticDef::block(0.0, 8.0, 32.0, 2.0)],
        spawns: vec![vec2(-6.0, 6.4), vec2(0.0, 6.4)],
        ..Default::default()
    };
    let mut g = Game::new(RoomConfig { maps: vec![map], ..config(0) }, 2);
    let a = g.ids[0];
    g.until(Phase::Countdown);
    g.run(0.3);
    let x = g.state(a).pos.get().x;
    let run = InputFrame::new(1, 1.0, Default::default(), Buttons::FIRE);
    g.room.handle_msg(a, ClientMsg::Input(run));
    g.run(0.1);
    assert!(g.state(a).flags.contains(PlayerFlags::FROZEN));
    assert!((g.state(a).pos.get().x - x).abs() < 0.05);
    assert_eq!(g.seen(a, |e| matches!(e, GameEvent::ShotFired { .. })), 0);
    g.until(Phase::Playing);
    g.run(0.2);
    assert!((g.state(a).pos.get().x - x).abs() > 0.3);
}

#[test]
fn a_draw_scores_nobody_and_everybody_picks() {
    let mut g = Game::new(config(0), 3);
    g.finish_round(None);
    let id = g.ids[0];
    assert_eq!(g.seen(id, |e| matches!(e, GameEvent::RoundEnded { winner: None, .. })), 1);
    assert!(g.room.roster().all(|r| r.score == 0));
    g.until(Phase::CardPick);
    g.tick();
    assert_eq!(g.seen(id, |e| *e == GameEvent::PicksStarted { pickers: vec![0, 1, 2] }), 1);
    for id in g.ids.clone() {
        assert_eq!(g.seen(id, |e| matches!(e, GameEvent::CardOffered(_))), 1);
        g.pick(id, 0);
    }
    // All have chosen, so there is no point in waiting for the timer.
    g.run(0.2);
    assert_eq!(g.phase(), Phase::Countdown);
}

#[test]
fn the_timer_picks_for_the_undecided() {
    let mut g = Game::new(config(0), 2);
    let (a, b) = (g.ids[0], g.ids[1]);
    g.finish_round(Some(a));
    g.until(Phase::CardPick);
    g.tick();
    let offer = g.last_offer(b).unwrap();
    // Nonsense is refused and changes nothing.
    for (offer_id, index) in [(offer.offer_id, 3), (offer.offer_id + 1, 0)] {
        g.room.handle_msg(b, ClientMsg::PickCard { offer_id, index });
    }
    g.room.handle_msg(a, ClientMsg::PickCard { offer_id: offer.offer_id, index: 0 });
    let refused = |m: &ServerMsg| matches!(m, ServerMsg::Error { code: ErrorCode::BadRequest, .. });
    assert_eq!(g.room.drain_outbox(b).iter().filter(|m| refused(m)).count(), 2);
    assert_eq!(g.room.drain_outbox(a).iter().filter(|m| refused(m)).count(), 1);
    assert!(g.entry(b).cards.is_empty());

    let start = g.room.sim().tick();
    g.until(Phase::Countdown);
    assert!(g.room.sim().tick() - start >= ticks(5.5));
    assert_eq!(g.entry(b).cards.len(), 1);
    assert!(offer.cards.contains(&g.entry(b).cards[0]));
    assert_eq!(g.seen(a, |e| matches!(e, GameEvent::CardPicked { auto: true, .. })), 1);
}

#[test]
fn stacks_stay_within_limits() {
    let mut g = Game::new(RoomConfig { points_to_win: 255, ..config(0) }, 2);
    let (a, b) = (g.ids[0], g.ids[1]);
    let limit: usize = cards::CARDS.iter().map(|c| c.max_stacks as usize).sum();
    for _ in 0..limit + 2 {
        g.finish_round(Some(a));
        g.until(Phase::CardPick);
        g.tick();
        if g.entry(b).cards.len() < limit {
            let offer = g.last_offer(b).unwrap();
            for card in offer.cards {
                let owned = g.entry(b).cards.iter().filter(|&&c| c == card).count();
                assert!(owned < cards::get(card).unwrap().max_stacks as usize);
            }
            g.pick(b, 0);
        }
    }
    // Somebody who owns everything is no longer asked, and the game goes on.
    assert_eq!(g.entry(b).cards.len(), limit);
    g.until(Phase::Playing);
}

#[test]
fn sudden_death_closes_in_and_ends_the_round() {
    let timing = Timing { sudden_death_after: 1.0, closing: 2.0, ..timing() };
    let mut g = Game::new(RoomConfig { timing, ..config(0) }, 2);
    let a = g.ids[0];
    g.until(Phase::Playing);
    g.run(0.9);
    assert!(g.room.snapshot_for(a).closing.is_zero());
    g.run(1.1);
    let closing = g.room.snapshot_for(a).closing.get();
    assert!((0.3..0.7).contains(&closing), "{closing}");
    assert_eq!(g.seen(a, |e| *e == GameEvent::SuddenDeath), 1);

    // Too late to drop in: watch until the next round.
    let late = g.join();
    g.tick();
    let state = g.state(late);
    assert!(!state.alive() && state.flags.contains(PlayerFlags::WAITING));

    // Nobody does anything, so the arena decides.
    let start = g.room.sim().tick();
    g.until(Phase::RoundEnd);
    assert!(g.room.sim().tick() - start < ticks(30.0));
    assert!(g.room.snapshot_for(a).closing.is_zero());
    g.until(Phase::Playing);
    assert!(g.state(late).alive() && !g.state(late).flags.contains(PlayerFlags::WAITING));
}

/// Exploding on death takes a moment. A winner who does not outlive it has not won.
#[test]
fn a_death_blast_can_turn_victory_into_a_draw() {
    let map = MapDef {
        half_size: vec2(16.0, 9.0),
        kill_margin: 1.5,
        statics: vec![StaticDef::block(0.0, 8.0, 32.0, 2.0)],
        spawns: vec![vec2(-0.6, 6.4), vec2(0.6, 6.4)],
        ..Default::default()
    };
    let explosive = cards::CARDS
        .iter()
        .filter(|c| Stats::from_cards(&[c.id]).death_blast > 0.0)
        .flat_map(|c| vec![c.id; 4]);
    let explosive: Vec<CardId> = explosive.collect();
    let mut g = Game::new(RoomConfig { maps: vec![map], ..config(0) }, 2);
    let (a, b) = (g.ids[0], g.ids[1]);
    g.until(Phase::Playing);
    // Barely alive.
    for card in explosive {
        g.room.grant_card(b, card, false);
    }
    g.room.hurt(a, g.state(a).hp as f32 - 1.0);
    g.room.eliminate(b);
    g.tick();
    assert_eq!(g.phase(), Phase::Playing);
    g.until(Phase::RoundEnd);
    assert_eq!(g.seen(a, |e| matches!(e, GameEvent::RoundEnded { winner: None, .. })), 1);
}

#[test]
fn maps_do_not_repeat_until_all_were_played() {
    let map = |i: usize| {
        let mut map = tumblefire_core::maps::all().remove(0);
        map.name = i.to_string();
        map
    };
    let maps = (0..4).map(map).collect();
    let mut g = Game::new(RoomConfig { maps, points_to_win: 255, ..config(0) }, 2);
    let mut played = vec![g.room.sim().map().def.name.clone()];
    for _ in 0..11 {
        g.finish_round(None);
        played.push(g.room.sim().map().def.name.clone());
    }
    for bag in played.chunks(4) {
        let mut bag = bag.to_vec();
        bag.sort();
        assert_eq!(bag, ["0", "1", "2", "3"], "{played:?}");
    }
    assert!(played.windows(2).all(|w| w[0] != w[1]), "{played:?}");
}

/// Two rounds in, so that the others hold a card or two; then somebody joins in `phase`.
fn join_during(phase: Phase) -> (Game, PlayerId) {
    let mut g = Game::new(config(0), 3);
    for _ in 0..2 {
        g.finish_round(None);
        g.until(Phase::CardPick);
        g.tick();
        for id in g.ids.clone() {
            g.pick(id, 0);
        }
    }
    if matches!(phase, Phase::RoundEnd | Phase::CardPick) {
        g.finish_round(None);
    }
    g.until(phase);
    g.tick();
    let id = g.join();
    g.collect();
    (g, id)
}

#[test]
fn dropping_in_while_playing() {
    let (mut g, id) = join_during(Phase::Playing);
    let state = g.state(id);
    assert!(state.alive() && state.flags.contains(PlayerFlags::SPAWN_SHIELD));
    assert!(state.pos.get().y < -9.0);
    assert_eq!(g.seen(id, |e| matches!(e, GameEvent::Spawned { kind: SpawnKind::DropIn, .. })), 1);

    // Everybody else has two cards; the newcomer may take two whenever they like.
    let first = g.last_offer(id).unwrap();
    assert!(first.catch_up && first.more == 1);
    g.run(1.0);
    assert_eq!(g.phase(), Phase::Playing);
    g.pick(id, 0);
    let second = g.last_offer(id).unwrap();
    assert!(second.catch_up && second.more == 0 && second.offer_id != first.offer_id);
    // The second one is left to the timer.
    g.run(5.2);
    assert_eq!(g.entry(id).cards.len(), 2);
    assert_eq!(g.seen(id, |e| matches!(e, GameEvent::CardPicked { auto: true, .. })), 1);
    assert_eq!(g.seen(id, |e| matches!(e, GameEvent::CardOffered(_))), 2);
    // Nobody else saw the offers.
    let other = g.ids[0];
    assert_eq!(g.seen(other, |e| matches!(e, GameEvent::CardOffered(o) if o.catch_up)), 0);
}

#[test]
fn joining_in_the_countdown() {
    let (mut g, id) = join_during(Phase::Countdown);
    assert!(g.state(id).alive() && g.state(id).flags.contains(PlayerFlags::FROZEN));
    assert_eq!(g.last_offer(id).unwrap().more, 1);
    g.until(Phase::Playing);
    g.tick();
    assert!(!g.state(id).flags.contains(PlayerFlags::FROZEN));
}

#[test]
fn joining_after_the_round() {
    let (mut g, id) = join_during(Phase::RoundEnd);
    assert!(g.state(id).flags.contains(PlayerFlags::WAITING));
    assert_eq!(g.seen(id, |e| matches!(e, GameEvent::RoundEnded { .. })), 1);
    assert!(g.last_offer(id).unwrap().catch_up);
    // The regular offer takes precedence, the catch-up cards come after it.
    g.until(Phase::CardPick);
    g.tick();
    let offer = g.last_offer(id).unwrap();
    assert!(!offer.catch_up && offer.more == 2);
    g.pick(id, 0);
    let offer = g.last_offer(id).unwrap();
    assert!(offer.catch_up && offer.more == 1);
    // Catch-up offers do not hold up the others.
    for other in g.ids.clone().into_iter().filter(|&other| other != id) {
        g.pick(other, 0);
    }
    g.run(0.2);
    assert_eq!(g.phase(), Phase::Countdown);
    assert!(g.state(id).alive());
}

#[test]
fn joining_during_the_card_pick() {
    let (mut g, id) = join_during(Phase::CardPick);
    let offer = g.last_offer(id).unwrap();
    assert!(!offer.catch_up && offer.more == 2);
    g.tick();
    let everybody = g.ids.clone();
    let pickers = GameEvent::PicksStarted { pickers: everybody.clone() };
    assert!(g.ids.iter().all(|&id| g.seen(id, |e| *e == pickers) == 1));
    for id in everybody {
        g.pick(id, 0);
    }
    g.run(0.2);
    assert_eq!(g.phase(), Phase::Countdown);
    g.pick(id, 0);
    g.pick(id, 0);
    assert!(g.room.roster().all(|r| r.cards.len() == 3));
}

#[test]
fn joining_after_the_match() {
    let mut g = Game::new(RoomConfig { points_to_win: 1, ..config(0) }, 2);
    let winner = g.ids[0];
    g.finish_round(Some(winner));
    g.until(Phase::MatchEnd);
    g.tick();
    let id = g.join();
    g.collect();
    assert!(g.state(id).alive());
    let names_winner = |e: &GameEvent| matches!(e, GameEvent::MatchEnded { standings } if standings[0].id == winner);
    assert_eq!(g.seen(id, names_winner), 1);
    assert!(g.last_offer(id).is_none());
    g.until(Phase::Playing);
    assert_eq!(g.room.phase().round, 1);
}

#[test]
fn leaving_ends_the_round_or_the_match() {
    let mut g = Game::new(config(0), 3);
    let (a, b, c) = (g.ids[0], g.ids[1], g.ids[2]);
    g.until(Phase::Playing);
    g.room.eliminate(c);
    g.tick();
    assert_eq!(g.phase(), Phase::Playing);
    g.room.leave(b);
    g.run(0.3);
    // A is the last one standing.
    assert_eq!(g.phase(), Phase::RoundEnd);
    assert_eq!(g.entry(a).score, 1);

    // C never picks; leaving must not hold up the phase, but nobody is left to play against.
    g.until(Phase::CardPick);
    g.tick();
    g.room.leave(c);
    g.tick();
    assert_eq!(g.phase(), Phase::Warmup);
    assert_eq!(g.entry(a).score, 0);
    assert!(g.state(a).alive() && !g.state(a).flags.contains(PlayerFlags::FROZEN));
}

#[test]
fn leaving_during_the_card_pick_does_not_stall() {
    let mut g = Game::new(config(0), 3);
    let (a, b, c) = (g.ids[0], g.ids[1], g.ids[2]);
    g.finish_round(Some(a));
    g.until(Phase::CardPick);
    g.tick();
    g.pick(b, 0);
    g.run(0.3);
    assert_eq!(g.phase(), Phase::CardPick);
    g.room.leave(c);
    g.run(0.2);
    assert_eq!(g.phase(), Phase::Countdown);
}

#[test]
fn leaving_in_every_phase_is_survived() {
    let phases = [
        Phase::Warmup,
        Phase::Countdown,
        Phase::Playing,
        Phase::RoundEnd,
        Phase::CardPick,
        Phase::MatchEnd,
    ];
    for phase in phases {
        for bots in [0, 3] {
            let mut g = Game::new(RoomConfig { points_to_win: 2, ..config(bots) }, 2);
            g.until(phase);
            g.room.leave(g.ids[1]);
            g.run(2.0);
            if bots > 0 {
                g.until(Phase::MatchEnd);
                g.until(Phase::Playing);
            }
            g.room.leave(g.ids[0]);
            g.room.tick();
            assert_eq!(g.room.roster().count(), 0);
            assert_eq!(g.phase(), Phase::Warmup);
            // Good as new.
            let id = g.join();
            assert!(g.state(id).alive());
        }
    }
}

#[test]
fn bots_yield_between_rounds() {
    let mut g = Game::new(config(4), 1);
    let host = g.ids[0];
    let bots = |g: &Game| g.room.roster().filter(|r| r.bot).count();
    assert_eq!(bots(&g), 3);
    g.until(Phase::Playing);
    let alive = |g: &Game| g.room.sim().blobs().values().filter(|b| b.alive()).count();
    let fighting = alive(&g);
    let guest = g.join();
    // Nobody vanishes in the middle of a fight...
    assert_eq!((bots(&g), alive(&g)), (3, fighting + 1));
    // ...but a dead bot goes at once.
    let bot = g.room.roster().find(|r| r.bot).unwrap().id;
    g.room.eliminate(bot);
    g.tick();
    assert_eq!(bots(&g), 2);

    // When the guest leaves, a bot takes over, from the next round on.
    g.room.leave(guest);
    g.ids.pop();
    assert_eq!(bots(&g), 3);
    g.tick();
    let state = g.room.snapshot_for(host);
    assert_eq!(state.players.iter().filter(|p| p.flags.contains(PlayerFlags::WAITING)).count(), 1);
    g.finish_round(Some(host));
    g.until(Phase::Playing);
    assert_eq!(alive(&g), 4);
}

#[test]
fn only_the_host_sets_the_bots() {
    let mut g = Game::new(config(0), 2);
    let (a, b) = (g.ids[0], g.ids[1]);
    g.room.handle_msg(b, ClientMsg::SetBotFill(5));
    assert_eq!(g.room.roster().count(), 2);
    g.room.handle_msg(a, ClientMsg::SetBotFill(5));
    assert_eq!(g.room.roster().count(), 5);
    g.room.handle_msg(a, ClientMsg::SetBotFill(200));
    assert_eq!(g.room.config().bot_fill, 7);
    g.tick();
    assert_eq!(g.seen(b, |e| *e == GameEvent::BotFillChanged(7)), 1);
    // The next in line takes over.
    g.room.leave(a);
    g.room.handle_msg(b, ClientMsg::SetBotFill(0));
    g.until(Phase::Warmup);
    assert_eq!(g.room.roster().count(), 1);
}

#[test]
fn bots_play_whole_matches() {
    let mut room = Room::new(RoomConfig { attract: true, points_to_win: 3, seed: 7, ..config(4) });
    let (mut matches, mut kills, mut picks) = (0, 0, 0);
    for _ in 0..ticks(20.0 * 60.0) {
        room.tick();
        for event in room.last_events() {
            match event {
                GameEvent::MatchEnded { standings } => {
                    matches += 1;
                    assert_eq!(standings[0].score, 3);
                    assert!(standings[1..].iter().all(|s| s.score < 3));
                    assert!(standings.iter().map(|s| s.damage).sum::<u32>() > 0);
                }
                GameEvent::Died { killer: Some(_), .. } => kills += 1,
                GameEvent::CardPicked { auto, .. } => {
                    assert!(!auto, "bots decide in time");
                    picks += 1;
                }
                _ => {}
            }
        }
        if matches == 2 {
            break;
        }
    }
    assert_eq!(matches, 2);
    assert!(kills > 10 && picks > 6, "{kills} kills, {picks} picks");
}

/// Half an hour with a full house, one member of which never reads or says anything.
#[test]
fn soak() {
    let mut room = Room::new(RoomConfig { bot_fill: 8, seed: 3, ..Default::default() });
    let me = room.join("Statue", PlayerLook::default()).unwrap();
    let (mut changed, mut phase, mut rounds) = (0, room.phase().phase, 0);
    for tick in 0..ticks(30.0 * 60.0) {
        room.tick();
        if room.phase().phase != phase {
            phase = room.phase().phase;
            changed = tick;
            rounds += (phase == Phase::RoundEnd) as u32;
        }
        assert!(tick - changed < ticks(100.0), "stuck in {phase:?}");
        for (&id, blob) in room.sim().blobs() {
            let pos = room.sim().blob_pos(id).unwrap();
            assert!(pos.x.is_finite() && pos.y.is_finite() && blob.hp().is_finite());
            assert!(pos.length() < 100.0, "{pos:?}");
        }
        if tick % 600 == 0 {
            let snapshot = room.snapshot_for(me);
            assert_eq!(snapshot.players.len(), 8);
            assert!(snapshot.bullets.len() < 1000);
        }
    }
    assert!(rounds > 20, "{rounds} rounds");
    // What the statue missed boils down to a fresh start.
    let missed = room.drain_outbox(me);
    assert!(missed.len() <= 1024, "{} messages", missed.len());
    assert!(matches!(missed[0], ServerMsg::Welcome(_)));
}

/// People and bots come and go at random; clients that only follow events end up with the truth.
#[test]
fn churn_keeps_clients_in_sync() {
    use rand::{RngExt, SeedableRng, rngs::StdRng};
    struct Mirror {
        roster: BTreeMap<PlayerId, RosterEntry>,
        phase: Phase,
    }
    let mut rng = StdRng::seed_from_u64(11);
    let config = RoomConfig { points_to_win: 2, seed: 5, ..config(4) };
    let mut room = Room::new(config);
    let mut mirrors: BTreeMap<PlayerId, Mirror> = BTreeMap::new();
    for _ in 0..ticks(15.0 * 60.0) {
        if rng.random_bool(0.004)
            && let Ok(id) = room.join("H", PlayerLook::default())
        {
            mirrors.insert(id, Mirror { roster: BTreeMap::new(), phase: Phase::Warmup });
        }
        if rng.random_bool(0.004) && !mirrors.is_empty() {
            let id = *mirrors.keys().nth(rng.random_range(0..mirrors.len())).unwrap();
            room.leave(id);
            mirrors.remove(&id);
        }
        room.tick();
        for (&id, mirror) in &mut mirrors {
            for msg in room.drain_outbox(id) {
                match msg {
                    ServerMsg::Welcome(w) => {
                        mirror.roster = w.roster.into_iter().map(|r| (r.id, r)).collect();
                        mirror.phase = w.phase.phase;
                    }
                    ServerMsg::Events(batch) => {
                        batch.events.into_iter().for_each(|e| match e {
                            GameEvent::PlayerJoined(r) | GameEvent::RosterUpdated(r) => {
                                mirror.roster.insert(r.id, r);
                            }
                            GameEvent::PlayerLeft { id } => {
                                mirror.roster.remove(&id).expect("only known players leave");
                            }
                            GameEvent::CardPicked { id, card, .. } => {
                                mirror.roster.get_mut(&id).unwrap().cards.push(card);
                            }
                            GameEvent::RoundEnded { scores, .. } => {
                                for (id, score) in scores {
                                    mirror.roster.get_mut(&id).unwrap().score = score;
                                }
                            }
                            GameEvent::MatchReset => mirror.roster.values_mut().for_each(|r| {
                                (r.score, r.kills, r.deaths) = (0, 0, 0);
                                r.cards.clear();
                            }),
                            GameEvent::PhaseChanged(p) => mirror.phase = p.phase,
                            _ => {}
                        });
                    }
                    _ => {}
                }
            }
            let truth: Vec<&RosterEntry> = room.roster().collect();
            assert_eq!(mirror.roster.values().collect::<Vec<_>>(), truth);
            assert_eq!(mirror.phase, room.phase().phase);
        }
    }
}

#[test]
fn a_new_card_works_at_once() {
    let mut g = Game::new(config(0), 2);
    g.until(Phase::Playing);
    let id = g.ids[0];
    let max_hp = |c: &cards::CardDef| Stats::from_cards(&[c.id]).max_hp;
    let card: CardId =
        cards::CARDS.iter().find(|c| max_hp(c) > 100.0).expect("some card adds health").id;
    g.room.grant_card(id, card, false);
    assert!(g.state(id).alive() && g.state(id).max_hp > 100);
}

/// Every map with piles of random cards, far more than a match would hand out.
/// `SOAK_MINUTES` sets the simulated time per map.
#[test]
fn every_map_survives_random_cards() {
    use rand::{RngExt, SeedableRng, rngs::StdRng};
    let minutes: f32 = std::env::var("SOAK_MINUTES").map_or(2.0, |m| m.parse().unwrap());
    let mut rng = StdRng::seed_from_u64(99);
    for map in tumblefire_core::maps::all() {
        let name = map.name.clone();
        let config = RoomConfig { maps: vec![map], attract: true, seed: rng.random(), ..config(8) };
        let mut room = Room::new(config);
        let (mut phase, mut changed, mut rounds) = (Phase::Warmup, 0, 0);
        for tick in 0..ticks(minutes * 60.0) {
            room.tick();
            if room.phase().phase != phase {
                (phase, changed) = (room.phase().phase, tick);
                rounds += (phase == Phase::RoundEnd) as u32;
                if phase == Phase::Countdown {
                    let ids: Vec<PlayerId> = room.roster().map(|r| r.id).collect();
                    for id in ids {
                        for _ in 0..rng.random_range(0..5) {
                            let card = cards::CARDS[rng.random_range(0..cards::CARDS.len())].id;
                            room.grant_card(id, card, true);
                        }
                    }
                }
            }
            assert!(tick - changed < ticks(100.0), "{name}: stuck in {phase:?}");
            for &id in room.sim().blobs().keys() {
                let pos = room.sim().blob_pos(id).unwrap();
                assert!(pos.length() < 100.0, "{name}: {pos:?}"); // also fails for NaN
            }
            for bullet in room.sim().bullets().values() {
                assert!(bullet.pos.length() < 100.0, "{name}: {:?}", bullet.pos);
            }
        }
        assert!(rounds >= 2, "{name}: {rounds} rounds");
    }
}
