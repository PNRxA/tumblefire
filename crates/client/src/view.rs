//! The client's picture of the room, and interpolation. Free of Godot types, so it can be tested.

use std::collections::{BTreeMap, VecDeque};
use tumblefire_core::math::lerp_angle;
use tumblefire_core::protocol::*;
use tumblefire_core::{TICK_RATE, Vec2};

/// How far in the past the arena is shown: 100 ms, i.e. three snapshots.
const DELAY_TICKS: f64 = 0.1 * TICK_RATE as f64;
/// Clock errors beyond this are jumped rather than smoothed over.
const MAX_CLOCK_ERROR: f64 = 20.0;

pub struct View {
    pub you: PlayerId,
    pub room: RoomInfo,
    pub map: MapInstance,
    pub roster: BTreeMap<PlayerId, RosterEntry>,
    pub phase: PhaseInfo,
    /// Shapes of all props that ever existed on this map.
    pub prop_defs: BTreeMap<PropId, PropDef>,
    /// The moment being shown.
    render_tick: f64,
    /// Oldest first.
    snapshots: VecDeque<Snapshot>,
    /// Batches for ticks not shown yet.
    upcoming: VecDeque<EventBatch>,
}

/// Everything that moves, at one instant.
#[derive(Default)]
pub struct Frame {
    pub tick: f64,
    pub players: Vec<PlayerView>,
    pub bullets: Vec<BulletView>,
    pub props: Vec<PropView>,
}

pub struct PlayerView {
    pub state: PlayerState,
    pub pos: Vec2,
    pub rot: f32,
    pub aim: f32,
}
pub struct BulletView {
    pub state: BulletState,
    pub pos: Vec2,
}
pub struct PropView {
    pub state: PropState,
    pub pos: Vec2,
    pub rot: f32,
}

impl View {
    pub fn new(w: Welcome) -> Self {
        let mut view = Self {
            you: w.you,
            room: w.room,
            map: w.map,
            roster: w.roster.into_iter().map(|r| (r.id, r)).collect(),
            phase: w.phase,
            prop_defs: BTreeMap::new(),
            render_tick: w.tick as f64 - DELAY_TICKS,
            snapshots: VecDeque::new(),
            upcoming: VecDeque::new(),
        };
        view.index_props();
        view.prop_defs.extend(w.extra_props);
        view
    }

    fn index_props(&mut self) {
        let defs = self.map.def.props.iter().cloned().enumerate();
        self.prop_defs = defs.map(|(i, p)| (i as PropId, p)).collect();
    }

    pub fn push_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshots.push_back(snapshot);
    }
    pub fn push_events(&mut self, batch: EventBatch) {
        self.upcoming.push_back(batch);
    }

    /// Moves the shown moment forward and returns the events it passed, already applied to the
    /// roster, map and phase. Use them for effects and sounds.
    pub fn advance(&mut self, dt: f64) -> Vec<GameEvent> {
        self.render_tick += dt * TICK_RATE as f64;
        if let Some(newest) = self.snapshots.back() {
            let error = newest.tick as f64 - DELAY_TICKS - self.render_tick;
            // Snapshots arrive in steps, so the error is noisy: correct it gently.
            self.render_tick += if error.abs() > MAX_CLOCK_ERROR { error } else { error * 0.05 };
        }
        // Keep one snapshot at or before the shown moment.
        while self.snapshots.get(1).is_some_and(|s| s.tick as f64 <= self.render_tick) {
            self.snapshots.pop_front();
        }
        let mut passed = vec![];
        while self.upcoming.front().is_some_and(|b| b.tick as f64 <= self.render_tick) {
            for event in self.upcoming.pop_front().expect("just peeked").events {
                self.apply(&event);
                passed.push(event);
            }
        }
        passed
    }

    fn apply(&mut self, event: &GameEvent) {
        match event {
            GameEvent::PlayerJoined(r) | GameEvent::RosterUpdated(r) => {
                self.roster.insert(r.id, r.clone());
            }
            GameEvent::PlayerLeft { id } => {
                self.roster.remove(id);
            }
            GameEvent::BotFillChanged(n) => self.room.bot_fill = *n,
            GameEvent::PhaseChanged(phase) => self.phase = *phase,
            GameEvent::MapChanged(map) => {
                self.map = (**map).clone();
                self.index_props();
                // Do not interpolate between maps.
                self.snapshots.retain(|s| s.tick >= map.started);
            }
            GameEvent::PropSpawned { id, def } => {
                self.prop_defs.insert(*id, def.clone());
            }
            GameEvent::CardPicked { id, card, .. } => {
                if let Some(r) = self.roster.get_mut(id) {
                    r.cards.push(*card);
                }
            }
            GameEvent::RoundEnded { scores, .. } => {
                for (id, score) in scores {
                    if let Some(r) = self.roster.get_mut(id) {
                        r.score = *score;
                    }
                }
            }
            GameEvent::MatchReset => {
                for r in self.roster.values_mut() {
                    (r.score, r.kills, r.deaths) = (0, 0, 0);
                    r.cards.clear();
                }
            }
            _ => {}
        }
    }

    /// The arena at the shown moment.
    pub fn frame(&self) -> Frame {
        let Some(a) = self.snapshots.front() else { return Frame::default() };
        let b = self.snapshots.get(1).unwrap_or(a);
        let t = if b.tick > a.tick {
            ((self.render_tick - a.tick as f64) / (b.tick - a.tick) as f64).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        // Whatever exists in `a` is shown, sliding towards where it is in `b`.
        let players = a.players.iter().map(|&s| {
            let n = b.players.iter().find(|n| n.id == s.id && n.alive() == s.alive()).unwrap_or(&s);
            PlayerView {
                state: s,
                pos: s.pos.get().lerp(n.pos.get(), t),
                rot: lerp_angle(s.rot.get(), n.rot.get(), t),
                aim: lerp_angle(s.aim.get(), n.aim.get(), t),
            }
        });
        let bullets = a.bullets.iter().map(|&s| {
            let pos = s.pos.get();
            // Bullets rarely survive for long, so carry on along the velocity instead of
            // stopping at the last known position.
            let next = match b.bullets.iter().find(|n| n.id == s.id) {
                Some(n) => n.pos.get(),
                None => pos + s.vel.get() * ((b.tick - a.tick) as f32 / TICK_RATE as f32),
            };
            BulletView { state: s, pos: pos.lerp(next, t) }
        });
        let props = a.props.iter().map(|&s| {
            let n = b.props.iter().find(|n| n.id == s.id).unwrap_or(&s);
            PropView {
                state: s,
                pos: s.pos.get().lerp(n.pos.get(), t),
                rot: lerp_angle(s.rot.get(), n.rot.get(), t),
            }
        });
        Frame {
            tick: self.render_tick,
            players: players.collect(),
            bullets: bullets.collect(),
            props: props.collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tumblefire_core::math::vec2;
    use tumblefire_core::room::{Room, RoomConfig};

    fn view() -> View {
        let mut room = Room::new(RoomConfig { bot_fill: 0, ..Default::default() });
        let id = room.join("A", PlayerLook::default()).unwrap();
        View::new(room.welcome_for(id))
    }

    fn snapshot(tick: Tick, x: f32) -> Snapshot {
        let prop = PropState { id: 0, pos: vec2(x, 0.0).into(), ..Default::default() };
        Snapshot { tick, props: vec![prop], ..Default::default() }
    }

    #[test]
    fn interpolates_behind_the_server() {
        let mut v = view();
        // 10 m/s, a snapshot every other tick, shown at 60 fps.
        for tick in 1..=120 {
            if tick % 2 == 0 {
                v.push_snapshot(snapshot(tick, tick as f32 / 6.0));
            }
            v.advance(1.0 / 60.0);
        }
        let frame = v.frame();
        assert!((frame.tick - (120.0 - DELAY_TICKS)).abs() < 1.5, "{}", frame.tick);
        assert!((frame.props[0].pos.x - frame.tick as f32 / 6.0).abs() < 0.02);
    }

    #[test]
    fn events_wait_for_their_tick() {
        let mut v = view();
        let left = GameEvent::PlayerLeft { id: v.you };
        v.push_events(EventBatch { tick: 60, events: vec![left.clone()] });
        v.push_snapshot(snapshot(58, 0.0));
        assert!(v.advance(0.0).is_empty());
        assert_eq!(v.roster.len(), 1);
        v.push_snapshot(snapshot(100, 0.0));
        assert_eq!(v.advance(0.0), vec![left]);
        assert!(v.roster.is_empty());
    }
}
