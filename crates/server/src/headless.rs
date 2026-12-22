//! A client without a screen.

use anyhow::{Context, bail};
use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};
use tumblefire_core::protocol::*;

pub struct HeadlessClient {
    socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
    pub welcome: Welcome,
}

impl HeadlessClient {
    /// Connects and joins. Fails if the server answers anything but `Welcome`.
    pub async fn join(url: &str, name: &str, room: RoomSelector) -> anyhow::Result<Self> {
        Self::join_as(url, name, room, None).await
    }

    /// Like [`Self::join`], as somebody who has been there before.
    pub async fn join_as(
        url: &str,
        name: &str,
        room: RoomSelector,
        rejoin: Option<RejoinToken>,
    ) -> anyhow::Result<Self> {
        let look = PlayerLook::default();
        let hello = Hello { version: PROTOCOL_VERSION, name: name.into(), look, room, rejoin };
        let (mut socket, first) = Self::handshake(url, &ClientMsg::Hello(hello)).await?;
        match first {
            ServerMsg::Welcome(welcome) => Ok(Self { socket, welcome: *welcome }),
            other => {
                let _ = socket.close(None).await;
                bail!("expected Welcome, got {other:?}")
            }
        }
    }

    /// Connects, sends one arbitrary message and returns the first answer.
    pub async fn handshake(
        url: &str,
        first: &ClientMsg,
    ) -> anyhow::Result<(WebSocketStream<MaybeTlsStream<TcpStream>>, ServerMsg)> {
        let (mut socket, _) = connect_async(url).await?;
        socket.send(Message::Binary(encode(first).into())).await?;
        let answer = receive(&mut socket).await?;
        Ok((socket, answer))
    }

    /// For sending things that are not [`ClientMsg`]s.
    pub fn socket(&mut self) -> &mut WebSocketStream<MaybeTlsStream<TcpStream>> {
        &mut self.socket
    }

    pub async fn send(&mut self, msg: &ClientMsg) -> anyhow::Result<()> {
        Ok(self.socket.send(Message::Binary(encode(msg).into())).await?)
    }

    pub async fn recv(&mut self) -> anyhow::Result<ServerMsg> {
        receive(&mut self.socket).await
    }
}

async fn receive(
    socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>,
) -> anyhow::Result<ServerMsg> {
    loop {
        match socket.next().await.context("connection closed")?? {
            Message::Binary(bytes) => return Ok(decode(&bytes)?),
            Message::Close(_) => bail!("connection closed"),
            _ => {}
        }
    }
}
