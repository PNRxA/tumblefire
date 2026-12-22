//! Cannons, lasers, magnets, buttons and breakable blocks, and what the third wave of cards does.

use tumblefire_core::cards;
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;
use tumblefire_core::sim::Sim;
use tumblefire_core::stats::Stats;
use tumblefire_core::{Vec2, ticks};

const STAND: f32 = 4.5;

/// Flat floor with its surface at y = 5.
fn arena() -> MapDef {
    MapDef {
        name: "Test".into(),
        half_size: vec2(16.0, 9.0),
        kill_margin: 1.5,
        statics: vec![StaticDef::block(0.0, 6.0, 32.0, 2.0)],
        spawns: vec![vec2(0.0, 0.0)],
        ..Default::default()
    }
}

struct Test {
    sim: Sim,
    seq: u32,
    events: Vec<GameEvent>,
}

impl Test {
    fn new(map: MapDef, blobs: &[(Vec2, Stats)]) -> Self {
        let mut sim = Sim::new(map, 3);
        for (id, (pos, stats)) in blobs.iter().enumerate() {
            sim.add_blob(id as u8, stats.clone());
            sim.spawn_blob(id as u8, *pos, 0, SpawnKind::RoundStart);
        }
        let mut t = Self { sim, seq: 0, events: vec![] };
        t.run(2);
        t.events.clear();
        t
    }
    fn run(&mut self, n: u32) {
        for _ in 0..n {
            self.sim.step();
            self.events.extend(self.sim.drain_events());
        }
    }
    fn input(&mut self, id: u8, axis: f32, aim: Vec2, buttons: Buttons) {
        self.seq += 1;
        self.sim.set_input(id, InputFrame::new(self.seq, axis, aim, buttons));
    }
    fn tap(&mut self, id: u8, aim: Vec2, button: Buttons) {
        self.input(id, 0.0, aim, button);
        self.run(1);
        self.input(id, 0.0, aim, Buttons::empty());
    }
    fn state(&self, id: u8) -> PlayerState {
        self.sim.player_states().into_iter().find(|p| p.id == id).unwrap()
    }
    fn pos(&self, id: u8) -> Vec2 {
        self.state(id).pos.get()
    }
    fn hp(&self, id: u8) -> f32 {
        self.sim.blobs()[&id].hp()
    }
    fn any(&self, f: impl Fn(&GameEvent) -> bool) -> bool {
        self.events.iter().any(f)
    }
    fn hits(&self, id: u8) -> Vec<(DamageKind, u32)> {
        let hits = self.events.iter().filter_map(|e| match e {
            GameEvent::Damaged { id: i, kind, amount, .. } if *i == id => {
                Some((*kind, *amount as u32))
            }
            _ => None,
        });
        hits.collect()
    }
}

fn with(name: &str) -> Stats {
    let card = cards::CARDS.iter().find(|c| c.name == name).unwrap_or_else(|| panic!("{name}"));
    Stats::from_cards(&[card.id])
}
fn plain() -> Stats {
    Stats::default()
}

/// Damage of one shot at somebody 5 m away.
fn one_hit(shooter: Stats, prepare: impl Fn(&mut Test)) -> (Test, u32) {
    let mut t = Test::new(arena(), &[(vec2(-3.0, STAND), shooter), (vec2(2.0, STAND), plain())]);
    prepare(&mut t);
    t.events.clear();
    t.tap(0, vec2(2.0, STAND), Buttons::FIRE);
    t.run(40);
    let sum = t.hits(1).iter().map(|h| h.1).sum();
    (t, sum)
}

// ---------------------------------------------------------------- elements

fn cannon(facing: f32) -> CannonDef {
    CannonDef { pos: vec2(0.0, 4.0), facing, swing: 0.0, period: 2.0, phase: 0.0, power: 22.0 }
}

#[test]
fn cannons_hold_and_fire_blobs_and_crates() {
    let mut map = arena();
    map.cannons = vec![cannon(-0.8), CannonDef { pos: vec2(8.0, 4.2), ..cannon(-1.57) }];
    map.props.push(PropDef::new(PropKind::Crate, Shape::rect(0.8, 0.8), vec2(8.0, 4.5)));
    let mut t = Test::new(map, &[(vec2(0.3, 4.3), plain())]);
    t.run(40);
    assert!(t.pos(0).distance(vec2(0.0, 4.0)) < 0.2, "held: {:?}", t.pos(0));
    t.run(ticks(2.0));
    assert!(t.any(|e| matches!(e, GameEvent::CannonFired { cannon: 0, id: Some(0) })));
    assert!(t.any(|e| matches!(e, GameEvent::CannonFired { cannon: 1, id: None })));
    assert!(t.pos(0).x > 5.0, "flew: {:?}", t.pos(0));
}

#[test]
fn jumping_leaves_a_cannon_early() {
    let mut map = arena();
    map.cannons = vec![CannonDef { period: 6.0, ..cannon(-1.2) }];
    let mut t = Test::new(map, &[(vec2(0.0, 4.0), plain())]);
    t.run(20);
    t.tap(0, vec2(9.0, 0.0), Buttons::JUMP);
    t.run(15);
    assert!(t.pos(0).y < 1.0, "{:?}", t.pos(0));
}

fn beam(on: f32, off: f32) -> BeamDef {
    BeamDef {
        from: vec2(0.0, 5.0),
        to: vec2(0.0, -6.0),
        on,
        off,
        phase: 0.0,
        spin: 0.0,
        damage: 30.0,
    }
}

#[test]
fn lasers_hurt_only_while_they_are_on_and_stop_bullets() {
    let mut map = arena();
    map.beams = vec![beam(2.0, 0.0)];
    let mut t = Test::new(map, &[(vec2(-4.0, STAND), plain()), (vec2(4.0, STAND), plain())]);
    t.tap(0, vec2(4.0, STAND), Buttons::FIRE);
    t.run(40);
    assert_eq!(t.hp(1), 100.0, "shot through a laser");
    t.input(0, 1.0, vec2(9.0, 0.0), Buttons::empty());
    t.run(40);
    assert_eq!(t.hits(0)[0], (DamageKind::Laser, 30));

    let mut map = arena();
    map.beams = vec![beam(1.0, 3.0)];
    let mut t = Test::new(map.clone(), &[(vec2(0.0, STAND), plain())]);
    let mut lit = vec![];
    for _ in 0..ticks(4.0) {
        let on = map.beams[0].lit(t.sim.tick() as f32 / 60.0);
        t.sim.spawn_blob(0, vec2(0.0, STAND), 0, SpawnKind::Respawn);
        t.events.clear();
        t.run(1);
        lit.push((on, !t.hits(0).is_empty()));
    }
    let wrong = lit.iter().filter(|(on, hurt)| on != hurt).count();
    assert!(wrong <= 4 && lit.iter().any(|l| l.1), "{wrong} ticks");
}

#[test]
fn lasers_set_off_barrels() {
    let mut map = arena();
    map.beams = vec![beam(2.0, 0.0)];
    map.props.push(
        PropDef::new(PropKind::ExplosiveBarrel, Shape::rect(0.8, 1.0), vec2(0.0, 4.5)).hp(60.0),
    );
    let mut t = Test::new(map, &[(vec2(-9.0, STAND), plain())]);
    t.run(30);
    assert!(t.any(|e| matches!(e, GameEvent::Explosion { .. })));
}

#[test]
fn magnets_pull_then_push() {
    let mut map = arena();
    let m = MagnetDef { pos: vec2(0.0, 0.0), radius: 6.0, pull: 40.0, flip: 0.0, phase: 0.0 };
    map.magnets = vec![m];
    let mut t = Test::new(map.clone(), &[(vec2(3.0, 0.0), plain())]);
    t.run(12);
    let pulled = t.pos(0).x;
    map.magnets = vec![MagnetDef { pull: -40.0, ..m }];
    let mut t = Test::new(
        map.clone(),
        &[(vec2(3.0, 0.0), plain()), (vec2(-3.0, 0.0), with("Tin Foil Hat"))],
    );
    t.run(12);
    assert!(pulled < 2.9 && t.pos(0).x > 3.1, "{pulled} {}", t.pos(0).x);
    assert!((t.pos(1).x + 3.0).abs() < 0.02, "a hat is a hat: {}", t.pos(1).x);
    let flips = MagnetDef { flip: 2.0, ..m };
    let signs: Vec<bool> = (0..8).map(|i| flips.strength_at(i as f32 + 0.5) > 0.0).collect();
    assert_eq!(signs, [true, true, false, false, true, true, false, false]);
}

#[test]
fn buttons_open_doors_that_carry() {
    let mut map = arena();
    map.statics.push(StaticDef::block(6.0, 4.8, 3.0, 0.4));
    map.plates = vec![PlateDef {
        pos: vec2(0.0, 4.9),
        half: vec2(0.7, 0.1),
        rot: 0.0,
        hold: 0.5,
        travel: 1.0,
        doors: vec![DoorDef { piece: 1, offset: vec2(0.0, -4.0) }],
    }];
    let mut t = Test::new(map, &[(vec2(-3.0, STAND), plain()), (vec2(6.0, 4.0), plain())]);
    assert_eq!(t.sim.plate_states(), vec![]);
    t.sim.spawn_blob(0, vec2(0.0, STAND), 0, SpawnKind::Respawn);
    t.run(ticks(1.5));
    assert!(t.any(|e| matches!(e, GameEvent::PlateSwitched { plate: 0, down: true })));
    assert!(t.pos(1).y < 0.8, "a lift: {:?}", t.pos(1));
    t.sim.spawn_blob(0, vec2(-6.0, STAND), 0, SpawnKind::Respawn);
    t.run(ticks(2.0));
    assert!(t.any(|e| matches!(e, GameEvent::PlateSwitched { plate: 0, down: false })));
    assert_eq!(t.sim.plate_states(), vec![]);
    assert!(t.pos(1).y > 3.8, "and down: {:?}", t.pos(1));
    // Bullets press it, too.
    t.sim.spawn_blob(0, vec2(-2.5, STAND), 0, SpawnKind::Respawn);
    t.events.clear();
    t.tap(0, vec2(0.0, 4.8), Buttons::FIRE);
    t.run(40);
    assert!(t.any(|e| matches!(e, GameEvent::PlateSwitched { plate: 0, down: true })));
}

#[test]
fn blocks_break_and_come_back() {
    let mut map = arena();
    map.statics.push(StaticDef::block(0.0, 4.0, 1.0, 2.0).brick(60.0, 2.0));
    let shoot = |shooter: Stats| {
        let mut t = Test::new(map.clone(), &[(vec2(-4.0, STAND), shooter)]);
        let mut shots = 0;
        while !t.any(|e| matches!(e, GameEvent::BrickBroken { .. })) {
            assert!(shots < 20, "never broke");
            t.tap(0, vec2(0.0, STAND), Buttons::FIRE);
            t.run(20);
            shots += 1;
        }
        (t, shots)
    };
    let (mut t, shots) = shoot(plain());
    assert!((2..=4).contains(&shots), "{shots}");
    t.input(0, 1.0, vec2(9.0, 0.0), Buttons::empty());
    t.run(50);
    assert!(t.pos(0).x > 1.0, "a hole");
    t.run(ticks(2.0));
    assert!(t.any(|e| matches!(e, GameEvent::BrickBack { index: 1 })));
    assert_eq!(t.sim.brick_states(), vec![]);
    assert_eq!(shoot(with("Demolition Permit")).1, 1);
}

/// Buttons and blocks survive being sent and rewound, as clients do it.
#[test]
fn states_describe_the_machines() {
    let mut map = arena();
    map.statics.push(StaticDef::block(0.0, 4.0, 1.0, 2.0).brick(60.0, 9.0));
    map.statics.push(StaticDef::block(6.0, 4.8, 3.0, 0.4));
    map.plates = vec![PlateDef {
        pos: vec2(-4.0, 4.9),
        half: vec2(0.7, 0.1),
        rot: 0.0,
        hold: 0.5,
        travel: 1.0,
        doors: vec![DoorDef { piece: 2, offset: vec2(0.0, -4.0) }],
    }];
    let mut t = Test::new(map, &[(vec2(-4.0, STAND), plain())]);
    t.tap(0, vec2(0.0, STAND), Buttons::FIRE);
    t.run(20);
    let b = t.sim.brick_states();
    assert!(b.len() == 1 && (0.3..0.8).contains(&b[0].hp.get()), "{b:?}");
    let p = t.sim.plate_states();
    assert!(p.len() == 1 && p[0].open > 10 && p[0].down > 0, "{p:?}");
}

// ---------------------------------------------------------------- cards

#[test]
fn circumstances_change_damage() {
    let base = one_hit(plain(), |_| {}).1 as f32;
    let near = |a: u32, share: f32| (a as f32 / base - share).abs() < 0.08;
    assert!(near(one_hit(with("Couch Cannon"), |_| {}).1, 1.6));
    assert!(near(one_hit(with("Opening Act"), |_| {}).1, 1.9));
    let used = |t: &mut Test| {
        t.tap(0, vec2(-9.0, -9.0), Buttons::FIRE);
        t.run(25);
    };
    assert!(near(one_hit(with("Opening Act"), used).1, 1.0));
    let grudge = |t: &mut Test| {
        t.tap(1, vec2(-3.0, STAND), Buttons::FIRE);
        t.run(40);
    };
    assert!(near(one_hit(with("Old Score"), |_| {}).1, 1.0));
    assert!(near(one_hit(with("Old Score"), grudge).1, 1.45));
    let hurt = |t: &mut Test| {
        while t.hp(1) >= 40.0 {
            t.tap(0, vec2(2.0, STAND), Buttons::FIRE);
            t.run(30);
        }
    };
    // Three hits leave 25; the fourth would kill, so its size shows in the overkill only.
    let (t, _) = one_hit(with("Low Blow"), hurt);
    assert!(!t.state(1).alive());
}

#[test]
fn hits_do_more_than_hurt() {
    let (t, _) = one_hit(with("Cow Launcher"), |_| {});
    assert!(t.any(|e| matches!(e, GameEvent::Damaged { id: 1, .. })));
    let (mut t, first) = one_hit(with("Sticky Note"), |_| {});
    assert!(t.state(1).status.contains(StatusFlags::MARKED));
    t.events.clear();
    t.tap(0, vec2(2.0, STAND), Buttons::FIRE);
    t.run(30);
    assert!(t.hits(1)[0].1 as f32 > first as f32 * 1.2);
    let (t, _) = one_hit(with("Butterfingers"), |_| {});
    let full = plain().magazine;
    assert_eq!(t.state(1).ammo, full - 1);
    let (t, _) = one_hit(with("Pickpocket"), |_| {});
    assert_eq!(t.state(0).ammo, full + 1, "back in the gun");
}

#[test]
fn static_clings_to_the_next_one() {
    let blobs = [
        (vec2(-3.0, STAND), with("Static Cling")),
        (vec2(2.0, STAND), plain()),
        (vec2(5.0, STAND), plain()),
    ];
    let mut t = Test::new(arena(), &blobs);
    t.tap(0, vec2(2.0, STAND), Buttons::FIRE);
    t.run(30);
    assert!(t.any(|e| matches!(e, GameEvent::Arced { .. })));
    let (a, b) = (100.0 - t.hp(1), 100.0 - t.hp(2));
    assert!((b / a - 0.4).abs() < 0.05, "{a} {b}");
}

#[test]
fn allies_are_looked_after() {
    let team = |card: &str| {
        let blobs = [(vec2(-1.0, STAND), with(card)), (vec2(1.0, STAND), plain())];
        let mut t = Test::new(arena(), &blobs);
        t.sim.truce.teams = [(0, 1), (1, 1)].into();
        t
    };
    let hurt = |t: &mut Test| {
        for id in [0, 1] {
            t.sim.damage_blob(id, 60.0, None, DamageKind::Crush, Vec2::ZERO);
        }
    };
    let mut t = team("Group Hug");
    hurt(&mut t);
    let before = (t.hp(0), t.hp(1));
    t.tap(0, vec2(1.0, STAND), Buttons::PULSE);
    t.run(2);
    assert!((t.hp(0) - before.0 - 12.0).abs() < 0.5 && (t.hp(1) - before.1 - 36.0).abs() < 0.5);
    let mut t = team("Umbrella Policy");
    t.tap(0, vec2(1.0, STAND), Buttons::PULSE);
    t.run(2);
    assert!([0, 1].iter().all(|&id| t.state(id).status.contains(StatusFlags::SHIELDED)));
    let mut t = team("Campfire Stories");
    hurt(&mut t);
    let before = (t.hp(0), t.hp(1));
    t.run(ticks(2.0));
    assert!((t.hp(0) - before.0 - 5.0).abs() < 1.0 && (t.hp(1) - before.1 - 15.0).abs() < 2.0);
    let mut t = team("Get Well Card");
    hurt(&mut t);
    let before = t.hp(1);
    t.tap(0, vec2(1.0, STAND), Buttons::FIRE);
    t.run(20);
    assert!((t.hp(1) - before - 15.0).abs() < 0.5, "{} {before}", t.hp(1));
    let mut t = team("Tow Rope");
    t.sim.spawn_blob(1, vec2(9.0, STAND), 0, SpawnKind::Respawn);
    t.tap(0, vec2(-9.0, STAND), Buttons::PULSE);
    t.run(20);
    assert!(t.pos(0).x > 1.0, "{:?}", t.pos(0));
}

#[test]
fn bad_ideas_cost() {
    let mut t = Test::new(arena(), &[(vec2(0.0, STAND), with("Self-Checkout"))]);
    for _ in 0..60 {
        t.tap(0, vec2(0.0, -9.0), Buttons::FIRE);
        t.run(20);
    }
    assert!(t.state(0).alive() && t.hp(0) < 20.0, "{}", t.hp(0));
    let amounts: Vec<u32> = (0..12)
        .map(|i| {
            one_hit(with("Coin Flip"), |t| {
                for _ in 0..i {
                    t.tap(0, vec2(-9.0, -9.0), Buttons::FIRE);
                    t.run(25);
                    t.tap(0, vec2(-9.0, -9.0), Buttons::RELOAD);
                    t.run(120);
                }
            })
            .1
        })
        .collect();
    let (min, max) = (amounts.iter().min().unwrap(), amounts.iter().max().unwrap());
    assert!(*min > 0 && max > &(min * 8), "{amounts:?}");
}

#[test]
fn prickly_cold_and_slippery() {
    let mut t =
        Test::new(arena(), &[(vec2(-2.0, STAND), with("Cactus Hug")), (vec2(2.0, STAND), plain())]);
    t.input(0, 1.0, vec2(9.0, 0.0), Buttons::empty());
    t.run(50);
    assert!(t.hp(1) <= 82.0 && t.hp(0) > 100.0);
    let mut t = Test::new(
        arena(),
        &[(vec2(-1.0, STAND), with("Cold Shoulder")), (vec2(1.0, STAND), plain())],
    );
    t.tap(0, vec2(1.0, STAND), Buttons::PULSE);
    t.run(3);
    assert!(t.state(1).status.contains(StatusFlags::SLOWED));
    let soap = Stats { slippery: 0.5, ..plain() };
    let mut t = Test::new(arena(), &[(vec2(-3.0, STAND), plain()), (vec2(2.0, STAND), soap)]);
    for _ in 0..30 {
        t.tap(0, vec2(2.0, STAND), Buttons::FIRE);
        t.run(25);
        t.sim.spawn_blob(1, vec2(2.0, STAND), 0, SpawnKind::Respawn);
    }
    let slips = t.events.iter().filter(|e| matches!(e, GameEvent::Slipped { .. })).count();
    let hits = t.hits(1).len();
    assert!(slips >= 4 && hits >= 4, "{slips} {hits}");
}

#[test]
fn mullets_shoot_both_ways_and_flowers_speed_up() {
    let mut t = Test::new(arena(), &[(vec2(0.0, STAND), with("Mullet"))]);
    t.tap(0, vec2(9.0, STAND), Buttons::FIRE);
    let ways: Vec<bool> = t.sim.bullet_states().iter().map(|b| b.vel.get().x > 0.0).collect();
    assert_eq!(ways, [true, false]);
    let mut t = Test::new(arena(), &[(vec2(-14.0, 0.0), with("Late Bloomer"))]);
    t.tap(0, vec2(15.0, -2.0), Buttons::FIRE);
    let speed = |t: &Test| t.sim.bullet_states()[0].vel.get().length();
    let slow = speed(&t);
    t.run(30);
    assert!(speed(&t) > slow * 1.7, "{slow} {}", speed(&t));
}
