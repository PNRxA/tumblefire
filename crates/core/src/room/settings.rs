//! What the host has set, and when it comes into force. See [`RoomSettings`] for the rules.

use super::*;
use crate::cards;
use crate::maps::{self, slug, validate, validate_fully};
use crate::offers::OFFER_SIZE;

const HILL_SECONDS: std::ops::RangeInclusive<u8> = 5..=60;
const BOMB_SECONDS: std::ops::RangeInclusive<u8> = 5..=30;
const LIVES: std::ops::RangeInclusive<u8> = 1..=5;
const MAX_BOT_FILL: u8 = MAX_PLAYERS as u8 - 1;

/// Where the next map comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MapKey {
    /// Index into the config's maps.
    BuiltIn(usize),
    /// Index into the settings' custom maps.
    Custom(usize),
}

impl RoomConfig {
    /// What a room with this configuration starts out with.
    pub fn initial_settings(&self) -> RoomSettings {
        let max_players = self.max_players.clamp(1, MAX_PLAYERS) as u8;
        let all_maps = || self.maps.iter().map(|m| slug(&m.name)).collect();
        let Some(mut s) = self.settings.as_deref().cloned() else {
            return RoomSettings {
                points_to_win: self.points_to_win,
                bot_fill: self.bot_fill.min(max_players),
                bot_level: self.bot_level,
                maps: all_maps(),
                custom_maps: vec![],
                banned_cards: self.banned_cards.clone(),
                mode: self.mode,
                teams: self.teams,
                hill_seconds: self.hill_seconds,
                bomb_seconds: self.bomb_seconds,
                lives: self.lives,
                mutators: self.mutators,
                friendly_fire: self.friendly_fire,
                public: !self.private,
                max_players,
            };
        };
        fn fix(v: &mut u8, range: std::ops::RangeInclusive<u8>) {
            *v = (*v).clamp(*range.start(), *range.end());
        }
        fix(&mut s.points_to_win, 1..=MAX_POINTS_TO_WIN);
        fix(&mut s.bot_fill, 0..=MAX_BOT_FILL);
        fix(&mut s.max_players, 2..=MAX_PLAYERS as u8);
        fix(&mut s.hill_seconds, HILL_SECONDS);
        fix(&mut s.bomb_seconds, BOMB_SECONDS);
        fix(&mut s.lives, LIVES);
        if s.teams != 0 {
            fix(&mut s.teams, 2..=MAX_TEAMS);
        }
        s.mutators = Mutators::from_bits_truncate(s.mutators.bits());
        let known: Vec<String> = all_maps();
        s.maps.retain(|m| known.contains(m));
        s.custom_maps.retain(|m| validate(m).is_ok());
        s.custom_maps.truncate(MAX_CUSTOM_MAPS);
        if s.maps.is_empty() && s.custom_maps.is_empty() {
            s.maps = known;
        }
        s.banned_cards.retain(|&c| cards::get(c).is_some());
        if check_banned(&s.banned_cards).is_err() {
            s.banned_cards.clear();
        }
        s
    }
}

fn check_banned(banned: &[CardId]) -> Result<(), String> {
    let left = cards::CARDS.iter().filter(|c| !banned.contains(&c.id)).count();
    if left < OFFER_SIZE {
        return Err(format!("at least {OFFER_SIZE} cards must be allowed"));
    }
    Ok(())
}

impl Room {
    /// What the host has set. The rules in force may differ, see [`Room::setup`].
    pub fn settings(&self) -> &RoomSettings {
        &self.settings
    }
    pub fn setup(&self) -> &RoundSetup {
        &self.setup
    }

    /// Custom maps that have not been looked at closely yet. Somebody who does not want the room
    /// to stand still during [`validate_fully`] can run it on these elsewhere, and then use
    /// [`Room::set_settings_vetted`].
    pub fn unvetted_maps<'a>(&self, new: &'a RoomSettings) -> Vec<&'a MapDef> {
        new.custom_maps.iter().filter(|m| !self.settings.custom_maps.contains(m)).collect()
    }

    pub(super) fn set_settings(&mut self, id: PlayerId, new: RoomSettings) {
        if self.accepts_settings(id, &new) {
            for map in self.unvetted_maps(&new) {
                if let Err(e) = validate_fully(map) {
                    return self.refuse(id, &map_problem(map, &e));
                }
            }
            self.apply_settings(new);
        }
    }

    /// [`ClientMsg::SetSettings`], when every map has passed [`validate_fully`] already.
    pub fn set_settings_vetted(&mut self, id: PlayerId, new: RoomSettings) {
        if self.accepts_settings(id, &new) {
            self.apply_settings(new);
        }
    }

    /// Whether these can be set by this member, apart from what [`validate_fully`] might find.
    /// Tells them if not.
    pub fn accepts_settings(&mut self, id: PlayerId, new: &RoomSettings) -> bool {
        let verdict = if self.host() == Some(id) {
            self.check_settings(new)
        } else {
            Err("only the host can change the settings".into())
        };
        if let Err(why) = &verdict {
            self.refuse(id, why);
        }
        verdict.is_ok()
    }

    fn check_settings(&self, new: &RoomSettings) -> Result<(), String> {
        let old = &self.settings;
        // Whoever runs the server may have chosen something that the host may not. It can stay.
        let range = |what: &str, v: u8, old: u8, range: std::ops::RangeInclusive<u8>| {
            if v == old || range.contains(&v) {
                return Ok(());
            }
            Err(format!("{what} must be {} to {}", range.start(), range.end()))
        };
        let points = 1..=MAX_POINTS_TO_WIN;
        range("points to win", new.points_to_win, old.points_to_win, points)?;
        range("the number of bots", new.bot_fill, old.bot_fill, 0..=MAX_BOT_FILL)?;
        range("the number of players", new.max_players, old.max_players, 2..=MAX_PLAYERS as u8)?;
        range("the time on the hill", new.hill_seconds, old.hill_seconds, HILL_SECONDS)?;
        range("the bomb's fuse", new.bomb_seconds, old.bomb_seconds, BOMB_SECONDS)?;
        range("the number of lives", new.lives, old.lives, LIVES)?;
        if new.teams == 1 || new.teams > MAX_TEAMS {
            return Err(format!("there can be 2 to {MAX_TEAMS} teams, or none"));
        }
        if Mutators::from_bits(new.mutators.bits()).is_none() {
            return Err("unknown mutator".into());
        }
        if new.banned_cards.len() > cards::CARDS.len() {
            return Err("more cards banned than there are".into());
        }
        if let Some(c) = new.banned_cards.iter().find(|&&c| cards::get(c).is_none()) {
            return Err(format!("there is no card {}", c.0));
        }
        check_banned(&new.banned_cards)?;
        let known: Vec<String> = self.config.maps.iter().map(|m| slug(&m.name)).collect();
        if new.maps.len() > known.len() {
            return Err("a map is listed twice".into());
        }
        if let Some(m) = new.maps.iter().find(|m| !known.contains(m)) {
            let name: String = m.chars().filter(|c| !c.is_control()).take(32).collect();
            return Err(format!("there is no map \"{name}\""));
        }
        if new.maps.is_empty() && new.custom_maps.is_empty() {
            return Err("there must be at least one map".into());
        }
        if new.custom_maps.len() > MAX_CUSTOM_MAPS {
            return Err(format!("at most {MAX_CUSTOM_MAPS} maps of your own"));
        }
        for map in &new.custom_maps {
            maps::validate(map).map_err(|e| map_problem(map, &e))?;
        }
        Ok(())
    }

    pub(super) fn apply_settings(&mut self, new: RoomSettings) {
        if new == self.settings {
            return;
        }
        let old = std::mem::replace(&mut self.settings, new.clone());
        self.emit(GameEvent::SettingsChanged(Box::new(new.clone())));
        if new.bot_fill != old.bot_fill {
            self.emit(GameEvent::BotFillChanged(new.bot_fill));
        }
        if new.bot_level != old.bot_level {
            self.relevel_bots();
        }
        if (&new.maps, &new.custom_maps) != (&old.maps, &old.custom_maps) {
            self.map_bag.clear();
            self.last_map = None;
        }
        if self.barely_begun(&old) {
            // Nothing is lost by beginning again, but whoever opens a room and then says what it is
            // for would have to sit through a round of something else.
            self.start_warmup();
        } else if new.new_match(&old) && self.held {
            self.start_warmup();
        } else if self.phase == Phase::Warmup {
            self.adopt_settings();
            self.announce_setup();
        } else if new.new_match(&old) && self.phase != Phase::MatchEnd {
            // The last round may just be over, though.
            let won = self.phase == Phase::RoundEnd && self.decided();
            self.end_match(!won);
        }
        self.balance_bots(false);
    }

    /// Whether the match has just started, or only bots would mind, and the round being played is
    /// not what the new settings ask for.
    fn barely_begun(&self, old: &RoomSettings) -> bool {
        let (new, map) = (&self.settings, &self.sim.map().def);
        let elsewhere = !new.custom_maps.contains(map) && !new.maps.contains(&slug(&map.name));
        let other = new.new_match(old) || elsewhere;
        self.round == 1
            && match self.phase {
                Phase::Countdown => other || new.mutators != old.mutators,
                Phase::Playing => other && self.player_count() == 1,
                _ => false,
            }
    }

    /// Puts the settings into force, as far as they concern rounds.
    pub(super) fn adopt_settings(&mut self) {
        let s = &self.settings;
        let before = self.setup.mutators;
        self.setup = RoundSetup {
            mode: s.mode,
            teams: s.teams,
            mutators: s.mutators,
            friendly_fire: s.friendly_fire,
            hill: None,
            hold_ticks: ticks(s.hill_seconds as f32) as u16,
            lives: s.lives,
        };
        if self.team_scores.len() != self.setup.teams as usize {
            self.deal_teams();
        }
        self.sync_truce();
        if before != self.setup.mutators {
            let ids: Vec<PlayerId> = self.members.keys().copied().collect();
            ids.into_iter().for_each(|id| self.update_stats(id));
        }
    }

    pub(super) fn announce_setup(&mut self) {
        self.emit(GameEvent::RoundSetup(Box::new(self.setup.clone())));
    }

    /// Lets the sim know what somebody's cards amount to.
    pub(super) fn update_stats(&mut self, id: PlayerId) {
        if let Some(m) = self.members.get(&id) {
            self.sim.set_stats(id, Stats::for_player(&m.entry.cards, self.setup.mutators));
        }
    }

    /// Draws from a shuffled bag, never the same map twice in a row (if there are others).
    pub(super) fn next_map(&mut self) -> MapDef {
        if self.map_bag.is_empty() {
            let wanted = |m: &MapDef| self.settings.maps.contains(&slug(&m.name));
            let built_in = self.config.maps.iter().enumerate().filter(|(_, m)| wanted(m));
            self.map_bag = built_in.map(|(i, _)| MapKey::BuiltIn(i)).collect();
            self.map_bag.extend((0..self.settings.custom_maps.len()).map(MapKey::Custom));
            self.map_bag.shuffle(&mut self.rng);
            if self.map_bag.len() > 1 && self.map_bag.last() == self.last_map.as_ref() {
                self.map_bag.rotate_right(1);
            }
        }
        self.last_map = self.map_bag.pop();
        match self.last_map {
            Some(MapKey::BuiltIn(i)) => self.config.maps[i].clone(),
            Some(MapKey::Custom(i)) => self.settings.custom_maps[i].clone(),
            // Cannot happen; the settings are checked.
            None => self.config.maps[0].clone(),
        }
    }
}

/// How a refused map is reported.
pub fn map_problem(map: &MapDef, error: &maps::MapError) -> String {
    let name: String = map.name.chars().filter(|c| !c.is_control()).take(32).collect();
    format!("map \"{name}\": {error}")
}
