use super::damage::{Afflictions, BASE_MASS, Effects, Explosion};
use super::*;
use rand::RngExt;
use rapier2d::parry::shape::Ball;
use std::sync::Arc;

/// Force per kg while steering, on the ground and in the air.
const GROUND_ACCEL: f32 = 80.0;
const AIR_ACCEL: f32 = 46.0;
/// Speed at which somebody standing still is blown along, per unit of acceleration by the wind.
const DRIFT: f32 = 0.12;
/// Fall speed while pressing against a wall, m/s.
const WALL_SLIDE_SPEED: f32 = 3.5;
/// The same for those who hold on to walls.
const CLING_SPEED: f32 = 0.0;
const GLIDE_SPEED: f32 = 3.0;
/// Share under water from which one can swim, i.e. jump again and again, and how that works.
const SWIM_DEPTH: f32 = 0.35;
const SWIM_SPEED: f32 = 0.8;
const SWIM_LOCKOUT_TICKS: u32 = 16;
/// Slower than this is standing still, m/s.
const STILL_SPEED: f32 = 1.5;
/// What is left of the damage of gamblers' other shots.
const UNLUCKY: f32 = 0.2;
/// Allies get this many times the health that goes to oneself.
const ALLY_CARE: f32 = 3.0;
const SHIELD_SECONDS: f32 = 1.0;
/// How close and how far things may be to be reeled in to, m.
const TOW_RANGE: (f32, f32) = (1.6, 15.0);
/// Pause after which the next shot counts as rested.
const REST_TICKS: u32 = crate::ticks(1.2);
/// Own speed for the full bonus on bullet damage, m/s.
const MOMENTUM_SPEED: f32 = 15.0;
/// Speeds at which ramming starts to hurt and does full damage, m/s.
const RAM_SPEED: (f32, f32) = (6.0, 18.0);
const RAM_INTERVAL: u32 = 24;
/// The same for landing on somebody, and the speed of the bounce after that.
const STOMP_SPEED: (f32, f32) = (5.0, 16.0);
const STOMP_BOUNCE: f32 = 13.0;
/// Extra downward acceleration while holding DOWN in the air.
const FAST_FALL_ACCEL: f32 = 55.0;
const FAST_FALL_SPEED: f32 = 26.0;
/// Time during which DOWN lets a blob through one-way platforms.
const DROP_TICKS: u32 = 12;
/// Ticks between the volleys of a burst.
const BURST_INTERVAL: u32 = 5;
/// Steering that is left while staggering, share, and how long a shove of 1 m/s lasts.
const STAGGER_CONTROL: f32 = 0.15;
const STAGGER_TICKS_PER_SPEED: f32 = 1.6;
const MAX_STAGGER_TICKS: f32 = 28.0;
/// Share of health below which rage sets in.
const RAGE_HEALTH: f32 = 0.4;
/// Damage bonus and shorter fire interval after a kill.
const FRENZY: f32 = 1.3;
/// Grace period for jumping after leaving a surface.
const COYOTE_TICKS: u32 = 6;
/// How early a jump may be pressed before landing.
const JUMP_BUFFER_TICKS: u32 = 7;
/// Minimum time between jumps, so one press cannot count twice while still touching.
const JUMP_LOCKOUT_TICKS: u32 = 8;

const DECOY_SECONDS: f32 = 3.0;

#[derive(Clone)]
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
    pub(super) effects: Effects,
    /// Lethal hits it can still survive.
    pub(super) lives: u8,
    /// Hazards leave it alone until this tick.
    pub(super) hazard_until: Tick,
    /// Ticks spent outside of the sudden death zone.
    pub(super) squeezed: u32,
    /// Ticks spent off the side of the arena in one go.
    pub(super) astray: u32,
    /// Velocity before the current physics step.
    pub(super) vel: Vec2,
    /// Ignore input (countdown).
    pub frozen: bool,
    dead_ticks: u32,

    pub(super) input: InputFrame,
    /// Buttons pressed since the last step, even if already released.
    pub(super) pressed: Buttons,
    aim: f32,

    pub(super) ammo: u8,
    /// Seconds left; 0 = not reloading.
    pub(super) reload: f32,
    pub(super) fire_cooldown: f32,
    pub(super) pulse_cooldown: f32,
    /// Ticks until the spare pulse is ready, for those who have one.
    pub(super) spare_pulse: u32,
    /// Since the last shot.
    rested: u32,
    /// When it may ram, be treated, and swap places again.
    ram_from: Tick,
    pub(super) treat_from: Tick,
    pub(super) swap_from: Tick,
    /// When a hit may put a bullet back into the magazine.
    pub(super) pocket_from: Tick,
    /// Volleys still to come from the last trigger pull, and ticks until the next.
    pub(super) burst_left: u8,
    pub(super) burst_wait: u32,
    /// Damage multiplier of the rest of the burst.
    burst_power: f32,

    pub(super) grounded: bool,
    /// Velocity of whatever it stands on.
    pub(super) ground_vel: Vec2,
    pub(super) drop_ticks: u32,
    /// Has little control for this long after a shove.
    pub(super) stagger: u32,
    pub(super) slamming: bool,
    /// Downward speed after the previous step, i.e. before any landing in this one.
    pub(super) fall_speed: f32,
    /// Ticks since last on the ground.
    pub(super) airborne: u32,
    /// Horizontal direction away from the wall being touched.
    pub(super) wall: Option<f32>,
    pub(super) jump_buffer: u32,
    pub(super) jump_lockout: u32,
    pub(super) air_jumps: u8,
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
            effects: Effects::default(),
            lives: 0,
            hazard_until: 0,
            squeezed: 0,
            astray: 0,
            vel: Vec2::ZERO,
            frozen: false,
            dead_ticks: 0,
            input: InputFrame::default(),
            pressed: Buttons::empty(),
            aim: 0.0,
            reload: 0.0,
            fire_cooldown: 0.0,
            pulse_cooldown: 0.0,
            spare_pulse: 0,
            rested: 0,
            ram_from: 0,
            treat_from: 0,
            swap_from: 0,
            pocket_from: 0,
            burst_left: 0,
            burst_wait: 0,
            burst_power: 1.0,
            grounded: false,
            ground_vel: Vec2::ZERO,
            drop_ticks: 0,
            stagger: 0,
            slamming: false,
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

    /// Whoever hurt it recently enough to be blamed for what happens next.
    pub(super) fn recent_attacker(&self, tick: Tick) -> Option<PlayerId> {
        self.last_hit.filter(|h| tick.saturating_sub(h.1) < KILL_CREDIT_TICKS).map(|h| h.0)
    }
    pub(super) fn refresh_air_jumps(&mut self) {
        self.air_jumps = self.stats.air_jumps;
    }
    /// Thrown into the air by the arena: leaves the ground and gets its air jumps back.
    pub(super) fn launched(&mut self) {
        self.refresh_air_jumps();
        self.airborne = COYOTE_TICKS + 1;
        self.jump_lockout = JUMP_LOCKOUT_TICKS;
        self.slamming = false;
    }
    /// Fills the magazine at once. Returns whether that ended a reload.
    pub(super) fn refill(&mut self) -> bool {
        self.ammo = self.stats.magazine;
        std::mem::take(&mut self.reload) > 0.0
    }
    pub(super) fn on_death(&mut self) {
        self.dead_ticks = 0;
        self.effects = Effects::default();
        self.squeezed = 0;
        self.astray = 0;
        self.burst_left = 0;
    }

    fn raging(&self) -> bool {
        // Rounded like on the wire, so that clients agree.
        self.stats.rage > 0.0 && self.hp.ceil() < self.stats.max_hp * RAGE_HEALTH
    }
    /// Ticks between volleys of a burst: all of them before the next trigger pull.
    fn burst_interval(&self) -> u32 {
        let shots = self.stats.burst as f32 + 1.0;
        let interval = self.stats.fire_interval / self.fury() / DT / shots;
        (interval as u32).clamp(1, BURST_INTERVAL)
    }
    /// Multiplier on damage and fire rate from temporary effects.
    fn fury(&self) -> f32 {
        let rage = if self.raging() { 1.0 + self.stats.rage } else { 1.0 };
        if self.effects.frenzy_ticks > 0 { rage * FRENZY } else { rage }
    }
    fn gliding(&self) -> bool {
        self.stats.glide
            && !self.grounded
            && self.input.buttons.contains(Buttons::JUMP)
            && self.fall_speed > 0.0
    }
    fn status(&self) -> StatusFlags {
        let mut s = self.effects.status();
        s.set(StatusFlags::REGENERATING, self.stats.regen > 0.0 && self.hp < self.stats.max_hp);
        s.set(StatusFlags::ENRAGED, self.raging() || self.effects.frenzy_ticks > 0);
        s.set(StatusFlags::LOW_GRAVITY, self.gliding());
        s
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
            state.status = self.status();
        }
        state
    }
}

/// One volley: the shooter's stats plus whatever is special about this one.
pub(super) struct Shot {
    pub stats: Arc<Stats>,
    pub damage: f32,
    pub size: f32,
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
            self.world.colliders[collider].set_density(stats.density);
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
        fresh.lives = fresh.stats.extra_lives;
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
                .restitution(0.1)
                .density(fresh.stats.density)
                .collision_groups(layer::solid()),
        );
        fresh.body = Some(body);
        *blob = fresh;
        self.events.push(GameEvent::Spawned { id, pos: pos.into(), shield_ticks, kind });
    }

    /// Before the physics step: timers, steering, jumping, shooting, pulsing.
    pub(super) fn control_blob(&mut self, id: PlayerId) {
        let around = self.surroundings(id);
        if around.water > 0.3 {
            self.douse(id);
        }
        let blob = self.blobs.get_mut(&id).expect("id from keys");
        let pressed = std::mem::take(&mut blob.pressed);
        let Some(handle) = blob.body else {
            blob.dead_ticks += 1;
            return;
        };
        let body = &mut self.world.bodies[handle];
        let pos = Vec2::from(body.translation());
        let push = around.accel * DT;
        let vel = Vec2::from(body.linvel()) * Self::water_drag(around.water) + push;
        body.set_linvel(vel.into(), true);
        if blob.frozen {
            // Settle, but do not roll away.
            body.set_linvel(Vector::new(vel.x * 0.8, vel.y), true);
            body.set_angvel(0.0, true);
            return;
        }

        blob.shield_ticks = blob.shield_ticks.saturating_sub(1);
        blob.jump_lockout = blob.jump_lockout.saturating_sub(1);
        blob.fire_cooldown = (blob.fire_cooldown - DT).max(-DT);
        blob.pulse_cooldown = (blob.pulse_cooldown - DT).max(0.0);
        blob.spare_pulse = blob.spare_pulse.saturating_sub(1);
        blob.rested = blob.rested.saturating_add(1);
        blob.aim = (blob.input.aim.get() - pos).normalize_or(Vec2::from_angle(blob.aim)).angle();
        if blob.reload > 0.0 {
            blob.reload -= DT;
            if blob.reload <= 0.0 {
                blob.refill();
                blob.reload = 0.0;
                self.events.push(GameEvent::ReloadFinished { id });
            }
        }

        let stunned = blob.effects.stun_ticks > 0;
        let (pressed, held, axis) = if stunned {
            (Buttons::empty(), Buttons::empty(), 0.0)
        } else {
            (pressed, blob.input.buttons, blob.input.move_axis())
        };

        // Steering: push towards the wanted speed (relative to the ground), but never brake a
        // blob that is being launched in the direction it is already steering.
        let speed = blob.stats.speed * blob.effects.speed_factor() * around.pace;
        let (accel, carried) = if blob.grounded {
            (GROUND_ACCEL, blob.ground_vel.x + around.accel.x * DRIFT)
        } else {
            (AIR_ACCEL, 0.0)
        };
        let accel = if blob.stagger > 0 { accel * STAGGER_CONTROL } else { accel };
        blob.stagger = blob.stagger.saturating_sub(1);
        let rel = vel.x - carried;
        let overspeed = axis * rel > 0.0 && rel.abs() > speed;
        let coasting = (axis == 0.0 || stunned) && !blob.grounded;
        if !overspeed && !coasting {
            let want = (axis * speed - rel) / DT;
            let ax = want.clamp(-accel, accel);
            body.apply_impulse(Vector::new(ax * body.mass() * DT, 0.0), true);
        }

        // Falling (which is up in some places): faster on request, slower along walls and when gliding.
        let down = held.contains(Buttons::DOWN);
        if !blob.grounded {
            let into_wall = blob.wall.is_some_and(|away| axis * away < -0.3);
            let limit = if blob.gliding() && !stunned {
                Some(GLIDE_SPEED)
            } else if into_wall && !down {
                Some(if blob.stats.wall_cling { CLING_SPEED } else { WALL_SLIDE_SPEED })
            } else {
                None
            };
            if let Some(limit) = limit {
                if vel.y * around.down > limit {
                    let vy = limit * around.down;
                    body.set_linvel(Vector::new(body.linvel().x, vy), true);
                }
            } else if down && vel.y * around.down < FAST_FALL_SPEED {
                let push = around.down * FAST_FALL_ACCEL * body.mass() * DT;
                body.apply_impulse(Vector::new(0.0, push), true);
            }
            blob.slamming = down;
        }
        if pressed.contains(Buttons::DOWN) || (down && blob.grounded) {
            blob.drop_ticks = DROP_TICKS;
        }
        blob.drop_ticks = blob.drop_ticks.saturating_sub(1);
        let dropping = if blob.drop_ticks > 0 { Tag::DROPPING } else { 0 };
        body.user_data = Tag::Blob(id).pack() | dropping;

        // Jumping.
        if pressed.contains(Buttons::JUMP) {
            blob.jump_buffer = JUMP_BUFFER_TICKS;
        }
        if blob.jump_buffer > 0 && blob.jump_lockout == 0 && !stunned {
            let mut lockout = JUMP_LOCKOUT_TICKS;
            let mut power = 1.0;
            let kind = if blob.airborne <= COYOTE_TICKS {
                Some(JumpKind::Ground)
            } else if around.water > SWIM_DEPTH {
                (lockout, power) = (SWIM_LOCKOUT_TICKS, SWIM_SPEED);
                Some(JumpKind::Air)
            } else if blob.wall.is_some() {
                Some(JumpKind::Wall)
            } else if blob.air_jumps > 0 {
                blob.air_jumps -= 1;
                Some(JumpKind::Air)
            } else {
                None
            };
            if let Some(kind) = kind {
                let now = Vec2::from(body.linvel());
                let vx = match (kind, blob.wall) {
                    (JumpKind::Wall, Some(away)) => away * speed,
                    _ => now.x,
                };
                let up = -around.down;
                let vy = (now.y * up).max(blob.stats.jump_speed * power);
                body.set_linvel(Vector::new(vx, vy * up), true);
                blob.jump_buffer = 0;
                blob.jump_lockout = lockout;
                blob.airborne = COYOTE_TICKS + 1;
                self.events.push(GameEvent::Jumped { id, pos: pos.into(), kind });
            }
        }
        blob.jump_buffer = blob.jump_buffer.saturating_sub(1);

        // Gun.
        let wants_fire = (held | pressed).contains(Buttons::FIRE);
        let wants_reload = pressed.contains(Buttons::RELOAD) && blob.ammo < blob.stats.magazine;
        let mut fire = false;
        let mut recoil = Vec2::ZERO;
        let mut size = 1.0;
        let mut mine = 0.0;
        if wants_fire && blob.fire_cooldown <= 0.0 && blob.reload == 0.0 && blob.ammo > 0 {
            fire = true;
            blob.ammo -= 1;
            // Carry over the fraction of a tick, so that odd intervals average out.
            blob.fire_cooldown += blob.stats.fire_interval / blob.fury();
            blob.shield_ticks = 0;
            blob.burst_left = blob.stats.burst;
            blob.burst_wait = blob.burst_interval();
            let last = blob.ammo == 0 && blob.stats.last_shot > 1.0;
            blob.burst_power = if last { blob.stats.last_shot } else { 1.0 };
        } else if blob.burst_left > 0 && !stunned {
            blob.burst_wait = blob.burst_wait.saturating_sub(1);
            if blob.burst_wait == 0 {
                fire = true;
                blob.burst_left -= 1;
                blob.burst_wait = blob.burst_interval();
            }
        }
        if pressed.contains(Buttons::FIRE) && blob.reload > 0.0 {
            self.events.push(GameEvent::DryFire { id });
        }
        if blob.burst_power > 1.0 {
            size = 1.5;
        }
        let mut bonus = 1.0;
        if fire {
            if std::mem::take(&mut blob.rested) >= REST_TICKS {
                bonus += blob.stats.rested_shot;
            }
            bonus += blob.stats.momentum * (vel.length() / MOMENTUM_SPEED).min(1.0);
            let still = blob.grounded && (vel - blob.ground_vel).length() < STILL_SPEED;
            bonus += if still { blob.stats.still_damage } else { 0.0 };
            bonus += if blob.airborne > COYOTE_TICKS { blob.stats.air_damage } else { 0.0 };
            // One has just gone from the magazine.
            bonus += if blob.ammo + 1 == blob.stats.magazine { blob.stats.first_shot } else { 0.0 };
        }
        if fire {
            recoil = Vec2::from_angle(blob.aim) * -blob.stats.recoil;
        }
        if blob.reload == 0.0 && (blob.ammo == 0 || wants_reload) {
            blob.reload = blob.stats.reload_time;
            blob.effects.raise_shield(blob.stats.reload_shield, blob.stats.reload_time);
            let ticks = crate::ticks(blob.reload) as u16;
            self.events.push(GameEvent::ReloadStarted { id, ticks });
            mine = blob.stats.mine;
        }

        let wants_pulse = pressed.contains(Buttons::PULSE);
        let mut pulse = wants_pulse && blob.pulse_cooldown == 0.0;
        if pulse {
            blob.pulse_cooldown = blob.stats.pulse_cooldown;
        } else if wants_pulse && blob.stats.spare_pulse && blob.spare_pulse == 0 {
            // Takes twice as long to come back.
            pulse = true;
            blob.spare_pulse = crate::ticks(blob.stats.pulse_cooldown * 2.0);
        }
        if pulse && blob.stats.pulse_reload && blob.refill() {
            self.events.push(GameEvent::ReloadFinished { id });
        }
        if pulse && blob.stats.pulse_dash > 0.0 {
            let dash = Vec2::from_angle(blob.aim) * blob.stats.pulse_dash;
            body.set_linvel(dash.into(), true);
        }
        if !fire && !pulse && mine == 0.0 {
            return;
        }
        let (aim, power) = (blob.aim, blob.fury() * blob.burst_power * bonus);
        let stats = Arc::new(blob.stats.clone());
        if mine > 0.0 {
            self.drop_mine(id, pos, mine);
        }
        if fire {
            self.shove(id, recoil);
            let mut shot = Shot { stats: stats.clone(), damage: power, size };
            if stats.gamble > 0.0 {
                let lucky = self.rng.random_bool(0.5);
                shot.damage *= if lucky { 1.0 + stats.gamble } else { UNLUCKY };
                shot.size *= if lucky { 1.35 } else { 0.8 };
            }
            self.shoot(id, pos, aim, &shot);
            let hp = self.blobs[&id].hp;
            if stats.toll > 0.0 && hp > 2.0 {
                let toll = stats.toll.min(hp - 1.0);
                self.damage_blob(id, toll, None, DamageKind::Toll, Vec2::from_angle(aim));
            }
        }
        if pulse {
            self.pulse(id, pos, aim, &stats);
        }
    }

    /// Pushes a blob against its will.
    pub(super) fn push(&mut self, id: PlayerId, impulse: Vec2) {
        let sturdy = self.blobs.get(&id).map_or(0.0, |b| b.stats.sturdy);
        self.shove(id, impulse * (1.0 - sturdy));
    }

    /// Pushes a blob. Hard pushes take away its control for a moment, or its own grip on the
    /// ground would cancel them at once.
    pub(super) fn shove(&mut self, id: PlayerId, impulse: Vec2) {
        let Some(blob) = self.blobs.get_mut(&id) else { return };
        let Some(body) = blob.body else { return };
        let body = &mut self.world.bodies[body];
        body.apply_impulse(impulse.into(), true);
        let speed = impulse.length() / body.mass().max(0.01);
        if speed > 3.0 {
            let ticks = (speed * STAGGER_TICKS_PER_SPEED).min(MAX_STAGGER_TICKS) as u32;
            blob.stagger = blob.stagger.max(ticks);
        }
    }

    /// Shoves everything nearby away (or pulls it in) and turns bullets around.
    fn pulse(&mut self, id: PlayerId, pos: Vec2, aim: f32, stats: &Stats) {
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
            // Damage below may have removed it.
            let Some(body) = self.world.bodies.get_mut(handle) else { continue };
            let at = Vec2::from(body.translation());
            let away = (at - pos).normalize_or(Vec2 { x: 0.0, y: -1.0 });
            let falloff = 1.0 - 0.4 * (at.distance(pos) / stats.pulse_radius).min(1.0);
            let dir = if stats.pulse_pull { -away } else { away };
            // Lifted a little, or friction would eat most of it.
            let push = (dir + Vec2 { x: 0.0, y: -0.25 }) * (stats.pulse_strength * falloff);
            match Tag::unpack(body.user_data) {
                Some(Tag::Blob(other)) if other != id => {
                    // Heavy blobs budge less. Cancel motion towards us first: a pulse is a parry.
                    let vel = Vec2::from(body.linvel());
                    let incoming = vel.dot(dir).min(0.0);
                    body.set_linvel((vel - dir * incoming).into(), true);
                    let impulse = push * BASE_MASS.max(body.mass() * 0.5);
                    self.push(other, impulse);
                    let last_hit = Some((id, self.tick));
                    if let Some(blob) = self.blobs.get_mut(&other) {
                        blob.last_hit = last_hit;
                    }
                    let damage = stats.pulse_damage;
                    self.damage_blob(other, damage, Some(id), DamageKind::Pulse, dir);
                    let chill = Afflictions { slow: stats.pulse_chill, ..Default::default() };
                    self.afflict(other, chill, Some(id));
                }
                Some(Tag::Prop(prop)) => {
                    let impulse = push * body.mass().min(BASE_MASS * 3.0);
                    body.apply_impulse(impulse.into(), true);
                    if let Some(prop) = self.props.get_mut(&prop) {
                        prop.touched_by = Some((id, self.tick));
                    }
                    self.damage_prop(prop, stats.pulse_damage * stats.wreck, Some(id));
                }
                _ => {}
            }
        }

        let reach = stats.pulse_radius;
        let near: Vec<(BulletId, Vec2)> = self
            .bullets
            .iter()
            .filter(|(_, b)| b.owner != id && b.pos.distance(pos) < reach + b.radius)
            .map(|(&i, b)| {
                // Mostly back where it came from.
                let back = -b.vel.normalize_or(Vec2::ZERO);
                let away = (b.pos - pos).normalize_or(Vec2::ZERO);
                (i, (back + away * 0.5).normalize_or(Vec2 { x: 0.0, y: -1.0 }))
            })
            .collect();
        let reflect =
            (stats.pulse_reflect > 0.0).then(|| (stats.pulse_reflect, Vec2::from_angle(aim)));
        for (bullet, away) in near {
            self.deflect_bullet(bullet, id, away, reflect);
        }

        if stats.molasses > 0.0 {
            let life = crate::ticks(stats.molasses);
            self.place_gadget(GadgetKind::Molasses, id, pos, stats.pulse_radius * 1.2, life, 0.0);
        }
        if stats.decoy > 0.0 {
            let life = crate::ticks(DECOY_SECONDS);
            self.place_gadget(GadgetKind::Decoy, id, pos, stats.radius, life, stats.decoy);
        }
        self.care(id, pos, stats.pulse_radius, stats.pulse_heal, stats.pulse_shield);
        if stats.pulse_tow > 0.0 {
            self.tow(id, pos, stats.pulse_tow);
        }
        if stats.pulse_crate {
            self.launch_crate(id, pos, Vec2::from_angle(aim), stats);
        }
    }

    /// Good things for oneself and, more so, for allies nearby.
    pub(super) fn care(&mut self, id: PlayerId, pos: Vec2, reach: f32, heal: f32, shield: f32) {
        if heal <= 0.0 && shield <= 0.0 {
            return;
        }
        let near = |other: &PlayerId| {
            *other == id
                || self.truce.allies(id, *other)
                    && self.blob_pos(*other).is_some_and(|p| p.distance(pos) < reach + 0.5)
        };
        let ids: Vec<PlayerId> = self.blobs.keys().copied().filter(near).collect();
        for other in ids {
            self.heal_blob(other, heal * if other == id { 1.0 } else { ALLY_CARE });
            if let Some(blob) = self.blobs.get_mut(&other).filter(|b| b.alive()) {
                blob.effects.raise_shield(shield, SHIELD_SECONDS);
            }
        }
    }

    /// Reels somebody in to the closest ally or loose thing.
    fn tow(&mut self, id: PlayerId, pos: Vec2, speed: f32) {
        let allies = self.blobs.keys().filter(|&&other| self.truce.allies(id, other));
        let allies = allies.filter(|other| self.blobs[other].alive());
        let places = allies.filter_map(|&other| self.blob_pos(other));
        let props = self.props.keys().filter_map(|&prop| self.prop_pos(prop));
        let far = |p: &Vec2| p.distance(pos);
        let close = places.chain(props).filter(|p| (TOW_RANGE.0..TOW_RANGE.1).contains(&far(p)));
        if let Some(to) = close.min_by(|a, b| far(a).total_cmp(&far(b))) {
            self.yank(id, to, speed);
        }
    }

    fn launch_crate(&mut self, id: PlayerId, pos: Vec2, dir: Vec2, stats: &Stats) {
        if self.predicting {
            return;
        }
        let half = 0.35;
        let at = pos + dir * (stats.radius + half * 1.45);
        let area = Cuboid::new(Vector::new(half, half));
        let pose = Pose::new(at.into(), 0.0);
        let filter = QueryFilter::exclude_dynamic();
        if self.world.intersect_shape(pose, &area, filter).next().is_some() {
            return;
        }
        let shape = crate::protocol::Shape::rect(half * 2.0, half * 2.0);
        let def = PropDef::new(PropKind::Crate, shape, at).density(1.3).hp(45.0);
        let prop = self.spawn_prop(def);
        if let Some(prop) = self.props.get_mut(&prop) {
            prop.touched_by = Some((id, self.tick));
            self.world.bodies[prop.body].set_linvel((dir * 21.0).into(), true);
        }
    }

    /// After the physics step: what is the blob touching?
    pub(super) fn sense_blob(&mut self, id: PlayerId) {
        let Some(pos) = self.blob_pos(id) else { return };
        let gravity = self.felt(id, pos, self.blobs[&id].stats.radius).gravity;
        let down = if gravity < 0.0 { -1.0 } else { 1.0 };
        let statics = &self.map.def.statics;
        let blob = self.blobs.get_mut(&id).expect("id from keys");
        let Some(handle) = blob.body else { return };
        let body = &self.world.bodies[handle];
        let collider = body.colliders()[0];
        let (mut touched, mut bumps) = (vec![], vec![]);
        let (mut grounded, mut wall) = (false, None);
        let mut ground_vel = Vec2::ZERO;
        let mut pushed = vec![];
        for pair in self.world.contact_pairs_with(collider) {
            let other = if pair.collider1 == collider { pair.collider2 } else { pair.collider1 };
            // Pairs of colliders removed since the step linger until the next one.
            let other_body = self.world.colliders.get(other).and_then(|c| c.parent());
            let tag = other_body.and_then(|b| Tag::unpack(self.world.bodies[b].user_data));
            let (Some(tag), Some(other_body)) = (tag, other_body) else { continue };
            for m in pair.manifolds().iter().filter(|m| !m.data.solver_contacts.is_empty()) {
                // Normal pointing out of the other body, towards the blob.
                let n =
                    Vec2::from(m.data.normal) * if pair.collider1 == collider { -1.0 } else { 1.0 };
                match tag {
                    Tag::Static(i) => touched.push(i),
                    Tag::Blob(other) => bumps.push((other, n)),
                    Tag::Prop(_) => {}
                }
                if n.y * down < -0.5 {
                    grounded = true;
                    let foot = Vec2::from(body.translation()) - n * blob.stats.radius;
                    // Only what moves on rails carries: a rolling barrel must not run away with
                    // whoever stands on it.
                    if let Tag::Static(i) = tag {
                        let ground = &self.world.bodies[other_body];
                        let belt = statics.get(i as usize).map_or(0.0, |s| s.belt);
                        ground_vel = ground.velocity_at_point(foot.into()).into();
                        ground_vel += Vec2 { x: -n.y, y: n.x } * belt;
                    }
                } else if n.x.abs() > 0.8 && matches!(tag, Tag::Static(_)) {
                    wall = Some(n.x.signum());
                }
                if let Tag::Prop(prop) = tag
                    && Vec2::from(body.linvel()).dot(n) < -1.5
                {
                    pushed.push(prop);
                }
            }
        }
        let fallen = blob.fall_speed;
        let mut slam = None;
        if grounded && !blob.grounded && blob.airborne > COYOTE_TICKS {
            let pos = Vec2::from(body.translation());
            let speed = blob.fall_speed.max(0.0);
            self.events.push(GameEvent::Landed { id, pos: pos.into(), speed: speed as u8 });
            if blob.slamming && blob.stats.slam_damage > 0.0 && speed > 9.0 {
                let power = (speed / 20.0).min(1.0);
                slam = Some(Explosion {
                    pos: pos + Vec2 { x: 0.0, y: blob.stats.radius * 0.6 },
                    radius: 2.0 + power,
                    damage: blob.stats.slam_damage * power,
                    force: 13.0 * power,
                    owner: Some(id),
                    spare: Some(id),
                    afflictions: Afflictions::default(),
                });
            }
        }
        if grounded {
            blob.slamming = false;
        }
        blob.grounded = grounded;
        blob.ground_vel = ground_vel;
        blob.wall = wall;
        blob.fall_speed = body.linvel().y * down;
        blob.last_pos = body.translation().into();
        if grounded && blob.jump_lockout == 0 {
            blob.airborne = 0;
            blob.air_jumps = blob.stats.air_jumps;
        } else {
            blob.airborne = blob.airborne.saturating_add(1);
        }
        for prop in pushed {
            if let Some(prop) = self.props.get_mut(&prop) {
                prop.touched_by = Some((id, self.tick));
            }
        }
        if let Some(slam) = slam {
            self.queue_explosion(0, slam);
        }
        for index in touched {
            self.disturb(index);
        }
        for (other, n) in bumps {
            self.bump(id, other, n, fallen, down);
        }
    }
    /// What cards make of running into somebody. `n` points from them to us.
    fn bump(&mut self, id: PlayerId, other: PlayerId, n: Vec2, fallen: f32, down: f32) {
        let tick = self.tick;
        let (Some(blob), Some(them)) = (self.blobs.get(&id), self.blobs.get(&other)) else {
            return;
        };
        if tick < blob.ram_from || !them.alive() {
            return;
        }
        let share = |v: f32, (lo, hi): (f32, f32)| ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
        let on_top = n.y * down < -0.5;
        let (stomp, ram, prickle) = (blob.stats.stomp, blob.stats.ram, blob.stats.prickle);
        // Only our own share of the speed counts, or being hit would hurt the other one.
        let speed = -blob.vel.dot(n);
        let hard = if speed > RAM_SPEED.0 { 0.3 + 0.7 * share(speed, RAM_SPEED) } else { 0.0 };
        let (damage, dir) = if stomp > 0.0 && on_top && fallen > STOMP_SPEED.0 {
            let Some(body) = blob.body else { return };
            let body = &mut self.world.bodies[body];
            let vel = Vector::new(body.linvel().x, -STOMP_BOUNCE * down);
            body.set_linvel(vel, true);
            let blob = self.blobs.get_mut(&id).expect("just seen");
            blob.launched();
            (stomp * (0.5 + 0.5 * share(fallen, STOMP_SPEED)), Vec2 { x: 0.0, y: down })
        } else if ram > 0.0 && hard > 0.0 {
            (ram * hard, -n)
        } else if prickle > 0.0 && !self.truce.allies(id, other) {
            (prickle, -n)
        } else {
            return;
        };
        self.blobs.get_mut(&id).expect("just seen").ram_from = tick + RAM_INTERVAL;
        self.push(other, (dir + Vec2 { x: 0.0, y: -0.35 }) * (9.0 * BASE_MASS));
        self.damage_blob(other, damage, Some(id), DamageKind::Ram, dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Clients only know health in whole points; it must not make a difference for anything they
    /// predict.
    #[test]
    fn rage_is_the_same_on_both_ends_of_the_wire() {
        for max_hp in [100.0, 77.0, 130.5] {
            let mut blob = Blob::new(Stats { rage: 0.5, max_hp, ..Default::default() });
            let mut raging = 0;
            for i in 1..(max_hp * 8.0) as u32 {
                blob.hp = i as f32 / 8.0;
                let here = blob.raging();
                raging += here as u32;
                blob.hp = blob.hp.ceil();
                assert_eq!(blob.raging(), here, "{} of {max_hp}", i as f32 / 8.0);
            }
            assert!(raging > 100);
        }
    }
}
