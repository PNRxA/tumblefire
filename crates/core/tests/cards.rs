//! Every card, one by one and in piles: the printed numbers are true, it does something in the
//! arena, and nothing it does is out of bounds.

use std::time::Instant;
use tumblefire_core::cards::{self, CARDS, CardDef, CardId};
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;
use tumblefire_core::room::{Room, RoomConfig};
use tumblefire_core::sim::Sim;
use tumblefire_core::stats::Stats;
use tumblefire_core::{TICK_RATE, maps, ticks};

fn pile(names: &[(&str, usize)]) -> Vec<CardId> {
    let id = |name| cards::CARDS.iter().find(|c| c.name == name).expect(name).id;
    names.iter().flat_map(|&(name, n)| vec![id(name); n]).collect()
}

/// `+40% health` -> (0.4, "health"), `x3 damage` -> (2.0, "damage"). `None` for prose.
fn percentage(line: &str) -> Option<(f32, &str)> {
    let (number, what) = line.split_once(' ')?;
    if let Some(factor) = number.strip_prefix('x') {
        return Some((factor.parse::<f32>().ok()? - 1.0, what));
    }
    Some((number.strip_suffix('%')?.parse::<f32>().ok()? / 100.0, what))
}

#[test]
fn cards_tell_the_truth() {
    let base = Stats::default();
    let mut checked = 0;
    for card in CARDS {
        let s = Stats::from_cards(&[card.id]);
        for (line, _) in card.lines {
            // "+80% weight: much harder to shove"
            let line = line.split(':').next().unwrap();
            if let Some(n) = line.strip_suffix(" ammo").and_then(|n| n.parse::<i32>().ok()) {
                assert_eq!(s.magazine as i32 - base.magazine as i32, n, "{}: {line}", card.name);
                checked += 1;
                continue;
            }
            let Some((share, what)) = percentage(line) else { continue };
            let (before, after) = match what {
                "health" => (base.max_hp, s.max_hp),
                "size" => (base.radius, s.radius),
                "speed" => (base.speed, s.speed),
                "weight" => (base.density, s.density),
                "jump height" => (base.jump_speed * base.jump_speed, s.jump_speed * s.jump_speed),
                "gravity" => (base.gravity_scale, s.gravity_scale),
                "damage taken" => (base.damage_taken, s.damage_taken),
                "damage" | "damage each" | "damage up close" => (base.damage, s.damage),
                "fire rate" => (1.0 / base.fire_interval, 1.0 / s.fire_interval),
                "reload time" => (base.reload_time, s.reload_time),
                "bullet speed" => (base.bullet_speed, s.bullet_speed),
                "bullet size" => (base.bullet_radius, s.bullet_radius),
                "recoil" => (base.recoil, s.recoil),
                "knockback" => (base.knockback, s.knockback),
                "pulse size" => (base.pulse_radius, s.pulse_radius),
                "pulse force" => (base.pulse_strength, s.pulse_strength),
                "pulse cooldown" => (base.pulse_cooldown, s.pulse_cooldown),
                "damage per bounce" => (1.0, 1.0 + s.bounce_damage),
                "damage per metre flown (max +150%)" => (1.0, 1.0 + s.distance_damage),
                // Those that depend on something are checked with the prose.
                what if what.starts_with("of bullets ")
                    || what.starts_with("damage for ")
                    || what.starts_with("damage to ")
                    || what.starts_with("damage from ") =>
                {
                    continue;
                }
                "damage and fire rate below 40% health" => (1.0, 1.0 + s.rage),
                _ => panic!("{}: what is {what:?}?", card.name),
            };
            let real = after / before - 1.0;
            assert!((real - share).abs() < 0.03, "{}: {line:?} is {real:+.2}", card.name);
            checked += 1;
        }
        // Upsides are up, downsides are down.
        for &(line, good) in card.lines {
            let Some((share, what)) = percentage(line) else { continue };
            if what.starts_with("damage from ") {
                assert_eq!(good, share < 0.0, "{}: {line}", card.name);
                continue;
            }
            let bad_to_have = ["size", "damage taken", "reload time", "recoil", "pulse cooldown"];
            let less = bad_to_have.contains(&what) || what == "gravity";
            assert_eq!(good, (share > 0.0) != less, "{}: {line}", card.name);
        }
    }
    assert!(checked > 90, "{checked}");
}

/// Numbers in the middle of a sentence, for the behaviours that have a field of their own.
#[test]
fn prose_tells_the_truth() {
    type Claim = (&'static str, &'static str, fn(&Stats) -> f32);
    let claims: &[Claim] = &[
        ("Stubborn Streak", "45% less", |s| s.sturdy * 100.0),
        ("Tourist Trap", "by 15", |s| s.travel_heal),
        ("Battering Lamb", "40 damage", |s| s.ram),
        ("Bad Landing", "45 damage", |s| s.stomp),
        ("Pet Moon", "+1 small moon", |s| s.moons as f32),
        ("Deep Breath", "+90% damage", |s| s.rested_shot * 100.0),
        ("Running Start", "+60% damage", |s| s.momentum * 100.0),
        ("Potholes", "40 damage", |s| s.mine),
        ("Fish Story", "15% per metre", |s| s.swell * 100.0),
        ("Second Opinion", "+1 bounce", |s| s.bounces as f32),
        ("Loose Fuse", "50 damage", |s| s.prop_fuse),
        ("Sinkhole", "0.9 s", |s| s.well),
        ("Molasses", "2.5 s", |s| s.molasses),
        ("Understudy", "35 damage", |s| s.decoy),
        ("Spare Self", "25% health", |_| 25.0),
        ("Group Hug", "12 health", |s| s.pulse_heal),
        ("Umbrella Policy", "16 damage", |s| s.pulse_shield),
        ("Campfire Stories", "2.5 health", |s| s.aura),
        ("Get Well Card", "15 health", |s| s.ally_heal),
        ("Air Mail", "+40% damage", |s| s.air_damage * 100.0),
        ("Couch Cannon", "+60% damage", |s| s.still_damage * 100.0),
        ("Mullet", "+1 bullet out", |s| s.back_shots as f32),
        ("Cow Launcher", "6 m/s", |s| s.lift),
        ("Butterfingers", "1 bullet", |s| s.fumble as f32),
        ("Demolition Permit", "x3 damage to", |s| s.wreck),
        ("Welding Mask", "-50% damage", |s| (1.0 - s.hazard_taken) * 100.0),
        ("Frequent Flyer", "2.5 s", |s| s.travel_frenzy),
        ("Coin Flip", "2.4 times", |s| 1.0 + s.gamble),
        ("Self-Checkout", "3 health", |s| s.toll),
        ("Static Cling", "40% of", |s| s.arc * 100.0),
        ("Sticky Note", "25% more", |s| s.mark * 100.0),
        ("Cactus Hug", "18 damage", |s| s.prickle),
        ("Opening Act", "+90% damage", |s| s.first_shot * 100.0),
        ("Cold Shoulder", "35%", |s| s.pulse_chill * 100.0),
        ("Wet Soap", "15% of", |s| s.slippery * 100.0),
        ("Old Score", "+45% damage", |s| s.grudge * 100.0),
        ("Low Blow", "+50% damage", |s| s.finisher * 100.0),
    ];
    for &(name, words, value) in claims {
        let card = CARDS.iter().find(|c| c.name == name).expect(name);
        assert!(card.lines.iter().any(|l| l.0.contains(words)), "{name}: {words}");
        let digits = |c: char| c.is_ascii_digit() || c == '.';
        let number: String =
            words.chars().skip_while(|&c| !digits(c)).take_while(|&c| digits(c)).collect();
        let real = value(&Stats::from_cards(&[card.id]));
        assert!((number.parse::<f32>().unwrap() - real).abs() < 0.5, "{name}: {words} is {real}");
    }
}

/// Three blobs and some furniture; blob 0 has the cards and does everything there is to do.
fn exercise(owned: &[CardId], map: MapDef, seconds: f32) -> (Vec<GameEvent>, usize) {
    let mut sim = Sim::new(map, 9);
    let spawns = sim.map().def.spawns.clone();
    for id in 0..3_u8 {
        sim.add_blob(id, Stats::from_cards(if id == 0 { owned } else { &[] }));
        sim.spawn_blob(id, spawns[id as usize], 0, SpawnKind::RoundStart);
    }
    sim.drain_events();
    let (mut events, mut largest) = (vec![], 0);
    for tick in 1..=ticks(seconds) {
        for id in 0..3_u8 {
            if !sim.blobs()[&id].alive() {
                sim.spawn_blob(
                    id,
                    spawns[(tick as usize + id as usize) % spawns.len()],
                    0,
                    SpawnKind::Respawn,
                );
            }
            let me = sim.blob_pos(id).unwrap();
            let target =
                sim.blob_pos(if id == 0 { 1 + (tick / 120 % 2) as u8 } else { 0 }).unwrap();
            let mut buttons = Buttons::empty();
            // Everything at once, but with releases in between; the others shoot back sometimes.
            buttons.set(Buttons::FIRE, id == 0 || tick % 60 < 20);
            buttons.set(Buttons::JUMP, (tick + id as u32 * 13) % 50 < 25);
            buttons.set(Buttons::DOWN, (tick + id as u32 * 13) % 50 >= 40);
            buttons.set(Buttons::PULSE, tick % 45 == 7);
            buttons.set(Buttons::RELOAD, tick % 211 == 0);
            let axis = (target.x - me.x).clamp(-1.0, 1.0);
            sim.set_input(id, InputFrame::new(tick, axis, target, buttons));
        }
        sim.step();
        for p in sim.player_states() {
            assert!(p.pos.get().length() < 60.0 && p.vel.get().length() < 60.0, "{p:?}");
            assert!(!p.alive() || (1..=p.max_hp).contains(&p.hp), "{p:?}");
        }
        for b in sim.bullets().values() {
            assert!(b.pos.length() < 60.0 && b.vel.length() < 200.0, "{:?}", b.pos);
        }
        let snapshot = Snapshot {
            players: sim.player_states(),
            bullets: sim.bullet_states(),
            props: sim.prop_states(),
            gadgets: sim.gadget_states(),
            crumbles: sim.crumble_states(),
            plates: sim.plate_states(),
            bricks: sim.brick_states(),
            ..Default::default()
        };
        let bytes = encode(&snapshot);
        assert_eq!(decode::<Snapshot>(&bytes).unwrap(), snapshot);
        largest = largest.max(bytes.len());
        for e in sim.drain_events() {
            assert_eq!(decode::<GameEvent>(&encode(&e)).unwrap(), e);
            events.push(e);
        }
    }
    (events, largest)
}

#[test]
fn every_card_survives_use() {
    let maps = maps::all();
    for (i, card) in CARDS.iter().enumerate() {
        for n in [1, card.max_stacks as usize] {
            let map = maps[(i + n) % maps.len()].clone();
            // No mines over a pit, so give those a few more reloads.
            let seconds = if card.name == "Potholes" { 15.0 } else { 6.0 };
            let (events, _) = exercise(&vec![card.id; n], map, seconds);
            let count = |f: &dyn Fn(&GameEvent) -> bool| events.iter().filter(|e| f(e)).count();
            let what = |kind: &str| format!("{} x{n}: no {kind}", card.name);
            let shots = count(&|e| matches!(e, GameEvent::ShotFired { id: 0, .. }));
            assert!(shots > 2, "{}", what("shots"));
            assert!(count(&|e| matches!(e, GameEvent::PulseUsed { id: 0, .. })) > 0);
            assert!(count(&|e| matches!(e, GameEvent::Jumped { id: 0, .. })) > 0);
            headline(card, &events, n);
        }
    }
}

/// The part of the card that is visible in the events.
fn headline(card: &CardDef, events: &[GameEvent], n: usize) {
    let s = Stats::from_cards(&vec![card.id; n]);
    let seen = |f: &dyn Fn(&GameEvent) -> bool| events.iter().any(f);
    let kinds = |flag| {
        seen(&|e| matches!(e, GameEvent::ShotFired { id: 0, kind, .. } if kind.contains(flag)))
    };
    let name = format!("{} x{n}", card.name);
    if s.air_jumps > 0 {
        assert!(
            seen(&|e| matches!(e, GameEvent::Jumped { id: 0, kind: JumpKind::Air, .. })),
            "{name}"
        );
    }
    if s.pellets > 1 {
        assert!(
            seen(
                &|e| matches!(e, GameEvent::ShotFired { id: 0, pellets, .. } if *pellets == s.pellets)
            ),
            "{name}"
        );
    }
    for (on, flag) in [
        (s.explosive_radius > 0.0, BulletFlags::EXPLOSIVE),
        (s.bounces > 0, BulletFlags::BOUNCY),
        (s.split > 0, BulletFlags::SPLITTING),
        (s.homing > 0.0, BulletFlags::HOMING),
        (s.poison > 0.0, BulletFlags::POISON),
        (s.burn > 0.0, BulletFlags::FIRE),
        (s.slow > 0.0, BulletFlags::ICE),
        (s.stun > 0.0, BulletFlags::SHOCK),
        (s.boomerang, BulletFlags::BOOMERANG),
        (s.sticky_time > 0.0, BulletFlags::STICKY),
        (s.lifesteal > 0.0, BulletFlags::LEECH),
        (s.pierce > 0, BulletFlags::PIERCING),
        (s.seeking, BulletFlags::SEEKING),
        (s.swell > 0.0, BulletFlags::SWELLING),
        (s.well > 0.0, BulletFlags::WELL),
        (s.swap, BulletFlags::SWAP),
        (s.ghost, BulletFlags::GHOST),
        (s.tether > 0.0, BulletFlags::TETHER),
        (s.prop_fuse > 0.0, BulletFlags::FUSE),
        (s.wobble > 0.0, BulletFlags::WOBBLY),
        (s.arc > 0.0, BulletFlags::ARCING),
        (s.mark > 0.0, BulletFlags::MARKING),
        (s.ally_heal > 0.0, BulletFlags::KIND),
    ] {
        assert!(!on || kinds(flag), "{name}: {flag:?}");
    }
    if s.explosive_radius > 0.0 {
        assert!(seen(&|e| matches!(e, GameEvent::Explosion { owner: Some(0), .. })), "{name}");
    }
    if s.bounces > 0 {
        assert!(seen(&|e| matches!(e, GameEvent::BulletBounced { .. })), "{name}");
    }
    for (on, kind) in [
        (s.mine > 0.0, GadgetKind::Mine),
        (s.decoy > 0.0, GadgetKind::Decoy),
        (s.well > 0.0, GadgetKind::Well),
        (s.molasses > 0.0, GadgetKind::Molasses),
    ] {
        let placed = seen(&|e| matches!(e, GameEvent::GadgetPlaced(g) if g.kind == kind));
        assert!(!on || placed, "{name}: {kind:?}");
    }
    if s.swap {
        assert!(seen(&|e| matches!(e, GameEvent::Swapped { a: 0, .. })), "{name}");
    }
    if s.tether > 0.0 {
        assert!(seen(&|e| matches!(e, GameEvent::Yanked { id: 0, .. })), "{name}");
    }
    if s.pulse_crate {
        assert!(seen(&|e| matches!(e, GameEvent::PropSpawned { .. })), "{name}");
    }
    for (on, kind) in [(s.poison > 0.0, DamageKind::Poison), (s.burn > 0.0, DamageKind::Fire)] {
        let hit = seen(
            &|e| matches!(e, GameEvent::Damaged { id: 1..=2, source: Some(0), kind: k, .. } if *k == kind),
        );
        assert!(!on || hit, "{name}: {kind:?}");
    }
}

/// The worst that eight players could bring: ticks have little to do, snapshots stay small. With
/// `TIMED=1` in the environment, ticks have to be short as well.
#[test]
fn extreme_builds_stay_cheap() {
    let hose = [("Garden Hose", 1), ("Mitosis", 2), ("Rubber Rounds", 4), ("Popcorn", 3)];
    let builds = [
        pile(&hose),
        pile(&[
            ("Garden Hose", 1),
            ("Gravel Mouth", 1),
            ("Hiccups", 2),
            ("Mitosis", 2),
            ("Skewer", 2),
        ]),
        pile(&[("Garden Hose", 1), ("Chewed Gum", 2), ("Gravel Mouth", 1), ("Parting Gift", 2)]),
        pile(&[
            ("Garden Hose", 1),
            ("Sinkhole", 2),
            ("Second Opinion", 2),
            ("Rubber Rounds", 4),
            ("Pet Moon", 3),
            ("Molasses", 2),
            ("Potholes", 2),
            ("Loose Fuse", 2),
        ]),
        CARDS.iter().flat_map(|c| vec![c.id; c.max_stacks as usize]).collect(),
    ];
    for (i, build) in builds.iter().enumerate() {
        let config =
            RoomConfig { bot_fill: 8, attract: true, seed: i as u64, ..Default::default() };
        let mut room = Room::new(config);
        let ids: Vec<PlayerId> = room.roster().map(|r| r.id).collect();
        let mut work = vec![];
        let (mut times, mut largest, mut most_events) = (vec![], 0, 0);
        let mut phase = Phase::Warmup;
        while times.len() < 40 * TICK_RATE as usize {
            let start = Instant::now();
            room.tick();
            let time = start.elapsed().as_secs_f64() * 1e3;
            if room.phase().phase != phase {
                phase = room.phase().phase;
                if phase == Phase::Countdown && room.phase().round == 1 {
                    for &id in &ids {
                        build.iter().for_each(|&c| room.grant_card(id, c, true));
                    }
                }
            }
            if phase == Phase::Playing {
                times.push(time);
                work.push(room.sim().workload());
                largest = largest.max(encode(&room.snapshot_for(ids[0])).len());
                let events = encode(&room.last_events().to_vec()).len();
                most_events = most_events.max(events);
            }
        }
        times.sort_by(f64::total_cmp);
        let mean = times.iter().sum::<f64>() / times.len() as f64;
        let p99 = times[times.len() * 99 / 100];
        println!(
            "build {i}: mean {mean:.2} p99 {p99:.2} max {:.2} ms, snapshot {largest} B, events {most_events} B",
            times[times.len() - 1]
        );
        work.sort();
        let most = work[work.len() - 1];
        println!("at most {most} things to deal with");
        assert!(largest < 4096, "{largest} bytes");
        assert!(most < 300, "{most} things to deal with in a tick");
        if std::env::var_os("TIMED").is_some() {
            let limit = if cfg!(debug_assertions) { 25.0 } else { 3.0 };
            assert!(mean < limit, "{mean} ms");
        }
    }
}

/// Dropping in from the top at any spawn point ends well for somebody who does nothing.
#[test]
fn drop_ins_land_safely() {
    let mut bad = vec![];
    for map in maps::all() {
        for (i, spawn) in map.spawns.iter().enumerate() {
            let mut sim = Sim::new(map.clone(), 1);
            sim.add_blob(0, Stats::default());
            let at = vec2(spawn.x, -map.half_size.y - 1.0);
            sim.spawn_blob(0, at, ticks(2.0) as u16, SpawnKind::DropIn);
            (0..ticks(4.0)).for_each(|_| sim.step());
            let p = sim.player_states()[0];
            if !p.alive() || p.hp < 100 {
                bad.push(format!("{} {i} {spawn:?}: hp {} at {:?}", map.name, p.hp, p.pos.get()));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
