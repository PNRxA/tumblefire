use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::MissedTickBehavior;
use tokio_tungstenite::tungstenite::Bytes;
use tumblefire_core::protocol::*;
use tumblefire_core::room::{JoinError, Room, RoomConfig};
use tumblefire_core::{MAX_PLAYERS, TICK_RATE};

/// How long a room outlives its last human, so that a reconnect finds it again.
const EMPTY_ROOM_LINGER: Duration = Duration::from_secs(15);
/// Reliable messages a client may lag behind before it is dropped (several seconds' worth).
const OUTBOX_CAPACITY: usize = 512;
/// No vowels, so codes do not spell words, and nothing easily confused.
const CODE_ALPHABET: &[u8] = b"BCDFGHJKLMNPQRSTVWXZ";

#[derive(Clone, Copy, Debug)]
pub struct RoomSettings {
    pub bot_fill: u8,
    pub max_rooms: usize,
}

impl Default for RoomSettings {
    fn default() -> Self {
        Self { bot_fill: 4, max_rooms: 200 }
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
}

pub enum Command {
    Join { name: String, look: PlayerLook, reply: oneshot::Sender<Result<Joined, JoinError>> },
    Message { id: PlayerId, msg: ClientMsg },
    Disconnected { id: PlayerId },
}

pub struct Joined {
    id: PlayerId,
    reliable: mpsc::Receiver<Bytes>,
    snapshots: watch::Receiver<Bytes>,
}

#[derive(Clone)]
struct RoomHandle {
    commands: mpsc::Sender<Command>,
    humans: Arc<AtomicUsize>,
    private: bool,
}

type Directory = Arc<Mutex<HashMap<String, RoomHandle>>>;

pub struct Rooms {
    settings: RoomSettings,
    directory: Directory,
}

impl Rooms {
    pub fn new(settings: RoomSettings) -> Self {
        Self { settings, directory: Directory::default() }
    }

    /// Finds or creates the room a player asked for and seats them in it.
    pub async fn join(&self, hello: Hello) -> Result<Seat, ErrorCode> {
        // A room can fill up or close between choosing and joining it, so quick play retries.
        for _ in 0..8 {
            let room = match &hello.room {
                RoomSelector::Quick => match self.fullest_open_room() {
                    Some(room) => room,
                    None => self.create(false)?,
                },
                RoomSelector::Code(code) => {
                    let code = code.trim().to_ascii_uppercase();
                    let directory = self.directory.lock().unwrap();
                    directory.get(&code).cloned().ok_or(ErrorCode::RoomNotFound)?
                }
                RoomSelector::Create { private } => self.create(*private)?,
            };
            let (reply, response) = oneshot::channel();
            let join = Command::Join { name: hello.name.clone(), look: hello.look, reply };
            if room.commands.send(join).await.is_err() {
                continue;
            }
            match response.await {
                Ok(Ok(Joined { id, reliable, snapshots })) => {
                    return Ok(Seat { id, room: room.commands, reliable, snapshots });
                }
                Ok(Err(JoinError::Full)) if hello.room == RoomSelector::Quick => continue,
                Ok(Err(JoinError::Full)) => return Err(ErrorCode::RoomFull),
                Err(_) => continue,
            }
        }
        Err(ErrorCode::ServerFull)
    }

    fn fullest_open_room(&self) -> Option<RoomHandle> {
        let directory = self.directory.lock().unwrap();
        let humans = |r: &RoomHandle| r.humans.load(Ordering::Relaxed);
        directory
            .values()
            .filter(|r| !r.private && humans(r) < MAX_PLAYERS)
            .max_by_key(|r| humans(r))
            .cloned()
    }

    fn create(&self, private: bool) -> Result<RoomHandle, ErrorCode> {
        let mut directory = self.directory.lock().unwrap();
        if directory.len() >= self.settings.max_rooms {
            return Err(ErrorCode::ServerFull);
        }
        let code = loop {
            let code: String = (0..ROOM_CODE_LEN)
                .map(|_| CODE_ALPHABET[rand::random_range(0..CODE_ALPHABET.len())] as char)
                .collect();
            if !directory.contains_key(&code) {
                break code;
            }
        };
        let config = RoomConfig {
            code: code.clone(),
            private,
            bot_fill: self.settings.bot_fill,
            seed: rand::random(),
            ..Default::default()
        };
        let (commands, inbox) = mpsc::channel(1024);
        let handle = RoomHandle { commands, humans: Arc::default(), private };
        let task = RoomTask {
            room: Room::new(config),
            clients: BTreeMap::new(),
            humans: handle.humans.clone(),
        };
        tracing::info!(%code, private, "room opened");
        directory.insert(code.clone(), handle.clone());
        // The guard also covers a panicking room, which must not stay listed.
        let unlist = Unlist { directory: self.directory.clone(), code };
        tokio::spawn(async move {
            let _unlist = unlist;
            task.run(inbox).await;
        });
        Ok(handle)
    }
}

/// Removes a room from the directory when dropped.
struct Unlist {
    directory: Directory,
    code: String,
}

impl Drop for Unlist {
    fn drop(&mut self) {
        tracing::info!(code = %self.code, "room closed");
        self.directory.lock().unwrap().remove(&self.code);
    }
}

struct Client {
    reliable: mpsc::Sender<Bytes>,
    snapshots: watch::Sender<Bytes>,
}

struct RoomTask {
    room: Room,
    clients: BTreeMap<PlayerId, Client>,
    humans: Arc<AtomicUsize>,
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
                    Some(command) => self.handle(command),
                    None => return,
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
                    self.clients.insert(id, Client { reliable, snapshots });
                    Joined { id, reliable: reliable_rx, snapshots: snapshots_rx }
                });
                // If the connection died while waiting, its channels are closed and the next
                // delivery removes the player again.
                let _ = reply.send(result);
            }
            Command::Message { id, msg } => {
                let leaving = msg == ClientMsg::Leave;
                self.room.handle_msg(id, msg);
                if leaving {
                    self.clients.remove(&id);
                }
            }
            Command::Disconnected { id } => self.remove(id),
        }
        self.humans.store(self.clients.len(), Ordering::Relaxed);
    }

    fn remove(&mut self, id: PlayerId) {
        // The id may already belong to nobody (after Leave), but never to somebody else: ids are
        // not reused until 255 others have joined.
        if self.clients.remove(&id).is_some() {
            self.room.leave(id);
        }
        self.humans.store(self.clients.len(), Ordering::Relaxed);
    }

    /// Hands outboxes and snapshots to the connections, dropping those that cannot keep up.
    fn deliver(&mut self) {
        let mut lost = vec![];
        for (&id, client) in &self.clients {
            let messages = self.room.drain_outbox(id);
            if messages.iter().any(|m| client.reliable.try_send(encode(m).into()).is_err()) {
                lost.push(id);
                continue;
            }
            if self.room.snapshot_due() {
                let snapshot = ServerMsg::Snapshot(self.room.snapshot_for(id));
                client.snapshots.send_replace(encode(&snapshot).into());
            }
        }
        for id in lost {
            tracing::info!(id, "client lost or too slow");
            self.remove(id);
        }
    }
}
