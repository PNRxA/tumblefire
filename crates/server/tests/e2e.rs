//! A real server on a real socket.
//!
//! Except for the first test, the clock is not real: it stands still while anybody has something to
//! do, and jumps to the next deadline when nobody has. So it makes no difference how busy the
//! machine is, and nobody has to wait.

use futures_util::SinkExt;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{Instant, interval, timeout};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tumblefire_core::bots::{Autopilot, BotLevel};
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;
use tumblefire_core::room::Timing;
use tumblefire_server::headless::HeadlessClient;
use tumblefire_server::{ServerConfig, serve, serve_until};

async fn start_server() -> String {
    start_server_with(ServerConfig { bot_fill: 0, ..Default::default() }).await
}

async fn start_server_with(settings: ServerConfig) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    tokio::spawn(serve(listener, settings));
    url
}

/// Like the real client, shows signs of life meanwhile. The server lets go of those who say nothing
/// for 15 seconds, which can be less than it takes until something happens in a match.
async fn wait_for<T>(
    client: &mut HeadlessClient,
    mut pick: impl FnMut(&ServerMsg) -> Option<T>,
) -> T {
    let mut last_words = None;
    let search = async {
        let mut alive = interval(Duration::from_secs(2));
        loop {
            tokio::select! {
                msg = client.recv() => {
                    let msg = msg.unwrap_or_else(|e| panic!("{e}, after {last_words:?}"));
                    if let Some(found) = pick(&msg) {
                        return found;
                    }
                    if let ServerMsg::Error { .. } = msg {
                        last_words = Some(msg);
                    }
                }
                // If that fails, the other branch says why.
                _ = alive.tick() => drop(client.send(&ClientMsg::Ping { time: 0 }).await),
            }
        }
    };
    timeout(Duration::from_secs(60), search).await.expect("message never came")
}

/// Stays connected and does nothing.
async fn stay(mut client: HeadlessClient) {
    let mut alive = interval(Duration::from_secs(2));
    loop {
        tokio::select! {
            msg = client.recv() => if msg.is_err() { return },
            _ = alive.tick() => drop(client.send(&ClientMsg::Ping { time: 0 }).await),
        }
    }
}

fn event(msg: &ServerMsg, matches: impl Fn(&GameEvent) -> bool) -> Option<()> {
    let ServerMsg::Events(batch) = msg else { return None };
    batch.events.iter().any(matches).then_some(())
}

#[tokio::test]
async fn two_players_share_a_room() {
    let url = start_server().await;
    let mut a = HeadlessClient::join(&url, "A", RoomSelector::Quick).await.unwrap();
    assert!(!a.welcome.map.def.statics.is_empty());
    let mut b = HeadlessClient::join(&url, "B", RoomSelector::Quick).await.unwrap();
    assert_eq!(a.welcome.room.code, b.welcome.room.code);
    assert_eq!(b.welcome.roster.len(), 2);
    let b_id = b.welcome.you;
    wait_for(&mut a, |m| event(m, |e| matches!(e, GameEvent::PlayerJoined(r) if r.id == b_id)))
        .await;

    // Input is acknowledged and has an effect that the other player sees.
    // (Not in the countdown, which is about to start.)
    let playing =
        |e: &GameEvent| matches!(e, GameEvent::PhaseChanged(p) if p.phase == Phase::Playing);
    // Both wait, as nobody may be silent for long.
    tokio::join!(wait_for(&mut a, |m| event(m, playing)), wait_for(&mut b, |m| event(m, playing)));
    let input = InputFrame::new(1, 0.0, vec2(0.0, -20.0), Buttons::FIRE);
    b.send(&ClientMsg::Input(input)).await.unwrap();
    wait_for(&mut b, |m| matches!(m, ServerMsg::Snapshot(s) if s.ack_seq == 1).then_some(())).await;
    wait_for(&mut a, |m| event(m, |e| matches!(e, GameEvent::ShotFired { id, .. } if *id == b_id)))
        .await;
    b.send(&ClientMsg::Ping { time: 42 }).await.unwrap();
    wait_for(&mut b, |m| matches!(m, ServerMsg::Pong { time: 42, .. }).then_some(())).await;

    // An abrupt disconnect removes the player.
    drop(b);
    wait_for(&mut a, |m| event(m, |e| *e == GameEvent::PlayerLeft { id: b_id })).await;
}

#[tokio::test(start_paused = true)]
async fn rooms_by_code() {
    let url = start_server().await;
    let private = RoomSelector::Create { private: true };
    let host = HeadlessClient::join(&url, "Host", private).await.unwrap();
    let code = host.welcome.room.code.clone();

    // Quick play must not land in the private room; the code must, in any case.
    let quick = HeadlessClient::join(&url, "Q", RoomSelector::Quick).await.unwrap();
    assert_ne!(quick.welcome.room.code, code);
    let by_code = RoomSelector::Code(code.to_lowercase());
    let friend = HeadlessClient::join(&url, "Friend", by_code).await.unwrap();
    assert_eq!(friend.welcome.room.code, code);

    let missing = HeadlessClient::join(&url, "X", RoomSelector::Code("AAAA".into())).await;
    assert!(missing.is_err_and(|e| e.to_string().contains("RoomNotFound")));
}

#[tokio::test(start_paused = true)]
async fn quick_play_overflows_into_a_second_room() {
    let url = start_server().await;
    let mut clients = vec![];
    for i in 0..9 {
        let name = i.to_string();
        clients.push(HeadlessClient::join(&url, &name, RoomSelector::Quick).await.unwrap());
    }
    let code = |i: usize| &clients[i].welcome.room.code;
    assert_eq!(code(0), code(7));
    assert_ne!(code(0), code(8));
}

#[tokio::test(start_paused = true)]
async fn bad_first_messages_are_explained() {
    let url = start_server().await;
    let hello = Hello {
        version: PROTOCOL_VERSION + 1,
        name: "old".into(),
        look: PlayerLook::default(),
        room: RoomSelector::Quick,
        rejoin: None,
        spectate: false,
    };
    for (msg, expected) in [
        (ClientMsg::Hello(hello), ErrorCode::VersionMismatch),
        (ClientMsg::Leave, ErrorCode::BadMessage),
    ] {
        let (_, answer) = HeadlessClient::handshake(&url, &msg).await.unwrap();
        assert!(matches!(answer, ServerMsg::Error { code, .. } if code == expected), "{answer:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn garbage_and_floods_end_the_connection() {
    let url = start_server().await;
    let mut witness = HeadlessClient::join(&url, "W", RoomSelector::Quick).await.unwrap();

    // Undecodable, oversized and text frames.
    let huge = vec![0u8; MAX_CLIENT_MSG_BYTES + 1];
    for frame in [Message::binary(vec![250, 1, 2]), Message::binary(huge), Message::text("hi")] {
        let mut c = HeadlessClient::join(&url, "Bad", RoomSelector::Quick).await.unwrap();
        assert_eq!(c.welcome.room.code, witness.welcome.room.code);
        c.socket().send(frame).await.unwrap();
        let ended = async { while c.recv().await.is_ok() {} };
        timeout(Duration::from_secs(5), ended).await.expect("still connected");
    }

    let mut c = HeadlessClient::join(&url, "Flood", RoomSelector::Quick).await.unwrap();
    for _ in 0..4000 {
        if c.send(&ClientMsg::Emote(1)).await.is_err() {
            break;
        }
    }
    let kicked = |m: &ServerMsg| matches!(m, ServerMsg::Error { code: ErrorCode::Kicked, .. });
    let search = async {
        loop {
            match c.recv().await {
                Ok(m) if kicked(&m) => return,
                Ok(_) => {}
                Err(_) => return, // the reset may overtake the explanation
            }
        }
    };
    timeout(Duration::from_secs(5), search).await.expect("still connected");

    // Nobody else noticed anything but people coming and going.
    witness.send(&ClientMsg::Ping { time: 7 }).await.unwrap();
    wait_for(&mut witness, |m| matches!(m, ServerMsg::Pong { time: 7, .. }).then_some(())).await;
}

#[tokio::test(start_paused = true)]
async fn chatter_is_rate_limited() {
    let url = start_server().await;
    let mut c = HeadlessClient::join(&url, "C", RoomSelector::Quick).await.unwrap();
    for i in 0..100 {
        let look = PlayerLook { face: i, ..Default::default() };
        c.send(&ClientMsg::SetProfile { name: i.to_string(), look }).await.unwrap();
    }
    let mut renames = 0;
    let end = Instant::now() + Duration::from_secs(1);
    while Instant::now() < end {
        if let ServerMsg::Events(batch) = c.recv().await.unwrap() {
            let renamed = |e: &&GameEvent| matches!(e, GameEvent::RosterUpdated(_));
            renames += batch.events.iter().filter(renamed).count();
        }
    }
    assert!((20..50).contains(&renames), "{renames}");
}

#[tokio::test(start_paused = true)]
async fn limits_on_rooms_and_connections() {
    let settings =
        ServerConfig { bot_fill: 0, max_rooms: 1, max_connections: 3, ..Default::default() };
    let url = start_server_with(settings).await;
    let _a = HeadlessClient::join(&url, "A", RoomSelector::Quick).await.unwrap();
    let create = RoomSelector::Create { private: true };
    let refused = HeadlessClient::join(&url, "B", create).await;
    assert!(refused.is_err_and(|e| e.to_string().contains("ServerFull")));
    let _b = HeadlessClient::join(&url, "B", RoomSelector::Quick).await.unwrap();
    let _c = HeadlessClient::join(&url, "C", RoomSelector::Quick).await.unwrap();
    assert!(HeadlessClient::join(&url, "D", RoomSelector::Quick).await.is_err());
}

/// Only those who say something can use up the places.
#[tokio::test(start_paused = true)]
async fn silent_sockets_keep_nobody_out() {
    for trust_proxy in [false, true] {
        let settings =
            ServerConfig { bot_fill: 0, max_connections: 10, trust_proxy, ..Default::default() };
        let url = start_server_with(settings).await;
        let address = url.strip_prefix("ws://").unwrap();
        let mut witness = HeadlessClient::join(&url, "W", RoomSelector::Quick).await.unwrap();
        let mut silent = vec![];
        let mut players = vec![];
        for i in 0..9 {
            for _ in 0..12 {
                silent.push(TcpStream::connect(address).await.unwrap());
            }
            // Long enough for all to be accepted, and not for any to be given up.
            tokio::time::sleep(Duration::from_millis(200)).await;
            witness.send(&ClientMsg::Ping { time: i }).await.unwrap();
            let name = i.to_string();
            players.push(HeadlessClient::join(&url, &name, RoomSelector::Quick).await.unwrap());
        }
        let pong = |m: &ServerMsg| matches!(m, ServerMsg::Pong { time: 8, .. }).then_some(());
        wait_for(&mut witness, pong).await;
        assert!(HeadlessClient::join(&url, "Late", RoomSelector::Quick).await.is_err());
    }
}

#[tokio::test(start_paused = true)]
async fn shutdown_says_goodbye() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let shutdown = async { stopped.await.unwrap_or_default() };
    let server = tokio::spawn(serve_until(listener, ServerConfig::default(), shutdown));
    let mut a = HeadlessClient::join(&url, "A", RoomSelector::Quick).await.unwrap();
    let private = RoomSelector::Create { private: true };
    let mut b = HeadlessClient::join(&url, "B", private).await.unwrap();
    stop.send(()).unwrap();
    let closed =
        |m: &ServerMsg| matches!(m, ServerMsg::Error { code: ErrorCode::Closed, .. }).then_some(());
    wait_for(&mut a, closed).await;
    wait_for(&mut b, closed).await;
    drop((a, b));
    timeout(Duration::from_secs(5), server).await.expect("server still running").unwrap();
}

/// Joins, plays for a while, or until it has seen everything there is to a match, and reports
/// the phases it went through.
async fn play(url: String, name: String, time: Option<Duration>) -> (String, Vec<Phase>) {
    let mut c = HeadlessClient::join(&url, &name, RoomSelector::Quick).await.unwrap();
    let mut pilot = Autopilot::new(&c.welcome, BotLevel::Hard, rand::random());
    let mut phases = vec![c.welcome.phase.phase];
    let mut clock = interval(Duration::from_secs(1) / 60);
    let end = Instant::now() + time.unwrap_or(Duration::from_secs(120));
    while Instant::now() < end {
        let complete = [Phase::CardPick, Phase::MatchEnd].iter().all(|p| phases.contains(p));
        if time.is_none() && complete {
            break;
        }
        tokio::select! {
            _ = clock.tick() => for msg in pilot.act() {
                c.send(&msg).await.unwrap();
            },
            msg = c.recv() => {
                let msg = msg.unwrap();
                pilot.observe(&msg);
                match msg {
                    ServerMsg::Events(batch) => for e in batch.events {
                        if let GameEvent::PhaseChanged(p) = e { phases.push(p.phase) }
                    },
                    ServerMsg::Error { code, message } if code != ErrorCode::BadRequest => {
                        panic!("{name}: {code:?} {message}");
                    }
                    _ => {}
                }
            }
        }
    }
    (c.welcome.room.code.clone(), phases)
}

/// Rounds that are over in a few seconds, whatever people do.
fn short_rounds() -> Timing {
    Timing {
        warmup_grace: 0.2,
        countdown: 0.3,
        sudden_death_after: 2.0,
        closing: 1.5,
        round_end: 0.3,
        card_pick: 2.0,
        card_pick_linger: 0.1,
        match_end: 0.5,
        ..Default::default()
    }
}

/// Four players dropping in and out of one room, through several short rounds.
#[tokio::test(start_paused = true)]
async fn drop_in_and_out_of_a_running_match() {
    let timing = short_rounds();
    let settings = ServerConfig { bot_fill: 2, points_to_win: 2, timing, ..Default::default() };
    let url = start_server_with(settings).await;
    let mut players = vec![];
    for (i, seconds) in [None, Some(5.0), Some(12.0), Some(8.0)].into_iter().enumerate() {
        let time = seconds.map(Duration::from_secs_f32);
        players.push(tokio::spawn(play(url.clone(), format!("P{i}"), time)));
        tokio::time::sleep(Duration::from_millis(1300)).await;
    }
    let mut results = vec![];
    for player in players {
        results.push(player.await.unwrap());
    }
    assert!(results.iter().all(|r| r.0 == results[0].0), "{results:?}");
    // The first one stayed until a match was over.
    let phases = &results[0].1;
    for phase in [Phase::Countdown, Phase::Playing, Phase::RoundEnd] {
        assert!(phases.iter().filter(|&&p| p == phase).count() >= 2, "{phase:?} in {phases:?}");
    }
    assert!(phases.contains(&Phase::CardPick) && phases.contains(&Phase::MatchEnd), "{phases:?}");
}

#[tokio::test(start_paused = true)]
async fn silence_means_a_dead_link() {
    let url = start_server().await;
    let mut c = HeadlessClient::join(&url, "Mute", RoomSelector::Quick).await.unwrap();
    let kicked = async {
        loop {
            if let ServerMsg::Error { code, .. } = c.recv().await.unwrap() {
                return code;
            }
        }
    };
    let code = timeout(Duration::from_secs(20), kicked).await.expect("still connected");
    assert_eq!(code, ErrorCode::Kicked);
}

/// Whoever only watches what happens still says something now and then.
#[tokio::test(start_paused = true)]
async fn patience_is_not_silence() {
    let url = start_server().await;
    let mut c = HeadlessClient::join(&url, "Calm", RoomSelector::Quick).await.unwrap();
    let start = c.welcome.tick;
    let later = |m: &ServerMsg| match m {
        ServerMsg::Snapshot(s) => (s.tick > start + 50 * tumblefire_core::TICK_RATE).then_some(()),
        _ => None,
    };
    wait_for(&mut c, later).await;
}

async fn come_back(url: &str, was: &Welcome) -> HeadlessClient {
    let room = RoomSelector::Code(was.room.code.clone());
    HeadlessClient::join_as(url, "Back", room, Some(was.rejoin)).await.unwrap()
}

fn phase_is(phase: Phase) -> impl FnMut(&ServerMsg) -> Option<()> {
    move |m| event(m, |e| matches!(e, GameEvent::PhaseChanged(p) if p.phase == phase))
}

#[tokio::test(start_paused = true)]
async fn coming_back_is_not_a_second_life() {
    let settings = ServerConfig {
        bot_fill: 4,
        points_to_win: 20,
        timing: Timing { sudden_death_after: 4.0, ..short_rounds() },
        ..Default::default()
    };
    let url = start_server_with(settings).await;
    tokio::spawn(stay(HeadlessClient::join(&url, "Witness", RoomSelector::Quick).await.unwrap()));
    let mut me = HeadlessClient::join(&url, "Me", RoomSelector::Quick).await.unwrap();
    let id = me.welcome.you;
    // Until there is something to lose, and a round to miss.
    let picked = |m: &ServerMsg| {
        event(m, |e| matches!(e, GameEvent::CardPicked { id: who, .. } if *who == id))
    };
    wait_for(&mut me, picked).await;
    wait_for(&mut me, phase_is(Phase::Playing)).await;

    // First the server notices that we are gone, then it does not.
    for noticed in [true, false] {
        let old = me;
        let was = old.welcome.clone();
        let mut old = Some(old);
        if noticed {
            drop(old.take());
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        me = come_back(&url, &was).await;
        assert_eq!((me.welcome.you, me.welcome.rejoin), (id, was.rejoin));
        assert_eq!(me.welcome.phase.phase, Phase::Playing);
        let entry = me.welcome.roster.iter().find(|r| r.id == id).unwrap();
        assert_eq!(entry.cards.len(), 1);
        let snapshot = |m: &ServerMsg| match m {
            ServerMsg::Snapshot(s) => s.players.iter().find(|p| p.id == id).copied(),
            _ => None,
        };
        let state = wait_for(&mut me, snapshot).await;
        assert!(!state.alive() && state.flags.contains(PlayerFlags::WAITING));
        if let Some(mut old) = old {
            // The old connection ends, which does not affect the new one.
            let ended = async { while old.recv().await.is_ok() {} };
            timeout(Duration::from_secs(5), ended).await.expect("still connected");
        }
    }
    let spawned = |m: &ServerMsg| {
        let start = SpawnKind::RoundStart;
        event(
            m,
            |e| matches!(e, GameEvent::Spawned { id: who, kind, .. } if *who == id && *kind == start),
        )
    };
    wait_for(&mut me, spawned).await;

    // With somebody else's token, or none, one is somebody else.
    for rejoin in [None, Some(RejoinToken(7))] {
        let room = RoomSelector::Code(me.welcome.room.code.clone());
        let other = HeadlessClient::join_as(&url, "Me", room, rejoin).await.unwrap();
        assert_ne!(other.welcome.you, id);
        let entry = other.welcome.roster.iter().find(|r| r.id == other.welcome.you).unwrap();
        assert_eq!((entry.score, entry.cards.len()), (0, 0));
    }
}

#[tokio::test(start_paused = true)]
async fn an_abandoned_room_waits_for_its_players() {
    let grace = Timing { rejoin_grace: 18.0, ..short_rounds() };
    let settings = ServerConfig { timing: grace, ..Default::default() };
    let url = start_server_with(settings).await;
    let private = RoomSelector::Create { private: true };
    let mut me = HeadlessClient::join(&url, "Me", private).await.unwrap();
    wait_for(&mut me, phase_is(Phase::Playing)).await;
    let was = me.welcome.clone();
    drop(me);
    // Longer than an empty room lasts otherwise.
    tokio::time::sleep(Duration::from_secs(16)).await;
    let mut me = come_back(&url, &was).await;
    assert_eq!((me.welcome.you, me.welcome.phase.phase), (was.you, Phase::Playing));
    wait_for(&mut me, phase_is(Phase::Countdown)).await;
    drop(me);
    tokio::time::sleep(Duration::from_secs(20)).await;
    let gone = HeadlessClient::join(&url, "Me", RoomSelector::Code(was.room.code)).await;
    assert!(gone.is_err_and(|e| e.to_string().contains("RoomNotFound")));
}

// ---------------------------------------------------------------- abuse

type Socket = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>;

/// Somebody who comes through a pretended proxy, from a certain address.
struct Caller {
    socket: Socket,
    welcome: Welcome,
}

impl Caller {
    async fn join(url: &str, address: &str, hello: Hello) -> Result<Self, ServerMsg> {
        let mut request = url.into_client_request().unwrap();
        // Whatever clients claim themselves comes first.
        let header = format!("198.51.100.7, {address}");
        request.headers_mut().insert("x-forwarded-for", header.parse().unwrap());
        let (mut socket, _) = connect_async(request).await.unwrap();
        let _ = socket.send(Message::binary(encode(&ClientMsg::Hello(hello)))).await;
        match Self::next(&mut socket).await {
            ServerMsg::Welcome(welcome) => Ok(Self { socket, welcome: *welcome }),
            other => Err(other),
        }
    }

    async fn next(socket: &mut Socket) -> ServerMsg {
        loop {
            let message = futures_util::StreamExt::next(socket).await.unwrap().unwrap();
            if let Message::Binary(bytes) = message {
                return decode(&bytes).unwrap();
            }
        }
    }

    async fn send(&mut self, msg: &ClientMsg) {
        self.socket.send(Message::binary(encode(msg))).await.unwrap();
    }

    async fn wait_for<T>(&mut self, pick: impl Fn(&ServerMsg) -> Option<T>) -> T {
        let search = async {
            loop {
                if let Some(found) = pick(&Self::next(&mut self.socket).await) {
                    return found;
                }
            }
        };
        timeout(Duration::from_secs(10), search).await.expect("nothing of the kind")
    }
}

async fn from_address(url: &str, address: &str, room: RoomSelector) -> Result<Welcome, ServerMsg> {
    Caller::join(url, address, hello("X", room)).await.map(|caller| caller.welcome)
}

fn hello(name: &str, room: RoomSelector) -> Hello {
    let (version, look, name) = (PROTOCOL_VERSION, PlayerLook::default(), name.into());
    Hello { version, name, look, room, rejoin: None, spectate: false }
}

fn refused<T: std::fmt::Debug>(result: Result<T, ServerMsg>) -> (ErrorCode, String) {
    match result {
        Err(ServerMsg::Error { code, message }) => (code, message),
        other => panic!("{other:?}"),
    }
}

const PRIVATE: RoomSelector = RoomSelector::Create { private: true };

#[tokio::test(start_paused = true)]
async fn pings_have_their_limits() {
    let url = start_server().await;
    // Before hello as well as after.
    for joined in [false, true] {
        let (mut socket, _) = connect_async(&url).await.unwrap();
        if joined {
            let hello = ClientMsg::Hello(hello("P", RoomSelector::Quick));
            socket.send(Message::binary(encode(&hello))).await.unwrap();
        }
        let flood = async {
            // Without ever reading the answers.
            while socket.send(Message::Ping(vec![0; 125].into())).await.is_ok() {}
        };
        timeout(Duration::from_secs(5), flood).await.expect("still connected");
    }
}

#[tokio::test(start_paused = true)]
async fn abandoned_rooms_make_room() {
    let settings = ServerConfig { max_rooms: 3, ..Default::default() };
    let url = start_server_with(settings).await;
    let mut kept = HeadlessClient::join(&url, "Kept", PRIVATE).await.unwrap();
    for _ in 0..20 {
        drop(HeadlessClient::join(&url, "Gone", PRIVATE).await.unwrap());
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
    // The ones with people in them stay.
    let code = kept.welcome.room.code.clone();
    HeadlessClient::join(&url, "Friend", RoomSelector::Code(code)).await.unwrap();
    kept.send(&ClientMsg::Ping { time: 1 }).await.unwrap();
    wait_for(&mut kept, |m| matches!(m, ServerMsg::Pong { .. }).then_some(())).await;
}

#[tokio::test(start_paused = true)]
async fn one_address_cannot_have_everything() {
    let settings = ServerConfig {
        trust_proxy: true,
        max_connections_per_address: 3,
        bot_fill: 0,
        ..Default::default()
    };
    let url = start_server_with(settings).await;
    let mut opened = 0;
    let why = loop {
        match from_address(&url, "203.0.113.5", PRIVATE).await {
            Ok(_) => opened += 1,
            refusal => break refused(refusal),
        }
        // Give the server time to notice that we are gone.
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert!((10..15).contains(&opened), "{opened}");
    assert_eq!(
        why,
        (ErrorCode::ServerFull, "you have opened too many rooms, wait a minute".into())
    );

    // Guessing codes does not work for long, not even with the right one in the end.
    let code = from_address(&url, "203.0.113.6", PRIVATE).await.unwrap().room.code;
    let mut guesses = tokio::task::JoinSet::new();
    for _ in 0..7 {
        for _ in 0..2 {
            let url = url.clone();
            let nowhere = RoomSelector::Code("AAAA".into());
            guesses.spawn(async move { from_address(&url, "203.0.113.7", nowhere).await });
        }
        while let Some(guess) = guesses.join_next().await {
            assert_eq!(refused(guess.unwrap()).0, ErrorCode::RoomNotFound);
        }
    }
    let room = RoomSelector::Code(code);
    let blocked = refused(from_address(&url, "203.0.113.7", room.clone()).await);
    assert_eq!(blocked.1, "too many wrong codes, wait a minute");
    // Somebody else is not affected.
    from_address(&url, "203.0.113.8", room).await.unwrap();

    // Connections. Dropping the answer would close them, so these say nothing.
    let mut request = url.as_str().into_client_request().unwrap();
    request.headers_mut().insert("x-forwarded-for", "203.0.113.9".parse().unwrap());
    let mut idle = vec![];
    for _ in 0..3 {
        idle.push(connect_async(request.clone()).await.unwrap());
    }
    let full = refused(from_address(&url, "203.0.113.9", RoomSelector::Quick).await);
    assert_eq!(full.1, "too many connections from your address");
}

/// They have finished the handshake, so they count, but not once they have been turned away. The
/// server waits a moment for them to hang up, which they never do.
#[tokio::test(start_paused = true)]
async fn those_turned_away_keep_nobody_out() {
    let settings = ServerConfig {
        trust_proxy: true,
        max_connections: 10,
        max_connections_per_address: 2,
        bot_fill: 0,
        ..Default::default()
    };
    let url = start_server_with(settings).await;
    let mut request = url.as_str().into_client_request().unwrap();
    request.headers_mut().insert("x-forwarded-for", "203.0.113.9".parse().unwrap());
    let mut flood = vec![];
    for i in 0..8 {
        for _ in 0..12 {
            // Whoever finds no place at all is cut off.
            flood.extend(connect_async(request.clone()).await);
        }
        let friend = format!("203.0.113.{}", 20 + i);
        from_address(&url, &friend, RoomSelector::Quick).await.unwrap();
    }
    assert_eq!(flood.len(), 8 * 12);
}

/// After a stall, everything arrives at once.
#[tokio::test(start_paused = true)]
async fn late_input_is_not_a_flood() {
    let url = start_server().await;
    let mut c = HeadlessClient::join(&url, "Late", RoomSelector::Quick).await.unwrap();
    for seq in 1..=14 * 60 {
        let input = InputFrame { seq, ..Default::default() };
        c.send(&ClientMsg::Input(input)).await.unwrap();
    }
    let done = |m: &ServerMsg| matches!(m, ServerMsg::Snapshot(s) if s.ack_seq == 14 * 60);
    wait_for(&mut c, |m| done(m).then_some(())).await;
}

// ---------------------------------------------------------------- settings and company

async fn set(c: &mut HeadlessClient, change: impl FnOnce(&mut RoomSettings)) {
    let mut settings = c.welcome.settings.clone();
    change(&mut settings);
    c.send(&ClientMsg::SetSettings(settings.clone())).await.unwrap();
    let changed = |e: &GameEvent| *e == GameEvent::SettingsChanged(settings.clone());
    wait_for(c, |m| event(m, changed)).await;
    c.welcome.settings = settings;
}

fn bad_request(m: &ServerMsg) -> Option<String> {
    match m {
        ServerMsg::Error { code: ErrorCode::BadRequest, message } => Some(message.clone()),
        _ => None,
    }
}

#[tokio::test(start_paused = true)]
async fn looking_around_first() {
    let url = start_server().await;
    assert!(HeadlessClient::list(&url).await.unwrap().is_empty());
    let watch = Hello { spectate: true, ..hello("S", RoomSelector::Quick) };
    let nothing = HeadlessClient::enter(&url, watch.clone()).await.err().unwrap();
    assert!(nothing.to_string().contains("nothing to watch"));

    let mut host = HeadlessClient::join(&url, "Host", RoomSelector::Quick).await.unwrap();
    let _hidden = HeadlessClient::join(&url, "Hidden", PRIVATE).await.unwrap();
    let code = host.welcome.room.code.clone();
    set(&mut host, |s| (s.mode, s.teams, s.max_players) = (Mode::Stock, 2, 2)).await;
    let rooms = HeadlessClient::list(&url).await.unwrap();
    assert_eq!(rooms.len(), 1);
    let r = &rooms[0];
    assert_eq!((&r.code, r.mode, r.teams, r.max_players), (&code, Mode::Stock, 2, 2));
    assert_eq!((r.humans, r.players, r.spectators), (1, 1, 0));

    // Watching does not need a place.
    let _guest = HeadlessClient::join(&url, "Guest", RoomSelector::Quick).await.unwrap();
    let watcher = HeadlessClient::enter(&url, watch).await.unwrap();
    assert_eq!(watcher.welcome.room.code, code);
    let r = HeadlessClient::list(&url).await.unwrap().remove(0);
    assert_eq!((r.humans, r.players, r.spectators), (2, 2, 1));

    // Asking and joining on the same connection.
    let ask = ClientMsg::ListRooms { version: PROTOCOL_VERSION };
    let (mut socket, answer) = HeadlessClient::handshake(&url, &ask).await.unwrap();
    assert!(matches!(answer, ServerMsg::RoomList(rooms) if rooms.len() == 1));
    let join = ClientMsg::Hello(hello("Q", RoomSelector::Code(code)));
    socket.send(Message::binary(encode(&join))).await.unwrap();
    let full = futures_util::StreamExt::next(&mut socket).await.unwrap().unwrap();
    let full = decode::<ServerMsg>(&full.into_data()).unwrap();
    assert!(matches!(full, ServerMsg::Error { code: ErrorCode::RoomFull, .. }), "{full:?}");

    // A private room disappears from the list, but not for those who know it.
    set(&mut host, |s| s.public = false).await;
    assert!(HeadlessClient::list(&url).await.unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn hosts_bring_maps() {
    let url = start_server().await;
    let mut host = HeadlessClient::join(&url, "Host", PRIVATE).await.unwrap();
    let room = RoomSelector::Code(host.welcome.room.code.clone());
    let mut guest = HeadlessClient::join(&url, "Guest", room).await.unwrap();

    let mut map = tumblefire_core::maps::all().remove(0);
    map.name = "Mine".into();
    let maps: Vec<MapDef> =
        (0..MAX_CUSTOM_MAPS).map(|i| MapDef { name: format!("Mine {i}"), ..map.clone() }).collect();
    let big = maps.clone();
    set(&mut host, |s| (s.maps, s.custom_maps) = (vec![], big)).await;
    let theirs = |m: &ServerMsg| {
        event(m, |e| matches!(e, GameEvent::SettingsChanged(s) if s.custom_maps == maps))
    };
    wait_for(&mut guest, theirs).await;
    let mine =
        |e: &GameEvent| matches!(e, GameEvent::MapChanged(m) if m.def.name.starts_with("Mine"));
    wait_for(&mut guest, |m| event(m, mine)).await;

    // One that looks fine, until somebody starts there.
    let mut trap = map.clone();
    trap.statics.clear();
    let mut settings = host.welcome.settings.clone();
    settings.custom_maps = vec![trap];
    host.send(&ClientMsg::SetSettings(settings.clone())).await.unwrap();
    let why = wait_for(&mut host, bad_request).await;
    assert!(why.contains("Mine"), "{why}");
    // Guests can not.
    guest.send(&ClientMsg::SetSettings(settings)).await.unwrap();
    assert_eq!(wait_for(&mut guest, bad_request).await, "only the host can change the settings");
    // And nobody can send more than so much.
    host.socket().send(Message::binary(vec![9; MAX_SETTINGS_BYTES + 1])).await.unwrap();
    let ended = async { while host.recv().await.is_ok() {} };
    timeout(Duration::from_secs(5), ended).await.expect("still connected");
}

#[tokio::test(start_paused = true)]
async fn removed_people_stay_out() {
    let url = start_server().await;
    let mut host = HeadlessClient::join(&url, "Host", PRIVATE).await.unwrap();
    let room = RoomSelector::Code(host.welcome.room.code.clone());
    let mut pest = HeadlessClient::join(&url, "Pest", room.clone()).await.unwrap();
    host.send(&ClientMsg::Kick { target: pest.welcome.you }).await.unwrap();
    let kicked = |m: &ServerMsg| match m {
        ServerMsg::Error { code: ErrorCode::Kicked, message } => Some(message.clone()),
        _ => None,
    };
    let why = wait_for(&mut pest, kicked).await;
    assert!(!why.is_empty());
    let token = Some(pest.welcome.rejoin);
    let back = HeadlessClient::join_as(&url, "Pest", room.clone(), token).await;
    assert!(back.is_err_and(|e| e.to_string().contains("Kicked")));
    // This address could be anybody's, so others can still come.
    HeadlessClient::join(&url, "Friend", room).await.unwrap();
}

/// Everybody in a house has the same address.
#[tokio::test(start_paused = true)]
async fn housemates_of_the_removed_can_return() {
    const HOME: &str = "203.0.113.5";
    let settings = ServerConfig { trust_proxy: true, bot_fill: 0, ..Default::default() };
    let url = start_server_with(settings).await;
    let mut host = Caller::join(&url, HOME, hello("Host", PRIVATE)).await.unwrap();
    let room = RoomSelector::Code(host.welcome.room.code.clone());
    let mate = Caller::join(&url, HOME, hello("Mate", room.clone())).await.unwrap();
    let mut pest = Caller::join(&url, HOME, hello("Pest", room.clone())).await.unwrap();
    host.send(&ClientMsg::Kick { target: pest.welcome.you }).await;
    pest.wait_for(|m| matches!(m, ServerMsg::Error { code: ErrorCode::Kicked, .. }).then_some(()))
        .await;

    // The pest does not get in, whatever they say.
    for rejoin in [Some(pest.welcome.rejoin), None, Some(RejoinToken(7))] {
        let back = Hello { rejoin, ..hello("Pest", room.clone()) };
        let why = refused(Caller::join(&url, HOME, back).await.map(|c| c.welcome));
        assert_eq!(why.0, ErrorCode::Kicked);
        assert!(why.1.contains("at your address"), "{}", why.1);
    }
    // The others lose their connections for a moment.
    let were = [mate.welcome.clone(), host.welcome.clone()];
    drop((mate, host));
    tokio::time::sleep(Duration::from_secs(1)).await;
    let mut back = vec![];
    for was in were {
        let again = Hello { rejoin: Some(was.rejoin), ..hello("Back", room.clone()) };
        let caller = Caller::join(&url, HOME, again).await.unwrap();
        assert_eq!(caller.welcome.you, was.you);
        back.push(caller);
    }
    // Somebody new has to wait, unless they live elsewhere.
    from_address(&url, "203.0.113.6", room.clone()).await.unwrap();
    assert_eq!(refused(from_address(&url, HOME, room).await).0, ErrorCode::Kicked);
}

/// So many maps that look fine until somebody starts there, which is quickly found out.
fn traps(count: usize) -> Vec<MapDef> {
    let mut map = tumblefire_core::maps::all().remove(0);
    map.statics.clear();
    (0..count).map(|i| MapDef { name: format!("Trap {i}"), ..map.clone() }).collect()
}

#[tokio::test(start_paused = true)]
async fn one_address_cannot_have_all_maps_tried_out() {
    let settings = ServerConfig { trust_proxy: true, bot_fill: 0, ..Default::default() };
    let url = start_server_with(settings).await;
    let mut answers = vec![];
    // Another room each time.
    for _ in 0..7 {
        let mut c = Caller::join(&url, "203.0.113.5", hello("H", PRIVATE)).await.unwrap();
        let mut settings = c.welcome.settings.clone();
        settings.custom_maps = traps(MAX_CUSTOM_MAPS);
        c.send(&ClientMsg::SetSettings(settings)).await;
        answers.push(c.wait_for(bad_request).await);
    }
    assert!(answers[..6].iter().all(|why| why.contains("Trap 0")), "{answers:?}");
    assert_eq!(answers[6], "too many new maps, wait a minute");
    // Others are not affected.
    let mut c = Caller::join(&url, "203.0.113.6", hello("H", PRIVATE)).await.unwrap();
    let mut settings = c.welcome.settings.clone();
    settings.custom_maps = traps(1);
    c.send(&ClientMsg::SetSettings(settings)).await;
    assert!(c.wait_for(bad_request).await.contains("Trap 0"));
}

/// Whatever the host does while maps are being tried out is newer than the request with the maps.
#[tokio::test(start_paused = true)]
async fn the_last_word_counts() {
    let url = start_server().await;
    let mut map = tumblefire_core::maps::all().remove(0);
    let maps: Vec<MapDef> = (0..3)
        .map(|i| {
            map.name = format!("Mine {i}");
            map.clone()
        })
        .collect();
    for case in 0..4 {
        let mut host = HeadlessClient::join(&url, "Host", PRIVATE).await.unwrap();
        let old = host.welcome.settings.clone();
        let mut first = old.clone();
        (first.custom_maps, first.bot_fill, first.lives) = (maps.clone(), 5, 1);
        let mut last = first.clone();
        let then = match case {
            // Everything anew, without the maps.
            0 => {
                (last.custom_maps, last.bot_fill, last.public) = (vec![], 2, !old.public);
                ClientMsg::SetSettings(last.clone())
            }
            // The same, with the maps.
            1 => {
                (last.bot_fill, last.lives) = (2, 4);
                ClientMsg::SetSettings(last.clone())
            }
            // Only one thing.
            2 => {
                last.bot_fill = 2;
                ClientMsg::SetBotFill(2)
            }
            // What the room still has.
            _ => {
                last.bot_fill = old.bot_fill;
                ClientMsg::SetBotFill(old.bot_fill)
            }
        };
        host.send(&ClientMsg::SetSettings(first)).await.unwrap();
        host.send(&then).await.unwrap();
        // The clock stands still during the trial, so this is long enough for all to be over.
        let mut settings = old;
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            match host.recv().await.unwrap() {
                ServerMsg::Events(batch) => {
                    for event in batch.events {
                        if let GameEvent::SettingsChanged(new) = event {
                            settings = new;
                        }
                    }
                }
                ServerMsg::Error { message, .. } => panic!("case {case}: {message}"),
                _ => {}
            }
        }
        assert!(settings == last, "case {case}: {} {}", settings.bot_fill, settings.lives);
    }
}
