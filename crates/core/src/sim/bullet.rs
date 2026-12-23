use super::blob::Shot;
use super::damage::{Afflictions, Explosion};
use super::*;
use rand::RngExt;
use rapier2d::parry::query::ShapeCastOptions;
use rapier2d::parry::shape::Ball;
use std::sync::Arc;

/// Live bullets in the whole world. Beyond this, the oldest make room for new shots.
const MAX_BULLETS: usize = 120;
const DEFLECT_SPEED: f32 = 26.0;
/// Ticks during which a bullet ignores a body it has just passed through.
const PIERCE_TICKS: u32 = 14;
const HOMING_RANGE: f32 = 13.0;
/// Age at which boomerangs turn around.
const BOOMERANG_TICKS: u32 = crate::ticks(0.5);
/// Most that distance can add to damage, share.
const MAX_DISTANCE_BONUS: f32 = 1.5;
const MAX_BULLET_DAMAGE: f32 = 600.0;
/// Bounces off rubber are free, up to a point.
const RUBBER_BOUNCES: u8 = 8;
/// Largest that bullets grow on their way, as a multiple and in metres.
const MAX_SWELL: (f32, f32) = (3.0, 0.6);
/// Bodies further away are nothing to turn to after a bounce, m.
const SEEK_RANGE: f32 = 14.0;
/// Time without much control after being pulled by a tether.
const YANK_TICKS: u32 = 14;
/// Below this share of health somebody is easy prey.
const WEAK: f32 = 0.4;
/// Between two bullets put back into the magazine.
const POCKET_INTERVAL: u32 = 6;
const ARC_RANGE: f32 = 5.5;
/// Bullets that speed up stop doing so at this speed, m/s.
const MAX_ACCELERATED: f32 = 62.0;
/// How fast bullets weave, rad/s.
const WOBBLE_RATE: f32 = 15.0;
const WELL_RADIUS: f32 = 3.4;
const SWAP_INTERVAL: u32 = crate::ticks(0.8);
/// Direct hits, blasts and wall bounces one bullet can go through in one step.
const MAX_HITS_PER_STEP: u32 = 5;

/// Not a rapier body: it sweeps through the world on its own.
#[derive(Clone)]
pub struct Bullet {
    pub pos: Vec2,
    pub vel: Vec2,
    pub owner: PlayerId,
    pub kind: BulletFlags,
    pub radius: f32,
    /// When it was fired.
    base_radius: f32,
    /// Of the shooter, at the time of the shot.
    stats: Arc<Stats>,
    damage: f32,
    bounces: u8,
    rubber_bounces: u8,
    pierce: u8,
    split: u8,
    age: u32,
    ticks_left: u32,
    travelled: f32,
    /// Bodies it does not collide with, until the given age.
    ignore: Vec<(Tag, u32)>,
    stuck: Option<Stuck>,
    /// Boomerangs on their way back.
    returning: bool,
}

#[derive(Clone)]
struct Stuck {
    /// Body it clings to, with the place in that body's local space. `None` once that is gone.
    anchor: Option<(RigidBodyHandle, Vec2)>,
    tag: Tag,
    /// Which way its pieces go, if it has any.
    out: Vec2,
    ticks_left: u32,
}

/// What became of a bullet after a hit.
enum Fate {
    Gone,
    Stuck,
    /// Continue with the velocity it now has.
    Flying,
}

impl Bullet {
    pub(super) fn state(&self, id: BulletId) -> BulletState {
        BulletState {
            id,
            owner: self.owner,
            kind: self.kind,
            pos: self.pos.into(),
            vel: self.vel.into(),
            radius: self.radius.into(),
        }
    }

    fn current_damage(&self) -> f32 {
        let far = (self.stats.distance_damage * self.travelled).min(MAX_DISTANCE_BONUS);
        (self.damage * (1.0 + far)).min(MAX_BULLET_DAMAGE)
    }

    /// What it adds to the push it gives.
    fn lift(&self) -> Vec2 {
        Vec2 { x: 0.0, y: -self.stats.lift * damage::BASE_MASS }
    }

    /// Goes through a body.
    fn pass(&mut self, body: Tag) {
        self.pierce -= 1;
        self.kind.set(BulletFlags::PIERCING, self.pierce > 0);
        self.ignore.push((body, self.age + PIERCE_TICKS));
    }

    /// Forgets that it came from its owner: from now on it can hit them.
    fn arm(&mut self) {
        let owner = Tag::Blob(self.owner);
        self.ignore.retain(|i| i.0 != owner);
    }
}

impl Sim {
    /// Spawns the pellets of one volley. Recoil is the caller's business.
    pub(super) fn shoot(&mut self, owner: PlayerId, pos: Vec2, aim: f32, shot: &Shot) {
        let stats = &shot.stats;
        // Stay smaller than the shooter, or it would touch the floor from the start.
        let radius = (stats.bullet_radius * shot.size).min(stats.radius * 0.8);
        let reach = Vec2::from_angle(aim) * (stats.radius + radius + 0.05);
        // Do not reach through walls.
        let muzzle = match self.sweep(pos, reach, 1.0, radius, &[Tag::Blob(owner)], stats.ghost) {
            Some((_, t, _)) => pos + reach * (t - 0.05).max(0.0),
            None => pos + reach,
        };
        let mut kind = stats.bullet_kind;
        kind.set(BulletFlags::HEAVY, kind.contains(BulletFlags::HEAVY) || shot.size > 1.0);
        for i in 0..stats.pellets + stats.back_shots {
            // The last ones go out of the other end.
            let back = i >= stats.pellets;
            // Spread the pellets evenly, with some noise, so that shotguns are dependable.
            let noise = self.rng.random_range(-1.0..=1.0);
            let slot = match stats.pellets {
                _ if back => noise,
                1 => noise,
                n => ((i as f32 + 0.5 + noise * 0.4) / n as f32) * 2.0 - 1.0,
            };
            let speed = if stats.pellets > 1 { 1.0 + noise * 0.08 } else { 1.0 };
            let turn = if back { std::f32::consts::PI } else { 0.0 };
            let dir = Vec2::from_angle(aim + slot * stats.spread + turn);
            let muzzle = if back { self.behind(pos, reach, radius, owner, stats) } else { muzzle };
            let bullet = Bullet {
                pos: muzzle,
                vel: dir * (stats.bullet_speed * speed),
                owner,
                kind,
                radius,
                base_radius: radius,
                damage: stats.damage * shot.damage,
                bounces: stats.bounces,
                rubber_bounces: RUBBER_BOUNCES,
                pierce: stats.pierce,
                split: stats.split,
                age: 0,
                ticks_left: crate::ticks(stats.bullet_lifetime),
                travelled: 0.0,
                ignore: vec![(Tag::Blob(owner), u32::MAX)],
                stuck: None,
                returning: false,
                stats: stats.clone(),
            };
            if !self.predicting {
                self.insert_bullet(bullet);
            }
        }
        self.events.push(GameEvent::ShotFired {
            id: owner,
            pos: muzzle.into(),
            dir: aim.into(),
            kind,
            pellets: stats.pellets,
        });
    }

    /// The muzzle on the other side.
    fn behind(&self, pos: Vec2, reach: Vec2, radius: f32, owner: PlayerId, s: &Stats) -> Vec2 {
        let hit = self.sweep(pos, -reach, 1.0, radius, &[Tag::Blob(owner)], s.ghost);
        pos - reach * hit.map_or(1.0, |hit| (hit.1 - 0.05).max(0.0))
    }

    fn insert_bullet(&mut self, bullet: Bullet) {
        if self.bullets.len() >= MAX_BULLETS
            && let Some((&oldest, b)) = self.bullets.iter().max_by_key(|(_, b)| b.age)
        {
            let pos = b.pos.into();
            self.bullets.remove(&oldest);
            self.events.push(GameEvent::BulletExpired { bullet: oldest, pos });
        }
        let after = |id: BulletId| (id + 1) % FIRST_CLIENT_BULLET;
        while self.bullets.contains_key(&self.next_bullet) {
            self.next_bullet = after(self.next_bullet);
        }
        self.bullets.insert(self.next_bullet, bullet);
        self.next_bullet = after(self.next_bullet);
    }

    /// Turns a bullet around. `reflect` is the pulse owner's bonus and aim, if they have one.
    pub(super) fn deflect_bullet(
        &mut self,
        id: BulletId,
        by: PlayerId,
        away: Vec2,
        reflect: Option<(f32, Vec2)>,
    ) {
        let Some(bullet) = self.bullets.get_mut(&id) else { return };
        let (bonus, dir) = reflect.unwrap_or((0.0, away));
        bullet.owner = by;
        bullet.kind |= BulletFlags::DEFLECTED;
        bullet.damage *= 1.0 + bonus;
        bullet.vel = dir * bullet.vel.length().max(DEFLECT_SPEED);
        bullet.ticks_left = crate::ticks(bullet.stats.bullet_lifetime);
        bullet.age = 0;
        bullet.returning = false;
        bullet.stuck = None;
        // The old owner is fair game now, the new one is safe.
        bullet.ignore = vec![(Tag::Blob(by), u32::MAX)];
        self.events.push(GameEvent::BulletDeflected { bullet: id, by, pos: bullet.pos.into() });
    }

    /// First thing a ball hits on its way: what, when, and the surface normal. A `ghost` passes
    /// through the level.
    pub(super) fn sweep(
        &self,
        pos: Vec2,
        vel: Vec2,
        time: f32,
        radius: f32,
        ignore: &[Tag],
        ghost: bool,
    ) -> Option<(ColliderHandle, f32, Vec2)> {
        let options = ShapeCastOptions {
            max_time_of_impact: time,
            stop_at_penetration: false,
            compute_impact_geometry_on_penetration: true,
            ..Default::default()
        };
        let bodies = &self.world.bodies;
        let allowed = |_: ColliderHandle, c: &Collider| {
            let tag = c.parent().and_then(|b| Tag::unpack(bodies[b].user_data));
            tag.is_some_and(|t| !(ignore.contains(&t) || ghost && matches!(t, Tag::Static(_))))
        };
        let filter = QueryFilter::new().groups(layer::bullet()).predicate(&allowed);
        let (collider, hit) = self.world.cast_shape(
            &Pose::from_translation(pos.into()),
            vel.into(),
            &Ball::new(radius),
            options,
            filter,
        )?;
        let normal = Vec2::from(hit.normal1).normalize_or(-vel).normalize_or(Vec2::ZERO);
        Some((collider, hit.time_of_impact, normal))
    }

    pub(super) fn advance_bullets(&mut self) {
        let ids: Vec<BulletId> = self.bullets.keys().copied().collect();
        for id in ids {
            // Out of the map while it is being worked on; may be evicted by its own fragments.
            let Some(mut bullet) = self.bullets.remove(&id) else { continue };
            if self.advance_bullet(id, &mut bullet) {
                self.bullets.insert(id, bullet);
            }
        }
    }

    /// Returns whether the bullet still exists.
    fn advance_bullet(&mut self, id: BulletId, b: &mut Bullet) -> bool {
        b.age += 1;
        if b.stuck.is_some() {
            return self.advance_stuck(id, b);
        }
        b.ticks_left = b.ticks_left.saturating_sub(1);
        if b.ticks_left == 0 {
            // Grenades that found nothing to stick to still go off.
            if b.kind.contains(BulletFlags::STICKY) {
                self.detonate(id, b);
            } else {
                self.expire(id, b);
            }
            return false;
        }

        self.steer_bullet(b);
        if b.returning && self.caught(b) {
            self.expire(id, b);
            return false;
        }

        let mut time = DT * self.bullet_pace(b);
        for _ in 0..MAX_HITS_PER_STEP {
            let ignore: Vec<Tag> = b.ignore.iter().filter(|i| i.1 > b.age).map(|i| i.0).collect();
            let mut hit = self.sweep(b.pos, b.vel, time, b.radius, &ignore, b.stats.ghost);
            let reached = hit.map_or(time, |h| h.1.clamp(0.0, time));
            // Things that rapier knows nothing about.
            let passage = self.passage(b.pos, b.vel, b.radius, reached, 0.0);
            let reached = passage.as_ref().map_or(reached, |p| p.0);
            if let Some((flown, decoy)) = self.intercept(b, reached) {
                b.pos += b.vel * flown;
                self.stopped(id, b, decoy);
                return false;
            }
            if passage.is_some() {
                hit = None;
            }
            let flown = reached;
            b.pos += b.vel * flown;
            b.travelled += b.vel.length() * flown;
            time -= flown;
            if b.stats.swell > 0.0 {
                let size = (1.0 + b.stats.swell * b.travelled).min(MAX_SWELL.0);
                b.radius = (b.base_radius * size).min(MAX_SWELL.1.max(b.base_radius));
            }
            if let Some((_, p)) = passage {
                let from = b.pos.into();
                (b.pos, b.vel) = (p.pos, p.vel);
                b.arm();
                self.events.push(GameEvent::BulletTeleported {
                    bullet: id,
                    from,
                    to: b.pos.into(),
                });
                continue;
            }
            let Some((collider, _, normal)) = hit else { break };
            match self.bullet_hit(id, b, collider, normal) {
                Fate::Gone => return false,
                Fate::Stuck => return true,
                Fate::Flying => {}
            }
        }
        if self.map.def.is_out(b.pos) || !(b.pos.x.is_finite() && b.pos.y.is_finite()) {
            self.expire(id, b);
            return false;
        }
        true
    }

    /// Gravity, drag, homing and the return of boomerangs.
    fn steer_bullet(&self, b: &mut Bullet) {
        let speed = b.vel.length();
        if b.stats.boomerang && b.age >= BOOMERANG_TICKS {
            let home = self.blob_pos(b.owner).filter(|_| self.blobs[&b.owner].alive());
            if let Some(home) = home {
                if !b.returning {
                    b.returning = true;
                    // It may hit everybody again on the way back.
                    b.ignore.retain(|i| i.1 == u32::MAX);
                }
                let wish = (home - b.pos).normalize_or(Vec2::ZERO) * b.stats.bullet_speed;
                b.vel = b.vel.lerp(wish, 0.12);
                return;
            }
        }
        let gravity = self.steer_by_zones(b);
        b.vel.y += GRAVITY * gravity * b.stats.bullet_gravity * DT;
        b.vel = b.vel * (1.0 - b.stats.bullet_drag * DT);
        if b.stats.accelerate > 0.0 && b.vel.length() < MAX_ACCELERATED {
            b.vel = b.vel * (1.0 + b.stats.accelerate * DT);
        }
        if b.stats.wobble > 0.0 {
            let turn = b.stats.wobble * crate::math::cos(b.age as f32 * DT * WOBBLE_RATE);
            b.vel = b.vel.rotated(turn * DT);
        }
        if b.stats.homing <= 0.0 {
            return;
        }
        let dir = b.vel.normalize_or(Vec2::ZERO);
        let target = self
            .blobs
            .iter()
            .filter(|&(&id, _)| !self.truce.allies(id, b.owner))
            .filter(|&(&id, blob)| id != b.owner && blob.alive() && blob.shield_ticks == 0)
            .filter_map(|(&id, _)| self.blob_pos(id))
            .map(|p| p - b.pos)
            // Not backwards, or missed bullets would circle for ever.
            .filter(|d| d.length() < HOMING_RANGE && d.normalize_or(dir).dot(dir) > -0.1)
            .min_by(|x, y| x.length().total_cmp(&y.length()));
        if let Some(to) = target {
            let diff = crate::math::lerp_angle(b.vel.angle(), to.angle(), 1.0) - b.vel.angle();
            let max = b.stats.homing * DT;
            let turned = Vec2::from_angle(b.vel.angle() + diff.clamp(-max, max));
            b.vel = turned * b.vel.length().max(speed);
        }
    }

    fn caught(&self, b: &Bullet) -> bool {
        self.blob_pos(b.owner).is_some_and(|p| p.distance(b.pos) < b.radius + 0.8)
    }

    fn expire(&mut self, id: BulletId, b: &Bullet) {
        self.events.push(GameEvent::BulletExpired { bullet: id, pos: b.pos.into() });
    }

    /// Swallowed by a decoy or a moon.
    fn stopped(&mut self, id: BulletId, b: &Bullet, decoy: Option<u16>) {
        self.events.push(GameEvent::BulletHit {
            bullet: id,
            pos: b.pos.into(),
            normal: (-b.vel).angle().into(),
            target: HitTarget::World,
            consumed: true,
        });
        if b.stats.explosive_radius > 0.0 {
            self.burst(b, None);
        }
        if let Some(decoy) = decoy {
            self.end_gadget(decoy, true);
        }
    }

    fn advance_stuck(&mut self, id: BulletId, b: &mut Bullet) -> bool {
        let Some(stuck) = &mut b.stuck else { return true };
        if let Some((body, local)) = stuck.anchor {
            match self.world.bodies.get(body) {
                Some(body) => b.pos = (body.position() * Vector::from(local)).into(),
                // Whatever it clung to is gone: hang in the air until the fuse runs out.
                None => stuck.anchor = None,
            }
        }
        stuck.ticks_left = stuck.ticks_left.saturating_sub(1);
        if stuck.ticks_left > 0 {
            return true;
        }
        self.detonate(id, b);
        false
    }

    /// What sticky bullets do when they meet something. Buttons and the like notice at once;
    /// everything else that a hit does has to wait for [`Sim::detonate`].
    fn stick(
        &mut self,
        id: BulletId,
        b: &mut Bullet,
        collider: ColliderHandle,
        tag: Tag,
        normal: Vec2,
    ) -> Fate {
        let solid = match tag {
            Tag::Static(i) => {
                self.disturb(i);
                self.shoot_plates(b.pos, b.radius);
                true
            }
            Tag::Prop(i) => {
                if b.stats.prop_fuse > 0.0 {
                    self.prime_prop(i, b.stats.prop_fuse, b.owner);
                }
                self.props.get(&i).is_some_and(|p| p.hp.is_none())
            }
            Tag::Blob(_) => false,
        };
        // Rubber is as good to stick to as anything.
        if solid && b.bounces > 0 && self.bounce_or_not(id, b, normal, self.is_rubber(tag)) {
            return Fate::Flying;
        }
        let dir = b.vel.normalize_or(-normal);
        let bodies = &self.world.bodies;
        let stuck = Stuck {
            anchor: self.world.colliders[collider]
                .parent()
                .map(|h| (h, bodies[h].position().inverse_transform_point(b.pos.into()).into())),
            tag,
            out: if matches!(tag, Tag::Static(_)) { reflect(dir, normal) } else { dir },
            ticks_left: crate::ticks(b.stats.sticky_time),
        };
        // This one is not among the others while it is on its way.
        let room = self.bullets.len() + 1 < MAX_BULLETS;
        if b.pierce > 0 && room && !matches!(tag, Tag::Static(_)) {
            // Some of it stays here, the rest flies on.
            let mut rest = b.clone();
            (rest.vel, rest.stuck, rest.pierce) = (Vec2::ZERO, Some(stuck), 0);
            rest.kind -= BulletFlags::PIERCING;
            self.insert_bullet(rest);
            b.split = 0;
            b.kind -= BulletFlags::SPLITTING;
            b.pass(tag);
            return Fate::Flying;
        }
        (b.vel, b.stuck) = (Vec2::ZERO, Some(stuck));
        self.place_well(b);
        Fate::Stuck
    }

    /// The end of a sticky bullet, which is when it counts as a hit on what it stuck to.
    fn detonate(&mut self, id: BulletId, b: &mut Bullet) {
        self.expire(id, b);
        let stuck = b.stuck.take();
        // Whoever has died since then is not there any more, even if they are back in the arena.
        let victim = match &stuck {
            Some(Stuck { anchor: Some(_), tag: Tag::Blob(p), .. }) => Some(*p),
            _ => None,
        };
        let healed = victim.filter(|&p| self.heals(&b.stats, b.owner, p));
        let blast = self.blast_of(b, healed);
        let force = blast.force;
        let damage = blast.damage * victim.map_or(1.0, |p| self.spite(&b.stats, b.owner, p));
        // Now, while everybody is still where they are.
        self.explode(blast);
        let Some(stuck) = stuck else { return };
        if let Some(p) = victim {
            if healed.is_some() {
                self.heal_blob(p, b.stats.ally_heal);
            } else {
                self.rob(b, p);
                self.arc(b, p, damage);
            }
            let mut push = b.lift();
            if let Some(home) = self.blob_pos(b.owner).filter(|_| b.stats.tether > 0.0) {
                // The blast has just pushed the other way.
                let pull = b.stats.knockback + force * damage::BASE_MASS;
                push += (home - b.pos).normalize_or(Vec2::ZERO) * pull;
            }
            self.push(p, push, Some(b.owner));
        }
        if b.split > 0 {
            self.split_bullet(b, stuck.out, stuck.tag);
        }
        self.displace(b, victim);
    }

    /// The explosion of a bullet.
    fn blast_of(&self, b: &Bullet, spare: Option<PlayerId>) -> Explosion {
        let damage = b.current_damage() * b.stats.explosive_damage;
        Explosion {
            pos: b.pos,
            radius: b.stats.explosive_radius,
            damage,
            force: (b.stats.knockback * 2.2).clamp(4.0, 22.0),
            owner: Some(b.owner),
            spare,
            afflictions: Afflictions::new(&b.stats, damage),
            stats: Some(b.stats.clone()),
        }
    }

    fn burst(&mut self, b: &Bullet, spare: Option<PlayerId>) {
        self.queue_explosion(0, self.blast_of(b, spare));
    }

    fn is_rubber(&self, tag: Tag) -> bool {
        let Tag::Static(i) = tag else { return false };
        self.map.def.statics.get(i as usize).is_some_and(|s| s.surface == Surface::Rubber)
    }

    fn bullet_hit(
        &mut self,
        id: BulletId,
        b: &mut Bullet,
        collider: ColliderHandle,
        normal: Vec2,
    ) -> Fate {
        let Some(tag) = self.tag_of(collider) else { return Fate::Gone };
        if let Tag::Blob(p) = tag {
            let slips = self.blobs.get(&p).map_or(0.0, |b| b.stats.slippery);
            if slips > 0.0 && self.rng.random_bool(slips as f64) {
                b.ignore.push((tag, b.age + PIERCE_TICKS));
                self.events.push(GameEvent::Slipped { id: p, pos: b.pos.into() });
                return Fate::Flying;
            }
        }
        let dir = b.vel.normalize_or(-normal);
        let (pos, angle) = (b.pos.into(), normal.angle().into());

        if b.stats.sticky_time > 0.0 {
            return self.stick(id, b, collider, tag, normal);
        }

        let target = match tag {
            Tag::Static(i) => {
                self.disturb(i);
                self.hurt_brick(i, b.current_damage() * b.stats.wreck, Some(b.owner));
                self.shoot_plates(b.pos, b.radius);
                if self.bounce_or_not(id, b, normal, self.is_rubber(tag)) {
                    return Fate::Flying;
                }
                HitTarget::World
            }
            Tag::Prop(i) => {
                let solid = self.props.get(&i).is_some_and(|p| p.hp.is_none());
                self.shove_prop(i, b, dir);
                if solid && self.bounce_or_not(id, b, normal, false) {
                    return Fate::Flying;
                }
                HitTarget::Prop(i)
            }
            Tag::Blob(i) => HitTarget::Player(i),
        };
        let pierces = b.pierce > 0 && target != HitTarget::World;
        self.events.push(GameEvent::BulletHit {
            bullet: id,
            pos,
            normal: angle,
            target,
            consumed: !pierces,
        });

        let mut damage = b.current_damage();
        let mut spare = None;
        match target {
            HitTarget::Player(p) => {
                spare = Some(p);
                damage *= self.spite(&b.stats, b.owner, p);
                // A tether pulls instead.
                let way = if b.stats.tether > 0.0 { -dir } else { dir };
                self.push(p, way * b.stats.knockback + b.lift(), Some(b.owner));
                if self.heals(&b.stats, b.owner, p) {
                    self.heal_blob(p, b.stats.ally_heal);
                } else {
                    self.damage_blob(p, damage, Some(b.owner), DamageKind::Bullet, dir);
                    self.rob(b, p);
                    self.arc(b, p, damage);
                    self.afflict(p, Afflictions::new(&b.stats, damage), Some(b.owner));
                }
            }
            HitTarget::Prop(p) => {
                self.damage_prop(p, damage * b.stats.wreck, Some(b.owner));
                if b.stats.prop_fuse > 0.0 {
                    self.prime_prop(p, b.stats.prop_fuse, b.owner);
                }
            }
            HitTarget::World | HitTarget::Bullet(_) => {}
        }
        if b.stats.explosive_radius > 0.0 {
            self.burst(b, spare);
        }
        if b.split > 0 {
            let out = if target == HitTarget::World { reflect(dir, normal) } else { dir };
            self.split_bullet(b, out, tag);
        }
        if !pierces {
            self.place_well(b);
        }
        self.displace(b, spare);
        if pierces {
            b.pass(tag);
            return Fate::Flying;
        }
        Fate::Gone
    }

    fn place_well(&mut self, b: &Bullet) {
        if b.stats.well > 0.0 {
            let life = crate::ticks(b.stats.well);
            self.place_gadget(GadgetKind::Well, b.owner, b.pos, WELL_RADIUS, life, 0.0);
        }
    }

    /// Where a hit takes the shooter, and the `victim` if there is one.
    fn displace(&mut self, b: &Bullet, victim: Option<PlayerId>) {
        if b.stats.tether > 0.0 {
            self.yank(b.owner, b.pos, b.stats.tether);
        }
        if let Some(p) = victim.filter(|_| b.stats.swap) {
            self.swap(b.owner, p);
        }
    }

    /// Whether bullets do good to somebody, and nothing else.
    pub(super) fn heals(&self, stats: &Stats, owner: PlayerId, id: PlayerId) -> bool {
        stats.ally_heal > 0.0 && self.truce.allies(owner, id)
    }

    /// Factor on damage to somebody in particular.
    pub(super) fn spite(&self, stats: &Stats, owner: PlayerId, victim: PlayerId) -> f32 {
        let (Some(me), Some(them)) = (self.blobs.get(&owner), self.blobs.get(&victim)) else {
            return 1.0;
        };
        let mut factor = 1.0;
        if me.last_hit.is_some_and(|h| h.0 == victim) {
            factor += stats.grudge;
        }
        if them.hp < them.stats.max_hp * WEAK {
            factor += stats.finisher;
        }
        factor
    }

    /// What a hit does to magazines.
    fn rob(&mut self, b: &Bullet, victim: PlayerId) {
        let spared = self.truce.spares(victim, Some(b.owner), DamageKind::Bullet);
        if spared || victim == b.owner {
            return;
        }
        if let Some(them) = self.blobs.get_mut(&victim).filter(|x| x.shield_ticks == 0) {
            them.ammo = them.ammo.saturating_sub(b.stats.fumble);
        }
        let tick = self.tick;
        if let Some(me) = self.blobs.get_mut(&b.owner)
            && b.stats.pickpocket
            && tick >= me.pocket_from
            && me.reload == 0.0
            && me.ammo < me.stats.magazine
        {
            me.ammo += 1;
            me.pocket_from = tick + POCKET_INTERVAL;
        }
    }

    /// Hits jump on to whoever else is close.
    fn arc(&mut self, b: &Bullet, victim: PlayerId, damage: f32) {
        if b.stats.arc <= 0.0 {
            return;
        }
        let from = b.pos;
        let near = self
            .blobs
            .iter()
            .filter(|(id, x)| **id != victim && **id != b.owner && x.alive())
            .filter(|(id, _)| !self.truce.allies(b.owner, **id))
            .filter_map(|(&id, _)| Some((id, self.blob_pos(id)?)))
            .filter(|(_, p)| p.distance(from) < ARC_RANGE)
            .min_by(|x, y| x.1.distance(from).total_cmp(&y.1.distance(from)));
        if let Some((id, to)) = near {
            self.events.push(GameEvent::Arced { from: from.into(), to: to.into() });
            let way = (to - from).normalize_or(Vec2::ZERO);
            self.damage_blob(id, damage * b.stats.arc, Some(b.owner), DamageKind::Bullet, way);
        }
    }

    fn shove_prop(&mut self, id: PropId, b: &Bullet, dir: Vec2) {
        let Some(prop) = self.props.get_mut(&id) else { return };
        prop.touched_by = Some((b.owner, self.tick));
        let body = &mut self.world.bodies[prop.body];
        // Light props would otherwise leave the arena at the first touch.
        let impulse = (b.stats.knockback * b.stats.prop_force).min(body.mass() * 24.0);
        body.apply_impulse_at_point((dir * impulse).into(), b.pos.into(), true);
    }

    /// Bounces if the bullet still can. A bullet that splits does so instead.
    fn bounce_or_not(&mut self, id: BulletId, b: &mut Bullet, normal: Vec2, rubber: bool) -> bool {
        if b.split > 0 {
            return false;
        }
        if rubber && b.rubber_bounces > 0 {
            b.rubber_bounces -= 1;
        } else if b.bounces > 0 {
            b.bounces -= 1;
        } else {
            return false;
        }
        b.damage *= 1.0 + b.stats.bounce_damage;
        b.kind.set(BulletFlags::BOUNCY, b.bounces > 0);
        b.vel = reflect(b.vel, normal);
        b.pos += normal * 0.01;
        b.arm();
        if b.stats.seeking {
            self.seek(b, normal);
        }
        self.events.push(GameEvent::BulletBounced {
            bullet: id,
            pos: b.pos.into(),
            normal: normal.angle().into(),
        });
        true
    }

    /// After a bounce: straight at whoever is closest, unless there is a wall in the way.
    fn seek(&self, b: &mut Bullet, normal: Vec2) {
        let speed = b.vel.length();
        let target = self
            .blobs
            .iter()
            .filter(|&(&id, _)| !self.truce.allies(id, b.owner))
            .filter(|&(&id, blob)| id != b.owner && blob.alive() && blob.shield_ticks == 0)
            .filter_map(|(&id, _)| self.blob_pos(id))
            .map(|p| p - b.pos)
            .filter(|d| d.length() < SEEK_RANGE && d.dot(normal) > 0.0)
            .filter(|&d| {
                let ray = Ray::new(b.pos.into(), d.into());
                let filter = QueryFilter::exclude_dynamic().groups(layer::bullet());
                self.world.cast_ray(&ray, 1.0, false, filter).is_none()
            })
            .min_by(|x, y| x.length().total_cmp(&y.length()));
        if let Some(to) = target {
            b.vel = to.normalize_or(normal) * speed;
        }
    }

    /// Pulls the owner of a tether towards what it hit.
    pub(super) fn yank(&mut self, id: PlayerId, to: Vec2, speed: f32) {
        let Some(blob) = self.blobs.get(&id) else { return };
        let (Some(body), Some(pos)) = (blob.body, self.blob_pos(id)) else { return };
        let way = to - pos;
        let dir = way.normalize_or(Vec2 { x: 0.0, y: -1.0 });
        let body = &mut self.world.bodies[body];
        // Swing rather than add up; weaker when almost there.
        let pull = dir * (speed * (way.length() / 3.0).min(1.0));
        let lift = Vec2 { x: 0.0, y: -2.5 };
        body.set_linvel((Vec2::from(body.linvel()) * 0.45 + pull + lift).into(), true);
        let blob = self.blobs.get_mut(&id).expect("just seen");
        blob.stagger = blob.stagger.max(YANK_TICKS);
        self.events.push(GameEvent::Yanked { id, to: to.into() });
    }

    /// Two players trade places, and momentum.
    fn swap(&mut self, a: PlayerId, b: PlayerId) {
        let tick = self.tick;
        let ready = self.blobs.get(&a).is_some_and(|x| x.alive() && tick >= x.swap_from);
        let (Some(from_a), Some(from_b)) = (self.blob_pos(a), self.blob_pos(b)) else { return };
        let bodies = [a, b].map(|id| self.blobs.get(&id).and_then(|x| x.body));
        let [Some(body_a), Some(body_b)] = bodies else { return };
        if !ready || a == b || self.blobs[&b].shield_ticks > 0 {
            return;
        }
        for (body, to) in [(body_a, from_b), (body_b, from_a)] {
            self.world.bodies[body].set_translation(to.into(), true);
        }
        let vels = [body_a, body_b].map(|b| self.world.bodies[b].linvel());
        self.world.bodies[body_a].set_linvel(vels[1], true);
        self.world.bodies[body_b].set_linvel(vels[0], true);
        self.blobs.get_mut(&a).expect("just seen").swap_from = tick + SWAP_INTERVAL;
        self.events.push(GameEvent::Swapped { a, from_a: from_a.into(), b, from_b: from_b.into() });
    }

    /// Releases smaller copies in a fan around `dir`. The original must not split again.
    fn split_bullet(&mut self, b: &mut Bullet, dir: Vec2, origin: Tag) {
        let n = std::mem::take(&mut b.split);
        b.kind -= BulletFlags::SPLITTING;
        for i in 0..n {
            if self.bullets.len() >= MAX_BULLETS {
                return;
            }
            let slot = (i as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let angle = dir.angle() + slot * 0.8 + self.rng.random_range(-0.08..=0.08);
            let mut ignore = vec![(Tag::Blob(b.owner), 10)];
            if !matches!(origin, Tag::Static(_)) {
                ignore.push((origin, PIERCE_TICKS));
            }
            let out = Vec2::from_angle(angle);
            self.insert_bullet(Bullet {
                pos: b.pos,
                vel: out * (b.stats.bullet_speed * 0.75),
                owner: b.owner,
                kind: b.kind,
                radius: b.radius * 0.7,
                base_radius: b.base_radius * 0.7,
                damage: b.damage * 0.5,
                bounces: b.bounces,
                rubber_bounces: b.rubber_bounces,
                pierce: b.pierce,
                split: 0,
                age: 0,
                ticks_left: b.ticks_left.min(crate::ticks(1.2)),
                travelled: b.travelled,
                ignore,
                stuck: None,
                returning: false,
                stats: b.stats.clone(),
            });
        }
    }
}

fn reflect(v: Vec2, normal: Vec2) -> Vec2 {
    v - normal * (2.0 * v.dot(normal).min(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maps;
    use crate::math::vec2;
    use crate::protocol::SpawnKind;

    /// Clients number the bullets they predict from there on.
    #[test]
    fn numbers_of_bullets_stay_clear_of_those_of_clients() {
        let mut sim = Sim::new(maps::all().remove(0), 1);
        sim.next_bullet = FIRST_CLIENT_BULLET - 20;
        let stats = Stats { fire_interval: 0.05, magazine: 60, ..Default::default() };
        sim.add_blob(0, stats);
        let at = sim.map().def.spawns[0];
        sim.spawn_blob(0, at, 0, SpawnKind::RoundStart);
        let mut seen = std::collections::BTreeSet::new();
        for tick in 0..400 {
            sim.set_input(0, InputFrame::new(tick, 0.0, at + vec2(1.0, -9.0), Buttons::FIRE));
            sim.step();
            seen.extend(sim.bullets().keys().copied());
        }
        assert!(seen.contains(&(FIRST_CLIENT_BULLET - 1)) && seen.contains(&0), "{seen:?}");
        assert!(seen.iter().all(|&id| id < FIRST_CLIENT_BULLET), "{seen:?}");
    }
}
