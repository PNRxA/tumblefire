use crate::cards::CardId;
use crate::protocol::{BotLevel, MapDef, Mode, Mutators, RoomSettings};
use crate::{MAX_PLAYERS, maps};

/// Durations in seconds.
#[derive(Clone, Debug)]
pub struct Timing {
    /// Free play left once there are enough players for a match.
    pub warmup_grace: f32,
    /// Respawn delay in warmup and after the match.
    pub respawn: f32,
    /// Respawn delay in the middle of a round, in modes that have that.
    pub round_respawn: f32,
    pub countdown: f32,
    /// How long a round may take before the arena closes in, and how long that takes. Modes that
    /// need more time take a multiple of the former.
    pub sudden_death_after: f32,
    pub closing: f32,
    /// How long the last blob standing has to survive to win the round. Covers the death blasts
    /// of the others; if it does not make it, the round is a draw.
    pub settle: f32,
    pub round_end: f32,
    pub card_pick: f32,
    /// Pause after the last pick, so that everybody sees what it was.
    pub card_pick_linger: f32,
    pub match_end: f32,
    /// Instead of `match_end` when the host has ended the match by changing the mode.
    pub cut_short: f32,
    /// Time to answer each catch-up offer.
    pub catch_up_pick: f32,
    /// Range of the time bots take to pick a card.
    pub bot_pick: (f32, f32),
    pub respawn_shield: f32,
    pub drop_in_shield: f32,
    /// How long somebody who left can come back as the same player; see [`super::ghosts`].
    pub rejoin_grace: f32,
    /// After this long (more if the hill has to be held for more than 10 s), whoever has held it
    /// longest wins, and if that is not clear, nobody does another while later.
    pub hill_limit: f32,
    pub hill_overtime: f32,
    /// Between two bombs.
    pub bomb_break: f32,
    /// How long people can vote, and how long somebody has to wait before calling another vote.
    pub vote: f32,
    pub vote_cooldown: f32,
    /// How long those who were removed cannot come back.
    pub ban: f32,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            warmup_grace: 1.5,
            respawn: 2.0,
            round_respawn: 1.6,
            countdown: 3.0,
            sudden_death_after: 40.0,
            closing: 20.0,
            settle: 0.2,
            round_end: 3.0,
            card_pick: 15.0,
            card_pick_linger: 0.8,
            match_end: 8.0,
            cut_short: 3.0,
            catch_up_pick: 30.0,
            bot_pick: (1.0, 4.0),
            respawn_shield: 1.5,
            drop_in_shield: 2.0,
            rejoin_grace: 90.0,
            hill_limit: 60.0,
            hill_overtime: 15.0,
            bomb_break: 1.5,
            vote: 30.0,
            vote_cooldown: 60.0,
            ban: 600.0,
        }
    }
}

/// A bot to be placed when somebody opens the room.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BotSpec {
    pub level: BotLevel,
    /// Only used with teams; `None` = wherever there is a need.
    pub team: Option<u8>,
}

impl From<BotLevel> for BotSpec {
    fn from(level: BotLevel) -> Self {
        Self { level, team: None }
    }
}

/// How a room starts out. The host can change most of it later, see [`RoomSettings`].
#[derive(Clone, Debug)]
pub struct RoomConfig {
    /// Join code; chosen by whoever manages rooms.
    pub code: String,
    pub private: bool,
    /// Only those who came in with [`super::Room::admit_owner`] can be the host. While none of
    /// them is there, nobody is.
    pub owned: bool,
    /// Capped at [`MAX_PLAYERS`].
    pub max_players: usize,
    /// Round wins that win the match; at least 1.
    pub points_to_win: u8,
    /// Bots top the room up to this many players in total. 0 to have only those in `bots`.
    pub bot_fill: u8,
    /// Skill of the bots brought by `bot_fill`; `None` mixes.
    pub bot_level: Option<BotLevel>,
    /// Bots that are there from the start, as if the host had placed them. For one beginner and
    /// two hard ones: `vec![BotLevel::Beginner.into(), BotLevel::Hard.into(), ...]`.
    pub bots: Vec<BotSpec>,
    pub mode: Mode,
    pub teams: u8,
    pub mutators: Mutators,
    pub hill_seconds: u8,
    pub bomb_seconds: u8,
    pub lives: u8,
    pub friendly_fire: bool,
    pub banned_cards: Vec<CardId>,
    /// Replaces everything above that is also in [`RoomSettings`]. What is invalid in it, perhaps
    /// because it comes from an older version, is replaced by something sensible.
    pub settings: Option<Box<RoomSettings>>,
    /// Let bots play on when no human is around (demos, menu backgrounds, tests).
    pub attract: bool,
    /// Those to choose from; must not be empty. Played in random order, each once before any
    /// repeats.
    pub maps: Vec<MapDef>,
    pub timing: Timing,
    pub seed: u64,
}

impl Default for RoomConfig {
    fn default() -> Self {
        Self {
            code: "LOCL".into(),
            private: false,
            owned: false,
            max_players: MAX_PLAYERS,
            points_to_win: 5,
            bot_fill: 3,
            bot_level: None,
            bots: vec![],
            mode: Mode::default(),
            teams: 0,
            mutators: Mutators::empty(),
            hill_seconds: 10,
            bomb_seconds: 12,
            lives: 3,
            friendly_fire: false,
            banned_cards: vec![],
            settings: None,
            attract: false,
            maps: maps::all(),
            timing: Timing::default(),
            seed: 0,
        }
    }
}
