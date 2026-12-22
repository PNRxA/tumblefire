use crate::bots::BotLevel;
use crate::protocol::MapDef;
use crate::{MAX_PLAYERS, maps};

/// Durations in seconds.
#[derive(Clone, Debug)]
pub struct Timing {
    /// Free play left once there are enough players for a match.
    pub warmup_grace: f32,
    /// Respawn delay in warmup and after the match.
    pub respawn: f32,
    pub countdown: f32,
    /// How long a round may take before the arena closes in, and how long that takes.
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
    /// Time to answer each catch-up offer.
    pub catch_up_pick: f32,
    /// Range of the time bots take to pick a card.
    pub bot_pick: (f32, f32),
    pub respawn_shield: f32,
    pub drop_in_shield: f32,
    /// How long somebody who left can come back as the same player; see [`super::ghosts`].
    pub rejoin_grace: f32,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            warmup_grace: 1.5,
            respawn: 2.0,
            countdown: 3.0,
            sudden_death_after: 40.0,
            closing: 20.0,
            settle: 0.2,
            round_end: 3.0,
            card_pick: 15.0,
            card_pick_linger: 0.8,
            match_end: 8.0,
            catch_up_pick: 30.0,
            bot_pick: (1.0, 4.0),
            respawn_shield: 1.5,
            drop_in_shield: 2.0,
            rejoin_grace: 90.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct RoomConfig {
    /// Join code; chosen by whoever manages rooms.
    pub code: String,
    pub private: bool,
    /// Capped at [`MAX_PLAYERS`].
    pub max_players: usize,
    /// Round wins that win the match; at least 1.
    pub points_to_win: u8,
    /// Bots top the room up to this many players in total. Changed by the host with
    /// [`crate::protocol::ClientMsg::SetBotFill`].
    pub bot_fill: u8,
    /// Skill of all bots; `None` mixes.
    pub bot_level: Option<BotLevel>,
    /// Let bots play on when no human is around (demos, menu backgrounds, tests).
    pub attract: bool,
    /// Played in random order, each once before any repeats; must not be empty.
    pub maps: Vec<MapDef>,
    pub timing: Timing,
    pub seed: u64,
}

impl Default for RoomConfig {
    fn default() -> Self {
        Self {
            code: "LOCL".into(),
            private: false,
            max_players: MAX_PLAYERS,
            points_to_win: 5,
            bot_fill: 3,
            bot_level: None,
            attract: false,
            maps: maps::all(),
            timing: Timing::default(),
            seed: 0,
        }
    }
}
