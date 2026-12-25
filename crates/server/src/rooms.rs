use crate::Doorman;
use crate::limits::{Goodbyes, Visitors};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::net::IpAddr;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::sync::{Semaphore, mpsc, oneshot, watch};
use tokio::time::{Instant, MissedTickBehavior, sleep};
use tokio_tungstenite::tungstenite::Bytes;
use tumblefire_core::TICK_RATE;
use tumblefire_core::maps::validate_fully;
use tumblefire_core::protocol::*;
use tumblefire_core::room::{Guest, JoinError, Room, RoomConfig, Timing, map_problem};

/// How long a room without people is kept, at least. While somebody may still return to their
/// place in it (see [`Timing::rejoin_grace`]), it stays in any case.
const EMPTY_ROOM_LINGER: Duration = Duration::from_secs(15);
/// Reliable messages a client may lag behind before it is dropped (several seconds' worth).
const OUTBOX_CAPACITY: usize = 512;
/// Trial runs of custom maps at the same time, over all rooms.
const TRIALS: usize = 2;
/// Addresses a room keeps out at the same time.
const MAX_BARRED: usize = 64;
/// How long somebody waits to hear that a code is wrong, which only bothers those who try them all.
const WRONG_CODE_DELAY: Duration = Duration::from_millis(500);
/// No vowels, so codes do not spell words, and nothing easily confused.
const CODE_ALPHABET: &[u8] = b"BCDFGHJKLMNPQRSTVWXZ";

#[derive(Clone, Debug)]
pub struct ServerConfig {
    /// Bots top new rooms up to this many players; the host of a room can change it.
    pub bot_fill: u8,
    pub points_to_win: u8,
    pub max_rooms: usize,
    /// Sockets, including those that have not joined a room yet.
    pub max_connections: usize,
    /// The same number may be in the middle of the handshake. Not for local addresses.
    pub max_connections_per_address: usize,
    /// Believe a proxy that says who somebody is with `X-Forwarded-For`. Only for the listener of
    /// [`crate::serve`] and [`crate::serve_until`]; otherwise it is up to the [`crate::Entrance`].
    pub trust_proxy: bool,
    /// Somebody's own game, which they have opened to guests: one private room, where everybody
    /// ends up whatever they ask for. It opens when somebody comes who is not a guest (see
    /// [`crate::Entrance::guests`]); only such people can be its host, and nobody can remove them.
    pub house: bool,
    pub timing: Timing,
}

impl Default for ServerConfig {
    fn default() -> Self {
        let RoomConfig { bot_fill, points_to_win, timing, .. } = RoomConfig::default();
        Self {
            bot_fill,
            points_to_win,
            max_rooms: 200,
            max_connections: 2000,
            max_connections_per_address: 64,
            trust_proxy: false,
            house: false,
            timing,
        }
    }
}

impl ServerConfig {
    /// For hosting from inside the game, see [`Self::house`].
    pub fn for_house() -> Self {
        Self {
            max_rooms: 1,
            max_connections: 256,
            // Four who share a screen, and their old connections if they have just been lost.
            max_connections_per_address: 8,
            house: true,
            ..Default::default()
        }
    }
}

/// Why somebody cannot join.
pub type Refusal = (ErrorCode, &'static str);
const NO_SUCH_ROOM: Refusal = (ErrorCode::RoomNotFound, "no room with that code");
const SHUTTING_DOWN: Refusal = (ErrorCode::Closed, "the server is shutting down");
const NOTHING_TO_WATCH: Refusal = (ErrorCode::RoomNotFound, "there is nothing to watch right now");
const SERVER_FULL: Refusal = (ErrorCode::ServerFull, "the server is full");
const DOOR_SHUT: Refusal = (ErrorCode::Closed, "nobody new can join at the moment");
const NOT_READY: Refusal = (ErrorCode::Closed, "the host is not ready yet, try again in a moment");
const ROOM_FULL: Refusal = (ErrorCode::RoomFull, "that room is full");
const BARRED: Refusal =
    (ErrorCode::Kicked, "somebody at your address was removed from that room not long ago");
/// For guests, who cannot be told apart.
const BARRED_ONLINE: Refusal = (
    ErrorCode::Kicked,
    "somebody was removed from that room not long ago, so nobody new can join it with a code for a \
     few minutes",
);

/// Where somebody comes from.
#[derive(Clone, Copy, Debug)]
pub struct Origin {
    /// Their address, if it is their own; see [`crate::limits::identify`].
    pub peer: Option<IpAddr>,
    /// See [`crate::Entrance::guests`].
    pub guest: bool,
}

/// What somebody who was removed from a room may not come back as.
struct Bar {
    whom: Origin,
    until: Instant,
}

/// Who a command comes from. Somebody who reconnects is the same player, but in another session;
/// what the old connection still has to say does not count any more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sender {
    pub id: PlayerId,
    session: u64,
}

/// A connection's end of its membership in a room.
pub struct Seat {
    pub me: Sender,
    pub room: mpsc::Sender<Command>,
    /// Encoded messages that must all arrive, in order. Closed when the room removes the player.
    pub reliable: mpsc::Receiver<Bytes>,
    /// Newest encoded snapshot; slow connections skip the ones in between.
    pub snapshots: watch::Receiver<Bytes>,
    pub farewell: Farewell,
}

/// Why the room has removed somebody, if it was the room.
pub type Farewell = Arc<OnceLock<(ErrorCode, String)>>;

pub enum Command {
    Join {
        guest: Guest,
        origin: Origin,
        reply: oneshot::Sender<Result<Joined, Refusal>>,
    },
    Message {
        from: Sender,
        msg: ClientMsg,
    },
    /// The maps of the [`Request`] have been tried out. What is wrong with them, if anything.
    Vetted {
        result: Result<(), String>,
    },
    Disconnected {
        from: Sender,
    },
    /// The server is going down.
    Close,
}

pub struct Joined {
    me: Sender,
    reliable: mpsc::Receiver<Bytes>,
    snapshots: watch::Receiver<Bytes>,
    farewell: Farewell,
}

/// What people outside of a running room need to know about it.
#[derive(Default)]
struct Listing {
    public: bool,
    /// Since when nobody is there.
    vacant: Option<Instant>,
    /// Somebody could come back to more than an empty record.
    missed: bool,
    summary: RoomSummary,
}

#[derive(Clone)]
struct RoomHandle {
    commands: mpsc::Sender<Command>,
    listing: Arc<Mutex<Listing>>,
}

#[derive(Default)]
struct Directory {
    rooms: HashMap<String, RoomHandle>,
    closed: bool,
}

pub struct Rooms {
    config: ServerConfig,
    doorman: Doorman,
    pub visitors: Visitors,
    pub goodbyes: Goodbyes,
    directory: Arc<Mutex<Directory>>,
    trials: Arc<Semaphore>,
}

impl Rooms {
    pub fn new(config: ServerConfig, doorman: Doorman) -> Self {
        Self {
            config,
            doorman,
            visitors: Visitors::default(),
            goodbyes: Goodbyes::default(),
            directory: Default::default(),
            trials: Arc::new(Semaphore::new(TRIALS)),
        }
    }

    pub fn config(&self) -> &ServerConfig {
        &self.config
    }

    /// Finds or creates the room a player asked for and seats them in it.
    pub async fn join(&self, hello: Hello, origin: Origin) -> Result<Seat, Refusal> {
        let Origin { peer, guest } = origin;
        let house = self.config.house;
        // The room will see whether they were there. Those who want another one were not.
        let returning = hello.rejoin.is_some() && matches!(hello.room, RoomSelector::Code(_));
        if guest && !house && !returning && !self.doorman.is_open() {
            return Err(DOOR_SHUT);
        }
        // Rooms that quick play need not try again.
        let mut tried: Vec<String> = vec![];
        // A room can fill up or close between choosing and joining it, so quick play retries.
        for _ in 0..8 {
            let room = match &hello.room {
                _ if house => self.house(guest)?,
                RoomSelector::Quick => match self.best_open_room(&tried, hello.spectate) {
                    Some(room) => room,
                    // Nothing to see.
                    None if hello.spectate => return Err(NOTHING_TO_WATCH),
                    None => self.create(false, peer)?,
                },
                RoomSelector::Code(code) => {
                    let code = code.trim().to_ascii_uppercase();
                    if !self.visitors.may_try_code(peer, guest) {
                        return Err((
                            ErrorCode::RoomNotFound,
                            "too many wrong codes, wait a minute",
                        ));
                    }
                    let room = self.directory.lock().unwrap().rooms.get(&code).cloned();
                    match room {
                        Some(room) => room,
                        None => {
                            self.visitors.wrong_code(peer, guest);
                            sleep(WRONG_CODE_DELAY).await;
                            return Err(NO_SUCH_ROOM);
                        }
                    }
                }
                RoomSelector::Create { private } => self.create(*private, peer)?,
            };
            let (reply, response) = oneshot::channel();
            let guest = Guest {
                name: hello.name.clone(),
                look: hello.look,
                token: hello.rejoin,
                spectate: hello.spectate,
            };
            tried.push(room.code());
            if room.commands.send(Command::Join { guest, origin, reply }).await.is_err() {
                continue;
            }
            match response.await {
                Ok(Ok(Joined { me, reliable, snapshots, farewell })) => {
                    return Ok(Seat { me, room: room.commands, reliable, snapshots, farewell });
                }
                Ok(Err(_)) if hello.room == RoomSelector::Quick && !house => continue,
                Ok(Err(why)) => return Err(why),
                Err(_) => continue,
            }
        }
        // A room by code that kept closing is gone; otherwise we are overrun.
        match hello.room {
            RoomSelector::Code(_) => Err(NO_SUCH_ROOM),
            _ => Err(SERVER_FULL),
        }
    }

    /// The fullest public room with a free slot. Rooms where the match is about to be decided
    /// are second choice, but still better than an empty one: people want company.
    fn best_open_room(&self, tried: &[String], spectate: bool) -> Option<RoomHandle> {
        let directory = self.directory.lock().unwrap();
        let rate = |r: &RoomHandle| {
            let listing = r.listing.lock().unwrap();
            let s = &listing.summary;
            let free = if spectate { s.humans > 0 } else { s.humans < s.max_players };
            let open = listing.public && free && !tried.contains(&s.code);
            open.then_some((s.humans > 0, !s.match_point, s.humans))
        };
        let open = directory.rooms.values().filter_map(|r| Some((rate(r)?, r)));
        open.max_by_key(|(rate, _)| *rate).map(|(_, room)| room.clone())
    }

    /// Public rooms with people in them, most first.
    pub fn list(&self) -> Vec<RoomSummary> {
        let directory = self.directory.lock().unwrap();
        let shown = |r: &RoomHandle| {
            let listing = r.listing.lock().unwrap();
            let show = listing.public && listing.summary.humans > 0;
            show.then(|| listing.summary.clone())
        };
        let mut rooms: Vec<RoomSummary> = directory.rooms.values().filter_map(shown).collect();
        drop(directory);
        let full = |r: &RoomSummary| r.humans >= r.max_players;
        rooms.sort_by(|a, b| (full(a), b.humans, &a.code).cmp(&(full(b), a.humans, &b.code)));
        rooms.truncate(MAX_LISTED_ROOMS);
        rooms
    }

    /// The one room of a [`ServerConfig::house`]. It is not there before the host is.
    fn house(&self, guest: bool) -> Result<RoomHandle, Refusal> {
        let mut directory = self.directory.lock().unwrap();
        // One that has just closed may still be listed.
        match directory.rooms.values().find(|r| !r.commands.is_closed()) {
            Some(room) => Ok(room.clone()),
            None if directory.closed => Err(SHUTTING_DOWN),
            None if guest => Err(NOT_READY),
            None => Ok(self.open(&mut directory, true)),
        }
    }

    fn create(&self, private: bool, peer: Option<IpAddr>) -> Result<RoomHandle, Refusal> {
        let mut directory = self.directory.lock().unwrap();
        if directory.closed {
            return Err(SHUTTING_DOWN);
        }
        if !self.visitors.may_open_room(peer) {
            return Err((ErrorCode::ServerFull, "you have opened too many rooms, wait a minute"));
        }
        if directory.rooms.len() >= self.config.max_rooms && !directory.evict() {
            return Err(SERVER_FULL);
        }
        Ok(self.open(&mut directory, private))
    }

    fn open(&self, directory: &mut Directory, private: bool) -> RoomHandle {
        let code = loop {
            let code: String = (0..ROOM_CODE_LEN)
                .map(|_| CODE_ALPHABET[rand::random_range(0..CODE_ALPHABET.len())] as char)
                .collect();
            if !directory.rooms.contains_key(&code) {
                break code;
            }
        };
        let config = RoomConfig {
            code: code.clone(),
            private,
            owned: self.config.house,
            bot_fill: self.config.bot_fill,
            points_to_win: self.config.points_to_win,
            timing: self.config.timing.clone(),
            seed: rand::random(),
            ..Default::default()
        };
        let (commands, inbox) = mpsc::channel(1024);
        let room = Room::new(config);
        // Not vacant: somebody is on their way.
        let summary = room.summary();
        let listing = Listing { public: !private, vacant: None, missed: false, summary };
        let handle = RoomHandle { commands, listing: Arc::new(Mutex::new(listing)) };
        let task = RoomTask {
            code: code.clone(),
            room,
            house: self.config.house,
            doorman: self.doorman.clone(),
            clients: BTreeMap::new(),
            departed: BTreeMap::new(),
            sessions: 0,
            barred: vec![],
            request: None,
            visitors: self.visitors.clone(),
            trials: self.trials.clone(),
            commands: handle.commands.downgrade(),
            listing: handle.listing.clone(),
            vacant: None,
        };
        tracing::info!(room = %code, private, rooms = directory.rooms.len() + 1, "room opened");
        directory.rooms.insert(code.clone(), handle.clone());
        // The guard also covers a panicking room, which must not stay listed.
        let listing = handle.listing.clone();
        let unlist = Unlist { directory: self.directory.clone(), code, listing };
        tokio::spawn(async move {
            let _unlist = unlist;
            task.run(inbox).await;
        });
        handle
    }

    /// Tells everybody goodbye and refuses newcomers from now on.
    pub async fn close(&self) {
        let rooms: Vec<RoomHandle> = {
            let mut directory = self.directory.lock().unwrap();
            directory.closed = true;
            directory.rooms.values().cloned().collect()
        };
        for room in rooms {
            let _ = room.commands.send(Command::Close).await;
        }
    }
}

impl Directory {
    /// Closes a room nobody is in, to make room for another one: the one with the least to come back
    /// to, or else the one that has been empty for longest.
    fn evict(&mut self) -> bool {
        let vacant = |r: &RoomHandle| {
            let listing = r.listing.lock().unwrap();
            Some((listing.missed, listing.vacant?))
        };
        let candidates = self.rooms.iter().filter_map(|(code, r)| Some((vacant(r)?, code)));
        let Some((_, code)) = candidates.min() else { return false };
        let code = code.clone();
        // It ends when nobody can reach it any more.
        self.rooms.remove(&code);
        tracing::info!(room = %code, "room closed early to make room");
        true
    }
}

impl RoomHandle {
    fn code(&self) -> String {
        self.listing.lock().unwrap().summary.code.clone()
    }
}

/// Removes a room from the directory when dropped.
struct Unlist {
    directory: Arc<Mutex<Directory>>,
    code: String,
    listing: Arc<Mutex<Listing>>,
}

impl Drop for Unlist {
    fn drop(&mut self) {
        if std::thread::panicking() {
            tracing::error!(room = %self.code, "room crashed");
        }
        if let Ok(mut directory) = self.directory.lock() {
            // It may have been evicted, and its code used again.
            let listed = directory.rooms.get(&self.code);
            if listed.is_some_and(|r| Arc::ptr_eq(&r.listing, &self.listing)) {
                directory.rooms.remove(&self.code);
            }
            tracing::info!(room = %self.code, rooms = directory.rooms.len(), "room closed");
        }
    }
}

struct Client {
    session: u64,
    name: String,
    reliable: mpsc::Sender<Bytes>,
    snapshots: watch::Sender<Bytes>,
    farewell: Farewell,
    origin: Origin,
}

/// Settings that wait until their maps have been tried out.
struct Request {
    from: Sender,
    maps: Vec<MapDef>,
    /// `None` if the host has decided otherwise by now.
    settings: Option<Box<RoomSettings>>,
}

struct RoomTask {
    code: String,
    room: Room,
    /// See [`ServerConfig::house`].
    house: bool,
    doorman: Doorman,
    clients: BTreeMap<PlayerId, Client>,
    /// Where those have come from who are gone, but may still be voted out. No more than there are
    /// ids, which are used again.
    departed: BTreeMap<PlayerId, Origin>,
    /// How many there have been.
    sessions: u64,
    /// Where people came from who have been removed.
    barred: Vec<Bar>,
    /// Maps are being tried out for it.
    request: Option<Request>,
    visitors: Visitors,
    trials: Arc<Semaphore>,
    /// For the results.
    commands: mpsc::WeakSender<Command>,
    listing: Arc<Mutex<Listing>>,
    vacant: Option<Instant>,
}

fn refusal_for(why: JoinError) -> Refusal {
    match why {
        JoinError::Full => ROOM_FULL,
        JoinError::Barred => BARRED,
    }
}

impl RoomTask {
    async fn run(mut self, mut inbox: mpsc::Receiver<Command>) {
        let mut clock = tokio::time::interval(Duration::from_secs(1) / TICK_RATE);
        // After a hiccup, carry on from now rather than racing to catch up.
        clock.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let mut empty_ticks = 0;
        loop {
            tokio::select! {
                biased;
                _ = clock.tick() => {
                    // The host may watch their guests, also before there are any.
                    let watched = self.house && !self.clients.is_empty();
                    let empty = self.room.player_count() == 0 && !watched;
                    empty_ticks = if empty { empty_ticks + 1 } else { 0 };
                    let long = empty_ticks > EMPTY_ROOM_LINGER.as_secs() as u32 * TICK_RATE;
                    if long && !self.room.haunted() {
                        // Spectators, if any.
                        self.say_goodbye("everybody has left the room");
                        return;
                    }
                    self.room.tick();
                    self.deliver();
                }
                command = inbox.recv() => match command {
                    None => return,
                    Some(Command::Close) => {
                        self.say_goodbye("the server is shutting down");
                        return;
                    }
                    Some(command) => self.handle(command),
                }
            }
        }
    }

    fn say_goodbye(&self, message: &str) {
        let goodbye = ServerMsg::Error { code: ErrorCode::Closed, message: message.into() };
        let goodbye = Bytes::from(encode(&goodbye));
        for client in self.clients.values() {
            let _ = client.reliable.try_send(goodbye.clone());
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Join { guest, origin, reply } => {
                let back = guest.token.is_some_and(|token| self.room.knows(token));
                let refusal = if back { None } else { self.keeps_out(origin) };
                let result = match refusal {
                    Some(why) => Err(why),
                    None if origin.guest => self.room.admit(guest).map_err(refusal_for),
                    None => self.room.admit_owner(guest).map_err(refusal_for),
                };
                let result = result.map(|id| {
                    let (reliable, reliable_rx) = mpsc::channel(OUTBOX_CAPACITY);
                    let (snapshots, snapshots_rx) = watch::channel(Bytes::new());
                    let farewell = Farewell::default();
                    let entry = self.room.roster().find(|r| r.id == id);
                    let name = entry.map_or(String::new(), |r| r.name.clone());
                    let phase = self.room.phase().phase;
                    self.sessions += 1;
                    let session = self.sessions;
                    let shared = farewell.clone();
                    let client = Client {
                        session,
                        name: name.clone(),
                        reliable,
                        snapshots,
                        farewell: shared,
                        origin,
                    };
                    self.departed.remove(&id);
                    // Replacing a client closes its connection.
                    self.clients.insert(id, client);
                    let humans = self.clients.len();
                    let what = if back { "back" } else { "joined" };
                    tracing::info!(room = %self.code, id, %name, ?phase, humans, "{what}");
                    let me = Sender { id, session };
                    Joined { me, reliable: reliable_rx, snapshots: snapshots_rx, farewell }
                });
                // If the connection died while waiting, its channels are closed and the next
                // delivery removes the player again.
                let _ = reply.send(result);
            }
            Command::Vetted { result } => self.vetted(result),
            Command::Message { from, .. } | Command::Disconnected { from }
                if self.clients.get(&from.id).is_none_or(|c| c.session != from.session) => {}
            Command::Message { from, msg: ClientMsg::Leave } => self.remove(from.id, "left"),
            Command::Message { from, msg: ClientMsg::SetSettings(mut new) } => {
                // Or people could be voted out, by guests as well.
                new.public &= !self.house;
                self.vet(from, new);
            }
            Command::Message { from, msg: ClientMsg::Kick { target } }
                if self.room.host() == Some(from.id) && self.lives_here(target) =>
            {
                self.room.refuse(from.id, "nobody can be removed from their own computer");
            }
            Command::Message { from, msg } => self.pass_on(from, msg),
            Command::Disconnected { from } => self.remove(from.id, "disconnected"),
            Command::Close => {}
        }
        self.expel();
        self.publish();
    }

    /// Whether this is their own [`ServerConfig::house`].
    fn lives_here(&self, id: PlayerId) -> bool {
        // Or has their place here, while they are away.
        let away = || self.departed.get(&id);
        self.house
            && self.clients.get(&id).map(|c| &c.origin).or_else(away).is_some_and(|o| !o.guest)
    }

    /// Why somebody new from there cannot come in now, if so. This is not for those who prove that
    /// they are somebody else than the one who was removed, by coming back to their own place: an
    /// address may be that of a whole household. (The room itself does not take back the one who
    /// was removed.)
    fn keeps_out(&mut self, origin: Origin) -> Option<Refusal> {
        let now = Instant::now();
        self.barred.retain(|b| now < b.until);
        // Leaving during the vote, and coming back as somebody new, is no way to escape it.
        let suspect = self.room.vote_target().and_then(|id| self.departed.get(&id));
        let mut whom = self.barred.iter().map(|b| &b.whom).chain(suspect);
        let same = |whom: &Origin| whom.peer.is_some() && whom.peer == origin.peer;
        if whom.clone().any(same) {
            return Some(BARRED);
        }
        if origin.guest && !self.doorman.admits(origin.peer) {
            return Some(DOOR_SHUT);
        }
        if origin.guest && self.house {
            // Nor when the host has lost the connection for a moment, or their place might be
            // taken. The door is what keeps people out here.
            return self.room.host().is_none().then_some(NOT_READY);
        }
        // All it takes a guest to get another address is to enter the code again.
        whom.any(|whom| origin.guest && whom.guest).then_some(BARRED_ONLINE)
    }

    fn pass_on(&mut self, from: Sender, msg: ClientMsg) {
        let before = self.room.settings().bot_fill;
        let decides = matches!(msg, ClientMsg::SetBotFill(_)) && self.room.host() == Some(from.id);
        self.room.handle_msg(from.id, msg);
        // This is newer than what waits for its maps. Nothing else changes with such messages.
        let bot_fill = self.room.settings().bot_fill;
        if (decides || bot_fill != before)
            && let Some(settings) = self.request.as_mut().and_then(|r| r.settings.as_mut())
        {
            settings.bot_fill = bot_fill;
        }
    }

    /// Disconnects those whom the room has removed, and keeps them out.
    fn expel(&mut self) {
        let mut guest_removed = false;
        for (id, why) in self.room.take_removed() {
            let origin = if let Some(client) = self.clients.remove(&id) {
                tracing::info!(room = %self.code, id, name = %client.name, "removed: {why}");
                let _ = client.farewell.set((ErrorCode::Kicked, why));
                client.origin
            } else if let Some(origin) = self.departed.remove(&id) {
                tracing::info!(room = %self.code, id, "removed after they had left: {why}");
                origin
            } else {
                continue;
            };
            if origin.peer.is_some() {
                if self.barred.len() >= MAX_BARRED {
                    self.barred.remove(0);
                }
                let time = Duration::from_secs_f32(self.room.config().timing.ban);
                self.barred.push(Bar { whom: origin, until: Instant::now() + time });
            }
            guest_removed |= origin.guest;
        }
        if self.house && guest_removed {
            self.doorman.close_after_removal(self.guests());
            tracing::info!(room = %self.code, "nobody new can join until the host allows it");
        }
    }

    /// Where the guests come from who have a place here, even if they are not there at the moment.
    fn guests(&self) -> Vec<IpAddr> {
        let away = self.departed.iter().filter(|&(&id, _)| self.room.is_ghost(id));
        let origins = self.clients.values().map(|c| &c.origin).chain(away.map(|(_, o)| o));
        let guests: BTreeSet<IpAddr> = origins.filter(|o| o.guest).filter_map(|o| o.peer).collect();
        guests.into_iter().collect()
    }

    /// Has new maps tried out elsewhere, so that the room does not stand still meanwhile.
    fn vet(&mut self, from: Sender, new: Box<RoomSettings>) {
        if !self.room.accepts_settings(from.id, &new) {
            return;
        }
        let maps: Vec<MapDef> = self.room.unvetted_maps(&new).into_iter().cloned().collect();
        if maps.is_empty() {
            // Settings replace all earlier ones, also those that are still waiting.
            if let Some(request) = &mut self.request {
                request.settings = None;
            }
            return self.room.set_settings_vetted(from.id, *new);
        }
        if let Some(request) = &mut self.request {
            // Something else has changed since.
            if request.from == from && request.maps == maps {
                request.settings = Some(new);
                return;
            }
            return self.room.refuse(from.id, "still trying out the previous maps");
        }
        let peer = self.clients.get(&from.id).and_then(|c| c.origin.peer);
        if !self.visitors.may_bring_maps(peer, maps.len()) {
            return self.room.refuse(from.id, "too many new maps, wait a minute");
        }
        self.request = Some(Request { from, maps: maps.clone(), settings: Some(new) });
        let (visitors, trials) = (self.visitors.clone(), self.trials.clone());
        let commands = self.commands.clone();
        tokio::spawn(async move {
            let mut result = Ok(());
            for map in maps {
                // For each map anew, or a few long lists would hold up everybody else.
                let turn = visitors.turn(peer).await;
                let permit = trials.clone().acquire_owned().await;
                if commands.upgrade().is_none() {
                    return;
                }
                // The permits belong to the work, which goes on even if nobody waits for it.
                let trial = move || {
                    let _permits = (turn, permit);
                    validate_fully(&map).map_err(|e| map_problem(&map, &e))
                };
                let verdict = tokio::task::spawn_blocking(trial).await;
                result = verdict.unwrap_or_else(|_| Err("the maps cannot be tried out".into()));
                if result.is_err() {
                    break;
                }
            }
            if let Some(commands) = commands.upgrade() {
                let _ = commands.send(Command::Vetted { result }).await;
            }
        });
    }

    fn vetted(&mut self, result: Result<(), String>) {
        let Some(Request { from, settings: Some(settings), .. }) = self.request.take() else {
            return;
        };
        if self.clients.get(&from.id).is_none_or(|c| c.session != from.session) {
            return;
        }
        match result {
            Ok(()) => self.room.set_settings_vetted(from.id, *settings),
            Err(why) => self.room.refuse(from.id, &why),
        }
    }

    fn publish(&mut self) {
        self.vacant = self.clients.is_empty().then(|| self.vacant.unwrap_or_else(Instant::now));
        let listing = Listing {
            public: self.room.settings().public,
            vacant: self.vacant,
            missed: self.room.missed(),
            summary: self.room.summary(),
        };
        *self.listing.lock().unwrap() = listing;
        if self.house {
            self.doorman.seat(self.guests());
        }
    }

    fn remove(&mut self, id: PlayerId, why: &str) {
        if let Some(client) = self.clients.remove(&id) {
            self.room.leave(id);
            self.departed.insert(id, client.origin);
            let (name, humans) = (client.name, self.clients.len());
            tracing::info!(room = %self.code, id, %name, humans, "{why}");
        }
    }

    /// Hands outboxes and snapshots to the connections, dropping those that cannot keep up.
    fn deliver(&mut self) {
        for event in self.room.last_events() {
            if let GameEvent::MatchEnded { standings, teams, .. } = event {
                let winner = standings.first().map(|s| s.id);
                let team = teams.first().map(|t| t.team);
                tracing::info!(room = %self.code, winner, team, "match ended");
            }
        }
        self.expel();

        let mut lost = vec![];
        for (&id, client) in &self.clients {
            let mut messages = self.room.drain_outbox(id).into_iter();
            let failed = messages.find_map(|m| client.reliable.try_send(encode(&m).into()).err());
            if let Some(error) = failed {
                let slow = matches!(error, mpsc::error::TrySendError::Full(_));
                if slow {
                    let why = "your connection is too slow".into();
                    let _ = client.farewell.set((ErrorCode::Kicked, why));
                }
                lost.push((id, if slow { "too slow" } else { "disconnected" }));
                continue;
            }
            if self.room.snapshot_due() {
                let snapshot = ServerMsg::Snapshot(self.room.snapshot_for(id));
                client.snapshots.send_replace(encode(&snapshot).into());
            }
        }
        for (id, why) in lost {
            self.remove(id, why);
        }
        self.publish();
    }
}
