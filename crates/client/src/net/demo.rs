//! Scripted scenes for looking at the interface: a real room provides the moving arena, while
//! match flow, scores and cards are made up here. Every scene is the same on every run.

use super::{Backend, Local, NetEvent};
use tumblefire_core::cards::{CARDS, CardId, Rarity};
use tumblefire_core::protocol::*;
use tumblefire_core::room::RoomConfig;
use tumblefire_core::ticks;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scenario {
    /// The middle of a round, nothing special.
    Round,
    /// Next round: "ROUND 4", 3-2-1, go.
    Countdown,
    /// You win a round, which puts you at match point.
    RoundEnd,
    /// You and two others choose cards.
    CardPick,
    /// You joined late: three cards to choose while playing.
    CatchUp,
    /// You won the round and wait for the others to choose.
    Waiting,
    MatchEnd,
    SuddenDeath,
    /// Kills of every kind, people coming and going.
    KillFeed,
    /// You are out until the next round.
    Spectate,
}

impl Scenario {
    const ALL: [(&str, Self); 10] = [
        ("round", Self::Round),
        ("countdown", Self::Countdown),
        ("roundend", Self::RoundEnd),
        ("cardpick", Self::CardPick),
        ("catchup", Self::CatchUp),
        ("waiting", Self::Waiting),
        ("matchend", Self::MatchEnd),
        ("suddendeath", Self::SuddenDeath),
        ("killfeed", Self::KillFeed),
        ("spectate", Self::Spectate),
    ];
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(n, _)| *n == name).map(|&(_, s)| s)
    }
}

const PLAYERS: u8 = 6;
const POINTS_TO_WIN: u8 = 5;

pub struct Demo {
    scenario: Scenario,
    local: Local,
    you: PlayerId,
    /// Ticks since the first message.
    clock: u32,
    room_tick: Tick,
    /// What the client should believe; the room's own version is discarded.
    roster: Vec<RosterEntry>,
    phase: PhaseInfo,
    /// When the phase ends.
    phase_ends: Option<u32>,
    sudden_since: Option<u32>,
    /// Shown as dead.
    dead: Vec<PlayerId>,
    offer: Option<(CardOffer, u32)>,
    next_offer: u16,
    events: Vec<GameEvent>,
}

/// A deterministic hand of `n` cards with as many different rarities as there are.
fn hand(seed: usize, n: usize) -> Vec<CardId> {
    let of = |r: Rarity| CARDS.iter().filter(move |c| c.rarity == r).map(|c| c.id);
    let (common, uncommon, rare): (Vec<_>, Vec<_>, Vec<_>) =
        (of(Rarity::Common).collect(), of(Rarity::Uncommon).collect(), of(Rarity::Rare).collect());
    let mut out = vec![];
    for (i, pool) in [&uncommon, &rare, &common, &common, &uncommon].iter().cycle().enumerate() {
        if out.len() == n {
            break;
        }
        if !pool.is_empty() {
            out.push(pool[(seed * 7 + i * 3) % pool.len()]);
        }
    }
    out
}

impl Demo {
    pub fn new(hello: Hello, scenario: Scenario) -> Self {
        let config = RoomConfig {
            code: "PLUM".into(),
            points_to_win: POINTS_TO_WIN,
            bot_fill: PLAYERS,
            seed: 7,
            ..Default::default()
        };
        Self {
            scenario,
            local: Local::new(hello, config),
            you: 0,
            clock: 0,
            room_tick: 0,
            roster: vec![],
            phase: PhaseInfo { phase: Phase::Playing, round: 3, ticks_left: None },
            phase_ends: None,
            sudden_since: None,
            dead: vec![],
            offer: None,
            next_offer: 1,
            events: vec![],
        }
    }

    /// The `i`th other player.
    fn other(&self, i: usize) -> PlayerId {
        let others: Vec<_> =
            self.roster.iter().map(|r| r.id).filter(|&id| id != self.you).collect();
        others[i % others.len()]
    }

    fn set_phase(&mut self, phase: Phase, seconds: Option<f32>) {
        let round = self.phase.round + (phase == Phase::Countdown) as u16;
        self.phase = PhaseInfo { phase, round, ticks_left: seconds.map(|s| ticks(s) as u16) };
        self.phase_ends = seconds.map(|s| self.clock + ticks(s));
        self.events.push(GameEvent::PhaseChanged(self.phase));
    }

    fn end_round(&mut self, winner: Option<PlayerId>) {
        for r in &mut self.roster {
            r.score += (Some(r.id) == winner) as u8;
        }
        let scores = self.roster.iter().map(|r| (r.id, r.score)).collect();
        self.set_phase(Phase::RoundEnd, Some(4.0));
        self.events.push(GameEvent::RoundEnded { winner, scores });
    }

    fn offer(&mut self, seconds: f32, catch_up: bool, more: u8) {
        let ticks_left = ticks(seconds) as u16;
        let offer_id = self.next_offer;
        self.next_offer += 1;
        let cards = hand(offer_id as usize, 3);
        let offer = CardOffer { offer_id, cards, ticks_left, catch_up, more };
        self.events.push(GameEvent::CardOffered(offer.clone()));
        self.offer = Some((offer, self.clock + ticks_left as u32));
    }

    fn pick(&mut self, id: PlayerId, card: CardId, auto: bool) {
        if let Some(r) = self.roster.iter_mut().find(|r| r.id == id) {
            r.cards.push(card);
        }
        self.events.push(GameEvent::CardPicked { id, card, auto });
    }

    fn pick_mine(&mut self, index: usize, auto: bool) {
        let Some((offer, _)) = self.offer.take() else { return };
        self.pick(self.you, offer.cards[index.min(offer.cards.len() - 1)], auto);
        if offer.more > 0 {
            self.offer(20.0, offer.catch_up, offer.more - 1);
        }
    }

    fn kill(&mut self, victim: PlayerId, killer: Option<PlayerId>, cause: DamageKind) {
        for r in &mut self.roster {
            r.deaths += (r.id == victim) as u16;
            r.kills += (Some(r.id) == killer && r.id != victim) as u16;
        }
        self.events.push(GameEvent::Died {
            id: victim,
            killer,
            cause,
            pos: QVec::default(),
            dir: QAngle::default(),
            respawn_ticks: None,
        });
        let changed = self.roster.iter().filter(|r| r.id == victim || Some(r.id) == killer);
        self.events.extend(changed.cloned().map(GameEvent::RosterUpdated));
    }

    /// The part of the script for this tick.
    fn script(&mut self) {
        let clock = self.clock;
        let at = |s: f32| clock == ticks(s);
        let picks = [(1usize, 2.4), (3, 4.6), (2, 9.0)];
        match self.scenario {
            Scenario::Countdown if at(0.5) => self.set_phase(Phase::Countdown, Some(4.0)),
            Scenario::RoundEnd if at(0.5) => {
                self.kill(self.other(1), Some(self.you), DamageKind::Bullet);
                self.dead = self.roster.iter().map(|r| r.id).filter(|&i| i != self.you).collect();
            }
            Scenario::RoundEnd if at(1.0) => self.end_round(Some(self.you)),
            Scenario::CardPick if at(0.3) => {
                self.set_phase(Phase::CardPick, Some(20.0));
                let others = [self.other(1), self.other(2), self.other(3), self.other(4)];
                let pickers = others.into_iter().chain([self.you]).collect();
                self.events.push(GameEvent::PicksStarted { pickers });
                self.offer(20.0, false, 0);
            }
            Scenario::Waiting if at(0.3) => {
                self.set_phase(Phase::CardPick, Some(20.0));
                let pickers = (0..5).map(|i| self.other(i)).collect();
                self.events.push(GameEvent::PicksStarted { pickers });
            }
            Scenario::CardPick | Scenario::Waiting => {
                if let Some(&(who, _)) = picks.iter().find(|&&(_, s)| at(s)) {
                    self.pick(self.other(who), hand(who, 2)[who % 2], false);
                }
            }
            Scenario::CatchUp if at(0.5) => self.offer(25.0, true, 2),
            Scenario::MatchEnd if at(0.5) => {
                self.set_phase(Phase::MatchEnd, Some(12.0));
                let mut standings: Vec<Standing> = self
                    .roster
                    .iter()
                    .map(|r| Standing {
                        id: r.id,
                        score: r.score + (r.id == self.you) as u8,
                        kills: r.kills,
                        deaths: r.deaths,
                        damage: r.kills as u32 * 93 + r.deaths as u32 * 41,
                    })
                    .collect();
                standings.sort_by_key(|s| (std::cmp::Reverse(s.score), std::cmp::Reverse(s.kills)));
                self.events.push(GameEvent::MatchEnded { standings });
            }
            Scenario::SuddenDeath if at(1.0) => {
                self.sudden_since = Some(self.clock);
                self.events.push(GameEvent::SuddenDeath);
            }
            Scenario::KillFeed => {
                let you = self.you;
                let o = |i| self.other(i);
                let deaths = [
                    (0.6, o(0), Some(o(1)), DamageKind::Fire),
                    (1.0, o(2), Some(you), DamageKind::Bullet),
                    (1.4, o(3), Some(o(1)), DamageKind::Explosion),
                    (1.8, o(1), None, DamageKind::Lava),
                    (2.2, o(4), Some(o(4)), DamageKind::RingOut),
                ];
                if let Some(&(_, id, killer, cause)) = deaths.iter().find(|d| at(d.0)) {
                    self.kill(id, killer, cause);
                    self.dead.push(id);
                }
                if at(1.2) {
                    let look = PlayerLook { color: 6, face: 3, hat: 2 };
                    let (id, name) = (200, "Mochi".to_string());
                    let entry = RosterEntry {
                        id,
                        name,
                        look,
                        bot: false,
                        score: 0,
                        kills: 0,
                        deaths: 0,
                        cards: vec![],
                    };
                    self.roster.push(entry.clone());
                    self.events.push(GameEvent::PlayerJoined(entry));
                }
                if at(2.0) {
                    let id = self.roster.iter().rfind(|r| r.bot).expect("there are bots").id;
                    self.roster.retain(|r| r.id != id);
                    self.events.push(GameEvent::PlayerLeft { id });
                }
            }
            Scenario::Spectate if at(0.6) => {
                let killer = self.other(0);
                self.kill(self.you, Some(killer), DamageKind::Explosion);
                self.dead.push(self.you);
            }
            _ => {}
        }
        self.follow_up();
    }

    /// What happens by itself: timeouts and the usual order of phases.
    fn follow_up(&mut self) {
        if self.offer.as_ref().is_some_and(|&(_, until)| self.clock >= until) {
            self.pick_mine(0, true);
        }
        if self.phase_ends.is_none_or(|t| self.clock < t) {
            return;
        }
        match self.phase.phase {
            Phase::Countdown => self.set_phase(Phase::Playing, None),
            Phase::MatchEnd => {
                for r in &mut self.roster {
                    (r.score, r.kills, r.deaths) = (0, 0, 0);
                    r.cards.clear();
                }
                self.events.push(GameEvent::MatchReset);
                self.phase.round = 0;
                self.set_phase(Phase::Countdown, Some(4.0));
            }
            _ => {
                self.dead.clear();
                self.set_phase(Phase::Countdown, Some(4.0));
            }
        }
    }

    fn welcome(&mut self, w: &mut Welcome) {
        self.you = w.you;
        self.room_tick = w.tick;
        for (i, r) in w.roster.iter_mut().enumerate() {
            r.bot = i >= 3;
            r.look.face = i as u8;
            r.look.hat = [0, 1, 2, 3, 4, 5, 6, 7][i % 8];
            r.score = [4, 3, 1, 2, 4, 0, 1, 2][i % 8]
                - (i == 0 && self.scenario == Scenario::RoundEnd) as u8;
            r.kills = [9, 7, 3, 5, 8, 2, 4, 1][i % 8];
            r.deaths = [4, 6, 8, 5, 5, 9, 7, 3][i % 8];
            r.cards = hand(i + 1, [6, 3, 4, 2, 1, 5, 3, 2][i % 8]);
        }
        if self.scenario == Scenario::CatchUp {
            w.roster[0].score = 0;
            w.roster[0].cards.clear();
        }
        w.phase = self.phase;
        self.roster = w.roster.clone();
    }
}

/// Things the script decides.
fn is_match_flow(e: &GameEvent) -> bool {
    matches!(
        e,
        GameEvent::PlayerJoined(_)
            | GameEvent::PlayerLeft { .. }
            | GameEvent::RosterUpdated(_)
            | GameEvent::PhaseChanged(_)
            | GameEvent::RoundEnded { .. }
            | GameEvent::PicksStarted { .. }
            | GameEvent::CardOffered(_)
            | GameEvent::CardPicked { .. }
            | GameEvent::SuddenDeath
            | GameEvent::MatchEnded { .. }
            | GameEvent::MatchReset
            | GameEvent::Died { .. }
    )
}

impl Backend for Demo {
    fn send(&mut self, msg: ClientMsg) {
        match msg {
            ClientMsg::PickCard { offer_id, index } => {
                if self.offer.as_ref().is_some_and(|(o, _)| o.offer_id == offer_id) {
                    self.pick_mine(index as usize, false);
                }
            }
            ClientMsg::SetProfile { .. } => {}
            msg => self.local.send(msg),
        }
    }

    fn poll(&mut self, dt: f64) -> Vec<NetEvent> {
        let mut out = vec![];
        for event in self.local.poll(dt) {
            let NetEvent::Message(mut msg) = event else { continue };
            match &mut msg {
                ServerMsg::Welcome(w) => {
                    // The bots arrive just after the player; the script wants everyone.
                    **w = self.local.welcome();
                    self.welcome(w);
                }
                ServerMsg::Events(batch) => {
                    batch.events.retain(|e| !is_match_flow(e));
                    self.room_tick = self.room_tick.max(batch.tick);
                }
                ServerMsg::Snapshot(s) => {
                    // Snapshots come at a fixed rate: use them as the script's clock.
                    for _ in 0..s.tick.saturating_sub(self.room_tick) {
                        self.clock += 1;
                        self.script();
                    }
                    self.room_tick = s.tick;
                    let left = self.phase_ends.map(|t| t.saturating_sub(self.clock) as u16);
                    s.phase = PhaseInfo { ticks_left: left, ..self.phase };
                    let since = self.sudden_since.map_or(0, |t| self.clock - t);
                    s.closing = (since as f32 / ticks(20.0) as f32).min(0.8).into();
                    for p in s.players.iter_mut().filter(|p| self.dead.contains(&p.id)) {
                        p.flags.remove(PlayerFlags::ALIVE);
                    }
                    let events = std::mem::take(&mut self.events);
                    if !events.is_empty() {
                        let batch = EventBatch { tick: s.tick, events };
                        out.push(NetEvent::Message(ServerMsg::Events(batch)));
                    }
                }
                _ => {}
            }
            out.push(NetEvent::Message(msg));
        }
        out
    }

    fn now(&self) -> Option<f64> {
        self.local.now()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hello() -> Hello {
        let room = RoomSelector::Quick;
        let (name, look) = ("Ada".into(), PlayerLook::default());
        Hello { version: PROTOCOL_VERSION, name, look, room, rejoin: None }
    }

    fn run(demo: &mut Demo, seconds: f32) -> Vec<GameEvent> {
        let mut events = vec![];
        for _ in 0..ticks(seconds) {
            for e in demo.poll(1.0 / 60.0) {
                if let NetEvent::Message(ServerMsg::Events(b)) = e {
                    events.extend(b.events);
                }
            }
        }
        events
    }

    #[test]
    fn every_scenario_plays() {
        for (name, scenario) in Scenario::ALL {
            let mut demo = Demo::new(hello(), scenario);
            let events = run(&mut demo, 6.0);
            assert_eq!(demo.roster.len(), PLAYERS as usize, "{name}");
            let quiet = scenario == Scenario::Round;
            assert!(quiet != events.iter().any(is_match_flow), "{name}: {events:?}");
        }
    }

    #[test]
    fn picking_catch_up_cards() {
        let mut demo = Demo::new(hello(), Scenario::CatchUp);
        let offer = |events: Vec<GameEvent>| {
            events.into_iter().find_map(|e| match e {
                GameEvent::CardOffered(o) => Some(o),
                _ => None,
            })
        };
        let first = offer(run(&mut demo, 1.0)).unwrap();
        assert_eq!((first.cards.len(), first.more), (3, 2));
        demo.send(ClientMsg::PickCard { offer_id: 999, index: 0 });
        assert!(offer(run(&mut demo, 0.2)).is_none());
        demo.send(ClientMsg::PickCard { offer_id: first.offer_id, index: 1 });
        assert_eq!(offer(run(&mut demo, 0.2)).unwrap().more, 1);
        assert_eq!(demo.roster[0].cards, vec![first.cards[1]]);
    }
}
