//! Tumblefire dedicated server: websocket transport around [`tumblefire_core::room::Room`]s.
//!
//! * `connection` - one task per socket: handshake, then shovelling bytes both ways.
//! * `rooms` - the directory of rooms (join codes, quick play) and one task per room that owns
//!   the `Room`, runs its clock and talks to connections over channels.
//! * [`headless`] - a minimal client for tests, bots and load generation.

mod connection;
pub mod headless;
mod rooms;

pub use rooms::RoomSettings;

use rooms::Rooms;
use std::sync::Arc;
use tokio::net::TcpListener;

/// Accepts connections forever.
pub async fn serve(listener: TcpListener, settings: RoomSettings) {
    let rooms = Arc::new(Rooms::new(settings));
    loop {
        match listener.accept().await {
            Ok((stream, peer)) => {
                let rooms = rooms.clone();
                tokio::spawn(async move {
                    tracing::debug!(%peer, "connected");
                    if let Err(e) = connection::run(stream, &rooms).await {
                        tracing::debug!(%peer, "connection ended: {e:#}");
                    }
                });
            }
            Err(e) => {
                // Typically out of file descriptors; back off instead of spinning.
                tracing::warn!("accept failed: {e}");
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
        }
    }
}
