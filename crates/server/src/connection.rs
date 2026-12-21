use crate::rooms::{Command, Rooms, Seat};
use anyhow::{Context, bail};
use futures_util::{SinkExt, StreamExt};
use std::time::{Duration, Instant};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::{Bytes, Message, protocol::WebSocketConfig};
use tumblefire_core::protocol::*;

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
/// Clients send input continuously and pings otherwise, so silence means a dead link.
const IDLE_TIMEOUT: Duration = Duration::from_secs(15);
const SEND_TIMEOUT: Duration = Duration::from_secs(5);
/// Sustained message rate that counts as flooding. Normal clients send about 60 per second.
const MAX_MESSAGES_PER_SECOND: u32 = 400;

type Socket = WebSocketStream<TcpStream>;

pub async fn run(stream: TcpStream, rooms: &Rooms) -> anyhow::Result<()> {
    stream.set_nodelay(true)?;
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_CLIENT_MSG_BYTES))
        .max_frame_size(Some(MAX_CLIENT_MSG_BYTES));
    let accept = tokio_tungstenite::accept_async_with_config(stream, Some(config));
    let mut socket = timeout(HANDSHAKE_TIMEOUT, accept).await.context("handshake timeout")??;

    let first = timeout(HANDSHAKE_TIMEOUT, next_binary(&mut socket)).await;
    let Some(first) = first.context("no hello")?? else { return Ok(()) };
    let seat = match greet(&first, rooms).await {
        Ok(seat) => seat,
        Err((code, message)) => {
            reject(&mut socket, code, &message).await?;
            bail!("rejected: {message}");
        }
    };

    let (id, room) = (seat.id, seat.room.clone());
    let result = play(&mut socket, seat).await;
    let _ = room.send(Command::Disconnected { id }).await;
    result
}

async fn greet(first: &[u8], rooms: &Rooms) -> Result<Seat, (ErrorCode, String)> {
    match peek_hello_version(first) {
        Some(PROTOCOL_VERSION) => {}
        Some(theirs) => {
            let message = format!("server speaks protocol {PROTOCOL_VERSION}, client {theirs}");
            return Err((ErrorCode::VersionMismatch, message));
        }
        None => return Err((ErrorCode::BadMessage, "expected Hello".into())),
    }
    let Ok(ClientMsg::Hello(hello)) = decode(first) else {
        return Err((ErrorCode::BadMessage, "malformed Hello".into()));
    };
    rooms.join(hello).await.map_err(|code| {
        let message = match code {
            ErrorCode::RoomNotFound => "no room with that code",
            ErrorCode::RoomFull => "that room is full",
            _ => "the server is full",
        };
        (code, message.into())
    })
}

/// Relays between socket and room until either side is done.
async fn play(socket: &mut Socket, mut seat: Seat) -> anyhow::Result<()> {
    let mut window = (Instant::now(), 0);
    loop {
        tokio::select! {
            // Reliable first: events up to a snapshot's tick must not arrive after it.
            biased;
            message = seat.reliable.recv() => match message {
                Some(bytes) => send(socket, bytes).await?,
                None => {
                    let _ = timeout(SEND_TIMEOUT, socket.close(None)).await;
                    return Ok(());
                }
            },
            Ok(()) = seat.snapshots.changed() => {
                let bytes = seat.snapshots.borrow_and_update().clone();
                send(socket, bytes).await?;
            }
            incoming = timeout(IDLE_TIMEOUT, next_binary(socket)) => {
                let Some(bytes) = incoming.context("idle")?? else { return Ok(()) };
                let Ok(msg) = decode(&bytes) else {
                    reject(socket, ErrorCode::BadMessage, "undecodable message").await?;
                    bail!("undecodable message");
                };
                if window.0.elapsed() > Duration::from_secs(1) {
                    window = (Instant::now(), 0);
                }
                window.1 += 1;
                if window.1 > MAX_MESSAGES_PER_SECOND {
                    reject(socket, ErrorCode::Kicked, "too many messages").await?;
                    bail!("flooding");
                }
                let command = Command::Message { id: seat.id, msg };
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
