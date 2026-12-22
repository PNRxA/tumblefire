use crate::rooms::{Command, Rooms, Seat};
use anyhow::{Context, bail};
use futures_util::{SinkExt, StreamExt};
use std::net::IpAddr;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::time::{Instant, sleep_until, timeout};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::{Bytes, Message, protocol::WebSocketConfig};
use tumblefire_core::protocol::*;

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
/// Clients send input continuously and pings otherwise, so silence means a dead link.
const IDLE_TIMEOUT: Duration = Duration::from_secs(15);
const SEND_TIMEOUT: Duration = Duration::from_secs(5);
/// Sustained message rate that counts as flooding. Normal clients send about 60 per second.
const MAX_MESSAGES_PER_SECOND: u32 = 400;
/// How long one can look at the list of rooms.
const BROWSE_TIMEOUT: Duration = Duration::from_secs(180);
const LISTS: Bucket = Bucket { per_second: 1.0, burst: 5.0, level: 5.0, at: None };
/// Settings can be big, so they have an allowance of their own.
const SETTINGS: Bucket = Bucket { per_second: 1.0, burst: 5.0, level: 5.0, at: None };
/// Everything but input frames has a much smaller allowance; what exceeds it is ignored.
const OTHER_MESSAGES: Bucket = Bucket { per_second: 10.0, burst: 30.0, level: 30.0, at: None };

type Socket = WebSocketStream<TcpStream>;

/// `peer`: the other side's address, if that says anything about who it is.
pub async fn run(stream: TcpStream, peer: Option<IpAddr>, rooms: &Rooms) -> anyhow::Result<()> {
    stream.set_nodelay(true)?;
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_SETTINGS_BYTES))
        .max_frame_size(Some(MAX_SETTINGS_BYTES));
    let accept = tokio_tungstenite::accept_async_with_config(stream, Some(config));
    let mut socket = timeout(HANDSHAKE_TIMEOUT, accept).await.context("handshake timeout")??;

    let Some(first) = browse(&mut socket, rooms).await? else { return Ok(()) };
    let seat = match greet(&first, peer, rooms).await {
        Ok(seat) => seat,
        Err((code, message)) => {
            reject(&mut socket, code, &message).await?;
            bail!("rejected: {message}");
        }
    };

    let (from, room) = (seat.me, seat.room.clone());
    let result = play(&mut socket, seat).await;
    let _ = room.send(Command::Disconnected { from }).await;
    result
}

/// Answers questions about rooms until something else is said, and returns that.
async fn browse(socket: &mut Socket, rooms: &Rooms) -> anyhow::Result<Option<Bytes>> {
    let (mut lists, start) = (LISTS, Instant::now());
    let mut patience = HANDSHAKE_TIMEOUT;
    loop {
        let message = timeout(patience, next_binary(socket)).await.context("no hello")??;
        let Some(bytes) = message else { return Ok(None) };
        if bytes.len() > MAX_CLIENT_MSG_BYTES {
            bail!("oversized message");
        }
        let Ok(ClientMsg::ListRooms { version }) = decode(&bytes) else {
            return Ok(Some(bytes));
        };
        if version != PROTOCOL_VERSION {
            reject(socket, ErrorCode::VersionMismatch, &versions(version)).await?;
            return Ok(None);
        }
        let now = Instant::now();
        if lists.take(now) {
            send(socket, encode(&ServerMsg::RoomList(rooms.list())).into()).await?;
        }
        patience = BROWSE_TIMEOUT.saturating_sub(now - start);
    }
}

fn versions(theirs: u16) -> String {
    format!("server speaks protocol {PROTOCOL_VERSION}, client {theirs}")
}

async fn greet(
    first: &[u8],
    peer: Option<IpAddr>,
    rooms: &Rooms,
) -> Result<Seat, (ErrorCode, String)> {
    match peek_hello_version(first) {
        Some(PROTOCOL_VERSION) => {}
        Some(theirs) => {
            return Err((ErrorCode::VersionMismatch, versions(theirs)));
        }
        None => return Err((ErrorCode::BadMessage, "expected Hello".into())),
    }
    let Ok(ClientMsg::Hello(hello)) = decode(first) else {
        return Err((ErrorCode::BadMessage, "malformed Hello".into()));
    };
    let watch = hello.spectate && hello.room == RoomSelector::Quick;
    rooms.join(hello, peer).await.map_err(|code| {
        let message = match code {
            ErrorCode::RoomNotFound if watch => "there is nothing to watch right now",
            ErrorCode::Kicked => "you were removed from that room not long ago",
            ErrorCode::RoomNotFound => "no room with that code",
            ErrorCode::RoomFull => "that room is full",
            ErrorCode::Closed => "the server is shutting down",
            _ => "the server is full",
        };
        (code, message.into())
    })
}

/// Token bucket.
struct Bucket {
    per_second: f32,
    burst: f32,
    level: f32,
    at: Option<Instant>,
}

impl Bucket {
    /// Whether one more message is within the allowance.
    fn take(&mut self, now: Instant) -> bool {
        let passed = self.at.map_or(0.0, |at| (now - at).as_secs_f32());
        self.at = Some(now);
        self.level = (self.level + passed * self.per_second).min(self.burst);
        let ok = self.level >= 1.0;
        self.level -= ok as u8 as f32;
        ok
    }
}

/// Relays between socket and room until either side is done.
async fn play(socket: &mut Socket, mut seat: Seat) -> anyhow::Result<()> {
    let mut all_messages = Bucket {
        per_second: MAX_MESSAGES_PER_SECOND as f32,
        burst: MAX_MESSAGES_PER_SECOND as f32,
        level: MAX_MESSAGES_PER_SECOND as f32,
        at: None,
    };
    let (mut other_messages, mut settings) = (OTHER_MESSAGES, SETTINGS);
    let mut heard = Instant::now();
    loop {
        tokio::select! {
            // Reliable first: events up to a snapshot's tick must not arrive after it.
            biased;
            message = seat.reliable.recv() => match message {
                Some(bytes) => send(socket, bytes).await?,
                None => {
                    if let Some((code, message)) = seat.farewell.get() {
                        return reject(socket, *code, message).await;
                    }
                    let _ = timeout(SEND_TIMEOUT, socket.close(None)).await;
                    return Ok(());
                }
            },
            Ok(()) = seat.snapshots.changed() => {
                let bytes = seat.snapshots.borrow_and_update().clone();
                send(socket, bytes).await?;
            }
            _ = sleep_until(heard + IDLE_TIMEOUT) => {
                reject(socket, ErrorCode::Kicked, "no sign of life").await?;
                bail!("idle");
            }
            incoming = next_binary(socket) => {
                let Some(bytes) = incoming? else { return Ok(()) };
                heard = Instant::now();
                let Ok(msg) = decode(&bytes) else {
                    reject(socket, ErrorCode::BadMessage, "undecodable message").await?;
                    bail!("undecodable message");
                };
                if !all_messages.take(heard) {
                    reject(socket, ErrorCode::Kicked, "too many messages").await?;
                    bail!("flooding");
                }
                if let ClientMsg::SetSettings(_) = msg {
                    if !settings.take(heard) {
                        let code = ErrorCode::BadRequest;
                        let message = "not so fast, please".into();
                        send(socket, encode(&ServerMsg::Error { code, message }).into()).await?;
                        continue;
                    }
                } else if bytes.len() > MAX_CLIENT_MSG_BYTES {
                    reject(socket, ErrorCode::BadMessage, "oversized message").await?;
                    bail!("oversized message");
                }
                let limited = !matches!(
                    msg,
                    ClientMsg::Input(_) | ClientMsg::Leave | ClientMsg::SetSettings(_)
                );
                if limited && !other_messages.take(heard) {
                    continue;
                }
                let command = Command::Message { from: seat.me, msg };
                seat.room.send(command).await.context("room closed")?;
            }
        }
    }
}

/// Next binary message; `None` once the peer has closed. Pings are answered by the library.
async fn next_binary(socket: &mut Socket) -> anyhow::Result<Option<Bytes>> {
    while let Some(message) = socket.next().await {
        match message? {
            Message::Binary(bytes) => return Ok(Some(bytes)),
            Message::Close(_) => return Ok(None),
            Message::Text(_) => bail!("unexpected text frame"),
            _ => {}
        }
    }
    Ok(None)
}

async fn send(socket: &mut Socket, bytes: Bytes) -> anyhow::Result<()> {
    timeout(SEND_TIMEOUT, socket.send(Message::Binary(bytes))).await.context("send timeout")??;
    Ok(())
}

async fn reject(socket: &mut Socket, code: ErrorCode, message: &str) -> anyhow::Result<()> {
    let error = ServerMsg::Error { code, message: message.into() };
    send(socket, encode(&error).into()).await?;
    let _ = timeout(SEND_TIMEOUT, socket.close(None)).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bucket_refills() {
        let mut bucket = Bucket { per_second: 10.0, burst: 5.0, level: 5.0, at: None };
        let start = Instant::now();
        assert_eq!((0..20).filter(|_| bucket.take(start)).count(), 5);
        let later = start + Duration::from_millis(210);
        assert_eq!((0..20).filter(|_| bucket.take(later)).count(), 2);
        let much_later = start + Duration::from_secs(60);
        assert_eq!((0..20).filter(|_| bucket.take(much_later)).count(), 5);
    }
}
