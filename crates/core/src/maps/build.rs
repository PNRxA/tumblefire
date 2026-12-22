//! Helpers for writing maps down compactly. Most maps are symmetric, hence the `pair` methods.

use crate::math::vec2;
use crate::protocol::*;
use crate::{Vec2, protocol::Shape};

#[derive(Default)]
pub(super) struct Builder {
    map: MapDef,
}

/// Axis-aligned box from its centre x, its *top*, and its size.
pub(super) fn slab(x: f32, top: f32, w: f32, h: f32) -> StaticDef {
    StaticDef::block(x, top + h / 2.0, w, h)
}
/// Thin platform that can be jumped through.
pub(super) fn ledge(x: f32, top: f32, w: f32) -> StaticDef {
    slab(x, top, w, 0.3).one_way()
}
pub(super) fn motion(dx: f32, dy: f32, period: f32, phase: f32) -> MotionDef {
    MotionDef { offset: vec2(dx, dy), period, phase, spin: 0.0 }
}

/// Square crate standing on `floor`.
pub(super) fn crate_on(x: f32, floor: f32, size: f32) -> PropDef {
    PropDef::new(PropKind::Crate, Shape::rect(size, size), vec2(x, floor - size / 2.0 - 0.01))
        .density(0.7)
        .hp(110.0 * size)
}
/// Upright barrel standing on `floor`.
pub(super) fn barrel_on(x: f32, floor: f32, kind: PropKind) -> PropDef {
    PropDef::new(kind, Shape::rect(0.8, 1.05), vec2(x, floor - 0.535)).density(0.9).hp(match kind {
        PropKind::ExplosiveBarrel => 40.0,
        _ => 140.0,
    })
}
pub(super) fn boulder(x: f32, y: f32, radius: f32) -> PropDef {
    PropDef::new(PropKind::Boulder, Shape::Ball { radius }, vec2(x, y)).density(2.2)
}
pub(super) fn plank(x: f32, y: f32, w: f32, h: f32) -> PropDef {
    PropDef::new(PropKind::Plank, Shape::rect(w, h), vec2(x, y)).density(0.8)
}

fn flip(p: Vec2) -> Vec2 {
    vec2(-p.x, p.y)
}
fn flip_shape(shape: &Shape) -> Shape {
    match shape {
        Shape::Poly { points } => {
            Shape::Poly { points: points.iter().rev().map(|&p| flip(p)).collect() }
        }
        other => other.clone(),
    }
}
fn flip_motion(m: MotionDef) -> MotionDef {
    MotionDef { offset: flip(m.offset), spin: -m.spin, ..m }
}

impl Builder {
    pub fn new(name: &str, theme: Theme) -> Self {
        Self {
            map: MapDef {
                name: name.into(),
                theme,
                half_size: vec2(16.0, 9.0),
                kill_margin: 1.5,
                ..Default::default()
            },
        }
    }
    /// Half the size of the arena, instead of 16 x 9.
    pub fn map_size(&mut self, half_x: f32, half_y: f32) {
        self.map.half_size = vec2(half_x, half_y);
    }
    pub fn finish(self) -> MapDef {
        self.map
    }

    /// Returns its index.
    pub fn fixed(&mut self, s: StaticDef) -> u16 {
        self.map.statics.push(s);
        self.map.statics.len() as u16 - 1
    }
    /// The definition and its mirror image.
    pub fn fixed_pair(&mut self, s: StaticDef) {
        let twin = StaticDef {
            shape: flip_shape(&s.shape),
            pos: flip(s.pos),
            rot: -s.rot,
            motion: s.motion.map(flip_motion),
            belt: -s.belt,
            ..s.clone()
        };
        self.map.statics.extend([s, twin]);
    }

    pub fn prop(&mut self, p: PropDef) -> u16 {
        self.map.props.push(p);
        self.map.props.len() as u16 - 1
    }
    pub fn prop_pair(&mut self, p: PropDef) -> [u16; 2] {
        let twin =
            PropDef { shape: flip_shape(&p.shape), pos: flip(p.pos), rot: -p.rot, ..p.clone() };
        [self.prop(p), self.prop(twin)]
    }

    pub fn hazard(&mut self, h: HazardDef) {
        self.map.hazards.push(h);
    }
    pub fn hazard_pair(&mut self, h: HazardDef) {
        let twin = HazardDef {
            shape: flip_shape(&h.shape),
            pos: flip(h.pos),
            rot: -h.rot,
            motion: h.motion.map(flip_motion),
            ..h.clone()
        };
        self.map.hazards.extend([h, twin]);
    }
    /// Pool with its surface at `top`, reaching down out of the arena.
    pub fn lava(&mut self, x: f32, top: f32, w: f32) {
        let h = 10.0 - top;
        self.hazard(HazardDef {
            kind: HazardKind::Lava,
            shape: Shape::rect(w, h),
            pos: vec2(x, top + h / 2.0),
            rot: 0.0,
            damage_per_second: 70.0,
            knockback: 18.0,
            motion: None,
        });
    }

    pub fn pad(&mut self, x: f32, floor: f32, w: f32, rot: f32, launch: Vec2) {
        let half = vec2(w / 2.0, 0.14);
        let pos = vec2(x, floor - half.y);
        self.map.bounce_pads.push(BouncePadDef { pos, half, rot, launch });
    }
    pub fn pad_pair(&mut self, x: f32, floor: f32, w: f32, rot: f32, launch: Vec2) {
        self.pad(x, floor, w, rot, launch);
        self.pad(-x, floor, w, -rot, flip(launch));
    }

    /// From the left, top, right and bottom edges.
    pub fn zone(&mut self, kind: ZoneKind, x: (f32, f32), y: (f32, f32)) {
        let pos = vec2((x.0 + x.1) / 2.0, (y.0 + y.1) / 2.0);
        let half = vec2((x.1 - x.0) / 2.0, (y.1 - y.0) / 2.0);
        self.map.zones.push(ZoneDef { kind, pos, half });
    }
    pub fn zone_pair(&mut self, kind: ZoneKind, x: (f32, f32), y: (f32, f32)) {
        self.zone(kind, x, y);
        let twin = match kind {
            ZoneKind::Wind { push, gust } => ZoneKind::Wind { push: flip(push), gust },
            other => other,
        };
        self.zone(twin, (-x.1, -x.0), y);
    }
    pub fn portal(&mut self, half: f32, a: (f32, f32, f32), b: (f32, f32, f32)) {
        let end = |(x, y, facing)| PortalEnd { pos: vec2(x, y), facing };
        self.map.portals.push(PortalDef { ends: [end(a), end(b)], half });
    }

    pub fn cannon(&mut self, x: f32, y: f32, facing: f32, swing: f32, power: f32, period: f32) {
        let pos = vec2(x, y);
        self.map.cannons.push(CannonDef { pos, facing, swing, period, phase: 0.0, power });
    }
    pub fn cannon_pair(
        &mut self,
        x: f32,
        y: f32,
        facing: f32,
        swing: f32,
        power: f32,
        period: f32,
    ) {
        self.cannon(x, y, facing, swing, power, period);
        self.cannon(-x, y, std::f32::consts::PI - facing, swing, power, period);
    }
    /// Seconds `on` and `off`, starting `phase` into the cycle.
    pub fn beam(&mut self, from: (f32, f32), to: (f32, f32), on: f32, off: f32, phase: f32) {
        let (from, to) = (vec2(from.0, from.1), vec2(to.0, to.1));
        self.map.beams.push(BeamDef { from, to, on, off, phase, spin: 0.0, damage: 30.0 });
    }
    pub fn magnet(&mut self, x: f32, y: f32, radius: f32, pull: f32, flip: f32, phase: f32) {
        self.map.magnets.push(MagnetDef { pos: vec2(x, y), radius, pull, flip, phase });
    }
    /// Lies on a floor. `doors` are statics by index, and where they go.
    pub fn plate(&mut self, x: f32, floor: f32, hold: f32, travel: f32, doors: &[(u16, f32, f32)]) {
        let half = vec2(0.75, 0.12);
        let pos = vec2(x, floor - half.y);
        let door = |&(piece, x, y): &(u16, f32, f32)| DoorDef { piece, offset: vec2(x, y) };
        let doors = doors.iter().map(door).collect();
        self.map.plates.push(PlateDef { pos, half, rot: 0.0, hold, travel, doors });
    }

    pub fn joint(&mut self, a: BodyRef, anchor_a: Vec2, b: u16, anchor_b: Vec2, kind: JointKind) {
        let b = BodyRef::Prop(b);
        self.map.joints.push(JointDef { a, b, anchor_a, anchor_b, kind, collide: false });
    }
    /// Pins a point of a prop, given in its local space, to where it is in the world.
    pub fn pin(
        &mut self,
        prop: u16,
        local: Vec2,
        limits: Option<(f32, f32)>,
        motor: Option<MotorDef>,
    ) {
        let p = &self.map.props[prop as usize];
        let at = p.pos + local.rotated(p.rot);
        self.joint(BodyRef::World, at, prop, local, JointKind::Hinge { limits, motor });
    }
    /// Hangs a point of a prop from a point in the world, taut.
    pub fn hang(&mut self, prop: u16, local: Vec2, from: Vec2) {
        let p = &self.map.props[prop as usize];
        let length = from.distance(p.pos + local.rotated(p.rot));
        self.joint(BodyRef::World, from, prop, local, JointKind::Rope { length });
    }
    /// Cross of two arms, driven by a motor.
    pub fn windmill(&mut self, x: f32, y: f32, arm: f32, thickness: f32, speed: f32) {
        let blade = |rot: f32| {
            PropDef::new(PropKind::Spinner, Shape::rect(arm * 2.0, thickness), vec2(x, y))
                .density(1.2)
                .material(Material::Wood)
                .rotated(rot)
        };
        let a = self.prop(blade(0.3));
        let b = self.prop(blade(0.3 + std::f32::consts::FRAC_PI_2));
        let motor = MotorDef { speed, max_torque: 900.0 };
        self.pin(a, Vec2::ZERO, None, Some(motor));
        self.joint(BodyRef::Prop(a), Vec2::ZERO, b, Vec2::ZERO, JointKind::Weld);
    }

    /// Hanging bridge of `n` planks between two points in the world.
    pub fn bridge(&mut self, from: Vec2, to: Vec2, n: u16, sag: f32, hp: Option<f32>) {
        let point = |i: u16| {
            let t = i as f32 / n as f32;
            from.lerp(to, t) + vec2(0.0, sag * 4.0 * t * (1.0 - t))
        };
        let hinge = JointKind::Hinge { limits: None, motor: None };
        let mut previous = (BodyRef::World, from);
        for i in 0..n {
            let (a, b) = (point(i), point(i + 1));
            let half = a.distance(b) / 2.0;
            let shape = Shape::rect(half * 2.0 - 0.08, 0.26);
            let mut def = PropDef::new(PropKind::Plank, shape, a.lerp(b, 0.5))
                .density(1.6)
                .rotated((b - a).angle());
            def.hp = hp;
            let id = self.prop(def);
            self.joint(previous.0, previous.1, id, vec2(-half, 0.0), hinge);
            previous = (BodyRef::Prop(id), vec2(half, 0.0));
        }
        let BodyRef::Prop(last) = previous.0 else { return };
        self.joint(BodyRef::World, to, last, previous.1, hinge);
    }

    pub fn spawns(&mut self, points: &[(f32, f32)]) {
        self.map.spawns.extend(points.iter().map(|p| vec2(p.0, p.1)));
    }
    /// Each point and its mirror image.
    pub fn spawn_pairs(&mut self, points: &[(f32, f32)]) {
        for &(x, y) in points {
            self.spawns(&[(x, y), (-x, y)]);
        }
    }
}
