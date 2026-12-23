//! The match: warmup -> (countdown -> playing -> round end -> card pick)* -> match end -> ...
//!
//! Every transition goes through [`Room::enter`], so `PhaseChanged` always comes first and the
//! details follow in the same batch.

use super::*;
use crate::bots::{Arena, choose_card};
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

/// The winners of a match, as they were when they won it.
pub(super) struct Champions {
    team: Option<u8>,
    standings: Vec<Standing>,
}

impl Champions {
    fn include(&self, id: PlayerId) -> bool {
        self.standings.iter().any(|s| s.id == id)
    }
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
            let rush = self.setup.mutators.contains(Mutators::RUSH);
            let closing = self.config.timing.closing * if rush { 0.5 } else { 1.0 };
            self.sim.set_closing(elapsed as f32 * DT / closing.max(DT));
        }
        self.sim.step();
        self.absorb();
        self.respawn_dead();
        self.answer_offers();
        self.balance_bots(false);
        self.advance_phase();
        self.grant_wishes();
        self.count_votes();
        self.flush_events();
        self.resync_silent();
    }

    fn drive_bots(&mut self) {
        self.thinking = 0;
        if self.members.values().all(|m| m.bot.is_none()) {
            return;
        }
        let (players, bullets) = (self.sim.player_states(), self.sim.bullet_states());
        let states = self.sim.prop_states();
        let defs = self.sim.props();
        let props = states.iter().filter_map(|s| Some((*s, &*defs.get(&s.id)?.def)));
        let (map, tick) = (self.sim.map(), self.sim.tick());
        let brief = self.brief();
        let mut arena = Arena::new(map, tick, self.sim.closing(), &players, &bullets, props)
            .with_brief(brief)
            .with_grid(self.grid.take())
            .with_state(
                &self.sim.crumble_states(),
                &self.sim.plate_states(),
                &self.sim.brick_states(),
            );
        let mut inputs = vec![];
        let mut bots: Vec<_> = self.members.iter_mut().filter(|(_, m)| m.bot.is_some()).collect();
        // Those who come first can think as long as they want to, so everybody has a turn at that.
        let first = tick as usize % bots.len();
        bots.rotate_left(first);
        for (&id, member) in bots {
            if let (Some(bot), Some(blob)) = (&mut member.bot, self.sim.blobs().get(&id)) {
                inputs.push((id, bot.think(&arena, id, blob.stats())));
            }
        }
        self.thinking = arena.work();
        self.grid = arena.take_grid();
        for (id, input) in inputs {
            self.sim.set_input(id, input);
        }
    }

    pub(super) fn on_event(&mut self, event: &GameEvent) {
        if !matches!(self.phase, Phase::Warmup | Phase::Playing) {
            return; // victory laps do not count
        }
        if self.phase == Phase::Warmup && self.held {
            return; // nor does passing the time until the match goes on
        }
        match *event {
            GameEvent::Damaged { id, source: Some(by), amount, .. }
                if by != id && !self.sim.truce.allies(by, id) =>
            {
                if let Some(m) = self.members.get_mut(&by) {
                    m.damage += amount as u32;
                }
            }
            GameEvent::Died { id, killer, .. } => {
                self.lose_life(id);
                self.update_entry(id, |e| e.deaths = e.deaths.saturating_add(1));
                if let Some(killer) = killer.filter(|&k| !self.sim.truce.allies(k, id)) {
                    self.update_entry(killer, |e| e.kills = e.kills.saturating_add(1));
                }
            }
            _ => {}
        }
    }

    pub(super) fn update_entry(&mut self, id: PlayerId, change: impl FnOnce(&mut RosterEntry)) {
        if let Some(m) = self.members.get_mut(&id) {
            change(&mut m.entry);
            let entry = m.entry.clone();
            self.emit(GameEvent::RosterUpdated(entry));
        }
    }

    // ---------------------------------------------------------------- blobs

    /// Fall in from the top, somewhere safe.
    pub(super) fn drop_in(&mut self, id: PlayerId) {
        let x = self.safest_spawn(id).x;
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
            Phase::Playing => match self.respawn_delay() {
                Some(delay) => (delay, SpawnKind::Respawn, self.round_shield()),
                None => return,
            },
            _ => return,
        };
        let due: Vec<PlayerId> = self
            .sim
            .blobs()
            .iter()
            .filter(|(_, b)| !b.alive() && b.dead_ticks() >= delay)
            .map(|(&id, _)| id)
            .filter(|id| self.members.get(id).is_some_and(|m| self.may_respawn(m)))
            .collect();
        for id in due {
            let pos = self.safest_spawn(id);
            self.spawn(id, pos, shield, kind);
        }
    }

    pub(super) fn living(&self) -> Vec<PlayerId> {
        self.sim.blobs().iter().filter(|(_, b)| b.alive()).map(|(&id, _)| id).collect()
    }

    /// The spawn point farthest from any living enemy, and from the hill.
    fn safest_spawn(&self, me: PlayerId) -> Vec2 {
        let enemies = self.living().into_iter().filter(|&id| !self.sim.truce.allies(id, me));
        let mut avoid: Vec<Vec2> = enemies.filter_map(|id| self.sim.blob_pos(id)).collect();
        avoid.extend(self.setup.hill.map(|h| h.pos));
        farthest_from(&self.sim.map().def.spawns, &avoid).unwrap_or_default()
    }

    // ---------------------------------------------------------------- phases

    pub fn phase(&self) -> PhaseInfo {
        let left = |end: Tick| end.saturating_sub(self.sim.tick()).min(u16::MAX as u32) as u16;
        PhaseInfo { phase: self.phase, round: self.round, ticks_left: self.phase_end.map(left) }
    }

    fn enter(&mut self, phase: Phase, seconds: Option<f32>) {
        self.absorb();
        self.phase = phase;
        self.phase_end = seconds.map(|s| self.sim.tick() + ticks(s));
        self.sim.respawn_ticks = self.respawn_delay().map(|t| t as u16);
        self.sync_truce();
        self.emit(GameEvent::PhaseChanged(self.phase()));
    }

    fn advance_phase(&mut self) {
        let tick = self.sim.tick();
        let enough = self.fighters().count() >= 2;
        let expired = self.phase_end.is_some_and(|end| tick >= end);
        let timing = &self.config.timing;
        match self.phase {
            Phase::Warmup => {
                if self.held && !enough && !self.awaited() {
                    self.start_warmup();
                } else if !enough {
                    self.phase_end = None;
                } else if self.phase_end.is_none() {
                    // Two people meeting get a moment to say hello; bots do not need one.
                    let grace = if self.player_count() > 1 { timing.warmup_grace } else { 0.0 };
                    self.phase_end = Some(tick + ticks(grace));
                } else if expired && self.held {
                    self.held = false;
                    self.start_round();
                } else if expired {
                    self.start_match();
                }
            }
            Phase::Countdown | Phase::CardPick if !enough => self.hold_match(),
            Phase::Playing if !enough && !self.awaited() => self.start_warmup(),
            Phase::Countdown => {
                if expired {
                    self.start_fighting();
                }
            }
            Phase::Playing => {
                let waited = (tick - self.playing_since) as f32 * DT;
                if let Some(winner) = self.play_mode() {
                    self.end_round(winner);
                } else if self.settling.is_none()
                    && self.sudden_death.is_none()
                    && self.patience().is_some_and(|p| waited >= p)
                {
                    self.sudden_death = Some(tick);
                    self.last_call();
                    self.emit(GameEvent::SuddenDeath);
                }
            }
            Phase::RoundEnd => match expired {
                true if self.decided() => self.end_match(false),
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
    pub(super) fn reset_match(&mut self) {
        self.round = 0;
        (self.champions, self.held) = (None, false);
        self.last_round = None;
        self.standings.clear();
        self.team_scores.fill(0);
        self.ghosts.iter_mut().for_each(Ghost::reset);
        for (&id, m) in &mut self.members {
            (m.entry.score, m.entry.kills, m.entry.deaths, m.damage) = (0, 0, 0, 0);
            m.entry.cards.clear();
            m.forgo_cards();
            m.pause = None;
            self.sim.set_stats(id, Stats::for_player(&[], self.setup.mutators));
        }
        self.emit(GameEvent::MatchReset);
    }

    /// Back to free play, when there is nobody left to play against.
    pub(super) fn start_warmup(&mut self) {
        self.reset_match();
        self.free_play();
    }

    /// One alone cannot play, but if somebody may return, neither of them should lose what they
    /// have.
    fn hold_match(&mut self) {
        if !self.awaited() || self.round == 0 {
            return self.start_warmup();
        }
        self.held = true;
        self.free_play();
    }

    fn free_play(&mut self) {
        self.sudden_death = None;
        self.sim.set_closing(0.0);
        self.adopt_settings();
        self.enter(Phase::Warmup, None);
        self.announce_setup();
        let ids: Vec<PlayerId> = self.fighters().map(|m| m.entry.id).collect();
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
        self.adopt_settings();
        self.balance_bots(true);
        self.balance_teams();
        if self.fighters().count() < 2 {
            return self.hold_match();
        }
        self.round += 1;
        self.rounds = self.rounds.wrapping_add(1);
        self.sudden_death = None;
        self.settling = None;
        self.sim.set_closing(0.0);
        self.enter(Phase::Countdown, Some(self.config.timing.countdown));
        let map = self.next_map();
        self.sim.load_map(map);
        self.prepare_mode();
        self.announce_setup();
        self.deal_cards();

        // Teams take turns, or somebody without a team would be a team of their own.
        let mut ids: Vec<PlayerId> = self.fighters().map(|m| m.entry.id).collect();
        ids.shuffle(&mut self.rng);
        let mut mates: BTreeMap<Option<u8>, usize> = BTreeMap::new();
        let turn: BTreeMap<PlayerId, usize> = ids
            .iter()
            .map(|&id| {
                let n = mates.entry(self.members[&id].entry.team).or_default();
                *n += 1;
                (id, if self.setup.teams > 0 { *n } else { 0 })
            })
            .collect();
        ids.sort_by_key(|id| turn[id]);
        // Spread out: a random first spot, then always the one farthest from those taken by
        // others; with teams, the one closest to a team-mate.
        let spawns = self.sim.map().def.spawns.clone();
        let mut free = spawns.clone();
        let mut taken: Vec<Vec2> = vec![];
        let mut homes: BTreeMap<u8, Vec2> = BTreeMap::new();
        for id in ids {
            if free.is_empty() {
                free = spawns.clone(); // more players than spots
            }
            let team = self.members[&id].entry.team;
            let home = team.and_then(|t| homes.get(&t));
            let pos = if let Some(home) = home {
                let near = |p: &Vec2| p.distance(*home);
                free.iter().copied().min_by(|a, b| near(a).total_cmp(&near(b))).unwrap_or(*home)
            } else if taken.is_empty() {
                free[self.rng.random_range(0..free.len())]
            } else {
                farthest_from(&free, &taken).unwrap_or_default()
            };
            if let Some(team) = team {
                homes.entry(team).or_insert(pos);
            }
            free.retain(|&p| p != pos);
            // Players sharing a spot are pushed apart by the physics, unless exactly equal.
            let shift = if taken.contains(&pos) { taken.len() as f32 * 0.07 } else { 0.0 };
            taken.push(pos);
            self.sim.set_frozen(id, true);
            self.spawn(id, pos + vec2(shift, 0.0), 0, SpawnKind::RoundStart);
        }
    }

    fn start_fighting(&mut self) {
        self.playing_since = self.sim.tick();
        self.settling = None;
        let limit = self.begin_mode();
        self.enter(Phase::Playing, limit);
        for &id in self.members.keys() {
            self.sim.set_frozen(id, false);
        }
    }

    fn end_round(&mut self, winner: Option<Side>) {
        self.sudden_death = None;
        self.sim.set_closing(0.0);
        self.last_round = Some(winner);
        match winner {
            Some(Side::Player(id)) => {
                if let Some(m) = self.members.get_mut(&id) {
                    m.entry.score = m.entry.score.saturating_add(1);
                }
            }
            Some(Side::Team(team)) => {
                let Some(score) = self.team_scores.get_mut(team as usize) else { return };
                *score = score.saturating_add(1);
                let mates = self.members.values_mut().filter(|m| m.entry.team == Some(team));
                mates.for_each(|m| m.entry.score = *score);
            }
            None => {}
        }
        self.enter(Phase::RoundEnd, Some(self.config.timing.round_end));
        if self.decided() {
            let (mut standings, teams) = self.rank();
            let team = teams.first().map(|t| t.team);
            match team {
                Some(_) => standings.retain(|s| self.members[&s.id].entry.team == team),
                None => standings.truncate(1),
            }
            self.champions = Some(Champions { team, standings });
        }
        self.emit(self.round_ended(winner));
    }

    pub(super) fn round_ended(&self, winner: Option<Side>) -> GameEvent {
        let scores = self.fighters().map(|m| (m.entry.id, m.entry.score)).collect();
        let (winner, team) = match winner {
            Some(Side::Player(id)) => (Some(id), None),
            Some(Side::Team(team)) => (None, Some(team)),
            None => (None, None),
        };
        GameEvent::RoundEnded { winner, scores, team, team_scores: self.team_scores.clone() }
    }

    fn team_standings(&self, standings: &[Standing]) -> Vec<TeamStanding> {
        let champions = self.champions.as_ref();
        let of = |id| match champions.filter(|c| c.include(id)) {
            Some(champions) => champions.team,
            None => self.members.get(&id).and_then(|m| m.entry.team),
        };
        let teams = self.team_scores.iter().zip(0..).map(|(&score, team)| {
            let mates = || standings.iter().filter(|s| of(s.id) == Some(team));
            let kills = mates().map(|s| s.kills).fold(0, u16::saturating_add);
            TeamStanding { team, score, kills, damage: mates().map(|s| s.damage).sum() }
        });
        let mut teams: Vec<TeamStanding> = teams.collect();
        let won = |t: &TeamStanding| champions.is_some_and(|c| c.team == Some(t.team));
        teams.sort_by_key(|t| (Reverse((won(t), t.score, t.kills, t.damage)), t.team));
        teams
    }

    /// Everybody who plays, best first, after those who have won the match: a winner who has left
    /// or only watches now has still won.
    fn rank(&self) -> (Vec<Standing>, Vec<TeamStanding>) {
        let champions = self.champions.as_ref();
        let others = self.fighters().filter(|m| champions.is_none_or(|c| !c.include(m.entry.id)));
        let mut others: Vec<Standing> = others
            .map(|m| Standing {
                id: m.entry.id,
                score: m.entry.score,
                kills: m.entry.kills,
                deaths: m.entry.deaths,
                damage: m.damage,
            })
            .collect();
        others.sort_by_key(|s| (Reverse((s.score, s.kills)), s.deaths, Reverse(s.damage), s.id));
        let mut standings = champions.map_or(vec![], |c| c.standings.clone());
        let first = standings.len();
        standings.append(&mut others);
        let teams = self.team_standings(&standings);
        let rank = |s: &Standing| {
            let team = self.members.get(&s.id).and_then(|m| m.entry.team);
            teams.iter().position(|t| Some(t.team) == team)
        };
        standings[first..].sort_by_key(rank);
        (standings, teams)
    }

    fn match_ended(&self) -> GameEvent {
        GameEvent::MatchEnded {
            standings: self.standings.clone(),
            teams: self.team_standings(&self.standings),
            cut_short: self.cut_short,
        }
    }

    /// `cut_short`: before anybody has won.
    pub(super) fn end_match(&mut self, cut_short: bool) {
        self.sudden_death = None;
        self.sim.set_closing(0.0);
        self.cut_short = cut_short;
        self.standings = self.rank().0;
        self.members.values_mut().for_each(Member::forgo_cards);
        self.ghosts.iter_mut().for_each(Ghost::forgo_cards);
        let timing = &self.config.timing;
        let time = if cut_short { timing.cut_short } else { timing.match_end };
        self.enter(Phase::MatchEnd, Some(time));
        self.emit(self.match_ended());
        // Everybody is welcome on the dance floor.
        let living = self.living();
        let ids: Vec<PlayerId> = self.fighters().map(|m| m.entry.id).collect();
        for id in ids {
            self.sim.set_frozen(id, false);
            if !living.contains(&id) {
                self.drop_in(id);
            }
        }
    }

    // ---------------------------------------------------------------- cards

    /// How many cards one gets to pick after a round.
    fn picks_per_round(&self) -> u8 {
        1 + self.settings.mutators.contains(Mutators::DOUBLE_PICKS) as u8
    }

    fn start_picking(&mut self) {
        let everybody = self.settings.mutators.contains(Mutators::WINNER_PICKS);
        let winner = self.last_round.flatten().filter(|_| !everybody);
        let picks = self.picks_per_round();
        for m in self.members.values_mut() {
            m.picks = 0;
            m.sit_out_pick(winner, picks);
        }
        self.ghosts.iter_mut().for_each(|g| g.miss_pick(winner, picks));
        self.enter(Phase::CardPick, Some(self.config.timing.card_pick));
        let deadline = self.phase_end.unwrap_or_default();
        let losers = self.fighters().filter(|m| Some(m.entry.side()) != winner);
        let ids: Vec<PlayerId> = losers.map(|m| m.entry.id).collect();
        let offered: Vec<PlayerId> =
            ids.into_iter().filter(|&id| self.regular_offers(id, picks, deadline)).collect();
        self.emit(GameEvent::PicksStarted { pickers: offered.clone() });
        for id in offered {
            self.send_offer(id);
        }
    }

    /// The first of several regular offers. Returns whether there is one.
    fn regular_offers(&mut self, id: PlayerId, picks: u8, deadline: Tick) -> bool {
        let offered = picks > 0 && self.prepare_offer(id, false, deadline);
        if let Some(m) = self.members.get_mut(&id).filter(|_| offered) {
            m.more_picks = picks - 1;
        }
        offered
    }

    /// Everybody who still has to answer a regular offer.
    pub(super) fn choosing(&self) -> Vec<PlayerId> {
        let regular = |m: &Member| m.offer.as_ref().is_some_and(|o| !o.catch_up);
        self.members.iter().filter(|(_, m)| regular(m)).map(|(&id, _)| id).collect()
    }

    /// Draws cards for a player. Returns whether there were any left to offer.
    pub(super) fn prepare_offer(&mut self, id: PlayerId, catch_up: bool, deadline: Tick) -> bool {
        let Some(m) = self.members.get_mut(&id) else { return false };
        let cards = offers::draw(&mut self.rng, &m.entry.cards, &self.settings.banned_cards);
        if cards.is_empty() {
            m.forgo_cards();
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
            more: m.owed - offer.catch_up as u8 + m.more_picks,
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
        let mut another = None;
        match m.offer.take() {
            Some(o) if o.catch_up => m.owed = m.owed.saturating_sub(1),
            Some(o) => {
                m.picks += 1;
                if m.more_picks > 0 {
                    m.more_picks -= 1;
                    another = Some(o.deadline);
                }
            }
            None => {}
        }
        self.grant_card(id, card, auto);
        if let Some(deadline) = another
            && self.prepare_offer(id, false, deadline)
        {
            return self.send_offer(id);
        }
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
            let m = &self.members[&id];
            let level = m.entry.bot_level.unwrap_or_default();
            let card = choose_card(level, &m.entry.cards, &choices, &mut self.rng);
            self.take_card(id, card, auto);
        }
    }

    // ---------------------------------------------------------------- arrivals

    /// Finds a place in the current phase for somebody who just joined, or has started to play.
    /// `fight`: whether they may enter a round that is under way.
    pub(super) fn place_newcomer(&mut self, id: PlayerId, fight: bool) {
        let mut owed = self.median_cards(id);
        self.enter_arena(id, fight);
        if self.members.get(&id).is_none_or(|m| m.entry.spectator) {
            return;
        }
        match self.phase {
            Phase::Warmup if !self.held => owed = 0,
            Phase::MatchEnd => owed = 0,
            Phase::RoundEnd if self.decided() => owed = 0,
            Phase::CardPick => match self.time_to_pick() {
                None => owed += self.picks_per_round(),
                Some(deadline) => {
                    if self.regular_offers(id, self.picks_per_round(), deadline) {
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
        let watching = self.members.get(&id).is_none_or(|m| m.entry.spectator);
        match self.phase {
            Phase::Warmup if !watching => self.drop_in(id),
            Phase::MatchEnd => {
                if !watching {
                    self.drop_in(id);
                }
                self.send_private(id, self.match_ended());
            }
            Phase::Countdown if !watching => {
                self.grant_lives(id);
                self.sim.set_frozen(id, true);
                let pos = self.safest_spawn(id);
                self.spawn(id, pos, 0, SpawnKind::RoundStart);
            }
            Phase::Playing
                if fight && !watching && self.sudden_death.is_none() && self.settling.is_none() =>
            {
                self.grant_lives(id);
                self.drop_in(id);
            }
            Phase::RoundEnd => {
                if let Some(winner) = self.last_round {
                    self.send_private(id, self.round_ended(winner));
                }
            }
            _ => {}
        }
    }

    /// Whether somebody has won the match.
    pub(super) fn decided(&self) -> bool {
        self.champions.is_some() || self.points().any(|p| p >= self.settings.points_to_win.max(1))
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

    /// What `id` lacks to the median number of cards among everybody else, as of the last
    /// completed card pick.
    fn median_cards(&self, id: PlayerId) -> u8 {
        let picking = self.phase == Phase::CardPick;
        let own = self.members.get(&id).map_or(0, |m| m.entry.cards.len());
        let others = self.fighters().filter(|m| m.entry.id != id);
        // What others are owed counts too, or two newcomers would hold each other back.
        let count = |m: &Member| {
            m.entry.cards.len() + m.owed as usize - if picking { m.picks as usize } else { 0 }
        };
        let mut counts: Vec<usize> = others.map(count).collect();
        counts.sort_unstable();
        let n = counts.len();
        let median = if n == 0 { 0 } else { (counts[(n - 1) / 2] + counts[n / 2]) / 2 };
        median.saturating_sub(own).min(30) as u8
    }
}

/// The candidate whose nearest neighbour in `others` is farthest away.
fn farthest_from(candidates: &[Vec2], others: &[Vec2]) -> Option<Vec2> {
    let gap = |p: &Vec2| others.iter().map(|o| o.distance(*p)).fold(f32::MAX, f32::min);
    candidates.iter().copied().max_by(|a, b| gap(a).total_cmp(&gap(b)))
}
