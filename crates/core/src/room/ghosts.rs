//! What a room remembers about people who left, so that they can carry on.
//!
//! Whoever joins gets a [`RejoinToken`]. When they leave, for whatever reason, a ghost stays
//! behind for [`Timing::rejoin_grace`] seconds. Joining with the token turns the ghost back into
//! a member with the same id, name, colour, score and cards:
//!
//! * The blob is gone as soon as its owner is. That counts as being out: whoever returns to the
//!   round they left waits for the next one, whether they were alive or not. (Coming back during
//!   the countdown is fine; nothing has happened yet.) A later round can be dropped into, like
//!   by anybody else.
//! * An offer that was open is still open, with the same cards. When its time has passed, it
//!   becomes a catch-up offer, and so do the picks missed in the meantime.
//! * A new match clears ghosts like it clears members.
//!
//! Without a (known) token one is somebody new, with nothing but catch-up cards. Lest that be a way
//! to get new lives, only one such person can drop into a round after somebody has left it.
//!
//! With teams, one returns to the same team. In [`Mode::KingOfTheHill`], where death is not the
//! end anyway, one may return to the same round.
//!
//! When only one player is left, the round ends as usual, but the match is put on hold rather than
//! dropped: it goes on as soon as there are two again.
//!
//! Those who only watch for a while are treated alike, except that they are still there: see
//! [`Pause`].
//!
//! Ghosts are not members: nobody waits for them, and they do not take up a place. If all the
//! others have gone, too, the match stands still until somebody comes or the last ghost fades.

use super::*;

/// More than this many are not remembered.
const MAX_GHOSTS: usize = 16;

pub(super) struct Ghost {
    member: Member,
    /// [`Room::clock`] when they left.
    since: u32,
    /// Card picks that took place without them.
    missed: u8,
}

/// What somebody who has gone from playing to watching left behind, for when they change their
/// mind. Without it, going back and forth would be a way to get another hand of cards.
pub(super) struct Pause {
    /// [`Room::clock`] when they stopped.
    since: u32,
    side: Side,
    /// Card picks that took place without them.
    missed: u8,
    offer: Option<Offer>,
    owed: u8,
    more_picks: u8,
}

impl Pause {
    pub fn forgo_cards(&mut self) {
        self.offer = None;
        (self.missed, self.owed, self.more_picks) = (0, 0, 0);
    }
}

impl Member {
    /// From now on they only watch. `missed` is how many picks they have missed already.
    pub fn stop_playing(&mut self, clock: u32, missed: u8) {
        self.pause = Some(Pause {
            since: clock,
            side: self.entry.side(),
            missed,
            offer: self.offer.take(),
            owed: std::mem::take(&mut self.owed),
            more_picks: std::mem::take(&mut self.more_picks),
        });
    }

    /// Returns how many picks they have missed, or `None` if they are new to the match.
    pub fn resume_playing(&mut self) -> Option<u8> {
        let pause = self.pause.take()?;
        (self.offer, self.owed, self.more_picks) = (pause.offer, pause.owed, pause.more_picks);
        Some(pause.missed)
    }

    /// The others get to pick cards, except for the winner of the round.
    pub fn sit_out_pick(&mut self, winner: Option<Side>, picks: u8) {
        if let Some(pause) = self.pause.as_mut().filter(|p| winner != Some(p.side)) {
            pause.missed = (pause.missed + picks).min(30);
        }
    }
}

impl Ghost {
    pub fn color(&self) -> u8 {
        self.member.entry.look.color
    }

    /// The picks of this match are over.
    pub fn forgo_cards(&mut self) {
        self.member.forgo_cards();
        self.missed = 0;
    }

    /// A new match begins.
    pub fn reset(&mut self) {
        self.forgo_cards();
        let m = &mut self.member;
        m.pause = None;
        (m.entry.score, m.entry.kills, m.entry.deaths, m.damage) = (0, 0, 0, 0);
        m.entry.cards.clear();
    }

    /// Everybody but the winner of the round gets to pick cards.
    pub fn miss_pick(&mut self, winner: Option<Side>, picks: u8) {
        self.member.picks = 0;
        self.member.sit_out_pick(winner, picks);
        if winner != Some(self.member.entry.side()) && !self.member.entry.spectator {
            self.missed = (self.missed + picks).min(30);
        }
    }

    fn has_something_to_lose(&self) -> bool {
        self.member.entry.score > 0 || !self.member.entry.cards.is_empty()
    }
}

impl Room {
    /// Whether somebody who left might still return.
    pub fn haunted(&self) -> bool {
        !self.ghosts.is_empty()
    }

    /// Whether somebody may come back into the match: a ghost, or somebody who has only just begun
    /// to watch.
    pub(super) fn awaited(&self) -> bool {
        let grace = ticks(self.config.timing.rejoin_grace);
        let recent = |p: &Pause| self.clock.wrapping_sub(p.since) < grace;
        self.haunted() || self.members.values().any(|m| m.pause.as_ref().is_some_and(recent))
    }

    /// Forgets somebody at once. Returns the token that they could have come back with.
    pub(super) fn banish(&mut self, id: PlayerId) -> Option<RejoinToken> {
        let i = self.ghosts.iter().position(|g| g.member.entry.id == id)?;
        Some(self.ghosts.remove(i).member.token)
    }

    /// Whether any of them has something to come back to.
    pub fn missed(&self) -> bool {
        let e = |g: &Ghost| g.member.entry.score > 0 || !g.member.entry.cards.is_empty();
        self.ghosts.iter().any(e)
    }

    /// Whether joining with this token means carrying on.
    pub fn knows(&self, token: RejoinToken) -> bool {
        let known = self.ghosts.iter().any(|g| g.member.token == token)
            || self.member_with(token).is_some();
        known && self.config.timing.rejoin_grace > 0.0
    }

    /// Whether somebody new may drop into the current round.
    pub(super) fn may_drop_in(&mut self) -> bool {
        let left = self.ghosts.iter().any(|g| g.member.spent == Some(self.rounds));
        if self.phase != Phase::Playing || self.endless() || !left {
            return true;
        }
        self.stand_in.replace(self.rounds) != Some(self.rounds)
    }

    pub(super) fn member_with(&self, token: RejoinToken) -> Option<PlayerId> {
        let mut humans = self.members.iter().filter(|(_, m)| m.bot.is_none());
        humans.find(|(_, m)| m.token == token).map(|(&id, _)| id)
    }

    /// Whether somebody with this id has left and might still return.
    pub fn is_ghost(&self, id: PlayerId) -> bool {
        self.ghosts.iter().any(|g| g.member.entry.id == id)
    }

    /// The same, and they were not just watching.
    pub(super) fn is_ghost_of_player(&self, id: PlayerId) -> bool {
        let same = |g: &Ghost| g.member.entry.id == id && !g.member.entry.spectator;
        self.ghosts.iter().any(same)
    }

    /// Keeps a member who has just been removed.
    pub(super) fn remember(&mut self, mut member: Member) {
        if self.config.timing.rejoin_grace <= 0.0 {
            return;
        }
        if matches!(self.phase, Phase::Countdown | Phase::Playing) {
            member.spent = Some(self.rounds);
        }
        member.outbox.clear();
        if self.ghosts.len() >= MAX_GHOSTS {
            // The oldest, but rather one that is no better off than a newcomer.
            let ghosts = self.ghosts.iter().enumerate();
            let least = ghosts.min_by_key(|(i, g)| (g.has_something_to_lose(), *i)).map(|g| g.0);
            self.ghosts.remove(least.expect("there are some"));
        }
        self.ghosts.push(Ghost { member, since: self.clock, missed: 0 });
    }

    /// Lets go of those whose time is up. Returns whether there were any.
    pub(super) fn forget_ghosts(&mut self) -> bool {
        let (before, clock) = (self.ghosts.len(), self.clock);
        let grace = ticks(self.config.timing.rejoin_grace);
        self.ghosts.retain(|g| clock.wrapping_sub(g.since) < grace);
        self.ghosts.len() < before
    }

    /// Makes a ghost a member again. Returns its id and how many picks it has missed.
    pub(super) fn revive(
        &mut self,
        token: RejoinToken,
        name: String,
        look: PlayerLook,
        spectate: bool,
    ) -> Option<(PlayerId, u8)> {
        let i = self.ghosts.iter().position(|g| g.member.token == token)?;
        let Ghost { mut member, mut missed, .. } = self.ghosts.remove(i);
        if spectate && !member.entry.spectator {
            member.stop_playing(self.clock, std::mem::take(&mut missed));
        } else if !spectate {
            missed += member.resume_playing().unwrap_or(0);
        }
        let id = member.entry.id;
        if member.asked != (name.clone(), look) {
            // They changed their mind about that in the meantime.
            (member.entry.name, member.entry.look) = (name.clone(), look);
            member.asked = (name, look);
        }
        member.entry.name = self.free_name(&member.entry.name, id);
        member.entry.look.color = self.free_color(member.entry.look.color, id);
        member.inputs = InputQueue::default();
        member.waiting = true;
        member.wants = None;
        member.entry.spectator = spectate;
        // The same team as before, if that still exists.
        let team = member.entry.team.filter(|&t| t < self.setup.teams);
        member.entry.team = team.or_else(|| self.neediest_team()).filter(|_| !spectate);
        if let Some(&score) = member.entry.team.and_then(|t| self.team_scores.get(t as usize)) {
            member.entry.score = score;
        }
        self.emit(GameEvent::PlayerJoined(member.entry.clone()));
        if !spectate {
            let stats = Stats::for_player(&member.entry.cards, self.setup.mutators);
            self.sim.add_blob(id, stats);
        }
        self.members.insert(id, member);
        self.sync_truce();
        Some((id, missed))
    }

    /// Finds a place in the current phase for somebody who is back, or plays again after watching.
    pub(super) fn place_returned(&mut self, id: PlayerId, missed: u8) {
        let out = self.members[&id].spent == Some(self.rounds);
        self.enter_arena(id, !out || self.endless());
        if self.members[&id].entry.spectator {
            return;
        }

        let fresh = self.sim.tick() + ticks(self.config.timing.catch_up_pick);
        let deadline = self.time_to_pick();
        let over = self.decided() && self.phase == Phase::RoundEnd;
        let member = self.members.get_mut(&id).expect("they are back");
        member.owed = if over { 0 } else { member.owed.saturating_add(missed) };
        match &mut member.offer {
            _ if over => member.offer = None,
            // Still the same card pick.
            Some(offer) if !offer.catch_up && missed == 0 && deadline.is_some() => {
                self.announce_pickers();
            }
            Some(offer) => {
                if !offer.catch_up {
                    member.owed += 1 + std::mem::take(&mut member.more_picks);
                }
                offer.catch_up = true;
                offer.deadline = fresh;
            }
            None => {
                // The latest of the missed picks is still going on.
                if missed > 0
                    && let Some(deadline) = deadline
                {
                    member.owed -= 1;
                    if self.prepare_offer(id, false, deadline) {
                        self.announce_pickers();
                    }
                }
            }
        }
        self.send_offer(id);
        self.offer_catch_up(id);
    }
}
