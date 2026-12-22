//! A room with people in it who do what they are told, and remember what they were sent.
#![allow(dead_code)]

use std::collections::BTreeMap;
use tumblefire_core::protocol::*;
use tumblefire_core::room::{Room, RoomConfig, Timing};
use tumblefire_core::ticks;

/// Short enough to wait for, long enough to do something in between.
pub fn timing() -> Timing {
    Timing {
        warmup_grace: 0.2,
        countdown: 0.5,
        round_end: 0.5,
        card_pick: 6.0,
        card_pick_linger: 0.1,
        match_end: 1.0,
        catch_up_pick: 5.0,
        bot_pick: (0.1, 0.5),
        ..Default::default()
    }
}

pub fn config(bot_fill: u8) -> RoomConfig {
    RoomConfig { bot_fill, timing: timing(), ..Default::default() }
}

pub struct Game {
    pub room: Room,
    pub ids: Vec<PlayerId>,
    /// Everything each human was sent, in order.
    pub log: BTreeMap<PlayerId, Vec<GameEvent>>,
}

impl Game {
    pub fn new(config: RoomConfig, humans: usize) -> Self {
        let mut game = Self { room: Room::new(config), ids: vec![], log: BTreeMap::new() };
        for _ in 0..humans {
            game.join();
        }
        game
    }

    pub fn join(&mut self) -> PlayerId {
        let id = self.room.join("H", PlayerLook::default()).unwrap();
        self.ids.push(id);
        id
    }

    pub fn collect(&mut self) {
        for &id in &self.ids {
            for msg in self.room.drain_outbox(id) {
                if let ServerMsg::Events(batch) = msg {
                    self.log.entry(id).or_default().extend(batch.events);
                }
            }
        }
    }

    pub fn tick(&mut self) {
        self.room.tick();
        self.collect();
    }

    pub fn run(&mut self, seconds: f32) {
        (0..ticks(seconds)).for_each(|_| self.tick());
    }

    pub fn until(&mut self, phase: Phase) {
        self.until_or(phase, |_| {});
    }

    /// Ticks until the phase starts, calling `each` before every tick.
    pub fn until_or(&mut self, phase: Phase, mut each: impl FnMut(&mut Self)) {
        for _ in 0..ticks(300.0) {
            if self.phase() == phase {
                return;
            }
            each(self);
            self.tick();
        }
        panic!("{phase:?} never came, stuck in {:?}", self.room.phase());
    }

    pub fn phase(&self) -> Phase {
        self.room.phase().phase
    }

    pub fn state(&self, id: PlayerId) -> PlayerState {
        let snapshot = self.room.snapshot_for(id);
        snapshot.players.into_iter().find(|p| p.id == id).unwrap()
    }

    pub fn entry(&self, id: PlayerId) -> &RosterEntry {
        self.room.roster().find(|r| r.id == id).unwrap()
    }

    pub fn seen(&self, id: PlayerId, f: impl Fn(&GameEvent) -> bool) -> usize {
        self.log.get(&id).map_or(0, |l| l.iter().filter(|e| f(e)).count())
    }

    pub fn last_offer(&self, id: PlayerId) -> Option<CardOffer> {
        self.log.get(&id)?.iter().rev().find_map(|e| match e {
            GameEvent::CardOffered(o) => Some(o.clone()),
            _ => None,
        })
    }

    pub fn pick(&mut self, id: PlayerId, index: u8) {
        let offer_id = self.last_offer(id).expect("an offer").offer_id;
        self.room.handle_msg(id, ClientMsg::PickCard { offer_id, index });
        self.tick();
    }

    /// Ends the round in favour of `winner`, or in a draw.
    pub fn finish_round(&mut self, winner: Option<PlayerId>) {
        self.until(Phase::Playing);
        let losers: Vec<PlayerId> =
            self.room.roster().map(|r| r.id).filter(|&id| Some(id) != winner).collect();
        for id in losers {
            self.room.eliminate(id);
        }
        self.run(0.3);
        assert_eq!(self.phase(), Phase::RoundEnd);
    }
}
