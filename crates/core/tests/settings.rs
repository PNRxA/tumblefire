//! What the host can change, and when that happens; bots placed by hand; maps from elsewhere.

mod common;

use common::{Game, config};
use rand::{RngExt, SeedableRng, rngs::StdRng, seq::IndexedRandom};
use tumblefire_core::cards::{CARDS, CardId};
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;
use tumblefire_core::room::{BotSpec, Room, RoomConfig};
use tumblefire_core::{maps, ticks};

const PHASES: [Phase; 6] = [
    Phase::Warmup,
    Phase::Countdown,
    Phase::Playing,
    Phase::RoundEnd,
    Phase::CardPick,
    Phase::MatchEnd,
];

/// What the room says when `id` sends `msg`.
fn say(g: &mut Game, id: PlayerId, msg: ClientMsg) -> Result<(), String> {
    g.collect();
    g.room.handle_msg(id, msg);
    let mut verdict = Ok(());
    for m in g.room.drain_outbox(id) {
        match m {
            ServerMsg::Error { code, message } => {
                assert_eq!(code, ErrorCode::BadRequest);
                verdict = Err(message);
            }
            ServerMsg::Events(b) => g.log.entry(id).or_default().extend(b.events),
            _ => {}
        }
    }
    verdict
}

fn set(g: &mut Game, change: impl FnOnce(&mut RoomSettings)) -> Result<(), String> {
    let mut s = g.room.settings().clone();
    change(&mut s);
    let host = g.room.host().unwrap();
    say(g, host, ClientMsg::SetSettings(Box::new(s)))
}

#[test]
fn only_the_host_and_only_what_makes_sense() {
    let mut g = Game::new(config(0), 2);
    let (a, b) = (g.ids[0], g.ids[1]);
    assert_eq!(g.room.host(), Some(a));
    let mut s = g.room.settings().clone();
    s.points_to_win = 3;
    let msg = ClientMsg::SetSettings(Box::new(s.clone()));
    assert_eq!(say(&mut g, b, msg.clone()).unwrap_err(), "only the host can change the settings");
    say(&mut g, a, msg).unwrap();
    g.tick();
    assert_eq!(g.seen(b, |e| *e == GameEvent::SettingsChanged(Box::new(s.clone()))), 1);
    let welcome = g.room.welcome_for(b);
    assert_eq!((*welcome.settings, welcome.room.points_to_win), (s.clone(), 3));

    type Change = fn(&mut RoomSettings);
    let bad: &[(Change, &str)] = &[
        (|s| s.points_to_win = 0, "points to win must be 1 to 15"),
        (|s| s.points_to_win = 16, "points to win must be 1 to 15"),
        (|s| s.bot_fill = 8, "the number of bots must be 0 to 7"),
        (|s| s.max_players = 1, "the number of players must be 2 to 8"),
        (|s| s.max_players = 9, "the number of players must be 2 to 8"),
        (|s| s.teams = 1, "there can be 2 to 4 teams, or none"),
        (|s| s.teams = 5, "there can be 2 to 4 teams, or none"),
        (|s| s.lives = 0, "the number of lives must be 1 to 5"),
        (|s| s.hill_seconds = 61, "the time on the hill must be 5 to 60"),
        (|s| s.bomb_seconds = 4, "the bomb's fuse must be 5 to 30"),
        (|s| s.maps = vec!["nowhere".into()], "there is no map \"nowhere\""),
        (|s| s.maps.clear(), "there must be at least one map"),
        (|s| s.banned_cards = vec![CardId(9999)], "there is no card 9999"),
        (
            |s| s.banned_cards = CARDS[2..].iter().map(|c| c.id).collect(),
            "at least 3 cards must be allowed",
        ),
        (|s| s.custom_maps = vec![maps::all().remove(0); 9], "at most 8 maps of your own"),
    ];
    for (change, why) in bad {
        assert_eq!(set(&mut g, change).unwrap_err(), *why);
    }
    assert_eq!(*g.room.settings(), s);
}

/// The whole point of the settings: at any time, without anything breaking.
#[test]
fn changes_in_every_phase() {
    for phase in PHASES {
        for (mode, teams) in [(Mode::KingOfTheHill, 0), (Mode::LastStanding, 2)] {
            let mut g = Game::new(RoomConfig { points_to_win: 1, ..config(4) }, 2);
            if phase == Phase::CardPick {
                set(&mut g, |s| s.points_to_win = 5).unwrap();
            }
            g.until(phase);
            let before = g.room.setup().clone();
            // This waits for the next round.
            set(&mut g, |s| {
                s.lives = 5;
                s.maps = vec!["cold-storage".into()];
            })
            .unwrap();
            // A match about to start simply starts again.
            let now = matches!(phase, Phase::Warmup | Phase::Countdown);
            assert_eq!(g.room.setup().lives, if now { 5 } else { before.lives });
            let won = phase == Phase::RoundEnd && g.room.roster().any(|r| r.score > 0);
            // This does not.
            set(&mut g, |s| (s.mode, s.teams) = (mode, teams)).unwrap();
            g.tick();
            let expected = if now { Phase::Warmup } else { Phase::MatchEnd };
            assert_eq!(g.phase(), expected, "{phase:?}");
            let cut = |e: &GameEvent| matches!(e, GameEvent::MatchEnded { cut_short: true, .. });
            let interrupted = !now && phase != Phase::MatchEnd && !won;
            assert_eq!(g.seen(g.ids[0], cut), interrupted as usize);
            g.until(Phase::Countdown);
            let setup = g.room.setup().clone();
            assert_eq!((setup.mode, setup.teams, setup.lives), (mode, teams, 5));
            assert_eq!(setup.hill.is_some(), mode == Mode::KingOfTheHill);
            assert_eq!(g.room.sim().map().def.name, "Cold Storage");
            assert!(g.room.roster().all(|r| r.team.is_some() == (teams > 0) && r.score == 0));
            g.until(Phase::RoundEnd);
        }
    }
}

/// Whoever opens a room says what it is for right afterwards, or after the server has had a look at
/// their maps, when a match against bots may have begun.
#[test]
fn a_founder_gets_what_they_ask_for() {
    for seconds in [0.0, 1.0, 5.0] {
        let mut g = Game::new(config(3), 1);
        g.run(seconds);
        let began = g.phase();
        let host = g.ids[0];
        set(&mut g, |s| {
            (s.mode, s.teams, s.bot_fill) = (Mode::Stock, 3, 0);
            s.maps = vec!["tilt".into()];
        })
        .unwrap();
        for team in [2, 2, 1] {
            g.room.handle_msg(
                host,
                ClientMsg::AddBot { level: BotLevel::Beginner, team: Some(team) },
            );
        }
        g.tick();
        g.until(Phase::Playing);
        assert_eq!((g.room.setup().mode, g.room.phase().round), (Mode::Stock, 1), "{began:?}");
        assert_eq!(g.room.sim().map().def.name, "Tilt");
        let mut teams: Vec<_> = g.room.roster().filter(|r| r.bot).map(|r| r.team).collect();
        teams.sort();
        assert_eq!(teams, [Some(1), Some(2), Some(2)], "{began:?}");
        let ended = |e: &GameEvent| matches!(e, GameEvent::MatchEnded { .. });
        assert_eq!(g.seen(host, ended), 0, "{began:?}");
    }
}

/// While a match is waiting for somebody to return, a change that ends it must tell so.
#[test]
fn a_held_match_can_be_dropped() {
    let mut g = Game::new(config(0), 2);
    g.finish_round(None);
    g.until(Phase::Playing);
    g.room.leave(g.ids[1]);
    g.until(Phase::Warmup);
    let host = g.ids[0];
    let last = |g: &Game| {
        let mut phases = g.log[&host].iter().filter_map(|e| match e {
            GameEvent::PhaseChanged(p) => Some(p.round),
            _ => None,
        });
        phases.next_back()
    };
    g.tick();
    assert_eq!((g.room.phase().round, last(&g)), (2, Some(2)));
    set(&mut g, |s| s.mode = Mode::Stock).unwrap();
    g.tick();
    assert_eq!((g.room.phase().round, last(&g)), (0, Some(0)));
}

/// `MapChanged`, then `RoundSetup`, then whatever else, then everybody's `Spawned`.
#[test]
fn rounds_begin_in_order() {
    let mutators = Mutators::HEAD_START;
    let config = RoomConfig { teams: 2, mutators, mode: Mode::KingOfTheHill, ..config(4) };
    let mut g = Game::new(config, 1);
    g.until(Phase::Countdown);
    let log = &g.log[&g.ids[0]];
    let at = |f: &dyn Fn(&GameEvent) -> bool| log.iter().rposition(f).unwrap();
    let phase = at(&|e| matches!(e, GameEvent::PhaseChanged(p) if p.phase == Phase::Countdown));
    let map = at(&|e| matches!(e, GameEvent::MapChanged(_)));
    let setup = at(&|e| matches!(e, GameEvent::RoundSetup(s) if s.hill.is_some()));
    let cards = at(&|e| matches!(e, GameEvent::CardsDealt { .. }));
    let spawned =
        |e: &GameEvent| matches!(e, GameEvent::Spawned { kind: SpawnKind::RoundStart, .. });
    let spawn = log.iter().position(spawned).unwrap();
    assert!(phase < map && map + 1 == setup && setup < cards && cards < spawn);
}

/// Changing the mode while the last round is being celebrated does not undo the victory.
#[test]
fn a_match_that_is_won_is_not_cut_short() {
    for won in [true, false] {
        let goal = if won { 1 } else { 2 };
        let mut g = Game::new(RoomConfig { points_to_win: goal, ..config(0) }, 3);
        let b = g.ids[1];
        g.finish_round(Some(b));
        set(&mut g, |s| s.mode = Mode::Stock).unwrap();
        g.tick();
        assert_eq!(g.phase(), Phase::MatchEnd);
        let end = g.log[&b].iter().find_map(|e| match e {
            GameEvent::MatchEnded { standings, cut_short, .. } => {
                Some((standings[0].id, standings[0].score, *cut_short))
            }
            _ => None,
        });
        assert_eq!(end, Some((b, 1, !won)));
    }
}

#[test]
fn points_count_from_the_next_round() {
    let mut g = Game::new(config(0), 2);
    let a = g.ids[0];
    g.finish_round(Some(a));
    g.finish_round(Some(a));
    g.until(Phase::Playing);
    set(&mut g, |s| s.points_to_win = 2).unwrap();
    g.run(0.5);
    assert_eq!(g.phase(), Phase::Playing);
    g.finish_round(None);
    g.until(Phase::MatchEnd);
}

#[test]
fn banned_cards_are_not_offered() {
    let mut g = Game::new(RoomConfig { mutators: Mutators::DOUBLE_PICKS, ..config(0) }, 2);
    let allowed: Vec<CardId> = CARDS[..4].iter().map(|c| c.id).collect();
    set(&mut g, |s| s.banned_cards = CARDS[4..].iter().map(|c| c.id).collect()).unwrap();
    for _ in 0..2 {
        g.finish_round(None);
        g.until(Phase::CardPick);
        g.tick();
        for id in g.ids.clone() {
            assert!(g.last_offer(id).unwrap().cards.iter().all(|c| allowed.contains(c)));
        }
    }
}

// ---------------------------------------------------------------- bots

fn bots(g: &Game) -> Vec<&RosterEntry> {
    g.room.roster().filter(|r| r.bot).collect()
}

fn add(g: &mut Game, level: BotLevel) -> Result<PlayerId, String> {
    let host = g.room.host().unwrap();
    let known: Vec<PlayerId> = g.room.roster().map(|r| r.id).collect();
    say(g, host, ClientMsg::AddBot { level, team: None })?;
    Ok(g.room.roster().find(|r| !known.contains(&r.id)).unwrap().id)
}

#[test]
fn a_chosen_line_up() {
    let specs = [BotLevel::Beginner, BotLevel::Hard, BotLevel::Hard].map(BotSpec::from);
    let line_up = RoomConfig { bots: specs.to_vec(), ..config(0) };
    let mut g = Game::new(line_up.clone(), 1);
    let levels = |g: &Game| bots(g).iter().map(|b| b.bot_level.unwrap()).collect::<Vec<_>>();
    assert_eq!(levels(&g), [BotLevel::Beginner, BotLevel::Hard, BotLevel::Hard]);
    assert!(bots(&g).iter().all(|b| b.placed));
    g.until(Phase::Playing);
    // They wait for whoever may come back, and are there again for whoever comes next.
    g.room.leave(g.ids[0]);
    g.run(1.0);
    assert_eq!(bots(&g).len(), 3);
    g.run(90.0);
    assert_eq!(g.room.roster().count(), 0);
    g.join();
    assert_eq!(levels(&g).len(), 3);
    // On display, there are no people to wait for.
    let room = Room::new(RoomConfig { attract: true, ..line_up });
    assert_eq!(room.roster().count(), 3);
}

#[test]
fn placing_and_removing_bots() {
    let mut g = Game::new(config(3), 2);
    let (host, guest) = (g.ids[0], g.ids[1]);
    assert_eq!(bots(&g).len(), 1);
    let expert = ClientMsg::AddBot { level: BotLevel::Expert, team: None };
    assert!(say(&mut g, guest, expert).is_err());
    // Placed ones take the place of those that came by themselves.
    let expert = add(&mut g, BotLevel::Expert).unwrap();
    assert_eq!(bots(&g).len(), 1);
    assert_eq!(g.entry(expert).bot_level, Some(BotLevel::Expert));
    let beginner = add(&mut g, BotLevel::Beginner).unwrap();
    assert_eq!(bots(&g).len(), 2);

    // In the middle of a round, too.
    g.until(Phase::Playing);
    let late = add(&mut g, BotLevel::Easy).unwrap();
    assert!(g.state(late).alive());
    say(&mut g, host, ClientMsg::RemoveBot { id: beginner }).unwrap();
    assert!(g.room.snapshot_for(host).players.iter().all(|p| p.id != beginner));
    assert!(say(&mut g, host, ClientMsg::RemoveBot { id: beginner }).is_err());
    assert!(say(&mut g, host, ClientMsg::RemoveBot { id: guest }).is_err());
    let change = |id| ClientMsg::SetBot { id, level: BotLevel::Hard, team: None };
    say(&mut g, host, change(late)).unwrap();
    assert_eq!(g.room.bot_level(late), Some(BotLevel::Hard));
    assert_eq!(g.entry(late).bot_level, Some(BotLevel::Hard));
    assert!(say(&mut g, host, change(guest)).is_err());

    // One that came by itself: nobody replaces it.
    set(&mut g, |s| s.bot_fill = 6).unwrap();
    assert_eq!(g.room.roster().count(), 6);
    let filler = bots(&g).iter().find(|b| !b.placed).unwrap().id;
    say(&mut g, host, ClientMsg::RemoveBot { id: filler }).unwrap();
    g.run(0.2);
    assert_eq!((g.room.roster().count(), g.room.settings().bot_fill), (5, 5));
    // Changing one makes it stay.
    let filler = bots(&g).iter().find(|b| !b.placed).unwrap().id;
    say(&mut g, host, change(filler)).unwrap();
    set(&mut g, |s| s.bot_fill = 0).unwrap();
    g.finish_round(None);
    g.until(Phase::Playing);
    assert_eq!(bots(&g).iter().map(|b| b.id).collect::<Vec<_>>(), [expert, late, filler]);
}

#[test]
fn people_come_first_but_placed_bots_go_last() {
    let mut g = Game::new(RoomConfig { max_players: 4, ..config(4) }, 1);
    let mine = add(&mut g, BotLevel::Easy).unwrap();
    let count = |g: &Game| (bots(g).len(), g.room.summary().players, g.room.summary().humans);
    assert_eq!(count(&g), (3, 4, 1));
    g.join();
    g.join();
    assert_eq!(count(&g), (1, 4, 3));
    assert_eq!(bots(&g)[0].id, mine);
    assert_eq!(add(&mut g, BotLevel::Easy).unwrap_err(), "the room is full");
    // Only a full room needs its place.
    let last = g.join();
    assert_eq!(count(&g), (0, 4, 4));
    assert!(g.room.join("no", PlayerLook::default()).is_err());
    // Those who come back find a place as long as there is a bot.
    let token = g.room.welcome_for(last).rejoin;
    g.room.leave(last);
    g.tick();
    assert_eq!(count(&g), (1, 4, 3));
    let placed = add(&mut g, BotLevel::Hard).unwrap();
    assert_eq!(count(&g), (1, 4, 3));
    g.room.join_as("H", PlayerLook::default(), Some(token)).unwrap();
    assert!(g.room.roster().all(|r| r.id != placed));
}

#[test]
fn bots_on_chosen_teams() {
    let mut g = Game::new(RoomConfig { teams: 2, ..config(0) }, 1);
    let me = g.ids[0];
    let mine = g.entry(me).team.unwrap();
    for _ in 0..3 {
        let msg = ClientMsg::AddBot { level: BotLevel::Easy, team: Some(1 - mine) };
        say(&mut g, me, msg).unwrap();
    }
    // One against three, if that is what they want.
    g.until(Phase::Playing);
    assert!(bots(&g).iter().all(|b| b.team == Some(1 - mine)));
    let id = bots(&g)[0].id;
    let over = ClientMsg::SetBot { id, level: BotLevel::Easy, team: Some(mine) };
    assert!(say(&mut g, me, over.clone()).is_err());
    g.finish_round(None);
    say(&mut g, me, over).unwrap();
    g.until(Phase::Playing);
    assert_eq!(g.entry(id).team, Some(mine));
    // The host's word is forgotten when the host says so.
    g.finish_round(None);
    say(&mut g, me, ClientMsg::ShuffleTeams).unwrap();
    let on_mine = g.room.roster().filter(|r| r.team == Some(mine)).count();
    assert_eq!(on_mine, 2);
}

// ---------------------------------------------------------------- custom maps

fn arena() -> MapDef {
    MapDef {
        name: "Shoebox".into(),
        half_size: vec2(16.0, 9.0),
        kill_margin: 1.5,
        statics: vec![StaticDef::block(0.0, 8.0, 30.0, 1.0)],
        spawns: (0..8).map(|i| vec2(i as f32 * 3.0 - 10.5, 6.5)).collect(),
        ..Default::default()
    }
}

#[test]
fn own_maps_are_played() {
    let mut g = Game::new(config(2), 1);
    set(&mut g, |s| {
        s.maps.clear();
        s.custom_maps = vec![arena()];
    })
    .unwrap();
    g.until(Phase::Playing);
    assert_eq!(g.room.sim().map().def, arena());
    assert_eq!(g.room.welcome_for(g.ids[0]).settings.custom_maps, [arena()]);
}

#[test]
fn bad_maps_are_explained() {
    let mut g = Game::new(config(0), 1);
    type Change = fn(&mut MapDef);
    let bad: &[(Change, &str)] = &[
        (|m| m.spawns.truncate(3), "map \"Shoebox\": not enough spawn points: 3, at least 8"),
        (
            |m| m.spawns[2] = vec2(0.0, 8.0),
            "map \"Shoebox\": spawn point 3: it is inside something",
        ),
        (
            |m| m.half_size.x = f32::NAN,
            "map \"Shoebox\": the width of the arena must be between 16 and 64",
        ),
        (
            |m| m.statics[0].pos.x = f32::INFINITY,
            "map \"Shoebox\": platform 1: it is outside of the arena",
        ),
        (
            |m| m.statics.clear(),
            "map \"Shoebox\": spawn point 1: whoever starts there falls out or dies at once",
        ),
    ];
    for (change, why) in bad {
        let mut map = arena();
        change(&mut map);
        assert_eq!(set(&mut g, |s| s.custom_maps = vec![map]).unwrap_err(), *why);
    }
    assert!(g.room.settings().custom_maps.is_empty());
}

/// They turn the same way at every corner, but the physics fills the gaps between the tips.
#[test]
fn stars_are_refused() {
    use tumblefire_core::math::Vec2;
    // {5/2}, {7/2}, {7/3}, {8/3}, {12/5}: every so many corners of a regular polygon.
    for (n, step) in [(5, 1), (12, 1), (5, 2), (7, 2), (7, 3), (8, 3), (12, 5)] {
        for mirrored in [1.0, -1.0] {
            let corner = |i: usize| {
                let a = (i * step % n) as f32 * std::f32::consts::TAU / n as f32;
                Vec2::from_angle(a * mirrored + 0.3) * 2.0
            };
            let mut map = arena();
            let shape = Shape::Poly { points: (0..n).map(corner).collect() };
            map.statics.push(StaticDef { shape, ..StaticDef::block(0.0, 0.0, 1.0, 1.0) });
            let why = maps::validate(&map).map_err(|e| e.to_string());
            let star = Err("platform 2: the outline crosses itself".to_string());
            assert_eq!(why, if step == 1 { Ok(()) } else { star }, "{n}/{step}");
        }
    }
}

/// Whatever arrives, the answer is a verdict and not a crash.
#[test]
fn garbage_maps_never_panic() {
    let mut rng = StdRng::seed_from_u64(5);
    let library = maps::all();
    let odd = [f32::NAN, f32::INFINITY, -1.0, 0.0, 1e30, -1e30, 1e-30, 40.0];
    let (mut fine, mut refused) = (0, 0);
    for _ in 0..3000 {
        // Broken bytes that still decode...
        let mut bytes = encode(library.choose(&mut rng).unwrap());
        for _ in 0..rng.random_range(1..4) {
            let i = rng.random_range(0..bytes.len());
            bytes[i] = rng.random();
        }
        // ...and odd numbers in odd places.
        let mut map = decode::<MapDef>(&bytes).unwrap_or_else(|_| {
            let mut m = library.choose(&mut rng).unwrap().clone();
            let v = *odd.choose(&mut rng).unwrap();
            match rng.random_range(0..9) {
                0 => m.statics[0].pos.y = v,
                1 => m.half_size.y = v,
                2 => m.spawns[0].x = v,
                3 => m.kill_margin = v,
                4 => m.statics[0].shape = Shape::Poly { points: vec![vec2(v, 0.0); 3] },
                5 => {
                    let kind = ZoneKind::Gravity { scale: v };
                    m.zones.push(ZoneDef { kind, pos: vec2(0.0, 0.0), half: vec2(1.0, 1.0) });
                }
                6 => {
                    let end = |x| PortalEnd { pos: vec2(x, 0.0), facing: 0.0 };
                    m.portals.push(PortalDef { ends: [end(-5.0), end(v)], half: 1.0 });
                }
                7 => m.statics[0].belt = v,
                _ => m.statics[0].rot = v,
            }
            m
        });
        map.name.clear();
        map.name.push('x');
        match maps::validate(&map) {
            Ok(()) => fine += 1,
            Err(e) => {
                assert!(!e.to_string().is_empty());
                refused += 1;
            }
        }
        maps::decode_share(&String::from_utf8_lossy(&bytes)).unwrap_err();
    }
    assert!(fine > 100 && refused > 100, "{fine} {refused}");
}

/// Maps made of random parts that pass the test are safe to play, in the mode that asks the most
/// of them.
#[test]
fn random_maps_soak() {
    let mut rng = StdRng::seed_from_u64(8);
    let mut played = 0;
    while played < 6 {
        let mut map = arena();
        for _ in 0..rng.random_range(2..10) {
            let (x, y) = (rng.random_range(-14.0..14.0), rng.random_range(-6.0..5.0));
            let (w, h) = (rng.random_range(1.0..6.0), rng.random_range(0.3..1.5));
            map.statics.push(StaticDef::block(x, y, w, h));
            let at = vec2(rng.random_range(-14.0..14.0), rng.random_range(-8.0..4.0));
            let radius = rng.random_range(0.2..0.8);
            map.props.push(PropDef::new(PropKind::Crate, Shape::Ball { radius }, at));
        }
        if maps::validate_fully(&map).is_err() {
            continue;
        }
        played += 1;
        assert_eq!(maps::decode_share(&maps::encode_share(&map)).as_ref(), Ok(&map));
        let config = RoomConfig {
            maps: vec![map],
            attract: true,
            mode: *Mode::ALL.choose(&mut rng).unwrap(),
            ..config(8)
        };
        let mut room = Room::new(config);
        for _ in 0..ticks(60.0) {
            room.tick();
            for &id in room.sim().blobs().keys() {
                assert!(room.sim().blob_pos(id).unwrap().length() < 100.0);
            }
        }
    }
}

/// One of each element that is more than a block, within the limits and beyond them.
#[test]
fn elements_have_limits_and_survive_sharing() {
    use tumblefire_core::maps::MapPart;
    let zone = |kind| ZoneDef { kind, pos: vec2(0.0, -5.0), half: vec2(2.0, 1.0) };
    let end = |x: f32| PortalEnd { pos: vec2(x, -4.0), facing: 0.0 };
    let mut good = arena();
    good.statics[0].belt = 2.0;
    good.statics.push(StaticDef::block(0.0, -1.0, 2.0, 0.4).crumbling(0.5, 3.0));
    good.zones = vec![
        zone(ZoneKind::Wind { push: vec2(9.0, -20.0), gust: 4.0 }),
        zone(ZoneKind::Gravity { scale: -1.0 }),
        zone(ZoneKind::Water),
    ];
    good.portals = vec![PortalDef { ends: [end(-8.0), end(8.0)], half: 1.0 }];
    assert_eq!(maps::validate_fully(&good), Ok(()));
    assert_eq!(maps::decode_share(&maps::encode_share(&good)).as_ref(), Ok(&good));

    let last = good.statics.len() - 1;
    let (nan, inf) = (f32::NAN, f32::INFINITY);
    let refuse = |part: MapPart, change: &dyn Fn(&mut MapDef)| {
        let mut map = good.clone();
        change(&mut map);
        assert_eq!(maps::validate(&map).expect_err("bad").part, part, "{map:?}");
        assert!(maps::decode_share(&maps::encode_share(&map)).is_err());
    };
    for v in [nan, inf, -inf, 1e30, -1e30] {
        refuse(MapPart::Static(0), &|m| m.statics[0].belt = v);
        refuse(MapPart::Static(last), &|m| {
            m.statics[last].crumble = Some(CrumbleDef { delay: v, gone: 3.0 });
        });
        refuse(MapPart::Static(last), &|m| {
            m.statics[last].crumble = Some(CrumbleDef { delay: 0.5, gone: v });
        });
        refuse(MapPart::Zone(0), &|m| {
            m.zones[0].kind = ZoneKind::Wind { push: vec2(v, 0.0), gust: 0.0 };
        });
        refuse(MapPart::Zone(0), &|m| {
            m.zones[0].kind = ZoneKind::Wind { push: vec2(1.0, 0.0), gust: v };
        });
        refuse(MapPart::Zone(1), &|m| m.zones[1].kind = ZoneKind::Gravity { scale: v });
        refuse(MapPart::Zone(2), &|m| m.zones[2].half.x = v);
        refuse(MapPart::Zone(2), &|m| m.zones[2].pos.y = v);
        refuse(MapPart::Portal(0), &|m| m.portals[0].half = v);
        refuse(MapPart::Portal(0), &|m| m.portals[0].ends[1].pos.x = v);
        refuse(MapPart::Portal(0), &|m| m.portals[0].ends[0].facing = v);
    }
    refuse(MapPart::Portal(0), &|m| m.portals[0].ends[1] = m.portals[0].ends[0]);
    refuse(MapPart::Zone(2), &|m| m.zones[2].half.y = 0.0);
    refuse(MapPart::Map, &|m| m.zones = vec![m.zones[0]; 13]);
    refuse(MapPart::Map, &|m| m.portals = vec![m.portals[0]; 5]);
}

#[test]
fn machines_have_limits_and_survive_sharing() {
    use tumblefire_core::maps::MapPart;
    let mut good = arena();
    let first = good.statics.len();
    let door = first as u16 + 1;
    good.statics.push(StaticDef::block(-3.0, -1.0, 2.0, 0.4).brick(80.0, 6.0));
    good.statics.push(StaticDef::block(3.0, -1.0, 2.0, 0.4));
    good.cannons = vec![CannonDef {
        pos: vec2(6.0, -3.0),
        facing: -1.0,
        swing: 0.5,
        period: 2.0,
        phase: 0.5,
        power: 20.0,
    }];
    good.beams = vec![BeamDef {
        from: vec2(-8.0, -5.0),
        to: vec2(8.0, -5.0),
        on: 1.0,
        off: 2.0,
        phase: 0.0,
        spin: 0.5,
        damage: 25.0,
    }];
    good.magnets =
        vec![MagnetDef { pos: vec2(0.0, -4.0), radius: 3.0, pull: -20.0, flip: 0.0, phase: 0.0 }];
    good.plates = vec![PlateDef {
        pos: vec2(0.0, 0.0),
        half: vec2(0.7, 0.1),
        rot: 0.0,
        hold: 2.0,
        travel: 0.5,
        doors: vec![DoorDef { piece: door, offset: vec2(0.0, -3.0) }],
    }];
    assert_eq!(maps::validate_fully(&good), Ok(()));
    assert_eq!(maps::decode_share(&maps::encode_share(&good)).as_ref(), Ok(&good));

    let refuse = |part: MapPart, change: &dyn Fn(&mut MapDef)| {
        let mut map = good.clone();
        change(&mut map);
        assert_eq!(maps::validate(&map).expect_err("bad").part, part, "{map:?}");
        assert!(maps::decode_share(&maps::encode_share(&map)).is_err());
    };
    for v in [f32::NAN, f32::INFINITY, -f32::INFINITY, 1e30, -1e30] {
        refuse(MapPart::Static(first), &|m| m.statics[first].brick.as_mut().unwrap().hp = v);
        refuse(MapPart::Static(first), &|m| m.statics[first].brick.as_mut().unwrap().back = v);
        for set in [
            (|c, v| c.pos.x = v) as fn(&mut CannonDef, f32),
            |c, v| c.facing = v,
            |c, v| c.swing = v,
            |c, v| c.period = v,
            |c, v| c.phase = v,
            |c, v| c.power = v,
        ] {
            refuse(MapPart::Cannon(0), &|m| set(&mut m.cannons[0], v));
        }
        for set in [
            (|b, v| b.from.x = v) as fn(&mut BeamDef, f32),
            |b, v| b.to.y = v,
            |b, v| b.on = v,
            |b, v| b.off = v,
            |b, v| b.phase = v,
            |b, v| b.spin = v,
            |b, v| b.damage = v,
        ] {
            refuse(MapPart::Beam(0), &|m| set(&mut m.beams[0], v));
        }
        for set in [
            (|b, v| b.pos.x = v) as fn(&mut MagnetDef, f32),
            |b, v| b.radius = v,
            |b, v| b.pull = v,
            |b, v| b.flip = v,
            |b, v| b.phase = v,
        ] {
            refuse(MapPart::Magnet(0), &|m| set(&mut m.magnets[0], v));
        }
        for set in [
            (|p, v| p.pos.x = v) as fn(&mut PlateDef, f32),
            |p, v| p.half.y = v,
            |p, v| p.rot = v,
            |p, v| p.hold = v,
            |p, v| p.travel = v,
            |p, v| p.doors[0].offset.x = v,
        ] {
            refuse(MapPart::Plate(0), &|m| set(&mut m.plates[0], v));
        }
    }
    // Lasers warn before they go on, and are not points.
    refuse(MapPart::Beam(0), &|m| m.beams[0].off = 0.4);
    refuse(MapPart::Beam(0), &|m| m.beams[0].to = m.beams[0].from);
    // Platforms of buttons exist, have nothing else to do, and one master.
    refuse(MapPart::Plate(0), &|m| m.plates[0].doors.clear());
    refuse(MapPart::Plate(0), &|m| m.plates[0].doors[0].piece = 99);
    refuse(MapPart::Plate(0), &|m| m.plates[0].doors[0].piece = first as u16);
    refuse(MapPart::Plate(0), &|m| m.plates[0].doors = vec![m.plates[0].doors[0]; 2]);
    refuse(MapPart::Plate(1), &|m| m.plates.push(m.plates[0].clone()));
    refuse(MapPart::Static(first), &|m| {
        m.statics[first].crumble = Some(CrumbleDef { delay: 0.5, gone: 3.0 });
    });
    refuse(MapPart::Map, &|m| m.cannons = vec![m.cannons[0]; 9]);
    refuse(MapPart::Map, &|m| m.beams = vec![m.beams[0]; 13]);
    refuse(MapPart::Map, &|m| m.magnets = vec![m.magnets[0]; 7]);
    refuse(MapPart::Map, &|m| m.plates = vec![m.plates[0].clone(); 9]);
}
