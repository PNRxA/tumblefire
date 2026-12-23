//! People who come to a server.
#![allow(dead_code)] // not every test needs everything

use std::time::Duration;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tumblefire_core::protocol::*;
use tumblefire_server::headless::HeadlessClient;

pub const PRIVATE: RoomSelector = RoomSelector::Create { private: true };

pub fn hello(name: &str, room: RoomSelector) -> Hello {
    let (version, look, name) = (PROTOCOL_VERSION, PlayerLook::default(), name.into());
    Hello { version, name, look, room, rejoin: None, spectate: false }
}

/// Quick play, under this name.
pub async fn join(url: &str, name: &str) -> HeadlessClient {
    HeadlessClient::join(url, name, RoomSelector::Quick).await.unwrap()
}

/// With the token of an earlier connection.
pub async fn come_back(url: &str, was: &Welcome) -> anyhow::Result<HeadlessClient> {
    let room = RoomSelector::Code(was.room.code.clone());
    HeadlessClient::join_as(url, "Back", room, Some(was.rejoin)).await
}

/// Says hello, claiming to speak for this address.
pub async fn forwarded(url: &str, address: &str, hello: Hello) -> anyhow::Result<HeadlessClient> {
    let mut request = url.into_client_request()?;
    request.headers_mut().insert("x-forwarded-for", address.parse()?);
    HeadlessClient::enter(request, hello).await
}

/// What the server has said instead of welcome.
pub fn why(result: anyhow::Result<HeadlessClient>) -> String {
    match result {
        Ok(client) => panic!("{:?} was let in", client.welcome.roster),
        Err(e) => e.to_string(),
    }
}

/// Waits for a message, for a long time if need be.
pub async fn wait_for<T>(
    client: &mut HeadlessClient,
    mut pick: impl FnMut(&ServerMsg) -> Option<T>,
) -> T {
    let search = async {
        let mut alive = tokio::time::interval(Duration::from_secs(2));
        loop {
            tokio::select! {
                msg = client.recv() => {
                    if let Some(found) = pick(&msg.expect("still connected")) {
                        return found;
                    }
                }
                _ = alive.tick() => drop(client.send(&ClientMsg::Ping { time: 0 }).await),
            }
        }
    };
    timeout(Duration::from_secs(60), search).await.expect("message never came")
}

pub async fn wait_for_event(
    client: &mut HeadlessClient,
    mut matches: impl FnMut(&GameEvent) -> bool,
) {
    let any = |m: &ServerMsg| match m {
        ServerMsg::Events(batch) => batch.events.iter().any(&mut matches).then_some(()),
        _ => None,
    };
    wait_for(client, any).await;
}

pub async fn wait_for_error(client: &mut HeadlessClient, wanted: ErrorCode) -> String {
    let error = |m: &ServerMsg| match m {
        ServerMsg::Error { code, message } if *code == wanted => Some(message.clone()),
        _ => None,
    };
    wait_for(client, error).await
}

/// When it returns, everything the client has said before has been dealt with. Returns whether
/// anything matched meanwhile.
pub async fn sync(
    client: &mut HeadlessClient,
    mut matches: impl FnMut(&ServerMsg) -> bool,
) -> bool {
    let time = rand::random_range(1..u32::MAX);
    client.send(&ClientMsg::Ping { time }).await.unwrap();
    let mut seen = false;
    wait_for(client, |m| {
        seen |= matches(m);
        matches!(m, ServerMsg::Pong { time: t, .. } if *t == time).then_some(())
    })
    .await;
    seen
}
