//! Whether the numbers in a map are numbers. Servers check maps thoroughly before they play them
//! (see [`crate::maps::validate`]), but clients should not have to trust servers with that: one
//! NaN is enough to end the game. Rather than repeating the rules of today's servers, this only
//! turns down what no server would ever send.
//!
//! Everything is taken apart field by field, so that nothing new can be forgotten.

use super::*;

/// Far more than anything in a map needs, and little enough to calculate with.
const HUGE: f32 = 1e6;

fn num(v: f32) -> bool {
    v.abs() <= HUGE
}
fn size(v: f32) -> bool {
    (0.0..=HUGE).contains(&v)
}
fn vec(v: Vec2) -> bool {
    num(v.x) && num(v.y)
}
fn half(v: Vec2) -> bool {
    size(v.x) && size(v.y)
}
fn all(numbers: &[f32]) -> bool {
    numbers.iter().all(|&v| num(v))
}

impl Shape {
    fn is_sane(&self) -> bool {
        match self {
            Self::Ball { radius } => size(*radius),
            Self::Box { half: h } => half(*h),
            Self::Poly { points } => points.iter().all(|&p| vec(p)),
        }
    }
}

impl MotionDef {
    fn is_sane(&self) -> bool {
        let Self { offset, period, phase, spin } = *self;
        vec(offset) && all(&[period, phase, spin])
    }
}

impl StaticDef {
    fn is_sane(&self) -> bool {
        let Self { shape, pos, rot, surface: _, one_way: _, motion, belt, crumble, brick } = self;
        shape.is_sane()
            && vec(*pos)
            && all(&[*rot, *belt])
            && motion.is_none_or(|m| m.is_sane())
            && crumble.is_none_or(|CrumbleDef { delay, gone }| all(&[delay, gone]))
            && brick.is_none_or(|BrickDef { hp, back }| all(&[hp, back]))
    }
}

impl PropDef {
    /// Whether one can calculate with it.
    pub fn is_sane(&self) -> bool {
        let Self { kind: _, shape, pos, rot, density, hp, material: _ } = self;
        shape.is_sane() && vec(*pos) && num(*rot) && size(*density) && hp.is_none_or(num)
    }
}

impl JointDef {
    fn is_sane(&self) -> bool {
        let Self { a: _, b: _, anchor_a, anchor_b, kind, collide: _ } = *self;
        let kind = match kind {
            JointKind::Hinge { limits, motor } => {
                limits.is_none_or(|(lo, hi)| all(&[lo, hi]))
                    && motor.is_none_or(|MotorDef { speed, max_torque }| all(&[speed, max_torque]))
            }
            JointKind::Rope { length } => size(length),
            JointKind::Weld => true,
        };
        kind && vec(anchor_a) && vec(anchor_b)
    }
}

impl HazardDef {
    fn is_sane(&self) -> bool {
        let Self { kind: _, shape, pos, rot, damage_per_second, knockback, motion } = self;
        shape.is_sane()
            && vec(*pos)
            && all(&[*rot, *damage_per_second, *knockback])
            && motion.is_none_or(|m| m.is_sane())
    }
}

impl MapDef {
    /// Whether one can calculate with it. That does not make it a good map.
    pub fn is_sane(&self) -> bool {
        let Self {
            name: _,
            theme: _,
            half_size,
            kill_margin,
            statics,
            props,
            joints,
            bounce_pads,
            hazards,
            spawns,
            zones,
            portals,
            cannons,
            beams,
            magnets,
            plates,
        } = self;
        let pad = |&BouncePadDef { pos, half: h, rot, launch }: &BouncePadDef| {
            vec(pos) && half(h) && num(rot) && vec(launch)
        };
        let zone = |&ZoneDef { kind, pos, half: h }: &ZoneDef| {
            let kind = match kind {
                ZoneKind::Wind { push, gust } => vec(push) && num(gust),
                ZoneKind::Gravity { scale } => num(scale),
                ZoneKind::Water => true,
            };
            kind && vec(pos) && half(h)
        };
        let portal = |&PortalDef { ends, half }: &PortalDef| {
            size(half) && ends.iter().all(|&PortalEnd { pos, facing }| vec(pos) && num(facing))
        };
        let cannon = |&CannonDef { pos, facing, swing, period, phase, power }: &CannonDef| {
            vec(pos) && all(&[facing, swing, period, phase, power])
        };
        let beam = |&BeamDef { from, to, on, off, phase, spin, damage }: &BeamDef| {
            vec(from) && vec(to) && all(&[on, off, phase, spin, damage])
        };
        let magnet = |&MagnetDef { pos, radius, pull, flip, phase }: &MagnetDef| {
            vec(pos) && size(radius) && all(&[pull, flip, phase])
        };
        let plate = |PlateDef { pos, half: h, rot, hold, travel, doors }: &PlateDef| {
            let door = |&DoorDef { piece: _, offset }: &DoorDef| vec(offset);
            vec(*pos) && half(*h) && all(&[*rot, *hold, *travel]) && doors.iter().all(door)
        };
        half(*half_size)
            && num(*kill_margin)
            && statics.iter().all(StaticDef::is_sane)
            && props.iter().all(PropDef::is_sane)
            && joints.iter().all(JointDef::is_sane)
            && bounce_pads.iter().all(pad)
            && hazards.iter().all(HazardDef::is_sane)
            && spawns.iter().all(|&p| vec(p))
            && zones.iter().all(zone)
            && portals.iter().all(portal)
            && cannons.iter().all(cannon)
            && beams.iter().all(beam)
            && magnets.iter().all(magnet)
            && plates.iter().all(plate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maps;

    #[test]
    fn real_maps_are_sane() {
        for map in maps::all() {
            assert!(map.is_sane(), "{}", map.name);
        }
        assert!(MapDef::default().is_sane());
    }

    /// Replaces every four bytes of the encoded maps that are a number by what is not. Anything
    /// that can still be read as a map must be turned down.
    #[test]
    fn no_field_is_overlooked() {
        let nan = f32::NAN.to_le_bytes();
        let mut found = 0;
        for map in maps::all() {
            let bytes = encode(&map);
            for at in 0..bytes.len() - 3 {
                let mut bad = bytes.clone();
                bad[at..at + 4].copy_from_slice(&nan);
                let Ok(read) = decode::<MapDef>(&bad) else { continue };
                // The only way for something not to be equal to itself.
                let copy = read.clone();
                if read != copy {
                    assert!(!read.is_sane(), "{} at {at}: {read:?}", map.name);
                    found += 1;
                }
            }
        }
        assert!(found > 1000, "{found}");
    }

    #[test]
    fn neither_infinite_nor_absurd() {
        let beam = BeamDef {
            from: Vec2::ZERO,
            to: Vec2::ZERO,
            on: 1.0,
            off: 0.0,
            phase: 0.0,
            spin: 0.0,
            damage: 1.0,
        };
        for (x, sane) in [(5.0, true), (-1e9, false), (f32::INFINITY, false), (f32::NAN, false)] {
            let beam = BeamDef { to: Vec2 { x, y: 0.0 }, ..beam };
            let map = MapDef { beams: vec![beam], ..Default::default() };
            assert_eq!(map.is_sane(), sane, "{x}");
        }
    }
}
