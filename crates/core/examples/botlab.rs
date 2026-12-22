//! Watches bots play each other at full speed and prints how they do. For tuning.
//!
//! cargo run --release -p tumblefire-core --example botlab -- [bots] [minutes] [seed]

use std::collections::BTreeMap;
use std::time::Instant;
use tumblefire_core::bots::BotLevel;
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
    let mut args = std::env::args().skip(1).map(|a| a.parse::<u64>().expect("a number"));
    let bots = args.next().unwrap_or(4) as u8;
    let minutes = args.next().unwrap_or(30) as f32;
    let seed = args.next().unwrap_or(1);
    let mut room =
        Room::new(RoomConfig { bot_fill: bots, attract: true, seed, ..Default::default() });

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
        for event in room.last_events().to_vec() {
            let level = |id: PlayerId| room.bot_level(id);
            let mut on = |id: PlayerId, f: &mut dyn FnMut(&mut Tally)| {
                if let Some(level) = level(id) {
                    f(tallies.entry(level).or_default());
                }
            };
            match event {
                GameEvent::RoundEnded { winner, scores, .. } => {
                    rounds += 1;
                    per_map.entry(room.sim().map().def.name.clone()).or_default().0 += 1;
                    for (id, _) in scores {
                        on(id, &mut |t| t.rounds += 1);
                    }
                    match winner {
                        Some(id) => on(id, &mut |t| t.wins += 1),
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
                GameEvent::Died { id, killer, cause, .. } if playing => {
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
    println!("average fight {:.1} s", fighting as f32 / 60.0 / rounds.max(1) as f32);
    println!(
        "{:.3} ms per tick on average, {:.1} ms at worst",
        elapsed * 1000.0 / total as f64,
        slowest * 1000.0
    );
    for (map, (rounds, ticks, causes)) in per_map {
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
