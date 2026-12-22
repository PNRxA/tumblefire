use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::MissedTickBehavior;
use tokio_tungstenite::tungstenite::Bytes;
use tumblefire_core::protocol::*;
use tumblefire_core::room::{JoinError, Room, RoomConfig, Timing};
use tumblefire_core::{MAX_PLAYERS, TICK_RATE};

/// How long a room outlives its last human, so that a reconnect finds it again.
const EMPTY_ROOM_LINGER: Duration = Duration::from_secs(15);
/// Reliable messages a client may lag behind before it is dropped (several seconds' worth).
const OUTBOX_CAPACITY: usize = 512;
/// No vowels, so codes do not spell words, and nothing easily confused.
const CODE_ALPHABET: &[u8] = b"BCDFGHJKLMNPQRSTVWXZ";

#[derive(Clone, Debug)]
pub struct RoomSettings {
    /// Bots top new rooms up to this many players; the host of a room can change it.
    pub bot_fill: u8,
    pub points_to_win: u8,
    pub max_rooms: usize,
    /// Sockets, including those that have not joined a room yet.
    pub max_connections: usize,
    pub timing: Timing,
}

impl Default for RoomSettings {
    fn default() -> Self {
        let RoomConfig { bot_fill, points_to_win, timing, .. } = RoomConfig::default();
        Self { bot_fill, points_to_win, max_rooms: 200, max_connections: 2000, timing }
    }
}

/// A connection's end of its membership in a room.
pub struct Seat {
    pub id: PlayerId,
    pub room: mpsc::Sender<Command>,
    /// Encoded messages that must all arrive, in order. Closed when the room removes the player.
    pub reliable: mpsc::Receiver<Bytes>,
    /// Newest encoded snapshot; slow connections skip the ones in between.
    pub snapshots: watch::Receiver<Bytes>,
    /// Set when the player was removed for not keeping up.
    pub too_slow: Arc<AtomicBool>,
}

pub enum Command {
    Join {
        name: String,
        look: PlayerLook,
        reply: oneshot::Sender<Result<Joined, JoinError>>,
    },
    Message {
        id: PlayerId,
        msg: ClientMsg,
    },
    Disconnected {
        id: PlayerId,
    },
    /// The server is going down.
    Close,
}

pub struct Joined {
    id: PlayerId,
    reliable: mpsc::Receiver<Bytes>,
    snapshots: watch::Receiver<Bytes>,
    too_slow: Arc<AtomicBool>,
}

/// What matchmaking needs to know about a running room.
#[derive(Default)]
struct Status {
    humans: AtomicUsize,
    /// The match will be decided soon, so this is not the best time to join.
    late: AtomicBool,
}

#[derive(Clone)]
struct RoomHandle {
    commands: mpsc::Sender<Command>,
    status: Arc<Status>,
    private: bool,
}

#[derive(Default)]
struct Directory {
    rooms: HashMap<String, RoomHandle>,
    closed: bool,
}

pub struct Rooms {
    settings: RoomSettings,
    directory: Arc<Mutex<Directory>>,
}

impl Rooms {
    pub fn new(settings: RoomSettings) -> Self {
        Self { settings, directory: Default::default() }
    }

    /// Finds or creates the room a player asked for and seats them in it.
    pub async fn join(&self, hello: Hello) -> Result<Seat, ErrorCode> {
        // A room can fill up or close between choosing and joining it, so quick play retries.
        for _ in 0..8 {
            let room = match &hello.room {
                RoomSelector::Quick => match self.best_open_room() {
                    Some(room) => room,
                    None => self.create(false)?,
                },
                RoomSelector::Code(code) => {
                    let code = code.trim().to_ascii_uppercase();
                    let directory = self.directory.lock().unwrap();
                    directory.rooms.get(&code).cloned().ok_or(ErrorCode::RoomNotFound)?
                }
                RoomSelector::Create { private } => self.create(*private)?,
            };
            let (reply, response) = oneshot::channel();
            let join = Command::Join { name: hello.name.clone(), look: hello.look, reply };
            if room.commands.send(join).await.is_err() {
                continue;
            }
            match response.await {
                Ok(Ok(Joined { id, reliable, snapshots, too_slow })) => {
                    return Ok(Seat { id, room: room.commands, reliable, snapshots, too_slow });
                }
                Ok(Err(JoinError::Full)) if hello.room == RoomSelector::Quick => continue,
                Ok(Err(JoinError::Full)) => return Err(ErrorCode::RoomFull),
                Err(_) => continue,
            }
        }
        // A room by code that kept closing is gone; otherwise we are overrun.
        match hello.room {
            RoomSelector::Code(_) => Err(ErrorCode::RoomNotFound),
            _ => Err(ErrorCode::ServerFull),
        }
    }

    /// The fullest public room with a free slot. Rooms where the match is about to be decided
    /// are second choice, but still better than an empty one: people want company.
    fn best_open_room(&self) -> Option<RoomHandle> {
        let directory = self.directory.lock().unwrap();
        let rank = |r: &&RoomHandle| {
            let humans = r.status.humans.load(Ordering::Relaxed);
            (humans > 0, !r.status.late.load(Ordering::Relaxed), humans)
        };
        let open = |r: &&RoomHandle| !r.private && rank(r).2 < MAX_PLAYERS;
        directory.rooms.values().filter(open).max_by_key(rank).cloned()
    }

    fn create(&self, private: bool) -> Result<RoomHandle, ErrorCode> {
        let mut directory = self.directory.lock().unwrap();
        if directory.closed {
            return Err(ErrorCode::Closed);
        }
        if directory.rooms.len() >= self.settings.max_rooms {
            return Err(ErrorCode::ServerFull);
        }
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
            bot_fill: self.settings.bot_fill,
            points_to_win: self.settings.points_to_win,
            timing: self.settings.timing.clone(),
            seed: rand::random(),
            ..Default::default()
        };
        let (commands, inbox) = mpsc::channel(1024);
        let handle = RoomHandle { commands, status: Arc::default(), private };
        let task = RoomTask {
            code: code.clone(),
            room: Room::new(config),
            clients: BTreeMap::new(),
            status: handle.status.clone(),
        };
        tracing::info!(room = %code, private, rooms = directory.rooms.len() + 1, "room opened");
        directory.rooms.insert(code.clone(), handle.clone());
        // The guard also covers a panicking room, which must not stay listed.
        let unlist = Unlist { directory: self.directory.clone(), code };
        tokio::spawn(async move {
            let _unlist = unlist;
            task.run(inbox).await;
        });
        Ok(handle)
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

/// Removes a room from the directory when dropped.
struct Unlist {
    directory: Arc<Mutex<Directory>>,
    code: String,
}

impl Drop for Unlist {
    fn drop(&mut self) {
        if std::thread::panicking() {
            tracing::error!(room = %self.code, "room crashed");
        }
        if let Ok(mut directory) = self.directory.lock() {
            directory.rooms.remove(&self.code);
            tracing::info!(room = %self.code, rooms = directory.rooms.len(), "room closed");
        }
    }
}

struct Client {
    name: String,
    reliable: mpsc::Sender<Bytes>,
    snapshots: watch::Sender<Bytes>,
    too_slow: Arc<AtomicBool>,
}

struct RoomTask {
    code: String,
    room: Room,
    clients: BTreeMap<PlayerId, Client>,
    status: Arc<Status>,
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
                    if self.clients.is_empty() {
                        empty_ticks += 1;
                        if empty_ticks > EMPTY_ROOM_LINGER.as_secs() as u32 * TICK_RATE {
                            return;
                        }
                    } else {
                        empty_ticks = 0;
                        self.room.tick();
                        self.deliver();
                    }
                }
                command = inbox.recv() => match command {
                    None => return,
                    Some(Command::Close) => {
                        let message = "the server is shutting down".into();
                        let goodbye = ServerMsg::Error { code: ErrorCode::Closed, message };
                        let goodbye = Bytes::from(encode(&goodbye));
                        for client in self.clients.values() {
                            let _ = client.reliable.try_send(goodbye.clone());
                        }
                        return;
                    }
                    Some(command) => self.handle(command),
                }
            }
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Join { name, look, reply } => {
                let result = self.room.join(&name, look).map(|id| {
                    let (reliable, reliable_rx) = mpsc::channel(OUTBOX_CAPACITY);
                    let (snapshots, snapshots_rx) = watch::channel(Bytes::new());
                    let too_slow = Arc::new(AtomicBool::new(false));
                    let entry = self.room.roster().find(|r| r.id == id);
                    let name = entry.map_or(String::new(), |r| r.name.clone());
                    let phase = self.room.phase().phase;
                    let humans = self.clients.len() + 1;
                    tracing::info!(room = %self.code, id, %name, ?phase, humans, "joined");
                    let client = Client { name, reliable, snapshots, too_slow: too_slow.clone() };
                    self.clients.insert(id, client);
                    Joined { id, reliable: reliable_rx, snapshots: snapshots_rx, too_slow }
                });
                // If the connection died while waiting, its channels are closed and the next
                // delivery removes the player again.
                let _ = reply.send(result);
            }
            Command::Message { id, msg: ClientMsg::Leave } => self.remove(id, "left"),
            Command::Message { id, msg } => self.room.handle_msg(id, msg),
            Command::Disconnected { id } => self.remove(id, "disconnected"),
            Command::Close => {}
        }
        self.status.humans.store(self.clients.len(), Ordering::Relaxed);
    }

    fn remove(&mut self, id: PlayerId, why: &str) {
        // The id may already belong to nobody (after Leave), but never to somebody else: ids are
        // not reused until 255 others have joined.
        if let Some(client) = self.clients.remove(&id) {
            self.room.leave(id);
            let (name, humans) = (client.name, self.clients.len());
            tracing::info!(room = %self.code, id, %name, humans, "{why}");
        }
    }

    /// Hands outboxes and snapshots to the connections, dropping those that cannot keep up.
    fn deliver(&mut self) {
        for event in self.room.last_events() {
            if let GameEvent::MatchEnded { standings } = event {
                tracing::info!(room = %self.code, winner = standings[0].id, "match ended");
            }
        }
        let late = self.room.match_nearly_over();
        self.status.late.store(late, Ordering::Relaxed);

        let mut lost = vec![];
        for (&id, client) in &self.clients {
            let mut messages = self.room.drain_outbox(id).into_iter();
            let failed = messages.find_map(|m| client.reliable.try_send(encode(&m).into()).err());
            if let Some(error) = failed {
                let slow = matches!(error, mpsc::error::TrySendError::Full(_));
                client.too_slow.store(slow, Ordering::Relaxed);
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
        self.status.humans.store(self.clients.len(), Ordering::Relaxed);
    }
}
