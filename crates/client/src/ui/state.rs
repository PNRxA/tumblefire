//! What the HUD, card pick and match end screens show, derived from protocol events. Free of
//! Godot types. Tolerates events in any order within a batch, and joining at any moment.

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
/// If the room does not react to a choice within this time, let the player choose again.
const PICK_PATIENCE: f64 = 3.0;

pub type Roster = BTreeMap<PlayerId, RosterEntry>;

/// Enough to show somebody, even after they left.
#[derive(Clone, Debug, PartialEq)]
pub struct Who {
    pub id: PlayerId,
    pub name: String,
    pub look: PlayerLook,
}

impl From<&RosterEntry> for Who {
    fn from(r: &RosterEntry) -> Self {
        Self { id: r.id, name: r.name.clone(), look: r.look }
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
    pub age: f64,
}

pub struct HudState {
    pub you: PlayerId,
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
    pub offer: Option<Offer>,
    pub reveals: Vec<Reveal>,
    pub result: Option<MatchResult>,
    pub sudden_death: bool,
    /// Who won the round that just ended.
    pub round_winner: Option<PlayerId>,
    /// Newest known state per player.
    pub states: BTreeMap<PlayerId, PlayerState>,
    /// Joined mid-round and has not been in the arena yet.
    never_spawned: bool,
    /// Catch-up cards still to come, as far as the player has been told.
    catch_up_known: u8,
    /// Died in warmup, back soon.
    respawning: bool,
    /// For the audio system; taken once per frame.
    pub sounds: Vec<&'static str>,
}

impl HudState {
    pub fn new(w: &Welcome) -> Self {
        let mut s = Self {
            you: w.you,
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
            offer: None,
            reveals: vec![],
            result: None,
            sudden_death: false,
            round_winner: None,
            states: BTreeMap::new(),
            never_spawned: true,
            catch_up_known: 0,
            respawning: false,
            sounds: vec![],
        };
        if s.phase.phase == Phase::Countdown {
            s.show(BannerKind::Round, f64::INFINITY);
        }
        s
    }

    /// The state after a repeated `Welcome` (the server sends one when it had to drop messages for
    /// us). Keeps what a `Welcome` does not tell.
    pub fn resync(&mut self, w: &Welcome) {
        let mut fresh = Self::new(w);
        fresh.damage = std::mem::take(&mut self.damage);
        fresh.toasts = std::mem::take(&mut self.toasts);
        fresh.feed = std::mem::take(&mut self.feed);
        fresh.states = std::mem::take(&mut self.states);
        fresh.gone = std::mem::take(&mut self.gone);
        fresh.never_spawned = self.never_spawned;
        if fresh.phase.phase == self.phase.phase && fresh.phase.round == self.phase.round {
            fresh.banner = self.banner.take();
            fresh.result = self.result.take();
            fresh.pickers = std::mem::take(&mut self.pickers);
            fresh.offer = self.offer.take();
        }
        *self = fresh;
    }

    // ---------------------------------------------------------------- queries

    pub fn me(&self) -> Option<&RosterEntry> {
        self.roster.get(&self.you)
    }
    /// Whether you may change the settings of the room.
    pub fn hosting(&self) -> bool {
        self.host == Some(self.you)
    }
    pub fn alive(&self, id: PlayerId) -> bool {
        self.states.get(&id).is_some_and(PlayerState::alive)
    }
    /// One round away from winning the match.
    pub fn match_point(&self, r: &RosterEntry) -> bool {
        self.phase.round > 0 && r.score + 1 >= self.room.points_to_win
    }
    /// Best first; ties in roster order.
    pub fn ranked(&self) -> Vec<&RosterEntry> {
        let mut all: Vec<_> = self.roster.values().collect();
        all.sort_by_key(|r| std::cmp::Reverse((r.score, r.kills)));
        all
    }

    /// Whether the offer deserves the whole screen: nobody is fighting.
    pub fn picking_fullscreen(&self) -> bool {
        self.offer
            .as_ref()
            .is_some_and(|o| !o.offer.catch_up || self.phase.phase == Phase::CardPick)
    }
    /// Whether to show who is still choosing (you are not).
    pub fn waiting_for_picks(&self) -> bool {
        self.phase.phase == Phase::CardPick && self.offer.is_none() && !self.pickers.is_empty()
    }

    /// Why you are not in the arena, if you should be told.
    pub fn sidelined(&self) -> Option<&'static str> {
        let fighting = matches!(self.phase.phase, Phase::Playing | Phase::Warmup);
        if !fighting || self.states.is_empty() || self.alive(self.you) {
            return None;
        }
        Some(if self.never_spawned {
            "You'll drop in next round"
        } else if self.respawning {
            "Respawning..."
        } else {
            "Out until next round"
        })
    }

    // ---------------------------------------------------------------- input

    /// The player chose a card. Returns the message to send, if that was a valid choice.
    pub fn choose(&mut self, index: usize) -> Option<ClientMsg> {
        let o = self.offer.as_mut()?;
        if o.chosen.is_some() || index >= o.offer.cards.len() {
            return None;
        }
        o.chosen = Some((index as u8, 0.0));
        let rare = tumblefire_core::cards::get(o.offer.cards[index])
            .is_some_and(|c| c.rarity == tumblefire_core::cards::Rarity::Rare);
        self.sounds.push(if rare { "card_pick_rare" } else { "card_pick" });
        Some(ClientMsg::PickCard { offer_id: o.offer.offer_id, index: index as u8 })
    }

    /// Passes time.
    pub fn update(&mut self, dt: f64) {
        for left in self.phase_left.iter_mut() {
            *left = (*left - dt).max(0.0);
        }
        if let Some(b) = &mut self.banner {
            let waiting = b.age < 0.0;
            b.age += dt;
            if waiting && b.age >= 0.0 {
                match &b.kind {
                    BannerKind::RoundWon { who, .. } if who.id == self.you => {
                        self.sounds.push("round_win");
                    }
                    BannerKind::RoundWon { .. } | BannerKind::Draw => {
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
        if let Some(o) = &mut self.offer {
            o.age += dt;
            o.left = (o.left - dt).max(0.0);
            if let Some((_, age)) = &mut o.chosen {
                *age += dt;
                if *age > PICK_PATIENCE {
                    o.chosen = None;
                }
            }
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
    }

    /// Player states at the moment being shown.
    pub fn set_states(&mut self, states: impl Iterator<Item = PlayerState>) {
        self.states = states.map(|p| (p.id, p)).collect();
        if self.alive(self.you) {
            self.never_spawned = false;
            self.respawning = false;
        }
    }

    // ---------------------------------------------------------------- events

    fn who(&self, id: PlayerId) -> Who {
        self.roster.get(&id).map_or_else(
            || Who { id, name: "Somebody".into(), look: PlayerLook::default() },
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
            GameEvent::RosterUpdated(r) => {
                self.roster.insert(r.id, r.clone());
            }
            GameEvent::HostChanged { id } => self.host = Some(*id),
            GameEvent::BotFillChanged(n) => self.room.bot_fill = *n,
            GameEvent::PhaseChanged(phase) => self.phase_changed(*phase),
            GameEvent::MapChanged(map) => self.map = map.def.name.clone(),
            GameEvent::RoundEnded { winner, scores, .. } => self.round_ended(*winner, scores),
            GameEvent::PicksStarted { pickers } => {
                // A repeated list only has those still choosing: remember who is done.
                self.pickers.retain(|p| p.picked.is_some() && !pickers.contains(&p.id));
                self.pickers.extend(pickers.iter().map(|&id| Picker { id, picked: None }));
            }
            GameEvent::CardOffered(offer) => {
                let left = seconds(Some(offer.ticks_left)).expect("given");
                if let Some(o) = &mut self.offer
                    && o.offer.offer_id == offer.offer_id
                {
                    o.left = left; // a repeat
                    return;
                }
                if offer.catch_up {
                    // Offers come one by one; one announcement is enough.
                    let n = offer.more.saturating_add(1);
                    if n > self.catch_up_known && self.phase.phase != Phase::CardPick {
                        let s = if n == 1 { "" } else { "s" };
                        let text = format!("{n} catch-up card{s} for you!");
                        self.toast(ToastKind::Cards, None, text);
                    }
                    self.catch_up_known = offer.more;
                }
                self.offer =
                    Some(Offer { offer: offer.clone(), total: left, left, age: 0.0, chosen: None });
                self.sounds.push("card_reveal");
            }
            GameEvent::CardPicked { id, card, auto } => self.card_picked(*id, *card, *auto),
            GameEvent::SuddenDeath => {
                self.sudden_death = true;
                self.show(BannerKind::SuddenDeath, 2.6);
            }
            GameEvent::MatchEnded { standings, .. } => {
                let rows = standings.iter().map(|s| (self.who(s.id), *s)).collect();
                self.result = Some(MatchResult { rows, age: 0.0 });
                self.banner = None;
                for s in standings {
                    if let Some(r) = self.roster.get_mut(&s.id) {
                        (r.score, r.kills, r.deaths) = (s.score, s.kills, s.deaths);
                    }
                }
                // No more picks this match. The fanfare is music, see `cues`.
                self.offer = None;
            }
            GameEvent::MatchReset => {
                for r in self.roster.values_mut() {
                    (r.score, r.kills, r.deaths) = (0, 0, 0);
                    r.cards.clear();
                }
                self.damage.clear();
                self.catch_up_known = 0;
                self.result = None;
                self.offer = None;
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
                if *id == self.you {
                    self.never_spawned = false;
                    self.respawning = respawn_ticks.is_some();
                }
            }
            _ => {}
        }
    }

    fn phase_changed(&mut self, phase: PhaseInfo) {
        self.phase = phase;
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
            self.offer = self.offer.take().filter(|o| o.offer.catch_up);
            self.round_winner = None;
        }
        match phase.phase {
            Phase::Countdown => {
                self.feed.clear();
                self.show(BannerKind::Round, f64::INFINITY);
            }
            Phase::Playing => self.show(BannerKind::Tumble, 0.9),
            // The result may already have arrived, if it came first in the batch.
            Phase::RoundEnd => {}
            _ => self.banner = None,
        }
    }

    fn round_ended(&mut self, winner: Option<PlayerId>, scores: &[(PlayerId, u8)]) {
        for (id, score) in scores {
            if let Some(r) = self.roster.get_mut(id) {
                r.score = *score;
            }
        }
        self.round_winner = winner;
        let kind = match winner {
            Some(id) => {
                let score = self.roster.get(&id).map_or(0, |r| r.score);
                let match_point = score + 1 == self.room.points_to_win;
                BannerKind::RoundWon { who: self.who(id), match_point }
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
        if id == self.you {
            // The next offer may have overtaken this news: only drop an offer it answers.
            let answered = |o: &Offer| {
                o.chosen.is_some() || (auto && o.left < 1.0 && o.offer.cards.contains(&card))
            };
            self.offer = self.offer.take().filter(|o| !answered(o));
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
    use tumblefire_core::room::RoomConfig;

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
        HudState::new(&welcome(phase))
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
            h.apply(&offer(7, false, 0));
            assert!(h.picking_fullscreen());
            assert_eq!(h.choose(3), None);
            assert_eq!(h.choose(1), Some(ClientMsg::PickCard { offer_id: 7, index: 1 }));
            assert_eq!(h.choose(0), None, "only once");
            h.apply(&GameEvent::CardPicked { id: 1, card: CardId(2), auto: false });
            assert_eq!(h.offer, None);
            assert!(h.waiting_for_picks());
            assert_eq!(h.me().unwrap().cards, vec![CardId(2)]);
            assert_eq!(h.pickers.iter().filter(|p| p.picked.is_none()).count(), 1);
            h.apply(&phase(Phase::Countdown, 3));
            assert!(h.pickers.is_empty() && !h.waiting_for_picks());
        }
    }

    #[test]
    fn timed_out_pick_closes_the_offer() {
        let mut h = hud(Phase::CardPick);
        h.apply(&offer(1, false, 0));
        h.update(9.9);
        h.apply(&GameEvent::CardPicked { id: 1, card: CardId(4), auto: true });
        assert_eq!(h.offer, None);
    }

    #[test]
    fn catch_up_offers_follow_each_other() {
        let mut h = hud(Phase::Playing);
        h.apply(&offer(1, true, 1));
        assert!(h.offer.is_some() && !h.picking_fullscreen());
        assert_eq!(h.toasts.len(), 1);
        h.choose(0);
        // The follow-up overtakes the confirmation.
        h.apply(&offer(2, true, 0));
        h.apply(&GameEvent::CardPicked { id: 1, card: CardId(1), auto: false });
        assert_eq!(h.offer.as_ref().unwrap().offer.offer_id, 2);
        assert_eq!(h.toasts.len(), 1, "announced once");
        // It survives the start of the next round.
        h.apply(&phase(Phase::Countdown, 3));
        assert!(h.offer.is_some());
        // Between rounds there is time to look at it properly.
        h.apply(&phase(Phase::CardPick, 3));
        assert!(h.picking_fullscreen());
    }

    #[test]
    fn a_lost_pick_can_be_repeated() {
        let mut h = hud(Phase::CardPick);
        h.apply(&offer(1, false, 0));
        assert!(h.choose(0).is_some());
        h.update(PICK_PATIENCE + 0.1);
        assert!(h.choose(0).is_some());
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
        assert_eq!(h.sidelined(), None, "nothing known yet");
        h.set_states([state(1, false), state(2, true)].into_iter());
        assert_eq!(h.sidelined(), Some("You'll drop in next round"));
        h.set_states([state(1, true)].into_iter());
        assert_eq!(h.sidelined(), None);
        h.apply(&died(1, Some(2), None));
        h.set_states([state(1, false)].into_iter());
        assert_eq!(h.sidelined(), Some("Out until next round"));
        h.apply(&died(1, Some(2), Some(120)));
        assert_eq!(h.sidelined(), Some("Respawning..."));
        h.apply(&phase(Phase::RoundEnd, 2));
        assert_eq!(h.sidelined(), None);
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
        h.apply(&offer(1, true, 1));
        h.apply(&phase(Phase::RoundEnd, 2));
        assert!(h.offer.is_some() && !h.picking_fullscreen(), "the result is worth seeing");
        h.apply(&phase(Phase::MatchEnd, 2));
        h.apply(&match_ended(vec![]));
        assert_eq!(h.offer, None);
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
        h.apply(&offer(5, false, 0));
        h.update(2.0);
        h.toast(ToastKind::Info, None, "x");
        h.resync(&welcome(Phase::CardPick));
        h.apply(&offer(5, false, 0));
        assert_eq!((h.offer.as_ref().unwrap().age, h.toasts.len()), (2.0, 1));
        h.resync(&welcome(Phase::Playing));
        assert_eq!(h.offer, None);
    }

    #[test]
    fn the_room_says_who_hosts() {
        let mut h = hud(Phase::Playing);
        assert!(h.hosting());
        h.apply(&GameEvent::PlayerJoined(entry(0, "Low")));
        assert!(h.hosting());
        h.apply(&GameEvent::HostChanged { id: 2 });
        assert!(!h.hosting());
    }

    #[test]
    fn stacking() {
        let c = |i| CardId(i);
        assert_eq!(stacks(&[c(2), c(1), c(2)]), vec![(c(2), 2), (c(1), 1)]);
    }
}
