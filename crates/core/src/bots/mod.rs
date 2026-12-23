//! Bot players. A bot looks at the same state a client gets and answers with the same
//! [`InputFrame`] a human would send. Everything it does follows from its [`Stats`], so it copes
//! with whatever cards it owns.
//!
//! * `arena` - the level as distance fields: what is in the way, what hurts.
//! * `nav` - rough path distances.
//! * `planner` - choosing a manoeuvre by playing out candidates.
//! * this file - targets, aiming, shooting, pulsing, and the imperfections that make bots human.
//! * `cards` - which card to take.
//! * `hill` - where the hill could be.
//! * [`Autopilot`] - a bot at the far end of a connection.

mod arena;
mod autopilot;
mod cards;
mod hill;
mod nav;
mod planner;

pub use crate::protocol::BotLevel;
pub use arena::{Arena, Brief, THINKING};
pub use autopilot::Autopilot;
pub use cards::choose_card;
pub use hill::hill_spots;
pub use nav::Grid;

use crate::math::{lerp_angle, vec2};
use crate::protocol::*;
use crate::sim::GRAVITY;
use crate::stats::Stats;
use crate::{DT, Vec2, ticks};
use arena::Shot;
use nav::Nav;
use planner::{Body, Outcome, Plan, Threat, play_out};
use rand::{RngExt, SeedableRng, rngs::StdRng};
use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};

pub const BOT_NAMES: &[&str] = &[
    "Dumpling",
    "Pudding",
    "Gnocchi",
    "Mochi",
    "Meatball",
    "Profiterole",
    "Falafel",
    "Truffle",
    "Sir Bounce",
    "Wobbles",
    "Kaboomba",
    "Lumpy Dave",
    "Professor Splat",
    "Gumdrop",
    "Tater",
    "Blobert",
    "Miss Fire",
    "Squishy Joe",
    "Rollo",
    "Bonkers",
    "Turnip",
    "Crumpet",
    "Doomball",
    "Waffles",
    "Sgt. Jelly",
    "Pickle",
    "Oopsie",
    "Big Marble",
];

struct Skill {
    /// Ticks before it notices what others do.
    reaction: usize,
    /// Typical aiming error, radians.
    wobble: f32,
    /// Aim turning speed, rad/s.
    turn: f32,
    /// Ticks between changes of plan.
    replan: u32,
    /// Willingness to dodge and chance to deflect, 0..=1.
    dodge: f32,
    deflect: f32,
    /// Longest pause between bursts, seconds.
    pause: f32,
    /// Willingness to shove people, on top of what the persona likes, 0..=1.
    shove: f32,
}

impl BotLevel {
    fn skill(self) -> Skill {
        match self {
            BotLevel::Beginner => Skill {
                reaction: 32,
                wobble: 0.3,
                turn: 3.0,
                replan: 26,
                dodge: 0.0,
                deflect: 0.0,
                pause: 2.5,
                shove: 0.1,
            },
            BotLevel::Easy => Skill {
                reaction: 20,
                wobble: 0.17,
                turn: 5.0,
                replan: 16,
                dodge: 0.15,
                deflect: 0.12,
                pause: 1.4,
                shove: 1.0,
            },
            BotLevel::Medium => Skill {
                reaction: 13,
                wobble: 0.085,
                turn: 9.0,
                replan: 11,
                dodge: 0.55,
                deflect: 0.4,
                pause: 0.7,
                shove: 1.0,
            },
            BotLevel::Hard => Skill {
                reaction: 8,
                wobble: 0.035,
                turn: 16.0,
                replan: 7,
                dodge: 1.0,
                deflect: 0.75,
                pause: 0.25,
                shove: 1.0,
            },
            BotLevel::Expert => Skill {
                reaction: 5,
                wobble: 0.012,
                turn: 26.0,
                replan: 5,
                dodge: 1.0,
                deflect: 0.95,
                pause: 0.05,
                shove: 1.0,
            },
        }
    }
}

/// Style, independent of skill.
#[derive(Clone, Copy, Debug)]
struct Persona {
    /// Multiplies the preferred fighting distance.
    range: f32,
    /// Bonus for manoeuvres with jumps in them.
    bounce: f32,
    /// Chance to use a ready pulse on somebody close, per opportunity.
    shove: f32,
    /// How often it looks for ricochets when there is no direct shot.
    tricks: f32,
}

const PERSONAS: [Persona; 5] = [
    // all-rounder
    Persona { range: 1.0, bounce: 0.5, shove: 0.5, tricks: 0.5 },
    // brawler
    Persona { range: 0.45, bounce: 0.3, shove: 1.0, tricks: 0.2 },
    // sniper
    Persona { range: 1.5, bounce: 0.1, shove: 0.6, tricks: 0.5 },
    // flea
    Persona { range: 0.8, bounce: 2.0, shove: 0.4, tricks: 0.3 },
    // trickster
    Persona { range: 1.1, bounce: 0.6, shove: 0.7, tricks: 1.0 },
];

pub struct Bot {
    level: BotLevel,
    persona: Persona,
    rng: StdRng,
    seq: u32,

    target: Option<PlayerId>,
    retarget_at: Tick,
    /// What the target did recently; the oldest entry is what the bot reacts to.
    seen: VecDeque<(Vec2, Vec2)>,
    /// Whether the last check found a free line of fire, and since when.
    clear: Option<Tick>,

    nav: Option<Nav>,
    goal: Vec2,
    /// Where to drift to while there is nothing better to do, until when.
    wander: (Vec2, Tick),
    /// Where the bot last made progress, and when.
    progress: (Vec2, Tick),
    plan: Plan,
    planned_at: Tick,
    replan_at: Tick,
    /// The candidate to go on with, if there was no time for all of them.
    undecided: usize,
    jump_held: bool,
    /// Holding jump, but only to fall slowly.
    gliding: bool,
    /// Let go of the glider in order to jump.
    jump_next: bool,
    air_jumps: u8,
    /// When it went off the side of the arena.
    astray: Option<Tick>,

    aim: f32,
    /// Slowly wandering aiming error, radians.
    error: f32,
    /// A ricochet to take instead of a direct shot, until when.
    trick: Option<(f32, Tick)>,
    burst: u32,
    hold_fire_until: Tick,
    /// Bullets it has already decided about.
    judged: VecDeque<BulletId>,
    shove_at: Tick,
}

impl Bot {
    pub fn new(seed: u64, level: BotLevel) -> Self {
        let mut rng = StdRng::seed_from_u64(seed);
        let persona = PERSONAS[rng.random_range(0..PERSONAS.len())];
        Self {
            level,
            persona,
            rng,
            seq: 0,
            target: None,
            retarget_at: 0,
            seen: VecDeque::new(),
            clear: None,
            nav: None,
            goal: Vec2::ZERO,
            wander: (Vec2::ZERO, 0),
            progress: (Vec2::ZERO, 0),
            plan: Plan::STAY,
            planned_at: 0,
            replan_at: 0,
            undecided: 0,
            jump_held: false,
            gliding: false,
            jump_next: false,
            air_jumps: 0,
            astray: None,
            aim: 0.0,
            error: 0.0,
            trick: None,
            burst: 0,
            hold_fire_until: 0,
            judged: VecDeque::new(),
            shove_at: 0,
        }
    }

    pub fn level(&self) -> BotLevel {
        self.level
    }
    pub fn set_level(&mut self, level: BotLevel) {
        self.level = level;
    }

    /// Decides what to do on this tick. `stats` are the bot's own.
    pub fn think(&mut self, arena: &Arena, me: PlayerId, stats: &Stats) -> InputFrame {
        self.seq += 1;
        let Some(state) = arena.player(me).filter(|s| s.alive()).copied() else {
            self.forget();
            return InputFrame::new(self.seq, 0.0, Vec2::ZERO, Buttons::empty());
        };
        if self.nav.as_ref().is_none_or(|n| !n.fits(arena)) {
            self.forget();
            self.nav = Some(Nav::new(arena));
        }
        let skill = self.level.skill();
        let pos = state.pos.get();
        if state.flags.contains(PlayerFlags::GROUNDED) {
            self.air_jumps = stats.air_jumps;
        }

        self.pick_target(arena, &state);
        self.watch_target(arena, skill.reaction);
        let mut buttons = Buttons::empty();
        buttons.set(Buttons::FIRE, self.shoot(arena, &state, stats, &skill));
        buttons.set(Buttons::RELOAD, self.wants_reload(arena.tick, &state));

        let mut body = Body::new(&state, stats, self.air_jumps, wall_beside(arena, &state));
        body.water = arena.ambience(pos, stats.radius, 0.0).water;
        let since = arena.map.def.astray(pos).then(|| self.astray.unwrap_or(arena.tick));
        self.astray = since;
        body.astray = since.map_or(0.0, |t| arena.tick.saturating_sub(t) as f32 * DT);
        let threats = threats(arena, me, pos);
        let doomed = self.steer(arena, me, &body, &threats, stats, &skill);
        let t = self.plan_age(arena.tick);
        let wants_jump = self.plan.jumps(t, DT, &body);
        // Jumping takes a new press, so let go of the glider for a tick first.
        let release = wants_jump && self.gliding;
        let jump = (wants_jump || self.jump_next) && !self.jump_held && !self.gliding;
        self.jump_next = release;
        if jump && !body.grounded && body.wall.is_none() {
            self.air_jumps = self.air_jumps.saturating_sub(1);
        }
        self.jump_held = jump;
        buttons.set(Buttons::JUMP, jump);
        buttons.set(Buttons::DOWN, self.plan.down && t < 0.3);
        buttons.set(Buttons::PULSE, self.pulse(arena, &state, stats, &skill, doomed));

        let slam = stats.slam_damage > 0.0 && !body.grounded && self.above_target(arena, pos);
        buttons.set(Buttons::DOWN, slam || buttons.contains(Buttons::DOWN));
        let falling = !body.grounded && body.vel.y > 1.0;
        self.gliding = stats.glide && falling && !slam && !release && !jump;
        buttons.set(Buttons::JUMP, jump || self.gliding);

        let aim = pos + Vec2::from_angle(self.aim) * 8.0;
        InputFrame::new(self.seq, self.plan.axis_at(t), aim, buttons)
    }

    fn plan_age(&self, tick: Tick) -> f32 {
        (tick - self.planned_at) as f32 * DT
    }

    /// New life, new map: old plans and grudges do not apply.
    fn forget(&mut self) {
        self.target = None;
        self.retarget_at = 0;
        self.seen.clear();
        self.clear = None;
        self.trick = None;
        self.wander.1 = 0;
        self.progress.1 = 0;
        self.plan = Plan::STAY;
        self.replan_at = 0;
        self.undecided = 0;
        self.astray = None;
        self.jump_held = false;
        (self.gliding, self.jump_next) = (false, false);
        self.judged.clear();
    }

    // ---------------------------------------------------------------- perception

    fn pick_target(&mut self, arena: &Arena, state: &PlayerState) {
        let alive = |id| arena.player(id).is_some_and(|p| p.alive());
        if arena.tick < self.retarget_at && self.target.is_some_and(alive) {
            return;
        }
        self.retarget_at = arena.tick + self.rng.random_range(40..100);
        let pos = state.pos.get();
        let brief = &arena.brief;
        let carrying = brief.bomb == Some(state.id);
        let mut best: Option<(f32, PlayerId)> = None;
        let others = arena.players.iter().filter(|p| p.alive() && p.id != state.id);
        for p in others.filter(|p| !brief.allies(p.id, state.id)) {
            let at = p.pos.get();
            let mut cost = pos.distance(at);
            cost += if arena.clear(pos, at, 0.1) { 0.0 } else { 7.0 };
            if carrying {
                // Whoever is easiest to catch.
                if best.is_none_or(|(c, _)| cost < c) {
                    best = Some((cost, p.id));
                }
                continue;
            }
            cost += 4.0 * p.hp as f32 / p.max_hp.max(1) as f32;
            cost -= if brief.bomb == Some(p.id) { 12.0 } else { 0.0 };
            cost -= if brief.hill.is_some_and(|h| h.contains(at)) { 6.0 } else { 0.0 };
            cost += if p.flags.contains(PlayerFlags::SPAWN_SHIELD) { 8.0 } else { 0.0 };
            cost -= if self.target == Some(p.id) { 2.0 } else { 0.0 };
            cost += self.rng.random_range(0.0..4.0);
            if best.is_none_or(|(c, _)| cost < c) {
                best = Some((cost, p.id));
            }
        }
        let target = best.map(|(_, id)| id);
        if target != self.target {
            self.target = target;
            self.seen.clear();
            self.clear = None;
            self.trick = None;
        }
    }

    fn watch_target(&mut self, arena: &Arena, reaction: usize) {
        if let Some(p) = self.target.and_then(|id| arena.player(id)).filter(|p| p.alive()) {
            self.seen.push_back((p.pos.get(), p.vel.get()));
            while self.seen.len() > reaction {
                self.seen.pop_front();
            }
        }
    }

    /// Where the bot believes its target is now: what it saw a moment ago, extrapolated.
    fn believed_target(&self) -> Option<(Vec2, Vec2)> {
        self.target?;
        let &(pos, vel) = self.seen.front()?;
        Some((pos + vel * ((self.seen.len() - 1) as f32 * DT), vel))
    }

    /// High enough above somebody to land on them with a bang.
    fn above_target(&self, arena: &Arena, pos: Vec2) -> bool {
        self.believed_target().is_some_and(|(at, _)| {
            let d = at - pos;
            d.x.abs() < 1.8 && d.y > 2.0 && arena.floor_below(pos, 0.5).is_some()
        })
    }

    // ---------------------------------------------------------------- shooting

    fn shoot(&mut self, arena: &Arena, state: &PlayerState, stats: &Stats, skill: &Skill) -> bool {
        // The error wanders around zero, reaching about `wobble`.
        let kick = self.rng.random_range(-1.0..1.0f32) * skill.wobble * 0.35;
        self.error = self.error * 0.965 + kick;

        let pos = state.pos.get();
        let Some((target, target_vel)) = self.believed_target() else {
            // Nobody around: look where we are going.
            let ahead = vec2(self.plan.axis_at(self.plan_age(arena.tick)), -0.1);
            self.turn_to(ahead.normalize_or(Vec2::from_angle(self.aim)).angle(), skill.turn * 0.3);
            return false;
        };
        let target_radius =
            self.target.and_then(|id| arena.player(id)).map_or(0.5, |p| p.radius.get().max(0.2));
        let mut shot = Shot {
            from: pos,
            angle: 0.0,
            speed: stats.bullet_speed.max(1.0),
            gravity: GRAVITY * stats.bullet_gravity,
            drag: stats.bullet_drag,
            radius: stats.bullet_radius,
            bounces: stats.bounces,
            max_time: stats.bullet_lifetime.min(1.6),
        };
        // Blasts and guided bullets do not have to be exact.
        let slack = 0.25 + stats.explosive_radius * 0.35 + stats.homing * 0.12;
        shot.angle = lead(&shot, target, target_vel, arena);

        // Lines of fire are checked now and then, not constantly.
        if self.seq.is_multiple_of(8) && !arena.spent() {
            let direct = arena.trace_shot(&Shot { bounces: 0, ..shot }, target, target_vel, 0.4);
            if arena.spent() {
                // That says nothing.
            } else if direct.miss <= slack {
                self.clear = self.clear.or(Some(arena.tick));
                self.trick = None;
            } else {
                self.clear = None;
                if self.trick.is_none() && self.rng.random_bool(self.persona.tricks as f64) {
                    self.trick = self.find_ricochet(arena, &shot, target, target_vel);
                }
            }
        }
        if self.trick.is_some_and(|(_, until)| arena.tick >= until) {
            self.trick = None;
        }

        let ideal = self.trick.map_or(shot.angle, |(angle, _)| angle);
        self.turn_to(ideal + self.error, skill.turn);
        if self.clear.is_none() && self.trick.is_none() {
            return false;
        }
        // With the bomb in hand, pushing people away is the last thing to do.
        if arena.brief.bomb == Some(state.id) || self.ally_in_line(arena, state, target) {
            return false;
        }

        // Shoot when roughly on target; wide guns and near targets are forgiving.
        let distance = pos.distance(target).max(0.5);
        let window =
            (target_radius + stats.bullet_radius + slack - 0.25) / distance + stats.spread * 0.7;
        let on_target = angle_between(self.aim, ideal) < window.max(0.03) + skill.wobble * 0.7;
        let noticed = self.trick.is_some()
            || self.clear.is_some_and(|since| arena.tick - since >= skill.reaction as u32);
        let too_close =
            distance < stats.explosive_radius + stats.radius && stats.explosive_radius > 0.0;
        if !on_target || !noticed || too_close || arena.tick < self.hold_fire_until {
            return false;
        }
        if state.ammo > 0 && state.reload.is_zero() {
            // Shoot in bursts: hold the trigger for a few shots, then let go for a moment.
            let shot_ticks = ticks(stats.fire_interval).max(1);
            if self.burst == 0 {
                self.burst = self.rng.random_range(1..=4) * shot_ticks;
            }
            self.burst -= 1;
            if self.burst == 0 {
                let pause = self.rng.random_range(0.15..1.0) * skill.pause;
                self.hold_fire_until = arena.tick + ticks(pause);
            }
        }
        true
    }

    /// Whether the bullet would be wasted on a team-mate, or worse.
    fn ally_in_line(&self, arena: &Arena, state: &PlayerState, target: Vec2) -> bool {
        let from = state.pos.get();
        let dir = Vec2::from_angle(self.aim);
        let reach = from.distance(target);
        let mates = arena.players.iter().filter(|p| p.alive());
        mates.filter(|p| arena.brief.allies(p.id, state.id)).any(|p| {
            let d = p.pos.get() - from;
            let along = d.dot(dir);
            let aside = (d - dir * along).length();
            along > 0.0 && along < reach && aside < p.radius.get() + 0.2
        })
    }

    fn turn_to(&mut self, angle: f32, speed: f32) {
        let off = angle_between(self.aim, angle);
        let share = if off > 1e-4 { (speed * DT / off).min(1.0) } else { 1.0 };
        self.aim = lerp_angle(self.aim, angle, share).rem_euclid(TAU);
    }

    /// Tries a few random directions for one that reaches the target around corners.
    fn find_ricochet(
        &mut self,
        arena: &Arena,
        shot: &Shot,
        target: Vec2,
        target_vel: Vec2,
    ) -> Option<(f32, Tick)> {
        if shot.bounces == 0 {
            return None;
        }
        (0..5).find_map(|_| {
            let angle = self.rng.random_range(0.0..TAU);
            let trace = arena.trace_shot(&Shot { angle, ..*shot }, target, target_vel, 0.4);
            (trace.miss <= 0.0 && trace.time < 1.2).then(|| (angle, arena.tick + ticks(0.6)))
        })
    }

    fn wants_reload(&mut self, tick: Tick, state: &PlayerState) -> bool {
        let spent = 1.0 - state.ammo as f32 / state.max_ammo.max(1) as f32;
        let idle = self.clear.is_none() && self.trick.is_none();
        // One tick is enough, and only in a lull.
        idle && state.reload.is_zero() && spent >= 0.5 && tick.is_multiple_of(45)
    }

    // ---------------------------------------------------------------- pulse

    fn pulse(
        &mut self,
        arena: &Arena,
        state: &PlayerState,
        stats: &Stats,
        skill: &Skill,
        doomed: bool,
    ) -> bool {
        if !state.pulse_cooldown.is_zero() {
            return false;
        }
        if doomed && stats.pulse_dash > 0.0 {
            // Dash for safety: up, and towards the middle.
            let inwards = -state.pos.get().x.signum() * 0.6;
            self.aim = vec2(inwards, -1.0).angle();
            return true;
        }
        let (pos, vel) = (state.pos.get(), state.vel.get());
        let brief = &arena.brief;
        for b in arena.bullets.iter().filter(|b| b.owner != state.id && !brief.trusts(b, state.id))
        {
            let (d, v) = (b.pos.get() - pos, b.vel.get() - vel);
            let eta = -d.dot(v) / v.dot(v).max(1.0);
            let miss = (d + v * eta).length() - stats.radius - b.radius.get();
            let due = eta > 0.0 && eta < 0.16 && d.length() < stats.pulse_radius * 0.95;
            if due && miss < 0.1 && !self.judged.contains(&b.id) {
                self.judged.push_back(b.id);
                if self.judged.len() > 32 {
                    self.judged.pop_front();
                }
                if self.rng.random_bool(skill.deflect as f64) {
                    return true;
                }
            }
        }
        // Shove somebody who is close, gladly if it sends them over an edge.
        if arena.tick < self.shove_at {
            return false;
        }
        self.shove_at = arena.tick + self.rng.random_range(8..20);
        if stats.pulse_dash > 0.0 {
            // It will carry us along, so only if there is something to land on.
            let end = pos + Vec2::from_angle(self.aim) * (stats.pulse_dash * 0.25);
            if arena.floor_below(end, stats.radius).is_none() || arena.outside(end, 0.0) > 0.0 {
                return false;
            }
        }
        if stats.pulse_crate && self.clear.is_some() && self.rng.random_bool(0.3) {
            return true; // a crate in the face
        }
        let foes = arena.players.iter().filter(|p| p.alive() && p.id != state.id);
        let near = foes.filter(|p| !brief.allies(p.id, state.id)).find(|p| {
            p.pos.get().distance(pos) < stats.pulse_radius * 0.75 + p.radius.get()
                && arena.clear(pos, p.pos.get(), 0.05)
        });
        let Some(victim) = near else { return false };
        if brief.bomb == Some(state.id) {
            return stats.pulse_pull; // come here!
        }
        if brief.bomb == Some(victim.id) && !stats.pulse_pull {
            return self.rng.random_bool(skill.deflect.max(0.2) as f64);
        }
        let away = (victim.pos.get() - pos).normalize_or(vec2(0.0, -1.0))
            * if stats.pulse_pull { -1.0 } else { 1.0 };
        let lands = victim.pos.get() + away * (stats.pulse_strength * 0.3);
        let deadly = arena.map.def.astray(lands) || arena.floor_below(lands, 0.4).is_none();
        let on_hill = brief.hill.is_some_and(|h| h.contains(victim.pos.get()));
        let chance = self.persona.shove * if deadly || on_hill { 1.0 } else { 0.35 };
        let chance = chance * skill.shove;
        self.rng.random_bool(chance.clamp(0.0, 1.0) as f64)
    }

    // ---------------------------------------------------------------- movement

    /// Picks a manoeuvre when it is time to. Returns whether even the best one looks fatal. If the
    /// others have left no time for all of the candidates, the rest follows on the next tick.
    fn steer(
        &mut self,
        arena: &Arena,
        me: PlayerId,
        body: &Body,
        threats: &[Threat],
        stats: &Stats,
        skill: &Skill,
    ) -> bool {
        if arena.tick < self.replan_at || arena.spent() {
            return false;
        }
        self.replan_at = arena.tick + skill.replan + self.rng.random_range(0..3);
        self.choose_goal(arena, body.pos);
        let fight = self.believed_target().filter(|_| arena.tick >= self.wander.1);
        let range = preferred_range(stats) * self.persona.range;
        // Closer than this, `shoot` holds back because of our own explosions.
        let blast = if stats.explosive_radius > 0.0 {
            stats.explosive_radius + stats.radius + 0.1
        } else {
            0.0
        };
        let range = range.clamp((blast + 0.6).max(2.0), 13.0);
        let aims = Aims { blast, ..Aims::new(arena, me, fight, range) };

        let start = play_out(arena, *body, &self.plan, self.plan_age(arena.tick), threats, 1.0);
        let mut best = (self.judge(arena, &start, body, &aims, &self.plan) - 1.5, None);
        let mut doomed = start.doomed;
        let first = std::mem::take(&mut self.undecided);
        for (i, plan) in Plan::candidates().enumerate().skip(first) {
            let outcome = play_out(arena, *body, &plan, 0.0, threats, skill.dodge);
            let mut score = self.judge(arena, &outcome, body, &aims, &plan);
            if arena.spent() {
                (self.undecided, self.replan_at) = (i, arena.tick + 1);
                doomed = false;
                break;
            }
            score += self.rng.random_range(0.0..1.5);
            if score < best.0 {
                best = (score, Some(plan));
                doomed = outcome.doomed;
            }
        }
        if let Some(plan) = best.1 {
            self.plan = plan;
            self.planned_at = arena.tick;
        }
        doomed
    }

    /// Cost of a plan's outcome, in metres of detour.
    fn judge(
        &self,
        arena: &Arena,
        outcome: &Outcome,
        start: &Body,
        aims: &Aims,
        plan: &Plan,
    ) -> f32 {
        let end = outcome.end.pos;
        let mut score = outcome.cost;
        let way = |p: Vec2| {
            let way = self.nav.as_ref().and_then(|n| n.distance(p));
            way.unwrap_or(40.0 + p.distance(self.goal))
        };
        let range = aims.range;
        let engaged = aims
            .fight
            .filter(|&(at, _)| self.clear.is_some() && start.pos.distance(at) < range * 1.6);
        // Fighting is a means to an end when there is a hill to hold.
        let weight = if aims.hill.is_some() { 0.3 } else { 1.0 };
        if let Some(prey) = aims.chase {
            score += way(end) + end.distance(prey) * 0.5;
        } else if let Some((target, _)) = engaged {
            // Hold the distance, keep the line of fire, and keep moving about.
            score += (end.distance(target) - range).abs() * 0.7 * weight;
            // Nearly far enough away is of no use.
            score += if end.distance(target) < aims.blast { 4.0 * weight } else { 0.0 };
            score += if arena.clear(end, target, 0.1) { 0.0 } else { 3.0 * weight };
            score += (end.x - self.wander.0.x).abs() * 0.15 * weight;
            score -= end.distance(start.pos).min(4.0) * 0.5 * weight;
        } else if aims.hill.is_none() {
            score += way(end);
        }
        if let Some(hill) = aims.hill
            && !hill.contains(end)
        {
            score += way(end) + 2.0;
        }
        if let Some(bomb) = aims.flee {
            score += (9.0 - end.distance(bomb)).max(0.0) * 1.6;
        }
        let edge = arena.map.def.half_size.x - 1.5;
        score += (end.x.abs() - edge).max(0.0) * 2.0;
        if plan.hop || plan.jump_at.is_some() {
            score -= self.persona.bounce;
        }
        score
    }

    /// Where to go: the target, or for variety and when stuck some other place.
    fn choose_goal(&mut self, arena: &Arena, pos: Vec2) {
        let tick = arena.tick;
        if pos.distance(self.progress.0) > 2.0 {
            self.progress = (pos, tick);
        }
        let stuck = self.progress.1 + ticks(2.5) < tick && self.clear.is_none();
        let target = self.believed_target().map(|(p, _)| p);
        let settled = arena.brief.hill.is_some_and(|h| h.contains(pos));
        let stuck = stuck && !settled;
        let idle = target.is_none();
        if tick >= self.wander.1 && (idle || stuck) || self.wander.1 == 0 {
            let safe = arena.map.def.safe_half_size(arena.closing);
            let mut at = Vec2::ZERO;
            for _ in 0..12 {
                at = vec2(
                    self.rng.random_range(-0.85..0.85) * safe.x,
                    self.rng.random_range(-0.8..0.8) * safe.y,
                );
                if arena.floor_below(at, 0.5).is_some_and(|d| d < 4.0)
                    && arena.nearest(at, 0.0, 0.5, |_| true).is_none()
                {
                    break;
                }
            }
            let duration = self.rng.random_range(1.0..2.5);
            // With a target in sight the wander point is only a direction to drift in.
            self.wander = (at, if idle || stuck { tick + ticks(duration) } else { 1 });
            self.progress = (pos, tick);
        } else if target.is_some() && self.rng.random_bool(0.06) {
            self.wander.0 = vec2(self.rng.random_range(-1.0..1.0) * 12.0, 0.0);
        }
        let hill = arena.brief.hill.map(|h| h.feet());
        let goal = match (hill, target) {
            _ if stuck || tick < self.wander.1 && hill.is_none() => self.wander.0,
            (Some(hill), _) => hill,
            (None, Some(target)) => target,
            (None, None) => pos,
        };
        if let Some(nav) = &mut self.nav
            && (goal.distance(self.goal) > 0.7 || nav.distance(pos).is_none())
        {
            nav.set_goal(goal, arena);
            self.goal = goal;
        }
    }
}

/// What a bot wants to achieve by moving.
struct Aims {
    /// Position and velocity of whoever it is fighting.
    fight: Option<(Vec2, Vec2)>,
    /// Preferred distance to them.
    range: f32,
    /// Any closer, and it cannot shoot.
    blast: f32,
    hill: Option<HillZone>,
    /// Somebody to hand the bomb to.
    chase: Option<Vec2>,
    /// The bomb.
    flee: Option<Vec2>,
}

impl Aims {
    fn new(arena: &Arena, me: PlayerId, fight: Option<(Vec2, Vec2)>, range: f32) -> Self {
        let brief = &arena.brief;
        let carrying = brief.bomb == Some(me);
        let carrier = brief.bomb.filter(|_| !carrying).and_then(|id| arena.player(id));
        Self {
            fight,
            range,
            blast: 0.0,
            hill: brief.hill,
            chase: fight.filter(|_| carrying).map(|(at, _)| at),
            flee: carrier.map(|p| p.pos.get()),
        }
    }
}

fn angle_between(a: f32, b: f32) -> f32 {
    ((a - b + PI).rem_euclid(TAU) - PI).abs()
}

/// Direction to shoot in to hit a moving target, allowing for the bullet's drop.
fn lead(shot: &Shot, target: Vec2, target_vel: Vec2, arena: &Arena) -> f32 {
    // Somebody standing on something does not fall while the bullet is on its way.
    let grounded = arena.nearest(target, 0.0, 0.8, |_| true).is_some_and(|t| t.normal.y < -0.5);
    let fall = if grounded { 0.0 } else { GRAVITY * 0.4 };
    // Drag stretches the flight.
    let flight = |distance: f32| {
        let share = (distance * shot.drag / shot.speed).min(0.9);
        distance / shot.speed * (1.0 + share * 0.7)
    };
    let mut time = flight(shot.from.distance(target));
    let mut to = target - shot.from;
    for _ in 0..4 {
        let t = time.min(1.2);
        let drop = vec2(0.0, 0.5 * (fall - shot.gravity) * t * t);
        to = target + target_vel * t.min(0.6) + drop - shot.from;
        time = flight(to.length());
    }
    to.angle()
}

/// The distance at which a gun like this one works best.
fn preferred_range(stats: &Stats) -> f32 {
    let accurate = 0.55 / (stats.spread + 0.035);
    let mut reach = stats.bullet_speed * stats.bullet_lifetime.min(0.32);
    if stats.boomerang {
        reach = reach.min(stats.bullet_speed * 0.3);
    }
    let comfort = accurate.min(reach) * (1.0 + (stats.distance_damage * 4.0).min(0.5));
    // Stay clear of our own explosions.
    let nearest = (stats.explosive_radius + 1.5).max(3.0);
    comfort.max(nearest).min(11.0)
}

/// Direction away from the wall a blob touches; the snapshot only says that there is one.
fn wall_beside(arena: &Arena, state: &PlayerState) -> Option<f32> {
    if !state.flags.contains(PlayerFlags::ON_WALL) {
        return None;
    }
    let touch = arena.nearest(state.pos.get(), 0.0, state.radius.get() + 0.2, |s| !s.prop)?;
    (touch.normal.x.abs() > 0.5).then(|| touch.normal.x.signum())
}

/// Other people's bullets that are heading our way.
fn threats(arena: &Arena, me: PlayerId, pos: Vec2) -> Vec<Threat> {
    let armed =
        |b: &BulletState| b.kind.contains(BulletFlags::STICKY) && b.vel.get().length() < 1.0;
    let relevant = arena.bullets.iter().filter(|b| {
        let to_me = pos - b.pos.get();
        let coming = b.owner != me
            && !arena.brief.trusts(b, me)
            && to_me.dot(b.vel.get()) > 0.0
            && to_me.length() < 14.0;
        // A bomb with a burning fuse is nobody's friend.
        coming || (armed(b) && to_me.length() < 5.0)
    });
    relevant
        .take(32)
        .map(|b| {
            let blast = if armed(b) { 1.5 } else { 0.0 }
                + b.kind.contains(BulletFlags::EXPLOSIVE) as u8 as f32 * 0.7;
            Threat { pos: b.pos.get(), vel: b.vel.get(), radius: b.radius.get() + blast }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::CARDS;
    use crate::maps;
    use crate::protocol::{GameEvent, JumpKind, MapDef, SpawnKind, StaticDef};
    use crate::sim::Sim;

    fn with(cards: &[&str]) -> Stats {
        let mut stats = Stats::default();
        for name in cards {
            (CARDS.iter().find(|c| c.name == *name).expect("a card").apply)(&mut stats);
        }
        stats.sanitize();
        stats
    }

    fn think(sim: &Sim, bot: &mut Bot, me: PlayerId) -> InputFrame {
        let (players, bullets) = (sim.player_states(), sim.bullet_states());
        let arena = Arena::new(sim.map(), sim.tick(), 0.0, &players, &bullets, std::iter::empty());
        bot.think(&arena, me, sim.blobs()[&me].stats())
    }

    /// Holding the button for the glider used to swallow every other jump on the way down.
    #[test]
    fn gliding_bots_still_jump_in_the_air() {
        let jumps = |card: &str, seed: u64| {
            let map = maps::all().into_iter().find(|m| m.name == "Loose Moorings");
            let mut sim = Sim::new(map.expect("exists"), seed);
            let mut bots: Vec<Bot> =
                (0..4).map(|i| Bot::new(seed * 10 + i, BotLevel::Hard)).collect();
            for id in 0..4 {
                sim.add_blob(id, with(&[card]));
            }
            let mut jumps = 0;
            for _ in 0..60 * 90 {
                for (id, bot) in (0..).zip(&mut bots) {
                    if !sim.blobs()[&id].alive() {
                        let at = sim.map().def.spawns[id as usize];
                        sim.spawn_blob(id, at, 0, SpawnKind::Respawn);
                    }
                    let input = think(&sim, bot, id);
                    sim.set_input(id, input);
                }
                let falling: Vec<bool> =
                    sim.player_states().iter().map(|p| p.vel.get().y > 1.5).collect();
                sim.step();
                jumps += sim
                    .drain_events()
                    .iter()
                    .filter(|e| match e {
                        GameEvent::Jumped { id, kind, .. } => {
                            *kind != JumpKind::Ground && falling[*id as usize]
                        }
                        _ => false,
                    })
                    .count();
            }
            jumps
        };
        // One match says little: it can be twice as many in the next.
        let sum = |card: &str| (0..10).map(|seed| jumps(card, seed)).sum::<usize>();
        let (glider, springs) = (sum("Dandelion"), sum("Spring Loaded"));
        println!("jumps while falling: {glider} with a glider, {springs} without");
        assert!(glider * 3 > springs, "{glider} and {springs}");
    }

    /// Off the side is not the end, and all of them know.
    #[test]
    fn bots_come_back_from_off_the_side() {
        let def = MapDef {
            half_size: vec2(16.0, 9.0),
            kill_margin: 1.5,
            statics: vec![StaticDef::block(0.0, 6.0, 30.0, 2.0)],
            spawns: vec![vec2(0.0, 0.0)],
            ..Default::default()
        };
        for level in BotLevel::ALL {
            let mut back = 0;
            for seed in 0..20 {
                let mut sim = Sim::new(def.clone(), seed);
                let mut bot = Bot::new(seed, level);
                sim.add_blob(0, Stats::default());
                let side = if seed % 2 == 0 { 1.0 } else { -1.0 };
                sim.spawn_blob(0, vec2(side * 20.0, -5.0), 0, SpawnKind::Respawn);
                for _ in 0..60 * 4 {
                    let input = think(&sim, &mut bot, 0);
                    sim.set_input(0, input);
                    sim.step();
                }
                back += sim.blobs()[&0].alive() as u32;
            }
            println!("{level:?}: {back} of 20 came back");
            assert!(back >= 18, "{level:?}: only {back} of 20");
        }
    }

    /// The brawler likes to be close, and used to end up where it would have blown itself up.
    #[test]
    fn bots_keep_the_distance_that_their_explosions_need() {
        let stats = with(&["Gravel Mouth", "Popcorn", "Popcorn"]);
        let mut map = maps::all().remove(0);
        map.props.clear();
        map.joints.clear();
        let mut longest = 0;
        for seed in 0..8 {
            let mut sim = Sim::new(map.clone(), seed);
            let mut bot = Bot::new(seed, BotLevel::Hard);
            bot.persona = PERSONAS[1];
            sim.add_blob(0, stats.clone());
            sim.add_blob(1, Stats { max_hp: 1000.0, ..Default::default() });
            let mut quiet = 0;
            for _ in 0..60 * 30 {
                for id in 0..2 {
                    if !sim.blobs()[&id].alive() {
                        let at = sim.map().def.spawns[id as usize];
                        sim.spawn_blob(id, at, 0, SpawnKind::Respawn);
                    }
                }
                let input = think(&sim, &mut bot, 0);
                sim.set_input(0, input);
                sim.step();
                let shot = |e: &GameEvent| matches!(e, GameEvent::ShotFired { id: 0, .. });
                quiet = if sim.drain_events().iter().any(shot) { 0 } else { quiet + 1 };
                longest = longest.max(quiet);
            }
        }
        println!("longest pause: {:.1} s", longest as f32 / 60.0);
        // Walking over takes a while; standing around took up to 23 s.
        assert!(longest < 60 * 9, "{longest} ticks");
    }
}
