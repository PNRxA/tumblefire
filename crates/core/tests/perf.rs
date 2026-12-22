//! `cargo test --release -p tumblefire-core --test perf -- --nocapture` prints the numbers.

use std::time::Instant;
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;
use tumblefire_core::sim::Sim;
use tumblefire_core::stats::Stats;
use tumblefire_core::{Vec2, maps};

/// 8 blobs, at least 80 bullets and 40 props that never come to rest.
#[test]
fn worst_case_tick() {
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
    stats.sanitize();

    let mut map = maps::all().swap_remove(4);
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
    let (mut times, mut bullets, mut props) = (vec![], 0, 0);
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
        bullets += sim.bullets().len();
        props += sim.props().len();
    }
    times.sort_by(f64::total_cmp);
    let mean = times.iter().sum::<f64>() / times.len() as f64;
    let (p99, max) = (times[times.len() * 99 / 100], times[times.len() - 1]);
    let (bullets, props) = (bullets / 900, props / 900);
    println!("{bullets} bullets, {props} props: mean {mean:.3} p99 {p99:.3} max {max:.3} ms");
    assert!(bullets >= 80 && props >= 36, "not much of a worst case");
    // Generous, since tests share the machine; unoptimised builds get more.
    let limit = if cfg!(debug_assertions) { 10.0 } else { 1.0 };
    assert!(mean < limit, "{mean} ms");
}
