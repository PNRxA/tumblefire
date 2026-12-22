//! The wire protocol.
//!
//! Every websocket binary frame is exactly one postcard-encoded [`ClientMsg`] or [`ServerMsg`].
//!
//! Three rules keep the two sides in agreement:
//! 1. The client opens with [`ClientMsg::Hello`]; the server answers [`ServerMsg::Welcome`]
//!    (complete room state) or [`ServerMsg::Error`] and closes. Before that, it may look around
//!    with [`ClientMsg::ListRooms`].
//! 2. State that changes continuously is in [`Snapshot`]s. A snapshot is complete by itself, so a
//!    slow link may skip some. Entities missing from a snapshot no longer exist.
//! 3. Everything else (roster, scores, cards, map, one-shot effects) is in reliable, ordered
//!    [`EventBatch`]es stamped with the tick they happened on. Clients that render in the past
//!    should apply a batch when their render clock reaches `batch.tick`.
//!
//! Any change to these types changes the encoding: bump [`PROTOCOL_VERSION`], and add variants and
//! fields only at the end.

mod events;
mod map;
mod quant;
mod settings;
mod snapshot;

pub use events::*;
pub use map::*;
pub use quant::*;
pub use settings::*;
pub use snapshot::*;

use crate::Vec2;
use crate::cards::CardId;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

pub const PROTOCOL_VERSION: u16 = 8;
/// Longest accepted player name, in characters.
pub const MAX_NAME_CHARS: usize = 16;
/// Upper bound on an encoded `ClientMsg`, except for [`ClientMsg::SetSettings`]
/// ([`MAX_SETTINGS_BYTES`]); servers may drop anything larger.
pub const MAX_CLIENT_MSG_BYTES: usize = 1024;
/// Length of a room join code.
pub const ROOM_CODE_LEN: usize = 4;

/// Simulation step counter. Starts at 0 when the room is created and never resets.
pub type Tick = u32;
/// Unique among current room members and those who may return, and kept by the latter; otherwise
/// not reused until 255 others have joined.
pub type PlayerId = u8;
/// Wraps around at [`FIRST_CLIENT_BULLET`]; unique among live bullets.
pub type BulletId = u16;
/// Ids from here on are never used by the server; clients can give them to predicted bullets.
pub const FIRST_CLIENT_BULLET: BulletId = 0xe000;
/// `0..map.props.len()` are the map's own props (same index); runtime-spawned props come after.
pub type PropId = u16;

// ---------------------------------------------------------------- client -> server

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ClientMsg {
    /// Must be the first message, and must stay the first variant with `version` as its first
    /// field, so that any server can read the version of any client (see [`peek_hello_version`]).
    Hello(Hello),
    /// Send at [`crate::TICK_RATE`], numbered consecutively. The server uses one per tick, in
    /// order, and keeps using the last one while there is no other. When too many are waiting it
    /// skips some, but never loses a button press.
    Input(InputFrame),
    /// Answers a [`CardOffer`]: `index` into `offer.cards`.
    PickCard { offer_id: u16, index: u8 },
    /// Free-form emote number; relayed as [`GameEvent::Emote`]. Rate limited by the room.
    Emote(u8),
    /// Change name/look while in the room.
    SetProfile { name: String, look: PlayerLook },
    /// Short for [`ClientMsg::SetSettings`] with only [`RoomSettings::bot_fill`] changed.
    SetBotFill(u8),
    /// Echoed back as [`ServerMsg::Pong`]. `time` is opaque to the server.
    Ping { time: u32 },
    /// Leave immediately instead of waiting for the connection to be noticed as dead.
    Leave,
    /// What public rooms are there? Only before [`ClientMsg::Hello`], as often as once per second.
    /// Answered with [`ServerMsg::RoomList`]. The next `Hello` on the same connection joins.
    ListRooms { version: u16 },
    /// Replaces all settings. Like everything here that says so, only for the host, see
    /// [`Welcome::host`]. If anything is wrong with the settings, all of
    /// them are refused with a `BadRequest` that says why.
    SetSettings(Box<RoomSettings>),
    /// Host: adds a bot that stays until it is removed, or until a full room needs its place for
    /// a person. `team` is ignored without teams; `None` = the smaller one.
    AddBot { level: BotLevel, team: Option<u8> },
    /// Host: removes any bot at once. If [`RoomSettings::bot_fill`] had brought it, that is
    /// lowered, or another one would come.
    RemoveBot { id: PlayerId },
    /// Host: changes the level of a bot at once, and its team (`None` = leave it) if teams can be
    /// changed now, see `SetTeam`. The bot counts as placed by the host from now on.
    SetBot { id: PlayerId, level: BotLevel, team: Option<u8> },
    /// Changes one's own team, during warmup, round end, card pick and match end. Refused if that
    /// would make the teams uneven by more than one; a bot changes places if there is one.
    SetTeam { team: u8 },
    /// Host: deals out the teams anew. At the same times as `SetTeam`.
    ShuffleTeams,
    /// Stop or start playing. Takes effect at once during warmup, round end, card pick and match
    /// end, and otherwise when the round is over; `RosterUpdated` tells.
    SetSpectating(bool),
    /// An index into [`CHAT_PRESETS`]. Rate limited by the room; what is too much is ignored.
    Chat(u8),
    /// Host, if [`RoomSettings::host_kicks`]: removes a person, who cannot come back for a while.
    Kick { target: PlayerId },
    /// Starts a vote on removing a person. The caller votes yes.
    CallVote { target: PlayerId },
    /// One can change one's mind.
    CastVote { yes: bool },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hello {
    pub version: u16,
    pub name: String,
    pub look: PlayerLook,
    pub room: RoomSelector,
    /// From an earlier [`Welcome`], to carry on as the same player. Rooms ignore tokens they do
    /// not know, so it may be sent along whatever `room` is.
    pub rejoin: Option<RejoinToken>,
    /// Watch rather than play. Does not take up a place.
    pub spectate: bool,
}

/// Proves that somebody is a player who was in the room before. Known only to that player and
/// the room.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RejoinToken(pub u128);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoomSelector {
    /// Fullest public room with a free slot, or a new public room.
    #[default]
    Quick,
    /// A specific room (public or private). Case-insensitive.
    Code(String),
    /// A new room; private rooms are reachable only by code.
    Create { private: bool },
}

/// Cosmetics. Out-of-range values are legal; clients wrap them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerLook {
    /// Index into [`PLAYER_COLORS`]. The room may assign another one to keep colours distinct.
    pub color: u8,
    pub face: u8,
    pub hat: u8,
}

/// `0xRRGGBB`, one per slot.
pub const PLAYER_COLORS: [u32; crate::MAX_PLAYERS] =
    [0xff6b4a, 0x35c2ff, 0xffd23f, 0x7be36b, 0xc77dff, 0xff7ac6, 0x2ee6c0, 0xf2f0e6];

bitflags::bitflags! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
    pub struct Buttons: u8 {
        const JUMP = 1;
        const FIRE = 1 << 1;
        const PULSE = 1 << 2;
        const RELOAD = 1 << 3;
        /// Fast-fall / drop through one-way platforms.
        const DOWN = 1 << 4;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct InputFrame {
    /// Increases by at least one per frame sent; echoed in [`Snapshot::ack_seq`].
    pub seq: u32,
    /// -127 (left) ..= 127 (right).
    pub move_x: i8,
    /// World-space point being aimed at. A point rather than an angle, so shots go through the
    /// crosshair even if the server's blob is not quite where the client is showing it.
    pub aim: QVec,
    pub buttons: Buttons,
}

// ---------------------------------------------------------------- server -> client

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[expect(clippy::large_enum_variant, reason = "nearly all messages are snapshots")]
pub enum ServerMsg {
    /// Must stay the first variant with this layout: it is how other versions learn they are
    /// incompatible. The connection closes after an error, except for `BadRequest`.
    Error {
        code: ErrorCode,
        message: String,
    },
    Welcome(Box<Welcome>),
    Snapshot(Snapshot),
    Events(EventBatch),
    Pong {
        time: u32,
        tick: Tick,
    },
    /// Most people first, at most [`MAX_LISTED_ROOMS`].
    RoomList(Vec<RoomSummary>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorCode {
    VersionMismatch,
    /// Undecodable or out-of-order message.
    BadMessage,
    RoomNotFound,
    RoomFull,
    ServerFull,
    /// Removed: for falling too far behind, flooding, or by the others; or not let in because of
    /// the latter. The message says which.
    Kicked,
    /// A well-formed request that the room refused. Not fatal.
    BadRequest,
    /// The server or the room is shutting down.
    Closed,
}

/// Complete room state for someone who just joined. Later changes arrive as events.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Welcome {
    pub version: u16,
    pub you: PlayerId,
    pub tick: Tick,
    pub tick_rate: u8,
    pub snapshot_rate: u8,
    pub room: RoomInfo,
    pub map: MapInstance,
    /// Runtime-spawned props currently alive (the map's own props are in `map.def.props`).
    pub extra_props: Vec<(PropId, PropDef)>,
    /// Includes the recipient.
    pub roster: Vec<RosterEntry>,
    pub phase: PhaseInfo,
    /// Present it in [`Hello::rejoin`] after losing the connection. Stays the same when used.
    pub rejoin: RejoinToken,
    pub settings: Box<RoomSettings>,
    pub setup: RoundSetup,
    /// Rounds won by each team this match; empty without teams.
    pub team_scores: Vec<u8>,
    /// Whoever may change the settings: the person who has been here longest, playing or not.
    /// Coming back in time (see `rejoin`) counts as never having left. Changes arrive as
    /// [`GameEvent::HostChanged`].
    pub host: Option<PlayerId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomInfo {
    pub code: String,
    pub private: bool,
    pub max_players: u8,
    /// Round wins needed to win the match.
    pub points_to_win: u8,
    /// See [`RoomSettings::bot_fill`].
    pub bot_fill: u8,
    /// Whether it was opened as a private room; for [`RoomSettings::host_kicks`]. Everything else
    /// here is as of now; later changes arrive as [`GameEvent::SettingsChanged`].
    pub founded_private: bool,
}

/// A map being played. `started` is the clock origin for [`MotionDef`]s.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapInstance {
    pub started: Tick,
    pub def: MapDef,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RosterEntry {
    pub id: PlayerId,
    pub name: String,
    pub look: PlayerLook,
    pub bot: bool,
    /// Rounds won this match; with teams, by the team.
    pub score: u8,
    pub kills: u16,
    pub deaths: u16,
    /// In pick order; duplicates mean stacks.
    pub cards: Vec<CardId>,
    /// `None` without teams, and for spectators.
    pub team: Option<u8>,
    /// Only watching. Spectators have no blob, so they are not in snapshots.
    pub spectator: bool,
    /// `Some` for bots.
    pub bot_level: Option<BotLevel>,
    /// A bot placed by the host, which does not make room for people unless it has to.
    pub placed: bool,
}

impl RosterEntry {
    /// Somebody without any history.
    pub fn new(id: PlayerId, name: String, look: PlayerLook) -> Self {
        Self {
            id,
            name,
            look,
            bot: false,
            score: 0,
            kills: 0,
            deaths: 0,
            cards: vec![],
            team: None,
            spectator: false,
            bot_level: None,
            placed: false,
        }
    }

    /// What wins and loses rounds together with this player.
    pub fn side(&self) -> Side {
        self.team.map_or(Side::Player(self.id), Side::Team)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Phase {
    /// Fewer than two players: free play with respawns.
    #[default]
    Warmup,
    /// Map loaded, blobs placed, input locked.
    Countdown,
    Playing,
    RoundEnd,
    CardPick,
    MatchEnd,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseInfo {
    pub phase: Phase,
    /// 1-based within the match; 0 during warmup. Not 0 in [`Phase::Warmup`]: the match is on hold
    /// until somebody comes back, or somebody else comes.
    pub round: u16,
    /// Ticks until the phase times out; `None` when it is open-ended.
    pub ticks_left: Option<u16>,
}

// ---------------------------------------------------------------- codec

pub type CodecError = postcard::Error;

pub fn encode<T: Serialize>(msg: &T) -> Vec<u8> {
    postcard::to_stdvec(msg).expect("protocol types always serialize")
}

/// Decodes one message, rejecting trailing bytes.
pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, CodecError> {
    let (msg, rest) = postcard::take_from_bytes(bytes)?;
    if rest.is_empty() { Ok(msg) } else { Err(CodecError::DeserializeBadEncoding) }
}

/// Reads the version out of an encoded `Hello`, even one from an incompatible protocol version.
pub fn peek_hello_version(bytes: &[u8]) -> Option<u16> {
    let ((variant, version), _) = postcard::take_from_bytes::<(u8, u16)>(bytes).ok()?;
    (variant == 0).then_some(version)
}

/// Characters that have no place in a name because they cannot be seen, or change direction.
pub fn invisible(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

/// Makes a client-supplied name safe to display. Never returns an empty string.
pub fn sanitize_name(name: &str) -> String {
    let cleaned: String = name.chars().filter(|c| !c.is_control()).collect();
    let cleaned: String = cleaned.trim().chars().take(MAX_NAME_CHARS).collect();
    if cleaned.is_empty() { "Blob".into() } else { cleaned }
}

impl InputFrame {
    pub fn new(seq: u32, move_x: f32, aim: Vec2, buttons: Buttons) -> Self {
        let move_x = (move_x.clamp(-1.0, 1.0) * 127.0) as i8;
        Self { seq, move_x, aim: aim.into(), buttons }
    }
    /// -1.0 ..= 1.0
    pub fn move_axis(&self) -> f32 {
        (self.move_x as f32 / 127.0).max(-1.0)
    }
}
