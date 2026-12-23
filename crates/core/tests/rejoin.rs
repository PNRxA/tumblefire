//! Leaving and coming back, with and without the token.

mod common;

use common::{Game, config, timing};
use tumblefire_core::protocol::*;
use tumblefire_core::room::{JoinError, Room, RoomConfig, Timing};
use tumblefire_core::ticks;

const PHASES: [Phase; 6] = [
    Phase::Warmup,
    Phase::Countdown,
    Phase::Playing,
    Phase::RoundEnd,
    Phase::CardPick,
    Phase::MatchEnd,
];

fn token(g: &Game, id: PlayerId) -> RejoinToken {
    g.room.welcome_for(id).rejoin
}

/// Comes back with a token; `log` starts from scratch.
fn rejoin(g: &mut Game, token: RejoinToken) -> PlayerId {
    let id = g.room.join_as("H", PlayerLook::default(), Some(token)).unwrap();
    g.log.remove(&id);
    if !g.ids.contains(&id) {
        g.ids.push(id);
    }
    g.collect();
    id
}

fn waiting(g: &Game, id: PlayerId) -> bool {
    let state = g.state(id);
    !state.alive() && state.flags.contains(PlayerFlags::WAITING)
}

/// Three people; the second has won a round, the others picked a card. Now fighting.
fn second_round(config: RoomConfig) -> (Game, PlayerId) {
    let mut g = Game::new(config, 3);
    let b = g.ids[1];
    g.finish_round(None);
    g.until(Phase::CardPick);
    g.tick();
    for id in g.ids.clone() {
        g.pick(id, 0);
    }
    g.finish_round(Some(b));
    g.until(Phase::CardPick);
    g.tick();
    for id in [g.ids[0], g.ids[2]] {
        g.pick(id, 0);
    }
    g.until(Phase::Playing);
    g.tick();
    (g, b)
}

#[test]
fn the_dead_stay_dead() {
    let (mut g, b) = second_round(config(0));
    let mine = token(&g, b);
    g.room.eliminate(b);
    g.tick();
    let before = g.entry(b).clone();
    assert_eq!((before.score, before.deaths, before.cards.len()), (1, 2, 1));
    // As often as they like.
    for _ in 0..3 {
        g.room.leave(b);
        g.tick();
        assert!(g.room.roster().all(|r| r.id != b));
        assert_eq!(rejoin(&mut g, mine), b);
        assert!(waiting(&g, b));
        g.run(0.5);
        assert!(waiting(&g, b));
    }
    assert_eq!(g.entry(b), &before);
    assert_eq!(token(&g, b), mine);
    // They already have what they are entitled to.
    assert!(g.last_offer(b).is_none());

    // The next round is theirs again.
    let a = g.ids[0];
    g.finish_round(Some(a));
    g.until(Phase::CardPick);
    g.tick();
    g.pick(b, 0);
    g.until(Phase::Playing);
    assert!(g.state(b).alive());
    assert_eq!(g.entry(b).cards.len(), 2);
}

#[test]
fn without_the_token_one_is_somebody_new() {
    let (mut g, b) = second_round(config(0));
    g.room.eliminate(b);
    g.tick();
    g.room.leave(b);
    let elsewhere = Game::new(config(0), 1);
    let foreign = token(&elsewhere, elsewhere.ids[0]);
    for (i, wrong) in [None, Some(RejoinToken::default()), Some(foreign)].into_iter().enumerate() {
        let id = g.room.join_as("H", PlayerLook::default(), wrong).unwrap();
        assert_ne!(id, b);
        let entry = g.entry(id);
        assert_eq!((entry.score, entry.deaths, entry.cards.len()), (0, 0, 0));
        // Once per round, or the dead would come back like this.
        assert_eq!(g.state(id).alive(), i == 0);
        g.collect();
        g.room.leave(id);
    }
}

#[test]
fn one_of_two_drops_out_for_a_moment() {
    let mut g = Game::new(config(0), 2);
    let (a, b) = (g.ids[0], g.ids[1]);
    let mine = token(&g, b);
    g.finish_round(Some(b));
    g.until(Phase::CardPick);
    g.tick();
    g.pick(a, 0);
    for phase in [Phase::Countdown, Phase::Playing, Phase::RoundEnd, Phase::CardPick] {
        g.until(phase);
        let before = (g.entry(a).cards.len(), g.entry(b).score);
        g.room.leave(b);
        g.run(8.0);
        assert_eq!(g.phase(), Phase::Warmup, "{phase:?}");
        assert!(g.room.phase().round > 0);
        rejoin(&mut g, mine);
        assert_eq!(g.entry(b).score, before.1);
        assert!(g.entry(a).cards.len() >= before.0 && before.0 > 0);
        g.until(Phase::Countdown);
        assert!(g.room.phase().round > 1);
        assert_eq!(g.seen(a, |e| *e == GameEvent::MatchReset), 1, "only at the start");
    }
}

#[test]
fn a_winner_who_leaves_has_still_won() {
    let mut g = Game::new(RoomConfig { points_to_win: 1, ..config(0) }, 3);
    let (a, b) = (g.ids[0], g.ids[1]);
    let mine = token(&g, b);
    g.finish_round(Some(b));
    g.room.leave(b);
    g.until(Phase::MatchEnd);
    let winner = g.log[&a].iter().find_map(|e| match e {
        GameEvent::MatchEnded { standings, .. } => Some((standings[0].id, standings.len())),
        _ => None,
    });
    assert_eq!(winner, Some((b, 3)));
    g.until(Phase::Playing);
    rejoin(&mut g, mine);
    assert_eq!(g.entry(b).score, 0);
}

/// Passing the time until the other one is back is not part of the match.
#[test]
fn a_held_match_does_not_count_accidents() {
    let mut g = Game::new(config(0), 2);
    let (a, b) = (g.ids[0], g.ids[1]);
    let mine = token(&g, b);
    g.finish_round(Some(b));
    g.until(Phase::CardPick);
    let before = (g.entry(a).kills, g.entry(a).deaths);
    g.room.leave(b);
    g.tick();
    assert_eq!(g.phase(), Phase::Warmup);
    for _ in 0..3 {
        g.room.eliminate(a);
        g.run(2.5);
        assert!(g.state(a).alive());
    }
    rejoin(&mut g, mine);
    g.room.eliminate(b);
    g.until(Phase::Countdown);
    assert_eq!((g.entry(a).kills, g.entry(a).deaths), before);
    assert_eq!((g.entry(b).score, g.entry(b).deaths), (1, 0));
}

#[test]
fn leaving_alive_counts_as_out() {
    let (mut g, b) = second_round(config(0));
    assert!(g.state(b).alive());
    let (mine, score) = (token(&g, b), g.entry(b).score);
    g.room.leave(b);
    g.tick();
    rejoin(&mut g, mine);
    assert!(waiting(&g, b));
    assert_eq!(g.entry(b).score, score);
    // The round is between the other two.
    let (a, c) = (g.ids[0], g.ids[2]);
    g.room.eliminate(c);
    g.run(0.3);
    assert_eq!((g.phase(), g.entry(a).score), (Phase::RoundEnd, 1));
}

/// The server has not noticed yet that the old connection is dead.
#[test]
fn a_token_replaces_whoever_holds_it() {
    let (mut g, b) = second_round(RoomConfig { max_players: 3, ..config(0) });
    let mine = token(&g, b);
    g.room.handle_msg(b, ClientMsg::Input(InputFrame { seq: 900, ..Default::default() }));
    g.tick();
    assert_eq!(rejoin(&mut g, mine), b);
    assert!(waiting(&g, b));
    assert_eq!((g.room.roster().count(), g.entry(b).score), (3, 1));
    // Input is counted from the start again.
    g.room.handle_msg(b, ClientMsg::Input(InputFrame { seq: 1, ..Default::default() }));
    g.tick();
    assert_eq!(g.room.snapshot_for(b).ack_seq, 1);
}

#[test]
fn a_later_round_can_be_dropped_into() {
    let (mut g, b) = second_round(config(3));
    let mine = token(&g, b);
    g.room.leave(b);
    let a = g.ids[0];
    g.finish_round(Some(a));
    g.until(Phase::CardPick);
    g.tick();
    g.pick(g.ids[2], 0);
    g.until(Phase::Playing);
    g.tick();
    rejoin(&mut g, mine);
    assert!(g.state(b).alive());
    // One pick was missed.
    let offer = g.last_offer(b).unwrap();
    assert!(offer.catch_up && offer.more == 0);
    g.pick(b, 0);
    assert_eq!(g.entry(b).cards.len(), 2);
    g.run(0.1);
    assert_eq!(g.last_offer(b).unwrap().offer_id, offer.offer_id);
}

#[test]
fn an_open_offer_stays_open() {
    let mut g = Game::new(config(0), 3);
    let (a, b, c) = (g.ids[0], g.ids[1], g.ids[2]);
    let mine = token(&g, b);
    g.finish_round(Some(a));
    g.until(Phase::CardPick);
    g.tick();
    let offer = g.last_offer(b).unwrap();
    g.room.leave(b);
    g.tick();
    rejoin(&mut g, mine);
    g.tick();
    let again = g.last_offer(b).unwrap();
    assert_eq!(
        (again.offer_id, &again.cards, again.catch_up),
        (offer.offer_id, &offer.cards, false)
    );
    assert_eq!(g.seen(a, |e| *e == GameEvent::PicksStarted { pickers: vec![b, c] }), 2);
    // Everybody waits for them once more, but not for longer than for anybody else.
    g.pick(c, 0);
    g.run(1.0);
    assert_eq!(g.phase(), Phase::CardPick);

    // Gone until it is over: the same cards are still theirs to choose from.
    g.room.leave(b);
    g.run(0.3);
    assert_eq!(g.phase(), Phase::Countdown);
    g.until(Phase::Playing);
    rejoin(&mut g, mine);
    let late = g.last_offer(b).unwrap();
    assert_eq!((&late.cards, late.catch_up, late.more), (&offer.cards, true, 0));
    // Leaving does not get them a new hand.
    g.room.leave(b);
    rejoin(&mut g, mine);
    assert_eq!(g.last_offer(b).unwrap().cards, offer.cards);
    g.pick(b, 1);
    assert_eq!(g.entry(b).cards, [offer.cards[1]]);
    g.run(0.5);
    assert_eq!(g.seen(b, |e| matches!(e, GameEvent::CardOffered(_))), 1);
}

#[test]
fn a_pick_that_began_without_them() {
    let mut g = Game::new(config(0), 3);
    let (a, b, c) = (g.ids[0], g.ids[1], g.ids[2]);
    let (mine, winners) = (token(&g, b), token(&g, a));
    g.finish_round(Some(a));
    g.room.leave(a);
    g.room.leave(b);
    let d = g.join();
    g.until(Phase::CardPick);
    g.tick();
    rejoin(&mut g, mine);
    let offer = g.last_offer(b).unwrap();
    assert!(!offer.catch_up && offer.more == 0);
    // Having won, there is nothing to pick.
    rejoin(&mut g, winners);
    assert!(g.last_offer(a).is_none());
    assert_eq!(g.entry(a).score, 1);
    for id in [b, c, d] {
        g.pick(id, 0);
    }
    // Once is enough.
    g.room.leave(b);
    rejoin(&mut g, mine);
    assert!(g.last_offer(b).is_none());
    g.run(0.2);
    assert_eq!((g.phase(), g.entry(b).cards.len()), (Phase::Countdown, 1));
}

#[test]
fn nobody_waits_for_ghosts() {
    for phase in PHASES {
        for bots in [0, 4] {
            let mut g = Game::new(RoomConfig { points_to_win: 2, ..config(bots) }, 3);
            let gone = g.ids[2];
            let mine = token(&g, gone);
            g.until(phase);
            g.tick();
            g.room.leave(gone);
            g.tick();
            assert!(g.room.haunted());
            assert_eq!(g.room.roster().count(), (bots as usize).max(2));
            assert_eq!(g.room.snapshot_for(0).players.len(), g.room.roster().count());
            // Twice through everything. A match takes as long as it takes, so end the rounds.
            for next in [Phase::Playing, Phase::RoundEnd, Phase::Playing, Phase::RoundEnd] {
                let mut patience = ticks(80.0);
                while g.phase() != next {
                    if g.phase() == Phase::Playing {
                        g.room.eliminate(0);
                        g.room.eliminate(1);
                    }
                    g.tick();
                    patience -= 1;
                    assert!(patience > 0, "{phase:?} with {bots}: stuck before {next:?}");
                }
            }
            assert_eq!(rejoin(&mut g, mine), gone);
            g.until(Phase::Countdown);
            assert!(g.state(gone).alive());
        }
    }
}

/// Coming back in the same phase, in all of them.
#[test]
fn at_any_time() {
    for phase in PHASES {
        for bots in [0, 5] {
            let mut g = Game::new(RoomConfig { points_to_win: 1, ..config(bots) }, 3);
            if phase == Phase::CardPick {
                g = Game::new(config(bots), 3);
            }
            let b = g.ids[1];
            let mine = token(&g, b);
            if matches!(phase, Phase::RoundEnd | Phase::CardPick | Phase::MatchEnd) {
                g.finish_round(Some(b));
            }
            g.until(phase);
            g.tick();
            let before = g.entry(b).clone();
            g.room.leave(b);
            g.tick();
            rejoin(&mut g, mine);
            assert_eq!(g.phase(), phase);
            assert_eq!(g.entry(b), &before, "{phase:?}");
            let playing = matches!(phase, Phase::Warmup | Phase::Countdown | Phase::MatchEnd);
            assert_eq!(g.state(b).alive(), playing, "{phase:?}");
            assert_eq!(g.state(b).flags.contains(PlayerFlags::FROZEN), phase == Phase::Countdown);
            assert!(g.last_offer(b).is_none());
            if phase == Phase::RoundEnd {
                // The match is won even though the winner was away for a moment.
                g.until(Phase::MatchEnd);
                assert_eq!(g.entry(b).score, 1);
            }
        }
    }
}

#[test]
fn ghosts_fade() {
    let grace = 3.0;
    let timing = Timing { rejoin_grace: grace, ..timing() };
    let (mut g, b) = second_round(RoomConfig { timing, ..config(0) });
    let mine = token(&g, b);
    g.room.leave(b);
    g.run(grace - 0.1);
    rejoin(&mut g, mine);
    assert_eq!(g.entry(b).score, 1);
    g.room.leave(b);
    g.run(grace);
    assert!(!g.room.haunted() && !g.room.knows(mine));
    let id = g.room.join_as("H", PlayerLook::default(), Some(mine)).unwrap();
    assert!(id != b && g.entry(id).score == 0);
}

#[test]
fn a_new_match_clears_ghosts_too() {
    let mut g = Game::new(RoomConfig { points_to_win: 2, ..config(0) }, 3);
    let (a, b) = (g.ids[0], g.ids[1]);
    let mine = token(&g, b);
    g.finish_round(Some(b));
    g.finish_round(Some(a));
    g.until(Phase::CardPick);
    g.tick();
    g.room.leave(b);
    g.finish_round(Some(a));
    g.until(Phase::MatchEnd);
    g.until(Phase::Playing);
    rejoin(&mut g, mine);
    let entry = g.entry(b);
    assert_eq!((entry.score, entry.deaths, entry.cards.len()), (0, 0, 0));
    assert!(g.last_offer(b).is_none() && g.state(b).alive());
}

/// Everybody loses the connection at once, or the only human does.
#[test]
fn the_match_waits_for_the_last_one() {
    let (mut g, b) = second_round(config(4));
    let mine = token(&g, b);
    let others = [g.ids[0], g.ids[2]];
    let a = token(&g, others[0]);
    others.into_iter().for_each(|id| g.room.leave(id));
    g.room.leave(b);
    let (phase, tick) = (g.room.phase(), g.room.sim().tick());
    g.run(60.0);
    assert_eq!((g.room.phase(), g.room.sim().tick()), (phase, tick));
    rejoin(&mut g, mine);
    assert_eq!((g.entry(b).score, g.room.host()), (1, Some(b)));
    assert!(waiting(&g, b));
    // The first one is the host again.
    rejoin(&mut g, a);
    assert_eq!(g.room.host(), Some(others[0]));
    g.until(Phase::RoundEnd);
    g.until(Phase::Playing);
    assert!(g.state(b).alive());
}

#[test]
fn bots_fill_in_and_make_room() {
    let (mut g, b) = second_round(RoomConfig { max_players: 4, ..config(4) });
    let mine = token(&g, b);
    let color = g.entry(b).look.color;
    let bots = |g: &Game| g.room.roster().filter(|r| r.bot).count();
    assert_eq!(bots(&g), 1);
    g.room.leave(b);
    g.tick();
    assert_eq!(bots(&g), 2);
    // Neither bots nor newcomers take the colour, as long as there are others.
    assert!(g.room.roster().all(|r| r.look.color != color));
    rejoin(&mut g, mine);
    assert_eq!((bots(&g), g.room.roster().count()), (1, 4));
    assert_eq!(g.entry(b).look.color, color);

    // Ghosts do not reserve a place, though.
    g.room.leave(b);
    let humans = [g.join(), g.join()];
    let full = g.room.join_as("H", PlayerLook::default(), Some(mine));
    assert_eq!(full, Err(JoinError::Full));
    g.room.leave(humans[0]);
    assert_eq!(rejoin(&mut g, mine), b);
}

#[test]
fn memory_is_bounded() {
    let (mut g, b) = second_round(config(0));
    let mine = token(&g, b);
    g.room.leave(b);
    let mut tokens = vec![];
    for _ in 0..40 {
        let id = g.room.join("Tourist", PlayerLook::default()).unwrap();
        tokens.push(token(&g, id));
        g.room.leave(id);
    }
    assert_eq!(tokens.iter().filter(|&&t| g.room.knows(t)).count(), 15);
    // Those with something to lose are the last to be forgotten.
    assert!(g.room.knows(mine));
}

#[test]
fn a_new_look_on_the_way_back() {
    let mut room = Room::new(config(0));
    room.join("Ada", PlayerLook::default()).unwrap();
    let b = room.join("Ada", PlayerLook::default()).unwrap();
    let name = |room: &Room| room.roster().find(|r| r.id == b).unwrap().name.clone();
    let color = |room: &Room| room.roster().find(|r| r.id == b).unwrap().look.color;
    let (mine, was) = (room.welcome_for(b).rejoin, color(&room));
    assert_eq!(name(&room), "Ada 2");
    // Asking for the same as before gets one the same as before.
    room.leave(b);
    room.join_as("Ada", PlayerLook::default(), Some(mine)).unwrap();
    assert_eq!((name(&room).as_str(), color(&room)), ("Ada 2", was));
    room.leave(b);
    let look = PlayerLook { color: 5, ..Default::default() };
    room.join_as("Bo", look, Some(mine)).unwrap();
    assert_eq!((name(&room).as_str(), color(&room)), ("Bo", 5));
}

#[test]
fn names_are_distinct() {
    let mut room = Room::new(config(0));
    let long = "Abcdefghijklmnop";
    for name in ["Ada", "ada", " Ada ", "Ada 2", long, long] {
        room.join(name, PlayerLook::default()).unwrap();
    }
    let names: Vec<_> = room.roster().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["Ada", "ada 2", "Ada 3", "Ada 2 2", long, "Abcdefghijklmn 2"]);
    // Renaming follows the same rules, and nobody collides with themselves.
    let rename = |room: &mut Room, id, name: &str| {
        let profile = ClientMsg::SetProfile { name: name.into(), look: PlayerLook::default() };
        room.handle_msg(id, profile);
        room.roster().find(|r| r.id == id).unwrap().name.clone()
    };
    assert_eq!(rename(&mut room, 1, "ADA"), "ADA 2");
    assert_eq!(rename(&mut room, 0, "Ada"), "Ada");
}

/// Ids wrap around after 256 people and bots, seniority does not.
#[test]
fn the_oldest_member_hosts() {
    let mut room = Room::new(config(0));
    let mut ids = vec![];
    for _ in 0..200 {
        let id = room.join("H", PlayerLook::default()).unwrap();
        ids.push(id);
        room.leave(id);
    }
    let host = room.join("Host", PlayerLook::default()).unwrap();
    assert_eq!(room.host(), Some(host));
    let mut lower = false;
    for _ in 0..200 {
        let id = room.join("H", PlayerLook::default()).unwrap();
        lower |= id < host;
        assert_eq!((room.host(), room.welcome_for(id).host), (Some(host), Some(host)));
        room.leave(id);
    }
    assert!(lower);
}

/// Clients hear about each tick in one message, however much happens.
#[test]
fn a_rush_does_not_look_like_a_slow_connection() {
    let mut g = Game::new(config(0), 2);
    let (a, b) = (g.ids[0], g.ids[1]);
    let mine = token(&g, b);
    g.until(Phase::Playing);
    g.room.drain_outbox(a);
    for _ in 0..1000 {
        g.room.join_as("H", PlayerLook::default(), Some(mine)).unwrap();
    }
    let messages = g.room.drain_outbox(a);
    let events = |m: &ServerMsg| match m {
        ServerMsg::Events(batch) => batch.events.len(),
        _ => 0,
    };
    assert!(messages.len() <= 2, "{}", messages.len());
    assert!(messages.iter().map(events).sum::<usize>() >= 2000);
}
