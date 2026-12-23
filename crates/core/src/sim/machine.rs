//! Map elements that do something of their own accord or on demand: cannons, lasers, buttons with
//! the platforms they move, and blocks that can be shot to pieces. (Magnets are part of
//! [`MapDef::ambience`].) Clients run all of it as well, see `predict`.

use super::hazard::BLADE_INTERVAL;
use super::*;
use rapier2d::parry::query;

/// How hard cannons pull what is inside to their middle, 1/s, and the most they do, m/s.
const SETTLE: f32 = 14.0;
const SETTLE_SPEED: f32 = 11.0;
/// Time without much control after being shot out.
const CANNON_STAGGER: u32 = 12;
/// Largest half extent of props that fit into a cannon.
const CANNON_BORE: f32 = 0.8;
/// Speed at which lasers throw off whoever touches them, m/s.
const BEAM_KNOCKBACK: f32 = 9.0;
/// How often and how much they wear down props.
const BEAM_PROP_INTERVAL: u32 = 12;
const BEAM_PROP_DAMAGE: f32 = 12.0;
/// How close to a button bullets press it, m.
const PLATE_REACH: f32 = 0.12;
/// Impact speed from which heavy props damage blocks, and by how much per kg m/s beyond.
const BRICK_IMPACT: (f32, f32) = (6.0, 5.0);

/// See [`PlateDef`].
#[derive(Default)]
pub(super) struct Plate {
    down: u16,
    open: u16,
    /// Bodies of its doors, same order.
    doors: Vec<Option<RigidBodyHandle>>,
}

/// A platform with a [`BrickDef`].
pub(super) struct Brick {
    index: u16,
    body: RigidBodyHandle,
    def: BrickDef,
    /// 0 = gone.
    hp: f32,
    ticks: u32,
}

impl Sim {
    fn time(&self) -> f32 {
        self.map.time_at(self.tick as f64)
    }

    // ------------------------------------------------------------ cannons

    /// Before the physics step, after everybody has had their say about where to go.
    pub(super) fn use_cannons(&mut self, ids: &[PlayerId]) {
        let time = self.time();
        for i in 0..self.map.def.cannons.len() {
            let def = self.map.def.cannons[i];
            let (out, fires) = (Vec2::from_angle(def.facing_at(time)), def.fires_at(time));
            // Where something inside goes; `None` if it is not inside, or just leaving.
            let way = |pos: Vec2, vel: Vec2| {
                let d = pos - def.pos;
                let speed = vel.length();
                let leaving =
                    speed > def.power * 0.6 && (vel.dot(d) > 0.0 || vel.dot(out) > speed * 0.8);
                if d.length() > CannonDef::REACH || leaving {
                    return None;
                }
                let home = d * -SETTLE;
                Some(home * (SETTLE_SPEED / home.length().max(SETTLE_SPEED)))
            };
            for &id in ids {
                let blob = self.blobs.get_mut(&id).expect("id from keys");
                let Some(handle) = blob.body.filter(|_| !blob.frozen) else { continue };
                let body = &mut self.world.bodies[handle];
                let Some(home) = way(body.translation().into(), body.linvel().into()) else {
                    continue;
                };
                blob.grounded = false;
                blob.wall = None;
                if !fires && blob.jump_buffer == 0 {
                    body.set_linvel(home.into(), true);
                    // Jumping is for getting out.
                    blob.jump_lockout = blob.jump_lockout.max(2);
                    blob.airborne = 255;
                    continue;
                }
                body.set_linvel((out * def.power).into(), true);
                blob.launched();
                blob.jump_buffer = 0;
                blob.stagger = blob.stagger.max(CANNON_STAGGER);
                self.events.push(GameEvent::CannonFired { cannon: i as u8, id: Some(id) });
                self.treat(id);
            }
            for prop in self.props.values().filter(|p| !p.jointed) {
                let body = &self.world.bodies[prop.body];
                let area = self.world.colliders[body.colliders()[0]].shape().compute_local_aabb();
                if area.half_extents().max_element() > CANNON_BORE {
                    continue;
                }
                let Some(home) = way(body.translation().into(), body.linvel().into()) else {
                    continue;
                };
                let vel = if fires { out * def.power } else { home };
                self.world.bodies[prop.body].set_linvel(vel.into(), true);
                if fires {
                    self.events.push(GameEvent::CannonFired { cannon: i as u8, id: None });
                }
            }
        }
    }

    // ------------------------------------------------------------ lasers

    pub(super) fn apply_beams(&mut self, ids: &[PlayerId]) {
        let time = self.time();
        for i in 0..self.map.def.beams.len() {
            let def = self.map.def.beams[i];
            if !def.lit(time) {
                continue;
            }
            let (from, to) = def.ends_at(time);
            // Maps from a server need not have been checked by anybody.
            if ![from.x, from.y, to.x, to.y].iter().all(|v| v.is_finite()) {
                continue;
            }
            let along = (to - from).normalize_or(Vec2 { x: 1.0, y: 0.0 });
            let side = Vec2 { x: -along.y, y: along.x };
            for &id in ids {
                let blob = &self.blobs[&id];
                let Some(handle) = blob.body.filter(|_| !blob.frozen) else { continue };
                let pos = Vec2::from(self.world.bodies[handle].translation());
                let at = from + along * (pos - from).dot(along).clamp(0.0, from.distance(to));
                if self.tick < blob.hazard_until
                    || at.distance(pos) > blob.stats.radius + BeamDef::HALF
                {
                    continue;
                }
                let out = if (pos - from).dot(side) < 0.0 { -side } else { side };
                let push = (out + Vec2 { x: 0.0, y: -0.35 }).normalize_or(out) * BEAM_KNOCKBACK;
                self.world.bodies[handle].set_linvel(push.into(), true);
                let tick = self.tick;
                let blob = self.blobs.get_mut(&id).expect("id from keys");
                blob.hazard_until = tick + BLADE_INTERVAL;
                blob.refresh_air_jumps();
                let culprit = blob.recent_attacker(tick);
                self.damage_blob(id, def.damage, culprit, DamageKind::Laser, out);
            }
            if self.predicting || !self.tick.is_multiple_of(BEAM_PROP_INTERVAL) {
                continue;
            }
            let area = Cuboid::new(Vector::new(from.distance(to) / 2.0, BeamDef::HALF));
            let pose = Pose::new(from.lerp(to, 0.5).into(), along.angle());
            let hit: Vec<(PropId, bool)> = self
                .props
                .iter()
                .filter(|(_, p)| {
                    let c = &self.world.colliders[self.world.bodies[p.body].colliders()[0]];
                    query::intersection_test(&pose, &area, c.position(), c.shape())
                        .is_ok_and(|t| t.intersecting)
                })
                .map(|(&id, p)| (id, p.def.kind == PropKind::ExplosiveBarrel))
                .collect();
            for (id, explosive) in hit {
                let by = self.prop_culprit(id);
                let damage = if explosive { f32::MAX } else { BEAM_PROP_DAMAGE };
                self.damage_prop(id, damage, by);
            }
        }
    }

    /// When a bullet runs into a laser, if it does within `time`.
    pub(super) fn meets_beam(&self, pos: Vec2, vel: Vec2, radius: f32, time: f32) -> Option<f32> {
        let now = self.time();
        let lit = self.map.def.beams.iter().filter(|b| b.lit(now));
        lit.filter_map(|b| {
            let (from, to) = b.ends_at(now);
            let along = (to - from).normalize_or(Vec2::ZERO);
            let side = Vec2 { x: -along.y, y: along.x };
            let reach = radius + BeamDef::HALF;
            let (off, speed) = ((pos - from).dot(side), vel.dot(side));
            let at = if off.abs() <= reach {
                0.0
            } else if off * speed < 0.0 {
                (off.abs() - reach) / speed.abs()
            } else {
                return None;
            };
            let place = (pos + vel * at - from).dot(along);
            (at <= time && (0.0..=from.distance(to)).contains(&place)).then_some(at)
        })
        .min_by(f32::total_cmp)
    }

    // ------------------------------------------------------------ buttons

    pub(super) fn build_plates(&mut self, bodies: &BTreeMap<u16, RigidBodyHandle>) {
        let plate = |p: &PlateDef| Plate {
            doors: p.doors.iter().map(|d| bodies.get(&d.piece).copied()).collect(),
            ..Default::default()
        };
        self.plates = self.map.def.plates.iter().map(plate).collect();
    }

    pub(super) fn step_plates(&mut self) {
        for i in 0..self.plates.len() {
            let def = &self.map.def.plates[i];
            let area = Cuboid::new(def.half.into());
            let pose = Pose::new(def.pos.into(), def.rot);
            let blobs = self.blobs.values().filter_map(|b| b.body);
            let pressed = blobs.chain(self.props.values().map(|p| p.body)).any(|body| {
                let c = &self.world.colliders[self.world.bodies[body].colliders()[0]];
                query::intersection_test(&pose, &area, c.position(), c.shape())
                    .is_ok_and(|t| t.intersecting)
            });
            let whole = def.whole();
            if pressed {
                self.press(i);
            }
            let plate = &mut self.plates[i];
            if plate.down > 0 {
                plate.down -= 1;
                plate.open = (plate.open + 1).min(whole);
                if plate.down == 0 {
                    self.events.push(GameEvent::PlateSwitched { plate: i as u8, down: false });
                }
            } else {
                plate.open = plate.open.saturating_sub(1);
            }
            for (body, to) in self.door_places(i) {
                self.world.bodies[body].set_next_kinematic_position(to);
            }
        }
    }

    fn door_places(&self, plate: usize) -> Vec<(RigidBodyHandle, Pose)> {
        let (def, state) = (&self.map.def.plates[plate], &self.plates[plate]);
        let doors = def.doors.iter().zip(&state.doors);
        doors
            .filter_map(|(door, body)| {
                let s = self.map.def.statics.get(door.piece as usize)?;
                let pos = s.pos + def.shift(door, state.open as f32);
                Some(((*body)?, Pose::new(pos.into(), s.rot)))
            })
            .collect()
    }

    fn press(&mut self, i: usize) {
        let plate = &mut self.plates[i];
        if plate.down == 0 {
            self.events.push(GameEvent::PlateSwitched { plate: i as u8, down: true });
        }
        // One more than for a single step, or it would flicker.
        plate.down = plate.down.max(crate::ticks(self.map.def.plates[i].hold).max(2) as u16);
    }

    /// Shooting at a button works as well.
    pub(super) fn shoot_plates(&mut self, pos: Vec2, radius: f32) {
        for i in 0..self.plates.len() {
            let def = &self.map.def.plates[i];
            let d = (pos - def.pos).rotated(-def.rot);
            let reach = radius + PLATE_REACH;
            if d.x.abs() < def.half.x + reach && d.y.abs() < def.half.y + reach {
                self.press(i);
            }
        }
    }

    /// For [`Snapshot::plates`].
    pub fn plate_states(&self) -> Vec<PlateState> {
        let busy = self.plates.iter().enumerate().filter(|(_, p)| p.down > 0 || p.open > 0);
        busy.map(|(i, p)| PlateState { index: i as u8, down: p.down, open: p.open }).collect()
    }

    pub(super) fn rewind_plates(&mut self, states: &[PlateState]) {
        for i in 0..self.plates.len() {
            let state = states.iter().find(|s| s.index as usize == i);
            let plate = &mut self.plates[i];
            (plate.down, plate.open) = state.map_or((0, 0), |s| (s.down, s.open));
            for (body, to) in self.door_places(i) {
                self.world.bodies[body].set_position(to, true);
            }
        }
    }

    // ------------------------------------------------------------ breakable blocks

    pub(super) fn add_brick(&mut self, index: usize, body: RigidBodyHandle, def: BrickDef) {
        self.bricks.push(Brick { index: index as u16, body, def, hp: def.hp, ticks: 0 });
    }

    pub(super) fn hurt_brick(&mut self, index: u16, amount: f32, by: Option<PlayerId>) {
        if self.predicting || self.bricks.is_empty() {
            return;
        }
        let Some(brick) = self.bricks.iter_mut().find(|b| b.index == index && b.hp > 0.0) else {
            return;
        };
        brick.hp = (brick.hp - amount.max(0.0)).max(0.0);
        if brick.hp > 0.0 {
            return;
        }
        brick.ticks = crate::ticks(brick.def.back);
        let body = brick.body;
        self.enable_platform(body, false);
        self.events.push(GameEvent::BrickBroken { index, by });
        self.drop_gadgets_on(body);
    }

    /// Everything within reach of an explosion.
    pub(super) fn blast_bricks(&mut self, e: &damage::Explosion) {
        let hits: Vec<(u16, f32)> = self
            .bricks
            .iter()
            .filter(|b| b.hp > 0.0)
            .map(|b| {
                let c = &self.world.colliders[self.world.bodies[b.body].colliders()[0]];
                (b.index, c.shape().distance_to_point(c.position(), e.pos.into(), true))
            })
            .filter(|hit| hit.1 < e.radius)
            .collect();
        let damage = e.damage * e.stats.as_ref().map_or(1.0, |s| s.wreck);
        for (index, gap) in hits {
            self.hurt_brick(index, damage * (1.0 - 0.7 * gap / e.radius), e.owner);
        }
    }

    /// Something heavy ran into a platform.
    pub(super) fn ram_brick(
        &mut self,
        index: u16,
        momentum: f32,
        speed: f32,
        by: Option<PlayerId>,
    ) {
        if speed > BRICK_IMPACT.0 {
            self.hurt_brick(index, momentum * BRICK_IMPACT.1, by);
        }
    }

    pub(super) fn step_bricks(&mut self) {
        for i in 0..self.bricks.len() {
            let b = &mut self.bricks[i];
            if b.hp > 0.0 || b.def.back <= 0.0 {
                continue;
            }
            b.ticks = b.ticks.saturating_sub(1);
            let (index, body) = (b.index, b.body);
            // Not into somebody's face.
            if b.ticks == 0 && !self.occupied(body) {
                self.bricks[i].hp = self.bricks[i].def.hp;
                self.enable_platform(body, true);
                self.events.push(GameEvent::BrickBack { index });
            }
        }
    }

    /// For [`Snapshot::bricks`].
    pub fn brick_states(&self) -> Vec<BrickState> {
        let hurt = self.bricks.iter().filter(|b| b.hp < b.def.hp);
        hurt.map(|b| {
            // Almost gone is not gone.
            let least = if b.hp > 0.0 { 1.0 / 255.0 } else { 0.0 };
            let hp = (b.hp / b.def.hp).max(least);
            BrickState { index: b.index, hp: hp.into(), ticks: b.ticks as u16 }
        })
        .collect()
    }

    pub(super) fn rewind_bricks(&mut self, states: &[BrickState]) {
        for i in 0..self.bricks.len() {
            let b = &mut self.bricks[i];
            let state = states.iter().find(|s| s.index == b.index);
            let hp = state.map_or(1.0, |s| s.hp.get()) * b.def.hp;
            let changed = (hp > 0.0) != (b.hp > 0.0);
            (b.hp, b.ticks) = (hp, state.map_or(0, |s| s.ticks as u32));
            let body = b.body;
            if changed {
                self.enable_platform(body, hp > 0.0);
            }
        }
    }
}
