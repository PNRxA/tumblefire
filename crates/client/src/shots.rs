//! The local player's bullets between pulling the trigger and seeing the server's version of
//! them. Free of Godot types.
//!
//! A shot is fired in the present (see [`crate::predict`]), but whether it hits is decided by the
//! server and shown in the past, where the targets are. The bullet bridges that gap by starting
//! at once and flying at half speed until the past has caught up with it; from then on it is a
//! bullet like any other. Until the server's bullets are known the path is a guess, and the
//! small difference is blended out.
//!
//! A bullet that has reached something is not drawn any more. What comes of it follows with the
//! server's events.

use crate::couch::SEATS;
use crate::view::{BulletView, Frame, Track, View};
use tumblefire_core::protocol::*;
use tumblefire_core::sim::{GRAVITY, Sim};
use tumblefire_core::{DT, Vec2};

/// Speed of new bullets.
const HASTE: f64 = 0.5;
/// How much the server's bullets may differ from the guess to be recognised, m.
const ALIKE: f32 = 4.0;
/// Ticks after which a shot the server knows nothing about was a mistake.
const PATIENCE: Tick = 14;
/// Fading of differences, per second.
const FADE: f32 = 18.0;
/// For bullets without a number of their own yet.
const FIRST_ID: BulletId = FIRST_CLIENT_BULLET;
/// How many of them there are for each seat.
const NUMBERS: BulletId = (BulletId::MAX - FIRST_ID) / SEATS as BulletId;

#[derive(Default)]
pub struct Shots {
    shots: Vec<Shot>,
    /// Own bullets in the latest snapshot.
    seen: Vec<BulletId>,
    newest: Tick,
    count: BulletId,
    /// Which seat this is for. Bullets of several local players need different numbers.
    pub seat: usize,
}

struct Shot {
    /// The predicted tick, and the true one.
    tick: Tick,
    confirmed: Option<Tick>,
    /// All of its bullets have been identified, if they still exist.
    known: bool,
    muzzle: Vec2,
    gravity: f32,
    /// Growth of its speed, per second.
    accelerate: f32,
    pellets: Vec<Pellet>,
}

struct Pellet {
    id: Option<BulletId>,
    state: BulletState,
    vel: Vec2,
    /// Seconds until it hits something solid, if it keeps its speed.
    reach: f32,
    offset: Vec2,
    /// Where it was last shown.
    shown: Option<Vec2>,
    /// The server's bullet has been in the picture.
    tracked: bool,
    /// That one is no more.
    over: bool,
    /// Age in ticks at which it reached somebody, as far as the picture says.
    struck: Option<f64>,
}

impl Shot {
    /// How long it would have taken to get where it is after `t` seconds at its first speed.
    fn stretched(&self, t: f32) -> f32 {
        if self.accelerate > 0.0 { (self.accelerate * t).exp_m1() / self.accelerate } else { t }
    }
    /// Where a pellet is after some time, not considering obstacles.
    fn guess(&self, p: &Pellet, ticks: f64) -> Vec2 {
        let t = ticks.max(0.0) as f32 * DT;
        self.muzzle + p.vel * self.stretched(t) + Vec2 { x: 0.0, y: 0.5 * self.gravity * t * t }
    }
}

impl Shots {
    /// For a [`GameEvent::ShotFired`] that was predicted. `offset` is how far from its predicted
    /// place the blob is shown.
    pub fn fire(&mut self, sim: &Sim, tick: Tick, event: &GameEvent, offset: Vec2) {
        let &GameEvent::ShotFired { id, pos, dir, kind, pellets } = event else { return };
        let Some(stats) = sim.blobs().get(&id).map(|b| b.stats()) else { return };
        let muzzle = pos.get();
        let first = FIRST_ID + NUMBERS * (self.seat % SEATS) as BulletId;
        let count = &mut self.count;
        let mut pellet = |i: u8| {
            // Like the server does it, but without the randomness.
            let slot = (i as f32 + 0.5) / pellets as f32 * 2.0 - 1.0;
            let vel = Vec2::from_angle(dir.get() + slot * stats.spread) * stats.bullet_speed;
            // As far as anybody will want to know.
            let time = 1.0;
            let ghost = kind.contains(BulletFlags::GHOST);
            let clear =
                if ghost { 1.0 } else { sim.clear_path(muzzle, vel * time, stats.bullet_radius) };
            *count = (*count + 1) % NUMBERS;
            Pellet {
                id: None,
                state: BulletState {
                    id: first + *count,
                    owner: id,
                    kind,
                    pos,
                    vel: vel.into(),
                    radius: stats.bullet_radius.into(),
                },
                vel,
                reach: if clear < 1.0 { time * clear } else { f32::MAX },
                offset,
                shown: None,
                tracked: false,
                over: false,
                struck: None,
            }
        };
        self.shots.push(Shot {
            tick,
            confirmed: None,
            known: false,
            muzzle,
            gravity: GRAVITY * stats.bullet_gravity,
            accelerate: stats.accelerate,
            pellets: (0..pellets).map(&mut pellet).collect(),
        });
    }

    /// The server's word that the shot predicted for one tick happened, on another.
    pub fn confirm(&mut self, predicted: Tick, real: Tick) {
        if let Some(shot) = self.shots.iter_mut().find(|s| s.tick == predicted) {
            shot.confirmed = Some(real);
        }
    }

    /// Recognises the bullets of confirmed shots.
    pub fn snapshot(&mut self, s: &Snapshot, me: PlayerId) {
        self.newest = s.tick;
        let own = |b: &&BulletState| b.owner == me && !b.kind.contains(BulletFlags::DEFLECTED);
        for b in s.bullets.iter().filter(own).filter(|b| !self.seen.contains(&b.id)) {
            let mut best = (ALIKE, None);
            for (i, shot) in self.shots.iter().enumerate().filter(|(_, x)| !x.known) {
                let Some(at) = shot.confirmed.filter(|&at| at <= s.tick) else { continue };
                let age = (s.tick - at) as f64 + 1.0;
                for (j, p) in shot.pellets.iter().enumerate().filter(|p| p.1.id.is_none()) {
                    let gap = shot.guess(p, age).distance(b.pos.get());
                    if gap < best.0 {
                        best = (gap, Some((i, j)));
                    }
                }
            }
            if let Some((i, j)) = best.1 {
                self.shots[i].pellets[j].id = Some(b.id);
            }
        }
        for shot in &mut self.shots {
            shot.known |= shot.confirmed.is_some_and(|at| at <= s.tick);
        }
        self.seen = s.bullets.iter().filter(own).map(|b| b.id).collect();
    }

    /// Adds these bullets to the picture. Call after everything else is in its place. `present`
    /// is the moment the player lives in.
    pub fn show(&mut self, view: &View, frame: &mut Frame, me: PlayerId, present: f64, dt: f64) {
        let newest = self.newest;
        self.shots.retain(|s| s.confirmed.is_some() || newest <= s.tick.saturating_add(PATIENCE));
        let fading = (-FADE * dt as f32).exp();
        let targets = frame.players.iter().filter(|p| p.state.alive() && p.state.id != me);
        let targets: Vec<(Vec2, f32)> = targets.map(|p| (p.pos, p.state.radius.get())).collect();
        let mut bullets = vec![];
        let mut mine = vec![];
        self.shots.retain_mut(|shot| {
            // Bullets move in the tick in which they are fired.
            let start = shot.confirmed.unwrap_or(shot.tick) as f64 - 1.0;
            let past = frame.tick - start;
            let hasty = (present - shot.tick as f64 + 1.0) * HASTE;
            let age = past.max(hasty).max(0.0);
            let mut settled = shot.known && past >= hasty;
            for i in 0..shot.pellets.len() {
                let p = &mut shot.pellets[i];
                let track = p.id.map_or(Track::Unknown, |id| view.track(id, start + age));
                // The view soon forgets about bullets that are gone.
                p.over |= matches!(track, Track::Ended);
                p.over |= p.tracked && matches!(track, Track::Unknown);
                p.tracked |= matches!(track, Track::Flying(_));
                let track = if p.over { Track::Ended } else { track };
                // It is past the place where it seemed to hit: it did not, or not only.
                if matches!(track, Track::Flying(_)) && p.struck.is_some_and(|at| past > at + 2.0) {
                    p.struck = None;
                }
                let p = &shot.pellets[i];
                let (at, state, vel) = match track {
                    Track::Flying(b) => (Some(b.pos), b.state, b.vel),
                    Track::Ended => (None, p.state, p.vel),
                    Track::Unknown => {
                        let lost = shot.known && p.id.is_none();
                        let there = !lost && shot.stretched(age as f32 * DT) < p.reach;
                        (there.then(|| shot.guess(p, age)), p.state, p.vel)
                    }
                };
                let known = p.id.filter(|_| at.is_some() && state.id != p.state.id);
                let p = &mut shot.pellets[i];
                if let (Some(at), Some(was), Some(_)) = (at, p.shown, known) {
                    // The real one takes over from here.
                    let gap = was - at + p.vel * (dt as f32 * HASTE as f32);
                    p.offset = if gap.length() < ALIKE { gap } else { Vec2::ZERO };
                }
                p.offset = p.offset * fading;
                p.state = state;
                p.shown = at.map(|at| at + p.offset);
                settled &= at.is_none() || p.offset.length() < 0.02;
                let Some(pos) = p.shown else { continue };
                if past < hasty && targets.iter().any(|t| t.0.distance(pos) < t.1) {
                    p.struck.get_or_insert(age);
                }
                if p.struck.is_none() || past >= hasty {
                    bullets.push(BulletView { state, pos, vel });
                }
            }
            if !settled {
                mine.extend(shot.pellets.iter().filter_map(|p| p.id));
            } else {
                // From now on they are bullets like any other.
                bullets.retain(|b| shot.pellets.iter().all(|p| p.id != Some(b.state.id)));
            }
            !settled
        });
        frame.bullets.retain(|b| !mine.contains(&b.state.id));
        frame.bullets.extend(bullets);
    }

    pub fn clear(&mut self) {
        self.shots.clear();
    }
}
