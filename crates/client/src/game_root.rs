use crate::arena::{self, Arena, demo::Demo};
use crate::args::Args;
use crate::audio::Audio;
use crate::cues::Cues;
use crate::net::{Backend, Local, NetEvent, Remote};
use crate::view::{Frame, View};
use godot::classes::{INode2D, Input, Node2D, Os, ThemeDb};
use godot::global::{Error, HorizontalAlignment, Key, MouseButton};
use godot::prelude::*;
use tumblefire_core::Vec2;
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;
use tumblefire_core::room::RoomConfig;

/// The whole game, as the root of `main.tscn`.
#[derive(GodotClass)]
#[class(base = Node2D)]
pub struct GameRoot {
    args: Args,
    net: Option<Box<dyn Backend>>,
    /// `None` until `Welcome`.
    view: Option<View>,
    frame: Frame,
    /// Created once in the tree.
    arena: Option<Arena>,
    audio: Option<Audio>,
    cues: Cues,
    /// Shown while there is no view, or after losing the connection.
    status: String,
    seq: u32,
    elapsed: f64,
    base: Base<Node2D>,
}

#[godot_api]
impl INode2D for GameRoot {
    fn init(base: Base<Node2D>) -> Self {
        Self {
            args: Args::default(),
            net: None,
            view: None,
            frame: Frame::default(),
            arena: None,
            audio: None,
            cues: Cues::default(),
            status: "connecting...".into(),
            seq: 0,
            elapsed: 0.0,
            base,
        }
    }

    fn ready(&mut self) {
        let args = Os::singleton().get_cmdline_user_args();
        let (args, errors) = Args::parse(args.as_slice().iter().map(|a| a.to_string()));
        for e in errors {
            godot_warn!("{e}");
        }
        let hello = Hello {
            version: PROTOCOL_VERSION,
            name: args.name.clone().unwrap_or_else(|| "Player".into()),
            look: PlayerLook::default(),
            room: args.room.clone().map_or(RoomSelector::Quick, RoomSelector::Code),
        };
        self.net = Some(match &args.connect {
            Some(url) if !args.local => Box::new(Remote::connect(url.clone(), hello)),
            _ => {
                let seed = godot::classes::Time::singleton().get_ticks_usec();
                Box::new(Local::new(hello, RoomConfig { seed, ..Default::default() }))
            }
        });
        if let Some(demo) = Demo::from_args() {
            self.net = Some(Box::new(demo));
        }
        self.args = args;
        self.arena = Some(Arena::new(self.to_gd().upcast()));
        self.audio = Some(Audio::new(self.to_gd().upcast()));
    }

    /// Runs at the simulation rate (60 Hz) regardless of the frame rate.
    fn physics_process(&mut self, _dt: f64) {
        if self.view.is_none() {
            return;
        }
        self.seq += 1;
        let input = if self.args.autoplay { self.fake_input() } else { self.read_input() };
        if let Some(net) = &mut self.net {
            net.send(ClientMsg::Input(input));
        }
    }

    fn process(&mut self, dt: f64) {
        self.elapsed += dt;
        let incoming = self.net.as_mut().map(|n| n.poll(dt)).unwrap_or_default();
        for event in incoming {
            match event {
                NetEvent::Message(msg) => self.receive(msg),
                NetEvent::Closed(reason) => {
                    godot_print!("disconnected: {reason}");
                    // A preceding `Error` message explains more than the closure itself.
                    if self.net.take().is_some() && self.view.take().is_some() {
                        self.status = format!("disconnected: {reason}");
                    } else if self.status == "connecting..." {
                        self.status = reason;
                    }
                }
            }
        }
        let aim = self.local_aim();
        let (Some(arena), Some(audio)) = (&mut self.arena, &mut self.audio) else { return };
        if let Some(view) = &mut self.view {
            let events = view.advance(dt);
            self.frame = view.frame();
            arena.update(dt, view, &self.frame, &events, aim);
            self.cues.update(audio, view, &self.frame, &events, dt);
        } else {
            arena.hide();
        }
        audio.update(dt);
        self.base_mut().queue_redraw();
        self.harness();
    }

    /// Only the status message; the arena takes care of itself.
    fn draw(&mut self) {
        let Some(font) = ThemeDb::singleton().get_fallback_font().filter(|_| self.view.is_none())
        else {
            return;
        };
        let status = self.status.clone();
        self.base_mut()
            .draw_string_ex(&font, Vector2::new(0.0, 540.0), &status)
            .alignment(HorizontalAlignment::CENTER)
            .width(1920.0)
            .font_size(36)
            .done();
    }

    fn exit_tree(&mut self) {
        // Says goodbye to the server.
        self.net = None;
    }
}

impl GameRoot {
    fn receive(&mut self, msg: ServerMsg) {
        match msg {
            ServerMsg::Welcome(welcome) => {
                godot_print!("joined room {} as player {}", welcome.room.code, welcome.you);
                self.view = Some(View::new(*welcome));
            }
            ServerMsg::Snapshot(snapshot) => {
                if let Some(view) = &mut self.view {
                    view.push_snapshot(snapshot);
                }
            }
            ServerMsg::Events(batch) => {
                if let Some(view) = &mut self.view {
                    view.push_events(batch);
                }
            }
            ServerMsg::Error { code: ErrorCode::BadRequest, message } => godot_warn!("{message}"),
            ServerMsg::Error { code, message } => {
                godot_error!("server error {code:?}: {message}");
                self.view = None;
                self.status = message;
            }
            ServerMsg::Pong { .. } => {}
        }
    }

    /// The point in the world under the cursor.
    fn local_aim(&self) -> Option<Vec2> {
        let view = self.view.as_ref().filter(|_| !self.args.autoplay)?;
        Some(arena::to_world(&view.map.def, self.base().get_global_mouse_position()))
    }

    fn read_input(&self) -> InputFrame {
        let input = Input::singleton();
        let key = |keys: &[Key]| keys.iter().any(|&k| input.is_physical_key_pressed(k));
        let mouse = |button| input.is_mouse_button_pressed(button);
        let axis = key(&[Key::D, Key::RIGHT]) as i8 - key(&[Key::A, Key::LEFT]) as i8;
        let mut buttons = Buttons::empty();
        buttons.set(Buttons::JUMP, key(&[Key::W, Key::UP, Key::SPACE]));
        buttons.set(Buttons::DOWN, key(&[Key::S, Key::DOWN]));
        buttons.set(Buttons::RELOAD, key(&[Key::R]));
        buttons.set(Buttons::FIRE, mouse(MouseButton::LEFT));
        buttons.set(Buttons::PULSE, mouse(MouseButton::RIGHT));
        let aim = self.local_aim().unwrap_or_default();
        InputFrame::new(self.seq, axis as f32, aim, buttons)
    }

    /// Something to look at in screenshots: wander, hop, and shoot at the nearest blob.
    fn fake_input(&self) -> InputFrame {
        let seq = self.seq;
        let you = self.view.as_ref().map(|v| v.you);
        let alive = || self.frame.players.iter().filter(|p| p.state.alive());
        let me = alive().find(|p| Some(p.state.id) == you).map_or(Vec2::ZERO, |p| p.pos);
        let target = alive()
            .filter(|p| Some(p.state.id) != you)
            .map(|p| p.pos)
            .min_by(|a, b| a.distance(me).total_cmp(&b.distance(me)));
        let mut buttons = Buttons::empty();
        buttons.set(Buttons::JUMP, seq % 70 < 5);
        buttons.set(Buttons::FIRE, target.is_some() && seq % 20 < 3);
        buttons.set(Buttons::PULSE, target.is_some_and(|t| t.distance(me) < 2.5));
        let axis = if me.x.abs() > 9.0 { -me.x.signum() } else { (seq as f32 * 0.03).sin() };
        InputFrame::new(seq, axis, target.unwrap_or(vec2(0.0, 0.0)), buttons)
    }

    /// `--shot` and `--quit-after`.
    fn harness(&mut self) {
        let mut quit_after = self.args.quit_after;
        if self.args.shot.is_some() && self.elapsed >= self.args.shot_after.unwrap_or(3.0) {
            let path = self.args.shot.take().expect("just checked");
            self.save_screenshot(&path);
            quit_after = quit_after.or(Some(0.0));
            self.args.quit_after = quit_after;
        }
        // Never quit with the screenshot still outstanding.
        if self.args.shot.is_none() && quit_after.is_some_and(|t| self.elapsed >= t) {
            self.base().get_tree().quit();
        }
    }

    /// Saves the most recently rendered frame.
    fn save_screenshot(&self, path: &str) {
        let viewport = self.base().get_viewport();
        let image = viewport.and_then(|v| v.get_texture()).and_then(|t| t.get_image());
        match image.map(|i| i.save_png(path)) {
            Some(Error::OK) => godot_print!("screenshot saved to {path}"),
            other => godot_error!("screenshot failed: {other:?}"),
        }
    }
}
