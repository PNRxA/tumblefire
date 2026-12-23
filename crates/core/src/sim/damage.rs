//! Health, status effects, death and explosions.

use super::*;
use rapier2d::parry::shape::Ball;
use std::sync::Arc;

/// Share of the damage players do to themselves with their own bullets, blasts and props.
const SELF_DAMAGE: f32 = 0.35;
/// Seconds without damage until regeneration starts.
const REGEN_DELAY: u32 = crate::ticks(3.0);
/// Damage over time comes in ticks this far apart.
const DOT_INTERVAL: u32 = 20;
const POISON_TICKS: u32 = crate::ticks(4.0);
const BURN_TICKS: u32 = crate::ticks(3.0);
const SLOW_TICKS: u32 = crate::ticks(1.5);
const MARK_TICKS: u32 = crate::ticks(3.0);
/// How often somebody's warmth is felt, and how far.
const AURA_INTERVAL: u32 = 15;
const AURA_RADIUS: f32 = 4.0;
/// Time after a stun during which there cannot be another.
const STUN_IMMUNITY: u32 = crate::ticks(1.5);
/// How long a reload shield lasts beyond the reload itself.
const SHIELD_LINGER: f32 = 1.5;
const REVIVE_HEALTH: f32 = 0.25;
const REVIVE_SHIELD: u32 = crate::ticks(1.0);
/// Delay between an explosion and the ones it sets off.
const CHAIN_TICKS: u32 = 7;
/// Of a prop that was shot by somebody with the right card.
const FUSE_TICKS: u32 = crate::ticks(0.8);
const FUSE_RADIUS: f32 = 2.8;
/// Between two treatments.
const TREAT_INTERVAL: u32 = crate::ticks(1.0);
const BARREL_RADIUS: f32 = 3.2;
const BARREL_DAMAGE: f32 = 55.0;
const BARREL_FORCE: f32 = 17.0;
/// Mass of a blob without cards; explosions push with a fixed impulse, so that weight matters.
pub(super) const BASE_MASS: f32 = 0.785;

/// Damage spread over time.
#[derive(Clone, Copy, Debug, Default)]
struct Dot {
    damage: f32,
    ticks: u32,
    /// Who is to blame, and for how long: as long as what they added takes.
    by: Option<PlayerId>,
    by_ticks: u32,
}

impl Dot {
    /// Adds damage and restarts the clock.
    fn add(&mut self, damage: f32, ticks: u32, by: Option<PlayerId>) {
        self.damage += damage;
        // Keep the rhythm, or a stream of hits would put off the next payment for ever.
        self.ticks = ticks + self.ticks % DOT_INTERVAL;
        if by.is_some() {
            (self.by, self.by_ticks) = (by, self.ticks);
        }
    }
    /// Damage due this tick, and whose fault it is.
    fn tick(&mut self) -> Option<(f32, Option<PlayerId>)> {
        if self.by_ticks == 0 {
            self.by = None;
        }
        if self.ticks == 0 {
            return None;
        }
        self.ticks -= 1;
        self.by_ticks = self.by_ticks.saturating_sub(1);
        if !self.ticks.is_multiple_of(DOT_INTERVAL) {
            return None;
        }
        let due = self.damage / (self.ticks / DOT_INTERVAL + 1) as f32;
        self.damage -= due;
        Some((due, self.by))
    }
}

/// Temporary effects on a blob. Cleared by (re)spawning.
#[derive(Clone, Debug, Default)]
pub(super) struct Effects {
    poison: Dot,
    burn: Dot,
    pub slow: f32,
    pub slow_ticks: u32,
    /// Extra damage share from everybody, for as long.
    mark: f32,
    mark_ticks: u32,
    pub stun_ticks: u32,
    stun_immune: u32,
    pub frenzy_ticks: u32,
    /// Damage the card shield still absorbs.
    pub shield: f32,
    shield_ticks: u32,
    since_hurt: u32,
    /// Health regained but not yet reported.
    healed: f32,
}

impl Effects {
    pub(super) fn speed_factor(&self) -> f32 {
        let slow = if self.slow_ticks > 0 { 1.0 - self.slow } else { 1.0 };
        if self.frenzy_ticks > 0 { slow * 1.3 } else { slow }
    }
    pub(super) fn raise_shield(&mut self, amount: f32, reload_time: f32) {
        if amount > 0.0 {
            self.shield = self.shield.max(amount);
            self.shield_ticks = crate::ticks(reload_time + SHIELD_LINGER);
        }
    }
    pub(super) fn status(&self) -> StatusFlags {
        let mut s = StatusFlags::empty();
        s.set(StatusFlags::POISONED, self.poison.ticks > 0);
        s.set(StatusFlags::BURNING, self.burn.ticks > 0);
        s.set(StatusFlags::SLOWED, self.slow_ticks > 0);
        s.set(StatusFlags::STUNNED, self.stun_ticks > 0);
        s.set(StatusFlags::SHIELDED, self.shield > 0.0);
        s.set(StatusFlags::MARKED, self.mark_ticks > 0);
        s
    }
}

/// The after-effects of being hit by somebody's bullet.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Afflictions {
    pub poison: f32,
    pub burn: f32,
    pub slow: f32,
    pub stun: f32,
    pub mark: f32,
}

impl Afflictions {
    pub(super) fn new(stats: &Stats, damage: f32) -> Self {
        Self {
            poison: stats.poison * damage,
            // A hit from a stream of weak bullets burns less than one from a cannon.
            burn: stats.burn * (damage / 20.0).clamp(0.1, 1.0),
            slow: stats.slow,
            stun: if damage >= 5.0 { stats.stun } else { stats.stun * 0.4 },
            mark: stats.mark,
        }
    }
    fn scaled(self, k: f32) -> Self {
        Self {
            poison: self.poison * k,
            burn: self.burn * k,
            slow: self.slow,
            stun: self.stun * k,
            mark: self.mark,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Explosion {
    pub pos: Vec2,
    pub radius: f32,
    pub damage: f32,
    /// Speed given to a plain blob at the centre, m/s.
    pub force: f32,
    pub owner: Option<PlayerId>,
    /// Not affected at all: whoever caused a shockwave, or a victim already hurt directly.
    pub spare: Option<PlayerId>,
    pub afflictions: Afflictions,
    /// Of whoever shot it, if it comes from a bullet: some cards make a difference to victims.
    pub stats: Option<Arc<Stats>>,
}

impl Sim {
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
        let Some(blob) = self.blobs.get(&id) else { return };
        let immune =
            self.predicting || blob.shield_ticks > 0 || self.truce.spares(id, source, kind);
        if blob.body.is_none() || immune || amount.is_nan() || amount <= 0.0 {
            return;
        }
        // Whoever is only blamed for what the arena does must not be blamed any longer for it.
        let direct = matches!(
            kind,
            DamageKind::Bullet
                | DamageKind::Explosion
                | DamageKind::Pulse
                | DamageKind::Crush
                | DamageKind::Ram
        );
        if let Some(by) = source.filter(|_| direct) {
            self.blame(id, by);
        }
        let Some(blob) = self.blobs.get_mut(&id) else { return };
        let over_time = matches!(kind, DamageKind::Poison | DamageKind::Fire);
        let mut amount = amount;
        if kind != DamageKind::SuddenDeath {
            amount *= blob.stats.damage_taken;
        }
        if matches!(
            kind,
            DamageKind::Lava | DamageKind::Saw | DamageKind::Spikes | DamageKind::Laser
        ) {
            amount *= blob.stats.hazard_taken;
        }
        if blob.effects.mark_ticks > 0 && source.is_some_and(|by| by != id) {
            amount *= 1.0 + blob.effects.mark;
        }
        if source == Some(id) && !over_time {
            amount *= SELF_DAMAGE;
        }
        if kind != DamageKind::Toll {
            blob.effects.since_hurt = 0;
        }
        if blob.effects.shield > 0.0 && !matches!(kind, DamageKind::SuddenDeath | DamageKind::Toll)
        {
            let absorbed = amount.min(blob.effects.shield);
            blob.effects.shield -= absorbed;
            amount -= absorbed;
            let broken = blob.effects.shield <= 0.0;
            self.events.push(GameEvent::ShieldHit { id, pos: pos.into(), broken });
            if amount <= 0.0 {
                return;
            }
        }
        let dealt = amount.min(blob.hp);
        blob.hp -= amount;
        let dead = blob.hp <= 0.0;
        let revived = dead && blob.lives > 0;
        let thorns = blob.stats.thorns * dealt;
        self.events.push(GameEvent::Damaged {
            id,
            source,
            kind,
            // Forgive rounding errors.
            amount: (amount - 0.01).ceil().max(1.0) as u16,
            pos: pos.into(),
            dir: dir.angle().into(),
        });
        if revived {
            blob.lives -= 1;
            blob.hp = blob.stats.max_hp * REVIVE_HEALTH;
            blob.shield_ticks = REVIVE_SHIELD;
            blob.effects = Effects::default();
            self.events.push(GameEvent::Revived { id, pos: pos.into() });
        } else if dead {
            self.kill_blob(id, source, kind, dir);
        }

        let Some(by) = source.filter(|&by| by != id && direct) else { return };
        if matches!(kind, DamageKind::Bullet | DamageKind::Explosion | DamageKind::Pulse) {
            let share = self.blobs.get(&by).map_or(0.0, |b| b.stats.lifesteal);
            self.heal_blob(by, dealt * share);
        }
        // Reflected damage has no source of its own, so it cannot bounce back and forth.
        if thorns >= 1.0 && self.blobs.get(&by).is_some_and(|b| b.alive()) {
            self.blame(by, id);
            self.damage_blob(by, thorns, None, kind, -dir);
        }
    }

    /// Notes who shoved or hurt somebody, for what may come of it. Allies do not take the credit
    /// from an enemy.
    pub(super) fn blame(&mut self, id: PlayerId, by: PlayerId) {
        let (tick, truce) = (self.tick, &self.truce);
        let Some(blob) = self.blobs.get_mut(&id).filter(|_| by != id) else { return };
        let foe = blob.recent_attacker(tick).is_some_and(|last| !truce.allies(id, last));
        if !(foe && truce.allies(id, by)) {
            blob.last_hit = Some((by, tick));
        }
    }

    /// Puts out fires.
    pub(super) fn douse(&mut self, id: PlayerId) {
        if let Some(blob) = self.blobs.get_mut(&id) {
            blob.effects.burn = Dot::default();
        }
    }

    pub(super) fn heal_blob(&mut self, id: PlayerId, amount: f32) {
        let Some(blob) = self.blobs.get_mut(&id).filter(|b| b.alive()) else { return };
        let healed = amount.min(blob.stats.max_hp - blob.hp);
        if healed > 0.0 {
            blob.hp += healed;
            blob.effects.healed += healed;
        }
    }

    pub(super) fn burn(&mut self, id: PlayerId, damage: f32, by: Option<PlayerId>) {
        self.afflict(id, Afflictions { burn: damage, ..Default::default() }, by);
    }

    /// Applies status effects, if the blob is still alive and vulnerable.
    pub(super) fn afflict(&mut self, id: PlayerId, a: Afflictions, by: Option<PlayerId>) {
        let spared = self.truce.spares(id, by, DamageKind::Poison);
        let Some(blob) = self.blobs.get_mut(&id) else { return };
        if !blob.alive() || blob.shield_ticks > 0 || by == Some(id) || spared {
            return;
        }
        let e = &mut blob.effects;
        if a.poison > 0.0 {
            e.poison.add(a.poison, POISON_TICKS, by);
        }
        if a.burn > 0.0 {
            e.burn.add(a.burn, BURN_TICKS, by);
        }
        if a.slow > 0.0 {
            e.slow = if e.slow_ticks > 0 { e.slow.max(a.slow) } else { a.slow };
            e.slow_ticks = SLOW_TICKS;
        }
        if a.mark > 0.0 {
            (e.mark, e.mark_ticks) = (a.mark, MARK_TICKS);
        }
        if a.stun > 0.0 && e.stun_immune == 0 {
            e.stun_ticks = crate::ticks(a.stun);
            e.stun_immune = e.stun_ticks + STUN_IMMUNITY;
        }
    }

    /// Once per tick: damage over time, regeneration, timers.
    pub(super) fn tick_effects(&mut self, id: PlayerId) {
        let blob = self.blobs.get_mut(&id).expect("id from keys");
        if !blob.alive() {
            return;
        }
        let e = &mut blob.effects;
        for timer in [&mut e.slow_ticks, &mut e.stun_ticks, &mut e.stun_immune, &mut e.frenzy_ticks]
        {
            *timer = timer.saturating_sub(1);
        }
        e.mark_ticks = e.mark_ticks.saturating_sub(1);
        e.shield_ticks = e.shield_ticks.saturating_sub(1);
        if e.shield_ticks == 0 {
            e.shield = 0.0;
        }
        e.since_hurt = e.since_hurt.saturating_add(1);
        if e.since_hurt > REGEN_DELAY && blob.stats.regen > 0.0 {
            let healed = (blob.stats.regen * DT).min(blob.stats.max_hp - blob.hp).max(0.0);
            blob.hp += healed;
            e.healed += healed;
        }
        // Report healing in whole, readable chunks.
        if e.healed >= 5.0 || (e.healed >= 1.0 && self.tick.is_multiple_of(30)) {
            let amount = e.healed as u16;
            e.healed -= amount as f32;
            self.events.push(GameEvent::Healed { id, amount });
        }
        let dots = [(e.poison.tick(), DamageKind::Poison), (e.burn.tick(), DamageKind::Fire)];
        let aura = blob.stats.aura;
        if aura > 0.0 && self.tick.is_multiple_of(AURA_INTERVAL) {
            let pos = self.blob_pos(id).unwrap_or_default();
            self.care(id, pos, AURA_RADIUS, aura * AURA_INTERVAL as f32 * DT, 0.0);
        }
        let up = Vec2 { x: 0.0, y: -1.0 };
        for (due, kind) in dots {
            if let Some((damage, by)) = due {
                // Somebody who left does not get credit.
                let by = by.filter(|by| self.blobs.contains_key(by));
                self.damage_blob(id, damage, by, kind, up);
            }
        }
    }

    /// Pads, portals and cannons are good for some.
    pub(super) fn treat(&mut self, id: PlayerId) {
        let tick = self.tick;
        let Some(blob) = self.blobs.get_mut(&id) else { return };
        let frenzy = blob.stats.travel_frenzy;
        if blob.stats.travel_heal + frenzy > 0.0 && tick >= blob.treat_from {
            blob.treat_from = tick + TREAT_INTERVAL;
            let e = &mut blob.effects;
            e.frenzy_ticks = e.frenzy_ticks.max(crate::ticks(frenzy));
            if frenzy > 0.0 && blob.refill() {
                self.events.push(GameEvent::ReloadFinished { id });
            }
            let heal = self.blobs[&id].stats.travel_heal;
            self.heal_blob(id, heal);
        }
    }

    /// Turns a prop into a bomb. The ones that cannot be destroyed go off as well, but stay.
    pub(super) fn prime_prop(&mut self, id: PropId, damage: f32, by: PlayerId) {
        let Some(prop) = self.props.get_mut(&id).filter(|p| p.fuse.is_none()) else { return };
        prop.fuse = Some((FUSE_TICKS, damage, by));
        self.events.push(GameEvent::PropPrimed { id, ticks: FUSE_TICKS as u8 });
    }

    pub(super) fn burn_fuses(&mut self) {
        let mut due = vec![];
        for (&id, prop) in &mut self.props {
            let Some((ticks, damage, by)) = &mut prop.fuse else { continue };
            *ticks -= 1;
            if *ticks == 0 {
                due.push((id, *damage, *by));
            }
        }
        for (id, damage, by) in due {
            let Some(pos) = self.prop_pos(id) else { continue };
            let by = Some(by).filter(|by| self.blobs.contains_key(by));
            if let Some(prop) = self.props.get_mut(&id) {
                prop.fuse = None;
            }
            self.damage_prop(id, f32::MAX, by);
            self.queue_explosion(
                0,
                Explosion {
                    pos,
                    radius: FUSE_RADIUS,
                    damage,
                    force: 14.0,
                    owner: by,
                    spare: None,
                    afflictions: Afflictions::default(),
                    stats: None,
                },
            );
        }
    }

    /// Removes a living blob from the world and reports its death.
    pub fn kill_blob(
        &mut self,
        id: PlayerId,
        killer: Option<PlayerId>,
        cause: DamageKind,
        dir: Vec2,
    ) {
        let tick = self.tick;
        let Some(blob) = self.blobs.get_mut(&id) else { return };
        let Some(body) = blob.body.take() else { return };
        // Without a direct killer the last attacker gets the credit.
        let killer = killer.filter(|&k| k != id).or_else(|| blob.recent_attacker(tick));
        blob.last_pos = self.world.bodies[body].translation().into();
        blob.hp = 0.0;
        blob.on_death();
        let (pos, blast) = (blob.last_pos, blob.stats.death_blast);
        self.world.remove_body(body);
        self.events.push(GameEvent::Died {
            id,
            killer,
            cause,
            pos: pos.into(),
            dir: dir.angle().into(),
            respawn_ticks: self.respawn_ticks,
        });
        if blast > 0.0 {
            self.queue_explosion(
                CHAIN_TICKS,
                Explosion {
                    pos,
                    radius: 3.4,
                    damage: blast,
                    force: 16.0,
                    owner: Some(id),
                    spare: None,
                    afflictions: Afflictions::default(),
                    stats: None,
                },
            );
        }
        if let Some(killer) = killer.filter(|&k| !self.truce.allies(k, id)) {
            self.reward_kill(killer);
        }
    }

    fn reward_kill(&mut self, id: PlayerId) {
        let Some(blob) = self.blobs.get_mut(&id).filter(|b| b.alive()) else { return };
        let heal = blob.stats.kill_heal * blob.stats.max_hp;
        if blob.stats.kill_frenzy > 0.0 {
            blob.effects.frenzy_ticks = crate::ticks(blob.stats.kill_frenzy);
        }
        if blob.stats.kill_reload && blob.refill() {
            self.events.push(GameEvent::ReloadFinished { id });
        }
        self.heal_blob(id, heal);
    }

    /// Damages a prop, removing it at zero health.
    pub fn damage_prop(&mut self, id: PropId, amount: f32, by: Option<PlayerId>) {
        self.hurt_prop(id, amount, by, 0);
    }

    fn hurt_prop(&mut self, id: PropId, amount: f32, by: Option<PlayerId>, fuse: u32) {
        if self.predicting {
            return;
        }
        let tick = self.tick;
        let Some(prop) = self.props.get_mut(&id) else { return };
        if let Some(by) = by {
            prop.touched_by = Some((by, tick));
        }
        let Some(hp) = prop.hp.as_mut() else { return };
        *hp -= amount.max(0.0);
        if *hp > 0.0 {
            return;
        }
        let explosive = prop.def.kind == PropKind::ExplosiveBarrel;
        let pos = Vec2::from(self.world.bodies[prop.body].translation());
        self.remove_prop(id);
        self.events.push(GameEvent::PropDestroyed { id, pos: pos.into(), by });
        if explosive {
            self.queue_explosion(
                fuse,
                Explosion {
                    pos,
                    radius: BARREL_RADIUS,
                    damage: BARREL_DAMAGE,
                    force: BARREL_FORCE,
                    owner: by,
                    spare: None,
                    afflictions: Afflictions { burn: 6.0, ..Default::default() },
                    stats: None,
                },
            );
        }
    }

    /// An explosion on nobody's account, at the end of the next step.
    pub fn blast(&mut self, pos: Vec2, radius: f32, damage: f32, force: f32) {
        let explosion = Explosion {
            pos,
            radius,
            damage,
            force,
            owner: None,
            spare: None,
            afflictions: Afflictions::default(),
            stats: None,
        };
        self.queue_explosion(0, explosion);
    }

    /// Schedules an explosion; 0 ticks means at the end of the current step.
    pub(super) fn queue_explosion(&mut self, ticks: u32, explosion: Explosion) {
        if !self.predicting {
            self.explosions.push((ticks, explosion));
        }
    }

    pub(super) fn run_explosions(&mut self) {
        // Whatever these set off is queued for later, so this terminates.
        for (ticks, explosion) in std::mem::take(&mut self.explosions) {
            if ticks == 0 {
                self.explode(explosion);
            } else {
                self.explosions.push((ticks - 1, explosion));
            }
        }
    }

    pub(super) fn explode(&mut self, e: Explosion) {
        self.events.push(GameEvent::Explosion {
            pos: e.pos.into(),
            radius: e.radius.into(),
            owner: e.owner,
        });
        self.blast_bricks(&e);
        let area = Ball::new(e.radius);
        let hits: Vec<(Tag, RigidBodyHandle, f32)> = self
            .world
            .intersect_shape(
                Pose::from_translation(e.pos.into()),
                &area,
                QueryFilter::only_dynamic(),
            )
            .filter_map(|(_, c)| {
                let body = c.parent()?;
                let tag = Tag::unpack(self.world.bodies[body].user_data)?;
                // Distance to the surface, so that big things are not harder to hurt.
                let gap = c.shape().distance_to_point(c.position(), e.pos.into(), true);
                Some((tag, body, gap))
            })
            .collect();
        for (tag, handle, gap) in hits {
            let Some(body) = self.world.bodies.get(handle) else { continue };
            let at = Vec2::from(body.translation());
            let mut strength = 1.0 - 0.7 * (gap / e.radius).clamp(0.0, 1.0);
            if self.is_covered(e.pos, at) {
                strength *= 0.35;
            }
            // A slight lift makes blasts throw things instead of grinding them into the floor.
            let away = (at - e.pos).normalize_or(Vec2::ZERO) + Vec2 { x: 0.0, y: -0.3 };
            let push = away.normalize_or(Vec2 { x: 0.0, y: -1.0 }) * (e.force * strength);
            match tag {
                Tag::Blob(id) if e.spare != Some(id) => {
                    self.push(id, push * BASE_MASS, e.owner);
                    let mut afflictions = e.afflictions.scaled(strength);
                    let mut damage = e.damage * strength;
                    if let (Some(stats), Some(by)) = (&e.stats, e.owner) {
                        if self.heals(stats, by, id) {
                            continue;
                        }
                        let spite = self.spite(stats, by, id);
                        damage *= spite;
                        afflictions.poison *= spite;
                    }
                    self.damage_blob(id, damage, e.owner, DamageKind::Explosion, away);
                    self.afflict(id, afflictions, e.owner);
                }
                Tag::Prop(id) => {
                    let body = &mut self.world.bodies[handle];
                    let (force, wreck) =
                        e.stats.as_ref().map_or((1.0, 1.0), |s| (s.prop_force, s.wreck));
                    let impulse = push * (body.mass().min(BASE_MASS * 1.5) * force);
                    body.apply_impulse(impulse.into(), true);
                    let spin = if at.x > e.pos.x { 1.0 } else { -1.0 };
                    body.apply_torque_impulse(spin * strength * 0.15 * body.mass(), true);
                    self.hurt_prop(id, e.damage * strength * wreck, e.owner, CHAIN_TICKS);
                }
                _ => {}
            }
        }
    }

    /// Whether static geometry blocks the straight line between two points.
    fn is_covered(&self, from: Vec2, to: Vec2) -> bool {
        let distance = from.distance(to);
        let dir = (to - from).normalize_or(Vec2::ZERO);
        // Start a little on the way, since explosions usually sit on a surface.
        let start = from + dir * 0.1;
        let ray = Ray::new(start.into(), dir.into());
        let filter = QueryFilter::exclude_dynamic().groups(layer::bullet());
        self.world.cast_ray(&ray, (distance - 0.1).max(0.0), false, filter).is_some()
    }
}
