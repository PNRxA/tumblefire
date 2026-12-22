//! One stay in a room: the connection, the interpolated view of the arena, and the ping.

use crate::net::{Backend, NetEvent};
use crate::view::{Frame, View};
use tumblefire_core::Vec2;
use tumblefire_core::bots::{Autopilot, BotLevel};
use tumblefire_core::protocol::*;

pub struct Session {
    net: Box<dyn Backend>,
    /// `None` until `Welcome`.
    pub view: Option<View>,
    /// The arena at the moment being shown.
    pub frame: Frame,
    /// Seconds since `Welcome`.
    pub age: f64,
    /// Smoothed round trip in milliseconds.
    pub ping: Option<f32>,
    seq: u32,
    /// Plays instead of the person, if asked to.
    autoplay: bool,
    pilot: Option<Autopilot>,
}

pub enum News {
    /// We are in. May come again, if the server had to start over with us.
    Joined(Box<Welcome>),
    Snapshot(Snapshot),
    /// A request was refused; nothing to worry about.
    Refused(String),
    /// The connection is about to close, for this reason.
    Error(ErrorCode, String),
    Closed(String),
}

impl Session {
    pub fn new(net: Box<dyn Backend>, autoplay: bool) -> Self {
        Self {
            net,
            view: None,
            frame: Frame::default(),
            age: 0.0,
            ping: None,
            seq: 0,
            autoplay,
            pilot: None,
        }
    }

    pub fn send(&mut self, msg: ClientMsg) {
        self.net.send(msg);
    }
    pub fn shut_down(&mut self) {
        self.net.shut_down();
    }

    /// Fetches messages. Snapshots and events go into the view.
    pub fn poll(&mut self, dt: f64) -> Vec<News> {
        let mut news = vec![];
        for event in self.net.poll(dt) {
            let msg = match event {
                NetEvent::Message(msg) => msg,
                NetEvent::Latency(ms) => {
                    self.ping = Some(self.ping.map_or(ms, |p| p + (ms - p) * 0.3));
                    continue;
                }
                NetEvent::Closed(reason) => {
                    news.push(News::Closed(reason));
                    continue;
                }
            };
            if let Some(pilot) = &mut self.pilot {
                pilot.observe(&msg);
            }
            match msg {
                ServerMsg::Welcome(welcome) => {
                    self.pilot = self
                        .autoplay
                        .then(|| Autopilot::new(&welcome, BotLevel::Medium, welcome.tick as u64));
                    news.push(News::Joined(welcome.clone()));
                    self.view = Some(View::new(*welcome));
                }
                ServerMsg::Snapshot(snapshot) => {
                    if let Some(view) = &mut self.view {
                        news.push(News::Snapshot(snapshot.clone()));
                        view.push_snapshot(snapshot);
                    }
                }
                ServerMsg::Events(batch) => {
                    if let Some(view) = &mut self.view {
                        view.push_events(batch);
                    }
                }
                ServerMsg::Pong { .. } => {}
                ServerMsg::Error { code: ErrorCode::BadRequest, message } => {
                    news.push(News::Refused(message));
                }
                ServerMsg::Error { code, message } => news.push(News::Error(code, message)),
            }
        }
        news
    }

    /// Moves the shown moment forward. Returns the events it passed.
    pub fn advance(&mut self, dt: f64) -> Vec<GameEvent> {
        let Some(view) = &mut self.view else { return vec![] };
        self.age += dt;
        let events = view.advance(dt);
        self.frame = view.frame();
        events
    }

    /// Lets the autopilot make its move. Call at the simulation rate.
    pub fn autoplay(&mut self) {
        for msg in self.pilot.iter_mut().flat_map(|p| p.act()) {
            self.net.send(msg);
        }
    }

    /// The number for the next input frame.
    pub fn next_seq(&mut self) -> u32 {
        self.seq += 1;
        self.seq
    }

    /// Where the player's blob is shown (or was last).
    pub fn my_position(&self) -> Vec2 {
        let you = self.view.as_ref().map(|v| v.you);
        self.frame.players.iter().find(|p| Some(p.state.id) == you).map_or(Vec2::ZERO, |p| p.pos)
    }
}
