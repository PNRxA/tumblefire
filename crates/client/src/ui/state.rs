//! What the HUD, card pick and match end screens show, derived from protocol events. Free of
//! Godot types. Tolerates events in any order within a batch, and joining at any moment.

use super::social::Social;
use std::collections::{BTreeMap, VecDeque};
use tumblefire_core::TICK_RATE;
use tumblefire_core::cards::CardId;
use tumblefire_core::protocol::*;

const FEED_LIFE: f64 = 6.0;
const FEED_MAX: usize = 6;
const TOAST_LIFE: f64 = 4.5;
const TOAST_MAX: usize = 5;
/// The last knock-out of a round gets a moment to itself (slow motion, close-up) before the result
/// is announced.
const FINALE_SECONDS: f64 = 0.85;
pub const REVEAL_LIFE: f64 = 2.6;
/// How long to believe in an offer that time has run out for, or that the server may have
/// resolved without us noticing.
const OFFER_PATIENCE: f64 = 2.0;
/// If the room does not react to a choice within this time, let the player choose again.
const PICK_PATIENCE: f64 = 3.0;

pub type Roster = BTreeMap<PlayerId, RosterEntry>;

/// Enough to show somebody, even after they left.
#[derive(Clone, Debug, PartialEq)]
pub struct Who {
    pub id: PlayerId,
    pub name: String,
    pub look: PlayerLook,
    pub team: Option<u8>,
}

impl From<&RosterEntry> for Who {
    fn from(r: &RosterEntry) -> Self {
        Self { id: r.id, name: r.name.clone(), look: r.look, team: r.team }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Kill {
    /// `None` when nobody else is to blame.
    pub killer: Option<Who>,
    pub victim: Who,
    pub cause: DamageKind,
    pub age: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Join,
    Leave,
    Info,
    Cards,
    /// Cheated death.
    Life,
    /// About the rules.
    Rules,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    pub kind: ToastKind,
    pub who: Option<Who>,
    pub text: String,
    pub age: f64,
    pub life: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BannerKind {
    /// During the countdown; the digits come from `phase_left`.
    Round,
    Tumble,
    RoundWon {
        who: Who,
        match_point: bool,
    },
    TeamWon {
        team: u8,
        /// Somebody here is in it.
        ours: bool,
        match_point: bool,
    },
    Draw,
    SuddenDeath,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Banner {
    pub kind: BannerKind,
    /// Negative while it is still waiting for its moment.
    pub age: f64,
    pub life: f64,
}

/// Cards for you to choose from.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub offer: CardOffer,
    /// Seconds.
    pub total: f64,
    pub left: f64,
    pub age: f64,
    /// What you chose, and how long ago.
    pub chosen: Option<(u8, f64)>,
    /// For how long it may already have been resolved.
    pub doubt: Option<f64>,
}

/// Someone who gets a card this time.
#[derive(Clone, Debug, PartialEq)]
pub struct Picker {
    pub id: PlayerId,
    /// The card, whether time ran out, and how long ago.
    pub picked: Option<(CardId, bool, f64)>,
}

/// Somebody just got a card.
#[derive(Clone, Debug, PartialEq)]
pub struct Reveal {
    pub id: PlayerId,
    pub card: CardId,
    pub age: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MatchResult {
    pub rows: Vec<(Who, Standing)>,
    /// Best first; empty without teams.
    pub teams: Vec<TeamStanding>,
    /// The host changed the rules: nothing to celebrate.
    pub cut_short: bool,
    pub age: f64,
}

/// One of the people on this machine, and what concerns only them.
#[derive(Clone, Debug, PartialEq)]
pub struct Local {
    /// Their seat on the couch.
    pub slot: usize,
    pub id: PlayerId,
    pub offer: Option<Offer>,
    /// Which card they are looking at, if they choose with buttons.
    pub cursor: Option<usize>,
    /// Joined mid-round and has not been in the arena yet.
    never_spawned: bool,
    /// Catch-up cards still to come, as far as the player has been told.
    catch_up_known: u8,
    /// Died, but will be back soon: how many seconds are left.
    respawning: Option<f64>,
    /// Has asked to watch (or to play), which will happen after this round, unless the room says
    /// no: see [`HudState::refused`].
    pub changing: Option<bool>,
}

impl Local {
    fn new(slot: usize, id: PlayerId) -> Self {
        Self {
            slot,
            id,
            offer: None,
            cursor: None,
            never_spawned: true,
            catch_up_known: 0,
            respawning: None,
            changing: None,
        }
    }
    /// Seconds until they are back, if they have been knocked out for a moment only.
    pub fn respawning(&self) -> Option<f64> {
        self.respawning.filter(|s| *s > 0.0)
    }
}

pub struct HudState {
    /// In the order of their seats.
    pub locals: Vec<Local>,
    pub host: Option<PlayerId>,
    pub room: RoomInfo,
    /// Name of the current map.
    pub map: String,
    pub roster: Roster,
    /// People who left, as far as we saw it. They have the same id if they return.
    gone: BTreeMap<PlayerId, String>,
    pub phase: PhaseInfo,
    /// Seconds until the phase times out.
    pub phase_left: Option<f64>,
    pub banner: Option<Banner>,
    pub feed: VecDeque<Kill>,
    pub toasts: VecDeque<Toast>,
    /// Damage dealt this match, as far as we saw it.
    pub damage: BTreeMap<PlayerId, u32>,
    pub pickers: Vec<Picker>,
    pub reveals: Vec<Reveal>,
    pub result: Option<MatchResult>,
    pub sudden_death: bool,
    /// Who won the round that just ended.
    pub round_winner: Option<Side>,
    /// What the host has set, which may be for later.
    pub settings: RoomSettings,
    /// The rules in force.
    pub setup: RoundSetup,
    /// Rounds won, without teams empty.
    pub team_scores: Vec<u8>,
    pub objective: Objective,
    /// The last time the bomb changed hands, or the hill, and how long ago.
    pub passed: Option<(Option<PlayerId>, PlayerId, f64)>,
    pub taken: Option<(Option<Side>, f64)>,
    /// The longest fuse seen on this bomb.
    pub fuse_total: u16,
    pub social: Social,
    /// Newest known state per player.
    pub states: BTreeMap<PlayerId, PlayerState>,
    /// For the audio system; taken once per frame.
    pub sounds: Vec<&'static str>,
}

impl HudState {
    pub fn new(slot: usize, w: &Welcome) -> Self {
        let mut s = Self {
            locals: vec![Local::new(slot, w.you)],
            host: w.host,
            room: w.room.clone(),
            map: w.map.def.name.clone(),
            roster: w.roster.iter().map(|r| (r.id, r.clone())).collect(),
            gone: BTreeMap::new(),
            phase: w.phase,
            phase_left: seconds(w.phase.ticks_left),
            banner: None,
            feed: VecDeque::new(),
            toasts: VecDeque::new(),
            damage: BTreeMap::new(),
            pickers: vec![],
            reveals: vec![],
            result: None,
            sudden_death: false,
            round_winner: None,
            settings: (*w.settings).clone(),
            setup: w.setup.clone(),
            team_scores: w.team_scores.clone(),
            objective: Objective::None,
            passed: None,
            taken: None,
            fuse_total: 0,
            social: Social::default(),
            states: BTreeMap::new(),
            sounds: vec![],
        };
        s.copy_settings();
        if s.phase.phase == Phase::Countdown {
            s.show(BannerKind::Round, f64::INFINITY);
        }
        s
    }

    /// The state after a repeated `Welcome` (the server sends one when it had to drop messages for
    /// us). Keeps what a `Welcome` does not tell.
    pub fn resync(&mut self, w: &Welcome) {
        let mut fresh = Self::new(0, w);
        fresh.locals = std::mem::take(&mut self.locals);
        fresh.damage = std::mem::take(&mut self.damage);
        fresh.toasts = std::mem::take(&mut self.toasts);
        fresh.feed = std::mem::take(&mut self.feed);
        fresh.states = std::mem::take(&mut self.states);
        fresh.gone = std::mem::take(&mut self.gone);
        fresh.social = std::mem::take(&mut self.social);
        fresh.introduce();
        if fresh.phase.phase == self.phase.phase && fresh.phase.round == self.phase.round {
            fresh.banner = self.banner.take();
            fresh.result = self.result.take();
            fresh.pickers = std::mem::take(&mut self.pickers);
            fresh.doubt(w.you);
        } else {
            fresh.locals.iter_mut().for_each(|l| l.offer = None);
        }
        *self = fresh;
    }

    /// The server had to drop messages for somebody. It repeats their offer if that still stands.
    pub fn doubt(&mut self, id: PlayerId) {
        let local = self.locals.iter_mut().find(|l| l.id == id);
        if let Some(o) = local.and_then(|l| l.offer.as_mut()) {
            o.doubt.get_or_insert(0.0);
        }
    }

    // ---------------------------------------------------------------- queries

    /// Whether several people play on this machine.
    pub fn couch(&self) -> bool {
        self.locals.len() > 1
    }
    pub fn is_local(&self, id: PlayerId) -> bool {
        self.locals.iter().any(|l| l.id == id)
    }
    /// The only local player, if that is so.
    pub fn is_you(&self, id: PlayerId) -> bool {
        !self.couch() && self.is_local(id)
    }
    pub fn local(&self, slot: usize) -> Option<&Local> {
        self.locals.iter().find(|l| l.slot == slot)
    }
    fn local_mut(&mut self, slot: usize) -> Option<&mut Local> {
        self.locals.iter_mut().find(|l| l.slot == slot)
    }
    /// What the room has about somebody here, or about the first one.
    pub fn me(&self, slot: Option<usize>) -> Option<&RosterEntry> {
        let local = slot.and_then(|s| self.local(s)).or(self.locals.first())?;
        self.roster.get(&local.id)
    }
    /// The local player who may change the settings of the room, if it is one.
    pub fn hosting(&self) -> Option<usize> {
        self.locals.iter().find(|l| Some(l.id) == self.host).map(|l| l.slot)
    }
    pub fn alive(&self, id: PlayerId) -> bool {
        self.states.get(&id).is_some_and(PlayerState::alive)
    }
    /// One round away from winning the match.
    pub fn match_point(&self, r: &RosterEntry) -> bool {
        let goal = self.settings.points_to_win;
        // In a match of a single round, it would be everybody all the time.
        self.phase.round > 0 && goal > 1 && !r.spectator && r.score + 1 >= goal
    }
    /// Those who play. Best first; ties in roster order. With teams, those of one team are next
    /// to each other.
    pub fn ranked(&self) -> Vec<&RosterEntry> {
        let mut all: Vec<_> = self.players().collect();
        let team = |r: &RosterEntry| r.team.filter(|_| self.setup.teams > 0);
        all.sort_by_key(|r| (std::cmp::Reverse(r.score), team(r), std::cmp::Reverse(r.kills)));
        all
    }
    pub fn players(&self) -> impl Iterator<Item = &RosterEntry> {
        self.roster.values().filter(|r| !r.spectator)
    }
    pub fn spectators(&self) -> impl Iterator<Item = &RosterEntry> {
        self.roster.values().filter(|r| r.spectator)
    }
    /// Whether nobody here plays, though we are in the room.
    pub fn watching(&self) -> bool {
        let mut here = self.locals.iter().filter_map(|l| self.roster.get(&l.id)).peekable();
        here.peek().is_some() && here.all(|r| r.spectator)
    }
    /// Whether somebody here is on that side.
    pub fn is_ours(&self, side: Side) -> bool {
        self.locals.iter().filter_map(|l| self.roster.get(&l.id)).any(|r| r.side() == side)
    }
    /// Teams in the order of their scores, best first, with those scores.
    pub fn teams(&self) -> Vec<(u8, u8)> {
        let mut all: Vec<_> = (0..).zip(self.team_scores.iter().copied()).collect();
        all.sort_by_key(|t| std::cmp::Reverse(t.1));
        all
    }
    /// Whether people may change teams now.
    pub fn may_change_team(&self) -> bool {
        self.settings.teams > 0 && !matches!(self.phase.phase, Phase::Countdown | Phase::Playing)
    }
    /// Whether the host can put people out by themselves; otherwise it takes a vote.
    pub fn can_kick(&self) -> bool {
        self.settings.host_kicks(self.room.founded_private)
    }
    /// Whether somebody here is among those who watch.
    pub fn spectates(&self, slot: usize) -> bool {
        self.me(Some(slot)).is_some_and(|r| r.spectator)
    }
    /// The match is on hold: everybody else is gone, but somebody may come back.
    pub fn on_hold(&self) -> Option<Vec<&str>> {
        let hold = self.phase.phase == Phase::Warmup && self.phase.round > 0;
        hold.then(|| self.gone.values().map(String::as_str).collect())
    }
    /// How much of the current bomb's fuse is left, 0 to 1, and who has it.
    pub fn bomb(&self) -> Option<(PlayerId, f32, f32)> {
        let Objective::Bomb { carrier: Some(id), fuse } = self.objective else { return None };
        let total = self.fuse_total.max(fuse).max(1);
        Some((id, fuse as f32 / total as f32, fuse as f32 / TICK_RATE as f32))
    }
    pub fn lives(&self, id: PlayerId) -> Option<u8> {
        let Objective::Lives(lives) = &self.objective else {
            // Until the first word about it, at the start of a round.
            let soon = self.setup.mode == Mode::Stock && self.phase.phase == Phase::Countdown;
            return soon.then_some(self.setup.lives);
        };
        lives.iter().find(|l| l.0 == id).map(|l| l.1)
    }
    /// Seconds a side has held the hill.
    pub fn held(&self, side: Side) -> f32 {
        let Objective::Hill { held, .. } = &self.objective else { return 0.0 };
        held.iter().find(|h| h.0 == side).map_or(0.0, |h| h.1 as f32 / TICK_RATE as f32)
    }
    fn is_full(&self, l: &Local) -> bool {
        let between = self.phase.phase == Phase::CardPick;
        l.offer.as_ref().is_some_and(|o| !o.offer.catch_up || between)
    }
    /// Whether somebody's offer deserves the whole screen: nobody is fighting.
    pub fn picking_fullscreen(&self) -> bool {
        self.locals.iter().any(|l| self.is_full(l))
    }
    /// Whether this player is busy with that.
    pub fn is_picking(&self, slot: usize) -> bool {
        self.local(slot).is_some_and(|l| self.is_full(l))
    }
    /// Local players who choose a card between rounds, or have just done so.
    pub fn local_pickers(&self) -> Vec<&Local> {
        let listed = |l: &&Local| self.pickers.iter().any(|p| p.id == l.id);
        self.locals.iter().filter(|l| self.is_full(l) || listed(l)).collect()
    }
    /// Whether somebody here other than this player still has to choose.
    pub fn others_pick(&self, slot: usize) -> bool {
        self.locals.iter().any(|l| l.slot != slot && self.is_full(l))
    }
    /// Whether to show who is still choosing (nobody here is).
    pub fn waiting_for_picks(&self) -> bool {
        self.phase.phase == Phase::CardPick
            && self.locals.iter().all(|l| l.offer.is_none())
            && !self.pickers.is_empty()
    }

    /// Why somebody is not in the arena, if they should be told.
    pub fn sidelined(&self, local: &Local) -> Option<&'static str> {
        if self.roster.get(&local.id).is_some_and(|r| r.spectator) {
            return None; // There is a sign for that.
        }
        let fighting = matches!(self.phase.phase, Phase::Playing | Phase::Warmup);
        if !fighting || self.states.is_empty() || self.alive(local.id) {
            return None;
        }
        Some(if local.never_spawned {
            "You'll drop in next round"
        } else if local.respawning.is_some() {
            "Respawning..."
        } else {
            "Out until next round"
        })
    }

    // ---------------------------------------------------------------- input

    /// Who plays here, by seat.
    pub fn set_locals(&mut self, list: impl Iterator<Item = (usize, PlayerId)>) {
        let mut before = std::mem::take(&mut self.locals);
        self.locals = list
            .map(|(slot, id)| match before.iter().position(|l| l.slot == slot && l.id == id) {
                Some(i) => before.swap_remove(i),
                None => Local::new(slot, id),
            })
            .collect();
    }

    /// Looks at the next card, or the one before.
    pub fn steer(&mut self, slot: usize, by: i32) {
        let Some(l) = self.local_mut(slot) else { return };
        let Some(o) = l.offer.as_ref().filter(|o| o.chosen.is_none()) else { return };
        let n = o.offer.cards.len() as i32;
        // Nothing is selected at first, so that jumping does not pick a card.
        let next = l.cursor.map_or(if by < 0 { 0 } else { n - 1 }, |c| c as i32 + by);
        let next = next.clamp(0, n - 1) as usize;
        if l.cursor.replace(next) != Some(next) {
            self.sounds.push("card_hover");
        }
    }
    /// Looks at a certain card.
    pub fn point_at(&mut self, slot: usize, index: Option<usize>) {
        if let Some(l) = self.local_mut(slot)
            && index.is_some()
            && l.cursor != index
        {
            l.cursor = index;
            self.sounds.push("card_hover");
        }
    }
    /// Takes the one being looked at.
    pub fn accept(&mut self, slot: usize) -> Option<ClientMsg> {
        match self.local(slot)?.cursor {
            Some(i) => self.choose(slot, i),
            None => {
                let n = self.local(slot)?.offer.as_ref()?.offer.cards.len();
                self.point_at(slot, Some(n / 2));
                None
            }
        }
    }

    /// Somebody chose a card. Returns the message to send, if that was a valid choice.
    pub fn choose(&mut self, slot: usize, index: usize) -> Option<ClientMsg> {
        let o = self.local_mut(slot)?.offer.as_mut()?;
        if o.chosen.is_some() || index >= o.offer.cards.len() {
            return None;
        }
        o.chosen = Some((index as u8, 0.0));
        let msg = ClientMsg::PickCard { offer_id: o.offer.offer_id, index: index as u8 };
        let rare = tumblefire_core::cards::get(o.offer.cards[index])
            .is_some_and(|c| c.rarity == tumblefire_core::cards::Rarity::Rare);
        self.sounds.push(if rare { "card_pick_rare" } else { "card_pick" });
        Some(msg)
    }

    /// Passes time.
    pub fn update(&mut self, dt: f64) {
        for left in self.phase_left.iter_mut() {
            *left = (*left - dt).max(0.0);
        }
        self.social.update(dt);
        for age in [self.passed.as_mut().map(|p| &mut p.2), self.taken.as_mut().map(|t| &mut t.1)]
            .into_iter()
            .flatten()
        {
            *age += dt;
        }
        for left in self.locals.iter_mut().filter_map(|l| l.respawning.as_mut()) {
            *left = (*left - dt).max(0.0);
        }
        if let Some(b) = &mut self.banner {
            let waiting = b.age < 0.0;
            b.age += dt;
            if waiting && b.age >= 0.0 {
                let watching =
                    self.locals.iter().all(|l| self.roster.get(&l.id).is_some_and(|r| r.spectator));
                match &b.kind {
                    // Good news for somebody.
                    BannerKind::RoundWon { .. } | BannerKind::TeamWon { .. } if watching => {
                        self.sounds.push("round_win");
                    }
                    BannerKind::RoundWon { who, .. }
                        if self.locals.iter().any(|l| l.id == who.id) =>
                    {
                        self.sounds.push("round_win");
                    }
                    BannerKind::TeamWon { ours: true, .. } => self.sounds.push("round_win"),
                    BannerKind::RoundWon { .. } | BannerKind::TeamWon { .. } | BannerKind::Draw => {
                        self.sounds.push("round_lose");
                    }
                    _ => {}
                }
            }
        }
        self.banner = self.banner.take().filter(|b| b.age < b.life);
        self.feed.iter_mut().for_each(|k| k.age += dt);
        self.feed.retain(|k| k.age < FEED_LIFE);
        self.toasts.iter_mut().for_each(|t| t.age += dt);
        self.toasts.retain(|t| t.age < t.life);
        self.reveals.iter_mut().for_each(|r| r.age += dt);
        self.reveals.retain(|r| r.age < REVEAL_LIFE);
        for (_, _, age) in self.pickers.iter_mut().filter_map(|p| p.picked.as_mut()) {
            *age += dt;
        }
        if let Some(r) = &mut self.result {
            r.age += dt;
        }
        for o in self.locals.iter_mut().filter_map(|l| l.offer.as_mut()) {
            o.age += dt;
            o.left = (o.left - dt).max(0.0);
            if o.left == 0.0 {
                o.doubt.get_or_insert(0.0);
            }
            if let Some(age) = &mut o.doubt {
                *age += dt;
            }
            if let Some((_, age)) = &mut o.chosen {
                *age += dt;
                if *age > PICK_PATIENCE {
                    o.chosen = None;
                }
            }
        }
        for l in &mut self.locals {
            let gone = |o: &Offer| o.doubt.is_some_and(|age| age > OFFER_PATIENCE);
            l.offer = l.offer.take().filter(|o| !gone(o));
        }
    }

    /// The newest snapshot: corrects timers, and covers for events from before we joined.
    pub fn observe(&mut self, s: &Snapshot) {
        if s.phase.phase == self.phase.phase && s.phase.round == self.phase.round {
            let actual = seconds(s.phase.ticks_left);
            let off = match (self.phase_left, actual) {
                (Some(a), Some(b)) => (a - b).abs() > 0.4,
                (a, b) => a.is_some() != b.is_some(),
            };
            if off {
                self.phase_left = actual;
            }
        }
        if !s.closing.is_zero() {
            self.sudden_death = true;
        }
        if let Objective::Bomb { carrier, fuse } = s.objective {
            // Between two bombs, `fuse` is the time until the next one.
            self.fuse_total = if carrier.is_some() { self.fuse_total.max(fuse) } else { 0 };
        }
        self.objective = s.objective.clone();
    }

    /// Player states at the moment being shown.
    pub fn set_states(&mut self, states: impl Iterator<Item = PlayerState>) {
        self.states = states.map(|p| (p.id, p)).collect();
        for l in &mut self.locals {
            if self.states.get(&l.id).is_some_and(PlayerState::alive) {
                (l.never_spawned, l.respawning) = (false, None);
            }
        }
    }

    // ---------------------------------------------------------------- events

    pub fn who(&self, id: PlayerId) -> Who {
        self.roster.get(&id).map_or_else(
            || Who { id, name: "Somebody".into(), look: PlayerLook::default(), team: None },
            Who::from,
        )
    }

    fn show(&mut self, kind: BannerKind, life: f64) {
        self.banner = Some(Banner { kind, age: 0.0, life });
    }

    pub fn toast(&mut self, kind: ToastKind, who: Option<Who>, text: impl Into<String>) {
        if self.toasts.len() >= TOAST_MAX {
            self.toasts.pop_front();
        }
        self.toasts.push_back(Toast { kind, who, text: text.into(), age: 0.0, life: TOAST_LIFE });
    }

    pub fn apply(&mut self, event: &GameEvent) {
        match event {
            GameEvent::PlayerJoined(r) => {
                self.roster.insert(r.id, r.clone());
                // Ids are used again eventually, by somebody else.
                let back = self.gone.remove(&r.id).is_some_and(|name| name == r.name);
                self.social.meet(r.id, &r.name);
                let text = if back { "is back" } else { "joined" };
                self.toast(ToastKind::Join, Some(r.into()), text);
                self.sounds.push("player_join");
            }
            GameEvent::PlayerLeft { id } => {
                let who = self.who(*id);
                if let Some(r) = self.roster.remove(id) {
                    if !r.bot {
                        self.gone.insert(*id, r.name);
                    }
                    self.toast(ToastKind::Leave, Some(who), "left");
                    self.sounds.push("player_leave");
                }
                self.pickers.retain(|p| p.id != *id);
                self.reveals.retain(|r| r.id != *id);
                self.damage.remove(id);
            }
            GameEvent::RosterUpdated(r) => self.roster_updated(r),
            GameEvent::HostChanged { id } => {
                if self.host.replace(*id) != Some(*id) && self.roster.len() > 1 {
                    let text = if self.is_you(*id) { "You host now" } else { "hosts now" };
                    let who = (!self.is_you(*id)).then(|| self.who(*id));
                    self.toast(ToastKind::Info, who, text);
                }
            }
            GameEvent::BotFillChanged(n) => {
                (self.room.bot_fill, self.settings.bot_fill) = (*n, *n);
            }
            GameEvent::SettingsChanged(s) => {
                let news = super::rules::difference(&self.settings, s);
                self.settings = (**s).clone();
                self.copy_settings();
                if let Some(text) = news {
                    self.toast(ToastKind::Rules, None, text);
                }
            }
            GameEvent::RoundSetup(s) => {
                self.setup = (**s).clone();
                self.team_scores.resize(s.teams as usize, 0);
                (self.passed, self.taken) = (None, None);
                self.objective = Objective::None;
            }
            GameEvent::CardsDealt { reason, gained } => {
                // The roster knows already; this is for show.
                let name = super::cards::card_name;
                let mine = gained.iter().find(|g| self.is_local(g.0) && !self.couch());
                let text = match (reason, gained.first(), mine) {
                    (DealReason::HeadStart, ..) => "Head start: random cards for all".into(),
                    (DealReason::SameForAll, Some(g), _) => format!("For everybody: {}", name(g.1)),
                    (DealReason::Musical, _, Some(g)) => format!("Passed on to you: {}", name(g.1)),
                    (DealReason::Musical, ..) => "Everybody passes a card on".into(),
                    (DealReason::SameForAll, None, _) => return,
                };
                self.toast(ToastKind::Cards, None, text);
                // Three at once per player would be too much to look at.
                if *reason != DealReason::HeadStart {
                    for &(id, card) in gained {
                        self.reveals.retain(|r| r.id != id);
                        self.reveals.push(Reveal { id, card, age: 0.0 });
                    }
                }
            }
            GameEvent::BombPassed { from, to, fuse } => {
                self.passed = Some((*from, *to, 0.0));
                if from.is_none() {
                    self.fuse_total = *fuse;
                }
            }
            GameEvent::BombGone { .. } => self.passed = None,
            GameEvent::HillTaken { by, .. } => self.taken = Some((*by, 0.0)),
            GameEvent::Chat { id, preset } => {
                self.social.say(self.who(*id), *preset);
            }
            GameEvent::VoteStarted { by, target, ticks_left } => {
                let seat = self.locals.iter().find(|l| l.id == *by).map(|l| l.slot);
                self.social.vote_started(self.who(*by), self.who(*target), *ticks_left, seat);
                self.sounds.push("player_join");
            }
            GameEvent::VoteProgress { yes, no, needed } => {
                self.social.vote_progress(*yes, *no, *needed);
            }
            GameEvent::VoteEnded { target, result } => {
                let text = self.social.vote_ended(self.who(*target), *result);
                self.toast(ToastKind::Info, None, text);
            }
            GameEvent::PhaseChanged(phase) => self.phase_changed(*phase),
            GameEvent::MapChanged(map) => self.map = map.def.name.clone(),
            GameEvent::RoundEnded { winner, scores, team, team_scores } => {
                self.team_scores = team_scores.clone();
                let side = team.map(Side::Team).or(winner.map(Side::Player));
                self.round_ended(side, scores);
            }
            GameEvent::PicksStarted { pickers } => {
                // A repeated list only has those still choosing: remember who is done.
                self.pickers.retain(|p| p.picked.is_some() && !pickers.contains(&p.id));
                self.pickers.extend(pickers.iter().map(|&id| Picker { id, picked: None }));
            }
            GameEvent::CardPicked { id, card, auto } => self.card_picked(*id, *card, *auto),
            GameEvent::SuddenDeath => {
                self.sudden_death = true;
                self.show(BannerKind::SuddenDeath, 2.6);
            }
            GameEvent::MatchEnded { standings, teams, cut_short } => {
                let rows = standings.iter().map(|s| (self.who(s.id), *s)).collect();
                let (teams, cut_short) = (teams.clone(), *cut_short);
                self.result = Some(MatchResult { rows, teams, cut_short, age: 0.0 });
                self.banner = None;
                for s in standings {
                    if let Some(r) = self.roster.get_mut(&s.id) {
                        (r.score, r.kills, r.deaths) = (s.score, s.kills, s.deaths);
                    }
                }
                // No more picks this match. The fanfare is music, see `cues`.
                self.locals.iter_mut().for_each(|l| l.offer = None);
            }
            GameEvent::MatchReset => {
                for r in self.roster.values_mut() {
                    (r.score, r.kills, r.deaths) = (0, 0, 0);
                    r.cards.clear();
                }
                self.damage.clear();
                self.team_scores.iter_mut().for_each(|s| *s = 0);
                self.result = None;
                for l in &mut self.locals {
                    (l.offer, l.catch_up_known) = (None, 0);
                }
                self.pickers.clear();
                self.reveals.clear();
            }
            GameEvent::Damaged { id, source: Some(source), amount, .. } if source != id => {
                *self.damage.entry(*source).or_default() += *amount as u32;
            }
            GameEvent::Revived { id, .. } => {
                self.toast(ToastKind::Life, Some(self.who(*id)), "used a spare life");
            }
            GameEvent::Died { id, killer, cause, respawn_ticks, .. } => {
                if self.feed.len() >= FEED_MAX {
                    self.feed.pop_front();
                }
                self.feed.push_back(Kill {
                    killer: killer.filter(|k| k != id).map(|k| self.who(k)),
                    victim: self.who(*id),
                    cause: *cause,
                    age: 0.0,
                });
                if let Some(l) = self.locals.iter_mut().find(|l| l.id == *id) {
                    (l.never_spawned, l.respawning) = (false, seconds(*respawn_ticks));
                }
            }
            _ => {}
        }
    }

    /// Something only one of the people here has been told.
    pub fn apply_private(&mut self, slot: usize, event: &GameEvent) {
        let GameEvent::CardOffered(offer) = event else { return };
        let (phase, couch) = (self.phase.phase, self.couch());
        let left = seconds(Some(offer.ticks_left)).expect("given");
        let Some(local) = self.local_mut(slot) else { return };
        if let Some(o) = &mut local.offer
            && o.offer.offer_id == offer.offer_id
        {
            (o.left, o.doubt) = (left, None); // a repeat
            return;
        }
        let mut news = None;
        if offer.catch_up {
            // Offers come one by one; one announcement is enough.
            let n = offer.more.saturating_add(1);
            if n > local.catch_up_known && phase != Phase::CardPick {
                let s = if n == 1 { "" } else { "s" };
                news = Some((local.id, format!("{n} catch-up card{s} for you!")));
            }
            local.catch_up_known = offer.more;
        }
        let new =
            Offer { offer: offer.clone(), total: left, left, age: 0.0, chosen: None, doubt: None };
        (local.offer, local.cursor) = (Some(new), None);
        if let Some((id, text)) = news {
            // They may not have been introduced yet.
            let who = self.roster.get(&id).map(Who::from).unwrap_or_else(|| Who {
                id,
                name: format!("Player {}", slot + 1),
                look: PlayerLook::default(),
                team: None,
            });
            let who = couch.then_some(who);
            self.toast(ToastKind::Cards, who, text);
        }
        self.sounds.push("card_reveal");
    }

    fn phase_changed(&mut self, phase: PhaseInfo) {
        self.phase = phase;
        if !matches!(phase.phase, Phase::Playing | Phase::RoundEnd) {
            (self.objective, self.passed, self.taken) = (Objective::None, None, None);
        }
        self.phase_left = seconds(phase.ticks_left);
        if !matches!(phase.phase, Phase::Playing) {
            self.sudden_death = false;
        }
        if phase.phase != Phase::MatchEnd {
            self.result = None;
        }
        if phase.phase == Phase::RoundEnd {
            self.pickers.clear();
        }
        if matches!(phase.phase, Phase::Countdown | Phase::Playing | Phase::Warmup) {
            // Picks are over, whatever we heard of them. Catch-up offers stay.
            self.pickers.clear();
            for l in &mut self.locals {
                l.offer = l.offer.take().filter(|o| o.offer.catch_up);
            }
            self.round_winner = None;
        }
        match phase.phase {
            Phase::Countdown => {
                self.feed.clear();
                self.show(BannerKind::Round, f64::INFINITY);
            }
            Phase::Playing => self.show(BannerKind::Tumble, 0.9),
            // Offers that were a small matter so far now get the whole screen, and time to get
            // used to that.
            Phase::CardPick => {
                self.banner = None;
                for o in self.locals.iter_mut().filter_map(|l| l.offer.as_mut()) {
                    o.age = 0.0;
                }
            }
            // The result may already have arrived, if it came first in the batch.
            Phase::RoundEnd => {}
            _ => self.banner = None,
        }
    }

    /// Somebody's place, team or name has changed.
    fn roster_updated(&mut self, new: &RosterEntry) {
        let old = self.roster.insert(new.id, new.clone());
        let local = self.locals.iter_mut().find(|l| l.id == new.id);
        let mine = local.map(|l| l.changing = l.changing.filter(|&w| w != new.spectator)).is_some();
        // Another name does not make them somebody else.
        if let Some(name) = self.social.muted.get_mut(&new.id) {
            name.clone_from(&new.name);
        }
        let Some(old) = old else { return };
        if old.spectator != new.spectator {
            let text = if new.spectator { "is watching now" } else { "joins the game" };
            self.toast(ToastKind::Join, Some(new.into()), text);
        } else if mine
            && old.team != new.team
            && let Some(t) = new.team
        {
            let who = (!self.is_you(new.id)).then(|| new.into());
            let text = format!("Team {}", super::teams::team(t).name);
            self.toast(ToastKind::Rules, who, text);
        }
    }

    /// Somebody here wants to watch, or to play again.
    pub fn wish(&mut self, slot: usize, watch: bool) {
        let now = self.spectates(slot);
        if let Some(l) = self.local_mut(slot) {
            l.changing = (watch != now).then_some(watch);
        }
    }
    /// The room did not do what somebody here asked for. It does not say what that was, but if
    /// they were waiting to watch or to play, they are better off asking again than waiting for
    /// something that never comes.
    pub fn refused(&mut self, slot: usize) {
        if let Some(l) = self.local_mut(slot) {
            l.changing = None;
        }
    }
    /// How a room is whose time stands still.
    pub fn look_at(&mut self, settings: RoomSettings, roster: Vec<RosterEntry>) {
        self.settings = settings;
        self.copy_settings();
        self.roster = roster.into_iter().map(|r| (r.id, r)).collect();
        self.introduce();
    }
    /// Brings what we remember about people in line with a new roster.
    fn introduce(&mut self) {
        for l in &mut self.locals {
            let watches = self.roster.get(&l.id).is_some_and(|r| r.spectator);
            l.changing = l.changing.filter(|&w| w != watches);
        }
        self.roster.values().for_each(|r| self.social.meet(r.id, &r.name));
    }
    /// We have been in this room before, and did not want to hear these people.
    pub fn mute(&mut self, muted: BTreeMap<PlayerId, String>) {
        self.social.muted = muted;
        self.introduce();
    }
    /// Who is here to watch, or is going to be, by seat.
    pub fn intentions(&self) -> impl Iterator<Item = (usize, bool)> + '_ {
        self.locals.iter().filter_map(|l| {
            let watches = self.roster.get(&l.id)?.spectator;
            Some((l.slot, l.changing.unwrap_or(watches)))
        })
    }

    /// The copy in `room` is from when we joined.
    fn copy_settings(&mut self) {
        let s = &self.settings;
        (self.room.points_to_win, self.room.bot_fill) = (s.points_to_win, s.bot_fill);
        (self.room.max_players, self.room.private) = (s.max_players, !s.public);
    }

    fn round_ended(&mut self, winner: Option<Side>, scores: &[(PlayerId, u8)]) {
        for (id, score) in scores {
            if let Some(r) = self.roster.get_mut(id) {
                r.score = *score;
            }
        }
        self.round_winner = winner;
        let kind = match winner {
            Some(Side::Player(id)) => {
                let score = self.roster.get(&id).map_or(0, |r| r.score);
                let match_point = score + 1 == self.settings.points_to_win;
                BannerKind::RoundWon { who: self.who(id), match_point }
            }
            Some(side @ Side::Team(team)) => {
                let score = self.team_scores.get(team as usize).copied().unwrap_or(0);
                let match_point = score + 1 == self.settings.points_to_win;
                BannerKind::TeamWon { team, ours: self.is_ours(side), match_point }
            }
            None => BannerKind::Draw,
        };
        self.banner = Some(Banner { kind, age: -FINALE_SECONDS, life: 4.0 });
    }

    fn card_picked(&mut self, id: PlayerId, card: CardId, auto: bool) {
        if let Some(r) = self.roster.get_mut(&id) {
            r.cards.push(card);
        }
        if let Some(p) = self.pickers.iter_mut().find(|p| p.id == id && p.picked.is_none()) {
            p.picked = Some((card, auto, 0.0));
        }
        self.reveals.retain(|r| r.id != id);
        self.reveals.push(Reveal { id, card, age: 0.0 });
        if let Some(l) = self.locals.iter_mut().find(|l| l.id == id) {
            // The next offer may have overtaken this news: only drop an offer it answers.
            let answered = |o: &Offer| o.chosen.is_some() || o.offer.cards.contains(&card);
            l.offer = l.offer.take().filter(|o| !answered(o));
        } else {
            self.sounds.push("card_hover");
        }
    }
}

fn seconds(t: Option<u16>) -> Option<f64> {
    t.map(|t| t as f64 / TICK_RATE as f64)
}

/// Card ids with how many times each occurs, in order of first appearance.
pub fn stacks(cards: &[CardId]) -> Vec<(CardId, usize)> {
    let mut out: Vec<(CardId, usize)> = vec![];
    for &c in cards {
        match out.iter_mut().find(|(id, _)| *id == c) {
            Some((_, n)) => *n += 1,
            None => out.push((c, 1)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use tumblefire_core::room::{Guest, RoomConfig};

    fn entry(id: PlayerId, name: &str) -> RosterEntry {
        let look = PlayerLook { color: id, ..Default::default() };
        RosterEntry::new(id, name.into(), look)
    }

    fn round_ended(winner: Option<PlayerId>, scores: Vec<(PlayerId, u8)>) -> GameEvent {
        GameEvent::RoundEnded { winner, scores, team: None, team_scores: vec![] }
    }

    fn match_ended(standings: Vec<Standing>) -> GameEvent {
        GameEvent::MatchEnded { standings, teams: vec![], cut_short: false }
    }

    fn welcome(phase: Phase) -> Welcome {
        Welcome {
            rejoin: RejoinToken::default(),
            version: PROTOCOL_VERSION,
            you: 1,
            tick: 0,
            tick_rate: 60,
            snapshot_rate: 30,
            room: RoomInfo {
                code: "ABCD".into(),
                private: false,
                max_players: 8,
                points_to_win: 5,
                bot_fill: 0,
                founded_private: false,
            },
            map: MapInstance { started: 0, def: MapDef::default() },
            extra_props: vec![],
            roster: vec![entry(1, "You"), entry(2, "Pip"), entry(3, "Bao")],
            phase: PhaseInfo { phase, round: 2, ticks_left: Some(120) },
            settings: Box::new(RoomConfig::default().initial_settings()),
            setup: RoundSetup::default(),
            team_scores: vec![],
            host: Some(1),
        }
    }

    fn hud(phase: Phase) -> HudState {
        HudState::new(0, &welcome(phase))
    }

    fn phase(phase: Phase, round: u16) -> GameEvent {
        GameEvent::PhaseChanged(PhaseInfo { phase, round, ticks_left: Some(600) })
    }

    fn offer(offer_id: u16, catch_up: bool, more: u8) -> GameEvent {
        let cards = vec![CardId(1), CardId(2), CardId(4)];
        GameEvent::CardOffered(CardOffer { offer_id, cards, ticks_left: 600, catch_up, more })
    }

    fn state(id: PlayerId, alive: bool) -> PlayerState {
        let flags = if alive { PlayerFlags::ALIVE } else { PlayerFlags::empty() };
        PlayerState { id, flags, ..Default::default() }
    }

    fn died(id: PlayerId, killer: Option<PlayerId>, respawn: Option<u16>) -> GameEvent {
        GameEvent::Died {
            id,
            killer,
            cause: DamageKind::Bullet,
            pos: QVec::default(),
            dir: QAngle::default(),
            respawn_ticks: respawn,
        }
    }

    /// The room can say no right away, or only when the round is over.
    #[test]
    fn a_wish_that_is_refused_is_over() {
        use tumblefire_core::room::Room;
        let mut settings = RoomConfig::default().initial_settings();
        (settings.max_players, settings.bot_fill) = (2, 0);
        let config = RoomConfig { settings: Some(Box::new(settings)), ..Default::default() };
        let mut room = Room::new(config);
        let look = PlayerLook::default();
        let players = ["Pip", "Bao"].map(|n| room.join(n, look).unwrap());
        let guest = Guest { name: "Me".into(), look, token: None, spectate: true };
        let me = room.admit(guest).unwrap();
        let mut h = HudState::new(0, &room.welcome_for(me));
        room.drain_outbox(me);
        assert!(h.spectates(0));
        let wish = |h: &mut HudState, room: &mut Room| {
            h.wish(0, false);
            room.handle_msg(me, ClientMsg::SetSpectating(false));
        };
        // What the game does with messages.
        let hear = |h: &mut HudState, room: &mut Room| {
            let mut refused = 0;
            for msg in room.drain_outbox(me) {
                match msg {
                    ServerMsg::Events(batch) => batch.events.iter().for_each(|e| h.apply(e)),
                    ServerMsg::Error { code: ErrorCode::BadRequest, .. } => {
                        h.refused(0);
                        refused += 1;
                    }
                    _ => {}
                }
            }
            refused
        };
        wish(&mut h, &mut room);
        assert_eq!(h.locals[0].changing, Some(false));
        assert_eq!(hear(&mut h, &mut room), 1, "the room is full");
        assert_eq!(h.locals[0].changing, None);

        // There is a place, but somebody else takes it before the end of the round.
        while room.welcome_for(me).phase.phase != Phase::Playing {
            room.tick();
            hear(&mut h, &mut room);
        }
        room.leave(players[1]);
        wish(&mut h, &mut room);
        assert_eq!(hear(&mut h, &mut room), 0);
        assert_eq!(h.locals[0].changing, Some(false));
        room.join("Zoe", look).unwrap();
        let mut refused = 0;
        for _ in 0..60 * 60 {
            room.tick();
            refused += hear(&mut h, &mut room);
            if refused > 0 {
                break;
            }
            assert_eq!(h.locals[0].changing, Some(false));
        }
        assert_eq!((refused, h.locals[0].changing), (1, None));
    }

    /// The news about it can be among what the server had to drop.
    #[test]
    fn a_wish_that_came_true_unseen_is_over() {
        let mut h = hud(Phase::Playing);
        h.wish(0, true);
        h.resync(&welcome(Phase::Playing));
        assert_eq!(h.locals[0].changing, Some(true));
        let mut w = welcome(Phase::CardPick);
        w.roster[0].spectator = true;
        h.resync(&w);
        assert_eq!(h.locals[0].changing, None);
    }

    #[test]
    fn mutes_come_along_into_the_same_room() {
        let mut before = hud(Phase::Playing);
        before.social.toggle_mute(before.who(2));
        before.social.toggle_mute(before.who(3));
        before.apply(&GameEvent::RosterUpdated(entry(2, "Pip the Loud")));
        let muted = before.social.muted.clone();
        // Meanwhile the first one has left, and somebody else has got the number of the second.
        let mut w = welcome(Phase::Playing);
        w.roster = vec![entry(1, "You"), entry(3, "Zoe")];
        let mut h = HudState::new(0, &w);
        h.mute(muted);
        assert!(h.social.is_muted(2) && !h.social.is_muted(3));
        h.apply(&GameEvent::PlayerJoined(entry(2, "Pip the Loud")));
        assert!(h.social.is_muted(2), "back again");
        h.apply(&GameEvent::PlayerLeft { id: 2 });
        h.apply(&GameEvent::PlayerJoined(entry(2, "Mia")));
        assert!(!h.social.is_muted(2));
    }

    #[test]
    fn regular_pick() {
        // Either order within the batch.
        for flip in [false, true] {
            let mut h = hud(Phase::RoundEnd);
            let mut batch =
                [phase(Phase::CardPick, 2), GameEvent::PicksStarted { pickers: vec![1, 3] }];
            if flip {
                batch.reverse();
            }
            batch.iter().for_each(|e| h.apply(e));
            h.apply_private(0, &offer(7, false, 0));
            assert!(h.picking_fullscreen());
            assert_eq!(h.choose(0, 3), None);
            assert_eq!(h.choose(0, 1), Some(ClientMsg::PickCard { offer_id: 7, index: 1 }));
            assert_eq!(h.choose(0, 0), None, "only once");
            h.apply(&GameEvent::CardPicked { id: 1, card: CardId(2), auto: false });
            assert_eq!(h.locals[0].offer, None);
            assert!(h.waiting_for_picks());
            assert_eq!(h.me(None).unwrap().cards, vec![CardId(2)]);
            assert_eq!(h.pickers.iter().filter(|p| p.picked.is_none()).count(), 1);
            h.apply(&phase(Phase::Countdown, 3));
            assert!(h.pickers.is_empty() && !h.waiting_for_picks());
        }
    }

    #[test]
    fn timed_out_pick_closes_the_offer() {
        let mut h = hud(Phase::CardPick);
        h.apply_private(0, &offer(1, false, 0));
        h.update(9.9);
        h.apply(&GameEvent::CardPicked { id: 1, card: CardId(4), auto: true });
        assert_eq!(h.locals[0].offer, None);
    }

    #[test]
    fn catch_up_offers_follow_each_other() {
        let mut h = hud(Phase::Playing);
        h.apply_private(0, &offer(1, true, 1));
        assert!(h.locals[0].offer.is_some() && !h.picking_fullscreen());
        assert_eq!(h.toasts.len(), 1);
        h.choose(0, 0);
        // Within a tick, the public news come first; see `Session::take_private`.
        h.apply(&GameEvent::CardPicked { id: 1, card: CardId(1), auto: false });
        h.apply_private(0, &offer(2, true, 0));
        assert_eq!(h.locals[0].offer.as_ref().unwrap().offer.offer_id, 2);
        assert_eq!(h.toasts.len(), 1, "announced once");
        // It survives the start of the next round.
        h.apply(&phase(Phase::Countdown, 3));
        assert!(h.locals[0].offer.is_some());
        // Between rounds there is time to look at it properly.
        h.apply(&phase(Phase::CardPick, 3));
        assert!(h.picking_fullscreen());
    }

    #[test]
    fn a_lost_pick_can_be_repeated() {
        let mut h = hud(Phase::CardPick);
        h.apply_private(0, &offer(1, false, 0));
        assert!(h.choose(0, 0).is_some());
        h.update(PICK_PATIENCE + 0.1);
        assert!(h.choose(0, 0).is_some());
    }

    #[test]
    fn kill_feed() {
        let mut h = hud(Phase::Playing);
        h.apply(&died(2, Some(3), None));
        h.apply(&died(3, Some(3), None));
        assert_eq!(h.feed[0].killer.as_ref().unwrap().name, "Bao");
        assert_eq!(h.feed[1].killer, None, "own fault");
        for _ in 0..10 {
            h.apply(&died(2, None, None));
        }
        assert_eq!(h.feed.len(), FEED_MAX);
        h.update(FEED_LIFE);
        assert!(h.feed.is_empty());
    }

    #[test]
    fn leavers_keep_their_name() {
        let mut h = hud(Phase::Playing);
        h.apply(&GameEvent::PlayerLeft { id: 2 });
        assert_eq!(h.toasts[0].who.as_ref().unwrap().name, "Pip");
        h.apply(&died(2, None, None));
        assert_eq!(h.feed[0].victim.name, "Somebody");
        // Unknown ids are not announced.
        h.apply(&GameEvent::PlayerLeft { id: 77 });
        assert_eq!(h.toasts.len(), 1);
    }

    #[test]
    fn old_friends_are_recognised() {
        let mut h = hud(Phase::Playing);
        h.apply(&GameEvent::PlayerLeft { id: 2 });
        h.apply(&GameEvent::PlayerLeft { id: 3 });
        h.apply(&GameEvent::PlayerJoined(entry(2, "Pip")));
        h.apply(&GameEvent::PlayerJoined(entry(3, "Eve")));
        let texts: Vec<_> = h.toasts.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(texts, ["left", "left", "is back", "joined"]);
    }

    #[test]
    fn sidelined() {
        let mut h = hud(Phase::Playing);
        assert_eq!(h.sidelined(&h.locals[0]), None, "nothing known yet");
        h.set_states([state(1, false), state(2, true)].into_iter());
        assert_eq!(h.sidelined(&h.locals[0]), Some("You'll drop in next round"));
        h.set_states([state(1, true)].into_iter());
        assert_eq!(h.sidelined(&h.locals[0]), None);
        h.apply(&died(1, Some(2), None));
        h.set_states([state(1, false)].into_iter());
        assert_eq!(h.sidelined(&h.locals[0]), Some("Out until next round"));
        h.apply(&died(1, Some(2), Some(120)));
        assert_eq!(h.sidelined(&h.locals[0]), Some("Respawning..."));
        h.apply(&phase(Phase::RoundEnd, 2));
        assert_eq!(h.sidelined(&h.locals[0]), None);
    }

    #[test]
    fn round_and_match_results() {
        for flip in [false, true] {
            let mut h = hud(Phase::Playing);
            let ended = round_ended(Some(2), vec![(1, 0), (2, 4)]);
            let mut batch = [ended, phase(Phase::RoundEnd, 2)];
            if flip {
                batch.reverse();
            }
            batch.iter().for_each(|e| h.apply(e));
            let banner = h.banner.as_ref().unwrap();
            assert!(
                matches!(&banner.kind, BannerKind::RoundWon { who, match_point: true } if who.id == 2)
            );
            assert!(h.match_point(&h.roster[&2]) && !h.match_point(&h.roster[&1]));

            let row = Standing { id: 2, score: 5, kills: 3, deaths: 1, damage: 400 };
            let mut batch = [phase(Phase::MatchEnd, 2), match_ended(vec![row])];
            if flip {
                batch.reverse();
            }
            batch.iter().for_each(|e| h.apply(e));
            assert_eq!(h.result.as_ref().unwrap().rows[0].0.name, "Pip");
            assert_eq!(h.roster[&2].score, 5);
            h.apply(&GameEvent::MatchReset);
            h.apply(&phase(Phase::Countdown, 1));
            assert!(h.result.is_none() && h.roster.values().all(|r| r.score == 0));
        }
    }

    #[test]
    fn the_result_waits_for_the_last_knock_out() {
        let mut h = hud(Phase::Playing);
        h.apply(&phase(Phase::RoundEnd, 2));
        h.apply(&round_ended(Some(1), vec![(1, 1)]));
        h.update(FINALE_SECONDS * 0.5);
        assert!(h.banner.as_ref().unwrap().age < 0.0 && h.sounds.is_empty());
        h.update(FINALE_SECONDS);
        assert!(h.banner.as_ref().unwrap().age > 0.0);
        assert_eq!(h.sounds, ["round_win"]);
    }

    /// The room withdraws catch-up offers when the match is over, without saying so.
    #[test]
    fn offers_end_with_the_match() {
        let mut h = hud(Phase::Playing);
        h.apply_private(0, &offer(1, true, 1));
        h.apply(&phase(Phase::RoundEnd, 2));
        assert!(
            h.locals[0].offer.is_some() && !h.picking_fullscreen(),
            "the result is worth seeing"
        );
        h.apply(&phase(Phase::MatchEnd, 2));
        h.apply(&match_ended(vec![]));
        assert_eq!(h.locals[0].offer, None);
    }

    #[test]
    fn snapshots_correct_timers_and_reveal_sudden_death() {
        let mut h = hud(Phase::Playing);
        assert_eq!(h.phase_left, Some(2.0));
        let phase = PhaseInfo { ticks_left: Some(300), ..h.phase };
        h.observe(&Snapshot { phase, closing: 0.2.into(), ..Default::default() });
        assert_eq!(h.phase_left, Some(5.0));
        assert!(h.sudden_death);
        // Snapshots are ahead of the shown events: the next phase is not ours yet.
        let next = PhaseInfo { phase: Phase::RoundEnd, round: 2, ticks_left: Some(60) };
        h.observe(&Snapshot { phase: next, ..Default::default() });
        assert_eq!(h.phase_left, Some(5.0));
    }

    #[test]
    fn joining_in_the_middle_of_picks() {
        let mut h = hud(Phase::CardPick);
        h.apply(&GameEvent::PicksStarted { pickers: vec![1, 2] });
        h.apply(&GameEvent::CardPicked { id: 2, card: CardId(2), auto: false });
        h.apply(&GameEvent::PlayerJoined(entry(9, "Late")));
        h.apply(&GameEvent::PicksStarted { pickers: vec![1, 9] });
        let done: Vec<_> = h.pickers.iter().map(|p| (p.id, p.picked.is_some())).collect();
        assert_eq!(done, vec![(2, true), (1, false), (9, false)]);
        // The next round starts from scratch.
        h.apply(&phase(Phase::RoundEnd, 3));
        h.apply(&phase(Phase::CardPick, 3));
        h.apply(&GameEvent::PicksStarted { pickers: vec![2] });
        assert_eq!(h.pickers, vec![Picker { id: 2, picked: None }]);
    }

    #[test]
    fn resync_keeps_what_is_going_on() {
        let mut h = hud(Phase::CardPick);
        h.apply_private(0, &offer(5, false, 0));
        h.update(2.0);
        h.toast(ToastKind::Info, None, "x");
        h.resync(&welcome(Phase::CardPick));
        h.apply_private(0, &offer(5, false, 0));
        assert_eq!((h.locals[0].offer.as_ref().unwrap().age, h.toasts.len()), (2.0, 1));
        h.resync(&welcome(Phase::Playing));
        assert_eq!(h.locals[0].offer, None);
    }

    #[test]
    fn the_room_says_who_hosts() {
        let mut h = hud(Phase::Playing);
        assert_eq!(h.hosting(), Some(0));
        h.apply(&GameEvent::PlayerJoined(entry(0, "Low")));
        assert_eq!(h.hosting(), Some(0));
        h.apply(&GameEvent::HostChanged { id: 2 });
        assert_eq!(h.hosting(), None);
    }

    #[test]
    fn offers_do_not_outlive_the_servers() {
        // Our clock is late, because the offer was.
        let mut h = hud(Phase::Playing);
        h.apply_private(0, &offer(1, true, 0));
        h.update(5.0);
        h.apply(&GameEvent::CardPicked { id: 1, card: CardId(2), auto: true });
        assert_eq!(h.locals[0].offer, None);
        // We never heard what became of it.
        h.apply_private(0, &offer(2, true, 0));
        h.resync(&welcome(Phase::Playing));
        h.update(1.0);
        assert!(h.locals[0].offer.is_some());
        h.update(OFFER_PATIENCE);
        assert_eq!(h.locals[0].offer, None);
        h.apply_private(0, &offer(3, true, 0));
        h.update(10.0);
        h.update(OFFER_PATIENCE + 0.1);
        assert_eq!(h.locals[0].offer, None);
        // Still on: the server says so.
        h.apply_private(0, &offer(4, true, 0));
        h.resync(&welcome(Phase::Playing));
        h.apply_private(0, &offer(4, true, 0));
        h.update(5.0);
        assert!(h.locals[0].offer.is_some());
    }

    /// Cards must not appear under the finger of somebody who is still shooting.
    #[test]
    fn a_catch_up_offer_starts_over_on_the_big_screen() {
        let mut h = hud(Phase::RoundEnd);
        h.apply_private(0, &offer(1, true, 0));
        h.update(5.0);
        h.apply(&phase(Phase::CardPick, 2));
        assert!(h.picking_fullscreen() && h.locals[0].offer.as_ref().unwrap().age == 0.0);
    }

    /// Two on the couch: 1 in the first seat, 3 in the third one.
    fn couch(phase: Phase) -> HudState {
        let mut h = hud(phase);
        h.set_locals([(0, 1), (2, 3)].into_iter());
        h
    }

    #[test]
    fn menus_leave_the_cards_of_others_alone() {
        use crate::couch::SEATS;
        use crate::ui::couch::{Layout, menu_x, panel_rect};
        for n in 1..=SEATS {
            let mut h = hud(Phase::RoundEnd);
            h.set_locals((0..SEATS).map(|slot| (slot, slot as u8 + 1)));
            assert!((0..SEATS).all(|s| menu_x(Some(&h), s) == panel_rect(s).position.x));
            h.apply(&phase(Phase::CardPick, 2));
            for slot in 0..n {
                h.apply_private(slot, &offer(7, false, 0));
            }
            assert_eq!((h.others_pick(0), h.others_pick(SEATS - 1)), (n > 1, true));
            // Others who open a menu do without it when there is no room for it.
            for slot in (0..SEATS).filter(|&s| s < n || n == 1) {
                let x = menu_x(Some(&h), slot);
                let end = x + panel_rect(slot).size.x;
                assert!(x >= 0.0 && end <= 1920.0);
                for (i, c) in Layout::new(n).columns.iter().enumerate() {
                    let apart = end <= c.position.x || x >= c.end().x;
                    assert!(apart || i == slot, "{n}: {slot} hides {i}");
                }
            }
        }
    }

    #[test]
    fn everybody_picks_their_own_card() {
        let mut h = couch(Phase::RoundEnd);
        h.apply(&phase(Phase::CardPick, 2));
        h.apply(&GameEvent::PicksStarted { pickers: vec![1, 3] });
        h.apply_private(0, &offer(7, false, 0));
        h.apply_private(2, &offer(8, false, 0));
        assert_eq!(h.local_pickers().len(), 2);
        // The first press only shows where one is.
        assert_eq!(h.accept(2), None);
        h.steer(2, 1);
        h.steer(2, 1);
        assert_eq!(h.accept(2), Some(ClientMsg::PickCard { offer_id: 8, index: 2 }));
        h.apply(&GameEvent::CardPicked { id: 3, card: CardId(4), auto: false });
        // Somebody is ready, somebody is not: nothing changes for the latter.
        assert!(!h.is_picking(2) && h.is_picking(0) && h.picking_fullscreen());
        assert!(!h.waiting_for_picks() && h.local_pickers().len() == 2);
        h.steer(0, -1);
        assert_eq!(h.accept(0), Some(ClientMsg::PickCard { offer_id: 7, index: 0 }));
        h.apply(&GameEvent::CardPicked { id: 1, card: CardId(1), auto: false });
        assert!(h.waiting_for_picks());
    }

    #[test]
    fn everybody_has_their_own_fate() {
        let mut h = couch(Phase::Playing);
        h.set_states([state(1, true), state(2, true), state(3, false)].into_iter());
        assert_eq!(h.sidelined(&h.locals[0]), None);
        assert_eq!(h.sidelined(&h.locals[1]), Some("You'll drop in next round"));
        h.apply_private(2, &offer(1, true, 0));
        assert!(!h.picking_fullscreen() && h.locals[1].offer.is_some());
        assert_eq!(h.toasts[0].who.as_ref().unwrap().name, "Bao");
        // The one who leaves takes everything along; the others keep theirs.
        h.apply_private(0, &offer(2, true, 0));
        h.set_locals([(2, 3)].into_iter());
        assert_eq!(h.locals[0].offer.as_ref().unwrap().offer.offer_id, 1);
        assert!(h.is_you(3) && !h.is_local(1));
        h.apply(&phase(Phase::RoundEnd, 2));
        h.apply(&round_ended(Some(3), vec![(3, 1)]));
        h.sounds.clear();
        h.update(FINALE_SECONDS + 0.1);
        assert_eq!(h.sounds, ["round_win"]);
    }

    #[test]
    fn stacking() {
        let c = |i| CardId(i);
        assert_eq!(stacks(&[c(2), c(1), c(2)]), vec![(c(2), 2), (c(1), 1)]);
    }

    fn setup(mode: Mode, teams: u8) -> GameEvent {
        GameEvent::RoundSetup(Box::new(RoundSetup {
            mode,
            teams,
            hold_ticks: 600,
            lives: 3,
            ..Default::default()
        }))
    }
    fn seated(id: PlayerId, team: Option<u8>, spectator: bool) -> GameEvent {
        let r = RosterEntry { team, spectator, ..entry(id, "Somebody") };
        GameEvent::RosterUpdated(r)
    }
    fn snapshot(objective: Objective) -> Snapshot {
        let phase = PhaseInfo { phase: Phase::Playing, round: 2, ticks_left: Some(600) };
        Snapshot { objective, phase, ..Default::default() }
    }

    #[test]
    fn teams_win_and_lose_together() {
        let mut h = hud(Phase::Playing);
        h.apply(&setup(Mode::LastStanding, 2));
        for (id, team) in [(1, 0), (2, 1), (3, 0)] {
            h.apply(&seated(id, Some(team), false));
        }
        assert!(h.is_ours(Side::Team(0)) && !h.is_ours(Side::Team(1)));
        let order: Vec<_> = h.ranked().iter().map(|r| r.id).collect();
        assert_eq!(order, [1, 3, 2], "next to those of their team");
        for (winner, sound) in [(0, "round_win"), (1, "round_lose")] {
            h.apply(&phase(Phase::RoundEnd, 2));
            h.apply(&GameEvent::RoundEnded {
                winner: None,
                scores: vec![],
                team: Some(winner),
                team_scores: vec![1, 4],
            });
            h.sounds.clear();
            h.update(FINALE_SECONDS + 0.1);
            assert_eq!(h.sounds, [sound]);
            let Some(BannerKind::TeamWon { team, ours, match_point }) =
                h.banner.as_ref().map(|b| b.kind.clone())
            else {
                panic!("no banner");
            };
            assert_eq!((team, ours, match_point), (winner, winner == 0, winner == 1));
        }
        assert_eq!(h.teams(), [(1, 4), (0, 1)]);
    }

    #[test]
    fn objectives() {
        let mut h = hud(Phase::Playing);
        h.apply(&setup(Mode::HotPotato, 0));
        h.apply(&GameEvent::BombPassed { from: None, to: 2, fuse: 600 });
        h.observe(&snapshot(Objective::Bomb { carrier: Some(2), fuse: 300 }));
        assert_eq!(h.bomb(), Some((2, 0.5, 5.0)));
        h.observe(&snapshot(Objective::Bomb { carrier: None, fuse: 60 }));
        assert_eq!(h.bomb(), None);

        h.apply(&setup(Mode::KingOfTheHill, 0));
        let held = vec![(Side::Player(1), 90)];
        let owner = Some(Side::Player(1));
        h.observe(&snapshot(Objective::Hill { owner, contested: false, held }));
        assert_eq!((h.held(Side::Player(1)), h.held(Side::Player(2))), (1.5, 0.0));

        h.observe(&snapshot(Objective::Lives(vec![(1, 2), (2, 0)])));
        assert_eq!((h.lives(1), h.lives(2), h.lives(3)), (Some(2), Some(0), None));
        h.apply(&phase(Phase::Countdown, 3));
        assert_eq!(h.lives(1), None);
    }

    #[test]
    fn cards_nobody_chose_are_shown() {
        let mut h = hud(Phase::Countdown);
        let gained = vec![(1, CardId(3)), (2, CardId(3))];
        let deal = |reason| GameEvent::CardsDealt { reason, gained: gained.clone() };
        let before = h.me(None).unwrap().cards.clone();
        h.apply(&deal(DealReason::SameForAll));
        assert_eq!(h.reveals.len(), 2);
        h.apply(&deal(DealReason::Musical));
        assert_eq!(h.reveals.len(), 2, "one at a time for each");
        assert!(h.toasts.iter().any(|t| t.text.starts_with("Passed on to you")));
        assert_eq!(h.me(None).unwrap().cards, before, "the roster says who has what");
    }

    #[test]
    fn watching_and_playing() {
        let mut h = hud(Phase::Playing);
        h.wish(0, true);
        assert_eq!(h.locals[0].changing, Some(true));
        assert!(!h.watching());
        h.apply(&seated(1, None, true));
        assert_eq!(h.locals[0].changing, None);
        assert!(h.watching() && h.spectates(0));
        assert_eq!((h.players().count(), h.spectators().count(), h.ranked().len()), (2, 1, 2));
        h.wish(0, true);
        assert_eq!(h.locals[0].changing, None, "does so already");
        h.wish(0, false);
        h.apply(&seated(1, None, false));
        assert_eq!((h.locals[0].changing, h.watching()), (None, false));
    }

    #[test]
    fn rules_change() {
        let mut h = hud(Phase::Playing);
        let mut s = h.settings.clone();
        (s.points_to_win, s.teams) = (3, 2);
        h.apply(&GameEvent::SettingsChanged(Box::new(s.clone())));
        assert_eq!((h.room.points_to_win, h.setup.teams), (3, 0), "teams are for the next match");
        assert_eq!(h.toasts.back().unwrap().kind, ToastKind::Rules);
        assert!(!h.may_change_team());
        h.apply(&phase(Phase::MatchEnd, 2));
        assert!(h.may_change_team());
        // As the same thing told in another way: no news.
        let n = h.toasts.len();
        h.look_at(s.clone(), vec![entry(1, "You")]);
        h.apply(&GameEvent::SettingsChanged(Box::new(s)));
        assert_eq!((h.toasts.len(), h.roster.len()), (n, 1));
    }

    #[test]
    fn a_match_on_hold() {
        let mut h = hud(Phase::Playing);
        assert_eq!(h.on_hold(), None);
        h.apply(&GameEvent::PlayerLeft { id: 2 });
        h.apply(&phase(Phase::Warmup, 2));
        assert_eq!(h.on_hold(), Some(vec!["Pip"]));
        h.apply(&phase(Phase::Warmup, 0));
        assert_eq!(h.on_hold(), None);
    }
}
