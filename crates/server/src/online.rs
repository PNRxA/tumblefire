//! Lets people in with a code instead of an address, by way of a lilypad server
//! (<https://github.com/PNRxA/lilypad>). Whatever goes wrong here, the port works as before.

use anyhow::{Context, bail};
use lilypad::{Config, HostOptions, HostStatus, Hosting, Lilypad};
use std::convert::Infallible;
use std::path::PathBuf;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::time::sleep;
use tumblefire_core::protocol::PROTOCOL_VERSION;
use tumblefire_server::Entrance;

/// Never to be changed, or old codes would not find the game any more.
const GAME: &str = "tumblefire";
/// For the goodbyes to arrive.
const GOODBYE: Duration = Duration::from_secs(3);

pub struct Online {
    lily: Lilypad,
    hosting: Hosting,
    /// Whether the code is the same every time.
    permanent: bool,
}

impl Online {
    /// Starts going online, which goes on in the background. Guests come in by the entrance.
    pub async fn start(
        address: &str,
        identity: Option<PathBuf>,
        max_guests: usize,
    ) -> anyhow::Result<(Self, Entrance)> {
        // Without the address, which is not for everybody who gets to see the log.
        let Ok(server) = address.parse() else {
            bail!(
                "the address given is not one of a lilypad server, like lily.example.net:5459/KEY"
            );
        };
        let version = PROTOCOL_VERSION.to_string();
        let lily = Lilypad::new(Config { server, game: GAME.into(), version })?;
        let listener = TcpListener::bind("127.0.0.1:0").await.context("no port for guests")?;
        let permanent = identity.is_some();
        let options = HostOptions { max_guests, identity, ..Default::default() };
        let hosting = lily.host(listener.local_addr()?, options);
        let peers = lily.peers();
        let entrance = Entrance::guests(listener, move |addr| peers.guest_ip(addr));
        Ok((Self { lily, hosting, permanent }, entrance))
    }

    /// Writes to the log what becomes of it.
    pub async fn report(&self) -> Infallible {
        let mut last = (HostStatus::Starting, None);
        loop {
            // The code as well: if the lilypad server comes back with another key, there may be
            // another one before we have noticed that it was away.
            let now = (self.hosting.status(), self.hosting.code());
            if now != last {
                self.log(&now.0);
                last = now;
            }
            sleep(Duration::from_millis(500)).await;
        }
    }

    fn log(&self, status: &HostStatus) {
        match status {
            HostStatus::Starting => {}
            HostStatus::Online => {
                let code = self.hosting.code().map(|c| c.to_string()).unwrap_or_default();
                let note = if self.permanent { "" } else { "; it changes with every start" };
                tracing::info!("online: people can join with the code {code}{note}");
            }
            HostStatus::Retrying(e) => {
                tracing::warn!("nobody new can join with the code, trying again: {e}");
            }
            HostStatus::Failed(e) => tracing::error!(
                "nobody can join with a code until this is put right and the server restarted: {e}"
            ),
        }
    }

    /// To be called when everybody has been told goodbye.
    pub fn stop(self) {
        drop(self.hosting);
        self.lily.shut_down(GOODBYE);
    }
}
