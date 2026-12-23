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
mod deals;
mod flow;
mod ghosts;
mod inputs;
mod modes;
mod rules;
mod settings;
mod social;
mod teams;

pub use config::{BotSpec, RoomConfig, Timing};
pub use settings::map_problem;

use crate::bots::{BOT_NAMES, Bot, Grid};
use crate::cards::CardId;
use crate::math::vec2;
use crate::protocol::*;
use crate::sim::Sim;
use crate::stats::Stats;
use crate::{DT, MAX_PLAYERS, SNAPSHOT_RATE, TICK_RATE, TICKS_PER_SNAPSHOT, Vec2, ticks};
use flow::{Champions, Offer};
use ghosts::{Ghost, Pause};
use inputs::InputQueue;
use modes::Progress;
use rand::seq::SliceRandom;
use rand::{RngExt, SeedableRng, rngs::StdRng};
use settings::MapKey;
use social::Vote;
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::sync::Arc;

const EMOTE_COOLDOWN_TICKS: u32 = ticks(0.5);
/// Messages kept for a member whose transport does not collect them. Beyond this they are
/// replaced by a new `Welcome`.
const MAX_OUTBOX: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinError {
    /// Every slot is taken by a human, or there are too many spectators.
    Full,
    /// The others have removed them not long ago.
    Barred,
}

/// Somebody who wants to come in.
#[derive(Clone, Debug, Default)]
pub struct Guest {
    pub name: String,
    pub look: PlayerLook,
    /// See [`Room::join_as`].
    pub token: Option<RejoinToken>,
    pub spectate: bool,
}

/// What somebody is in the room for.
enum Role {
    Player,
    Spectator,
    Bot { bot: Box<Bot>, pin: Option<u8>, placed: bool },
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
    bot: Option<Box<Bot>>,
    /// The team the host has chosen for a bot.
    pin: Option<u8>,
    /// Reliable messages not yet collected by the transport. Unused for bots.
    outbox: Vec<ServerMsg>,
    inputs: InputQueue,
    last_emote: Option<Tick>,
    /// On [`Room::clock`], like the next one: when they may call a vote again.
    last_chat: Option<u32>,
    vote_after: u32,
    /// To watch or not to watch, once the round is over.
    wants: Option<bool>,
    /// Damage dealt this match.
    damage: u32,
    /// Has not been in the arena since joining.
    waiting: bool,
    /// While they are watching, if they have played in this match.
    pause: Option<Pause>,
    offer: Option<Offer>,
    /// Catch-up cards still to be picked, including one being offered.
    owed: u8,
    /// Regular offers that follow the current one.
    more_picks: u8,
    /// Regular offers answered in this phase.
    picks: u8,
    /// In [`Mode::Stock`], including the current one.
    lives: u8,
    /// How many had joined before them. Ids wrap around, this does not.
    seniority: u32,
    /// See [`RoomConfig::owned`].
    owner: bool,
}

impl Member {
    /// In one message per tick, or a lot happening at once would look like a slow connection.
    fn queue(&mut self, batch: EventBatch) {
        match self.outbox.last_mut() {
            Some(ServerMsg::Events(last)) if last.tick == batch.tick => {
                last.events.extend(batch.events);
            }
            _ => self.outbox.push(ServerMsg::Events(batch)),
        }
    }

    fn forgo_cards(&mut self) {
        self.offer = None;
        self.owed = 0;
        self.more_picks = 0;
        if let Some(pause) = &mut self.pause {
            pause.forgo_cards();
        }
    }
}

pub struct Room {
    /// As it was in the beginning. What can change is in `settings`.
    config: RoomConfig,
    settings: RoomSettings,
    /// The rules in force.
    setup: RoundSetup,
    sim: Sim,
    members: BTreeMap<PlayerId, Member>,
    /// People who left and may return.
    ghosts: Vec<Ghost>,
    /// Calls of [`Room::tick`]. Unlike the sim's clock, it never stands still.
    clock: u32,
    /// Rounds started since the room was created.
    rounds: u32,
    next_id: PlayerId,
    joined: u32,
    /// As last reported.
    shown_host: Option<PlayerId>,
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
    last_round: Option<Option<Side>>,
    /// Whoever has won the match, once somebody has, whether they are still here or not.
    champions: Option<Champions>,
    /// The match is on hold: one is alone, but somebody may come back.
    held: bool,
    /// The round in which somebody new has already taken the place of somebody who left.
    stand_in: Option<u32>,
    /// The match ended before anybody had won.
    cut_short: bool,
    /// Rounds won by each team.
    team_scores: Vec<u8>,
    progress: Progress,
    standings: Vec<Standing>,
    /// Maps still to be played, last one next.
    map_bag: Vec<MapKey>,
    last_map: Option<MapKey>,

    vote: Option<Vote>,
    /// Tokens of those who were removed, and until when that counts.
    barred: Vec<(RejoinToken, u32)>,
    removed: Vec<(PlayerId, String)>,
    /// The bots of the config are placed when the first human comes.
    lineup_due: bool,

    /// What the bots know about the map.
    grid: Option<Arc<Grid>>,
    /// See [`Room::thinking`].
    thinking: u64,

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
        let settings = config.initial_settings();
        let mut room = Self {
            sim: Sim::new(config.maps[0].clone(), config.seed),
            members: BTreeMap::new(),
            ghosts: vec![],
            clock: 0,
            rounds: 0,
            next_id: 0,
            joined: 0,
            shown_host: None,
            next_offer: 0,
            phase: Phase::Warmup,
            round: 0,
            phase_end: None,
            playing_since: 0,
            sudden_death: None,
            settling: None,
            last_round: None,
            champions: None,
            held: false,
            stand_in: None,
            cut_short: false,
            team_scores: vec![],
            progress: Progress::default(),
            setup: RoundSetup::default(),
            settings,
            vote: None,
            barred: vec![],
            removed: vec![],
            lineup_due: true,
            standings: vec![],
            map_bag: vec![],
            last_map: None,
            grid: None,
            thinking: 0,
            pending: vec![],
            recent: vec![],
            rng: StdRng::seed_from_u64(config.seed ^ 0x5eed),
            config,
        };
        let map = room.next_map();
        room.sim.load_map(map);
        room.sim.respawn_ticks = Some(ticks(room.config.timing.respawn) as u16);
        room.sim.drain_events();
        room.adopt_settings();
        if room.config.attract {
            room.lineup_due = false;
            room.place_lineup();
        }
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
    /// People, including those who only watch.
    pub fn human_count(&self) -> usize {
        self.members.values().filter(|m| m.bot.is_none()).count()
    }
    /// People who play.
    pub fn player_count(&self) -> usize {
        self.fighters().filter(|m| m.bot.is_none()).count()
    }
    /// Everybody but the spectators.
    fn fighters(&self) -> impl Iterator<Item = &Member> {
        self.members.values().filter(|m| !m.entry.spectator)
    }
    /// Whoever may change room settings, see [`Welcome::host`].
    pub fn host(&self) -> Option<PlayerId> {
        let people = self.members.values().filter(|m| m.bot.is_none());
        let people = people.filter(|m| m.owner || !self.config.owned);
        people.min_by_key(|m| m.seniority).map(|m| m.entry.id)
    }
    /// Whether somebody is one round away from winning the match, or already has.
    pub fn match_nearly_over(&self) -> bool {
        self.phase != Phase::MatchEnd
            && self.points().any(|p| p + 1 >= self.settings.points_to_win.max(2))
    }
    /// Rounds won, by whoever can win any.
    fn points(&self) -> impl Iterator<Item = u8> {
        let alone = self.fighters().filter(|m| m.entry.team.is_none()).map(|m| m.entry.score);
        self.team_scores.iter().copied().chain(alone)
    }
    pub fn roster(&self) -> impl Iterator<Item = &RosterEntry> {
        self.members.values().map(|m| &m.entry)
    }
    /// The public events of the last tick, for observers that are not members (logs, demos).
    pub fn last_events(&self) -> &[GameEvent] {
        &self.recent
    }
    pub fn bot_level(&self, id: PlayerId) -> Option<BotLevel> {
        self.members.get(&id)?.bot.as_ref().map(|b| b.level())
    }
    /// How much work the bots were during the last tick, see [`crate::bots::Arena::work`].
    pub fn thinking(&self) -> u64 {
        self.thinking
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
            objective: self.objective(),
            gadgets: self.sim.gadget_states(),
            crumbles: self.sim.crumble_states(),
            plates: self.sim.plate_states(),
            bricks: self.sim.brick_states(),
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
                private: !self.settings.public,
                max_players: self.settings.max_players,
                points_to_win: self.settings.points_to_win,
                bot_fill: self.settings.bot_fill,
                founded_private: self.config.private,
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
            settings: Box::new(self.settings.clone()),
            setup: self.setup.clone(),
            team_scores: self.team_scores.clone(),
            host: self.host(),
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
        self.admit(Guest { name: name.into(), look, token, spectate: false })
    }

    /// The general form of [`Room::join`].
    pub fn admit(&mut self, guest: Guest) -> Result<PlayerId, JoinError> {
        self.admit_as(guest, false)
    }

    /// [`Room::admit`] for those whose room it is, see [`RoomConfig::owned`].
    pub fn admit_owner(&mut self, guest: Guest) -> Result<PlayerId, JoinError> {
        self.admit_as(guest, true)
    }

    fn admit_as(&mut self, guest: Guest, owner: bool) -> Result<PlayerId, JoinError> {
        let Guest { name, look, token, spectate } = guest;
        let look = look.known();
        if token.is_some_and(|t| self.barred(t)) {
            return Err(JoinError::Barred);
        }
        let token = token.filter(|&t| self.knows(t));
        // Whoever still holds the token makes room, unless there would be none even so.
        let held = token.and_then(|t| self.member_with(t));
        let others = self.members.values().filter(|m| m.bot.is_none() && Some(m.entry.id) != held);
        let rivals = others.filter(|m| m.entry.spectator == spectate).count();
        let max = self.settings.max_players as usize;
        if rivals >= if spectate { MAX_SPECTATORS } else { max } {
            return Err(JoinError::Full);
        }
        if let Some(id) = held {
            self.remove_member(id);
        }
        if !spectate && self.fighters().count() >= max {
            self.remove_one_bot(|_, _| true);
        }
        // The newcomer's Welcome already includes whatever is still pending.
        self.flush_events();
        let returned = token.and_then(|t| self.revive(t, clean_name(&name), look, spectate));
        let id = match returned {
            Some((id, _)) => id,
            None => {
                let role = if spectate { Role::Spectator } else { Role::Player };
                self.add_member(clean_name(&name), look, role)
            }
        };
        self.members.get_mut(&id).expect("just added").owner = owner;
        // Everyone else hears about it; the newcomer gets the Welcome instead, first of all.
        self.flush_events_except(id);
        let welcome = ServerMsg::Welcome(Box::new(self.welcome_for(id)));
        self.members.get_mut(&id).expect("just added").outbox.push(welcome);
        match returned {
            Some((_, missed)) => self.place_returned(id, missed),
            None => {
                let fight = self.may_drop_in();
                self.place_newcomer(id, fight);
            }
        }
        for event in self.vote_events() {
            self.send_private(id, event);
        }
        if std::mem::take(&mut self.lineup_due) {
            self.place_lineup();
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

    /// Whoever comes next finds a fresh room, with the settings it had in the beginning.
    fn start_over(&mut self) {
        self.drop_all_bots();
        self.vote = None;
        self.lineup_due = true;
        self.settings = self.config.initial_settings();
        self.map_bag.clear();
        self.last_map = None;
        self.start_warmup();
    }

    /// Takes somebody out, leaving a ghost if they are human.
    fn remove_member(&mut self, id: PlayerId) -> bool {
        let Some(member) = self.members.remove(&id) else { return false };
        self.sim.remove_blob(id);
        self.emit(GameEvent::PlayerLeft { id });
        self.sync_truce();
        if member.bot.is_none() {
            self.remember(member);
        }
        true
    }

    fn add_member(&mut self, name: String, look: PlayerLook, role: Role) -> PlayerId {
        while self.members.contains_key(&self.next_id) || self.is_ghost(self.next_id) {
            self.next_id = self.next_id.wrapping_add(1);
        }
        let id = self.next_id;
        self.next_id = id.wrapping_add(1);
        let shown = PlayerLook { color: self.free_color(look.color, id), ..look };
        let mut entry = RosterEntry::new(id, self.free_name(&name, id), shown);
        entry.spectator = matches!(role, Role::Spectator);
        let (bot, pin) = match role {
            Role::Player | Role::Spectator => (None, None),
            Role::Bot { bot, pin, placed } => {
                (entry.bot, entry.placed) = (true, placed);
                entry.bot_level = Some(bot.level());
                (Some(bot), pin)
            }
        };
        if !entry.spectator {
            let wanted = pin.filter(|&t| t < self.setup.teams);
            entry.team = wanted.or_else(|| self.neediest_team());
            if let Some(&score) = entry.team.and_then(|t| self.team_scores.get(t as usize)) {
                entry.score = score;
            }
            self.sim.add_blob(id, Stats::for_player(&[], self.setup.mutators));
        }
        self.emit(GameEvent::PlayerJoined(entry.clone()));
        let member = Member {
            entry,
            asked: (name, look),
            // Not from `rng`: what that yields can be observed, and its seed might be known.
            token: RejoinToken(rand::random()),
            spent: None,
            bot,
            pin,
            outbox: vec![],
            inputs: InputQueue::default(),
            last_emote: None,
            last_chat: None,
            vote_after: 0,
            wants: None,
            damage: 0,
            waiting: true,
            pause: None,
            offer: None,
            owed: 0,
            more_picks: 0,
            picks: 0,
            lives: 0,
            seniority: self.joined,
            owner: false,
        };
        self.joined = self.joined.wrapping_add(1);
        self.members.insert(id, member);
        self.sync_truce();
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
                let look = look.known();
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
                let bot_fill = n.min(self.settings.max_players - 1);
                self.apply_settings(RoomSettings { bot_fill, ..self.settings.clone() });
            }
            ClientMsg::Ping { time } => member.outbox.push(ServerMsg::Pong { time, tick }),
            ClientMsg::Leave => self.leave(id),
            ClientMsg::ListRooms { .. } => self.refuse(id, "already in a room"),
            ClientMsg::SetSettings(new) => self.set_settings(id, *new),
            ClientMsg::AddBot { .. }
            | ClientMsg::RemoveBot { .. }
            | ClientMsg::SetBot { .. }
            | ClientMsg::ShuffleTeams
            | ClientMsg::Kick { .. }
                if !host =>
            {
                self.refuse(id, "only the host can do that");
            }
            ClientMsg::AddBot { level, team } => self.host_adds_bot(id, level, team),
            ClientMsg::RemoveBot { id: bot } => self.host_removes_bot(id, bot),
            ClientMsg::SetBot { id: bot, level, team } => {
                self.host_changes_bot(id, bot, level, team);
            }
            ClientMsg::ShuffleTeams => self.shuffle_teams(id),
            ClientMsg::SetTeam { team } => self.choose_team(id, team),
            ClientMsg::SetSpectating(watch) => self.wish_to_spectate(id, watch),
            ClientMsg::Chat(preset) => self.chat(id, preset),
            ClientMsg::Kick { target } => self.kick(id, target),
            ClientMsg::CallVote { target } => self.call_vote(id, target),
            ClientMsg::CastVote { yes } => self.cast_vote(id, yes),
        }
    }

    pub fn refuse(&mut self, id: PlayerId, why: &str) {
        if let Some(m) = self.members.get_mut(&id) {
            m.outbox.push(ServerMsg::Error { code: ErrorCode::BadRequest, message: why.into() });
        }
    }

    /// Takes the reliable messages waiting for `id`, oldest first.
    pub fn drain_outbox(&mut self, id: PlayerId) -> Vec<ServerMsg> {
        self.members.get_mut(&id).map(|m| std::mem::take(&mut m.outbox)).unwrap_or_default()
    }

    /// Takes in what the sim has reported.
    fn absorb(&mut self) {
        for mut event in self.sim.drain_events() {
            self.amend(&mut event);
            self.pending.push(event.clone());
            self.on_event(&event);
        }
    }

    /// Queues an event for everybody, after anything the sim has reported so far.
    fn emit(&mut self, event: GameEvent) {
        self.absorb();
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
        self.absorb();
        let host = self.host();
        if let Some(id) = host.filter(|_| host != self.shown_host) {
            self.pending.push(GameEvent::HostChanged { id });
        }
        self.shown_host = host;
        if self.pending.is_empty() {
            return;
        }
        self.recent.extend_from_slice(&self.pending);
        let batch = EventBatch { tick: self.sim.tick(), events: std::mem::take(&mut self.pending) };
        let humans = self.members.iter_mut().filter(|(_, m)| m.bot.is_none());
        for (_, member) in humans.filter(|&(&id, _)| Some(id) != except) {
            member.queue(batch.clone());
        }
    }

    /// Queues an event for one member only (e.g. [`GameEvent::CardOffered`]).
    fn send_private(&mut self, id: PlayerId, event: GameEvent) {
        // Keep the overall order: everything pending happened earlier.
        self.flush_events();
        let tick = self.sim.tick();
        if let Some(m) = self.members.get_mut(&id).filter(|m| m.bot.is_none()) {
            m.queue(EventBatch { tick, events: vec![event] });
        }
    }

    /// Starts over with members whose transport has not collected anything for a long time.
    fn resync_silent(&mut self) {
        let silent = |m: &Member| m.outbox.len() > MAX_OUTBOX;
        let ids: Vec<PlayerId> =
            self.members.iter().filter(|(_, m)| silent(m)).map(|(&id, _)| id).collect();
        for id in ids {
            let mut fresh = vec![ServerMsg::Welcome(Box::new(self.welcome_for(id)))];
            let events: Vec<GameEvent> =
                self.offer_event(id).into_iter().chain(self.vote_events()).collect();
            if !events.is_empty() {
                fresh.push(ServerMsg::Events(EventBatch { tick: self.sim.tick(), events }));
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
        self.update_stats(id);
        self.emit(GameEvent::CardPicked { id, card, auto });
    }
}

/// [`sanitize_name`], also without invisible and direction-changing characters.
fn clean_name(name: &str) -> String {
    sanitize_name(&name.chars().filter(|&c| !invisible(c)).collect::<String>())
}
