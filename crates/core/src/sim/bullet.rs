use super::*;
use rand::RngExt;

const LIFETIME_TICKS: u32 = crate::ticks(4.0);
const DENSITY: f32 = 1.0;
const DEFLECT_SPEED: f32 = 24.0;

pub struct Bullet {
    pub(super) body: RigidBodyHandle,
    pub owner: PlayerId,
    pub kind: BulletFlags,
    pub radius: f32,
    damage: f32,
    knockback: f32,
    bounces: u8,
    ticks_left: u32,
    /// Velocity before the physics step, since a hit has already altered it afterwards.
    vel: Vec2,
}

impl Bullet {
    pub(super) fn state(&self, id: BulletId, world: &PhysicsWorld) -> BulletState {
        let body = &world.bodies[self.body];
        BulletState {
            id,
            owner: self.owner,
            kind: self.kind,
            pos: Vec2::from(body.translation()).into(),
            vel: Vec2::from(body.linvel()).into(),
            radius: self.radius.into(),
        }
    }
}

impl Sim {
    /// Spawns the pellets of one trigger pull. Recoil is the caller's business.
    pub(super) fn shoot(&mut self, owner: PlayerId, pos: Vec2, aim: f32, stats: &Stats) {
        let muzzle = pos + Vec2::from_angle(aim) * (stats.radius + stats.bullet_radius + 0.05);
        for _ in 0..stats.pellets {
            let angle = aim + self.rng.random_range(-1.0..=1.0) * stats.spread;
            self.spawn_bullet(owner, muzzle, Vec2::from_angle(angle) * stats.bullet_speed, stats);
        }
        self.events.push(GameEvent::ShotFired {
            id: owner,
            pos: muzzle.into(),
            dir: aim.into(),
            kind: stats.bullet_kind,
            pellets: stats.pellets,
        });
    }

    fn spawn_bullet(&mut self, owner: PlayerId, pos: Vec2, vel: Vec2, stats: &Stats) {
        while self.bullets.contains_key(&self.next_bullet) {
            self.next_bullet = self.next_bullet.wrapping_add(1);
        }
        let id = self.next_bullet;
        self.next_bullet = id.wrapping_add(1);
        let (body, _) = self.world.insert(
            RigidBodyBuilder::dynamic()
                .translation(pos.into())
                .linvel(vel.into())
                .gravity_scale(stats.bullet_gravity)
                .ccd_enabled(true)
                .can_sleep(false)
                .user_data(Tag::Bullet(id).pack()),
            ColliderBuilder::ball(stats.bullet_radius)
                .density(DENSITY)
                .friction(0.0)
                .friction_combine_rule(CoefficientCombineRule::Min)
                .restitution(1.0)
                .restitution_combine_rule(CoefficientCombineRule::Max)
                .collision_groups(layer::bullet())
                .active_events(ActiveEvents::COLLISION_EVENTS),
        );
        let bullet = Bullet {
            body,
            owner,
            kind: stats.bullet_kind,
            radius: stats.bullet_radius,
            damage: stats.damage,
            knockback: stats.knockback,
            bounces: stats.bounces,
            ticks_left: LIFETIME_TICKS,
            vel,
        };
        self.bullets.insert(id, bullet);
    }

    fn remove_bullet(&mut self, id: BulletId) {
        if let Some(bullet) = self.bullets.remove(&id) {
            self.world.remove_body(bullet.body);
        }
    }

    pub(super) fn deflect_bullet(&mut self, id: BulletId, by: PlayerId, away: Vec2) {
        let Some(bullet) = self.bullets.get_mut(&id) else { return };
        bullet.owner = by;
        bullet.kind |= BulletFlags::DEFLECTED;
        bullet.vel = away * bullet.vel.length().max(DEFLECT_SPEED);
        bullet.ticks_left = LIFETIME_TICKS;
        let body = &mut self.world.bodies[bullet.body];
        body.set_linvel(bullet.vel.into(), true);
        let pos = Vec2::from(body.translation()).into();
        self.events.push(GameEvent::BulletDeflected { bullet: id, by, pos });
    }

    pub(super) fn resolve_bullet_contacts(&mut self, contacts: Vec<Contact>) {
        for c in contacts {
            // Orient the contact so that the normal points at the bullet. Colliders of entities
            // removed earlier in this loop no longer resolve to a tag.
            let (id, other, normal) = match (self.tag_of(c.a), self.tag_of(c.b)) {
                (Some(Tag::Bullet(id)), Some(other)) => (id, other, -c.normal),
                (Some(other), Some(Tag::Bullet(id))) => (id, other, c.normal),
                _ => continue,
            };
            self.bullet_hit(id, other, normal);
        }
    }

    fn bullet_hit(&mut self, id: BulletId, other: Tag, normal: Vec2) {
        let Some(bullet) = self.bullets.get_mut(&id) else { return };
        let pos = Vec2::from(self.world.bodies[bullet.body].translation());
        let dir = bullet.vel.normalize_or(-normal);
        let normal = normal.normalize_or(-dir);
        let (owner, damage) = (bullet.owner, bullet.damage);
        let impulse = Vector::from(dir * bullet.knockback);

        let target = match other {
            Tag::Static(_) if bullet.bounces > 0 => {
                bullet.bounces -= 1;
                if bullet.bounces == 0 {
                    bullet.kind -= BulletFlags::BOUNCY;
                }
                self.events.push(GameEvent::BulletBounced {
                    bullet: id,
                    pos: pos.into(),
                    normal: normal.angle().into(),
                });
                return;
            }
            Tag::Static(_) => HitTarget::World,
            Tag::Blob(p) => HitTarget::Player(p),
            Tag::Prop(p) => HitTarget::Prop(p),
            Tag::Bullet(b) => HitTarget::Bullet(b),
        };
        self.remove_bullet(id);
        self.events.push(GameEvent::BulletHit {
            bullet: id,
            pos: pos.into(),
            normal: normal.angle().into(),
            target,
            consumed: true,
        });
        match target {
            HitTarget::Player(p) => {
                if let Some(body) = self.blobs.get(&p).and_then(|b| b.body) {
                    self.world.bodies[body].apply_impulse(impulse, true);
                }
                self.damage_blob(p, damage, Some(owner), DamageKind::Bullet, dir);
            }
            HitTarget::Prop(p) => {
                if let Some(prop) = self.props.get(&p) {
                    self.world.bodies[prop.body].apply_impulse_at_point(impulse, pos.into(), true);
                }
                self.damage_prop(p, damage, Some(owner));
            }
            HitTarget::World | HitTarget::Bullet(_) => {}
        }
    }

    /// Ages bullets, drops the old and the lost, and remembers velocities for the next step.
    pub(super) fn expire_bullets(&mut self) {
        let mut expired = vec![];
        for (&id, bullet) in &mut self.bullets {
            let body = &self.world.bodies[bullet.body];
            let pos = Vec2::from(body.translation());
            bullet.vel = body.linvel().into();
            bullet.ticks_left -= 1;
            if bullet.ticks_left == 0 || self.map.def.is_out(pos) {
                expired.push((id, pos));
            }
        }
        for (id, pos) in expired {
            self.remove_bullet(id);
            self.events.push(GameEvent::BulletExpired { bullet: id, pos: pos.into() });
        }
    }
}
