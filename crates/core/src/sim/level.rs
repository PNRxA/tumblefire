use super::*;
use crate::protocol::Shape; // not rapier's trait of the same name
use std::sync::Arc;

pub struct Prop {
    pub body: RigidBodyHandle,
    pub def: Arc<PropDef>,
    /// `None` = indestructible.
    pub hp: Option<f32>,
}

impl Prop {
    pub(super) fn state(&self, id: PropId, world: &PhysicsWorld) -> PropState {
        let body = &world.bodies[self.body];
        let hp = match (self.hp, self.def.hp) {
            (Some(hp), Some(max)) => hp / max,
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
    Some(match shape {
        Shape::Ball { radius } => ColliderBuilder::ball(*radius),
        Shape::Box { half } => ColliderBuilder::cuboid(half.x, half.y),
        Shape::Poly { points } => {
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
        for blob in self.blobs.values_mut() {
            blob.body = None;
        }
        self.map = MapInstance { started: self.tick, def: map };
        let def = self.map.def.clone();

        for (i, s) in def.statics.iter().enumerate() {
            let Some(shape) = collider(&s.shape) else { continue };
            // TODO(sim): one_way needs a PhysicsHooks implementation.
            let (friction, restitution) = match s.surface {
                Surface::Normal => (0.9, 0.0),
                Surface::Ice => (0.02, 0.0),
                Surface::Rubber => (0.9, 0.9),
            };
            let body = match s.motion {
                None => RigidBodyBuilder::fixed(),
                Some(_) => RigidBodyBuilder::kinematic_position_based(),
            };
            let (pos, rot) = s.motion.map_or((s.pos, s.rot), |m| m.pose(s.pos, s.rot, 0.0));
            let (handle, _) = self.world.insert(
                body.translation(pos.into()).rotation(rot).user_data(Tag::Static(i as u16).pack()),
                shape.friction(friction).restitution(restitution).collision_groups(layer::solid()),
            );
            if s.motion.is_some() {
                self.movers.push((i, handle));
            }
        }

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
            let joint = self.make_joint(j, a, b);
            self.world.insert_impulse_joint(a, b, joint);
        }
        // TODO(sim): bounce_pads and hazards.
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
                    hinge = hinge.motor_velocity(m.speed, 1.0).motor_max_force(m.max_torque);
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

    /// Adds a prop while the level is running.
    pub fn spawn_prop(&mut self, def: PropDef) -> PropId {
        let id = self.next_prop;
        self.next_prop += 1;
        self.insert_prop(id, def.clone());
        self.events.push(GameEvent::PropSpawned { id, def });
        id
    }

    fn insert_prop(&mut self, id: PropId, def: PropDef) {
        let Some(shape) = collider(&def.shape) else { return };
        let (body, _) = self.world.insert(
            RigidBodyBuilder::dynamic()
                .translation(def.pos.into())
                .rotation(def.rot)
                .user_data(Tag::Prop(id).pack()),
            shape.density(def.density).friction(0.7).collision_groups(layer::solid()),
        );
        self.props.insert(id, Prop { body, hp: def.hp, def: Arc::new(def) });
    }

    pub(super) fn remove_prop(&mut self, id: PropId) {
        if let Some(prop) = self.props.remove(&id) {
            self.world.remove_body(prop.body);
        }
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
