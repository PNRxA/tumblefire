//! A room: members, their outboxes, and the match running in it.
//!
//! The dedicated server and the offline client drive a room identically:
//!
//! ```
//! use tumblefire_core::{protocol::*, room::{Room, RoomConfig}};
//!
//! let mut room = Room::new(RoomConfig::default());
//! let me = room.join("Ada", PlayerLook::default()).unwrap();
//! room.handle_msg(me, ClientMsg::Input(InputFrame { seq: 1, move_x: 127, ..Default::default() }));
//! room.tick(); // 60 times per second
//! let reliable: Vec<ServerMsg> = room.drain_outbox(me); // the first one is Welcome
//! assert!(matches!(reliable[0], ServerMsg::Welcome(_)));
//! if room.snapshot_due() {
//!     let snapshot: Snapshot = room.snapshot_for(me);
//! }
//! ```

use crate::bots::{BOT_NAMES, Bot};
use crate::cards::CardId;
use crate::math::vec2;
use crate::protocol::*;
use crate::sim::Sim;
use crate::stats::Stats;
use crate::{MAX_PLAYERS, SNAPSHOT_RATE, TICK_RATE, TICKS_PER_SNAPSHOT, Vec2, maps, ticks};
use rand::{RngExt, SeedableRng, rngs::StdRng};
use std::collections::BTreeMap;

const SPAWN_SHIELD_TICKS: u16 = ticks(1.5) as u16;
const WARMUP_RESPAWN_TICKS: u32 = ticks(2.0);
const EMOTE_COOLDOWN_TICKS: u32 = ticks(0.5);

#[derive(Clone, Debug)]
pub struct RoomConfig {
    /// Join code; chosen by whoever manages rooms.
    pub code: String,
    pub private: bool,
    /// Capped at [`MAX_PLAYERS`].
    pub max_players: usize,
    pub points_to_win: u8,
    /// Bots top the room up to this many players in total.
    pub bot_fill: u8,
    /// Rotation; must not be empty.
    pub maps: Vec<MapDef>,
    pub seed: u64,
}

impl Default for RoomConfig {
    fn default() -> Self {
        Self {
            code: "LOCL".into(),
            private: false,
            max_players: MAX_PLAYERS,
            points_to_win: 5,
            bot_fill: 4,
            maps: maps::all(),
            seed: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinError {
    /// Every slot is taken by a human.
    Full,
}

struct Member {
    entry: RosterEntry,
    /// `Some` for bots.
    bot: Option<Bot>,
    /// Reliable messages not yet collected by the transport. Unused for bots.
    outbox: Vec<ServerMsg>,
    ack_seq: u32,
    last_emote: Option<Tick>,
}

pub struct Room {
    config: RoomConfig,
    sim: Sim,
    members: BTreeMap<PlayerId, Member>,
    next_id: PlayerId,
    phase: PhaseInfo,
    /// Events of the current tick, not yet put into outboxes.
    pending: Vec<GameEvent>,
    rng: StdRng,
}

impl Room {
    pub fn new(mut config: RoomConfig) -> Self {
        assert!(!config.maps.is_empty(), "a room needs at least one map");
        config.max_players = config.max_players.clamp(1, MAX_PLAYERS);
        config.bot_fill = config.bot_fill.min(config.max_players as u8);
        let mut sim = Sim::new(config.maps[0].clone(), config.seed);
        sim.respawn_ticks = Some(WARMUP_RESPAWN_TICKS as u16);
        Self {
            sim,
            members: BTreeMap::new(),
            next_id: 0,
            phase: PhaseInfo::default(),
            pending: vec![],
            rng: StdRng::seed_from_u64(config.seed ^ 0x5eed),
            config,
        }
    }

    // ---------------------------------------------------------------- queries

    pub fn config(&self) -> &RoomConfig {
        &self.config
    }
    pub fn sim(&self) -> &Sim {
        &self.sim
    }
    pub fn phase(&self) -> PhaseInfo {
        self.phase
    }
    pub fn human_count(&self) -> usize {
        self.members.values().filter(|m| m.bot.is_none()).count()
    }
    pub fn roster(&self) -> impl Iterator<Item = &RosterEntry> {
        self.members.values().map(|m| &m.entry)
    }
    /// Whether a snapshot should be sent after the current tick.
    pub fn snapshot_due(&self) -> bool {
        self.sim.tick().is_multiple_of(TICKS_PER_SNAPSHOT)
    }

    /// State after the last tick. Members only differ in [`Snapshot::ack_seq`].
    pub fn snapshot_for(&self, id: PlayerId) -> Snapshot {
        Snapshot {
            tick: self.sim.tick(),
            ack_seq: self.members.get(&id).map_or(0, |m| m.ack_seq),
            phase: self.phase,
            closing: QFrac::default(),
            players: self.sim.player_states(),
            bullets: self.sim.bullet_states(),
            props: self.sim.prop_states(),
        }
    }

    /// Complete room state for `id`. [`Room::join`] already queues one; this is for resyncing.
    pub fn welcome_for(&self, id: PlayerId) -> Welcome {
        let map = self.sim.map().clone();
        let map_props = map.def.props.len();
        Welcome {
            version: PROTOCOL_VERSION,
            you: id,
            tick: self.sim.tick(),
            tick_rate: TICK_RATE as u8,
            snapshot_rate: SNAPSHOT_RATE as u8,
            room: RoomInfo {
                code: self.config.code.clone(),
                private: self.config.private,
                max_players: self.config.max_players as u8,
                points_to_win: self.config.points_to_win,
                bot_fill: self.config.bot_fill,
            },
            extra_props: self
                .sim
                .props()
                .iter()
                .filter(|&(&id, _)| id as usize >= map_props)
                .map(|(&id, p)| (id, (*p.def).clone()))
                .collect(),
            map,
            roster: self.roster().cloned().collect(),
            phase: self.phase,
        }
    }

    // ---------------------------------------------------------------- membership

    /// Adds a human, evicting a bot if necessary, and drops them into the arena. Their outbox
    /// starts with [`ServerMsg::Welcome`].
    pub fn join(&mut self, name: &str, look: PlayerLook) -> Result<PlayerId, JoinError> {
        if self.members.len() >= self.config.max_players && !self.remove_one_bot() {
            return Err(JoinError::Full);
        }
        // The newcomer's Welcome already includes whatever is still pending.
        self.flush_events();
        let id = self.add_member(sanitize_name(name), look, None);
        // Everyone else hears about it; the newcomer gets the Welcome instead, first of all.
        self.flush_events_except(id);
        let welcome = ServerMsg::Welcome(Box::new(self.welcome_for(id)));
        self.members.get_mut(&id).expect("just added").outbox.push(welcome);
        self.enter_arena(id);
        self.balance_bots();
        Ok(id)
    }

    /// Removes a member. Unknown ids are ignored.
    pub fn leave(&mut self, id: PlayerId) {
        if self.members.remove(&id).is_some() {
            self.sim.remove_blob(id);
            self.pending.push(GameEvent::PlayerLeft { id });
            self.balance_bots();
        }
    }

    fn add_member(&mut self, name: String, look: PlayerLook, bot: Option<Bot>) -> PlayerId {
        while self.members.contains_key(&self.next_id) {
            self.next_id = self.next_id.wrapping_add(1);
        }
        let id = self.next_id;
        self.next_id = id.wrapping_add(1);
        let entry = RosterEntry {
            id,
            name,
            look: PlayerLook { color: self.free_color(look.color, id), ..look },
            bot: bot.is_some(),
            score: 0,
            kills: 0,
            deaths: 0,
            cards: vec![],
        };
        self.pending.push(GameEvent::PlayerJoined(entry.clone()));
        self.sim.add_blob(id, Stats::default());
        let member = Member { entry, bot, outbox: vec![], ack_seq: 0, last_emote: None };
        self.members.insert(id, member);
        id
    }

    /// `wanted`, or the next colour nobody except `me` is using.
    fn free_color(&self, wanted: u8, me: PlayerId) -> u8 {
        let n = PLAYER_COLORS.len() as u8;
        let taken = |c: u8| self.roster().any(|r| r.id != me && r.look.color == c);
        (0..n).map(|i| (wanted % n + i) % n).find(|&c| !taken(c)).unwrap_or(wanted % n)
    }

    /// Adds or removes bots until the room has `bot_fill` players, or none without humans.
    fn balance_bots(&mut self) {
        let humans = self.human_count();
        let want = if humans == 0 { 0 } else { (self.config.bot_fill as usize).max(humans) };
        while self.members.len() > want && self.remove_one_bot() {}
        while self.members.len() < want {
            let start = self.rng.random_range(0..BOT_NAMES.len());
            let name = (0..BOT_NAMES.len())
                .map(|i| BOT_NAMES[(start + i) % BOT_NAMES.len()])
                .find(|n| self.roster().all(|r| r.name != *n))
                .unwrap_or("Bot");
            let look = PlayerLook {
                color: self.rng.random(),
                face: self.rng.random(),
                hat: self.rng.random(),
            };
            let bot = Bot::new(self.rng.random());
            let id = self.add_member(name.into(), look, Some(bot));
            self.enter_arena(id);
        }
    }

    /// Removes the newest bot. Returns whether there was one.
    fn remove_one_bot(&mut self) -> bool {
        let Some(id) = self.members.values().rev().find(|m| m.entry.bot).map(|m| m.entry.id) else {
            return false;
        };
        self.members.remove(&id);
        self.sim.remove_blob(id);
        self.pending.push(GameEvent::PlayerLeft { id });
        true
    }

    /// Mid-game arrival: fall in from the top.
    fn enter_arena(&mut self, id: PlayerId) {
        let x = self.safest_spawn().x;
        let top = -self.sim.map().def.half_size.y - 1.0;
        self.sim.spawn_blob(id, vec2(x, top), SPAWN_SHIELD_TICKS, SpawnKind::DropIn);
    }

    /// The spawn point farthest from any living blob.
    fn safest_spawn(&self) -> Vec2 {
        let alive: Vec<Vec2> = self
            .sim
            .blobs()
            .iter()
            .filter(|(_, b)| b.alive())
            .filter_map(|(&id, _)| self.sim.blob_pos(id))
            .collect();
        let danger = |p: &Vec2| alive.iter().map(|a| a.distance(*p)).fold(f32::MAX, f32::min);
        let spawns = &self.sim.map().def.spawns;
        spawns.iter().copied().max_by(|a, b| danger(a).total_cmp(&danger(b))).unwrap_or_default()
    }

    // ---------------------------------------------------------------- messages

    /// Handles anything a member sends after `Hello`. After [`ClientMsg::Leave`] the member is
    /// gone and the transport should close.
    pub fn handle_msg(&mut self, id: PlayerId, msg: ClientMsg) {
        let tick = self.sim.tick();
        let Some(member) = self.members.get_mut(&id) else { return };
        match msg {
            ClientMsg::Hello(_) => self.refuse(id, "already in a room"),
            ClientMsg::Input(input) => {
                // Out-of-order frames cannot happen on a reliable transport, but a client could
                // still send nonsense.
                if input.seq > member.ack_seq {
                    member.ack_seq = input.seq;
                    self.sim.set_input(id, input);
                }
            }
            ClientMsg::PickCard { .. } => self.refuse(id, "no cards on offer"), // TODO(match flow)
            ClientMsg::Emote(emote) => {
                if member.last_emote.is_none_or(|t| tick - t >= EMOTE_COOLDOWN_TICKS) {
                    member.last_emote = Some(tick);
                    self.pending.push(GameEvent::Emote { id, emote });
                }
            }
            ClientMsg::SetProfile { name, look } => {
                let color = self.free_color(look.color, id);
                let member = self.members.get_mut(&id).expect("checked above");
                member.entry.name = sanitize_name(&name);
                member.entry.look = PlayerLook { color, ..look };
                self.pending.push(GameEvent::RosterUpdated(member.entry.clone()));
            }
            ClientMsg::SetBotFill(n) => {
                self.config.bot_fill = n.min(self.config.max_players as u8);
                self.pending.push(GameEvent::BotFillChanged(self.config.bot_fill));
                self.balance_bots();
            }
            ClientMsg::Ping { time } => member.outbox.push(ServerMsg::Pong { time, tick }),
            ClientMsg::Leave => self.leave(id),
        }
    }

    fn refuse(&mut self, id: PlayerId, why: &str) {
        if let Some(m) = self.members.get_mut(&id) {
            m.outbox.push(ServerMsg::Error { code: ErrorCode::BadRequest, message: why.into() });
        }
    }

    /// Takes the reliable messages waiting for `id`, oldest first.
    pub fn drain_outbox(&mut self, id: PlayerId) -> Vec<ServerMsg> {
        self.members.get_mut(&id).map(|m| std::mem::take(&mut m.outbox)).unwrap_or_default()
    }

    /// Moves pending events into every human's outbox.
    fn flush_events(&mut self) {
        self.flush(None);
    }
    fn flush_events_except(&mut self, id: PlayerId) {
        self.flush(Some(id));
    }
    fn flush(&mut self, except: Option<PlayerId>) {
        self.pending.extend(self.sim.drain_events());
        if self.pending.is_empty() {
            return;
        }
        let batch = EventBatch { tick: self.sim.tick(), events: std::mem::take(&mut self.pending) };
        let humans = self.members.iter_mut().filter(|(_, m)| m.bot.is_none());
        for (_, member) in humans.filter(|&(&id, _)| Some(id) != except) {
            member.outbox.push(ServerMsg::Events(batch.clone()));
        }
    }

    /// Queues an event for one member only (e.g. [`GameEvent::CardOffered`]).
    #[allow(dead_code)] // for the match flow
    fn send_private(&mut self, id: PlayerId, event: GameEvent) {
        // Keep the overall order: everything pending happened earlier.
        self.flush_events();
        let tick = self.sim.tick();
        if let Some(m) = self.members.get_mut(&id).filter(|m| m.bot.is_none()) {
            m.outbox.push(ServerMsg::Events(EventBatch { tick, events: vec![event] }));
        }
    }

    // ---------------------------------------------------------------- simulation

    /// Advances one step of [`crate::DT`] seconds.
    pub fn tick(&mut self) {
        for (&id, member) in &mut self.members {
            if let Some(bot) = &mut member.bot {
                let input = bot.think(&self.sim, id);
                self.sim.set_input(id, input);
            }
        }
        self.sim.step();

        for event in self.sim.drain_events() {
            self.pending.push(event.clone());
            self.on_event(&event);
        }

        // Warmup is the only phase so far. TODO(match flow)
        let waiting: Vec<PlayerId> = self
            .sim
            .blobs()
            .iter()
            .filter(|(_, b)| !b.alive() && b.dead_ticks() >= WARMUP_RESPAWN_TICKS)
            .map(|(&id, _)| id)
            .collect();
        for id in waiting {
            let pos = self.safest_spawn();
            self.sim.spawn_blob(id, pos, SPAWN_SHIELD_TICKS, SpawnKind::Respawn);
        }
        self.flush_events();
    }

    fn on_event(&mut self, event: &GameEvent) {
        let &GameEvent::Died { id, killer, .. } = event else { return };
        let mut update = |id: PlayerId, change: fn(&mut RosterEntry)| {
            if let Some(m) = self.members.get_mut(&id) {
                change(&mut m.entry);
                self.pending.push(GameEvent::RosterUpdated(m.entry.clone()));
            }
        };
        update(id, |e| e.deaths = e.deaths.saturating_add(1));
        if let Some(killer) = killer {
            update(killer, |e| e.kills = e.kills.saturating_add(1));
        }
    }

    /// Gives a member a card and applies its effects.
    pub fn grant_card(&mut self, id: PlayerId, card: CardId, auto: bool) {
        let Some(member) = self.members.get_mut(&id) else { return };
        member.entry.cards.push(card);
        self.sim.set_stats(id, Stats::from_cards(&member.entry.cards));
        self.pending.push(GameEvent::CardPicked { id, card, auto });
    }
}
