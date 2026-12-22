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

use rooms::Rooms;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};

/// How long connections get to say goodbye when shutting down.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(3);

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
                connections.spawn(async move {
                    let _slot = slot;
                    tracing::debug!(%peer, "connected");
                    if let Err(e) = connection::run(stream, peer.ip(), &rooms).await {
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
