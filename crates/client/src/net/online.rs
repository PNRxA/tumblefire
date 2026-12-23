//! Games between friends without a server of their own: the host's game runs in the host's
//! process ([`super::home`]), and [Lilypad](https://github.com/PNRxA/lilypad) finds it by a code
//! and carries the connections there. All of that happens on other threads; here it is polled,
//! and turned into plain values for the interface. Free of Godot types.
//!
//! Whatever is wrong with it, a game that runs goes on, and nothing here ever waits, except for a
//! moment when the program ends.

use super::home::Home;
use crate::app::Via;
use lilypad::{
    Code, Config, Error, HostOptions, HostStatus, Hosting, JoinOptions, JoinStatus, Joining,
    Lilypad, ServerAddr,
};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tumblefire_core::protocol::PROTOCOL_VERSION;
use tumblefire_server::Who;

pub use lilypad::Route;

/// Computers besides the host's: seven who play, and some who watch.
const MAX_GUESTS: usize = 15;
/// Longer than the library ever takes, in seconds. If it still says that it is on its way, it has
/// broken down.
const PATIENCE: f64 = 40.0;
/// After a game was cut off, it takes the library a moment to notice that its connection is gone.
const SETTLE: f64 = 1.3;
/// Seconds between looks at how things are.
const LOOK: f64 = 0.25;
/// For goodbyes: how long the server of a game that is over, or a connection to one, is kept.
const GOODBYE: f64 = 4.0;
const LEAVING: f64 = 1.5;
/// The same when the program ends.
const LAST_WORDS: Duration = Duration::from_millis(500);
/// What others say is cut to this many letters.
const MAX_WORDS: usize = 160;

/// What was in the environment when this was compiled. Cargo compiles again if that changes.
const BUILT_IN: Option<&str> = option_env!("LILYPAD_SERVER");

const STOPPED: &str = "The game you were hosting has stopped.";

// ---------------------------------------------------------------- texts

/// Where codes are kept, if online play is set up: from the environment, else from when the game
/// was built. Also says what is wrong with it.
fn server_address(
    environment: Option<String>,
    built_in: Option<&str>,
) -> (Option<ServerAddr>, Option<String>) {
    let set = |s: &str| Some(s.trim().to_string()).filter(|s| !s.is_empty());
    let chosen = environment.as_deref().and_then(set).or(built_in.and_then(set));
    match chosen.map(|s| s.parse()) {
        None => (None, None),
        Some(Ok(address)) => (Some(address), None),
        // Not what it says: it might be in a log that somebody shares.
        Some(Err(_)) => (None, Some("LILYPAD_SERVER is not a valid address".into())),
    }
}

/// How the code of a friend is written, `7K3M-QX9D`, if this is one: whatever the case, with or
/// without spaces and dashes.
pub fn code(typed: &str) -> Option<String> {
    typed.parse::<Code>().ok().map(|c| c.to_string())
}

/// How many letters and digits a code has.
pub const CODE_LEN: usize = 8;

/// What somebody is typing, on its way to being a code.
pub fn tidy(typed: &str) -> String {
    let sound = typed.chars().filter(char::is_ascii_alphanumeric).take(CODE_LEN);
    let mut code: String = sound.map(|c| c.to_ascii_uppercase()).collect();
    if code.len() > CODE_LEN / 2 {
        code.insert(CODE_LEN / 2, '-');
    }
    code
}

/// Fit for showing, wherever it comes from.
fn short(text: &str) -> String {
    let mut out: String =
        text.chars().map(|c| if c.is_control() { ' ' } else { c }).take(MAX_WORDS).collect();
    if text.chars().count() > MAX_WORDS {
        out.pop();
        out.push('…');
    }
    out
}

/// Its own sentence. Some of them quote what others say.
fn words(e: &Error) -> String {
    short(&e.to_string())
}

// ---------------------------------------------------------------- how things are

/// How a game that runs here is doing with being found.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Status {
    #[default]
    Starting,
    /// Friends can join.
    Online,
    /// Not at the moment, for this reason; it will be tried again.
    Retrying(String),
    /// Given up.
    Failed(String),
}

/// Whose game it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    /// Something else.
    #[default]
    None,
    Host,
    Guest,
}

/// How the packets travel, and how long there and back, in ms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub route: Route,
    pub ping: u32,
}

impl Line {
    fn new(route: Route, ping: Duration) -> Self {
        Self { route, ping: ping.as_millis().min(9999) as u32 }
    }
}

/// For the interface.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    /// Whether any of this can be used.
    pub available: bool,
    pub role: Role,
    /// Of the game that runs here, once there is one. A secret of sorts.
    pub code: Option<String>,
    pub status: Status,
    /// Whether newcomers are let in.
    pub open: bool,
    /// The computers of the guests.
    pub guests: Vec<Line>,
    /// To a friend's game.
    pub line: Option<Line>,
}

impl View {
    /// `offline` (nothing is set up), `ready`, `starting`, `online0` to `online15` with so many
    /// guests, `closed`, `retrying`, `failed`, `direct` or `relayed`.
    pub fn pretend(state: &str) -> Option<Self> {
        let mut v = Self { available: true, open: true, ..Default::default() };
        let guest = |i: usize| match i % 3 {
            1 => Line { route: Route::Relayed, ping: 84 + 7 * i as u32 },
            _ => Line { route: Route::Direct, ping: 17 + 6 * i as u32 },
        };
        if let Some(n) = state.strip_prefix("online") {
            v.guests = (0..n.parse().ok()?).map(guest).collect();
            v.status = Status::Online;
        }
        match state {
            "offline" => return Some(Self::default()),
            "ready" => return Some(v),
            "direct" | "relayed" => {
                v.role = Role::Guest;
                v.line = Some(guest((state == "relayed") as usize));
                return Some(v);
            }
            "starting" => {}
            "closed" => (v.status, v.open, v.guests) = (Status::Online, false, vec![guest(0)]),
            "retrying" => {
                v.status = Status::Retrying(words(&Error::ServerUnreachable));
                v.guests = vec![guest(0)];
            }
            "failed" => v.status = Status::Failed(words(&Error::ServerNotTrusted)),
            _ if v.status == Status::Online => {}
            _ => return None,
        }
        v.role = Role::Host;
        v.code = (v.status != Status::Starting && state != "failed").then(|| "7K3M-QX9D".into());
        Some(v)
    }
}

/// Where to connect to.
#[derive(Clone, Debug, PartialEq)]
pub enum Way {
    /// That is being found out.
    Wait,
    /// At this address, for now. Not for showing.
    Open(String),
    /// There is none, for this reason.
    Shut(String),
    /// Nor is there going to be, as the code is wrong.
    Wrong(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
    /// The game that ran here has broken down.
    Stopped,
    /// Newcomers are not let in any more, because somebody was removed.
    Closed,
}

// ---------------------------------------------------------------- doing it

/// A friend's game.
struct Friend {
    code: String,
    joining: Result<Joining, String>,
    /// Seconds for which it has been connecting.
    age: f64,
    /// Not to be used for that long, as it may be about to end.
    hold: f64,
}

impl Friend {
    fn way(&self) -> Way {
        match &self.joining {
            Err(why) => Way::Shut(why.clone()),
            Ok(joining) => match joining.status() {
                JoinStatus::Ended(e @ (Error::CodeNotFound | Error::WrongGame)) => {
                    Way::Wrong(words(&e))
                }
                JoinStatus::Ended(e) => Way::Shut(words(&e)),
                JoinStatus::Connecting if self.age > PATIENCE => Way::Shut(words(&Error::TimedOut)),
                JoinStatus::Connecting => Way::Wait,
                JoinStatus::Connected { .. } if self.hold > 0.0 => Way::Wait,
                JoinStatus::Connected { addr, .. } => Way::Open(format!("ws://{addr}")),
            },
        }
    }
}

/// A game that runs here.
struct Party {
    home: Home,
    /// Once it has a room.
    hosting: Option<Result<Hosting, String>>,
    /// Since then, in seconds.
    age: f64,
    open: bool,
}

/// Something that is over, but may still have something to say.
struct Leaving {
    home: Option<Home>,
    _hosting: Option<Hosting>,
    _joining: Option<Joining>,
    left: f64,
}

pub struct Online {
    server: Option<ServerAddr>,
    lily: Option<Lilypad>,
    friend: Option<Friend>,
    party: Option<Party>,
    leaving: Vec<Leaving>,
    view: View,
    next_look: f64,
}

impl Default for Online {
    /// Without a server.
    fn default() -> Self {
        Self::with(None)
    }
}

impl Online {
    /// Also says what is wrong with the address.
    pub fn new() -> (Self, Option<String>) {
        let environment = std::env::var("LILYPAD_SERVER").ok();
        let (server, trouble) = server_address(environment, BUILT_IN);
        (Self::with(server), trouble)
    }
    /// For the log: whether this can be used, and whether it could be wherever nothing is set.
    /// Release builds are checked for that. The address itself is nobody's business.
    pub fn summary(&self) -> String {
        let built_in = match server_address(None, BUILT_IN) {
            (Some(_), _) => "yes",
            (None, None) => "no",
            (None, Some(_)) => "invalid",
        };
        let ready = if self.server.is_some() { "yes" } else { "no" };
        format!("[online] available: {ready}, address built in: {built_in}")
    }
    fn with(server: Option<ServerAddr>) -> Self {
        let view = View { available: server.is_some(), ..Default::default() };
        let (lily, friend, party) = (None, None, None);
        Self { server, lily, friend, party, leaving: vec![], view, next_look: 0.0 }
    }

    pub fn view(&self) -> &View {
        &self.view
    }

    fn lily(&mut self) -> Result<&Lilypad, String> {
        let server = self.server.clone().ok_or("Online play is not set up in this build.")?;
        if self.lily.is_none() {
            let (game, version) = ("tumblefire".into(), PROTOCOL_VERSION.to_string());
            let new = Lilypad::new(Config { server, game, version });
            self.lily = Some(new.map_err(|e| words(&e))?);
        }
        Ok(self.lily.as_ref().expect("just made"))
    }

    /// Starts a server here, which [`Via::Home`] leads to from now on.
    pub fn open(&mut self) -> Result<(), String> {
        self.end_party();
        let peers = self.lily()?.peers();
        // Not where they seem to come from, which is this machine.
        let who: Who = Arc::new(move |at| peers.guest_ip(at));
        let home = Home::open(who)
            .map_err(|e| short(&format!("The game could not be started on this computer: {e}")))?;
        self.party = Some(Party { home, hosting: None, age: 0.0, open: true });
        self.look();
        Ok(())
    }

    /// The room is there: lets friends find it. Again, if that has failed.
    pub fn announce(&mut self, relay_only: bool) {
        let Some(party) = &self.party else { return };
        let given_up = matches!(self.view.status, Status::Failed(_));
        if party.hosting.is_some() && !given_up {
            return;
        }
        let guests = party.home.guests();
        let options = HostOptions { max_guests: MAX_GUESTS, relay_only, identity: None };
        let hosting = self.lily().map(|lily| lily.host(guests, options));
        if let Some(party) = &mut self.party {
            (party.hosting, party.age) = (Some(hosting), 0.0);
        }
        self.look();
    }

    /// Whether to let newcomers in. Whoever is here already stays, and may return.
    pub fn set_open(&mut self, open: bool) {
        if let Some(party) = &mut self.party {
            party.home.doorman.set_open(open);
            party.open = open;
        }
        self.look();
    }

    /// We are about to go there: ends what that does not need. `again`: the connection to that
    /// same place was lost a moment ago.
    pub fn head_for(&mut self, via: Option<&Via>, relay_only: bool, again: bool) {
        if via != Some(&Via::Home) {
            self.end_party();
        }
        let Some(Via::Code(code)) = via else { return self.leave_friend() };
        if let Some(friend) = self.friend.as_mut().filter(|f| f.code == *code)
            && matches!(friend.way(), Way::Wait | Way::Open(_))
        {
            friend.hold = if again { SETTLE } else { 0.0 };
            return;
        }
        self.leave_friend();
        let options = JoinOptions { relay_only };
        let joining = self.lily().and_then(|l| l.join(code, options).map_err(|e| words(&e)));
        self.friend = Some(Friend { code: code.clone(), joining, age: 0.0, hold: 0.0 });
        self.look();
    }

    /// Where that is at the moment.
    pub fn way(&self, via: &Via) -> Way {
        let friend = |code: &String| self.friend.as_ref().filter(|f| f.code == *code);
        match via {
            Via::Address(url) => Way::Open(url.clone()),
            Via::Home => match &self.party {
                Some(party) if !party.home.is_over() => Way::Open(party.home.url()),
                _ => Way::Shut(STOPPED.into()),
            },
            Via::Code(code) => friend(code).map_or(Way::Shut(words(&Error::HostGone)), Friend::way),
        }
    }

    fn end_party(&mut self) {
        let Some(mut party) = self.party.take() else { return };
        // The goodbye has to go through the tunnel, so that has to stay for now.
        party.home.stop();
        self.leaving.push(Leaving {
            home: Some(party.home),
            _hosting: party.hosting.and_then(Result::ok),
            _joining: None,
            left: GOODBYE,
        });
        self.look();
    }
    fn leave_friend(&mut self) {
        let Some(friend) = self.friend.take() else { return };
        let joining = friend.joining.ok();
        self.leaving.push(Leaving { home: None, _hosting: None, _joining: joining, left: LEAVING });
        self.look();
    }

    /// Leaves whatever game this is about. Those who are in ours are told.
    pub fn leave(&mut self) {
        self.head_for(None, false, false);
    }

    /// Call once per frame.
    pub fn update(&mut self, dt: f64) -> Option<News> {
        self.leaving.retain_mut(|l| {
            if l.home.as_ref().is_some_and(Home::is_over) {
                // What it said last is still on its way.
                l.left = l.left.min(LEAVING);
            }
            l.left -= dt;
            l.left > 0.0
        });
        if let Some(friend) = &mut self.friend {
            friend.hold -= dt;
            let connecting = |j: &Joining| j.status() == JoinStatus::Connecting;
            if friend.joining.as_ref().is_ok_and(connecting) {
                friend.age += dt;
            }
        }
        self.next_look -= dt;
        let mut news = None;
        if let Some(party) = &mut self.party {
            if party.hosting.is_some() {
                party.age += dt;
            }
            if party.home.is_over() {
                self.party = None;
                news = Some(News::Stopped);
            } else if party.open && !party.home.doorman.is_open() {
                party.open = false;
                news = Some(News::Closed);
            }
        }
        if news.is_some() || self.next_look <= 0.0 {
            self.look();
        }
        news
    }

    /// Brings the view up to date.
    fn look(&mut self) {
        self.next_look = LOOK;
        let mut view = View { available: self.server.is_some(), ..Default::default() };
        if let Some(party) = &self.party {
            view.role = Role::Host;
            view.open = party.home.doorman.is_open();
            match &party.hosting {
                None => {}
                Some(Err(why)) => view.status = Status::Failed(why.clone()),
                Some(Ok(hosting)) => {
                    view.code = hosting.code().map(|c| c.to_string());
                    view.status = match hosting.status() {
                        HostStatus::Starting if party.age > PATIENCE => {
                            Status::Failed(words(&Error::ServerUnreachable))
                        }
                        HostStatus::Starting => Status::Starting,
                        HostStatus::Online => Status::Online,
                        HostStatus::Retrying(e) => Status::Retrying(words(&e)),
                        HostStatus::Failed(e) => Status::Failed(words(&e)),
                    };
                    let peers = hosting.peers();
                    view.guests = peers.iter().map(|p| Line::new(p.route, p.ping)).collect();
                }
            }
        } else if let Some(friend) = &self.friend {
            view.role = Role::Guest;
            if let Ok(JoinStatus::Connected { route, ping, .. }) =
                friend.joining.as_ref().map(Joining::status)
            {
                view.line = Some(Line::new(route, ping));
            }
        }
        self.view = view;
    }

    /// For when the program ends: closes everything, and waits a moment for the goodbyes.
    pub fn shut_down(&mut self) {
        self.leave();
        let start = Instant::now();
        for home in self.leaving.iter().filter_map(|l| l.home.as_ref()) {
            home.wait(LAST_WORDS.saturating_sub(start.elapsed()));
        }
        if let Some(lily) = self.lily.take() {
            lily.shut_down(LAST_WORDS);
        }
        self.leaving.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::remote::Remote;
    use crate::net::{Backend, NetEvent};
    use std::net::{Ipv4Addr, UdpSocket};
    use tumblefire_core::protocol::*;

    const FRAME: f64 = 0.01;

    /// Keeps the codes, on this machine.
    struct Codes {
        _runtime: tokio::runtime::Runtime,
        _server: lilypad_server::Server,
        address: ServerAddr,
    }

    impl Codes {
        fn start() -> Self {
            let runtime = tokio::runtime::Runtime::new().unwrap();
            // It needs the same number for TCP and UDP, so somebody may be faster.
            let start = || {
                let free = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap();
                let key = "05".repeat(32).parse().unwrap();
                runtime
                    .block_on(lilypad_server::Server::start(lilypad_server::Config::new(free, key)))
            };
            let server = (0..20).find_map(|_| start().ok()).expect("no free port");
            Self { address: server.address("127.0.0.1"), _server: server, _runtime: runtime }
        }
        fn online(&self) -> Online {
            Online::with(Some(self.address.clone()))
        }
    }

    /// One player, and what they have heard.
    struct Seat {
        net: Remote,
        heard: Vec<ServerMsg>,
        closed: Option<String>,
    }

    impl Seat {
        fn sit(online: &Online, via: &Via, name: &str, room: RoomSelector) -> Self {
            Self::again(online, via, name, room, None)
        }
        fn again(
            online: &Online,
            via: &Via,
            name: &str,
            room: RoomSelector,
            rejoin: Option<RejoinToken>,
        ) -> Self {
            let Way::Open(url) = online.way(via) else { panic!("{:?}", online.way(via)) };
            assert!(url.starts_with("ws://127.0.0.1:"), "{url}");
            let (version, look) = (PROTOCOL_VERSION, PlayerLook::default());
            let hello = Hello { version, name: name.into(), look, room, rejoin, spectate: false };
            Self { net: Remote::connect(url, hello), heard: vec![], closed: None }
        }
        fn poll(&mut self) {
            for e in self.net.poll(FRAME) {
                match e {
                    NetEvent::Message(m) => self.heard.push(m),
                    NetEvent::Closed(why) => self.closed = Some(why),
                    NetEvent::Latency(_) => {}
                }
            }
        }
        fn welcome(&self) -> Option<&Welcome> {
            self.heard.iter().find_map(|m| match m {
                ServerMsg::Welcome(w) => Some(&**w),
                _ => None,
            })
        }
        fn error(&self) -> Option<(ErrorCode, &str)> {
            self.heard.iter().find_map(|m| match m {
                ServerMsg::Error { code, message } => Some((*code, message.as_str())),
                _ => None,
            })
        }
    }

    /// Frames of everybody, until that is so.
    fn until(what: &str, mut frame: impl FnMut() -> bool) {
        let start = Instant::now();
        while !frame() {
            assert!(start.elapsed() < Duration::from_secs(60), "{what}: nothing happened");
            std::thread::sleep(Duration::from_secs_f64(FRAME));
        }
    }

    fn reached(online: &Online, via: &Via) -> bool {
        match online.way(via) {
            Way::Wait => false,
            Way::Open(_) => true,
            shut => panic!("{shut:?}"),
        }
    }

    const NEW: RoomSelector = RoomSelector::Create { private: true };

    /// A game with its host in it, and its code.
    fn hosted(codes: &Codes, relay_only: bool) -> (Online, Seat, Via) {
        let mut online = codes.online();
        online.open().unwrap();
        assert_eq!((online.view().role, &online.view().status), (Role::Host, &Status::Starting));
        let mut host = Seat::sit(&online, &Via::Home, "Host", NEW);
        until("the host's welcome", || {
            host.poll();
            online.update(FRAME);
            host.welcome().is_some()
        });
        online.announce(relay_only);
        until("a code", || {
            online.update(FRAME);
            host.poll();
            online.view().status == Status::Online && online.view().code.is_some()
        });
        let via = Via::Code(online.view().code.clone().unwrap());
        (online, host, via)
    }

    #[test]
    fn the_address_comes_from_the_environment_or_the_build() {
        let codes = Codes::start().address.to_string();
        let some = |s: &str| Some(s.to_string());
        for (env, built_in) in
            [(None, None), (some(""), None), (some("  "), Some(" ")), (None, Some(""))]
        {
            let (address, trouble) = server_address(env, built_in);
            assert!(address.is_none() && trouble.is_none());
        }
        for (env, built_in) in [
            (some(&codes), None),
            (some(&format!(" {codes}\n")), Some("rubbish")),
            // As in a shell where it is set to nothing.
            (some(""), Some(codes.as_str())),
            (None, Some(codes.as_str())),
        ] {
            let (address, trouble) = server_address(env, built_in);
            assert_eq!(address.map(|a| a.to_string()), Some(codes.clone()));
            assert_eq!(trouble, None);
        }
        let (address, trouble) = server_address(some("my secret mistake"), None);
        assert!(address.is_none());
        let trouble = trouble.unwrap();
        assert!(trouble.contains("LILYPAD_SERVER") && !trouble.contains("secret"), "{trouble}");
    }

    #[test]
    fn codes_are_forgiving() {
        for typed in
            ["7K3M-QX9D", "7k3mqx9d", " 7k3m qx9d ", "7K 3M QX 9D", "7k3m--qx9d", "7k3m-qx9d\n"]
        {
            assert_eq!(code(typed).as_deref(), Some("7K3M-QX9D"), "{typed:?}");
            assert_eq!(tidy(typed), "7K3M-QX9D", "{typed:?}");
        }
        for typed in ["", "7K3M", "7K3M-QX9", "7K3M-QX9D-2", "ws://a.example"] {
            assert_eq!(code(typed), None, "{typed:?}");
        }
        // On the way there, nothing jumps about.
        for (typed, tidied) in [("", ""), ("7k3m", "7K3M"), ("7k3mq", "7K3M-Q"), ("ü-7", "7")] {
            assert_eq!(tidy(typed), tidied);
            assert_eq!(tidy(tidied), tidied);
        }
    }

    #[test]
    fn what_others_say_is_cut_and_harmless() {
        assert_eq!(short("a\nb"), "a b");
        let long = short(&"ä".repeat(1000));
        assert_eq!((long.chars().count(), long.ends_with('…')), (MAX_WORDS, true));
        let all = "sentence".repeat(20);
        assert_eq!(short(&all), all);
        let theirs = Error::VersionMismatch { host: "9".repeat(5000) };
        assert!(words(&theirs).chars().count() <= MAX_WORDS);
        assert_eq!(words(&Error::CodeNotFound), Error::CodeNotFound.to_string());
    }

    #[test]
    fn without_a_server_it_says_so() {
        let mut online = Online::default();
        assert!(!online.view().available);
        assert!(online.open().unwrap_err().contains("not set up"));
        let via = Via::Code("7K3M-QX9D".into());
        online.head_for(Some(&via), false, false);
        assert!(matches!(online.way(&via), Way::Shut(why) if why.contains("not set up")));
        // All else is as ever.
        let via = Via::Address("ws://a".into());
        online.head_for(Some(&via), false, false);
        assert_eq!(online.way(&via), Way::Open("ws://a".into()));
        assert_eq!(online.view().role, Role::None);
        online.shut_down();
    }

    #[test]
    fn friends_meet_and_hear_about_the_end() {
        for relay_only in [false, true] {
            let codes = Codes::start();
            let (mut online, mut host, via) = hosted(&codes, relay_only);
            let mut theirs = codes.online();
            theirs.head_for(Some(&via), relay_only, false);
            assert_eq!(theirs.way(&via), Way::Wait);
            until("the way there", || {
                theirs.update(FRAME);
                reached(&theirs, &via)
            });
            // Two who share a screen.
            let sit = |name| Seat::sit(&theirs, &via, name, RoomSelector::Quick);
            let mut guests = [sit("Ada"), sit("Bo")];
            until("everybody in one room", || {
                host.poll();
                online.update(FRAME);
                theirs.update(FRAME);
                for g in &mut guests {
                    g.poll();
                    assert_eq!((g.error(), &g.closed), (None, &None));
                }
                guests.iter().all(|g| g.welcome().is_some())
                    && theirs.view().line.is_some()
                    && online.view().guests.len() == 1
            });
            // As many maps of the host's own as there can be, for which the tunnel has to do.
            let mut settings = host.welcome().unwrap().settings.clone();
            let map = tumblefire_core::maps::all().remove(0);
            let own = |i| MapDef { name: format!("Mine {i}"), ..map.clone() };
            settings.custom_maps = (0..MAX_CUSTOM_MAPS).map(own).collect();
            settings.maps.clear();
            host.net.send(ClientMsg::SetSettings(settings.clone()));
            until("the maps", || {
                host.poll();
                guests.iter_mut().for_each(Seat::poll);
                let new = |e: &GameEvent| matches!(e, GameEvent::SettingsChanged(s) if s.custom_maps == settings.custom_maps);
                let has = |m: &ServerMsg| matches!(m, ServerMsg::Events(batch) if batch.events.iter().any(new));
                assert_eq!(host.error(), None);
                guests.iter().all(|g| g.heard.iter().any(has))
            });
            let code = &host.welcome().unwrap().room.code;
            assert!(guests.iter().all(|g| g.welcome().unwrap().room.code == *code));
            assert_eq!(theirs.view().role, Role::Guest);
            if relay_only {
                assert_eq!(theirs.view().line.unwrap().route, Route::Relayed);
                assert_eq!(online.view().guests[0].route, Route::Relayed);
            }

            // The host leaves; that must not take the word from the server.
            online.leave();
            assert_eq!(online.view().role, Role::None);
            until("a goodbye", || {
                online.update(FRAME);
                theirs.update(FRAME);
                guests.iter_mut().for_each(Seat::poll);
                guests.iter().all(|g| g.closed.is_some())
            });
            for g in &guests {
                assert!(
                    g.error().is_some_and(|(code, _)| code == ErrorCode::Closed),
                    "{relay_only}"
                );
            }
            until("the end", || {
                online.update(FRAME);
                online.leaving.is_empty()
            });
            // And the code leads nowhere, once the library has had time to take it back.
            online.shut_down();
            theirs.leave();
            theirs.head_for(Some(&via), relay_only, false);
            until("no such code", || {
                theirs.update(FRAME);
                theirs.way(&via) != Way::Wait
            });
            let way = theirs.way(&via);
            assert_eq!(way, Way::Wrong(words(&Error::CodeNotFound)));
            theirs.shut_down();
        }
    }

    #[test]
    fn a_guest_returns_to_their_seat() {
        let codes = Codes::start();
        let (mut online, mut host, via) = hosted(&codes, false);
        let mut theirs = codes.online();
        let (mut seat, mut url) = (None, None);
        // The second time through a new tunnel, with another port here.
        for _ in 0..2 {
            theirs.head_for(Some(&via), false, false);
            until("the way there", || {
                theirs.update(FRAME);
                reached(&theirs, &via)
            });
            let before = url.replace(theirs.way(&via));
            assert_ne!(before, url);
            let token = seat.map(|(_, token)| token);
            let mut guest = Seat::again(&theirs, &via, "Ada", RoomSelector::Quick, token);
            until("a welcome", || {
                host.poll();
                online.update(FRAME);
                theirs.update(FRAME);
                guest.poll();
                assert_eq!(guest.error(), None);
                guest.welcome().is_some()
            });
            let w = guest.welcome().unwrap();
            if let Some((id, _)) = seat {
                assert_eq!(w.you, id);
            }
            seat = Some((w.you, w.rejoin));
            // Newcomers are not welcome any more, but this one is no newcomer.
            online.set_open(false);
            assert!(!online.view().open);
            // Cut off, without a goodbye.
            theirs.friend = None;
        }
    }

    #[test]
    fn the_door_closes_behind_somebody_who_is_removed() {
        let codes = Codes::start();
        let (mut online, mut host, via) = hosted(&codes, false);
        let mut theirs = codes.online();
        theirs.head_for(Some(&via), false, false);
        until("the way there", || {
            theirs.update(FRAME);
            reached(&theirs, &via)
        });
        let mut guest = Seat::sit(&theirs, &via, "Ada", RoomSelector::Quick);
        until("a welcome", || {
            assert_eq!(online.update(FRAME), None);
            host.poll();
            guest.poll();
            guest.welcome().is_some()
        });
        let target = guest.welcome().unwrap().you;
        host.net.send(ClientMsg::Kick { target });
        until("the door", || {
            host.poll();
            online.update(FRAME) == Some(News::Closed)
        });
        assert!(!online.view().open);
        until("the word", || {
            guest.poll();
            guest.error().is_some()
        });
        assert_eq!(guest.error().unwrap().0, ErrorCode::Kicked);
        // The host decides when to open it again, and that is not news.
        online.set_open(true);
        assert_eq!(online.update(FRAME), None);
        assert!(online.view().open);
    }

    #[test]
    fn a_game_that_breaks_down_is_noticed() {
        let codes = Codes::start();
        let mut online = codes.online();
        online.open().unwrap();
        let mut home = Home::brittle();
        home.stop();
        online.party.as_mut().unwrap().home = home;
        until("news", || online.update(FRAME) == Some(News::Stopped));
        assert_eq!(online.way(&Via::Home), Way::Shut(STOPPED.into()));
        assert_eq!(online.view().role, Role::None);
        // And the next one works.
        online.open().unwrap();
        assert!(matches!(online.way(&Via::Home), Way::Open(_)));
        let start = Instant::now();
        online.shut_down();
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_silent_library_is_given_up() {
        let codes = Codes::start();
        let via = Via::Code("7K3M-QX9D".into());
        let mut online = codes.online();
        // As if it still said that it is connecting, whatever it says.
        online.head_for(Some(&via), false, false);
        let friend = online.friend.as_mut().unwrap();
        friend.age = PATIENCE + 1.0;
        if friend.joining.as_ref().is_ok_and(|j| j.status() == JoinStatus::Connecting) {
            assert_eq!(friend.way(), Way::Shut(words(&Error::TimedOut)));
        }
    }

    #[test]
    fn every_pretended_state_exists() {
        for state in ["offline", "ready", "starting", "retrying", "failed", "closed", "direct"] {
            assert!(View::pretend(state).is_some(), "{state}");
        }
        assert_eq!(View::pretend("online7").unwrap().guests.len(), 7);
        assert_eq!(View::pretend("nonsense"), None);
        assert_eq!(View::pretend("onlinex"), None);
    }
}
