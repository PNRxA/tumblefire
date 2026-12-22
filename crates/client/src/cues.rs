//! Which sounds, announcements and music go with what happens in the game. Stings that belong to
//! something the interface shows (cards, banners, people coming and going) are played there.

use crate::audio::{Audio, Music};
use crate::view::{Frame, PlayerView, View};
use std::collections::{BTreeMap, BTreeSet};
use tumblefire_core::protocol::*;
use tumblefire_core::stats::Stats;
use tumblefire_core::{TICK_RATE, Vec2};

/// Other players' guns and footsteps, relative to one's own.
const OTHERS: f32 = 0.72;
/// Knock-outs this close together count as simultaneous.
const DOUBLE_SECONDS: f64 = 0.3;
/// Unimportant announcements are at least this far apart.
const CHATTER_SECONDS: f64 = 4.0;

// Announcement priorities.
const CHATTER: u8 = 1;
const NEWS: u8 = 2;
const URGENT: u8 = 3;

#[derive(Default)]
pub struct Cues {
    time: f64,
    /// Last whole second announced by a beep.
    beep: u32,
    /// As of the event being looked at; `View` is already past all of them.
    phase: Option<Phase>,
    /// Who is in the water.
    wet: BTreeSet<PlayerId>,
    /// What each blob was in or on a moment ago.
    around: BTreeMap<PlayerId, Around>,
    /// The map's lasers (0 off, 1 about to go on, 2 on) and magnets (which way they work).
    machines: (Vec<u8>, Vec<bool>),
    ready_said: bool,
    /// Knock-outs waiting to see whether more follow.
    knockouts: Option<Knockouts>,
    last_chatter: f64,
    /// Cues that would otherwise repeat every tick: earliest next time.
    not_before: BTreeMap<(&'static str, PlayerId), f64>,
    status: BTreeMap<PlayerId, StatusFlags>,
    /// People who left; it is no news when they return with the same id.
    gone: BTreeSet<PlayerId>,
    /// Local players whose pulse is not ready.
    pulse_waiting: BTreeSet<PlayerId>,
    /// Where an explosive barrel has just burst.
    barrel: Option<(Vec2, f64)>,
    /// A line for later: when, which, how important.
    later: Option<(f64, &'static str, u8)>,
    /// When the bomb last ticked.
    tick: Option<f64>,
}

/// What there is to hear about where somebody is.
#[derive(Clone, Copy, Default, PartialEq)]
struct Around {
    wind: bool,
    /// Weight is not what it used to be.
    light: bool,
    belt: bool,
    cannon: bool,
}

struct Knockouts {
    since: f64,
    count: u32,
    ring_out: bool,
    /// Decided the round.
    last: bool,
}

/// The gun sound for a shot, by what it fires and how fast.
fn gun(kind: BulletFlags, pellets: u8, interval: f32) -> &'static str {
    if kind.intersects(BulletFlags::EXPLOSIVE | BulletFlags::STICKY) {
        "gun_launcher"
    } else if pellets >= 3 {
        "gun_shotgun"
    } else if kind.contains(BulletFlags::HEAVY) {
        "gun_heavy"
    } else if kind.intersects(
        BulletFlags::HOMING
            | BulletFlags::ICE
            | BulletFlags::LEECH
            | BulletFlags::PIERCING
            | BulletFlags::SHOCK,
    ) {
        "gun_energy"
    } else if interval < 0.19 {
        "gun_rapid"
    } else {
        "gun_pea"
    }
}

/// How a prop sounds: (sound, gain, pitch) when shot, when bumped and when broken.
fn material_sounds(m: Material) -> [(&'static str, f32, f32); 3] {
    match m {
        Material::Wood => {
            [("bullet_hit_wood", 1.0, 1.0), ("wood_impact", 1.0, 1.0), ("crate_break", 1.0, 1.0)]
        }
        Material::Metal => {
            [("bullet_hit_metal", 1.0, 1.0), ("metal_impact", 1.0, 1.0), ("metal_impact", 1.5, 0.8)]
        }
        Material::Stone => {
            [("bullet_hit_wood", 1.0, 0.75), ("wood_impact", 1.1, 0.6), ("crate_break", 1.0, 0.7)]
        }
        Material::Glass => [
            ("bullet_hit_metal", 0.8, 1.6),
            ("metal_impact", 0.6, 1.7),
            ("bullet_hit_metal", 1.6, 1.9),
        ],
        Material::Ice => [
            ("bullet_hit_metal", 0.8, 1.35),
            ("wood_impact", 0.9, 1.4),
            ("status_freeze", 1.2, 1.2),
        ],
        Material::Rubber => {
            [("bullet_bounce", 1.2, 0.7), ("blob_land", 1.2, 0.8), ("blob_death", 0.6, 1.3)]
        }
    }
}

impl Cues {
    /// Call after [`View::advance`], with the events it returned.
    pub fn update(
        &mut self,
        audio: &mut Audio,
        view: &View,
        frame: &Frame,
        events: &[GameEvent],
        dt: f64,
    ) {
        self.time += dt;
        if self.phase.is_none() {
            self.phase = Some(phase_before(view.phase.phase, events));
        }
        for event in events {
            self.react(audio, view, frame, event);
        }
        self.watch(audio, view, frame);
        self.announce(audio);

        audio.set_music(match view.phase.phase {
            Phase::Warmup | Phase::Countdown | Phase::Playing | Phase::RoundEnd => Music::Battle,
            Phase::CardPick => Music::CardPick,
            Phase::MatchEnd => Music::Victory,
        });
        let lava = view.map.def.hazards.iter().any(|h| h.kind == HazardKind::Lava);
        audio.set_ambience(true, lava);
    }

    /// Things that are states rather than events.
    fn watch(&mut self, audio: &mut Audio, view: &View, frame: &Frame) {
        for p in frame.players.iter().filter(|p| p.state.alive()) {
            let before = self.status.insert(p.state.id, p.state.status).unwrap_or_default();
            let new = p.state.status - before;
            for (flag, id) in [
                (StatusFlags::POISONED, "status_poison"),
                (StatusFlags::BURNING, "status_burn"),
                (StatusFlags::SLOWED, "status_freeze"),
                (StatusFlags::REGENERATING, "status_heal"),
                (StatusFlags::MARKED, "note_slap"),
                (StatusFlags::SHIELDED, "shield_up"),
            ] {
                if new.contains(flag) {
                    audio.play(id, Some(p.pos));
                }
            }
            let water = view.map.def.ambience(p.pos, p.state.radius.get(), 0.0).water;
            let was = self.wet.contains(&p.state.id);
            if was != (water > if was { 0.02 } else { 0.25 }) {
                if was {
                    self.wet.remove(&p.state.id);
                } else {
                    self.wet.insert(p.state.id);
                }
                let gain = 0.5 + p.vel.length() * 0.05;
                let pitch = if was { 1.25 } else { 1.0 };
                audio.play_with("water_splash", Some(p.pos), gain.min(1.2), pitch);
            }
            self.listen_around(audio, view, frame, p);
            if view.is_local(p.state.id) {
                if !p.state.pulse_cooldown.is_zero() {
                    self.pulse_waiting.insert(p.state.id);
                } else if self.pulse_waiting.remove(&p.state.id) {
                    audio.play("pulse_ready", None);
                }
            }
        }
        self.tick_bomb(audio, view, frame);
        self.watch_machines(audio, view, frame);
        if let (Phase::Countdown, Some(ticks)) = (view.phase.phase, view.phase.ticks_left) {
            let second = (ticks as u32).div_ceil(TICK_RATE);
            if second != self.beep && (1..=3).contains(&second) {
                audio.play("countdown_beep", None);
            }
            self.beep = second;
            if second <= 1 && !self.ready_said {
                self.ready_said = true;
                audio.say("vo_ready", CHATTER);
            }
        }
    }

    /// The bomb ticks, faster and higher towards the end.
    fn tick_bomb(&mut self, audio: &mut Audio, view: &View, frame: &Frame) {
        let Objective::Bomb { carrier: Some(id), fuse } = frame.objective else {
            self.tick = None;
            return;
        };
        let left = fuse as f64 / TICK_RATE as f64;
        // Seconds between two ticks
        let pause = if left < 1.5 { 0.12 } else { (left * 0.09).clamp(0.2, 0.9) };
        if self.tick.is_some_and(|t| self.time - t < pause) {
            return;
        }
        self.tick = Some(self.time);
        let at = frame.players.iter().find(|p| p.state.id == id).map(|p| p.pos);
        let hurry = (1.0 - left as f32 / 8.0).clamp(0.0, 1.0);
        let gain = if view.is_local(id) { 0.9 } else { 0.45 } + 0.3 * hurry;
        audio.play_with("countdown_beep", at, gain, 1.5 + 0.7 * hurry);
    }

    /// Winds, odd gravity, belts and cannons are heard when somebody gets into them.
    fn listen_around(&mut self, audio: &mut Audio, view: &View, frame: &Frame, p: &PlayerView) {
        let def = &view.map.def;
        let clock = view.map.time_at(frame.present);
        let inside = |z: &&ZoneDef| {
            let d = p.pos - z.pos;
            d.x.abs() < z.half.x && d.y.abs() < z.half.y
        };
        let radius = p.state.radius.get();
        let feet = p.pos + Vec2 { x: 0.0, y: radius };
        let on = |s: &&StaticDef| {
            let Shape::Box { half } = s.shape else { return false };
            let d = feet - s.pos;
            s.belt != 0.0 && d.x.abs() < half.x + 0.2 && (d.y + half.y).abs() < 0.2
        };
        let zones = || def.zones.iter().filter(inside);
        let now = Around {
            wind: zones().any(|z| z.wind_at(clock).length() > 6.0),
            light: zones().any(|z| matches!(z.kind, ZoneKind::Gravity { .. })),
            belt: p.state.flags.contains(PlayerFlags::GROUNDED)
                && def.statics.iter().any(|s| on(&s)),
            cannon: def.cannons.iter().any(|c| c.pos.distance(p.pos) < 0.12),
        };
        let id = p.state.id;
        let was = self.around.insert(id, now).unwrap_or_default();
        let gain = if view.is_local(id) { 1.0 } else { 0.5 };
        for (is, was, sound, every) in [
            (now.wind, was.wind, "wind_gust", 1.5),
            (now.light, was.light, "gravity_warp", 1.5),
            (now.belt, was.belt, "belt_rattle", 0.9),
            (now.cannon, was.cannon, "cannon_load", 0.5),
        ] {
            if is && !was && self.now(sound, id, every) {
                audio.play_with(sound, Some(p.pos), gain, 1.0);
            }
        }
    }

    /// Lasers and magnets follow a timetable instead of sending events.
    fn watch_machines(&mut self, audio: &mut Audio, view: &View, frame: &Frame) {
        let def = &view.map.def;
        let clock = view.map.time_at(frame.present);
        let beams = def.beams.iter().map(|b| match b.phase_at(clock) {
            BeamPhase::On(_) => 2,
            BeamPhase::Off(left) => (left < BeamDef::WARNING) as u8,
        });
        let magnets = def.magnets.iter().map(|m| m.strength_at(clock) * m.pull > 0.0);
        let now: (Vec<u8>, Vec<bool>) = (beams.collect(), magnets.collect());
        // The first look at a map is no news.
        if (now.0.len(), now.1.len()) == (self.machines.0.len(), self.machines.1.len()) {
            for ((b, is), was) in def.beams.iter().zip(&now.0).zip(&self.machines.0) {
                let (from, to) = b.ends_at(clock);
                let at = Some(from.lerp(to, 0.5));
                match (was, is) {
                    (0, 1) => audio.play("laser_warn", at),
                    (0 | 1, 2) => audio.play("laser_on", at),
                    _ => {}
                }
            }
            for ((m, is), was) in def.magnets.iter().zip(&now.1).zip(&self.machines.1) {
                if is != was {
                    let pitch = if *is { 0.92 } else { 1.12 };
                    audio.play_with("magnet_flip", Some(m.pos), 1.0, pitch);
                }
            }
        }
        self.machines = now;
    }

    fn announce(&mut self, audio: &mut Audio) {
        if let Some((_, line, priority)) = self.later.filter(|l| self.time >= l.0) {
            audio.say(line, priority);
            self.later = None;
        }
        let Some(k) = self.knockouts.take_if(|k| self.time - k.since > DOUBLE_SECONDS) else {
            return;
        };
        let line = match k {
            Knockouts { count: 2.., .. } => "vo_double_knockout",
            Knockouts { ring_out: true, .. } => "vo_ring_out",
            _ => "vo_knockout",
        };
        if k.last || k.count > 1 || self.time - self.last_chatter > CHATTER_SECONDS {
            self.last_chatter = self.time;
            audio.say(line, if k.last { NEWS } else { CHATTER });
        }
    }

    /// Whether a repeating cue may sound again, and if so, not for another `every` seconds.
    fn now(&mut self, what: &'static str, id: PlayerId, every: f64) -> bool {
        let next = self.not_before.entry((what, id)).or_default();
        let ok = self.time >= *next;
        if ok {
            *next = self.time + every;
        }
        ok
    }

    fn react(&mut self, audio: &mut Audio, view: &View, frame: &Frame, event: &GameEvent) {
        let own = |id: PlayerId| if view.is_local(id) { 1.0 } else { OTHERS };
        let place = |id: PlayerId| frame.players.iter().find(|p| p.state.id == id).map(|p| p.pos);
        if let GameEvent::PhaseChanged(p) = event {
            self.phase = Some(p.phase);
        }
        let playing = self.phase == Some(Phase::Playing);
        match event {
            // ---- blobs
            &GameEvent::ShotFired { id, pos, kind, pellets, .. } => {
                let stats =
                    view.roster.get(&id).map(|r| Stats::for_player(&r.cards, view.setup.mutators));
                let interval = stats.map_or(1.0, |s| s.fire_interval);
                audio.play_with(gun(kind, pellets, interval), Some(pos.get()), own(id), 1.0);
            }
            &GameEvent::Jumped { id, pos, kind } => {
                let (sound, pitch) = match kind {
                    JumpKind::Ground => ("blob_jump", 1.0),
                    JumpKind::Wall => ("blob_wall_jump", 1.0),
                    JumpKind::Air => ("blob_jump", 1.25),
                };
                audio.play_with(sound, Some(pos.get()), own(id), pitch);
            }
            &GameEvent::Landed { id, pos, speed } if speed > 3 => {
                let hard = (speed as f32 / 18.0).min(1.3);
                audio.play_with("blob_land", Some(pos.get()), hard * own(id), 1.15 - 0.2 * hard);
            }
            &GameEvent::PulseUsed { id, pos, .. } => {
                audio.play_with("pulse", Some(pos.get()), own(id), 1.0);
            }
            &GameEvent::ReloadStarted { id, .. } if view.is_local(id) => {
                audio.play("reload_start", None)
            }
            &GameEvent::ReloadFinished { id } if view.is_local(id) => {
                audio.play("reload_done", None)
            }
            &GameEvent::DryFire { id } if view.is_local(id) => {
                if self.now("gun_empty", id, 0.12) {
                    audio.play("gun_empty", None);
                }
            }
            &GameEvent::Damaged { id, kind, amount, pos, .. } if amount > 0 => {
                let (sound, gain, pitch, every) = match kind {
                    DamageKind::Lava => ("lava_burn", 1.0, 1.0, 0.35),
                    DamageKind::Saw => ("saw_hit", 1.0, 1.0, 0.25),
                    DamageKind::Spikes => ("saw_hit", 0.7, 1.35, 0.3),
                    DamageKind::Ram => ("bullet_hit_blob", 1.2, 0.55, 0.1),
                    DamageKind::Crush => ("bullet_hit_blob", 1.2, 0.7, 0.1),
                    DamageKind::Fire => ("status_burn", 0.5, 1.2, 0.8),
                    DamageKind::Poison => ("status_poison", 0.5, 1.1, 0.8),
                    DamageKind::SuddenDeath => ("lava_burn", 0.8, 0.8, 0.4),
                    DamageKind::Laser => ("laser_hit", 1.0, 1.0, 0.25),
                    // These already make a noise of their own.
                    DamageKind::Bullet
                    | DamageKind::Explosion
                    | DamageKind::Pulse
                    | DamageKind::Toll
                    | DamageKind::RingOut => return,
                };
                if self.now(sound, id, every) {
                    audio.play_with(sound, Some(pos.get()), gain, pitch);
                }
            }
            &GameEvent::Healed { id, amount } if amount > 0 => {
                if self.now("status_heal", id, 0.5) {
                    audio.play_with("status_heal", place(id), own(id), 1.0);
                }
            }
            &GameEvent::Died { cause, pos, .. } => {
                let ring_out = cause == DamageKind::RingOut;
                let sound = if ring_out { "blob_ringout" } else { "blob_death" };
                audio.play(sound, Some(pos.get()));
                if playing {
                    let k = self.knockouts.get_or_insert(Knockouts {
                        since: self.time,
                        count: 0,
                        ring_out,
                        last: false,
                    });
                    k.count += 1;
                    k.ring_out &= ring_out;
                }
            }
            &GameEvent::Spawned { id, pos, kind, .. } => {
                let gain = if kind == SpawnKind::DropIn { 1.0 } else { 0.7 * own(id) };
                audio.play_with("blob_spawn", Some(pos.get()), gain, 1.0);
                self.status.remove(&id);
            }
            &GameEvent::Emote { id, .. } => audio.play("emote_pop", place(id)),

            // ---- bullets
            &GameEvent::BulletBounced { pos, .. } => audio.play("bullet_bounce", Some(pos.get())),
            &GameEvent::BulletHit { pos, target, .. } => {
                let brick = |s: &StaticDef| {
                    let d = (pos.get() - s.pos).rotated(-s.rot);
                    let near = |half: Vec2| d.x.abs() < half.x + 0.3 && d.y.abs() < half.y + 0.3;
                    s.brick.is_some() && matches!(s.shape, Shape::Box { half } if near(half))
                };
                let (sound, gain, pitch) = match target {
                    HitTarget::World if view.map.def.statics.iter().any(brick) => {
                        ("brick_hit", 1.0, 1.0)
                    }
                    HitTarget::Player(_) => ("bullet_hit_blob", 1.0, 1.0),
                    HitTarget::Prop(id) => {
                        let def = view.prop_defs.get(&id);
                        material_sounds(def.map_or(Material::Wood, |d| d.material))[0]
                    }
                    HitTarget::World => match view.map.def.theme {
                        Theme::Foundry | Theme::Neon | Theme::Glacier | Theme::Orbit => {
                            ("bullet_hit_metal", 0.6, 1.0)
                        }
                        Theme::Dusk
                        | Theme::Meadow
                        | Theme::Desert
                        | Theme::Lagoon
                        | Theme::Cloudtop
                        | Theme::Carnival
                        | Theme::Playroom => ("bullet_hit_wood", 0.6, 1.0),
                        Theme::Candy | Theme::Fungus => ("bullet_hit_wood", 0.6, 0.75),
                    },
                    HitTarget::Bullet(_) => ("bullet_deflect", 0.6, 1.0),
                };
                audio.play_with(sound, Some(pos.get()), gain, pitch);
            }
            &GameEvent::BulletExpired { pos, .. } => audio.play("bullet_fizzle", Some(pos.get())),
            &GameEvent::BulletDeflected { pos, .. } => {
                audio.play("bullet_deflect", Some(pos.get()))
            }

            // ---- world
            &GameEvent::Explosion { pos, radius, .. } => {
                let (at, r) = (pos.get(), radius.get());
                let barrel =
                    self.barrel.take_if(|b| self.time - b.1 < 0.2 && b.0.distance(at) < 1.0);
                let sound = match barrel {
                    Some(_) => "explosion_barrel",
                    None if r >= 2.0 => "explosion_big",
                    None => "explosion_small",
                };
                audio.play_with(sound, Some(at), (0.6 + r * 0.25).min(1.2), 1.0);
            }
            &GameEvent::PropDestroyed { id, pos, .. } => {
                let at = pos.get();
                let Some(def) = view.prop_defs.get(&id) else { return };
                if def.kind == PropKind::ExplosiveBarrel {
                    self.barrel = Some((at, self.time));
                    return;
                }
                let (sound, gain, pitch) = material_sounds(def.material)[2];
                audio.play_with(sound, Some(at), gain, pitch);
                if def.material == Material::Glass {
                    audio.play_with("crate_break", Some(at), 0.7, 1.8);
                }
            }
            &GameEvent::PropImpact { id, pos, speed } if speed >= 4 => {
                let Some(def) = view.prop_defs.get(&id) else { return };
                let (sound, gain, pitch) = material_sounds(def.material)[1];
                let hard = (speed as f32 / 14.0).min(1.2);
                audio.play_with(sound, Some(pos.get()), gain * hard, pitch * (1.1 - 0.15 * hard));
            }
            &GameEvent::ShieldHit { pos, broken, .. } => {
                let pitch = if broken { 0.65 } else { 1.2 };
                audio.play_with("bullet_deflect", Some(pos.get()), 0.9, pitch);
            }
            &GameEvent::Revived { pos, .. } => {
                audio.play("blob_spawn", Some(pos.get()));
                audio.play_with("status_heal", Some(pos.get()), 1.4, 0.8);
            }
            GameEvent::PropSpawned { def, .. } => {
                audio.play_with("blob_spawn", Some(def.pos), 0.4, 0.8);
            }
            &GameEvent::BouncePadUsed { pad, .. } => {
                let at = view.map.def.bounce_pads.get(pad as usize).map(|p| p.pos);
                audio.play("bounce_pad", at);
            }
            &GameEvent::Teleported { id, portal, end } => {
                let ends = view.map.def.portals.get(portal as usize).map(|p| &p.ends);
                let at = ends.and_then(|e| e.get(end as usize)).map(|e| e.pos);
                let gain = id.map_or(0.45, own);
                audio.play_with("portal_whoosh", at, gain, 1.0);
            }
            &GameEvent::BulletTeleported { to, .. } => {
                audio.play("portal_blip", Some(to.get()));
            }
            &GameEvent::PlatformCrumbling { index } => {
                let at = view.map.def.statics.get(index as usize).map(|s| s.pos);
                audio.play("platform_crack", at);
            }
            &GameEvent::PlatformFell { index } => {
                let at = view.map.def.statics.get(index as usize).map(|s| s.pos);
                let cloud = view.map.def.theme == Theme::Cloudtop;
                let (sound, pitch) =
                    if cloud { ("bullet_fizzle", 0.5) } else { ("platform_fall", 1.0) };
                audio.play_with(sound, at, 0.8, pitch);
            }
            &GameEvent::PlatformBack { index } => {
                let at = view.map.def.statics.get(index as usize).map(|s| s.pos);
                audio.play("platform_back", at);
            }
            &GameEvent::CannonFired { cannon, .. } => {
                let at = view.map.def.cannons.get(cannon as usize).map(|c| c.pos);
                audio.play("cannon_fire", at);
            }
            &GameEvent::PlateSwitched { plate, down } => {
                let Some(def) = view.map.def.plates.get(plate as usize) else { return };
                let (gain, pitch) = if down { (1.0, 1.0) } else { (0.6, 1.3) };
                audio.play_with("button_down", Some(def.pos), gain, pitch);
                if let Some(s) =
                    def.doors.first().and_then(|d| view.map.def.statics.get(d.piece as usize))
                {
                    audio.play_with("door_slide", Some(s.pos), gain, pitch);
                }
            }
            &GameEvent::BrickBroken { index, .. } => {
                let at = view.map.def.statics.get(index as usize).map(|s| s.pos);
                audio.play("brick_break", at);
            }
            &GameEvent::BrickBack { index } => {
                let at = view.map.def.statics.get(index as usize).map(|s| s.pos);
                audio.play_with("platform_back", at, 0.8, 0.8);
            }
            &GameEvent::Arced { to, .. } => audio.play("zap_arc", Some(to.get())),
            &GameEvent::Slipped { pos, .. } => audio.play("soap_slip", Some(pos.get())),
            // ---- cards
            GameEvent::GadgetPlaced(g) => {
                let (sound, gain, pitch) = match g.kind {
                    GadgetKind::Mine => ("reload_done", 0.8, 0.8),
                    GadgetKind::Decoy => ("emote_pop", 1.0, 0.7),
                    GadgetKind::Well => ("pulse", 0.9, 0.5),
                    GadgetKind::Molasses => ("blob_death", 0.6, 0.6),
                };
                audio.play_with(sound, Some(g.pos.get()), gain, pitch);
            }
            &GameEvent::Swapped { from_a, from_b, .. } => {
                for at in [from_a, from_b] {
                    audio.play_with("blob_spawn", Some(at.get()), 0.9, 1.5);
                }
            }
            &GameEvent::Yanked { to, .. } => {
                audio.play("rope_zip", Some(to.get()));
            }
            &GameEvent::PropPrimed { id, .. } => {
                let prop = frame.props.iter().find(|p| p.state.id == id).map(|p| p.pos);
                audio.play_with("status_burn", prop, 1.2, 1.5);
            }

            // ---- modes
            &GameEvent::BombPassed { from, to, .. } => {
                let sound = if from.is_some() { "bullet_deflect" } else { "status_burn" };
                audio.play_with(sound, place(to), 1.3, if from.is_some() { 0.7 } else { 1.2 });
                audio.play_with("emote_pop", place(to), own(to), 0.6);
            }
            GameEvent::HillTaken { by: Some(side), .. } => {
                let ours = view.roster.values().any(|r| r.side() == *side && view.is_local(r.id));
                audio.play_with("pulse_ready", None, 0.9, if ours { 1.15 } else { 0.65 });
            }
            // ---- people
            &GameEvent::PlayerLeft { id } => {
                self.gone.insert(id);
            }
            GameEvent::PlayerJoined(r) if !self.gone.remove(&r.id) && !r.bot => {
                audio.say("vo_new_challenger", CHATTER);
            }
            // ---- match
            GameEvent::PhaseChanged(p) => match p.phase {
                Phase::Countdown => {
                    (self.beep, self.ready_said) = (0, false);
                    self.knockouts = None;
                    let goal = view.room.points_to_win;
                    let close = view.roster.values().any(|r| r.score + 1 == goal);
                    if close && goal > 1 {
                        audio.say("vo_match_point", NEWS);
                    } else if p.round > 1 {
                        audio.say("vo_next_round", CHATTER);
                    }
                }
                Phase::Playing => {
                    audio.play("countdown_go", None);
                    audio.say("vo_tumble", NEWS);
                }
                _ => {}
            },
            GameEvent::RoundEnded { .. } => {
                if let Some(k) = &mut self.knockouts {
                    k.last = true;
                }
            }
            GameEvent::CardOffered(offer) if !offer.catch_up => {
                self.later = Some((self.time + 0.4, "vo_pick_a_card", NEWS));
            }
            GameEvent::SuddenDeath => {
                audio.say("vo_sudden_death", URGENT);
                audio.play_with("explosion_big", None, 0.7, 0.6);
            }
            GameEvent::MatchEnded { cut_short: true, .. } => {}
            GameEvent::MatchEnded { .. } => {
                self.later = Some((self.time + 0.9, "vo_winner", URGENT));
            }

            _ => {}
        }
    }
}

/// The phase before the first of these events. The view has already seen all of them.
fn phase_before(now: Phase, events: &[GameEvent]) -> Phase {
    let first = events.iter().find_map(|e| match e {
        GameEvent::PhaseChanged(p) => Some(p.phase),
        _ => None,
    });
    match first {
        None => now,
        Some(Phase::RoundEnd) => Phase::Playing,
        // Nobody scores in any of the others.
        Some(_) => Phase::Countdown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The knock-out that decides a round comes in one batch with the end of it.
    #[test]
    fn the_last_knock_out_still_counts() {
        let change =
            |phase| GameEvent::PhaseChanged(PhaseInfo { phase, round: 1, ticks_left: None });
        assert_eq!(phase_before(Phase::CardPick, &[change(Phase::RoundEnd)]), Phase::Playing);
        assert_eq!(phase_before(Phase::CardPick, &[change(Phase::Playing)]), Phase::Countdown);
        assert_eq!(phase_before(Phase::CardPick, &[]), Phase::CardPick);
    }

    #[test]
    fn guns_sound_like_what_they_fire() {
        assert_eq!(gun(BulletFlags::empty(), 1, 0.28), "gun_pea");
        assert_eq!(gun(BulletFlags::empty(), 1, 0.1), "gun_rapid");
        assert_eq!(gun(BulletFlags::POISON, 6, 0.4), "gun_shotgun");
        assert_eq!(gun(BulletFlags::EXPLOSIVE | BulletFlags::HEAVY, 6, 0.4), "gun_launcher");
        assert_eq!(gun(BulletFlags::ICE, 1, 0.3), "gun_energy");
    }

    #[test]
    fn repeating_cues_are_spaced_out() {
        let mut c = Cues::default();
        assert!(c.now("lava_burn", 1, 0.35));
        assert!(!c.now("lava_burn", 1, 0.35));
        assert!(c.now("lava_burn", 2, 0.35));
        c.time = 0.4;
        assert!(c.now("lava_burn", 1, 0.35));
    }
}
