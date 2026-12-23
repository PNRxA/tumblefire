//! People: chatting, watching, and getting rid of each other.

use super::*;

const CHAT_COOLDOWN: u32 = ticks(1.5);
/// Fewer people than this cannot vote.
const MIN_VOTERS: usize = 3;
const MAX_BARRED: usize = 64;

pub(super) struct Vote {
    by: PlayerId,
    target: PlayerId,
    /// On [`Room::clock`].
    until: u32,
    votes: BTreeMap<PlayerId, bool>,
    /// Whether the target could vote as well when it began. They count as long as it lasts, or
    /// leaving or watching would be a way out.
    counted: bool,
    /// As last reported.
    shown: (u8, u8, u8),
}

impl Room {
    pub(super) fn chat(&mut self, id: PlayerId, preset: u8) {
        if preset as usize >= CHAT_PRESETS.len() {
            return self.refuse(id, "there is no such phrase");
        }
        let clock = self.clock;
        let Some(m) = self.members.get_mut(&id) else { return };
        if m.last_chat.is_none_or(|t| clock.wrapping_sub(t) >= CHAT_COOLDOWN) {
            m.last_chat = Some(clock);
            self.emit(GameEvent::Chat { id, preset });
        }
    }

    // ---------------------------------------------------------------- watching

    pub(super) fn spectator_count(&self) -> usize {
        self.members.values().filter(|m| m.entry.spectator).count()
    }

    pub(super) fn wish_to_spectate(&mut self, id: PlayerId, watch: bool) {
        let Some(m) = self.members.get_mut(&id) else { return };
        m.wants = None;
        if m.entry.spectator == watch {
            return;
        }
        if let Err(why) = self.can_switch(watch) {
            return self.refuse(id, why);
        }
        if matches!(self.phase, Phase::Countdown | Phase::Playing) {
            self.members.get_mut(&id).expect("checked above").wants = Some(watch);
        } else {
            self.switch(id, watch);
        }
    }

    fn can_switch(&self, watch: bool) -> Result<(), &'static str> {
        if watch && self.spectator_count() >= MAX_SPECTATORS {
            return Err("there are too many spectators");
        }
        if !watch && self.player_count() >= self.settings.max_players as usize {
            return Err("the room is full");
        }
        Ok(())
    }

    /// Does what people have asked for during the round.
    pub(super) fn grant_wishes(&mut self) {
        if matches!(self.phase, Phase::Countdown | Phase::Playing) {
            return;
        }
        let wishes = self.members.iter().filter_map(|(&id, m)| Some((id, m.wants?)));
        for (id, watch) in wishes.collect::<Vec<_>>() {
            self.wish_to_spectate(id, watch);
        }
    }

    fn switch(&mut self, id: PlayerId, watch: bool) {
        if watch {
            let Some(m) = self.members.get_mut(&id) else { return };
            m.stop_playing(self.clock, 0);
            m.entry.spectator = true;
            m.entry.team = None;
            m.waiting = true;
            let entry = m.entry.clone();
            self.sim.remove_blob(id);
            self.emit(GameEvent::RosterUpdated(entry));
            self.sync_truce();
        } else {
            if self.fighters().count() >= self.settings.max_players as usize {
                self.remove_one_bot(|_, _| true);
            }
            let team = self.neediest_team();
            let Some(m) = self.members.get_mut(&id) else { return };
            m.entry.spectator = false;
            m.entry.team = team;
            if let Some(&score) = team.and_then(|t| self.team_scores.get(t as usize)) {
                m.entry.score = score;
            }
            let missed = m.resume_playing();
            let entry = m.entry.clone();
            let stats = Stats::for_player(&entry.cards, self.setup.mutators);
            self.sim.add_blob(id, stats);
            self.emit(GameEvent::RosterUpdated(entry));
            self.sync_truce();
            match missed {
                Some(missed) => self.place_returned(id, missed),
                None => self.place_newcomer(id, true),
            }
        }
        self.balance_bots(false);
    }

    // ---------------------------------------------------------------- removing people

    /// Those removed against their will since the last call, and what to tell them. They are no
    /// longer members; the transport should close their connections, unless they have left
    /// already.
    pub fn take_removed(&mut self) -> Vec<(PlayerId, String)> {
        std::mem::take(&mut self.removed)
    }

    /// Whom a vote is going on about. They may have left meanwhile.
    pub fn vote_target(&self) -> Option<PlayerId> {
        self.vote.as_ref().map(|v| v.target)
    }

    /// Whether the owner of this token was removed not long ago.
    pub(super) fn barred(&self, token: RejoinToken) -> bool {
        self.barred.iter().any(|&(t, until)| t == token && self.clock < until)
    }

    fn check_target(&self, by: PlayerId, target: PlayerId) -> Result<(), &'static str> {
        match self.members.get(&target) {
            // They can be back at any moment, so that is no way to escape.
            None if self.is_ghost(target) => Ok(()),
            None => Err("they have left already"),
            Some(m) if m.entry.bot => Err("bots are removed in another way"),
            Some(_) if by == target => Err("you can simply leave"),
            Some(_) => Ok(()),
        }
    }

    pub(super) fn kick(&mut self, host: PlayerId, target: PlayerId) {
        if !self.settings.host_kicks(self.config.private) {
            return self.refuse(host, "in a public room that takes a vote");
        }
        match self.check_target(host, target) {
            Err(why) => self.refuse(host, why),
            Ok(()) => self.expel(target, "the host has removed you from the room"),
        }
    }

    fn expel(&mut self, id: PlayerId, why: &str) {
        let token = if let Some(m) = self.members.remove(&id) {
            self.sim.remove_blob(id);
            self.emit(GameEvent::PlayerLeft { id });
            m.token
        } else if let Some(token) = self.banish(id) {
            token
        } else {
            return;
        };
        self.barred.retain(|b| self.clock < b.1);
        if self.barred.len() >= MAX_BARRED {
            self.barred.remove(0);
        }
        self.barred.push((token, self.clock.saturating_add(ticks(self.config.timing.ban))));
        self.removed.push((id, why.into()));
        self.sync_truce();
        self.balance_bots(false);
    }

    /// People who play. Those who watch have no say, or a few of them could empty the room.
    fn electorate(&self) -> Vec<PlayerId> {
        self.fighters().filter(|m| !m.entry.bot).map(|m| m.entry.id).collect()
    }

    pub(super) fn call_vote(&mut self, by: PlayerId, target: PlayerId) {
        let voters = self.electorate();
        let counted = voters.contains(&target) || self.is_ghost_of_player(target);
        let with_target = voters.len() + (counted && !voters.contains(&target)) as usize;
        let wait = self.members[&by].vote_after.saturating_sub(self.clock);
        let verdict = if self.settings.host_kicks(self.config.private) {
            Err("in this room the host decides that".to_string())
        } else if !voters.contains(&by) {
            Err("only those who play can vote".into())
        } else if self.vote.is_some() {
            Err("there is a vote going on already".into())
        } else if with_target < MIN_VOTERS {
            Err(format!("a vote takes at least {MIN_VOTERS} people"))
        } else if wait > 0 {
            let seconds = wait.div_ceil(TICK_RATE);
            Err(format!("wait {seconds} seconds before you call another vote"))
        } else {
            self.check_target(by, target).map_err(Into::into)
        };
        if let Err(why) = verdict {
            return self.refuse(by, &why);
        }
        let until = self.clock + ticks(self.config.timing.vote);
        let votes = BTreeMap::from([(by, true)]);
        self.vote = Some(Vote { by, target, until, votes, counted, shown: (0, 0, 0) });
        if let Some(m) = self.members.get_mut(&by) {
            m.vote_after = self.clock + ticks(self.config.timing.vote_cooldown);
        }
        self.vote_events().into_iter().take(1).for_each(|e| self.emit(e));
        self.count_votes();
    }

    pub(super) fn cast_vote(&mut self, id: PlayerId, yes: bool) {
        let allowed = self.electorate().contains(&id);
        match &mut self.vote {
            None => self.refuse(id, "there is no vote"),
            Some(_) if !allowed => self.refuse(id, "only those who play can vote"),
            Some(vote) => {
                vote.votes.insert(id, yes);
                self.count_votes();
            }
        }
    }

    /// Everything about the current vote, for somebody who has just joined.
    pub(super) fn vote_events(&self) -> Vec<GameEvent> {
        let Some(v) = &self.vote else { return vec![] };
        let (yes, no, needed) = v.shown;
        let ticks_left = v.until.saturating_sub(self.clock) as u16;
        vec![
            GameEvent::VoteStarted { by: v.by, target: v.target, ticks_left },
            GameEvent::VoteProgress { yes, no, needed },
        ]
    }

    /// Ends the vote if there is a result. Called on every tick, since people leave.
    pub(super) fn count_votes(&mut self) {
        let voters = self.electorate();
        let here = |id| self.members.contains_key(&id);
        // Whoever has left can be back at any moment, so that is no way to escape.
        let (here, near) = self
            .vote
            .as_ref()
            .map_or((false, false), |v| (here(v.target), self.is_ghost(v.target)));
        let host_decides = self.settings.host_kicks(self.config.private);
        let Some(vote) = &mut self.vote else { return };
        vote.votes.retain(|id, _| voters.contains(id));
        let yes = vote.votes.values().filter(|&&v| v).count();
        let no = vote.votes.len() - yes;
        let (by, target) = (vote.by, vote.target);
        let count = voters.len() + (vote.counted && !voters.contains(&target)) as usize;
        let needed = count / 2 + 1;
        let timed_out = self.clock >= vote.until;
        let result = if !here && (!near || timed_out) {
            Some(VoteResult::TargetLeft)
        } else if count < MIN_VOTERS || host_decides {
            Some(VoteResult::Cancelled)
        } else if yes >= needed {
            Some(VoteResult::Passed)
        } else if no + needed > count {
            Some(VoteResult::Failed)
        } else if timed_out {
            Some(VoteResult::TimedOut)
        } else {
            None
        };
        let now = (yes as u8, no as u8, needed as u8);
        if vote.shown != now {
            vote.shown = now;
            let (yes, no, needed) = now;
            self.emit(GameEvent::VoteProgress { yes, no, needed });
        }
        let Some(result) = result else { return };
        self.vote = None;
        self.emit(GameEvent::VoteEnded { target, result });
        match result {
            VoteResult::Passed => self.expel(target, "the others have voted you out of the room"),
            // Not the caller's fault.
            VoteResult::TargetLeft | VoteResult::Cancelled => {
                if let Some(m) = self.members.get_mut(&by) {
                    m.vote_after = 0;
                }
            }
            VoteResult::Failed | VoteResult::TimedOut => {}
        }
    }

    // ---------------------------------------------------------------- the browser

    /// What people who are not in the room get to know about it.
    pub fn summary(&self) -> RoomSummary {
        let mut scores = self.team_scores.clone();
        if scores.is_empty() {
            scores = self.fighters().map(|m| m.entry.score).collect();
            scores.sort_unstable_by_key(|&s| Reverse(s));
        }
        RoomSummary {
            code: self.config.code.clone(),
            players: self.fighters().count() as u8,
            max_players: self.settings.max_players,
            humans: self.player_count() as u8,
            spectators: self.spectator_count() as u8,
            mode: self.settings.mode,
            teams: self.settings.teams,
            map: self.sim.map().def.name.clone(),
            phase: self.phase,
            round: self.round,
            points_to_win: self.settings.points_to_win,
            scores,
            match_point: self.match_nearly_over(),
        }
    }
}
