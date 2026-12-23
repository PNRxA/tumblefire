//! Client-side prediction: simulating one's own blob ahead of what the server has reported.
//!
//! A client keeps a [`Sim::for_prediction`] next to its picture of the arena. On every snapshot it
//! goes back to that tick with [`Sim::rewind`] and repeats the inputs the server had not seen by
//! then. Such a sim moves things but does not decide anything: there are no bullets, damage,
//! deaths, explosions or new props in it.
//!
//! Snapshots are rounded, and say nothing about how props move. Starting from them every time
//! would make a blob at rest tremble, so whatever the client has predicted within the rounding
//! error is kept in full precision.

use super::*;

/// The rounding of [`QVec`], [`QVel`] and [`QAngle`], diagonally, with a little to spare.
const POS_SLACK: f32 = 0.005;
const VEL_SLACK: f32 = 0.05;
const ROT_SLACK: f32 = 0.0025;
const SPIN_SLACK: f32 = 0.05;
/// How far off a prop may be for its predicted velocity to be better than one derived from
/// positions, which is off by up to 0.2 m/s.
const PROP_POS_SLACK: f32 = 0.012;
const PROP_ROT_SLACK: f32 = 0.012;
/// Things closer to a moving platform than this are fully carried along by it, and not at all
/// beyond the second number, m.
const CARRY: (f32, f32) = (0.15, 0.9);

/// Everything about one blob, and where the props were, after some tick.
#[derive(Clone)]
pub struct Moment {
    pub tick: Tick,
    blob: Blob,
    pose: Pose,
    vels: RigidBodyVelocity<f32>,
    props: Vec<(PropId, Pose, RigidBodyVelocity<f32>)>,
    /// When each of the others may run into somebody again.
    rams: Vec<(PlayerId, Tick)>,
}

impl Moment {
    pub fn pos(&self) -> Vec2 {
        self.pose.translation.into()
    }
    pub fn rot(&self) -> f32 {
        self.pose.rotation.angle()
    }
    pub fn vel(&self) -> Vec2 {
        self.vels.linvel.into()
    }
    /// Position and rotation of each prop.
    pub fn props(&self) -> impl Iterator<Item = (PropId, Vec2, f32)> {
        self.props.iter().map(|p| (p.0, p.1.translation.into(), p.1.rotation.angle()))
    }
}

/// `mine` if it could be what was rounded to `wire`.
fn settle(mine: Option<f32>, wire: f32, slack: f32) -> f32 {
    mine.filter(|m| (m - wire).abs() <= slack).unwrap_or(wire)
}
fn settle_vec(mine: Option<Vec2>, wire: Vec2, slack: f32) -> Vec2 {
    mine.filter(|m| m.distance(wire) <= slack).unwrap_or(wire)
}
/// Signed difference of two angles.
fn turn(from: f32, to: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (to - from + PI).rem_euclid(TAU) - PI
}
fn vels(linvel: Vec2, angvel: f32) -> RigidBodyVelocity<f32> {
    RigidBodyVelocity { linvel: linvel.into(), angvel }
}

impl Sim {
    /// A sim that only moves things. Fill it with [`Sim::add_blob`], then [`Sim::rewind`].
    pub fn for_prediction(map: MapInstance) -> Self {
        let mut sim = Self::new(map.def, 0);
        sim.tick = map.started;
        sim.map.started = map.started;
        sim.predicting = true;
        sim
    }

    /// Lets a predicting sim know about a prop that is not part of the map.
    pub fn add_prop(&mut self, id: PropId, def: PropDef) {
        self.remove_prop(id);
        self.insert_prop(id, def);
    }

    /// For [`Snapshot::own`].
    pub fn own_state(&self, id: PlayerId) -> Option<OwnState> {
        let blob = self.blobs.get(&id)?;
        let body = &self.world.bodies[blob.body?];
        let short = |ticks: u32| ticks.min(255) as u8;
        let mut flags = OwnFlags::empty();
        flags.set(OwnFlags::SLAMMING, blob.slamming);
        flags.set(OwnFlags::WALL_LEFT, blob.wall.is_some_and(|away| away > 0.0));
        Some(OwnState {
            spin: (body.angvel() * 64.0).round() as i16,
            fire_cooldown: (blob.fire_cooldown / DT * 64.0).round() as i16,
            flags,
            stagger: short(blob.stagger),
            airborne: short(blob.airborne),
            air_jumps: blob.air_jumps,
            jump_buffer: short(blob.jump_buffer),
            jump_lockout: short(blob.jump_lockout),
            drop: short(blob.drop_ticks),
            burst_left: blob.burst_left,
            burst_wait: short(blob.burst_wait),
            hazard: short(blob.hazard_until.saturating_sub(self.tick)),
            stun: short(blob.effects.stun_ticks),
            frenzy: short(blob.effects.frenzy_ticks),
            slow_ticks: short(blob.effects.slow_ticks),
            slow: blob.effects.slow.into(),
            spare_pulse: blob.spare_pulse.min(u16::MAX as u32) as u16,
        })
    }

    /// The present, to go back to. `None` if that blob is dead.
    pub fn moment(&self, id: PlayerId) -> Option<Moment> {
        let blob = self.blobs.get(&id)?;
        let body = &self.world.bodies[blob.body?];
        let props = self.props.iter().map(|(&id, p)| {
            let body = &self.world.bodies[p.body];
            (id, *body.position(), *body.vels())
        });
        Some(Moment {
            tick: self.tick,
            blob: blob.clone(),
            pose: *body.position(),
            vels: *body.vels(),
            props: props.collect(),
            rams: self.blobs.iter().map(|(&id, b)| (id, b.ram_from)).collect(),
        })
    }

    /// Distance from a point to the surface of a prop.
    pub fn prop_gap(&self, id: PropId, at: Vec2) -> Option<f32> {
        let body = &self.world.bodies[self.props.get(&id)?.body];
        let c = &self.world.colliders[body.colliders()[0]];
        Some(c.shape().distance_to_point(c.position(), at.into(), true))
    }

    /// The share of a straight way that a bullet can go without hitting anything but blobs.
    pub fn clear_path(&self, from: Vec2, way: Vec2, radius: f32) -> f32 {
        let blobs: Vec<Tag> = self.blobs.keys().map(|&id| Tag::Blob(id)).collect();
        let hit = self.sweep(from, way, 1.0, radius, &blobs, false);
        let clear = hit.map_or(1.0, |hit| hit.1.clamp(0.0, 1.0));
        self.passage(from, way, radius, clear, 0.0).map_or(clear, |p| p.0)
    }

    /// Where something that is at `at` at time `from` (on the map's clock) is at time `to`, if it
    /// sticks to whatever moving platform it touches. Fades out with the distance to that.
    pub fn carried(&self, at: Vec2, radius: f32, from: f32, to: f32) -> Vec2 {
        let mut out = at;
        for &(i, handle) in &self.movers {
            let s = &self.map.def.statics[i];
            let Some(motion) = s.motion else { continue };
            let pose = |t: f32| {
                let (pos, rot) = motion.pose(s.pos, s.rot, t);
                Pose::new(pos.into(), rot)
            };
            let shape = self.world.colliders[self.world.bodies[handle].colliders()[0]].shape();
            let local = pose(from).inverse_transform_point(at.into());
            let gap = shape.distance_to_local_point(local, true) - radius;
            let grip = 1.0 - ((gap - CARRY.0) / (CARRY.1 - CARRY.0)).clamp(0.0, 1.0);
            if grip > 0.0 {
                out += (Vec2::from(pose(to) * local) - at) * grip;
            }
        }
        out
    }

    /// Moves everything to where the snapshot has it. Returns whether `me` is alive there; if
    /// not, nothing happens.
    ///
    /// * `input` is the frame that [`Snapshot::ack_seq`] stands for.
    /// * `past` is what was predicted for the same tick, if anything.
    /// * `before` is an earlier snapshot, to see how props move.
    pub fn rewind(
        &mut self,
        snapshot: &Snapshot,
        me: PlayerId,
        input: InputFrame,
        past: Option<&Moment>,
        before: Option<&Snapshot>,
    ) -> bool {
        let state = snapshot.players.iter().find(|p| p.id == me && p.alive());
        let (Some(state), Some(own)) = (state, snapshot.own) else { return false };
        let past = past.filter(|m| m.tick == snapshot.tick);
        self.tick = snapshot.tick;
        self.rewind_statics();
        self.rewind_crumbles(&snapshot.crumbles);
        self.rewind_plates(&snapshot.plates);
        self.rewind_bricks(&snapshot.bricks);
        self.rewind_gadgets(&snapshot.gadgets);
        self.rewind_props(snapshot, past, before);
        for p in snapshot.players.iter().filter(|p| p.id != me) {
            self.rewind_other(p);
            let ram = past.and_then(|m| m.rams.iter().find(|r| r.0 == p.id));
            self.blobs.get_mut(&p.id).expect("just added").ram_from = ram.map_or(0, |r| r.1);
        }
        let known = |id: &PlayerId| snapshot.players.iter().any(|p| p.id == *id);
        let gone: Vec<PlayerId> = self.blobs.keys().copied().filter(|id| !known(id)).collect();
        gone.into_iter().for_each(|id| self.remove_blob(id));

        let body = self.embody(me);
        let radius = self.blobs[&me].stats.radius;
        let gravity = self.felt(me, state.pos.get(), radius).gravity;
        let down = if gravity < 0.0 { -1.0 } else { 1.0 };
        let body = &mut self.world.bodies[body];
        let mine = past.map(|p| &p.blob);
        let pos = settle_vec(past.map(|p| p.pos()), state.pos.get(), POS_SLACK);
        let vel = settle_vec(past.map(|p| p.vel()), state.vel.get(), VEL_SLACK);
        let rot = past
            .map(|p| p.rot())
            .filter(|&r| turn(r, state.rot.get()).abs() <= ROT_SLACK)
            .unwrap_or(state.rot.get());
        let spin = settle(past.map(|p| p.vels.angvel), own.spin as f32 / 64.0, SPIN_SLACK);
        body.set_position(Pose::new(pos.into(), rot), true);
        body.set_vels(vels(vel, spin), true);

        let blob = self.blobs.get_mut(&me).expect("embodied");
        blob.input = input;
        blob.pressed = Buttons::empty();
        blob.last_pos = pos;
        blob.hp = state.hp as f32;
        blob.frozen = state.flags.contains(PlayerFlags::FROZEN);
        blob.ammo = state.ammo;
        let share = |q: QFrac, whole: f32, mine: Option<f32>| {
            settle(mine, q.get() * whole, whole * 1.5 / 255.0)
        };
        let whole = blob.stats.reload_time;
        blob.reload = share(state.reload, whole, mine.map(|b| b.reload));
        let whole = blob.stats.pulse_cooldown;
        blob.pulse_cooldown = share(state.pulse_cooldown, whole, mine.map(|b| b.pulse_cooldown));
        // "Almost" and "done" are not the same.
        for (value, wire) in
            [(&mut blob.reload, state.reload), (&mut blob.pulse_cooldown, state.pulse_cooldown)]
        {
            if wire.is_zero() {
                *value = 0.0;
            }
        }
        let cooldown = own.fire_cooldown as f32 / 64.0 * DT;
        blob.fire_cooldown = settle(mine.map(|b| b.fire_cooldown), cooldown, DT / 64.0);
        blob.burst_left = own.burst_left;
        blob.burst_wait = own.burst_wait as u32;

        blob.grounded = state.flags.contains(PlayerFlags::GROUNDED);
        blob.ground_vel =
            mine.filter(|b| b.grounded && blob.grounded).map_or(Vec2::ZERO, |b| b.ground_vel);
        let away = if own.flags.contains(OwnFlags::WALL_LEFT) { 1.0 } else { -1.0 };
        blob.wall = state.flags.contains(PlayerFlags::ON_WALL).then_some(away);
        blob.slamming = own.flags.contains(OwnFlags::SLAMMING);
        blob.fall_speed = settle(mine.map(|b| b.fall_speed), vel.y * down, 0.3);
        blob.drop_ticks = own.drop as u32;
        blob.stagger = own.stagger as u32;
        blob.airborne = own.airborne as u32;
        blob.air_jumps = own.air_jumps;
        blob.jump_buffer = own.jump_buffer as u32;
        blob.jump_lockout = own.jump_lockout as u32;
        blob.hazard_until = self.tick + own.hazard as u32;
        blob.effects.stun_ticks = own.stun as u32;
        blob.effects.frenzy_ticks = own.frenzy as u32;
        blob.effects.slow_ticks = own.slow_ticks as u32;
        blob.effects.slow = own.slow.get();
        blob.spare_pulse = own.spare_pulse as u32;
        // Snapshots do not mention these. What is certain is that they cannot depend on what has
        // yet to happen again.
        blob.ram_from = mine.map_or(0, |b| b.ram_from);
        blob.treat_from = mine.map_or(0, |b| b.treat_from);
        true
    }

    fn rewind_statics(&mut self) {
        let t = self.map.time_at(self.tick as f64);
        for &(i, handle) in &self.movers {
            let s = &self.map.def.statics[i];
            let Some(motion) = s.motion else { continue };
            let (pos, rot) = motion.pose(s.pos, s.rot, t);
            self.world.bodies[handle].set_position(Pose::new(pos.into(), rot), true);
        }
    }

    fn rewind_props(
        &mut self,
        snapshot: &Snapshot,
        past: Option<&Moment>,
        before: Option<&Snapshot>,
    ) {
        let there = |id: &PropId| snapshot.props.iter().any(|p| p.id == *id);
        let gone: Vec<PropId> = self.props.keys().copied().filter(|id| !there(id)).collect();
        gone.into_iter().for_each(|id| self.remove_prop(id));
        let span = before.map_or(0.0, |b| snapshot.tick.saturating_sub(b.tick) as f32 * DT);
        let before = before.filter(|_| span > 0.0 && span < 0.2);

        for state in &snapshot.props {
            let Some(prop) = self.props.get(&state.id) else { continue };
            let body = &mut self.world.bodies[prop.body];
            let (pos, rot) = (state.pos.get(), state.rot.get());
            let close = |pose: &Pose, pos_slack: f32, rot_slack: f32| {
                Vec2::from(pose.translation).distance(pos) <= pos_slack
                    && turn(pose.rotation.angle(), rot).abs() <= rot_slack
            };
            let earlier = before.and_then(|b| b.props.iter().find(|p| p.id == state.id));
            let resting = earlier.is_some_and(|e| (e.pos, e.rot) == (state.pos, state.rot));
            if resting && close(body.position(), POS_SLACK, ROT_SLACK) {
                // Let sleeping crates lie.
                if body.vels().linvel.length() < 0.1 && body.angvel().abs() < 0.1 {
                    continue;
                }
                body.set_vels(vels(Vec2::ZERO, 0.0), false);
                continue;
            }
            let mine = past.and_then(|m| {
                let i = m.props.binary_search_by_key(&state.id, |p| p.0).ok()?;
                Some(m.props[i]).filter(|p| close(&p.1, PROP_POS_SLACK, PROP_ROT_SLACK))
            });
            let (pose, vels) = match (mine, earlier) {
                (Some((_, pose, vels)), _) => (pose, vels),
                (None, Some(e)) => {
                    let vel = (pos - e.pos.get()) * (1.0 / span);
                    let spin = turn(e.rot.get(), rot) / span;
                    (Pose::new(pos.into(), rot), vels(vel, spin))
                }
                (None, None) => (Pose::new(pos.into(), rot), *body.vels()),
            };
            body.set_position(pose, true);
            body.set_vels(vels, true);
        }
    }

    /// Other players do who knows what; assume that they keep going.
    fn rewind_other(&mut self, state: &PlayerState) {
        if !self.blobs.contains_key(&state.id) {
            self.add_blob(state.id, Stats::default());
        }
        if !state.alive() {
            let blob = self.blobs.get_mut(&state.id).expect("just added");
            if let Some(body) = blob.body.take() {
                self.world.remove_body(body);
            }
            return;
        }
        let handle = self.embody(state.id);
        let body = &mut self.world.bodies[handle];
        let vel = state.vel.get();
        let radius = state.radius.get().max(0.1);
        body.set_position(Pose::new(state.pos.get().into(), state.rot.get()), true);
        let blob = self.blobs.get_mut(&state.id).expect("embodied");
        blob.grounded = state.flags.contains(PlayerFlags::GROUNDED);
        body.set_vels(vels(vel, if blob.grounded { vel.x / radius } else { 0.0 }), true);
        blob.frozen = state.flags.contains(PlayerFlags::FROZEN);
        blob.wall = None;
        blob.last_pos = state.pos.get();
        let axis = (vel.x / blob.stats.speed.max(1.0)).clamp(-1.0, 1.0);
        blob.input = InputFrame::new(0, axis, Vec2::ZERO, Buttons::empty());
        blob.pressed = Buttons::empty();
    }

    /// The body of a blob, created if necessary.
    fn embody(&mut self, id: PlayerId) -> RigidBodyHandle {
        if !self.blobs.contains_key(&id) {
            self.add_blob(id, Stats::default());
        }
        if let Some(body) = self.blobs[&id].body {
            return body;
        }
        let events = self.events.len();
        self.spawn_blob(id, Vec2::ZERO, 0, SpawnKind::Respawn);
        self.events.truncate(events);
        self.blobs[&id].body.expect("just spawned")
    }
}
