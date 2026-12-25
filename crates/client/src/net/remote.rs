use super::{Backend, NetEvent, stay};
use std::error::Error;
use std::io::{self, ErrorKind};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tumblefire_core::protocol::*;
use tungstenite::protocol::WebSocketConfig;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Connector, HandshakeError, Message, WebSocket, http::Uri};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// How long the thread waits for incoming data before looking at outgoing data again; the upper
/// bound on added input latency.
const READ_SLICE: Duration = Duration::from_millis(2);
/// Snapshots arrive all the time, so this much silence means the connection is gone.
const SILENCE_LIMIT: Duration = Duration::from_secs(8);
/// How long the server gets to finish its sentence when we leave.
const GOODBYE_LIMIT: Duration = Duration::from_secs(1);
const PING_INTERVAL: Duration = Duration::from_secs(1);
const DEFAULT_PORT: u16 = 7777;
/// The largest thing a server has to say is a welcome with the settings, which may have eight maps
/// in them, and takes about a fifth of this.
const MAX_SERVER_MSG_BYTES: usize = 512 * 1024;

/// A connection to a dedicated server, serviced by a background thread. Nothing here blocks the
/// caller, not even dropping it.
pub struct Remote {
    outgoing: Option<Sender<ClientMsg>>,
    incoming: Receiver<NetEvent>,
    thread: Option<JoinHandle<()>>,
    /// Nobody wants this connection any more. One that is still being made must not say `Hello`:
    /// that might take the player out of a room they have entered by another one since.
    cancelled: Arc<AtomicBool>,
}

impl Remote {
    /// Starts connecting to a `ws://host[:port]` or `wss://host[:port]` URL. Failures surface as
    /// [`NetEvent::Closed`].
    pub fn connect(url: String, hello: Hello) -> Self {
        Self::connect_with(url, hello, tls_config(bundled_roots()))
    }

    fn connect_with(url: String, hello: Hello, tls: Arc<rustls::ClientConfig>) -> Self {
        let (outgoing, from_game) = channel();
        let (to_game, incoming) = channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let flag = cancelled.clone();
        let thread = stay::spawn(move || {
            let hello = ClientMsg::Hello(hello);
            let result =
                open(&url, &hello, tls, &flag).and_then(|ws| pump(ws, &from_game, &to_game));
            let reason = match result {
                Ok(()) => "the server closed the connection".to_string(),
                Err(e) => e.to_string(),
            };
            let _ = to_game.send(NetEvent::Closed(reason));
        });
        Self { outgoing: Some(outgoing), incoming, thread: Some(thread), cancelled }
    }

    /// The thread sends what is queued, then notices that nobody is listening, and ends.
    fn hang_up(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
        if let Some(outgoing) = self.outgoing.take() {
            let _ = outgoing.send(ClientMsg::Leave);
        }
    }
}

impl Backend for Remote {
    fn send(&mut self, msg: ClientMsg) {
        if let Some(outgoing) = &self.outgoing {
            // An error means the thread is gone, which `poll` reports.
            let _ = outgoing.send(msg);
        }
    }

    fn poll(&mut self, _dt: f64) -> Vec<NetEvent> {
        self.incoming.try_iter().collect()
    }

    fn shut_down(&mut self) {
        self.hang_up();
        let deadline = Instant::now() + Duration::from_millis(150);
        while self.thread.as_ref().is_some_and(|t| !t.is_finished()) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(1));
        }
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        self.hang_up();
    }
}

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

fn bundled_roots() -> rustls::RootCertStore {
    webpki_roots::TLS_SERVER_ROOTS.iter().cloned().collect()
}

/// Named explicitly, so that no process-wide default needs installing. The alternative, aws-lc,
/// would add post-quantum key exchange but is much harder to cross-compile.
#[allow(deprecated)]
fn crypto_provider() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

fn tls_config(roots: rustls::RootCertStore) -> Arc<rustls::ClientConfig> {
    let provider = Arc::new(crypto_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("ring supports the default versions")
        .with_root_certificates(roots)
        .with_no_client_auth();
    Arc::new(config)
}

/// Connects and says the first thing.
fn open(
    url: &str,
    first: &ClientMsg,
    tls: Arc<rustls::ClientConfig>,
    cancelled: &AtomicBool,
) -> Result<Socket, Box<dyn Error>> {
    let wanted = || match cancelled.load(Ordering::Relaxed) {
        true => Err("cancelled"),
        false => Ok(()),
    };
    let bad = || format!("\"{url}\" is not a server address. It should look like ws://host:7777");
    let uri: Uri = url.parse().map_err(|_| bad())?;
    let default_port = match uri.scheme_str() {
        Some("ws") => DEFAULT_PORT,
        Some("wss") => 443,
        _ => return Err(bad().into()),
    };
    let host = uri.host().filter(|h| !h.is_empty()).ok_or_else(bad)?.trim_matches(['[', ']']);
    let port = uri.port_u16().unwrap_or(default_port);
    let addrs = (host, port).to_socket_addrs().map_err(|_| format!("cannot find {host}"))?;

    let mut error = format!("cannot find {host}");
    let mut stream = None;
    for addr in addrs {
        wanted()?;
        match TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
            Ok(s) => {
                stream = Some(s);
                break;
            }
            Err(e) => error = format!("cannot reach {host}:{port} ({})", plain(&e)),
        }
    }
    let stream = stream.ok_or(error)?;
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(CONNECT_TIMEOUT))?;
    stream.set_write_timeout(Some(CONNECT_TIMEOUT))?;

    let connector = Some(Connector::Rustls(tls));
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_SERVER_MSG_BYTES))
        .max_frame_size(Some(MAX_SERVER_MSG_BYTES));
    let result = tungstenite::client_tls_with_config(uri.clone(), stream, Some(config), connector);
    let (mut ws, _) = result.map_err(|e| match e {
        HandshakeError::Interrupted(_) => format!("{host}:{port} did not answer in time"),
        HandshakeError::Failure(tungstenite::Error::Tls(e)) => {
            format!("no secure connection to {host} ({e})")
        }
        // What rustls has to say comes wrapped like this.
        HandshakeError::Failure(tungstenite::Error::Io(e))
            if e.kind() == ErrorKind::InvalidData =>
        {
            format!("no secure connection to {host} ({e})")
        }
        HandshakeError::Failure(tungstenite::Error::Io(e)) => {
            format!("{host}:{port} did not answer ({})", plain(&e))
        }
        HandshakeError::Failure(_) => {
            format!("whatever runs at {host}:{port} is not a Tumblefire server")
        }
    })?;
    wanted()?;
    ws.send(Message::Binary(encode(first).into()))?;
    let tcp = match ws.get_ref() {
        MaybeTlsStream::Plain(s) => s,
        MaybeTlsStream::Rustls(s) => s.get_ref(),
        _ => unreachable!("no other TLS library is enabled"),
    };
    tcp.set_read_timeout(Some(READ_SLICE))?;
    Ok(ws)
}

fn pump(
    mut ws: Socket,
    from_game: &Receiver<ClientMsg>,
    to_game: &Sender<NetEvent>,
) -> Result<(), Box<dyn Error>> {
    // Pinging happens here rather than in the game, whose frame rate would distort the result.
    let start = Instant::now();
    let millis = || start.elapsed().as_secs_f32() * 1000.0;
    let mut next_ping = start;
    let mut last_heard = start;
    loop {
        if Instant::now() >= next_ping {
            next_ping = Instant::now() + PING_INTERVAL;
            let ping = ClientMsg::Ping { time: millis() as u32 };
            ws.write(Message::Binary(encode(&ping).into())).map_err(describe)?;
        }
        loop {
            match from_game.try_recv() {
                Ok(msg) => {
                    let data = Message::Binary(encode(&msg).into());
                    ws.write(data).map_err(describe)?;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    // The game let go of us.
                    let _ = ws.close(None);
                    let _ = ws.flush();
                    // Hanging up on somebody who is still talking resets the connection, and then
                    // our goodbye may never be read.
                    let enough = Instant::now() + GOODBYE_LIMIT;
                    while Instant::now() < enough {
                        match ws.read() {
                            Err(tungstenite::Error::Io(e))
                                if matches!(
                                    e.kind(),
                                    ErrorKind::WouldBlock | ErrorKind::TimedOut
                                ) => {}
                            Err(_) => break,
                            Ok(_) => {}
                        }
                    }
                    return Ok(());
                }
            }
        }
        ws.flush().map_err(describe)?;
        match ws.read() {
            Ok(message) => {
                last_heard = Instant::now();
                if let Message::Binary(bytes) = message {
                    let msg = decode(&bytes)
                        .map_err(|_| "the server sent something this version cannot read")?;
                    let event = match msg {
                        ServerMsg::Pong { time, .. } => {
                            NetEvent::Latency((millis() - time as f32).max(0.0))
                        }
                        msg => NetEvent::Message(msg),
                    };
                    let _ = to_game.send(event);
                }
            }
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
            {
                if last_heard.elapsed() > SILENCE_LIMIT {
                    return Err("the server stopped responding".into());
                }
            }
            Err(tungstenite::Error::ConnectionClosed) => return Ok(()),
            Err(e) => return Err(describe(e).into()),
        }
    }
}

/// What to say if [`ServerMsg::is_sane`] says no.
pub const NONSENSE: &str = "the server sent something that makes no sense";

/// How long to wait for the list of rooms.
const LIST_TIMEOUT: Duration = Duration::from_secs(5);

/// Asks a server for its public rooms, on a connection of its own that is kept open between
/// questions. Nothing here blocks the caller.
pub struct RoomLister {
    questions: Sender<()>,
    answers: Receiver<Result<Vec<RoomSummary>, String>>,
    cancelled: Arc<AtomicBool>,
}

impl RoomLister {
    pub fn new(url: String) -> Self {
        let (questions, asked) = channel::<()>();
        let (answer, answers) = channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let flag = cancelled.clone();
        stay::spawn(move || {
            let tls = tls_config(bundled_roots());
            let mut ws = None;
            while asked.recv().is_ok() {
                // The server hangs up on those who only look for too long.
                let reused = ws.is_some();
                let mut result = list_rooms(&url, &mut ws, &tls, &flag);
                if result.is_err() && reused {
                    ws = None;
                    result = list_rooms(&url, &mut ws, &tls, &flag);
                }
                if result.is_err() {
                    ws = None;
                }
                if answer.send(result.map_err(|e| e.to_string())).is_err() {
                    break;
                }
            }
            if let Some(mut ws) = ws {
                let _ = ws.close(None);
                let _ = ws.flush();
            }
        });
        Self { questions, answers, cancelled }
    }
    pub fn ask(&self) {
        let _ = self.questions.send(());
    }
    /// The newest answer since the last time.
    pub fn answer(&self) -> Option<Result<Vec<RoomSummary>, String>> {
        self.answers.try_iter().last()
    }
}

impl Drop for RoomLister {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

fn list_rooms(
    url: &str,
    ws: &mut Option<Socket>,
    tls: &Arc<rustls::ClientConfig>,
    cancelled: &AtomicBool,
) -> Result<Vec<RoomSummary>, Box<dyn Error>> {
    let question = ClientMsg::ListRooms { version: PROTOCOL_VERSION };
    let ws = match ws {
        Some(ws) => {
            ws.send(Message::Binary(encode(&question).into())).map_err(describe)?;
            ws
        }
        None => ws.insert(open(url, &question, tls.clone(), cancelled)?),
    };
    let deadline = Instant::now() + LIST_TIMEOUT;
    while Instant::now() < deadline && !cancelled.load(Ordering::Relaxed) {
        match ws.read() {
            Ok(Message::Binary(bytes)) => match decode::<ServerMsg>(&bytes) {
                Ok(msg) if !msg.is_sane() => return Err(NONSENSE.into()),
                Ok(ServerMsg::RoomList(rooms)) => return Ok(rooms),
                Ok(ServerMsg::Error { code: ErrorCode::VersionMismatch, .. }) => {
                    return Err("this server runs a different version of Tumblefire".into());
                }
                Ok(ServerMsg::Error { message, .. }) => return Err(message.into()),
                Ok(_) => {}
                Err(_) => return Err("the server sent something this version cannot read".into()),
            },
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(e) => return Err(describe(e).into()),
        }
    }
    Err("the server did not answer in time".into())
}

/// For errors after the connection was up.
fn describe(e: tungstenite::Error) -> String {
    use tungstenite::error::ProtocolError;
    match e {
        tungstenite::Error::Io(e) => format!("connection lost ({})", plain(&e)),
        tungstenite::Error::Protocol(ProtocolError::ResetWithoutClosingHandshake) => {
            "the connection to the server was lost".into()
        }
        e => format!("connection lost: {e}"),
    }
}

/// Without the "(os error 111)".
fn plain(e: &io::Error) -> String {
    match e.kind() {
        ErrorKind::ConnectionRefused => "nothing is listening there".into(),
        ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted | ErrorKind::BrokenPipe => {
            "the other side hung up".into()
        }
        ErrorKind::TimedOut | ErrorKind::WouldBlock => "timed out".into(),
        ErrorKind::HostUnreachable | ErrorKind::NetworkUnreachable => "no route to it".into(),
        ErrorKind::UnexpectedEof => "the other side hung up".into(),
        _ => e.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn hello() -> Hello {
        Hello {
            version: PROTOCOL_VERSION,
            name: "Ada".into(),
            look: PlayerLook::default(),
            room: RoomSelector::Quick,
            rejoin: None,
            spectate: false,
        }
    }

    fn wait(remote: &mut Remote) -> NetEvent {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Ok(e) = remote.incoming.try_recv() {
                return e;
            }
            assert!(Instant::now() < deadline, "nothing happened");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn failure(url: &str) -> String {
        match wait(&mut Remote::connect(url.into(), hello())) {
            NetEvent::Closed(reason) => reason,
            NetEvent::Latency(_) => panic!("connected"),
            NetEvent::Message(m) => panic!("{m:?}"),
        }
    }

    /// Accepts one connection, answers `Hello` with an error carrying the version, then a ping,
    /// and expects a goodbye.
    fn serve(stream: impl io::Read + io::Write) {
        let mut ws = tungstenite::accept(stream).map_err(|_| "handshake").unwrap();
        let hello = ws.read().unwrap().into_data();
        let version = peek_hello_version(&hello).unwrap();
        let answer = ServerMsg::Error { code: ErrorCode::BadRequest, message: version.to_string() };
        ws.send(Message::Binary(encode(&answer).into())).unwrap();
        let ping = decode::<ClientMsg>(&ws.read().unwrap().into_data()).unwrap();
        let ClientMsg::Ping { time } = ping else { panic!("{ping:?}") };
        let pong = ServerMsg::Pong { time, tick: 7 };
        ws.send(Message::Binary(encode(&pong).into())).unwrap();
        assert_eq!(decode::<ClientMsg>(&ws.read().unwrap().into_data()), Ok(ClientMsg::Leave));
    }

    /// One question on each of two connections, as the first one is closed after an answer.
    #[test]
    fn lists_rooms() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            for code in ["AAAA", "BBBB"] {
                let mut ws = tungstenite::accept(listener.accept().unwrap().0).unwrap();
                let asked = decode::<ClientMsg>(&ws.read().unwrap().into_data());
                assert_eq!(asked, Ok(ClientMsg::ListRooms { version: PROTOCOL_VERSION }));
                let rooms = vec![RoomSummary { code: code.into(), ..Default::default() }];
                let list = ServerMsg::RoomList(rooms);
                ws.send(Message::Binary(encode(&list).into())).unwrap();
            }
        });
        let lister = RoomLister::new(url);
        for code in ["AAAA", "BBBB"] {
            lister.ask();
            let answer = lister.answers.recv_timeout(Duration::from_secs(10)).unwrap().unwrap();
            assert_eq!(answer[0].code, code);
        }
        server.join().unwrap();
        lister.ask();
        assert!(lister.answers.recv_timeout(Duration::from_secs(10)).unwrap().is_err());
    }

    #[test]
    fn failures_read_well() {
        assert!(failure("example.com").contains("not a server address"));
        assert!(failure("http://a").contains("not a server address"));
        assert!(failure("ws://nowhere.invalid").contains("cannot find nowhere.invalid"));
        let free = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let refused = failure(&format!("ws://127.0.0.1:{free}"));
        assert!(refused.contains("nothing is listening there"), "{refused}");
    }

    #[test]
    fn talks_and_says_goodbye() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let server = thread::spawn(move || serve(listener.accept().unwrap().0));
        let start = Instant::now();
        let mut remote = Remote::connect(url, hello());
        assert!(matches!(
            wait(&mut remote),
            NetEvent::Message(ServerMsg::Error { message, .. })
                if message == PROTOCOL_VERSION.to_string()
        ));
        let NetEvent::Latency(ms) = wait(&mut remote) else { panic!("no latency") };
        // However slow this machine is. The ping carries whole milliseconds.
        let most = start.elapsed().as_secs_f32() * 1000.0 + 1.0;
        assert!((0.0..=most).contains(&ms), "{ms} of {most} ms");
        drop(remote);
        server.join().unwrap();
    }

    /// Neither is worth waiting for, or keeping.
    #[test]
    fn servers_cannot_send_too_much() {
        let long = |n| ServerMsg::Error { code: ErrorCode::BadRequest, message: "x".repeat(n) };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            for n in [MAX_SERVER_MSG_BYTES - 100, MAX_SERVER_MSG_BYTES + 1] {
                let mut ws = tungstenite::accept(listener.accept().unwrap().0).unwrap();
                ws.read().unwrap();
                // Whoever has had enough does not wait for the end of it.
                let _ = ws.send(Message::Binary(encode(&long(n)).into()));
                while ws.read().is_ok() {}
            }
            // The list of rooms, too, is only as long as it can be.
            let mut ws = tungstenite::accept(listener.accept().unwrap().0).unwrap();
            ws.read().unwrap();
            let list = ServerMsg::RoomList(vec![RoomSummary::default(); 9 * MAX_LISTED_ROOMS]);
            ws.send(Message::Binary(encode(&list).into())).unwrap();
        });
        let mut remote = Remote::connect(url.clone(), hello());
        assert!(matches!(wait(&mut remote), NetEvent::Message(ServerMsg::Error { .. })));
        drop(remote);
        let reason = failure(&url);
        assert!(reason.contains("connection lost"), "{reason}");
        let lister = RoomLister::new(url);
        lister.ask();
        let answer = lister.answers.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(answer, Err(NONSENSE.to_string()));
        server.join().unwrap();
    }

    #[test]
    fn a_cancelled_attempt_does_not_say_hello() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let remote = Remote::connect(url, hello());
        // The connection is there, but the server is slow to answer.
        let stream = listener.accept().unwrap().0;
        drop(remote);
        let mut ws = tungstenite::accept(stream).map_err(|_| "handshake").unwrap();
        assert!(ws.read().is_err());
    }

    /// For a server at `localhost`, and for clients who trust it.
    fn certified() -> (Arc<rustls::ServerConfig>, Arc<rustls::ClientConfig>) {
        let issued = rcgen::generate_simple_self_signed(["localhost".to_string()]).unwrap();
        let cert = issued.cert.der().clone();
        let key = rustls::pki_types::PrivatePkcs8KeyDer::from(issued.signing_key.serialize_der());
        let provider = Arc::new(crypto_provider());
        let config = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![cert.clone()], key.into())
            .unwrap();
        let mut roots = rustls::RootCertStore::empty();
        roots.add(cert).unwrap();
        (Arc::new(config), tls_config(roots))
    }

    #[test]
    fn talks_over_tls_and_checks_certificates() {
        let (config, trusting) = certified();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("wss://localhost:{}", listener.local_addr().unwrap().port());
        let server = thread::spawn(move || {
            let accept = || {
                let tls = rustls::ServerConnection::new(config.clone()).unwrap();
                rustls::StreamOwned::new(tls, listener.accept().unwrap().0)
            };
            // The first client does not trust us.
            assert!(tungstenite::accept(accept()).is_err());
            serve(accept());
        });

        let reason = failure(&url);
        assert!(reason.contains("no secure connection"), "{reason}");

        let mut remote = Remote::connect_with(url, hello(), trusting);
        assert!(matches!(wait(&mut remote), NetEvent::Message(ServerMsg::Error { .. })));
        assert!(matches!(wait(&mut remote), NetEvent::Latency(_)));
        drop(remote);
        server.join().unwrap();
    }

    /// The server asks for a lot of answers, and is gone before it could have got the second one.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_secure_server_may_go_away() {
        use io::Write;
        const TEST: &str = "net::remote::tests::a_secure_server_may_go_away";
        stay::hangups::as_in_godot(TEST, || {
            let (config, trusting) = certified();
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("wss://localhost:{}", listener.local_addr().unwrap().port());
            let mut remote = Remote::connect_with(url, hello(), trusting);
            let tcp = listener.accept().unwrap().0;
            let tls = rustls::ServerConnection::new(config).unwrap();
            let mut ws = tungstenite::accept(rustls::StreamOwned::new(tls, tcp))
                .map_err(|_| "handshake")
                .unwrap();
            ws.read().unwrap();
            let rustls::StreamOwned { conn, sock } = ws.get_mut();
            // Pings without content, which fit into one packet, as far as TLS is concerned.
            conn.writer().write_all(&[0x89, 0].repeat(8000)).unwrap();
            let mut last = vec![];
            conn.write_tls(&mut last).unwrap();
            sock.write_all(&last).unwrap();
            sock.shutdown(std::net::Shutdown::Write).unwrap();
            drop(ws);
            let NetEvent::Closed(reason) = wait(&mut remote) else { panic!("still there") };
            assert!(reason.contains("the other side hung up"), "{reason}");
        });
    }
}
