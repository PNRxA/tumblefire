//! What is different between the modes: when a round is won, who comes back to life, the hill and
//! the bomb.

use super::*;
use crate::bots::{Arena, Brief, hill_spots};
use crate::math;
use std::collections::BTreeSet;

/// Around the centres of the hill.
const HILL_HALF: Vec2 = vec2(2.5, 1.6);
/// Blobs this close to each other pass the bomb, m.
const TOUCH: f32 = 0.18;
/// How long the bomb cannot go back to where it came from.
const NO_RETURN: u32 = ticks(0.5);
/// Every bomb has a shorter fuse than the one before, down to a minimum in seconds.
const NEXT_FUSE: f32 = 0.9;
const SHORTEST_FUSE: f32 = 4.0;
const BOMB_RADIUS: f32 = 3.2;
const BOMB_DAMAGE: f32 = 30.0;
const BOMB_FORCE: f32 = 18.0;
/// Seconds of protection after a respawn in the middle of a round.
const ROUND_SHIELD: f32 = 1.0;

/// How far the round is, in the terms of its mode.
#[derive(Default)]
pub(super) struct Progress {
    /// Ticks on the hill.
    held: BTreeMap<Side, u16>,
    owner: Option<Side>,
    contested: bool,
    bomb: Option<Bomb>,
    next_bomb: Tick,
    bombs: i32,
}

struct Bomb {
    carrier: PlayerId,
    /// When it goes off.
    bang: Tick,
    from: Option<PlayerId>,
    passed: Tick,
}

impl Room {
    /// Whether the dead come back during the round.
    fn respawning(&self) -> bool {
        match self.setup.mode {
            Mode::KingOfTheHill => true,
            Mode::Stock => self.sudden_death.is_none(),
            Mode::LastStanding | Mode::HotPotato => false,
        }
    }

    /// Whether everybody may come back into a round they have left.
    pub(super) fn endless(&self) -> bool {
        self.setup.mode == Mode::KingOfTheHill
    }

    /// For the sim, and for people who want to know when they will be back.
    pub(super) fn respawn_delay(&self) -> Option<u32> {
        match self.phase {
            Phase::Warmup | Phase::MatchEnd => Some(ticks(self.config.timing.respawn)),
            Phase::Playing if self.respawning() => Some(ticks(self.config.timing.round_respawn)),
            _ => None,
        }
    }

    /// Whether a member who is dead will be back, or is alive.
    fn in_play(&self, m: &Member) -> bool {
        let alive = self.sim.blobs().get(&m.entry.id).is_some_and(|b| b.alive());
        alive
            || (self.phase == Phase::Playing
                && self.setup.mode == Mode::Stock
                && !m.waiting
                && m.lives > 0
                && self.respawning())
    }

    /// Whether a member is alive, or still has a part in the round and only waits to come back.
    pub(super) fn engaged(&self, m: &Member) -> bool {
        match self.phase {
            Phase::Playing if self.endless() => !m.waiting,
            _ => self.in_play(m),
        }
    }

    pub(super) fn may_respawn(&self, m: &Member) -> bool {
        match self.phase {
            Phase::Playing => {
                !m.waiting && self.respawning() && (self.setup.mode != Mode::Stock || m.lives > 0)
            }
            _ => true,
        }
    }

    pub(super) fn round_shield(&self) -> u16 {
        ticks(ROUND_SHIELD) as u16
    }

    /// The sides that could still win.
    fn sides_left(&self) -> BTreeSet<Side> {
        let endless = self.endless();
        let left = self.fighters().filter(|m| if endless { !m.waiting } else { self.in_play(m) });
        left.map(|m| m.entry.side()).collect()
    }

    /// Corrects what the sim cannot know.
    pub(super) fn amend(&self, event: &mut GameEvent) {
        if let GameEvent::Died { id, respawn_ticks, .. } = event
            && self.phase == Phase::Playing
            && self.setup.mode == Mode::Stock
            && self.members.get(id).is_none_or(|m| m.lives <= 1)
        {
            *respawn_ticks = None;
        }
    }

    pub(super) fn lose_life(&mut self, id: PlayerId) {
        if self.phase == Phase::Playing
            && let Some(m) = self.members.get_mut(&id)
        {
            m.lives = m.lives.saturating_sub(1);
        }
    }

    /// Lives for somebody who drops in: as many as whoever has the fewest.
    pub(super) fn grant_lives(&mut self, id: PlayerId) {
        let others = self.fighters().filter(|m| m.entry.id != id && !m.waiting && m.lives > 0);
        let fewest = others.map(|m| m.lives).min().unwrap_or(self.setup.lives);
        let lives = if self.phase == Phase::Playing { fewest } else { self.setup.lives };
        if let Some(m) = self.members.get_mut(&id) {
            m.lives = lives;
        }
    }

    // ---------------------------------------------------------------- the round

    /// When a map has been loaded.
    pub(super) fn prepare_mode(&mut self) {
        self.progress = Progress::default();
        let lives = self.setup.lives;
        self.members.values_mut().for_each(|m| m.lives = lives);
        if self.setup.mode == Mode::KingOfTheHill {
            self.setup.hill = Some(self.choose_hill());
        }
    }

    /// When the fighting starts. Returns the time limit in seconds.
    pub(super) fn begin_mode(&mut self) -> Option<f32> {
        self.progress.next_bomb = self.sim.tick() + ticks(self.config.timing.bomb_break);
        self.endless().then(|| {
            let rush = self.setup.mutators.contains(Mutators::RUSH);
            // Those who want to hold it for longer get more time for that.
            let extra = (self.setup.hold_ticks as f32 * DT - 10.0).max(0.0) * 2.0;
            (self.config.timing.hill_limit + extra) * if rush { 0.5 } else { 1.0 }
        })
    }

    /// Seconds until the arena starts closing in.
    pub(super) fn patience(&self) -> Option<f32> {
        let base = self.config.timing.sudden_death_after;
        let factor = match self.setup.mode {
            Mode::LastStanding => 1.0,
            Mode::KingOfTheHill => return None,
            Mode::HotPotato => 2.0,
            Mode::Stock => 0.75 + 0.25 * self.setup.lives as f32,
        };
        let rush = if self.setup.mutators.contains(Mutators::RUSH) { 0.25 } else { 1.0 };
        Some(base * factor * rush)
    }

    /// Whoever is waiting to come back when the arena closes in has waited too long.
    pub(super) fn last_call(&mut self) {
        let alive: Vec<PlayerId> = self.living();
        for (id, m) in &mut self.members {
            m.lives = alive.contains(id) as u8;
        }
        self.sim.respawn_ticks = None;
    }

    /// One tick of fighting. Returns the outcome once there is one: the winner, or a draw.
    pub(super) fn play_mode(&mut self) -> Option<Option<Side>> {
        let tick = self.sim.tick();
        match self.setup.mode {
            Mode::KingOfTheHill => return self.play_hill(),
            Mode::HotPotato => self.play_bomb(),
            Mode::LastStanding | Mode::Stock => {}
        }
        let left = self.sides_left();
        if left.len() > 1 {
            self.settling = None;
            return None;
        }
        let since = *self.settling.get_or_insert(tick);
        let settled = tick - since >= ticks(self.config.timing.settle);
        (left.is_empty() || settled).then(|| left.first().copied())
    }

    fn play_hill(&mut self) -> Option<Option<Side>> {
        let present = self.sides_left();
        if present.len() <= 1 {
            return Some(present.first().copied());
        }
        let hill = self.setup.hill?;
        let there: BTreeSet<Side> = self
            .living()
            .into_iter()
            .filter(|&id| self.sim.blob_pos(id).is_some_and(|p| hill.contains(p)))
            .filter_map(|id| Some(self.members.get(&id)?.entry.side()))
            .collect();
        let contested = there.len() > 1;
        let owner = there.first().copied().filter(|_| !contested);
        if (owner, contested) != (self.progress.owner, self.progress.contested) {
            (self.progress.owner, self.progress.contested) = (owner, contested);
            self.emit(GameEvent::HillTaken { by: owner, contested });
        }
        if let Some(side) = owner {
            let held = self.progress.held.entry(side).or_default();
            *held += 1;
            if *held >= self.setup.hold_ticks {
                return Some(Some(side));
            }
        }
        // Too long: whoever is ahead wins, as soon as somebody is.
        let end = self.phase_end?;
        let tick = self.sim.tick();
        if tick < end {
            return None;
        }
        let held = |s: &Side| self.progress.held.get(s).copied().unwrap_or(0);
        let best = present.iter().map(held).max().unwrap_or(0);
        let mut leaders = present.iter().filter(|s| held(s) == best);
        match (leaders.next(), leaders.next()) {
            (Some(&side), None) => Some(Some(side)),
            _ if tick >= end + ticks(self.config.timing.hill_overtime) => Some(None),
            _ => None,
        }
    }

    fn play_bomb(&mut self) {
        let tick = self.sim.tick();
        let living = self.living();
        let Some(bomb) = &self.progress.bomb else {
            if tick >= self.progress.next_bomb && self.sides_left().len() > 1 {
                self.hand_out_bomb(&living);
            }
            return;
        };
        let (carrier, from, bang) = (bomb.carrier, bomb.from, bomb.bang);
        let at = self.sim.blob_pos(carrier).filter(|_| living.contains(&carrier));
        if at.is_none() || tick >= bang {
            self.progress.bomb = None;
            self.progress.bombs += 1;
            self.progress.next_bomb = tick + ticks(self.config.timing.bomb_break);
            self.emit(GameEvent::BombGone { id: carrier, exploded: at.is_some() });
            if let Some(at) = at {
                let culprit = from.filter(|id| self.members.contains_key(id));
                self.sim.kill_blob(carrier, culprit, DamageKind::Explosion, vec2(0.0, -1.0));
                self.sim.blast(at, BOMB_RADIUS, BOMB_DAMAGE, BOMB_FORCE);
                self.absorb();
            }
            return;
        }
        // Does it touch anybody?
        let barred = from.filter(|_| tick - bomb.passed < NO_RETURN);
        let at = at.unwrap_or_default();
        let radius = |id| self.sim.blobs().get(&id).map_or(0.0, |b| b.stats().radius);
        let gap = |id: PlayerId| {
            let there = self.sim.blob_pos(id)?;
            Some(there.distance(at) - radius(id) - radius(carrier))
        };
        let others = living.iter().copied().filter(|&id| {
            id != carrier && Some(id) != barred && !self.sim.truce.allies(id, carrier)
        });
        let touched = others.filter_map(|id| Some((gap(id)?, id))).filter(|g| g.0 < TOUCH);
        if let Some((_, to)) = touched.min_by(|a, b| a.0.total_cmp(&b.0)) {
            let from = Some(carrier);
            self.progress.bomb = Some(Bomb { carrier: to, bang, from, passed: tick });
            self.emit(GameEvent::BombPassed { from, to, fuse: (bang - tick) as u16 });
        }
    }

    fn hand_out_bomb(&mut self, living: &[PlayerId]) {
        // Teams with more players left are more likely to get it, but nobody is safe.
        let Some(&to) = living.get(self.rng.random_range(0..living.len().max(1))) else { return };
        let first = self.settings.bomb_seconds as f32;
        let fuse = (first * math::powf(NEXT_FUSE, self.progress.bombs as f32))
            .max(SHORTEST_FUSE.min(first));
        let tick = self.sim.tick();
        let fuse = ticks(fuse);
        self.progress.bomb =
            Some(Bomb { carrier: to, bang: tick + fuse, from: None, passed: tick });
        self.emit(GameEvent::BombPassed { from: None, to, fuse: fuse as u16 });
    }

    /// For snapshots.
    pub(super) fn objective(&self) -> Objective {
        if !matches!(self.phase, Phase::Playing | Phase::RoundEnd) {
            return Objective::None;
        }
        let p = &self.progress;
        match self.setup.mode {
            Mode::LastStanding => Objective::None,
            Mode::KingOfTheHill => Objective::Hill {
                owner: p.owner,
                contested: p.contested,
                held: p.held.iter().map(|(&side, &t)| (side, t)).collect(),
            },
            Mode::HotPotato => {
                let end = p.bomb.as_ref().map_or(p.next_bomb, |b| b.bang);
                Objective::Bomb {
                    carrier: p.bomb.as_ref().map(|b| b.carrier),
                    fuse: end.saturating_sub(self.sim.tick()).min(u16::MAX as u32) as u16,
                }
            }
            Mode::Stock => {
                let part = self.fighters().filter(|m| !m.waiting);
                Objective::Lives(part.map(|m| (m.entry.id, m.lives)).collect())
            }
        }
    }

    pub(super) fn brief(&self) -> Brief {
        Brief {
            teams: self.sim.truce.teams.clone(),
            friendly_fire: self.setup.friendly_fire,
            harmless: self.sim.truce.harmless,
            hill: self.setup.hill.filter(|_| self.phase == Phase::Playing),
            bomb: self.progress.bomb.as_ref().map(|b| b.carrier),
        }
    }

    // ---------------------------------------------------------------- the hill

    /// Any map has a place that is flat, central, safe, and about as far from everybody.
    fn choose_hill(&mut self) -> HillZone {
        let map = self.sim.map();
        let states = self.sim.prop_states();
        let defs = self.sim.props();
        let props = || states.iter().filter_map(|s| Some((*s, &*defs.get(&s.id)?.def)));
        // Hazards move. Half of the time all doors are open, all blocks broken and all that can
        // crumble has done so, so that the hill is on none of them.
        let plates = map.def.plates.iter().enumerate();
        let open: Vec<PlateState> =
            plates.map(|(i, p)| PlateState { index: i as u8, down: 60, open: p.whole() }).collect();
        let blocks = map.def.statics.iter().enumerate().filter(|(_, s)| s.brick.is_some());
        let broken: Vec<BrickState> =
            blocks.map(|(i, _)| BrickState { index: i as u16, hp: 0.0.into(), ticks: 0 }).collect();
        let weak = map.def.statics.iter().enumerate().filter(|(_, s)| s.crumble.is_some());
        let fallen: Vec<CrumbleState> =
            weak.map(|(i, _)| CrumbleState { index: i as u16, gone: true, ticks: 60 }).collect();
        let arenas: Vec<Arena> = (0..12)
            .map(|i| {
                let arena = Arena::new(map, map.started + i * 45, 0.0, &[], &[], props());
                if i % 2 == 1 { arena.with_state(&fallen, &open, &broken) } else { arena }
            })
            .collect();
        let spots = hill_spots(&arenas, HILL_HALF);
        let work: u64 = arenas.iter().map(Arena::work).sum();
        let best = spots.iter().map(|s| s.1).fold(f32::MIN, f32::max);
        let good: Vec<Vec2> = spots.iter().filter(|s| s.1 > best - 1.0).map(|s| s.0).collect();
        let middle = || {
            let spawns = map.def.spawns.iter().copied();
            spawns.min_by(|a, b| a.length().total_cmp(&b.length())).unwrap_or_default()
        };
        let feet =
            if good.is_empty() { middle() } else { good[self.rng.random_range(0..good.len())] };
        self.thinking += work;
        // `feet` is where a blob would stand.
        HillZone { pos: feet - vec2(0.0, HILL_HALF.y - 0.6), half: HILL_HALF }
    }
}
