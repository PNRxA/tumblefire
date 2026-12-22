//! Game events to visual effects.

use super::Arena;
use super::brush::*;
use super::props;
use super::theme::*;
use crate::fx::effects;
use crate::view::View;
use godot::builtin::{Color, Vector2};
use tumblefire_core::protocol::*;
use tumblefire_core::stats::Stats;

impl Arena {
    pub(super) fn react(&mut self, view: &View, event: &GameEvent) {
        let ps = &mut self.particles;
        let color = |id: PlayerId| view.roster.get(&id).map_or(Color::WHITE, player_color);
        let own = |id: PlayerId| view.is_local(id);
        let dust = self.terrain.palette.dust;
        match event {
            &GameEvent::ShotFired { id, pos, dir: angle, kind, pellets } => {
                let mut at = px(pos.get());
                let angle = angle.get();
                if let Some(blob) = self.blobs.get_mut(&id) {
                    blob.fired();
                    // Bullets start close to the body, inside the drawn barrel.
                    at = blob.muzzle();
                }
                let heavy = kind.intersects(BulletFlags::HEAVY | BulletFlags::EXPLOSIVE);
                let c = super::bullets::kind_color(kind, color(id));
                effects::muzzle(ps, at, angle, c, pellets, heavy);
                if own(id) {
                    let extra = 0.012 * pellets as f32 + if heavy { 0.1 } else { 0.0 };
                    self.shake.add((0.1 + extra).min(0.3));
                }
            }
            &GameEvent::BulletBounced { bullet, pos, normal } => {
                let c = self.bullets.info(bullet).map_or(Color::WHITE, |b| b.1);
                effects::bounce(ps, px(pos.get()), normal.get(), c);
            }
            &GameEvent::BulletHit { bullet, pos, normal, target, consumed } => {
                let (at, normal) = (px(pos.get()), normal.get());
                let (kind, c) = self.bullets.info(bullet).unwrap_or_default();
                match target {
                    HitTarget::World => {
                        let chips =
                            mix(self.terrain.palette.body[0], self.terrain.palette.cap, 0.4);
                        effects::hit_hard(ps, at, normal, c, chips);
                    }
                    HitTarget::Prop(id) => {
                        self.props.hit(id);
                        let chips =
                            view.prop_defs.get(&id).map_or(rgb(WOOD), |d| props::material(d)[0]);
                        effects::hit_hard(ps, at, normal, c, chips);
                    }
                    // The splash comes with `Damaged`, which knows how bad it is.
                    HitTarget::Player(_) => {}
                    HitTarget::Bullet(_) => effects::sparks(ps, at, normal, c, 10),
                }
                effects::impact_flavour(ps, at, kind);
                if consumed {
                    self.bullets.end(bullet, at);
                }
            }
            &GameEvent::BulletExpired { bullet, pos } => {
                let c = self.bullets.info(bullet).map_or(Color::WHITE, |b| b.1);
                let at = px(pos.get());
                self.bullets.end(bullet, at);
                effects::sparks(ps, at, 0.0, c, 3);
            }
            &GameEvent::BulletDeflected { pos, .. } => {
                effects::deflect(ps, px(pos.get()));
                self.shake.add(0.12);
            }

            &GameEvent::Damaged { id, kind, amount, pos, dir: angle, .. } => {
                let at = px(pos.get());
                if amount == 0 {
                    return;
                }
                let lasting = matches!(kind, DamageKind::Poison | DamageKind::Fire);
                if let Some(blob) = self.blobs.get_mut(&id) {
                    if lasting {
                        blob.flash = blob.flash.max(0.35);
                    } else {
                        blob.hurt(amount as f32);
                    }
                }
                let r = self.blobs.get(&id).map_or(30.0, |b| b.radius);
                match kind {
                    DamageKind::Lava | DamageKind::Fire => effects::burn(ps, at, r),
                    DamageKind::Poison => effects::impact_flavour(ps, at, BulletFlags::POISON),
                    DamageKind::SuddenDeath => effects::sparks(ps, at, angle.get(), rgb(DANGER), 8),
                    _ => effects::hit_blob(ps, at, angle.get(), color(id), amount as f32),
                }
                self.tags.amount(id, at - v2(0.0, r + 6.0), amount as u32, false);
                if own(id) && !lasting {
                    self.shake.add((0.18 + amount as f32 / 160.0).min(0.5));
                }
            }
            &GameEvent::Healed { id, amount } => {
                if let Some(blob) = self.blobs.get(&id).filter(|_| amount > 0) {
                    effects::heal(ps, blob.pos, blob.radius, amount as f32);
                    let at = blob.pos - v2(0.0, blob.radius + 6.0);
                    self.tags.amount(id, at, amount as u32, true);
                }
            }
            &GameEvent::Died { id, cause, pos, dir: angle, .. } => {
                let at = px(pos.get());
                let r = self.blobs.get(&id).map_or(30.0, |b| b.radius);
                self.last_death = at;
                if cause == DamageKind::RingOut {
                    let (edge, inward) = self.terrain.exit(at);
                    effects::ring_out(ps, edge, inward, color(id));
                    self.last_death = edge;
                } else {
                    effects::pop(ps, at, dir(angle.get()), color(id), r);
                    self.splatter(at, r, color(id));
                }
                self.shake.add(if own(id) { 0.65 } else { 0.42 });
                self.shake.punch(0.8);
            }
            &GameEvent::Spawned { id, pos, kind, .. } => {
                let at = px(pos.get());
                match kind {
                    SpawnKind::DropIn => effects::drop_in(ps, at, color(id)),
                    SpawnKind::RoundStart | SpawnKind::Respawn => effects::spawn(ps, at, color(id)),
                }
            }
            GameEvent::PlayerLeft { id } => {
                if let Some(blob) = self.blobs.get(id).filter(|b| b.alive) {
                    effects::spawn(ps, blob.pos, blob.look.color);
                    effects::dust(ps, blob.pos, Color::WHITE, 0.8);
                }
            }
            &GameEvent::Jumped { id, pos, kind } => {
                let at = px(pos.get());
                let Some(blob) = self.blobs.get_mut(&id) else { return };
                blob.jumped();
                let foot = at + v2(0.0, blob.radius * 0.9);
                match kind {
                    JumpKind::Ground => effects::dust(ps, foot, dust, 0.15),
                    JumpKind::Air => {
                        effects::kick_off(ps, foot, std::f32::consts::FRAC_PI_2, Color::WHITE)
                    }
                    JumpKind::Wall => {
                        // The wall is on whichever side the blob is not heading.
                        let side = -blob.vel.x.signum();
                        let away = if side < 0.0 { 0.0 } else { std::f32::consts::PI };
                        effects::kick_off(ps, at + v2(side * blob.radius, 0.0), away, dust);
                    }
                }
            }
            &GameEvent::Landed { id, pos, speed } => {
                let Some(blob) = self.blobs.get_mut(&id) else { return };
                blob.landed(speed as f32);
                let strength = ((speed as f32 - 5.0) / 20.0).clamp(0.0, 1.0);
                if speed > 4 {
                    effects::dust(ps, px(pos.get()) + v2(0.0, blob.radius * 0.9), dust, strength);
                }
                if own(id) && speed > 14 {
                    self.shake.add(0.12 + 0.15 * strength);
                }
            }
            &GameEvent::PulseUsed { id, pos, radius } => {
                let stats = view.roster.get(&id).map(|r| Stats::from_cards(&r.cards));
                let pull = stats.is_some_and(|s| s.pulse_pull);
                effects::pulse(ps, px(pos.get()), radius.get() * PIXELS_PER_METRE, color(id), pull);
                if let Some(blob) = self.blobs.get_mut(&id) {
                    blob.jumped();
                }
                self.shake.add(if own(id) { 0.28 } else { 0.12 });
            }
            GameEvent::Emote { id, emote } => self.tags.emote(*id, *emote),

            &GameEvent::Explosion { pos, radius, .. } => {
                let (at, r) = (px(pos.get()), radius.get() * PIXELS_PER_METRE);
                let (last, when) = self.last_blast;
                let echo = self.time - when < 0.12 && last.distance_to(at) < r * 0.8;
                effects::explosion(ps, at, r, echo);
                if echo {
                    self.shake.add(0.04);
                    return;
                }
                self.last_blast = (at, self.time);
                self.stains.soot(&self.terrain.pieces, at, r * 0.75);
                self.shake.add((0.32 + r / 420.0).min(0.75));
                self.shake.punch(r / 200.0);
            }
            &GameEvent::PropDestroyed { id, pos, .. } => {
                let Some(def) = view.prop_defs.get(&id) else { return };
                let (_, half) = bounds(&outline(&def.shape));
                effects::debris(ps, px(pos.get()), half, 0.0, props::material(def));
                self.shake.add(0.12);
            }
            &GameEvent::PropImpact { pos, speed, .. } => {
                if speed > 5 {
                    let k = ((speed as f32 - 5.0) / 15.0).min(1.0);
                    effects::dust(ps, px(pos.get()), dust, 0.6 * k);
                    self.shake.add(0.1 * k);
                }
            }
            GameEvent::PropSpawned { def, .. } => {
                effects::spawn(ps, px(def.pos), props::material(def)[0]);
            }
            &GameEvent::BouncePadUsed { pad, id } => {
                if let Some((at, facing)) = self.terrain.pad_used(pad as usize) {
                    effects::pad(ps, at, facing);
                }
                if let Some(blob) = id.and_then(|id| self.blobs.get_mut(&id)) {
                    blob.jumped();
                }
            }

            GameEvent::RoundEnded { winner, .. } => {
                self.finale = Some((self.last_death, 0.0));
                if let Some(blob) = winner.and_then(|id| self.blobs.get_mut(&id)) {
                    blob.happy = true;
                }
            }
            &GameEvent::ShieldHit { id, pos, broken } => {
                effects::shield_hit(ps, px(pos.get()), broken);
                self.shake.add(if own(id) { 0.2 } else { 0.05 });
            }
            &GameEvent::Revived { id, pos } => {
                effects::revive(ps, px(pos.get()), color(id));
                if let Some(blob) = self.blobs.get_mut(&id) {
                    blob.jumped();
                }
                self.shake.add(0.2);
            }
            GameEvent::SuddenDeath => self.shake.add(0.6),

            GameEvent::PlayerJoined(_)
            | GameEvent::RosterUpdated(_)
            | GameEvent::BotFillChanged(_)
            | GameEvent::PhaseChanged(_)
            | GameEvent::MapChanged(_)
            | GameEvent::PicksStarted { .. }
            | GameEvent::CardOffered(_)
            | GameEvent::CardPicked { .. }
            | GameEvent::MatchEnded { .. }
            | GameEvent::MatchReset
            | GameEvent::DryFire { .. }
            | GameEvent::ReloadStarted { .. }
            | GameEvent::ReloadFinished { .. }
            | GameEvent::SettingsChanged(_)
            | GameEvent::RoundSetup(_)
            | GameEvent::CardsDealt { .. }
            | GameEvent::HillTaken { .. }
            | GameEvent::BombPassed { .. }
            | GameEvent::BombGone { .. }
            | GameEvent::Chat { .. }
            | GameEvent::VoteStarted { .. }
            | GameEvent::VoteProgress { .. }
            | GameEvent::VoteEnded { .. }
            | GameEvent::HostChanged { .. } => {}
        }
    }

    /// The big lingering splat, on whatever terrain is close to a popped blob.
    fn splatter(&mut self, at: Vector2, radius: f32, color: Color) {
        for (i, near, normal, dist) in self.terrain.near(at, radius * 2.6) {
            let size = radius * (1.25 - dist / (radius * 2.6)).clamp(0.45, 1.1);
            let seed = (self.particles.rng.unit() * 1e6) as u32;
            self.stains.goo(&self.terrain.pieces, i, near, normal, size, color, seed);
        }
    }
}
