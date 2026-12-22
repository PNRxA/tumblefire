//! One stay in a room: the connection, the interpolated view of the arena, the prediction of the
//! player's own blob, and the ping.

use crate::net::{Backend, NetEvent};
use crate::predict::Predictor;
use crate::view::{Frame, View};
use tumblefire_core::bots::{Autopilot, BotLevel};
use tumblefire_core::protocol::*;
use tumblefire_core::{DT, Vec2};

pub struct Session {
    net: Box<dyn Backend>,
    /// `None` until `Welcome`.
    pub view: Option<View>,
    /// Not in rooms that run in this process: those have nothing to predict.
    pub predictor: Option<Predictor>,
    /// Whether to use the predictor.
    pub predict: bool,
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
            predictor: None,
            predict: true,
            frame: Frame::default(),
            age: 0.0,
            ping: None,
            seq: 0,
            autoplay,
            pilot: None,
        }
    }

    pub fn send(&mut self, msg: ClientMsg) {
        if let (ClientMsg::Input(input), Some(predictor)) = (&msg, &mut self.predictor) {
            predictor.input(*input);
        }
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
                    let remote = self.net.now().is_none();
                    self.predictor = remote.then(|| Predictor::new(&welcome));
                    self.view = Some(View::new(*welcome));
                }
                ServerMsg::Snapshot(snapshot) => {
                    if let Some(view) = &mut self.view {
                        news.push(News::Snapshot(snapshot.clone()));
                        if let Some(predictor) = &mut self.predictor {
                            predictor.snapshot(&snapshot);
                        }
                        view.push_snapshot(snapshot);
                    }
                }
                ServerMsg::Events(mut batch) => {
                    if let Some(predictor) = &mut self.predictor {
                        predictor.observe(&mut batch);
                    }
                    if let Some(view) = &mut self.view {
                        view.push_events(batch);
                    }
                }
                ServerMsg::Pong { .. } | ServerMsg::RoomList(_) => {}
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
        let mut events = view.advance(dt, self.net.now());
        self.frame = view.frame();
        if let Some(predictor) = &mut self.predictor {
            predictor.enable(self.predict);
            predictor.advance(dt);
            predictor.apply(&mut self.frame, view, dt);
            events.extend(predictor.take_events());
        }
        events
    }

    /// Lets the autopilot make its move. Call at the simulation rate.
    pub fn autoplay(&mut self) {
        let messages = self.pilot.as_mut().map(|p| p.act());
        messages.into_iter().flatten().for_each(|msg| self.send(msg));
    }

    /// The number for the next input frame.
    pub fn next_seq(&mut self) -> u32 {
        self.seq += 1;
        self.seq
    }

    /// How connection and prediction are doing, in a few words.
    pub fn diagnosis(&self) -> String {
        let behind = self.view.as_ref().map_or(0.0, |v| v.behind()) * DT as f64 * 1000.0;
        let ping = self.ping.map_or("-".into(), |p| format!("{p:.0}"));
        let mut out = format!("ping {ping} ms, others {behind:.0} ms behind the newest snapshot");
        if let Some(p) = &self.predictor {
            let ahead = p.ahead().map_or("-".into(), |t| format!("{:.0}", t * DT as f64 * 1000.0));
            let d = p.stats;
            out += &format!(
                "\nyou {ahead} ms ahead of it{}, corrected by {:.3} m (lately up to {:.2} m), \
                 {} ticks replayed in {:.2} ms",
                if p.trusted() { "" } else { " (NOT TRUSTED)" },
                d.correction,
                d.worst,
                d.replayed,
                d.micros / 1000.0,
            );
        }
        out
    }

    /// Where the player's blob is shown (or was last).
    pub fn my_position(&self) -> Vec2 {
        let you = self.view.as_ref().map(|v| v.you);
        self.frame.players.iter().find(|p| Some(p.state.id) == you).map_or(Vec2::ZERO, |p| p.pos)
    }
}
