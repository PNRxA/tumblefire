use super::*;
use rapier2d::parry::shape::Ball;

/// Force per kg while steering, on the ground and in the air.
const GROUND_ACCEL: f32 = 70.0;
const AIR_ACCEL: f32 = 40.0;
/// Grace period for jumping after leaving a surface.
const COYOTE_TICKS: u32 = 6;
/// How early a jump may be pressed before landing.
const JUMP_BUFFER_TICKS: u32 = 7;
/// Minimum time between jumps, so one press cannot count twice while still touching.
const JUMP_LOCKOUT_TICKS: u32 = 8;

pub struct Blob {
    /// Change through [`Sim::set_stats`] so that the body follows.
    pub(super) stats: Stats,
    /// `None` while dead or not yet spawned.
    pub(super) body: Option<RigidBodyHandle>,
    pub(super) hp: f32,
    pub(super) shield_ticks: u32,
    pub(super) last_pos: Vec2,
    /// Who hurt this blob last, and when.
    pub(super) last_hit: Option<(PlayerId, Tick)>,
    /// Ignore input (countdown).
    pub frozen: bool,
    dead_ticks: u32,

    input: InputFrame,
    /// Buttons pressed since the last step, even if already released.
    pressed: Buttons,
    aim: f32,

    ammo: u8,
    /// Seconds left; 0 = not reloading.
    reload: f32,
    fire_cooldown: f32,
    pulse_cooldown: f32,

    grounded: bool,
    /// Downward speed after the previous step, i.e. before any landing in this one.
    fall_speed: f32,
    /// Ticks since last on the ground.
    airborne: u32,
    /// Horizontal direction away from the wall being touched.
    wall: Option<f32>,
    jump_buffer: u32,
    jump_lockout: u32,
    air_jumps: u8,
}

impl Blob {
    pub(super) fn new(stats: Stats) -> Self {
        Self {
            hp: 0.0,
            ammo: stats.magazine,
            stats,
            body: None,
            shield_ticks: 0,
            last_pos: Vec2::ZERO,
            last_hit: None,
            frozen: false,
            dead_ticks: 0,
            input: InputFrame::default(),
            pressed: Buttons::empty(),
            aim: 0.0,
            reload: 0.0,
            fire_cooldown: 0.0,
            pulse_cooldown: 0.0,
            grounded: false,
            fall_speed: 0.0,
            airborne: 0,
            wall: None,
            jump_buffer: 0,
            jump_lockout: 0,
            air_jumps: 0,
        }
    }

    pub fn alive(&self) -> bool {
        self.body.is_some()
    }
    /// Steps since death (or since being added), 0 while alive.
    pub fn dead_ticks(&self) -> u32 {
        self.dead_ticks
    }
    pub fn stats(&self) -> &Stats {
        &self.stats
    }
    pub fn hp(&self) -> f32 {
        self.hp
    }

    pub(super) fn state(&self, id: PlayerId, world: &PhysicsWorld) -> PlayerState {
        let mut flags = PlayerFlags::empty();
        flags.set(PlayerFlags::GROUNDED, self.grounded);
        flags.set(PlayerFlags::ON_WALL, self.wall.is_some());
        flags.set(PlayerFlags::SPAWN_SHIELD, self.shield_ticks > 0);
        flags.set(PlayerFlags::FROZEN, self.frozen);
        let mut state = PlayerState {
            id,
            flags,
            pos: self.last_pos.into(),
            aim: self.aim.into(),
            radius: self.stats.radius.into(),
            max_hp: self.stats.max_hp.ceil() as u16,
            ammo: self.ammo,
            max_ammo: self.stats.magazine,
            reload: (self.reload / self.stats.reload_time).into(),
            pulse_cooldown: (self.pulse_cooldown / self.stats.pulse_cooldown).into(),
            ..Default::default()
        };
        if let Some(body) = self.body.map(|b| &world.bodies[b]) {
            state.flags |= PlayerFlags::ALIVE;
            state.pos = Vec2::from(body.translation()).into();
            state.vel = Vec2::from(body.linvel()).into();
            state.rot = body.rotation().angle().into();
            state.hp = self.hp.ceil() as u16;
        }
        state
    }
}

impl Sim {
    /// Feeds input. May be called any number of times per step.
    pub fn set_input(&mut self, id: PlayerId, input: InputFrame) {
        if let Some(blob) = self.blobs.get_mut(&id) {
            blob.pressed |= input.buttons - blob.input.buttons;
            blob.input = input;
        }
    }

    pub fn set_frozen(&mut self, id: PlayerId, frozen: bool) {
        if let Some(blob) = self.blobs.get_mut(&id) {
            blob.frozen = frozen;
        }
    }

    /// Replaces the stats (after a card pick). Keeps the current share of health.
    pub fn set_stats(&mut self, id: PlayerId, stats: Stats) {
        let Some(blob) = self.blobs.get_mut(&id) else { return };
        blob.hp *= stats.max_hp / blob.stats.max_hp;
        blob.ammo = blob.ammo.min(stats.magazine);
        if let Some(handle) = blob.body {
            let body = &mut self.world.bodies[handle];
            body.set_gravity_scale(stats.gravity_scale, true);
            let collider = body.colliders()[0];
            self.world.colliders[collider].set_shape(SharedShape::ball(stats.radius));
        }
        blob.stats = stats;
    }

    /// Puts a blob into the world with full health, moving it if it is already there.
    pub fn spawn_blob(&mut self, id: PlayerId, pos: Vec2, shield_ticks: u16, kind: SpawnKind) {
        let Some(blob) = self.blobs.get_mut(&id) else { return };
        if let Some(old) = blob.body.take() {
            self.world.remove_body(old);
        }
        let mut fresh = Blob::new(blob.stats.clone());
        fresh.input = blob.input;
        fresh.frozen = blob.frozen;
        fresh.hp = fresh.stats.max_hp;
        fresh.shield_ticks = shield_ticks as u32;
        fresh.last_pos = pos;
        let (body, _) = self.world.insert(
            RigidBodyBuilder::dynamic()
                .translation(pos.into())
                .gravity_scale(fresh.stats.gravity_scale)
                .angular_damping(1.5)
                .can_sleep(false)
                .ccd_enabled(true)
                .user_data(Tag::Blob(id).pack()),
            ColliderBuilder::ball(fresh.stats.radius)
                .friction(0.9)
                .restitution(0.15)
                .collision_groups(layer::solid()),
        );
        fresh.body = Some(body);
        *blob = fresh;
        self.events.push(GameEvent::Spawned { id, pos: pos.into(), shield_ticks, kind });
    }

    /// Removes a living blob from the world and reports its death.
    pub fn kill_blob(
        &mut self,
        id: PlayerId,
        killer: Option<PlayerId>,
        cause: DamageKind,
        dir: Vec2,
    ) {
        let Some(blob) = self.blobs.get_mut(&id) else { return };
        let Some(body) = blob.body.take() else { return };
        blob.last_pos = self.world.bodies[body].translation().into();
        blob.hp = 0.0;
        blob.dead_ticks = 0;
        self.world.remove_body(body);
        self.events.push(GameEvent::Died {
            id,
            killer: killer.filter(|&k| k != id),
            cause,
            pos: blob.last_pos.into(),
            dir: dir.angle().into(),
            respawn_ticks: self.respawn_ticks,
        });
    }

    /// Before the physics step: timers, steering, jumping, shooting, pulsing.
    pub(super) fn control_blob(&mut self, id: PlayerId) {
        let blob = self.blobs.get_mut(&id).expect("id from keys");
        let pressed = std::mem::take(&mut blob.pressed);
        let Some(handle) = blob.body else {
            blob.dead_ticks += 1;
            return;
        };
        let body = &mut self.world.bodies[handle];
        let pos = Vec2::from(body.translation());
        if blob.frozen {
            return;
        }

        blob.shield_ticks = blob.shield_ticks.saturating_sub(1);
        blob.jump_lockout = blob.jump_lockout.saturating_sub(1);
        blob.fire_cooldown -= DT;
        blob.pulse_cooldown = (blob.pulse_cooldown - DT).max(0.0);
        blob.aim = (blob.input.aim.get() - pos).normalize_or(Vec2::from_angle(blob.aim)).angle();

        if blob.reload > 0.0 {
            blob.reload -= DT;
            if blob.reload <= 0.0 {
                blob.reload = 0.0;
                blob.ammo = blob.stats.magazine;
                self.events.push(GameEvent::ReloadFinished { id });
            }
        }

        // Steering: push towards the wanted speed, but never brake a blob that is being
        // launched in the direction it is already steering.
        let axis = blob.input.move_axis();
        let vel = Vec2::from(body.linvel());
        let accel = if blob.grounded { GROUND_ACCEL } else { AIR_ACCEL };
        let overspeed = axis * vel.x > 0.0 && vel.x.abs() > blob.stats.speed;
        let coasting = axis == 0.0 && !blob.grounded;
        if !overspeed && !coasting {
            let want = (axis * blob.stats.speed - vel.x) / DT;
            let ax = want.clamp(-accel, accel);
            body.apply_impulse(Vector::new(ax * body.mass() * DT, 0.0), true);
        }

        // Jumping.
        if pressed.contains(Buttons::JUMP) {
            blob.jump_buffer = JUMP_BUFFER_TICKS;
        }
        if blob.jump_buffer > 0 && blob.jump_lockout == 0 {
            let kind = if blob.airborne <= COYOTE_TICKS {
                Some(JumpKind::Ground)
            } else if blob.wall.is_some() {
                Some(JumpKind::Wall)
            } else if blob.air_jumps > 0 {
                blob.air_jumps -= 1;
                Some(JumpKind::Air)
            } else {
                None
            };
            if let Some(kind) = kind {
                let vx = match (kind, blob.wall) {
                    (JumpKind::Wall, Some(away)) => away * blob.stats.speed,
                    _ => vel.x,
                };
                let vy = vel.y.min(0.0).min(-blob.stats.jump_speed);
                body.set_linvel(Vector::new(vx, vy), true);
                blob.jump_buffer = 0;
                blob.jump_lockout = JUMP_LOCKOUT_TICKS;
                blob.airborne = COYOTE_TICKS + 1;
                self.events.push(GameEvent::Jumped { id, pos: pos.into(), kind });
            }
        }
        blob.jump_buffer = blob.jump_buffer.saturating_sub(1);

        // Gun.
        let wants_fire = (blob.input.buttons | pressed).contains(Buttons::FIRE);
        let wants_reload = pressed.contains(Buttons::RELOAD) && blob.ammo < blob.stats.magazine;
        let fire = wants_fire && blob.fire_cooldown <= 0.0 && blob.reload == 0.0 && blob.ammo > 0;
        if fire {
            blob.ammo -= 1;
            blob.fire_cooldown = blob.stats.fire_interval;
            blob.shield_ticks = 0;
            let recoil = Vec2::from_angle(blob.aim) * -blob.stats.recoil;
            body.apply_impulse(recoil.into(), true);
        }
        if blob.reload == 0.0 && (blob.ammo == 0 || wants_reload) {
            blob.reload = blob.stats.reload_time;
            let ticks = crate::ticks(blob.reload) as u16;
            self.events.push(GameEvent::ReloadStarted { id, ticks });
        }

        let pulse = pressed.contains(Buttons::PULSE) && blob.pulse_cooldown == 0.0;
        if pulse {
            blob.pulse_cooldown = blob.stats.pulse_cooldown;
        }
        let (aim, stats) = (blob.aim, blob.stats.clone());
        if fire {
            self.shoot(id, pos, aim, &stats);
        }
        if pulse {
            self.pulse(id, pos, &stats);
        }
    }

    /// Shoves everything nearby away and turns bullets around.
    fn pulse(&mut self, id: PlayerId, pos: Vec2, stats: &Stats) {
        self.events.push(GameEvent::PulseUsed {
            id,
            pos: pos.into(),
            radius: stats.pulse_radius.into(),
        });
        let area = Ball::new(stats.pulse_radius);
        let hits: Vec<RigidBodyHandle> = self
            .world
            .intersect_shape(Pose::from_translation(pos.into()), &area, QueryFilter::only_dynamic())
            .filter_map(|(_, c)| c.parent())
            .collect();
        for handle in hits {
            let body = &mut self.world.bodies[handle];
            let at = Vec2::from(body.translation());
            let away = (at - pos).normalize_or(Vec2 { x: 0.0, y: -1.0 });
            let falloff = 1.0 - 0.5 * (at.distance(pos) / stats.pulse_radius).min(1.0);
            let push = away * (stats.pulse_strength * falloff);
            match Tag::unpack(body.user_data) {
                Some(Tag::Blob(other)) if other != id => {
                    body.apply_impulse((push * body.mass()).into(), true);
                    let last_hit = Some((id, self.tick));
                    if let Some(blob) = self.blobs.get_mut(&other) {
                        blob.last_hit = last_hit;
                    }
                }
                Some(Tag::Prop(_)) => body.apply_impulse((push * body.mass()).into(), true),
                Some(Tag::Bullet(bullet)) => self.deflect_bullet(bullet, id, away),
                _ => {}
            }
        }
    }

    /// After the physics step: what is the blob touching?
    pub(super) fn sense_blob(&mut self, id: PlayerId) {
        let blob = self.blobs.get_mut(&id).expect("id from keys");
        let Some(handle) = blob.body else { return };
        let body = &self.world.bodies[handle];
        let collider = body.colliders()[0];
        let (mut grounded, mut wall) = (false, None);
        for pair in self.world.contact_pairs_with(collider) {
            let other = if pair.collider1 == collider { pair.collider2 } else { pair.collider1 };
            // Pairs of colliders removed since the step linger until the next one.
            let other_body = self.world.colliders.get(other).and_then(|c| c.parent());
            let tag = other_body.and_then(|b| Tag::unpack(self.world.bodies[b].user_data));
            if matches!(tag, Some(Tag::Bullet(_)) | None) {
                continue;
            }
            for m in pair.manifolds().iter().filter(|m| !m.data.solver_contacts.is_empty()) {
                // Normal pointing out of the other body, towards the blob.
                let n =
                    Vec2::from(m.data.normal) * if pair.collider1 == collider { -1.0 } else { 1.0 };
                if n.y < -0.5 {
                    grounded = true;
                } else if n.x.abs() > 0.8 && matches!(tag, Some(Tag::Static(_))) {
                    wall = Some(n.x.signum());
                }
            }
        }
        if grounded && !blob.grounded && blob.airborne > COYOTE_TICKS {
            let pos = Vec2::from(body.translation()).into();
            let speed = blob.fall_speed.max(0.0) as u8;
            self.events.push(GameEvent::Landed { id, pos, speed });
        }
        blob.grounded = grounded;
        blob.wall = wall;
        blob.fall_speed = body.linvel().y;
        blob.last_pos = body.translation().into();
        if grounded && blob.jump_lockout == 0 {
            blob.airborne = 0;
            blob.air_jumps = blob.stats.air_jumps;
        } else {
            blob.airborne = blob.airborne.saturating_add(1);
        }
    }
}
