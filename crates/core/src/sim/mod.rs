//! The physics world: blobs, bullets and props on one map. No knowledge of phases, scores or
//! connections; [`crate::room`] drives it through the methods here and reads back events.
//!
//! * `level` turns a [`MapDef`] into bodies, joints and scripted motion.
//! * `blob` is movement, shooting and the pulse.
//! * `bullet` is projectile lifetime and hit resolution.

mod blob;
mod bullet;
mod level;

pub use blob::Blob;
pub use bullet::Bullet;
pub use level::{Prop, collider};

use crate::protocol::*;
use crate::stats::Stats;
use crate::{DT, Vec2};
use rand::{SeedableRng, rngs::StdRng};
use rapier2d::prelude::*;
use std::collections::BTreeMap;
use std::sync::Mutex;

pub const GRAVITY: f32 = 28.0;
/// How long a hit counts as the cause of a later ring-out.
const KILL_CREDIT_TICKS: u32 = crate::ticks(4.0);

/// What a rigid body is, stored in its `user_data`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag {
    /// Index into `MapDef::statics`.
    Static(u16),
    Blob(PlayerId),
    Bullet(BulletId),
    Prop(PropId),
}

impl Tag {
    fn pack(self) -> u128 {
        let (kind, id) = match self {
            Tag::Static(i) => (1, i),
            Tag::Blob(i) => (2, i as u16),
            Tag::Bullet(i) => (3, i),
            Tag::Prop(i) => (4, i),
        };
        (kind << 16) | id as u128
    }
    fn unpack(data: u128) -> Option<Self> {
        let id = data as u16;
        match data >> 16 {
            1 => Some(Tag::Static(id)),
            2 => Some(Tag::Blob(id as u8)),
            3 => Some(Tag::Bullet(id)),
            4 => Some(Tag::Prop(id)),
            _ => None,
        }
    }
}

/// Collision layers.
mod layer {
    use rapier2d::prelude::*;
    pub const SOLID: Group = Group::GROUP_1;
    pub const BULLET: Group = Group::GROUP_2;

    pub fn solid() -> InteractionGroups {
        InteractionGroups::all().with_memberships(SOLID)
    }
    /// Bullets pass through each other.
    pub fn bullet() -> InteractionGroups {
        InteractionGroups::all().with_memberships(BULLET).with_filter(SOLID)
    }
}

pub struct Sim {
    pub(crate) world: PhysicsWorld,
    tick: Tick,
    map: MapInstance,
    /// Bodies of statics that have a [`MotionDef`], with their index.
    movers: Vec<(usize, RigidBodyHandle)>,
    props: BTreeMap<PropId, Prop>,
    next_prop: PropId,
    blobs: BTreeMap<PlayerId, Blob>,
    bullets: BTreeMap<BulletId, Bullet>,
    next_bullet: BulletId,
    events: Vec<GameEvent>,
    rng: StdRng,
    /// Reported in `Died` events; whoever drives the sim does the actual respawning.
    pub respawn_ticks: Option<u16>,
    closing: f32,
}

impl Sim {
    pub fn new(map: MapDef, seed: u64) -> Self {
        let mut sim = Self {
            world: PhysicsWorld::new(),
            tick: 0,
            map: MapInstance { started: 0, def: MapDef::default() },
            movers: vec![],
            props: BTreeMap::new(),
            next_prop: 0,
            blobs: BTreeMap::new(),
            bullets: BTreeMap::new(),
            next_bullet: 0,
            events: vec![],
            rng: StdRng::seed_from_u64(seed),
            respawn_ticks: None,
            closing: 0.0,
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

    /// Advances one fixed step.
    pub fn step(&mut self) {
        self.tick += 1;
        self.move_statics();
        let ids: Vec<PlayerId> = self.blobs.keys().copied().collect();
        for &id in &ids {
            self.control_blob(id);
        }

        let contacts = Contacts::default();
        self.world.step_with_events(&(), &contacts);
        self.resolve_bullet_contacts(contacts.0.into_inner().unwrap());
        self.expire_bullets();

        for &id in &ids {
            self.sense_blob(id);
        }
        self.ring_out(&ids);
        self.burn_outside(&ids);
        self.drop_lost_props();
    }

    /// Sudden death: how far (0..=1) the arena has closed in.
    pub fn set_closing(&mut self, amount: f32) {
        self.closing = amount;
    }

    // Stand-in; the simulation proper replaces it.
    fn burn_outside(&mut self, ids: &[PlayerId]) {
        if self.closing <= 0.0 || !self.tick.is_multiple_of(15) {
            return;
        }
        let safe = self.map.def.safe_half_size(self.closing);
        for &id in ids {
            let Some(pos) = self.blob_pos(id) else { continue };
            if pos.x.abs() > safe.x || pos.y.abs() > safe.y {
                self.damage_blob(id, 8.0, None, DamageKind::SuddenDeath, -pos);
            }
        }
    }

    fn ring_out(&mut self, ids: &[PlayerId]) {
        for &id in ids {
            let Some(pos) = self.blobs[&id].body.and(self.blob_pos(id)) else { continue };
            if self.map.def.is_out(pos) {
                let blob = &self.blobs[&id];
                let killer = blob
                    .last_hit
                    .filter(|&(_, tick)| self.tick - tick < KILL_CREDIT_TICKS)
                    .map(|(by, _)| by);
                self.kill_blob(id, killer, DamageKind::RingOut, -pos);
            }
        }
    }

    /// Hurts a living blob, killing it at zero health. Spawn shields absorb everything.
    /// `dir` is the direction the damage travelled in.
    pub fn damage_blob(
        &mut self,
        id: PlayerId,
        amount: f32,
        source: Option<PlayerId>,
        kind: DamageKind,
        dir: Vec2,
    ) {
        let Some(pos) = self.blob_pos(id) else { return };
        let tick = self.tick;
        let Some(blob) = self.blobs.get_mut(&id) else { return };
        if blob.body.is_none() || blob.shield_ticks > 0 || amount <= 0.0 {
            return;
        }
        if let Some(by) = source.filter(|&by| by != id) {
            blob.last_hit = Some((by, tick));
        }
        blob.hp -= amount;
        let dead = blob.hp <= 0.0;
        self.events.push(GameEvent::Damaged {
            id,
            source,
            kind,
            amount: amount.ceil() as u16,
            pos: pos.into(),
            dir: dir.angle().into(),
        });
        if dead {
            self.kill_blob(id, source, kind, dir);
        }
    }

    /// Damages a prop, removing it at zero health.
    pub fn damage_prop(&mut self, id: PropId, amount: f32, by: Option<PlayerId>) {
        let Some(prop) = self.props.get_mut(&id) else { return };
        let Some(hp) = prop.hp.as_mut() else { return };
        *hp -= amount;
        if *hp <= 0.0 {
            let pos = Vec2::from(self.world.bodies[prop.body].translation());
            self.remove_prop(id);
            self.events.push(GameEvent::PropDestroyed { id, pos: pos.into(), by });
        }
    }

    pub fn player_states(&self) -> Vec<PlayerState> {
        self.blobs.iter().map(|(&id, b)| b.state(id, &self.world)).collect()
    }
    pub fn bullet_states(&self) -> Vec<BulletState> {
        self.bullets.iter().map(|(&id, b)| b.state(id, &self.world)).collect()
    }
    pub fn prop_states(&self) -> Vec<PropState> {
        self.props.iter().map(|(&id, p)| p.state(id, &self.world)).collect()
    }

    /// Registers a player. The blob is not in the world until [`Sim::spawn_blob`].
    pub fn add_blob(&mut self, id: PlayerId, stats: Stats) {
        self.blobs.insert(id, Blob::new(stats));
    }
    pub fn remove_blob(&mut self, id: PlayerId) {
        if let Some(body) = self.blobs.remove(&id).and_then(|b| b.body) {
            self.world.remove_body(body);
        }
    }

    fn tag_of(&self, collider: ColliderHandle) -> Option<Tag> {
        let body = self.world.colliders.get(collider)?.parent()?;
        Tag::unpack(self.world.bodies.get(body)?.user_data)
    }
}

/// A new contact, reported by rapier. `normal` points from the first collider to the second.
struct Contact {
    a: ColliderHandle,
    b: ColliderHandle,
    normal: Vec2,
}

#[derive(Default)]
struct Contacts(Mutex<Vec<Contact>>);

impl EventHandler for Contacts {
    fn handle_collision_event(
        &self,
        _: &RigidBodySet,
        _: &ColliderSet,
        event: CollisionEvent,
        pair: Option<&ContactPair>,
    ) {
        let CollisionEvent::Started(a, b, _) = event else { return };
        let normal = pair
            .and_then(|p| {
                let n = Vec2::from(p.find_deepest_contact()?.0.data.normal);
                // The pair may list the colliders the other way around.
                Some(if p.collider1 == a { n } else { -n })
            })
            .unwrap_or_default();
        self.0.lock().unwrap().push(Contact { a, b, normal });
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

fn new_world() -> PhysicsWorld {
    let mut world = PhysicsWorld::new();
    world.gravity = Vector::new(0.0, GRAVITY);
    world.integration_parameters.dt = DT;
    world
}
