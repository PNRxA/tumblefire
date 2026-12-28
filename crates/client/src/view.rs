//! The client's picture of the room, and interpolation. Free of Godot types, so it can be tested.

use std::collections::{BTreeMap, VecDeque};
use tumblefire_core::math::lerp_angle;
use tumblefire_core::protocol::*;
use tumblefire_core::{DT, TICK_RATE, TICKS_PER_SNAPSHOT, Vec2};

/// Limits for how far in the past the arena is shown, relative to the snapshots that travel
/// fastest. See [`Arrivals`].
const MIN_DELAY_TICKS: f64 = 1.5;
const MAX_DELAY_TICKS: f64 = 0.25 * TICK_RATE as f64;
/// Until there is something to go by.
const FIRST_DELAY_TICKS: f64 = 0.08 * TICK_RATE as f64;
/// Slack beyond what the latest snapshots have needed.
const SPARE_TICKS: f64 = 0.75;
/// Snapshots to learn from, and the share of them that has to be in time.
const ARRIVALS: usize = 75;
const IN_TIME: f64 = 0.95;
/// Snapshots do not get this much faster all of a sudden: rather, some time has gone missing
/// here, during a long frame.
const LOST_TICKS: f64 = 3.0;
/// Clock errors beyond this are jumped rather than smoothed over.
const MAX_CLOCK_ERROR: f64 = 45.0;
/// Without fresh snapshots, things carry on along their velocity for this long, then freeze.
const MAX_EXTRAPOLATION_TICKS: f64 = 9.0;
/// The end of a round is savoured: playback speed, and for how long. It catches up afterwards.
const SLOW_RATE: f64 = 0.3;
const SLOW_SECONDS: f64 = 0.5;
/// Extra playback speed at most, when behind.
const CATCH_UP: f64 = 0.6;

pub struct View {
    /// Whoever plays on this machine, in the order of their seats.
    pub locals: Vec<PlayerId>,
    pub room: RoomInfo,
    /// The rules in force.
    pub setup: RoundSetup,
    pub map: MapInstance,
    pub roster: BTreeMap<PlayerId, RosterEntry>,
    /// `ticks_left` counts down.
    pub phase: PhaseInfo,
    /// Shapes of all props that ever existed on this map.
    pub prop_defs: BTreeMap<PropId, PropDef>,
    /// The moment being shown.
    render_tick: f64,
    arrivals: Arrivals,
    /// Seconds of slow motion left, and how many ticks it has cost and not caught up yet. The
    /// latter is only for rooms that run in this process.
    slow: f64,
    behind: f64,
    /// Oldest first. The last one at or before the shown moment, and its predecessor, are kept.
    snapshots: VecDeque<Snapshot>,
    /// Batches for ticks not shown yet.
    upcoming: VecDeque<EventBatch>,
    /// Points that bullets went through between snapshots, in order.
    waypoints: VecDeque<Waypoint>,
    /// Who pulled a trigger when.
    shots: VecDeque<(PlayerId, Tick)>,
}

/// When snapshots arrive, to find the shortest delay with which they are usually in time.
struct Arrivals {
    /// Local time in ticks.
    clock: f64,
    /// By how much each recent snapshot's tick was ahead of the clock.
    leads: VecDeque<f64>,
    /// The largest one as of the last frame.
    best: f64,
    /// Ticks between the last two snapshots.
    interval: f64,
    last: f64,
    delay: f64,
}

impl Arrivals {
    fn add(&mut self, tick: Tick) {
        let tick = tick as f64;
        if !self.leads.is_empty() {
            self.interval = (tick - self.last).min(6.0);
        }
        self.last = tick;
        let lead = tick - self.clock;
        if self.best + LOST_TICKS < lead {
            self.leads.clear();
        }
        self.leads.push_back(lead);
        if self.leads.len() > ARRIVALS {
            self.leads.pop_front();
        }
    }
    /// The tick that should be shown now.
    fn run(&mut self, step: f64) -> Option<f64> {
        self.clock += step;
        let mut leads: Vec<f64> = self.leads.iter().copied().collect();
        leads.sort_by(|a, b| b.total_cmp(a));
        let (best, last) = (*leads.first()?, leads.len() - 1);
        let late = best - leads[(last as f64 * IN_TIME) as usize];
        self.best = best;
        let want = (self.interval + late + SPARE_TICKS).clamp(MIN_DELAY_TICKS, MAX_DELAY_TICKS);
        // Quickly up, since things stutter right now; slowly down.
        self.delay += (want - self.delay).clamp(-0.01 * step, 0.25 * step);
        Some(self.clock + best - self.delay)
    }
}

struct Waypoint {
    bullet: BulletId,
    tick: Tick,
    pos: Vec2,
    /// The bullet is gone after this.
    last: bool,
}

/// Everything that moves, at one instant.
#[derive(Default)]
pub struct Frame {
    /// When most of it is.
    pub tick: f64,
    /// When the parts that are known in advance are: moving platforms and hazards.
    pub present: f64,
    /// When the blob of the (last) local player is.
    pub own_tick: f64,
    /// Sudden death progress, 0..=1.
    pub closing: f32,
    pub players: Vec<PlayerView>,
    pub bullets: Vec<BulletView>,
    pub props: Vec<PropView>,
    pub gadgets: Vec<GadgetState>,
    pub objective: Objective,
    /// Platforms that are about to fall, or gone.
    pub crumbles: Vec<CrumbleState>,
    /// Buttons that are down, or whose platforms are not back yet.
    pub plates: Vec<PlateState>,
    /// Blocks that are damaged, or gone.
    pub bricks: Vec<BrickState>,
}

#[derive(Clone)]
pub struct PlayerView {
    pub state: PlayerState,
    pub pos: Vec2,
    pub vel: Vec2,
    pub rot: f32,
    pub aim: f32,
}
pub struct BulletView {
    pub state: BulletState,
    pub pos: Vec2,
    pub vel: Vec2,
}
/// What is known about a bullet at some time.
pub enum Track {
    Flying(BulletView),
    Ended,
    Unknown,
}
pub struct PropView {
    pub state: PropState,
    pub pos: Vec2,
    pub rot: f32,
}

impl View {
    pub fn new(w: Welcome) -> Self {
        let mut view = Self {
            locals: vec![w.you],
            room: w.room,
            setup: w.setup,
            map: w.map,
            roster: w.roster.into_iter().map(|r| (r.id, r)).collect(),
            phase: w.phase,
            prop_defs: BTreeMap::new(),
            render_tick: w.tick as f64 - FIRST_DELAY_TICKS,
            arrivals: Arrivals {
                clock: 0.0,
                leads: VecDeque::new(),
                best: f64::MAX,
                interval: TICKS_PER_SNAPSHOT as f64,
                last: 0.0,
                delay: FIRST_DELAY_TICKS,
            },
            slow: 0.0,
            behind: 0.0,
            snapshots: VecDeque::new(),
            upcoming: VecDeque::new(),
            waypoints: VecDeque::new(),
            shots: VecDeque::new(),
        };
        view.index_props();
        view.prop_defs.extend(w.extra_props);
        view
    }

    pub fn is_local(&self, id: PlayerId) -> bool {
        self.locals.contains(&id)
    }

    /// Whether somebody, or a team, can win the match with this round, or the next one while it
    /// has not begun. Not in a match of a single round, where it would be so all the time.
    pub fn match_point(&self) -> bool {
        let goal = self.room.points_to_win;
        let close = |r: &RosterEntry| !r.spectator && r.score.saturating_add(1) >= goal;
        self.phase.round > 0 && goal > 1 && self.roster.values().any(close)
    }

    /// The moment being shown, in ticks.
    pub fn shown_tick(&self) -> f64 {
        self.render_tick
    }

    fn index_props(&mut self) {
        let defs = self.map.def.props.iter().cloned().enumerate();
        self.prop_defs = defs.map(|(i, p)| (i as PropId, p)).collect();
    }

    pub fn push_snapshot(&mut self, snapshot: Snapshot) {
        if self.snapshots.back().is_none_or(|s| s.tick < snapshot.tick) {
            self.arrivals.add(snapshot.tick);
            self.snapshots.push_back(snapshot);
        }
    }

    pub fn push_events(&mut self, batch: EventBatch) {
        let tick = batch.tick;
        for event in &batch.events {
            let mut add = |bullet, pos: QVec, last| {
                self.waypoints.push_back(Waypoint { bullet, tick, pos: pos.get(), last });
            };
            match *event {
                GameEvent::ShotFired { id, .. } => {
                    self.shots.push_back((id, tick));
                }
                GameEvent::BulletBounced { bullet, pos, .. }
                | GameEvent::BulletDeflected { bullet, pos, .. } => add(bullet, pos, false),
                GameEvent::BulletHit { bullet, pos, consumed, .. } => add(bullet, pos, consumed),
                GameEvent::BulletExpired { bullet, pos } => add(bullet, pos, true),
                // Glides up to the one point and carries on from the other.
                GameEvent::BulletTeleported { bullet, from, to } => {
                    add(bullet, from, false);
                    add(bullet, to, false);
                }
                _ => {}
            }
        }
        self.upcoming.push_back(batch);
    }

    /// Moves the shown moment forward and returns the events it passed, already applied to the
    /// roster, map and phase. Use them for effects and sounds.
    ///
    /// `now` is the moment to show if that is known exactly, as in rooms that run in this
    /// process. Otherwise it follows from when snapshots arrive.
    pub fn advance(&mut self, dt: f64, now: Option<f64>) -> Vec<GameEvent> {
        self.run_clock(dt, now);
        // Keep one snapshot at or before the shown moment, plus one more.
        while self.snapshots.get(2).is_some_and(|s| s.tick as f64 <= self.render_tick) {
            self.snapshots.pop_front();
        }
        if let Some(oldest) = self.snapshots.front().map(|s| s.tick) {
            while self.waypoints.front().is_some_and(|w| w.tick < oldest) {
                self.waypoints.pop_front();
            }
            while self.shots.front().is_some_and(|s| s.1 < oldest) {
                self.shots.pop_front();
            }
        }
        let mut passed = vec![];
        while self.upcoming.front().is_some_and(|b| b.tick as f64 <= self.render_tick) {
            for event in self.upcoming.pop_front().expect("just peeked").events {
                self.apply(&event);
                passed.push(event);
            }
        }
        // Transitions are events; snapshots only tell how the countdown is coming along.
        if let Some((now, _)) = self.around() {
            let phase = self.snapshots[now].phase;
            if (phase.phase, phase.round) == (self.phase.phase, self.phase.round) {
                self.phase = phase;
            }
        }
        passed
    }

    /// How far behind the newest snapshot things are shown, in ticks. Negative while it is
    /// overdue.
    pub fn behind(&self) -> f64 {
        self.snapshots.back().map_or(0.0, |s| s.tick as f64 - self.render_tick)
    }

    fn run_clock(&mut self, dt: f64, now: Option<f64>) {
        let step = dt * TICK_RATE as f64;
        let target = self.arrivals.run(step);
        let slow = self.slow > 0.0;
        self.slow -= dt;
        if let Some(now) = now {
            self.behind = if slow {
                self.behind + step * (1.0 - SLOW_RATE)
            } else {
                (self.behind - step * CATCH_UP).max(0.0)
            };
            self.render_tick = now - self.behind;
            return;
        }
        if slow {
            self.render_tick += step * SLOW_RATE;
            return;
        }
        self.render_tick += step;
        let Some(target) = target else { return };
        let error = target - self.render_tick;
        self.render_tick += if error.abs() > MAX_CLOCK_ERROR {
            error
        } else {
            (error * (1.0 - (-3.0 * dt).exp())).clamp(-0.5 * step, CATCH_UP * step)
        };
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
            GameEvent::SettingsChanged(s) => {
                self.room.points_to_win = s.points_to_win;
                self.room.bot_fill = s.bot_fill;
                self.room.max_players = s.max_players;
            }
            GameEvent::RoundSetup(s) => self.setup = (**s).clone(),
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
                self.slow = SLOW_SECONDS;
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

    /// Indices of the snapshots before and after the shown moment.
    fn around(&self) -> Option<(usize, Option<usize>)> {
        let after = self.snapshots.iter().position(|s| s.tick as f64 > self.render_tick);
        let now = match after {
            Some(i) => i.saturating_sub(1),
            None => self.snapshots.len().checked_sub(1)?,
        };
        let next = (now + 1 < self.snapshots.len()).then_some(now + 1);
        // Do not glide into the next map.
        let changed = |b: &EventBatch| {
            b.tick <= self.snapshots[now + 1].tick
                && b.events.iter().any(|e| matches!(e, GameEvent::MapChanged(_)))
        };
        Some((now, next.filter(|_| !self.upcoming.iter().any(changed))))
    }

    /// The arena at the shown moment.
    pub fn frame(&self) -> Frame {
        let Some((now, next)) = self.around() else { return Frame::default() };
        let a = &self.snapshots[now];
        let since = (self.render_tick - a.tick as f64).max(0.0);
        // Interpolate if possible, else extrapolate briefly.
        let b = next.map(|i| &self.snapshots[i]);
        let t = b.map_or(0.0, |b| (since / (b.tick - a.tick) as f64).min(1.0) as f32);
        let ahead = if b.is_some() { 0.0 } else { since.min(MAX_EXTRAPOLATION_TICKS) as f32 * DT };

        let players = a.players.iter().map(|&s| {
            let n = b.and_then(|b| b.players.iter().find(|n| n.id == s.id));
            let n = n.filter(|n| n.alive() == s.alive() && !jumped(s.pos, n.pos, s.vel, n.vel));
            let (vel, pos) = (s.vel.get(), s.pos.get());
            let ahead = if s.alive() { ahead } else { 0.0 };
            match n {
                Some(n) => PlayerView {
                    state: s,
                    pos: pos.lerp(n.pos.get(), t),
                    vel: vel.lerp(n.vel.get(), t),
                    rot: lerp_angle(s.rot.get(), n.rot.get(), t),
                    aim: lerp_angle(s.aim.get(), n.aim.get(), t),
                },
                None => PlayerView {
                    state: s,
                    pos: pos + vel * ahead,
                    vel,
                    rot: s.rot.get(),
                    aim: s.aim.get(),
                },
            }
        });

        let before = now.checked_sub(1).map(|i| &self.snapshots[i]);
        let props = a.props.iter().map(|&s| {
            let find = |other: Option<&Snapshot>| {
                let p = *other?.props.iter().find(|n| n.id == s.id)?;
                (s.pos.get().distance(p.pos.get()) < 3.0).then_some(p)
            };
            let (pos, rot) = (s.pos.get(), s.rot.get());
            if let Some(n) = find(b) {
                let (pos, rot) = (pos.lerp(n.pos.get(), t), lerp_angle(rot, n.rot.get(), t));
                PropView { state: s, pos, rot }
            } else if let (Some(p), Some(before)) = (find(before), before) {
                // No velocities on the wire: continue the last known movement.
                let k = -ahead / ((a.tick - before.tick) as f32 * DT);
                let (pos, rot) = (pos.lerp(p.pos.get(), k), lerp_angle(rot, p.rot.get(), k));
                PropView { state: s, pos, rot }
            } else {
                PropView { state: s, pos, rot }
            }
        });

        Frame {
            tick: self.render_tick,
            present: self.render_tick,
            own_tick: self.render_tick,
            closing: a.closing.get() + b.map_or(0.0, |b| b.closing.get() - a.closing.get()) * t,
            players: players.collect(),
            bullets: self.bullets(a, b),
            props: props.collect(),
            gadgets: a.gadgets.clone(),
            objective: a.objective.clone(),
            crumbles: a.crumbles.clone(),
            plates: a.plates.clone(),
            bricks: a.bricks.clone(),
        }
    }

    /// One bullet at any time that is not long past. Beyond what is known, it flies straight on.
    pub fn track(&self, id: BulletId, at: f64) -> Track {
        let mut state = None;
        let mut before: Option<(f64, Vec2)> = None;
        let mut after: Option<(f64, Vec2)> = None;
        let mut add = |tick: Tick, pos: Vec2| {
            let point = (tick as f64, pos);
            if point.0 <= at {
                if before.is_none_or(|b| b.0 <= point.0) {
                    before = Some(point);
                }
            } else if after.is_none_or(|a| a.0 > point.0) {
                after = Some(point);
            }
        };
        for w in self.waypoints.iter().filter(|w| w.bullet == id) {
            if w.last && w.tick as f64 <= at {
                return Track::Ended;
            }
            add(w.tick, w.pos);
        }
        for s in &self.snapshots {
            if let Some(b) = s.bullets.iter().find(|b| b.id == id) {
                if state.is_none() || s.tick as f64 <= at {
                    state = Some(*b);
                }
                add(s.tick, b.pos.get());
            }
        }
        let Some(state) = state else { return Track::Unknown };
        let vel = state.vel.get();
        let pos = match (before, after) {
            (Some(a), Some(b)) => a.1.lerp(b.1, ((at - a.0) / (b.0 - a.0)) as f32),
            (Some(a), None) | (None, Some(a)) => a.1 + vel * ((at - a.0) as f32 * DT),
            (None, None) => return Track::Unknown,
        };
        Track::Flying(BulletView { state, pos, vel })
    }

    /// Bullets are fast and rarely live long, so they follow the points where events say they
    /// were, not just those in snapshots.
    fn bullets(&self, a: &Snapshot, b: Option<&Snapshot>) -> Vec<BulletView> {
        let now = self.render_tick;
        let mut out = vec![];
        for s in &a.bullets {
            let next = b.and_then(|b| b.bullets.iter().find(|n| n.id == s.id).map(|n| (b.tick, n)));
            let (mut from, mut vel) = ((a.tick as f64, s.pos.get()), s.vel.get());
            let points = self.waypoints.iter().filter(|w| w.bullet == s.id && w.tick > a.tick);
            let mut target = next.map(|(tick, n)| (tick as f64, n.pos.get()));
            let mut gone = false;
            for w in points {
                if next.is_some_and(|(tick, _)| w.tick > tick) {
                    break;
                }
                if w.tick as f64 > now {
                    target = Some((w.tick as f64, w.pos));
                    break;
                }
                gone |= w.last;
                from = (w.tick as f64, w.pos);
                vel = next.map_or(vel, |(_, n)| n.vel.get());
            }
            if gone {
                continue;
            }
            let pos = match target {
                Some((tick, to)) => {
                    let t = ((now - from.0) / (tick - from.0).max(0.01)).clamp(0.0, 1.0);
                    from.1.lerp(to, t as f32)
                }
                None => {
                    from.1 + vel * ((now - from.0).clamp(0.0, MAX_EXTRAPOLATION_TICKS) as f32 * DT)
                }
            };
            out.push(BulletView { state: *s, pos, vel });
        }
        // Fired since the last snapshot.
        let Some(b) = b else { return out };
        for s in b.bullets.iter().filter(|s| a.bullets.iter().all(|o| o.id != s.id)) {
            let shot = self.shots.iter().rev().find(|x| x.0 == s.owner && x.1 <= b.tick);
            if shot.is_some_and(|x| x.1 as f64 <= now) {
                let vel = s.vel.get();
                let pos = s.pos.get() + vel * ((now - b.tick as f64) as f32 * DT);
                out.push(BulletView { state: *s, pos, vel });
            }
        }
        out
    }
}

/// Whether the distance between two snapshots is too large to have been travelled.
fn jumped(a: QVec, b: QVec, va: QVel, vb: QVel) -> bool {
    let reach = va.get().length().max(vb.get().length()) * 0.15;
    a.get().distance(b.get()) > 2.0 + reach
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
            v.advance(1.0 / 60.0, None);
        }
        let frame = v.frame();
        // Two ticks between snapshots, and some slack.
        assert!((frame.tick - (120.0 - 2.0 - SPARE_TICKS)).abs() < 1.5, "{}", frame.tick);
        assert!((frame.props[0].pos.x - frame.tick as f32 / 6.0).abs() < 0.02);
    }

    #[test]
    fn a_long_frame_is_forgotten() {
        let mut v = view();
        for tick in 1..=240 {
            if tick % 2 == 0 {
                v.push_snapshot(snapshot(tick, 0.0));
            }
            // Half a second, but the engine admits only to a part of it.
            if !(120..150).contains(&tick) {
                v.advance(1.0 / 60.0, None);
            }
        }
        assert!(v.behind() < 4.0, "{}", v.behind());
    }

    #[test]
    fn events_wait_for_their_tick() {
        let mut v = view();
        let left = GameEvent::PlayerLeft { id: v.locals[0] };
        v.push_events(EventBatch { tick: 60, events: vec![left.clone()] });
        v.push_snapshot(snapshot(58, 0.0));
        assert!(v.advance(0.0, None).is_empty());
        assert_eq!(v.roster.len(), 1);
        v.push_snapshot(snapshot(200, 0.0));
        assert_eq!(v.advance(0.0, None), vec![left]);
        assert!(v.roster.is_empty());
    }

    /// Two snapshots around tick 62, shown at 61.
    fn between(a: Snapshot, b: Snapshot, events: Vec<GameEvent>, event_tick: Tick) -> View {
        let mut v = view();
        v.push_snapshot(Snapshot { tick: 60, ..a });
        v.push_events(EventBatch { tick: event_tick, events });
        v.push_snapshot(Snapshot { tick: 62, ..b });
        v.render_tick = 61.0;
        v
    }
    fn bullet(id: BulletId, x: f32) -> BulletState {
        BulletState {
            id,
            pos: vec2(x, 0.0).into(),
            vel: vec2(30.0, 0.0).into(),
            ..Default::default()
        }
    }
    fn with_bullets(bullets: Vec<BulletState>) -> Snapshot {
        Snapshot { bullets, ..Default::default() }
    }
    fn bullet_hit(id: BulletId, x: f32) -> GameEvent {
        GameEvent::BulletHit {
            bullet: id,
            pos: vec2(x, 0.0).into(),
            normal: 0.0.into(),
            target: HitTarget::World,
            consumed: true,
        }
    }

    #[test]
    fn respawns_are_not_glided_to() {
        let player = |x: f32| {
            let flags = PlayerFlags::ALIVE;
            let p = PlayerState { flags, pos: vec2(x, 0.0).into(), ..Default::default() };
            Snapshot { players: vec![p], ..Default::default() }
        };
        let v = between(player(0.0), player(1.0), vec![], 61);
        assert!((v.frame().players[0].pos.x - 0.5).abs() < 0.01);
        let v = between(player(0.0), player(10.0), vec![], 61);
        assert_eq!(v.frame().players[0].pos.x, 0.0);
    }

    #[test]
    fn carries_on_without_snapshots_then_stops() {
        let mut v = view();
        for tick in [58, 60] {
            let player = PlayerState {
                flags: PlayerFlags::ALIVE,
                pos: vec2(tick as f32 / 6.0, 0.0).into(),
                vel: vec2(10.0, 0.0).into(),
                ..Default::default()
            };
            let s = snapshot(tick, tick as f32 / 6.0);
            v.push_snapshot(Snapshot { players: vec![player], ..s });
        }
        for (shown, expect) in [(63.0, 63.0), (200.0, 60.0 + MAX_EXTRAPOLATION_TICKS as f32)] {
            v.render_tick = shown;
            let f = v.frame();
            assert!((f.players[0].pos.x - expect / 6.0).abs() < 0.03, "{}", f.players[0].pos.x);
            assert!((f.props[0].pos.x - expect / 6.0).abs() < 0.03, "{}", f.props[0].pos.x);
        }
    }

    #[test]
    fn bullets_end_where_they_hit() {
        let hit = vec![bullet_hit(7, 0.25)];
        let mut v = between(with_bullets(vec![bullet(7, 0.0)]), with_bullets(vec![]), hit, 61);
        v.render_tick = 60.5;
        assert!((v.frame().bullets[0].pos.x - 0.125).abs() < 0.01);
        v.render_tick = 61.0;
        assert!(v.frame().bullets.is_empty());
    }

    #[test]
    fn bullets_go_through_their_bounces() {
        let bounce =
            GameEvent::BulletBounced { bullet: 7, pos: vec2(1.0, 0.0).into(), normal: 0.0.into() };
        let (a, b) = (with_bullets(vec![bullet(7, 0.0)]), with_bullets(vec![bullet(7, 0.0)]));
        let v = between(a, b, vec![bounce], 61);
        assert!((v.frame().bullets[0].pos.x - 1.0).abs() < 0.01);
    }

    #[test]
    fn new_bullets_appear_with_their_shot() {
        let shot = GameEvent::ShotFired {
            id: 0,
            pos: Default::default(),
            dir: 0.0.into(),
            kind: BulletFlags::empty(),
            pellets: 1,
        };
        let mut v =
            between(with_bullets(vec![]), with_bullets(vec![bullet(7, 1.0)]), vec![shot], 61);
        assert!((v.frame().bullets[0].pos.x - 0.5).abs() < 0.02);
        v.render_tick = 60.5;
        assert!(v.frame().bullets.is_empty());
    }

    #[test]
    fn slow_motion_catches_up() {
        let mut v = view();
        let mut tick = 0;
        let mut run = |v: &mut View, frames: u32| {
            for _ in 0..frames {
                tick += 1;
                if tick % 2 == 0 {
                    v.push_snapshot(snapshot(tick, 0.0));
                }
                v.advance(1.0 / 60.0, None);
            }
            tick as f64 - v.render_tick
        };
        let normal = run(&mut v, 120);
        v.apply(&GameEvent::RoundEnded {
            winner: None,
            scores: vec![],
            team: None,
            team_scores: vec![],
        });
        let lag = run(&mut v, 30);
        assert!(lag > normal + 15.0, "{lag}");
        assert!((run(&mut v, 200) - normal).abs() < 1.5);
    }

    #[test]
    fn maps_are_not_blended() {
        let mut map = view().map;
        map.started = 61;
        let event = GameEvent::MapChanged(Box::new(map));
        let mut v = between(snapshot(60, 0.0), snapshot(62, 2.0), vec![event], 61);
        v.render_tick = 60.9;
        assert_eq!(v.frame().props[0].pos.x, 0.0);
        v.advance(0.01, None);
        assert_eq!(v.frame().props[0].pos.x, 2.0);
    }
}
