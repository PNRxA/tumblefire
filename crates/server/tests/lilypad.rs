//! Guests who really come through Lilypad, with a lilypad server on this computer.
//!
//! The clock is real here, as Lilypad has threads of its own. Nothing depends on how long anything
//! takes, though: everybody waits for what is to happen.

mod common;

use common::*;
use iroh_base::SecretKey;
use lilypad::{Config, Error, HostOptions, Hosting, JoinOptions, Joining, Lilypad};
use lilypad_server::Server;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader, Lines};
use tokio::net::{TcpListener, TcpSocket};
use tokio::process::{Child, ChildStdout, Command};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::timeout;
use tumblefire_core::protocol::*;
use tumblefire_server::headless::HeadlessClient;
use tumblefire_server::{Doorman, Entrance, ServerConfig, serve_on};

const LONG: Duration = Duration::from_secs(60);

async fn in_time<T>(what: &str, future: impl Future<Output = T>) -> T {
    timeout(LONG, future).await.unwrap_or_else(|_| panic!("still waiting for {what}"))
}

/// It needs a port that is free for both TCP and UDP.
async fn lilypad_server() -> Server {
    for _ in 0..20 {
        if let Ok(server) = lilypad_server_at("127.0.0.1:0", 5).await {
            return server;
        }
    }
    panic!("no port is free");
}

async fn lilypad_server_at(address: &str, key: u8) -> anyhow::Result<Server> {
    let key = SecretKey::from_bytes(&[key; 32]);
    Server::start(lilypad_server::Config::new(address.parse().unwrap(), key)).await
}

/// What the game of one person does, whether they host or join.
fn lily(server: &Server) -> Lilypad {
    let (server, game) = (server.address("127.0.0.1"), "tumblefire".into());
    Lilypad::new(Config { server, game, version: PROTOCOL_VERSION.to_string() }).unwrap()
}

/// Enters the code, as somebody who has never been here. Returns the URL to connect to.
async fn enter(server: &Server, code: &str) -> (Lilypad, Joining, String) {
    let lily = lily(server);
    let joining = lily.join(code, JoinOptions::default()).unwrap();
    in_time("the host", joining.connected()).await.unwrap();
    let url = joining.url().unwrap();
    (lily, joining, url)
}

/// A server that is online, in this process.
struct Host {
    /// For local people.
    own: String,
    /// That of the guests' listener, which only Lilypad should know.
    back_door: String,
    code: String,
    doorman: Doorman,
    hosting: Hosting,
    _lily: Lilypad,
    stop: oneshot::Sender<()>,
    server: JoinHandle<()>,
}

async fn host(server: &Server, settings: ServerConfig) -> Host {
    let lily = lily(server);
    let own = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let guests = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (own_at, guests_at) = (own.local_addr().unwrap(), guests.local_addr().unwrap());
    let peers = lily.peers();
    let trust_proxy = settings.trust_proxy;
    let entrances = vec![
        Entrance { trust_proxy, ..Entrance::open(own) },
        // Trust in a proxy would be a mistake here, and has no effect.
        Entrance { trust_proxy, ..Entrance::guests(guests, move |addr| peers.guest_ip(addr)) },
    ];
    let doorman = Doorman::default();
    let (stop, stopped) = oneshot::channel();
    let shutdown = async move { stopped.await.unwrap_or_default() };
    let server = tokio::spawn(serve_on(entrances, settings, doorman.clone(), shutdown));
    let hosting = lily.host(guests_at, HostOptions::default());
    let code = in_time("the code", hosting.online()).await.unwrap().to_string();
    let (own, back_door) = (format!("ws://{own_at}"), format!("ws://{guests_at}"));
    Host { own, back_door, code, doorman, hosting, _lily: lily, stop, server }
}

/// Required by Lilypad's guide: guests get no rights of the local player, and neither does anybody
/// who finds the port that is meant for Lilypad.
#[tokio::test(flavor = "multi_thread")]
async fn guests_are_limited_and_local_players_are_not() {
    let server = lilypad_server().await;
    let settings = ServerConfig {
        trust_proxy: true,
        max_connections_per_address: 3,
        bot_fill: 0,
        ..Default::default()
    };
    let host = host(&server, settings).await;
    let (_ana, _a, ana) = enter(&server, &host.code).await;
    let (_ben, _b, ben) = enter(&server, &host.code).await;
    let quick = || hello("G", RoomSelector::Quick);
    let mut inside = vec![];
    // One after the other: if they were counted together, the second would have no places left.
    for url in [&ana, &ben, &host.back_door] {
        for _ in 0..3 {
            // What they claim makes no difference, not even where everybody else is believed.
            inside.push(forwarded(url, "127.0.0.1", quick()).await.unwrap());
        }
        for claim in ["127.0.0.1", "192.168.1.2", "203.0.113.5"] {
            let refused = why(forwarded(url, claim, quick()).await);
            assert!(refused.contains("too many connections from your address"), "{refused}");
        }
        let refused = why(HeadlessClient::enter(url.as_str(), quick()).await);
        assert!(refused.contains("too many connections from your address"), "{refused}");
    }
    for _ in 0..5 {
        inside.push(HeadlessClient::enter(host.own.as_str(), quick()).await.unwrap());
        inside.push(forwarded(&host.own, "127.0.0.1", quick()).await.unwrap());
    }
}

/// From entering a code to the end of the game.
#[tokio::test(flavor = "multi_thread")]
async fn an_evening_at_somebodys_house() {
    let server = lilypad_server().await;
    let host = host(&server, ServerConfig { bot_fill: 0, ..ServerConfig::for_house() }).await;
    let mut me = join(&host.own, "Me").await;
    let room = me.welcome.room.code.clone();

    // Two on a couch, who know nothing but the code, and somebody else.
    let (_ana, ana_joining, ana) = enter(&server, &host.code).await;
    let (_ben, _ben_joining, ben) = enter(&server, &host.code).await;
    let mut left = join(&ana, "Left").await;
    let right = HeadlessClient::join(&ana, "Right", PRIVATE).await.unwrap();
    let mut friend = join(&ben, "Friend").await;
    for c in [&left, &right, &friend] {
        assert_eq!((&c.welcome.room.code, c.welcome.host), (&room, Some(me.welcome.you)));
    }
    // One of the couch loses the connection.
    let was = right.welcome.clone();
    drop(right);
    let right = come_back(&ana, &was).await.unwrap();
    assert_eq!(right.welcome.you, was.you);

    // The other has to go, and enters the same code again.
    me.send(&ClientMsg::Kick { target: left.welcome.you }).await.unwrap();
    wait_for_error(&mut left, ErrorCode::Kicked).await;
    assert!(!host.doorman.is_open());
    let refused = why(HeadlessClient::join(&ana, "Left", RoomSelector::Quick).await);
    assert!(refused.contains("Kicked"), "{refused}");
    let (_anew, _anew_joining, anew) = enter(&server, &host.code).await;
    assert_ne!(anew, ana);
    for rejoin in [None, Some(left.welcome.rejoin)] {
        let hello = Hello { rejoin, ..hello("Honest", RoomSelector::Quick) };
        let refused = why(HeadlessClient::enter(anew.as_str(), hello).await);
        assert!(refused.contains("nobody new can join"), "{refused}");
    }
    // The rest of the couch is still welcome.
    let was = right.welcome.clone();
    drop(right);
    let mut right = come_back(&ana, &was).await.unwrap();

    // The end: everybody hears of it before the connection goes.
    host.stop.send(()).unwrap();
    for c in [&mut right, &mut friend, &mut me] {
        assert!(wait_for_error(c, ErrorCode::Closed).await.contains("shutting down"));
    }
    drop((left, right, friend, me));
    in_time("the server", host.server).await.unwrap();
    drop(host.hosting);
    assert_eq!(in_time("the end", ana_joining.ended()).await, Error::HostGone);
}

// ---------------------------------------------------------------- the program

struct Program {
    child: Child,
    lines: Lines<BufReader<ChildStdout>>,
    log: String,
    url: String,
}

impl Program {
    /// Returns once the port is open.
    async fn start(args: &[&str], server: Option<&str>) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_tumblefire-server"));
        command.env_clear().env("NO_COLOR", "1").args(["--host", "127.0.0.1", "--port", "0"]);
        command.args(args).envs(server.map(|s| ("LILYPAD_SERVER", s)));
        // Windows needs some of them for sockets to work.
        command.envs(std::env::vars().filter(|(name, _)| name.eq_ignore_ascii_case("SystemRoot")));
        let mut child = command.stdout(Stdio::piped()).kill_on_drop(true).spawn().unwrap();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut program = Self { child, lines, log: String::new(), url: String::new() };
        program.url = program.said("listening on ").await;
        program
    }

    /// Waits for these words in the log, and returns the one after them.
    async fn said(&mut self, words: &str) -> String {
        let search = async {
            loop {
                let line = self.lines.next_line().await.unwrap();
                let line = line.unwrap_or_else(|| panic!("no \"{words}\" in\n{}", self.log));
                self.log += &format!("{line}\n");
                if let Some((_, rest)) = line.split_once(words) {
                    let next = rest.split([' ', ';']).next();
                    return next.unwrap_or_default().to_string();
                }
            }
        };
        in_time(words, search).await
    }
}

/// Whatever is wrong with Lilypad, the port works, and the log says what to do.
#[tokio::test(flavor = "multi_thread")]
async fn the_port_works_without_lilypad() {
    let server = lilypad_server().await;
    let good = server.address("127.0.0.1").to_string();
    let key = good.split_once('/').unwrap().1;
    // Nobody answers here, and nobody else can take the port.
    let nobody = TcpSocket::new_v4().unwrap();
    nobody.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let away = format!("{}/{key}", nobody.local_addr().unwrap());
    let dir = std::env::temp_dir().join(format!("tumblefire-no-key-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("lilypad.key");
    std::fs::write(&file, "secret nonsense").unwrap();
    let file = file.to_str().unwrap();

    let cases: [(&[&str], Option<&str>, Option<&str>); 7] = [
        (&[], None, None),
        (&[], Some(""), None),
        (&[], Some("  "), None),
        (&["--lilypad-server", "", "--lilypad-identity", ""], Some(&good), None),
        (&[], Some("lily example/secret nonsense"), Some("the address given is not one of")),
        (&["--lilypad-server", &away], None, Some("trying again: The online server can't be")),
        (&["--lilypad-identity", file], Some(&good), Some("the identity file")),
    ];
    for (args, address, complaint) in cases {
        let mut program = Program::start(args, address).await;
        if let Some(words) = complaint {
            program.said(words).await;
        }
        join(&program.url, "Me").await;
        program.said("joined").await;
        let log = &program.log;
        assert!(complaint.is_some() || !log.contains("code"), "{log}");
        assert!(!log.contains("secret") && !log.contains(key), "{log}");
        assert!(program.child.try_wait().unwrap().is_none());
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// Its address has both keys, as it should be before that happens.
#[tokio::test(flavor = "multi_thread")]
async fn the_lilypad_server_comes_back_with_another_key() {
    let server = lilypad_server().await;
    let place = server.local_addr().to_string();
    let next = SecretKey::from_bytes(&[6; 32]).public();
    let next = lilypad::wire::show_pin(next.as_bytes());
    let address = format!("{},{next}", server.address("127.0.0.1"));
    let mut program = Program::start(&[], Some(&address)).await;
    let before = program.said("people can join with the code ").await;
    let mut local = join(&program.url, "Local").await;
    server.shut_down().await;
    let again = async {
        loop {
            match lilypad_server_at(&place, 6).await {
                Ok(server) => return server,
                // The port may take a moment.
                Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
            }
        }
    };
    let server = in_time("the port", again).await;
    // Here nobody has written down whose it was, so it is another one, and the log has to say so.
    let after = program.said("people can join with the code ").await;
    assert_ne!(before, after);
    let (_lily, _joining, url) = enter(&server, &after).await;
    let guest = join(&url, "Guest").await;
    assert_eq!(guest.welcome.room.code, local.welcome.room.code);
    sync(&mut local, |_| false).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dedicated_server_keeps_its_code() {
    let server = lilypad_server().await;
    let address = server.address("127.0.0.1").to_string();
    let dir = std::env::temp_dir().join(format!("tumblefire-key-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let file = dir.join("deep/lilypad.key");
    let args = ["--lilypad-identity", file.to_str().unwrap(), "--max-connections-per-address", "2"];
    let mut codes = vec![];
    for _ in 0..2 {
        let mut program = Program::start(&args, Some(&address)).await;
        let code = program.said("people can join with the code ").await;
        let (_lily, joining, url) = enter(&server, &code).await;
        // The same rooms, with rooms to choose from as usual, and limits for the guest only.
        let mut guest = HeadlessClient::join(&url, "Guest", PRIVATE).await.unwrap();
        let room = RoomSelector::Code(guest.welcome.room.code.clone());
        let mut locals = vec![];
        for _ in 0..3 {
            let local = HeadlessClient::join(&program.url, "Local", room.clone()).await.unwrap();
            assert_eq!(local.welcome.room.code, guest.welcome.room.code);
            locals.push(local);
        }
        let _second = join(&url, "Second").await;
        let refused = why(HeadlessClient::join(&url, "Third", room).await);
        assert!(refused.contains("too many connections from your address"), "{refused}");

        #[cfg(unix)]
        {
            let id = program.child.id().unwrap().to_string();
            assert!(Command::new("kill").arg(id).status().await.unwrap().success());
            wait_for_error(&mut guest, ErrorCode::Closed).await;
            drop((guest, _second, locals));
            assert_eq!(in_time("the end", joining.ended()).await, Error::HostGone);
            assert!(in_time("the exit", program.child.wait()).await.unwrap().success());
        }
        #[cfg(not(unix))]
        {
            drop((guest, joining));
            program.child.kill().await.unwrap();
        }
        let key = std::fs::read_to_string(&file).unwrap();
        assert!(key.len() > 30 && !program.log.contains(key.trim()));
        codes.push(code);
    }
    assert_eq!(codes[0], codes[1]);

    // Without a file it is another one.
    let mut program = Program::start(&[], Some(&address)).await;
    assert_ne!(program.said("people can join with the code ").await, codes[0]);
    assert!(program.log.contains("it changes with every start"), "{}", program.log);
    std::fs::remove_dir_all(dir).unwrap();
}
