//! One test per mechanic, plus the numbers that make up the feel of the base blob.

use tumblefire_core::cards::{self, CardId};
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;
use tumblefire_core::sim::Sim;
use tumblefire_core::stats::Stats;
use tumblefire_core::{TICK_RATE, Vec2, ticks};

/// Flat floor with its surface at y = 5 and nothing else.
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
const FLOOR: f32 = 5.0;
const STAND: f32 = FLOOR - 0.5;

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
    fn plain(map: MapDef, blobs: &[Vec2]) -> Self {
        let blobs: Vec<_> = blobs.iter().map(|&p| (p, Stats::default())).collect();
        Self::new(map, &blobs)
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
    /// One press of a button, released right after.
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
    fn count(&self, f: impl Fn(&GameEvent) -> bool) -> usize {
        self.events.iter().filter(|e| f(e)).count()
    }
    fn damage(&self, id: u8, kind: DamageKind) -> u32 {
        self.events
            .iter()
            .filter_map(|e| match e {
                GameEvent::Damaged { id: i, kind: k, amount, .. } if (*i, *k) == (id, kind) => {
                    Some(*amount as u32)
                }
                _ => None,
            })
            .sum()
    }
}

fn card(name: &str) -> CardId {
    cards::CARDS.iter().find(|c| c.name == name).unwrap_or_else(|| panic!("no card {name}")).id
}
fn with(names: &[&str]) -> Stats {
    Stats::from_cards(&names.iter().map(|n| card(n)).collect::<Vec<_>>())
}
fn edit(f: fn(&mut Stats)) -> Stats {
    let mut s = Stats::default();
    f(&mut s);
    s.sanitize();
    s
}

// ---------------------------------------------------------------- feel

#[test]
fn jump_height_and_air_time() {
    let mut t = Test::plain(arena(), &[vec2(0.0, STAND)]);
    t.tap(0, vec2(5.0, 0.0), Buttons::JUMP);
    let (mut top, mut air) = (STAND, 0);
    while !t.state(0).flags.contains(PlayerFlags::GROUNDED) || air < 5 {
        top = top.min(t.pos(0).y);
        air += 1;
        t.run(1);
    }
    let height = STAND - top;
    assert!((3.1..3.7).contains(&height), "jumped {height} m");
    assert!((52..66).contains(&air), "{air} ticks in the air");
}

#[test]
fn running_is_snappy() {
    let mut t = Test::plain(arena(), &[vec2(-10.0, STAND)]);
    t.input(0, 1.0, vec2(10.0, 0.0), Buttons::empty());
    t.run(9);
    assert!(t.state(0).vel.get().x > 8.0, "{:?}", t.state(0).vel.get());
    t.run(30);
    assert!((9.0..10.0).contains(&t.state(0).vel.get().x), "{:?}", t.state(0).vel.get());
    t.input(0, 0.0, vec2(10.0, 0.0), Buttons::empty());
    let x = t.pos(0).x;
    t.run(20);
    assert!(t.state(0).vel.get().x.abs() < 0.5 && t.pos(0).x - x < 1.2);
}

#[test]
fn wall_jumps_climb_and_walls_slow_the_fall() {
    let mut map = arena();
    map.statics.push(StaticDef::block(4.0, 0.0, 1.0, 12.0));
    let mut t = Test::plain(map, &[vec2(3.0, 0.0)]);
    t.input(0, 1.0, vec2(5.0, 0.0), Buttons::empty());
    t.run(25);
    assert!(t.state(0).flags.contains(PlayerFlags::ON_WALL));
    assert!(t.state(0).vel.get().y < 4.5, "slides slowly: {:?}", t.state(0).vel.get());
    t.input(0, 1.0, vec2(5.0, 0.0), Buttons::JUMP);
    t.run(2);
    let vel = t.state(0).vel.get();
    assert!(vel.x < -7.0 && vel.y < -11.0, "{vel:?}");
    assert_eq!(t.count(|e| matches!(e, GameEvent::Jumped { kind: JumpKind::Wall, .. })), 1);
}

#[test]
fn bullets_cross_the_arena_in_about_a_second() {
    let mut t = Test::plain(arena(), &[vec2(-14.0, STAND), vec2(14.0, STAND)]);
    t.tap(0, vec2(14.0, STAND - 1.1), Buttons::FIRE);
    let mut n = 0;
    while t.damage(1, DamageKind::Bullet) == 0 {
        t.run(1);
        n += 1;
        assert!(n < 100, "never arrived");
    }
    assert!((45..70).contains(&n), "{n} ticks");
}

#[test]
fn four_hits_kill() {
    let mut t = Test::plain(arena(), &[vec2(-3.0, STAND), vec2(0.0, STAND)]);
    t.input(0, 0.0, vec2(0.0, STAND), Buttons::FIRE);
    let mut n = 0;
    while t.sim.blobs()[&1].alive() {
        // Stand still, both of you.
        let aim = t.pos(1);
        t.input(0, 0.0, aim, Buttons::FIRE);
        t.run(1);
        n += 1;
        assert!(n < 180);
    }
    assert_eq!(
        t.count(|e| matches!(e, GameEvent::BulletHit { target: HitTarget::Player(1), .. })),
        4
    );
    assert!(n < 100, "{n} ticks to kill");
    assert_eq!(t.count(|e| matches!(e, GameEvent::Died { id: 1, killer: Some(0), .. })), 1);
}

// ---------------------------------------------------------------- arena

#[test]
fn one_way_platforms() {
    let mut map = arena();
    map.statics.push(StaticDef::block(0.0, 2.5, 6.0, 0.3).one_way());
    let mut t = Test::plain(map, &[vec2(0.0, STAND)]);
    t.tap(0, vec2(5.0, 0.0), Buttons::JUMP);
    t.run(70);
    assert!((t.pos(0).y - 1.85).abs() < 0.1, "landed on it: {:?}", t.pos(0));
    assert!(t.state(0).flags.contains(PlayerFlags::GROUNDED));
    t.tap(0, vec2(5.0, 0.0), Buttons::DOWN);
    t.run(50);
    assert!((t.pos(0).y - STAND).abs() < 0.1, "dropped through: {:?}", t.pos(0));
    // Bullets do not care about them.
    t.tap(0, vec2(0.0, -5.0), Buttons::FIRE);
    t.run(30);
    assert_eq!(t.count(|e| matches!(e, GameEvent::BulletHit { .. })), 0);
}

#[test]
fn fast_landing_on_one_way_platform() {
    let mut map = arena();
    map.statics.push(StaticDef::block(0.0, 2.5, 6.0, 0.3).one_way());
    let mut t = Test::plain(map, &[vec2(0.0, -20.0)]);
    t.run(180);
    assert!((t.pos(0).y - 1.85).abs() < 0.1, "{:?}", t.pos(0));
}

#[test]
fn moving_platforms_carry() {
    let mut map = arena();
    let motion = MotionDef { offset: vec2(8.0, 0.0), period: 6.0, phase: 0.0, spin: 0.0 };
    map.statics.push(StaticDef::block(-4.0, 2.0, 3.0, 0.4).one_way().moving(motion));
    let mut t = Test::plain(map, &[vec2(-4.0, 1.2)]);
    t.run(ticks(3.0));
    let pos = t.pos(0);
    assert!((pos.x - 4.0).abs() < 0.6 && pos.y < 1.5, "{pos:?}");
}

#[test]
fn bounce_pads_launch() {
    let mut map = arena();
    map.bounce_pads.push(BouncePadDef {
        pos: vec2(0.0, FLOOR - 0.14),
        half: vec2(1.0, 0.14),
        rot: 0.0,
        launch: vec2(0.0, -20.0),
    });
    map.props.push(PropDef::new(PropKind::Crate, Shape::rect(0.8, 0.8), vec2(0.6, 0.0)));
    let mut t = Test::plain(map, &[vec2(-0.5, 2.0)]);
    let mut top = 9.0_f32;
    for _ in 0..90 {
        t.run(1);
        top = top.min(t.pos(0).y);
    }
    assert!(top < -1.5, "{top}");
    assert!(t.count(|e| matches!(e, GameEvent::BouncePadUsed { pad: 0, id: Some(0) })) >= 1);
    assert!(t.count(|e| matches!(e, GameEvent::BouncePadUsed { pad: 0, id: None })) >= 1);
    assert!(t.count(|e| matches!(e, GameEvent::BouncePadUsed { .. })) < 8);
}

fn hazard(kind: HazardKind, shape: Shape, pos: Vec2) -> HazardDef {
    let (damage_per_second, knockback) = (60.0, 16.0);
    HazardDef { kind, shape, pos, rot: 0.0, damage_per_second, knockback, motion: None }
}

#[test]
fn lava_burns_and_throws_out() {
    let mut map = arena();
    map.hazards.push(hazard(HazardKind::Lava, Shape::rect(4.0, 1.0), vec2(0.0, 4.6)));
    map.props.push(
        PropDef::new(PropKind::Crate, Shape::rect(0.8, 0.8), vec2(1.2, 3.0)).density(0.7).hp(40.0),
    );
    let mut t = Test::plain(map, &[vec2(-1.0, 2.0)]);
    t.run(20);
    assert!(t.state(0).vel.get().y < -8.0, "{:?}", t.state(0));
    assert!(t.state(0).status.contains(StatusFlags::BURNING));
    t.run(200);
    assert!(t.damage(0, DamageKind::Lava) >= 12 && t.damage(0, DamageKind::Fire) > 0);
    assert!(t.sim.props().is_empty(), "the crate burnt up");
}

#[test]
fn saws_and_spikes_hit_hard() {
    for (kind, cause) in
        [(HazardKind::Saw, DamageKind::Saw), (HazardKind::Spikes, DamageKind::Spikes)]
    {
        let mut map = arena();
        map.hazards.push(hazard(kind, Shape::Ball { radius: 1.0 }, vec2(3.0, 4.2)));
        let mut t = Test::plain(map, &[vec2(0.0, STAND)]);
        t.input(0, 1.0, vec2(9.0, 0.0), Buttons::empty());
        t.run(20);
        assert_eq!(t.damage(0, cause), 30);
        assert!(t.state(0).vel.get().x < 0.0, "thrown back");
    }
}

#[test]
fn barrels_explode_in_chains() {
    let mut map = arena();
    for i in 0..4 {
        map.props.push(
            PropDef::new(
                PropKind::ExplosiveBarrel,
                Shape::rect(0.8, 1.0),
                vec2(i as f32 * 2.4, FLOOR - 0.51),
            )
            .hp(20.0),
        );
    }
    let mut t = Test::plain(map, &[vec2(-6.0, STAND), vec2(8.6, STAND)]);
    t.tap(0, vec2(0.0, STAND), Buttons::FIRE);
    t.run(60);
    assert_eq!(t.count(|e| matches!(e, GameEvent::Explosion { owner: Some(0), .. })), 4);
    assert!(t.sim.props().is_empty());
    assert!(t.damage(1, DamageKind::Explosion) > 20, "credited to the shooter");
    let ticks: Vec<_> =
        t.events.iter().filter(|e| matches!(e, GameEvent::Explosion { .. })).collect();
    assert_eq!(ticks.len(), 4);
}

#[test]
fn falling_props_crush() {
    let mut map = arena();
    map.props.push(
        PropDef::new(PropKind::Boulder, Shape::Ball { radius: 0.8 }, vec2(0.0, -4.0)).density(1.5),
    );
    let mut t = Test::plain(map, &[vec2(0.1, STAND)]);
    t.run(60);
    let damage = t.damage(0, DamageKind::Crush);
    assert!((30..=75).contains(&damage), "{damage}");
    assert!(t.count(|e| matches!(e, GameEvent::PropImpact { .. })) >= 1);
}

#[test]
fn pulsed_crates_hurt_and_credit() {
    let mut map = arena();
    map.props.push(
        PropDef::new(PropKind::Crate, Shape::rect(1.0, 1.0), vec2(-1.3, FLOOR - 0.51)).density(0.7),
    );
    let mut t = Test::plain(map, &[vec2(-2.5, STAND), vec2(1.2, STAND)]);
    t.tap(0, vec2(5.0, STAND), Buttons::PULSE);
    t.run(40);
    assert!(t.damage(1, DamageKind::Crush) > 5, "{:?}", t.events);
    let credited = |e: &GameEvent| {
        matches!(e, GameEvent::Damaged { kind: DamageKind::Crush, source: Some(0), id: 1, .. })
    };
    assert!(t.count(credited) >= 1);
}

#[test]
fn standing_next_to_props_is_harmless() {
    let mut map = arena();
    for i in 0..3 {
        map.props.push(
            PropDef::new(PropKind::Crate, Shape::rect(1.0, 1.0), vec2(3.0, 4.4 - i as f32 * 1.02))
                .density(0.7)
                .hp(70.0),
        );
    }
    let mut t = Test::plain(map, &[vec2(0.0, STAND)]);
    t.input(0, 1.0, vec2(9.0, 0.0), Buttons::empty());
    t.run(120);
    assert_eq!(t.damage(0, DamageKind::Crush), 0);
    assert!(t.pos(0).x > 3.5, "pushed the stack along: {:?}", t.pos(0));
}

#[test]
fn glass_shatters_wood_does_not() {
    let mut map = arena();
    for (x, material) in [(-3.0, Material::Glass), (3.0, Material::Wood)] {
        map.props.push(
            PropDef::new(PropKind::Crate, Shape::rect(0.8, 0.8), vec2(x, 0.0))
                .material(material)
                .hp(30.0),
        );
    }
    let mut t = Test::plain(map, &[]);
    t.run(90);
    assert_eq!(t.sim.props().keys().copied().collect::<Vec<_>>(), [1]);
}

#[test]
fn seesaw_catapults() {
    let mut map = arena();
    map.props = vec![
        PropDef::new(PropKind::Plank, Shape::rect(7.0, 0.35), vec2(0.0, 4.0)).density(0.8),
        PropDef::new(PropKind::Boulder, Shape::Ball { radius: 0.75 }, vec2(2.6, -4.0)).density(2.2),
    ];
    map.joints = vec![JointDef {
        a: BodyRef::World,
        b: BodyRef::Prop(0),
        anchor_a: vec2(0.0, 4.0),
        anchor_b: vec2(0.0, 0.0),
        kind: JointKind::Hinge { limits: Some((-0.32, 0.32)), motor: None },
        collide: false,
    }];
    let mut t = Test::plain(map, &[vec2(-3.0, 3.0)]);
    let mut top = 9.0_f32;
    for _ in 0..150 {
        t.run(1);
        top = top.min(t.pos(0).y);
    }
    println!("catapulted to {top}");
    assert!((-12.0..-2.0).contains(&top), "{top}");
    assert_eq!(t.damage(0, DamageKind::Crush), 0, "a catapult is a ride, not a weapon");
}

#[test]
fn joints_hold() {
    let hinge = JointKind::Hinge { limits: None, motor: None };
    let motor =
        JointKind::Hinge { limits: None, motor: Some(MotorDef { speed: 2.0, max_torque: 500.0 }) };
    let bar =
        |x, y, rot| PropDef::new(PropKind::Spinner, Shape::rect(4.0, 0.4), vec2(x, y)).rotated(rot);
    let joint = |a, b, anchor_a, anchor_b, kind| JointDef {
        a,
        b: BodyRef::Prop(b),
        anchor_a,
        anchor_b,
        kind,
        collide: false,
    };
    let mut map = arena();
    map.props = vec![
        bar(-6.0, 0.0, 0.0),
        bar(-6.0, 0.0, 1.5),
        PropDef::new(PropKind::Boulder, Shape::Ball { radius: 0.6 }, vec2(5.0, -4.0)),
        bar(9.0, 0.0, 0.0),
    ];
    map.joints = vec![
        joint(BodyRef::World, 0, vec2(-6.0, 0.0), Vec2::ZERO, motor),
        joint(BodyRef::Prop(0), 1, Vec2::ZERO, Vec2::ZERO, JointKind::Weld),
        joint(BodyRef::World, 2, vec2(2.0, -4.0), Vec2::ZERO, JointKind::Rope { length: 3.0 }),
        joint(BodyRef::World, 3, vec2(9.0, -0.15), vec2(0.0, -0.15), hinge),
    ];
    let mut t = Test::plain(map, &[]);
    t.run(118);
    let s = t.sim.prop_states();
    let turned = s[0].rot.get();
    assert!((turned - 4.0).abs() < 0.4, "2 rad/s for 2 s: {turned}");
    let between = (s[1].rot.get() - s[0].rot.get()).rem_euclid(std::f32::consts::TAU);
    assert!((between - 1.5).abs() < 0.05, "weld keeps its angle: {between}");
    assert!(s[0].pos.get().distance(vec2(-6.0, 0.0)) < 0.05);
    assert!(s[2].pos.get().distance(vec2(2.0, -4.0)) < 3.1);
    assert!(s[3].pos.get().distance(vec2(9.0, 0.0)) < 0.1);
}

#[test]
fn sudden_death_ends_it() {
    let mut t = Test::plain(arena(), &[vec2(-12.0, STAND), vec2(0.0, STAND)]);
    t.sim.set_closing(0.4);
    t.run(60);
    let first = t.damage(0, DamageKind::SuddenDeath);
    t.run(60);
    let second = t.damage(0, DamageKind::SuddenDeath) - first;
    assert!(first > 5 && second > first * 2, "{first} then {second}");
    assert_eq!(t.damage(1, DamageKind::SuddenDeath), 0);
    t.sim.set_closing(1.0);
    t.run(ticks(12.0));
    assert!(t.sim.blobs().values().all(|b| !b.alive()));
    t.sim.set_closing(0.0);
    assert_eq!(t.sim.closing(), 0.0);
}

#[test]
fn ring_out_credits_the_last_attacker() {
    let mut map = arena();
    map.statics = vec![StaticDef::block(0.0, 6.0, 8.0, 2.0)];
    let mut t = Test::plain(map, &[vec2(2.2, STAND), vec2(3.4, STAND)]);
    t.tap(0, vec2(9.0, STAND), Buttons::PULSE);
    t.run(120);
    let died = |e: &GameEvent| {
        matches!(e, GameEvent::Died { id: 1, killer: Some(0), cause: DamageKind::RingOut, .. })
    };
    assert_eq!(t.count(died), 1);
}

// ---------------------------------------------------------------- off the side

/// Where the time starts to run in [`arena`], and where falling ends.
const LINE: f32 = 17.5;
const BOTTOM: f32 = 10.5;
/// Longer than anybody may stay out.
const TOO_LONG: u32 = ticks(MapDef::SIDE_SECONDS) + 1;

/// The arena with these floors instead, each from one x to another.
fn floors(of: &[(f32, f32)]) -> MapDef {
    let floor = |&(a, b): &(f32, f32)| StaticDef::block((a + b) / 2.0, 6.0, b - a, 2.0);
    MapDef { statics: of.iter().map(floor).collect(), ..arena() }
}
fn ring_outs(t: &Test) -> usize {
    t.count(|e| matches!(e, GameEvent::Died { cause: DamageKind::RingOut, .. }))
}
/// Gives blob 0 that much more speed, the way an explosion does.
fn throw(t: &mut Test, vel: Vec2) {
    let (speed, to) = (vel.length(), vel.normalize_or(Vec2::ZERO));
    // They lift a little.
    let k = -0.3 * to.y + (0.09 * to.y * to.y + 0.91).sqrt();
    let away = to * k + vec2(0.0, 0.3);
    // It goes off after they have moved.
    let at = t.pos(0) + t.state(0).vel.get() * tumblefire_core::DT;
    t.sim.blast(at - away * 0.4, 1.0, 0.0, speed);
    t.run(1);
}

/// With nothing but what everybody has: a jump just in time, steering, and the recoil of the gun.
#[test]
fn one_can_come_back_from_off_the_side() {
    let mut t = Test::plain(floors(&[(-15.5, 15.5)]), &[vec2(15.3, STAND)]);
    throw(&mut t, vec2(14.0, -4.0));
    let (mut far, mut out) = (0f32, 0);
    for tick in 0..180 {
        let mut b = Buttons::FIRE;
        b.set(Buttons::JUMP, tick == 0);
        let aim = t.pos(0) + vec2(5.0, 0.0);
        t.input(0, -1.0, aim, b);
        t.run(1);
        assert!(t.sim.blobs()[&0].alive(), "after {tick} ticks at {:?}", t.pos(0));
        far = far.max(t.pos(0).x);
        out += (t.pos(0).x > LINE) as u32;
    }
    assert!(far > LINE + 1.0 && out > 20, "hardly left: {far}, {out} ticks");
    assert!(t.pos(0).x < 15.5, "{:?}", t.pos(0));
}

#[test]
fn too_far_off_the_side_is_out() {
    // Without falling meanwhile, as far as possible.
    let mut t = Test::plain(floors(&[(-15.5, 15.5)]), &[vec2(15.0, -6.0)]);
    throw(&mut t, vec2(38.0, -4.0));
    let mut last = t.pos(0);
    while t.sim.blobs()[&0].alive() {
        last = t.pos(0);
        t.run(1);
    }
    let end = LINE + MapDef::SIDE_REACH;
    let died = t.pos(0);
    assert!(last.x <= end && died.x > end && died.y < BOTTOM, "{last:?} to {died:?}");
    assert_eq!(ring_outs(&t), 1);
    assert!(t.sim.tick() < 60, "{} ticks", t.sim.tick());
}

#[test]
fn nobody_stays_off_the_side() {
    let mut t = Test::plain(floors(&[(-15.0, 24.0)]), &[vec2(LINE + 2.0, STAND)]);
    // Two have passed already.
    t.run(TOO_LONG - 3);
    assert!(t.sim.blobs()[&0].alive());
    t.run(1);
    assert_eq!(ring_outs(&t), 1);
}

#[test]
fn coming_back_starts_the_time_anew() {
    let mut t = Test::plain(floors(&[(-15.0, 24.0)]), &[vec2(LINE + 0.3, STAND)]);
    let mut out = 0;
    for _ in 0..4 {
        t.run(ticks(2.0));
        assert!(t.pos(0).x > LINE);
        for axis in [-1.0, 1.0] {
            while (t.pos(0).x > LINE) == (axis < 0.0) {
                t.input(0, axis, vec2(0.0, 0.0), Buttons::empty());
                t.run(1);
            }
            t.input(0, 0.0, vec2(0.0, 0.0), Buttons::empty());
            t.run(10);
        }
        out += ticks(2.0);
    }
    assert!(out > 2 * TOO_LONG && ring_outs(&t) == 0);
    t.run(TOO_LONG);
    assert_eq!(ring_outs(&t), 1);
}

/// Wherever it happens, and no lower than ever.
#[test]
fn falling_out_is_the_end() {
    for x in [0.0, LINE + 3.0] {
        let mut t = Test::plain(floors(&[(-15.0, -10.0)]), &[vec2(x, 5.0)]);
        let mut last = t.pos(0);
        while t.sim.blobs()[&0].alive() {
            last = t.pos(0);
            t.run(1);
        }
        assert!(last.y <= BOTTOM && t.pos(0).y > BOTTOM, "{last:?} to {:?}", t.pos(0));
        assert!(t.sim.tick() < TOO_LONG && ring_outs(&t) == 1);
    }
}

/// Whoever knocked somebody off the side gets the credit, however long it takes. But only they.
#[test]
fn time_off_the_side_does_not_wash_off_the_blame() {
    for (wait, blamed) in [(3.0, Some(0)), (4.5, None)] {
        let map = floors(&[(-15.0, 24.0)]);
        let mut t = Test::plain(map, &[vec2(5.0, STAND), vec2(LINE - 0.5, STAND)]);
        t.sim.damage_blob(1, 5.0, Some(0), DamageKind::Bullet, vec2(1.0, 0.0));
        t.run(ticks(wait));
        t.input(1, 1.0, vec2(0.0, 0.0), Buttons::empty());
        while t.pos(1).x < LINE + 1.0 {
            t.run(1);
        }
        t.input(1, 0.0, vec2(0.0, 0.0), Buttons::empty());
        t.run(TOO_LONG);
        let killer = t.events.iter().find_map(|e| match e {
            GameEvent::Died { id: 1, killer, cause: DamageKind::RingOut, .. } => Some(*killer),
            _ => None,
        });
        assert_eq!(killer, Some(blamed), "after {wait} s");
    }
}

#[test]
fn off_the_side_is_no_hiding_place() {
    let at = vec2(LINE + 4.0, STAND);
    // Sudden death,
    let mut t = Test::plain(floors(&[(-15.0, 24.0)]), &[at]);
    t.sim.set_closing(0.05);
    t.run(90);
    assert!(t.damage(0, DamageKind::SuddenDeath) > 10);
    // and bullets.
    let mut t = Test::plain(floors(&[(-15.0, 24.0)]), &[at, vec2(12.0, STAND)]);
    t.tap(1, at, Buttons::FIRE);
    t.run(40);
    assert!(t.damage(0, DamageKind::Bullet) > 10);
}

/// From how many throws one can come back, how far out, and how long that takes, for tuning:
/// `cargo test --release -p tumblefire-core --test sim way_back_report -- --ignored --nocapture`
#[test]
#[ignore]
fn way_back_report() {
    // One way to go about it: when to jump, and where and from when on to fire. Returns how far
    // over the line that went, and for how long.
    let attempt = |t: &mut Test, stats: &Stats, how: (u32, u32, Vec2)| {
        let (mut far, mut out) = (0f32, 0);
        for tick in 0..240 {
            let mut b = Buttons::empty();
            b.set(Buttons::JUMP, tick == how.0 || stats.glide && tick > how.0 + 2);
            b.set(Buttons::FIRE, tick >= how.1);
            t.input(0, -1.0, t.sim.blob_pos(0).unwrap() + how.2, b);
            t.run(1);
            if !t.sim.blobs()[&0].alive() {
                return None;
            }
            let state = t.state(0);
            far = far.max(state.pos.get().x - LINE);
            out += (state.pos.get().x > LINE) as u32;
            if state.flags.contains(PlayerFlags::GROUNDED) && tick > 5 {
                return Some((far, out as f32 / TICK_RATE as f32));
            }
        }
        None
    };
    let aims = [vec2(0.0, 5.0), vec2(4.0, 4.0), vec2(5.0, 0.0)];
    let ways = || {
        let times = (0..=42).step_by(6).flat_map(|j| (0..=36).step_by(6).map(move |f| (j, f)));
        times.flat_map(move |(j, f)| aims.map(|aim| (j, f, aim)))
    };
    let throws = || (0..=3).flat_map(|up| (3..=12).map(move |v| vec2(v as f32, -2.0 * up as f32)));
    for cards in [&[][..], &["Spring Loaded"], &["Dandelion"]] {
        let stats = with(cards);
        for (ends, jumping) in [(12.0, false), (12.0, true), (15.5, false), (15.5, true)] {
            let (mut inside, mut back, mut far, mut long) = (0, 0, 0f32, 0f32);
            for vel in throws() {
                let done = ways().filter_map(|how| {
                    let from = vec2(ends - 0.2, STAND);
                    let mut t = Test::new(floors(&[(-ends, ends)]), &[(from, stats.clone())]);
                    if jumping {
                        t.tap(0, vec2(0.0, 0.0), Buttons::JUMP);
                        t.run(25);
                    }
                    throw(&mut t, vel * 2.0);
                    attempt(&mut t, &stats, how)
                });
                let done: Vec<(f32, f32)> = done.collect();
                back += !done.is_empty() as u32;
                inside += done.iter().any(|d| d.1 == 0.0) as u32;
                far = done.iter().fold(far, |a, d| a.max(d.0));
                long = done.iter().fold(long, |a, d| a.max(d.1));
            }
            println!(
                "{cards:?}, floor ends {:.1} m before the line, thrown {}: back from \
                 {back} of {} throws, from {inside} without crossing it; {far:.1} m, {long:.1} s",
                LINE - ends,
                if jumping { "at the top of a jump" } else { "standing" },
                throws().count()
            );
        }
    }
}

#[test]
fn lost_props_are_replaced() {
    let mut map = tumblefire_core::maps::all().remove(0);
    map.hazards.clear();
    let mut t = Test::plain(map, &[]);
    let had = t.sim.props().len();
    for id in 1..had as u16 {
        t.sim.damage_prop(id, 1e6, None);
    }
    t.run(ticks(40.0));
    assert!(t.sim.props().len() > had / 2 && t.sim.props().len() <= had);
    assert!(t.count(|e| matches!(e, GameEvent::PropSpawned { .. })) >= 3);
}

// ---------------------------------------------------------------- pulse

#[test]
fn pulse_turns_bullets_around() {
    let mut t = Test::plain(arena(), &[vec2(-5.0, STAND), vec2(3.0, STAND)]);
    t.tap(0, vec2(3.0, STAND - 0.1), Buttons::FIRE);
    t.run(11);
    t.tap(1, vec2(-5.0, STAND), Buttons::PULSE);
    t.run(60);
    assert_eq!(t.count(|e| matches!(e, GameEvent::BulletDeflected { by: 1, .. })), 1);
    assert_eq!(t.damage(1, DamageKind::Bullet), 0);
    assert_eq!(t.damage(0, DamageKind::Bullet), 28);
}

#[test]
fn pulse_cards() {
    let at = [vec2(0.0, STAND), vec2(1.8, STAND)];
    let pulse = |names: &[&str]| {
        let mut t = Test::new(arena(), &[(at[0], with(names)), (at[1], Stats::default())]);
        t.tap(0, vec2(9.0, STAND), Buttons::PULSE);
        t.run(3);
        t
    };
    assert!(pulse(&[]).state(1).vel.get().x > 5.0);
    let pull = pulse(&["Undertow"]);
    assert!(pull.state(1).vel.get().x < -5.0);
    assert_eq!(pull.damage(1, DamageKind::Pulse), 25);
    assert_eq!(pulse(&["Backhand"]).damage(1, DamageKind::Pulse), 20);
    assert!(pulse(&["Exhaust Pipe"]).state(0).vel.get().x > 10.0);
    let crated = pulse(&["Special Delivery"]);
    assert_eq!(crated.count(|e| matches!(e, GameEvent::PropSpawned { .. })), 1);
}

#[test]
fn spawned_crates_are_limited() {
    let mut t = Test::new(arena(), &[(vec2(0.0, STAND), Stats::default())]);
    for i in 0..60 {
        let at = vec2(i as f32 * 0.4 - 12.0, 0.0);
        t.sim.spawn_prop(PropDef::new(PropKind::Crate, Shape::rect(0.3, 0.3), at));
        t.run(1);
    }
    assert!(t.sim.props().len() <= 24);
}

// ---------------------------------------------------------------- bullets

/// Fires once at a target 5 m away and lets everything play out.
fn duel(shooter: Stats, victim: Stats) -> Test {
    let mut t = Test::new(arena(), &[(vec2(-2.5, STAND), shooter), (vec2(2.5, STAND), victim)]);
    t.tap(0, vec2(2.5, STAND - 0.05), Buttons::FIRE);
    t.run(25);
    t
}

#[test]
fn recoil_moves_the_shooter() {
    let mut t = Test::new(arena(), &[(vec2(0.0, STAND), with(&["Kickback", "Kickback"]))]);
    t.tap(0, vec2(0.0, 9.0), Buttons::FIRE);
    t.run(12);
    assert!(STAND - t.pos(0).y > 1.0, "{:?}", t.pos(0));
}

#[test]
fn empty_guns_click() {
    let mut t = Test::new(arena(), &[(vec2(0.0, STAND), Stats::default())]);
    let dry = |t: &Test| t.count(|e| matches!(e, GameEvent::DryFire { id: 0 }));
    let aim = vec2(5.0, -5.0);
    // Holding the trigger through the reload is quiet.
    t.input(0, 0.0, aim, Buttons::FIRE);
    while t.state(0).reload.is_zero() {
        t.run(1);
    }
    t.run(10);
    assert_eq!(dry(&t), 0);
    t.input(0, 0.0, aim, Buttons::empty());
    t.run(1);
    for _ in 0..3 {
        t.tap(0, aim, Buttons::FIRE);
        t.run(1);
    }
    assert_eq!(dry(&t), 3, "once per press");
}

#[test]
fn bounces_and_cranky_ricochet() {
    let mut map = arena();
    map.statics.push(StaticDef::block(6.0, 0.0, 1.0, 12.0));
    // Off the wall and into the victim on a pedestal behind the shooter.
    map.statics.push(StaticDef::block(-4.0, 0.7, 0.8, 0.4));
    let stats = with(&["Cranky Ricochet"]);
    let expected = (stats.damage * 1.45).ceil() as u32;
    let blobs = [(vec2(0.0, STAND), stats), (vec2(-4.0, 0.0), Stats::default())];
    let mut t = Test::new(map, &blobs);
    t.tap(0, vec2(5.36, 2.7), Buttons::FIRE);
    t.run(40);
    assert_eq!(t.count(|e| matches!(e, GameEvent::BulletBounced { .. })), 1);
    assert_eq!(t.damage(1, DamageKind::Bullet), expected);

    // Straight down from above: bounces off the floor and up into the victim hovering there.
    let mut t = Test::new(arena(), &[(vec2(0.0, STAND), with(&["Rubber Rounds"]))]);
    t.tap(0, vec2(4.0, FLOOR), Buttons::FIRE);
    t.run(20);
    let bounce = t.events.iter().find_map(|e| match e {
        GameEvent::BulletBounced { normal, .. } => Some(normal.dir()),
        _ => None,
    });
    assert!(bounce.unwrap().y < -0.99, "floor normal points up: {bounce:?}");
    assert!(t.sim.bullets().values().all(|b| b.vel.y < 0.0));
}

#[test]
fn piercing_hits_everyone_in_line() {
    for (names, hit) in [(&["Skewer"][..], true), (&[], false)] {
        let stats = with(names);
        let plain = Stats::default;
        let at = |x| vec2(x, STAND);
        let mut t =
            Test::new(arena(), &[(at(-4.0), stats), (at(0.0), plain()), (at(1.5), plain())]);
        t.tap(0, vec2(1.0, STAND), Buttons::FIRE);
        t.run(30);
        assert!(t.damage(1, DamageKind::Bullet) > 0);
        assert_eq!(t.damage(2, DamageKind::Bullet) > 0, hit);
    }
}

#[test]
fn status_effects() {
    let d = duel(with(&["Swamp Water"]), Stats::default());
    assert!(d.state(1).status.contains(StatusFlags::POISONED));
    let mut d = d;
    d.run(300);
    let (direct, poison) = (d.damage(1, DamageKind::Bullet), d.damage(1, DamageKind::Poison));
    // Poison arrives in rounded-up chunks.
    assert!(direct == 23 && (15..=26).contains(&poison), "{direct} + {poison}");
    assert!((d.hp(1) - (100.0 - 22.4 * 1.7)).abs() < 1.0, "{}", d.hp(1));

    let d = duel(with(&["Hot Sauce"]), Stats::default());
    assert!(d.state(1).status.contains(StatusFlags::BURNING));

    let mut d = duel(with(&["Brain Freeze"]), Stats::default());
    assert!(d.state(1).status.contains(StatusFlags::SLOWED));
    d.input(1, 1.0, vec2(9.0, 0.0), Buttons::empty());
    d.run(35);
    assert!(d.state(1).vel.get().x < 7.0);

    let mut t = Test::new(
        arena(),
        &[(vec2(-1.5, STAND), with(&["Doorknob Zap"])), (vec2(1.5, STAND), Stats::default())],
    );
    t.tap(0, vec2(1.5, STAND), Buttons::FIRE);
    t.run(6);
    assert!(t.state(1).status.contains(StatusFlags::STUNNED));
    t.tap(1, vec2(0.0, 0.0), Buttons::JUMP);
    t.run(3);
    assert_eq!(t.count(|e| matches!(e, GameEvent::Jumped { .. })), 0);
    t.run(60);
    assert!(!t.state(1).status.contains(StatusFlags::STUNNED));
}

#[test]
fn explosive_bullets_splash_and_rocket_jump() {
    let mut t = Test::new(
        arena(),
        &[(vec2(-3.0, STAND), with(&["Popcorn"])), (vec2(2.5, STAND), Stats::default())],
    );
    // At the floor just before the target.
    t.tap(0, vec2(3.0, FLOOR), Buttons::FIRE);
    t.run(30);
    assert_eq!(t.count(|e| matches!(e, GameEvent::Explosion { .. })), 1);
    assert!(t.damage(1, DamageKind::Explosion) > 5);

    let mut t = Test::new(arena(), &[(vec2(0.0, STAND), with(&["Popcorn", "Shove Off"]))]);
    t.tap(0, vec2(0.0, 9.0), Buttons::FIRE);
    t.run(12);
    assert!(STAND - t.pos(0).y > 1.0, "{:?}", t.pos(0));
    assert!(t.hp(0) > 80.0, "own blasts hurt less: {}", t.hp(0));
}

#[test]
fn gum_sticks_then_explodes() {
    let mut t = Test::new(
        arena(),
        &[(vec2(-2.5, STAND), with(&["Chewed Gum"])), (vec2(2.5, STAND), Stats::default())],
    );
    t.tap(0, vec2(2.5, STAND), Buttons::FIRE);
    t.run(20);
    assert_eq!(t.sim.bullets().len(), 1);
    assert_eq!(t.hp(1), 100.0);
    // It rides along.
    t.input(1, 1.0, vec2(9.0, 0.0), Buttons::empty());
    t.run(20);
    let bullet = t.sim.bullets().values().next().unwrap().pos;
    assert!(bullet.distance(t.pos(1)) < 0.8);
    t.run(40);
    assert!(t.sim.bullets().is_empty());
    assert!(t.damage(1, DamageKind::Explosion) > 20);
}

#[test]
fn splitting_homing_boomerang() {
    let mut map = arena();
    map.statics.push(StaticDef::block(6.0, 0.0, 1.0, 12.0));
    let mut t = Test::new(map, &[(vec2(-4.0, STAND), with(&["Mitosis"]))]);
    t.tap(0, vec2(6.0, 2.0), Buttons::FIRE);
    t.run(24);
    assert_eq!(t.sim.bullets().len(), 3);
    assert!(t.sim.bullets().values().all(|b| b.vel.x < 5.0));

    // Aimed well above the target.
    for (names, hits) in [(&[][..], false), (&["Nosy Bullets", "Nosy Bullets"], true)] {
        let blobs = [(vec2(-7.0, STAND), with(names)), (vec2(7.0, STAND), Stats::default())];
        let mut t = Test::new(arena(), &blobs);
        t.tap(0, vec2(7.0, -1.0), Buttons::FIRE);
        t.run(90);
        assert_eq!(t.damage(1, DamageKind::Bullet) > 0, hits);
    }

    let mut t = Test::new(arena(), &[(vec2(0.0, STAND), with(&["Homesick"]))]);
    t.tap(0, vec2(9.0, 0.0), Buttons::FIRE);
    t.run(30);
    let out = t.sim.bullets().values().next().unwrap().pos;
    assert!(out.distance(t.pos(0)) > 8.0);
    t.run(80);
    assert!(t.sim.bullets().is_empty(), "caught");
    assert_eq!(t.hp(0), 100.0);
}

#[test]
fn distance_last_shot_and_burst() {
    let near = duel(with(&["Long Haul"]), Stats::default()).damage(1, DamageKind::Bullet);
    let mut t = Test::new(
        arena(),
        &[(vec2(-13.0, STAND), with(&["Long Haul"])), (vec2(9.0, STAND), Stats::default())],
    );
    t.tap(0, vec2(9.0, STAND - 0.7), Buttons::FIRE);
    t.run(80);
    let far = t.damage(1, DamageKind::Bullet);
    assert!(near >= 20 && far > near * 3 / 2, "{near} near, {far} far");

    let last = duel(edit(|s| (s.magazine, s.last_shot) = (1, 2.5)), Stats::default());
    assert_eq!(last.damage(1, DamageKind::Bullet), 70);

    let burst = duel(with(&["Hiccups"]), Stats::default());
    assert_eq!(burst.count(|e| matches!(e, GameEvent::ShotFired { .. })), 3);
    assert_eq!(burst.state(0).ammo, 5);
}

#[test]
fn bullets_do_not_reach_through_walls() {
    let mut map = arena();
    map.statics.push(StaticDef::block(0.7, 0.0, 0.3, 12.0));
    let mut t = Test::plain(map, &[vec2(0.0, STAND), vec2(1.5, STAND)]);
    t.tap(0, vec2(5.0, STAND), Buttons::FIRE);
    t.run(20);
    assert_eq!(t.damage(1, DamageKind::Bullet), 0);
    assert_eq!(t.count(|e| matches!(e, GameEvent::BulletHit { target: HitTarget::World, .. })), 1);
}

// ---------------------------------------------------------------- body cards

#[test]
fn lifesteal_thorns_armor_shield() {
    let mut t = Test::new(
        arena(),
        &[
            (vec2(-2.5, STAND), with(&["Mosquito Mode"])),
            (vec2(2.5, STAND), with(&["Hedgehog Hug"])),
        ],
    );
    t.sim.damage_blob(0, 50.0, None, DamageKind::Bullet, vec2(1.0, 0.0));
    let before = t.hp(0);
    t.tap(0, vec2(2.5, STAND), Buttons::FIRE);
    t.run(40);
    // 30% of a hit back, as much reflected.
    assert!((t.hp(0) - before).abs() < 0.1, "{} -> {}", before, t.hp(0));
    assert!(t.count(|e| matches!(e, GameEvent::Healed { id: 0, .. })) >= 1);

    assert_eq!(duel(Stats::default(), with(&["Bubble Wrap"])).damage(1, DamageKind::Bullet), 23);

    let mut t = Test::new(arena(), &[(vec2(0.0, STAND), with(&["Do Not Disturb"]))]);
    t.tap(0, vec2(0.0, -9.0), Buttons::FIRE);
    t.tap(0, vec2(0.0, -9.0), Buttons::RELOAD);
    assert!(t.state(0).status.contains(StatusFlags::SHIELDED));
    t.sim.damage_blob(0, 45.0, None, DamageKind::Bullet, vec2(1.0, 0.0));
    t.run(1);
    assert_eq!(t.hp(0), 75.0);
    assert!(!t.state(0).status.contains(StatusFlags::SHIELDED));
    assert_eq!(t.count(|e| matches!(e, GameEvent::ShieldHit { broken: true, .. })), 1);
}

#[test]
fn regeneration_waits_for_peace() {
    let mut t = Test::new(arena(), &[(vec2(0.0, STAND), with(&["Scab Factory"]))]);
    t.sim.damage_blob(0, 50.0, None, DamageKind::Bullet, vec2(1.0, 0.0));
    t.run(ticks(2.9));
    assert_eq!(t.hp(0), 50.0);
    t.run(ticks(4.0));
    assert!((70.0..80.0).contains(&t.hp(0)), "{}", t.hp(0));
}

#[test]
fn dying_well() {
    // Spare Self.
    let mut t = Test::new(arena(), &[(vec2(0.0, STAND), with(&["Spare Self"]))]);
    t.sim.damage_blob(0, 500.0, None, DamageKind::Bullet, vec2(1.0, 0.0));
    t.run(ticks(1.1));
    assert!(t.sim.blobs()[&0].alive() && t.hp(0) < 40.0);
    assert_eq!(t.count(|e| matches!(e, GameEvent::Revived { id: 0, .. })), 1);
    t.sim.damage_blob(0, 500.0, None, DamageKind::Bullet, vec2(1.0, 0.0));
    assert!(!t.sim.blobs()[&0].alive());

    // Parting Gift, taking the killer along; kills reward the killer first.
    let mut t = Test::new(
        arena(),
        &[
            (vec2(0.0, STAND), with(&["Snack Break", "Victory Lap"])),
            (vec2(1.5, STAND), with(&["Parting Gift"])),
        ],
    );
    t.sim.damage_blob(0, 80.0, None, DamageKind::Bullet, vec2(1.0, 0.0));
    t.sim.damage_blob(1, 500.0, Some(0), DamageKind::Bullet, vec2(1.0, 0.0));
    assert!((t.hp(0) - 60.0).abs() < 0.1);
    t.run(5);
    assert!(t.state(0).status.contains(StatusFlags::ENRAGED));
    t.run(20);
    let blast = |e: &GameEvent| {
        matches!(e, GameEvent::Damaged { id: 0, source: Some(1), kind: DamageKind::Explosion, .. })
    };
    assert_eq!(t.count(blast), 1);
}

#[test]
fn slam_and_glide() {
    let mut t = Test::new(
        arena(),
        &[(vec2(0.0, -2.0), with(&["Meteor Habit"])), (vec2(1.8, STAND), Stats::default())],
    );
    t.input(0, 0.0, vec2(5.0, 0.0), Buttons::DOWN);
    t.run(60);
    assert!(t.damage(1, DamageKind::Explosion) > 15);
    assert_eq!(t.damage(0, DamageKind::Explosion), 0);

    let mut t = Test::new(arena(), &[(vec2(0.0, -6.0), with(&["Dandelion"]))]);
    t.input(0, 0.0, vec2(5.0, 0.0), Buttons::JUMP);
    t.run(80);
    assert!(t.state(0).vel.get().y < 4.0);
    assert!(t.state(0).status.contains(StatusFlags::LOW_GRAVITY));
}

#[test]
fn weight_matters() {
    let light = duel(Stats::default(), Stats::default()).pos(1).x;
    let heavy = duel(Stats::default(), with(&["Anvil Genes", "Anvil Genes"])).pos(1).x;
    assert!(light - 2.5 > 0.2 && heavy - 2.5 < (light - 2.5) * 0.6, "{light} {heavy}");
}

// ---------------------------------------------------------------- robustness

#[test]
fn same_seed_same_game() {
    let play = || {
        let map = tumblefire_core::maps::all().remove(4);
        let spawns = map.spawns.clone();
        let mut sim = Sim::new(map, 11);
        for id in 0..4_u8 {
            sim.add_blob(id, with(&["Gravel Mouth", "Mitosis", "Popcorn"]));
            sim.spawn_blob(id, spawns[id as usize], 0, SpawnKind::RoundStart);
        }
        let mut log = vec![];
        for tick in 1..400_u32 {
            for id in 0..4_u8 {
                let aim = Vec2::from_angle(tick as f32 * 0.1 + id as f32) * 8.0;
                sim.set_input(id, InputFrame::new(tick, 0.5, aim, Buttons::FIRE));
            }
            sim.step();
            log.extend(sim.drain_events());
        }
        (log, sim.player_states(), sim.prop_states())
    };
    assert!(play() == play());
}

/// Everybody with one maxed-out copy of a different quarter of the catalogue, then with all of
/// it: nothing panics, and every state still encodes to something sane.
#[test]
fn absurd_builds_survive() {
    let all: Vec<CardId> =
        cards::CARDS.iter().flat_map(|c| vec![c.id; c.max_stacks as usize]).collect();
    for everything in [false, true] {
        let maps = tumblefire_core::maps::all();
        for map in maps.into_iter().step_by(3) {
            let spawns = map.spawns.clone();
            let mut sim = Sim::new(map, 5);
            for id in 0..8_u8 {
                let own = all.iter().skip(id as usize).step_by(8).copied().collect::<Vec<_>>();
                let owned = if everything { &all } else { &own };
                sim.add_blob(id, Stats::from_cards(owned));
                sim.spawn_blob(id, spawns[id as usize], 0, SpawnKind::RoundStart);
            }
            for tick in 1..=8 * TICK_RATE {
                for id in 0..8_u8 {
                    let buttons = Buttons::from_bits_truncate((tick / 7 + id as u32 * 3) as u8)
                        | Buttons::FIRE;
                    let target = sim.blob_pos((id + 1) % 8).unwrap();
                    let axis = (target.x - sim.blob_pos(id).unwrap().x).clamp(-1.0, 1.0);
                    sim.set_input(id, InputFrame::new(tick, axis, target, buttons));
                    if !sim.blobs()[&id].alive() {
                        sim.spawn_blob(id, spawns[id as usize], 0, SpawnKind::Respawn);
                    }
                }
                sim.step();
                assert!(sim.bullets().len() <= 120);
                for p in sim.player_states() {
                    assert!(p.pos.get().length() < 60.0 && p.vel.get().length() < 60.0, "{p:?}");
                    assert!(!p.alive() || (p.hp > 0 && p.hp <= p.max_hp), "{p:?}");
                }
                for b in sim.bullets().values() {
                    assert!(b.pos.x.is_finite() && b.vel.length() < 200.0);
                }
                for e in sim.drain_events() {
                    let bytes = encode(&e);
                    assert!(decode::<GameEvent>(&bytes).unwrap() == e);
                }
            }
        }
    }
}

// ---------------------------------------------------------------- map elements

fn zone(kind: ZoneKind, pos: Vec2, half: Vec2) -> ZoneDef {
    ZoneDef { kind, pos, half }
}
fn crate_at(x: f32, y: f32) -> PropDef {
    PropDef::new(PropKind::Crate, Shape::rect(1.0, 1.0), vec2(x, y)).density(0.7)
}

#[test]
fn wind_carries_blobs_and_props() {
    let mut map = arena();
    let wind = ZoneKind::Wind { push: vec2(0.0, -45.0), gust: 0.0 };
    map.zones.push(zone(wind, vec2(0.0, 0.0), vec2(2.0, 6.0)));
    map.props.push(crate_at(1.2, STAND));
    let mut t = Test::plain(map, &[vec2(-0.5, STAND), vec2(8.0, STAND)]);
    t.run(40);
    assert!(t.pos(0).y < STAND - 2.0, "{:?}", t.pos(0));
    assert!(t.sim.prop_pos(0).unwrap().y < STAND - 2.0);
    assert!((t.pos(1).y - STAND).abs() < 0.1);
}

#[test]
fn gusts_come_and_go() {
    let z = zone(ZoneKind::Wind { push: vec2(30.0, 0.0), gust: 4.0 }, Vec2::ZERO, vec2(1.0, 1.0));
    let blows = (0..400).filter(|i| z.wind_at(*i as f32 * 0.01).x > 1.0).count();
    let calm = (0..400).filter(|i| z.wind_at(*i as f32 * 0.01).x == 0.0).count();
    assert!((200..300).contains(&blows) && calm > 120, "{blows} {calm}");
}

#[test]
fn upside_down_one_walks_and_jumps_on_the_ceiling() {
    let mut map = arena();
    map.statics.push(StaticDef::block(0.0, -3.0, 20.0, 1.0));
    map.zones.push(zone(ZoneKind::Gravity { scale: -1.0 }, vec2(0.0, 1.0), vec2(9.0, 5.0)));
    let mut t = Test::plain(map, &[vec2(0.0, 1.0)]);
    t.run(60);
    assert!((t.pos(0).y + 2.0).abs() < 0.1, "{:?}", t.pos(0));
    assert!(t.state(0).flags.contains(PlayerFlags::GROUNDED));
    t.input(0, 1.0, vec2(9.0, 0.0), Buttons::empty());
    t.run(20);
    assert!(t.state(0).vel.get().x > 8.0);
    t.tap(0, vec2(5.0, 0.0), Buttons::JUMP);
    t.run(6);
    assert!(t.state(0).vel.get().y > 5.0, "jumps down: {:?}", t.state(0).vel.get());
    t.run(60);
    assert!((t.pos(0).y + 2.0).abs() < 0.1);
}

#[test]
fn water_floats_wood_sinks_stone_and_lets_blobs_swim() {
    let mut map = arena();
    // Surface at 0, floor at 5.
    map.zones.push(zone(ZoneKind::Water, vec2(0.0, 2.5), vec2(12.0, 2.5)));
    map.props.push(crate_at(3.0, 2.0));
    map.props.push(PropDef::new(PropKind::Boulder, Shape::Ball { radius: 0.5 }, vec2(6.0, 2.0)));
    let mut t = Test::plain(map, &[vec2(-3.0, 4.0)]);
    t.run(400);
    let (wood, stone) = (t.sim.prop_pos(0).unwrap(), t.sim.prop_pos(1).unwrap());
    assert!(wood.y.abs() < 0.6, "{wood:?}");
    assert!(stone.y > 4.2, "{stone:?}");
    assert!((-0.5..0.6).contains(&t.pos(0).y), "blobs bob at the surface: {:?}", t.pos(0));
    // Never on the ground, and yet jumps keep coming.
    let up = t.pos(0).y;
    t.tap(0, vec2(-3.0, -9.0), Buttons::JUMP);
    t.run(10);
    assert!(t.pos(0).y < up - 0.8, "{} {}", t.pos(0).y, up);
    // Bullets do not get far.
    let mut dry = Test::plain(arena(), &[vec2(-9.0, 4.0)]);
    for t in [&mut t, &mut dry] {
        t.sim.spawn_blob(0, vec2(-9.0, 4.0), 0, SpawnKind::Respawn);
        t.tap(0, vec2(9.0, 4.0), Buttons::FIRE);
        t.run(18);
    }
    let x = |t: &Test| t.sim.bullets().values().next().unwrap().pos.x;
    assert!(x(&t) < x(&dry) - 1.0, "{} {}", x(&t), x(&dry));
}

#[test]
fn water_puts_out_fires() {
    let mut map = arena();
    map.zones.push(zone(ZoneKind::Water, vec2(0.0, 3.0), vec2(3.0, 2.0)));
    let burn = |s: &mut Stats| s.burn = 60.0;
    let spots = [(vec2(-5.0, 3.0), edit(burn)), (vec2(0.0, 3.0), Stats::default())];
    let mut t = Test::new(map, &spots);
    t.tap(0, vec2(0.0, 3.0), Buttons::FIRE);
    t.run(120);
    assert_eq!(t.damage(1, DamageKind::Fire), 0);
    assert!(t.damage(1, DamageKind::Bullet) > 0);
}

#[test]
fn belts_carry_blobs_and_crates() {
    let mut map = arena();
    map.statics.push(StaticDef::block(0.0, 4.5, 20.0, 1.0).belt(4.0));
    map.props.push(crate_at(-4.0, 3.4));
    let mut t = Test::plain(map, &[vec2(-7.0, 3.4)]);
    t.run(90);
    let (blob, prop) = (t.pos(0).x, t.sim.prop_pos(0).unwrap().x);
    assert!((-2.5..-0.5).contains(&blob), "{blob}");
    assert!((0.5..2.5).contains(&prop), "{prop}");
    // Against the belt, one is slower.
    t.input(0, -1.0, vec2(-9.0, 0.0), Buttons::empty());
    t.run(20);
    assert!((-6.5..-4.5).contains(&t.state(0).vel.get().x), "{:?}", t.state(0).vel.get());
}

fn with_portals() -> MapDef {
    let mut map = arena();
    map.statics.push(StaticDef::block(6.0, 2.0, 1.0, 6.0));
    // In the left side of that wall, and in the air facing up.
    let ends = [
        PortalEnd { pos: vec2(5.5, 4.0), facing: std::f32::consts::PI },
        PortalEnd { pos: vec2(-8.0, 0.0), facing: -std::f32::consts::FRAC_PI_2 },
    ];
    map.portals.push(PortalDef { ends, half: 1.0 });
    map
}

#[test]
fn portals_keep_momentum() {
    let mut t = Test::plain(with_portals(), &[vec2(0.0, STAND)]);
    t.input(0, 1.0, vec2(9.0, 0.0), Buttons::empty());
    let mut through = false;
    for _ in 0..90 {
        t.run(1);
        if t.count(|e| matches!(e, GameEvent::Teleported { id: Some(0), portal: 0, end: 0 })) > 0 {
            through = true;
            break;
        }
    }
    assert!(through, "{:?}", t.pos(0));
    let (pos, vel) = (t.pos(0), t.state(0).vel.get());
    assert!((pos.x + 8.0).abs() < 1.0 && pos.y < 0.0, "{pos:?}");
    assert!(vel.y < -8.0 && vel.x.abs() < 1.0, "sideways became up: {vel:?}");
}

#[test]
fn portals_take_bullets_and_crates() {
    let mut map = with_portals();
    map.props.push(crate_at(3.0, STAND));
    let mut t = Test::plain(map, &[vec2(-2.0, 3.4), vec2(-8.0, -6.0)]);
    t.sim.set_frozen(1, true);
    t.tap(0, vec2(5.5, 3.4), Buttons::FIRE);
    t.run(30);
    assert_eq!(t.count(|e| matches!(e, GameEvent::BulletTeleported { .. })), 1);
    assert!(t.damage(1, DamageKind::Bullet) > 0, "hit from below");
    // Push the crate in.
    t.input(0, 1.0, vec2(9.0, 0.0), Buttons::empty());
    t.run(100);
    let gone = t.count(|e| matches!(e, GameEvent::Teleported { id: None, .. }));
    assert!(gone >= 1, "{:?}", t.sim.prop_pos(0));
}

#[test]
fn portals_are_solid_from_behind_and_too_small_for_giants() {
    let mut t = Test::new(with_portals(), &[(vec2(0.0, 4.0), edit(|s| s.radius = 1.0))]);
    t.run(5);
    let count = |t: &Test| t.count(|e| matches!(e, GameEvent::Teleported { .. }));
    // From below, through the one in the air.
    t.sim.spawn_blob(0, vec2(-8.0, 2.5), 0, SpawnKind::Respawn);
    t.run(30);
    t.tap(0, vec2(-8.0, -9.0), Buttons::JUMP);
    t.run(12);
    assert_eq!(count(&t), 0);
}

#[test]
fn crumbling_platforms_fall_and_come_back() {
    let mut map = arena();
    map.statics.push(StaticDef::block(0.0, 2.0, 3.0, 0.5).crumbling(0.5, 2.0));
    let mut t = Test::plain(map, &[vec2(0.0, 1.2)]);
    t.run(20);
    assert_eq!(t.sim.crumble_states().len(), 1);
    assert!(t.pos(0).y < 1.5, "still holds");
    t.run(60);
    assert!(t.pos(0).y > 4.0, "gave way: {:?}", t.pos(0));
    assert!(t.sim.crumble_states()[0].gone);
    t.run(120);
    assert_eq!(t.sim.crumble_states(), vec![]);
    assert_eq!(t.count(|e| matches!(e, GameEvent::PlatformBack { index: _ })), 1);
    t.sim.spawn_blob(0, vec2(0.0, 1.2), 0, SpawnKind::Respawn);
    t.run(15);
    assert!(t.pos(0).y < 1.5, "solid again");
}

// ---------------------------------------------------------------- what the newer cards do

#[test]
fn sticky_socks_hold_on_to_walls() {
    let mut map = arena();
    map.statics.push(StaticDef::block(4.0, 0.0, 1.0, 12.0));
    let mut t = Test::new(map, &[(vec2(3.0, -2.0), with(&["Sticky Socks"]))]);
    t.input(0, 1.0, vec2(9.0, 0.0), Buttons::empty());
    t.run(10);
    let y = t.pos(0).y;
    t.run(60);
    assert!(t.pos(0).y - y < 0.8, "slid {}", t.pos(0).y - y);
}

#[test]
fn moons_eat_bullets_sometimes() {
    let moons = edit(|s| s.moons = 3);
    let mut t =
        Test::new(arena(), &[(vec2(-5.0, STAND), Stats::default()), (vec2(3.0, STAND), moons)]);
    let mut shots = 0;
    for _ in 0..40 {
        t.tap(0, vec2(3.0, STAND), Buttons::FIRE);
        t.run(20);
        shots = t.count(|e| matches!(e, GameEvent::ShotFired { .. }));
        t.sim.spawn_blob(1, vec2(3.0, STAND), 0, SpawnKind::Respawn);
    }
    let hits = t.count(|e| matches!(e, GameEvent::Damaged { id: 1, .. }));
    assert!(hits > shots / 5 && hits < shots * 9 / 10, "{hits} of {shots}");
}

#[test]
fn mines_wait_for_others() {
    let miner = with(&["Potholes"]);
    let mut t =
        Test::new(arena(), &[(vec2(0.0, STAND), miner), (vec2(6.0, STAND), Stats::default())]);
    t.tap(0, vec2(0.0, -9.0), Buttons::FIRE);
    t.tap(0, vec2(0.0, -9.0), Buttons::RELOAD);
    t.run(60);
    assert_eq!(t.sim.gadget_states().len(), 1);
    assert_eq!(t.count(|e| matches!(e, GameEvent::Explosion { .. })), 0, "spares its owner");
    t.sim.spawn_blob(0, vec2(-9.0, STAND), 0, SpawnKind::Respawn);
    t.input(1, -1.0, Vec2::ZERO, Buttons::empty());
    t.run(60);
    assert!(t.damage(1, DamageKind::Explosion) > 10);
    assert_eq!(t.sim.gadget_states().len(), 0);
}

#[test]
fn mines_go_down_with_their_platform() {
    let mut map = arena();
    map.statics.push(StaticDef::block(0.0, 2.0, 3.0, 0.5).crumbling(1.5, 2.0));
    let mut t = Test::new(map, &[(vec2(0.0, 1.2), with(&["Potholes"]))]);
    t.tap(0, vec2(0.0, -9.0), Buttons::FIRE);
    t.tap(0, vec2(0.0, -9.0), Buttons::RELOAD);
    t.run(20);
    assert_eq!(t.sim.gadget_states().len(), 1);
    t.run(90);
    assert!(t.sim.crumble_states()[0].gone);
    assert_eq!(t.sim.gadget_states(), vec![]);
}

#[test]
fn mines_and_rams_spare_allies() {
    let miner = edit(|s| (s.mine, s.ram, s.speed) = (40.0, 40.0, 14.0));
    let mut t =
        Test::new(arena(), &[(vec2(0.0, STAND), miner), (vec2(6.0, STAND), Stats::default())]);
    t.sim.truce.teams = [(0, 1), (1, 1)].into();
    t.tap(0, vec2(0.0, -9.0), Buttons::FIRE);
    t.tap(0, vec2(0.0, -9.0), Buttons::RELOAD);
    t.input(0, 1.0, Vec2::ZERO, Buttons::empty());
    t.run(50);
    t.sim.spawn_blob(1, vec2(0.0, STAND), 0, SpawnKind::Respawn);
    t.run(60);
    assert_eq!((t.hp(1), t.sim.gadget_states().len()), (100.0, 1));
}

#[test]
fn ramming_and_stomping_hurt_the_other_one() {
    let ram = edit(|s| (s.ram, s.speed) = (40.0, 14.0));
    let mut t =
        Test::new(arena(), &[(vec2(-6.0, STAND), ram), (vec2(2.0, STAND), Stats::default())]);
    t.input(0, 1.0, vec2(9.0, 0.0), Buttons::empty());
    t.run(50);
    assert!(t.damage(1, DamageKind::Ram) >= 15 && t.hp(0) == 100.0);

    let stomp = with(&["Bad Landing"]);
    let mut t =
        Test::new(arena(), &[(vec2(0.0, 0.0), stomp), (vec2(0.0, STAND), Stats::default())]);
    t.run(60);
    assert!(t.damage(1, DamageKind::Ram) >= 20, "{}", t.damage(1, DamageKind::Ram));
    assert_eq!(t.hp(0), 100.0);
}

#[test]
fn swapping_trades_places() {
    let blobs = [(vec2(-5.0, STAND), with(&["Swap Meet"])), (vec2(5.0, STAND), Stats::default())];
    let mut t = Test::new(arena(), &blobs);
    t.tap(0, vec2(5.0, STAND), Buttons::FIRE);
    t.run(30);
    assert!(t.pos(0).x > 4.0 && t.pos(1).x < -4.0, "{:?} {:?}", t.pos(0), t.pos(1));
}

#[test]
fn tongues_pull_both_ways() {
    let frog = with(&["Frog Tongue"]);
    let mut t =
        Test::new(arena(), &[(vec2(-5.0, STAND), frog), (vec2(5.0, STAND), Stats::default())]);
    t.tap(0, vec2(5.0, STAND), Buttons::FIRE);
    t.run(35);
    assert!(t.pos(0).x > -4.0 && t.pos(1).x < 4.9, "{:?} {:?}", t.pos(0), t.pos(1));
    assert_eq!(t.count(|e| matches!(e, GameEvent::Yanked { id: 0, .. })), 1);
}

#[test]
fn ghosts_pass_walls_and_seekers_find_a_way() {
    let mut map = arena();
    map.statics.push(StaticDef::block(0.0, 0.0, 1.0, 12.0));
    let ghost = with(&["Tunnel Vision"]);
    let mut t = Test::new(map, &[(vec2(-5.0, STAND), ghost), (vec2(5.0, STAND), Stats::default())]);
    t.tap(0, vec2(5.0, STAND), Buttons::FIRE);
    t.run(40);
    assert!(t.damage(1, DamageKind::Bullet) > 0);

    let seeker = with(&["Second Opinion"]);
    let blobs = [(vec2(-5.0, STAND), seeker), (vec2(5.0, STAND), Stats::default())];
    let mut t = Test::new(arena(), &blobs);
    // At the floor.
    t.tap(0, vec2(-3.0, 5.0), Buttons::FIRE);
    t.run(60);
    assert!(t.damage(1, DamageKind::Bullet) > 0);
}

#[test]
fn wells_pull_others_only() {
    let blobs = [(vec2(-6.0, STAND), with(&["Sinkhole"])), (vec2(1.0, STAND), Stats::default())];
    let mut t = Test::new(arena(), &blobs);
    t.input(0, 0.0, vec2(0.0, 5.0), Buttons::FIRE);
    t.run(1);
    t.input(0, 0.0, vec2(0.0, 5.0), Buttons::empty());
    t.run(50);
    assert!(t.pos(1).x < 0.6 && (t.pos(0).x + 6.0).abs() < 0.6, "{:?} {:?}", t.pos(0), t.pos(1));
}

#[test]
fn a_spare_pulse_and_a_puddle() {
    let blobs = [(vec2(0.0, STAND), with(&["Double Take", "Molasses", "Understudy"]))];
    let mut t = Test::new(arena(), &blobs);
    for _ in 0..3 {
        t.tap(0, vec2(9.0, 0.0), Buttons::PULSE);
        t.run(20);
    }
    assert_eq!(t.count(|e| matches!(e, GameEvent::PulseUsed { .. })), 2);
    assert_eq!(t.sim.gadget_states().len(), 2, "one of each");
}

#[test]
fn shot_props_become_bombs() {
    let mut map = arena();
    map.props.push(crate_at(3.0, STAND));
    let blobs = [(vec2(-5.0, STAND), with(&["Loose Fuse"])), (vec2(4.4, STAND), Stats::default())];
    let mut t = Test::new(map, &blobs);
    t.tap(0, vec2(3.0, STAND), Buttons::FIRE);
    t.run(80);
    assert_eq!(t.count(|e| matches!(e, GameEvent::PropPrimed { .. })), 1);
    assert!(t.damage(1, DamageKind::Explosion) > 5);
}

// ---------------------------------------------------------------- once broken

#[test]
fn poison_pays_out_under_fire() {
    let shooter = edit(|s| (s.poison, s.damage, s.magazine, s.spread) = (1.0, 5.0, 60, 0.0));
    let tank = edit(|s| s.max_hp = 800.0);
    let mut t = Test::new(arena(), &[(vec2(-3.0, STAND), shooter), (vec2(3.0, STAND), tank)]);
    t.input(0, 0.0, vec2(3.0, STAND), Buttons::FIRE);
    t.run(150);
    assert!(t.damage(1, DamageKind::Poison) >= 10, "{}", t.damage(1, DamageKind::Poison));
}

#[test]
fn arena_damage_is_not_reflected_and_does_not_renew_blame() {
    let hog = edit(|s| (s.thorns, s.max_hp) = (0.8, 800.0));
    let mut t =
        Test::new(arena(), &[(vec2(0.0, STAND), Stats::default()), (vec2(9.0, STAND), hog)]);
    let left = Vec2 { x: -1.0, y: 0.0 };
    t.sim.damage_blob(1, 5.0, Some(0), DamageKind::Bullet, left);
    let hp = t.hp(0);
    for _ in 0..30 {
        t.sim.damage_blob(1, 10.0, Some(0), DamageKind::SuddenDeath, left);
        t.run(10);
    }
    assert_eq!(t.hp(0), hp);
    t.sim.kill_blob(1, None, DamageKind::RingOut, left);
    t.run(1);
    assert_eq!(t.count(|e| matches!(e, GameEvent::Died { killer: Some(_), .. })), 0);
}

#[test]
fn every_follow_up_shot_comes_out() {
    for names in [&["Hiccups", "Garden Hose", "Espresso Shot"][..], &["Hiccups", "Hiccups"]] {
        let stats = with(names);
        let (burst, magazine) = (stats.burst as usize, stats.magazine as usize);
        let mut t = Test::new(arena(), &[(vec2(0.0, STAND), stats)]);
        t.input(0, 0.0, vec2(9.0, -9.0), Buttons::FIRE);
        while t.count(|e| matches!(e, GameEvent::ReloadStarted { .. })) == 0 {
            t.run(1);
        }
        t.run(20);
        let shots = t.count(|e| matches!(e, GameEvent::ShotFired { .. }));
        assert_eq!(shots, magazine * (burst + 1), "{names:?}");
    }
}

#[test]
fn nonsense_shapes_are_skipped() {
    let bad = [
        Shape::Poly { points: vec![] },
        Shape::Poly { points: vec![vec2(1.0, 1.0); 4] },
        Shape::Poly { points: vec![vec2(0.0, 0.0), vec2(1.0, 1.0), vec2(2.0, 2.0)] },
        Shape::Poly { points: vec![vec2(f32::NAN, 0.0), vec2(1.0, 0.0), vec2(0.0, 1.0)] },
        Shape::Ball { radius: -1.0 },
        Shape::Box { half: vec2(1.0, 0.0) },
    ];
    for shape in bad {
        assert!(tumblefire_core::sim::collider(&shape).is_none(), "{shape:?}");
        let mut map = arena();
        map.statics.push(StaticDef::new(shape, Vec2::ZERO));
        Test::plain(map, &[vec2(0.0, STAND)]).run(3);
    }
}

/// They could come from a server that is not to be trusted.
#[test]
fn degenerate_shapes_are_skipped() {
    use tumblefire_core::sim::collider;
    let (nan, inf) = (f32::NAN, f32::INFINITY);
    let bad: &[&[(f32, f32)]] = &[
        &[],
        &[(1.0, 1.0)],
        &[(1.0, 1.0); 4],
        &[(0.0, 0.0), (1.0, 1.0), (2.0, 2.0)],
        &[(0.0, 0.0), (1.0, 0.0), (nan, 2.0)],
        &[(0.0, 0.0), (1.0, 0.0), (inf, 2.0)],
    ];
    for points in bad {
        let points = points.iter().map(|&(x, y)| vec2(x, y)).collect();
        assert!(collider(&Shape::Poly { points }).is_none());
    }
    let points = vec![vec2(0.0, 0.0), vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(0.0, 1.0)];
    assert!(collider(&Shape::Poly { points }).is_some());
}
