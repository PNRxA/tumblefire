use tumblefire_core::protocol::*;
use tumblefire_core::sim::Sim;
use tumblefire_core::stats::Stats;
use tumblefire_core::{Vec2, maps};

fn alive(sim: &Sim) -> usize {
    sim.blobs().values().filter(|b| b.alive()).count()
}

/// Every spawn point is clear, and somebody who does nothing there lands close by, unhurt.
#[test]
fn spawns_are_safe() {
    for map in maps::all() {
        for (i, &spawn) in map.spawns.iter().enumerate() {
            let mut sim = Sim::new(map.clone(), 1);
            sim.add_blob(0, Stats::default());
            sim.spawn_blob(0, spawn, 0, SpawnKind::RoundStart);
            sim.step();
            let moved = sim.blob_pos(0).unwrap().distance(spawn);
            assert!(moved < 0.05, "{} spawn {i} is inside something: {moved}", map.name);
            for _ in 0..60 {
                sim.step();
            }
            let state = sim.player_states()[0];
            let what = format!("{} spawn {i}: {state:?}", map.name);
            assert!(state.alive() && state.hp == 100, "{what}");
            assert!(state.flags.contains(PlayerFlags::GROUNDED), "not on the ground, {what}");
            assert!(state.pos.get().distance(spawn) < 1.6, "{what}");
        }
    }
}

/// Eight blobs mashing buttons for ten seconds: finite, bounded, and the arena survives.
#[test]
fn busy_maps_stay_sane() {
    for map in maps::all() {
        let name = map.name.clone();
        let mut sim = Sim::new(map.clone(), 7);
        for id in 0..8 {
            sim.add_blob(id, Stats::default());
            sim.spawn_blob(id, map.spawns[id as usize], 60, SpawnKind::RoundStart);
        }
        let mut deaths = 0;
        for tick in 1..=600_u32 {
            for id in 0..8_u8 {
                let phase = tick / 25 + id as u32 * 5;
                let axis = [1.0, 0.4, -1.0, -0.6, 0.0][(phase % 5) as usize];
                let mut buttons = Buttons::empty();
                buttons.set(Buttons::JUMP, (tick + id as u32 * 9) % 45 < 3);
                buttons.set(Buttons::FIRE, phase.is_multiple_of(3));
                buttons.set(Buttons::PULSE, tick % 97 == id as u32);
                let aim = Vec2::from_angle(tick as f32 * 0.05 + id as f32) * 9.0;
                sim.set_input(id, InputFrame::new(tick, axis, aim, buttons));
                if !sim.blobs()[&id].alive() {
                    deaths += 1;
                    let at = map.spawns[(tick as usize + id as usize) % map.spawns.len()];
                    sim.spawn_blob(id, at, 60, SpawnKind::Respawn);
                }
            }
            sim.step();
            for p in sim.player_states() {
                let speed = p.vel.get().length();
                assert!(speed < 45.0 && p.pos.get().length() < 40.0, "{name}: {p:?}");
            }
            sim.drain_events();
        }
        assert!(alive(&sim) >= 6, "{name}");
        assert!(deaths < 60, "{name}: {deaths} deaths in ten seconds");
        println!("{name}: {deaths} deaths, {} of {} props", sim.props().len(), map.props.len());
    }
}

/// Left alone, everything that is not driven by a motor or a moving platform comes to rest, and
/// nothing falls off or breaks.
#[test]
fn props_come_to_rest() {
    for map in maps::all() {
        // Luggage goes around for ever.
        let driven = map.statics.iter().any(|s| s.belt != 0.0);
        let mut sim = Sim::new(map.clone(), 1);
        for _ in 0..900 {
            sim.step();
        }
        assert_eq!(sim.props().len(), map.props.len(), "{}", map.name);
        let before = sim.prop_states();
        for _ in 0..60 {
            sim.step();
        }
        for (a, b) in before.iter().zip(sim.prop_states()) {
            let kind = map.props[a.id as usize].kind;
            if kind != PropKind::Spinner && !driven {
                let moved = a.pos.get().distance(b.pos.get());
                assert!(moved < 0.12, "{}: {kind:?} {} moved {moved}", map.name, a.id);
            }
            assert!(driven || b.hp.get() == 1.0, "{}: {kind:?} {} is damaged", map.name, a.id);
        }
    }
}

/// The last refuge in sudden death has a floor to stand on.
#[test]
fn final_zone_is_standable() {
    for map in maps::all() {
        let safe = map.safe_half_size(1.0);
        let inside = |p: &&Vec2| p.x.abs() < safe.x && p.y.abs() < safe.y;
        let mut spawns = map.spawns.iter().filter(inside);
        // Maps without a spawn point there have their seesaw instead.
        assert!(spawns.next().is_some() || map.name == "Proving Ground", "{}", map.name);
    }
}

/// Whoever joins in the middle of a round falls in from above, everywhere into the arena.
#[test]
fn dropping_in_is_safe() {
    for map in maps::all() {
        for (i, spawn) in map.spawns.iter().enumerate() {
            let mut sim = Sim::new(map.clone(), 1);
            sim.add_blob(0, Stats::default());
            let top = Vec2 { x: spawn.x, y: -map.half_size.y - 1.0 };
            sim.spawn_blob(0, top, 120, SpawnKind::DropIn);
            // The shield does not help against leaving the arena.
            for tick in 0..120 {
                sim.step();
                assert!(sim.blobs()[&0].alive(), "{} spawn {i}: dead after {tick}", map.name);
            }
            let at = sim.blob_pos(0).unwrap();
            let inside = at.x.abs() < map.half_size.x && at.y.abs() < map.half_size.y;
            assert!(inside, "{} spawn {i}: {at:?}", map.name);
        }
    }
}
