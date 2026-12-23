//! Movement by trial and error: a handful of candidate manoeuvres are played out with a rough
//! copy of the blob physics, and the one that ends best is carried out. That handles gaps, moving
//! platforms, wall jumps, hazards and incoming bullets without any map-specific knowledge.

use super::arena::{Arena, Solid};
use crate::Vec2;
use crate::math::vec2;
use crate::protocol::*;
use crate::sim::GRAVITY;
use crate::stats::Stats;

const STEP: f32 = 1.0 / 30.0;
const HORIZON: f32 = 1.3;
/// Roughly what the simulation does.
const GROUND_ACCEL: f32 = 80.0;
const AIR_ACCEL: f32 = 46.0;
const FAST_FALL_ACCEL: f32 = 55.0;
const WALL_SLIDE_SPEED: f32 = 3.5;
const GLIDE_SPEED: f32 = 3.0;
const BUOYANCY: f32 = 1.3;
const WATER_DRAG: f32 = 3.0;
/// Share under water from which one can jump again and again.
const SWIM_DEPTH: f32 = 0.35;

/// A manoeuvre. Times are in seconds from its start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    pub axis: f32,
    /// Direction from `turn_at` on.
    pub then: f32,
    pub turn_at: f32,
    pub jump_at: Option<f32>,
    /// Keep jumping off floors and walls, and in the air when falling.
    pub hop: bool,
    /// Drop through one-way platforms.
    pub down: bool,
}

impl Plan {
    pub const STAY: Plan =
        Plan { axis: 0.0, then: 0.0, turn_at: 9.0, jump_at: None, hop: false, down: false };

    pub fn axis_at(&self, t: f32) -> f32 {
        if t < self.turn_at { self.axis } else { self.then }
    }

    /// Whether to press jump between `t` and `t + dt`.
    pub fn jumps(&self, t: f32, dt: f32, body: &Body) -> bool {
        let timed = self.jump_at.is_some_and(|at| at >= t && at < t + dt);
        let wall_ahead = body.wall.is_some_and(|away| away * self.axis_at(t) <= 0.0);
        let falling = body.air_jumps > 0 && body.vel.y > 3.0;
        let swimming = body.water > SWIM_DEPTH && body.vel.y > -2.0;
        let climbing = wall_ahead && body.vel.y > -4.0;
        timed || (self.hop && (body.grounded || climbing || falling || swimming))
    }

    pub fn candidates() -> impl Iterator<Item = Plan> {
        let mut plans = vec![Plan::STAY, Plan { jump_at: Some(0.0), ..Plan::STAY }];
        for axis in [-1.0, 1.0] {
            let run = Plan { axis, then: axis, ..Plan::STAY };
            plans.extend([
                run,
                Plan { jump_at: Some(0.0), ..run },
                Plan { jump_at: Some(0.25), ..run },
                Plan { hop: true, ..run },
                Plan { jump_at: Some(0.0), then: -axis, turn_at: 0.35, ..run },
                Plan { then: -axis, turn_at: 0.3, ..run },
                Plan { then: 0.0, turn_at: 0.2, ..run },
            ]);
        }
        for axis in [-1.0, 0.0, 1.0] {
            plans.push(Plan { axis, then: axis, down: true, ..Plan::STAY });
        }
        plans.into_iter()
    }
}

/// The parts of a blob that matter for moving.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub pos: Vec2,
    pub vel: Vec2,
    pub radius: f32,
    pub gravity: f32,
    pub speed: f32,
    pub jump_speed: f32,
    pub glide: bool,
    pub max_air_jumps: u8,
    pub air_jumps: u8,
    pub grounded: bool,
    /// Direction away from the wall being touched.
    pub wall: Option<f32>,
    /// Share under water.
    pub water: f32,
    /// Seconds since it went off the side of the arena.
    pub astray: f32,
}

impl Body {
    pub fn new(state: &PlayerState, stats: &Stats, air_jumps: u8, wall: Option<f32>) -> Self {
        Self {
            pos: state.pos.get(),
            vel: state.vel.get(),
            radius: stats.radius,
            gravity: GRAVITY * stats.gravity_scale,
            speed: stats.speed,
            jump_speed: stats.jump_speed,
            glide: stats.glide,
            max_air_jumps: stats.air_jumps,
            air_jumps,
            grounded: state.flags.contains(PlayerFlags::GROUNDED),
            wall,
            water: 0.0,
            astray: 0.0,
        }
    }

    fn step(&mut self, arena: &Arena, t: f32, axis: f32, jump: bool, down: bool) {
        let around = arena.ambience(self.pos, self.radius, t);
        self.water = around.water;
        let fall = if around.gravity < 0.0 { -1.0 } else { 1.0 };
        let speed = self.speed * (1.0 - 0.25 * self.water);
        let accel = if self.grounded { GROUND_ACCEL } else { AIR_ACCEL };
        let overspeed = axis * self.vel.x > 0.0 && self.vel.x.abs() > speed;
        if !overspeed && (axis != 0.0 || self.grounded) {
            let want = axis * speed - self.vel.x;
            self.vel.x += want.clamp(-accel * STEP, accel * STEP);
        }
        if jump {
            let mut power = self.jump_speed;
            let can = if self.grounded {
                true
            } else if self.water > SWIM_DEPTH {
                power *= 0.8;
                true
            } else if let Some(away) = self.wall {
                self.vel.x = away * self.speed;
                true
            } else if self.air_jumps > 0 {
                self.air_jumps -= 1;
                true
            } else {
                false
            };
            if can {
                self.vel.y = fall * (self.vel.y * fall).min(-power);
            }
        }
        self.vel.y += self.gravity * around.gravity * (1.0 - BUOYANCY * self.water) * STEP;
        self.vel += around.push * STEP;
        self.vel = self.vel * (1.0 - WATER_DRAG * self.water * STEP);
        if !self.grounded {
            let sliding = self.wall.is_some_and(|away| axis * away < -0.3);
            if self.glide {
                self.vel.y = self.vel.y.min(GLIDE_SPEED);
            } else if down {
                self.vel.y += FAST_FALL_ACCEL * STEP;
            } else if sliding {
                self.vel.y = self.vel.y.min(WALL_SLIDE_SPEED);
            }
        }
        (self.grounded, self.wall) = (false, None);

        // Small enough steps not to skip through a thin platform.
        let parts = (self.vel.length() * STEP / 0.35).ceil().clamp(1.0, 5.0);
        let def = &arena.map.def;
        let machines = def.bounce_pads.len() + 2 * def.portals.len();
        arena.charge(8 + (parts as usize * machines + def.cannons.len()) as u64);
        for _ in 0..parts as u32 {
            let dt = STEP / parts;
            self.pos += self.vel * dt;
            let (mut pos, mut vel) = (self.pos, self.vel);
            let (radius, mut grounded, mut wall) = (self.radius, false, None);
            arena.each_touch(self.pos, t, radius, |touch, solid: &Solid| {
                let into = (vel - solid.vel).dot(touch.normal);
                if solid.one_way {
                    // Solid only for those who come from above and want to.
                    let above = touch.normal.y < -0.7 && touch.dist > radius * 0.3;
                    if down || !above || into > 0.0 {
                        return;
                    }
                }
                pos += touch.normal * (radius - touch.dist);
                if into < 0.0 {
                    vel = vel - touch.normal * into;
                }
                if touch.normal.y * fall < -0.5 {
                    grounded = true;
                    pos.x -= touch.normal.y * solid.belt * dt;
                } else if touch.normal.x.abs() > 0.8 && !solid.prop {
                    wall = Some(touch.normal.x.signum());
                }
            });
            (self.pos, self.vel) = (pos, vel);
            self.grounded |= grounded;
            self.wall = wall.or(self.wall);
            // Finding out about the frame of a machine takes a while, so not without need.
            let close = |pos: Vec2, at: Vec2, half: Vec2| {
                let (d, reach) = (pos - at, half + vec2(radius, radius) * 1.01);
                d.dot(d) <= reach.dot(reach)
            };
            for (portal, end) in def.portals.iter().flat_map(|p| [(p, 0), (p, 1)]) {
                let (here, there) = (portal.ends[end], portal.ends[1 - end]);
                if !close(self.pos, here.pos, vec2(0.1, portal.half)) {
                    continue;
                }
                let d = (self.pos - here.pos).rotated(-here.facing);
                let inwards = self.vel.dot(Vec2::from_angle(here.facing)) < 0.0;
                if inwards && d.x.abs() < radius + 0.1 && d.y.abs() < portal.half {
                    let out = Vec2::from_angle(there.facing);
                    self.vel = portal.turn(end, self.vel);
                    self.vel += out * (6.0 - self.vel.dot(out)).max(0.0);
                    self.pos = there.pos + out * (radius + 0.15);
                }
            }
            for pad in &def.bounce_pads {
                if !close(self.pos, pad.pos, pad.half) {
                    continue;
                }
                let d = (self.pos - pad.pos).rotated(-pad.rot);
                let near = d.x.abs() < pad.half.x + radius && d.y.abs() < pad.half.y + radius;
                let power = pad.launch.length();
                let up = pad.launch.normalize_or(vec2(0.0, -1.0));
                if near && self.vel.dot(up) <= power * 0.6 {
                    self.vel = pad.launch;
                }
            }
        }
        let now = arena.map.time_at(arena.tick as f64) + t;
        for cannon in &def.cannons {
            if self.pos.distance(cannon.pos) >= CannonDef::REACH {
                continue;
            }
            let left = (1.0 - cannon.charge_at(now)) * cannon.period;
            let out = Vec2::from_angle(cannon.facing_at(now + left));
            let leaving = self.vel.length() > cannon.power * 0.6;
            if !leaving {
                // As if there were no wait.
                (self.pos, self.vel) = (cannon.pos + out * CannonDef::REACH, out * cannon.power);
                self.grounded = false;
            }
        }
        if self.grounded {
            self.air_jumps = self.max_air_jumps;
        }
    }
}

/// A bullet worth dodging.
pub struct Threat {
    pub pos: Vec2,
    pub vel: Vec2,
    pub radius: f32,
}

pub struct Outcome {
    /// Dangers met along the way; about 100 is as bad as dying.
    pub cost: f32,
    pub end: Body,
    /// Left the arena or landed in a hazard.
    pub doomed: bool,
}

/// Plays out a plan. `age` is how long ago it was started; `dodge` (0..=1) is how much bullets
/// matter. Gives up when the arena's work is [`spent`](Arena::spent).
pub fn play_out(
    arena: &Arena,
    mut body: Body,
    plan: &Plan,
    age: f32,
    threats: &[Threat],
    dodge: f32,
) -> Outcome {
    let (mut cost, mut t) = (0.0, 0.0);
    let mut hit = 0u32;
    let (mut lockout, mut doomed) = (0.0, false);
    while t < HORIZON && !arena.spent() {
        let jump = lockout <= 0.0 && plan.jumps(age + t, STEP, &body);
        lockout = if jump { 0.15 } else { lockout - STEP };
        body.step(arena, t, plan.axis_at(age + t), jump, plan.down && age + t < 0.3);
        t += STEP;
        body.astray = if arena.map.def.astray(body.pos) { body.astray + STEP } else { 0.0 };
        if arena.map.def.is_out(body.pos) || body.astray > MapDef::SIDE_SECONDS {
            // The later, the more chances to think of something else.
            cost += 150.0 - 40.0 * t;
            doomed = true;
            break;
        }
        if arena.in_hazard(body.pos, t, body.radius + 0.1) {
            cost += 60.0 - 30.0 * t;
            doomed = true;
            break;
        }
        let outside = arena.outside(body.pos, 0.1);
        if outside > 0.0 {
            cost += (1.0 + outside) * 0.6;
        }
        if dodge > 0.0 {
            for (i, b) in threats.iter().enumerate().take(32) {
                let near = (b.pos + b.vel * t).distance(body.pos) < b.radius + body.radius + 0.25;
                if near && hit & (1 << i) == 0 {
                    hit |= 1 << i;
                    cost += 14.0 * dodge;
                }
            }
        }
    }
    if !doomed && !body.grounded {
        // Still in the air: is there anything to land on, here or a little further along?
        let ahead = body.pos + vec2(body.vel.x * 0.3, 0.0);
        if arena.floor_below(body.pos, body.radius).is_none() {
            cost += if arena.floor_below(ahead, body.radius).is_none() { 35.0 } else { 8.0 };
        }
    }
    Outcome { cost, end: body, doomed }
}
