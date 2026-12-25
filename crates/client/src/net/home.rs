//! The game's own server, in this process, for a game that friends join from elsewhere. It
//! listens on this machine only: at one port for the people here, at another one for guests, whom
//! [`super::online`] brings in and who have no rights here.

use super::stay::survive_hangups;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use tokio::sync::oneshot;
use tumblefire_server::{Doorman, Entrance, ServerConfig, Who, serve_on};

pub struct Home {
    own: SocketAddr,
    guests: SocketAddr,
    /// Lets newcomers in, or not.
    pub doorman: Doorman,
    stop: Option<oneshot::Sender<()>>,
    thread: JoinHandle<()>,
}

impl Home {
    /// `who` tells guests apart. The ports are taken when this returns.
    pub fn open(who: Who) -> io::Result<Self> {
        Self::run(who, |entrances, doorman, stopped| {
            serve_on(entrances, ServerConfig::for_house(), doorman, stopped)
        })
    }

    fn run<F>(
        who: Who,
        serve: impl FnOnce(Vec<Entrance>, Doorman, Stopped) -> F + Send + 'static,
    ) -> io::Result<Self>
    where
        F: Future<Output = ()>,
    {
        let bind = || {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
            listener.set_nonblocking(true)?;
            Ok::<_, io::Error>((listener.local_addr()?, listener))
        };
        let ((own, at_home), (guests, for_guests)) = (bind()?, bind()?);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("home")
            .on_thread_start(survive_hangups)
            .enable_all()
            .build()?;
        let doorman = Doorman::default();
        let (stop, stopped) = oneshot::channel::<()>();
        let theirs = doorman.clone();
        let thread = thread::Builder::new().name("home".into()).spawn(move || {
            survive_hangups();
            let entrances = || {
                let _inside = runtime.enter();
                let here = tokio::net::TcpListener::from_std(at_home)?;
                let theirs = tokio::net::TcpListener::from_std(for_guests)?;
                let guests = Entrance::guests(theirs, move |at| who(at));
                Ok::<_, io::Error>(vec![Entrance::open(here), guests])
            };
            // An error ends the thread, which is noticed.
            if let Ok(entrances) = entrances() {
                // Whether told to or because nobody could tell any more.
                let stopped: Stopped = Box::pin(async { drop(stopped.await) });
                runtime.block_on(serve(entrances, theirs, stopped));
            }
            runtime.shutdown_background();
        })?;
        Ok(Self { own, guests, doorman, stop: Some(stop), thread })
    }

    /// For the people on this machine.
    pub fn url(&self) -> String {
        format!("ws://{}", self.own)
    }
    /// Where to bring guests, and only them.
    pub fn guests(&self) -> SocketAddr {
        self.guests
    }
    /// Has it say goodbye to everybody and end, without waiting for that.
    pub fn stop(&mut self) {
        self.stop = None;
    }
    /// Whether it has ended: when told to, or because something went wrong.
    pub fn is_over(&self) -> bool {
        self.thread.is_finished()
    }
    /// Waits for the end, but not for long.
    pub fn wait(&self, at_most: Duration) {
        let start = std::time::Instant::now();
        while !self.is_over() && start.elapsed() < at_most {
            thread::sleep(Duration::from_millis(3));
        }
    }
}

type Stopped = std::pin::Pin<Box<dyn Future<Output = ()> + Send>>;

#[cfg(test)]
impl Home {
    /// One that breaks as soon as it is told to stop.
    pub fn brittle() -> Self {
        let who: Who = std::sync::Arc::new(|at: SocketAddr| at.ip());
        Self::run(who, |_, _, stopped| async {
            stopped.await;
            panic!("the test wants it that way");
        })
        .unwrap()
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use crate::net::stay::hangups::{as_in_godot, write_in_vain};

    #[test]
    fn all_threads_survive_hangups() {
        as_in_godot("net::home::tests::all_threads_survive_hangups", || {
            let who: Who = std::sync::Arc::new(|at: SocketAddr| at.ip());
            let (tell, told) = std::sync::mpsc::channel();
            let _home = Home::run(who, move |_, _, _| async move {
                write_in_vain();
                tokio::spawn(async { write_in_vain() }).await.unwrap();
                tokio::task::spawn_blocking(write_in_vain).await.unwrap();
                tell.send(()).unwrap();
            });
            told.recv().unwrap();
        });
    }
}
