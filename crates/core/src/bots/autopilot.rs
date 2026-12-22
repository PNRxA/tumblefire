use super::{Arena, Bot, BotLevel, Brief, choose_card};
use crate::protocol::*;
use crate::stats::Stats;
use crate::ticks;
use rand::{RngExt, SeedableRng, rngs::StdRng};
use std::collections::BTreeMap;

/// Plays on behalf of a client: feed it everything the server sends, and send what it returns.
pub struct Autopilot {
    you: PlayerId,
    bot: Bot,
    rng: StdRng,
    map: MapInstance,
    props: BTreeMap<PropId, PropDef>,
    roster: BTreeMap<PlayerId, RosterEntry>,
    snapshot: Snapshot,
    phase: PhaseInfo,
    setup: RoundSetup,
    /// The current offer and when to answer it.
    offer: Option<(CardOffer, Tick)>,
    seq: u32,
}

impl Autopilot {
    pub fn new(welcome: &Welcome, level: BotLevel, seed: u64) -> Self {
        let mut pilot = Self {
            you: welcome.you,
            bot: Bot::new(seed, level),
            rng: StdRng::seed_from_u64(seed ^ 0xca2d),
            map: welcome.map.clone(),
            props: BTreeMap::new(),
            roster: welcome.roster.iter().map(|r| (r.id, r.clone())).collect(),
            snapshot: Snapshot { tick: welcome.tick, ..Default::default() },
            phase: welcome.phase,
            setup: welcome.setup.clone(),
            offer: None,
            seq: 0,
        };
        pilot.index_props();
        pilot.props.extend(welcome.extra_props.iter().cloned());
        pilot
    }

    fn index_props(&mut self) {
        let defs = self.map.def.props.iter().cloned().enumerate();
        self.props = defs.map(|(i, p)| (i as PropId, p)).collect();
    }

    pub fn phase(&self) -> PhaseInfo {
        self.phase
    }
    pub fn roster(&self) -> impl Iterator<Item = &RosterEntry> {
        self.roster.values()
    }

    pub fn observe(&mut self, msg: &ServerMsg) {
        match msg {
            ServerMsg::Snapshot(s) => self.snapshot = s.clone(),
            ServerMsg::Events(batch) => {
                for event in &batch.events {
                    self.apply(event, batch.tick);
                }
            }
            _ => {}
        }
    }

    fn apply(&mut self, event: &GameEvent, tick: Tick) {
        match event {
            GameEvent::PlayerJoined(r) | GameEvent::RosterUpdated(r) => {
                self.roster.insert(r.id, r.clone());
            }
            GameEvent::PlayerLeft { id } => {
                self.roster.remove(id);
            }
            GameEvent::PhaseChanged(phase) => self.phase = *phase,
            GameEvent::RoundSetup(setup) => self.setup = (**setup).clone(),
            GameEvent::MapChanged(map) => {
                self.map = (**map).clone();
                self.index_props();
                self.snapshot = Snapshot { tick, ..Default::default() };
            }
            GameEvent::PropSpawned { id, def } => {
                self.props.insert(*id, def.clone());
            }
            GameEvent::CardOffered(offer) => {
                self.offer = Some((offer.clone(), tick + ticks(self.rng.random_range(1.0..4.0))));
            }
            GameEvent::CardPicked { id, card, .. } => {
                if let Some(r) = self.roster.get_mut(id) {
                    r.cards.push(*card);
                }
                if *id == self.you {
                    self.offer = None;
                }
            }
            GameEvent::MatchReset => {
                self.offer = None;
                for r in self.roster.values_mut() {
                    (r.score, r.kills, r.deaths) = (0, 0, 0);
                    r.cards.clear();
                }
            }
            _ => {}
        }
    }

    fn brief(&self) -> Brief {
        let fighting = matches!(self.phase.phase, Phase::Countdown | Phase::Playing);
        Brief {
            teams: self.roster.values().filter_map(|r| Some((r.id, r.team?))).collect(),
            friendly_fire: self.setup.friendly_fire,
            harmless: self.setup.mode == Mode::HotPotato && fighting,
            hill: self.setup.hill.filter(|_| fighting),
            bomb: match self.snapshot.objective {
                Objective::Bomb { carrier, .. } => carrier,
                _ => None,
            },
        }
    }

    /// What to send now. Call it [`crate::TICK_RATE`] times per second.
    pub fn act(&mut self) -> Vec<ClientMsg> {
        let mut out = vec![];
        if let Some((offer, _)) = self.offer.take_if(|(_, at)| self.snapshot.tick >= *at) {
            let owned = self.roster.get(&self.you).map_or(&[][..], |r| &r.cards);
            let card = choose_card(self.bot.level(), owned, &offer.cards, &mut self.rng);
            let index = offer.cards.iter().position(|&c| c == card).unwrap_or(0) as u8;
            out.push(ClientMsg::PickCard { offer_id: offer.offer_id, index });
        }
        let cards = self.roster.get(&self.you).map_or(&[][..], |r| &r.cards);
        let stats = Stats::for_player(cards, self.setup.mutators);
        let s = &self.snapshot;
        let props = s.props.iter().filter_map(|p| Some((*p, self.props.get(&p.id)?)));
        let arena = Arena::new(&self.map, s.tick, s.closing.get(), &s.players, &s.bullets, props)
            .with_brief(self.brief())
            .with_state(&s.crumbles, &s.plates, &s.bricks);
        let input = self.bot.think(&arena, self.you, &stats);
        self.seq += 1;
        out.push(ClientMsg::Input(InputFrame { seq: self.seq, ..input }));
        out
    }
}
