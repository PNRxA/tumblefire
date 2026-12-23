//! Rooms in which everything happens at once: people come, go, return, watch, change the rules,
//! vote and send nonsense while playing whole matches, in every mode, with twists and on all maps.
//!
//! What each of them could know from the messages alone is compared with the truth all the time.
//!
//! `SOAK=30 cargo test --release -p tumblefire-core --test soak -- --ignored --nocapture` plays
//! 30 simulated minutes of each combination, and prints what was found.

use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng, rngs::StdRng};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;
use tumblefire_core::bots::Autopilot;
use tumblefire_core::cards::{CARDS, CardId};
use tumblefire_core::protocol::*;
use tumblefire_core::room::{Guest, Room, RoomConfig};
use tumblefire_core::{MAX_PLAYERS, maps, ticks};

/// What somebody knows who has only read their messages.
struct Client {
    pilot: Autopilot,
    token: RejoinToken,
    known: Welcome,
    /// Of everything reliable since the last look.
    bytes: usize,
}

fn over_the_wire<T: serde::Serialize + serde::de::DeserializeOwned + PartialEq>(msg: &T) -> usize {
    let bytes = encode(msg);
    assert!(decode::<T>(&bytes).is_ok_and(|m| m == *msg), "does not survive the wire");
    bytes.len()
}

impl Client {
    fn new(welcome: &Welcome, seed: u64) -> Self {
        let level = BotLevel::ALL[seed as usize % 5];
        Self {
            pilot: Autopilot::new(welcome, level, seed),
            token: welcome.rejoin,
            known: welcome.clone(),
            bytes: 0,
        }
    }

    fn hear(&mut self, msg: &ServerMsg) {
        self.bytes += over_the_wire(msg);
        self.pilot.observe(msg);
        match msg {
            ServerMsg::Welcome(w) => self.known = (**w).clone(),
            ServerMsg::Events(batch) => batch.events.iter().for_each(|e| self.apply(e)),
            _ => {}
        }
    }

    fn apply(&mut self, event: &GameEvent) {
        let w = &mut self.known;
        match event {
            GameEvent::PlayerJoined(r) | GameEvent::RosterUpdated(r) => {
                w.roster.retain(|o| o.id != r.id);
                w.roster.push(r.clone());
            }
            GameEvent::PlayerLeft { id } => w.roster.retain(|o| o.id != *id),
            GameEvent::CardPicked { id, card, .. } => {
                let who = w.roster.iter_mut().find(|r| r.id == *id);
                who.expect("somebody who is here").cards.push(*card);
            }
            GameEvent::MatchReset => {
                w.team_scores.fill(0);
                for r in &mut w.roster {
                    (r.score, r.kills, r.deaths) = (0, 0, 0);
                    r.cards.clear();
                }
            }
            GameEvent::RoundEnded { scores, team_scores, .. } => {
                w.team_scores = team_scores.clone();
                for r in &mut w.roster {
                    let score = scores.iter().find(|s| s.0 == r.id);
                    r.score = score.map_or(r.score, |s| s.1);
                }
            }
            GameEvent::PhaseChanged(phase) => w.phase = *phase,
            GameEvent::SettingsChanged(s) => w.settings = s.clone(),
            GameEvent::RoundSetup(s) => {
                w.setup = (**s).clone();
                w.team_scores.resize(s.teams as usize, 0);
            }
            GameEvent::MapChanged(map) => {
                w.map = (**map).clone();
                w.extra_props.clear();
            }
            GameEvent::HostChanged { id } => w.host = Some(*id),
            _ => {}
        }
    }

    /// Whether that is how things are.
    fn check(&mut self, truth: &Welcome, what: &str) {
        self.known.roster.sort_by_key(|r| r.id);
        let known = &self.known;
        for (a, b) in known.roster.iter().zip(&truth.roster) {
            assert_eq!(a, b, "{what}");
        }
        assert_eq!(known.roster.len(), truth.roster.len(), "{what}");
        assert_eq!(known.team_scores, truth.team_scores, "{what}");
        assert_eq!((known.host, &known.map), (truth.host, &truth.map), "{what}");
        let phase = |w: &Welcome| (w.phase.phase, w.phase.round);
        assert_eq!(phase(known), phase(truth), "{what}");
        assert_eq!(known.settings, truth.settings, "{what}");
        assert_eq!(known.setup, truth.setup, "{what}");
    }
}

#[derive(Default)]
struct Findings {
    rounds: u32,
    matches: u32,
    /// Largest encoded snapshot, and most reliable bytes for one person in one second.
    snapshot: usize,
    burst: usize,
    slowest: f64,
    longest: BTreeMap<String, u32>,
    refusals: BTreeSet<String>,
}

fn some_card(rng: &mut StdRng) -> CardId {
    CARDS.choose(rng).expect("there are cards").id
}

/// Whatever the host might come up with, sensible or not.
fn new_rules(rng: &mut StdRng, now: &RoomSettings, drastic: bool) -> RoomSettings {
    let mut s = now.clone();
    match rng.random_range(0..if drastic { 14 } else { 11 }) {
        0 => s.points_to_win = rng.random_range(1..=4),
        1 => s.bot_fill = rng.random_range(0..=7),
        2 => s.bot_level = BotLevel::ALL.choose(rng).copied(),
        3 => {
            let all = maps::all();
            let some = all.sample(rng, 3).map(|m| maps::slug(&m.name));
            s.maps = some.collect();
        }
        4 => {
            // An old map under a new name, as if from the workshop.
            let mut map = maps::all().choose(rng).expect("there are maps").clone();
            map.name = "Mine".into();
            s.custom_maps = vec![map];
        }
        5 => s.banned_cards = (0..40).map(|_| some_card(rng)).collect(),
        6 => {
            (s.hill_seconds, s.bomb_seconds, s.lives) =
                (rng.random_range(5..=20), rng.random_range(5..=12), rng.random_range(1..=5))
        }
        7 => s.mutators = Mutators::from_bits_truncate(rng.random_range(0..1024)),
        8 => s.friendly_fire = !s.friendly_fire,
        9 => s.public = !s.public,
        10 => s.max_players = rng.random_range(2..=8),
        11 => s.mode = *Mode::ALL.choose(rng).expect("some"),
        12 => s.teams = [0, 2, 3, 4][rng.random_range(0..4)],
        _ => s.maps = vec!["nowhere".into()],
    }
    s
}

fn anything(rng: &mut StdRng, me: PlayerId, room: &Room, drastic: bool) -> ClientMsg {
    let ids: Vec<PlayerId> = room.roster().map(|r| r.id).collect();
    let id = *ids.choose(rng).unwrap_or(&0);
    let level = *BotLevel::ALL.choose(rng).expect("some");
    let team = rng.random_bool(0.5).then(|| rng.random_range(0..4));
    match rng.random_range(0..18) {
        0..3 => ClientMsg::SetSettings(Box::new(new_rules(rng, room.settings(), drastic))),
        3 => ClientMsg::AddBot { level, team },
        4 => ClientMsg::RemoveBot { id },
        5 => ClientMsg::SetBot { id, level, team },
        6 => ClientMsg::SetTeam { team: rng.random_range(0..5) },
        7 => ClientMsg::ShuffleTeams,
        8 => ClientMsg::SetSpectating(true),
        9 | 10 => ClientMsg::SetSpectating(false),
        11 => ClientMsg::Chat(rng.random_range(0..20)),
        12 if room.host() == Some(me) => ClientMsg::Kick { target: id },
        12 | 13 => ClientMsg::CallVote { target: id },
        14 => ClientMsg::CastVote { yes: rng.random() },
        15 => ClientMsg::PickCard { offer_id: rng.random_range(0..40), index: rng.random() },
        16 => ClientMsg::SetProfile { name: "H".into(), look: PlayerLook::random(rng) },
        _ => ClientMsg::Emote(rng.random()),
    }
}

/// How long a phase may last, in seconds, if nobody interferes.
fn patience(phase: Phase, s: &RoomSettings) -> f32 {
    match phase {
        Phase::Warmup => 3.0,
        Phase::Countdown => 3.5,
        Phase::Playing => match s.mode {
            Mode::LastStanding => 40.0 + 20.0 + 15.0,
            Mode::KingOfTheHill => 60.0 + 100.0 + 16.0,
            Mode::HotPotato => 80.0 + 20.0 + 15.0,
            Mode::Stock => 40.0 * 2.0 + 20.0 + 15.0,
        },
        Phase::RoundEnd => 3.5,
        // Offers after a late start, and two of them.
        Phase::CardPick => 17.0,
        Phase::MatchEnd => 8.5,
    }
}

/// `chaos`: how often somebody does something, per second. `drastic`: also what ends matches.
fn play(config: RoomConfig, minutes: f32, people: usize, chaos: f64, drastic: bool) -> Findings {
    let what = format!("{:?} {} teams, seed {}", config.mode, config.teams, config.seed);
    let mut rng = StdRng::seed_from_u64(config.seed ^ 0x50a4);
    let mut room = Room::new(config);
    let mut clients: BTreeMap<PlayerId, Client> = BTreeMap::new();
    let mut gone: Vec<RejoinToken> = vec![];
    let mut found = Findings::default();
    let (mut phase, mut since) = (Phase::Warmup, 0);
    for tick in 0..ticks(60.0 * minutes) {
        let what = format!("{what}, tick {tick}");
        // Coming and going.
        let come = clients.len() < people && rng.random_bool((chaos / 60.0).clamp(0.01, 1.0));
        if come {
            let back = !gone.is_empty() && rng.random_bool(0.6);
            let token = back.then(|| gone.swap_remove(rng.random_range(0..gone.len())));
            let spectate = !clients.is_empty() && rng.random_bool(0.15);
            let guest = Guest { name: "H".into(), look: Default::default(), token, spectate };
            if let Ok(id) = room.admit(guest) {
                let first = room.drain_outbox(id);
                let Some(ServerMsg::Welcome(w)) = first.first() else { panic!("{first:?}") };
                over_the_wire(&first[0]);
                assert!(first[0].is_sane(), "{what}");
                let mut client = Client::new(w, rng.random());
                first[1..].iter().for_each(|m| client.hear(m));
                clients.insert(id, client);
            }
        }
        let ids: Vec<PlayerId> = clients.keys().copied().collect();
        if clients.len() > 1 && rng.random_bool(chaos / 60.0 * 0.15) {
            let id = *ids.choose(&mut rng).expect("two");
            gone.push(clients.remove(&id).expect("listed").token);
            room.leave(id);
        }
        for &id in &ids {
            if !clients.contains_key(&id) {
                continue;
            }
            if rng.random_bool(chaos / 60.0 / people as f64) {
                let msg = anything(&mut rng, id, &room, drastic);
                over_the_wire(&msg);
                room.handle_msg(id, msg);
            }
            let Some(client) = clients.get_mut(&id) else { continue };
            for msg in client.pilot.act() {
                over_the_wire(&msg);
                room.handle_msg(id, msg);
            }
        }

        let start = Instant::now();
        room.tick();
        found.slowest = found.slowest.max(start.elapsed().as_secs_f64() * 1e3);
        for (id, _) in room.take_removed() {
            clients.remove(&id);
        }
        for event in room.last_events() {
            match event {
                GameEvent::RoundEnded { .. } => found.rounds += 1,
                GameEvent::MatchEnded { cut_short: false, .. } => found.matches += 1,
                _ => {}
            }
        }

        // What everybody hears about it.
        for (&id, client) in &mut clients {
            let messages = room.drain_outbox(id);
            assert!(messages.len() < 40, "{what}: {} messages at once", messages.len());
            for msg in &messages {
                assert!(msg.is_sane(), "{what}: {msg:?}");
                client.hear(msg);
                if let ServerMsg::Error { message, .. } = msg {
                    found.refusals.insert(message.clone());
                }
            }
            if room.snapshot_due() {
                let snapshot = room.snapshot_for(id);
                for p in snapshot.players.iter().filter(|p| p.alive()) {
                    let at = p.pos.get();
                    assert!(at.x.is_finite() && at.y.is_finite(), "{what}: {p:?}");
                }
                let players = room.roster().filter(|r| !r.spectator).count();
                assert_eq!(snapshot.players.len(), players, "{what}");
                let msg = ServerMsg::Snapshot(snapshot);
                assert!(msg.is_sane(), "{what}: {msg:?}");
                found.snapshot = found.snapshot.max(over_the_wire(&msg));
                client.pilot.observe(&msg);
            }
            if tick % 60 == 59 {
                found.burst = found.burst.max(std::mem::take(&mut client.bytes));
            }
            if !messages.is_empty() {
                client.check(&room.welcome_for(id), &what);
            }
        }

        // Does it go on?
        let fighters = room.roster().filter(|r| !r.spectator).count();
        assert!(fighters <= MAX_PLAYERS, "{what}: {fighters} players");
        let now = room.phase().phase;
        if now != phase || fighters < 2 || clients.is_empty() {
            (phase, since) = (now, tick);
        }
        let waited = (tick - since) as f32 / 60.0;
        assert!(waited < patience(phase, room.settings()), "{what}: stuck in {phase:?}");
        let longest = found.longest.entry(format!("{phase:?}")).or_default();
        *longest = (*longest).max(tick - since);
    }
    found
}

fn everything(minutes: f32, seeds: u64) {
    for seed in 0..seeds {
        for mode in Mode::ALL {
            for teams in [0, 2, 4] {
                for (mutators, chaos, drastic) in [
                    (Mutators::empty(), 0.0, false),
                    (Mutators::all() - Mutators::ONE_HIT, 0.5, false),
                    (Mutators::RUSH | Mutators::ONE_HIT | Mutators::DOUBLE_PICKS, 6.0, true),
                ] {
                    let seed = seed * 100 + teams as u64;
                    let config = RoomConfig {
                        mode,
                        teams,
                        mutators,
                        seed,
                        bot_fill: 6,
                        points_to_win: 3,
                        ..Default::default()
                    };
                    let people = if chaos == 0.0 { 2 } else { 7 };
                    let f = play(config, minutes, people, chaos, drastic);
                    let longest: Vec<String> =
                        f.longest.iter().map(|(p, t)| format!("{p} {}", t / 60)).collect();
                    println!(
                        "{mode:?} {teams} teams, chaos {chaos}: {} rounds, {} matches; snapshot \
                         {} B, {} B/s reliable, slowest tick {:.1} ms; {}",
                        f.rounds,
                        f.matches,
                        f.snapshot,
                        f.burst,
                        f.slowest,
                        longest.join(", ")
                    );
                    if chaos > 5.0 && minutes > 5.0 {
                        println!("    refused: {:?}", f.refusals);
                    }
                    assert!(f.rounds > 0 || minutes < 3.0, "nothing happened");
                }
            }
        }
    }
}

#[test]
fn everything_at_once() {
    everything(0.7, 1);
}

#[test]
#[ignore = "takes minutes"]
fn everything_for_a_long_time() {
    let minutes = std::env::var("SOAK").ok().and_then(|m| m.parse().ok()).unwrap_or(30.0);
    everything(minutes, 1);
}
