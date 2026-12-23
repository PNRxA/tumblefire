//! What the arena does to those in it: hazards, bounce pads, collisions between bodies, and
//! sudden death.

use super::level::material;
use super::*;
use rapier2d::parry::query;
use std::sync::Mutex;

/// Hits by props slower than this do not hurt, m/s.
const CRUSH_MIN_SPEED: f32 = 5.0;
/// Damage per m/s above that, for a prop much heavier than the blob.
const CRUSH_DAMAGE: f32 = 6.0;
const CRUSH_MAX_DAMAGE: f32 = 75.0;
/// Impacts slower than this are not worth a sound.
const IMPACT_MIN_SPEED: f32 = 3.5;
const IMPACT_QUIET_TICKS: u32 = 12;
/// Impact speed that sets off an explosive barrel.
const BARREL_IMPACT_SPEED: f32 = 14.0;
/// Contact with lava sets blobs on fire: damage over the burn time.
const LAVA_BURN: f32 = 9.0;
/// Ticks between two hits on something that stays in a hazard.
const LAVA_INTERVAL: u32 = 12;
pub(super) const BLADE_INTERVAL: u32 = 30;
const SQUEEZE_INTERVAL: u32 = 12;
/// Sudden death damage per second right away, and how much it grows per second spent outside.
const SQUEEZE_DPS: f32 = 14.0;
const SQUEEZE_DPS_GROWTH: f32 = 30.0;

pub(super) struct HazardRuntime {
    /// `None` when the shape is degenerate.
    shape: Option<SharedShape>,
}

impl HazardRuntime {
    pub(super) fn new(def: &HazardDef) -> Self {
        Self { shape: collider(&def.shape).map(|c| c.build().shared_shape().clone()) }
    }
}

/// A new contact, reported by rapier.
pub(super) struct Contact {
    a: ColliderHandle,
    b: ColliderHandle,
    /// Points from `a` to `b`.
    normal: Vec2,
    pos: Vec2,
}

#[derive(Default)]
pub(super) struct Contacts(Mutex<Vec<Contact>>);

impl Contacts {
    pub(super) fn take(self) -> Vec<Contact> {
        self.0.into_inner().unwrap_or_default()
    }
}

impl EventHandler for Contacts {
    fn handle_collision_event(
        &self,
        _: &RigidBodySet,
        colliders: &ColliderSet,
        event: CollisionEvent,
        pair: Option<&ContactPair>,
    ) {
        let CollisionEvent::Started(a, b, _) = event else { return };
        let Some(pair) = pair else { return };
        let Some((manifold, point)) = pair.find_deepest_contact() else { return };
        let Some(first) = colliders.get(pair.collider1) else { return };
        let normal = Vec2::from(manifold.data.normal);
        // The pair may list the colliders the other way around.
        let normal = if pair.collider1 == a { normal } else { -normal };
        let pos = (first.position() * point.local_p1).into();
        if let Ok(mut list) = self.0.lock() {
            list.push(Contact { a, b, normal, pos });
        }
    }

    fn handle_contact_force_event(
        &self,
        _: f32,
        _: &RigidBodySet,
        _: &ColliderSet,
        _: &ContactPair,
        _: f32,
    ) {
    }

    fn handle_soft_body_tear_event(&self, _: &SoftBodySet, _: &SoftBodyTearEvent) {}
}

impl Sim {
    pub(super) fn remember_velocities(&mut self) {
        for prop in self.props.values_mut() {
            let body = &self.world.bodies[prop.body];
            prop.vel = (body.linvel().into(), body.angvel());
        }
        for blob in self.blobs.values_mut() {
            if let Some(body) = blob.body {
                blob.vel = self.world.bodies[body].linvel().into();
            }
        }
    }

    /// Velocity a body had at a point just before the physics step.
    fn velocity_before(&self, tag: Tag, body: RigidBodyHandle, at: Vec2) -> Vec2 {
        match tag {
            Tag::Blob(id) => self.blobs.get(&id).map_or(Vec2::ZERO, |b| b.vel),
            Tag::Prop(id) => self.props.get(&id).map_or(Vec2::ZERO, |p| {
                let r = at - Vec2::from(self.world.bodies[body].translation());
                p.vel.0 + Vec2 { x: -r.y, y: r.x } * p.vel.1
            }),
            Tag::Static(_) => self.world.bodies[body].linvel().into(),
        }
    }

    /// Sounds, crush damage and breakage from new contacts. Every contact involves a prop, since
    /// only those report them.
    pub(super) fn resolve_impacts(&mut self, contacts: Vec<Contact>) {
        for c in contacts {
            // Things destroyed earlier in this loop no longer resolve to a tag.
            let (Some(tag_a), Some(tag_b)) = (self.tag_of(c.a), self.tag_of(c.b)) else { continue };
            let body_of = |h: ColliderHandle| self.world.colliders[h].parent();
            let (Some(body_a), Some(body_b)) = (body_of(c.a), body_of(c.b)) else { continue };
            let vel_a = self.velocity_before(tag_a, body_a, c.pos);
            let vel_b = self.velocity_before(tag_b, body_b, c.pos);
            let speed = (vel_a - vel_b).dot(c.normal);
            if speed.is_nan() || speed <= 0.0 {
                continue;
            }

            match (tag_a, tag_b) {
                (Tag::Prop(p), Tag::Blob(b)) => {
                    self.crush(p, b, vel_a.dot(c.normal), speed, c.normal);
                    self.push_credit(b, p, -vel_b.dot(c.normal));
                }
                (Tag::Blob(b), Tag::Prop(p)) => {
                    self.crush(p, b, -vel_b.dot(c.normal), speed, -c.normal);
                    self.push_credit(b, p, vel_a.dot(c.normal));
                }
                // A prop set in motion by somebody sets others in motion in their name.
                (Tag::Prop(a), Tag::Prop(b)) if speed > IMPACT_MIN_SPEED => {
                    let by = |id| self.props.get(&id).and_then(|p: &Prop| p.touched_by);
                    match (by(a), by(b)) {
                        (Some(x), y) if y.is_none_or(|y| y.1 < x.1) => self.touch_prop(b, x),
                        (_, Some(y)) => self.touch_prop(a, y),
                        _ => {}
                    }
                }
                _ => {}
            }
            if let (Tag::Prop(p), Tag::Static(i)) | (Tag::Static(i), Tag::Prop(p)) = (tag_a, tag_b)
            {
                let body = if matches!(tag_a, Tag::Prop(_)) { body_a } else { body_b };
                let momentum = self.world.bodies[body].mass() * speed;
                self.ram_brick(i, momentum, speed, self.prop_culprit(p));
            }
            for tag in [tag_a, tag_b] {
                if let Tag::Prop(id) = tag {
                    self.prop_impact(id, speed, c.pos);
                }
            }
        }
    }

    fn touch_prop(&mut self, id: PropId, by: (PlayerId, Tick)) {
        if let Some(prop) = self.props.get_mut(&id) {
            prop.touched_by = Some(by);
        }
    }
    fn push_credit(&mut self, blob: PlayerId, prop: PropId, speed: f32) {
        if speed > 2.0 {
            self.touch_prop(prop, (blob, self.tick));
        }
    }
    /// Who set the prop in motion, if that was recently.
    pub(super) fn prop_culprit(&self, id: PropId) -> Option<PlayerId> {
        let (by, tick) = self.props.get(&id)?.touched_by?;
        (self.tick.saturating_sub(tick) < KILL_CREDIT_TICKS && self.blobs.contains_key(&by))
            .then_some(by)
    }

    /// Hurts a blob that was hit by a prop. `prop_speed` is the prop's share of the `total`
    /// approach speed: running into a parked crate is free.
    fn crush(&mut self, prop: PropId, blob: PlayerId, prop_speed: f32, total: f32, dir: Vec2) {
        let Some(p) = self.props.get(&prop) else { return };
        let factor = match p.def.kind {
            PropKind::Boulder => 1.0,
            PropKind::Spinner => 0.6,
            _ if p.jointed => return,
            PropKind::ChainLink => 0.3,
            _ => 1.0,
        };
        let speed = prop_speed.min(total) - CRUSH_MIN_SPEED;
        let Some(victim) = self.blobs.get(&blob).and_then(|b| b.body) else { return };
        if speed <= 0.0 {
            return;
        }
        let (mp, mb) = (self.world.bodies[p.body].mass(), self.world.bodies[victim].mass());
        let culprit = self.prop_culprit(prop);
        let bonus = culprit.and_then(|id| self.blobs.get(&id)).map_or(1.0, |b| b.stats.crush);
        let damage = speed * CRUSH_DAMAGE * mp / (mp + mb) * factor * bonus;
        if damage >= 1.0 {
            // Also where that does not hurt.
            if let Some(by) = culprit {
                self.blame(blob, by);
            }
            self.damage_blob(
                blob,
                damage.min(CRUSH_MAX_DAMAGE * bonus.max(1.0)),
                culprit,
                DamageKind::Crush,
                dir,
            );
        }
    }

    fn prop_impact(&mut self, id: PropId, speed: f32, pos: Vec2) {
        let tick = self.tick;
        let Some(prop) = self.props.get_mut(&id) else { return };
        if speed < IMPACT_MIN_SPEED || tick < prop.quiet_until {
            return;
        }
        prop.quiet_until = tick + IMPACT_QUIET_TICKS;
        let (_, _, brittleness, tolerance) = material(prop.def.material);
        let explosive = prop.def.kind == PropKind::ExplosiveBarrel;
        self.events.push(GameEvent::PropImpact { id, pos: pos.into(), speed: speed as u8 });
        let by = self.prop_culprit(id);
        if explosive && speed > BARREL_IMPACT_SPEED {
            self.damage_prop(id, f32::MAX, by);
        } else if speed > tolerance {
            self.damage_prop(id, (speed - tolerance) * brittleness, by);
        }
    }

    pub(super) fn apply_hazards(&mut self, ids: &[PlayerId]) {
        let time = self.map.time_at(self.tick as f64);
        for i in 0..self.hazards.len() {
            let Some(shape) = self.hazards[i].shape.clone() else { continue };
            let def = &self.map.def.hazards[i];
            let (kind, dps, knockback) = (def.kind, def.damage_per_second, def.knockback);
            let (at, rot) =
                def.motion.map_or((def.pos, def.rot), |m| m.pose(def.pos, def.rot, time));
            let pose = Pose::new(at.into(), rot);
            let area = shape.compute_aabb(&pose).loosened(0.05);
            let interval = if kind == HazardKind::Lava { LAVA_INTERVAL } else { BLADE_INTERVAL };
            // Way out of the hazard, if the body touches it.
            let touching = |world: &PhysicsWorld, body: RigidBodyHandle| -> Option<Vec2> {
                let c = &world.colliders[world.bodies[body].colliders()[0]];
                if !c.compute_aabb().intersects(&area) {
                    return None;
                }
                let hit = query::contact(&pose, &*shape, c.position(), c.shape(), 0.02);
                hit.ok().flatten().map(|h| h.normal1.into())
            };

            for &id in ids {
                let blob = &self.blobs[&id];
                let Some(body) = blob.body else { continue };
                if blob.frozen || self.tick < blob.hazard_until {
                    continue;
                }
                let Some(out) = touching(&self.world, body) else { continue };
                let rb = &mut self.world.bodies[body];
                let vel = Vec2::from(rb.linvel());
                let new_vel = match kind {
                    // Straight up, keeping some sideways speed to steer out with.
                    HazardKind::Lava => Vec2 { x: vel.x * 0.8, y: (-knockback).min(vel.y) },
                    // Never throw victims flat along the floor.
                    _ => (out + Vec2 { x: 0.0, y: -0.35 }).normalize_or(out) * knockback,
                };
                rb.set_linvel(new_vel.into(), true);
                let tick = self.tick;
                let blob = self.blobs.get_mut(&id).expect("id from keys");
                blob.hazard_until = tick + interval;
                blob.refresh_air_jumps();
                let culprit = blob.recent_attacker(tick);
                let burn = LAVA_BURN * blob.stats.hazard_taken;
                let (cause, amount) = (kind.into(), dps * interval as f32 * DT);
                self.damage_blob(id, amount, culprit, cause, out);
                if kind == HazardKind::Lava {
                    self.burn(id, burn, culprit);
                }
            }

            let props: Vec<(PropId, RigidBodyHandle, bool)> =
                self.props.iter().map(|(&id, p)| (id, p.body, p.jointed)).collect();
            for (id, body, jointed) in props {
                if jointed {
                    continue;
                }
                let Some(out) = touching(&self.world, body) else { continue };
                let rb = &mut self.world.bodies[body];
                let (vel, mass) = (Vec2::from(rb.linvel()), rb.mass());
                match kind {
                    // Props float on lava while it eats them.
                    HazardKind::Lava => {
                        let depth = rb.translation().y - area.mins.y + 0.3;
                        let lift = GRAVITY * depth.clamp(0.0, 2.0) * 1.6 + vel.y.max(0.0) * 4.0;
                        rb.apply_impulse(Vector::new(-vel.x * mass * DT, -lift * mass * DT), true);
                        if (self.tick + id as u32).is_multiple_of(LAVA_INTERVAL) {
                            let by = self.prop_culprit(id);
                            self.damage_prop(id, dps * LAVA_INTERVAL as f32 * DT, by);
                        }
                    }
                    HazardKind::Saw if vel.dot(out) < knockback * 0.5 => {
                        rb.set_linvel((out * knockback).into(), true);
                        let by = self.prop_culprit(id);
                        self.damage_prop(id, dps * 0.5, by);
                    }
                    _ => {}
                }
            }
        }
    }

    pub(super) fn apply_bounce_pads(&mut self, ids: &[PlayerId]) {
        for pad in 0..self.map.def.bounce_pads.len() {
            let def = self.map.def.bounce_pads[pad];
            let area = Cuboid::new(def.half.into());
            let pose = Pose::new(def.pos.into(), def.rot);
            let power = def.launch.length();
            let up = def.launch.normalize_or(Vec2 { x: 0.0, y: -1.0 });
            let launch = |world: &mut PhysicsWorld, handle: RigidBodyHandle| {
                let c = &world.colliders[world.bodies[handle].colliders()[0]];
                let touches = query::intersection_test(&pose, &area, c.position(), c.shape());
                let body = &mut world.bodies[handle];
                let vel = Vec2::from(body.linvel());
                // Whatever is already on its way must not be launched again.
                if !touches.is_ok_and(|t| t.intersecting) || vel.dot(up) > power * 0.6 {
                    return false;
                }
                body.set_linvel(def.launch.into(), true);
                true
            };
            let pad = pad as u8;
            for id in ids {
                let blob = self.blobs.get_mut(id).expect("id from keys");
                let Some(body) = blob.body.filter(|_| !blob.frozen) else { continue };
                if launch(&mut self.world, body) {
                    blob.launched();
                    self.events.push(GameEvent::BouncePadUsed { pad, id: Some(*id) });
                    self.treat(*id);
                }
            }
            for prop in self.props.values().filter(|p| !p.jointed) {
                if launch(&mut self.world, prop.body) {
                    self.events.push(GameEvent::BouncePadUsed { pad, id: None });
                }
            }
        }
    }

    /// Sudden death: `amount` 0..=1 is how far the arena has closed in. Blobs outside of
    /// [`MapDef::safe_half_size`] take quickly escalating damage; once completely closed,
    /// everybody does, so that a round always ends. 0 turns it off.
    pub fn set_closing(&mut self, amount: f32) {
        self.closing = if amount.is_nan() { 0.0 } else { amount.clamp(0.0, 1.0) };
        if self.closing == 0.0 {
            for blob in self.blobs.values_mut() {
                blob.squeezed = 0;
            }
        }
    }
    /// For [`Snapshot::closing`].
    pub fn closing(&self) -> f32 {
        self.closing
    }

    pub(super) fn squeeze(&mut self, ids: &[PlayerId]) {
        if self.closing == 0.0 {
            return;
        }
        let safe = self.map.def.safe_half_size(self.closing);
        for &id in ids {
            let Some(pos) = self.blobs[&id].body.and(self.blob_pos(id)) else { continue };
            let blob = self.blobs.get_mut(&id).expect("id from keys");
            let outside = pos.x.abs() > safe.x || pos.y.abs() > safe.y;
            if !outside && self.closing < 1.0 {
                blob.squeezed = blob.squeezed.saturating_sub(2);
                continue;
            }
            blob.squeezed += 1;
            if blob.squeezed % SQUEEZE_INTERVAL == 1 {
                let seconds = blob.squeezed as f32 * DT;
                // Everywhere is outside in the end, but the middle is kinder.
                let growth = if outside { SQUEEZE_DPS_GROWTH } else { SQUEEZE_DPS_GROWTH * 0.1 };
                let amount = (SQUEEZE_DPS + growth * seconds) * SQUEEZE_INTERVAL as f32 * DT;
                let culprit = blob.recent_attacker(self.tick);
                self.damage_blob(id, amount, culprit, DamageKind::SuddenDeath, -pos);
            }
        }
    }
}

impl From<HazardKind> for DamageKind {
    fn from(kind: HazardKind) -> Self {
        match kind {
            HazardKind::Lava => DamageKind::Lava,
            HazardKind::Saw => DamageKind::Saw,
            HazardKind::Spikes => DamageKind::Spikes,
        }
    }
}
