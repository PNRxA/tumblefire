//! A real server on a real socket.

use futures_util::SinkExt;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{Instant, interval, timeout};
use tokio_tungstenite::tungstenite::Message;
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

async fn wait_for<T>(
    client: &mut HeadlessClient,
    mut pick: impl FnMut(&ServerMsg) -> Option<T>,
) -> T {
    let search = async {
        loop {
            if let Some(found) = pick(&client.recv().await.unwrap()) {
                return found;
            }
        }
    };
    timeout(Duration::from_secs(15), search).await.expect("message never came")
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
    wait_for(&mut b, |m| event(m, playing)).await;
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

#[tokio::test]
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

#[tokio::test]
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

#[tokio::test]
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

#[tokio::test]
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
    for _ in 0..1500 {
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

#[tokio::test]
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

#[tokio::test]
async fn limits_on_rooms_and_connections() {
    let settings =
        ServerConfig { bot_fill: 0, max_rooms: 1, max_connections: 3, ..Default::default() };
    let url = start_server_with(settings).await;
    let _a = HeadlessClient::join(&url, "A", RoomSelector::Quick).await.unwrap();
    let create = RoomSelector::Create { private: true };
    let refused = HeadlessClient::join(&url, "B", create).await;
    assert!(refused.is_err_and(|e| e.to_string().contains("ServerFull")));
    let _b = HeadlessClient::join(&url, "B", RoomSelector::Quick).await.unwrap();
    // Two that never say anything use up what is left.
    let address = url.strip_prefix("ws://").unwrap();
    let _idle = (TcpStream::connect(address).await, TcpStream::connect(address).await);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(HeadlessClient::join(&url, "C", RoomSelector::Quick).await.is_err());
}

#[tokio::test]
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
#[tokio::test]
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

#[tokio::test]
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

async fn come_back(url: &str, was: &Welcome) -> HeadlessClient {
    let room = RoomSelector::Code(was.room.code.clone());
    HeadlessClient::join_as(url, "Back", room, Some(was.rejoin)).await.unwrap()
}

fn phase_is(phase: Phase) -> impl FnMut(&ServerMsg) -> Option<()> {
    move |m| event(m, |e| matches!(e, GameEvent::PhaseChanged(p) if p.phase == phase))
}

#[tokio::test]
async fn coming_back_is_not_a_second_life() {
    let settings = ServerConfig {
        bot_fill: 4,
        points_to_win: 20,
        timing: Timing { sudden_death_after: 4.0, ..short_rounds() },
        ..Default::default()
    };
    let url = start_server_with(settings).await;
    let _witness = HeadlessClient::join(&url, "Witness", RoomSelector::Quick).await.unwrap();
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

#[tokio::test]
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
