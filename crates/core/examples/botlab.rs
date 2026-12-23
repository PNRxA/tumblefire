//! Watches bots play each other at full speed and prints how they do. For tuning.
//!
//! cargo run --release -p tumblefire-core --example botlab -- [bots] [minutes] [seed] [options]
//!
//! Options: `mode=last|hill|potato|stock`, `teams=2`, `levels=beginner,expert` (dealt out in
//! turn; otherwise mixed), `mutators=<bits>`, `quiet` (only the totals).

use std::collections::BTreeMap;
use std::time::Instant;
use tumblefire_core::bots::BotLevel;
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;
use tumblefire_core::room::{Room, RoomConfig};
use tumblefire_core::ticks;

#[derive(Default)]
struct Tally {
    rounds: u32,
    wins: u32,
    kills: u32,
    shots: u32,
    hits: u32,
    pulses: u32,
    deflects: u32,
    deaths: BTreeMap<String, u32>,
}

fn main() {
    let (options, numbers): (Vec<String>, Vec<String>) =
        std::env::args().skip(1).partition(|a| a.parse::<u64>().is_err());
    let mut args = numbers.iter().map(|a| a.parse::<u64>().expect("a number"));
    let bots = args.next().unwrap_or(4) as u8;
    let minutes = args.next().unwrap_or(30) as f32;
    let seed = args.next().unwrap_or(1);
    let mut config = RoomConfig { bot_fill: bots, attract: true, seed, ..Default::default() };
    let mut quiet = false;
    for option in &options {
        let (key, value) = option.split_once('=').unwrap_or((option, ""));
        match key {
            "mode" => {
                config.mode = match value {
                    "last" => Mode::LastStanding,
                    "hill" => Mode::KingOfTheHill,
                    "potato" => Mode::HotPotato,
                    "stock" => Mode::Stock,
                    _ => panic!("no such mode: {value}"),
                }
            }
            "teams" => config.teams = value.parse().expect("a number"),
            "mutators" => {
                let bits = value.parse().expect("a number");
                config.mutators = Mutators::from_bits_truncate(bits);
            }
            "levels" => {
                let named = |name: &str| {
                    let mut all = BotLevel::ALL.into_iter();
                    let level = all.find(|l| format!("{l:?}").eq_ignore_ascii_case(name));
                    level.unwrap_or_else(|| panic!("no such level: {name}"))
                };
                let levels: Vec<BotLevel> = value.split(',').map(named).collect();
                config.bots =
                    levels.into_iter().cycle().take(bots as usize).map(Into::into).collect();
                config.bot_fill = 0;
            }
            "quiet" => quiet = true,
            _ => panic!("no such option: {option}"),
        }
    }
    let teams = config.teams;
    let mut room = Room::new(config);
    let mut lengths: Vec<f32> = vec![];
    let mut spread: BTreeMap<Side, u32> = BTreeMap::new();
    let mut started = 0;
    let mut hill = [0u32; 3];
    // Who is beyond the side line since when; and how those trips ended.
    let mut away: BTreeMap<PlayerId, Tick> = BTreeMap::new();
    let (mut lost, mut returned) = ([0u32; 3], vec![]);

    let mut tallies: BTreeMap<BotLevel, Tally> = BTreeMap::new();
    let (mut rounds, mut draws, mut matches, mut sudden, mut fighting) = (0, 0, 0, 0, 0u32);
    let mut per_map: BTreeMap<String, (u32, u32, BTreeMap<String, u32>)> = BTreeMap::new();
    let (mut slowest, start) = (0.0f64, Instant::now());
    let total = ticks(60.0) * minutes as u32;
    for _ in 0..total {
        let playing = room.phase().phase == Phase::Playing;
        let before = Instant::now();
        room.tick();
        slowest = slowest.max(before.elapsed().as_secs_f64());
        fighting += playing as u32;
        if playing {
            per_map.entry(room.sim().map().def.name.clone()).or_default().1 += 1;
        }
        if playing && let Objective::Hill { owner, contested, .. } = room.snapshot_for(0).objective
        {
            hill[if contested { 2 } else { owner.is_some() as usize }] += 1;
        }
        if !playing {
            started = room.sim().tick();
            away.clear();
        }
        let map = &room.sim().map().def;
        let line = map.half_size.x + map.kill_margin;
        for p in room.sim().player_states().iter().filter(|p| playing && p.alive()) {
            if p.pos.get().x.abs() > line {
                away.entry(p.id).or_insert(room.sim().tick());
            } else if let Some(since) = away.remove(&p.id) {
                returned.push((room.sim().tick() - since) as f32 / 60.0);
            }
        }
        for event in room.last_events().to_vec() {
            let level = |id: PlayerId| room.bot_level(id);
            let mut on = |id: PlayerId, f: &mut dyn FnMut(&mut Tally)| {
                if let Some(level) = level(id) {
                    f(tallies.entry(level).or_default());
                }
            };
            match event {
                GameEvent::RoundEnded { winner, scores, team, .. } => {
                    rounds += 1;
                    lengths.push((room.sim().tick() - started) as f32 / 60.0);
                    let side = winner.map(Side::Player).or(team.map(Side::Team));
                    if let Some(side) = side {
                        *spread.entry(side).or_default() += 1;
                    }
                    per_map.entry(room.sim().map().def.name.clone()).or_default().0 += 1;
                    for (id, _) in scores {
                        on(id, &mut |t| t.rounds += 1);
                    }
                    match side {
                        Some(Side::Player(id)) => on(id, &mut |t| t.wins += 1),
                        Some(Side::Team(team)) => {
                            let mates = room.roster().filter(|r| r.team == Some(team));
                            mates.for_each(|r| on(r.id, &mut |t| t.wins += 1));
                        }
                        None => draws += 1,
                    }
                }
                GameEvent::MatchEnded { .. } => matches += 1,
                GameEvent::SuddenDeath => sudden += 1,
                GameEvent::ShotFired { id, pellets, .. } if playing => {
                    on(id, &mut |t| t.shots += pellets as u32)
                }
                GameEvent::Damaged { source: Some(by), kind: DamageKind::Bullet, .. }
                    if playing =>
                {
                    on(by, &mut |t| t.hits += 1)
                }
                GameEvent::PulseUsed { id, .. } if playing => on(id, &mut |t| t.pulses += 1),
                GameEvent::BulletDeflected { by, .. } => on(by, &mut |t| t.deflects += 1),
                GameEvent::Died { id, killer, cause, pos, .. } if playing => {
                    let map = &room.sim().map().def;
                    let (pos, line) = (pos.get(), map.half_size + vec2(1.0, 1.0) * map.kill_margin);
                    away.remove(&id);
                    if cause == DamageKind::RingOut {
                        let (below, aside) = (pos.y > line.y, pos.x.abs() > line.x);
                        lost[if !below { 0 } else { 1 + aside as usize }] += 1;
                    }
                    let credit = if killer.is_some() { "" } else { " (own fault)" };
                    let causes =
                        &mut per_map.entry(room.sim().map().def.name.clone()).or_default().2;
                    *causes.entry(format!("{cause:?}{credit}")).or_default() += 1;
                    on(id, &mut |t| {
                        *t.deaths.entry(format!("{cause:?}{credit}")).or_default() += 1
                    });
                    if let Some(k) = killer {
                        on(k, &mut |t| t.kills += 1);
                    }
                }
                _ => {}
            }
        }
    }
    let elapsed = start.elapsed().as_secs_f64();
    println!(
        "{bots} bots, {minutes} min: {matches} matches, {rounds} rounds, {draws} draws, {sudden} sudden deaths"
    );
    lengths.sort_by(f32::total_cmp);
    let at = |share: f32| lengths.get((lengths.len() as f32 * share) as usize).unwrap_or(&0.0);
    println!("rounds: median {:.1} s, 90% under {:.1} s", at(0.5), at(0.9));
    let on_hill: u32 = hill.iter().sum();
    if on_hill > 0 {
        let [empty, held, contested] = hill.map(|n| 100 * n / on_hill);
        println!("hill: {empty}% empty, {held}% held, {contested}% contested");
    }
    let wins: Vec<u32> = spread.values().copied().collect();
    println!("wins per {}: {wins:?}", if teams > 0 { "team" } else { "bot" });
    println!("average fight {:.1} s", fighting as f32 / 60.0 / rounds.max(1) as f32);
    let [side, below, corner] = lost;
    println!("ring-outs: {side} at the side, {below} below, {corner} below and beyond the side");
    returned.sort_by(f32::total_cmp);
    println!(
        "trips over the side line: {} came back, half of them within {:.1} s, the last after {:.1} s",
        returned.len(),
        returned.get(returned.len() / 2).unwrap_or(&0.0),
        returned.last().unwrap_or(&0.0)
    );
    println!(
        "{:.3} ms per tick on average, {:.1} ms at worst",
        elapsed * 1000.0 / total as f64,
        slowest * 1000.0
    );
    for (map, (rounds, ticks, causes)) in per_map.into_iter().filter(|_| !quiet) {
        let seconds = ticks as f32 / 60.0 / rounds.max(1) as f32;
        let total: u32 = causes.values().sum();
        let own: u32 = causes.iter().filter(|(c, _)| c.contains("own")).map(|(_, n)| n).sum();
        let share = 100.0 * own as f32 / total.max(1) as f32;
        println!(
            "  {map}: {rounds} rounds, {seconds:.1} s, {total} deaths, {share:.0}% own fault\n      {causes:?}"
        );
    }
    for (level, t) in tallies {
        println!(
            "{level:?}: wins {:.0}% of rounds, {:.2} kills/round, accuracy {:.0}%, {:.1} shots {:.2} pulses {:.2} deflections per round\n    deaths {:?}",
            100.0 * t.wins as f32 / t.rounds.max(1) as f32,
            t.kills as f32 / t.rounds.max(1) as f32,
            100.0 * t.hits as f32 / t.shots.max(1) as f32,
            t.shots as f32 / t.rounds.max(1) as f32,
            t.pulses as f32 / t.rounds.max(1) as f32,
            t.deflects as f32 / t.rounds.max(1) as f32,
            t.deaths,
        );
    }
}
