//! `cargo test --release -p tumblefire-core --test perf -- --nocapture` prints the numbers. What is
//! tested is the amount of work, since the time depends on what else the machine does; with
//! `TIMED=1` in the environment, the time as well.

use std::time::Instant;
use tumblefire_core::bots::THINKING;
use tumblefire_core::cards::CARDS;
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;
use tumblefire_core::room::{Room, RoomConfig};
use tumblefire_core::sim::Sim;
use tumblefire_core::stats::Stats;
use tumblefire_core::{Vec2, maps, ticks};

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

/// `n` times a polygon with a dozen corners, on top of each other: a few bytes in a share code.
fn stack(n: usize, half: Vec2, y: f32) -> impl Iterator<Item = StaticDef> {
    let corner = |i: usize| {
        let to = Vec2::from_angle((i as f32 + 0.5) / 12.0 * std::f32::consts::TAU);
        vec2(to.x * half.x, to.y * half.y)
    };
    let shape = Shape::Poly { points: (0..12).map(corner).collect() };
    let block = move |i| StaticDef::block(0.0, y + i as f32 * 0.001, 1.0, 1.0);
    (0..n).map(move |i| StaticDef { shape: shape.clone(), ..block(i) })
}

/// As big as can be, and full of things that cost the physics next to nothing.
fn demanding_maps() -> Vec<MapDef> {
    let map = |name: &str, floor: f32, statics: Vec<StaticDef>| MapDef {
        name: name.into(),
        half_size: vec2(32.0, 18.0),
        kill_margin: 1.5,
        spawns: (0..8).map(|i| vec2(i as f32 * 6.0 - 21.0, floor - 0.6)).collect(),
        statics,
        ..Default::default()
    };
    let block = |y: f32| StaticDef::block(0.0, y + 0.5, 60.0, 1.0);
    let with = |y: f32, more: &mut dyn Iterator<Item = StaticDef>| {
        std::iter::once(block(y)).chain(more).collect()
    };
    let shelf = |i: usize| StaticDef {
        one_way: true,
        ..StaticDef::block((i % 8) as f32 * 7.6 - 26.6, 8.0 - (i / 8) as f32 * 2.2, 6.0, 0.3)
    };
    let mut caves = stack(33, vec2(37.0, 8.0), -9.0);
    vec![
        map("Out of Reach", 9.5, with(9.5, &mut stack(65, vec2(37.5, 1.5), 14.0))),
        map("Underfoot", 9.5, with(9.5, &mut stack(65, vec2(37.5, 1.5), 11.0))),
        map("Boulder", -11.0, with(-11.0, &mut stack(65, vec2(30.0, 12.0), 4.0))),
        map("Cave", 0.9, with(0.9, &mut caves.by_ref().chain(stack(33, vec2(37.0, 8.0), 9.4)))),
        map("Shelves", 9.5, with(9.5, &mut (0..88).map(shelf))),
    ]
}

/// The physics have [`maps::validate_fully`] to keep them from having too much to do, but that does
/// not say how much there is for bots to think about.
#[test]
fn bots_do_not_think_for_too_long() {
    let built_in = maps::all();
    let demanding = demanding_maps();
    for (map, mode) in built_in
        .iter()
        .chain(&demanding)
        .flat_map(|m| [(m, Mode::LastStanding), (m, Mode::KingOfTheHill)])
    {
        assert_eq!(maps::validate_fully(map), Ok(()), "{}", map.name);
        let ours = built_in.contains(map);
        let config = RoomConfig {
            maps: vec![map.clone()],
            bots: vec![BotLevel::Expert.into(); 8],
            bot_fill: 0,
            attract: true,
            mode,
            seed: 1,
            ..Default::default()
        };
        let mut room = Room::new(config);
        let (mut total, mut loading, mut most, mut deaths) = (0, 0, 0, 0);
        // What there is to know about a map takes longer to find out, once on every new one.
        let mut known = None;
        let seconds = if ours { 10.0 } else { 45.0 };
        for _ in 0..ticks(seconds) {
            let before = room.sim().map().started;
            room.tick();
            let work = room.thinking();
            total += work;
            let loaded = room.sim().map().started != before;
            if loaded || known != Some(before) {
                loading = loading.max(work);
            } else {
                most = most.max(work);
            }
            known = Some(before);
            let died = |e: &&GameEvent| matches!(e, GameEvent::Died { .. });
            deaths += room.last_events().iter().filter(died).count();
        }
        let mean = total / ticks(seconds) as u64;
        println!(
            "{} {mode:?}: {mean} on average, {most} at most, {loading} at first, {deaths} deaths",
            map.name
        );
        if ours {
            // They have all the time they want.
            assert!(most < THINKING * 3 / 4 && mean < THINKING / 10, "{}", map.name);
            assert!(loading < THINKING * 3 / 2, "{}", map.name);
        } else {
            // A few questions more after it has run out.
            assert!(most < THINKING + THINKING / 10, "{}", map.name);
            assert!(mean < THINKING / 2, "{}", map.name);
            assert!(loading < THINKING * 9, "{}", map.name);
            assert!(deaths > 5, "{}: only {deaths} deaths", map.name);
        }
    }
}
