//! Tumblefire dedicated server: websocket transport around [`tumblefire_core::room::Room`]s.
//!
//! * `connection` - one task per socket: handshake, then shovelling bytes both ways.
//! * `rooms` - the directory of rooms (join codes, quick play) and one task per room that owns
//!   the `Room`, runs its clock and talks to connections over channels.
//! * `limits` - what one connection, and one address, may ask for.
//! * [`headless`] - a minimal client for tests, bots and load generation.

mod connection;
pub mod headless;
mod limits;
mod rooms;

pub use rooms::ServerConfig;

use connection::Arrival;
use limits::Door;
use rooms::Rooms;
use std::future::{Future, poll_fn};
use std::net::{IpAddr, Ipv6Addr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::Poll;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};

/// How long connections get to say goodbye when shutting down.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(3);

/// Turns the address a connection comes from into the one that counts, for all limits and rights.
pub type Who = Arc<dyn Fn(SocketAddr) -> IpAddr + Send + Sync>;

/// Shared by all of whom [`Who`] says something that makes no sense for a guest. From a range that
/// exists nowhere.
const NOBODY: IpAddr = IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 3));

/// One of the ways into a server. All of them lead to the same rooms and share its limits.
pub struct Entrance {
    pub listener: TcpListener,
    pub who: Who,
    /// Believe a proxy that says who somebody is with `X-Forwarded-For`. Has no effect for guests,
    /// who can say whatever they like.
    pub trust_proxy: bool,
    /// People from far away, who arrive from this machine nevertheless because something like
    /// Lilypad brings them. They never get what people at this machine get.
    pub guests: bool,
}

impl Entrance {
    /// For people at this machine, in the local network, or anywhere if the port is open to them.
    pub fn open(listener: TcpListener) -> Self {
        Self { listener, who: Arc::new(|addr| addr.ip()), trust_proxy: false, guests: false }
    }

    /// For a listener of which only Lilypad is told, with `PeerTable::guest_ip` as `who`.
    pub fn guests(
        listener: TcpListener,
        who: impl Fn(SocketAddr) -> IpAddr + Send + Sync + 'static,
    ) -> Self {
        Self { listener, who: Arc::new(who), trust_proxy: false, guests: true }
    }

    fn arrival(&self, addr: SocketAddr) -> Arrival {
        let ip = (self.who)(addr);
        if self.guests {
            let ip = if limits::identify(ip).is_some() { ip } else { NOBODY };
            return Arrival { ip, trust_proxy: false, guest: true };
        }
        Arrival { ip, trust_proxy: self.trust_proxy, guest: false }
    }
}

/// Lets guests in, see [`Entrance::guests`], or only those who were in a room already and return
/// to it. Open in the beginning. Cheap to clone; all clones are the same door.
///
/// In a [`ServerConfig::house`] it closes by itself when a guest is removed: they could come back
/// as somebody new at once, and nothing would tell them from others.
#[derive(Clone, Default)]
pub struct Doorman(Arc<DoorState>);

#[derive(Default)]
struct DoorState {
    closed: AtomicBool,
    removal: Mutex<Option<Vec<IpAddr>>>,
}

impl Doorman {
    pub fn set_open(&self, open: bool) {
        self.0.closed.store(!open, Ordering::Relaxed);
    }

    pub fn is_open(&self) -> bool {
        !self.0.closed.load(Ordering::Relaxed)
    }

    /// Set when a guest is removed from a house: the addresses (as [`Entrance::who`] gave them, but
    /// only the first 64 bits of IPv6) of all guests who still have a place there, each once. That
    /// includes those who are gone but can return to theirs. Taken once; of several removals, only
    /// the last one counts.
    pub fn take_removal(&self) -> Option<Vec<IpAddr>> {
        self.0.removal.lock().unwrap().take()
    }

    /// A guest was removed, and these are left.
    fn close_after_removal(&self, left: Vec<IpAddr>) {
        self.set_open(false);
        *self.0.removal.lock().unwrap() = Some(left);
    }
}

/// Accepts connections forever.
pub async fn serve(listener: TcpListener, settings: ServerConfig) {
    serve_until(listener, settings, std::future::pending()).await;
}

/// Accepts connections until `shutdown` completes, then closes all rooms and returns once every
/// client has been told.
pub async fn serve_until(
    listener: TcpListener,
    settings: ServerConfig,
    shutdown: impl Future<Output = ()>,
) {
    let entrance = Entrance { trust_proxy: settings.trust_proxy, ..Entrance::open(listener) };
    serve_on(vec![entrance], settings, Doorman::default(), shutdown).await;
}

/// The general form of [`serve_until`]. When it returns, everybody has been told, so whatever
/// brings the guests can be stopped.
pub async fn serve_on(
    entrances: Vec<Entrance>,
    settings: ServerConfig,
    doorman: Doorman,
    shutdown: impl Future<Output = ()>,
) {
    let door = Door::default();
    let rooms = Arc::new(Rooms::new(settings, doorman));
    let mut connections = JoinSet::new();
    let mut turn = 0;
    tokio::pin!(shutdown);
    loop {
        let (entrance, accepted) = tokio::select! {
            _ = &mut shutdown => break,
            // Reap finished connections, or the set would only ever grow.
            Some(_) = connections.join_next() => continue,
            accepted = accept(&entrances, turn) => accepted,
        };
        turn = turn.wrapping_add(1);
        match accepted {
            Ok((stream, peer)) => {
                // At once, as Lilypad does not remember them forever. From here on, `peer` is
                // only for the log.
                let arrival = entrance.arrival(peer);
                let Some(place) = door.arrive(arrival.ip, arrival.trust_proxy, rooms.config())
                else {
                    tracing::warn!(%peer, "turned away: too many connections");
                    continue;
                };
                let rooms = rooms.clone();
                connections.spawn(async move {
                    tracing::debug!(%peer, "connected");
                    if let Err(e) = connection::run(stream, arrival, &rooms, place).await {
                        tracing::debug!(%peer, "connection ended: {e:#}");
                    }
                });
            }
            Err(e) => {
                // Typically out of file descriptors; back off instead of spinning.
                tracing::warn!("accept failed: {e}");
                sleep(Duration::from_millis(100)).await;
            }
        }
    }
    drop(entrances);
    tracing::info!(connections = connections.len(), "shutting down");
    rooms.close().await;
    let all_done = async { while connections.join_next().await.is_some() {} };
    if timeout(SHUTDOWN_GRACE, all_done).await.is_err() {
        tracing::warn!("some connections did not close in time");
    }
}

/// The next connection at any of the entrances. They take turns in being asked first, so that none
/// can keep the others waiting.
async fn accept(
    entrances: &[Entrance],
    turn: usize,
) -> (&Entrance, std::io::Result<(TcpStream, SocketAddr)>) {
    poll_fn(|cx| {
        for i in 0..entrances.len() {
            let entrance = &entrances[turn.wrapping_add(i) % entrances.len()];
            if let Poll::Ready(accepted) = entrance.listener.poll_accept(cx) {
                return Poll::Ready((entrance, accepted));
            }
        }
        Poll::Pending
    })
    .await
}
