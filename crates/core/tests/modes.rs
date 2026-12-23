//! Modes, teams and mutators.

mod common;

use common::{Game, config, timing};
use std::collections::BTreeSet;
use tumblefire_core::cards::CardId;
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;
use tumblefire_core::room::{Room, RoomConfig, Timing};
use tumblefire_core::stats::Stats;
use tumblefire_core::{maps, ticks};

fn mode(mode: Mode, teams: u8, bots: u8) -> RoomConfig {
    RoomConfig { mode, teams, hill_seconds: 5, ..config(bots) }
}

/// Bots alone, to the end of a match, with teams and without.
#[test]
fn whole_matches_in_every_mode() {
    for m in Mode::ALL {
        for teams in [0, 2, 3] {
            let attract = RoomConfig {
                attract: true,
                points_to_win: 2,
                seed: 21 + teams as u64,
                ..mode(m, teams, 6)
            };
            let mut room = Room::new(attract);
            let mut seen = BTreeSet::new();
            let mut result = None;
            for _ in 0..ticks(20.0 * 60.0) {
                room.tick();
                let allies = |a: PlayerId, b: PlayerId| {
                    let team = |id| room.roster().find(|r| r.id == id).and_then(|r| r.team);
                    a != b && team(a).is_some() && team(a) == team(b)
                };
                for event in room.last_events() {
                    match event {
                        GameEvent::MatchEnded { standings, teams, cut_short } => {
                            assert!(!cut_short);
                            result = Some((standings.clone(), teams.clone()));
                        }
                        GameEvent::RoundEnded { winner, team, team_scores, .. } => {
                            assert_eq!(team_scores.len(), teams as usize);
                            assert!(if teams > 0 { winner.is_none() } else { team.is_none() });
                        }
                        GameEvent::Damaged { id, source: Some(by), kind, .. } => {
                            use DamageKind::*;
                            let weapon = matches!(kind, Bullet | Pulse | Poison | Fire);
                            assert!(!weapon || !allies(*id, *by), "friendly fire");
                            let fighting = room.phase().phase == Phase::Playing;
                            assert!(!(weapon && fighting && m == Mode::HotPotato));
                        }
                        GameEvent::HillTaken { .. } => _ = seen.insert("hill"),
                        GameEvent::BombPassed { from: Some(_), .. } => _ = seen.insert("pass"),
                        GameEvent::BombGone { exploded: true, .. } => _ = seen.insert("bang"),
                        GameEvent::Died { respawn_ticks: Some(_), .. }
                            if room.phase().phase == Phase::Playing =>
                        {
                            seen.insert("respawn");
                        }
                        _ => {}
                    }
                }
                if room.phase().phase == Phase::Playing {
                    let snapshot = room.snapshot_for(0);
                    let fits = match snapshot.objective {
                        Objective::None => m == Mode::LastStanding,
                        Objective::Hill { .. } => m == Mode::KingOfTheHill,
                        Objective::Bomb { .. } => m == Mode::HotPotato,
                        Objective::Lives(l) => m == Mode::Stock && l.len() == 6,
                    };
                    assert!(fits, "{m:?}");
                }
                if result.is_some() {
                    break;
                }
            }
            let (standings, team_standings) = result.expect("the match never ended");
            assert_eq!((standings.len(), team_standings.len()), (6, teams as usize));
            assert_eq!(standings[0].score, 2);
            if teams > 0 {
                assert_eq!(team_standings[0].score, 2);
                let size = 6 / teams as usize;
                assert!(standings[..size].iter().all(|s| s.score == 2), "{standings:?}");
                assert!(standings[size..].iter().all(|s| s.score < 2), "{standings:?}");
            }
            let expected: &[&str] = match m {
                Mode::LastStanding => &[],
                Mode::KingOfTheHill => &["hill", "respawn"],
                Mode::HotPotato => &["bang", "pass"],
                Mode::Stock => &["respawn"],
            };
            assert_eq!(seen, expected.iter().copied().collect(), "{m:?} {teams}");
        }
    }
}

/// The hill is on solid ground inside of every map, and does not take long to find.
#[test]
fn every_map_has_a_hill() {
    for map in maps::all() {
        let name = map.name.clone();
        let mut spots = BTreeSet::new();
        for seed in 0..8 {
            let maps = vec![map.clone()];
            let config = RoomConfig { maps, seed, ..mode(Mode::KingOfTheHill, 0, 4) };
            let mut g = Game::new(config, 1);
            g.until(Phase::Countdown);
            let hill = g.room.setup().hill.expect("a hill");
            let half = map.half_size;
            assert!(hill.pos.x.abs() + hill.half.x < half.x, "{name}: {hill:?}");
            assert!(hill.pos.y.abs() + hill.half.y < half.y, "{name}: {hill:?}");
            // Nobody starts on it.
            let on_it = map.spawns.iter().filter(|&&s| hill.contains(s)).count();
            assert!(on_it <= 2, "{name}: {on_it} spawns on the hill");
            spots.insert((hill.pos.x as i32, hill.pos.y as i32));
            let under = hill.feet() + vec2(0.0, 0.7);
            let doors: Vec<u16> =
                map.plates.iter().flat_map(|p| &p.doors).map(|d| d.piece).collect();
            for (i, s) in map.statics.iter().enumerate() {
                let Shape::Box { half } = s.shape else { continue };
                let d = under - s.pos;
                let on = d.x.abs() < half.x && d.y.abs() < half.y;
                let shaky = s.brick.is_some() || s.crumble.is_some() || doors.contains(&(i as u16));
                assert!(!(on && shaky), "{name}: the hill is on platform {i}");
            }
        }
        println!("{name}: {spots:?}");
    }
}

#[test]
fn everybody_returns_to_the_hill() {
    let mut g = Game::new(mode(Mode::KingOfTheHill, 0, 0), 3);
    let (a, b) = (g.ids[0], g.ids[1]);
    g.until(Phase::Playing);
    assert!(g.room.phase().ticks_left.is_some());
    for _ in 0..3 {
        g.room.eliminate(a);
        g.tick();
        assert!(!g.state(a).alive());
        g.run(timing().round_respawn + 0.1);
        assert!(g.state(a).alive() && g.state(a).flags.contains(PlayerFlags::SPAWN_SHIELD));
    }
    assert_eq!(g.phase(), Phase::Playing);
    let delay = Some(ticks(timing().round_respawn) as u16);
    let back = |e: &GameEvent| matches!(e, GameEvent::Died { respawn_ticks, .. } if *respawn_ticks == delay);
    assert_eq!(g.seen(b, back), 3);
    // One may even come back from outside.
    let token = g.room.welcome_for(b).rejoin;
    g.room.leave(b);
    g.tick();
    g.room.join_as("H", PlayerLook::default(), Some(token)).unwrap();
    assert!(g.state(b).alive());
    // The last one left has won.
    g.room.leave(b);
    g.room.leave(g.ids[2]);
    g.run(0.1);
    assert_eq!((g.phase(), g.entry(a).score), (Phase::RoundEnd, 1));
}

/// Nobody moves, so nobody ever takes the hill, unless somebody starts there.
/// Bots that are one too many go when they are out, not when they are about to come back.
#[test]
fn bots_do_not_vanish_while_waiting_to_respawn() {
    for (mode, full) in [(Mode::Stock, false), (Mode::Stock, true), (Mode::KingOfTheHill, false)] {
        let bots = |g: &Game| g.room.roster().filter(|r| r.bot).map(|r| r.id).collect::<Vec<_>>();
        let mut g = Game::new(self::mode(mode, 0, 3), 1);
        g.until(Phase::Playing);
        let [x, y] = bots(&g)[..] else { panic!("two bots") };
        if full {
            // Somebody has to go to make room. That is the one without lives.
            for _ in 0..3 {
                g.room.eliminate(x);
                g.run(2.0);
            }
            g.room.eliminate(y);
            g.tick();
            let mut settings = g.room.settings().clone();
            settings.max_players = 3;
            g.room.handle_msg(g.ids[0], ClientMsg::SetSettings(Box::new(settings)));
            g.join();
            assert_eq!(bots(&g), [y]);
            continue;
        }
        g.join();
        assert_eq!(bots(&g).len(), 2);
        for _ in 0..2 {
            g.room.eliminate(x);
            g.run(0.5);
            assert_eq!((g.phase(), bots(&g).len()), (Phase::Playing, 2), "{mode:?}");
            assert!(!g.state(x).alive());
            g.run(1.5);
            assert!(g.state(x).alive(), "{mode:?}");
        }
        if mode == Mode::Stock {
            g.room.eliminate(x);
            g.tick();
            assert_eq!(bots(&g), [y], "out of lives");
        }
    }
}

#[test]
fn an_idle_hill_ends_at_last() {
    let timing = Timing { hill_limit: 6.0, hill_overtime: 2.0, ..timing() };
    let mut g = Game::new(RoomConfig { timing, ..mode(Mode::KingOfTheHill, 0, 0) }, 2);
    g.until(Phase::Playing);
    g.run(9.0);
    assert_ne!(g.phase(), Phase::Playing);
}

#[test]
fn the_potato_goes_off() {
    let config = RoomConfig { bomb_seconds: 5, ..mode(Mode::HotPotato, 0, 0) };
    let mut g = Game::new(config, 3);
    let a = g.ids[0];
    g.until(Phase::Playing);
    g.run(timing().bomb_break + 0.1);
    let Objective::Bomb { carrier: Some(first), fuse } = g.room.snapshot_for(a).objective else {
        panic!("no bomb");
    };
    assert!(fuse > ticks(4.5) as u16 && fuse <= ticks(5.0) as u16);
    g.run(5.0);
    let passed = |e: &GameEvent| matches!(e, GameEvent::BombPassed { from: Some(_), .. });
    if g.seen(a, passed) == 0 {
        assert!(!g.state(first).alive());
        let out = |e: &GameEvent| matches!(e, GameEvent::Died { id, cause: DamageKind::Explosion, .. } if *id == first);
        assert_eq!(g.seen(a, out), 1);
    }
    // The next one is shorter, and then there is only one left.
    g.until(Phase::RoundEnd);
    let fuses: Vec<u16> = g.log[&a]
        .iter()
        .filter_map(|e| match e {
            GameEvent::BombPassed { from: None, fuse, .. } => Some(*fuse),
            _ => None,
        })
        .collect();
    assert!(fuses.windows(2).all(|w| w[1] < w[0]), "{fuses:?}");
}

#[test]
fn stock_runs_out() {
    let mut g = Game::new(RoomConfig { lives: 2, ..mode(Mode::Stock, 0, 0) }, 3);
    let (a, b, c) = (g.ids[0], g.ids[1], g.ids[2]);
    g.until(Phase::Playing);
    let lives = |g: &Game, id| match g.room.snapshot_for(id).objective {
        Objective::Lives(l) => l.iter().find(|l| l.0 == id).unwrap().1,
        o => panic!("{o:?}"),
    };
    assert_eq!(lives(&g, a), 2);
    g.room.eliminate(a);
    g.tick();
    assert_eq!(lives(&g, a), 1);
    // Whoever comes late gets no more than those who have the fewest.
    let late = g.join();
    assert_eq!(lives(&g, late), 1);
    g.run(timing().round_respawn + 0.1);
    assert!(g.state(a).alive());
    g.room.eliminate(a);
    g.run(timing().round_respawn + 1.0);
    assert!(!g.state(a).alive() && lives(&g, a) == 0);
    let last = g.log[&b].iter().rev().find_map(|e| match e {
        GameEvent::Died { respawn_ticks, .. } => Some(*respawn_ticks),
        _ => None,
    });
    assert_eq!(last, Some(None));
    g.room.eliminate(late);
    g.room.eliminate(c);
    g.run(timing().round_respawn + 0.1);
    assert_eq!(g.phase(), Phase::Playing);
    g.room.eliminate(c);
    g.run(0.3);
    assert_eq!((g.phase(), g.entry(b).score), (Phase::RoundEnd, 1));
    g.until(Phase::Playing);
    assert_eq!(lives(&g, a), 2);
}

fn team(g: &Game, id: PlayerId) -> u8 {
    g.entry(id).team.expect("a team")
}

#[test]
fn teams_win_together() {
    let mut g = Game::new(mode(Mode::LastStanding, 2, 0), 4);
    let ids = g.ids.clone();
    let mates: Vec<PlayerId> =
        ids.iter().copied().filter(|&i| team(&g, i) == team(&g, ids[0])).collect();
    assert_eq!(mates.len(), 2);
    g.until(Phase::Playing);
    let rivals: Vec<PlayerId> = ids.iter().copied().filter(|i| !mates.contains(i)).collect();
    g.room.eliminate(rivals[0]);
    g.run(0.3);
    assert_eq!(g.phase(), Phase::Playing);
    g.room.eliminate(rivals[1]);
    g.run(0.3);
    assert_eq!(g.phase(), Phase::RoundEnd);
    let winner = team(&g, ids[0]);
    let won = |e: &GameEvent| {
        matches!(e, GameEvent::RoundEnded { winner: None, team, team_scores, .. }
            if *team == Some(winner) && team_scores.iter().sum::<u8>() == 1)
    };
    assert_eq!(g.seen(ids[0], won), 1);
    assert!(mates.iter().all(|&m| g.entry(m).score == 1));
    assert!(rivals.iter().all(|&m| g.entry(m).score == 0));
    // The whole other team picks a card.
    g.until(Phase::CardPick);
    g.tick();
    assert!(rivals.iter().all(|&m| g.last_offer(m).is_some()));
    assert!(mates.iter().all(|&m| g.last_offer(m).is_none()));
    // Somebody new belongs to a team, points included.
    let late = g.join();
    let expected = if team(&g, late) == winner { 1 } else { 0 };
    assert_eq!(g.entry(late).score, expected);
}

#[test]
fn changing_teams() {
    let mut g = Game::new(mode(Mode::LastStanding, 2, 0), 4);
    let ids = g.ids.clone();
    let sizes = |g: &Game| {
        let mut n = [0; 2];
        g.room.roster().for_each(|r| n[r.team.unwrap() as usize] += 1);
        n
    };
    assert_eq!(sizes(&g), [2, 2]);
    let refused = |g: &mut Game, id: PlayerId, msg: ClientMsg| {
        g.room.drain_outbox(id);
        g.room.handle_msg(id, msg);
        g.room.drain_outbox(id).iter().any(|m| matches!(m, ServerMsg::Error { .. }))
    };
    let a = ids[0];
    let (mine, other) = (team(&g, a), 1 - team(&g, a));
    // 3 against 1 is not fair, even teams are.
    assert!(refused(&mut g, a, ClientMsg::SetTeam { team: other }));
    assert!(refused(&mut g, a, ClientMsg::SetTeam { team: 2 }));
    let friend = ids.iter().copied().find(|&i| i != a && team(&g, i) == mine).unwrap();
    let token = g.room.welcome_for(friend).rejoin;
    g.room.leave(friend);
    assert!(!refused(&mut g, a, ClientMsg::SetTeam { team: mine }));
    assert!(refused(&mut g, a, ClientMsg::SetTeam { team: other }), "that leaves nobody");
    let b = ids.iter().copied().find(|&i| i != friend && team(&g, i) == other).unwrap();
    assert!(!refused(&mut g, b, ClientMsg::SetTeam { team: mine }));
    // Ghosts keep their team.
    g.room.join_as("H", PlayerLook::default(), Some(token)).unwrap();
    assert_eq!(team(&g, friend), mine);
    // Before the round things are evened out.
    g.until(Phase::Playing);
    assert_eq!(sizes(&g), [2, 2]);
    assert!(refused(&mut g, a, ClientMsg::SetTeam { team: other }));
    assert!(refused(&mut g, a, ClientMsg::ShuffleTeams));
    g.finish_round(None);
    for _ in 0..5 {
        assert!(!refused(&mut g, a, ClientMsg::ShuffleTeams));
        assert_eq!(sizes(&g), [2, 2]);
    }
    let guest = ids.iter().copied().find(|&i| i != g.room.host().unwrap()).unwrap();
    assert!(refused(&mut g, guest, ClientMsg::ShuffleTeams));
}

#[test]
fn bots_even_out_the_teams() {
    // Three people and bots to fill up to 3: one more makes it even.
    let mut g = Game::new(mode(Mode::LastStanding, 2, 3), 3);
    assert_eq!(g.room.roster().count(), 4);
    let a = g.ids[0];
    let other = 1 - team(&g, a);
    // A bot changes places with a person if need be.
    let bot = g.room.roster().find(|r| r.bot).unwrap().id;
    if team(&g, bot) == other {
        g.room.handle_msg(a, ClientMsg::SetTeam { team: other });
        assert_eq!((team(&g, a), team(&g, bot)), (other, 1 - other));
    }
    g.join();
    assert_eq!(g.room.roster().filter(|r| r.bot).count(), 0);
}

/// Bullets of friends push, but hurt only if the host wants that.
#[test]
fn friendly_fire() {
    for friendly_fire in [false, true] {
        let config = RoomConfig { friendly_fire, ..mode(Mode::LastStanding, 2, 0) };
        let g = Game::new(config, 4);
        assert_eq!(g.room.setup().friendly_fire, friendly_fire);
        let truce = &g.room.sim().truce;
        let (a, b) = (g.ids[0], g.ids[1]);
        assert_eq!(truce.allies(a, b), team(&g, a) == team(&g, b));
        assert_eq!(truce.friendly_fire, friendly_fire);
        assert_eq!(truce.teams.len(), 4);
    }
}

fn mutated(mutators: Mutators, humans: usize) -> Game {
    Game::new(RoomConfig { mutators, ..config(0) }, humans)
}

fn cards(g: &Game) -> Vec<Vec<CardId>> {
    g.ids.iter().map(|&i| g.entry(i).cards.clone()).collect()
}

fn dealt(g: &Game, wanted: DealReason) -> usize {
    g.seen(g.ids[0], |e| matches!(e, GameEvent::CardsDealt { reason, .. } if *reason == wanted))
}

#[test]
fn dealt_cards() {
    let mut g = mutated(Mutators::HEAD_START, 2);
    g.until(Phase::Playing);
    assert!(cards(&g).iter().all(|c| c.len() == HEAD_START_CARDS));
    assert_eq!(dealt(&g, DealReason::HeadStart), 1);
    g.finish_round(None);
    g.until(Phase::Playing);
    assert_eq!(dealt(&g, DealReason::HeadStart), 1);

    let mut g = mutated(Mutators::SAME_FOR_ALL, 3);
    g.until(Phase::Playing);
    let hands = cards(&g);
    assert!(hands[0].len() == 1 && hands.iter().all(|h| *h == hands[0]));
    g.finish_round(None);
    g.until(Phase::Playing);
    assert_eq!(dealt(&g, DealReason::SameForAll), 2);
    let hands = cards(&g);
    assert!(hands.iter().all(|h| h.last() == hands[0].last() && h.len() == 3), "{hands:?}");

    let mut g = mutated(Mutators::MUSICAL_CARDS, 3);
    g.finish_round(None);
    g.until(Phase::CardPick);
    g.tick();
    for id in g.ids.clone() {
        g.pick(id, 0);
    }
    let before = cards(&g);
    g.until(Phase::Playing);
    let after = cards(&g);
    assert_eq!(dealt(&g, DealReason::Musical), 1);
    let sorted = |hands: &[Vec<CardId>]| {
        let mut all: Vec<CardId> = hands.concat();
        all.sort();
        all
    };
    assert_eq!(sorted(&before), sorted(&after));
    assert!(after.iter().all(|h| h.len() == 1));
}

#[test]
fn more_picks() {
    let mut g = mutated(Mutators::DOUBLE_PICKS | Mutators::WINNER_PICKS, 2);
    let (a, b) = (g.ids[0], g.ids[1]);
    g.finish_round(Some(a));
    g.until(Phase::CardPick);
    g.tick();
    for id in [a, b] {
        assert_eq!(g.last_offer(id).unwrap().more, 1);
        g.pick(id, 0);
    }
    assert_eq!(g.phase(), Phase::CardPick);
    for id in [a, b] {
        assert_eq!(g.last_offer(id).unwrap().more, 0);
        g.pick(id, 0);
    }
    g.run(0.3);
    assert_eq!(g.phase(), Phase::Countdown);
    assert!(cards(&g).iter().all(|c| c.len() == 2));
    // The clock picks both.
    g.finish_round(None);
    g.until(Phase::CardPick);
    g.until(Phase::Countdown);
    assert!(cards(&g).iter().all(|c| c.len() == 4));
}

#[test]
fn different_bodies() {
    let mut g = mutated(Mutators::ONE_HIT | Mutators::GIANTS, 2);
    let a = g.ids[0];
    g.until(Phase::Playing);
    let normal = Stats::default();
    let s = g.state(a);
    assert_eq!(s.max_hp, 1);
    assert!(s.radius.get() > normal.radius * 1.3);
    g.room.hurt(a, 2.0);
    g.tick();
    assert!(!g.state(a).alive());

    // Falls more slowly.
    let fall = |mutators| {
        let mut g = mutated(mutators, 1);
        let id = g.ids[0];
        g.run(0.35);
        g.state(id).vel.get().y
    };
    let (slow, fast) = (fall(Mutators::LOW_GRAVITY), fall(Mutators::empty()));
    assert!(slow > 0.0 && slow < fast * 0.75, "{slow} {fast}");

    let shoves = Stats::for_player(&[], Mutators::BIG_SHOVES);
    assert!(shoves.knockback > normal.knockback && shoves.pulse_strength > normal.pulse_strength);
}

#[test]
fn rush_closes_in_early() {
    let when = |mutators| {
        let mut g = mutated(mutators, 2);
        g.until(Phase::Playing);
        let start = g.room.sim().tick();
        while g.seen(g.ids[0], |e| *e == GameEvent::SuddenDeath) == 0 {
            g.tick();
        }
        g.room.sim().tick() - start
    };
    assert!(when(Mutators::RUSH) * 3 < when(Mutators::empty()));
}

/// Settings that ask for the impossible do not get in through the config either.
#[test]
fn odd_configs_are_tidied_up() {
    let mut settings = RoomConfig::default().initial_settings();
    settings.maps = vec!["atlantis".into()];
    settings.teams = 1;
    settings.lives = 0;
    settings.bot_fill = 100;
    settings.custom_maps = vec![MapDef::default()];
    let room = Room::new(RoomConfig { settings: Some(Box::new(settings)), ..config(0) });
    let s = room.settings();
    assert_eq!((s.teams, s.lives, s.bot_fill), (2, 1, 7));
    assert!(s.custom_maps.is_empty() && s.maps.len() == maps::all().len());
    assert!(room.sim().map().def.half_size != vec2(0.0, 0.0));
}

/// A long time in each mode, with everything else changing at random.
#[test]
fn soak_every_mode() {
    use rand::{RngExt, SeedableRng, rngs::StdRng};
    let minutes: f32 = std::env::var("SOAK_MINUTES").map_or(8.0, |m| m.parse().unwrap());
    for (i, m) in Mode::ALL.into_iter().enumerate() {
        let mut rng = StdRng::seed_from_u64(i as u64);
        let config =
            RoomConfig { mode: m, bot_fill: 8, points_to_win: 3, seed: 4, ..Default::default() };
        let mut room = Room::new(config);
        let host = room.join("Statue", PlayerLook::default()).unwrap();
        let (mut phase, mut changed, mut rounds) = (Phase::Warmup, 0, 0);
        for tick in 0..ticks(minutes * 60.0) {
            room.tick();
            room.drain_outbox(host);
            if room.phase().phase != phase {
                (phase, changed) = (room.phase().phase, tick);
                rounds += (phase == Phase::RoundEnd) as u32;
                if phase == Phase::CardPick {
                    let mut s = room.settings().clone();
                    s.mutators =
                        Mutators::from_bits_truncate(rng.random::<u16>() & rng.random::<u16>());
                    s.friendly_fire = rng.random();
                    room.handle_msg(host, ClientMsg::SetSettings(Box::new(s)));
                }
            }
            assert!(tick - changed < ticks(130.0), "{m:?} stuck in {phase:?}");
            for &id in room.sim().blobs().keys() {
                let pos = room.sim().blob_pos(id).unwrap();
                assert!(pos.length() < 100.0, "{m:?}: {pos:?}"); // also fails for NaN
            }
        }
        println!("{m:?}: {rounds} rounds in {minutes} minutes");
        assert!(rounds > 5, "{m:?}: {rounds} rounds");
    }
}

/// Wind, reversed gravity, water, belts, portals, crumbling floors and all kinds of machines, in every mode and under
/// every mutator that changes the physics, with bots that also carry cards.
#[test]
fn special_maps_work_in_every_mode() {
    let physics = [
        Mutators::empty(),
        Mutators::LOW_GRAVITY,
        Mutators::GIANTS,
        Mutators::ONE_HIT,
        Mutators::BIG_SHOVES,
        Mutators::LOW_GRAVITY | Mutators::GIANTS | Mutators::BIG_SHOVES,
    ];
    let special = |m: &MapDef| {
        let odd = |s: &StaticDef| s.belt != 0.0 || s.crumble.is_some() || s.brick.is_some();
        let machines = m.cannons.len() + m.beams.len() + m.magnets.len() + m.plates.len();
        machines > 0 || !m.zones.is_empty() || !m.portals.is_empty() || m.statics.iter().any(odd)
    };
    let maps: Vec<MapDef> = maps::all().into_iter().filter(special).collect();
    assert!(maps.len() >= 5);
    for map in &maps {
        for (i, m) in Mode::ALL.into_iter().enumerate() {
            for (k, mutators) in physics.into_iter().enumerate() {
                let what = format!("{} {m:?} {mutators:?}", map.name);
                let mut room = Room::new(RoomConfig {
                    attract: true,
                    maps: vec![map.clone()],
                    mutators: mutators | Mutators::HEAD_START,
                    seed: (i * 10 + k) as u64,
                    ..mode(m, 0, 6)
                });
                let (mut rounds, mut fell, mut deaths) = (0, 0, 0);
                for _ in 0..ticks(20.0) {
                    room.tick();
                    for e in room.last_events() {
                        match e {
                            GameEvent::RoundEnded { .. } => rounds += 1,
                            GameEvent::Died { cause, killer, .. } => {
                                deaths += 1;
                                fell += (*cause == DamageKind::RingOut && killer.is_none()) as u32;
                            }
                            _ => {}
                        }
                    }
                    for &id in room.sim().blobs().keys() {
                        let pos = room.sim().blob_pos(id).unwrap();
                        assert!(pos.length() < 100.0, "{what}: {pos:?}");
                    }
                }
                println!("{what}: {rounds} rounds, {fell} of {deaths} fell");
                assert!(deaths > 0, "{what}: nothing happens");
            }
        }
    }
}
