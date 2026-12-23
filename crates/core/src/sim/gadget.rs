//! Things that cards leave lying around: mines, decoys, gravity wells and molasses; and the moons
//! that circle some players.

use super::damage::{Afflictions, Explosion};
use super::*;
use std::f32::consts::TAU;

/// Ticks before a mine can go off.
const MINE_ARMING: u32 = crate::ticks(0.7);
pub(super) const MINE_LIFE: u32 = crate::ticks(14.0);
pub(super) const MINE_RADIUS: f32 = 0.25;
/// How close somebody's surface may come to a mine, m.
const MINE_REACH: f32 = 0.55;
const MINE_BLAST: f32 = 2.2;
/// Furthest that mines drop.
const MINE_DROP: f32 = 12.0;
const DECOY_BLAST: f32 = 2.4;
pub const MOON_RADIUS: f32 = 0.2;
/// Distance of moons from their player's surface, and how fast they circle, rad/s.
const MOON_ORBIT: f32 = 0.6;
const MOON_SPEED: f32 = 3.4;

/// Something with a position and a lifetime. Only its owner's cards matter for what it does.
pub struct Gadget {
    pub kind: GadgetKind,
    pub owner: PlayerId,
    pub pos: Vec2,
    pub radius: f32,
    pub ticks: u32,
    age: u32,
    /// Damage of its explosion.
    power: f32,
    /// What it lies on, with the place in that body's local space.
    anchor: Option<(RigidBodyHandle, Vec2)>,
}

/// Centre of a player's `i`th moon out of `n`. `tick` may be fractional.
pub fn moon(player: PlayerId, centre: Vec2, radius: f32, i: u8, n: u8, tick: f64) -> Vec2 {
    let turns = tick * DT as f64 * MOON_SPEED as f64 / TAU as f64;
    let angle = turns.fract() as f32 * TAU + player as f32 + i as f32 / n.max(1) as f32 * TAU;
    centre + Vec2::from_angle(angle) * (radius + MOON_ORBIT)
}

/// How many gadgets of a kind one player may have at a time.
fn limit(kind: GadgetKind) -> usize {
    match kind {
        GadgetKind::Mine => 3,
        GadgetKind::Decoy | GadgetKind::Molasses => 1,
        GadgetKind::Well => 2,
    }
}

/// When a ball moving from `p` with `v` first touches a circle.
fn meets(p: Vec2, v: Vec2, time: f32, centre: Vec2, reach: f32) -> Option<f32> {
    let d = p - centre;
    let (a, b, c) = (v.dot(v), d.dot(v), d.dot(d) - reach * reach);
    if c <= 0.0 {
        return Some(0.0);
    }
    let disc = b * b - a * c;
    if a <= 0.0 || b >= 0.0 || disc < 0.0 {
        return None;
    }
    let t = (-b - disc.sqrt()) / a;
    (t <= time).then_some(t)
}

impl Sim {
    pub fn gadgets(&self) -> &BTreeMap<u16, Gadget> {
        &self.gadgets
    }
    /// For [`Snapshot::gadgets`].
    pub fn gadget_states(&self) -> Vec<GadgetState> {
        self.gadgets.iter().map(|(&id, g)| g.state(id)).collect()
    }

    /// Puts something down, in place of the oldest if the owner has too many of these.
    pub(super) fn place_gadget(
        &mut self,
        kind: GadgetKind,
        owner: PlayerId,
        pos: Vec2,
        radius: f32,
        ticks: u32,
        power: f32,
    ) {
        if self.predicting {
            return;
        }
        let same = |g: &&Gadget| g.kind == kind && g.owner == owner;
        if self.gadgets.values().filter(same).count() >= limit(kind) {
            let oldest = self.gadgets.iter().filter(|(_, g)| same(g)).max_by_key(|(_, g)| g.age);
            if let Some(id) = oldest.map(|(&id, _)| id) {
                self.end_gadget(id, false);
            }
        }
        while self.gadgets.contains_key(&self.next_gadget) {
            self.next_gadget = self.next_gadget.wrapping_add(1);
        }
        let id = self.next_gadget;
        self.next_gadget = self.next_gadget.wrapping_add(1);
        let gadget = Gadget { kind, owner, pos, radius, ticks, age: 0, power, anchor: None };
        self.events.push(GameEvent::GadgetPlaced(gadget.state(id)));
        self.gadgets.insert(id, gadget);
    }

    /// Drops a mine to whatever is below, which it then sticks to.
    pub(super) fn drop_mine(&mut self, owner: PlayerId, pos: Vec2, damage: f32) {
        let ray = Ray::new(pos.into(), Vector::new(0.0, 1.0));
        let filter = QueryFilter::exclude_dynamic();
        let hit = self.world.cast_ray(&ray, MINE_DROP, true, filter);
        let Some((collider, fall)) = hit else { return };
        let at = pos + Vec2 { x: 0.0, y: fall - 0.1 };
        let id = self.next_gadget;
        self.place_gadget(GadgetKind::Mine, owner, at, MINE_RADIUS, MINE_LIFE, damage);
        let body = self.world.colliders[collider].parent();
        let bodies = &self.world.bodies;
        if let Some(gadget) = self.gadgets.get_mut(&id).filter(|g| g.age == 0) {
            gadget.anchor =
                body.map(|b| (b, bodies[b].position().inverse_transform_point(at.into()).into()));
        }
    }

    /// What stuck to a platform goes with it.
    pub(super) fn drop_gadgets_on(&mut self, platform: RigidBodyHandle) {
        let on = |g: &&Gadget| g.anchor.is_some_and(|a| a.0 == platform);
        let ids: Vec<_> = self.gadgets.iter().filter(|(_, g)| on(g)).map(|(&id, _)| id).collect();
        for id in ids {
            self.end_gadget(id, false);
        }
    }

    pub(super) fn step_gadgets(&mut self) {
        let mut over = vec![];
        for (&id, g) in &mut self.gadgets {
            g.age += 1;
            g.ticks = g.ticks.saturating_sub(1);
            if let Some((body, local)) = g.anchor {
                match self.world.bodies.get(body) {
                    Some(body) => g.pos = (body.position() * Vector::from(local)).into(),
                    None => g.anchor = None,
                }
            }
            if g.ticks == 0 {
                over.push((id, false));
            }
        }
        if !self.predicting {
            for (&id, g) in &self.gadgets {
                let near = |(&who, b): (&PlayerId, &Blob)| {
                    let pos = self.blob_pos(who).filter(|_| b.alive() && b.shield_ticks == 0);
                    who != g.owner
                        && !self.truce.allies(who, g.owner)
                        && pos.is_some_and(|p| p.distance(g.pos) < b.stats.radius + MINE_REACH)
                };
                if g.kind == GadgetKind::Mine
                    && g.age > MINE_ARMING
                    && self.blobs.iter().any(near)
                    && g.ticks > 0
                {
                    over.push((id, true));
                }
            }
        }
        for (id, used) in over {
            self.end_gadget(id, used);
        }
    }

    /// Removes a gadget, setting it off if it was `used` and has something to set off.
    pub(super) fn end_gadget(&mut self, id: u16, used: bool) {
        let Some(g) = self.gadgets.remove(&id) else { return };
        self.events.push(GameEvent::GadgetGone { id, pos: g.pos.into(), used });
        if used && g.power > 0.0 {
            let radius = if g.kind == GadgetKind::Mine { MINE_BLAST } else { DECOY_BLAST };
            self.queue_explosion(
                0,
                Explosion {
                    pos: g.pos,
                    radius,
                    damage: g.power,
                    force: 13.0,
                    owner: Some(g.owner).filter(|o| self.blobs.contains_key(o)),
                    spare: None,
                    afflictions: Afflictions::default(),
                    stats: None,
                },
            );
        }
    }

    pub(super) fn rewind_gadgets(&mut self, states: &[GadgetState]) {
        self.gadgets.clear();
        for s in states {
            let gadget = Gadget {
                kind: s.kind,
                owner: s.owner,
                pos: s.pos.get(),
                radius: s.radius.get(),
                ticks: s.ticks as u32,
                age: 0,
                power: 0.0,
                anchor: None,
            };
            self.gadgets.insert(s.id, gadget);
        }
    }

    /// What a bullet runs into on its way that is no body: when, and which decoy unless it was a
    /// moon.
    pub(super) fn intercept(&self, b: &Bullet, time: f32) -> Option<(f32, Option<u16>)> {
        let decoys = self
            .gadgets
            .iter()
            .filter(|(_, g)| g.kind == GadgetKind::Decoy && g.owner != b.owner)
            .filter_map(|(&id, g)| {
                Some((meets(b.pos, b.vel, time, g.pos, g.radius + b.radius)?, Some(id)))
            });
        let moons = self
            .blobs
            .iter()
            .filter(|(id, blob)| **id != b.owner && blob.stats.moons > 0 && blob.alive())
            .flat_map(|(&id, blob)| {
                let centre = self.blob_pos(id).unwrap_or_default();
                let n = blob.stats.moons;
                (0..n).map(move |i| moon(id, centre, blob.stats.radius, i, n, self.tick as f64))
            })
            .filter_map(|at| Some((meets(b.pos, b.vel, time, at, MOON_RADIUS + b.radius)?, None)));
        let beams = self.meets_beam(b.pos, b.vel, b.radius, time).map(|t| (t, None));
        decoys.chain(moons).chain(beams).min_by(|x, y| x.0.total_cmp(&y.0))
    }
}

impl Gadget {
    fn state(&self, id: u16) -> GadgetState {
        GadgetState {
            id,
            kind: self.kind,
            owner: self.owner,
            pos: self.pos.into(),
            radius: self.radius.into(),
            ticks: self.ticks as u16,
        }
    }
}
