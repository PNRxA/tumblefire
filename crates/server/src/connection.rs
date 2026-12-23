use crate::limits::{Bucket, Place, identify};
use crate::rooms::{Command, Origin, Rooms, Seat};
use anyhow::{Context, bail};
use futures_util::{SinkExt, StreamExt};
use std::net::IpAddr;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::time::{Instant, sleep_until, timeout};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::handshake::server::{
    Callback, ErrorResponse, Request, Response,
};
use tokio_tungstenite::tungstenite::{Bytes, Message, protocol::WebSocketConfig};
use tumblefire_core::protocol::*;

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
/// Clients send input continuously and pings otherwise, so silence means a dead link.
const IDLE_TIMEOUT: Duration = Duration::from_secs(15);
const SEND_TIMEOUT: Duration = Duration::from_secs(5);
/// How long the other end has to hang up as well. Less than there is when shutting down.
const HANG_UP_TIMEOUT: Duration = Duration::from_secs(2);
/// Messages taken in meanwhile. More than a normal client sends in that time.
const LAST_MESSAGES: usize = 1000;
/// What exceeds this counts as flooding. Normal clients send about 60 per second, and all of them at
/// once after a stall, which can take almost as long as [`IDLE_TIMEOUT`].
const MESSAGES: Bucket = Bucket::new(400.0, 1200.0);
/// Pings and the like, each of which has to be answered.
const CONTROL_FRAMES: Bucket = Bucket::new(5.0, 30.0);
/// Unsent bytes per connection, on top of a message that is being sent. A peer that sends but does
/// not read would have us store the answers forever.
const MAX_UNSENT: usize = 256 * 1024 + 2 * MAX_SETTINGS_BYTES;
/// How long one can look at the list of rooms.
const BROWSE_TIMEOUT: Duration = Duration::from_secs(180);
const LISTS: Bucket = Bucket::new(1.0, 5.0);
/// Settings can be big, so they have an allowance of their own.
const SETTINGS: Bucket = Bucket::new(1.0, 5.0);
/// Everything but input frames has a much smaller allowance; what exceeds it is ignored.
const OTHER_MESSAGES: Bucket = Bucket::new(10.0, 30.0);

struct Socket {
    stream: WebSocketStream<TcpStream>,
    control_frames: Bucket,
}

/// Looks for the address a proxy has seen.
struct Forwarded<'a>(&'a mut Option<IpAddr>);

impl Callback for Forwarded<'_> {
    #[allow(clippy::result_large_err)] // not our choice
    fn on_request(self, request: &Request, response: Response) -> Result<Response, ErrorResponse> {
        // The last one is from the proxy; those before it are whatever the client claims.
        let header = request.headers().get_all("x-forwarded-for").iter().next_back();
        let last = header.and_then(|h| h.to_str().ok()?.rsplit(',').next()?.trim().parse().ok());
        *self.0 = last.or(*self.0);
        Ok(response)
    }
}

/// Who is at the other end, as far as the entrance knows.
#[derive(Clone, Copy)]
pub struct Arrival {
    pub ip: IpAddr,
    pub trust_proxy: bool,
    pub guest: bool,
}

pub async fn run(
    stream: TcpStream,
    arrival: Arrival,
    rooms: &Rooms,
    mut place: Place,
) -> anyhow::Result<()> {
    stream.set_nodelay(true)?;
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_SETTINGS_BYTES))
        .max_frame_size(Some(MAX_SETTINGS_BYTES))
        .max_write_buffer_size(MAX_UNSENT);
    let mut forwarded = Some(arrival.ip);
    let mut ignored = None;
    let callback = Forwarded(if arrival.trust_proxy { &mut forwarded } else { &mut ignored });
    let accept = tokio_tungstenite::accept_hdr_async_with_config(stream, callback, Some(config));
    let stream = tokio::select! {
        biased;
        _ = place.lost() => bail!("made way during the handshake"),
        accepted = timeout(HANDSHAKE_TIMEOUT, accept) => accepted.context("handshake timeout")??,
    };
    if !place.settle() {
        bail!("made way during the handshake");
    }
    let mut socket = Socket { stream, control_frames: CONTROL_FRAMES };
    let peer = forwarded.and_then(identify);
    let _visit = match peer {
        None => None,
        Some(ip) => match rooms.visitors.enter(ip, rooms.config().max_connections_per_address) {
            None => {
                let message = "too many connections from your address";
                explain(&mut socket, ErrorCode::ServerFull, message).await?;
                // Nothing counts this one for its address, so it must not keep a place from
                // others while it says goodbye.
                if let Some(_goodbye) = rooms.goodbyes.begin(ip) {
                    drop(place);
                    hang_up(&mut socket).await;
                }
                bail!(message);
            }
            visit => visit,
        },
    };

    let Some(first) = browse(&mut socket, rooms).await? else { return Ok(()) };
    let origin = Origin { peer, guest: arrival.guest };
    let seat = match greet(&first, origin, rooms).await {
        Ok(seat) => seat,
        Err((code, message)) => {
            reject(&mut socket, code, &message).await?;
            bail!("rejected: {message}");
        }
    };

    let (from, room) = (seat.me, seat.room.clone());
    let result = play(&mut socket, seat).await;
    let _ = room.send(Command::Disconnected { from }).await;
    hang_up(&mut socket).await;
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

async fn greet(first: &[u8], origin: Origin, rooms: &Rooms) -> Result<Seat, (ErrorCode, String)> {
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
    rooms.join(hello, origin).await.map_err(|(code, message)| (code, message.into()))
}

/// Relays between socket and room until either side is done. If it is ours, the other has been told
/// why.
async fn play(socket: &mut Socket, mut seat: Seat) -> anyhow::Result<()> {
    let mut all_messages = MESSAGES;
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
                        return explain(socket, *code, message).await;
                    }
                    return Ok(());
                }
            },
            Ok(()) = seat.snapshots.changed() => {
                let bytes = seat.snapshots.borrow_and_update().clone();
                send(socket, bytes).await?;
            }
            _ = sleep_until(heard + IDLE_TIMEOUT) => {
                explain(socket, ErrorCode::Kicked, "no sign of life").await?;
                bail!("idle");
            }
            incoming = next_binary(socket) => {
                let Some(bytes) = incoming? else { return Ok(()) };
                heard = Instant::now();
                let Ok(msg) = decode(&bytes) else {
                    explain(socket, ErrorCode::BadMessage, "undecodable message").await?;
                    bail!("undecodable message");
                };
                if !all_messages.take(heard) {
                    explain(socket, ErrorCode::Kicked, "too many messages").await?;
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
                    explain(socket, ErrorCode::BadMessage, "oversized message").await?;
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
    while let Some(message) = socket.stream.next().await {
        match message? {
            Message::Binary(bytes) => return Ok(Some(bytes)),
            Message::Close(_) => return Ok(None),
            Message::Text(_) => bail!("unexpected text frame"),
            _ if socket.control_frames.take(Instant::now()) => {}
            _ => bail!("flooding with pings"),
        }
    }
    Ok(None)
}

async fn send(socket: &mut Socket, bytes: Bytes) -> anyhow::Result<()> {
    timeout(SEND_TIMEOUT, socket.stream.send(Message::Binary(bytes)))
        .await
        .context("send timeout")??;
    Ok(())
}

async fn explain(socket: &mut Socket, code: ErrorCode, message: &str) -> anyhow::Result<()> {
    let error = ServerMsg::Error { code, message: message.into() };
    send(socket, encode(&error).into()).await
}

async fn reject(socket: &mut Socket, code: ErrorCode, message: &str) -> anyhow::Result<()> {
    explain(socket, code, message).await?;
    hang_up(socket).await;
    Ok(())
}

/// Closes the connection, and takes in what the other end has sent until it knows. Otherwise the
/// system would reset the connection, and our last words could be lost on their way. Through a
/// tunnel such as Lilypad's they often are.
async fn hang_up(socket: &mut Socket) {
    let both = async {
        let _ = socket.stream.close(None).await;
        for _ in 0..LAST_MESSAGES {
            let Some(Ok(_)) = socket.stream.next().await else { break };
        }
    };
    let _ = timeout(HANG_UP_TIMEOUT, both).await;
}
