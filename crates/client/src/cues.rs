//! Which sounds and music go with what happens in the game. Stings that belong to something the
//! interface shows (cards, banners, people coming and going) are played there.

use crate::arena::Wet;
use crate::audio::{Audio, Music};
use crate::view::{Frame, PlayerView, View};
use std::collections::{BTreeMap, BTreeSet};
use tumblefire_core::protocol::*;
use tumblefire_core::stats::Stats;
use tumblefire_core::{TICK_RATE, Vec2};

/// Other players' guns and footsteps, relative to one's own.
const OTHERS: f32 = 0.72;
/// Guns with less time than this between two shots, in seconds, are quieter.
const RAPID: f32 = 0.19;

#[derive(Default)]
pub struct Cues {
    time: f64,
    /// Last whole second marked by a beep.
    beep: u32,
    wet: Wet,
    /// What each blob was in or on a moment ago.
    around: BTreeMap<PlayerId, Around>,
    /// The map's lasers (0 off, 1 about to go on, 2 on) and magnets (which way they work).
    machines: (Vec<u8>, Vec<bool>),
    /// Cues that would otherwise repeat every tick: earliest next time.
    not_before: BTreeMap<(&'static str, PlayerId), f64>,
    status: BTreeMap<PlayerId, StatusFlags>,
    /// Local players whose pulse is not ready.
    pulse_waiting: BTreeSet<PlayerId>,
    /// Where an explosive barrel has just burst.
    barrel: Option<(Vec2, f64)>,
    /// When the bomb last ticked.
    tick: Option<f64>,
    /// The round the music was last chosen for.
    round: Option<u16>,
}

/// What the music depends on.
#[derive(Clone, Copy, Debug)]
struct Stakes {
    phase: Phase,
    /// See [`View::match_point`].
    match_point: bool,
    /// The arena is closing in, and there still is somebody to fight.
    sudden_death: bool,
    /// We have not seen this round before.
    new_round: bool,
}

/// Which music there should be, given what is on. It changes at most once during a round, and
/// never back: not when whoever could have won the match leaves, nor for the moment between the end
/// of a round and the cards.
fn music(now: Stakes, on: Music) -> Music {
    let pick = |showdown| if showdown { Music::Showdown } else { Music::Battle };
    match now.phase {
        Phase::Warmup => pick(now.match_point),
        Phase::Countdown => pick(now.match_point || on == Music::Showdown),
        Phase::Playing => {
            pick(on == Music::Showdown || now.sudden_death || (now.new_round && now.match_point))
        }
        Phase::RoundEnd => pick(on == Music::Showdown),
        Phase::CardPick => Music::CardPick,
        Phase::MatchEnd => Music::Victory,
    }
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

/// What it sounds like in such a place, by manifest id.
pub fn ambience(theme: Theme) -> &'static str {
    match theme {
        // Wind in the mountains
        Theme::Dusk => "amb_arena",
        Theme::Foundry => "amb_foundry",
        Theme::Glacier => "amb_glacier",
        Theme::Meadow => "amb_meadow",
        Theme::Neon => "amb_neon",
        Theme::Desert => "amb_desert",
        Theme::Lagoon => "amb_lagoon",
        Theme::Orbit => "amb_orbit",
        Theme::Cloudtop => "amb_cloudtop",
        Theme::Carnival => "amb_carnival",
        Theme::Candy => "amb_candy",
        Theme::Fungus => "amb_fungus",
        Theme::Playroom => "amb_playroom",
    }
}

/// The gun sound for a shot, by what it fires and how fast. What a hit does to people matters more
/// than how the bullet flies; the worst comes first.
fn gun(kind: BulletFlags, pellets: u8, interval: f32) -> &'static str {
    if kind.intersects(BulletFlags::EXPLOSIVE | BulletFlags::STICKY) {
        "gun_launcher"
    } else if pellets >= 3 {
        "gun_shotgun"
    } else if kind.contains(BulletFlags::HEAVY) {
        "gun_heavy"
    } else if kind.intersects(BulletFlags::SHOCK | BulletFlags::ARCING) {
        "gun_shock"
    } else if kind.contains(BulletFlags::ICE) {
        "gun_ice"
    } else if kind.contains(BulletFlags::FIRE) {
        "gun_fire"
    } else if kind.contains(BulletFlags::POISON) {
        "gun_poison"
    } else if kind.intersects(BulletFlags::HOMING | BulletFlags::LEECH | BulletFlags::PIERCING) {
        "gun_energy"
    } else if interval < RAPID {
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
        Material::Glass => {
            [("bullet_hit_metal", 0.8, 1.6), ("metal_impact", 0.6, 1.7), ("glass_break", 1.0, 1.0)]
        }
        Material::Ice => {
            [("bullet_hit_metal", 0.8, 1.35), ("wood_impact", 0.9, 1.4), ("glass_break", 0.9, 0.75)]
        }
        Material::Rubber => {
            [("bullet_bounce", 1.2, 0.7), ("blob_land", 1.2, 0.8), ("decoy_up", 0.9, 1.2)]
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
        for event in events {
            self.react(audio, view, frame, event);
        }
        self.watch(audio, view, frame);

        if let Some(track) = self.next_music(view, frame, audio.music()) {
            audio.set_music(track);
        }
        let lava = view.map.def.hazards.iter().any(|h| h.kind == HazardKind::Lava);
        audio.set_ambience(ambience(view.map.def.theme), lava);
    }

    /// `None` for somebody who has just come in, and does not know yet whether the arena closes in.
    fn next_music(&mut self, view: &View, frame: &Frame, on: Music) -> Option<Music> {
        if frame.tick == 0.0 {
            return None;
        }
        let PhaseInfo { phase, round, .. } = view.phase;
        let alive = frame.players.iter().filter(|p| p.state.alive());
        let sides: BTreeSet<Side> =
            alive.filter_map(|p| Some(view.roster.get(&p.state.id)?.side())).collect();
        let stakes = Stakes {
            phase,
            match_point: view.match_point(),
            sudden_death: frame.closing > 0.0 && sides.len() > 1,
            new_round: self.round.replace(round) != Some(round),
        };
        Some(music(stakes, on))
    }

    /// Somebody is dead, or starts anew. What they were in the middle of does not end with a sound.
    fn forget(&mut self, id: PlayerId) {
        self.wet.forget(id);
        self.status.remove(&id);
        self.around.remove(&id);
        self.pulse_waiting.remove(&id);
    }

    /// Things that are states rather than events.
    fn watch(&mut self, audio: &mut Audio, view: &View, frame: &Frame) {
        for p in &frame.players {
            if !p.state.alive() {
                self.forget(p.state.id);
                continue;
            }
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
            if let Some(wet) = self.wet.crossed(p.state.id, water) {
                let gain = 0.5 + p.vel.length() * 0.05;
                let pitch = if wet { 1.0 } else { 1.25 };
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
        match event {
            // ---- blobs
            &GameEvent::ShotFired { id, pos, kind, pellets, .. } => {
                let stats =
                    view.roster.get(&id).map(|r| Stats::for_player(&r.cards, view.setup.mutators));
                let interval = stats.map_or(1.0, |s| s.fire_interval);
                let sound = gun(kind, pellets, interval);
                let special = ["gun_shock", "gun_ice", "gun_fire", "gun_poison"].contains(&sound);
                let gain = if special && interval < RAPID { 0.65 } else { 1.0 };
                audio.play_with(sound, Some(pos.get()), gain * own(id), 1.0);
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
                    DamageKind::Spikes => ("spikes_hit", 1.0, 1.0, 0.3),
                    DamageKind::Ram => ("blob_ram", 1.0, 1.0, 0.1),
                    DamageKind::Crush => ("blob_crush", 1.0, 1.0, 0.1),
                    DamageKind::Fire => ("status_burn", 0.5, 1.2, 0.8),
                    DamageKind::Poison => ("status_poison", 0.5, 1.1, 0.8),
                    // In the end it is everybody at once.
                    DamageKind::SuddenDeath => {
                        ("sudden_burn", if view.is_local(id) { 1.0 } else { 0.5 }, 1.0, 0.5)
                    }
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
            }
            &GameEvent::Spawned { id, pos, kind, .. } => {
                let gain = if kind == SpawnKind::DropIn { 1.0 } else { 0.7 * own(id) };
                audio.play_with("blob_spawn", Some(pos.get()), gain, 1.0);
                self.forget(id);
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
                    // A moon or a decoy was in the way. Nothing comes back.
                    HitTarget::Bullet(_) => ("brick_hit", 1.0, 1.2),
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
            }
            &GameEvent::PropImpact { id, pos, speed } if speed >= 4 => {
                let Some(def) = view.prop_defs.get(&id) else { return };
                let (sound, gain, pitch) = material_sounds(def.material)[1];
                let hard = (speed as f32 / 14.0).min(1.2);
                audio.play_with(sound, Some(pos.get()), gain * hard, pitch * (1.1 - 0.15 * hard));
            }
            &GameEvent::ShieldHit { id, pos, broken } => {
                if broken {
                    audio.play("shield_break", Some(pos.get()));
                } else if self.now("shield_hit", id, 0.08) {
                    audio.play("shield_hit", Some(pos.get()));
                }
            }
            &GameEvent::Revived { pos, .. } => audio.play("revive", Some(pos.get())),
            GameEvent::PropSpawned { def, .. } => audio.play("prop_drop", Some(def.pos)),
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
                let sound = match g.kind {
                    // It arms itself while that plays.
                    GadgetKind::Mine => "mine_set",
                    GadgetKind::Decoy => "decoy_up",
                    GadgetKind::Well => "well_open",
                    GadgetKind::Molasses => "molasses_splat",
                };
                audio.play(sound, Some(g.pos.get()));
            }
            &GameEvent::Swapped { from_a, b, from_b, .. } => {
                // Both at once would only be louder.
                let at = if view.is_local(b) { from_b } else { from_a };
                audio.play("swap", Some(at.get()));
            }
            &GameEvent::Yanked { to, .. } => {
                audio.play("rope_zip", Some(to.get()));
            }
            &GameEvent::PropPrimed { id, .. } => {
                let prop = frame.props.iter().find(|p| p.state.id == id).map(|p| p.pos);
                audio.play("fuse_lit", prop);
            }

            // ---- modes
            &GameEvent::BombPassed { from, to, .. } => {
                let sound = if from.is_some() { "bomb_pass" } else { "fuse_lit" };
                audio.play_with(sound, place(to), own(to), 1.0);
            }
            GameEvent::HillTaken { by: Some(side), .. } => {
                let ours = view.roster.values().any(|r| r.side() == *side && view.is_local(r.id));
                audio.play(if ours { "hill_ours" } else { "hill_theirs" }, None);
            }
            // ---- match
            GameEvent::PhaseChanged(p) => match p.phase {
                Phase::Countdown => {
                    self.beep = 0;
                    let goal = view.room.points_to_win;
                    let close = view.roster.values().any(|r| r.score + 1 == goal);
                    if close && goal > 1 {
                        // Somebody may win the match with this round.
                        audio.play("match_point", None);
                    }
                }
                Phase::Playing => audio.play("countdown_go", None),
                _ => {}
            },
            GameEvent::SuddenDeath => audio.play("sudden_death", None),

            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tumblefire_core::room::{Room, RoomConfig, Timing};

    #[test]
    fn guns_sound_like_what_they_fire() {
        assert_eq!(gun(BulletFlags::empty(), 1, 0.28), "gun_pea");
        assert_eq!(gun(BulletFlags::empty(), 1, 0.1), "gun_rapid");
        assert_eq!(gun(BulletFlags::POISON, 6, 0.4), "gun_shotgun");
        assert_eq!(gun(BulletFlags::EXPLOSIVE | BulletFlags::HEAVY, 6, 0.4), "gun_launcher");
        assert_eq!(gun(BulletFlags::HOMING, 1, 0.3), "gun_energy");
        // Whatever else it does, one hears what a hit will do to one.
        assert_eq!(gun(BulletFlags::ICE | BulletFlags::HOMING, 1, 0.3), "gun_ice");
        assert_eq!(gun(BulletFlags::FIRE | BulletFlags::POISON, 1, 0.1), "gun_fire");
        assert_eq!(gun(BulletFlags::POISON | BulletFlags::BOUNCY, 1, 0.1), "gun_poison");
        for kind in [BulletFlags::SHOCK, BulletFlags::ARCING | BulletFlags::ICE] {
            assert_eq!(gun(kind, 1, 0.3), "gun_shock");
        }
    }

    #[test]
    fn music_follows_the_stakes() {
        use Music::{Battle, CardPick, Menu, Showdown, Victory};
        let calm = Stakes {
            phase: Phase::Playing,
            match_point: false,
            sudden_death: false,
            new_round: false,
        };
        let point = Stakes { match_point: true, ..calm };
        let sudden = Stakes { sudden_death: true, ..calm };
        let begins = |s: Stakes| Stakes { phase: Phase::Countdown, new_round: true, ..s };
        let ends = |s: Stakes| Stakes { phase: Phase::RoundEnd, ..s };
        for (now, on, expect) in [
            (begins(calm), CardPick, Battle),
            (begins(point), CardPick, Showdown),
            (begins(calm), Victory, Battle),
            (calm, Battle, Battle),
            // Somebody came back with their points, or the host has changed the goal: next time.
            (point, Battle, Battle),
            // Whoever could have won has left.
            (calm, Showdown, Showdown),
            (Stakes { phase: Phase::Countdown, ..calm }, Showdown, Showdown),
            (sudden, Battle, Showdown),
            (sudden, Showdown, Showdown),
            // The end is a bad moment for a change.
            (ends(calm), Battle, Battle),
            (ends(point), Battle, Battle),
            (ends(sudden), Battle, Battle),
            (ends(calm), Showdown, Showdown),
            // Dropping in
            (Stakes { new_round: true, ..calm }, Menu, Battle),
            (Stakes { new_round: true, ..point }, Menu, Showdown),
            (Stakes { new_round: true, ..sudden }, Menu, Showdown),
            (ends(point), Menu, Battle),
            // Lost the connection for a round.
            (Stakes { new_round: true, ..point }, Battle, Showdown),
            (Stakes { phase: Phase::CardPick, ..point }, Showdown, CardPick),
            (Stakes { phase: Phase::MatchEnd, ..point }, Showdown, Victory),
            (Stakes { phase: Phase::Warmup, ..calm }, Showdown, Battle),
            // Waiting for somebody to come back
            (Stakes { phase: Phase::Warmup, ..point }, CardPick, Showdown),
        ] {
            assert_eq!(music(now, on), expect, "{now:?} after {on:?}");
        }
    }

    /// Somebody in a room, who hears music.
    struct Listener {
        id: PlayerId,
        view: View,
        cues: Cues,
        on: Music,
        /// What was on in each round, by when it began.
        heard: BTreeMap<u32, Vec<Music>>,
    }

    impl Listener {
        fn new(room: &mut Room, name: &str) -> Self {
            let id = room.join(name, PlayerLook::default()).unwrap();
            let view = View::new(room.welcome_for(id));
            room.drain_outbox(id);
            Self { id, view, cues: Cues::default(), on: Music::Menu, heard: BTreeMap::new() }
        }
        fn listen(&mut self, room: &mut Room) {
            for message in room.drain_outbox(self.id) {
                if let ServerMsg::Events(batch) = message {
                    self.view.push_events(batch);
                }
            }
            if room.snapshot_due() {
                self.view.push_snapshot(room.snapshot_for(self.id));
            }
            self.view.advance(tumblefire_core::DT as f64, Some(room.sim().tick() as f64));
            let frame = self.view.frame();
            let Some(on) = self.cues.next_music(&self.view, &frame, self.on) else { return };
            self.on = on;
            let fight = matches!(self.on, Music::Battle | Music::Showdown);
            assert_eq!(fight, !matches!(self.view.phase.phase, Phase::CardPick | Phase::MatchEnd));
            if matches!(self.view.phase.phase, Phase::Playing | Phase::RoundEnd) {
                let heard = self.heard.entry(self.view.map.started).or_default();
                if heard.last() != Some(&self.on) {
                    heard.push(self.on);
                }
            }
        }
    }

    /// Bots play matches in all modes; somebody listens from the start, somebody watches, and
    /// people drop in at odd times.
    #[test]
    fn everybody_hears_when_it_gets_serious() {
        // Rounds that began with a match point, that had a sudden death, and with neither.
        let (mut points, mut deaths, mut others) = (0, 0, 0);
        for (mode, teams, patience) in [
            (Mode::LastStanding, 0, 4.0),
            (Mode::LastStanding, 2, 40.0),
            (Mode::HotPotato, 0, 3.0),
            (Mode::Stock, 2, 4.0),
            (Mode::KingOfTheHill, 3, 4.0),
        ] {
            let timing = Timing {
                sudden_death_after: patience,
                closing: 4.0,
                card_pick: 2.0,
                bot_pick: (0.1, 0.5),
                ..Default::default()
            };
            let mut room = Room::new(RoomConfig {
                bot_fill: 5,
                points_to_win: 2,
                hill_seconds: 5,
                mode,
                teams,
                timing,
                ..Default::default()
            });
            let mut all = vec![Listener::new(&mut room, "Ada"), Listener::new(&mut room, "Bob")];
            room.handle_msg(all[1].id, ClientMsg::SetSpectating(true));
            let (mut point, mut sudden) = (BTreeSet::new(), BTreeSet::new());
            let mut started = 0;
            for tick in 1..150 * TICK_RATE {
                room.tick();
                for event in room.last_events() {
                    match event {
                        GameEvent::MapChanged(map) => started = map.started,
                        GameEvent::SuddenDeath => {
                            sudden.insert(started);
                        }
                        _ => {}
                    }
                }
                if room.phase().phase == Phase::Countdown && room.match_nearly_over() {
                    point.insert(room.sim().map().started);
                }
                if tick % (17 * TICK_RATE) == 0 {
                    let last = all.len() - 1;
                    if last > 1 {
                        room.leave(all.remove(last).id);
                    }
                    all.push(Listener::new(&mut room, "Eve"));
                }
                all.iter_mut().for_each(|l| l.listen(&mut room));
            }
            for (began, heard) in all.iter().flat_map(|l| &l.heard) {
                let (point, sudden) = (point.contains(began), sudden.contains(began));
                let ok: &[&[Music]] = match (point, sudden) {
                    (true, _) => &[&[Music::Showdown]],
                    // Or it is over right away.
                    (false, true) => &[&[Music::Battle, Music::Showdown], &[Music::Battle]],
                    (false, false) => &[&[Music::Battle]],
                };
                assert!(ok.contains(&&heard[..]), "{mode:?} {teams}: {heard:?}, {point} {sudden}");
                points += point as u32;
                deaths += (heard.len() > 1) as u32;
                others += (!point && !sudden) as u32;
            }
        }
        assert!(points > 9 && deaths > 9 && others > 9, "{points} {deaths} {others}");
    }

    #[test]
    fn a_new_life_starts_with_nothing() {
        let mut cues = Cues::default();
        assert_eq!([0.0, 1.0].map(|w| cues.wet.crossed(3, w)), [None, Some(true)]);
        cues.pulse_waiting.insert(3);
        cues.status.insert(3, StatusFlags::BURNING);
        cues.forget(3);
        assert_eq!(cues.wet.crossed(3, 0.0), None);
        assert!(cues.pulse_waiting.is_empty() && cues.status.is_empty());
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
