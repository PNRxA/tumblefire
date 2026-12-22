//! Tumblefire dedicated server: websocket transport around [`tumblefire_core::room::Room`]s.
//!
//! * `connection` - one task per socket: handshake, then shovelling bytes both ways.
//! * `rooms` - the directory of rooms (join codes, quick play) and one task per room that owns
//!   the `Room`, runs its clock and talks to connections over channels.
//! * [`headless`] - a minimal client for tests, bots and load generation.

mod connection;
pub mod headless;
mod rooms;

pub use rooms::ServerConfig;

use rooms::Rooms;
use std::future::Future;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};

/// How long connections get to say goodbye when shutting down.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(3);

/// The address, if it is likely to be somebody's own. Those of this machine and of the local network
/// may just as well be a proxy's, or belong to a whole living room.
fn identify(ip: IpAddr) -> Option<IpAddr> {
    let ip = ip.to_canonical();
    let local = match ip {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => v6.is_loopback() || v6.is_unique_local() || v6.is_unicast_link_local(),
    };
    (!local).then_some(ip)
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
    let slots = Arc::new(Semaphore::new(settings.max_connections));
    let rooms = Arc::new(Rooms::new(settings));
    let mut connections = JoinSet::new();
    tokio::pin!(shutdown);
    loop {
        let accepted = tokio::select! {
            _ = &mut shutdown => break,
            // Reap finished connections, or the set would only ever grow.
            Some(_) = connections.join_next() => continue,
            accepted = listener.accept() => accepted,
        };
        match accepted {
            Ok((stream, peer)) => {
                let Ok(slot) = slots.clone().try_acquire_owned() else {
                    tracing::warn!(%peer, "turned away: too many connections");
                    continue;
                };
                let rooms = rooms.clone();
                let who = identify(peer.ip());
                connections.spawn(async move {
                    let _slot = slot;
                    tracing::debug!(%peer, "connected");
                    if let Err(e) = connection::run(stream, who, &rooms).await {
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
    drop(listener);
    tracing::info!(connections = connections.len(), "shutting down");
    rooms.close().await;
    let all_done = async { while connections.join_next().await.is_some() {} };
    if timeout(SHUTDOWN_GRACE, all_done).await.is_err() {
        tracing::warn!("some connections did not close in time");
    }
}
