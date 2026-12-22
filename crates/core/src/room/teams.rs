//! Who is on which team, and which bots are there.

use super::*;

impl Room {
    fn team_size(&self, team: u8) -> usize {
        self.fighters().filter(|m| m.entry.team == Some(team)).count()
    }

    /// Where another player is needed most.
    pub(super) fn neediest_team(&self) -> Option<u8> {
        (0..self.setup.teams).min_by_key(|&t| {
            let people = self.fighters().filter(|m| m.entry.team == Some(t) && !m.entry.bot);
            let score = self.team_scores.get(t as usize).copied().unwrap_or(0);
            (self.team_size(t), people.count(), score, t)
        })
    }

    /// Changes somebody's team without asking whether that is a good idea.
    pub(super) fn put_on_team(&mut self, id: PlayerId, team: Option<u8>) {
        let score = team.and_then(|t| self.team_scores.get(t as usize)).copied();
        let Some(m) = self.members.get_mut(&id) else { return };
        if m.entry.team == team {
            return;
        }
        m.entry.team = team;
        m.entry.score = score.unwrap_or(0);
        let entry = m.entry.clone();
        self.emit(GameEvent::RosterUpdated(entry));
        self.sync_truce();
    }

    /// Starts from scratch, with all scores at zero. Bots stay where the host has put them.
    pub(super) fn deal_teams(&mut self) {
        self.team_scores = vec![0; self.setup.teams as usize];
        let mut ids: Vec<PlayerId> = self.fighters().map(|m| m.entry.id).collect();
        ids.shuffle(&mut self.rng);
        // People first, so that they are spread evenly.
        ids.sort_by_key(|id| self.members[id].entry.bot);
        for &id in &ids {
            let pin = self.members[&id].pin.filter(|&t| t < self.setup.teams);
            self.put_on_team(id, pin);
        }
        for id in ids {
            if self.members[&id].entry.team.is_none() {
                self.put_on_team(id, self.neediest_team());
            }
        }
    }

    /// Before a round: nobody should be alone against three, unless the host wants that.
    pub(super) fn balance_teams(&mut self) {
        for _ in 0..MAX_PLAYERS {
            let sizes = || (0..self.setup.teams).map(|t| (self.team_size(t), t));
            let (Some((most, from)), Some((least, to))) = (sizes().max(), sizes().min()) else {
                return;
            };
            if most < least + 2 {
                return;
            }
            let bots = |pinned: bool| {
                let bots = self.fighters().filter(|m| m.entry.team == Some(from) && m.entry.bot);
                bots.filter(|m| pinned || m.pin.is_none()).map(|m| m.entry.id).max()
            };
            let newest = || {
                let people = self.fighters().filter(|m| m.entry.team == Some(from));
                people.filter(|m| !m.entry.bot).map(|m| m.entry.id).max()
            };
            let on_purpose = self.fighters().any(|m| m.pin.is_some());
            let id = bots(false).or_else(|| match (least, on_purpose) {
                (0, _) => bots(true).or_else(newest),
                (_, false) => newest(),
                (_, true) => None,
            });
            let Some(id) = id else { return };
            self.put_on_team(id, Some(to));
        }
    }

    /// Whether teams can be changed now.
    fn between_rounds(&self) -> bool {
        !matches!(self.phase, Phase::Countdown | Phase::Playing)
    }

    fn check_team(&self, team: u8) -> Result<(), &'static str> {
        if self.setup.teams == 0 {
            Err("there are no teams")
        } else if team >= self.setup.teams {
            Err("there is no such team")
        } else if !self.between_rounds() {
            Err("wait until the round is over")
        } else {
            Ok(())
        }
    }

    pub(super) fn choose_team(&mut self, id: PlayerId, team: u8) {
        if let Err(why) = self.check_team(team) {
            return self.refuse(id, why);
        }
        let Some(from) = self.members.get(&id).and_then(|m| m.entry.team) else {
            return self.refuse(id, "you are only watching");
        };
        if from == team {
            return;
        }
        let after = |t: u8| self.team_size(t) + (t == team) as usize - (t == from) as usize;
        let least = (0..self.setup.teams).map(after).min().unwrap_or(0);
        let uneven = after(team) >= least + 2 || after(from) == 0;
        let swap =
            self.fighters().find(|m| m.entry.team == Some(team) && m.entry.bot && m.pin.is_none());
        match swap.map(|m| m.entry.id) {
            _ if !uneven => {}
            Some(bot) => self.put_on_team(bot, Some(from)),
            None => return self.refuse(id, "that would make the teams uneven"),
        }
        self.put_on_team(id, Some(team));
    }

    pub(super) fn shuffle_teams(&mut self, id: PlayerId) {
        if let Err(why) = self.check_team(0) {
            return self.refuse(id, why);
        }
        self.members.values_mut().for_each(|m| m.pin = None);
        let mut ids: Vec<PlayerId> = self.fighters().map(|m| m.entry.id).collect();
        ids.shuffle(&mut self.rng);
        ids.sort_by_key(|id| self.members[id].entry.bot);
        // In a random order of teams, or the first would always get the odd one out.
        let mut teams: Vec<u8> = (0..self.setup.teams).collect();
        teams.shuffle(&mut self.rng);
        for (i, id) in ids.into_iter().enumerate() {
            self.put_on_team(id, Some(teams[i % teams.len()]));
        }
    }

    /// Tells the sim who is with whom.
    pub(super) fn sync_truce(&mut self) {
        let teams = self.fighters().filter_map(|m| Some((m.entry.id, m.entry.team?))).collect();
        self.sim.truce.teams = teams;
        self.sim.truce.friendly_fire = self.setup.friendly_fire;
        self.sim.truce.harmless = self.setup.mode == Mode::HotPotato
            && !matches!(self.phase, Phase::Warmup | Phase::MatchEnd);
    }

    // ---------------------------------------------------------------- bots

    /// Adds or removes bots until the room has `bot_fill` players, or more to make teams even, or
    /// none without humans. Bots placed by the host stay in any case. Surplus bots that are still
    /// fighting stay until the next round (`boundary`).
    pub(super) fn balance_bots(&mut self, boundary: bool) {
        if self.deserted() {
            return;
        }
        let brought = |m: &&Member| m.entry.bot && !m.entry.placed;
        let solid = self.fighters().count() - self.fighters().filter(brought).count();
        let (fill, max) = (self.settings.bot_fill as usize, self.settings.max_players as usize);
        let mut want = fill.max(solid);
        if self.setup.teams > 0 && fill > 0 {
            let even = want.next_multiple_of(self.setup.teams as usize);
            want = if even <= max { even } else { want };
        }
        let want = want.min(max).max(solid);
        // Nor should whoever has just won the match.
        let (phase, over) = (self.phase, self.phase == Phase::RoundEnd && self.over);
        while self.fighters().count() > want
            && self.remove_one_bot(|m, alive| {
                let idle = boundary
                    || phase == Phase::Warmup
                    || (phase != Phase::MatchEnd && !alive && !over);
                !m.entry.placed && idle
            })
        {}
        while self.fighters().count() < want {
            let level = self.settings.bot_level;
            let level = level.unwrap_or_else(|| random_level(&mut self.rng));
            let id = self.add_bot(level, None, false);
            self.place_newcomer(id, false);
        }
    }

    fn add_bot(&mut self, level: BotLevel, pin: Option<u8>, placed: bool) -> PlayerId {
        let start = self.rng.random_range(0..BOT_NAMES.len());
        let name = (0..BOT_NAMES.len())
            .map(|i| BOT_NAMES[(start + i) % BOT_NAMES.len()])
            .find(|n| self.roster().all(|r| r.name != *n))
            .unwrap_or("Bot");
        let mut look = PlayerLook::random(&mut self.rng);
        // Easier to tell apart.
        for _ in 0..4 {
            if look.hat != 0 && self.roster().all(|r| r.look.hat != look.hat) {
                break;
            }
            look = PlayerLook::random(&mut self.rng);
        }
        let bot = Bot::new(self.rng.random(), level);
        self.add_member(name.into(), look, Role::Bot { bot: Box::new(bot), pin, placed })
    }

    /// Those the room was configured with, as far as there is space.
    pub(super) fn place_lineup(&mut self) {
        for spec in self.config.bots.clone() {
            if self.fighters().count() < self.settings.max_players as usize {
                let id = self.add_bot(spec.level, spec.team, true);
                self.place_newcomer(id, true);
            }
        }
    }

    /// Removes the most expendable bot among those that `may_go(member, alive)`: one brought by
    /// `bot_fill` rather than by the host, a dead one, from the largest team, then the one with
    /// the fewest points, then the newest. Returns whether there was one.
    pub(super) fn remove_one_bot(&mut self, may_go: impl Fn(&Member, bool) -> bool) -> bool {
        let alive = |id| self.sim.blobs().get(&id).is_some_and(|b| b.alive());
        let key = |m: &Member| {
            let r = &m.entry;
            let mates = r.team.map_or(0, |t| self.team_size(t));
            (r.placed, alive(r.id), Reverse(mates), r.score, Reverse(r.id))
        };
        let bots = self.members.values().filter(|m| m.bot.is_some());
        let least = bots.filter(|m| may_go(m, alive(m.entry.id))).min_by_key(|m| key(m));
        let Some(id) = least.map(|m| m.entry.id) else { return false };
        self.drop_bot(id);
        true
    }

    fn drop_bot(&mut self, id: PlayerId) {
        self.members.remove(&id);
        self.sim.remove_blob(id);
        self.emit(GameEvent::PlayerLeft { id });
    }

    pub(super) fn drop_all_bots(&mut self) {
        while self.remove_one_bot(|_, _| true) {}
    }

    pub(super) fn relevel_bots(&mut self) {
        let brought = |m: &&Member| m.entry.bot && !m.entry.placed;
        let ids: Vec<PlayerId> = self.fighters().filter(brought).map(|m| m.entry.id).collect();
        for id in ids {
            let level = self.settings.bot_level;
            let level = level.unwrap_or_else(|| random_level(&mut self.rng));
            self.set_bot_level(id, level);
        }
    }

    fn set_bot_level(&mut self, id: PlayerId, level: BotLevel) {
        let Some(m) = self.members.get_mut(&id) else { return };
        if let Some(bot) = &mut m.bot {
            bot.set_level(level);
            self.update_entry(id, |e| e.bot_level = Some(level));
        }
    }

    pub(super) fn host_adds_bot(&mut self, host: PlayerId, level: BotLevel, team: Option<u8>) {
        // The teams may only be on their way: when a room is opened, its settings can take longer
        // than what follows them, if the server has to check a map first. So without teams, this
        // is kept for later.
        let teams = if self.settings.teams > 0 { self.settings.teams } else { MAX_TEAMS };
        if team.is_some_and(|t| t >= teams) {
            return self.refuse(host, "there is no such team");
        }
        if self.fighters().count() >= self.settings.max_players as usize
            && !self.remove_one_bot(|m, _| !m.entry.placed)
        {
            return self.refuse(host, "the room is full");
        }
        let id = self.add_bot(level, team, true);
        self.place_newcomer(id, true);
        self.balance_bots(false);
    }

    pub(super) fn host_removes_bot(&mut self, host: PlayerId, id: PlayerId) {
        let Some(m) = self.members.get(&id).filter(|m| m.entry.bot) else {
            return self.refuse(host, "that is not a bot");
        };
        let brought = !m.entry.placed;
        self.drop_bot(id);
        if brought {
            // The others stay, but nobody comes to replace this one.
            let mut left = self.fighters().count();
            if self.setup.teams > 0 {
                left -= left % self.setup.teams as usize;
            }
            let people = self.player_count();
            let fill = if left <= people { 0 } else { left as u8 };
            let bot_fill = fill.min(self.settings.bot_fill);
            self.apply_settings(RoomSettings { bot_fill, ..self.settings.clone() });
        }
        self.balance_bots(false);
    }

    pub(super) fn host_changes_bot(
        &mut self,
        host: PlayerId,
        id: PlayerId,
        level: BotLevel,
        team: Option<u8>,
    ) {
        if !self.members.get(&id).is_some_and(|m| m.entry.bot) {
            return self.refuse(host, "that is not a bot");
        }
        if let Some(team) = team {
            if let Err(why) = self.check_team(team) {
                return self.refuse(host, why);
            }
            let last = |m: &Member| self.team_size(m.entry.team.unwrap_or(team)) == 1;
            if self.members.get(&id).is_some_and(|m| m.entry.team != Some(team) && last(m)) {
                return self.refuse(host, "that would leave a team empty");
            }
            if let Some(m) = self.members.get_mut(&id) {
                m.pin = Some(team);
            }
            self.put_on_team(id, Some(team));
        }
        if let Some(m) = self.members.get_mut(&id) {
            m.entry.placed = true;
        }
        self.set_bot_level(id, level);
        self.balance_bots(false);
    }
}

/// Mostly beatable, with the occasional menace.
fn random_level(rng: &mut StdRng) -> BotLevel {
    match rng.random_range(0..10) {
        0..4 => BotLevel::Easy,
        4..8 => BotLevel::Medium,
        _ => BotLevel::Hard,
    }
}
