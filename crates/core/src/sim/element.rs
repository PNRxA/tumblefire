//! Map elements that bend the rules of movement: zones, portals, conveyor belts and crumbling
//! platforms. All of it runs on clients too (see `predict`), so whatever remembers something is
//! part of the snapshot.

use super::*;
use crate::math;
use rapier2d::parry::query;

/// Upwards push on something fully under water, as a multiple of its weight.
const BLOB_BUOYANCY: f32 = 1.3;
/// Share of speed lost per second when fully under water.
const WATER_DRAG: f32 = 3.0;
/// How quickly planks lie down in the water, rad/s^2.
const RIGHTING: f32 = 60.0;
const BULLET_WATER_DRAG: f32 = 1.8;
/// How much of the wind bullets feel. They are gone before it could do much.
const BULLET_WIND: f32 = 0.7;
/// Acceleration towards a gravity well at its centre, m/s^2; half of that at the edge.
const WELL_PULL: f32 = 55.0;
/// Share of speed left to blobs and bullets in somebody else's molasses.
const MOLASSES_PACE: f32 = 0.5;
const MOLASSES_BULLET_PACE: f32 = 0.35;
/// Things leave portals at least this fast, or they would fall right back in, m/s.
const PORTAL_MIN_SPEED: f32 = 6.0;
/// Gap between something coming out of a portal and the opening.
const PORTAL_GAP: f32 = 0.08;

/// A platform with a [`CrumbleDef`].
pub(super) struct Crumble {
    index: u16,
    body: RigidBodyHandle,
    def: CrumbleDef,
    gone: bool,
    /// Until it gives way or comes back; 0 = nothing is happening.
    ticks: u32,
}

/// What the place something is in does to it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Surroundings {
    /// On top of normal gravity, m/s^2.
    pub accel: Vec2,
    /// Direction things fall in, 1 or -1.
    pub down: f32,
    /// Share that is under water.
    pub water: f32,
    /// Factor on running speed.
    pub pace: f32,
}

/// Where and how fast something comes out of a portal.
pub(super) struct Passage {
    pub portal: u8,
    pub end: u8,
    pub pos: Vec2,
    pub vel: Vec2,
    pub turn: f32,
}

impl Sim {
    pub(super) fn ambience(&self, pos: Vec2, radius: f32) -> Ambience {
        self.map.def.ambience(pos, radius, self.map.time_at(self.tick as f64))
    }

    /// The same for a blob, which may have a card for that.
    pub(super) fn felt(&self, id: PlayerId, pos: Vec2, radius: f32) -> Ambience {
        let mut a = self.ambience(pos, radius);
        if self.blobs.get(&id).is_some_and(|b| b.stats.aloof) {
            (a.push, a.gravity) = (Vec2::ZERO, 1.0);
        }
        a
    }

    pub(super) fn surroundings(&self, id: PlayerId) -> Surroundings {
        let blob = &self.blobs[&id];
        let pos = self.blob_pos(id).unwrap_or_default();
        let stats = &blob.stats;
        let a = self.felt(id, pos, stats.radius);
        let weight = GRAVITY * stats.gravity_scale;
        let lift = BLOB_BUOYANCY / stats.density.sqrt().clamp(0.8, 1.5);
        let mut out = Surroundings {
            accel: a.push * (1.0 - stats.sturdy),
            down: if a.gravity < 0.0 { -1.0 } else { 1.0 },
            water: a.water,
            pace: 1.0 - 0.25 * a.water,
        };
        out.accel.y += weight * (a.gravity - 1.0) - weight * a.gravity * lift * a.water;
        for g in self.gadgets.values().filter(|g| g.owner != id) {
            let d = g.pos - pos;
            match g.kind {
                GadgetKind::Well if stats.aloof => {}
                GadgetKind::Well => out.accel += well_pull(d, g.radius) * (1.0 - stats.sturdy),
                GadgetKind::Molasses if d.length() < g.radius => out.pace *= MOLASSES_PACE,
                _ => {}
            }
        }
        out
    }

    /// Wind, water, wells and odd gravity acting on props. Blobs get theirs while steering.
    pub(super) fn move_props(&mut self) {
        let wells: Vec<(Vec2, f32)> = self
            .gadgets
            .values()
            .filter(|g| g.kind == GadgetKind::Well)
            .map(|g| (g.pos, g.radius))
            .collect();
        if self.map.def.calm() && wells.is_empty() {
            return;
        }
        let time = self.map.time_at(self.tick as f64);
        for prop in self.props.values() {
            let body = &self.world.bodies[prop.body];
            let pos = Vec2::from(body.translation());
            let area = self.world.colliders[body.colliders()[0]].compute_aabb();
            let a = self.map.def.ambience(pos, (area.maxs.y - area.mins.y) / 2.0, time);
            let lift = buoyancy(&prop.def);
            let mut accel = a.push;
            if prop.def.material == Material::Metal {
                accel += self.map.def.magnetism(pos, time);
            }
            accel.y += GRAVITY * (a.gravity - 1.0) - GRAVITY * a.gravity * lift * a.water;
            for &(at, radius) in &wells {
                accel += well_pull(at - pos, radius);
            }
            if accel.length() < 0.1 && a.water == 0.0 {
                continue;
            }
            let body = &mut self.world.bodies[prop.body];
            let slowed = 1.0 - WATER_DRAG * a.water * DT;
            let vel = Vec2::from(body.linvel()) * slowed + accel * DT;
            body.set_linvel(vel.into(), true);
            let mut spin = body.angvel() * slowed;
            if let crate::protocol::Shape::Box { half } = prop.def.shape
                && half.x.max(half.y) > 1.5 * half.x.min(half.y)
            {
                // Long things float lying down.
                let quarter = if half.x > half.y { 0.0 } else { std::f32::consts::FRAC_PI_2 };
                let tilt = body.rotation().angle() + quarter;
                spin -= math::sin(2.0 * tilt) * RIGHTING * a.water.min(0.5) * DT;
            }
            body.set_angvel(spin, true);
        }
    }

    /// Drag under water, per step.
    pub(super) fn water_drag(water: f32) -> f32 {
        1.0 - WATER_DRAG * water * DT
    }

    pub(super) fn steer_by_zones(&self, b: &mut Bullet) -> f32 {
        if self.map.def.calm() {
            return 1.0;
        }
        let a = self.ambience(b.pos, b.radius);
        b.vel += a.push * (BULLET_WIND * DT);
        b.vel = b.vel * (1.0 - BULLET_WATER_DRAG * a.water * DT);
        a.gravity
    }

    /// How much of its way a bullet covers.
    pub(super) fn bullet_pace(&self, b: &Bullet) -> f32 {
        let slowed = self.gadgets.values().any(|g| {
            g.kind == GadgetKind::Molasses && g.owner != b.owner && g.pos.distance(b.pos) < g.radius
        });
        if slowed { MOLASSES_BULLET_PACE } else { 1.0 }
    }

    // ------------------------------------------------------------ portals

    /// When and where something round goes through a portal, if it does within `time`.
    pub(super) fn passage(
        &self,
        pos: Vec2,
        vel: Vec2,
        radius: f32,
        time: f32,
        min_speed: f32,
    ) -> Option<(f32, Passage)> {
        let mut best: Option<(f32, Passage)> = None;
        for (i, portal) in self.map.def.portals.iter().enumerate() {
            if radius > portal.half * 1.1 {
                continue;
            }
            for (e, end) in portal.ends.iter().enumerate() {
                let out = Vec2::from_angle(end.facing);
                let along = Vec2 { x: -out.y, y: out.x };
                let from = pos - end.pos;
                let gap = from.dot(out) - radius - 0.03;
                let speed = -vel.dot(out);
                // Beyond the front, or leaving.
                if from.dot(out) < -0.25 || speed < -0.5 {
                    continue;
                }
                let at = if gap <= 0.0 { 0.0 } else { gap / speed.max(1e-3) };
                let side = (from + vel * at).dot(along);
                if at > time || side.abs() > portal.half || best.as_ref().is_some_and(|b| b.0 <= at)
                {
                    continue;
                }
                let other = &portal.ends[1 - e];
                let ahead = Vec2::from_angle(other.facing);
                let room = (portal.half - radius).max(0.0);
                let shift = portal.turn(e, along * side.clamp(-room, room));
                let mut vel = portal.turn(e, vel);
                vel += ahead * (min_speed - vel.dot(ahead)).max(0.0);
                let passage = Passage {
                    portal: i as u8,
                    end: e as u8,
                    pos: other.pos + ahead * (radius + PORTAL_GAP) + shift,
                    vel,
                    turn: other.facing - end.facing + std::f32::consts::PI,
                };
                best = Some((at, passage));
            }
        }
        best
    }

    /// Sends blobs and props that are about to touch a portal through it. Before the physics
    /// step, or the wall behind it would take their momentum.
    pub(super) fn use_portals(&mut self, ids: &[PlayerId]) {
        if self.map.def.portals.is_empty() {
            return;
        }
        for &id in ids {
            let blob = &self.blobs[&id];
            let Some(handle) = blob.body.filter(|_| !blob.frozen) else { continue };
            let body = &self.world.bodies[handle];
            let (pos, vel) = (body.translation().into(), body.linvel().into());
            let radius = blob.stats.radius;
            let Some((_, p)) = self.passage(pos, vel, radius, DT, PORTAL_MIN_SPEED) else {
                continue;
            };
            let body = &mut self.world.bodies[handle];
            body.set_translation(p.pos.into(), true);
            body.set_linvel(p.vel.into(), true);
            let blob = self.blobs.get_mut(&id).expect("id from keys");
            blob.launched();
            blob.grounded = false;
            blob.wall = None;
            self.events.push(GameEvent::Teleported { id: Some(id), portal: p.portal, end: p.end });
            self.treat(id);
        }
        let mut moved = vec![];
        for (&id, prop) in self.props.iter().filter(|(_, p)| !p.jointed) {
            let body = &self.world.bodies[prop.body];
            if body.is_sleeping() {
                continue;
            }
            let area = self.world.colliders[body.colliders()[0]].compute_aabb();
            let half = (area.maxs - area.mins) * 0.5;
            let vel = Vec2::from(body.linvel());
            // As if it were a ball that reaches as far as it does on its way.
            let radius = if vel.x.abs() > vel.y.abs() { half.x } else { half.y };
            let found = self.passage(body.translation().into(), vel, radius, DT, PORTAL_MIN_SPEED);
            moved.extend(found.map(|(_, p)| (id, prop.body, p)));
        }
        for (_, handle, p) in moved {
            let body = &mut self.world.bodies[handle];
            let rot = body.rotation().angle() + p.turn;
            body.set_position(Pose::new(p.pos.into(), rot), true);
            body.set_linvel(p.vel.into(), true);
            self.events.push(GameEvent::Teleported { id: None, portal: p.portal, end: p.end });
        }
    }

    // ------------------------------------------------------------ crumbling platforms

    pub(super) fn add_crumble(&mut self, index: usize, body: RigidBodyHandle, def: CrumbleDef) {
        self.crumbles.push(Crumble { index: index as u16, body, def, gone: false, ticks: 0 });
    }

    /// Somebody touched or shot a platform.
    pub(super) fn disturb(&mut self, index: u16) {
        let Some(c) = self.crumbles.iter_mut().find(|c| c.index == index) else { return };
        if c.ticks == 0 && !c.gone {
            c.ticks = crate::ticks(c.def.delay).max(1);
            self.events.push(GameEvent::PlatformCrumbling { index });
        }
    }

    pub(super) fn step_crumbles(&mut self) {
        for i in 0..self.crumbles.len() {
            let c = &mut self.crumbles[i];
            let (index, body) = (c.index, c.body);
            if c.ticks > 1 {
                c.ticks -= 1;
            } else if c.gone {
                // Not into somebody's face.
                if !self.occupied(body) {
                    self.crumbles[i].ticks = 0;
                    self.set_solid(i, true);
                    self.events.push(GameEvent::PlatformBack { index });
                }
            } else if c.ticks == 1 {
                c.ticks = crate::ticks(c.def.gone).max(1);
                self.set_solid(i, false);
                self.events.push(GameEvent::PlatformFell { index });
                self.drop_gadgets_on(body);
            }
        }
    }

    pub(super) fn occupied(&self, platform: RigidBodyHandle) -> bool {
        let c = &self.world.colliders[self.world.bodies[platform].colliders()[0]];
        self.blobs.values().filter_map(|b| b.body).any(|body| {
            let b = &self.world.colliders[self.world.bodies[body].colliders()[0]];
            query::intersection_test(c.position(), c.shape(), b.position(), b.shape())
                .is_ok_and(|t| t.intersecting)
        })
    }

    fn set_solid(&mut self, i: usize, solid: bool) {
        let c = &mut self.crumbles[i];
        if c.gone != solid {
            return;
        }
        c.gone = !solid;
        let body = c.body;
        self.enable_platform(body, solid);
    }

    pub(super) fn enable_platform(&mut self, body: RigidBodyHandle, solid: bool) {
        let collider = self.world.bodies[body].colliders()[0];
        self.world.colliders[collider].set_enabled(solid);
        // Whatever slept on it has to notice.
        for prop in self.props.values() {
            self.world.bodies[prop.body].wake_up(true);
        }
    }

    /// For [`Snapshot::crumbles`].
    pub fn crumble_states(&self) -> Vec<CrumbleState> {
        let busy = self.crumbles.iter().filter(|c| c.gone || c.ticks > 0);
        busy.map(|c| CrumbleState { index: c.index, gone: c.gone, ticks: c.ticks as u16 }).collect()
    }

    pub(super) fn rewind_crumbles(&mut self, states: &[CrumbleState]) {
        for i in 0..self.crumbles.len() {
            let index = self.crumbles[i].index;
            let state = states.iter().find(|s| s.index == index);
            self.set_solid(i, !state.is_some_and(|s| s.gone));
            self.crumbles[i].ticks = state.map_or(0, |s| s.ticks as u32);
        }
    }
}

/// The parts of a well's pull on something `to` away from its middle.
fn well_pull(to: Vec2, radius: f32) -> Vec2 {
    let d = to.length();
    if d >= radius {
        return Vec2::ZERO;
    }
    // Calm in the very middle, or things would jitter around it.
    to.normalize_or(Vec2::ZERO) * (WELL_PULL * (1.0 - 0.5 * d / radius) * (d / 0.4).min(1.0))
}

/// Upwards push under water as a multiple of a prop's weight.
fn buoyancy(def: &PropDef) -> f32 {
    match (def.kind, def.material) {
        // Hollow.
        (PropKind::Barrel | PropKind::ExplosiveBarrel, _) => 1.5,
        (_, Material::Wood) => 1.6,
        (_, Material::Rubber) => 2.0,
        (_, Material::Ice) => 1.25,
        (_, Material::Glass) => 0.9,
        (_, Material::Metal) => 0.6,
        (_, Material::Stone) => 0.4,
    }
}
