//! The field guide: what there is on the maps and what it does, each with a little scene that
//! shows it. Free of Godot types.

use std::f32::consts::{FRAC_PI_2, PI};
use tumblefire_core::Vec2;
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;

/// Something to come across on a map.
pub struct Entry {
    pub name: &'static str,
    pub text: &'static str,
    pub icon: &'static str,
    /// Whether a map has it.
    pub on: fn(&MapDef) -> bool,
    /// A small map around one of them.
    pub scene: fn() -> MapDef,
    pub act: Act,
}

/// What a blob does there, over and over.
#[derive(Clone, Copy, Debug, Default)]
pub struct Act {
    /// Seconds for going to one side and back; 0 = stays. It never goes further than `reach`.
    pub walk: f32,
    pub reach: f32,
    /// Seconds between jumps.
    pub hop: f32,
    /// Shoots there.
    pub fire: Option<(f32, f32)>,
}

const FLOOR: f32 = 3.0;

fn scene(theme: Theme) -> MapDef {
    let mut map = bare(theme);
    map.statics.push(StaticDef::block(0.0, FLOOR + 1.0, 17.0, 2.0));
    map
}
/// Without a floor.
fn bare(theme: Theme) -> MapDef {
    MapDef {
        name: "Vignette".into(),
        theme,
        half_size: vec2(8.0, 4.5),
        kill_margin: 1.0,
        spawns: vec![vec2(-4.0, FLOOR - 1.0)],
        ..Default::default()
    }
}
fn with(mut map: MapDef, f: impl FnOnce(&mut MapDef)) -> MapDef {
    f(&mut map);
    map
}
fn moving(dx: f32, dy: f32, period: f32) -> MotionDef {
    MotionDef { offset: vec2(dx, dy), period, phase: 0.0, spin: 0.0 }
}
fn hazard(kind: HazardKind, shape: Shape, pos: Vec2) -> HazardDef {
    let damage_per_second = 40.0;
    HazardDef { kind, shape, pos, rot: 0.0, damage_per_second, knockback: 13.0, motion: None }
}
fn crates(map: &mut MapDef, x: f32, n: usize) {
    for i in 0..n {
        let pos = vec2(x, FLOOR - 0.51 - i as f32 * 1.02);
        map.props.push(PropDef::new(PropKind::Crate, Shape::rect(1.0, 1.0), pos).hp(110.0));
    }
}
fn has_prop(map: &MapDef, kinds: &[PropKind]) -> bool {
    map.props.iter().any(|p| kinds.contains(&p.kind))
}
fn has_hazard(map: &MapDef, kind: HazardKind) -> bool {
    map.hazards.iter().any(|h| h.kind == kind)
}

const STROLL: Act = Act { walk: 6.0, reach: 6.5, hop: 0.0, fire: None };
const HOPPER: Act = Act { walk: 6.0, reach: 6.5, hop: 1.3, fire: None };

pub const ENTRIES: &[Entry] = &[
    Entry {
        name: "Ledges",
        text: "Jump up through them from below. Hold down to drop back through.",
        icon: "jump",
        on: |m| m.statics.iter().any(|s| s.one_way),
        scene: || {
            with(scene(Theme::Meadow), |m| {
                m.statics.push(StaticDef::block(-2.0, 0.9, 5.0, 0.3).one_way());
                m.statics.push(StaticDef::block(2.5, -1.2, 5.0, 0.3).one_way());
            })
        },
        act: Act { walk: 5.0, reach: 5.0, hop: 0.9, fire: None },
    },
    Entry {
        name: "Moving platforms",
        text: "They carry you along. Mind what you get carried into.",
        icon: "right",
        on: |m| m.statics.iter().any(|s| s.motion.is_some()),
        scene: || {
            with(bare(Theme::Dusk), |m| {
                let slab = |x: f32, w: f32| StaticDef::block(x, FLOOR, w, 0.6);
                m.statics = vec![slab(0.0, 4.0).moving(moving(0.0, -3.0, 5.0))];
                m.statics.push(StaticDef::block(-6.0, 0.0, 3.0, 0.5).moving(moving(0.0, 2.0, 7.0)));
                m.statics.push(StaticDef::block(6.0, 1.0, 3.0, 0.5).moving(moving(0.0, -2.0, 6.0)));
                m.spawns = vec![vec2(0.0, FLOOR - 1.5)];
            })
        },
        act: Act { walk: 3.0, reach: 1.2, hop: 0.0, fire: None },
    },
    Entry {
        name: "Crumbling floors",
        text: "Hold for a moment once somebody stands on them or shoots them. They grow back.",
        icon: "hourglass",
        on: |m| m.statics.iter().any(|s| s.crumble.is_some()),
        scene: || {
            with(bare(Theme::Desert), |m| {
                for i in 0..7 {
                    let x = -6.0 + i as f32 * 2.0;
                    m.statics.push(StaticDef::block(x, 1.6, 1.9, 0.5).crumbling(0.6, 2.0));
                }
                m.statics.push(StaticDef::block(0.0, 4.2, 17.0, 0.7));
            })
        },
        act: STROLL,
    },
    Entry {
        name: "Conveyor belts",
        text: "Always on the move. Run against them, or use them to be faster than you are.",
        icon: "speed",
        on: |m| m.statics.iter().any(|s| s.belt != 0.0),
        scene: || {
            with(bare(Theme::Foundry), |m| {
                m.statics.push(StaticDef::block(-4.2, FLOOR + 0.3, 8.0, 0.8).belt(5.0));
                m.statics.push(StaticDef::block(4.2, FLOOR + 0.3, 8.0, 0.8).belt(-5.0));
                crates(m, 5.0, 2);
                m.props.push(barrel(PropKind::Barrel, -6.0));
            })
        },
        act: Act { walk: 0.0, reach: 0.0, hop: 1.6, fire: None },
    },
    Entry {
        name: "Ice",
        text: "Hardly any grip. Start braking before you want to stop.",
        icon: "snow",
        on: |m| m.statics.iter().any(|s| s.surface == Surface::Ice),
        scene: || {
            with(bare(Theme::Glacier), |m| {
                m.statics.push(StaticDef::block(0.0, FLOOR + 1.0, 17.0, 2.0).surface(Surface::Ice));
                m.statics.push(StaticDef::block(7.6, 1.0, 0.8, 5.0).surface(Surface::Ice));
                m.statics.push(StaticDef::block(-7.6, 1.0, 0.8, 5.0).surface(Surface::Ice));
            })
        },
        act: Act { walk: 3.2, reach: 5.0, hop: 0.0, fire: None },
    },
    Entry {
        name: "Rubber",
        text: "Everything comes back from it: blobs, crates and bullets.",
        icon: "bounce",
        on: |m| m.statics.iter().any(|s| s.surface == Surface::Rubber),
        scene: || {
            with(scene(Theme::Neon), |m| {
                m.statics.push(StaticDef::block(0.0, 2.8, 7.0, 0.6).surface(Surface::Rubber));
                m.statics.push(StaticDef::block(7.4, 0.5, 0.8, 6.0).surface(Surface::Rubber));
            })
        },
        act: Act { walk: 4.0, reach: 3.0, hop: 0.8, fire: Some((7.0, 0.0)) },
    },
    Entry {
        name: "Bounce pads",
        text: "Throw whatever touches them, always the same way.",
        icon: "bounce",
        on: |m| !m.bounce_pads.is_empty(),
        scene: || {
            with(scene(Theme::Meadow), |m| {
                let pos = vec2(0.0, FLOOR - 0.14);
                let half = vec2(1.0, 0.14);
                m.bounce_pads.push(BouncePadDef { pos, half, rot: 0.0, launch: vec2(0.0, -17.0) });
            })
        },
        act: Act { walk: 4.5, reach: 4.0, hop: 0.0, fire: None },
    },
    Entry {
        name: "Portals",
        text: "In here, out there, as fast as before. Bullets and crates use them, too.",
        icon: "ghost",
        on: |m| !m.portals.is_empty(),
        scene: || {
            with(scene(Theme::Orbit), |m| {
                m.statics.push(StaticDef::block(7.5, 1.0, 1.0, 4.0));
                m.statics.push(StaticDef::block(-6.5, -1.4, 3.0, 0.4));
                let end = |x, y, facing| PortalEnd { pos: vec2(x, y), facing };
                let ends = [end(6.98, 1.8, PI), end(-6.0, -4.0, FRAC_PI_2)];
                m.portals.push(PortalDef { ends, half: 1.1 });
            })
        },
        act: Act { walk: 9.0, reach: 7.5, hop: 0.0, fire: Some((7.5, 1.8)) },
    },
    Entry {
        name: "Wind",
        text: "Pushes blobs, bullets and anything loose. Some of it comes in gusts.",
        icon: "feather",
        on: |m| m.zones.iter().any(|z| matches!(z.kind, ZoneKind::Wind { .. })),
        scene: || {
            with(scene(Theme::Cloudtop), |m| {
                zone(
                    m,
                    ZoneKind::Wind { push: vec2(0.0, -42.0), gust: 3.0 },
                    (0.0, 0.0),
                    (2.2, 3.0),
                );
                crates(m, 1.0, 1);
            })
        },
        act: Act { walk: 6.0, reach: 4.0, hop: 0.0, fire: None },
    },
    Entry {
        name: "Strange gravity",
        text: "In some places things fall slowly, or up. Then the ceiling is the floor.",
        icon: "moon",
        on: |m| m.zones.iter().any(|z| matches!(z.kind, ZoneKind::Gravity { .. })),
        scene: || {
            with(scene(Theme::Orbit), |m| {
                m.statics.push(StaticDef::block(3.5, -3.6, 8.0, 1.0));
                zone(m, ZoneKind::Gravity { scale: -0.6 }, (3.5, 0.0), (3.5, 3.0));
            })
        },
        act: Act { walk: 6.0, reach: 6.0, hop: 2.1, fire: None },
    },
    Entry {
        name: "Water",
        text: "Slows everything down, bullets too. Jump again and again to swim.",
        icon: "drop",
        on: |m| m.zones.iter().any(|z| z.kind == ZoneKind::Water),
        scene: || {
            with(bare(Theme::Lagoon), |m| {
                m.statics.push(StaticDef::block(0.0, 4.2, 17.0, 0.8));
                m.statics.push(StaticDef::block(-6.6, 2.4, 3.2, 3.6));
                m.statics.push(StaticDef::block(7.4, 2.4, 1.6, 3.6));
                zone(m, ZoneKind::Water, (0.8, 2.4), (5.9, 1.6));
                crates(m, 3.0, 1);
                m.spawns = vec![vec2(-6.4, 0.0)];
            })
        },
        act: Act { walk: 8.0, reach: 6.0, hop: 0.7, fire: None },
    },
    Entry {
        name: "Crates and barrels",
        text: "Push them, hide behind them, stack them, shoot them to pieces.",
        icon: "crate",
        on: |m| {
            use PropKind::*;
            has_prop(m, &[Crate, Barrel, Plank, Boulder])
        },
        scene: || {
            with(scene(Theme::Dusk), |m| {
                crates(m, 1.0, 3);
                crates(m, 2.1, 2);
                m.props.push(barrel(PropKind::Barrel, 4.5));
            })
        },
        act: Act { walk: 5.0, reach: 5.5, hop: 0.0, fire: Some((1.5, 1.4)) },
    },
    Entry {
        name: "Explosive barrels",
        text: "Red ones. Shoot them when somebody else stands next to them.",
        icon: "bomb",
        on: |m| has_prop(m, &[PropKind::ExplosiveBarrel]),
        scene: || {
            with(scene(Theme::Foundry), |m| {
                m.props.push(barrel(PropKind::ExplosiveBarrel, 3.5));
                crates(m, 4.8, 2);
                crates(m, 2.2, 1);
            })
        },
        act: Act { walk: 0.0, reach: 0.0, hop: 0.0, fire: Some((3.5, 2.4)) },
    },
    Entry {
        name: "Spinners, ropes and chains",
        text: "Arms that knock people about, and bridges and swings that hang from something.",
        icon: "orbit",
        on: |m| !m.joints.is_empty(),
        scene: || {
            with(scene(Theme::Neon), |m| {
                let blade = PropDef::new(PropKind::Spinner, Shape::rect(5.0, 0.4), vec2(0.5, 0.6));
                m.props.push(blade.density(1.2));
                let motor = Some(MotorDef { speed: 2.4, max_torque: 900.0 });
                m.joints.push(JointDef {
                    a: BodyRef::World,
                    b: BodyRef::Prop(0),
                    anchor_a: vec2(0.5, 0.6),
                    anchor_b: Vec2::ZERO,
                    kind: JointKind::Hinge { limits: None, motor },
                    collide: false,
                });
                let ball = Shape::Ball { radius: 0.6 };
                m.props.push(PropDef::new(PropKind::Boulder, ball, vec2(6.0, 0.0)).density(1.5));
                m.joints.push(JointDef {
                    a: BodyRef::World,
                    b: BodyRef::Prop(1),
                    anchor_a: vec2(5.0, -4.2),
                    anchor_b: Vec2::ZERO,
                    kind: JointKind::Rope { length: 4.4 },
                    collide: false,
                });
            })
        },
        act: Act { walk: 7.0, reach: 5.0, hop: 1.7, fire: None },
    },
    Entry {
        name: "Cannons",
        text: "Climb in, and out you go. Crates fit, too. Jump to get out early.",
        icon: "rocket",
        on: |m| !m.cannons.is_empty(),
        scene: || {
            with(scene(Theme::Carnival), |m| {
                m.cannons.push(CannonDef {
                    pos: vec2(0.0, FLOOR - 0.9),
                    facing: -FRAC_PI_2,
                    swing: 0.5,
                    period: 2.4,
                    phase: 0.0,
                    power: 19.0,
                });
            })
        },
        act: Act { walk: 5.0, reach: 4.0, hop: 0.0, fire: None },
    },
    Entry {
        name: "Lasers",
        text: "They hurt, and they swallow bullets. Most of them blink: go while they are off.",
        icon: "bolt",
        on: |m| !m.beams.is_empty(),
        scene: || {
            with(scene(Theme::Orbit), |m| {
                for (x, phase) in [(-2.0, 0.0), (2.5, 0.5)] {
                    m.beams.push(BeamDef {
                        from: vec2(x, -4.2),
                        to: vec2(x, FLOOR),
                        on: 1.5,
                        off: 1.5,
                        phase,
                        spin: 0.0,
                        damage: 30.0,
                    });
                }
            })
        },
        act: STROLL,
    },
    Entry {
        name: "Magnets",
        text: "Pull at blobs, bullets and most of all metal. Some turn around and push.",
        icon: "magnet",
        on: |m| !m.magnets.is_empty(),
        scene: || {
            with(scene(Theme::Foundry), |m| {
                m.magnets.push(MagnetDef {
                    pos: vec2(1.0, -1.8),
                    radius: 5.0,
                    pull: 60.0,
                    flip: 3.0,
                    phase: 0.0,
                });
                m.props.push(barrel(PropKind::Barrel, 0.0));
                m.props.push(barrel(PropKind::Barrel, 2.6));
            })
        },
        act: Act { walk: 6.0, reach: 4.0, hop: 1.6, fire: None },
    },
    Entry {
        name: "Buttons and doors",
        text: "Stand on one, put something on it or shoot it, and a door or platform moves.",
        icon: "stomp",
        on: |m| !m.plates.is_empty(),
        scene: || {
            with(scene(Theme::Playroom), |m| {
                m.statics.push(StaticDef::block(2.5, 1.0, 0.7, 4.0));
                m.plates.push(PlateDef {
                    pos: vec2(-1.5, FLOOR - 0.14),
                    half: vec2(0.9, 0.14),
                    rot: 0.0,
                    hold: 1.6,
                    travel: 0.5,
                    doors: vec![DoorDef { piece: 1, offset: vec2(0.0, -3.6) }],
                });
            })
        },
        act: Act { walk: 6.0, reach: 6.0, hop: 0.0, fire: None },
    },
    Entry {
        name: "Breakable blocks",
        text: "Shoot your way through. On some maps they grow back.",
        icon: "wreck",
        on: |m| m.statics.iter().any(|s| s.brick.is_some()),
        scene: || {
            with(scene(Theme::Candy), |m| {
                for i in 0..8 {
                    let (x, y) = (2.0 + (i / 4) as f32, FLOOR - 0.5 - (i % 4) as f32);
                    m.statics.push(StaticDef::block(x, y, 1.0, 1.0).brick(56.0, 3.0));
                }
            })
        },
        act: Act { walk: 0.0, reach: 0.0, hop: 0.0, fire: Some((2.0, 1.6)) },
    },
    Entry {
        name: "Lava",
        text: "Burns, and throws you out again. Being thrown is the good part.",
        icon: "flame",
        on: |m| has_hazard(m, HazardKind::Lava),
        scene: || {
            with(bare(Theme::Foundry), |m| {
                m.statics.push(StaticDef::block(-5.5, FLOOR + 1.0, 5.5, 2.0));
                m.statics.push(StaticDef::block(5.5, FLOOR + 1.0, 5.5, 2.0));
                m.hazards.push(hazard(HazardKind::Lava, Shape::rect(5.5, 1.2), vec2(0.0, 4.2)));
            })
        },
        act: Act { walk: 6.0, reach: 5.5, hop: 1.6, fire: None },
    },
    Entry {
        name: "Spikes",
        text: "Do not sit down.",
        icon: "ringout",
        on: |m| has_hazard(m, HazardKind::Spikes),
        scene: || {
            with(scene(Theme::Desert), |m| {
                m.hazards.push(hazard(HazardKind::Spikes, Shape::rect(3.0, 0.5), vec2(1.0, 2.75)));
            })
        },
        act: Act { walk: 6.0, reach: 5.5, hop: 1.9, fire: None },
    },
    Entry {
        name: "Saws",
        text: "Round and round, and some of them to and fro. They do not stop for anybody.",
        icon: "saw",
        on: |m| has_hazard(m, HazardKind::Saw),
        scene: || {
            with(scene(Theme::Dusk), |m| {
                let mut saw =
                    hazard(HazardKind::Saw, Shape::Ball { radius: 0.9 }, vec2(-1.0, FLOOR));
                saw.motion = Some(MotionDef { spin: 5.0, ..moving(6.0, 0.0, 5.0) });
                m.hazards.push(saw);
            })
        },
        act: Act { walk: 0.0, reach: 0.0, hop: 1.3, fire: None },
    },
    Entry {
        name: "The edge",
        text: "Whoever falls is out. Off the side, there are 3 seconds to get back. Sudden death brings it closer.",
        icon: "ringout",
        on: |_| true,
        scene: || {
            with(bare(Theme::Cloudtop), |m| {
                m.statics.push(StaticDef::block(-2.0, 2.0, 7.0, 1.0));
                m.statics.push(StaticDef::block(4.5, 0.4, 2.5, 0.6));
            })
        },
        act: HOPPER,
    },
];

fn barrel(kind: PropKind, x: f32) -> PropDef {
    PropDef::new(kind, Shape::rect(0.8, 1.05), vec2(x, FLOOR - 0.535)).density(0.9).hp(40.0)
}
fn zone(map: &mut MapDef, kind: ZoneKind, pos: (f32, f32), half: (f32, f32)) {
    map.zones.push(ZoneDef { kind, pos: vec2(pos.0, pos.1), half: vec2(half.0, half.1) });
}

/// What is on a map, in the order of the guide. "The edge" goes without saying.
pub fn found_on(map: &MapDef) -> Vec<&'static Entry> {
    ENTRIES.iter().filter(|e| (e.on)(map) && e.name != "The edge").collect()
}

impl Act {
    /// What the blob does `t` seconds in, from where it is.
    pub fn input(&self, seq: u32, t: f32, at: Vec2) -> InputFrame {
        let mut right = 0.0;
        if self.walk > 0.0 {
            right = if (t / self.walk).fract() < 0.5 { 1.0 } else { -1.0 };
            if at.x * right > self.reach {
                right = 0.0;
            }
        }
        let mut buttons = Buttons::empty();
        buttons.set(Buttons::JUMP, self.hop > 0.0 && (t / self.hop).fract() * self.hop < 0.3);
        let ahead = at + vec2(if right < 0.0 { -5.0 } else { 5.0 }, -0.3);
        let aim = self.fire.map_or(ahead, |(x, y)| vec2(x, y));
        buttons.set(Buttons::FIRE, self.fire.is_some() && t.fract() < 0.5);
        InputFrame::new(seq, right, aim, buttons)
    }
}

pub fn theme_name(theme: Theme) -> &'static str {
    match theme {
        Theme::Dusk => "Dusk",
        Theme::Foundry => "Foundry",
        Theme::Glacier => "Glacier",
        Theme::Meadow => "Meadow",
        Theme::Neon => "Neon",
        Theme::Desert => "Desert",
        Theme::Lagoon => "Lagoon",
        Theme::Orbit => "Orbit",
        Theme::Cloudtop => "Cloudtop",
        Theme::Carnival => "Carnival",
        Theme::Candy => "Candy",
        Theme::Fungus => "Fungus",
        Theme::Playroom => "Playroom",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tumblefire_core::maps;
    use tumblefire_core::sim::Sim;
    use tumblefire_core::stats::Stats;

    #[test]
    fn scenes_show_what_they_are_about() {
        for e in ENTRIES {
            let map = (e.scene)();
            assert!((e.on)(&map), "{}", e.name);
            assert!(e.text.len() < 100, "{}", e.name);
            // The physics can cope with them, and the blob gets somewhere.
            let mut sim = Sim::new(map.clone(), 3);
            sim.add_blob(0, Stats::default());
            sim.spawn_blob(0, map.spawns[0], 0, SpawnKind::DropIn);
            for i in 0..600u32 {
                let at = sim.blob_pos(0).expect("it is there");
                assert!(at.x.is_finite() && at.y.is_finite(), "{}", e.name);
                sim.set_input(0, e.act.input(i + 1, i as f32 / 60.0, at));
                sim.step();
            }
        }
    }

    #[test]
    fn every_entry_is_on_some_map_and_the_other_way_round() {
        let all = maps::all();
        for e in ENTRIES {
            assert!(all.iter().any(e.on), "nowhere: {}", e.name);
        }
        for map in &all {
            assert!(!found_on(map).is_empty(), "{}", map.name);
        }
    }
}
