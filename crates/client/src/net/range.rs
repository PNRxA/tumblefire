//! The practice range: a simulation without a room around it, so that everything can be changed
//! while it runs. For the rest of the client it looks like a round that never ends.
//!
//! [`tumblefire_core::room::Room`] would start matches, deal cards and end rounds; none of that is
//! wanted here.

use super::{Backend, NetEvent};
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;
use tumblefire_core::bots::{self, BOT_NAMES, Bot, Brief};
use tumblefire_core::cards::{self, CardId};
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;
use tumblefire_core::room::{Room, RoomConfig};
use tumblefire_core::sim::Sim;
use tumblefire_core::stats::Stats;
use tumblefire_core::{DT, MAX_PLAYERS, TICK_RATE, Vec2, maps, ticks};

const MAX_TICKS_PER_POLL: f64 = 8.0;
/// Speed of time in slow motion.
pub const SLOW: f64 = 0.3;
/// Hits further apart than this do not belong together.
const PAUSE: Tick = 2 * TICK_RATE;
/// Health of targets that are there to be hit for a while.
const TOUGH: f32 = 1500.0;

/// What a target does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Habit {
    #[default]
    Still,
    Moving,
    /// Plays like in a match.
    Fighting,
}

impl Habit {
    pub const ALL: [Habit; 3] = [Self::Still, Self::Moving, Self::Fighting];
}

/// Something to change. Players are given by id.
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    /// By slug.
    Map(String),
    AddTarget {
        habit: Habit,
        level: BotLevel,
    },
    RemoveTarget,
    ClearTargets,
    /// Exactly this many copies of a card, for one player.
    Card {
        id: PlayerId,
        card: CardId,
        copies: usize,
    },
    ResetCards(PlayerId),
    Invulnerable(bool),
    SlowMotion(bool),
    /// Targets last long, for measuring.
    Tough(bool),
    /// Targets go for each other, too.
    Feud(bool),
}

/// Damage dealt lately by one player.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Meter {
    /// Of the current burst.
    pub total: u32,
    pub hits: u32,
    pub per_second: f32,
    pub best_hit: u16,
}

/// How everything is set.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Setup {
    /// Slug.
    pub map: String,
    pub invulnerable: bool,
    pub slow: bool,
    pub tough: bool,
    pub feud: bool,
    pub targets: Vec<(PlayerId, Habit, BotLevel)>,
    pub meters: BTreeMap<PlayerId, Meter>,
}

/// Everybody on the couch shares one.
#[derive(Clone)]
pub struct Range(Rc<RefCell<House>>);

struct House {
    sim: Sim,
    /// What a real room says about itself.
    welcome: Welcome,
    roster: BTreeMap<PlayerId, RosterEntry>,
    guests: BTreeMap<PlayerId, Guest>,
    targets: BTreeMap<PlayerId, Target>,
    setup: Setup,
    /// Ticks due.
    since: f64,
    next_id: PlayerId,
    events: Vec<GameEvent>,
}

#[derive(Default)]
struct Guest {
    input: InputFrame,
    out: Vec<NetEvent>,
    hits: VecDeque<(Tick, u16)>,
}

struct Target {
    habit: Habit,
    bot: Bot,
    /// Where it belongs.
    home: Vec2,
    heading: i8,
    stuck: u32,
}

pub struct Visitor {
    house: Range,
    me: PlayerId,
}

fn map_called(slug: &str) -> MapDef {
    let mut all = maps::all();
    let i = all.iter().position(|m| maps::slug(&m.name) == slug).unwrap_or(0);
    all.swap_remove(i)
}

impl Range {
    pub fn new(map: &str, seed: u64) -> Self {
        let range = Self::exhibit(map_called(map), seed);
        range.order(Order::AddTarget { habit: Habit::Still, level: BotLevel::Medium });
        range
    }
    /// Nobody there, on any map.
    pub fn exhibit(def: MapDef, seed: u64) -> Self {
        let setup = Setup { map: maps::slug(&def.name), ..Default::default() };
        let config = RoomConfig { bot_fill: 0, maps: vec![def.clone()], ..Default::default() };
        let mut room = Room::new(config);
        let me = room.join("", PlayerLook::default()).expect("a new room has space");
        let mut welcome = room.welcome_for(me);
        welcome.phase = PhaseInfo { phase: Phase::Playing, round: 1, ticks_left: None };
        welcome.host = None;
        welcome.room.code = "RANGE".into();
        let mut sim = Sim::new(def, seed);
        sim.respawn_ticks = Some(ticks(1.0) as u16);
        let house = House {
            sim,
            welcome,
            roster: BTreeMap::new(),
            guests: BTreeMap::new(),
            targets: BTreeMap::new(),
            setup,
            since: 0.0,
            next_id: 0,
            events: vec![],
        };
        Self(Rc::new(RefCell::new(house)))
    }

    /// `None` if it is full.
    pub fn join(&self, hello: Hello) -> Option<Visitor> {
        let mut house = self.0.borrow_mut();
        if house.roster.len() >= MAX_PLAYERS {
            // People are more important.
            let last = *house.targets.keys().last()?;
            house.remove(last);
        }
        let me = house.enter(RosterEntry::new(0, sanitize_name(&hello.name), hello.look.known()));
        house.guests.insert(me, Guest::default());
        house.spawn(me, SpawnKind::DropIn);
        let welcome = NetEvent::Message(ServerMsg::Welcome(Box::new(house.welcome_for(me))));
        // What happens on this tick is told again to somebody who already knows; no harm in that.
        house.guests.get_mut(&me).expect("just added").out.push(welcome);
        drop(house);
        Some(Visitor { house: self.clone(), me })
    }

    pub fn setup(&self) -> Setup {
        self.0.borrow().setup.clone()
    }
    /// Seconds in there per second out here.
    pub fn speed(&self) -> f64 {
        if self.0.borrow().setup.slow { SLOW } else { 1.0 }
    }

    pub fn order(&self, order: Order) {
        let house = &mut *self.0.borrow_mut();
        match order {
            Order::Map(slug) => {
                let map = map_called(&slug);
                house.setup.map = maps::slug(&map.name);
                house.sim.load_map(map);
                house.absorb();
                house.events.push(GameEvent::RoundSetup(Box::new(house.welcome.setup.clone())));
                let ids: Vec<_> = house.roster.keys().copied().collect();
                for id in ids {
                    if let Some(t) = house.targets.get_mut(&id) {
                        t.home = Vec2::ZERO;
                    }
                    house.spawn(id, SpawnKind::RoundStart);
                }
            }
            Order::AddTarget { habit, level } => {
                if house.roster.len() >= MAX_PLAYERS {
                    return;
                }
                let n = house.next_id as usize;
                let name = match habit {
                    Habit::Still => format!("Target {}", house.targets.len() + 1),
                    _ => BOT_NAMES[(n * 11 + 3) % BOT_NAMES.len()].into(),
                };
                let color = (n * 3 + 1) as u8 % PLAYER_COLORS.len() as u8;
                let hat = match habit {
                    Habit::Still => 20, // a traffic cone
                    _ => (n * 7 % look::HATS as usize) as u8,
                };
                let look =
                    PlayerLook { color, hat, face: (n * 5) as u8 % 24, ..Default::default() };
                let entry = RosterEntry {
                    bot: true,
                    bot_level: Some(level),
                    placed: true,
                    ..RosterEntry::new(0, name, look)
                };
                let id = house.enter(entry);
                let bot = Bot::new(n as u64 * 77 + 5, level);
                let target = Target { habit, bot, home: Vec2::ZERO, heading: 1, stuck: 0 };
                house.targets.insert(id, target);
                house.setup.targets.push((id, habit, level));
                house.apply_cards(id);
                house.spawn(id, SpawnKind::DropIn);
            }
            Order::RemoveTarget => {
                if let Some(&id) = house.targets.keys().last() {
                    house.remove(id);
                }
            }
            Order::ClearTargets => {
                for id in house.targets.keys().copied().collect::<Vec<_>>() {
                    house.remove(id);
                }
            }
            Order::Card { id, card, copies } => {
                let Some(def) = cards::get(card) else { return };
                let Some(entry) = house.roster.get_mut(&id) else { return };
                let copies = copies.min(def.max_stacks as usize);
                let had = entry.cards.iter().filter(|&&c| c == card).count();
                if copies < had {
                    // The latest ones go first.
                    for _ in copies..had {
                        let at = entry.cards.iter().rposition(|&c| c == card).expect("counted");
                        entry.cards.remove(at);
                    }
                }
                entry.cards.extend(std::iter::repeat_n(card, copies.saturating_sub(had)));
                house.apply_cards(id);
            }
            Order::ResetCards(id) => {
                if let Some(entry) = house.roster.get_mut(&id) {
                    entry.cards.clear();
                    house.apply_cards(id);
                }
            }
            Order::Invulnerable(on) => {
                house.setup.invulnerable = on;
                for id in house.guests.keys().copied().collect::<Vec<_>>() {
                    house.apply_cards(id);
                }
            }
            Order::SlowMotion(on) => house.setup.slow = on,
            Order::Feud(on) => {
                house.setup.feud = on;
                house.sync_teams();
            }
            Order::Tough(on) => {
                house.setup.tough = on;
                for id in house.targets.keys().copied().collect::<Vec<_>>() {
                    house.apply_cards(id);
                    house.spawn(id, SpawnKind::Respawn);
                }
            }
        }
        // To be seen while time stands still.
        house.flush();
    }
}

impl House {
    fn enter(&mut self, mut entry: RosterEntry) -> PlayerId {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        entry.id = id;
        // Different colours, if there are any left.
        let free = |c: u8| self.roster.values().all(|r| r.look.color != c);
        if !free(entry.look.color) {
            let other = (0..PLAYER_COLORS.len() as u8).find(|&c| free(c));
            entry.look.color = other.unwrap_or(entry.look.color);
        }
        self.sim.add_blob(id, Stats::default());
        self.events.push(GameEvent::PlayerJoined(entry.clone()));
        self.roster.insert(id, entry);
        self.sync_teams();
        id
    }

    fn remove(&mut self, id: PlayerId) {
        self.sim.remove_blob(id);
        self.roster.remove(&id);
        self.guests.remove(&id);
        self.targets.remove(&id);
        self.setup.targets.retain(|t| t.0 != id);
        self.setup.meters.remove(&id);
        self.events.push(GameEvent::PlayerLeft { id });
        self.sync_teams();
    }

    /// Targets are of one mind, normally.
    fn sync_teams(&mut self) {
        let targets = self.roster.values().filter(|r| r.bot && !self.setup.feud);
        self.sim.truce.teams = targets.map(|r| (r.id, 1)).collect();
    }

    /// After a change of the cards, or of what else decides about somebody's stats.
    fn apply_cards(&mut self, id: PlayerId) {
        let Some(entry) = self.roster.get(&id) else { return };
        let mut stats = Stats::from_cards(&entry.cards);
        if self.guests.contains_key(&id) && self.setup.invulnerable {
            stats.damage_taken = 0.0;
        }
        if self.targets.contains_key(&id) && self.setup.tough {
            stats.max_hp = TOUGH;
        }
        self.sim.set_stats(id, stats);
        self.events.push(GameEvent::RosterUpdated(entry.clone()));
    }

    fn spawn(&mut self, id: PlayerId, kind: SpawnKind) {
        let spots = self.sim.map().def.spawns.clone();
        let others: Vec<Vec2> = self
            .sim
            .blobs()
            .iter()
            .filter(|(k, b)| **k != id && b.alive())
            .filter_map(|(&k, _)| self.sim.blob_pos(k))
            .collect();
        let room = |p: &Vec2| others.iter().map(|o| o.distance(*p)).fold(99.0, f32::min);
        let best = spots.iter().copied().max_by(|a, b| room(a).total_cmp(&room(b)));
        let mut pos = best.unwrap_or_default();
        if let Some(t) = self.targets.get_mut(&id) {
            // They come back to where they were.
            if t.home == Vec2::ZERO {
                t.home = pos;
            }
            pos = t.home;
        }
        self.sim.spawn_blob(id, pos, ticks(0.6) as u16, kind);
    }

    fn welcome_for(&self, id: PlayerId) -> Welcome {
        let map = self.sim.map().clone();
        let own = map.def.props.len();
        let extra = self.sim.props().iter().filter(|p| *p.0 as usize >= own);
        Welcome {
            you: id,
            tick: self.sim.tick(),
            extra_props: extra.map(|(&id, p)| (id, (*p.def).clone())).collect(),
            map,
            roster: self.roster.values().cloned().collect(),
            ..self.welcome.clone()
        }
    }

    fn snapshot_for(&self, id: PlayerId) -> Snapshot {
        Snapshot {
            tick: self.sim.tick(),
            ack_seq: self.guests.get(&id).map_or(0, |g| g.input.seq),
            phase: self.welcome.phase,
            closing: 0.0.into(),
            players: self.sim.player_states(),
            bullets: self.sim.bullet_states(),
            props: self.sim.prop_states(),
            own: self.sim.own_state(id),
            objective: Objective::None,
            gadgets: self.sim.gadget_states(),
            crumbles: self.sim.crumble_states(),
            plates: self.sim.plate_states(),
            bricks: self.sim.brick_states(),
        }
    }

    fn drive_targets(&mut self) {
        let (players, bullets) = (self.sim.player_states(), self.sim.bullet_states());
        let states = self.sim.prop_states();
        let defs = self.sim.props();
        let props = states.iter().filter_map(|s| Some((*s, &*defs.get(&s.id)?.def)));
        let brief = Brief { teams: self.sim.truce.teams.clone(), ..Default::default() };
        let tick = self.sim.tick();
        let arena = bots::Arena::new(self.sim.map(), tick, 0.0, &players, &bullets, props)
            .with_brief(brief)
            .with_state(
                &self.sim.crumble_states(),
                &self.sim.plate_states(),
                &self.sim.brick_states(),
            );
        let mut inputs = vec![];
        for (&id, t) in &mut self.targets {
            let Some(blob) = self.sim.blobs().get(&id).filter(|b| b.alive()) else { continue };
            let Some(me) = players.iter().find(|p| p.id == id) else { continue };
            let pos = me.pos.get();
            let people = players.iter().filter(|p| p.alive() && self.guests.contains_key(&p.id));
            let near = people
                .map(|p| p.pos.get())
                .min_by(|a, b| a.distance(pos).total_cmp(&b.distance(pos)));
            let aim = near.unwrap_or(pos + vec2(1.0, 0.0));
            let input = match t.habit {
                Habit::Fighting => t.bot.think(&arena, id, blob.stats()),
                Habit::Still => InputFrame::new(tick, 0.0, aim, Buttons::empty()),
                Habit::Moving => {
                    // To and fro around home, turning at walls, with a hop now and then.
                    let away = pos.x - t.home.x;
                    t.stuck = if me.vel.get().x.abs() < 1.0 { t.stuck + 1 } else { 0 };
                    if away.abs() > 3.0 && away.signum() == t.heading as f32 {
                        t.heading = -t.heading;
                    } else if t.stuck > 20 {
                        (t.heading, t.stuck) = (-t.heading, 0);
                    }
                    let hop = (tick + id as u32 * 31) % 110 < 6;
                    let buttons = if hop { Buttons::JUMP } else { Buttons::empty() };
                    InputFrame::new(tick, t.heading as f32 * 0.7, aim, buttons)
                }
            };
            inputs.push((id, input));
        }
        for (id, input) in inputs {
            self.sim.set_input(id, input);
        }
    }

    fn tick(&mut self) {
        self.drive_targets();
        for (&id, guest) in &self.guests {
            self.sim.set_input(id, guest.input);
        }
        self.sim.step();
        self.absorb();
        let delay = ticks(1.0);
        let blobs = self.sim.blobs().iter();
        let due: Vec<_> =
            blobs.filter(|(_, b)| !b.alive() && b.dead_ticks() >= delay).map(|b| *b.0).collect();
        for id in due {
            self.spawn(id, SpawnKind::Respawn);
        }
        self.flush();
        let ids: Vec<_> = self.guests.keys().copied().collect();
        for id in ids {
            let snapshot = NetEvent::Message(ServerMsg::Snapshot(self.snapshot_for(id)));
            self.guests.get_mut(&id).expect("listed").out.push(snapshot);
        }
        self.measure();
    }

    /// Takes in what the sim has reported.
    fn absorb(&mut self) {
        let tick = self.sim.tick();
        for event in self.sim.drain_events() {
            if let GameEvent::Damaged { id, source, amount, .. } = event {
                // Hits always count as one point at least.
                if self.setup.invulnerable && self.guests.contains_key(&id) {
                    continue;
                }
                if let Some(guest) =
                    source.filter(|&s| s != id).and_then(|s| self.guests.get_mut(&s))
                {
                    guest.hits.push_back((tick, amount));
                }
            }
            if let GameEvent::Died { id, killer, .. } = event {
                let mut count = |id: PlayerId, f: fn(&mut RosterEntry)| {
                    if let Some(entry) = self.roster.get_mut(&id) {
                        f(entry);
                        self.events.push(GameEvent::RosterUpdated(entry.clone()));
                    }
                };
                count(id, |e| e.deaths = e.deaths.saturating_add(1));
                if let Some(killer) = killer.filter(|&k| k != id) {
                    count(killer, |e| e.kills = e.kills.saturating_add(1));
                }
            }
            self.events.push(event);
        }
    }

    fn flush(&mut self) {
        self.absorb();
        if self.events.is_empty() {
            return;
        }
        let batch = EventBatch { tick: self.sim.tick(), events: std::mem::take(&mut self.events) };
        for guest in self.guests.values_mut() {
            guest.out.push(NetEvent::Message(ServerMsg::Events(batch.clone())));
        }
    }

    fn measure(&mut self) {
        let tick = self.sim.tick();
        for (&id, guest) in &mut self.guests {
            let gap = |hits: &VecDeque<(Tick, u16)>, i: usize| hits[i].0 - hits[i - 1].0 > PAUSE;
            // Only the current burst.
            if let Some(i) = (1..guest.hits.len()).rev().find(|&i| gap(&guest.hits, i)) {
                guest.hits.drain(..i);
            }
            let (Some(first), Some(last)) = (guest.hits.front(), guest.hits.back()) else {
                continue;
            };
            let until = if tick - last.0 > PAUSE { last.0 } else { tick };
            let seconds = ((until - first.0) as f32 * DT).max(1.0);
            let total = guest.hits.iter().map(|h| h.1 as u32).sum();
            let meter = Meter {
                total,
                hits: guest.hits.len() as u32,
                per_second: total as f32 / seconds,
                best_hit: guest.hits.iter().map(|h| h.1).max().unwrap_or(0),
            };
            self.setup.meters.insert(id, meter);
        }
    }
}

impl Backend for Visitor {
    fn send(&mut self, msg: ClientMsg) {
        let house = &mut *self.house.0.borrow_mut();
        match msg {
            ClientMsg::Input(input) => {
                // Short presses must not get lost between two ticks.
                house.sim.set_input(self.me, input);
                if let Some(guest) = house.guests.get_mut(&self.me) {
                    guest.input = input;
                }
            }
            ClientMsg::Emote(emote) => {
                house.events.push(GameEvent::Emote { id: self.me, emote });
                house.flush();
            }
            _ => {}
        }
    }

    fn poll(&mut self, dt: f64) -> Vec<NetEvent> {
        let speed = self.house.speed();
        let house = &mut *self.house.0.borrow_mut();
        // Time passes once, however many there are.
        if house.guests.keys().next() == Some(&self.me) {
            house.since = (house.since + dt * speed / DT as f64).min(MAX_TICKS_PER_POLL);
            while house.since >= 1.0 {
                house.since -= 1.0;
                house.tick();
            }
        }
        let guest = house.guests.get_mut(&self.me);
        guest.map(|g| std::mem::take(&mut g.out)).unwrap_or_default()
    }

    fn now(&self) -> Option<f64> {
        let house = self.house.0.borrow();
        Some(house.sim.tick() as f64 - 1.0 + house.since)
    }
}

impl Drop for Visitor {
    fn drop(&mut self) {
        let mut house = self.house.0.borrow_mut();
        house.remove(self.me);
        house.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Session;
    use tumblefire_core::cards::CARDS;

    fn hello() -> Hello {
        Hello {
            version: PROTOCOL_VERSION,
            name: "Me".into(),
            look: PlayerLook::default(),
            room: RoomSelector::Quick,
            rejoin: None,
            spectate: false,
        }
    }
    fn play(session: &mut Session, frames: usize) -> Vec<GameEvent> {
        let mut out = vec![];
        for _ in 0..frames {
            session.poll(DT as f64);
            out.extend(session.advance(DT as f64));
        }
        out
    }

    #[test]
    fn everything_can_be_changed_while_it_runs() {
        let range = Range::new("tilt", 1);
        let mut session = Session::new(0, Box::new(range.join(hello()).unwrap()), false);
        play(&mut session, 60);
        let me = session.id_of(0).unwrap();
        let view = session.view.as_ref().unwrap();
        assert_eq!((view.roster.len(), view.map.def.name.as_str()), (2, "Tilt"));
        assert_eq!(view.phase.phase, Phase::Playing);

        for level in BotLevel::ALL {
            range.order(Order::AddTarget { habit: Habit::Fighting, level });
        }
        range.order(Order::AddTarget { habit: Habit::Moving, level: BotLevel::Easy });
        // It is full now.
        range.order(Order::AddTarget { habit: Habit::Still, level: BotLevel::Easy });
        let card = CARDS.iter().find(|c| c.max_stacks >= 3).unwrap();
        range.order(Order::Card { id: me, card: card.id, copies: 9 });
        range.order(Order::Map("picnic".into()));
        play(&mut session, 90);
        let view = session.view.as_ref().unwrap();
        assert_eq!((view.roster.len(), view.map.def.name.as_str()), (MAX_PLAYERS, "Picnic"));
        assert_eq!(view.roster[&me].cards.len(), card.max_stacks as usize);
        let alive = session.frame.players.iter().filter(|p| p.state.alive()).count();
        assert!(alive > MAX_PLAYERS / 2, "{alive}");

        range.order(Order::Card { id: me, card: card.id, copies: 1 });
        range.order(Order::ClearTargets);
        play(&mut session, 10);
        assert_eq!(session.view.as_ref().unwrap().roster.len(), 1);
        assert_eq!(session.view.as_ref().unwrap().roster[&me].cards.len(), 1);
        range.order(Order::ResetCards(me));
        play(&mut session, 10);
        assert!(session.view.as_ref().unwrap().roster[&me].cards.is_empty());
        assert_eq!(range.setup().targets, []);
    }

    #[test]
    fn nobody_dies_who_must_not() {
        let range = Range::new("proving-ground", 4);
        let mut session = Session::new(0, Box::new(range.join(hello()).unwrap()), false);
        for _ in 0..4 {
            range.order(Order::AddTarget { habit: Habit::Fighting, level: BotLevel::Expert });
        }
        play(&mut session, 5);
        let me = session.id_of(0).unwrap();
        let hurt = |events: &[GameEvent]| {
            events.iter().any(|e| matches!(e, GameEvent::Damaged { id, .. } if *id == me))
        };
        assert!(hurt(&play(&mut session, 60 * 15)));
        range.order(Order::Invulnerable(true));
        play(&mut session, 100);
        assert!(!hurt(&play(&mut session, 60 * 15)));
        // Slow motion: less happens.
        let before = session.view.as_ref().unwrap().shown_tick();
        range.order(Order::SlowMotion(true));
        play(&mut session, 100);
        let ticks = session.view.as_ref().unwrap().shown_tick() - before;
        assert!((25.0..36.0).contains(&ticks), "{ticks}");
    }

    #[test]
    fn measures_bursts() {
        let range = Range::new("tilt", 1);
        let _me = range.join(hello()).unwrap();
        let mut house = range.0.borrow_mut();
        let id = *house.guests.keys().next().unwrap();
        for _ in 0..600 {
            house.sim.step();
        }
        house.guests.get_mut(&id).unwrap().hits =
            [(10, 99), (400, 20), (460, 30), (520, 40)].into();
        house.measure();
        let meter = house.setup.meters[&id];
        // Still counting: from tick 400 until 600.
        assert_eq!((meter.total, meter.hits, meter.best_hit), (90, 3, 40));
        assert!((meter.per_second - 90.0 / (200.0 * DT)).abs() < 0.1);
    }
}
