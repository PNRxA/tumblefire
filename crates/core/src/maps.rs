//! Built-in maps.

use crate::math::vec2;
use crate::protocol::*;

/// Maps in rotation order.
pub fn all() -> Vec<MapDef> {
    vec![proving_ground()]
}

fn crate_at(x: f32, y: f32) -> PropDef {
    PropDef::new(PropKind::Crate, Shape::rect(1.1, 1.1), vec2(x, y)).density(0.6).hp(80.0)
}

/// Test map: a bit of everything the sim currently supports.
fn proving_ground() -> MapDef {
    let statics = vec![
        // ground, with pits at both sides
        StaticDef::block(0.0, 8.0, 24.0, 2.0),
        // side walls to wall-jump on
        StaticDef::block(-15.5, -0.5, 1.0, 9.0),
        StaticDef::block(15.5, -0.5, 1.0, 9.0),
        // platforms
        StaticDef::block(-8.0, 2.6, 5.0, 0.6),
        StaticDef::block(8.0, 2.6, 5.0, 0.6),
        StaticDef::block(0.0, -4.4, 4.0, 0.5),
        // ramps, rising towards the pits
        StaticDef::new(
            Shape::Poly { points: vec![vec2(-1.5, 1.0), vec2(-1.5, -0.2), vec2(1.5, 1.0)] },
            vec2(-10.5, 6.0),
        ),
        StaticDef::new(
            Shape::Poly { points: vec![vec2(-1.5, 1.0), vec2(1.5, -0.2), vec2(1.5, 1.0)] },
            vec2(10.5, 6.0),
        ),
        // drifting platforms
        StaticDef::block(-11.0, -2.0, 3.0, 0.4).moving(MotionDef {
            offset: vec2(4.0, 0.0),
            period: 8.0,
            phase: 0.0,
            spin: 0.0,
        }),
        StaticDef::block(11.0, -2.0, 3.0, 0.4).moving(MotionDef {
            offset: vec2(-4.0, 0.0),
            period: 8.0,
            phase: 0.0,
            spin: 0.0,
        }),
    ];
    let props = vec![
        // seesaw, see joints
        PropDef::new(PropKind::Plank, Shape::rect(6.0, 0.35), vec2(0.0, 1.5)).density(0.8),
        crate_at(-3.0, 6.4),
        crate_at(3.0, 6.4),
        crate_at(3.1, 5.2),
        crate_at(8.0, 1.7),
    ];
    let joints = vec![JointDef {
        a: BodyRef::World,
        b: BodyRef::Prop(0),
        anchor_a: vec2(0.0, 1.5),
        anchor_b: vec2(0.0, 0.0),
        kind: JointKind::Hinge { limits: Some((-0.5, 0.5)), motor: None },
        collide: false,
    }];
    MapDef {
        name: "Proving Ground".into(),
        theme: Theme::Dusk,
        half_size: vec2(16.0, 9.0),
        kill_margin: 1.5,
        statics,
        props,
        joints,
        bounce_pads: vec![],
        hazards: vec![],
        spawns: vec![
            vec2(-8.0, 1.5),
            vec2(8.0, 0.0),
            vec2(0.0, -5.5),
            vec2(-6.0, 6.0),
            vec2(6.0, 6.0),
            vec2(-9.0, -3.5),
            vec2(9.0, -3.5),
            vec2(0.0, 6.0),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_are_well_formed() {
        for map in all() {
            assert!(!map.spawns.is_empty(), "{}", map.name);
            assert!(map.spawns.iter().all(|&p| !map.is_out(p)), "{}", map.name);
            for j in &map.joints {
                for body in [j.a, j.b] {
                    if let BodyRef::Prop(i) = body {
                        assert!((i as usize) < map.props.len(), "{}", map.name);
                    }
                }
            }
            for s in &map.statics {
                assert!(crate::sim::collider(&s.shape).is_some(), "{}", map.name);
            }
            for p in &map.props {
                assert!(crate::sim::collider(&p.shape).is_some(), "{}", map.name);
            }
        }
    }
}
