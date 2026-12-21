//! A real server on a real socket.

use std::time::Duration;
use tokio::net::TcpListener;
use tokio::time::timeout;
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;
use tumblefire_server::headless::HeadlessClient;
use tumblefire_server::{RoomSettings, serve};

async fn start_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    tokio::spawn(serve(listener, RoomSettings { bot_fill: 0, ..Default::default() }));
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
    timeout(Duration::from_secs(5), search).await.expect("message never came")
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
    };
    for (msg, expected) in [
        (ClientMsg::Hello(hello), ErrorCode::VersionMismatch),
        (ClientMsg::Leave, ErrorCode::BadMessage),
    ] {
        let (_, answer) = HeadlessClient::handshake(&url, &msg).await.unwrap();
        assert!(matches!(answer, ServerMsg::Error { code, .. } if code == expected), "{answer:?}");
    }
}
