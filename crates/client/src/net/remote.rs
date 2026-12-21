use super::{Backend, NetEvent};
use std::error::Error;
use std::io::ErrorKind;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use tumblefire_core::protocol::*;
use tungstenite::{Message, WebSocket, http::Uri};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// How long the thread waits for incoming data before looking at outgoing data again; the upper
/// bound on added input latency.
const READ_SLICE: Duration = Duration::from_millis(2);

/// A connection to a dedicated server, serviced by a background thread.
pub struct Remote {
    outgoing: Option<Sender<ClientMsg>>,
    incoming: Receiver<NetEvent>,
    thread: Option<JoinHandle<()>>,
    connected: bool,
}

impl Remote {
    /// Starts connecting to a `ws://host[:port]` URL. Failures surface as [`NetEvent::Closed`].
    pub fn connect(url: String, hello: Hello) -> Self {
        let (outgoing, from_game) = channel();
        let (to_game, incoming) = channel();
        let thread = thread::spawn(move || {
            let result = open(&url, hello).and_then(|ws| pump(ws, &from_game, &to_game));
            let reason = match result {
                Ok(()) => "connection closed".to_string(),
                Err(e) => e.to_string(),
            };
            let _ = to_game.send(NetEvent::Closed(reason));
        });
        Self { outgoing: Some(outgoing), incoming, thread: Some(thread), connected: false }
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
        let events: Vec<NetEvent> = self.incoming.try_iter().collect();
        self.connected |= !events.is_empty();
        events
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        self.send(ClientMsg::Leave);
        self.outgoing = None;
        // Let the goodbye out, but do not wait for a connection attempt.
        if let Some(thread) = self.thread.take().filter(|_| self.connected) {
            let _ = thread.join();
        }
    }
}

type Socket = WebSocket<TcpStream>;

fn open(url: &str, hello: Hello) -> Result<Socket, Box<dyn Error>> {
    let uri: Uri = url.parse()?;
    if uri.scheme_str() != Some("ws") {
        // wss would need one of tungstenite's TLS features and a TLS stream here.
        return Err("only ws:// addresses are supported".into());
    }
    let host = uri.host().ok_or("address has no host")?.trim_matches(['[', ']']);
    let port = uri.port_u16().unwrap_or(7777);
    let mut last_error = None;
    let stream = (host, port)
        .to_socket_addrs()?
        .find_map(|addr| {
            TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)
                .map_err(|e| last_error = Some(e))
                .ok()
        })
        .ok_or_else(|| match last_error {
            Some(e) => format!("cannot reach {host}:{port}: {e}"),
            None => format!("cannot resolve {host}"),
        })?;
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(CONNECT_TIMEOUT))?;
    stream.set_write_timeout(Some(CONNECT_TIMEOUT))?;
    let (mut ws, _) = tungstenite::client(uri, stream).map_err(|e| e.to_string())?;
    ws.send(Message::Binary(encode(&ClientMsg::Hello(hello)).into()))?;
    ws.get_ref().set_read_timeout(Some(READ_SLICE))?;
    Ok(ws)
}

fn pump(
    mut ws: Socket,
    from_game: &Receiver<ClientMsg>,
    to_game: &Sender<NetEvent>,
) -> Result<(), Box<dyn Error>> {
    loop {
        loop {
            match from_game.try_recv() {
                Ok(msg) => ws.write(Message::Binary(encode(&msg).into()))?,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    // The game let go of us.
                    let _ = ws.close(None);
                    let _ = ws.flush();
                    return Ok(());
                }
            }
        }
        ws.flush()?;
        match ws.read() {
            Ok(Message::Binary(bytes)) => {
                let _ = to_game.send(NetEvent::Message(decode(&bytes)?));
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(tungstenite::Error::ConnectionClosed) => return Ok(()),
            Err(e) => return Err(e.into()),
        }
    }
}
