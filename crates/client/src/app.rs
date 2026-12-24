//! The application's state machine: menu, connecting, playing, connection lost. Decides what
//! happens next; `game_root` carries it out. Free of Godot types.

use crate::net::Scenario;
use crate::settings::Settings;
use std::collections::BTreeMap;
use tumblefire_core::protocol::{
    BotLevel, ErrorCode, MapDef, PlayerId, RejoinToken, RoomSelector, RoomSettings,
};
use tumblefire_core::room::{BotSpec, RoomConfig};

/// How a server is reached. What we may do there, tell it and call it depends on this, never on
/// its address: a friend's game looks like one on this machine, and has another port every time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Via {
    /// By its URL.
    Address(String),
    /// It runs in this process, for people on this machine and friends with the code.
    Home,
    /// A friend's game, by its code as [`crate::net::online::code`] writes it.
    Code(String),
}

/// Somewhere to play.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// In-process, against bots.
    Offline,
    /// In-process, for learning how it works.
    Tutorial,
    /// In-process, for trying things out.
    Practice,
    Server {
        via: Via,
        room: RoomSelector,
    },
    Demo(Scenario),
    /// In-process, on a map from the workshop. When testing, there is no pause menu: Escape leads
    /// straight back to the editor.
    Map {
        map: Box<MapDef>,
        bots: u8,
        level: Option<BotLevel>,
        test: bool,
    },
}

impl Target {
    /// What the room in this process is to be like. `special`: for the lesson and the like, which
    /// have their own ideas. `rules`: those of offline games. `here`: how many people play.
    pub fn room(
        &self,
        special: Option<RoomConfig>,
        rules: Option<&(RoomSettings, Vec<BotSpec>)>,
        here: u8,
        seed: u64,
    ) -> RoomConfig {
        let mut config = special.unwrap_or(RoomConfig { seed, ..Default::default() });
        match self {
            Self::Map { map, bots, level, .. } => {
                config.maps = vec![(**map).clone()];
                // That counts everybody.
                config.bot_fill = if *bots == 0 { 0 } else { bots + here };
                config.bot_level = *level;
            }
            Self::Offline => {
                if let Some((settings, bots)) = rules.cloned() {
                    (config.settings, config.bots) = (Some(Box::new(settings)), bots);
                }
            }
            Self::Tutorial | Self::Practice | Self::Server { .. } | Self::Demo(_) => {}
        }
        config
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    #[default]
    Menu,
    Connecting,
    Playing,
    /// Not connected, telling the player why.
    Lost,
}

/// What the player can do about a failure.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Remedy {
    /// The same again.
    #[default]
    Retry,
    /// There is no room with this code: correct it.
    EnterCode(String),
    /// That room is not to be had, but others are.
    QuickPlay,
    /// The others did not want us there any more: only other rooms will do.
    Banned,
    /// The game that ran here is over: open another one.
    HostAgain,
}

/// What to do in the next room that is entered, other than playing.
#[derive(Debug, Default)]
pub struct Plans {
    /// Only watch. This is how it begins; see [`Plans::watches`].
    pub spectate: bool,
    /// By seat, who has last been watching in this room, or wants to, rather than play.
    watching: BTreeMap<usize, bool>,
    /// What a room that is being opened is going to be like.
    pub founding: Option<(RoomSettings, Vec<BotSpec>)>,
    /// A map to put into the room on the server that is being opened.
    pub hosting: Option<Box<MapDef>>,
    /// Leaving leads back to the workshop.
    pub from_workshop: bool,
}

impl Plans {
    /// Off to somewhere else than the last time. That may never have been reached, so forgets what
    /// was only meant for there.
    pub fn heading_for(&mut self, target: &Target) {
        let server = matches!(target, Target::Server { room: RoomSelector::Create { .. }, .. });
        if !server {
            (self.founding, self.hosting) = (None, None);
        }
        if !matches!(target, Target::Map { .. }) && self.hosting.is_none() {
            self.from_workshop = false;
        }
        // There would be nobody else to watch.
        if matches!(target, Target::Tutorial | Target::Practice | Target::Map { .. }) {
            self.spectate = false;
        }
        self.watching.clear();
    }

    /// Takes note of what somebody in the room does.
    pub fn saw(&mut self, slot: usize, watches: bool) {
        self.watching.insert(slot, watches);
    }
    /// Somebody has got up: whoever sits there next is somebody else.
    pub fn left(&mut self, slot: usize) {
        self.watching.remove(&slot);
    }
    /// Whether this seat is to enter the room only to watch. Whoever returns does what they did
    /// before. Somebody new watches if all the others do.
    pub fn watches(&self, slot: usize) -> bool {
        let others = || match self.watching.is_empty() {
            true => self.spectate,
            false => self.watching.values().all(|&w| w),
        };
        self.watching.get(&slot).copied().unwrap_or_else(others)
    }
}

/// What there is nothing to choose about any more: see [`Flow::kept`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    /// As we chose for this game: whether our address is hidden.
    Mine(bool),
    /// The host hides everybody's, ours included.
    Everyone,
}

impl Kept {
    pub fn hides(self) -> bool {
        self != Self::Mine(false)
    }
}

#[derive(Debug, Default)]
pub struct Flow {
    stage: Stage,
    target: Option<Target>,
    /// What the player originally asked for; `target` becomes the room that came of it.
    asked: Option<RoomSelector>,
    /// Whose game that is, if it is a friend's: see [`Flow::arrived`].
    host: Option<String>,
    /// Why the connection failed.
    pub reason: String,
    /// Code of the room we were in.
    pub code: Option<String>,
    /// The connection that failed belonged to a game we were in, rather than one we never got into.
    pub dropped: bool,
    pub remedy: Remedy,
    /// Lets us carry on in the last room we were in, on that server. Presented whenever we join
    /// anything there, even after going back to the menu: whether it is still good, and for the
    /// room at hand, is for the server to know. Survives everything but the next `Welcome`.
    /// Everybody on the couch has one of their own.
    tickets: BTreeMap<usize, (String, RejoinToken)>,
    /// Whom nobody here wants to hear, with their names, and in which room of which server. That
    /// is over in the next one.
    muted: Option<(String, String, BTreeMap<PlayerId, String>)>,
    /// Whether the friends in this game are not to see our address: see [`Flow::choose`].
    hides: bool,
    /// Their host hides everybody's address, so [`Flow::hides`] is on, which need not be our choice.
    host_hides: bool,
    /// That was for a game we have been in, so it stays like that on every way back.
    been_in: bool,
    /// Whether the current attempt is an automatic one.
    pub reconnecting: bool,
    /// Retrying would not help (or was refused).
    fatal: bool,
    /// The one automatic attempt has been used.
    retried: bool,
}

impl Flow {
    pub fn stage(&self) -> Stage {
        self.stage
    }
    /// Whether somebody is trying out the map that they are editing.
    pub fn testing(&self) -> bool {
        matches!(self.target, Some(Target::Map { test: true, .. }))
    }
    pub fn offline(&self) -> bool {
        !matches!(self.target, Some(Target::Server { .. }))
    }

    /// The player wants to play. The caller opens the connection, after [`Flow::choose`].
    pub fn start(&mut self, target: Target) {
        let kept =
            self.kept().filter(|_| matches!(target, Target::Server { via: Via::Code(_), .. }));
        self.leave();
        self.stage = Stage::Connecting;
        self.target = Some(target);
        (self.hides, self.been_in) = (kept.is_some_and(Kept::hides), kept.is_some());
        self.host_hides = kept == Some(Kept::Everyone);
    }

    /// Whether to keep our address from the friends whose game we have just set out for, if that is
    /// still to be decided. It holds for as long as this is about the same game.
    pub fn choose(&mut self, settings: &Settings) {
        if !self.been_in {
            self.hides = settings.hide_joining;
        }
    }
    /// What that has come to.
    pub fn hides(&self) -> bool {
        self.hides
    }
    /// The same if we are about to type the new code of a game that we have been in: then there is
    /// nothing to choose. Whoever goes back to the menu first is free to. What this says holds for
    /// whatever code is typed there, as it could be that of another game.
    pub fn kept(&self) -> Option<Kept> {
        let typing = matches!(self.remedy, Remedy::EnterCode(_));
        let friend = matches!(self.via(), Some(Via::Code(_)));
        let kept = if self.host_hides { Kept::Everyone } else { Kept::Mine(self.hides) };
        (typing && friend && self.been_in).then_some(kept)
    }

    /// The player wants to try the same thing again. Returns where to connect.
    pub fn retry(&mut self) -> Option<Target> {
        let (target, asked) = (self.target.clone()?, self.asked.take());
        let chosen = (self.hides, self.host_hides, self.been_in);
        self.start(target.clone());
        (self.hides, self.host_hides, self.been_in) = chosen;
        self.dropped = asked.is_some();
        self.asked = asked;
        Some(target)
    }

    /// There is a way to the server. For a friend's game, `host` is what proves that it is theirs.
    /// It stays the same if they get another code, and nobody else can have it. Call this whenever
    /// a connection is about to be made, and before [`Flow::rejoin`]. `hides`: that host hides
    /// everybody's address.
    pub fn arrived(&mut self, host: Option<String>, hides: bool) {
        (self.host, self.host_hides) = (host, hides);
        // Also on every way back, or they could tell us something else then, and see us after all.
        self.hides |= hides;
    }

    /// `Welcome` arrived for somebody.
    pub fn joined(&mut self, slot: usize, code: &str, rejoin: RejoinToken) {
        self.stage = Stage::Playing;
        self.dropped = true;
        self.been_in = true;
        self.remedy = Remedy::Retry;
        self.reconnecting = false;
        self.fatal = false;
        self.code = Some(code.into());
        // From now on "the same game" means this room, not another quick match.
        if let Some(place) = self.place() {
            self.tickets.insert(slot, (place, rejoin));
        }
        if let Some(Target::Server { room, .. }) = &mut self.target {
            let was = std::mem::replace(room, RoomSelector::Code(code.into()));
            self.asked.get_or_insert(was);
        }
    }

    /// Remembers who is muted in this room, for when we come back.
    pub fn keep_muted(&mut self, muted: BTreeMap<PlayerId, String>) {
        let place = self.place().zip(self.code.clone());
        self.muted = place.map(|(server, code)| (server, code, muted));
    }
    /// Those who were muted in this room. Call after [`Flow::joined`].
    pub fn muted(&self) -> BTreeMap<PlayerId, String> {
        let here = |m: &&(String, String, _)| {
            self.place().as_ref() == Some(&m.0) && self.code.as_ref() == Some(&m.1)
        };
        self.muted.as_ref().filter(here).map(|m| m.2.clone()).unwrap_or_default()
    }

    /// For [`tumblefire_core::protocol::Hello::rejoin`].
    pub fn rejoin(&self, slot: usize) -> Option<RejoinToken> {
        let (server, token) = self.tickets.get(&slot)?;
        (self.place().as_ref() == Some(server)).then_some(*token)
    }
    /// Where somebody has to go to be in the same room as the others.
    pub fn target(&self) -> Option<&Target> {
        self.target.as_ref()
    }
    /// How we get to the server in question.
    pub fn via(&self) -> Option<&Via> {
        match &self.target {
            Some(Target::Server { via, .. }) => Some(via),
            _ => None,
        }
    }
    /// The address of the server in question, if it has one that means something to people.
    pub fn url(&self) -> Option<&str> {
        match self.via() {
            Some(Via::Address(url)) => Some(url),
            _ => None,
        }
    }
    /// Under what to remember things about this server. Nowhere if it is not known whose it is.
    fn place(&self) -> Option<String> {
        Some(match self.via()? {
            Via::Address(url) => url.clone(),
            Via::Home => "home".into(),
            Via::Code(_) => format!("lilypad:{}", self.host.as_ref()?),
        })
    }

    /// The game has been running fine for a while: the next hiccup deserves a reconnect again.
    pub fn settled(&mut self) {
        self.retried = false;
    }

    /// The way to the server is gone for good, for this reason, and trying it again by itself is
    /// pointless. Call [`Flow::closed`] after that.
    pub fn cut_off(&mut self, why: &str) {
        if !self.fatal {
            self.fatal = true;
            self.reason = sentence(why);
            self.remedy = self.again();
        }
    }
    /// Nobody has that code. If it was right before, the game is over, or has another one.
    pub fn wrong_code(&mut self, why: &str) {
        let before = "That code does not work any more. If the game goes on, ask for the new one.";
        self.cut_off(if self.asked.is_some() { before } else { why });
        if let Some(Via::Code(code)) = self.via() {
            self.remedy = Remedy::EnterCode(code.clone());
        }
    }
    /// The host has thrown us out, which counts whatever else we have heard.
    pub fn removed(&mut self, why: &str) {
        if self.remedy != Remedy::Banned {
            self.reason = sentence(why);
        }
        (self.fatal, self.remedy) = (true, Remedy::Banned);
        self.tickets.clear();
    }
    /// What there is to do if nothing special is wrong.
    fn again(&self) -> Remedy {
        match self.via() {
            Some(Via::Home) => Remedy::HostAgain,
            _ => Remedy::Retry,
        }
    }

    /// The server explained itself before closing the connection.
    pub fn error(&mut self, code: ErrorCode, message: &str) {
        self.fatal = true;
        if matches!(self.via(), Some(Via::Home | Via::Code(_))) {
            return self.error_there(code, message);
        }
        self.reason = match code {
            ErrorCode::VersionMismatch => {
                "This server runs a different version of Tumblefire. Update the game and try \
                 again."
                    .into()
            }
            ErrorCode::RoomNotFound if self.asked.is_some() => {
                "The room you were in is gone.".into()
            }
            ErrorCode::RoomNotFound => match self.room_code() {
                Some(c) => {
                    format!("There is no room called {c}. Check the code with your friends.")
                }
                None => "That room no longer exists.".into(),
            },
            ErrorCode::RoomFull => match self.room_code() {
                Some(c) if self.dropped => {
                    format!("Room {c} has filled up in the meantime.")
                }
                Some(c) => format!("Room {c} is full."),
                None => "That room is full.".into(),
            },
            ErrorCode::ServerFull => "The server is full. Try again in a minute.".into(),
            ErrorCode::Kicked if message.is_empty() => "The server dropped you.".into(),
            // The room may have closed rather than the server.
            ErrorCode::Closed if !message.is_empty() => sentence(message),
            ErrorCode::Closed => "The server is shutting down.".into(),
            _ => sentence(message),
        };
        self.remedy = match (code, &self.asked, self.room_code()) {
            (ErrorCode::RoomFull, ..) => Remedy::QuickPlay,
            // The server also drops people for other reasons (a flood of messages); those words
            // are always about a room.
            (ErrorCode::Kicked, ..) if message.contains("room") => Remedy::Banned,
            // It was right before, so there is nothing to correct.
            (ErrorCode::RoomNotFound, Some(RoomSelector::Code(_)), _) => Remedy::QuickPlay,
            (ErrorCode::RoomNotFound, None, Some(c)) => Remedy::EnterCode(c.into()),
            _ => Remedy::Retry,
        };
        if self.remedy == Remedy::Banned {
            // Nothing to come back to.
            self.tickets.clear();
        }
        // The room does not exist any more: another attempt has to find a new one.
        if matches!(code, ErrorCode::RoomNotFound | ErrorCode::Closed) {
            self.ask_anew();
        }
    }

    /// Gives up on the room we were in: from now on, we want what the player originally asked for.
    fn ask_anew(&mut self) {
        if let Some(Target::Server { room, .. }) = &mut self.target
            && let Some(asked) = self.asked.take()
        {
            *room = asked;
        }
    }

    /// The same for what has no address. It may be a friend's game with only one room, which does
    /// not care what is asked for, or a server with many. Nobody knows about the codes of those
    /// rooms, so they are not mentioned, and trying again has to find another one if need be.
    fn error_there(&mut self, code: ErrorCode, message: &str) {
        self.reason = match code {
            ErrorCode::VersionMismatch => OTHER_VERSION.into(),
            ErrorCode::RoomFull | ErrorCode::ServerFull => "That game is full.".into(),
            ErrorCode::RoomNotFound if self.asked.is_some() || message.is_empty() => {
                "That game is over.".into()
            }
            ErrorCode::Closed if message.is_empty() || message.contains("shutting down") => {
                "The host has ended the game.".into()
            }
            _ if message.is_empty() => "The host's game has dropped you.".into(),
            _ => sentence(message),
        };
        self.remedy = match code {
            ErrorCode::Kicked if message.contains("room") => Remedy::Banned,
            _ => self.again(),
        };
        if self.remedy == Remedy::Banned {
            self.tickets.clear();
        }
        if matches!(code, ErrorCode::RoomNotFound | ErrorCode::Closed | ErrorCode::RoomFull) {
            self.ask_anew();
        }
    }

    /// Why a connection ended, without the address in this machine that led there.
    fn explain(&self, reason: &str) -> String {
        let inside = reason.contains("127.0.0.1") || reason.contains("localhost");
        match self.via() {
            Some(Via::Code(_)) if inside => "Your friend's game does not answer.".into(),
            Some(Via::Home) if inside => "The game on this computer does not answer.".into(),
            _ => sentence(reason),
        }
    }

    /// The connection ended (all of them, if there were several). Returns where to reconnect to if that is worth an attempt.
    pub fn closed(&mut self, reason: &str) -> Option<Target> {
        let was = self.stage;
        if matches!(was, Stage::Menu | Stage::Lost) {
            return None;
        }
        if !self.fatal {
            self.reason = self.explain(reason);
            self.remedy = self.again();
            if was == Stage::Playing && !self.offline() && !self.retried {
                self.retried = true;
                self.stage = Stage::Connecting;
                self.reconnecting = true;
                return self.target.clone();
            }
        }
        self.stage = Stage::Lost;
        self.reconnecting = false;
        None
    }

    /// Back to the menu, whatever is going on.
    pub fn leave(&mut self) {
        *self = Self {
            tickets: std::mem::take(&mut self.tickets),
            muted: self.muted.take(),
            ..Default::default()
        };
    }

    fn room_code(&self) -> Option<&str> {
        match &self.target {
            Some(Target::Server { room: RoomSelector::Code(c), .. }) => Some(c),
            _ => None,
        }
    }
}

/// If nobody has told us which of the two is older.
pub const OTHER_VERSION: &str =
    "Your friend's game has a different version. Whoever has the older one has to update it.";

/// Something a server said, for showing to people.
pub fn sentence(s: &str) -> String {
    let mut chars = s.trim().chars();
    match chars.next() {
        None => "The connection was closed.".into(),
        Some(first) => {
            let dot = if s.trim_end().ends_with(['.', '!', '?']) { "" } else { "." };
            format!("{}{}{dot}", first.to_uppercase(), chars.as_str())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tumblefire_core::protocol::Mutators;

    const TOKEN: RejoinToken = RejoinToken(5);

    fn at(url: &str) -> Via {
        Via::Address(url.into())
    }
    fn quick() -> Target {
        Target::Server { via: at("ws://a"), room: RoomSelector::Quick }
    }

    /// A room could not be opened, and then somebody does something else.
    #[test]
    fn plans_are_for_one_place() {
        let map = || Box::new(tumblefire_core::maps::all().remove(0));
        let create =
            Target::Server { via: at("ws://a"), room: RoomSelector::Create { private: true } };
        let test = |test| Target::Map { map: map(), bots: 1, level: None, test };
        let plans = || Plans {
            spectate: true,
            founding: Some((RoomConfig::default().initial_settings(), vec![])),
            hosting: Some(map()),
            from_workshop: true,
            ..Default::default()
        };
        let mut p = plans();
        p.heading_for(&create);
        assert!(p.founding.is_some() && p.hosting.is_some() && p.from_workshop);
        for target in [Target::Offline, Target::Tutorial, Target::Practice, test(true), quick()] {
            let mut p = plans();
            p.heading_for(&target);
            assert!(p.founding.is_none() && p.hosting.is_none(), "{target:?}");
            assert_eq!(p.from_workshop, target == test(true), "{target:?}");
            assert_eq!(p.spectate, matches!(target, Target::Offline | Target::Server { .. }));
        }
    }

    /// The rules of offline games are for those only.
    #[test]
    fn the_lesson_has_its_own_rules() {
        let mut rules = RoomConfig::default().initial_settings();
        (rules.bot_fill, rules.points_to_win) = (6, 9);
        rules.mutators = Mutators::empty();
        let rules = (rules, vec![BotSpec::default()]);
        let room = |t: &Target, special| t.room(special, Some(&rules), 1, 5);

        let lesson = || Some(crate::tutorial::room(5));
        let config = room(&Target::Tutorial, lesson());
        assert!(config.bots.is_empty());
        let mine = config.initial_settings();
        assert_eq!(mine, lesson().unwrap().initial_settings());
        assert_eq!(mine.bot_fill, 0);
        assert!(mine.mutators.contains(Mutators::WINNER_PICKS));

        let config = room(&Target::Offline, None);
        assert_eq!(
            (config.initial_settings(), config.bots, config.seed),
            (rules.0.clone(), rules.1.clone(), 5)
        );
        let map = Box::new(tumblefire_core::maps::all().remove(3));
        let target = Target::Map { map: map.clone(), bots: 2, level: None, test: true };
        let config = room(&target, None);
        assert_eq!((config.bot_fill, config.maps.len()), (3, 1));
        assert!(config.settings.is_none() && config.maps[0] == *map);
        for other in [Target::Practice, quick()] {
            assert!(room(&other, None).settings.is_none(), "{other:?}");
        }
    }

    #[test]
    fn everybody_watches_or_plays_as_they_did() {
        let mut p = Plans { spectate: true, ..Default::default() };
        p.heading_for(&quick());
        assert!(p.watches(0) && p.watches(1), "came to watch");
        p.saw(0, true);
        assert!(p.watches(1), "and the others with them");
        // The first one plays now: so does whoever joins them, and whoever returns.
        p.saw(0, false);
        assert!(!p.watches(0) && !p.watches(1));
        // One of them watches, and loses their connection.
        p.saw(1, true);
        assert!(p.watches(1) && !p.watches(0) && !p.watches(2));
        // Somebody else sits down there.
        p.left(1);
        assert!(!p.watches(1));
        // The next room is another matter.
        p.saw(0, true);
        p.spectate = false;
        p.heading_for(&quick());
        assert!(!p.watches(0) && !p.watches(1));
    }

    #[test]
    fn who_is_muted_is_remembered_for_that_room() {
        let pip = || BTreeMap::from([(4, "Pip".to_string())]);
        let mut f = Flow::default();
        f.start(quick());
        f.joined(0, "ABCD", TOKEN);
        assert!(f.muted().is_empty());
        f.keep_muted(pip());
        // By itself, by hand, and by way of the menu.
        assert!(f.closed("lost").is_some());
        f.joined(0, "ABCD", TOKEN);
        assert_eq!(f.muted(), pip());
        f.closed("lost");
        f.closed("lost");
        f.retry();
        f.joined(0, "ABCD", TOKEN);
        assert_eq!(f.muted(), pip());
        f.leave();
        f.start(quick());
        f.joined(0, "ABCD", TOKEN);
        assert_eq!(f.muted(), pip());
        // Numbers mean somebody else elsewhere.
        f.start(quick());
        f.joined(0, "BCDF", TOKEN);
        assert!(f.muted().is_empty());
        f.start(Target::Server { via: at("ws://b"), room: RoomSelector::Quick });
        f.joined(0, "ABCD", TOKEN);
        assert!(f.muted().is_empty());
        f.start(Target::Offline);
        f.joined(0, "ABCD", TOKEN);
        f.keep_muted(pip());
        assert!(f.muted().is_empty());
    }

    #[test]
    fn reconnects_once_to_the_same_room() {
        let mut f = Flow::default();
        f.start(quick());
        f.joined(0, "ABCD", TOKEN);
        let again = f.closed("reset");
        let room = RoomSelector::Code("ABCD".into());
        assert_eq!(again, Some(Target::Server { via: at("ws://a"), room }));
        assert_eq!((f.stage(), f.reconnecting), (Stage::Connecting, true));
        // The attempt fails: give up.
        assert_eq!(f.closed("connection refused"), None);
        assert_eq!((f.stage(), f.reason.as_str()), (Stage::Lost, "Connection refused."));
    }

    #[test]
    fn a_lasting_reconnect_earns_another() {
        let mut f = Flow::default();
        f.start(quick());
        f.joined(0, "ABCD", TOKEN);
        assert!(f.closed("x").is_some());
        f.joined(0, "ABCD", TOKEN);
        assert_eq!(f.stage(), Stage::Playing);
        f.settled();
        assert!(f.closed("x").is_some());
        f.joined(0, "ABCD", TOKEN);
        assert_eq!(f.closed("x"), None);
    }

    #[test]
    fn explained_errors_are_final() {
        let mut f = Flow::default();
        f.start(Target::Server { via: at("ws://a"), room: RoomSelector::Code("QQQQ".into()) });
        f.error(ErrorCode::RoomNotFound, "no such room");
        assert_eq!(f.closed("connection closed"), None);
        assert_eq!(f.stage(), Stage::Lost);
        assert!(f.reason.contains("QQQQ"));
        f.start(quick());
        f.joined(0, "ABCD", TOKEN);
        f.error(ErrorCode::Kicked, "too slow");
        assert_eq!(f.closed(""), None);
        assert_eq!(f.reason, "Too slow.");
    }

    /// The server restarts: the room is gone for good, but quick play still finds another one.
    #[test]
    fn trying_again_after_the_room_is_gone() {
        for told in [true, false] {
            let mut f = Flow::default();
            f.start(quick());
            f.joined(0, "ABCD", TOKEN);
            if told {
                f.error(ErrorCode::Closed, "");
                assert_eq!(f.closed(""), None);
            } else {
                assert!(f.closed("lost").is_some());
                assert_eq!(f.closed("nothing there"), None);
                // Back to the same room, as long as it might exist.
                assert_ne!(f.retry(), Some(quick()));
                assert_eq!(f.stage(), Stage::Connecting);
                f.error(ErrorCode::RoomNotFound, "");
                assert_eq!((f.closed(""), f.reason.contains("gone")), (None, true));
            }
            assert_eq!(f.retry(), Some(quick()));
        }
    }

    /// The same on a server with many rooms that is reached by a code.
    #[test]
    fn trying_again_behind_a_code() {
        let there = || by(Via::Code("7K3M-QX9D".into()));
        for (error, words) in [
            (ErrorCode::RoomNotFound, "no room with that code"),
            (ErrorCode::Closed, "the server is shutting down"),
            (ErrorCode::RoomFull, "that room is full"),
        ] {
            let mut f = Flow::default();
            f.start(there());
            f.arrived(Some("ada".into()), false);
            f.joined(0, "ABCD", TOKEN);
            // By itself, back to the same room; and by hand, as long as nobody says that it is gone.
            for again in [f.closed("lost"), f.closed("lost").or_else(|| f.retry())] {
                let room = RoomSelector::Code("ABCD".into());
                let via = Via::Code("7K3M-QX9D".into());
                assert_eq!(again, Some(Target::Server { via, room }), "{error:?}");
            }
            f.error(error, words);
            assert_eq!((f.closed(""), &f.remedy), (None, &Remedy::Retry));
            assert_eq!(f.retry(), Some(there()), "{error:?}");
            // The server knows best whether that is still good for anything.
            f.arrived(Some("ada".into()), false);
            assert_eq!(f.rejoin(0), Some(TOKEN));
            f.joined(0, "BCDF", RejoinToken(6));
            assert_eq!(f.stage(), Stage::Playing);
        }
        // Nothing is over that has never begun.
        let mut f = Flow::default();
        f.start(there());
        f.error(ErrorCode::RoomNotFound, "there is nothing to watch right now");
        assert_eq!((f.closed(""), f.dropped, &f.remedy), (None, false, &Remedy::Retry));
        assert_eq!(f.reason, "There is nothing to watch right now.");
        assert_eq!(f.retry(), Some(there()));
    }

    #[test]
    fn nobody_returns_to_where_they_were_thrown_out() {
        for words in [
            "the host has removed you from the room",
            "the others have voted you out of the room",
            "you were removed from that room not long ago",
        ] {
            let mut f = Flow::default();
            f.start(quick());
            f.joined(0, "ABCD", TOKEN);
            assert!(f.rejoin(0).is_some());
            f.error(ErrorCode::Kicked, words);
            assert_eq!(f.closed(""), None);
            assert_eq!((f.stage(), &f.remedy), (Stage::Lost, &Remedy::Banned));
            assert!(f.reason.contains("room"), "{}", f.reason);
            assert_eq!(f.rejoin(0), None);
        }
    }

    #[test]
    fn a_wrong_code_can_be_corrected() {
        let code = |c: &str| RoomSelector::Code(c.into());
        let mut f = Flow::default();
        f.start(Target::Server { via: at("ws://a"), room: code("QQQQ") });
        f.error(ErrorCode::RoomNotFound, "");
        f.closed("");
        assert_eq!((f.dropped, &f.remedy), (false, &Remedy::EnterCode("QQQQ".into())));
        assert_eq!(f.url(), Some("ws://a"));

        // One that was right before is not wrong now, but gone.
        f.start(Target::Server { via: at("ws://a"), room: code("ABCD") });
        assert_eq!(f.remedy, Remedy::Retry);
        f.joined(0, "ABCD", TOKEN);
        assert!(f.closed("lost").is_some());
        f.error(ErrorCode::RoomNotFound, "");
        f.closed("");
        assert_eq!((f.dropped, &f.remedy), (true, &Remedy::QuickPlay));
    }

    #[test]
    fn not_getting_in_is_not_a_disconnect() {
        let mut f = Flow::default();
        f.start(quick());
        assert_eq!(f.closed("nothing is listening there"), None);
        assert_eq!((f.stage(), f.dropped, &f.remedy), (Stage::Lost, false, &Remedy::Retry));
        f.retry();
        f.error(ErrorCode::VersionMismatch, "");
        f.closed("");
        assert!(!f.dropped);
        let room = RoomSelector::Code("ABCD".into());
        f.start(Target::Server { via: at("ws://a"), room });
        f.error(ErrorCode::RoomFull, "");
        f.closed("");
        assert_eq!((f.dropped, &f.remedy), (false, &Remedy::QuickPlay));
        assert_eq!(f.reason, "Room ABCD is full.");

        // A lost game stays one, however often returning to it fails.
        f.start(quick());
        f.joined(0, "ABCD", TOKEN);
        f.closed("lost");
        for _ in 0..2 {
            f.closed("nothing is listening there");
            assert_eq!((f.stage(), f.dropped), (Stage::Lost, true));
            f.retry();
        }
        f.error(ErrorCode::RoomFull, "");
        assert_eq!((f.dropped, &f.remedy), (true, &Remedy::QuickPlay));
    }

    #[test]
    fn the_token_is_kept_for_that_server() {
        let mut f = Flow::default();
        f.start(quick());
        assert_eq!(f.rejoin(0), None);
        f.joined(0, "ABCD", TOKEN);
        // The automatic attempt, trying again, and coming back by way of the menu.
        f.closed("lost");
        assert_eq!(f.rejoin(0), Some(TOKEN));
        f.closed("lost");
        f.retry();
        assert_eq!(f.rejoin(0), Some(TOKEN));
        f.leave();
        assert_eq!(f.rejoin(0), None);
        f.start(quick());
        assert_eq!(f.rejoin(0), Some(TOKEN));
        // Not anybody else's business.
        f.start(Target::Server { via: at("ws://b"), room: RoomSelector::Quick });
        assert_eq!(f.rejoin(0), None);
        f.start(Target::Offline);
        f.joined(0, "LOCL", RejoinToken(6));
        assert_eq!(f.rejoin(0), None);
        f.start(quick());
        assert_eq!(f.rejoin(0), Some(TOKEN));
        f.joined(0, "BCDF", RejoinToken(7));
        f.closed("lost");
        assert_eq!(f.rejoin(0), Some(RejoinToken(7)));
    }

    #[test]
    fn everybody_has_their_own_token() {
        let mut f = Flow::default();
        f.start(quick());
        f.joined(0, "ABCD", TOKEN);
        // The others go to the same room, whatever was asked for.
        let room = RoomSelector::Code("ABCD".into());
        assert_eq!(f.target(), Some(&Target::Server { via: at("ws://a"), room }));
        assert_eq!(f.rejoin(2), None);
        f.joined(2, "ABCD", RejoinToken(8));
        assert!(f.closed("lost").is_some());
        assert_eq!((f.rejoin(0), f.rejoin(2)), (Some(TOKEN), Some(RejoinToken(8))));
        assert!(f.retry().is_some());
    }

    /// The way to a friend's game, or to the one that runs here.
    fn by(via: Via) -> Target {
        Target::Server { via, room: RoomSelector::Quick }
    }

    #[test]
    fn whoever_is_removed_does_not_go_back() {
        let friends = || by(Via::Code("7K3M-QX9D".into()));
        // Whether the game has said so or not, or only something else.
        for heard in [None, Some((ErrorCode::Closed, "")), Some((ErrorCode::Kicked, "the room"))] {
            let mut f = Flow::default();
            f.start(friends());
            f.arrived(Some("ada".into()), false);
            f.joined(0, "ABCD", TOKEN);
            assert_eq!(f.rejoin(0), Some(TOKEN));
            if let Some((code, words)) = heard {
                f.error(code, words);
            }
            f.removed("The host removed you from the game.");
            assert_eq!((f.closed(""), f.stage(), &f.remedy), (None, Stage::Lost, &Remedy::Banned));
            f.start(friends());
            f.arrived(Some("ada".into()), false);
            assert_eq!(f.rejoin(0), None);
        }
        // It can also turn out while we are on our way back.
        let mut f = Flow::default();
        f.start(friends());
        f.joined(0, "ABCD", TOKEN);
        let back = Target::Server {
            via: Via::Code("7K3M-QX9D".into()),
            room: RoomSelector::Code("ABCD".into()),
        };
        assert_eq!(f.closed("the connection was lost"), Some(back));
        f.removed("The host removed you from the game.");
        assert_eq!((f.closed(""), &f.remedy), (None, &Remedy::Banned));
        assert_eq!(f.reason, "The host removed you from the game.");
    }

    /// All of them are reached at some port of this machine, and the next stranger may get the
    /// same one: nobody is shown what somebody else gave us.
    #[test]
    fn tokens_do_not_cross_over() {
        let code = |c: &str| by(Via::Code(c.into()));
        // The last two have had the same code, one after the other.
        let all = [
            (quick(), None),
            (by(Via::Home), None),
            (code("7K3M-QX9D"), Some("ada")),
            (code("AAAA-BBBB"), Some("bo")),
            (code("AAAA-BBBB"), Some("cy")),
        ];
        for (i, (mine, host)) in all.iter().enumerate() {
            let mut f = Flow::default();
            f.start(mine.clone());
            f.arrived(host.map(Into::into), false);
            f.joined(0, "ABCD", TOKEN);
            f.keep_muted(BTreeMap::from([(4, "Pip".to_string())]));
            for (j, (other, host)) in all.iter().enumerate() {
                f.start(other.clone());
                f.arrived(host.map(Into::into), false);
                assert_eq!(f.rejoin(0), (i == j).then_some(TOKEN), "{mine:?} and {other:?}");
                f.code = Some("ABCD".into());
                assert_eq!(f.muted().is_empty(), i != j, "{mine:?} and {other:?}");
            }
        }
    }

    /// The seat and all the rest belong to the host and not to the code.
    #[test]
    fn a_new_code_leads_to_the_same_seat() {
        let code = |c: &str| by(Via::Code(c.into()));
        let mut f = Flow::default();
        f.start(code("7K3M-QX9D"));
        f.arrived(Some("ada".into()), false);
        f.joined(0, "ABCD", TOKEN);
        f.keep_muted(BTreeMap::from([(4, "Pip".to_string())]));
        // Lost, and the old code is not good any more, which is where the new one can be typed.
        assert!(f.closed("lost").is_some());
        f.wrong_code("There is no game with that code.");
        assert_eq!(f.closed(""), None);
        assert_eq!(f.remedy, Remedy::EnterCode("7K3M-QX9D".into()));
        assert!(f.reason.contains("ask for the new one"), "{}", f.reason);
        f.start(code("AAAA-BBBB"));
        // Not before it is clear who that is.
        assert_eq!(f.rejoin(0), None);
        f.arrived(Some("ada".into()), false);
        assert_eq!(f.rejoin(0), Some(TOKEN));
        f.joined(0, "ABCD", TOKEN);
        assert_eq!(f.muted().len(), 1);

        // If it never is, there is nothing to remember either.
        let mut f = Flow::default();
        f.start(code("7K3M-QX9D"));
        f.joined(0, "ABCD", TOKEN);
        assert_eq!(f.rejoin(0), None);
        assert!(f.tickets.is_empty());
        // Nor is it for whom the code never worked.
        f.start(code("7K3M-QX9D"));
        f.wrong_code("There is no game with that code.");
        assert_eq!(f.reason, "There is no game with that code.");
    }

    /// However we get back there, and whatever has become of the setting in the meantime.
    #[test]
    fn a_game_keeps_the_choice_it_was_joined_with() {
        let code = |c: &str| by(Via::Code(c.into()));
        let wants =
            |hide| Settings { hide_joining: hide, hide_hosting: !hide, ..Default::default() };
        for hide in [true, false] {
            let mut f = Flow::default();
            f.start(code("7K3M-QX9D"));
            f.choose(&wants(hide));
            // Not in yet. It is still the same attempt.
            assert_eq!(f.closed("no answer"), None);
            assert_eq!((f.retry().is_some(), f.hides(), f.kept()), (true, hide, None));
            f.joined(0, "ABCD", TOKEN);
            // By itself, and by hand.
            assert!(f.closed("lost").is_some());
            assert_eq!(f.hides(), hide);
            assert_eq!(f.closed("lost"), None);
            f.retry();
            f.choose(&wants(!hide));
            assert_eq!(f.hides(), hide);
            // With the new code, of which the first one has a mistake in it.
            for typed in ["AAAA-BBBB", "AAAA-CCCC"] {
                f.wrong_code("There is no game with that code.");
                assert_eq!((f.closed(""), f.kept()), (None, Some(Kept::Mine(hide))));
                f.start(code(typed));
                f.choose(&wants(!hide));
                assert_eq!((f.hides(), f.kept()), (hide, None));
            }
            f.joined(0, "ABCD", TOKEN);
            assert!(f.closed("lost").is_some() && f.hides() == hide);

            // By way of the menu, it is a decision like any other.
            f.wrong_code("There is no game with that code.");
            f.closed("");
            f.leave();
            assert_eq!(f.kept(), None);
            f.start(code("AAAA-DDDD"));
            f.choose(&wants(!hide));
            assert_eq!(f.hides(), !hide);
            // So it is if the code has never been right, or if they did not want us any more.
            f.wrong_code("There is no game with that code.");
            f.closed("");
            assert_eq!(f.kept(), None);
            f.start(code("7K3M-QX9D"));
            f.choose(&wants(hide));
            f.joined(0, "ABCD", TOKEN);
            f.removed("The host removed you from the game.");
            f.closed("");
            assert_eq!(f.kept(), None);
            f.start(code("AAAA-DDDD"));
            f.choose(&wants(!hide));
            assert_eq!(f.hides(), !hide);
        }
    }

    /// The host hides everybody. That is never taken for our own choice, and not forgotten while the
    /// page says so, whatever code is typed there.
    #[test]
    fn a_host_who_hides_everybody_decides_for_this_game_only() {
        let code = |c: &str| by(Via::Code(c.into()));
        let everyone = Some(Kept::Everyone);
        for own in [false, true] {
            let settings = Settings { hide_joining: own, ..Default::default() };
            let mut f = Flow::default();
            f.start(code("7K3M-QX9D"));
            f.choose(&settings);
            f.arrived(Some("ada".into()), true);
            f.joined(0, "ABCD", TOKEN);
            // On the way back they could say something else, which is too late for us to hide.
            assert!(f.closed("lost").is_some() && f.hides());
            f.arrived(Some("ada".into()), false);
            f.closed("lost");
            assert!(f.retry().is_some() && f.hides());
            f.arrived(Some("ada".into()), true);
            f.closed("lost");
            // The code turns out to be wrong before we hear from them again.
            assert!(f.retry().is_some());
            for typed in ["AAAA-BBBB", "AAAA-CCCC"] {
                f.wrong_code("There is no game with that code.");
                assert_eq!((f.closed(""), f.kept()), (None, everyone));
                f.start(code(typed));
                f.choose(&settings);
                assert!(f.hides());
            }
            // That one was for another game. We were told that we are hidden, and so we are.
            f.arrived(Some("bo".into()), false);
            f.joined(0, "ABCD", TOKEN);
            assert!(f.hides());
            f.wrong_code("There is no game with that code.");
            f.closed("");
            assert_eq!(f.kept(), Some(Kept::Mine(true)));
            // By way of the menu, it is up to us again.
            f.leave();
            assert_eq!(f.kept(), None);
            f.start(code("AAAA-BBBB"));
            f.choose(&settings);
            assert_eq!(f.hides(), own);
        }
    }

    #[test]
    fn a_friends_game_that_is_over_is_not_tried_again() {
        let mut f = Flow::default();
        f.start(by(Via::Code("7K3M-QX9D".into())));
        f.arrived(Some("ada".into()), false);
        f.joined(0, "ABCD", TOKEN);
        // A hiccup: once, by itself, the same way.
        let again = f.closed("the connection to the server was lost");
        assert!(
            matches!(again, Some(Target::Server { via: Via::Code(c), .. }) if c == "7K3M-QX9D")
        );
        assert!(f.reconnecting);
        f.joined(0, "ABCD", TOKEN);
        f.settled();
        f.cut_off("The host has closed the game or lost their connection.");
        assert_eq!(f.closed("cannot reach 127.0.0.1:41234 (nothing is listening there)"), None);
        assert_eq!((f.stage(), &f.remedy, f.dropped), (Stage::Lost, &Remedy::Retry, true));
        assert_eq!(f.reason, "The host has closed the game or lost their connection.");
        // By hand, that is: with a token, in case it is back.
        assert!(f.retry().is_some());
        f.arrived(Some("ada".into()), false);
        assert_eq!(f.rejoin(0), Some(TOKEN));
    }

    #[test]
    fn nobody_sees_addresses_that_mean_nothing() {
        for (via, remedy) in
            [(Via::Code("7K3M-QX9D".into()), Remedy::Retry), (Via::Home, Remedy::HostAgain)]
        {
            for reason in [
                "cannot reach 127.0.0.1:41234 (nothing is listening there)",
                "127.0.0.1:41234 did not answer in time",
                "whatever runs at 127.0.0.1:41234 is not a Tumblefire server",
            ] {
                let mut f = Flow::default();
                f.start(by(via.clone()));
                assert_eq!(f.url(), None);
                assert_eq!(f.closed(reason), None);
                assert!(!f.reason.contains("127") && f.reason.contains("game"), "{}", f.reason);
                assert_eq!(f.remedy, remedy);
            }
            // There are no other rooms there, and no code that anybody has heard of.
            for (code, words) in [
                (ErrorCode::RoomFull, "that room is full"),
                (ErrorCode::RoomNotFound, "no room with that code"),
                (ErrorCode::Closed, "the server is shutting down"),
                (ErrorCode::Closed, "The host is not ready yet. Try again in a moment."),
            ] {
                let mut f = Flow::default();
                f.start(by(via.clone()));
                f.joined(0, "ABCD", TOKEN);
                f.error(code, words);
                assert_eq!((f.closed(""), &f.remedy), (None, &remedy));
                assert!(!f.reason.contains("ABCD"), "{}", f.reason);
            }
        }
        let mut f = Flow::default();
        f.start(by(Via::Code("7K3M-QX9D".into())));
        f.error(ErrorCode::Kicked, "the host has removed you from the room");
        assert_eq!((f.closed(""), &f.remedy), (None, &Remedy::Banned));
    }

    #[test]
    fn leaving_ignores_late_news() {
        let mut f = Flow::default();
        f.start(quick());
        f.leave();
        assert_eq!(f.closed("x"), None);
        assert_eq!(f.stage(), Stage::Menu);
    }
}
