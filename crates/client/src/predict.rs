//! A local player's blob, now rather than in the past. Free of Godot types.
//!
//! With several people on the couch, there is one of these for each: they have different
//! connections, and so might live in slightly different presents. All of them add to one picture.
//!
//! **Time.** Other players, props and bullets are shown some 60 ms behind the newest snapshot
//! (see [`crate::view`]), which itself is half a round trip old. The local blob is shown at the
//! *present*: the server tick on which the input just sent will be used. The server uses one
//! input per tick, so the distance of ticks to input numbers (`tick - ack_seq`) stays the same
//! until an input is late, or the server catches up after that.
//!
//! **Simulation.** [`Predictor`] runs the server's own movement code ([`Sim::for_prediction`]) on
//! the whole map with all props, and advances it by a tick for each input sent. Each snapshot
//! puts everything back to the server's state and repeats the inputs it had not seen. What the
//! blob does by itself is thereby exact: running, jumping, recoil, dashes, pads, moving platforms.
//! Other players are assumed to keep going, which is good enough to bump into them. Knocks by
//! others cannot be known, and arrive as corrections.
//!
//! **State.** Of the blob, everything that matters for movement is in the snapshot
//! ([`Snapshot::own`]); prop velocities are not, but the client's own are kept as long as the
//! positions agree.
//!
//! **Smoothing.** The picture never follows a correction at once. The difference becomes an
//! offset that fades within about 120 ms, unless it is so large that it must be a teleport.
//!
//! **Two times in one picture.** What the blob touches has to be where the blob thinks it is, so
//! props right next to it are shown as predicted, too, blending into the past with distance.
//! Moving platforms and hazards are known in advance and always shown at the present; whoever
//! rides one in the past is carried along ([`Sim::carried`]).
//!
//! **Falling back.** If corrections stay large for a while, the blob goes back to being shown
//! like everybody else, until they have calmed down: late is better than shaky.

use crate::shots::Shots;
use crate::view::{Frame, PropView, View};
use std::collections::{BTreeMap, VecDeque};
use std::mem::{Discriminant, discriminant};
use tumblefire_core::cards::CardId;
use tumblefire_core::math::lerp_angle;
use tumblefire_core::protocol::*;
use tumblefire_core::sim::{Moment, Sim};
use tumblefire_core::stats::Stats;
use tumblefire_core::{DT, TICK_RATE, Vec2};

/// Furthest the present may be ahead of the newest snapshot, in ticks. Beyond that the blob
/// lags behind the input, and stops when nothing arrives any more.
const MAX_AHEAD: u32 = 45;
/// Corrections fade by this factor per second: e^-25, so two thirds are gone after 45 ms.
const FADE: f32 = 25.0;
/// Corrections beyond this are not smoothed, m.
const TELEPORT: f32 = 6.0;
/// Mean correction per snapshot at which prediction is given up and resumed, m, and the time
/// over which the mean is taken, in snapshots.
const STRAIN_LIMIT: f32 = 0.2;
const STRAIN_OK: f32 = 0.05;
const STRAIN_WINDOW: f32 = 25.0;
/// Props whose surface is this close to that of the blob are shown as predicted, and those
/// further than the second number away are not, m.
const BUBBLE: (f32, f32) = (0.3, 1.5);
/// Whoever moves further than this in a tick has gone through a portal, m.
const LEAP: f32 = 1.5;
/// Predicted events are matched with the server's if they are at most this many ticks apart.
const MATCH_TICKS: u32 = 12;

type Expected = VecDeque<(Tick, Discriminant<GameEvent>)>;

/// Finds the prediction that belongs to something the server reports, and forgets it.
fn take_match(from: &mut Expected, event: &GameEvent, tick: Tick) -> Option<Tick> {
    let kind = discriminant(event);
    let same = |e: &(Tick, _)| e.1 == kind && e.0.abs_diff(tick) <= MATCH_TICKS;
    let i = from.iter().position(same)?;
    from.remove(i).map(|e| e.0)
}
fn forget_old(from: &mut Expected, tick: Tick) {
    while from.front().is_some_and(|e| e.0.saturating_add(MATCH_TICKS) < tick) {
        from.pop_front();
    }
}

/// Position and rotation.
type Place = (Vec2, f32);

pub struct Predictor {
    me: PlayerId,
    sim: Sim,
    /// As of the newest message, not the shown moment.
    cards: BTreeMap<PlayerId, Vec<CardId>>,
    /// Some cards move people differently if they are allies.
    teams: BTreeMap<PlayerId, u8>,
    mutators: Mutators,
    newest: Option<Snapshot>,

    /// The sim follows the blob; not while it is dead.
    active: bool,
    /// Inputs the server may not have used yet, oldest first.
    sent: VecDeque<InputFrame>,
    last_sent: InputFrame,
    /// The newest one the server is known to have used.
    used: InputFrame,
    /// Tick minus number of the input used on it, if known.
    rhythm: Option<i64>,
    /// Input is ignored up to this tick.
    frozen_until: Tick,
    /// What was predicted since the newest snapshot. The last one is the present.
    past: VecDeque<Moment>,

    /// Seconds since the last input.
    since: f64,
    /// Shown minus predicted.
    offset: Place,
    prop_offsets: BTreeMap<PropId, Place>,
    /// Where the blob was last shown, and whether that was a prediction.
    shown: Option<Place>,
    predicted: bool,
    /// Corrections are small enough.
    trusted: bool,
    enabled: bool,
    strain: f32,

    /// Predicted and not picked up yet.
    events: Vec<GameEvent>,
    /// The last tick that events were taken from.
    reported: Tick,
    /// Predicted earlier: until the server confirms them, and until they are left out of what
    /// is shown. These are two things, since the picture comes from the connection of only one
    /// of the local players.
    expected: Expected,
    already_shown: Expected,
    pub shots: Shots,
    /// Platforms giving way in the present, if that is where the blob is shown.
    crumbles: Option<Vec<CrumbleState>>,
    plates: Vec<PlateState>,
    pub stats: Diagnostics,
}

/// For the curious.
#[derive(Clone, Copy, Debug, Default)]
pub struct Diagnostics {
    /// Latest correction, and the largest one recently, m.
    pub correction: f32,
    pub worst: f32,
    /// Ticks simulated for the latest snapshot, and how long that took, in microseconds.
    pub replayed: u32,
    pub micros: f32,
    /// Ticks simulated so far, for whatever reason.
    pub steps: u32,
}

fn fade(place: &mut Place, k: f32) {
    *place = (place.0 * k, place.1 * k);
}
/// Shortest signed way between two angles.
fn turn(from: f32, to: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (to - from + PI).rem_euclid(TAU) - PI
}
fn apart(a: Place, b: Place) -> Place {
    (a.0 - b.0, turn(b.1, a.1))
}
fn between(a: Place, b: Place, t: f32) -> Place {
    if a.0.distance(b.0) > LEAP {
        return b;
    }
    (a.0.lerp(b.0, t), lerp_angle(a.1, b.1, t))
}

impl Predictor {
    pub fn new(w: &Welcome) -> Self {
        let mut p = Self {
            me: w.you,
            sim: Sim::for_prediction(w.map.clone()),
            cards: w.roster.iter().map(|r| (r.id, r.cards.clone())).collect(),
            teams: w.roster.iter().filter_map(|r| Some((r.id, r.team?))).collect(),
            mutators: w.setup.mutators,
            newest: None,
            active: false,
            sent: VecDeque::new(),
            last_sent: InputFrame::default(),
            used: InputFrame::default(),
            rhythm: None,
            frozen_until: 0,
            past: VecDeque::new(),
            since: 0.0,
            offset: Default::default(),
            prop_offsets: BTreeMap::new(),
            shown: None,
            predicted: false,
            trusted: true,
            enabled: true,
            strain: 0.0,
            events: vec![],
            reported: 0,
            expected: VecDeque::new(),
            already_shown: VecDeque::new(),
            shots: Shots::default(),
            crumbles: None,
            plates: vec![],
            stats: Diagnostics::default(),
        };
        p.fill();
        for (id, def) in &w.extra_props {
            p.sim.add_prop(*id, def.clone());
        }
        p
    }

    /// Puts everybody into a new sim.
    fn fill(&mut self) {
        for (&id, cards) in &self.cards {
            self.sim.add_blob(id, Stats::for_player(cards, self.mutators));
        }
        self.sync_teams();
    }

    /// The rest of the truce is about damage, which is not predicted.
    fn sync_teams(&mut self) {
        self.sim.truce.teams.clone_from(&self.teams);
    }

    fn deal(&mut self, id: PlayerId, change: impl FnOnce(&mut Vec<CardId>)) {
        let cards = self.cards.entry(id).or_default();
        change(cards);
        let stats = Stats::for_player(cards, self.mutators);
        if self.sim.blobs().contains_key(&id) {
            self.sim.set_stats(id, stats);
        } else {
            self.sim.add_blob(id, stats);
        }
    }

    // ---------------------------------------------------------------- time

    /// The tick on which the newest input will be used.
    fn target(&self) -> Option<Tick> {
        let tick = self.last_sent.seq as i64 + self.rhythm?;
        let newest = self.newest.as_ref()?.tick;
        Some((tick.max(0) as Tick).clamp(newest, newest.saturating_add(MAX_AHEAD)))
    }

    fn fraction(&self) -> f32 {
        (self.since * TICK_RATE as f64) as f32
    }

    /// The moment the player lives in, in ticks. Known even while they are dead.
    pub fn present(&self) -> Option<f64> {
        Some(self.target()? as f64 - 1.0 + self.fraction() as f64)
    }

    /// How far the present is ahead of the newest snapshot, in ticks.
    pub fn ahead(&self) -> Option<f64> {
        Some(self.present()? - self.newest.as_ref()?.tick as f64)
    }

    // ---------------------------------------------------------------- simulation

    /// Call for each input sent, i.e. once per tick.
    pub fn input(&mut self, input: InputFrame) {
        self.since = (self.since - DT as f64).max(0.0);
        self.last_sent = input;
        self.sent.push_back(input);
        if self.sent.len() > 4 * MAX_AHEAD as usize {
            self.sent.pop_front();
        }
        self.catch_up();
    }

    /// Simulates up to the present.
    fn catch_up(&mut self) {
        let Some(target) = self.target().filter(|_| self.active) else { return };
        while self.sim.tick() < target {
            self.step();
        }
    }

    fn step(&mut self) {
        let tick = self.sim.tick() + 1;
        let seq = tick as i64 - self.rhythm.unwrap_or(0);
        if let Some(input) = self.sent.iter().find(|s| s.seq as i64 == seq) {
            self.sim.set_input(self.me, *input);
        }
        self.sim.set_frozen(self.me, tick <= self.frozen_until);
        self.sim.step();
        self.stats.steps += 1;
        let events = self.sim.drain_events();
        let live = tick > self.reported;
        self.reported = self.reported.max(tick);
        if live && self.trusted {
            let me = self.me;
            for event in events.into_iter().filter(|e| predictable(e, me)) {
                self.expected.push_back((tick, discriminant(&event)));
                self.already_shown.push_back((tick, discriminant(&event)));
                self.shots.fire(&self.sim, tick, &event, self.offset.0);
                self.events.push(event);
            }
        }
        self.past.extend(self.sim.moment(self.me));
    }

    /// Goes back to the snapshot and forward again to the present.
    pub fn snapshot(&mut self, snapshot: &Snapshot) {
        let started = self.sim.map().started;
        let stale = self.newest.as_ref().is_some_and(|n| n.tick >= snapshot.tick);
        if stale || snapshot.tick < started {
            return;
        }
        let clock = std::time::Instant::now();
        let before = self.newest.replace(snapshot.clone());

        self.shots.snapshot(snapshot, self.me);
        while self.sent.front().is_some_and(|s| s.seq <= snapshot.ack_seq) {
            self.used = self.sent.pop_front().expect("just seen");
        }
        if snapshot.ack_seq > 0 {
            self.rhythm = Some(snapshot.tick as i64 - snapshot.ack_seq as i64);
        }
        let own = snapshot.players.iter().find(|p| p.id == self.me);
        let frozen = own.is_some_and(|p| p.flags.contains(PlayerFlags::FROZEN));
        self.frozen_until = match (frozen, snapshot.phase.ticks_left) {
            (false, _) => 0,
            // The countdown says when it will be over.
            (true, Some(left)) if snapshot.phase.phase == Phase::Countdown => {
                snapshot.tick.saturating_add(left as Tick)
            }
            (true, _) => Tick::MAX,
        };

        let was = self.active.then(|| (self.place(), self.prop_places()));
        let past = self.past.iter().find(|m| m.tick == snapshot.tick);
        self.active = self.sim.rewind(snapshot, self.me, self.used, past, before.as_ref());
        // One more is needed for what is between two ticks.
        self.past.retain(|m| self.active && m.tick.checked_add(1) == Some(snapshot.tick));
        if !self.active {
            self.prop_offsets.clear();
            return;
        }
        self.past.extend(self.sim.moment(self.me));
        self.catch_up();
        self.stats.replayed = self.sim.tick() - snapshot.tick;
        if let Some((Some(place), props)) = was {
            self.correct(place, props);
        } else {
            self.offset = Default::default();
            self.prop_offsets.clear();
            self.strain = 0.0;
        }
        self.stats.micros = clock.elapsed().as_secs_f32() * 1e6;
    }

    /// Keeps the picture as it was before a correction.
    fn correct(&mut self, was: Place, props: BTreeMap<PropId, Place>) {
        let Some(now) = self.place() else { return };
        let error = apart(was, now);
        let size = error.0.length();
        self.stats.correction = size;
        self.stats.worst = self.stats.worst.max(size);
        self.strain += (size.min(1.0) - self.strain) / STRAIN_WINDOW;
        if self.trusted {
            shift(&mut self.offset, error);
        }
        for (id, now) in self.prop_places() {
            if let Some(&was) = props.get(&id) {
                let offset = self.prop_offsets.entry(id).or_default();
                shift(offset, apart(was, now));
            }
        }
        self.prop_offsets.retain(|_, o| o.0.length() > 0.001 || o.1.abs() > 0.001);
    }

    /// What was last simulated, and the tick before.
    fn latest(&self) -> Option<(&Moment, &Moment)> {
        let last = self.past.back()?;
        Some((self.past.iter().rev().nth(1).unwrap_or(last), last))
    }

    /// Where the blob is right now, without the offset.
    fn place(&self) -> Option<Place> {
        let (a, b) = self.latest()?;
        Some(between((a.pos(), a.rot()), (b.pos(), b.rot()), self.fraction()))
    }

    /// The same for props.
    fn prop_places(&self) -> BTreeMap<PropId, Place> {
        let Some((a, b)) = self.latest() else { return BTreeMap::new() };
        let t = self.fraction();
        let before: BTreeMap<PropId, Place> = a.props().map(|p| (p.0, (p.1, p.2))).collect();
        b.props()
            .map(|(id, pos, rot)| {
                let from = before.get(&id).copied().unwrap_or((pos, rot));
                (id, between(from, (pos, rot), t))
            })
            .collect()
    }

    // ---------------------------------------------------------------- events

    /// Takes note of what the server reports on this player's connection.
    pub fn observe(&mut self, batch: &EventBatch) {
        for event in &batch.events {
            match event {
                GameEvent::PlayerJoined(r) | GameEvent::RosterUpdated(r) => {
                    if self.cards.get(&r.id) != Some(&r.cards) {
                        self.deal(r.id, |cards| cards.clone_from(&r.cards));
                    }
                    match r.team {
                        Some(team) => self.teams.insert(r.id, team),
                        None => self.teams.remove(&r.id),
                    };
                    self.sync_teams();
                }
                GameEvent::PlayerLeft { id } => {
                    self.cards.remove(id);
                    self.teams.remove(id);
                    self.sync_teams();
                    self.sim.remove_blob(*id);
                }
                GameEvent::CardPicked { id, card, .. } => self.deal(*id, |c| c.push(*card)),
                GameEvent::MatchReset => {
                    let ids: Vec<PlayerId> = self.cards.keys().copied().collect();
                    ids.into_iter().for_each(|id| self.deal(id, Vec::clear));
                }
                // Comes right after a new map.
                GameEvent::RoundSetup(setup) if setup.mutators != self.mutators => {
                    self.mutators = setup.mutators;
                    let ids: Vec<PlayerId> = self.cards.keys().copied().collect();
                    ids.into_iter().for_each(|id| self.deal(id, |_| {}));
                }
                GameEvent::MapChanged(map) => {
                    self.sim = Sim::for_prediction((**map).clone());
                    self.fill();
                    self.active = false;
                    self.past.clear();
                    self.prop_offsets.clear();
                    self.shots.clear();
                }
                GameEvent::PropSpawned { id, def } => self.sim.add_prop(*id, def.clone()),
                _ => {}
            }
        }
        forget_old(&mut self.expected, batch.tick);
        for event in batch.events.iter().filter(|e| predictable(e, self.me)) {
            if let Some(predicted) = take_match(&mut self.expected, event, batch.tick)
                && let GameEvent::ShotFired { .. } = event
            {
                self.shots.confirm(predicted, batch.tick);
            }
        }
    }

    /// Removes what has already been shown from something that is about to be.
    pub fn strip(&mut self, batch: &mut EventBatch) {
        forget_old(&mut self.already_shown, batch.tick);
        let (me, tick) = (self.me, batch.tick);
        batch.events.retain(|event| {
            !predictable(event, me) || take_match(&mut self.already_shown, event, tick).is_none()
        });
    }

    /// What the blob has just done, for immediate effects.
    pub fn take_events(&mut self) -> Vec<GameEvent> {
        std::mem::take(&mut self.events)
    }

    // ---------------------------------------------------------------- picture

    /// Turned off, everything is shown as the server reports it.
    pub fn enable(&mut self, on: bool) {
        self.enabled = on;
    }
    /// Whether the blob is currently shown as predicted, if it is alive.
    pub fn trusted(&self) -> bool {
        self.trusted
    }

    /// Call once per frame, after the last input and message.
    pub fn advance(&mut self, dt: f64) {
        // The clamp also gets this into step with the inputs.
        self.since = (self.since + dt).min(DT as f64);
        let k = (-FADE * dt as f32).exp();
        fade(&mut self.offset, k);
        self.prop_offsets.values_mut().for_each(|o| fade(o, k));
        self.stats.worst *= (-0.5 * dt as f32).exp();
    }

    /// When this player's picture is, given that the rest of it is `frame`.
    fn own_present(&self, frame: &Frame) -> f64 {
        self.present().filter(|_| self.enabled).map_or(frame.tick, |p| p.max(frame.tick))
    }

    /// Whether the frame is of the map this is about.
    fn same_map(&self, map: &MapInstance) -> bool {
        map.started == self.sim.map().started
    }

    /// Puts what is known in advance into the present, and carries along whoever rides it. For
    /// one of the local players only: the picture has just one present.
    pub fn set_present(&self, frame: &mut Frame, view: &View) {
        let map = &view.map;
        if !self.same_map(map) {
            return;
        }
        frame.present = self.own_present(frame);
        let (from, to) = (map.time_at(frame.tick), map.time_at(frame.present));
        for p in frame.players.iter_mut().filter(|p| !view.is_local(p.state.id)) {
            p.pos = self.sim.carried(p.pos, p.state.radius.get(), from, to);
        }
        for p in &mut frame.props {
            p.pos = self.sim.carried(p.pos, 0.6, from, to);
        }
    }

    pub fn crumbles(&self) -> Option<&[CrumbleState]> {
        self.crumbles.as_deref()
    }
    /// Buttons, at the same time.
    pub fn plates(&self) -> Option<&[PlateState]> {
        self.crumbles.as_ref().map(|_| &self.plates[..])
    }

    /// Replaces what the view has about the local blob, and whatever it touches.
    pub fn apply(&mut self, frame: &mut Frame, view: &View, dt: f64) {
        self.place_all(frame, &view.map);
        self.shots.show(view, frame, self.me, self.own_present(frame), dt);
    }

    fn place_all(&mut self, frame: &mut Frame, map: &MapInstance) {
        let shown = self.shown.take();
        self.crumbles = None;
        if !self.same_map(map) {
            return;
        }
        let present = self.own_present(frame);
        let Some(p) = frame.players.iter_mut().find(|p| p.state.id == self.me) else { return };
        if !p.state.alive() {
            return;
        }

        // Already known to be dead, but shown alive for a moment longer: wait for the end here
        // rather than slide back to where the past has the blob.
        let me = self.me;
        let dead = |s: &Snapshot| s.players.iter().any(|p| p.id == me && !p.alive());
        if self.predicted
            && self.newest.as_ref().is_some_and(dead)
            && let Some(place) = shown
        {
            (p.pos, p.rot) = place;
            self.shown = shown;
            return;
        }

        let trust = match self.trusted {
            _ if !self.enabled => false,
            true => self.strain < STRAIN_LIMIT,
            false => self.strain < STRAIN_OK,
        };
        let place = self.place().filter(|_| self.active && trust);
        let base = place.unwrap_or((p.pos, p.rot));
        self.trusted = trust;
        if place.is_some() != std::mem::replace(&mut self.predicted, place.is_some()) {
            // The other kind of picture takes over from where the blob is now.
            self.offset = Default::default();
            shift(&mut self.offset, apart(shown.unwrap_or(base), base));
        }
        (p.pos, p.rot) = (base.0 + self.offset.0, base.1 + self.offset.1);
        self.shown = Some((p.pos, p.rot));
        if place.is_none() {
            return;
        }
        frame.own_tick = present;
        if present != frame.present {
            // Somebody else's present is on display. What carries this blob is there, not here.
            let (from, to) = (map.time_at(present), map.time_at(frame.present));
            p.pos = self.sim.carried(p.pos, p.state.radius.get(), from, to);
        }

        self.crumbles = Some(self.sim.crumble_states());
        self.plates = self.sim.plate_states();
        let (a, b) = self.latest().expect("there is a place");
        p.vel = a.vel().lerp(b.vel(), self.fraction());
        if let Some(s) = self.sim.player_states().into_iter().find(|s| s.id == self.me) {
            let own = PlayerFlags::GROUNDED | PlayerFlags::ON_WALL | PlayerFlags::FROZEN;
            p.state.flags = (p.state.flags - own) | (s.flags & own);
            (p.state.ammo, p.state.reload) = (s.ammo, s.reload);
            p.state.pulse_cooldown = s.pulse_cooldown;
            p.aim = s.aim.get();
        }
        let (me, radius) = (p.pos, p.state.radius.get());
        let predicted = self.prop_places();
        for p in &mut frame.props {
            self.show_prop(p, &predicted, me, radius);
        }
    }

    fn show_prop(
        &self,
        p: &mut PropView,
        predicted: &BTreeMap<PropId, Place>,
        me: Vec2,
        radius: f32,
    ) {
        let id = p.state.id;
        let (Some(&(pos, rot)), Some(gap)) = (predicted.get(&id), self.sim.prop_gap(id, me)) else {
            return;
        };
        let weight = 1.0 - ((gap - radius - BUBBLE.0) / (BUBBLE.1 - BUBBLE.0)).clamp(0.0, 1.0);
        if weight > 0.0 {
            let offset = self.prop_offsets.get(&id).copied().unwrap_or_default();
            let place = (pos + offset.0, rot + offset.1);
            (p.pos, p.rot) = between((p.pos, p.rot), place, weight);
        }
    }
}

/// Adds a correction to an offset. Large ones are not worth hiding.
fn shift(offset: &mut Place, by: Place) {
    offset.0 += by.0;
    offset.1 = turn(0.0, offset.1 + by.1);
    if offset.0.length() > TELEPORT {
        *offset = Default::default();
    }
}

/// Things that follow from one's own input.
fn predictable(event: &GameEvent, me: PlayerId) -> bool {
    match *event {
        GameEvent::Jumped { id, .. }
        | GameEvent::Landed { id, .. }
        | GameEvent::PulseUsed { id, .. }
        | GameEvent::ReloadStarted { id, .. }
        | GameEvent::ReloadFinished { id }
        | GameEvent::ShotFired { id, .. }
        | GameEvent::DryFire { id }
        | GameEvent::BouncePadUsed { id: Some(id), .. }
        | GameEvent::CannonFired { id: Some(id), .. }
        | GameEvent::Teleported { id: Some(id), .. } => id == me,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tumblefire_core::room::{Room, RoomConfig};

    /// Who is allied with whom makes a difference to how some cards move people.
    #[test]
    fn it_knows_the_teams() {
        let mut room = Room::new(RoomConfig { teams: 2, bot_fill: 0, ..Default::default() });
        let ids = [0; 4].map(|_| room.join("X", PlayerLook::default()).unwrap());
        let mut p = Predictor::new(&room.welcome_for(ids[0]));
        let pairs = |p: &Predictor| {
            let allies = |id: &&PlayerId| p.sim.truce.allies(ids[0], **id);
            ids.iter().filter(allies).copied().collect::<Vec<_>>()
        };
        assert_eq!(pairs(&p), [ids[2]]);
        let entry = |id: PlayerId| room.roster().find(|r| r.id == id).unwrap().clone();
        let tell = |p: &mut Predictor, event| {
            p.observe(&EventBatch { tick: 1, events: vec![event] });
        };
        let team = entry(ids[0]).team;
        tell(&mut p, GameEvent::RosterUpdated(RosterEntry { team, ..entry(ids[1]) }));
        assert_eq!(pairs(&p), [ids[1], ids[2]]);
        // A new arena does not change that.
        tell(&mut p, GameEvent::MapChanged(Box::new(room.sim().map().clone())));
        assert_eq!(pairs(&p), [ids[1], ids[2]]);
        tell(&mut p, GameEvent::RosterUpdated(RosterEntry { team: None, ..entry(ids[2]) }));
        assert_eq!(pairs(&p), [ids[1]]);
        tell(&mut p, GameEvent::PlayerLeft { id: ids[1] });
        assert_eq!(pairs(&p), [0u8; 0]);
        tell(&mut p, GameEvent::PlayerJoined(RosterEntry { team, ..entry(ids[3]) }));
        assert_eq!(pairs(&p), [ids[3]]);
    }
}
