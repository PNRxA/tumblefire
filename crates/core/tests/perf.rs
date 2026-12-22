//! `cargo test --release -p tumblefire-core --test perf -- --nocapture` prints the numbers. What is
//! tested is the amount of work, since the time depends on what else the machine does; with
//! `TIMED=1` in the environment, the time as well.

use std::time::Instant;
use tumblefire_core::cards::CARDS;
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;
use tumblefire_core::sim::Sim;
use tumblefire_core::stats::Stats;
use tumblefire_core::{Vec2, maps};

/// 8 blobs, at least 80 bullets and 40 props that never come to rest.
#[test]
fn worst_case_tick() {
    crowd(4, |_| {}, 80, 36);
}

/// The same in the water, with everything that the cards can leave about.
#[test]
fn worst_case_tick_with_gadgets() {
    let low_tide = maps::all().iter().position(|m| m.name == "Low Tide").expect("exists");
    let cards = |s: &mut Stats| {
        let all = ["Sinkhole", "Sinkhole", "Molasses", "Molasses", "Potholes", "Potholes"];
        let more = ["Pet Moon", "Pet Moon", "Second Opinion", "Fish Story", "Understudy"];
        for name in all.iter().chain(&more) {
            let card = CARDS.iter().find(|c| c.name == *name).expect("a card");
            (card.apply)(s);
        }
        s.fire_interval = 0.1;
        s.damage = 1.0;
        s.pulse_cooldown = 0.5;
    };
    crowd(low_tide, cards, 80, 12);
}

/// The busiest of the maps with machines, and all that the third wave of cards adds to every hit.
#[test]
fn worst_case_tick_with_machines() {
    let cards = |s: &mut Stats| {
        for card in CARDS.iter().filter(|c| (74..=101).contains(&c.id.0)) {
            (0..card.max_stacks).for_each(|_| (card.apply)(s));
        }
        (s.fire_interval, s.damage, s.pulse_cooldown, s.toll) = (0.1, 1.0, 0.5, 0.0);
    };
    for name in ["Sugar Rush", "Night Shift", "Pressing Matters"] {
        let map = maps::all().iter().position(|m| m.name == name).expect("exists");
        print!("{name}: ");
        crowd(map, cards, 40, 3);
    }
}

fn crowd(map: usize, cards: impl Fn(&mut Stats), enough: usize, crates: usize) {
    let mut stats = Stats {
        fire_interval: 0.1,
        magazine: 60,
        reload_time: 0.25,
        pellets: 2,
        bounces: 12,
        homing: 1.0,
        damage: 1.0,
        knockback: 3.0,
        ..Default::default()
    };
    cards(&mut stats);
    stats.sanitize();

    let mut map = maps::all().swap_remove(map);
    for prop in &mut map.props {
        prop.hp = None;
    }
    let mut sim = Sim::new(map, 1);
    for i in 0..15 {
        let at = vec2(i as f32 * 1.6 - 11.0, -6.0);
        sim.spawn_prop(PropDef::new(PropKind::Crate, Shape::rect(0.9, 0.9), at));
    }
    for id in 0..8 {
        sim.add_blob(id, stats.clone());
        let at = sim.map().def.spawns[id as usize];
        sim.spawn_blob(id, at, 0, SpawnKind::RoundStart);
    }
    let (mut times, mut work, mut bullets, mut props, mut gadgets) = (vec![], vec![], 0, 0, 0);
    for tick in 1..=900_u32 {
        for id in 0..8_u8 {
            let aim = Vec2::from_angle(tick as f32 * 0.07 + id as f32) * 10.0;
            let axis = if (tick / 40 + id as u32).is_multiple_of(2) { 1.0 } else { -1.0 };
            let mut buttons = Buttons::FIRE;
            buttons.set(Buttons::JUMP, tick.is_multiple_of(30));
            buttons.set(Buttons::PULSE, tick.is_multiple_of(50));
            sim.set_input(id, InputFrame::new(tick, axis, aim, buttons));
            if !sim.blobs()[&id].alive() {
                let at = sim.map().def.spawns[id as usize];
                sim.spawn_blob(id, at, 0, SpawnKind::Respawn);
            }
        }
        let start = Instant::now();
        sim.step();
        times.push(start.elapsed().as_secs_f64() * 1e3);
        sim.drain_events();
        work.push(sim.workload());
        bullets += sim.bullets().len();
        props += sim.props().len();
        gadgets = gadgets.max(sim.gadget_states().len());
    }
    times.sort_by(f64::total_cmp);
    let mean = times.iter().sum::<f64>() / times.len() as f64;
    let median = times[times.len() / 2];
    let (p99, max) = (times[times.len() * 99 / 100], times[times.len() - 1]);
    let (bullets, props) = (bullets / 900, props / 900);
    println!(
        "{bullets} bullets, {props} props, up to {gadgets} gadgets: mean {mean:.3} median {median:.3} p99 {p99:.3} max {max:.3} ms"
    );
    work.sort();
    let most = work[work.len() - 1];
    println!("at most {most} things to deal with");
    assert!(bullets >= enough && props >= crates, "not much of a worst case");
    assert!(most < 350, "{most} things to deal with in a tick");
    if std::env::var_os("TIMED").is_none() {
        return;
    }
    // Unoptimised builds get more. The mean would also count the times when it was somebody
    // else's turn.
    let limit = if cfg!(debug_assertions) { 10.0 } else { 1.0 };
    assert!(median < limit, "{median} ms");
}
