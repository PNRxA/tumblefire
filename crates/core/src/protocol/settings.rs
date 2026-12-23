//! What a room plays and how: settings, modes, mutators, and the state of a round's objective.

use super::*;

/// Most points a match may be set to.
pub const MAX_POINTS_TO_WIN: u8 = 15;
pub const MAX_TEAMS: u8 = 4;
/// Host-supplied maps per room.
pub const MAX_CUSTOM_MAPS: usize = 8;
/// People who watch, on top of [`crate::MAX_PLAYERS`].
pub const MAX_SPECTATORS: usize = 8;
/// Upper bound on an encoded [`ClientMsg::SetSettings`], which only the host may send. Everything
/// else has to fit into [`MAX_CLIENT_MSG_BYTES`].
pub const MAX_SETTINGS_BYTES: usize = 72 * 1024;
/// Rooms in one [`ServerMsg::RoomList`].
pub const MAX_LISTED_ROOMS: usize = 50;

/// How good a bot is, from worst to best.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
pub enum BotLevel {
    /// For somebody's first match: slow, scatters its shots, does not dodge.
    Beginner,
    /// Slow to react, wild aim, long pauses. Meant to be beaten.
    Easy,
    #[default]
    Medium,
    /// Leads its shots, dodges, and swats bullets back.
    Hard,
    /// Hardly misses, hardly pauses, and chooses its cards with care.
    Expert,
}

impl BotLevel {
    pub const ALL: [BotLevel; 5] =
        [Self::Beginner, Self::Easy, Self::Medium, Self::Hard, Self::Expert];
}

/// How a round is won. Any of these can be played by everybody for themselves or in teams, see
/// [`RoomSettings::teams`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Mode {
    /// Whoever is left when everybody else is out.
    #[default]
    LastStanding,
    /// Whoever has been alone on the hill for [`RoomSettings::hill_seconds`]. Respawns are on.
    KingOfTheHill,
    /// One blob carries a ticking bomb and gets rid of it by touching somebody. When it goes off
    /// the carrier is out, and somebody else gets the next one. Weapons shove but do not hurt.
    HotPotato,
    /// Everybody has [`RoomSettings::lives`]; whoever is left when the others have used up theirs.
    Stock,
}

impl Mode {
    pub const ALL: [Mode; 4] =
        [Self::LastStanding, Self::KingOfTheHill, Self::HotPotato, Self::Stock];
}

bitflags::bitflags! {
    /// Twists on the rules. All can be combined.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
    pub struct Mutators: u16 {
        /// Everybody starts the match with [`HEAD_START_CARDS`] random cards.
        const HEAD_START = 1;
        /// Before every round, everybody gets the same random card.
        const SAME_FOR_ALL = 1 << 1;
        /// Two card picks after each round instead of one.
        const DOUBLE_PICKS = 1 << 2;
        /// Whoever won the round picks a card, too.
        const WINNER_PICKS = 1 << 3;
        /// Before every round but the first, everybody passes one of their cards on.
        const MUSICAL_CARDS = 1 << 4;
        const LOW_GRAVITY = 1 << 5;
        /// The arena starts to close in after a few seconds, and faster.
        const RUSH = 1 << 6;
        /// Any hit is the last.
        const ONE_HIT = 1 << 7;
        const GIANTS = 1 << 8;
        /// Recoil, bullets and pulses push much harder.
        const BIG_SHOVES = 1 << 9;
    }
}

/// Cards dealt by [`Mutators::HEAD_START`].
pub const HEAD_START_CARDS: usize = 3;

/// Everything the host can change with [`ClientMsg::SetSettings`]. Each field says when a change
/// takes effect. While the room is in [`Phase::Warmup`], everything does so at once.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoomSettings {
    /// Round wins that win the match, 1 to [`MAX_POINTS_TO_WIN`]. At once: the match ends after
    /// the next round (or this one, if it is being celebrated) in which somebody has that many.
    pub points_to_win: u8,
    /// Bots that come and go by themselves top the room up to this many players in total, 0 to 7;
    /// 0 = none. Those placed with [`ClientMsg::AddBot`] count, but are not affected. At once;
    /// surplus bots that are still fighting stay until the round is over.
    pub bot_fill: u8,
    /// Level of the bots `bot_fill` brings; `None` mixes. At once, also for those already there.
    pub bot_level: Option<BotLevel>,
    /// Which built-in maps are played: [`crate::maps::slug`]s. Next round.
    pub maps: Vec<String>,
    /// Played in addition to `maps`, up to [`MAX_CUSTOM_MAPS`]. There must be at least one map in
    /// either list. They must pass [`crate::maps::validate_fully`]. Next round.
    pub custom_maps: Vec<MapDef>,
    /// Never offered or dealt. At least three cards must be left. Next offer; cards already owned
    /// stay.
    pub banned_cards: Vec<CardId>,
    /// Ends the current match.
    pub mode: Mode,
    /// Number of teams, 2 to [`MAX_TEAMS`]; 0 = everybody for themselves. Ends the current match.
    pub teams: u8,
    /// Time alone on the hill that wins a round of [`Mode::KingOfTheHill`], 5 to 60. Next round.
    pub hill_seconds: u8,
    /// Fuse of the first bomb in [`Mode::HotPotato`], 5 to 30; later ones are shorter. Next round.
    pub bomb_seconds: u8,
    /// Lives per round in [`Mode::Stock`], 1 to 5. Next round.
    pub lives: u8,
    /// Next round, except for what concerns cards: next deal or card pick.
    pub mutators: Mutators,
    /// Whether one can hurt one's own team. Shoving always works. Next round.
    pub friendly_fire: bool,
    /// Found by quick play and listed in the room browser. At once.
    pub public: bool,
    /// People and bots together, 2 to [`crate::MAX_PLAYERS`]. At once, but nobody has to go
    /// except bots brought by `bot_fill`.
    pub max_players: u8,
}

/// Somebody who can win a round.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Side {
    Player(PlayerId),
    /// `0..RoomSettings::teams`.
    Team(u8),
}

/// The rules in force, as opposed to those in [`RoomSettings`], which may be for later.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RoundSetup {
    pub mode: Mode,
    /// 0 = everybody for themselves.
    pub teams: u8,
    /// Those that change the blobs have to be passed to [`crate::stats::Stats::for_player`].
    pub mutators: Mutators,
    pub friendly_fire: bool,
    /// In [`Mode::KingOfTheHill`], except in warmup.
    pub hill: Option<HillZone>,
    /// [`Objective::Hill`] counts up to this.
    pub hold_ticks: u16,
    /// Lives everybody starts the round with, in [`Mode::Stock`].
    pub lives: u8,
}

/// Axis-aligned box; whoever has their centre in it is on the hill.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HillZone {
    pub pos: Vec2,
    /// Half extents.
    pub half: Vec2,
}

impl HillZone {
    /// Where a blob stands that is in the middle of it.
    pub fn feet(&self) -> Vec2 {
        self.pos + Vec2 { x: 0.0, y: self.half.y - 0.6 }
    }
    pub fn contains(&self, p: Vec2) -> bool {
        (p.x - self.pos.x).abs() <= self.half.x && (p.y - self.pos.y).abs() <= self.half.y
    }
}

/// How the round is going, in modes where that is not obvious. `None` outside of
/// [`Phase::Playing`] and [`Phase::RoundEnd`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Objective {
    #[default]
    None,
    Hill {
        /// Who is on the hill, if it is only one side.
        owner: Option<Side>,
        /// There are several sides on it, so nobody's time runs.
        contested: bool,
        /// Ticks held so far, for those who have any; see [`RoundSetup::hold_ticks`].
        held: Vec<(Side, u16)>,
    },
    Bomb {
        /// `None`: between two bombs.
        carrier: Option<PlayerId>,
        /// Ticks until it goes off, or until somebody gets the next one.
        fuse: u16,
    },
    /// Lives left including the current one, for everybody taking part; 0 = out.
    Lives(Vec<(PlayerId, u8)>),
}

/// One line of the room browser.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomSummary {
    pub code: String,
    /// People and bots, without spectators.
    pub players: u8,
    pub max_players: u8,
    /// People who play. Bots do not keep anybody out, so there is a place for another one unless
    /// this equals `max_players`.
    pub humans: u8,
    pub spectators: u8,
    pub mode: Mode,
    /// 0 = everybody for themselves.
    pub teams: u8,
    pub map: String,
    pub phase: Phase,
    /// Within the match, from 1; 0 during warmup.
    pub round: u16,
    pub points_to_win: u8,
    /// Rounds won: per team, in order of team index; without teams, by everybody, best first.
    pub scores: Vec<u8>,
    /// Somebody needs just one more round.
    pub match_point: bool,
}

/// What can be said with [`ClientMsg::Chat`].
pub const CHAT_PRESETS: [&str; 16] = [
    "Hello, blobs!",
    "Good game!",
    "Nice shot!",
    "Oops, sorry!",
    "That was the floor's fault.",
    "I meant to do that.",
    "Again! Again!",
    "Watch the edge!",
    "Over here!",
    "Help!",
    "Thank you!",
    "Who built this place?",
    "Behind you!",
    "Wait for me!",
    "One more round?",
    "I have to roll. Bye!",
];

/// How a vote ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VoteResult {
    /// The target is removed; `PlayerLeft` follows.
    Passed,
    /// Enough people were against it.
    Failed,
    /// Nobody could be bothered.
    TimedOut,
    /// The target left by themselves, and did not come back in time.
    TargetLeft,
    /// There are too few people left for a vote.
    Cancelled,
}

/// Best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamStanding {
    pub team: u8,
    pub score: u8,
    pub kills: u16,
    pub damage: u32,
}

impl RoomSettings {
    /// Whether the host may remove people by themselves; otherwise that takes a vote. Rooms that
    /// were opened to the public never give the host that power, not even after going private.
    pub fn host_kicks(&self, founded_private: bool) -> bool {
        founded_private && !self.public
    }

    /// Whether switching from `old` ends the match.
    pub fn new_match(&self, old: &RoomSettings) -> bool {
        (self.mode, self.teams) != (old.mode, old.teams)
    }
}
