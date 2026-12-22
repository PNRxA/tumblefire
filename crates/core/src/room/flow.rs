//! The match: warmup -> (countdown -> playing -> round end -> card pick)* -> match end -> ...
//!
//! Every transition goes through [`Room::enter`], so `PhaseChanged` always comes first and the
//! details follow in the same batch.

use super::*;
use crate::bots::Arena;
use crate::offers;

/// An offer waiting for an answer.
pub(super) struct Offer {
    id: u16,
    cards: Vec<CardId>,
    pub deadline: Tick,
    pub catch_up: bool,
    /// When a bot will answer.
    bot_pick_at: Option<Tick>,
}

/// Joining the card pick later than this before its end yields a catch-up card instead.
const LATE_PICK_TICKS: u32 = ticks(4.0);

impl Room {
    /// Advances one step of [`crate::DT`] seconds. The match stands still while there is nobody to
    /// play it.
    pub fn tick(&mut self) {
        self.recent.clear();
        self.clock = self.clock.wrapping_add(1);
        let forgotten = self.forget_ghosts();
        if self.deserted() {
            if forgotten && self.ghosts.is_empty() {
                self.start_over();
            }
            return;
        }
        self.drive_bots();
        for (&id, member) in &mut self.members {
            member.inputs.next(|input| self.sim.set_input(id, input));
        }
        if let Some(since) = self.sudden_death {
            let elapsed = self.sim.tick() - since;
            self.sim.set_closing(elapsed as f32 * DT / self.config.timing.closing.max(DT));
        }
        self.sim.step();
        for event in self.sim.drain_events() {
            self.pending.push(event.clone());
            self.on_event(&event);
        }
        self.respawn_dead();
        self.answer_offers();
        self.balance_bots(false);
        self.advance_phase();
        self.flush_events();
        self.resync_silent();
    }

    fn drive_bots(&mut self) {
        if self.members.values().all(|m| m.bot.is_none()) {
            return;
        }
        let (players, bullets) = (self.sim.player_states(), self.sim.bullet_states());
        let states = self.sim.prop_states();
        let defs = self.sim.props();
        let props = states.iter().filter_map(|s| Some((*s, &*defs.get(&s.id)?.def)));
        let (map, tick) = (self.sim.map(), self.sim.tick());
        let arena = Arena::new(map, tick, self.sim.closing(), &players, &bullets, props)
            .without_crumbled(&self.sim.crumble_states());
        let mut inputs = vec![];
        for (&id, member) in &mut self.members {
            if let (Some(bot), Some(blob)) = (&mut member.bot, self.sim.blobs().get(&id)) {
                inputs.push((id, bot.think(&arena, id, blob.stats())));
            }
        }
        for (id, input) in inputs {
            self.sim.set_input(id, input);
        }
    }

    fn on_event(&mut self, event: &GameEvent) {
        if !matches!(self.phase, Phase::Warmup | Phase::Playing) {
            return; // victory laps do not count
        }
        match *event {
            GameEvent::Damaged { id, source: Some(by), amount, .. } if by != id => {
                if let Some(m) = self.members.get_mut(&by) {
                    m.damage += amount as u32;
                }
            }
            GameEvent::Died { id, killer, .. } => {
                self.update_entry(id, |e| e.deaths = e.deaths.saturating_add(1));
                if let Some(killer) = killer {
                    self.update_entry(killer, |e| e.kills = e.kills.saturating_add(1));
                }
            }
            _ => {}
        }
    }

    fn update_entry(&mut self, id: PlayerId, change: impl FnOnce(&mut RosterEntry)) {
        if let Some(m) = self.members.get_mut(&id) {
            change(&mut m.entry);
            let entry = m.entry.clone();
            self.emit(GameEvent::RosterUpdated(entry));
        }
    }

    // ---------------------------------------------------------------- blobs

    /// Fall in from the top, somewhere safe.
    pub(super) fn drop_in(&mut self, id: PlayerId) {
        let x = self.safest_spawn().x;
        let top = -self.sim.map().def.half_size.y - 1.0;
        let shield = ticks(self.config.timing.drop_in_shield) as u16;
        self.spawn(id, vec2(x, top), shield, SpawnKind::DropIn);
    }

    fn spawn(&mut self, id: PlayerId, pos: Vec2, shield: u16, kind: SpawnKind) {
        if let Some(m) = self.members.get_mut(&id) {
            m.waiting = false;
            self.sim.spawn_blob(id, pos, shield, kind);
        }
    }

    /// Warmup and match end are free play. During the countdown nobody should die, but a moving
    /// platform might manage it.
    fn respawn_dead(&mut self) {
        let (delay, kind, shield) = match self.phase {
            Phase::Warmup | Phase::MatchEnd => (
                ticks(self.config.timing.respawn),
                SpawnKind::Respawn,
                ticks(self.config.timing.respawn_shield) as u16,
            ),
            Phase::Countdown => (0, SpawnKind::RoundStart, 0),
            _ => return,
        };
        let due: Vec<PlayerId> = self
            .sim
            .blobs()
            .iter()
            .filter(|(_, b)| !b.alive() && b.dead_ticks() >= delay)
            .map(|(&id, _)| id)
            .collect();
        for id in due {
            let pos = self.safest_spawn();
            self.spawn(id, pos, shield, kind);
        }
    }

    fn living(&self) -> Vec<PlayerId> {
        self.sim.blobs().iter().filter(|(_, b)| b.alive()).map(|(&id, _)| id).collect()
    }

    /// The spawn point farthest from any living blob.
    fn safest_spawn(&self) -> Vec2 {
        let alive: Vec<Vec2> =
            self.living().into_iter().filter_map(|id| self.sim.blob_pos(id)).collect();
        farthest_from(&self.sim.map().def.spawns, &alive).unwrap_or_default()
    }

    // ---------------------------------------------------------------- phases

    pub fn phase(&self) -> PhaseInfo {
        let left = |end: Tick| end.saturating_sub(self.sim.tick()).min(u16::MAX as u32) as u16;
        PhaseInfo { phase: self.phase, round: self.round, ticks_left: self.phase_end.map(left) }
    }

    fn enter(&mut self, phase: Phase, seconds: Option<f32>) {
        self.phase = phase;
        self.phase_end = seconds.map(|s| self.sim.tick() + ticks(s));
        self.sim.respawn_ticks = matches!(phase, Phase::Warmup | Phase::MatchEnd)
            .then(|| ticks(self.config.timing.respawn) as u16);
        self.emit(GameEvent::PhaseChanged(self.phase()));
    }

    fn advance_phase(&mut self) {
        let tick = self.sim.tick();
        let enough = self.members.len() >= 2;
        let expired = self.phase_end.is_some_and(|end| tick >= end);
        let timing = &self.config.timing;
        match self.phase {
            Phase::Warmup => {
                if !enough {
                    self.phase_end = None;
                } else if self.phase_end.is_none() {
                    // Two people meeting get a moment to say hello; bots do not need one.
                    let grace = if self.human_count() > 1 { timing.warmup_grace } else { 0.0 };
                    self.phase_end = Some(tick + ticks(grace));
                } else if expired {
                    self.start_match();
                }
            }
            Phase::Countdown | Phase::Playing | Phase::CardPick if !enough => self.start_warmup(),
            Phase::Countdown => {
                if expired {
                    self.start_fighting();
                }
            }
            Phase::Playing => {
                let living = self.living();
                if living.len() <= 1 {
                    let since = *self.settling.get_or_insert(tick);
                    if living.is_empty() || tick - since >= ticks(timing.settle) {
                        self.end_round(living.first().copied());
                    }
                } else if self.sudden_death.is_none()
                    && tick - self.playing_since >= ticks(timing.sudden_death_after)
                {
                    self.sudden_death = Some(tick);
                    self.emit(GameEvent::SuddenDeath);
                }
            }
            Phase::RoundEnd => match expired {
                true if self.decided() => self.end_match(),
                true => self.start_picking(),
                false => {}
            },
            Phase::CardPick => {
                let choosing = self.choosing();
                if choosing.is_empty() {
                    // Cut the rest short.
                    let soon = tick + ticks(timing.card_pick_linger);
                    self.phase_end = self.phase_end.map(|end| end.min(soon));
                }
                if expired && choosing.is_empty() {
                    self.start_round();
                }
            }
            Phase::MatchEnd => {
                if expired {
                    self.start_match();
                }
            }
        }
    }

    /// Clears everything a match accumulates.
    fn reset_match(&mut self) {
        self.round = 0;
        self.last_round = None;
        self.standings.clear();
        self.ghosts.iter_mut().for_each(Ghost::reset);
        for (&id, m) in &mut self.members {
            (m.entry.score, m.entry.kills, m.entry.deaths, m.damage) = (0, 0, 0, 0);
            m.entry.cards.clear();
            m.offer = None;
            m.owed = 0;
            self.sim.set_stats(id, Stats::default());
        }
        self.emit(GameEvent::MatchReset);
    }

    /// Back to free play, when there is nobody left to play against.
    pub(super) fn start_warmup(&mut self) {
        self.reset_match();
        self.sudden_death = None;
        self.sim.set_closing(0.0);
        self.enter(Phase::Warmup, None);
        let ids: Vec<PlayerId> = self.members.keys().copied().collect();
        let living = self.living();
        for id in ids {
            self.sim.set_frozen(id, false);
            if !living.contains(&id) {
                self.drop_in(id);
            }
        }
    }

    fn start_match(&mut self) {
        self.reset_match();
        self.start_round();
    }

    /// Next map, everybody at a spawn point, nobody able to move yet.
    fn start_round(&mut self) {
        self.balance_bots(true);
        if self.members.len() < 2 {
            return self.start_warmup();
        }
        self.round += 1;
        self.rounds = self.rounds.wrapping_add(1);
        self.sudden_death = None;
        self.sim.set_closing(0.0);
        self.enter(Phase::Countdown, Some(self.config.timing.countdown));
        let map = self.next_map();
        self.sim.load_map(map);

        let mut ids: Vec<PlayerId> = self.members.keys().copied().collect();
        ids.shuffle(&mut self.rng);
        // Spread out: a random first spot, then always the one farthest from those taken.
        let spawns = self.sim.map().def.spawns.clone();
        let mut free = spawns.clone();
        let mut taken: Vec<Vec2> = vec![];
        for id in ids {
            if free.is_empty() {
                free = spawns.clone(); // more players than spots
            }
            let pos = if taken.is_empty() {
                free[self.rng.random_range(0..free.len())]
            } else {
                farthest_from(&free, &taken).unwrap_or_default()
            };
            free.retain(|&p| p != pos);
            // Players sharing a spot are pushed apart by the physics, unless exactly equal.
            let shift = if taken.contains(&pos) { taken.len() as f32 * 0.07 } else { 0.0 };
            taken.push(pos);
            self.sim.set_frozen(id, true);
            self.spawn(id, pos + vec2(shift, 0.0), 0, SpawnKind::RoundStart);
        }
    }

    /// Draws from a shuffled bag, never the same map twice in a row (if there are others).
    pub(super) fn next_map(&mut self) -> MapDef {
        if self.map_bag.is_empty() {
            self.map_bag = (0..self.config.maps.len()).collect();
            self.map_bag.shuffle(&mut self.rng);
            if self.map_bag.len() > 1 && self.map_bag.last() == self.last_map.as_ref() {
                self.map_bag.rotate_right(1);
            }
        }
        let index = self.map_bag.pop().expect("a room has at least one map");
        self.last_map = Some(index);
        self.config.maps[index].clone()
    }

    fn start_fighting(&mut self) {
        self.playing_since = self.sim.tick();
        self.settling = None;
        self.enter(Phase::Playing, None);
        for &id in self.members.keys() {
            self.sim.set_frozen(id, false);
        }
    }

    fn end_round(&mut self, winner: Option<PlayerId>) {
        self.sudden_death = None;
        self.sim.set_closing(0.0);
        self.last_round = Some(winner);
        if let Some(m) = winner.and_then(|id| self.members.get_mut(&id)) {
            m.entry.score = m.entry.score.saturating_add(1);
        }
        self.enter(Phase::RoundEnd, Some(self.config.timing.round_end));
        self.emit(self.round_ended(winner));
    }

    pub(super) fn round_ended(&self, winner: Option<PlayerId>) -> GameEvent {
        let scores = self.roster().map(|r| (r.id, r.score)).collect();
        GameEvent::RoundEnded { winner, scores }
    }

    fn end_match(&mut self) {
        let mut standings: Vec<Standing> = self
            .members
            .values()
            .map(|m| Standing {
                id: m.entry.id,
                score: m.entry.score,
                kills: m.entry.kills,
                deaths: m.entry.deaths,
                damage: m.damage,
            })
            .collect();
        standings.sort_by_key(|s| (Reverse((s.score, s.kills)), s.deaths, Reverse(s.damage), s.id));
        self.standings = standings.clone();
        for m in self.members.values_mut() {
            m.offer = None;
            m.owed = 0;
        }
        self.ghosts.iter_mut().for_each(Ghost::forgo_cards);
        self.enter(Phase::MatchEnd, Some(self.config.timing.match_end));
        self.emit(GameEvent::MatchEnded { standings });
        // Everybody is welcome on the dance floor.
        let living = self.living();
        let ids: Vec<PlayerId> = self.members.keys().copied().collect();
        for id in ids.into_iter().filter(|id| !living.contains(id)) {
            self.drop_in(id);
        }
    }

    // ---------------------------------------------------------------- cards

    fn start_picking(&mut self) {
        let winner = self.last_round.flatten();
        for m in self.members.values_mut() {
            m.picked = false;
        }
        self.ghosts.iter_mut().for_each(|g| g.miss_pick(winner));
        self.enter(Phase::CardPick, Some(self.config.timing.card_pick));
        let deadline = self.phase_end.unwrap_or_default();
        let ids: Vec<PlayerId> =
            self.members.keys().copied().filter(|&id| Some(id) != winner).collect();
        let offered: Vec<PlayerId> =
            ids.into_iter().filter(|&id| self.prepare_offer(id, false, deadline)).collect();
        self.emit(GameEvent::PicksStarted { pickers: offered.clone() });
        for id in offered {
            self.send_offer(id);
        }
    }

    /// Everybody who still has to answer a regular offer.
    pub(super) fn choosing(&self) -> Vec<PlayerId> {
        let regular = |m: &Member| m.offer.as_ref().is_some_and(|o| !o.catch_up);
        self.members.iter().filter(|(_, m)| regular(m)).map(|(&id, _)| id).collect()
    }

    /// Draws cards for a player. Returns whether there were any left to offer.
    pub(super) fn prepare_offer(&mut self, id: PlayerId, catch_up: bool, deadline: Tick) -> bool {
        let Some(m) = self.members.get_mut(&id) else { return false };
        let cards = offers::draw(&mut self.rng, &m.entry.cards);
        if cards.is_empty() {
            (m.offer, m.owed) = (None, 0);
            return false;
        }
        self.next_offer = self.next_offer.wrapping_add(1);
        let (lo, hi) = self.config.timing.bot_pick;
        let bot_pick_at = m.bot.is_some().then(|| {
            self.sim.tick() + ticks(if hi > lo { self.rng.random_range(lo..hi) } else { lo })
        });
        m.offer = Some(Offer { id: self.next_offer, cards, deadline, catch_up, bot_pick_at });
        true
    }

    pub(super) fn send_offer(&mut self, id: PlayerId) {
        if let Some(event) = self.offer_event(id) {
            self.send_private(id, event);
        }
    }

    pub(super) fn offer_event(&self, id: PlayerId) -> Option<GameEvent> {
        let m = self.members.get(&id)?;
        let offer = m.offer.as_ref()?;
        Some(GameEvent::CardOffered(CardOffer {
            offer_id: offer.id,
            cards: offer.cards.clone(),
            ticks_left: offer.deadline.saturating_sub(self.sim.tick()).min(u16::MAX as u32) as u16,
            catch_up: offer.catch_up,
            // `owed` includes a catch-up offer being shown.
            more: m.owed - offer.catch_up as u8,
        }))
    }

    /// Shows the next catch-up offer unless something is being offered already.
    pub(super) fn offer_catch_up(&mut self, id: PlayerId) {
        let deadline = self.sim.tick() + ticks(self.config.timing.catch_up_pick);
        if self.members.get(&id).is_some_and(|m| m.owed > 0 && m.offer.is_none())
            && self.prepare_offer(id, true, deadline)
        {
            self.send_offer(id);
        }
    }

    pub(super) fn pick_card(&mut self, id: PlayerId, offer_id: u16, index: u8) {
        let offer = self.members.get(&id).and_then(|m| m.offer.as_ref());
        match offer.filter(|o| o.id == offer_id).map(|o| o.cards.get(index as usize)) {
            Some(Some(&card)) => self.take_card(id, card, false),
            Some(None) => self.refuse(id, "no such card in the offer"),
            // Clicking just as the timer runs out is not worth more than this.
            None => self.refuse(id, "that offer is no longer open"),
        }
    }

    fn take_card(&mut self, id: PlayerId, card: CardId, auto: bool) {
        let Some(m) = self.members.get_mut(&id) else { return };
        match m.offer.take() {
            Some(o) if o.catch_up => m.owed = m.owed.saturating_sub(1),
            Some(_) => m.picked = true,
            None => {}
        }
        self.grant_card(id, card, auto);
        self.offer_catch_up(id);
    }

    /// Bots make up their minds; whoever runs out of time gets a random card.
    fn answer_offers(&mut self) {
        let tick = self.sim.tick();
        let due: Vec<PlayerId> = self
            .members
            .iter()
            .filter(|(_, m)| {
                m.offer
                    .as_ref()
                    .is_some_and(|o| tick >= o.deadline || o.bot_pick_at.is_some_and(|t| tick >= t))
            })
            .map(|(&id, _)| id)
            .collect();
        for id in due {
            let Some(offer) = self.members[&id].offer.as_ref() else { continue };
            let (auto, choices) = (offer.bot_pick_at.is_none(), offer.cards.clone());
            let card = choices[self.rng.random_range(0..choices.len())];
            self.take_card(id, card, auto);
        }
    }

    // ---------------------------------------------------------------- arrivals

    /// Finds a place in the current phase for somebody who just joined.
    pub(super) fn place_newcomer(&mut self, id: PlayerId, bot: bool) {
        let mut owed = self.median_cards(id);
        // A bot appearing out of thin air in the middle of a fight would be unfair.
        self.enter_arena(id, !bot);
        match self.phase {
            Phase::Warmup | Phase::MatchEnd => owed = 0,
            Phase::RoundEnd if self.decided() => owed = 0,
            Phase::CardPick => match self.time_to_pick() {
                None => owed += 1,
                Some(deadline) => {
                    if self.prepare_offer(id, false, deadline) {
                        self.announce_pickers();
                    }
                }
            },
            _ => {}
        }
        if let Some(m) = self.members.get_mut(&id) {
            m.owed = owed;
        }
        self.send_offer(id);
        self.offer_catch_up(id);
    }

    /// Puts somebody who just joined into the arena, if this is a good time, and tells them what
    /// the `Welcome` does not. `fight`: whether they may enter a round that is under way.
    pub(super) fn enter_arena(&mut self, id: PlayerId, fight: bool) {
        match self.phase {
            Phase::Warmup => self.drop_in(id),
            Phase::MatchEnd => {
                self.drop_in(id);
                let standings = self.standings.clone();
                self.send_private(id, GameEvent::MatchEnded { standings });
            }
            Phase::Countdown => {
                self.sim.set_frozen(id, true);
                let pos = self.safest_spawn();
                self.spawn(id, pos, 0, SpawnKind::RoundStart);
            }
            Phase::Playing if fight && self.sudden_death.is_none() && self.settling.is_none() => {
                self.drop_in(id);
            }
            Phase::RoundEnd => {
                if let Some(winner) = self.last_round {
                    self.send_private(id, self.round_ended(winner));
                }
            }
            Phase::Playing | Phase::CardPick => {}
        }
    }

    /// Whether somebody has won the match.
    pub(super) fn decided(&self) -> bool {
        self.roster().any(|r| r.score >= self.config.points_to_win.max(1))
    }

    /// The deadline for regular offers, unless it is too late for another one.
    pub(super) fn time_to_pick(&self) -> Option<Tick> {
        let deadline = self.phase_end.filter(|_| self.phase == Phase::CardPick)?;
        (deadline.saturating_sub(self.sim.tick()) >= LATE_PICK_TICKS).then_some(deadline)
    }

    /// An updated list for everybody, when somebody joins in the middle of the card pick.
    pub(super) fn announce_pickers(&mut self) {
        self.emit(GameEvent::PicksStarted { pickers: self.choosing() });
    }

    /// Median number of cards among everybody but `id`, as of the last completed card pick.
    fn median_cards(&self, id: PlayerId) -> u8 {
        let picking = self.phase == Phase::CardPick;
        let mut counts: Vec<usize> = self
            .members
            .iter()
            .filter(|&(&other, _)| other != id)
            // What others are owed counts too, or two newcomers would hold each other back.
            .map(|(_, m)| m.entry.cards.len() + m.owed as usize - (picking && m.picked) as usize)
            .collect();
        counts.sort_unstable();
        let n = counts.len();
        if n == 0 { 0 } else { ((counts[(n - 1) / 2] + counts[n / 2]) / 2).min(30) as u8 }
    }
}

/// The candidate whose nearest neighbour in `others` is farthest away.
fn farthest_from(candidates: &[Vec2], others: &[Vec2]) -> Option<Vec2> {
    let gap = |p: &Vec2| others.iter().map(|o| o.distance(*p)).fold(f32::MAX, f32::min);
    candidates.iter().copied().max_by(|a, b| gap(a).total_cmp(&gap(b)))
}
