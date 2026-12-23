//! The physics world: blobs, bullets and props on one map. No knowledge of phases, scores or
//! connections; [`crate::room`] drives it through the methods here and reads back events.
//!
//! * `level` turns a [`MapDef`] into bodies, joints and scripted motion.
//! * `blob` is movement, shooting and the pulse.
//! * `bullet` is projectile flight and hit resolution. Bullets are not rapier bodies: they sweep
//!   through the world by themselves, which makes piercing, bouncing and sticking exact.
//! * `damage` is health, status effects, death and explosions.
//! * `predict` lets clients carry on from a snapshot by themselves.
//! * `element` is what makes some maps odd: zones, portals, belts, crumbling platforms.
//! * `machine` is what makes others dangerous: cannons, lasers, buttons, breakable blocks.
//! * `gadget` is what cards leave lying around.
//! * `hazard` is everything the arena itself does: hazards, pads, collisions, sudden death.

mod blob;
mod bullet;
mod damage;
mod element;
mod gadget;
mod hazard;
mod level;
mod machine;
mod predict;

pub use blob::Blob;
pub use bullet::Bullet;
pub use gadget::{Gadget, MOON_RADIUS, moon};
pub use level::{Prop, collider};
pub use predict::Moment;

use crate::protocol::*;
use crate::stats::Stats;
use crate::{DT, Vec2};
use damage::Explosion;
use hazard::{Contacts, HazardRuntime};
use rand::{SeedableRng, rngs::StdRng};
use rapier2d::prelude::*;
use std::collections::BTreeMap;

pub const GRAVITY: f32 = 28.0;
/// How long a hit counts as the cause of a later ring-out, or a push of a prop as the cause of
/// what it hits.
const KILL_CREDIT_TICKS: u32 = crate::ticks(4.0);
/// How long one may stay off the side of the arena.
const ASTRAY_TICKS: u32 = crate::ticks(MapDef::SIDE_SECONDS);
/// Nothing dynamic moves or spins faster than this.
const MAX_BLOB_SPEED: f32 = 42.0;
const MAX_PROP_SPEED: f32 = 36.0;
const MAX_PROP_SPIN: f32 = 25.0;

/// What a rigid body is, stored in its `user_data`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag {
    /// Index into `MapDef::statics`.
    Static(u16),
    Blob(PlayerId),
    Prop(PropId),
}

impl Tag {
    /// Set in the `user_data` of blobs that are dropping through one-way platforms.
    const DROPPING: u128 = 1 << 32;

    fn pack(self) -> u128 {
        let (kind, id) = match self {
            Tag::Static(i) => (1, i),
            Tag::Blob(i) => (2, i as u16),
            Tag::Prop(i) => (4, i),
        };
        (kind << 16) | id as u128
    }
    fn unpack(data: u128) -> Option<Self> {
        let id = data as u16;
        match (data >> 16) as u16 {
            1 => Some(Tag::Static(id)),
            2 => Some(Tag::Blob(id as u8)),
            4 => Some(Tag::Prop(id)),
            _ => None,
        }
    }
}

/// Collision layers.
mod layer {
    use rapier2d::prelude::*;
    pub const SOLID: Group = Group::GROUP_1;
    /// Platforms that only blobs and props collide with, and only from above.
    pub const ONE_WAY: Group = Group::GROUP_2;

    pub fn solid() -> InteractionGroups {
        InteractionGroups::all().with_memberships(SOLID)
    }
    pub fn one_way() -> InteractionGroups {
        InteractionGroups::all().with_memberships(ONE_WAY)
    }
    /// For queries: everything that stops a bullet.
    pub fn bullet() -> InteractionGroups {
        InteractionGroups::all().with_filter(SOLID)
    }
}

/// Limits on what players do to each other. Shoving always works, and so do hazards.
#[derive(Clone, Debug, Default)]
pub struct Truce {
    /// Players with the same number are allies.
    pub teams: BTreeMap<PlayerId, u8>,
    /// Allies can hurt each other.
    pub friendly_fire: bool,
    /// Nobody can hurt anybody.
    pub harmless: bool,
}

impl Truce {
    pub fn allies(&self, a: PlayerId, b: PlayerId) -> bool {
        a != b && self.teams.get(&a).is_some_and(|t| self.teams.get(&b) == Some(t))
    }
    /// Whether `by` cannot hurt `id` by such means.
    fn spares(&self, id: PlayerId, by: Option<PlayerId>, kind: DamageKind) -> bool {
        use DamageKind::*;
        let Some(by) = by else { return false };
        matches!(kind, Bullet | Explosion | Pulse | Poison | Fire | Crush | Ram)
            && (self.harmless || (!self.friendly_fire && self.allies(id, by)))
    }
}

pub struct Sim {
    pub(crate) world: PhysicsWorld,
    tick: Tick,
    map: MapInstance,
    /// Bodies of statics that have a [`MotionDef`], with their index.
    movers: Vec<(usize, RigidBodyHandle)>,
    /// Shapes of `MapDef::hazards`, same order.
    hazards: Vec<HazardRuntime>,
    /// See [`Sim::set_closing`].
    closing: f32,
    props: BTreeMap<PropId, Prop>,
    next_prop: PropId,
    blobs: BTreeMap<PlayerId, Blob>,
    bullets: BTreeMap<BulletId, Bullet>,
    next_bullet: BulletId,
    gadgets: BTreeMap<u16, Gadget>,
    next_gadget: u16,
    crumbles: Vec<element::Crumble>,
    /// Same order as `MapDef::plates`.
    plates: Vec<machine::Plate>,
    bricks: Vec<machine::Brick>,
    /// Explosions waiting for their fuse, with the ticks left.
    explosions: Vec<(u32, Explosion)>,
    events: Vec<GameEvent>,
    rng: StdRng,
    /// See [`Sim::for_prediction`].
    predicting: bool,
    /// Who does not hurt whom, set by the room.
    pub truce: Truce,
    /// Reported in `Died` events; whoever drives the sim does the actual respawning.
    pub respawn_ticks: Option<u16>,
}

impl Sim {
    pub fn new(map: MapDef, seed: u64) -> Self {
        let mut sim = Self {
            world: PhysicsWorld::new(),
            tick: 0,
            map: MapInstance { started: 0, def: MapDef::default() },
            movers: vec![],
            hazards: vec![],
            closing: 0.0,
            props: BTreeMap::new(),
            next_prop: 0,
            blobs: BTreeMap::new(),
            bullets: BTreeMap::new(),
            next_bullet: 0,
            gadgets: BTreeMap::new(),
            next_gadget: 0,
            crumbles: vec![],
            plates: vec![],
            bricks: vec![],
            explosions: vec![],
            events: vec![],
            rng: StdRng::seed_from_u64(seed),
            predicting: false,
            truce: Truce::default(),
            respawn_ticks: None,
        };
        sim.build_level(map);
        sim
    }

    /// Replaces the level. All blobs become unspawned; follow up with [`Sim::spawn_blob`].
    pub fn load_map(&mut self, map: MapDef) {
        self.build_level(map);
        self.events.push(GameEvent::MapChanged(Box::new(self.map.clone())));
    }

    pub fn tick(&self) -> Tick {
        self.tick
    }
    pub fn map(&self) -> &MapInstance {
        &self.map
    }
    pub fn blobs(&self) -> &BTreeMap<PlayerId, Blob> {
        &self.blobs
    }
    pub fn bullets(&self) -> &BTreeMap<BulletId, Bullet> {
        &self.bullets
    }
    pub fn props(&self) -> &BTreeMap<PropId, Prop> {
        &self.props
    }
    /// Events since the last call, in order.
    pub fn drain_events(&mut self) -> Vec<GameEvent> {
        std::mem::take(&mut self.events)
    }

    /// Centre of a blob; where it died if it is dead.
    pub fn blob_pos(&self, id: PlayerId) -> Option<Vec2> {
        let blob = self.blobs.get(&id)?;
        Some(blob.body.map_or(blob.last_pos, |b| self.world.bodies[b].translation().into()))
    }

    /// How much the last step had to deal with: bodies that are awake, pairs of things that are
    /// close to each other, bullets and gadgets. The time a step takes follows from this, but
    /// unlike that it is the same on every machine, however busy.
    pub fn workload(&self) -> usize {
        self.world.active_bodies().count()
            + self.world.contact_pairs().count()
            + self.bullets.len()
            + self.gadgets.len()
    }

    /// Advances one fixed step.
    pub fn step(&mut self) {
        self.tick += 1;
        self.move_statics();
        self.step_plates();
        self.step_crumbles();
        self.step_bricks();
        let ids: Vec<PlayerId> = self.blobs.keys().copied().collect();
        for &id in &ids {
            self.control_blob(id);
        }
        self.move_props();
        self.use_portals(&ids);
        self.use_cannons(&ids);

        self.remember_velocities();
        let contacts = Contacts::default();
        self.world.step_with_events(&level::SurfaceHook, &contacts);
        if !self.predicting {
            self.resolve_impacts(contacts.take());
        }
        self.advance_bullets();
        self.step_gadgets();
        self.burn_fuses();

        for &id in &ids {
            self.sense_blob(id);
            self.tick_effects(id);
        }
        self.apply_hazards(&ids);
        self.apply_beams(&ids);
        self.apply_bounce_pads(&ids);
        self.squeeze(&ids);
        self.run_explosions();
        self.limit_velocities(&ids);
        if self.predicting {
            return;
        }
        self.ring_out(&ids);
        self.drop_lost_props();
        self.resupply();
    }

    fn ring_out(&mut self, ids: &[PlayerId]) {
        for &id in ids {
            let Some(pos) = self.blobs[&id].body.and(self.blob_pos(id)) else { continue };
            let blob = self.blobs.get_mut(&id).expect("id from keys");
            let killer = blob.recent_attacker(self.tick);
            if self.map.def.astray(pos) {
                blob.astray += 1;
                // Whoever sent it there is not forgotten while it struggles.
                if let Some(hit) = blob.last_hit.as_mut().filter(|_| killer.is_some()) {
                    hit.1 += 1;
                }
            } else {
                blob.astray = 0;
            }
            if self.map.def.is_out(pos) || blob.astray > ASTRAY_TICKS {
                self.kill_blob(id, killer, DamageKind::RingOut, -pos);
            }
        }
    }

    /// Stops runaway physics before it can reach the wire.
    fn limit_velocities(&mut self, ids: &[PlayerId]) {
        fn limit(body: &mut RigidBody, max_speed: f32, max_spin: f32) -> bool {
            let (vel, spin) = (Vec2::from(body.linvel()), body.angvel());
            let pos = body.translation();
            if !(vel.length().is_finite() && spin.is_finite() && pos.is_finite()) {
                return false;
            }
            if vel.length() > max_speed {
                body.set_linvel((vel.normalize_or(Vec2::ZERO) * max_speed).into(), true);
            }
            if spin.abs() > max_spin {
                body.set_angvel(spin.clamp(-max_spin, max_spin), true);
            }
            true
        }
        for &id in ids {
            let Some(body) = self.blobs[&id].body else { continue };
            if !limit(&mut self.world.bodies[body], MAX_BLOB_SPEED, 80.0) {
                let last = self.blobs[&id].last_pos;
                self.world.bodies[body].set_position(Pose::from_translation(last.into()), true);
                self.world.bodies[body].set_linvel(Vector::ZERO, true);
                self.world.bodies[body].set_angvel(0.0, true);
            }
        }
        let world = &mut self.world;
        let broken: Vec<PropId> = self
            .props
            .iter()
            .filter(|(_, p)| !limit(&mut world.bodies[p.body], MAX_PROP_SPEED, MAX_PROP_SPIN))
            .map(|(&id, _)| id)
            .collect();
        for id in broken {
            self.remove_prop(id);
        }
    }

    pub fn player_states(&self) -> Vec<PlayerState> {
        self.blobs.iter().map(|(&id, b)| b.state(id, &self.world)).collect()
    }
    pub fn bullet_states(&self) -> Vec<BulletState> {
        self.bullets.iter().map(|(&id, b)| b.state(id)).collect()
    }
    pub fn prop_states(&self) -> Vec<PropState> {
        self.props.iter().map(|(&id, p)| p.state(id, &self.world)).collect()
    }

    /// Registers a player. The blob is not in the world until [`Sim::spawn_blob`].
    pub fn add_blob(&mut self, id: PlayerId, stats: Stats) {
        self.remove_blob(id);
        self.blobs.insert(id, Blob::new(stats));
    }
    pub fn remove_blob(&mut self, id: PlayerId) {
        self.gadgets.retain(|_, g| g.owner != id);
        if let Some(body) = self.blobs.remove(&id).and_then(|b| b.body) {
            self.world.remove_body(body);
        }
    }

    fn tag_of(&self, collider: ColliderHandle) -> Option<Tag> {
        let body = self.world.colliders.get(collider)?.parent()?;
        Tag::unpack(self.world.bodies.get(body)?.user_data)
    }
}

fn new_world() -> PhysicsWorld {
    let mut world = PhysicsWorld::new();
    world.gravity = Vector::new(0.0, GRAVITY);
    world.integration_parameters.dt = DT;
    world
}
