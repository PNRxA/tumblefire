use super::*;
use crate::protocol::Shape; // not rapier's trait of the same name
use rand::RngExt;
use std::collections::BTreeSet;
use std::sync::Arc;

pub struct Prop {
    pub body: RigidBodyHandle,
    pub def: Arc<PropDef>,
    /// `None` = indestructible.
    pub hp: Option<f32>,
    /// Who last shot, pushed or blew it up, and when.
    pub(super) touched_by: Option<(PlayerId, Tick)>,
    /// Held by a joint, so it does not hurt what it bumps into (boulders and spinners do).
    pub(super) jointed: bool,
    /// Velocity (linear, angular) before the current physics step.
    pub(super) vel: (Vec2, f32),
    /// Tick from which the next impact may be reported.
    pub(super) quiet_until: Tick,
    /// Turned into a bomb: ticks left, damage and who did it.
    pub(super) fuse: Option<(u32, f32, PlayerId)>,
}

/// Runtime-spawned props alive at once; the oldest makes room for the next.
const MAX_EXTRA_PROPS: usize = 24;
const RESUPPLY_TICKS: u32 = crate::ticks(4.0);
/// How deep something may already be inside a one-way platform and still land on it.
const ONE_WAY_SLOP: f32 = 0.12;

/// (friction, restitution, extra damage taken per m/s of impact, impact speed it withstands)
pub(super) fn material(m: Material) -> (f32, f32, f32, f32) {
    match m {
        Material::Wood => (0.6, 0.1, 2.0, 13.0),
        Material::Metal => (0.45, 0.15, 1.0, 14.0),
        Material::Stone => (0.7, 0.05, 1.0, 20.0),
        Material::Glass => (0.3, 0.05, 20.0, 6.0),
        Material::Ice => (0.02, 0.05, 6.0, 12.0),
        Material::Rubber => (0.8, 0.8, 0.0, 99.0),
    }
}

/// Lets blobs and props collide with one-way platforms only while they are above them, and makes
/// the surface of conveyor belts run.
pub(super) struct SurfaceHook;

impl PhysicsHooks for SurfaceHook {
    fn modify_solver_contacts(&self, ctx: &mut ContactModificationContext) {
        // Belts have their speed in the collider's user data, everything else has zero there.
        let speed = |c: ColliderHandle| f32::from_bits(ctx.colliders[c].user_data as u32);
        let (first, second) = (speed(ctx.collider1), speed(ctx.collider2));
        let Some(contact) = ctx.rigid_mut() else { return };
        // The normal points from the first to the second; clockwise is to its left, y being down.
        let n = Vec2::from(*contact.normal);
        let vel = Vec2 { x: -n.y, y: n.x } * (first + second);
        for c in contact.solver_contacts.iter_mut() {
            c.tangent_velocity = vel.into();
        }
    }

    fn filter_contact_pair(&self, ctx: &PairFilterContext) -> Option<SolverFlags> {
        let is_platform = |c: ColliderHandle| {
            ctx.colliders[c].collision_groups().memberships.contains(layer::ONE_WAY)
        };
        let (platform, other, other_body) = if is_platform(ctx.collider1) {
            (ctx.collider1, ctx.collider2, ctx.rigid_body2)
        } else {
            (ctx.collider2, ctx.collider1, ctx.rigid_body1)
        };
        let body = &ctx.bodies[other_body?];
        if !body.is_dynamic() || body.user_data & Tag::DROPPING != 0 {
            return None;
        }
        let top = ctx.colliders[platform].compute_aabb().mins.y;
        let bottom = ctx.colliders[other].compute_aabb().maxs.y;
        (bottom <= top + ONE_WAY_SLOP).then_some(SolverFlags::COMPUTE_RIGID_IMPULSES)
    }
}

impl Prop {
    pub(super) fn state(&self, id: PropId, world: &PhysicsWorld) -> PropState {
        let body = &world.bodies[self.body];
        let hp = match (self.hp, self.def.hp) {
            (Some(hp), Some(max)) => (hp / max).clamp(0.0, 1.0),
            _ => 1.0,
        };
        PropState {
            id,
            pos: Vec2::from(body.translation()).into(),
            rot: body.rotation().angle().into(),
            hp: hp.into(),
        }
    }
}

/// Collider for a shape; `None` when a polygon is degenerate.
pub fn collider(shape: &Shape) -> Option<ColliderBuilder> {
    let sane = |v: f32| v.is_finite() && v > 0.0;
    Some(match shape {
        Shape::Ball { radius } if !sane(*radius) => return None,
        Shape::Box { half } if !(sane(half.x) && sane(half.y)) => return None,
        // The hull builder panics on some of these.
        Shape::Poly { points } if shape.area() < 1e-3 || points.len() < 3 => return None,
        Shape::Ball { radius } => ColliderBuilder::ball(*radius),
        Shape::Box { half } => ColliderBuilder::cuboid(half.x, half.y),
        Shape::Poly { points } => {
            // The hull panics if there is nothing to work with.
            let first = *points.first()?;
            let ahead = |p: &Vec2| p.distance(first);
            let last = *points.iter().max_by(|a, b| ahead(a).total_cmp(&ahead(b)))?;
            let (dx, dy) = (last.x - first.x, last.y - first.y);
            let area = |p: &Vec2| (dx * (p.y - first.y) - dy * (p.x - first.x)).abs();
            let finite = points.iter().all(|p| p.x.is_finite() && p.y.is_finite());
            if !finite || !points.iter().any(|p| area(p) > 1e-6) {
                return None;
            }
            ColliderBuilder::convex_hull(&points.iter().map(|&p| p.into()).collect::<Vec<_>>())?
        }
    })
}

impl Sim {
    pub(super) fn build_level(&mut self, map: MapDef) {
        self.world = new_world();
        self.movers.clear();
        self.props.clear();
        self.bullets.clear();
        self.explosions.clear();
        self.gadgets.clear();
        self.crumbles.clear();
        self.plates.clear();
        self.bricks.clear();
        self.closing = 0.0;
        for blob in self.blobs.values_mut() {
            blob.body = None;
        }
        self.map = MapInstance { started: self.tick, def: map };
        let def = self.map.def.clone();

        // What buttons move.
        let doors: BTreeSet<u16> =
            def.plates.iter().flat_map(|p| &p.doors).map(|d| d.piece).collect();
        let mut door_bodies = BTreeMap::new();
        for (i, s) in def.statics.iter().enumerate() {
            let Some(shape) = collider(&s.shape) else { continue };
            let (friction, restitution) = match s.surface {
                Surface::Normal => (0.9, 0.0),
                Surface::Ice => (0.02, 0.0),
                Surface::Rubber => (0.9, 0.9),
            };
            let body = match s.motion {
                None if !doors.contains(&(i as u16)) => RigidBodyBuilder::fixed(),
                _ => RigidBodyBuilder::kinematic_position_based(),
            };
            let (pos, rot) = s.motion.map_or((s.pos, s.rot), |m| m.pose(s.pos, s.rot, 0.0));
            let mut hooks = ActiveHooks::empty();
            hooks.set(ActiveHooks::FILTER_CONTACT_PAIRS, s.one_way);
            hooks.set(ActiveHooks::MODIFY_SOLVER_CONTACTS, s.belt != 0.0);
            let layers = if s.one_way { layer::one_way() } else { layer::solid() };
            let (handle, _) = self.world.insert(
                body.translation(pos.into()).rotation(rot).user_data(Tag::Static(i as u16).pack()),
                shape
                    .collision_groups(layers)
                    .active_hooks(hooks)
                    .user_data(s.belt.to_bits() as u128)
                    .friction(friction)
                    .restitution(restitution)
                    .restitution_combine_rule(CoefficientCombineRule::Max),
            );
            if s.motion.is_some() {
                self.movers.push((i, handle));
            }
            if let Some(crumble) = s.crumble {
                self.add_crumble(i, handle, crumble);
            }
            if let Some(brick) = s.brick {
                self.add_brick(i, handle, brick);
            }
            if doors.contains(&(i as u16)) {
                door_bodies.insert(i as u16, handle);
            }
        }
        self.build_plates(&door_bodies);

        for (i, p) in def.props.iter().enumerate() {
            self.insert_prop(i as PropId, p.clone());
        }
        self.next_prop = def.props.len() as PropId;

        // Anchor for joints to the world.
        let ground = self.world.insert_body(RigidBodyBuilder::fixed());
        for j in &def.joints {
            let resolve = |r: BodyRef| match r {
                BodyRef::World => Some(ground),
                BodyRef::Prop(i) => self.props.get(&i).map(|p| p.body),
            };
            let (Some(a), Some(b)) = (resolve(j.a), resolve(j.b)) else { continue };
            for body in [j.a, j.b] {
                if let BodyRef::Prop(i) = body
                    && let Some(prop) = self.props.get_mut(&i)
                {
                    prop.jointed = true;
                    if prop.def.kind != PropKind::Spinner {
                        // Swings and bridges calm down again.
                        let body = &mut self.world.bodies[prop.body];
                        body.set_linear_damping(0.35);
                        body.set_angular_damping(0.8);
                    }
                }
            }
            let joint = self.make_joint(j, a, b);
            self.world.insert_impulse_joint(a, b, joint);
        }
        self.hazards = def.hazards.iter().map(HazardRuntime::new).collect();
    }

    fn make_joint(&self, j: &JointDef, a: RigidBodyHandle, b: RigidBodyHandle) -> GenericJoint {
        let (anchor_a, anchor_b) = (j.anchor_a.into(), j.anchor_b.into());
        let mut joint: GenericJoint = match j.kind {
            JointKind::Hinge { limits, motor } => {
                let mut hinge = RevoluteJointBuilder::new();
                if let Some((lo, hi)) = limits {
                    hinge = hinge.limits([lo, hi]);
                }
                if let Some(m) = motor {
                    hinge = hinge.motor_velocity(m.speed, 12.0).motor_max_force(m.max_torque);
                }
                hinge.into()
            }
            JointKind::Rope { length } => RopeJointBuilder::new(length).into(),
            JointKind::Weld => {
                let mut weld: GenericJoint = FixedJointBuilder::new().into();
                let relative = self.world.bodies[a].rotation().angle()
                    - self.world.bodies[b].rotation().angle();
                weld.set_local_frame2(Pose::from_rotation(Rotation::new(relative)));
                weld
            }
        };
        joint
            .set_local_anchor1(anchor_a)
            .set_local_anchor2(anchor_b)
            .set_contacts_enabled(j.collide);
        joint
    }

    pub(super) fn move_statics(&mut self) {
        // Kinematic bodies reach their target at the end of the step.
        let t = self.map.time_at(self.tick as f64);
        for &(i, handle) in &self.movers {
            let s = &self.map.def.statics[i];
            let Some(motion) = s.motion else { continue };
            let (pos, rot) = motion.pose(s.pos, s.rot, t);
            let body = &mut self.world.bodies[handle];
            body.set_next_kinematic_position(Pose::new(pos.into(), rot));
        }
    }

    /// Adds a prop while the level is running, replacing the oldest such prop if there are many.
    pub fn spawn_prop(&mut self, def: PropDef) -> PropId {
        let map_props = self.map.def.props.len();
        let mut extra = self.props.keys().filter(|&&id| id as usize >= map_props);
        if extra.clone().count() >= MAX_EXTRA_PROPS
            && let Some(&oldest) = extra.next()
        {
            let pos = self.prop_pos(oldest).unwrap_or_default().into();
            self.remove_prop(oldest);
            self.events.push(GameEvent::PropDestroyed { id: oldest, pos, by: None });
        }
        let id = self.next_prop;
        self.next_prop += 1;
        self.insert_prop(id, def.clone());
        self.events.push(GameEvent::PropSpawned { id, def });
        id
    }

    pub(super) fn insert_prop(&mut self, id: PropId, def: PropDef) {
        let Some(shape) = collider(&def.shape) else { return };
        let (friction, restitution, ..) = material(def.material);
        let (body, _) = self.world.insert(
            RigidBodyBuilder::dynamic()
                .translation(def.pos.into())
                .rotation(def.rot)
                // Motors would have to fight it.
                .angular_damping(if def.kind == PropKind::Spinner { 0.0 } else { 0.4 })
                .user_data(Tag::Prop(id).pack()),
            shape
                .density(def.density)
                .friction(friction)
                .restitution(restitution)
                .collision_groups(layer::solid())
                .active_events(ActiveEvents::COLLISION_EVENTS),
        );
        let prop = Prop {
            body,
            hp: def.hp,
            def: Arc::new(def),
            touched_by: None,
            jointed: false,
            vel: (Vec2::ZERO, 0.0),
            quiet_until: 0,
            fuse: None,
        };
        self.props.insert(id, prop);
    }

    pub fn prop_pos(&self, id: PropId) -> Option<Vec2> {
        Some(self.world.bodies[self.props.get(&id)?.body].translation().into())
    }

    pub(super) fn remove_prop(&mut self, id: PropId) {
        if let Some(prop) = self.props.remove(&id) {
            self.world.remove_body(prop.body);
        }
    }

    /// Drops something from the sky now and then once much of what the map came with is gone, so
    /// that long rounds do not run out of things to throw.
    pub(super) fn resupply(&mut self) {
        if !self.tick.is_multiple_of(RESUPPLY_TICKS) || self.map.def.spawns.is_empty() {
            return;
        }
        let loose = |p: &&PropDef| p.hp.is_some() && p.kind != PropKind::Plank;
        let wanted = self.map.def.props.iter().filter(loose).count() * 6 / 10;
        let present = self.props.values().filter(|p| loose(&&*p.def)).count();
        if present >= wanted {
            return;
        }
        let i = self.rng.random_range(0..self.map.def.spawns.len());
        let x = self.map.def.spawns[i].x + self.rng.random_range(-0.4..=0.4);
        let at = Vec2 { x, y: -self.map.def.half_size.y - 1.5 };
        let (kind, shape, hp) = match self.rng.random_range(0..10) {
            0..6 => (PropKind::Crate, Shape::rect(1.0, 1.0), 110.0),
            6..8 => (PropKind::Barrel, Shape::rect(0.8, 1.05), 140.0),
            _ => (PropKind::ExplosiveBarrel, Shape::rect(0.8, 1.05), 40.0),
        };
        let tilt = self.rng.random_range(-0.5..=0.5);
        self.spawn_prop(PropDef::new(kind, shape, at).density(0.7).hp(hp).rotated(tilt));
    }

    /// Props that fell out of the world are gone for good.
    pub(super) fn drop_lost_props(&mut self) {
        let lost = |p: &Prop| {
            let pos = Vec2::from(self.world.bodies[p.body].translation());
            pos.y > self.map.def.half_size.y + 6.0
        };
        let ids: Vec<PropId> =
            self.props.iter().filter(|(_, p)| lost(p)).map(|(&id, _)| id).collect();
        for id in ids {
            self.remove_prop(id);
        }
    }
}
