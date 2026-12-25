//! Games between friends without a server of their own: the host's game runs in the host's
//! process ([`super::home`]), and [Lilypad](https://github.com/PNRxA/lilypad) finds it by a code
//! and carries the connections there. All of that happens on other threads; here it is polled,
//! and turned into plain values for the interface. Free of Godot types.
//!
//! Whatever is wrong with it, a game that runs goes on, and nothing here ever waits, except for a
//! moment when the program ends.

use super::home::Home;
use crate::app::{OTHER_VERSION, Via};
use crate::settings::Settings;
use lilypad::{
    Code, Config, Error, HostOptions, HostStatus, Hosting, JoinOptions, JoinStatus, Joining,
    Lilypad, PeerId, ServerAddr,
};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::net::IpAddr;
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
/// Seconds that a guest's computer may take up a place without anybody from there in the room. Ours
/// goes there at once, and hangs up when it is not let in.
const IDLE: f64 = 30.0;
/// The same when only those who are here should stay. Somebody may be on their way back to their
/// seat.
const RETURN: f64 = 5.0;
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
    match e {
        Error::VersionMismatch { host } => version_words(host).into(),
        e => short(&e.to_string()),
    }
}
/// Who has to update, if the host's game has that version, and ours another one.
fn version_words(host: &str) -> &'static str {
    let theirs = match host.parse::<u16>() {
        Ok(version) => Some(version.cmp(&PROTOCOL_VERSION)),
        // What a lilypad server says to games that are too old for the host's, though both speak the
        // same protocol: those before 0.4.0 cannot join any since then.
        Err(_) => host.starts_with("newer").then_some(Ordering::Greater),
    };
    match theirs {
        Some(Ordering::Greater) => "Your friend's game is newer than yours. Update yours to join.",
        Some(Ordering::Less) => "Your friend's game is older than yours. They have to update it.",
        _ => OTHER_VERSION,
    }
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
    /// The host hides everybody's address, which the lilypad server is too old for. So nobody can
    /// join until it is updated, or the host stops hiding: see [`Online::stop_hiding`].
    CannotHide,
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
    /// Whether the other players are kept from seeing our address in this game, whatever is switched
    /// on for the next one.
    pub hidden: bool,
    /// The host hides everybody's, ours included.
    pub everyone: bool,
    /// Whether newcomers are let in.
    pub open: bool,
    /// Somebody was removed, and still has the code.
    pub removed: bool,
    /// Why there is no new code.
    pub refused: Option<String>,
    /// The computers of the guests.
    pub guests: Vec<Line>,
    /// To a friend's game.
    pub line: Option<Line>,
}

impl View {
    /// `offline` (nothing is set up), `ready`, `starting`, `online0` to `online15` with so many
    /// guests, `closed`, `removed`, `refused`, `renewing`, `retrying`, `cannothide`, `failed`,
    /// `direct` or `relayed`.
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
            "removed" | "refused" => {
                (v.status, v.open, v.removed) = (Status::Online, false, true);
                v.guests = vec![guest(0), guest(1)];
                v.refused = (state == "refused").then(|| words(&Error::ServerTooOld));
            }
            "renewing" => {
                v.status = Status::Retrying(words(&Error::TooManyAttempts));
                v.guests = vec![guest(0)];
            }
            "retrying" => {
                v.status = Status::Retrying(words(&Error::ServerUnreachable));
                v.guests = vec![guest(0)];
            }
            "cannothide" => (v.status, v.hidden, v.everyone) = (Status::CannotHide, true, true),
            "failed" => v.status = Status::Failed(words(&Error::ServerNotTrusted)),
            _ if v.status == Status::Online => {}
            _ => return None,
        }
        v.role = Role::Host;
        let none = ["starting", "renewing", "cannothide", "failed"].contains(&state);
        v.code = (!none).then(|| "7K3M-QX9D".into());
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
    /// The host does not want us there.
    Removed(String),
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
    /// Not directly, so that they do not see our address.
    hide: bool,
    joining: Result<Joining, String>,
    /// Seconds for which it has been connecting.
    age: f64,
    /// Not to be used for that long, as it may be about to end.
    hold: f64,
}

impl Friend {
    /// See [`View::everyone`]. A host with an older game hides only themselves, and does not count.
    fn everyone(&self) -> bool {
        self.joining.as_ref().is_ok_and(|j| j.relay_only() == Some(true))
    }
    /// Whether this connection will do for somebody who wants to hide, or not.
    fn suits(&self, hide: bool) -> bool {
        self.hide == hide || hide && self.everyone()
    }
    fn way(&self) -> Way {
        match &self.joining {
            Err(why) => Way::Shut(why.clone()),
            Ok(joining) => match joining.status() {
                JoinStatus::Ended(e @ (Error::CodeNotFound | Error::WrongGame)) => {
                    Way::Wrong(words(&e))
                }
                JoinStatus::Ended(e @ Error::Kicked) => Way::Removed(words(&e)),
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
    /// Nobody is to see anybody's address. That stays as it is for the whole game, unless the host
    /// decides otherwise because it cannot be done.
    hide: bool,
    /// Once it has a room.
    hosting: Option<Result<Hosting, String>>,
    /// Since then, or since there was to be another code, in seconds.
    age: f64,
    open: bool,
    /// Seconds since the beginning.
    clock: f64,
    /// The computers of guests without anybody who has a place in the room, and when they are cut
    /// off if that stays so.
    idle: HashMap<PeerId, f64>,
    /// See [`View`].
    removed: bool,
    refused: Option<String>,
}

impl Party {
    /// Cuts off the computers without anybody who has had a place in the last so many seconds.
    /// Returns those that are left of them.
    fn cut_off_idle(&mut self, patience: f64) -> Vec<IpAddr> {
        let Some(Ok(hosting)) = &self.hosting else { return vec![] };
        // In this order, as somebody may be taking a place just now.
        let (peers, seated) = (hosting.peers(), self.home.doorman.guests());
        let before = std::mem::take(&mut self.idle);
        let mut left = vec![];
        for guest in peers {
            if seated.iter().any(|s| same_network(*s, guest.stand_in_ip())) {
                continue;
            }
            let end = before.get(&guest.id).copied().unwrap_or(f64::MAX);
            let end = end.min(self.clock + patience);
            if self.clock >= end {
                hosting.kick(guest.id);
            } else {
                self.idle.insert(guest.id, end);
                left.push(guest.stand_in_ip());
            }
        }
        left
    }
    /// Only those who have a place now can stay. Others could be another connection of whoever was
    /// removed, or have the old code. The door may open again, but not for them.
    fn clear_out(&mut self) {
        let strangers = self.cut_off_idle(RETURN);
        self.home.doorman.set_strangers(strangers);
    }
    /// What the library says to our wish for a new code. If there is none, nothing changes.
    fn renewed(&mut self, answer: Result<(), Error>) {
        self.refused = answer.map_err(|e| words(&e)).err();
        if self.refused.is_some() {
            return;
        }
        // Nobody can come in by the old one any more, so whoever is cut off now stays out.
        self.clear_out();
        self.open_up(true);
        (self.removed, self.age) = (false, 0.0);
    }
    fn open_up(&mut self, open: bool) {
        self.home.doorman.set_open(open);
        self.open = open;
    }
}

/// The server rounds the addresses of guests, of whom each has a network.
fn same_network(a: IpAddr, b: IpAddr) -> bool {
    match (a, b) {
        (IpAddr::V6(a), IpAddr::V6(b)) => a.octets()[..8] == b.octets()[..8],
        _ => a == b,
    }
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
            // It has threads, which may take longer to end than the game. It looks after that itself,
            // but says nothing if it cannot, and there are ours in `Home`, too.
            if !super::stay::stay_loaded() && !cfg!(test) {
                godot::global::godot_warn!("the library may be unloaded too early");
            }
            let new = Lilypad::new(Config { server, game, version });
            self.lily = Some(new.map_err(|e| words(&e))?);
        }
        Ok(self.lily.as_ref().expect("just made"))
    }

    /// Starts a server here, which [`Via::Home`] leads to from now on. Whether to hide everybody's
    /// address, ours and those of the guests, is decided now, for the whole game.
    pub fn open(&mut self, settings: &Settings) -> Result<(), String> {
        self.end_party();
        let peers = self.lily()?.peers();
        // Not where they seem to come from, which is this machine.
        let who: Who = Arc::new(move |at| peers.guest_ip(at));
        let home = Home::open(who)
            .map_err(|e| short(&format!("The game could not be started on this computer: {e}")))?;
        self.party = Some(Party {
            home,
            hide: settings.hide_hosting,
            hosting: None,
            age: 0.0,
            open: true,
            clock: 0.0,
            idle: HashMap::new(),
            removed: false,
            refused: None,
        });
        self.look();
        Ok(())
    }

    /// The room is there: lets friends find it. Again, if that has failed.
    pub fn announce(&mut self) {
        let Some(party) = &self.party else { return };
        let given_up = matches!(self.view.status, Status::Failed(_));
        if party.hosting.is_some() && !given_up {
            return;
        }
        let guests = party.home.guests();
        let options =
            HostOptions { max_guests: MAX_GUESTS, relay_only: party.hide, identity: None };
        let hosting = self.lily().map(|lily| lily.host(guests, options));
        if let Some(party) = &mut self.party {
            (party.hosting, party.age) = (Some(hosting), 0.0);
        }
        self.look();
    }

    /// The host would rather be seen than have no guests, as the lilypad server cannot hide anybody.
    /// Nothing but their own decision may lead here. Returns whether that was so.
    pub fn stop_hiding(&mut self) -> bool {
        // It may have been updated a moment ago.
        self.look();
        let Some(party) = self.party.as_mut().filter(|_| self.view.status == Status::CannotHide)
        else {
            return false;
        };
        (party.hide, party.refused) = (false, None);
        party.idle.clear();
        party.hosting = None;
        self.announce();
        true
    }

    /// Whether to let newcomers in. Whoever is here already stays, and may return.
    pub fn set_open(&mut self, open: bool) {
        if let Some(party) = &mut self.party {
            party.open_up(open);
            party.refused = None;
        }
        self.look();
    }

    /// Makes the present code useless and gets another one, for when somebody has it who should
    /// not. Whoever has a place in the room can stay, and nobody else. Also opens the door, as nobody
    /// can come back uninvited.
    pub fn new_code(&mut self) {
        let Some(party) = &mut self.party else { return };
        let Some(Ok(hosting)) = &party.hosting else { return };
        let answer = hosting.new_code();
        party.renewed(answer);
        self.look();
    }

    /// We are about to go there: ends what that does not need. `again`: the connection to that
    /// same place was lost a moment ago. `hide`: the host is not to see our address.
    pub fn head_for(&mut self, via: Option<&Via>, hide: bool, again: bool) {
        if via != Some(&Via::Home) {
            self.end_party();
        }
        let Some(Via::Code(code)) = via else { return self.leave_friend() };
        // Going there again by itself never means joining anew: if the connection has ended since,
        // the reason is still to be told.
        if let Some(friend) = self.friend.as_mut().filter(|f| f.code == *code && f.suits(hide))
            && (again || matches!(friend.way(), Way::Wait | Way::Open(_)))
        {
            friend.hold = if again { SETTLE } else { 0.0 };
            return;
        }
        self.leave_friend();
        let options = JoinOptions { relay_only: hide };
        let joining = self.lily().and_then(|l| l.join(code, options).map_err(|e| words(&e)));
        self.friend = Some(Friend { code: code.clone(), hide, joining, age: 0.0, hold: 0.0 });
        self.look();
    }

    /// Whose game a code leads to: a public key that they have proven to own. The same for all
    /// codes of one game. Known as soon as there is a way there.
    pub fn host(&self, via: &Via) -> Option<String> {
        let Via::Code(code) = via else { return None };
        let friend = self.friend.as_ref().filter(|f| f.code == *code)?;
        Some(friend.joining.as_ref().ok()?.host_id()?.to_string())
    }

    /// Whether the host of that game hides everybody's address, and with it ours. Known as soon as
    /// there is a way there.
    pub fn hides_everyone(&self, via: &Via) -> bool {
        let Via::Code(code) = via else { return false };
        self.friend.as_ref().is_some_and(|f| f.code == *code && f.everyone())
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
            party.clock += dt;
            if party.hosting.is_some() {
                party.age += dt;
            }
            if party.home.is_over() {
                self.party = None;
                news = Some(News::Stopped);
            } else if party.home.doorman.take_removal() {
                (party.removed, party.refused) = (true, None);
                party.clear_out();
                if party.open {
                    party.open = false;
                    news = Some(News::Closed);
                }
                self.next_look = 0.0;
            } else if self.next_look <= 0.0 {
                party.cut_off_idle(IDLE);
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
            (view.hidden, view.everyone) = (party.hide, party.hide);
            view.open = party.home.doorman.is_open();
            (view.removed, view.refused) = (party.removed, party.refused.clone());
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
                        HostStatus::Retrying(Error::ServerCannotHide) => {
                            // If there was one before, it leads nowhere now.
                            view.code = None;
                            Status::CannotHide
                        }
                        HostStatus::Retrying(e) => Status::Retrying(words(&e)),
                        HostStatus::Failed(e) => Status::Failed(words(&e)),
                    };
                    let peers = hosting.peers();
                    view.guests = peers.iter().map(|p| Line::new(p.route, p.ping)).collect();
                }
            }
        } else if let Some(friend) = &self.friend {
            (view.role, view.everyone) = (Role::Guest, friend.everyone());
            view.hidden = friend.hide || view.everyone;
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
    use crate::app::{Flow, Kept, Target};
    use crate::net::remote::Remote;
    use crate::net::{Backend, NetEvent};
    use std::net::{Ipv4Addr, UdpSocket};
    use tumblefire_core::protocol::*;

    const FRAME: f64 = 0.01;

    /// Keeps the codes, on this machine.
    struct Codes {
        _runtime: tokio::runtime::Runtime,
        _server: Box<dyn std::any::Any>,
        address: ServerAddr,
    }

    /// The two versions of it have the same names for things.
    macro_rules! start {
        ($version:ident) => {{
            let runtime = tokio::runtime::Runtime::new().unwrap();
            // It needs the same number for TCP and UDP, so somebody may be faster.
            let start = || {
                let free = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap();
                let key = "05".repeat(32).parse().unwrap();
                runtime.block_on($version::Server::start($version::Config::new(free, key)))
            };
            let server = (0..20).find_map(|_| start().ok()).expect("no free port");
            let address = server.address("127.0.0.1").to_string().parse().unwrap();
            Self { address, _server: Box::new(server), _runtime: runtime }
        }};
    }

    impl Codes {
        fn start() -> Self {
            start!(lilypad_server)
        }
        /// One that knows nothing of hosts who hide everybody.
        fn old() -> Self {
            start!(lilypad_server_old)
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
    fn hosted(codes: &Codes, hide: bool) -> (Online, Seat, Via) {
        hosted_by(codes.online(), &Settings { hide_hosting: hide, ..Default::default() })
    }
    fn hosted_by(mut online: Online, settings: &Settings) -> (Online, Seat, Via) {
        online.open(settings).unwrap();
        assert_eq!((online.view().role, &online.view().status), (Role::Host, &Status::Starting));
        let mut host = Seat::sit(&online, &Via::Home, "Host", NEW);
        until("the host's welcome", || {
            host.poll();
            online.update(FRAME);
            host.welcome().is_some()
        });
        online.announce();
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
        let theirs = Error::Local("9".repeat(5000));
        assert!(words(&theirs).chars().count() <= MAX_WORDS);
        assert_eq!(words(&Error::CodeNotFound), Error::CodeNotFound.to_string());
    }

    #[test]
    fn without_a_server_it_says_so() {
        let mut online = Online::default();
        assert!(!online.view().available);
        assert!(online.open(&Settings::default()).unwrap_err().contains("not set up"));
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

    /// Goes where that is about, as the game does it.
    fn set_out(theirs: &mut Online, flow: &Flow) {
        theirs.head_for(flow.via(), flow.hides(), flow.reconnecting);
        let via = flow.via().unwrap();
        until("the way there", || {
            theirs.update(FRAME);
            reached(theirs, via)
        });
    }
    /// Whether the way to that game is a detour, and is going to stay one. All connections begin
    /// like that, so somebody comes after us who hides nothing, and we wait for them to do better.
    fn stays_relayed(codes: &Codes, theirs: &mut Online) -> bool {
        let (_host, _seat, via) = hosted(codes, false);
        let mut other = on_the_way(codes, &via);
        until("a direct connection", || {
            other.update(FRAME);
            other.view().line.is_some_and(|l| l.route == Route::Direct)
        });
        // They have found each other. So would we have.
        theirs.look();
        theirs.view().line.unwrap().route == Route::Relayed
    }
    fn code_of(online: &Online) -> Target {
        let via = Via::Code(online.view().code.clone().unwrap());
        Target::Server { via, room: RoomSelector::Quick }
    }

    /// Who hides when they join a game shows their address when they host one, and the other way
    /// round.
    #[test]
    fn hosting_and_joining_are_two_choices() {
        let codes = Codes::start();
        for (hide_joining, hide_hosting) in [(true, false), (false, true)] {
            let settings = Settings { hide_joining, hide_hosting, ..Default::default() };
            let (mut friends, mut host, _) = hosted(&codes, false);
            let mut mine = codes.online();
            let mut flow = Flow::default();
            flow.start(code_of(&friends));
            flow.choose(&settings);
            set_out(&mut mine, &flow);
            seated(&mine, flow.via().unwrap(), "Ada", &mut host);
            assert_eq!(stays_relayed(&codes, &mut mine), hide_joining);
            friends.look();
            assert_eq!(friends.view().guests[0].route, mine.view().line.unwrap().route);
            // The game goes by how it began.
            assert_eq!((mine.view().hidden, friends.view().hidden), (hide_joining, false));

            mine.leave();
            let (mut mine, _seat, via) = hosted_by(mine, &settings);
            assert_eq!(mine.view().hidden, hide_hosting);
            let mut guest = on_the_way(&codes, &via);
            assert_eq!(stays_relayed(&codes, &mut guest), hide_hosting);
            mine.look();
            assert_eq!(mine.view().guests[0].route, guest.view().line.unwrap().route);
            // Not by a choice of theirs.
            assert_eq!(guest.view().hidden, hide_hosting);
        }
    }

    /// The switch is moved while the game is running, and then the connection breaks.
    #[test]
    fn a_hidden_guest_stays_hidden_on_the_way_back() {
        let codes = Codes::start();
        let (mut online, mut host, _) = hosted(&codes, false);
        let mut settings = Settings { hide_joining: true, ..Default::default() };
        let (mut theirs, mut flow) = (codes.online(), Flow::default());
        flow.start(code_of(&online));
        flow.choose(&settings);
        set_out(&mut theirs, &flow);
        let guest = seated(&theirs, flow.via().unwrap(), "Ada", &mut host);
        flow.joined(0, "ABCD", guest.welcome().unwrap().rejoin);
        settings.hide_joining = false;

        // By itself.
        theirs.friend = None;
        assert!(flow.closed("lost").is_some() && flow.reconnecting);
        set_out(&mut theirs, &flow);
        assert!(stays_relayed(&codes, &mut theirs) && theirs.view().hidden);
        // By hand.
        assert!(flow.closed("lost").is_none());
        theirs.leave();
        assert!(flow.retry().is_some() && !flow.reconnecting);
        set_out(&mut theirs, &flow);
        assert!(stays_relayed(&codes, &mut theirs) && theirs.view().hidden);
        flow.joined(0, "ABCD", guest.welcome().unwrap().rejoin);
        // With the new code.
        online.new_code();
        until("another code", || {
            online.update(FRAME);
            online.view().status == Status::Online && online.view().code.is_some()
        });
        flow.wrong_code("There is no game with that code.");
        assert!(flow.closed("").is_none());
        theirs.leave();
        flow.start(code_of(&online));
        flow.choose(&settings);
        set_out(&mut theirs, &flow);
        assert!(stays_relayed(&codes, &mut theirs) && theirs.view().hidden);
        // The next game is another matter.
        theirs.leave();
        flow.leave();
        flow.start(code_of(&online));
        flow.choose(&settings);
        set_out(&mut theirs, &flow);
        assert!(!stays_relayed(&codes, &mut theirs) && !theirs.view().hidden);
    }

    #[test]
    fn a_hidden_host_stays_hidden() {
        let codes = Codes::start();
        let (mut online, mut host, _) = hosted(&codes, true);
        for again in [false, true] {
            if again {
                // Given up, and then somebody presses TRY AGAIN.
                online.party.as_mut().unwrap().hosting = Some(Err("no luck".into()));
                online.look();
                assert!(matches!(online.view().status, Status::Failed(_)));
                assert!(online.view().hidden);
                online.announce();
            } else {
                online.new_code();
            }
            until("another code", || {
                online.update(FRAME);
                host.poll();
                online.view().status == Status::Online && online.view().code.is_some()
            });
            let via = Via::Code(online.view().code.clone().unwrap());
            let mut guest = on_the_way(&codes, &via);
            assert!(stays_relayed(&codes, &mut guest) && online.view().hidden);
        }
    }

    /// A guest who has not asked for it is hidden as well if the host hides, and nothing of that is
    /// left when they go elsewhere.
    #[test]
    fn a_host_who_hides_hides_everybody() {
        let codes = Codes::start();
        let (mut online, mut host, _) = hosted(&codes, true);
        assert!(online.view().hidden && online.view().everyone);
        let settings = Settings::default();
        let (mut theirs, mut flow) = (codes.online(), Flow::default());
        flow.start(code_of(&online));
        flow.choose(&settings);
        assert!(!flow.hides());
        theirs.head_for(flow.via(), flow.hides(), false);
        // Nobody can know that yet.
        assert!(!theirs.view().everyone && !theirs.hides_everyone(flow.via().unwrap()));
        set_out(&mut theirs, &flow);
        let via = flow.via().unwrap().clone();
        assert!(theirs.hides_everyone(&via));
        flow.arrived(theirs.host(&via), theirs.hides_everyone(&via));
        let guest = seated(&theirs, &via, "Ada", &mut host);
        flow.joined(0, "ABCD", guest.welcome().unwrap().rejoin);
        assert!(stays_relayed(&codes, &mut theirs));
        assert!(theirs.view().hidden && theirs.view().everyone);
        // On a way back they hide by themselves. The connection that they have is good for that.
        assert!(flow.closed("lost").is_some() && flow.hides());
        let before = theirs.way(&via);
        assert!(matches!(before, Way::Open(_)));
        theirs.head_for(flow.via(), flow.hides(), false);
        assert_eq!(theirs.way(&via), before);
        flow.joined(0, "ABCD", guest.welcome().unwrap().rejoin);
        online.look();
        assert_eq!(online.view().guests[0].route, Route::Relayed);

        // The code changes. The page for the new one says that they are hidden, so they are, even
        // if it is the code of a host who hides nobody.
        flow.wrong_code("There is no game with that code.");
        assert_eq!((flow.closed(""), flow.kept()), (None, Some(Kept::Everyone)));
        theirs.leave();
        let (open, mut other, _) = hosted(&codes, false);
        flow.start(code_of(&open));
        flow.choose(&settings);
        set_out(&mut theirs, &flow);
        let via = flow.via().unwrap().clone();
        assert!(theirs.view().hidden && !theirs.view().everyone && !theirs.hides_everyone(&via));
        flow.arrived(theirs.host(&via), theirs.hides_everyone(&via));
        seated(&theirs, &via, "Ada", &mut other);
        assert!(stays_relayed(&codes, &mut theirs));
        // From the menu, it is up to them again, and they have never chosen anything else.
        theirs.leave();
        flow.leave();
        flow.start(code_of(&open));
        flow.choose(&settings);
        set_out(&mut theirs, &flow);
        assert!(!stays_relayed(&codes, &mut theirs) && !theirs.view().hidden);
    }

    /// Better nobody comes than somebody who is seen. Unless the host says so.
    #[test]
    fn a_server_that_cannot_hide_gives_no_code() {
        let codes = Codes::old();
        let mut online = codes.online();
        online.open(&Settings { hide_hosting: true, ..Default::default() }).unwrap();
        let mut host = Seat::sit(&online, &Via::Home, "Host", NEW);
        until("the host's welcome", || {
            host.poll();
            online.update(FRAME);
            host.welcome().is_some()
        });
        assert!(!online.stop_hiding(), "it is not clear yet that this has to be");
        online.announce();
        until("the reason", || {
            online.update(FRAME);
            assert_eq!(online.view().code, None);
            online.view().status != Status::Starting
        });
        // Nothing changes by itself, nor if somebody asks for a code again.
        online.announce();
        online.new_code();
        for _ in 0..500 {
            online.update(FRAME);
            host.poll();
            let v = online.view();
            assert_eq!((&v.status, &v.code), (&Status::CannotHide, &None));
            assert!(v.hidden && v.everyone);
            std::thread::sleep(Duration::from_secs_f64(FRAME));
        }

        assert!(online.stop_hiding());
        assert!(!online.view().hidden);
        until("a code", || {
            online.update(FRAME);
            host.poll();
            online.view().status == Status::Online && online.view().code.is_some()
        });
        // It is the same game, and it is open.
        let via = Via::Code(online.view().code.clone().unwrap());
        let theirs = on_the_way(&codes, &via);
        assert!(!theirs.hides_everyone(&via));
        let guest = seated(&theirs, &via, "Ada", &mut host);
        assert_eq!(guest.welcome().unwrap().room.code, host.welcome().unwrap().room.code);
        assert!(!online.view().hidden && !online.view().everyone);
    }

    /// Where hiding works, there is no way to stop it by mistake.
    #[test]
    fn a_game_that_can_hide_goes_on_hiding() {
        let codes = Codes::start();
        let (mut online, _host, _) = hosted(&codes, true);
        let code = online.view().code.clone();
        // As if that had been seen a moment ago.
        online.view.status = Status::CannotHide;
        assert!(!online.stop_hiding());
        assert_eq!((&online.view().status, &online.view().code), (&Status::Online, &code));
        assert!(online.view().hidden && online.party.as_ref().unwrap().hide);
    }

    #[test]
    fn whoever_does_not_play_is_told_why_they_are_out() {
        let codes = Codes::start();
        let mut online = codes.online();
        online.lily().unwrap().set_patience(60, 1);
        let (_online, _host, via) = hosted_by(online, &Settings::default());
        let mut idle = on_the_way(&codes, &via);
        until("the end", || {
            idle.update(FRAME);
            !matches!(idle.way(&via), Way::Open(_))
        });
        assert_eq!(idle.way(&via), Way::Shut(words(&Error::NotUsed)));
    }

    /// Of two games that do not go together, one is older.
    #[test]
    fn people_are_told_who_has_to_update() {
        let host = |v: &str| words(&Error::VersionMismatch { host: v.into() });
        let next = (PROTOCOL_VERSION + 1).to_string();
        for newer in [next.as_str(), "newer, please update yours"] {
            assert!(host(newer).contains("Update yours"), "{}", host(newer));
        }
        let older = host(&(PROTOCOL_VERSION - 1).to_string());
        assert!(older.contains("They have to update"), "{older}");
        for unknown in ["", "1.2", &PROTOCOL_VERSION.to_string(), &"9".repeat(5000)] {
            assert_eq!(host(unknown), OTHER_VERSION);
        }
    }

    /// Our versions are the same, but not those of Lilypad.
    #[test]
    fn older_games_cannot_join_but_we_can_join_theirs() {
        let codes = Codes::start();
        let older = lilypad_old::Lilypad::new(lilypad_old::Config {
            server: codes.address.to_string().parse().unwrap(),
            game: "tumblefire".into(),
            version: PROTOCOL_VERSION.to_string(),
        });
        let older = older.unwrap();
        for hide in [false, true] {
            let (online, _host, via) = hosted(&codes, hide);
            let Via::Code(code) = &via else { unreachable!() };
            let guest = older.join(code, Default::default()).unwrap();
            let mut end = None;
            until("the refusal", || {
                if let lilypad_old::JoinStatus::Ended(why) = guest.status() {
                    end = Some(why);
                }
                end.is_some()
            });
            let Some(lilypad_old::Error::VersionMismatch { host }) = end else { panic!("{end:?}") };
            // Since 0.3.0 the game says it like this. Before, it only quotes the version.
            assert!(version_words(&host).contains("Update yours"), "{host}");
            assert!(host.contains("update yours"), "{host}");
            assert!(online.view().guests.is_empty());
        }

        let home = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let host = older.host(home.local_addr().unwrap(), Default::default());
        until("a code", || host.code().is_some());
        let via = Via::Code(host.code().unwrap().to_string());
        let theirs = on_the_way(&codes, &via);
        assert!(!theirs.view().hidden);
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

    /// The program that is running here, for [`whoever_has_crashed_gets_back_into_a_full_room`].
    const CRASH: &str = "TUMBLEFIRE_TEST_CRASH";
    /// All seats but the host's.
    const FRIENDS: usize = tumblefire_core::MAX_PLAYERS - 1;

    /// Sits down everywhere, says who that is, and plays until the program is killed.
    fn sit_until_killed(address: &str, via: &Via) {
        let server: ServerAddr = address.parse().unwrap();
        let mut all: Vec<(Online, Seat)> = vec![];
        for i in 0..FRIENDS {
            let mut online = Online::with(Some(server.clone()));
            online.head_for(Some(via), false, false);
            until("the way there", || {
                online.update(FRAME);
                reached(&online, via)
            });
            let seat = Seat::sit(&online, via, &format!("Friend {i}"), RoomSelector::Quick);
            all.push((online, seat));
            until("a welcome", || {
                all.iter_mut().for_each(|(_, seat)| seat.poll());
                assert_eq!(all[i].1.error(), None);
                all[i].1.welcome().is_some()
            });
            let w = all[i].1.welcome().unwrap();
            println!("\nseat {} {}", w.you, w.rejoin.0);
        }
        loop {
            all.iter_mut().for_each(|(_, seat)| seat.poll());
            std::thread::sleep(Duration::from_secs_f64(FRAME));
        }
    }

    /// Nobody has said goodbye, so for half a minute the host counts the dead connections as well.
    #[test]
    fn whoever_has_crashed_gets_back_into_a_full_room() {
        if let Ok(target) = std::env::var(CRASH) {
            let (address, code) = target.split_once(' ').unwrap();
            return sit_until_killed(address, &Via::Code(code.into()));
        }
        let codes = Codes::start();
        let (mut online, mut host, via) = hosted(&codes, false);
        let Via::Code(code) = &via else { unreachable!() };
        let mut friends = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "--nocapture"])
            .arg("net::online::tests::whoever_has_crashed_gets_back_into_a_full_room")
            .env(CRASH, format!("{} {code}", codes.address))
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let (tell, told) = std::sync::mpsc::channel();
        let output = std::io::BufReader::new(friends.stdout.take().unwrap());
        std::thread::spawn(move || {
            for line in std::io::BufRead::lines(output).map_while(Result::ok) {
                let mut words = line.split(' ');
                if words.next() == Some("seat") {
                    let mut number = || words.next().unwrap().parse::<u128>().unwrap();
                    let _ = tell.send((number() as PlayerId, RejoinToken(number())));
                }
            }
        });
        let mut seats = vec![];
        until("all friends", || {
            host.poll();
            online.update(FRAME);
            seats.extend(told.try_iter());
            seats.len() == FRIENDS && online.view().guests.len() == FRIENDS
        });
        friends.kill().unwrap();
        friends.wait().unwrap();

        // All of them at once, which is the worst that can happen. The door is closed, too.
        online.set_open(false);
        let back = Instant::now();
        let mut again = vec![];
        for (id, token) in seats {
            let theirs = on_the_way(&codes, &via);
            let seat = Seat::again(&theirs, &via, "Friend", RoomSelector::Quick, Some(token));
            again.push((theirs, seat, id));
            until("a welcome", || {
                host.poll();
                online.update(FRAME);
                again.iter_mut().for_each(|(_, seat, _)| seat.poll());
                let (_, seat, _) = again.last().unwrap();
                assert_eq!((seat.error(), &seat.closed), (None, &None));
                seat.welcome().is_some()
            });
            let (_, seat, id) = again.last().unwrap();
            assert_eq!(seat.welcome().unwrap().you, *id);
        }
        // The dead ones are still there, or this has not tried anything.
        online.look();
        let count = online.view().guests.len();
        assert_eq!(count, 2 * FRIENDS, "after {:?}", back.elapsed());
        const { assert!(2 * FRIENDS <= MAX_GUESTS) };
    }

    /// Goes to a friend's game, without entering the room yet.
    fn on_the_way(codes: &Codes, via: &Via) -> Online {
        let mut theirs = codes.online();
        theirs.head_for(Some(via), false, false);
        until("the way there", || {
            theirs.update(FRAME);
            reached(&theirs, via)
        });
        theirs
    }
    /// Somebody takes a place there.
    fn seated(theirs: &Online, via: &Via, name: &str, host: &mut Seat) -> Seat {
        let mut seat = Seat::sit(theirs, via, name, RoomSelector::Quick);
        until("a welcome", || {
            host.poll();
            seat.poll();
            assert_eq!(seat.error(), None);
            seat.welcome().is_some()
        });
        seat
    }
    /// The host removes them.
    fn remove(online: &mut Online, host: &mut Seat, who: &Seat) -> Option<News> {
        let target = who.welcome().unwrap().you;
        host.net.send(ClientMsg::Kick { target });
        let mut news = None;
        until("the removal", || {
            host.poll();
            news = news.or(online.update(FRAME));
            let gone = |m: &ServerMsg| {
                let left = |e: &GameEvent| *e == GameEvent::PlayerLeft { id: target };
                matches!(m, ServerMsg::Events(batch) if batch.events.iter().any(left))
            };
            host.heard.iter().any(gone)
        });
        // The door was closed before anybody heard of it.
        assert!(!online.party.as_ref().unwrap().home.doorman.is_open());
        news.or(online.update(FRAME))
    }
    fn is_removed(theirs: &mut Online, via: &Via) -> bool {
        theirs.update(FRAME);
        matches!(theirs.way(via), Way::Removed(why) if why == words(&Error::Kicked))
    }

    #[test]
    fn whoever_is_removed_is_out_and_their_couch_mate_stays() {
        let codes = Codes::start();
        let (mut online, mut host, via) = hosted(&codes, false);
        let mut couch = on_the_way(&codes, &via);
        let pest = seated(&couch, &via, "Pest", &mut host);
        let mut mate = seated(&couch, &via, "Mate", &mut host);
        // The pest has come a second time, and waits.
        let mut spare = on_the_way(&codes, &via);
        until("both computers", || {
            online.update(FRAME);
            online.view().guests.len() == 2
        });
        assert!(!online.view().removed);

        assert_eq!(remove(&mut online, &mut host, &pest), Some(News::Closed));
        assert!(!online.view().open && online.view().removed);
        until("the end of the spare one", || {
            online.update(FRAME);
            is_removed(&mut spare, &via)
        });
        // Going back by itself, as after any lost connection, does not lead to a new attempt.
        let joined = |o: &Online| o.friend.as_ref().map(|f| f.joining.is_ok());
        spare.head_for(Some(&via), false, true);
        assert!(is_removed(&mut spare, &via) && joined(&spare) == Some(true));
        // The other one plays on.
        let heard = mate.heard.len();
        until("more for the mate", || {
            couch.update(FRAME);
            online.update(FRAME);
            mate.poll();
            assert_eq!((mate.error(), &mate.closed), (None, &None));
            mate.heard.len() > heard + 20
        });
        assert!(reached(&couch, &via));
        assert_eq!(online.view().guests.len(), 1);

        // Until it is their turn, which is no news as the door is closed already.
        assert_eq!(remove(&mut online, &mut host, &mate), None);
        until("the end of the couch", || {
            online.update(FRAME);
            is_removed(&mut couch, &via)
        });
        until("nobody", || {
            online.update(FRAME);
            online.view().guests.is_empty()
        });
        // The host decides when to open the door again, and that is not news.
        online.set_open(true);
        assert_eq!(online.update(FRAME), None);
        assert!(online.view().open && online.view().removed);
    }

    #[test]
    fn a_new_code_keeps_out_whoever_has_the_old_one() {
        let codes = Codes::start();
        let (mut online, mut host, via) = hosted(&codes, false);
        let old = online.view().code.clone().unwrap();
        let mut theirs = on_the_way(&codes, &via);
        let mut friend = seated(&theirs, &via, "Ada", &mut host);
        let pests = on_the_way(&codes, &via);
        let pest = seated(&pests, &via, "Pest", &mut host);
        remove(&mut online, &mut host, &pest);
        // They are back at once with the same code. The door is closed, but they stay in front.
        let mut again = on_the_way(&codes, &via);
        until("two computers", || {
            online.update(FRAME);
            online.view().guests.len() == 2
        });

        // It has been going on for a while, which is not to be taken for how long this takes.
        online.party.as_mut().unwrap().age = PATIENCE * 10.0;
        online.new_code();
        assert_eq!((&online.view().refused, online.view().removed), (&None, false));
        assert!(online.view().open);
        until("another code", || {
            online.update(FRAME);
            host.poll();
            let v = online.view();
            assert!(!matches!(v.status, Status::Failed(_)), "{v:?}");
            v.status == Status::Online && v.code.is_some()
        });
        let new = online.view().code.clone().unwrap();
        assert_ne!(new, old);
        until("the end of the pest", || {
            online.update(FRAME);
            is_removed(&mut again, &via)
        });
        let mut late = codes.online();
        late.head_for(Some(&via), false, false);
        until("no way in", || {
            late.update(FRAME);
            late.way(&via) != Way::Wait
        });
        assert_eq!(late.way(&via), Way::Wrong(words(&Error::CodeNotFound)));
        // Others come with the new one, and friends have stayed.
        let old = via;
        let via = Via::Code(new);
        let newcomers = on_the_way(&codes, &via);
        seated(&newcomers, &via, "Bo", &mut host);
        theirs.update(FRAME);
        friend.poll();
        assert_eq!((friend.error(), &friend.closed), (None, &None));

        // Friends who lose their connection need the new code, but it is the same game and seat.
        let (key, w) = (theirs.host(&old), friend.welcome().unwrap());
        assert!(key.is_some());
        let (id, token) = (w.you, w.rejoin);
        drop((friend, theirs));
        let back = on_the_way(&codes, &via);
        assert_eq!(back.host(&via), key);
        assert_eq!(back.host(&old), None);
        let mut friend = Seat::again(&back, &via, "Ada", RoomSelector::Quick, Some(token));
        until("a welcome back", || {
            host.poll();
            friend.poll();
            assert_eq!(friend.error(), None);
            friend.welcome().is_some()
        });
        assert_eq!(friend.welcome().unwrap().you, id);
        // Nobody else's game has that key.
        let (_other, _host, elsewhere) = hosted(&codes, false);
        let theirs = on_the_way(&codes, &elsewhere);
        assert!(theirs.host(&elsewhere).is_some_and(|k| Some(k) != key));
    }

    /// Who has a place is asked when it matters: whoever returns has another address than before.
    #[test]
    fn friends_who_have_returned_stay_when_the_code_changes() {
        let codes = Codes::start();
        let (mut online, mut host, via) = hosted(&codes, false);
        let [mut theirs, mut late] = [0; 2].map(|_| on_the_way(&codes, &via));
        let friends =
            [seated(&theirs, &via, "Ada", &mut host), seated(&late, &via, "Bo", &mut host)];
        let pests = on_the_way(&codes, &via);
        let pest = seated(&pests, &via, "Pest", &mut host);
        remove(&mut online, &mut host, &pest);
        // Both lose their whole connection and join again. One is back in time...
        let [ada, bo] = friends.map(|f| (f.welcome().unwrap().you, f.welcome().unwrap().rejoin));
        theirs = on_the_way(&codes, &via);
        let back = |theirs: &Online, host: &mut Seat, (id, token)| {
            let mut seat = Seat::again(theirs, &via, "F", RoomSelector::Quick, Some(token));
            until("a welcome back", || {
                host.poll();
                seat.poll();
                assert_eq!(seat.error(), None);
                seat.welcome().is_some()
            });
            assert_eq!(seat.welcome().unwrap().you, id);
            seat
        };
        let mut ada = back(&theirs, &mut host, ada);
        // ... and the other has only just found the way.
        late = on_the_way(&codes, &via);
        let mut idle = on_the_way(&codes, &via);

        online.new_code();
        assert_eq!((&online.view().refused, online.view().open), (&None, true));
        let mut bo = back(&late, &mut host, bo);
        until("the end of the idle one", || {
            online.update(FRAME);
            host.poll();
            is_removed(&mut idle, &via)
        });
        // That was for all of them.
        assert_eq!(online.party.as_ref().unwrap().idle, HashMap::new());
        assert_eq!(online.party.as_ref().unwrap().home.doorman.guests().len(), 2);
        for (theirs, seat) in [(&mut theirs, &mut ada), (&mut late, &mut bo)] {
            let heard = seat.heard.len();
            until("more", || {
                theirs.update(FRAME);
                seat.poll();
                assert_eq!((seat.error(), &seat.closed), (None, &None));
                seat.heard.len() > heard + 20
            });
            assert!(reached(theirs, &via));
        }
    }

    /// Whoever knows the code can connect, but only people in the room count.
    #[test]
    fn computers_without_anybody_do_not_stay() {
        let codes = Codes::start();
        let (mut online, mut host, via) = hosted(&codes, false);
        let mut theirs = on_the_way(&codes, &via);
        let mut friend = seated(&theirs, &via, "Ada", &mut host);
        let mut idle = on_the_way(&codes, &via);
        let count = |online: &mut Online| {
            online.look();
            online.view().guests.len()
        };
        assert_eq!(count(&mut online), 2);
        // Seen now, and again a while later.
        for (seconds, left) in [(LOOK, 2), (IDLE - 1.0, 2), (1.0, 1)] {
            online.update(seconds);
            assert_eq!(count(&mut online), left, "{seconds}");
        }
        until("the end of the idle one", || is_removed(&mut idle, &via));

        // With another code, all of them have to go, although nobody has been removed. Until then,
        // they cannot come in either, open as the door is.
        let mut idle = on_the_way(&codes, &via);
        online.new_code();
        assert!(online.view().open);
        let mut stranger = Seat::sit(&idle, &via, "Stranger", RoomSelector::Quick);
        until("a refusal", || {
            host.poll();
            stranger.poll();
            assert!(stranger.welcome().is_none());
            stranger.error().is_some()
        });
        assert_eq!(stranger.error().unwrap().0, ErrorCode::Closed);
        online.update(LOOK);
        online.update(RETURN);
        assert_eq!(count(&mut online), 1);
        until("the end of the stranger", || is_removed(&mut idle, &via));
        theirs.update(FRAME);
        friend.poll();
        assert_eq!((friend.error(), &friend.closed), (None, &None));
        assert!(reached(&theirs, &via));
    }

    /// As with one that is older than the library.
    #[test]
    fn if_the_server_has_no_new_code_nothing_changes() {
        let codes = Codes::start();
        let (mut online, mut host, via) = hosted(&codes, false);
        let theirs = on_the_way(&codes, &via);
        let guest = seated(&theirs, &via, "Ada", &mut host);
        remove(&mut online, &mut host, &guest);
        let before = online.view().code.clone();
        online.party.as_mut().unwrap().renewed(Err(Error::ServerTooOld));
        online.look();
        let v = online.view();
        assert_eq!(v.refused, Some(words(&Error::ServerTooOld)));
        assert!(!v.open && v.removed);
        assert_eq!((&v.code, &v.status), (&before, &Status::Online));
        assert!(!online.party.as_ref().unwrap().home.doorman.is_open());
        // The door still works, and then that is history.
        online.set_open(true);
        assert!(online.view().open && online.view().removed);
        assert_eq!(online.view().refused, None);
    }

    #[test]
    fn guests_are_told_apart_by_their_network() {
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        assert!(same_network(ip("2001:db8:1:2::"), ip("2001:db8:1:2:3:4:5:6")));
        assert!(!same_network(ip("2001:db8:1:2::"), ip("2001:db8:1:3::")));
        assert!(same_network(ip("192.0.2.1"), ip("192.0.2.1")));
        assert!(!same_network(ip("192.0.2.1"), ip("192.0.2.2")));
    }

    #[test]
    fn a_game_that_breaks_down_is_noticed() {
        let codes = Codes::start();
        let mut online = codes.online();
        online.open(&Settings::default()).unwrap();
        let mut home = Home::brittle();
        home.stop();
        online.party.as_mut().unwrap().home = home;
        until("news", || online.update(FRAME) == Some(News::Stopped));
        assert_eq!(online.way(&Via::Home), Way::Shut(STOPPED.into()));
        assert_eq!(online.view().role, Role::None);
        // And the next one works.
        online.open(&Settings::default()).unwrap();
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
        for state in [
            "offline",
            "ready",
            "starting",
            "retrying",
            "failed",
            "closed",
            "removed",
            "refused",
            "renewing",
            "cannothide",
            "direct",
            "relayed",
        ] {
            assert!(View::pretend(state).is_some(), "{state}");
        }
        assert_eq!(View::pretend("online7").unwrap().guests.len(), 7);
        assert_eq!(View::pretend("nonsense"), None);
        assert_eq!(View::pretend("onlinex"), None);
    }
}
