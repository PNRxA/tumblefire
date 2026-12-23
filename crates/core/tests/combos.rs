//! Cards that have to get along: what becomes of the effects of hits when bullets stick first, and
//! who is to blame, healed or spared when several rules meet.

use tumblefire_core::cards::{CARDS, CardId};
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;
use tumblefire_core::sim::Sim;
use tumblefire_core::stats::Stats;
use tumblefire_core::{Vec2, ticks};

const FLOOR: f32 = 5.0;
const STAND: f32 = FLOOR - 0.5;
/// Enough for a bullet to arrive over there, and for gum to go off after that.
const FLIGHT: u32 = 20;
const FUSE: u32 = ticks(0.6) + 2;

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

fn with(names: &[&str]) -> Stats {
    let id = |name: &&str| CARDS.iter().find(|c| c.name == *name).expect(name).id;
    let mut stats = Stats::from_cards(&names.iter().map(id).collect::<Vec<CardId>>());
    // What is tested here is not the aim.
    stats.spread = 0.0;
    stats
}
fn plain() -> Stats {
    with(&[])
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
    /// The shooter at -2.5, somebody at 2.5.
    fn duel(cards: &[&str]) -> Self {
        Self::new(arena(), &[(vec2(-2.5, STAND), with(cards)), (vec2(2.5, STAND), plain())])
    }
    fn run(&mut self, n: u32) {
        for _ in 0..n {
            self.sim.step();
            self.events.extend(self.sim.drain_events());
        }
    }
    fn tap(&mut self, id: u8, aim: Vec2, button: Buttons) {
        for buttons in [button, Buttons::empty()] {
            self.seq += 1;
            self.sim.set_input(id, InputFrame::new(self.seq, 0.0, aim, buttons));
            self.run(1);
        }
    }
    fn walk(&mut self, id: u8, axis: f32) {
        self.seq += 1;
        self.sim.set_input(id, InputFrame::new(self.seq, axis, Vec2::ZERO, Buttons::empty()));
    }
    fn shoot(&mut self, at: Vec2) {
        self.tap(0, at, Buttons::FIRE);
        self.run(FLIGHT);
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
    fn any(&self, f: impl Fn(&GameEvent) -> bool) -> bool {
        self.count(f) > 0
    }
    fn stuck(&self) -> usize {
        self.sim.bullets().values().filter(|b| b.vel == Vec2::ZERO).count()
    }
}

const TARGET: Vec2 = Vec2 { x: 2.5, y: STAND };

// ---------------------------------------------------------------- chewed gum

/// Everything that hits do to somebody happens, but not before the gum goes off.
#[test]
fn gum_keeps_the_effects_of_hits_until_it_goes_off() {
    type Seen = fn(&Test) -> bool;
    let effects: [(&str, Seen); 10] = [
        ("Swap Meet", |t| t.any(|e| matches!(e, GameEvent::Swapped { a: 0, b: 1, .. }))),
        ("Mitosis", |t| t.sim.bullets().len() == 3),
        ("Frog Tongue", |t| t.any(|e| matches!(e, GameEvent::Yanked { id: 0, .. }))),
        ("Butterfingers", |t| t.state(1).ammo == plain().magazine - 1),
        ("Pickpocket", |t| t.state(0).ammo == t.state(0).max_ammo),
        ("Sticky Note", |t| t.state(1).status.contains(StatusFlags::MARKED)),
        ("Swamp Water", |t| t.state(1).status.contains(StatusFlags::POISONED)),
        ("Hot Sauce", |t| t.state(1).status.contains(StatusFlags::BURNING)),
        ("Brain Freeze", |t| t.state(1).status.contains(StatusFlags::SLOWED)),
        ("Doorknob Zap", |t| t.state(1).status.contains(StatusFlags::STUNNED)),
    ];
    for (card, seen) in effects {
        let mut t = Test::duel(&["Chewed Gum", card]);
        t.shoot(TARGET);
        assert!(t.stuck() == 1 && !seen(&t), "{card}: too early");
        while t.stuck() > 0 {
            t.run(1);
        }
        assert!(seen(&t), "{card}: nothing happens");
        assert!(t.hp(1) < 90.0, "{card}: hurts as well, {}", t.hp(1));
    }
}

/// How fast the victim goes right after the gum went off.
fn thrown(cards: &[&str]) -> Vec2 {
    let mut t = Test::duel(cards);
    t.shoot(TARGET);
    while t.stuck() > 0 {
        t.run(1);
    }
    t.state(1).vel.get()
}

#[test]
fn gum_throws_people_like_the_cards_say() {
    let (alone, cow) = (thrown(&["Chewed Gum"]), thrown(&["Chewed Gum", "Cow Launcher"]));
    assert!((alone.y - cow.y - 6.0).abs() < 0.8, "{alone:?} {cow:?}");
    let tongue = thrown(&["Chewed Gum", "Frog Tongue"]);
    assert!(alone.x > 2.0 && tongue.x < -2.0, "to the shooter: {alone:?} {tongue:?}");
}

#[test]
fn gum_hurts_whom_the_cards_say() {
    let damage = |cards: &[&str], prepare: fn(&mut Test)| {
        let mut t = Test::duel(cards);
        prepare(&mut t);
        let before = t.hp(1);
        t.shoot(TARGET);
        t.run(FUSE);
        before - t.hp(1)
    };
    let base = damage(&["Chewed Gum"], |_| {});
    let grudge = |t: &mut Test| t.sim.damage_blob(0, 1.0, Some(1), DamageKind::Bullet, Vec2::ZERO);
    let old_score = damage(&["Chewed Gum", "Old Score"], grudge);
    assert!((old_score / base - 1.45).abs() < 0.08, "{old_score} {base}");
    let weak = |t: &mut Test| {
        let hurt = Stats { max_hp: 1000.0, ..plain() };
        t.sim.set_stats(1, hurt);
        t.sim.damage_blob(1, 700.0, None, DamageKind::Crush, Vec2::ZERO);
    };
    let low_blow = damage(&["Chewed Gum", "Low Blow"], weak);
    assert!((low_blow / base - 1.5).abs() < 0.08, "{low_blow} {base}");

    // The lightning goes as far as it always does, which is further than the blast.
    let third = |cards: &[&str]| {
        let blobs = [(-2.5, with(cards)), (2.5, plain()), (6.5, plain())];
        let mut t = Test::new(arena(), &blobs.map(|(x, s)| (vec2(x, STAND), s)));
        t.shoot(TARGET);
        t.run(FUSE);
        (100.0 - t.hp(1), 100.0 - t.hp(2))
    };
    assert_eq!(third(&["Chewed Gum"]).1, 0.0);
    let (first, second) = third(&["Chewed Gum", "Static Cling"]);
    assert!((second / first - 0.4).abs() < 0.08, "{first} {second}");
}

#[test]
fn a_well_pulls_people_to_the_gum() {
    let mut t = Test::duel(&["Chewed Gum", "Sinkhole"]);
    t.shoot(vec2(0.5, FLOOR));
    assert!(t.stuck() == 1);
    assert_eq!(t.sim.gadget_states().len(), 1, "from the impact on");
    let before = t.pos(1).x;
    t.run(15);
    assert!(t.pos(1).x < before - 0.1, "{before} {}", t.pos(1).x);
}

#[test]
fn gum_works_on_things() {
    let mut map = arena();
    let block = Shape::rect(1.0, 1.0);
    map.props.push(PropDef::new(PropKind::Crate, block.clone(), TARGET).density(0.7).hp(500.0));
    let run = |cards: &[&str]| {
        let mut t = Test::new(map.clone(), &[(vec2(-2.5, STAND), with(cards))]);
        t.shoot(TARGET);
        t.run(ticks(0.6) - FLIGHT / 2);
        let left = t.sim.props()[&0].hp.unwrap();
        let speed = t.sim.prop_pos(0).unwrap().x;
        t.run(6);
        (t.sim.prop_pos(0).unwrap().x - speed, 500.0 - left, t)
    };
    let (_, base, _) = run(&["Chewed Gum"]);
    assert!(base > 10.0, "{base}");
    let (_, wrecked, _) = run(&["Chewed Gum", "Demolition Permit"]);
    assert!((wrecked / base - 3.0 * 1.15).abs() < 0.3, "{wrecked} {base}");
    let (.., t) = run(&["Chewed Gum", "Loose Fuse"]);
    assert_eq!(t.count(|e| matches!(e, GameEvent::PropPrimed { .. })), 1);
    let far = |cards: &[&str]| {
        let (.., mut t) = run(cards);
        t.run(20);
        t.sim.prop_pos(0).unwrap().x - TARGET.x
    };
    let (pushed, forklift) = (far(&["Chewed Gum"]), far(&["Chewed Gum", "Forklift Licence"]));
    assert!(forklift > pushed * 1.7, "{pushed} {forklift}");

    // Breakable blocks.
    let mut map = arena();
    let brick = BrickDef { hp: 120.0, back: 0.0 };
    map.statics.push(StaticDef { brick: Some(brick), ..StaticDef::block(2.5, 4.0, 1.0, 2.0) });
    for (cards, broken) in [(&["Chewed Gum"][..], 0), (&["Chewed Gum", "Demolition Permit"], 1)] {
        let mut t = Test::new(map.clone(), &[(vec2(-2.5, STAND), with(cards))]);
        t.shoot(TARGET);
        t.run(FUSE);
        assert_eq!(t.count(|e| matches!(e, GameEvent::BrickBroken { .. })), broken, "{cards:?}");
    }
}

/// The guide says to shoot them, so that has to work with any bullet.
#[test]
fn gum_presses_buttons_and_disturbs_platforms() {
    let mut map = arena();
    map.statics.push(StaticDef::block(2.5, 2.0, 1.0, 2.0).crumbling(5.0, 2.0));
    map.statics.push(StaticDef::block(12.0, 0.0, 1.0, 1.0));
    map.plates.push(PlateDef {
        pos: vec2(2.5, 4.9),
        half: vec2(0.7, 0.1),
        rot: 0.0,
        hold: 1.0,
        travel: 1.0,
        doors: vec![DoorDef { piece: 2, offset: vec2(0.0, -2.0) }],
    });
    for cards in [&[][..], &["Chewed Gum"], &["Chewed Gum", "Rubber Rounds"]] {
        let mut t = Test::new(map.clone(), &[(vec2(-2.5, STAND), with(cards))]);
        t.shoot(vec2(2.5, 2.0));
        assert!(t.any(|e| matches!(e, GameEvent::PlatformCrumbling { index: 1 })), "{cards:?}");
        t.run(20);
        t.shoot(vec2(2.5, 4.9));
        let pressed =
            |e: &GameEvent| matches!(e, GameEvent::PlateSwitched { plate: 0, down: true });
        assert!(t.any(pressed), "{cards:?}");
    }
}

/// Bullets that bounce do so first, and stick to what they meet after that.
#[test]
fn gum_bounces_before_it_sticks() {
    let bounced = |t: &Test| t.count(|e| matches!(e, GameEvent::BulletBounced { .. }));
    let mut t = Test::new(arena(), &[(vec2(-9.0, STAND), with(&["Chewed Gum", "Rubber Rounds"]))]);
    // Between the floor and a ceiling.
    t.shoot(vec2(-6.0, FLOOR));
    assert_eq!((bounced(&t), t.stuck()), (1, 0));
    let mut map = arena();
    map.statics.push(StaticDef::block(0.0, 2.0, 32.0, 1.0));
    let mut t = Test::new(map, &[(vec2(-9.0, STAND), with(&["Chewed Gum", "Rubber Rounds"]))]);
    t.shoot(vec2(-7.0, FLOOR));
    while bounced(&t) < 2 {
        t.run(1);
    }
    t.run(FLIGHT + 5);
    assert_eq!((bounced(&t), t.stuck()), (2, 1));
    // Straight at somebody after that, if there is a card for it.
    let mut t = Test::duel(&["Chewed Gum", "Second Opinion"]);
    t.shoot(vec2(-1.0, FLOOR));
    t.run(FUSE + 20);
    assert!(t.hp(1) < 70.0 && bounced(&t) == 1, "{}", t.hp(1));
}

/// Bullets that pass through people leave some gum on each of them.
#[test]
fn gum_passes_through_and_stays_behind() {
    let blobs = [
        (vec2(-6.0, STAND), with(&["Chewed Gum", "Skewer"])),
        (vec2(-2.0, STAND), Stats { max_hp: 500.0, ..plain() }),
        (vec2(2.5, STAND), Stats { max_hp: 500.0, ..plain() }),
        (vec2(7.0, STAND), Stats { max_hp: 500.0, ..plain() }),
    ];
    let mut t = Test::new(arena(), &blobs);
    t.shoot(vec2(7.0, STAND));
    t.run(6);
    assert_eq!(t.stuck(), 3, "on everybody");
    let near = |id: u8| {
        let at = t.pos(id);
        t.sim.bullets().values().filter(|b| b.pos.distance(at) < 0.8).count()
    };
    assert_eq!([1, 2, 3].map(near), [1, 1, 1]);
    t.run(FUSE);
    assert!((1..4).all(|id| t.hp(id) < 470.0), "{:?}", [1, 2, 3].map(|id| t.hp(id)));
    assert_eq!(t.count(|e| matches!(e, GameEvent::Explosion { .. })), 3);
    assert!(t.sim.bullets().is_empty());
}

#[test]
fn gum_that_finds_nothing_comes_home() {
    let mut t = Test::new(arena(), &[(vec2(0.0, STAND), with(&["Chewed Gum", "Homesick"]))]);
    t.tap(0, vec2(9.0, 0.0), Buttons::FIRE);
    t.run(28);
    let out = t.sim.bullets().values().next().unwrap().pos;
    assert!(out.distance(t.pos(0)) > 7.0, "{out:?}");
    t.run(80);
    assert!(t.sim.bullets().is_empty());
    let end = t.events.iter().find_map(|e| match e {
        GameEvent::BulletExpired { pos, .. } => Some(pos.get()),
        _ => None,
    });
    assert!(end.expect("gone").distance(t.pos(0)) < 1.0, "caught at {end:?}");
    assert!(!t.any(|e| matches!(e, GameEvent::Explosion { .. })));
}

/// Each bit is as good as any other gum, however long the first one waited.
#[test]
fn bits_of_gum_stick_and_blow_up_too() {
    let mut t = Test::duel(&["Chewed Gum", "Mitosis"]);
    t.shoot(vec2(0.0, FLOOR));
    t.run(FUSE);
    assert_eq!(t.sim.bullets().len(), 3);
    t.run(3);
    assert_eq!(t.sim.bullets().len(), 3, "still flying");
    t.run(120);
    assert_eq!(t.count(|e| matches!(e, GameEvent::Explosion { .. })), 4);
    assert!(t.sim.bullets().is_empty());
}

/// Somebody who died with gum on them is not hit by it in their next life.
#[test]
fn gum_does_not_follow_people_into_their_next_life() {
    let mut t = Test::duel(&["Chewed Gum", "Swap Meet", "Butterfingers"]);
    t.shoot(TARGET);
    t.sim.kill_blob(1, None, DamageKind::RingOut, Vec2::ZERO);
    t.run(2);
    t.sim.spawn_blob(1, vec2(12.0, STAND), 0, SpawnKind::Respawn);
    t.run(FUSE);
    assert!(!t.any(|e| matches!(e, GameEvent::Swapped { .. })));
    assert_eq!((t.state(1).ammo, t.hp(1)), (plain().magazine, 100.0));
}

// ---------------------------------------------------------------- allies

fn allied(t: &mut Test, friendly_fire: bool) {
    t.sim.truce.teams = [(0, 1), (1, 1)].into();
    t.sim.truce.friendly_fire = friendly_fire;
}

/// "Instead" means instead, also where allies can hurt each other.
#[test]
fn healing_bullets_do_not_hurt_allies() {
    for cards in [
        &["Get Well Card"][..],
        &["Get Well Card", "Hot Sauce", "Butterfingers"],
        &["Get Well Card", "Popcorn"],
        &["Get Well Card", "Chewed Gum", "Swamp Water"],
    ] {
        for friendly_fire in [false, true] {
            let mut t = Test::duel(cards);
            allied(&mut t, friendly_fire);
            t.sim.damage_blob(1, 50.0, None, DamageKind::Crush, Vec2::ZERO);
            t.shoot(TARGET);
            t.run(FUSE);
            assert!((t.hp(1) - 65.0).abs() < 0.5, "{cards:?} {friendly_fire}: {}", t.hp(1));
            assert_eq!(t.state(1).ammo, plain().magazine);
            assert!(!t.state(1).status.intersects(StatusFlags::BURNING | StatusFlags::POISONED));
        }
    }
    // Nor do their blasts, next to somebody else.
    let mut t = Test::duel(&["Get Well Card", "Popcorn"]);
    allied(&mut t, true);
    t.shoot(vec2(1.6, FLOOR));
    assert!(t.any(|e| matches!(e, GameEvent::Explosion { .. })));
    assert_eq!(t.hp(1), 100.0);
    // Other people's do.
    let mut t = Test::duel(&["Popcorn"]);
    allied(&mut t, true);
    t.shoot(vec2(1.6, FLOOR));
    assert!(t.hp(1) < 95.0);
}

// ---------------------------------------------------------------- blame

fn killer(t: &Test) -> Option<PlayerId> {
    let died = t.events.iter().find_map(|e| match e {
        GameEvent::Died { id: 1, killer, .. } => Some(*killer),
        _ => None,
    });
    died.expect("nobody died")
}

/// A helping hand does not take the credit for somebody's knock-out.
#[test]
fn allies_do_not_steal_knock_outs() {
    for friendly_fire in [false, true] {
        for hit in [true, false] {
            let mut map = arena();
            map.statics = vec![StaticDef::block(0.0, 6.0, 8.0, 2.0)];
            let blobs = [(-3.0, plain()), (3.4, plain()), (2.4, plain())];
            let mut t = Test::new(map, &blobs.map(|(x, s)| (vec2(x, STAND), s)));
            t.sim.truce.teams = [(0, 0), (1, 1), (2, 1)].into();
            t.sim.truce.friendly_fire = friendly_fire;
            if hit {
                t.sim.damage_blob(1, 5.0, Some(0), DamageKind::Bullet, vec2(1.0, 0.0));
            }
            t.tap(2, vec2(9.0, STAND), Buttons::PULSE);
            t.run(150);
            // Without anybody else, it was the ally.
            assert_eq!(killer(&t), Some(if hit { 0 } else { 2 }));
        }
    }
}

/// Where weapons only shove, that is what they get the credit for.
#[test]
fn harmless_shoves_count() {
    for cards in [&["Shove Off", "Shove Off"][..], &["Chewed Gum", "Shove Off"], &["Popcorn"]] {
        let mut map = arena();
        map.statics = vec![StaticDef::block(0.0, 6.0, 8.0, 2.0)];
        let blobs = [(vec2(-1.0, STAND), with(cards)), (vec2(3.6, STAND), plain())];
        let mut t = Test::new(map, &blobs);
        t.sim.truce.harmless = true;
        // Popcorn only sees them off with a second one.
        for _ in 0..3 {
            t.shoot(vec2(9.0, STAND));
        }
        t.run(150);
        assert_eq!(t.count(|e| matches!(e, GameEvent::Damaged { .. })), 0);
        assert_eq!(killer(&t), Some(0), "{cards:?}");
    }
}

fn lava(at: Vec2) -> HazardDef {
    HazardDef {
        kind: HazardKind::Lava,
        shape: Shape::rect(3.0, 1.0),
        pos: at,
        rot: 0.0,
        damage_per_second: 5.0,
        knockback: 6.0,
        motion: None,
    }
}

/// Who a burn is blamed on: whoever caused it, not whoever caused the one before.
#[test]
fn old_burns_are_forgotten() {
    let mut map = arena();
    map.hazards.push(lava(vec2(10.0, 4.6)));
    let tank = Stats { max_hp: 800.0, ..plain() };
    let blobs = [(vec2(-2.5, STAND), with(&["Hot Sauce"])), (vec2(2.5, STAND), tank)];
    let mut t = Test::new(map, &blobs);
    let burnt_by = |t: &Test| -> Vec<Option<PlayerId>> {
        let fire = |e: &GameEvent| match *e {
            GameEvent::Damaged { id: 1, source, kind: DamageKind::Fire, .. } => Some(source),
            _ => None,
        };
        t.events.iter().filter_map(fire).collect()
    };
    t.shoot(TARGET);
    t.run(ticks(3.5));
    assert!(!burnt_by(&t).is_empty() && burnt_by(&t).iter().all(|by| *by == Some(0)));
    t.run(ticks(1.0));
    t.events.clear();
    // Into the lava and out again, and again.
    t.walk(1, 1.0);
    t.run(ticks(0.9));
    t.walk(1, 0.0);
    t.run(ticks(3.5));
    assert!(burnt_by(&t).len() > 3 && burnt_by(&t).iter().all(|by| by.is_none()));
}

/// Falling back into the lava keeps the fire going, but not the blame.
#[test]
fn a_fire_that_never_goes_out_is_not_blamed_for_ever() {
    let mut map = arena();
    map.hazards.push(lava(vec2(2.5, 4.6)));
    let tank = Stats { max_hp: 800.0, ..plain() };
    let blobs = [(vec2(-2.5, STAND), with(&["Hot Sauce"])), (vec2(2.5, 2.0), tank)];
    let mut t = Test::new(map, &blobs);
    t.sim.damage_blob(1, 1.0, Some(0), DamageKind::Bullet, vec2(0.0, 1.0));
    t.run(ticks(3.0));
    let by = |t: &Test, who: Option<PlayerId>| {
        t.count(|e| matches!(e, GameEvent::Damaged { kind: DamageKind::Fire, source, .. } if *source == who))
    };
    assert!(by(&t, Some(0)) > 2 && by(&t, None) == 0);
    // The blame lasts for 4 s, and what was lit at the end of them for another 3.
    t.run(ticks(4.5));
    t.events.clear();
    t.run(ticks(3.0));
    assert!(by(&t, Some(0)) == 0 && by(&t, None) > 5, "{} {}", by(&t, Some(0)), by(&t, None));
}

// ---------------------------------------------------------------- the arena

/// All of the damage from lava, including the burns.
#[test]
fn a_welding_mask_halves_all_of_the_lava() {
    let touch = |cards: &[&str]| {
        let mut map = arena();
        let hot = HazardDef { damage_per_second: 70.0, knockback: 16.0, ..lava(vec2(0.0, 4.6)) };
        map.hazards.push(hot);
        let mut t = Test::new(map, &[(vec2(0.0, 3.0), with(cards))]);
        let hp = t.hp(0);
        // Once, and off to the side.
        t.walk(0, 1.0);
        t.run(60);
        t.walk(0, 0.0);
        t.run(ticks(3.5));
        assert_eq!(t.count(|e| matches!(e, GameEvent::Damaged { kind: DamageKind::Lava, .. })), 1);
        hp - t.hp(0)
    };
    let (bare, one, two) =
        (touch(&[]), touch(&["Welding Mask"]), touch(&["Welding Mask", "Welding Mask"]));
    assert!((one / bare - 0.5).abs() < 0.02 && (two / bare - 0.25).abs() < 0.02);
}

/// Where a bullet leaves is where it could have got to: in front of the opening.
#[test]
fn bullets_enter_portals_at_the_front() {
    let mut map = arena();
    map.statics.push(StaticDef::block(6.0, 2.0, 1.0, 6.0));
    let ends = [
        PortalEnd { pos: vec2(5.5, 4.0), facing: std::f32::consts::PI },
        PortalEnd { pos: vec2(-8.0, 0.0), facing: -std::f32::consts::FRAC_PI_2 },
    ];
    map.portals.push(PortalDef { ends, half: 1.0 });
    for i in 0..8 {
        let mut t = Test::new(map.clone(), &[(vec2(-2.0 + i as f32 * 0.07, STAND), plain())]);
        t.shoot(vec2(5.5, STAND));
        let from = t.events.iter().find_map(|e| match e {
            GameEvent::BulletTeleported { from, .. } => Some(from.get()),
            _ => None,
        });
        let from = from.expect("went through");
        assert!((5.2..5.5 - plain().bullet_radius).contains(&from.x), "{from:?}");
    }
}

/// Such a map does not come from the editor, but might from a server.
#[test]
fn lasers_that_lead_nowhere_do_nothing() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for which in 0..4 {
            let mut beam = BeamDef {
                from: vec2(-3.0, STAND),
                to: vec2(3.0, STAND),
                on: 1.0,
                off: 0.0,
                phase: 0.0,
                spin: 0.0,
                damage: 10.0,
            };
            match which {
                0 => beam.from.x = bad,
                1 => beam.to.y = bad,
                2 => beam.spin = bad,
                _ => (beam.from, beam.to) = (vec2(bad, bad), vec2(-bad, bad)),
            }
            let map = MapDef { beams: vec![beam], ..arena() };
            let mut t = Test::new(map, &[(vec2(0.0, STAND), plain())]);
            t.shoot(vec2(9.0, 0.0));
            assert!(t.state(0).alive() && t.pos(0).distance(vec2(0.0, STAND)) < 1.0);
            assert_eq!(t.hp(0), 100.0);
        }
    }
}
