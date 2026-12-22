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

mod config;
mod flow;
mod ghosts;
mod inputs;

pub use config::{RoomConfig, Timing};

use crate::bots::{BOT_NAMES, Bot, BotLevel};
use crate::cards::CardId;
use crate::math::vec2;
use crate::protocol::*;
use crate::sim::Sim;
use crate::stats::Stats;
use crate::{DT, MAX_PLAYERS, SNAPSHOT_RATE, TICK_RATE, TICKS_PER_SNAPSHOT, Vec2, ticks};
use flow::Offer;
use ghosts::Ghost;
use inputs::InputQueue;
use rand::seq::SliceRandom;
use rand::{RngExt, SeedableRng, rngs::StdRng};
use std::cmp::Reverse;
use std::collections::BTreeMap;

const EMOTE_COOLDOWN_TICKS: u32 = ticks(0.5);
/// Messages kept for a member whose transport does not collect them. Beyond this they are
/// replaced by a new `Welcome`.
const MAX_OUTBOX: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinError {
    /// Every slot is taken by a human.
    Full,
}

struct Member {
    entry: RosterEntry,
    /// Name and look as requested, before making them distinct.
    asked: (String, PlayerLook),
    /// Meaningless for bots.
    token: RejoinToken,
    /// Had their chance in this round (see [`Room::rounds`]) and left.
    spent: Option<u32>,
    /// `Some` for bots.
    bot: Option<Bot>,
    /// Reliable messages not yet collected by the transport. Unused for bots.
    outbox: Vec<ServerMsg>,
    inputs: InputQueue,
    last_emote: Option<Tick>,
    /// Damage dealt this match.
    damage: u32,
    /// Has not been in the arena since joining.
    waiting: bool,
    offer: Option<Offer>,
    /// Catch-up cards still to be picked, including one being offered.
    owed: u8,
    /// Has answered this phase's regular offer.
    picked: bool,
}

pub struct Room {
    config: RoomConfig,
    sim: Sim,
    members: BTreeMap<PlayerId, Member>,
    /// People who left and may return.
    ghosts: Vec<Ghost>,
    /// Calls of [`Room::tick`]. Unlike the sim's clock, it never stands still.
    clock: u32,
    /// Rounds started since the room was created.
    rounds: u32,
    next_id: PlayerId,
    next_offer: u16,

    phase: Phase,
    round: u16,
    phase_end: Option<Tick>,
    playing_since: Tick,
    /// When the arena started closing in.
    sudden_death: Option<Tick>,
    /// When all but one were out.
    settling: Option<Tick>,
    /// Outcome of the last round of this match.
    last_round: Option<Option<PlayerId>>,
    standings: Vec<Standing>,
    /// Indices into the config's maps still to be played, last one next.
    map_bag: Vec<usize>,
    last_map: Option<usize>,

    /// Events of the current tick, not yet put into outboxes.
    pending: Vec<GameEvent>,
    /// Everything public that happened since the previous tick.
    recent: Vec<GameEvent>,
    rng: StdRng,
}

impl Room {
    pub fn new(mut config: RoomConfig) -> Self {
        assert!(!config.maps.is_empty(), "a room needs at least one map");
        config.max_players = config.max_players.clamp(1, MAX_PLAYERS);
        config.bot_fill = config.bot_fill.min(config.max_players as u8);
        let mut room = Self {
            sim: Sim::new(config.maps[0].clone(), config.seed),
            members: BTreeMap::new(),
            ghosts: vec![],
            clock: 0,
            rounds: 0,
            next_id: 0,
            next_offer: 0,
            phase: Phase::Warmup,
            round: 0,
            phase_end: None,
            playing_since: 0,
            sudden_death: None,
            settling: None,
            last_round: None,
            standings: vec![],
            map_bag: vec![],
            last_map: None,
            pending: vec![],
            recent: vec![],
            rng: StdRng::seed_from_u64(config.seed ^ 0x5eed),
            config,
        };
        let map = room.next_map();
        room.sim.load_map(map);
        room.sim.respawn_ticks = Some(ticks(room.config.timing.respawn) as u16);
        room.sim.drain_events();
        room.balance_bots(true);
        room
    }

    // ---------------------------------------------------------------- queries

    pub fn config(&self) -> &RoomConfig {
        &self.config
    }
    pub fn sim(&self) -> &Sim {
        &self.sim
    }
    pub fn human_count(&self) -> usize {
        self.members.values().filter(|m| m.bot.is_none()).count()
    }
    /// Whoever may change room settings: the human with the lowest id, i.e. the first to have
    /// joined among those still here.
    pub fn host(&self) -> Option<PlayerId> {
        self.members.iter().find(|(_, m)| m.bot.is_none()).map(|(&id, _)| id)
    }
    /// Whether somebody is one round away from winning the match, or already has.
    pub fn match_nearly_over(&self) -> bool {
        self.phase != Phase::MatchEnd
            && self.roster().any(|r| r.score + 1 >= self.config.points_to_win.max(2))
    }
    pub fn roster(&self) -> impl Iterator<Item = &RosterEntry> {
        self.members.values().map(|m| &m.entry)
    }
    /// The public events of the last tick, for observers that are not members (logs, demos).
    pub fn last_events(&self) -> &[GameEvent] {
        &self.recent
    }
    pub fn bot_level(&self, id: PlayerId) -> Option<BotLevel> {
        self.members.get(&id)?.bot.as_ref().map(Bot::level)
    }
    /// Whether a snapshot should be sent after the current tick.
    pub fn snapshot_due(&self) -> bool {
        self.sim.tick().is_multiple_of(TICKS_PER_SNAPSHOT)
    }

    /// State after the last tick. Members only differ in [`Snapshot::ack_seq`] and
    /// [`Snapshot::own`].
    pub fn snapshot_for(&self, id: PlayerId) -> Snapshot {
        let mut players = self.sim.player_states();
        for p in &mut players {
            let waiting = self.members.get(&p.id).is_some_and(|m| m.waiting);
            p.flags.set(PlayerFlags::WAITING, waiting);
        }
        Snapshot {
            tick: self.sim.tick(),
            ack_seq: self.members.get(&id).map_or(0, |m| m.inputs.used()),
            phase: self.phase(),
            closing: self.sim.closing().into(),
            players,
            bullets: self.sim.bullet_states(),
            props: self.sim.prop_states(),
            own: self.sim.own_state(id),
            gadgets: self.sim.gadget_states(),
            crumbles: self.sim.crumble_states(),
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
            phase: self.phase(),
            rejoin: self.members.get(&id).map_or(RejoinToken::default(), |m| m.token),
        }
    }

    // ---------------------------------------------------------------- membership

    /// Adds a human, evicting a bot if necessary, and lets them take part as far as the phase
    /// allows. Their outbox starts with [`ServerMsg::Welcome`].
    pub fn join(&mut self, name: &str, look: PlayerLook) -> Result<PlayerId, JoinError> {
        self.join_as(name, look, None)
    }

    /// Like [`Room::join`], but continues where the owner of `token` left off, if there is one.
    /// Someone still connected under that token is replaced: their connection must be dead.
    pub fn join_as(
        &mut self,
        name: &str,
        look: PlayerLook,
        token: Option<RejoinToken>,
    ) -> Result<PlayerId, JoinError> {
        let token = token.filter(|&t| self.knows(t));
        if let Some(id) = token.and_then(|t| self.member_with(t)) {
            self.remove_member(id);
        }
        if self.members.len() >= self.config.max_players && !self.remove_one_bot(|_, _| true) {
            return Err(JoinError::Full);
        }
        // The newcomer's Welcome already includes whatever is still pending.
        self.flush_events();
        let returned = token.and_then(|t| self.revive(t, clean_name(name), look));
        let id = match returned {
            Some((id, _)) => id,
            None => self.add_member(clean_name(name), look, None),
        };
        // Everyone else hears about it; the newcomer gets the Welcome instead, first of all.
        self.flush_events_except(id);
        let welcome = ServerMsg::Welcome(Box::new(self.welcome_for(id)));
        self.members.get_mut(&id).expect("just added").outbox.push(welcome);
        match returned {
            Some((_, missed)) => self.place_returned(id, missed),
            None => self.place_newcomer(id, false),
        }
        self.balance_bots(false);
        Ok(id)
    }

    /// Removes a member, who may come back for a while. Unknown ids are ignored.
    pub fn leave(&mut self, id: PlayerId) {
        if !self.remove_member(id) {
            return;
        }
        if !self.deserted() {
            self.balance_bots(false);
        } else if self.ghosts.is_empty() {
            self.start_over();
        } // Otherwise everything stays as it is, until somebody comes or the ghosts are gone.
    }

    /// No human is around, so nothing should happen.
    fn deserted(&self) -> bool {
        self.human_count() == 0 && !self.config.attract
    }

    /// Whoever comes next finds a fresh room.
    fn start_over(&mut self) {
        self.balance_bots(true);
        self.start_warmup();
    }

    /// Takes somebody out, leaving a ghost if they are human.
    fn remove_member(&mut self, id: PlayerId) -> bool {
        let Some(member) = self.members.remove(&id) else { return false };
        self.sim.remove_blob(id);
        self.emit(GameEvent::PlayerLeft { id });
        if member.bot.is_none() {
            self.remember(member);
        }
        true
    }

    fn add_member(&mut self, name: String, look: PlayerLook, bot: Option<Bot>) -> PlayerId {
        while self.members.contains_key(&self.next_id) || self.is_ghost(self.next_id) {
            self.next_id = self.next_id.wrapping_add(1);
        }
        let id = self.next_id;
        self.next_id = id.wrapping_add(1);
        let entry = RosterEntry {
            id,
            name: self.free_name(&name, id),
            look: PlayerLook { color: self.free_color(look.color, id), ..look },
            bot: bot.is_some(),
            score: 0,
            kills: 0,
            deaths: 0,
            cards: vec![],
        };
        self.emit(GameEvent::PlayerJoined(entry.clone()));
        self.sim.add_blob(id, Stats::default());
        let member = Member {
            entry,
            asked: (name, look),
            // Not from `rng`: what that yields can be observed, and its seed might be known.
            token: RejoinToken(rand::random()),
            spent: None,
            bot,
            outbox: vec![],
            inputs: InputQueue::default(),
            last_emote: None,
            damage: 0,
            waiting: true,
            offer: None,
            owed: 0,
            picked: false,
        };
        self.members.insert(id, member);
        id
    }

    /// `wanted`, or the next colour nobody except `me` is using; preferably not one that somebody
    /// might come back for.
    fn free_color(&self, wanted: u8, me: PlayerId) -> u8 {
        let n = PLAYER_COLORS.len() as u8;
        let taken = |c: u8| self.roster().any(|r| r.id != me && r.look.color == c);
        let missed = |c: u8| self.ghosts.iter().any(|g| g.color() == c);
        let colors = || (0..n).map(|i| (wanted % n + i) % n).filter(|&c| !taken(c));
        colors().find(|&c| !missed(c)).or_else(|| colors().next()).unwrap_or(wanted % n)
    }

    /// `wanted`, with a number if somebody except `me` has that name.
    fn free_name(&self, wanted: &str, me: PlayerId) -> String {
        let taken = |name: &str| {
            let name = name.to_lowercase();
            self.roster().any(|r| r.id != me && r.name.to_lowercase() == name)
        };
        if !taken(wanted) {
            return wanted.into();
        }
        let numbered = (2..).map(|i| {
            let number = format!(" {i}");
            let short: String = wanted.chars().take(MAX_NAME_CHARS - number.len()).collect();
            short.trim_end().to_string() + &number
        });
        numbered.into_iter().find(|name| !taken(name)).expect("there are more numbers than members")
    }

    /// Adds or removes bots until the room has `bot_fill` players, or none without humans.
    /// Surplus bots that are still fighting stay until the next round (`boundary`).
    fn balance_bots(&mut self, boundary: bool) {
        let humans = self.human_count();
        let want = match humans {
            0 if !self.config.attract => 0,
            _ => (self.config.bot_fill as usize).max(humans),
        };
        let phase = self.phase;
        while self.members.len() > want
            && self.remove_one_bot(|_, alive| {
                boundary || phase == Phase::Warmup || (phase != Phase::MatchEnd && !alive)
            })
        {}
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
            let level = self.config.bot_level.unwrap_or_else(|| BotLevel::random(&mut self.rng));
            let bot = Bot::new(self.rng.random(), level);
            let id = self.add_member(name.into(), look, Some(bot));
            self.place_newcomer(id, true);
        }
    }

    /// Removes the most expendable bot among those that `may_go(id, alive)`: rather a dead one,
    /// then the one with the fewest points, then the newest. Returns whether there was one.
    fn remove_one_bot(&mut self, may_go: impl Fn(PlayerId, bool) -> bool) -> bool {
        let alive = |id| self.sim.blobs().get(&id).is_some_and(|b| b.alive());
        let bots = self.members.values().filter(|m| m.bot.is_some()).map(|m| &m.entry);
        let id = bots
            .filter(|r| may_go(r.id, alive(r.id)))
            .min_by_key(|r| (alive(r.id), r.score, Reverse(r.id)))
            .map(|r| r.id);
        let Some(id) = id else { return false };
        self.members.remove(&id);
        self.sim.remove_blob(id);
        self.emit(GameEvent::PlayerLeft { id });
        true
    }

    // ---------------------------------------------------------------- messages

    /// Handles anything a member sends after `Hello`. After [`ClientMsg::Leave`] the member is
    /// gone and the transport should close.
    pub fn handle_msg(&mut self, id: PlayerId, msg: ClientMsg) {
        let tick = self.sim.tick();
        let host = self.host() == Some(id);
        let Some(member) = self.members.get_mut(&id) else { return };
        match msg {
            ClientMsg::Hello(_) => self.refuse(id, "already in a room"),
            ClientMsg::Input(input) => member.inputs.push(input),
            ClientMsg::PickCard { offer_id, index } => self.pick_card(id, offer_id, index),
            ClientMsg::Emote(emote) => {
                if member.last_emote.is_none_or(|t| tick - t >= EMOTE_COOLDOWN_TICKS) {
                    member.last_emote = Some(tick);
                    self.emit(GameEvent::Emote { id, emote });
                }
            }
            ClientMsg::SetProfile { name, look } => {
                let asked = clean_name(&name);
                let (name, color) = (self.free_name(&asked, id), self.free_color(look.color, id));
                let member = self.members.get_mut(&id).expect("checked above");
                member.asked = (asked, look);
                member.entry.name = name;
                member.entry.look = PlayerLook { color, ..look };
                let entry = member.entry.clone();
                self.emit(GameEvent::RosterUpdated(entry));
            }
            ClientMsg::SetBotFill(_) if !host => {
                self.refuse(id, "only the host can change the number of bots");
            }
            ClientMsg::SetBotFill(n) => {
                self.config.bot_fill = n.min(self.config.max_players as u8 - 1);
                self.emit(GameEvent::BotFillChanged(self.config.bot_fill));
                self.balance_bots(false);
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

    /// Queues an event for everybody, after anything the sim has reported so far.
    fn emit(&mut self, event: GameEvent) {
        self.pending.extend(self.sim.drain_events());
        self.pending.push(event);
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
        self.recent.extend_from_slice(&self.pending);
        let batch = EventBatch { tick: self.sim.tick(), events: std::mem::take(&mut self.pending) };
        let humans = self.members.iter_mut().filter(|(_, m)| m.bot.is_none());
        for (_, member) in humans.filter(|&(&id, _)| Some(id) != except) {
            member.outbox.push(ServerMsg::Events(batch.clone()));
        }
    }

    /// Queues an event for one member only (e.g. [`GameEvent::CardOffered`]).
    fn send_private(&mut self, id: PlayerId, event: GameEvent) {
        // Keep the overall order: everything pending happened earlier.
        self.flush_events();
        let tick = self.sim.tick();
        if let Some(m) = self.members.get_mut(&id).filter(|m| m.bot.is_none()) {
            m.outbox.push(ServerMsg::Events(EventBatch { tick, events: vec![event] }));
        }
    }

    /// Starts over with members whose transport has not collected anything for a long time.
    fn resync_silent(&mut self) {
        let silent = |m: &Member| m.outbox.len() > MAX_OUTBOX;
        let ids: Vec<PlayerId> =
            self.members.iter().filter(|(_, m)| silent(m)).map(|(&id, _)| id).collect();
        for id in ids {
            let mut fresh = vec![ServerMsg::Welcome(Box::new(self.welcome_for(id)))];
            if let Some(offer) = self.offer_event(id) {
                let batch = EventBatch { tick: self.sim.tick(), events: vec![offer] };
                fresh.push(ServerMsg::Events(batch));
            }
            self.members.get_mut(&id).expect("id from the map").outbox = fresh;
        }
    }

    /// Takes a blob out of the current round, as if it had fallen out of the arena.
    pub fn eliminate(&mut self, id: PlayerId) {
        self.sim.kill_blob(id, None, DamageKind::RingOut, Vec2::ZERO);
    }

    /// Damages a blob, on nobody's account.
    pub fn hurt(&mut self, id: PlayerId, amount: f32) {
        self.sim.damage_blob(id, amount, None, DamageKind::Crush, Vec2::ZERO);
    }

    /// Gives a member a card and applies its effects.
    pub fn grant_card(&mut self, id: PlayerId, card: CardId, auto: bool) {
        let Some(member) = self.members.get_mut(&id) else { return };
        member.entry.cards.push(card);
        self.sim.set_stats(id, Stats::from_cards(&member.entry.cards));
        self.emit(GameEvent::CardPicked { id, card, auto });
    }
}

/// [`sanitize_name`], also without invisible and direction-changing characters.
fn clean_name(name: &str) -> String {
    let odd = |c: char| matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}');
    sanitize_name(&name.chars().filter(|&c| !odd(c)).collect::<String>())
}
